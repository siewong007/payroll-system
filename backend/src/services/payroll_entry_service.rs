use std::collections::{BTreeMap, BTreeSet, HashSet};

use rust_decimal::Decimal;
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::{datetime, timezone};
use crate::models::payroll::{
    ApplyAttendanceStagingRequest, ApplyAttendanceStagingResponse, AttendanceStagingCandidate,
    CreatePayrollEntryRequest, PayrollEntry, PayrollEntryWithEmployee, UpdatePayrollEntryRequest,
    checked_round_sen,
};
use crate::repositories::reads::{attendance as attendance_reads, payroll as payroll_reads};
use crate::repositories::{companies, employees, pay_components, payroll_entries};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::{attendance_service, calendar_service};

#[allow(clippy::too_many_arguments)]
fn validate_payroll_entry(
    period_year: i32,
    period_month: i32,
    category: &str,
    item_type: &str,
    description: &str,
    amount: i64,
    quantity: Option<Decimal>,
    rate: Option<i64>,
) -> AppResult<()> {
    if !(1..=12).contains(&period_month) {
        return Err(AppError::BadRequest("Payroll month must be 1-12".into()));
    }

    if !(1900..=3000).contains(&period_year) {
        return Err(AppError::BadRequest("Payroll year is invalid".into()));
    }

    if !["earning", "deduction"].contains(&category) {
        return Err(AppError::BadRequest(
            "Category must be earning or deduction".into(),
        ));
    }

    let normalized_type = item_type.trim().to_ascii_lowercase();
    if normalized_type.is_empty() {
        return Err(AppError::BadRequest("Item type is required".into()));
    }
    if matches!(
        normalized_type.as_str(),
        "overtime"
            | "claim_reimbursement"
            | "unpaid_leave"
            | "attendance_unpaid_absence"
            | "pcb"
            | "epf"
            | "socso"
            | "eis"
            | "lindung_24h"
            | "cp38"
            | "basic_salary"
            | "net_salary"
    ) {
        return Err(AppError::BadRequest(format!(
            "Item type '{normalized_type}' is managed automatically by the system and cannot be created manually"
        )));
    }

    if description.trim().is_empty() {
        return Err(AppError::BadRequest("Description is required".into()));
    }

    if amount <= 0 || amount > crate::models::payroll::MAX_MONEY_SEN {
        return Err(AppError::BadRequest(format!(
            "Amount must be between 1 and {} sen",
            crate::models::payroll::MAX_MONEY_SEN
        )));
    }

    if let Some(qty) = quantity {
        let max_qty = Decimal::new(99_999_999, 2); // 999_999.99
        if qty <= Decimal::ZERO || qty > max_qty {
            return Err(AppError::BadRequest(
                "Quantity must be greater than 0 and at most 999,999.99".into(),
            ));
        }
    }

    if let Some(r) = rate
        && !(0..=crate::models::payroll::MAX_MONEY_SEN).contains(&r)
    {
        return Err(AppError::BadRequest(format!(
            "Rate must be between 0 and {} sen",
            crate::models::payroll::MAX_MONEY_SEN
        )));
    }

    Ok(())
}

fn ensure_entry_is_manual(entry: &PayrollEntry) -> AppResult<()> {
    let normalized_type = entry.item_type.trim().to_ascii_lowercase();
    if entry.overtime_application_id.is_some()
        || entry.leave_request_id.is_some()
        || matches!(
            normalized_type.as_str(),
            "overtime" | "claim_reimbursement" | "unpaid_leave" | "leave_encashment"
        )
    {
        return Err(AppError::BadRequest(
            "Approval-linked payroll entries are managed by their source request and cannot be edited or deleted directly"
                .into(),
        ));
    }
    Ok(())
}

pub(crate) async fn ensure_not_self_payroll_entry(
    pool: &PgPool,
    actor_id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    if let Some(actor) = crate::repositories::users::get_by_id(pool, actor_id).await?
        && !actor.roles.iter().any(|r| r == "super_admin")
        && crate::repositories::users::is_employee_owned_by_user(
            pool,
            actor_id,
            employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot create or modify payroll entries for your own employee record".into(),
        ));
    }
    Ok(())
}

