//! Verification metadata for effective-dated statutory calculation rules.

use chrono::{Datelike, NaiveDate};
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::{StatutoryRuleSetSummary, VerifiedRuleSet};

/// The verified rule sets covering a date, for recording on a payroll run.
///
/// Stored with the run so the figures stay explainable: the rule tables are
/// effective-dated and mutable, so without this a later import leaves no way to
/// say which schedule actually produced a historical payslip.
pub async fn verified_for_date(
    executor: impl Executor<'_, Database = Postgres>,
    effective_date: NaiveDate,
) -> AppResult<Vec<VerifiedRuleSet>> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            uuid::Uuid,
            String,
            Option<String>,
            Option<String>,
            NaiveDate,
            Option<NaiveDate>,
        ),
    >(
        r#"
        SELECT rule_code, id, dataset_key, source_version, source_sha256,
               effective_from, effective_to
        FROM statutory_rule_sets
        WHERE status = 'verified'
          AND effective_from <= $1
          AND (effective_to IS NULL OR effective_to >= $1)
        ORDER BY rule_code
        "#,
    )
    .bind(effective_date)
    .fetch_all(executor)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(rule_code, id, dataset_key, source_version, source_sha256, from, to)| {
                VerifiedRuleSet {
                    rule_code,
                    rule_set_id: id,
                    dataset_key,
                    source_version,
                    source_sha256,
                    effective_from: from,
                    effective_to: to,
                }
            },
        )
        .collect())
}

/// Whether an independently verified rule set covers this domain and date.
pub async fn is_verified_for_date(
    executor: impl Executor<'_, Database = Postgres>,
    rule_code: &str,
    effective_date: NaiveDate,
) -> AppResult<bool> {
    let verified = sqlx::query_scalar::<_, bool>(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM statutory_rule_sets
            WHERE rule_code = $1
              AND status = 'verified'
              AND effective_from <= $2
              AND (effective_to IS NULL OR effective_to >= $2)
        )
        "#,
    )
    .bind(rule_code)
    .bind(effective_date)
    .fetch_one(executor)
    .await?;

    Ok(verified)
}

/// Required statutory domains that do not have a verified rule set for a date.
pub async fn missing_required_for_date(
    executor: impl Executor<'_, Database = Postgres>,
    effective_date: NaiveDate,
) -> AppResult<Vec<String>> {
    let missing = sqlx::query_scalar::<_, Vec<String>>(
        r#"
        WITH required(rule_code) AS (
            SELECT rule_code
            FROM (VALUES ('epf'::text), ('socso'::text), ('eis'::text), ('pcb'::text), ('lindung_24h'::text)) AS v(rule_code)
            WHERE v.rule_code <> 'lindung_24h' OR $1 >= DATE '2026-06-01'
        )
        SELECT COALESCE(
            array_agg(required.rule_code ORDER BY required.rule_code),
            ARRAY[]::text[]
        )
        FROM required
        WHERE NOT EXISTS (
            SELECT 1
            FROM statutory_rule_sets rules
            WHERE rules.rule_code = required.rule_code
              AND rules.status = 'verified'
              AND rules.effective_from <= $1
              AND (rules.effective_to IS NULL OR rules.effective_to >= $1)
        )
        "#,
    )
    .bind(effective_date)
    .fetch_one(executor)
    .await?;

    Ok(missing)
}

/// Read the automatic PCB feature gate setting together with whether a verified
/// statutory rule set exists for `rule_code` on `effective_date` in a single query.
pub async fn pcb_status_and_rule_verified(
    executor: impl Executor<'_, Database = Postgres>,
    pcb_status_key: &str,
    rule_code: &str,
    effective_date: NaiveDate,
) -> AppResult<(Option<String>, bool)> {
    let row = sqlx::query!(
        r#"
        SELECT
            (SELECT value FROM platform_settings WHERE key = $1) AS pcb_status,
            EXISTS (
                SELECT 1
                FROM statutory_rule_sets
                WHERE rule_code = $2
                  AND status = 'verified'
                  AND effective_from <= $3
                  AND (effective_to IS NULL OR effective_to >= $3)
            ) AS "verified!"
        "#,
        pcb_status_key,
        rule_code,
        effective_date
    )
    .fetch_one(executor)
    .await?;

    Ok((row.pcb_status, row.verified))
}

