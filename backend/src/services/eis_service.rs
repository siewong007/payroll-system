use sqlx::PgPool;
use time::Date;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::EisContribution;
use crate::services::statutory_rules;
use crate::services::statutory_tables::StatutoryTables;

/// Calculate EIS contribution.
///
/// Rules:
/// - 0.2% employee + 0.2% employer
/// - Wage ceiling: defined by the effective-dated verified schedule
/// - Ages 57-59 contribute only if `prior_contributor` is true; otherwise exempt
/// - Malaysian citizens and permanent residents only (18..60)
/// - Foreigners: exempt
pub async fn calculate_eis(
    pool: &PgPool,
    wage: i64,
    age: i32,
    is_foreigner: bool,
    effective_date: Date,
) -> AppResult<EisContribution> {
    calculate_eis_with_prior(pool, wage, age, is_foreigner, false, effective_date).await
}

pub async fn calculate_eis_with_prior(
    pool: &PgPool,
    wage: i64,
    age: i32,
    is_foreigner: bool,
    prior_contributor: bool,
    effective_date: Date,
) -> AppResult<EisContribution> {
    statutory_rules::require_verified(pool, statutory_rules::EIS, effective_date).await?;
    let tables = StatutoryTables::load(pool, effective_date).await?;
    calculate_eis_with(&tables, wage, age, is_foreigner, prior_contributor)
}

/// Resolve EIS from an already-loaded schedule. See `epf_service::calculate_epf_with`.
pub(crate) fn calculate_eis_with(
    tables: &StatutoryTables,
    wage: i64,
    age: i32,
    is_foreigner: bool,
    prior_contributor: bool,
) -> AppResult<EisContribution> {
    if is_foreigner || !(18..60).contains(&age) || (age >= 57 && !prior_contributor) {
        return Ok(EisContribution {
            employee: 0,
            employer: 0,
        });
    }

    if wage <= 0 {
        return Ok(EisContribution {
            employee: 0,
            employer: 0,
        });
    }

    match tables.eis_band(wage) {
        Some(band) => Ok(EisContribution {
            employee: band.employee_contribution,
            employer: band.employer_contribution,
        }),
        None => Err(AppError::Validation(format!(
            "Verified EIS rules contain no contribution band for wage {} sen on {}",
            wage, tables.effective_date
        ))),
    }
}
