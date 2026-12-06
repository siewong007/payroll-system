use sqlx::PgPool;
use time::Date;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::{SocsoCategory, SocsoContribution};
use crate::services::statutory_rules;
use crate::services::statutory_tables::StatutoryTables;

/// PERKESO extended First/Second Category coverage to foreign workers from 1 July 2024.
const FOREIGN_WORKER_FIRST_CAT_EFFECTIVE_FROM: Date = time::macros::date!(2024 - 07 - 01);

/// Calculate SOCSO contribution.
///
/// Rules:
/// - Citizens/PRs (and foreigners on/after 1 Jul 2024):
///   - Age < 55: First Category (Employment Injury + Invalidity)
///   - Age 55..59: First Category if `prior_contributor` is true; otherwise Second Category
///   - Age >= 60: Second Category (employer-only Employment Injury)
/// - Foreigners before 1 Jul 2024: Second Category
/// - Wage ceiling: defined by the effective-dated verified schedule
pub async fn calculate_socso(
    pool: &PgPool,
    wage: i64,
    age: i32,
    is_foreigner: bool,
    effective_date: Date,
) -> AppResult<SocsoContribution> {
    calculate_socso_with_prior(pool, wage, age, is_foreigner, false, effective_date).await
}

pub async fn calculate_socso_with_prior(
    pool: &PgPool,
    wage: i64,
    age: i32,
    is_foreigner: bool,
    prior_contributor: bool,
    effective_date: Date,
) -> AppResult<SocsoContribution> {
    statutory_rules::require_verified(pool, statutory_rules::SOCSO, effective_date).await?;
    let tables = StatutoryTables::load(pool, effective_date).await?;
    calculate_socso_with(&tables, wage, age, is_foreigner, prior_contributor)
}

/// Resolve SOCSO from an already-loaded schedule. See `epf_service::calculate_epf_with`.
pub(crate) fn calculate_socso_with(
    tables: &StatutoryTables,
    wage: i64,
    age: i32,
    is_foreigner: bool,
    prior_contributor: bool,
) -> AppResult<SocsoContribution> {
    let category = if (is_foreigner
        && tables.effective_date < FOREIGN_WORKER_FIRST_CAT_EFFECTIVE_FROM)
        || age >= 60
    {
        SocsoCategory::SecondCategory
    } else if (55..60).contains(&age) {
        if prior_contributor {
            SocsoCategory::FirstCategory
        } else {
            SocsoCategory::SecondCategory
        }
    } else {
        SocsoCategory::FirstCategory
    };

    if wage <= 0 {
        return Ok(SocsoContribution {
            employee: 0,
            employer: 0,
            category,
        });
    }

    match tables.socso_band(wage) {
        Some(band) => match category {
            SocsoCategory::FirstCategory => Ok(SocsoContribution {
                employee: band.first_cat_employee,
                employer: band.first_cat_employer,
                category,
            }),
            SocsoCategory::SecondCategory => Ok(SocsoContribution {
                employee: 0,
                employer: band.second_cat_employer,
                category,
            }),
            SocsoCategory::Exempt => Ok(SocsoContribution {
                employee: 0,
                employer: 0,
                category,
            }),
        },
        None => Err(AppError::Validation(format!(
            "Verified SOCSO rules contain no contribution band for wage {} sen on {}",
            wage, tables.effective_date
        ))),
    }
}