/// List every registered statutory rule set (prototype, verified, retired) along
/// with its rate-row and PCB relief counts for governance review.
pub async fn list_all_with_counts(
    executor: impl Executor<'_, Database = Postgres>,
) -> AppResult<Vec<StatutoryRuleSetSummary>> {
    let rows = sqlx::query_as!(
        StatutoryRuleSetSummary,
        r#"
        SELECT
            s.id,
            s.dataset_key,
            s.rule_code,
            s.effective_from,
            s.effective_to,
            s.status,
            s.source_url,
            s.source_version,
            s.source_sha256,
            s.verification_notes,
            s.verified_at,
            s.created_at,
            s.updated_at,
            CASE s.rule_code
                WHEN 'epf' THEN (SELECT COUNT(*) FROM epf_rates r WHERE r.rule_set_id = s.id)
                WHEN 'socso' THEN (SELECT COUNT(*) FROM socso_rates r WHERE r.rule_set_id = s.id)
                WHEN 'eis' THEN (SELECT COUNT(*) FROM eis_rates r WHERE r.rule_set_id = s.id)
                WHEN 'lindung_24h' THEN (SELECT COUNT(*) FROM lindung_24h_rates r WHERE r.rule_set_id = s.id)
                WHEN 'pcb' THEN (SELECT COUNT(*) FROM pcb_brackets r WHERE r.rule_set_id = s.id)
                ELSE 0
            END AS "row_count!",
            CASE
                WHEN s.rule_code = 'pcb' THEN (SELECT COUNT(*) FROM pcb_reliefs r WHERE r.rule_set_id = s.id)
                ELSE 0
            END AS "relief_count!"
        FROM statutory_rule_sets s
        ORDER BY s.rule_code ASC, s.effective_from DESC, s.created_at DESC
        "#
    )
    .fetch_all(executor)
    .await?;

    Ok(rows)
}

/// Fetch a single statutory rule set with its rate-row and PCB relief counts.
pub async fn find_by_id_with_counts(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<StatutoryRuleSetSummary>> {
    let row = sqlx::query_as!(
        StatutoryRuleSetSummary,
        r#"
        SELECT
            s.id,
            s.dataset_key,
            s.rule_code,
            s.effective_from,
            s.effective_to,
            s.status,
            s.source_url,
            s.source_version,
            s.source_sha256,
            s.verification_notes,
            s.verified_at,
            s.created_at,
            s.updated_at,
            CASE s.rule_code
                WHEN 'epf' THEN (SELECT COUNT(*) FROM epf_rates r WHERE r.rule_set_id = s.id)
                WHEN 'socso' THEN (SELECT COUNT(*) FROM socso_rates r WHERE r.rule_set_id = s.id)
                WHEN 'eis' THEN (SELECT COUNT(*) FROM eis_rates r WHERE r.rule_set_id = s.id)
                WHEN 'lindung_24h' THEN (SELECT COUNT(*) FROM lindung_24h_rates r WHERE r.rule_set_id = s.id)
                WHEN 'pcb' THEN (SELECT COUNT(*) FROM pcb_brackets r WHERE r.rule_set_id = s.id)
                ELSE 0
            END AS "row_count!",
            CASE
                WHEN s.rule_code = 'pcb' THEN (SELECT COUNT(*) FROM pcb_reliefs r WHERE r.rule_set_id = s.id)
                ELSE 0
            END AS "relief_count!"
        FROM statutory_rule_sets s
        WHERE s.id = $1
        "#,
        id
    )
    .fetch_optional(executor)
    .await?;

    Ok(row)
}

/// Insert a new staged `prototype` statutory rule set, returning its UUID.
#[allow(clippy::too_many_arguments)]
pub async fn insert_prototype(
    executor: impl Executor<'_, Database = Postgres>,
    dataset_key: &str,
    rule_code: &str,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    source_url: Option<&str>,
    source_version: Option<&str>,
    source_sha256: Option<&str>,
    verification_notes: Option<&str>,
) -> AppResult<Uuid> {
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO statutory_rule_sets (
            dataset_key,
            rule_code,
            effective_from,
            effective_to,
            status,
            source_url,
            source_version,
            source_sha256,
            verification_notes
        )
        VALUES ($1, $2, $3, $4, 'prototype', $5, $6, $7, $8)
        RETURNING id
        "#,
        dataset_key,
        rule_code,
        effective_from,
        effective_to,
        source_url,
        source_version,
        source_sha256,
        verification_notes,
    )
    .fetch_one(executor)
    .await?;

    Ok(id)
}

