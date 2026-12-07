use sqlx::PgPool;
use time::Date;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::EpfContribution;
use crate::services::statutory_rules;
use crate::services::statutory_tables::StatutoryTables;

/// Effective date of mandatory EPF Third Schedule Part F (2% employee + 2%
/// employer) for non-Malaysian citizen employees under age 75 holding valid
/// work passes (*Employees Provident Fund (Amendment) Act 2025*).
pub const PART_F_EFFECTIVE_FROM: Date = time::macros::date!(2025 - 10 - 01);

/// Upper statutory age limit under *EPF Act 1991 (Act 452) s.43(1)*: once an
/// employee attains 75 years of age, mandatory statutory EPF contributions
/// cease (`0` employee, `0` employer) unless an explicit voluntary category is
/// set on the employee record.
pub const STATUTORY_MAX_AGE: i32 = 75;

/// Derive the applicable KWSP Third Schedule Part (`A`–`F`) from age,
/// residency status, and payroll effective date, or `None` when statutory EPF
/// ceases at age 75 under *EPF Act 1991 s.43(1)*.
///
/// Official KWSP Third Schedule mapping:
/// - **Part A**: Malaysian citizens & Permanent Residents (and pre-1 Aug 1998
///   non-citizen members) below age 60.
/// - **Part B**: Non-Malaysian citizens (registered on/after 1 Aug 1998) below
///   age 60 prior to 1 October 2025 (or under legacy election).
/// - **Part C**: Permanent Residents (and pre-1 Aug 1998 non-citizen members)
///   aged 60 to 74.
/// - **Part D**: Non-Malaysian citizens (registered on/after 1 Aug 1998) aged
///   60 to 74 prior to 1 October 2025 (or under legacy election).
/// - **Part E**: Malaysian citizens aged 60 to 74 (0% employee, 4% employer).
/// - **Part F**: Non-Malaysian citizen employees below age 75 holding valid
///   work passes from **1 October 2025** onward (2% employee + 2% employer).
pub(crate) fn derive_category_for(
    age: i32,
    residency_status: &str,
    effective_date: Date,
) -> Option<&'static str> {
    if age >= STATUTORY_MAX_AGE {
        return None;
    }

    match residency_status.trim().to_ascii_lowercase().as_str() {
        "foreigner" => {
            if effective_date >= PART_F_EFFECTIVE_FROM {
                Some("F")
            } else if age >= 60 {
                Some("D")
            } else {
                Some("B")
            }
        }
        "permanent_resident" | "pr" => {
            if age >= 60 {
                Some("C")
            } else {
                Some("A")
            }
        }
        _ => {
            // Malaysian citizen (default)
            if age >= 60 { Some("E") } else { Some("A") }
        }
    }
}

/// Look up EPF contribution from the Third Schedule table.
///
/// Wages up to RM20,000 use the exact matching band from the verified rule
/// set. Wages strictly above RM20,000 use the KWSP Third Schedule statutory
/// percentage formula rounded up to the next Ringgit ONLY when the verified
/// schedule carries bands for that Part through RM20,000; incomplete or
/// unseeded Parts fail closed.
///
/// `contributable_wage` is EPF-contributable wages in sen as defined by EPF Act
/// 1991 s.2 — overtime, gratuity, travelling allowance, service charge and
/// payment in lieu of notice are NOT part of it. Callers must not pass the
/// payslip's gross, which includes overtime: SOCSO and EIS rate on that figure,
/// EPF does not.
pub async fn calculate_epf(
    pool: &PgPool,
    contributable_wage: i64, // monthly EPF-contributable wage in sen
    age: i32,
    residency_status: &str,
    override_category: Option<&str>, // employees.epf_category, when HR has set one
    effective_date: Date,
) -> AppResult<EpfContribution> {
    statutory_rules::require_verified(pool, statutory_rules::EPF, effective_date).await?;
    let tables = StatutoryTables::load(pool, effective_date).await?;
    calculate_epf_with(
        &tables,
        contributable_wage,
        age,
        residency_status,
        override_category,
    )
}

