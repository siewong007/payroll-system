//! Data access for the `salary_history` table.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::approval::PendingSalaryChange;
use crate::models::employee::SalaryHistory;

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    old_salary: i64,
    new_salary: i64,
    effective_date: Date,
    change_type: &str,
    reason: Option<&str>,
    notes: Option<&str>,
    created_by: Uuid,
) -> AppResult<()> {
    insert_with_approval_status(
        executor,
        id,
        employee_id,
        company_id,
        old_salary,
        new_salary,
        effective_date,
        change_type,
        reason,
        notes,
        "approved",
        created_by,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_with_approval_status(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    old_salary: i64,
    new_salary: i64,
    effective_date: Date,
    change_type: &str,
    reason: Option<&str>,
    notes: Option<&str>,
    approval_status: &str,
    created_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO salary_history
            (id, employee_id, company_id, old_salary, new_salary, effective_date, reason, change_type, notes, approval_status, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)"#,
        id,
        employee_id,
        company_id,
        old_salary,
        new_salary,
        effective_date,
        reason,
        change_type,
        notes,
        approval_status,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Record the initial salary for a bulk-imported employee (old_salary 0,
/// effective on their join date).
//
// NOTE: the `VALUES` line keeps its original indentation for byte-exact cache match.
pub async fn insert_bulk_import_initial(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    new_salary: i64,
    effective_date: Date,
    created_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO salary_history (id, employee_id, company_id, old_salary, new_salary, effective_date, reason, change_type, created_by)
                    VALUES ($1, $2, $3, 0, $4, $5, 'Initial salary (bulk import)', 'new_hire', $6)"#,
        id,
        employee_id,
        company_id,
        new_salary,
        effective_date,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn list_by_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<SalaryHistory>> {
    // Columns are listed explicitly rather than `SELECT *` so that the tenant
    // anchor added in 1009 stays out of `SalaryHistory` and off the
    // `GET /employees/:id/salary-history` payload.
    let history = sqlx::query_as!(
        SalaryHistory,
        r#"SELECT id, employee_id, old_salary, new_salary, effective_date, reason,
               change_type, notes, approved_by, approved_at,
               approval_status, rejected_by, rejected_at, review_notes,
               created_at, created_by
           FROM salary_history
           WHERE employee_id = $1 AND company_id = $2
           ORDER BY effective_date DESC, created_at DESC"#,
        employee_id,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(history)
}

pub async fn list_pending_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PendingSalaryChange>> {
    let rows = sqlx::query_as!(
        PendingSalaryChange,
        r#"SELECT sh.id, sh.employee_id, e.full_name AS employee_name, e.employee_number,
               e.department, sh.old_salary, sh.new_salary, sh.effective_date,
               sh.change_type, sh.reason, sh.notes, sh.approval_status,
               sh.created_by, u.full_name AS "created_by_name?",
               sh.created_at
           FROM salary_history sh
           JOIN employees e ON e.id = sh.employee_id AND e.deleted_at IS NULL AND e.archived_at IS NULL
           LEFT JOIN users u ON u.id = sh.created_by
           WHERE sh.company_id = $1 AND sh.approval_status = 'pending'
           ORDER BY sh.created_at DESC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn get_pending_locked(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<SalaryHistory>> {
    let row = sqlx::query_as!(
        SalaryHistory,
        r#"SELECT id, employee_id, old_salary, new_salary, effective_date, reason,
               change_type, notes, approved_by, approved_at,
               approval_status, rejected_by, rejected_at, review_notes,
               created_at, created_by
           FROM salary_history
           WHERE id = $1 AND company_id = $2 AND approval_status = 'pending'
           FOR UPDATE"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn mark_approved(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    reviewer_id: Uuid,
    review_notes: Option<&str>,
) -> AppResult<Option<SalaryHistory>> {
    let row = sqlx::query_as!(
        SalaryHistory,
        r#"UPDATE salary_history
           SET approval_status = 'approved',
               approved_by = $3,
               approved_at = NOW(),
               review_notes = $4
           WHERE id = $1 AND company_id = $2 AND approval_status = 'pending'
           RETURNING id, employee_id, old_salary, new_salary, effective_date, reason,
               change_type, notes, approved_by, approved_at,
               approval_status, rejected_by, rejected_at, review_notes,
               created_at, created_by"#,
        id,
        company_id,
        reviewer_id,
        review_notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn mark_rejected(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    reviewer_id: Uuid,
    review_notes: Option<&str>,
) -> AppResult<Option<SalaryHistory>> {
    let row = sqlx::query_as!(
        SalaryHistory,
        r#"UPDATE salary_history
           SET approval_status = 'rejected',
               rejected_by = $3,
               rejected_at = NOW(),
               review_notes = $4
           WHERE id = $1 AND company_id = $2 AND approval_status = 'pending'
           RETURNING id, employee_id, old_salary, new_salary, effective_date, reason,
               change_type, notes, approved_by, approved_at,
               approval_status, rejected_by, rejected_at, review_notes,
               created_at, created_by"#,
        id,
        company_id,
        reviewer_id,
        review_notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
