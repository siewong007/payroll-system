//! Data access for the `payroll_entries` table (staged variable earnings/deductions).

use rust_decimal::Decimal;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::payroll::PayrollEntry;

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
    category: &str,
    item_type: &str,
    description: &str,
    amount: i64,
    quantity: Option<Decimal>,
    rate: Option<i64>,
    is_taxable: Option<bool>,
    pay_component_id: Option<Uuid>,
    created_by: Uuid,
) -> AppResult<PayrollEntry> {
    let entry = sqlx::query_as!(
        PayrollEntry,
        r#"INSERT INTO payroll_entries
            (employee_id, company_id, period_year, period_month, category, item_type,
             description, amount, quantity, rate, is_taxable, pay_component_id, created_by, editor_ids)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, COALESCE($11, TRUE), $12, $13, ARRAY[$13]::uuid[])
        RETURNING *"#,
        employee_id,
        company_id,
        period_year,
        period_month,
        category,
        item_type,
        description,
        amount,
        quantity,
        rate,
        is_taxable,
        pay_component_id,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(entry)
}

/// An unprocessed entry for a company, by id (returns `None` if missing or already processed).
pub async fn get_unprocessed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<PayrollEntry>> {
    let entry = sqlx::query_as!(
        PayrollEntry,
        "SELECT * FROM payroll_entries WHERE id = $1 AND company_id = $2 AND is_processed = FALSE",
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(entry)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    period_year: i32,
    period_month: i32,
    category: &str,
    item_type: &str,
    description: &str,
    amount: i64,
    quantity: Option<Decimal>,
    rate: Option<i64>,
    is_taxable: Option<bool>,
    pay_component_id: Option<Uuid>,
    updated_by: Uuid,
) -> AppResult<Option<PayrollEntry>> {
    let updated = sqlx::query_as!(
        PayrollEntry,
        r#"UPDATE payroll_entries
        SET employee_id = $3,
            period_year = $4,
            period_month = $5,
            category = $6,
            item_type = $7,
            description = $8,
            amount = $9,
            quantity = $10,
            rate = $11,
            is_taxable = COALESCE($12, is_taxable),
            pay_component_id = $13,
            updated_by = $14,
            editor_ids = CASE
                WHEN $14 = ANY(editor_ids) THEN editor_ids
                ELSE array_append(editor_ids, $14)
            END,
            updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND is_processed = FALSE
        RETURNING *"#,
        id,
        company_id,
        employee_id,
        period_year,
        period_month,
        category,
        item_type,
        description,
        amount,
        quantity,
        rate,
        is_taxable,
        pay_component_id,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(updated)
}

pub async fn delete_unprocessed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM payroll_entries WHERE id = $1 AND company_id = $2 AND is_processed = FALSE",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Mark the exact staged entries that fed a payslip as processed, attaching the run id.
pub async fn mark_processed(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    entry_ids: &[Uuid],
) -> AppResult<u64> {
    if entry_ids.is_empty() {
        return Ok(0);
    }
    let res = sqlx::query!(
        r#"UPDATE payroll_entries SET is_processed = TRUE, payroll_run_id = $1, updated_at = NOW()
        WHERE id = ANY($2) AND is_processed = FALSE"#,
        run_id,
        entry_ids,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Retire staged overtime entries linked to the approved `overtime_applications`
/// paid by `run_id` so they can never be orphaned or cancelled independently.
pub async fn mark_processed_for_overtime_ids(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    overtime_ids: &[Uuid],
) -> AppResult<u64> {
    if overtime_ids.is_empty() {
        return Ok(0);
    }
    let res = sqlx::query!(
        r#"UPDATE payroll_entries
           SET is_processed = TRUE, payroll_run_id = $1, updated_at = NOW()
           WHERE overtime_application_id = ANY($2)
             AND is_processed = FALSE"#,
        run_id,
        overtime_ids,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Whether `actor_user_id` created or edited any manual staged `payroll_entries`
/// consumed by `run_id` (excludes system-generated overtime/unpaid-leave/claim markers).
pub async fn actor_authored_manual_entries_for_run(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    run_id: Uuid,
    actor_user_id: Uuid,
) -> AppResult<bool> {
    let authored = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM payroll_entries
            WHERE company_id = $1
              AND payroll_run_id = $2
              AND overtime_application_id IS NULL
              AND leave_request_id IS NULL
              AND item_type NOT IN ('overtime', 'unpaid_leave', 'claim_reimbursement')
              AND (created_by = $3 OR updated_by = $3 OR $3 = ANY(editor_ids))
        ) AS "authored!""#,
        company_id,
        run_id,
        actor_user_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(authored)
}

/// Revert a run's staged entries back to unprocessed (used when deleting/cancelling/reversing a run)
/// without overwriting original authorship (`updated_by` / `editor_ids`).
pub async fn revert_for_run(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE payroll_entries
        SET is_processed = FALSE, payroll_run_id = NULL, updated_at = NOW()
        WHERE payroll_run_id = $1 AND company_id = $2"#,
        run_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

// ─── Unpaid-leave deduction entries (staged on leave approval) ───

/// Whether a *processed* unpaid-leave deduction matching `description` already
/// exists for an employee (blocks cancelling already-paid leave).
//
// NOTE: indentation matches the byte-exact SQL in the offline `.sqlx` cache
// (this query was originally nested several blocks deep).
pub async fn exists_processed_unpaid_leave(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    leave_request_id: Uuid,
    description: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
                    SELECT 1 FROM payroll_entries
                    WHERE employee_id = $1
                      AND company_id = $2
                      AND item_type = 'unpaid_leave'
                      AND (leave_request_id = $3 OR (leave_request_id IS NULL AND description LIKE $4))
                      AND is_processed = TRUE
                ) AS "exists!""#,
        employee_id,
        company_id,
        leave_request_id,
        description,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Delete the *unprocessed* unpaid-leave deduction linked to `leave_request_id` (or matching legacy `description`).
pub async fn delete_unprocessed_unpaid_leave(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    leave_request_id: Uuid,
    description: &str,
) -> AppResult<u64> {
    let res = sqlx::query!(
        r#"DELETE FROM payroll_entries
                WHERE employee_id = $1
                  AND company_id = $2
                  AND item_type = 'unpaid_leave'
                  AND (leave_request_id = $3 OR (leave_request_id IS NULL AND description LIKE $4))
                  AND is_processed = FALSE"#,
        employee_id,
        company_id,
        leave_request_id,
        description,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Stage an unpaid-leave salary deduction.
///
/// `quantity` is the number of working days the deduction covers. It is written
/// so the payslip's `unpaid_leave_days` can be summed from a column rather than
/// parsed back out of the description text, the way the overtime entry has always
/// stored its hours.
#[allow(clippy::too_many_arguments)]
pub async fn insert_unpaid_leave_deduction(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
    description: &str,
    amount: i64,
    quantity: Decimal,
    leave_request_id: Option<Uuid>,
    created_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_entries
            (id, employee_id, company_id, period_year, period_month, category, item_type,
             description, amount, quantity, leave_request_id, created_by)
        VALUES ($1, $2, $3, $4, $5, 'deduction', 'unpaid_leave', $6, $7, $8, $9, $10)"#,
        id,
        employee_id,
        company_id,
        period_year,
        period_month,
        description,
        amount,
        quantity,
        leave_request_id,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

// ─── Overtime earning entries (staged on OT approval) ───

/// Whether a *processed* overtime entry linked to `overtime_application_id`
/// (or matching legacy `description`) already exists for an employee in a period.
pub async fn exists_processed_overtime(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
    overtime_application_id: Uuid,
    description: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
                SELECT 1 FROM payroll_entries
                WHERE employee_id = $1
                  AND company_id = $2
                  AND period_year = $3
                  AND period_month = $4
                  AND item_type = 'overtime'
                  AND (overtime_application_id = $5 OR (overtime_application_id IS NULL AND description LIKE $6))
                  AND is_processed = TRUE
            ) AS "exists!""#,
        employee_id,
        company_id,
        period_year,
        period_month,
        overtime_application_id,
        description,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Delete the *unprocessed* overtime entry linked to `overtime_application_id` (or matching legacy `description`).
pub async fn delete_unprocessed_overtime(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
    overtime_application_id: Uuid,
    description: &str,
) -> AppResult<u64> {
    let res = sqlx::query!(
        r#"DELETE FROM payroll_entries
            WHERE employee_id = $1
              AND company_id = $2
              AND period_year = $3
              AND period_month = $4
              AND item_type = 'overtime'
              AND (overtime_application_id = $5 OR (overtime_application_id IS NULL AND description LIKE $6))
              AND is_processed = FALSE"#,
        employee_id,
        company_id,
        period_year,
        period_month,
        overtime_application_id,
        description,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Stage an overtime earning (with hours as quantity and the computed OT rate).
#[allow(clippy::too_many_arguments)]
pub async fn insert_overtime(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
    description: &str,
    amount: i64,
    quantity: Decimal,
    rate: i64,
    overtime_application_id: Option<Uuid>,
    created_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_entries
                (id, employee_id, company_id, period_year, period_month, category, item_type,
                 description, amount, quantity, rate, is_taxable, overtime_application_id, created_by)
            VALUES ($1, $2, $3, $4, $5, 'earning', 'overtime', $6, $7, $8, $9, TRUE, $10, $11)"#,
        id,
        employee_id,
        company_id,
        period_year,
        period_month,
        description,
        amount,
        quantity,
        rate,
        overtime_application_id,
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn staged_attendance_absence_employee_ids(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    period_year: i32,
    period_month: i32,
) -> AppResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"SELECT DISTINCT employee_id
           FROM payroll_entries
           WHERE company_id = $1
             AND period_year = $2
             AND period_month = $3
             AND item_type = 'attendance_unpaid_absence'"#,
        company_id,
        period_year,
        period_month,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids)
}

// ─── Claim reimbursements ───
//
// There is deliberately nothing here. Claim approval used to stage a
// `claim_reimbursement` entry keyed to the approval month, which no entry read
// ever counted, while the run paid from `claims` on a different predicate
// entirely. `claims` is now the single authority (see `repositories::claims`
// and migration 1010), so `insert_claim_reimbursement`,
// `exists_processed_claim` and `delete_unprocessed_claim` are gone: a paid claim
// is one whose status is 'processed' and whose `payroll_run_id` is set, which
// `claims::get_cancellable` already excludes.