/// Resolve EPF from an already-loaded schedule.
///
/// Pure, so a payroll run calls it once per employee without touching the
/// database; `calculate_epf` is the one-off path that loads a snapshot first.
///
/// `contributable_wage` carries the same EPF Act 1991 s.2 meaning as on
/// `calculate_epf` — not the payslip gross.
///
/// `override_category` is honoured when set, because HR legitimately knows about
/// pre-August-1998 elections, domestic-worker exemptions, and voluntary-rate
/// cases no derivation can see. The resolved part comes back on the
/// contribution so the caller can notice the disagreement — `preview_payroll`
/// raises it as a warning — and so the run's provenance records what was
/// actually applied.
/// Ceiling percentage calculation rounded UP to the next whole Ringgit (`100` sen)
/// per KWSP Third Schedule rules for wages above RM20,000 and the Part A 13% bonus proviso.
pub(crate) fn ceil_ringgit_from_rate(wage_sen: i64, num: i128, den: i128) -> i64 {
    if wage_sen <= 0 || num <= 0 || den <= 0 {
        return 0;
    }
    let step = den * 100;
    let ringgits = (i128::from(wage_sen) * num + step - 1) / step;
    i64::try_from(ringgits.saturating_mul(100)).unwrap_or(i64::MAX)
}

pub(crate) fn calculate_epf_with(
    tables: &StatutoryTables,
    contributable_wage: i64,
    age: i32,
    residency_status: &str,
    override_category: Option<&str>,
) -> AppResult<EpfContribution> {
    calculate_epf_with_bonus_proviso(
        tables,
        contributable_wage,
        contributable_wage,
        0,
        age,
        residency_status,
        override_category,
    )
}

