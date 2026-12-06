//! Data access for opening balance migration batches, TP1 relief claims,
//! and CP38 court/LHDN arrears directives.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::opening_balance::{
    Cp38DirectiveRecord, EmployeeOpeningBalanceView, OpeningBalanceBatch, OpeningControlTotals,
    OpeningYtdSummary, Tp1ClaimRecord,
};

#[allow(clippy::too_many_arguments)]
pub async fn insert_batch(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    tax_year: i32,
    as_of_month: i32,
    source_system: &str,
    source_filename: Option<&str>,
    source_sha256: &str,
    employee_count: i32,
    totals: &OpeningControlTotals,
    notes: Option<&str>,
    imported_by: Uuid,
) -> AppResult<OpeningBalanceBatch> {
    let row = sqlx::query_as!(
        OpeningBalanceBatch,
        r#"INSERT INTO payroll_opening_balance_batches (
            id, company_id, tax_year, as_of_month, source_system, source_filename, source_sha256,
            status, employee_count,
            control_total_gross, control_total_taxable_gross, control_total_pcb,
            control_total_epf_employee, control_total_epf_employer,
            control_total_socso_employee, control_total_socso_employer,
            control_total_eis_employee, control_total_eis_employer,
            control_total_lindung_24h_employee, control_total_cp38, control_total_zakat,
            notes, imported_by
        ) VALUES (
            $1, $2, $3, $4, $5, $6, $7,
            'draft', $8,
            $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20,
            $21, $22
        ) RETURNING *"#,
        id,
        company_id,
        tax_year,
        as_of_month,
        source_system,
        source_filename,
        source_sha256,
        employee_count,
        totals.gross,
        totals.taxable_gross,
        totals.pcb,
        totals.epf_employee,
        totals.epf_employer,
        totals.socso_employee,
        totals.socso_employer,
        totals.eis_employee,
        totals.eis_employer,
        totals.lindung_24h_employee,
        totals.cp38,
        totals.zakat,
        notes,
        imported_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_employee_row(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    batch_id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: i32,
    as_of_month: i32,
    months_worked: i32,
    basic_ytd: i64,
    allowances_ytd: i64,
    bonus_ytd: i64,
    commission_ytd: i64,
    overtime_ytd: i64,
    unpaid_leave_ytd: i64,
    non_taxable_ytd: i64,
    gross_ytd: i64,
    taxable_gross_ytd: i64,
    epf_employee_ytd: i64,
    epf_employer_ytd: i64,
    socso_employee_ytd: i64,
    socso_employer_ytd: i64,
    eis_employee_ytd: i64,
    eis_employer_ytd: i64,
    lindung_24h_employee_ytd: i64,
    pcb_ytd: i64,
    cp38_ytd: i64,
    zakat_ytd: i64,
    net_ytd: i64,
    tp1_relief_ytd: i64,
    source_reference: Option<&str>,
    raw_source_json: &serde_json::Value,
    staged_side_effects: Option<&serde_json::Value>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO employee_opening_balances (
            id, batch_id, company_id, employee_id, tax_year, as_of_month, months_worked,
            basic_ytd, allowances_ytd, bonus_ytd, commission_ytd, overtime_ytd,
            unpaid_leave_ytd, non_taxable_ytd, gross_ytd, taxable_gross_ytd,
            epf_employee_ytd, epf_employer_ytd,
            socso_employee_ytd, socso_employer_ytd,
            eis_employee_ytd, eis_employer_ytd,
            lindung_24h_employee_ytd, pcb_ytd, cp38_ytd, zakat_ytd, net_ytd,
            tp1_relief_ytd, source_reference, raw_source_json, staged_side_effects
        ) VALUES (
            $1, $2, $3, $4, $5, $6, $7,
            $8, $9, $10, $11, $12, $13, $14, $15, $16,
            $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27,
            $28, $29, $30, $31
        )"#,
        id,
        batch_id,
        company_id,
        employee_id,
        tax_year,
        as_of_month,
        months_worked,
        basic_ytd,
        allowances_ytd,
        bonus_ytd,
        commission_ytd,
        overtime_ytd,
        unpaid_leave_ytd,
        non_taxable_ytd,
        gross_ytd,
        taxable_gross_ytd,
        epf_employee_ytd,
        epf_employer_ytd,
        socso_employee_ytd,
        socso_employer_ytd,
        eis_employee_ytd,
        eis_employer_ytd,
        lindung_24h_employee_ytd,
        pcb_ytd,
        cp38_ytd,
        zakat_ytd,
        net_ytd,
        tp1_relief_ytd,
        source_reference,
        raw_source_json,
        staged_side_effects,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn list_batches(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tax_year: Option<i32>,
) -> AppResult<Vec<OpeningBalanceBatch>> {
    let rows = sqlx::query_as!(
        OpeningBalanceBatch,
        r#"SELECT * FROM payroll_opening_balance_batches
           WHERE company_id = $1
             AND ($2::int IS NULL OR tax_year = $2)
           ORDER BY tax_year DESC, imported_at DESC"#,
        company_id,
        tax_year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn get_batch(
    executor: impl Executor<'_, Database = Postgres>,
    batch_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<OpeningBalanceBatch>> {
    let row = sqlx::query_as!(
        OpeningBalanceBatch,
        "SELECT * FROM payroll_opening_balance_batches WHERE id = $1 AND company_id = $2",
        batch_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn get_batch_locked(
    executor: impl Executor<'_, Database = Postgres>,
    batch_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<OpeningBalanceBatch>> {
    let row = sqlx::query_as!(
        OpeningBalanceBatch,
        "SELECT * FROM payroll_opening_balance_batches WHERE id = $1 AND company_id = $2 FOR UPDATE",
        batch_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn list_batch_rows(
    executor: impl Executor<'_, Database = Postgres>,
    batch_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<EmployeeOpeningBalanceView>> {
    let rows = sqlx::query_as!(
        EmployeeOpeningBalanceView,
        r#"SELECT eob.id, eob.batch_id, eob.company_id, eob.employee_id,
                  e.employee_number, e.full_name AS employee_name,
                  eob.tax_year, eob.as_of_month, eob.months_worked,
                  eob.basic_ytd, eob.allowances_ytd, eob.bonus_ytd, eob.commission_ytd,
                  eob.overtime_ytd, eob.unpaid_leave_ytd, eob.non_taxable_ytd,
                  eob.gross_ytd, eob.taxable_gross_ytd,
                  eob.epf_employee_ytd, eob.epf_employer_ytd,
                  eob.socso_employee_ytd, eob.socso_employer_ytd,
                  eob.eis_employee_ytd, eob.eis_employer_ytd,
                  eob.lindung_24h_employee_ytd, eob.pcb_ytd, eob.cp38_ytd,
                  eob.zakat_ytd, eob.net_ytd, eob.tp1_relief_ytd,
                  eob.source_reference, eob.raw_source_json, eob.created_at
           FROM employee_opening_balances eob
           JOIN employees e ON e.id = eob.employee_id
           WHERE eob.batch_id = $1 AND eob.company_id = $2
           ORDER BY e.employee_number"#,
        batch_id,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn supersede_reconciled_for_year(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tax_year: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE payroll_opening_balance_batches
           SET status = 'superseded', updated_at = NOW()
           WHERE company_id = $1 AND tax_year = $2 AND status = 'reconciled'"#,
        company_id,
        tax_year,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn mark_reconciled(
    executor: impl Executor<'_, Database = Postgres>,
    batch_id: Uuid,
    company_id: Uuid,
    reconciled_by: Uuid,
    reconciliation_notes: Option<&str>,
) -> AppResult<Option<OpeningBalanceBatch>> {
    let row = sqlx::query_as!(
        OpeningBalanceBatch,
        r#"UPDATE payroll_opening_balance_batches
           SET status = 'reconciled',
               reconciled_by = $3,
               reconciled_at = NOW(),
               reconciliation_notes = $4,
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2 AND status = 'draft' AND imported_by <> $3
           RETURNING *"#,
        batch_id,
        company_id,
        reconciled_by,
        reconciliation_notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn has_unreconciled_draft_for_year(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tax_year: i32,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1
               FROM payroll_opening_balance_batches
               WHERE company_id = $1 AND tax_year = $2 AND status = 'draft'
           ) AS "exists!""#,
        company_id,
        tax_year,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Reconciled opening YTD rows for employees whose opening balance ends prior to
/// the target period (`period_year == tax_year && as_of_month < period_month`,
/// or a cross-year run in `tax_year` paying an early period in the next calendar year).
pub async fn reconciled_ytd_for_employees(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    tax_year: i32,
    period_year: i32,
    period_month: i32,
) -> AppResult<Vec<OpeningYtdSummary>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as!(
        OpeningYtdSummary,
        r#"SELECT eob.employee_id,
                  eob.gross_ytd,
                  eob.taxable_gross_ytd,
                  eob.pcb_ytd,
                  eob.epf_employee_ytd,
                  eob.socso_employee_ytd,
                  eob.eis_employee_ytd,
                  eob.lindung_24h_employee_ytd,
                  eob.cp38_ytd,
                  eob.zakat_ytd,
                  eob.net_ytd,
                  eob.tp1_relief_ytd
           FROM employee_opening_balances eob
           JOIN payroll_opening_balance_batches b ON b.id = eob.batch_id
           WHERE eob.company_id = $1
             AND b.company_id = $1
             AND b.status = 'reconciled'
             AND eob.tax_year = $3
             AND eob.employee_id = ANY($2)
             AND ($4 > $3 OR ($4 = $3 AND eob.as_of_month < $5))"#,
        company_id,
        employee_ids,
        tax_year,
        period_year,
        period_month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// All committed runs with a period later than this batch's `as_of_month` in `tax_year`.
pub async fn delete_draft_batch(
    executor: impl Executor<'_, Database = Postgres>,
    batch_id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM payroll_opening_balance_batches WHERE id = $1 AND company_id = $2 AND status = 'draft'",
        batch_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn has_committed_run_for_tax_year(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tax_year: i32,
    after_month: i32,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1 FROM payroll_runs
               WHERE company_id = $1
                 AND tax_year = $2
                 AND status IN ('processed', 'pending_approval', 'approved', 'paid')
                 AND (period_year > $2 OR (period_year = $2 AND period_month > $3))
           ) AS "exists!""#,
        company_id,
        tax_year,
        after_month,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_tp1_claim(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: i32,
    claim_month: i32,
    relief_code: &str,
    amount_sen: i64,
    description: Option<&str>,
    source_reference: Option<&str>,
    created_by: Uuid,
) -> AppResult<Tp1ClaimRecord> {
    let row = sqlx::query_as!(
        Tp1ClaimRecord,
        r#"INSERT INTO employee_tp1_claims (
               id, company_id, employee_id, tax_year, claim_month, relief_code,
               amount_sen, description, source_reference, created_by
           ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
           RETURNING *"#,
        id,
        company_id,
        employee_id,
        tax_year,
        claim_month,
        relief_code,
        amount_sen,
        description,
        source_reference,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn list_tp1_claims(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: Option<i32>,
) -> AppResult<Vec<Tp1ClaimRecord>> {
    let rows = sqlx::query_as!(
        Tp1ClaimRecord,
        r#"SELECT * FROM employee_tp1_claims
           WHERE company_id = $1 AND employee_id = $2
             AND ($3::int IS NULL OR tax_year = $3)
           ORDER BY tax_year DESC, claim_month DESC, created_at DESC"#,
        company_id,
        employee_id,
        tax_year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn tp1_totals_up_to_month(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    tax_year: i32,
    max_month: i32,
) -> AppResult<Vec<(Uuid, i64)>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"SELECT employee_id, COALESCE(SUM(amount_sen), 0)::bigint AS "total!"
           FROM employee_tp1_claims
           WHERE company_id = $1
             AND employee_id = ANY($2)
             AND tax_year = $3
             AND claim_month <= $4
           GROUP BY employee_id"#,
        company_id,
        employee_ids,
        tax_year,
        max_month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.employee_id, r.total)).collect())
}

pub async fn sum_tp1_for_code_in_year(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: i32,
    relief_code: &str,
) -> AppResult<i64> {
    let total = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount_sen), 0)::bigint AS "total!"
           FROM employee_tp1_claims
           WHERE company_id = $1
             AND employee_id = $2
             AND tax_year = $3
             AND upper(btrim(relief_code)) = upper(btrim($4))"#,
        company_id,
        employee_id,
        tax_year,
        relief_code,
    )
    .fetch_one(executor)
    .await?;
    Ok(total)
}

pub async fn get_tp1_claim(
    executor: impl Executor<'_, Database = Postgres>,
    claim_id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Tp1ClaimRecord>> {
    let row = sqlx::query_as!(
        Tp1ClaimRecord,
        r#"SELECT * FROM employee_tp1_claims
           WHERE id = $1 AND employee_id = $2 AND company_id = $3"#,
        claim_id,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn delete_tp1_claim(
    executor: impl Executor<'_, Database = Postgres>,
    claim_id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let affected = sqlx::query!(
        "DELETE FROM employee_tp1_claims WHERE id = $1 AND employee_id = $2 AND company_id = $3",
        claim_id,
        employee_id,
        company_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(affected)
}

#[allow(clippy::too_many_arguments)]
pub async fn exists_active_cp38_directive(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: i32,
    directive_reference: &str,
    monthly_amount: i64,
    start_month: i32,
    end_month: i32,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1 FROM employee_cp38_directives
               WHERE company_id = $1
                 AND employee_id = $2
                 AND tax_year = $3
                 AND is_active = TRUE
                 AND lower(btrim(directive_reference)) = lower(btrim($4))
                 AND monthly_amount = $5
                 AND start_month = $6
                 AND end_month = $7
           ) AS "exists!""#,
        company_id,
        employee_id,
        tax_year,
        directive_reference,
        monthly_amount,
        start_month,
        end_month,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_cp38_directive(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: i32,
    directive_reference: &str,
    monthly_amount: i64,
    start_month: i32,
    end_month: i32,
    notes: Option<&str>,
    created_by: Uuid,
) -> AppResult<Cp38DirectiveRecord> {
    let row = sqlx::query_as!(
        Cp38DirectiveRecord,
        r#"INSERT INTO employee_cp38_directives (
               id, company_id, employee_id, tax_year, directive_reference,
               monthly_amount, start_month, end_month, notes, created_by
           ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
           RETURNING *"#,
        id,
        company_id,
        employee_id,
        tax_year,
        directive_reference,
        monthly_amount,
        start_month,
        end_month,
        notes,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn list_cp38_directives(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    tax_year: Option<i32>,
) -> AppResult<Vec<Cp38DirectiveRecord>> {
    let rows = sqlx::query_as!(
        Cp38DirectiveRecord,
        r#"SELECT * FROM employee_cp38_directives
           WHERE company_id = $1 AND employee_id = $2
             AND ($3::int IS NULL OR tax_year = $3)
           ORDER BY tax_year DESC, start_month DESC, created_at DESC"#,
        company_id,
        employee_id,
        tax_year,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn deactivate_cp38_directive(
    executor: impl Executor<'_, Database = Postgres>,
    directive_id: Uuid,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<Cp38DirectiveRecord>> {
    let row = sqlx::query_as!(
        Cp38DirectiveRecord,
        r#"UPDATE employee_cp38_directives
           SET is_active = FALSE, updated_at = NOW()
           WHERE id = $1 AND employee_id = $2 AND company_id = $3 AND is_active = TRUE
           RETURNING *"#,
        directive_id,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn active_cp38_totals_for_period(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    tax_year: i32,
    month: i32,
) -> AppResult<Vec<(Uuid, i64)>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"SELECT employee_id, COALESCE(SUM(monthly_amount), 0)::bigint AS "total!"
           FROM employee_cp38_directives
           WHERE company_id = $1
             AND employee_id = ANY($2)
             AND tax_year = $3
             AND is_active = TRUE
             AND start_month <= $4
             AND end_month >= $4
           GROUP BY employee_id"#,
        company_id,
        employee_ids,
        tax_year,
        month,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.employee_id, r.total)).collect())
}

pub async fn list_staged_side_effects_for_batch(
    executor: impl Executor<'_, Database = Postgres>,
    batch_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<(Uuid, Option<serde_json::Value>)>> {
    let rows = sqlx::query!(
        r#"SELECT employee_id, staged_side_effects
           FROM employee_opening_balances
           WHERE batch_id = $1 AND company_id = $2
           ORDER BY id"#,
        batch_id,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.employee_id, r.staged_side_effects))
        .collect())
}
