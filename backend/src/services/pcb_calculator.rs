use rust_decimal::Decimal;
use rust_decimal::prelude::*;
use sqlx::PgPool;
use time::Date;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::PcbInput;
use crate::services::statutory_rules;
use crate::services::statutory_tables::StatutoryTables;

/// RM10.00 minimum monthly resident MTD threshold per LHDN Jadual PCB rules (1,000 sen).
const MTD_MIN_THRESHOLD_SEN: i64 = 1_000;

/// Calculate Malaysian PCB (MTD) aligned with LHDN Computerised Calculation Method.
///
/// Supports:
/// - Non-resident employees (`!is_tax_resident`): flat 30% on total monthly taxable
///   remuneration (normal + additional + BIK + VOLA) with zero reliefs/rebates.
/// - Resident employees:
///   1. Annualise normal remuneration (including monthly BIK + VOLA) + YTD gross
///   2. Statutory reliefs: Individual, EPF capped, combined SOCSO+EIS capped (RM350),
///      spouse (non-working), children (under 18, 18+ higher-ed, disabled),
///      disabled self/spouse, and accumulated TP1 relief claims
///   3. Chargeable income P -> tax brackets
///   4. Individual RM400 + non-working spouse RM400 rebates if P <= RM35,000 (s.6A)
///   5. Ringgit-for-ringgit zakat offset
///   6. Divide by remaining_months and apply LHDN 5-sen ceiling
///   7. Schedule 2 differential for additional remuneration including K_t EPF headroom
///   8. Suppress resident MTD strictly below RM10.00 (`MTD_MIN_THRESHOLD_SEN`)
pub async fn calculate_pcb(
    pool: &PgPool,
    input: &PcbInput,
    effective_date: Date,
) -> AppResult<i64> {
    statutory_rules::require_verified(pool, statutory_rules::PCB, effective_date).await?;
    let tables = StatutoryTables::load(pool, effective_date).await?;
    calculate_pcb_with(&tables, input)
}

/// Resolve PCB from an already-loaded schedule.
pub(crate) fn calculate_pcb_with(tables: &StatutoryTables, input: &PcbInput) -> AppResult<i64> {
    if !input.is_tax_resident {
        let non_res_base = input
            .monthly_normal_remuneration
            .checked_add(input.bonus_amount)
            .and_then(|v| v.checked_add(input.bik_monthly))
            .and_then(|v| v.checked_add(input.vola_monthly))
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?
            .max(0);
        if non_res_base == 0 {
            return Ok(0);
        }
        let raw_tax = (Decimal::from(non_res_base) * Decimal::from(30) / Decimal::from(100))
            .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
        return Ok(round_up_to_5_sen(raw_tax));
    }

    let tax_year = tables.tax_year;
    let current_month = input.months_worked;
    let remaining_months = 12 - current_month + 1; // including current month

    debug_assert!(
        input.bonus_amount >= 0,
        "additional remuneration is never negative"
    );
    let remaining_i64 = i64::from(remaining_months);
    let recurring_monthly = input
        .monthly_normal_remuneration
        .checked_add(input.bik_monthly)
        .and_then(|v| v.checked_add(input.vola_monthly))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let projected_normal = recurring_monthly
        .checked_mul(remaining_i64)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let annual_income = input
        .ytd_gross
        .checked_add(projected_normal)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;

    // Step 2: Calculate annual reliefs (before optional K_t additional-remuneration EPF)
    let (reliefs, remaining_epf_headroom) =
        calculate_reliefs_with_epf_headroom(tables, input, remaining_months, tax_year)?;

    // Steps 3-6: chargeable income, brackets, rebates, actual YTD zakat (per LHDN MTD spec,
    // current-month zakat is NOT projected over future months — only YTD zakat feeds
    // annual tax, and current-month zakat offsets the calculated MTD ringgit-for-ringgit).
    let total_zakat = input.ytd_zakat.max(0);
    let is_non_working_spouse = input.marital_status == "married" && !input.working_spouse;
    let annual_tax = annual_tax_payable(
        tables,
        annual_income,
        reliefs,
        total_zakat,
        is_non_working_spouse,
    )?;

    // Step 7: Monthly PCB = ceil((annual_tax - YTD_pcb) / remaining_months)
    let monthly_pcb = if remaining_months > 0 {
        let remaining_tax = annual_tax
            .checked_sub(input.ytd_pcb)
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
        if remaining_tax > 0 {
            remaining_tax
                .checked_add(remaining_i64 - 1)
                .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?
                / remaining_i64
        } else {
            0
        }
    } else {
        0
    };

    // Step 8: Round up to nearest 5 sen before subtracting current-month Zakat.
    let normal_pcb_before_zakat = round_up_to_5_sen(monthly_pcb.max(0));
    let month_zakat = input.zakat_monthly.max(0);

    // Step 9: additional remuneration via Schedule 2 differential (incorporating K_t EPF headroom
    // and YTD PCB overpayment absorption), then offset by current-month Zakat before the RM10 floor.
    let gross_mtd_before_zakat = if input.bonus_amount > 0 {
        let bonus_epf_relief = input
            .epf_additional_monthly
            .max(0)
            .min(remaining_epf_headroom);
        let reliefs_with_bonus = reliefs
            .checked_add(bonus_epf_relief)
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
        let projected_paid_and_normal = input
            .ytd_pcb
            .saturating_add(normal_pcb_before_zakat.saturating_mul(remaining_i64));
        let baseline_covered = annual_tax.max(projected_paid_and_normal);
        let bonus_pcb = calculate_bonus_pcb(
            tables,
            input.bonus_amount,
            annual_income,
            reliefs_with_bonus,
            total_zakat,
            baseline_covered,
            is_non_working_spouse,
        )?;
        normal_pcb_before_zakat
            .checked_add(bonus_pcb)
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?
    } else {
        normal_pcb_before_zakat
    };
    let total_pcb = (gross_mtd_before_zakat - month_zakat).max(0);

    if total_pcb < MTD_MIN_THRESHOLD_SEN {
        Ok(0)
    } else {
        Ok(total_pcb)
    }
}