async fn ensure_employee_in_company(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<()> {
    if !employees::exists_in_company(pool, employee_id, company_id).await? {
        return Err(AppError::NotFound(
            "Employee not found in the active company".into(),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn list_entries(
    pool: &PgPool,
    company_id: Uuid,
    period_year: Option<i32>,
    period_month: Option<i32>,
    employee_id: Option<Uuid>,
    item_type: Option<&str>,
    include_processed: bool,
) -> AppResult<Vec<PayrollEntryWithEmployee>> {
    payroll_reads::entries_with_employee(
        pool,
        company_id,
        period_year,
        period_month,
        employee_id,
        item_type,
        include_processed,
    )
    .await
}

pub async fn create_entry(
    pool: &PgPool,
    company_id: Uuid,
    req: CreatePayrollEntryRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollEntry> {
    let (category, item_type, is_taxable) = if let Some(pc_id) = req.pay_component_id {
        let component = pay_components::get_for_company(pool, pc_id, company_id)
            .await?
            .ok_or_else(|| {
                AppError::NotFound("Pay component not found in the active company".into())
            })?;
        if !component.is_active {
            return Err(AppError::Validation(
                "Selected pay component is inactive".into(),
            ));
        }
        (
            component.category,
            component.item_type,
            req.is_taxable.or(Some(component.subject_to_pcb)),
        )
    } else {
        (req.category, req.item_type, req.is_taxable)
    };

    validate_payroll_entry(
        req.period_year,
        req.period_month,
        &category,
        &item_type,
        &req.description,
        req.amount,
        req.quantity,
        req.rate,
    )?;
    ensure_employee_in_company(pool, company_id, req.employee_id).await?;
    ensure_not_self_payroll_entry(pool, actor_id, req.employee_id, company_id).await?;

    let normalized_type = item_type.trim().to_ascii_lowercase();
    let entry = payroll_entries::insert(
        pool,
        req.employee_id,
        company_id,
        req.period_year,
        req.period_month,
        category.trim(),
        &normalized_type,
        req.description.trim(),
        req.amount,
        req.quantity,
        req.rate,
        is_taxable,
        req.pay_component_id,
        actor_id,
    )
    .await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        "payroll_entry",
        Some(entry.id),
        None,
        Some(serde_json::to_value(&entry).unwrap_or_default()),
        Some("Created payroll adjustment entry"),
        audit_meta,
    )
    .await;

    Ok(entry)
}

pub async fn update_entry(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    req: UpdatePayrollEntryRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollEntry> {
    let current = payroll_entries::get_unprocessed(pool, id, company_id)
        .await?
        .ok_or_else(|| {
            AppError::BadRequest("Payroll entry not found or already processed".into())
        })?;
    ensure_entry_is_manual(&current)?;
    ensure_not_self_payroll_entry(pool, actor_id, current.employee_id, company_id).await?;

    let employee_id = req.employee_id.unwrap_or(current.employee_id);
    let period_year = req.period_year.unwrap_or(current.period_year);
    let period_month = req.period_month.unwrap_or(current.period_month);
    let pay_component_id = if req.clear_pay_component == Some(true) {
        None
    } else {
        req.pay_component_id.or(current.pay_component_id)
    };

    let (category, item_type, is_taxable) = if let Some(pc_id) = pay_component_id {
        let component = pay_components::get_for_company(pool, pc_id, company_id)
            .await?
            .ok_or_else(|| {
                AppError::NotFound("Pay component not found in the active company".into())
            })?;
        if !component.is_active && current.pay_component_id != Some(pc_id) {
            return Err(AppError::Validation(
                "Selected pay component is inactive".into(),
            ));
        }
        let taxable = if current.pay_component_id != Some(pc_id) {
            req.is_taxable.or(Some(component.subject_to_pcb))
        } else {
            req.is_taxable
        };
        (component.category, component.item_type, taxable)
    } else {
        (
            req.category.unwrap_or_else(|| current.category.clone()),
            req.item_type.unwrap_or_else(|| current.item_type.clone()),
            req.is_taxable,
        )
    };

    let description = req
        .description
        .unwrap_or_else(|| current.description.clone());
    let amount = req.amount.unwrap_or(current.amount);
    let quantity = if req.clear_quantity == Some(true) {
        None
    } else {
        req.quantity.or(current.quantity)
    };
    let rate = if req.clear_rate == Some(true) {
        None
    } else {
        req.rate.or(current.rate)
    };

    validate_payroll_entry(
        period_year,
        period_month,
        &category,
        &item_type,
        &description,
        amount,
        quantity,
        rate,
    )?;
    ensure_employee_in_company(pool, company_id, employee_id).await?;
    ensure_not_self_payroll_entry(pool, actor_id, current.employee_id, company_id).await?;
    if employee_id != current.employee_id {
        ensure_not_self_payroll_entry(pool, actor_id, employee_id, company_id).await?;
    }

    let normalized_type = item_type.trim().to_ascii_lowercase();
    let updated = payroll_entries::update(
        pool,
        id,
        company_id,
        employee_id,
        period_year,
        period_month,
        category.trim(),
        &normalized_type,
        description.trim(),
        amount,
        quantity,
        rate,
        is_taxable,
        pay_component_id,
        actor_id,
    )
    .await?
    .ok_or_else(|| AppError::Conflict("Payroll entry was already processed".into()))?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update",
        "payroll_entry",
        Some(id),
        Some(serde_json::to_value(&current).unwrap_or_default()),
        Some(serde_json::to_value(&updated).unwrap_or_default()),
        Some("Updated payroll adjustment entry"),
        audit_meta,
    )
    .await;

    Ok(updated)
}

pub async fn delete_entry(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let current = payroll_entries::get_unprocessed(pool, id, company_id)
        .await?
        .ok_or_else(|| {
            AppError::BadRequest("Payroll entry not found or already processed".into())
        })?;
    ensure_entry_is_manual(&current)?;
    ensure_not_self_payroll_entry(pool, actor_id, current.employee_id, company_id).await?;

    let deleted = payroll_entries::delete_unprocessed(pool, id, company_id).await?;
    if deleted == 0 {
        return Err(AppError::Conflict(
            "Payroll entry was already processed".into(),
        ));
    }

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        "payroll_entry",
        Some(id),
        Some(serde_json::to_value(&current).unwrap_or_default()),
        None,
        Some("Deleted payroll adjustment entry"),
        audit_meta,
    )
    .await;

    Ok(())
}

fn period_bounds(year: i32, month: i32) -> AppResult<(Date, Date)> {
    if !(1..=12).contains(&month) {
        return Err(AppError::BadRequest("Payroll month must be 1-12".into()));
    }
    if !(1900..=3000).contains(&year) {
        return Err(AppError::BadRequest("Payroll year is invalid".into()));
    }
    let m = month as u32;
    let start = datetime::ymd(year, m, 1)
        .ok_or_else(|| AppError::BadRequest("Payroll year is invalid".into()))?;
    let end = if m == 12 {
        datetime::ymd(year + 1, 1, 1)
    } else {
        datetime::ymd(year, m + 1, 1)
    }
    .ok_or_else(|| AppError::BadRequest("Payroll year is invalid".into()))?;
    Ok((start, end))
}

pub async fn preview_attendance_staging(
    pool: &PgPool,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
) -> AppResult<Vec<AttendanceStagingCandidate>> {
    let (start, end) = period_bounds(period_year, period_month)?;
    let tz_name = attendance_service::get_company_timezone(pool, company_id).await;
    let parsed_tz = timezone::parse(&tz_name).unwrap_or_else(timezone::default_zone);
    let start_utc = timezone::local_midnight_utc(start, &parsed_tz);
    let end_utc = timezone::local_midnight_utc(end, &parsed_tz);

    let (rows, staged_ids, configured_divisor) = tokio::try_join!(
        attendance_reads::absent_records_without_leave(
            pool, company_id, start_utc, end_utc, &tz_name
        ),
        payroll_entries::staged_attendance_absence_employee_ids(
            pool,
            company_id,
            period_year,
            period_month,
        ),
        companies::get_unpaid_leave_divisor(pool, company_id),
    )?;

    let divisor = match configured_divisor {
        Some(d) => d.max(1),
        None => calendar_service::get_working_days_in_month(
            pool,
            company_id,
            period_year,
            period_month as u32,
        )
        .await?
        .max(1),
    };
    let staged_set: HashSet<Uuid> = staged_ids.into_iter().collect();

    struct Bucket {
        employee_number: String,
        full_name: String,
        department: Option<String>,
        basic_salary: i64,
        dates: BTreeSet<Date>,
    }
    let mut grouped: BTreeMap<Uuid, Bucket> = BTreeMap::new();
    for r in rows {
        if r.absent_date < start || r.absent_date >= end {
            continue;
        }
        grouped
            .entry(r.employee_id)
            .or_insert_with(|| Bucket {
                employee_number: r.employee_number,
                full_name: r.full_name,
                department: r.department,
                basic_salary: r.basic_salary,
                dates: BTreeSet::new(),
            })
            .dates
            .insert(r.absent_date);
    }

    let mut out = Vec::with_capacity(grouped.len());
    for (employee_id, bucket) in grouped {
        let absent_dates: Vec<Date> = bucket.dates.into_iter().collect();
        let absent_days = absent_dates.len() as i32;
        if absent_days <= 0 {
            continue;
        }
        let daily_rate_sen =
            checked_round_sen(Decimal::from(bucket.basic_salary) / Decimal::from(divisor))?;
        let suggested_deduction_sen = checked_round_sen(
            Decimal::from(bucket.basic_salary) * Decimal::from(absent_days)
                / Decimal::from(divisor),
        )?;
        out.push(AttendanceStagingCandidate {
            employee_id,
            employee_number: bucket.employee_number,
            full_name: bucket.full_name,
            department: bucket.department,
            basic_salary_sen: bucket.basic_salary,
            absent_dates,
            absent_days,
            daily_rate_sen,
            suggested_deduction_sen,
            already_staged: staged_set.contains(&employee_id),
        });
    }
    out.sort_by(|a, b| {
        a.already_staged
            .cmp(&b.already_staged)
            .then_with(|| a.full_name.cmp(&b.full_name))
    });
    Ok(out)
}

pub async fn apply_attendance_staging(
    pool: &PgPool,
    company_id: Uuid,
    req: ApplyAttendanceStagingRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ApplyAttendanceStagingResponse> {
    let selected: Vec<Uuid> = {
        let mut seen = HashSet::new();
        req.employee_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect()
    };
    if selected.is_empty() || selected.len() > 200 {
        return Err(AppError::Validation(
            "Select between 1 and 200 employees to stage.".into(),
        ));
    }

    let candidates =
        preview_attendance_staging(pool, company_id, req.period_year, req.period_month).await?;
    let by_id: BTreeMap<Uuid, AttendanceStagingCandidate> =
        candidates.into_iter().map(|c| (c.employee_id, c)).collect();

    for employee_id in &selected {
        ensure_not_self_payroll_entry(pool, actor_id, *employee_id, company_id).await?;
    }

    let mut tx = pool.begin().await?;
    employees::lock_many_for_update(&mut *tx, &selected, company_id).await?;
    let already_staged_set: HashSet<Uuid> =
        payroll_entries::staged_attendance_absence_employee_ids(
            &mut *tx,
            company_id,
            req.period_year,
            req.period_month,
        )
        .await?
        .into_iter()
        .collect();

    let mut staged_count = 0usize;
    let mut skipped_count = 0usize;
    let mut total_deduction_sen = 0i64;

    for employee_id in &selected {
        let Some(c) = by_id.get(employee_id) else {
            skipped_count += 1;
            continue;
        };
        if already_staged_set.contains(employee_id)
            || c.already_staged
            || c.absent_days <= 0
            || c.suggested_deduction_sen <= 0
        {
            skipped_count += 1;
            continue;
        }
        let desc = format!(
            "Unpaid absence ({:04}-{:02}): {} day(s)",
            req.period_year, req.period_month, c.absent_days
        );
        payroll_entries::insert(
            &mut *tx,
            *employee_id,
            company_id,
            req.period_year,
            req.period_month,
            "deduction",
            "attendance_unpaid_absence",
            &desc,
            c.suggested_deduction_sen,
            Some(Decimal::from(c.absent_days)),
            Some(c.daily_rate_sen),
            Some(false),
            None,
            actor_id,
        )
        .await?;
        staged_count += 1;
        total_deduction_sen += c.suggested_deduction_sen;
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "stage_attendance_absences",
        "payroll_entry",
        None,
        None,
        Some(serde_json::json!({
            "period_year": req.period_year,
            "period_month": req.period_month,
            "staged_count": staged_count,
            "skipped_count": skipped_count,
            "total_deduction_sen": total_deduction_sen,
        })),
        Some("Staged unpaid absence deductions from attendance records"),
        audit_meta,
    )
    .await?;
    tx.commit().await?;

    Ok(ApplyAttendanceStagingResponse {
        staged_count,
        skipped_count,
        total_deduction_sen,
    })
}

#[cfg(test)]
mod tests {
    use super::validate_payroll_entry;
    use crate::core::error::AppError;

    #[test]
    fn accepts_valid_entries_at_period_boundaries() {
        for (year, month, category) in [(1900, 1, "earning"), (3000, 12, "deduction")] {
            assert!(
                validate_payroll_entry(
                    year,
                    month,
                    category,
                    "bonus",
                    "Annual bonus",
                    1,
                    None,
                    None
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn rejects_invalid_period_and_category() {
        for (year, month, category) in [
            (1899, 1, "earning"),
            (3001, 1, "earning"),
            (2026, 0, "earning"),
            (2026, 13, "earning"),
            (2026, 7, "reimbursement"),
        ] {
            assert!(matches!(
                validate_payroll_entry(
                    year,
                    month,
                    category,
                    "bonus",
                    "Annual bonus",
                    100,
                    None,
                    None
                ),
                Err(AppError::BadRequest(_))
            ));
        }
    }

    #[test]
    fn rejects_blank_labels_and_non_positive_amounts() {
        for (item_type, description, amount) in [
            (" ", "Annual bonus", 100),
            ("bonus", "\t", 100),
            ("bonus", "Annual bonus", 0),
            ("bonus", "Annual bonus", -1),
            ("unpaid_leave", "Fake unpaid leave", 100),
        ] {
            assert!(matches!(
                validate_payroll_entry(
                    2026,
                    7,
                    "earning",
                    item_type,
                    description,
                    amount,
                    None,
                    None
                ),
                Err(AppError::BadRequest(_))
            ));
        }
    }
}
