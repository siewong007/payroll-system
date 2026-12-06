//! Admin dashboard summary: head-counts, the latest payroll snapshot, YTD
//! employer cost, and department breakdown. Payroll figures are gated by the
//! caller's privilege (the `exec` role must not see them).

use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::core::timezone;
use crate::models::dashboard::{
    AttendanceExceptionTotals, DashboardSummary, DepartmentCount, EndingProbationAlert,
    ExpiringDocumentAlert, HrComplianceAlerts, NeedsAttention, PendingApprovalCounts,
    YtdEmployerTotals,
};
use crate::repositories::reads::dashboard as dashboard_reads;
use crate::repositories::{companies, notifications};
use crate::services::{attendance_service, notification_service};

/// Assemble the dashboard summary. When `can_access_payroll` is false, payroll
/// figures are blanked (None / 0) so the `exec` role never sees them.
/// When `can_view_approvals` is false (e.g. `finance`), pending approval counts
/// are zeroed so `all_clear` does not flag queues the caller cannot open.
///
/// `window_days` sizes the attendance half of `needs_attention`; the approval
/// queue depths it carries are deliberately unwindowed.
pub async fn summary(
    pool: &PgPool,
    company_id: Uuid,
    can_access_payroll: bool,
    can_view_approvals: bool,
    can_view_attendance: bool,
    window_days: i64,
) -> AppResult<DashboardSummary> {
    // Resolve company timezone once so both YTD employer totals and the attendance
    // exception window use the tenant's local calendar (e.g. MYT on Jan 1 00:00–07:59).
    let tz = attendance_service::get_company_timezone(pool, company_id).await;
    let parsed_tz = timezone::parse(&tz).unwrap_or_else(timezone::default_zone);
    let today = timezone::local_date(time::OffsetDateTime::now_utc(), &parsed_tz);
    let current_year = today.year();

    // Group queries into at most 2 concurrent pool branches (instead of 6 simultaneous
    // acquires) so concurrent dashboard loads do not saturate the 10-connection pool.
    let org_and_approvals_fut = async {
        let (total_employees, active_employees, departments) =
            dashboard_reads::employee_department_summary(pool, company_id).await?;
        let pending = if can_view_approvals {
            dashboard_reads::pending_approval_counts(pool, company_id).await?
        } else {
            PendingApprovalCounts {
                pending_leave: 0,
                pending_claims: 0,
                pending_overtime: 0,
            }
        };
        Ok::<_, crate::core::error::AppError>((
            total_employees,
            active_employees,
            departments,
            pending,
        ))
    };

    let payroll_and_exceptions_fut = async {
        let (last_payroll, ytd) = if can_access_payroll {
            let last = dashboard_reads::last_payroll(pool, company_id).await?;
            let ytd = dashboard_reads::ytd_employer_totals(pool, company_id, current_year).await?;
            (last, ytd)
        } else {
            (
                None,
                YtdEmployerTotals {
                    total_gross: 0,
                    total_epf_employer: 0,
                    total_socso_employer: 0,
                    total_eis_employer: 0,
                },
            )
        };
        let exceptions = if can_view_attendance {
            let date_from = today - time::Duration::days(window_days - 1);
            dashboard_reads::attendance_exception_totals(pool, company_id, &tz, date_from, today)
                .await?
        } else {
            AttendanceExceptionTotals {
                late_count: 0,
                absent_count: 0,
                open_session_count: 0,
                outside_geofence_count: 0,
                manual_entry_count: 0,
            }
        };
        Ok::<_, crate::core::error::AppError>((last_payroll, ytd, exceptions))
    };

    let (
        (total_employees, active_employees, departments, pending),
        (last_payroll, ytd, exceptions),
    ) = tokio::try_join!(org_and_approvals_fut, payroll_and_exceptions_fut)?;

    let needs_attention = NeedsAttention::new(window_days, exceptions, pending);

    Ok(DashboardSummary {
        total_employees,
        active_employees,
        last_payroll_period: if can_access_payroll {
            last_payroll.as_ref().map(|p| p.period.clone())
        } else {
            None
        },
        last_payroll_total_net: if can_access_payroll {
            last_payroll.as_ref().map(|p| p.total_net)
        } else {
            None
        },
        last_payroll_total_gross: if can_access_payroll {
            last_payroll.as_ref().map(|p| p.total_gross)
        } else {
            None
        },
        last_payroll_employee_count: if can_access_payroll {
            last_payroll.as_ref().map(|p| p.employee_count)
        } else {
            None
        },
        ytd_total_gross: if can_access_payroll {
            ytd.total_gross
        } else {
            0
        },
        ytd_total_epf_employer: if can_access_payroll {
            ytd.total_epf_employer
        } else {
            0
        },
        ytd_total_socso_employer: if can_access_payroll {
            ytd.total_socso_employer
        } else {
            0
        },
        ytd_total_eis_employer: if can_access_payroll {
            ytd.total_eis_employer
        } else {
            0
        },
        departments: departments
            .into_iter()
            .map(|row| DepartmentCount {
                department: row.department.unwrap_or_else(|| "Unassigned".into()),
                count: row.count,
            })
            .collect(),
        needs_attention,
    })
}