/// Calculate ONLY the Schedule 2 incremental MTD on additional remuneration
/// (e.g. bonus/commission/off-cycle run paid separately from monthly basic pay),
/// projecting `projected_future_months` of regular remuneration alongside YTD.
pub(crate) fn calculate_additional_only_pcb_with(
    tables: &StatutoryTables,
    input: &PcbInput,
    projected_future_months: i32,
) -> AppResult<i64> {
    if !input.is_tax_resident {
        let non_res_base = input.bonus_amount.max(0);
        if non_res_base == 0 {
            return Ok(0);
        }
        let raw_tax = (Decimal::from(non_res_base) * Decimal::from(30) / Decimal::from(100))
            .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
        return Ok(round_up_to_5_sen(raw_tax));
    }

    let additional = input.bonus_amount.max(0);
    if additional == 0 {
        return Ok(0);
    }

    let tax_year = tables.tax_year;
    let remaining_months = projected_future_months.clamp(0, 12);
    let remaining_i64 = i64::from(remaining_months);
    let recurring_monthly = input
        .monthly_normal_remuneration
        .checked_add(input.bik_monthly)
        .and_then(|v| v.checked_add(input.vola_monthly))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let projected_normal = recurring_monthly
        .checked_mul(remaining_i64)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let annual_income = input
        .ytd_gross
        .checked_add(projected_normal)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;

    let (reliefs, remaining_epf_headroom) =
        calculate_reliefs_with_epf_headroom(tables, input, remaining_months, tax_year)?;
    let total_zakat = input.ytd_zakat.max(0);
    let is_non_working_spouse = input.marital_status == "married" && !input.working_spouse;
    let base_annual_tax = annual_tax_payable(
        tables,
        annual_income,
        reliefs,
        total_zakat,
        is_non_working_spouse,
    )?;

    let bonus_epf_relief = input
        .epf_additional_monthly
        .max(0)
        .min(remaining_epf_headroom);
    let reliefs_with_bonus = reliefs
        .checked_add(bonus_epf_relief)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let baseline_tax = base_annual_tax.max(input.ytd_pcb);
    let bonus_pcb = calculate_bonus_pcb(
        tables,
        additional,
        annual_income,
        reliefs_with_bonus,
        total_zakat,
        baseline_tax,
        is_non_working_spouse,
    )?;
    let net_bonus_pcb = (bonus_pcb - input.zakat_monthly.max(0)).max(0);

    if net_bonus_pcb < MTD_MIN_THRESHOLD_SEN {
        Ok(0)
    } else {
        Ok(net_bonus_pcb)
    }
}

