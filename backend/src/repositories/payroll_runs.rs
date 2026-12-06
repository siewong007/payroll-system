//! Data access for the `payroll_runs` table.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::payroll::{PayrollRun, RunStatusRow};

/// Acquire a transaction-scoped advisory lock serializing payroll runs and
/// mutations for a `(company_id, year)` across concurrent workers/requests so
/// cross-month YTD chains cannot diverge under concurrency.
pub async fn acquire_tax_year_lock(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    year: i32,
) -> AppResult<()> {
    let lock_key = format!("payroll:{company_id}:{year}");
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
        lock_key
    )
    .execute(executor)
    .await
    .map_err(|err| {
        let is_lock_timeout = matches!(
            &err,
            sqlx::Error::Database(db_err) if db_err.code().as_deref() == Some("55P03")
        );
        if is_lock_timeout {
            AppError::Conflict(
                "Another payroll operation for this company and tax year is already in progress. Please retry shortly."
                    .into(),
            )
        } else {
            AppError::Database(err)
        }
    })?;
    Ok(())
}

/// Whether any non-draft (`processing`, `processed`, `pending_approval`,
/// `approved`, `paid`) payroll run covering `[start_date, end_date]` includes
/// `employee_id`.
pub async fn has_non_draft_covering_dates(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    start_date: Date,
    end_date: Date,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM payroll_runs pr
            WHERE pr.company_id = $1
              AND pr.status IN ('processing', 'processed', 'pending_approval', 'approved', 'paid')
              AND pr.period_start <= $4
              AND pr.period_end >= $3
              AND EXISTS (
                  SELECT 1 FROM payroll_items pi
                  WHERE pi.payroll_run_id = pr.id
                    AND pi.employee_id = $2
              )
        ) AS "exists!""#,
        company_id,
        employee_id,
        start_date,
        end_date,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Count non-cancelled regular runs for a (company, group, period) — used to block duplicate regular runs.