/// HR compliance alerts for ending probation reviews and expiring documents.
pub async fn hr_alerts(
    pool: &PgPool,
    company_id: Uuid,
    days_override: Option<i32>,
    can_view_documents: bool,
    include_confidential: bool,
    hide_archived: bool,
) -> AppResult<HrComplianceAlerts> {
    let (probation_days, expiry_days) = match days_override {
        Some(d) => {
            let clamped = d.clamp(1, 90);
            (clamped, clamped)
        }
        None => {
            tokio::join!(
                crate::services::settings_service::positive_days_setting(
                    pool,
                    company_id,
                    "notifications",
                    "probation_alert_days",
                    30,
                    90,
                ),
                crate::services::settings_service::positive_days_setting(
                    pool,
                    company_id,
                    "notifications",
                    "expiry_alert_days",
                    30,
                    90,
                ),
            )
        }
    };
    let tz = attendance_service::get_company_timezone(pool, company_id).await;
    let parsed_tz = timezone::parse(&tz).unwrap_or_else(timezone::default_zone);
    let today = timezone::local_date(time::OffsetDateTime::now_utc(), &parsed_tz);
    let probation_cutoff = today + time::Duration::days(i64::from(probation_days));
    let expiry_cutoff = today + time::Duration::days(i64::from(expiry_days));

    let probations_fut =
        dashboard_reads::ending_probations(pool, company_id, probation_cutoff, hide_archived);
    let docs_fut = async {
        if can_view_documents {
            dashboard_reads::expiring_document_alerts(
                pool,
                company_id,
                expiry_cutoff,
                include_confidential,
                hide_archived,
            )
            .await
        } else {
            Ok(Vec::new())
        }
    };

    let (probation_rows, doc_rows) = tokio::try_join!(probations_fut, docs_fut)?;

    let ending_probations = probation_rows
        .into_iter()
        .map(|row| EndingProbationAlert {
            days_remaining: (row.probation_end - today).whole_days(),
            employee_id: row.employee_id,
            employee_number: row.employee_number,
            full_name: row.full_name,
            department: row.department,
            designation: row.designation,
            date_joined: row.date_joined,
            probation_end: row.probation_end,
        })
        .collect();

    let expiring_documents = doc_rows
        .into_iter()
        .map(|row| ExpiringDocumentAlert {
            days_remaining: (row.expiry_date - today).whole_days(),
            id: row.id,
            employee_id: row.employee_id,
            employee_name: row.employee_name,
            title: row.title,
            category: row.category,
            expiry_date: row.expiry_date,
        })
        .collect();

    Ok(HrComplianceAlerts {
        window_days: probation_days.max(expiry_days),
        probation_window_days: probation_days,
        expiry_window_days: expiry_days,
        expiring_documents,
        ending_probations,
    })
}

fn milestone_bucket(days_remaining: i64) -> &'static str {
    if days_remaining < 0 {
        "overdue"
    } else if days_remaining <= 7 {
        "7d"
    } else if days_remaining <= 30 {
        "30d"
    } else {
        "60d"
    }
}

/// Dispatch deduplicated 60/30/7-day and overdue probation/document compliance
/// alerts to company administrators (non-confidential documents only).
pub async fn dispatch_scheduled_compliance_alerts(pool: &PgPool) -> AppResult<u64> {
    const DEDUPE_DAYS: i32 = 14;
    let company_list = companies::list(pool).await?;
    let mut dispatched = 0u64;

    for company in company_list
        .into_iter()
        .filter(|c| c.is_active == Some(true))
    {
        let alerts = hr_alerts(pool, company.id, Some(60), true, false, true).await?;

        for p in alerts.ending_probations {
            let bucket = milestone_bucket(p.days_remaining);
            let ntype = format!("compliance_probation_{bucket}");
            if notifications::exists_recent_by_type_and_entity(
                pool,
                company.id,
                &ntype,
                p.employee_id,
                DEDUPE_DAYS,
            )
            .await?
            {
                continue;
            }
            let title = if p.days_remaining < 0 {
                format!("Probation review overdue: {}", p.full_name)
            } else {
                format!("Probation ending soon: {}", p.full_name)
            };
            let msg = format!(
                "{} ({}) probation ends on {} ({} day(s)).",
                p.full_name, p.employee_number, p.probation_end, p.days_remaining
            );
            notification_service::notify_admins(
                pool,
                company.id,
                &ntype,
                &title,
                &msg,
                Some("employee"),
                Some(p.employee_id),
            )
            .await?;
            dispatched += 1;
        }

        for d in alerts.expiring_documents {
            let bucket = milestone_bucket(d.days_remaining);
            let ntype = format!("compliance_document_{bucket}");
            if notifications::exists_recent_by_type_and_entity(
                pool,
                company.id,
                &ntype,
                d.id,
                DEDUPE_DAYS,
            )
            .await?
            {
                continue;
            }
            let title = if d.days_remaining < 0 {
                format!("Document expired: {}", d.title)
            } else {
                format!("Document expiring soon: {}", d.title)
            };
            let subject = d.employee_name.as_deref().unwrap_or("Company record");
            let msg = format!(
                "{} ({}) expires on {} ({} day(s)).",
                d.title, subject, d.expiry_date, d.days_remaining
            );
            notification_service::notify_admins(
                pool,
                company.id,
                &ntype,
                &title,
                &msg,
                Some("document"),
                Some(d.id),
            )
            .await?;
            dispatched += 1;
        }
    }

    Ok(dispatched)
}