/// Chargeable income at or below which the individual/spouse rebates apply (RM35,000).
const REBATE_CHARGEABLE_CEILING_SEN: i64 = 3_500_000;

/// Relief type carrying the EPF contribution cap, and the key an already-installed
/// schedule may still carry it under.
pub(crate) const EPF_RELIEF_TYPE: &str = "epf_additional";
pub(crate) const EPF_RELIEF_TYPE_LEGACY: &str = "life_insurance";

fn annual_tax_payable(
    tables: &StatutoryTables,
    annual_income: i64,
    reliefs: i64,
    total_zakat: i64,
    is_non_working_spouse: bool,
) -> AppResult<i64> {
    let tax_year = tables.tax_year;
    let chargeable_income = (annual_income - reliefs).max(0);
    let tax = calculate_tax_from_brackets(tables, chargeable_income, tax_year)?;

    let rebate = if chargeable_income <= REBATE_CHARGEABLE_CEILING_SEN {
        let individual_rebate = get_rebate(tables, tax_year)?;
        let spouse_rebate = if is_non_working_spouse {
            tables.pcb_relief("tax_rebate_spouse").unwrap_or(40_000)
        } else {
            0
        };
        individual_rebate
            .checked_add(spouse_rebate)
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?
    } else {
        0
    };

    // Zakat offsets tax ringgit-for-ringgit.
    Ok(((tax - rebate).max(0) - total_zakat).max(0))
}

/// Calculate annual reliefs plus remaining EPF annual cap headroom (`K_t` ceiling for Schedule 2 bonus).
fn calculate_reliefs_with_epf_headroom(
    tables: &StatutoryTables,
    input: &PcbInput,
    remaining_months: i32,
    tax_year: i32,
) -> AppResult<(i64, i64)> {
    let individual_relief = get_relief_amount(tables, "individual", tax_year)?;

    let epf_cap = tables
        .pcb_relief(EPF_RELIEF_TYPE)
        .or_else(|| tables.pcb_relief(EPF_RELIEF_TYPE_LEGACY))
        .ok_or_else(|| {
            AppError::Validation(format!(
                "Verified PCB rules are missing the EPF relief cap for year {} — expected relief '{}' (or the legacy '{}')",
                tax_year, EPF_RELIEF_TYPE, EPF_RELIEF_TYPE_LEGACY
            ))
        })?;
    let remaining_i64 = i64::from(remaining_months);
    let projected_epf = input
        .epf_employee_monthly
        .checked_mul(remaining_i64)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let annual_epf = input
        .ytd_epf
        .checked_add(projected_epf)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let epf_relief = annual_epf.min(epf_cap);
    let remaining_epf_headroom = (epf_cap - epf_relief).max(0);

    // Combined SOCSO + EIS relief per ITA 1967 s.46(1)(n) (RM350 annual cap combined).
    let combined_socso_eis_cap = tables
        .pcb_relief("socso_eis_combined_relief")
        .or_else(|| tables.pcb_relief("socso_relief"))
        .ok_or_else(|| {
            AppError::Validation(format!(
                "Verified PCB rules are missing relief 'socso_relief' for year {}",
                tax_year
            ))
        })?;
    let projected_socso_eis = input
        .socso_employee_monthly
        .checked_add(input.eis_employee_monthly)
        .and_then(|v| v.checked_mul(remaining_i64))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let annual_socso_eis = input
        .ytd_socso
        .checked_add(input.ytd_eis)
        .and_then(|v| v.checked_add(projected_socso_eis))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let socso_eis_relief = annual_socso_eis.min(combined_socso_eis_cap);

    // Spouse relief (non-working spouse only)
    let spouse_relief = if input.marital_status == "married" && !input.working_spouse {
        get_relief_amount(tables, "spouse", tax_year)?
    } else {
        0
    };

    // Disability reliefs (self & non-working/married spouse)
    let disabled_self_relief = if input.is_disabled {
        tables.pcb_relief("disabled_individual").unwrap_or(700_000)
    } else {
        0
    };
    let disabled_spouse_relief = if input.marital_status == "married" && input.spouse_disabled {
        tables.pcb_relief("disabled_spouse").unwrap_or(600_000)
    } else {
        0
    };

    // Child reliefs (under 18, 18+ higher education, disabled child)
    let child_relief = get_relief_amount(tables, "child_under_18", tax_year)?;
    let total_child_relief = child_relief
        .checked_mul(i64::from(input.num_children.max(0)))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;

    let child_18_plus_rate = tables
        .pcb_relief("child_18_plus_education")
        .or_else(|| tables.pcb_relief("child_18_plus_edu"))
        .unwrap_or(800_000);
    let total_child_18_plus_relief = child_18_plus_rate
        .checked_mul(i64::from(input.num_children_18_plus_edu.max(0)))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;

    let child_disabled_rate = tables
        .pcb_relief("disabled_child")
        .or_else(|| tables.pcb_relief("child_disabled"))
        .unwrap_or(800_000);
    let total_child_disabled_relief = child_disabled_rate
        .checked_mul(i64::from(input.num_disabled_children.max(0)))
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;

    let tp1_relief = input.tp1_relief_ytd.max(0);

    let mut total_reliefs = individual_relief;
    for r in [
        epf_relief,
        socso_eis_relief,
        spouse_relief,
        disabled_self_relief,
        disabled_spouse_relief,
        total_child_relief,
        total_child_18_plus_relief,
        total_child_disabled_relief,
        tp1_relief,
    ] {
        total_reliefs = total_reliefs
            .checked_add(r)
            .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    }

    Ok((total_reliefs, remaining_epf_headroom))
}