pub async fn count_active_for_period(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM payroll_runs
        WHERE company_id = $1 AND payroll_group_id = $2
        AND period_year = $3 AND period_month = $4
        AND run_type = 'regular'
        AND status NOT IN ('cancelled')"#,
        company_id,
        payroll_group_id,
        year,
        month,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Whether an approved or paid payroll run already locks the employee's final
/// settlement period (either by group+period or an existing payroll_item).
pub async fn has_committed_for_employee_period(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    payroll_group_id: Option<Uuid>,
    period_year: i32,
    period_month: i32,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM payroll_runs pr
            WHERE pr.company_id = $1
              AND pr.period_year = $3
              AND pr.period_month = $4
              AND pr.status IN ('approved', 'paid')
              AND (
                  ($5::uuid IS NOT NULL AND pr.payroll_group_id = $5)
                  OR EXISTS (
                      SELECT 1 FROM payroll_items pi
                      WHERE pi.payroll_run_id = pr.id
                        AND pi.employee_id = $2
                  )
              )
        ) AS "exists!""#,
        company_id,
        employee_id,
        period_year,
        period_month,
        payroll_group_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Insert a new run in `processing` status using legacy period defaults.
#[allow(clippy::too_many_arguments)]
pub async fn insert_processing(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    period_start: Date,
    period_end: Date,
    pay_date: Date,
    processed_by: Uuid,
    notes: Option<String>,
) -> AppResult<()> {
    insert_processing_with_dimensions(
        executor,
        run_id,
        company_id,
        payroll_group_id,
        year,
        month,
        pay_date.year(),
        year,
        month,
        period_start,
        period_end,
        pay_date,
        processed_by,
        notes,
    )
    .await
}

/// Insert a new run in `processing` status with explicit tax year and
/// statutory contribution period dimensions.
#[allow(clippy::too_many_arguments)]
pub async fn insert_processing_with_dimensions(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    tax_year: i32,
    contribution_year: i32,
    contribution_month: i32,
    period_start: Date,
    period_end: Date,
    pay_date: Date,
    processed_by: Uuid,
    notes: Option<String>,
) -> AppResult<()> {
    insert_processing_with_dimensions_and_type(
        executor,
        run_id,
        company_id,
        payroll_group_id,
        year,
        month,
        "regular",
        None,
        tax_year,
        contribution_year,
        contribution_month,
        period_start,
        period_end,
        pay_date,
        processed_by,
        notes,
    )
    .await
}

/// Insert a new run in `processing` status with explicit `run_type`, optional
/// employee subset, tax year, and statutory contribution period dimensions.
#[allow(clippy::too_many_arguments)]
pub async fn insert_processing_with_dimensions_and_type(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    run_type: &str,
    employee_ids: Option<&[Uuid]>,
    tax_year: i32,
    contribution_year: i32,
    contribution_month: i32,
    period_start: Date,
    period_end: Date,
    pay_date: Date,
    processed_by: Uuid,
    notes: Option<String>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_runs
        (id, company_id, payroll_group_id, period_year, period_month,
         run_type, run_sequence, employee_ids,
         tax_year, contribution_year, contribution_month,
         period_start, period_end, pay_date, version, status, processed_by, processed_at, notes, created_by)
        VALUES (
            $1, $2, $3, $4, $5, $6,
            (SELECT COALESCE(MAX(run_sequence), 0) + 1
             FROM payroll_runs
             WHERE company_id = $2 AND payroll_group_id = $3
               AND period_year = $4 AND period_month = $5
               AND run_type = $6 AND status <> 'cancelled'),
            $7,
            $8, $9, $10, $11, $12, $13,
            (SELECT COALESCE(MAX(version), 0) + 1
             FROM payroll_runs
             WHERE company_id = $2 AND payroll_group_id = $3
               AND period_year = $4 AND period_month = $5),
            'processing', $14, NOW(), $15, $14
        )"#,
        run_id,
        company_id,
        payroll_group_id,
        year,
        month,
        run_type,
        employee_ids,
        tax_year,
        contribution_year,
        contribution_month,
        period_start,
        period_end,
        pay_date,
        processed_by,
        notes,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Insert an externally verified payroll run in `processed` status, subject
/// to normal four-eyes approval and payment lock transitions.
#[allow(clippy::too_many_arguments)]
pub async fn insert_external_run(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    tax_year: i32,
    contribution_year: i32,
    contribution_month: i32,
    period_start: Date,
    period_end: Date,
    pay_date: Date,
    total_gross: i64,
    total_net: i64,
    total_employer_cost: i64,
    total_epf_employee: i64,
    total_epf_employer: i64,
    total_socso_employee: i64,
    total_socso_employer: i64,
    total_eis_employee: i64,
    total_eis_employer: i64,
    total_lindung_24h_employee: i64,
    total_pcb: i64,
    total_cp38: i64,
    total_zakat: i64,
    employee_count: i32,
    external_source_system: &str,
    external_source_sha256: &str,
    external_review_notes: Option<&str>,
    processed_by: Uuid,
    notes: Option<&str>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO payroll_runs (
            id, company_id, payroll_group_id, period_year, period_month,
            tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, version, status,
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer,
            total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer,
            total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, calculation_mode,
            external_source_system, external_source_sha256, external_review_notes,
            processed_by, processed_at, notes, created_by
        ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11,
            (SELECT COALESCE(MAX(version), 0) + 1
             FROM payroll_runs
             WHERE company_id = $2 AND payroll_group_id = $3
               AND period_year = $4 AND period_month = $5),
            'processed',
            $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25,
            'external_verified', $26, $27, $28,
            $29, NOW(), $30, $29
        )"#,
        run_id,
        company_id,
        payroll_group_id,
        year,
        month,
        tax_year,
        contribution_year,
        contribution_month,
        period_start,
        period_end,
        pay_date,
        total_gross,
        total_net,
        total_employer_cost,
        total_epf_employee,
        total_epf_employer,
        total_socso_employee,
        total_socso_employer,
        total_eis_employee,
        total_eis_employer,
        total_lindung_24h_employee,
        total_pcb,
        total_cp38,
        total_zakat,
        employee_count,
        external_source_system,
        external_source_sha256,
        external_review_notes,
        processed_by,
        notes,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Set the run to `processed` and write its aggregate totals (legacy signature).
#[allow(clippy::too_many_arguments)]
pub async fn update_totals(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    total_gross: i64,
    total_net: i64,
    total_employer_cost: i64,
    total_epf_employee: i64,
    total_epf_employer: i64,
    total_socso_employee: i64,
    total_socso_employer: i64,
    total_eis_employee: i64,
    total_eis_employer: i64,
    total_pcb: i64,
    total_zakat: i64,
    employee_count: i32,
) -> AppResult<()> {
    update_totals_full(
        executor,
        run_id,
        total_gross,
        total_net,
        total_employer_cost,
        total_epf_employee,
        total_epf_employer,
        total_socso_employee,
        total_socso_employer,
        total_eis_employee,
        total_eis_employer,
        0,
        total_pcb,
        0,
        total_zakat,
        employee_count,
    )
    .await
}

/// Set the run to `processed` and write all aggregate totals including LINDUNG 24h and CP38.
#[allow(clippy::too_many_arguments)]
pub async fn update_totals_full(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    total_gross: i64,
    total_net: i64,
    total_employer_cost: i64,
    total_epf_employee: i64,
    total_epf_employer: i64,
    total_socso_employee: i64,
    total_socso_employer: i64,
    total_eis_employee: i64,
    total_eis_employer: i64,
    total_lindung_24h_employee: i64,
    total_pcb: i64,
    total_cp38: i64,
    total_zakat: i64,
    employee_count: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE payroll_runs SET
        status = 'processed',
        total_gross = $2, total_net = $3, total_employer_cost = $4,
        total_epf_employee = $5, total_epf_employer = $6,
        total_socso_employee = $7, total_socso_employer = $8,
        total_eis_employee = $9, total_eis_employer = $10,
        total_lindung_24h_employee = $11,
        total_pcb = $12, total_cp38 = $13, total_zakat = $14,
        employee_count = $15, updated_at = NOW()
        WHERE id = $1"#,
        run_id,
        total_gross,
        total_net,
        total_employer_cost,
        total_epf_employee,
        total_epf_employer,
        total_socso_employee,
        total_socso_employer,
        total_eis_employee,
        total_eis_employer,
        total_lindung_24h_employee,
        total_pcb,
        total_cp38,
        total_zakat,
        employee_count,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The recorded calculation provenance for a run, if it has one.
///
/// Returned separately rather than as a `PayrollRun` field: the run struct is
/// serialized into every audit row, and embedding the whole snapshot there would
/// bloat the trail with a copy per transition.
pub async fn get_calculation_snapshot(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<serde_json::Value>> {
    let snapshot = sqlx::query_scalar!(
        r#"SELECT calculation_snapshot FROM payroll_runs WHERE id = $1 AND company_id = $2"#,
        run_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?
    .flatten();
    Ok(snapshot)
}

/// Record the statutory rule sets and overtime configuration a run was computed
/// from, so its figures stay reproducible after those inputs change.
pub async fn set_calculation_snapshot(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    snapshot: serde_json::Value,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE payroll_runs SET calculation_snapshot = $2 WHERE id = $1"#,
        run_id,
        snapshot,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Whether a run with this id exists in the company.
pub async fn exists(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM payroll_runs WHERE id = $1 AND company_id = $2
        ) AS "exists!""#,
        run_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn get_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"SELECT id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by
        FROM payroll_runs WHERE id = $1"#,
        run_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

pub async fn get_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"SELECT id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by
        FROM payroll_runs
        WHERE id = $1 AND company_id = $2"#,
        run_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

pub async fn get_for_company_locked(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"SELECT id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by
        FROM payroll_runs
        WHERE id = $1 AND company_id = $2
        FOR UPDATE"#,
        run_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

/// `processed` → `pending_approval`. Returns `None` if the run isn't in `processed`.
pub async fn set_pending_approval(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    updated_by: Uuid,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"UPDATE payroll_runs SET
            status = 'pending_approval', submitted_by = $3, updated_by = $3, updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'processed'
        RETURNING id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by"#,
        run_id,
        company_id,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

/// `pending_approval` → `approved`. Returns `None` if the run isn't in `pending_approval`
/// or if segregation-of-duties forbids the approver (unless `allow_self_override`).
pub async fn set_approved(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    approved_by: Uuid,
    allow_self_override: bool,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"UPDATE payroll_runs SET
            status = 'approved', approved_by = $3, approved_at = NOW(), updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'pending_approval'
          AND ($4::bool
               OR ((processed_by IS NULL OR processed_by <> $3)
                   AND (submitted_by IS NULL OR submitted_by <> $3)
                   AND (updated_by IS NULL OR updated_by <> $3)))
        RETURNING id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by"#,
        run_id,
        company_id,
        approved_by,
        allow_self_override,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

/// `pending_approval` → `processed` (returned for changes).
pub async fn set_returned(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    updated_by: Uuid,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"UPDATE payroll_runs SET
            status = 'processed', updated_by = $3, updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'pending_approval'
        RETURNING id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by"#,
        run_id,
        company_id,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

/// `draft|processed|pending_approval|approved` → `cancelled`, recording who and
/// why. `processing` and `paid` are excluded in the statement itself, so a run
/// that moved on between the caller's check and this write cannot be cancelled
/// — the caller's `ok_or` turns that into a clean error.
pub async fn set_cancelled(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    cancelled_by: Uuid,
    reason: &str,
    expected_status: &str,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"UPDATE payroll_runs SET
            status = 'cancelled', cancelled_by = $3, cancelled_at = NOW(),
            cancel_reason = $4, updated_by = $3, updated_at = NOW()
        WHERE id = $1 AND company_id = $2
          AND status = ($5::varchar)::payroll_status
          AND status IN ('draft', 'processed', 'pending_approval', 'approved')
        RETURNING id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by"#,
        run_id,
        company_id,
        cancelled_by,
        reason,
        expected_status,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

/// `approved` → `paid` (locked).
pub async fn set_paid(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    locked_by: Uuid,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"UPDATE payroll_runs SET
            status = 'paid', locked_by = $3, locked_at = NOW(), updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'approved'
        RETURNING id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by"#,
        run_id,
        company_id,
        locked_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}

/// Recent runs for a company (newest period first), capped by `limit`.
pub async fn list_recent_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    limit: i64,
) -> AppResult<Vec<PayrollRun>> {
    let runs = sqlx::query_as!(
        PayrollRun,
        r#"SELECT id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by
        FROM payroll_runs
        WHERE company_id = $1
        ORDER BY period_year DESC, period_month DESC, created_at DESC
        LIMIT $2"#,
        company_id,
        limit,
    )
    .fetch_all(executor)
    .await?;
    Ok(runs)
}

/// Recent runs for a company (newest period first, capped at 50).
pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollRun>> {
    list_recent_for_company(executor, company_id, 50).await
}

/// Lock a run row and return its status + period (for the PCB-edit transaction).
pub async fn get_status_locked(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<RunStatusRow>> {
    let row = sqlx::query_as!(
        RunStatusRow,
        r#"SELECT status::text AS "status!", calculation_mode, period_year, period_month, tax_year
        FROM payroll_runs
        WHERE id = $1 AND company_id = $2
        FOR UPDATE"#,
        run_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

/// Deletes a run only while it is still deletable, returning false if it is not.
///
/// The status/lock predicate is repeated here on purpose: the caller's check runs
/// outside the transaction, so a concurrent submit or approve between that read
/// and this statement would otherwise delete a locked run. Returning false lets
/// the caller roll the whole transaction back.
pub async fn delete_if_unlocked(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let result = sqlx::query!(
        r#"DELETE FROM payroll_runs
        WHERE id = $1 AND company_id = $2
          AND locked_at IS NULL
          AND status IN ('draft', 'processed')"#,
        run_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Adjust a run's PCB/net totals by `delta` after a single item's PCB is edited.
pub async fn bump_pcb_totals(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    delta: i64,
    updated_by: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE payroll_runs
        SET total_pcb = total_pcb + $3,
            total_net = total_net - $3,
            updated_at = NOW(),
            updated_by = $4
        WHERE id = $1 AND company_id = $2"#,
        run_id,
        company_id,
        delta,
        updated_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Reverse a PAID run to `cancelled` (plan item 11). Same visibility rules as
/// [`set_cancelled`]; the caller must revert claims and staged entries in the
/// same transaction so nothing stays consumed by a voided run.
pub async fn set_reversed(
    executor: impl Executor<'_, Database = Postgres>,
    run_id: Uuid,
    company_id: Uuid,
    cancelled_by: Uuid,
    reason: &str,
) -> AppResult<Option<PayrollRun>> {
    let run = sqlx::query_as!(
        PayrollRun,
        r#"UPDATE payroll_runs SET
            status = 'cancelled', cancelled_by = $3, cancelled_at = NOW(),
            cancel_reason = $4, updated_by = $3, updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'paid'
        RETURNING id, company_id, payroll_group_id, period_year, period_month, run_type, run_sequence, employee_ids, tax_year, contribution_year, contribution_month,
            period_start, period_end, pay_date, status::text AS "status!",
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
            employee_count, version, calculation_mode, external_source_system, external_source_sha256, external_review_notes, processed_by, processed_at, submitted_by, approved_by, approved_at,
            locked_at, locked_by, cancelled_by, cancelled_at, cancel_reason, notes, created_at, updated_at, created_by, updated_by"#,
        run_id,
        company_id,
        cancelled_by,
        reason,
    )
    .fetch_optional(executor)
    .await?;
    Ok(run)
}