/// Clone rate bands (and for `pcb`, reliefs) from `source_id` into `target_id`
/// with the new effective window. Returns `(copied_rows, copied_reliefs)`.
pub async fn clone_domain_rows(
    executor: impl Executor<'_, Database = Postgres>,
    rule_code: &str,
    source_id: Uuid,
    target_id: Uuid,
    effective_from: NaiveDate,
    effective_to: NaiveDate,
) -> AppResult<(u64, u64)> {
    match rule_code {
        "epf" => {
            let res = sqlx::query!(
                r#"
                INSERT INTO epf_rates (
                    wage_from, wage_to, employee_contribution, employer_contribution,
                    category, effective_from, effective_to, rule_set_id
                )
                SELECT
                    wage_from, wage_to, employee_contribution, employer_contribution,
                    category, $3, $4, $2
                FROM epf_rates
                WHERE rule_set_id = $1
                "#,
                source_id,
                target_id,
                effective_from,
                effective_to,
            )
            .execute(executor)
            .await?;
            Ok((res.rows_affected(), 0))
        }
        "socso" => {
            let res = sqlx::query!(
                r#"
                INSERT INTO socso_rates (
                    wage_from, wage_to, first_cat_employee, first_cat_employer,
                    second_cat_employer, effective_from, effective_to, rule_set_id
                )
                SELECT
                    wage_from, wage_to, first_cat_employee, first_cat_employer,
                    second_cat_employer, $3, $4, $2
                FROM socso_rates
                WHERE rule_set_id = $1
                "#,
                source_id,
                target_id,
                effective_from,
                effective_to,
            )
            .execute(executor)
            .await?;
            Ok((res.rows_affected(), 0))
        }
        "eis" => {
            let res = sqlx::query!(
                r#"
                INSERT INTO eis_rates (
                    wage_from, wage_to, employee_contribution, employer_contribution,
                    effective_from, effective_to, rule_set_id
                )
                SELECT
                    wage_from, wage_to, employee_contribution, employer_contribution,
                    $3, $4, $2
                FROM eis_rates
                WHERE rule_set_id = $1
                "#,
                source_id,
                target_id,
                effective_from,
                effective_to,
            )
            .execute(executor)
            .await?;
            Ok((res.rows_affected(), 0))
        }
        "lindung_24h" => {
            let res = sqlx::query!(
                r#"
                INSERT INTO lindung_24h_rates (
                    rule_set_id, wage_from, wage_to, employee_contribution,
                    effective_from, effective_to
                )
                SELECT
                    $2, wage_from, wage_to, employee_contribution, $3, $4
                FROM lindung_24h_rates
                WHERE rule_set_id = $1
                "#,
                source_id,
                target_id,
                effective_from,
                effective_to,
            )
            .execute(executor)
            .await?;
            Ok((res.rows_affected(), 0))
        }
        "pcb" => {
            let target_year = effective_from.year();
            let counts = sqlx::query!(
                r#"
                WITH ins_b AS (
                    INSERT INTO pcb_brackets (
                        chargeable_income_from, chargeable_income_to,
                        tax_rate_percent, cumulative_tax, effective_year, rule_set_id
                    )
                    SELECT
                        chargeable_income_from, chargeable_income_to,
                        tax_rate_percent, cumulative_tax, $3, $2
                    FROM pcb_brackets
                    WHERE rule_set_id = $1
                    RETURNING id
                ),
                ins_r AS (
                    INSERT INTO pcb_reliefs (
                        relief_type, amount, effective_year, description, rule_set_id
                    )
                    SELECT
                        relief_type, amount, $3, description, $2
                    FROM pcb_reliefs
                    WHERE rule_set_id = $1
                    RETURNING id
                )
                SELECT
                    (SELECT COUNT(*) FROM ins_b) AS "brackets!",
                    (SELECT COUNT(*) FROM ins_r) AS "reliefs!"
                "#,
                source_id,
                target_id,
                target_year,
            )
            .fetch_one(executor)
            .await?;
            let b = u64::try_from(counts.brackets).unwrap_or(0);
            let r = u64::try_from(counts.reliefs).unwrap_or(0);
            Ok((b, r))
        }
        other => Err(AppError::Validation(format!(
            "Unsupported statutory rule code '{other}'."
        ))),
    }
}

/// Promote a staged prototype rule set to `verified` with provenance metadata.
pub async fn mark_verified(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    effective_to: NaiveDate,
    source_url: &str,
    source_version: &str,
    source_sha256: &str,
    verification_notes: &str,
) -> AppResult<()> {
    sqlx::query!(
        r#"
        UPDATE statutory_rule_sets
        SET status = 'verified',
            effective_to = $2,
            source_url = $3,
            source_version = $4,
            source_sha256 = $5,
            verification_notes = $6,
            verified_at = NOW(),
            updated_at = NOW()
        WHERE id = $1
        "#,
        id,
        effective_to,
        source_url,
        source_version,
        source_sha256,
        verification_notes,
    )
    .execute(executor)
    .await?;

    Ok(())
}

/// Mark a rule set as `retired`.
pub async fn mark_retired(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    verification_notes: Option<&str>,
) -> AppResult<()> {
    sqlx::query!(
        r#"
        UPDATE statutory_rule_sets
        SET status = 'retired',
            verification_notes = COALESCE($2, verification_notes),
            updated_at = NOW()
        WHERE id = $1
        "#,
        id,
        verification_notes,
    )
    .execute(executor)
    .await?;

    Ok(())
}

/// Whether at least one `verified` rule set exists for `rule_code`.
pub async fn has_any_verified_for_domain(
    executor: impl Executor<'_, Database = Postgres>,
    rule_code: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM statutory_rule_sets
            WHERE rule_code = $1
              AND status = 'verified'
        ) AS "exists!"
        "#,
        rule_code,
    )
    .fetch_one(executor)
    .await?;

    Ok(exists)
}
