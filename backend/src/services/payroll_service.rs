//! Read-side payroll-run management (summary, listing, items, groups). Run mutations
//! live in payroll_lifecycle_service (transitions) and this service (delete / PCB edit).

use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::audit::AuditLogWithUser;
use crate::models::payroll::{
    CreatePayrollGroupRequest, JournalLine, JournalPreview, MAX_MONEY_SEN, PayrollActionItem,
    PayrollGroup, PayrollItem, PayrollOverview, PayrollPeriodVariance, PayrollRun, PayrollSummary,
    PayslipBreakdown, UpdatePayrollGroupRequest,
};
use crate::repositories::reads::audit as audit_reads;
use crate::repositories::reads::payroll as payroll_reads;
use crate::repositories::reads::payroll_overview as overview_reads;
use crate::repositories::{
    claims, employees as employee_reads, overtime_applications, payroll_entries, payroll_groups,
    payroll_item_details, payroll_items, payroll_runs,
};
use crate::services::audit_service::{self, AuditRequestMeta};

/// Run header + per-employee payslip summaries.
pub async fn get_summary(pool: &PgPool, company_id: Uuid, id: Uuid) -> AppResult<PayrollSummary> {
    let run = payroll_runs::get_for_company(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    let items = payroll_reads::item_summaries_for_run(pool, id).await?;
    let calculation_snapshot = payroll_runs::get_calculation_snapshot(pool, id, company_id).await?;
    Ok(PayrollSummary {
        payroll_run: run,
        items,
        calculation_snapshot,
    })
}

/// One payslip with the stored lines behind each figure.
///
/// `NotFound` if the run is not in the company, so a run id alone cannot expose
/// another tenant's payslip — the same rule `list_items` applies.
pub async fn get_payslip_breakdown(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    employee_id: Uuid,
) -> AppResult<PayslipBreakdown> {
    if !payroll_runs::exists(pool, run_id, company_id).await? {
        return Err(AppError::NotFound("Payroll run not found".into()));
    }

    let item = payroll_items::get_for_employee(pool, run_id, employee_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll item not found".into()))?;
    let employee = employee_reads::name_and_number(pool, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let lines = payroll_item_details::list_for_item(pool, item.id).await?;

    Ok(PayslipBreakdown {
        employee_id,
        employee_name: employee.0,
        employee_number: employee.1,
        item,
        lines,
    })
}

pub async fn list_runs(pool: &PgPool, company_id: Uuid) -> AppResult<Vec<PayrollRun>> {
    payroll_runs::list_for_company(pool, company_id).await
}

pub async fn list_groups(pool: &PgPool, company_id: Uuid) -> AppResult<Vec<PayrollGroup>> {
    payroll_groups::list_active(pool, company_id).await
}

pub async fn list_groups_filtered(
    pool: &PgPool,
    company_id: Uuid,
    include_inactive: bool,
) -> AppResult<Vec<PayrollGroup>> {
    if include_inactive {
        payroll_groups::list_all(pool, company_id).await
    } else {
        payroll_groups::list_active(pool, company_id).await
    }
}

fn validate_group_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 100 {
        return Err(AppError::Validation(
            "Payroll group name must be 1 to 100 characters.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_day_of_month(day: i32, field: &str) -> AppResult<i32> {
    if !(1..=31).contains(&day) {
        return Err(AppError::Validation(format!(
            "{field} must be between 1 and 31."
        )));
    }
    Ok(day)
}

pub async fn create_group(
    pool: &PgPool,
    company_id: Uuid,
    req: CreatePayrollGroupRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollGroup> {
    let name = validate_group_name(&req.name)?;
    let cutoff_day = validate_day_of_month(req.cutoff_day, "Cutoff day")?;
    let payment_day = validate_day_of_month(req.payment_day, "Payment day")?;
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let mut tx = pool.begin().await?;
    if payroll_groups::name_exists_in_company(&mut *tx, company_id, &name, None).await? {
        return Err(AppError::Conflict(
            "A payroll group with this name already exists.".into(),
        ));
    }

    let created = payroll_groups::insert(
        &mut *tx,
        company_id,
        &name,
        description.as_deref(),
        cutoff_day,
        payment_day,
        actor_id,
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "payroll_group_created",
        "payroll_group",
        Some(created.id),
        None,
        Some(serde_json::json!({
            "name": created.name,
            "cutoff_day": created.cutoff_day,
            "payment_day": created.payment_day,
        })),
        Some("Created payroll group"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(created)
}

pub async fn update_group(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    req: UpdatePayrollGroupRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollGroup> {
    let mut tx = pool.begin().await?;
    let existing = payroll_groups::find_by_id_in_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll group not found".into()))?;

    let next_name = match req.name {
        Some(raw) => validate_group_name(&raw)?,
        None => existing.name.clone(),
    };
    if payroll_groups::name_exists_in_company(&mut *tx, company_id, &next_name, Some(id)).await? {
        return Err(AppError::Conflict(
            "A payroll group with this name already exists.".into(),
        ));
    }

    let next_cutoff = match req.cutoff_day {
        Some(d) => validate_day_of_month(d, "Cutoff day")?,
        None => existing.cutoff_day,
    };
    let next_payment = match req.payment_day {
        Some(d) => validate_day_of_month(d, "Payment day")?,
        None => existing.payment_day,
    };
    let currently_active = existing.is_active.unwrap_or(true);
    let next_active = req.is_active.unwrap_or(currently_active);

    if currently_active && !next_active {
        let active_count = payroll_groups::count_active(&mut *tx, company_id).await?;
        if active_count <= 1 {
            return Err(AppError::Validation(
                "At least one active payroll group must remain.".into(),
            ));
        }
    }

    let next_desc = if req.clear_description.unwrap_or(false) {
        None
    } else if let Some(ref d) = req.description {
        let trimmed = d.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    } else {
        existing.description.clone()
    };

    let updated = payroll_groups::update(
        &mut *tx,
        id,
        company_id,
        &next_name,
        next_desc.as_deref(),
        next_cutoff,
        next_payment,
        next_active,
        actor_id,
    )
    .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "payroll_group_updated",
        "payroll_group",
        Some(updated.id),
        Some(serde_json::json!({
            "name": existing.name,
            "cutoff_day": existing.cutoff_day,
            "payment_day": existing.payment_day,
            "is_active": existing.is_active,
        })),
        Some(serde_json::json!({
            "name": updated.name,
            "cutoff_day": updated.cutoff_day,
            "payment_day": updated.payment_day,
            "is_active": updated.is_active,
        })),
        Some("Updated payroll group"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

#[derive(Debug, serde::Serialize)]
pub struct DeletePayrollGroupOutcome {
    pub deleted: bool,
    pub deactivated: bool,
}

pub async fn delete_or_deactivate_group(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DeletePayrollGroupOutcome> {
    let mut tx = pool.begin().await?;
    let existing = payroll_groups::find_by_id_in_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll group not found".into()))?;

    if existing.is_active.unwrap_or(true) {
        let active_count = payroll_groups::count_active(&mut *tx, company_id).await?;
        if active_count <= 1 {
            return Err(AppError::Validation(
                "At least one active payroll group must remain.".into(),
            ));
        }
    }

    let referenced = payroll_groups::is_referenced(&mut *tx, id, company_id).await?;
    let (action, outcome) = if referenced {
        payroll_groups::deactivate(&mut *tx, id, company_id, actor_id).await?;
        (
            "payroll_group_deactivated",
            DeletePayrollGroupOutcome {
                deleted: false,
                deactivated: true,
            },
        )
    } else {
        payroll_groups::delete_unused(&mut *tx, id, company_id).await?;
        (
            "payroll_group_deleted",
            DeletePayrollGroupOutcome {
                deleted: true,
                deactivated: false,
            },
        )
    };

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        action,
        "payroll_group",
        Some(id),
        Some(serde_json::json!({ "name": existing.name })),
        None,
        Some(if outcome.deactivated {
            "Deactivated referenced payroll group"
        } else {
            "Deleted unused payroll group"
        }),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(outcome)
}

/// Payslip figures for a run. `NotFound` if the run is not in the company —
/// without this the run id alone would expose another tenant's payroll.
pub async fn list_items(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
) -> AppResult<Vec<PayrollItem>> {
    if !payroll_runs::exists(pool, run_id, company_id).await? {
        return Err(AppError::NotFound("Payroll run not found".into()));
    }
    payroll_items::list_for_run(pool, run_id).await
}

/// Audit-trail rows attributable to a payroll run (the run itself plus item
/// edits that reference it). `NotFound` if the run is not in the company.
pub async fn list_run_audit_logs(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    hide_privileged: bool,
) -> AppResult<Vec<AuditLogWithUser>> {
    if !payroll_runs::exists(pool, run_id, company_id).await? {
        return Err(AppError::NotFound("Payroll run not found".into()));
    }
    audit_reads::list_for_run(pool, company_id, run_id, hide_privileged).await
}

/// Hard-delete a non-locked run and revert its staged entries/claims, in one transaction.
pub async fn delete_run(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = payroll_runs::get_for_company(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    let mut tx = pool.begin().await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, existing.tax_year).await?;
    let run = payroll_runs::get_for_company_locked(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;

    if run.status == "processing" {
        return Err(AppError::BadRequest(
            "Payroll run is currently processing and cannot be deleted".into(),
        ));
    }

    if matches!(
        run.status.as_str(),
        "pending_approval" | "approved" | "paid" | "cancelled"
    ) || run.locked_at.is_some()
    {
        return Err(AppError::BadRequest(
            "Submitted, approved, paid, or cancelled payroll runs cannot be deleted".into(),
        ));
    }

    // A later committed run's stored ytd_* and PCB annualisation were computed
    // from this run's figures; deleting it would leave those describing a run
    // that no longer exists. Checked inside tx while holding the run row lock.
    if payroll_reads::run_has_later_committed_run(&mut *tx, company_id, id).await? {
        return Err(AppError::BadRequest(
            "A later payroll run already includes these employees; delete that run first".into(),
        ));
    }

    payroll_entries::revert_for_run(&mut *tx, id, company_id).await?;
    claims::revert_for_run(&mut *tx, id, company_id).await?;
    overtime_applications::revert_for_run(&mut *tx, id, company_id).await?;
    payroll_item_details::delete_for_run(&mut *tx, id).await?;
    payroll_items::delete_for_run(&mut *tx, id).await?;
    if !payroll_runs::delete_if_unlocked(&mut *tx, id, company_id).await? {
        return Err(AppError::BadRequest(
            "Payroll run was submitted or locked while being deleted".into(),
        ));
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "delete",
        "payroll_run",
        Some(id),
        Some(serde_json::to_value(&run).unwrap_or_default()),
        None,
        Some(&format!(
            "Deleted payroll run {} for {:02}/{}",
            id, run.period_month, run.period_year
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;

    Ok(())
}

/// Edit a single payslip's PCB while the run is still `processed`, recomputing the
/// item's deductions/net and the run totals in one locked transaction.
pub async fn update_item_pcb(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    employee_id: Uuid,
    pcb_amount: i64,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollSummary> {
    if !(0..=MAX_MONEY_SEN).contains(&pcb_amount) {
        return Err(AppError::BadRequest(format!(
            "PCB amount must be between 0 and {MAX_MONEY_SEN} sen"
        )));
    }

    let existing = payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    let mut tx = pool.begin().await?;
    if let Some(actor) = crate::repositories::users::get_by_id(&mut *tx, actor_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && crate::repositories::users::is_employee_owned_by_user(
            &mut *tx,
            actor_id,
            employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot modify PCB on your own payslip".into(),
        ));
    }
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, existing.tax_year).await?;

    let run_row = payroll_runs::get_status_locked(&mut *tx, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;

    if run_row.calculation_mode == "external_verified" {
        return Err(AppError::BadRequest(
            "PCB cannot be edited on an external-verified payroll run".into(),
        ));
    }
    if run_row.status != "processed" {
        return Err(AppError::BadRequest(
            "PCB can only be edited while the payroll run is processed and not yet approved".into(),
        ));
    }

    let has_later_run = payroll_reads::employee_has_later_run(
        &mut *tx,
        employee_id,
        company_id,
        run_id,
        run_row.tax_year,
        run_row.period_year,
        run_row.period_month,
    )
    .await?;

    if has_later_run {
        return Err(AppError::BadRequest(
            "PCB cannot be edited because a later payroll run already exists for this employee"
                .into(),
        ));
    }

    let current = payroll_items::get_pcb_fields_locked(&mut *tx, run_id, employee_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll item not found".into()))?;

    // Check ceiling BEFORE computing delta + total_deductions so i64::MAX never overflows.
    let max_pcb = current.net_salary.saturating_add(current.pcb_amount);
    if pcb_amount > max_pcb {
        return Err(AppError::BadRequest(format!(
            "PCB of {} sen would leave a negative net salary. The most this payslip can carry is {} sen.",
            pcb_amount, max_pcb
        )));
    }

    let old_pcb = current.pcb_amount;
    let delta = pcb_amount
        .checked_sub(old_pcb)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow in PCB delta".into()))?;
    let new_total_deductions = current.total_deductions.checked_add(delta).ok_or_else(|| {
        AppError::BadRequest("Payroll calculation overflow in total deductions".into())
    })?;
    let new_net_salary = current
        .net_salary
        .checked_sub(delta)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow in net salary".into()))?;
    let new_ytd_pcb = current
        .ytd_pcb
        .checked_add(delta)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow in YTD PCB".into()))?;
    let new_ytd_net = current.ytd_net.checked_sub(delta).ok_or_else(|| {
        AppError::BadRequest("Payroll calculation overflow in YTD net salary".into())
    })?;

    payroll_items::update_pcb(
        &mut *tx,
        run_id,
        employee_id,
        pcb_amount,
        new_total_deductions,
        new_net_salary,
        new_ytd_pcb,
        new_ytd_net,
    )
    .await?;

    // The stored breakdown is what the payslip PDF and the admin drawer render
    // from, so leaving it on the old PCB would make the lines stop summing to
    // `total_deductions` on a statutory-adjacent document. Same transaction and
    // the same `FOR UPDATE` lock the figures were read under.
    payroll_item_details::replace_pcb_line(&mut *tx, current.id, pcb_amount).await?;

    payroll_runs::bump_pcb_totals(&mut *tx, run_id, company_id, delta, actor_id).await?;

    // Write the item-edit audit trail inside the same transaction so maker-checker
    // enforcement in `approve` cannot miss a PCB edit via post-commit lag or failure.
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "update",
        "payroll_item",
        Some(run_id),
        Some(serde_json::json!({
            "payroll_run_id": run_id,
            "employee_id": employee_id,
            "pcb_amount": old_pcb
        })),
        Some(serde_json::json!({
            "payroll_run_id": run_id,
            "employee_id": employee_id,
            "pcb_amount": pcb_amount
        })),
        Some("Updated payroll item PCB amount"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;

    get_summary(pool, company_id, run_id).await
}

// ─── Payroll overview (operational dashboard) ───

/// `delta / base` as a percentage, `None` when the base is zero — a ratio to
/// zero reads as meaningful on a dashboard and is not.
fn pct_change(delta: i64, base: i64) -> Option<Decimal> {
    if base == 0 {
        return None;
    }
    Some((Decimal::from(delta) * Decimal::from(100) / Decimal::from(base)).round_dp(2))
}

/// Assemble the action queue: live data-quality flags plus lifecycle waits.
/// Each check is its own read-model query so the counts are SQL-true, and the
/// codes are shared with `PayrollDiagnostic` where the same condition also
/// blocks or warns inside a preview.
async fn build_action_queue(pool: &PgPool, company_id: Uuid) -> AppResult<Vec<PayrollActionItem>> {
    const SAMPLE: i64 = 5;
    let mut items = Vec::new();

    let awaiting = overview_reads::runs_awaiting_action(pool, company_id).await?;
    for status in ["processed", "pending_approval", "approved"] {
        let runs: Vec<_> = awaiting.iter().filter(|r| r.status == status).collect();
        if runs.is_empty() {
            continue;
        }
        let (code, message) = match status {
            "processed" => (
                "runs_awaiting_submission",
                "Calculated but not yet submitted for approval",
            ),
            "pending_approval" => ("runs_awaiting_approval", "Awaiting payroll approval"),
            _ => ("runs_awaiting_payment", "Approved but not yet marked paid"),
        };
        items.push(PayrollActionItem {
            code: code.into(),
            severity: "info".into(),
            count: runs.len() as i64,
            message: format!("{}: {}", message, runs[0].payroll_group_name),
            detail: Some(runs[0].payroll_group_name.clone()),
            link: runs.first().map(|r| format!("/payroll/{}", r.id)),
            employees: Vec::new(),
        });
    }

    let unprocessed = overview_reads::unprocessed_entry_count(pool, company_id).await?;
    if unprocessed > 0 {
        items.push(PayrollActionItem {
            code: "unprocessed_entries".into(),
            severity: "info".into(),
            count: unprocessed,
            message: "Staged payroll entries not yet consumed by a run".into(),
            detail: None,
            link: Some("/payroll/process".into()),
            employees: Vec::new(),
        });
    }

    // Data-quality flags: (read fn, diagnostic code, severity, message).
    // Codes match `PayrollDiagnostic.code` in payroll_engine where the same
    // condition exists there, so the UI can cross-link without prose matching.
    let flag_map = overview_reads::action_queue_employee_flags(pool, company_id, SAMPLE).await?;
    let checks: [(&str, &str, &str, &str); 5] = [
        (
            "missing_date_of_birth",
            "missing_date_of_birth",
            "blocking",
            "Active employees missing date of birth — statutory contributions cannot be rated",
        ),
        (
            "inactive_without_resignation_date",
            "inactive_without_resignation_date",
            "blocking",
            "Inactive employees with no resignation date — block processing until dated",
        ),
        (
            "missing_payroll_group",
            "missing_payroll_group",
            "warning",
            "Active employees not assigned to a payroll group — excluded from every run",
        ),
        (
            "missing_bank_account",
            "missing_bank_account",
            "warning",
            "Employees missing bank account details — cannot appear on a payment file",
        ),
        (
            "missing_statutory_ids",
            "missing_statutory_ids",
            "warning",
            "Employees missing EPF number or TIN — statutory filings will reject their rows",
        ),
    ];
    for (key, code, severity, message) in checks {
        let Some((count, employees)) = flag_map.get(key) else {
            continue;
        };
        let count = *count;
        let employees = employees.clone();
        if count == 0 {
            continue;
        }
        items.push(PayrollActionItem {
            code: code.into(),
            severity: severity.into(),
            count,
            message: message.into(),
            detail: None,
            link: Some("/employees".into()),
            employees,
        });
    }

    // Blocking first, then warnings, then informational waits.
    items.sort_by_key(|item| match item.severity.as_str() {
        "blocking" => 0,
        "warning" => 1,
        _ => 2,
    });
    Ok(items)
}

/// The operational payroll dashboard. Every figure is stored on committed runs
/// or read from live employee/approval records — nothing estimated.
pub async fn overview(pool: &PgPool, company_id: Uuid) -> AppResult<PayrollOverview> {
    // Newest-first; the trend is presented oldest-first.
    let mut periods = overview_reads::period_totals(pool, company_id).await?;
    let current_period = periods.first().cloned();
    let variance = match (periods.first(), periods.get(1)) {
        (Some(current), Some(previous)) => Some(PayrollPeriodVariance {
            period_year: current.period_year,
            period_month: current.period_month,
            previous_period_year: previous.period_year,
            previous_period_month: previous.period_month,
            gross_delta: current.total_gross - previous.total_gross,
            gross_change_pct: pct_change(
                current.total_gross - previous.total_gross,
                previous.total_gross,
            ),
            net_delta: current.total_net - previous.total_net,
            net_change_pct: pct_change(current.total_net - previous.total_net, previous.total_net),
            employer_cost_delta: current.total_employer_cost - previous.total_employer_cost,
            headcount_delta: current.employee_count - previous.employee_count,
        }),
        _ => None,
    };
    periods.truncate(12);
    periods.reverse();
    let trend = periods;

    let pipeline = overview_reads::status_counts(pool, company_id).await?;
    let departments = match &current_period {
        Some(period) => {
            overview_reads::department_totals_committed(
                pool,
                company_id,
                period.period_year,
                period.period_month,
            )
            .await?
        }
        None => Vec::new(),
    };
    let recent_runs = payroll_runs::list_recent_for_company(pool, company_id, 5).await?;
    let action_queue = build_action_queue(pool, company_id).await?;

    Ok(PayrollOverview {
        generated_at: OffsetDateTime::now_utc(),
        current_period,
        variance,
        pipeline,
        trend,
        departments,
        recent_runs,
        action_queue,
    })
}

// ─── Payment file export ───

/// CSV of net pay per employee for an approved/paid run — the file a finance
/// user transcribes or uploads to the bank. The account number travels only
/// inside the file; the audit row records that an export happened, never the
/// numbers themselves.
pub async fn export_payment_file(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    actor_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Vec<u8>> {
    let (bytes, _, _) = export_payment_file_with_format(
        pool,
        company_id,
        run_id,
        actor_user_id,
        None,
        None,
        audit_meta,
    )
    .await?;
    Ok(bytes)
}

pub async fn export_payment_file_with_format(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    actor_user_id: Uuid,
    format: Option<&str>,
    value_date: Option<time::Date>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<(Vec<u8>, &'static str, String)> {
    use crate::repositories::companies;
    use crate::services::csv_helpers::{neutralize_formula, sen_to_plain_rm};

    let fmt = format
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("csv")
        .to_ascii_lowercase();
    if !matches!(
        fmt.as_str(),
        "csv" | "maybank_m2e" | "cimb_bizchannel" | "public_bank" | "rhb_reflex" | "duitnow_bulk"
    ) {
        return Err(AppError::BadRequest(
            "Unsupported payment file format".into(),
        ));
    }

    let run = payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    if !matches!(run.status.as_str(), "approved" | "paid") {
        return Err(AppError::BadRequest(
            "Payment file is only available for approved or paid payroll runs".into(),
        ));
    }

    let company = companies::get(pool, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;
    let originator = company
        .bank_originator_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(company.registration_number.as_deref())
        .unwrap_or(&company.name);
    let pay_dt = value_date.unwrap_or(run.pay_date);
    let dd_mm_yyyy = format!(
        "{:02}/{:02}/{:04}",
        pay_dt.day(),
        pay_dt.month() as u8,
        pay_dt.year()
    );
    let dd_mm_yyyy_compact = format!(
        "{:02}{:02}{:04}",
        pay_dt.day(),
        pay_dt.month() as u8,
        pay_dt.year()
    );
    let pay_ref = if run.run_type == "regular" && run.run_sequence <= 1 {
        format!("PAYROLL {:02}/{}", run.period_month, run.period_year)
    } else {
        format!(
            "PAYROLL {:02}/{} {} #{}",
            run.period_month,
            run.period_year,
            run.run_type.to_ascii_uppercase(),
            run.run_sequence
        )
    };

    let rows = payroll_reads::payment_file_rows(pool, run_id).await?;
    let mut wtr = csv::Writer::from_writer(Vec::new());
    let id_doc = |row: &crate::models::payroll::PaymentFileRow| -> String {
        row.ic_number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                row.passport_number
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("")
            .to_string()
    };

    match fmt.as_str() {
        "maybank_m2e" => {
            wtr.write_record([
                "Originator Code",
                "Value Date (DD/MM/YYYY)",
                "Beneficiary Name",
                "Bank BIC",
                "Account Number",
                "Amount (RM)",
                "Payment Reference",
                "Beneficiary IC/Passport",
                "Email Advice",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for row in &rows {
                wtr.write_record([
                    neutralize_formula(originator),
                    dd_mm_yyyy.clone(),
                    neutralize_formula(&row.employee_name),
                    neutralize_formula(row.bank_bic.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_account_number.as_deref().unwrap_or("")),
                    sen_to_plain_rm(row.net_salary),
                    neutralize_formula(&pay_ref),
                    neutralize_formula(&id_doc(row)),
                    neutralize_formula(row.email.as_deref().unwrap_or("")),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        "cimb_bizchannel" => {
            wtr.write_record([
                "Record Type",
                "Originator ID",
                "Value Date",
                "Bank Code",
                "Account No",
                "Beneficiary Name",
                "Amount (RM)",
                "Reference",
                "Beneficiary ID",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            let total_net: i64 = rows.iter().map(|r| r.net_salary).sum();
            wtr.write_record([
                "01",
                &neutralize_formula(originator),
                &dd_mm_yyyy_compact,
                "",
                "",
                &neutralize_formula(&company.name),
                &sen_to_plain_rm(total_net),
                &neutralize_formula(&pay_ref),
                &rows.len().to_string(),
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for row in &rows {
                let bank_code = row
                    .bank_ibg_code
                    .as_deref()
                    .or(row.bank_bic.as_deref())
                    .unwrap_or("");
                wtr.write_record([
                    "02",
                    &neutralize_formula(originator),
                    &dd_mm_yyyy_compact,
                    &neutralize_formula(bank_code),
                    &neutralize_formula(row.bank_account_number.as_deref().unwrap_or("")),
                    &neutralize_formula(&row.employee_name),
                    &sen_to_plain_rm(row.net_salary),
                    &neutralize_formula(&pay_ref),
                    &neutralize_formula(&id_doc(row)),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
            wtr.write_record([
                "99",
                &neutralize_formula(originator),
                &dd_mm_yyyy_compact,
                "",
                "",
                "BATCH TOTAL",
                &sen_to_plain_rm(total_net),
                &rows.len().to_string(),
                "",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
        }
        "public_bank" => {
            wtr.write_record([
                "Originator Code",
                "Value Date",
                "Receiving Bank Code",
                "Account No",
                "Beneficiary Name",
                "Amount (RM)",
                "Recipient Reference",
                "IC / Passport",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for row in &rows {
                let bank_code = row
                    .bank_ibg_code
                    .as_deref()
                    .or(row.bank_bic.as_deref())
                    .unwrap_or("");
                wtr.write_record([
                    neutralize_formula(originator),
                    dd_mm_yyyy.clone(),
                    neutralize_formula(bank_code),
                    neutralize_formula(row.bank_account_number.as_deref().unwrap_or("")),
                    neutralize_formula(&row.employee_name),
                    sen_to_plain_rm(row.net_salary),
                    neutralize_formula(&pay_ref),
                    neutralize_formula(&id_doc(row)),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        "rhb_reflex" => {
            wtr.write_record([
                "Corporate Code",
                "Payment Date",
                "Beneficiary Bank BIC",
                "Account No",
                "Beneficiary Name",
                "Amount (RM)",
                "Reference",
                "Email",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for row in &rows {
                wtr.write_record([
                    neutralize_formula(originator),
                    pay_dt.to_string(),
                    neutralize_formula(row.bank_bic.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_account_number.as_deref().unwrap_or("")),
                    neutralize_formula(&row.employee_name),
                    sen_to_plain_rm(row.net_salary),
                    neutralize_formula(&pay_ref),
                    neutralize_formula(row.email.as_deref().unwrap_or("")),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        "duitnow_bulk" => {
            wtr.write_record([
                "Originator ID",
                "Value Date",
                "Recipient BIC",
                "Account Number",
                "Account Type",
                "Recipient Name",
                "ID Type",
                "ID Number",
                "Amount (MYR)",
                "Recipient Reference",
                "Email Advice",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for row in &rows {
                let has_ic = row
                    .ic_number
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|s| !s.is_empty());
                let id_type = if has_ic {
                    "NRIC"
                } else if row
                    .passport_number
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|s| !s.is_empty())
                {
                    "PASSPORT"
                } else {
                    ""
                };
                wtr.write_record([
                    neutralize_formula(originator),
                    pay_dt.to_string(),
                    neutralize_formula(row.bank_bic.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_account_number.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_account_type.as_deref().unwrap_or("savings")),
                    neutralize_formula(&row.employee_name),
                    id_type.to_string(),
                    neutralize_formula(&id_doc(row)),
                    sen_to_plain_rm(row.net_salary),
                    neutralize_formula(&pay_ref),
                    neutralize_formula(row.email.as_deref().unwrap_or("")),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        _ => {
            wtr.write_record([
                "Employee No",
                "Employee Name",
                "Bank",
                "Bank BIC",
                "IBG Code",
                "Account No",
                "Account Type",
                "Net Pay (RM)",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for row in &rows {
                wtr.write_record([
                    neutralize_formula(&row.employee_number),
                    neutralize_formula(&row.employee_name),
                    neutralize_formula(row.bank_name.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_bic.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_ibg_code.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_account_number.as_deref().unwrap_or("")),
                    neutralize_formula(row.bank_account_type.as_deref().unwrap_or("")),
                    sen_to_plain_rm(row.net_salary),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
    }
    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_user_id),
        "export_payment_file",
        "payroll_run",
        Some(run_id),
        None,
        Some(serde_json::json!({
            "period": format!("{:02}/{}", run.period_month, run.period_year),
            "format": fmt,
            "employee_count": rows.len(),
        })),
        Some(&format!(
            "Exported {} payment file for {:02}/{} ({} employees)",
            fmt,
            run.period_month,
            run.period_year,
            rows.len()
        )),
        audit_meta,
    )
    .await;

    let filename = match fmt.as_str() {
        "csv" => format!("payment-file-{run_id}.csv"),
        other => format!(
            "payment-{other}-{}-{:02}.csv",
            run.period_year, run.period_month
        ),
    };
    Ok((bytes, "text/csv; charset=utf-8", filename))
}

// ─── Journal preview ───

/// Balanced journal preview for an approved/paid run, computed from the run's
/// stored totals. Writes nothing; account codes are fixed defaults until a
/// configurable chart of accounts exists.
///
/// Shape: DR gross wages + employer statutory expenses (allocated by
/// department), CR each statutory payable and net salaries payable.
/// `total_gross - total_net` equals employee-side deductions by construction
/// of `payroll_items`, so the preview balances when the run's committed
/// figures are internally consistent.
pub async fn journal_preview(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
) -> AppResult<JournalPreview> {
    let run = payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    if !matches!(run.status.as_str(), "approved" | "paid") {
        return Err(AppError::BadRequest(
            "Journal preview is only available for approved or paid payroll runs".into(),
        ));
    }

    let (departments, component_gl_rows, journal_totals) = tokio::try_join!(
        payroll_reads::run_department_totals(pool, run_id),
        payroll_reads::run_component_gl_totals(pool, run_id),
        payroll_reads::run_journal_item_totals(pool, run_id),
    )?;
    let crate::models::payroll::RunJournalItemTotals {
        total_claims,
        total_ptptn,
        total_tabung_haji,
        total_other_deductions,
        total_unpaid_leave,
    } = journal_totals;

    let mut mapped_by_dept: std::collections::HashMap<Option<String>, i64> =
        std::collections::HashMap::new();
    for row in &component_gl_rows {
        *mapped_by_dept.entry(row.department.clone()).or_insert(0) += row.total_amount;
    }

    let mut lines: Vec<JournalLine> = Vec::new();
    let mut push = |side: &str,
                    code: &str,
                    name: &str,
                    department: Option<String>,
                    amount: i64,
                    memo: Option<String>| {
        if amount != 0 {
            lines.push(JournalLine {
                side: side.into(),
                account_code: code.into(),
                account_name: name.into(),
                department,
                amount,
                memo,
            });
        }
    };
    macro_rules! debit {
        ($code:expr, $name:expr, $dept:expr, $amount:expr, $memo:expr $(,)?) => {
            push("debit", $code, $name, $dept, $amount, $memo)
        };
    }
    macro_rules! credit {
        ($code:expr, $name:expr, $amount:expr, $memo:expr $(,)?) => {
            push("credit", $code, $name, None, $amount, $memo)
        };
    }

    let mut used_component_accounts = false;
    for dept in &departments {
        let dept_label = dept
            .department
            .clone()
            .unwrap_or_else(|| "Unallocated".into());
        let mapped_amt = mapped_by_dept.get(&dept.department).copied().unwrap_or(0);
        if mapped_amt > 0 && mapped_amt <= dept.total_gross {
            used_component_accounts = true;
            let residual = dept.total_gross - mapped_amt;
            debit!(
                "5000",
                "Salaries & wages",
                Some(dept_label.clone()),
                residual,
                Some(format!(
                    "{} employees (unmapped residual)",
                    dept.employee_count
                )),
            );
            for row in component_gl_rows
                .iter()
                .filter(|r| r.department == dept.department && r.total_amount != 0)
            {
                debit!(
                    &row.gl_account_code,
                    &row.component_name,
                    Some(dept_label.clone()),
                    row.total_amount,
                    Some("Pay component GL account".into()),
                );
            }
        } else {
            debit!(
                "5000",
                "Salaries & wages",
                Some(dept_label),
                dept.total_gross,
                Some(format!("{} employees", dept.employee_count)),
            );
        }
    }
    debit!(
        "5040",
        "Staff claims reimbursement",
        None,
        total_claims,
        None
    );
    debit!(
        "5010",
        "Employer EPF expense",
        None,
        run.total_epf_employer,
        None
    );
    debit!(
        "5020",
        "Employer SOCSO expense",
        None,
        run.total_socso_employer,
        None
    );
    debit!(
        "5030",
        "Employer EIS expense",
        None,
        run.total_eis_employer,
        None
    );
    let hrdf_levy_total =
        crate::services::statutory_export_service::run_hrdf_levy_total(pool, company_id, run_id)
            .await?;
    debit!(
        "5035",
        "Employer HRD Corp levy expense",
        None,
        hrdf_levy_total,
        None
    );

    let epf_payable = run
        .total_epf_employee
        .checked_add(run.total_epf_employer)
        .ok_or_else(|| AppError::Internal("Journal EPF payable overflow".into()))?;
    credit!(
        "2100",
        "EPF payable",
        epf_payable,
        Some("Employee + employer portions".into())
    );
    let socso_payable = run
        .total_socso_employee
        .checked_add(run.total_socso_employer)
        .ok_or_else(|| AppError::Internal("Journal SOCSO payable overflow".into()))?;
    credit!("2110", "SOCSO payable", socso_payable, None);
    credit!(
        "2115",
        "LINDUNG 24 JAM (SKBBK) payable",
        run.total_lindung_24h_employee,
        None
    );
    let eis_payable = run
        .total_eis_employee
        .checked_add(run.total_eis_employer)
        .ok_or_else(|| AppError::Internal("Journal EIS payable overflow".into()))?;
    credit!("2120", "EIS payable", eis_payable, None);
    credit!("2130", "PCB (MTD) payable", run.total_pcb, None);
    credit!("2135", "CP38 tax arrears payable", run.total_cp38, None);
    credit!("2138", "HRD Corp levy payable", hrdf_levy_total, None);
    credit!("2140", "Zakat payable", run.total_zakat, None);
    credit!("2150", "PTPTN payable", total_ptptn, None);
    credit!("2160", "Tabung Haji payable", total_tabung_haji, None);
    credit!(
        "2170",
        "Loan & other deductions payable",
        total_other_deductions,
        None
    );
    credit!(
        "5001",
        "Unpaid leave wage recovery",
        total_unpaid_leave,
        None
    );
    credit!("2200", "Net salaries payable", run.total_net, None);

    let total_debits: i64 = lines
        .iter()
        .filter(|l| l.side == "debit")
        .try_fold(0i64, |acc, l| acc.checked_add(l.amount))
        .ok_or_else(|| AppError::Internal("Journal debit total overflow".into()))?;
    let total_credits: i64 = lines
        .iter()
        .filter(|l| l.side == "credit")
        .try_fold(0i64, |acc, l| acc.checked_add(l.amount))
        .ok_or_else(|| AppError::Internal("Journal credit total overflow".into()))?;

    Ok(JournalPreview {
        payroll_run_id: run_id,
        period_year: run.period_year,
        period_month: run.period_month,
        lines,
        total_debits,
        total_credits,
        balanced: total_debits == total_credits && !total_debits.is_zero(),
        notes: vec![
            if used_component_accounts {
                "Mapped pay components use their configured GL account code; remaining wages post to default account 5000".into()
            } else {
                "Account codes use default chart mappings until pay component GL codes are configured".into()
            },
            "Non-statutory employee deductions (loans, advances, claims offsets) are netted inside net salaries payable".into(),
            "Posting is manual: export to your accounting system; nothing is written to a live ledger".into(),
        ],
    })
}

pub async fn export_gl(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    actor_user_id: Uuid,
    format: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<(Vec<u8>, &'static str, String)> {
    use crate::services::csv_helpers::{neutralize_formula, sen_to_plain_rm};

    let fmt = format
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("csv")
        .to_ascii_lowercase();
    if !matches!(
        fmt.as_str(),
        "csv" | "autocount" | "sql_accounting" | "xero"
    ) {
        return Err(AppError::BadRequest("Unsupported GL export format".into()));
    }

    let run = payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    let preview = journal_preview(pool, company_id, run_id).await?;
    let doc_no = if run.run_type == "regular" && run.run_sequence <= 1 {
        format!("PAY-{}-{:02}", run.period_year, run.period_month)
    } else {
        format!(
            "PAY-{}-{:02}-{}-{}",
            run.period_year,
            run.period_month,
            run.run_type.to_ascii_uppercase(),
            run.run_sequence
        )
    };
    let doc_date = run.pay_date.to_string();
    let doc_date_dmy = format!(
        "{:02}/{:02}/{:04}",
        run.pay_date.day(),
        run.pay_date.month() as u8,
        run.pay_date.year()
    );
    let narration = format!(
        "Payroll Journal {:02}/{}",
        run.period_month, run.period_year
    );

    let mut wtr = csv::Writer::from_writer(Vec::new());
    match fmt.as_str() {
        "autocount" => {
            wtr.write_record([
                "DocNo",
                "DocDate",
                "Description",
                "AccNo",
                "ProjNo",
                "Dr",
                "Cr",
                "LineDesc",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for line in &preview.lines {
                let (dr, cr) = if line.side == "debit" {
                    (sen_to_plain_rm(line.amount), "0.00".to_string())
                } else {
                    ("0.00".to_string(), sen_to_plain_rm(line.amount))
                };
                wtr.write_record([
                    doc_no.as_str(),
                    doc_date_dmy.as_str(),
                    &neutralize_formula(&narration),
                    &neutralize_formula(&line.account_code),
                    &neutralize_formula(line.department.as_deref().unwrap_or("")),
                    &dr,
                    &cr,
                    &neutralize_formula(line.memo.as_deref().unwrap_or(&line.account_name)),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        "sql_accounting" => {
            wtr.write_record([
                "DOCNO",
                "DOCDATE",
                "DESCRIPTION",
                "CODE",
                "PROJECT",
                "LOCALDR",
                "LOCALCR",
                "DESCRIPTION2",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for line in &preview.lines {
                let (dr, cr) = if line.side == "debit" {
                    (sen_to_plain_rm(line.amount), "0.00".to_string())
                } else {
                    ("0.00".to_string(), sen_to_plain_rm(line.amount))
                };
                wtr.write_record([
                    doc_no.as_str(),
                    doc_date_dmy.as_str(),
                    &neutralize_formula(&narration),
                    &neutralize_formula(&line.account_code),
                    &neutralize_formula(line.department.as_deref().unwrap_or("")),
                    &dr,
                    &cr,
                    &neutralize_formula(&line.account_name),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        "xero" => {
            wtr.write_record([
                "*Narration",
                "*Date",
                "Description",
                "*AccountCode",
                "*TaxRate",
                "*Amount",
                "TrackingName1",
                "TrackingOption1",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for line in &preview.lines {
                let signed = if line.side == "debit" {
                    line.amount
                } else {
                    -line.amount
                };
                let tracking_name = if line.department.is_some() {
                    "Department"
                } else {
                    ""
                };
                wtr.write_record([
                    &neutralize_formula(&narration),
                    &doc_date,
                    &neutralize_formula(line.memo.as_deref().unwrap_or(&line.account_name)),
                    &neutralize_formula(&line.account_code),
                    "No Tax",
                    &sen_to_plain_rm(signed),
                    tracking_name,
                    &neutralize_formula(line.department.as_deref().unwrap_or("")),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
        _ => {
            wtr.write_record([
                "Date",
                "Reference",
                "Account Code",
                "Account Name",
                "Department",
                "Debit (RM)",
                "Credit (RM)",
                "Memo",
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            for line in &preview.lines {
                let (dr, cr) = if line.side == "debit" {
                    (sen_to_plain_rm(line.amount), "0.00".to_string())
                } else {
                    ("0.00".to_string(), sen_to_plain_rm(line.amount))
                };
                wtr.write_record([
                    doc_date.as_str(),
                    doc_no.as_str(),
                    &neutralize_formula(&line.account_code),
                    &neutralize_formula(&line.account_name),
                    &neutralize_formula(line.department.as_deref().unwrap_or("")),
                    &dr,
                    &cr,
                    &neutralize_formula(line.memo.as_deref().unwrap_or("")),
                ])
                .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
            }
        }
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_user_id),
        "export_gl",
        "payroll_run",
        Some(run_id),
        None,
        Some(serde_json::json!({
            "period": format!("{:02}/{}", run.period_month, run.period_year),
            "format": fmt,
            "line_count": preview.lines.len(),
        })),
        Some(&format!(
            "Exported {} GL journal for {:02}/{}",
            fmt, run.period_month, run.period_year
        )),
        audit_meta,
    )
    .await;

    let filename = format!(
        "payroll-gl-{fmt}-{}-{:02}.csv",
        run.period_year, run.period_month
    );
    Ok((bytes, "text/csv; charset=utf-8", filename))
}
