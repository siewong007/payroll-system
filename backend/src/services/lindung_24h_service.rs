//! PERKESO LINDUNG 24 JAM (Non-Employment Injury Scheme / Skim Kemalangan Bukan
//! Bencana Kerja — SKBBK) calculator, effective 1 June 2026.

use chrono::NaiveDate;
use sqlx::PgPool;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::Lindung24hContribution;
use crate::services::statutory_rules;
use crate::services::statutory_tables::StatutoryTables;

/// Calculate employee-borne LINDUNG 24 JAM (SKBBK) contribution for an employee.
///
/// Statutory policy rules (effective 2026-06-01):
/// - Effective dates prior to `2026-06-01` return `0` sen (scheme not yet in force).
/// - 100% employee-borne; no employer share.
/// - No upper age cap while actively employed.
/// - Mandatory for all foreign workers regardless of any opt-out flag.
/// - Malaysian citizens / permanent residents may be exempt if `opted_out == true`.
/// - Capped at the schedule's wage ceiling via `StatutoryTables::lindung_24h_band`.
#[allow(dead_code)]
pub async fn calculate_lindung_24h(
    pool: &PgPool,
    wage: i64,
    is_foreigner: bool,
    opted_out: bool,
    effective_date: NaiveDate,
) -> AppResult<Lindung24hContribution> {
    if effective_date < statutory_rules::LINDUNG_24H_EFFECTIVE_FROM {
        return Ok(Lindung24hContribution { employee: 0 });
    }
    statutory_rules::require_verified(pool, statutory_rules::LINDUNG_24H, effective_date).await?;
    let tables = StatutoryTables::load(pool, effective_date).await?;
    calculate_lindung_24h_with(&tables, wage, is_foreigner, opted_out)
}

/// Resolve LINDUNG 24 JAM contribution from a preloaded `StatutoryTables` snapshot.
pub(crate) fn calculate_lindung_24h_with(
    tables: &StatutoryTables,
    wage: i64,
    is_foreigner: bool,
    opted_out: bool,
) -> AppResult<Lindung24hContribution> {
    if tables.effective_date < statutory_rules::LINDUNG_24H_EFFECTIVE_FROM {
        return Ok(Lindung24hContribution { employee: 0 });
    }

    if opted_out {
        if is_foreigner {
            return Err(AppError::Validation(
                "Foreign workers cannot opt out of LINDUNG 24 JAM (SKBBK) coverage".into(),
            ));
        }
        return Ok(Lindung24hContribution { employee: 0 });
    }

    if wage <= 0 {
        return Ok(Lindung24hContribution { employee: 0 });
    }

    match tables.lindung_24h_band(wage) {
        Some(band) => Ok(Lindung24hContribution {
            employee: band.employee_contribution,
        }),
        None => Err(AppError::Validation(format!(
            "Verified LINDUNG 24 JAM rules contain no contribution band for wage {} sen on {}",
            wage, tables.effective_date
        ))),
    }
}
