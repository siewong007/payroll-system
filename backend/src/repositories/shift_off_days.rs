//! One-date shift offs. A row covers that date only.

use chrono::NaiveDate;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;

pub async fn dates_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    dates: &[NaiveDate],
) -> AppResult<Vec<NaiveDate>> {
    let rows = sqlx::query_scalar!(
        r#"SELECT work_date AS "work_date!"
           FROM employee_shift_off_days
           WHERE employee_id = $1 AND work_date = ANY($2)"#,
        employee_id,
        dates,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Active employees in this company among `employee_ids`, in id order.
pub async fn matching_employees(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> AppResult<Vec<Uuid>> {
    let rows = sqlx::query_scalar!(
        r#"SELECT id AS "id!"
           FROM employees
           WHERE company_id = $1
             AND id = ANY($2)
             AND is_active = TRUE
             AND deleted_at IS NULL
             AND archived_at IS NULL
           ORDER BY id"#,
        company_id,
        employee_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn insert_many(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    work_date: NaiveDate,
    created_by: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query!(
        r#"INSERT INTO employee_shift_off_days (company_id, employee_id, work_date, created_by)
           SELECT $1, e.id, $3, $4
           FROM employees e
           WHERE e.company_id = $1
             AND e.id = ANY($2)
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
           ON CONFLICT (employee_id, work_date) DO NOTHING"#,
        company_id,
        employee_ids,
        work_date,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn delete_many(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    work_date: NaiveDate,
) -> AppResult<u64> {
    let result = sqlx::query!(
        r#"DELETE FROM employee_shift_off_days
           WHERE company_id = $1 AND work_date = $2 AND employee_id = ANY($3)"#,
        company_id,
        work_date,
        employee_ids,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}
