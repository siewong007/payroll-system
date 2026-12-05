//! Read queries supporting offboarding & final-settlement calculation.

use rust_decimal::Decimal;
use sqlx::{Executor, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::AppResult;

#[derive(Debug, sqlx::FromRow)]
pub struct OffboardingEmployeeRow {
    pub id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub date_joined: Date,
    pub date_resigned: Option<Date>,
    pub archived_at: Option<OffsetDateTime>,
    pub basic_salary: i64,
}

pub async fn get_employee_offboarding_row(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    hide_archived: bool,
) -> AppResult<Option<OffboardingEmployeeRow>> {
    let row = sqlx::query_as!(
        OffboardingEmployeeRow,
        r#"SELECT id, employee_number, full_name, date_joined, date_resigned, archived_at, basic_salary
           FROM employees
           WHERE id = $1
             AND company_id = $2
             AND deleted_at IS NULL
             AND ($3::bool IS NOT TRUE OR archived_at IS NULL)"#,
        employee_id,
        company_id,
        hide_archived,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn annual_leave_remaining_days(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    year: i32,
) -> AppResult<Decimal> {
    let remaining = sqlx::query_scalar!(
        r#"SELECT COALESCE(
               SUM(GREATEST(lb.entitled_days + lb.carried_forward - lb.taken_days - lb.pending_days, 0)),
               0
           ) AS "remaining!"
           FROM leave_balances lb
           JOIN leave_types lt ON lt.id = lb.leave_type_id
           WHERE lt.company_id = $1
             AND lb.employee_id = $2
             AND lb.year = $3
             AND lt.name ILIKE 'Annual%'"#,
        company_id,
        employee_id,
        year,
    )
    .fetch_one(executor)
    .await?;
    Ok(remaining)
}

pub async fn pending_period_entry_totals(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    period_year: i32,
    period_month: i32,
) -> AppResult<(i64, i64, bool)> {
    let row = sqlx::query!(
        r#"SELECT
               COALESCE(
                   SUM(amount) FILTER (
                       WHERE category = 'earning'
                         AND is_processed = FALSE
                         AND item_type <> 'leave_encashment'
                   ),
                   0
               )::bigint AS "earnings!",
               COALESCE(
                   SUM(amount) FILTER (WHERE category = 'deduction' AND is_processed = FALSE),
                   0
               )::bigint AS "deductions!",
               COALESCE(BOOL_OR(item_type = 'leave_encashment'), FALSE) AS "has_encashment!"
           FROM payroll_entries
           WHERE company_id = $1
             AND employee_id = $2
             AND period_year = $3
             AND period_month = $4"#,
        company_id,
        employee_id,
        period_year,
        period_month,
    )
    .fetch_one(executor)
    .await?;
    Ok((row.earnings, row.deductions, row.has_encashment))
}

pub async fn lock_employee_row(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "SELECT id FROM employees WHERE id = $1 AND company_id = $2 FOR UPDATE",
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(())
}

pub async fn open_attendance_and_devices(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<(bool, i64)> {
    let row = sqlx::query!(
        r#"SELECT
               EXISTS(
                   SELECT 1 FROM attendance_records
                   WHERE company_id = $1
                     AND employee_id = $2
                     AND check_out_at IS NULL
                     AND status::text <> 'absent'
               ) AS "has_open!",
               (
                   SELECT COUNT(*)::bigint FROM employee_attendance_devices
                   WHERE company_id = $1
                     AND employee_id = $2
                     AND status = 'approved'
               ) AS "active_devices!""#,
        company_id,
        employee_id,
    )
    .fetch_one(executor)
    .await?;
    Ok((row.has_open, row.active_devices))
}