/// Resolve EPF from an already-loaded schedule, enforcing both:
/// - **KWSP Third Schedule > RM20,000 formula** (exact percentage rounded up to next Ringgit)
/// - **EPF Act 1991 Third Schedule Part A Bonus Proviso**: when a Part A employee's regular
///   monthly wage (`normal_epf_wage`) is `<= RM5,000` (`500_000` sen), `bonus_epf_wage > 0`, and
///   combined contributable wage exceeds `RM5,000`, employer EPF becomes 13% rounded up to the
///   next Ringgit across the total contributable wage.
pub(crate) fn calculate_epf_with_bonus_proviso(
    tables: &StatutoryTables,
    contributable_wage: i64,
    normal_epf_wage: i64,
    bonus_epf_wage: i64,
    age: i32,
    residency_status: &str,
    override_category: Option<&str>,
) -> AppResult<EpfContribution> {
    let derived = derive_category_for(age, residency_status, tables.effective_date);
    let category = match override_category.map(str::trim).filter(|c| !c.is_empty()) {
        Some(explicit) => {
            if !matches!(explicit, "A" | "B" | "C" | "D" | "E" | "F") {
                return Err(AppError::BadRequest(format!(
                    "Invalid EPF category: {}",
                    explicit
                )));
            }
            explicit
        }
        None => match derived {
            Some(part) => part,
            None => {
                // EPF Act 1991 s.43(1): mandatory contribution ceases at age 75.
                return Ok(EpfContribution {
                    employee: 0,
                    employer: 0,
                    category: "EXEMPT".to_string(),
                });
            }
        },
    };

    if contributable_wage <= 0 {
        return Ok(EpfContribution {
            employee: 0,
            employer: 0,
            category: category.to_string(),
        });
    }

    let normalized_residency = residency_status.trim().to_ascii_lowercase();
    let (employee, mut employer) = if let Some(band) = tables.epf_band(category, contributable_wage)
    {
        (band.employee_contribution, band.employer_contribution)
    } else if contributable_wage > 2_000_000 && tables.has_epf_schedule_up_to_20k(category) {
        match category {
            "A" => (
                ceil_ringgit_from_rate(contributable_wage, 11, 100),
                ceil_ringgit_from_rate(contributable_wage, 12, 100),
            ),
            "B" => (ceil_ringgit_from_rate(contributable_wage, 11, 100), 500),
            "C" => (
                ceil_ringgit_from_rate(contributable_wage, 55, 1000),
                ceil_ringgit_from_rate(contributable_wage, 60, 1000),
            ),
            "D" => (ceil_ringgit_from_rate(contributable_wage, 55, 1000), 500),
            "E" => (0, ceil_ringgit_from_rate(contributable_wage, 4, 100)),
            "F" => (
                ceil_ringgit_from_rate(contributable_wage, 2, 100),
                ceil_ringgit_from_rate(contributable_wage, 2, 100),
            ),
            _ => unreachable!("validated category"),
        }
    } else {
        let source = if override_category
            .map(str::trim)
            .is_some_and(|c| !c.is_empty())
        {
            "set explicitly on the employee record".to_string()
        } else {
            let residency_note = match normalized_residency.as_str() {
                "foreigner" => ", non-citizen",
                "permanent_resident" | "pr" => ", permanent resident",
                _ => ", citizen",
            };
            format!("derived from age {age}{residency_note}")
        };
        return Err(AppError::Validation(format!(
            "The verified EPF schedule for {} contains no Part {} band covering a wage of {} \
             sen. Part {} is what applies here ({}); load an EPF rule set that carries that \
             part, or set an explicit EPF category on the employee record.",
            tables.effective_date, category, contributable_wage, category, source,
        )));
    };

    if category == "A"
        && bonus_epf_wage > 0
        && normal_epf_wage <= 500_000
        && contributable_wage > 500_000
    {
        employer = ceil_ringgit_from_rate(contributable_wage, 13, 100);
    }

    Ok(EpfContribution {
        employee,
        employer,
        category: category.to_string(),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::{STATUTORY_MAX_AGE, ceil_ringgit_from_rate, derive_category_for};

    #[kani::proof]
    fn prove_age_75_plus_always_exempt_and_citizen_defined() {
        let age: i32 = kani::any();
        kani::assume((0..=110).contains(&age));
        let date = time::macros::date!(2026 - 06 - 01);
        let cat = derive_category_for(age, "citizen", date);
        if age >= STATUTORY_MAX_AGE {
            assert!(cat.is_none());
        } else {
            assert!(matches!(cat, Some("A") | Some("E")));
        }
    }

    #[kani::proof]
    fn prove_ceil_ringgit_from_rate_bounds_and_proviso() {
        let wage_sen: i64 = kani::any();
        kani::assume((1..=100_000_000).contains(&wage_sen));
        let rates: [(i128, i128); 7] = [
            (11, 100),
            (12, 100),
            (13, 100),
            (55, 1000),
            (60, 1000),
            (4, 100),
            (2, 100),
        ];
        let r_idx: usize = kani::any();
        kani::assume(r_idx < rates.len());
        let (num, den) = rates[r_idx];
        let res = ceil_ringgit_from_rate(wage_sen, num, den);
        assert!(res > 0);
        assert!(res % 100 == 0);
        let exact = i128::from(wage_sen) * num;
        assert!(i128::from(res) * den >= exact);
        assert!(i128::from(res - 100) * den < exact);
    }

    #[kani::proof]
    fn prove_part_a_bonus_proviso_dominates_regular_12pct() {
        let normal: i64 = kani::any();
        let bonus: i64 = kani::any();
        kani::assume((0..=500_000).contains(&normal));
        kani::assume((1..=50_000_000).contains(&bonus));
        let total = normal + bonus;
        kani::assume(total > 500_000);
        let er_12 = ceil_ringgit_from_rate(total, 12, 100);
        let er_13 = ceil_ringgit_from_rate(total, 13, 100);
        assert!(er_13 >= er_12);
    }
}
