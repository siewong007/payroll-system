//! Final settlement calculator (prorated final pay + EA 1955 s.60I leave encashment)
//! and draft payroll entry staging for offboarding employees.

use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::datetime;
use crate::core::error::{AppError, AppResult};
use crate::models::employee::{
    FinalSettlementChecklist, FinalSettlementPreview, StageFinalSettlementResponse,
};
use crate::models::payroll::checked_round_sen;
use crate::repositories::reads::offboarding as offboarding_reads;
use crate::repositories::{leave_balances, pay_components, payroll_entries, payroll_runs};
use crate::services::audit_service::{self, AuditRequestMeta};

/// EA 1955 s.60E(3A): completed full months of service within the employee's
/// active period of the final calendar year.
pub fn completed_months_in_final_year(date_joined: Date, resignation_date: Date, year: i32) -> i32 {
    let Some(jan1) = datetime::ymd(year, 1, 1) else {
        return 0;
    };
    let start = jan1.max(date_joined);
    if resignation_date < start {
        return 0;
    }
    let end_excl = resignation_date.next_day().unwrap_or(resignation_date);
    let mut months = (end_excl.year() - start.year()) * 12
        + (datetime::month_num(end_excl) as i32 - datetime::month_num(start) as i32);
    if end_excl.day() < start.day() {
        months -= 1;
    }
    months.clamp(0, 12)
}

/// EA 1955 s.60E(3A) pro-ration of annual leave entitlement upon termination/resignation.
pub fn prorate_annual_leave_s60e(
    entitled_days: Decimal,
    date_joined: Date,
    resignation_date: Date,
    year: i32,
) -> Decimal {
    prorate_annual_leave_s60e_with_mode(entitled_days, date_joined, resignation_date, year, true)
}

