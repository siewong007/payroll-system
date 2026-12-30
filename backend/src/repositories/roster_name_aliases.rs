//! Roster nicknames remembered per company for Duty Roster imports.

use std::collections::HashMap;

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;

pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<HashMap<String, Uuid>> {
    let rows = sqlx::query!(
        "SELECT alias, employee_id FROM roster_name_aliases WHERE company_id = $1",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.alias, row.employee_id))
        .collect())
}

pub async fn upsert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    alias: &str,
    employee_id: Uuid,
    actor: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO roster_name_aliases (company_id, alias, employee_id, created_by)
           SELECT $1, $2, e.id, $4
           FROM employees e
           WHERE e.id = $3 AND e.company_id = $1
           ON CONFLICT (company_id, alias)
           DO UPDATE SET employee_id = EXCLUDED.employee_id, updated_at = now()"#,
        company_id,
        alias,
        employee_id,
        actor,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Dates on which a processed or in-progress payroll run already paid the employee.
pub async fn payroll_locked_dates(
    executor: impl Executor<'_, Database = Postgres>,
    employee_ids: &[Uuid],
    dates: &[time::Date],
) -> AppResult<Vec<(Uuid, time::Date)>> {
    let rows = sqlx::query!(
        r#"SELECT e.id AS "employee_id!", d AS "date!"
           FROM unnest($1::uuid[]) AS e(id)
           CROSS JOIN unnest($2::date[]) AS d
           WHERE public.attendance_period_locked(e.id, d)"#,
        employee_ids,
        dates,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.employee_id, row.date))
        .collect())
}
