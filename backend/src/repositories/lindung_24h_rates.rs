//! Data access for the `lindung_24h_rates` table (PERKESO SKBBK, effective 2026-06-01).

use chrono::NaiveDate;
use sqlx::{Executor, Postgres};

use crate::core::error::AppResult;
use crate::models::statutory::Lindung24hBand;

/// Every LINDUNG 24 JAM (SKBBK) band applicable on a date, newest schedule first.
pub async fn list_bands(
    executor: impl Executor<'_, Database = Postgres>,
    effective_date: NaiveDate,
) -> AppResult<Vec<Lindung24hBand>> {
    let bands = sqlx::query_as!(
        Lindung24hBand,
        r#"
        SELECT rates.wage_from, rates.wage_to, rates.employee_contribution, rates.effective_from
        FROM lindung_24h_rates rates
        JOIN statutory_rule_sets rules ON rules.id = rates.rule_set_id
        WHERE rules.rule_code = 'lindung_24h'
          AND rules.status = 'verified'
          AND rules.effective_from <= $1
          AND (rules.effective_to IS NULL OR rules.effective_to >= $1)
          AND rates.effective_from <= $1
          AND (rates.effective_to IS NULL OR rates.effective_to >= $1)
        ORDER BY rates.effective_from DESC, rates.wage_from ASC
        "#,
        effective_date,
    )
    .fetch_all(executor)
    .await?;
    Ok(bands)
}
