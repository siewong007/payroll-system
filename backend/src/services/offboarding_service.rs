//! Final settlement calculator (prorated final pay + EA 1955 s.60I leave encashment)
//! and draft payroll entry staging for offboarding employees.

use rust_decimal::Decimal;
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::datetime;
use crate::core::error::{AppError, AppResult};
use crate::models::employee::{
    FinalSettlementChecklist, FinalSettlementPreview, StageFinalSettlementResponse,
};
use crate::models::payroll::checked_round_sen;
use crate::repositories::payroll_entries;
use crate::repositories::reads::offboarding as offboarding_reads;
use crate::services::audit_service::{self, AuditRequestMeta};

pub async fn preview_final_settlement(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    override_date: Option<Date>,
    hide_archived: bool,
) -> AppResult<FinalSettlementPreview> {
    let emp = offboarding_reads::get_employee_offboarding_row(
        pool,
        company_id,
        employee_id,
        hide_archived,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;

    let resignation_date = override_date.or(emp.date_resigned).ok_or_else(|| {
        AppError::Validation(
            "Set a resignation date on the employee record or supply resignation_date to preview final settlement."
                .into(),
        )
    })?;
    if resignation_date < emp.date_joined {
        return Err(AppError::Validation(
            "Resignation date cannot be before date joined.".into(),
        ));
    }

    let year = resignation_date.year();
    let month_u32 = datetime::month_num(resignation_date);
    let month = month_u32 as i32;
    let month_start = datetime::ymd(year, month_u32, 1)
        .ok_or_else(|| AppError::Internal("Invalid settlement month start".into()))?;
    let next_month_start = if month_u32 == 12 {
        datetime::ymd(year + 1, 1, 1)
    } else {
        datetime::ymd(year, month_u32 + 1, 1)
    }
    .ok_or_else(|| AppError::Internal("Invalid settlement month end".into()))?;

    let days_in_final_month = (next_month_start - month_start).whole_days().max(1);
    let worked_from = month_start.max(emp.date_joined);
    let worked_days_in_final_month =
        ((resignation_date - worked_from).whole_days() + 1).clamp(0, days_in_final_month);

    let prorated_salary_sen = checked_round_sen(
        Decimal::from(emp.basic_salary) * Decimal::from(worked_days_in_final_month)
            / Decimal::from(days_in_final_month),
    )?;

    let (
        unused_annual_leave_days,
        (pending_earnings_sen, pending_deductions_sen, encashment_already_staged),
        (has_open_attendance_session, active_device_count),
    ) = tokio::try_join!(
        offboarding_reads::annual_leave_remaining_days(pool, company_id, employee_id, year),
        offboarding_reads::pending_period_entry_totals(pool, company_id, employee_id, year, month),
        offboarding_reads::open_attendance_and_devices(pool, company_id, employee_id),
    )?;

    let daily_orp_sen = checked_round_sen(Decimal::from(emp.basic_salary) / Decimal::from(26))?;
    let leave_encashment_sen = if unused_annual_leave_days > Decimal::ZERO {
        checked_round_sen(unused_annual_leave_days * Decimal::from(daily_orp_sen))?
    } else {
        0
    };

    let estimated_gross_settlement_sen = prorated_salary_sen
        .saturating_add(leave_encashment_sen)
        .saturating_add(pending_earnings_sen)
        .saturating_sub(pending_deductions_sen);

    Ok(FinalSettlementPreview {
        employee_id: emp.id,
        employee_number: emp.employee_number,
        full_name: emp.full_name,
        date_joined: emp.date_joined,
        resignation_date,
        is_what_if: override_date.is_some() && Some(resignation_date) != emp.date_resigned,
        basic_salary_sen: emp.basic_salary,
        worked_days_in_final_month,
        days_in_final_month,
        prorated_salary_sen,
        unused_annual_leave_days,
        daily_orp_sen,
        leave_encashment_sen,
        pending_earnings_sen,
        pending_deductions_sen,
        estimated_gross_settlement_sen,
        checklist: FinalSettlementChecklist {
            has_resignation_date: emp.date_resigned.is_some(),
            cp22a_ready: emp.date_resigned.is_some(),
            has_open_attendance_session,
            active_device_count,
            is_archived: emp.archived_at.is_some(),
            encashment_already_staged,
        },
    })
}

pub async fn stage_leave_encashment(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    actor_id: Uuid,
    hide_archived: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<StageFinalSettlementResponse> {
    let emp = offboarding_reads::get_employee_offboarding_row(
        pool,
        company_id,
        employee_id,
        hide_archived,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;

    let resignation_date = emp.date_resigned.ok_or_else(|| {
        AppError::Validation(
            "Save a resignation date on the employee record before staging final settlement entries."
                .into(),
        )
    })?;

    crate::services::payroll_entry_service::ensure_not_self_payroll_entry(
        pool,
        actor_id,
        employee_id,
        company_id,
    )
    .await?;

    let preview =
        preview_final_settlement(pool, company_id, employee_id, None, hide_archived).await?;
    if preview.checklist.encashment_already_staged {
        return Err(AppError::Conflict(
            "Leave encashment is already staged for this employee's final pay period.".into(),
        ));
    }
    if preview.leave_encashment_sen <= 0 {
        return Err(AppError::Validation(
            "No unused annual leave balance is available to encash.".into(),
        ));
    }

    let period_year = resignation_date.year();
    let period_month = datetime::month_num(resignation_date) as i32;
    let desc = format!(
        "Annual leave encashment on cessation ({} day(s))",
        preview.unused_annual_leave_days.normalize()
    );

    let mut tx = pool.begin().await?;
    offboarding_reads::lock_employee_row(&mut *tx, company_id, employee_id).await?;
    let (_, _, already_staged) = offboarding_reads::pending_period_entry_totals(
        &mut *tx,
        company_id,
        employee_id,
        period_year,
        period_month,
    )
    .await?;
    if already_staged {
        return Err(AppError::Conflict(
            "Leave encashment is already staged for this employee's final pay period.".into(),
        ));
    }
    let entry = payroll_entries::insert(
        &mut *tx,
        employee_id,
        company_id,
        period_year,
        period_month,
        "earning",
        "leave_encashment",
        &desc,
        preview.leave_encashment_sen,
        Some(preview.unused_annual_leave_days),
        Some(preview.daily_orp_sen),
        Some(true),
        actor_id,
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "stage_leave_encashment",
        "payroll_entry",
        Some(entry.id),
        None,
        Some(serde_json::json!({
            "employee_id": employee_id,
            "period_year": period_year,
            "period_month": period_month,
            "unused_days": preview.unused_annual_leave_days.to_string(),
            "amount_sen": preview.leave_encashment_sen,
        })),
        Some("Staged annual leave encashment for offboarding employee"),
        audit_meta,
    )
    .await?;
    tx.commit().await?;

    Ok(StageFinalSettlementResponse {
        entry_id: entry.id,
        amount_sen: preview.leave_encashment_sen,
        unused_annual_leave_days: preview.unused_annual_leave_days,
        period_year,
        period_month,
    })
}