/// EA 1955 s.60E(3A) pro-ration of annual leave entitlement upon termination/resignation,
/// honouring the leave type's `prorate_mid_year` setting.
pub fn prorate_annual_leave_s60e_with_mode(
    entitled_days: Decimal,
    date_joined: Date,
    resignation_date: Date,
    year: i32,
    prorate_mid_year: bool,
) -> Decimal {
    if entitled_days <= Decimal::ZERO || resignation_date.year() < year {
        return Decimal::ZERO;
    }
    if resignation_date.year() > year {
        return entitled_days;
    }
    let completed_months = completed_months_in_final_year(date_joined, resignation_date, year);
    let active_months_in_year = if !prorate_mid_year || date_joined.year() < year {
        12
    } else if date_joined.year() == year {
        (12 - datetime::month_num(date_joined) as i32 + 1).max(1)
    } else {
        12
    };
    let raw =
        entitled_days * Decimal::from(completed_months) / Decimal::from(active_months_in_year);
    raw.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .min(entitled_days)
        .max(Decimal::ZERO)
}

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
        (entitled_days, available_carried_forward, taken_days, pending_days, prorate_mid_year),
        (
            pending_earnings_sen,
            pending_deductions_sen,
            encashment_already_staged,
            staged_encashment_sen,
        ),
        (has_open_attendance_session, active_device_count),
    ) = tokio::try_join!(
        offboarding_reads::annual_leave_balance_snapshot(
            pool,
            company_id,
            employee_id,
            year,
            resignation_date
        ),
        offboarding_reads::pending_period_entry_totals(pool, company_id, employee_id, year, month),
        offboarding_reads::open_attendance_and_devices(pool, company_id, employee_id),
    )?;

    let earned_annual_leave_days = prorate_annual_leave_s60e_with_mode(
        entitled_days,
        emp.date_joined,
        resignation_date,
        year,
        prorate_mid_year,
    );
    let unused_annual_leave_days =
        (earned_annual_leave_days + available_carried_forward - taken_days - pending_days)
            .max(Decimal::ZERO);

    let daily_orp_sen = checked_round_sen(Decimal::from(emp.basic_salary) / Decimal::from(26))?;
    let leave_encashment_sen = if unused_annual_leave_days > Decimal::ZERO {
        checked_round_sen(unused_annual_leave_days * Decimal::from(daily_orp_sen))?
    } else {
        0
    };

    let estimated_gross_settlement_sen = prorated_salary_sen
        .saturating_add(leave_encashment_sen)
        .saturating_add(staged_encashment_sen)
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
        earned_annual_leave_days,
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

    if emp.date_resigned.is_none() {
        return Err(AppError::Validation(
            "Save a resignation date on the employee record before staging final settlement entries."
                .into(),
        ));
    }

    crate::services::payroll_entry_service::ensure_not_self_payroll_entry(
        pool,
        actor_id,
        employee_id,
        company_id,
    )
    .await?;

    let mut tx = pool.begin().await?;
    offboarding_reads::lock_employee_row(&mut *tx, company_id, employee_id).await?;
    let emp = offboarding_reads::get_employee_offboarding_row(
        &mut *tx,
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
    if resignation_date < emp.date_joined {
        return Err(AppError::Validation(
            "Resignation date cannot be before date joined.".into(),
        ));
    }
    let period_year = resignation_date.year();
    let period_month = datetime::month_num(resignation_date) as i32;

    if payroll_runs::has_committed_for_employee_period(
        &mut *tx,
        company_id,
        employee_id,
        emp.payroll_group_id,
        period_year,
        period_month,
    )
    .await?
    {
        return Err(AppError::Conflict(
            "Cannot stage leave encashment: payroll for the employee's final pay period is already approved or paid."
                .into(),
        ));
    }
    let (_, _, already_staged, _) = offboarding_reads::pending_period_entry_totals(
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

    let (entitled_days, available_carried_forward, taken_days, pending_days, prorate_mid_year) =
        offboarding_reads::annual_leave_balance_snapshot(
            &mut *tx,
            company_id,
            employee_id,
            period_year,
            resignation_date,
        )
        .await?;
    let earned_annual_leave_days = prorate_annual_leave_s60e_with_mode(
        entitled_days,
        emp.date_joined,
        resignation_date,
        period_year,
        prorate_mid_year,
    );
    let unused_annual_leave_days =
        (earned_annual_leave_days + available_carried_forward - taken_days - pending_days)
            .max(Decimal::ZERO);
    let daily_orp_sen = checked_round_sen(Decimal::from(emp.basic_salary) / Decimal::from(26))?;
    let leave_encashment_sen = if unused_annual_leave_days > Decimal::ZERO {
        checked_round_sen(unused_annual_leave_days * Decimal::from(daily_orp_sen))?
    } else {
        0
    };
    if leave_encashment_sen <= 0 {
        return Err(AppError::Validation(
            "No unused annual leave balance is available to encash.".into(),
        ));
    }
    let desc = format!(
        "Annual leave encashment on cessation ({} day(s))",
        unused_annual_leave_days.normalize()
    );

    let encashment_component =
        pay_components::get_by_code_for_company(&mut *tx, company_id, "LEAVE_ENCASHMENT").await?;
    let entry = payroll_entries::insert(
        &mut *tx,
        employee_id,
        company_id,
        period_year,
        period_month,
        "earning",
        "leave_encashment",
        &desc,
        leave_encashment_sen,
        Some(unused_annual_leave_days),
        Some(daily_orp_sen),
        Some(true),
        encashment_component.map(|pc| pc.id),
        actor_id,
    )
    .await?;
    leave_balances::deduct_annual_leave_for_encashment(
        &mut *tx,
        company_id,
        employee_id,
        period_year,
        unused_annual_leave_days,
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
            "unused_days": unused_annual_leave_days.to_string(),
            "amount_sen": leave_encashment_sen,
        })),
        Some("Staged annual leave encashment for offboarding employee"),
        audit_meta,
    )
    .await?;
    tx.commit().await?;

    Ok(StageFinalSettlementResponse {
        entry_id: entry.id,
        amount_sen: leave_encashment_sen,
        unused_annual_leave_days,
        period_year,
        period_month,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn d(y: i32, m: u32, day: u32) -> Date {
        datetime::ymd(y, m, day).unwrap()
    }

    #[test]
    fn prorates_annual_leave_per_ea1955_s60e_3a() {
        // Full 12 completed months -> full entitlement
        assert_eq!(
            prorate_annual_leave_s60e(dec!(14), d(2020, 1, 1), d(2026, 12, 31), 2026),
            dec!(14)
        );
        // 10 completed months (Jan 1 .. Nov 15): 14 * 10 / 12 = 11.67 -> 12
        assert_eq!(
            prorate_annual_leave_s60e(dec!(14), d(2020, 1, 1), d(2026, 11, 15), 2026),
            dec!(12)
        );
        // Mid-year joiner Jul 1 -> Dec 15 (5 completed months out of 6 active months): 4 * 5 / 6 = 3.33 -> 3
        assert_eq!(
            prorate_annual_leave_s60e(dec!(4), d(2026, 7, 1), d(2026, 12, 15), 2026),
            dec!(3)
        );
        // Boundary < 0.5 rounds down: 14 * 1 / 12 = 1.17 -> 1; 10 * 5 / 12 = 4.17 -> 4; exact 0.5 rounds up
        assert_eq!(
            prorate_annual_leave_s60e(dec!(9), d(2020, 1, 1), d(2026, 6, 30), 2026),
            dec!(5) // 9 * 6 / 12 = 4.5 -> 5 per s.60E(1) proviso
        );
    }
}
