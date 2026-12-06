//! One-date shift offs. A row covers that date only.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;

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
    work_date: Date,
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
    work_date: Date,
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

pub async fn insert_pairs_batch(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    work_dates: &[Date],
    created_by: Uuid,
) -> AppResult<u64> {
    if employee_ids.is_empty() {
        return Ok(0);
    }
    let result = sqlx::query!(
        r#"INSERT INTO employee_shift_off_days (company_id, employee_id, work_date, created_by)
           SELECT $1, p.emp_id, p.work_date, $4
           FROM UNNEST($2::uuid[], $3::date[]) AS p(emp_id, work_date)
           JOIN employees e ON e.id = p.emp_id
           WHERE e.company_id = $1
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
           ON CONFLICT (employee_id, work_date) DO NOTHING"#,
        company_id,
        employee_ids,
        work_dates,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn delete_pairs_batch(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    work_dates: &[Date],
) -> AppResult<u64> {
    if employee_ids.is_empty() {
        return Ok(0);
    }
    let result = sqlx::query!(
        r#"DELETE FROM employee_shift_off_days o
           USING UNNEST($2::uuid[], $3::date[]) AS p(emp_id, work_date)
           WHERE o.company_id = $1
             AND o.employee_id = p.emp_id
             AND o.work_date = p.work_date"#,
        company_id,
        employee_ids,
        work_dates,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}