/// Look up tax from brackets.
///
/// Fails closed when no band actually CONTAINS the income. The walk alone cannot
/// tell: a gap between one band's `chargeable_income_to` and the next band's
/// `chargeable_income_from` leaves the earlier band matching, taxing its whole
/// width and never breaking, while the later band is skipped — so the gap was
/// taxed at 0%. An income above the top band's finite ceiling exited the same
/// way, holding the top band's tax with every ringgit above it untaxed.
///
/// Fail closed rather than clamp. SOCSO and EIS clamp because their ceilings ARE
/// the statutory rule; PCB is progressive and clamping to the top band
/// systematically under-withholds, leaving the employee a year-end bill. The
/// database cannot catch either case — the GiST exclusion on `pcb_brackets`
/// forbids overlaps and says nothing about gaps, and the per-row CHECKs cannot
/// see a neighbour — so `StatutoryTables::validate_pcb_brackets` is what turns a
/// bad schedule into one diagnostic instead of one error per employee.
fn calculate_tax_from_brackets(
    tables: &StatutoryTables,
    chargeable_income: i64,
    tax_year: i32,
) -> AppResult<i64> {
    let brackets = tables.pcb_brackets();

    if brackets.is_empty() {
        return Err(AppError::Validation(format!(
            "Verified PCB rules contain no tax brackets for year {}",
            tax_year
        )));
    }

    let mut tax: i64 = 0;
    let mut matched = false;

    for b in brackets {
        let covers = b.chargeable_income_from <= chargeable_income
            && chargeable_income <= b.chargeable_income_to;
        if covers {
            matched = true;
            let prior_ceiling = if b.chargeable_income_from > 0 {
                b.chargeable_income_from - 1
            } else {
                0
            };
            let taxable_in_bracket = chargeable_income - prior_ceiling;
            let bracket_tax =
                Decimal::from(taxable_in_bracket) * b.tax_rate_percent / Decimal::from(100);
            let rounded_bracket_tax = bracket_tax
                .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
                .to_i64()
                .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
            tax = b
                .cumulative_tax
                .checked_add(rounded_bracket_tax)
                .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
            break;
        }
    }

    if !matched {
        let ceiling = brackets
            .iter()
            .map(|b| b.chargeable_income_to)
            .max()
            .unwrap_or(0);
        return Err(AppError::Validation(format!(
            "Verified PCB brackets for {} do not cover a chargeable income of {} sen (the highest band ends at {} sen).",
            tax_year, chargeable_income, ceiling
        )));
    }

    Ok(tax)
}

/// Calculate bonus PCB using Schedule 2.
///
/// Schedule 2: tax payable on (annual_income + bonus) minus tax payable on
/// (annual_income without bonus) — both *payable* figures, so the rebate and
/// zakat are applied to each side rather than to only one of them. See
/// `annual_tax_payable`.
///
/// `annual_income_without_bonus` MUST exclude the current month's additional
/// remuneration — the name was a lie while the caller annualised a gross that
/// already contained the bonus, so the differential was added on top of an
/// amount that had been counted twelve times. It still contains *prior* months'
/// bonuses through `ytd_gross`, which is correct: Schedule 2 works off YTD
/// actuals.
fn calculate_bonus_pcb(
    tables: &StatutoryTables,
    bonus_amount: i64,
    annual_income_without_bonus: i64,
    reliefs_with_bonus: i64,
    total_zakat: i64,
    tax_without_bonus: i64,
    is_non_working_spouse: bool,
) -> AppResult<i64> {
    let annual_with_bonus = annual_income_without_bonus
        .checked_add(bonus_amount)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?;
    let tax_with_bonus = annual_tax_payable(
        tables,
        annual_with_bonus,
        reliefs_with_bonus,
        total_zakat,
        is_non_working_spouse,
    )?;

    let bonus_tax = tax_with_bonus
        .checked_sub(tax_without_bonus)
        .ok_or_else(|| AppError::BadRequest("Payroll calculation overflow".into()))?
        .max(0);
    Ok(round_up_to_5_sen(bonus_tax))
}

fn get_relief_amount(tables: &StatutoryTables, relief_type: &str, tax_year: i32) -> AppResult<i64> {
    tables.pcb_relief(relief_type).ok_or_else(|| {
        AppError::Validation(format!(
            "Verified PCB rules are missing relief '{}' for year {}",
            relief_type, tax_year
        ))
    })
}

fn get_rebate(tables: &StatutoryTables, tax_year: i32) -> AppResult<i64> {
    get_relief_amount(tables, "tax_rebate_individual", tax_year)
}

/// Round positive sen values up to the nearest 5 sen (LHDN Jadual PCB rounding rule).
pub(crate) fn round_up_to_5_sen(amount_sen: i64) -> i64 {
    if amount_sen <= 0 {
        return 0;
    }
    let remainder = amount_sen % 5;
    if remainder > 0 {
        amount_sen + (5 - remainder)
    } else {
        amount_sen
    }
}

/// Round up to nearest RM (100 sen)
#[allow(dead_code)]
pub(crate) fn round_up_to_ringgit(amount_sen: i64) -> i64 {
    if amount_sen <= 0 {
        return 0;
    }
    let remainder = amount_sen % 100;
    if remainder > 0 {
        amount_sen + (100 - remainder)
    } else {
        amount_sen
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::{round_up_to_5_sen, round_up_to_ringgit};

    #[kani::proof]
    fn prove_round_up_to_5_sen_bounds_and_idempotency() {
        let x: i64 = kani::any();
        kani::assume(x <= i64::MAX - 5);
        let r = round_up_to_5_sen(x);
        if x <= 0 {
            assert!(r == 0);
        } else {
            assert!(r >= x && r - x < 5);
            assert!(r % 5 == 0);
            assert!(round_up_to_5_sen(r) == r);
        }
    }

    #[kani::proof]
    fn prove_round_up_to_ringgit_bounds_and_idempotency() {
        let x: i64 = kani::any();
        kani::assume(x <= i64::MAX - 100);
        let r = round_up_to_ringgit(x);
        if x <= 0 {
            assert!(r == 0);
        } else {
            assert!(r >= x && r - x < 100);
            assert!(r % 100 == 0);
            assert!(round_up_to_ringgit(r) == r);
        }
    }

    #[kani::proof]
    fn prove_exact_rational_ceiling_and_5_sen_monotonicity() {
        let a: i64 = kani::any();
        let b: i64 = kani::any();
        let rem: i64 = kani::any();
        kani::assume((0..=1_000_000_000).contains(&a));
        kani::assume((a..=1_000_000_000).contains(&b));
        kani::assume((1..=12).contains(&rem));
        let monthly_ceil_5 = |x: i64| -> i64 {
            if x <= 0 {
                0
            } else {
                round_up_to_5_sen((x + rem - 1) / rem)
            }
        };
        let fa = monthly_ceil_5(a);
        let fb = monthly_ceil_5(b);
        assert!(fa <= fb);
        assert!(fa % 5 == 0);
        assert!(fa * rem >= a);
    }
}
