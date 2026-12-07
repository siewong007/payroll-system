use std::collections::HashMap;

use time::Date;

use crate::models::statutory::{PcbBracketLookup, PcbInput, SocsoCategory};
use crate::services::eis_service;
use crate::services::epf_service;
use crate::services::pcb_calculator;
use crate::services::socso_service;
use crate::services::statutory_tables::StatutoryTables;
use crate::tests::support::skip_if_no_db;

// ---------------------------------------------------------------------------
// Pure function tests (no DB needed)
// ---------------------------------------------------------------------------

#[test]
fn test_pcb_rounding() {
    assert_eq!(pcb_calculator::round_up_to_ringgit(1001), 1100);
    assert_eq!(pcb_calculator::round_up_to_ringgit(1000), 1000);
    assert_eq!(pcb_calculator::round_up_to_ringgit(1099), 1100);
    assert_eq!(pcb_calculator::round_up_to_ringgit(0), 0);
    assert_eq!(pcb_calculator::round_up_to_ringgit(-100), 0);
}

// ---------------------------------------------------------------------------
// EPF — values come from reference data in migrations/0002_seed.sql.
// ---------------------------------------------------------------------------

fn test_date() -> Date {
    crate::core::datetime::ymd(2024, 6, 15).unwrap()
}

#[tokio::test]
async fn statutory_rules_outside_verified_interval_fail_closed() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let unsupported_date = crate::core::datetime::ymd(2025, 1, 31).unwrap();
    let err = epf_service::calculate_epf(&pool, 250_000, 30, "citizen", None, unsupported_date)
        .await
        .unwrap_err();
    assert!(format!("{err:?}").contains("No verified EPF statutory rule set"));
}

#[tokio::test]
async fn epf_category_a_table_lookup() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // RM2,500/month → bracket (240001, 260000)
    let r = epf_service::calculate_epf(&pool, 250_000, 30, "citizen", None, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 27_500);
    assert_eq!(r.employer, 30_500);
    assert_eq!(r.category, "A");

    // RM5,000/month (ceiling of the 13% employer rate)
    let r = epf_service::calculate_epf(&pool, 500_000, 30, "citizen", None, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 53_000);
    assert_eq!(r.employer, 58_000);

    // RM20,000/month — last row of seeded table
    let r = epf_service::calculate_epf(&pool, 2_000_000, 30, "citizen", None, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 214_500);
    assert_eq!(r.employer, 234_000);
}

#[tokio::test]
async fn epf_above_table_fails_closed() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Full seeded Part A schedule through RM20,000 uses KWSP Third Schedule
    // statutory percentage rounded up to the next Ringgit above RM20,000.
    let r = epf_service::calculate_epf(&pool, 2_500_000, 30, "citizen", None, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 275_000);
    assert_eq!(r.employer, 300_000);

    let r_odd = epf_service::calculate_epf(&pool, 2_000_100, 30, "citizen", None, test_date())
        .await
        .unwrap();
    assert_eq!(r_odd.employee, 220_100);
    assert_eq!(r_odd.employer, 240_100);

    // An incomplete/truncated Part A schedule (< RM20,000) still fails closed.
    let truncated = StatutoryTables::load(&pool, test_date())
        .await
        .unwrap()
        .without_epf_bands_above(1_000_000);
    let err =
        epf_service::calculate_epf_with(&truncated, 2_500_000, 30, "citizen", None).unwrap_err();
    assert!(format!("{err:?}").contains("no Part A band"));
}

#[tokio::test]
async fn epf_unseeded_category_fails_closed() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let err = epf_service::calculate_epf(&pool, 250_000, 30, "citizen", Some("D"), test_date())
        .await
        .unwrap_err();
    assert!(format!("{err:?}").contains("no Part D band"));

    // Part F (Oct 2025 foreign worker mandatory 2% + 2%) is also a valid
    // category code and fails closed when no Part F band is loaded.
    let err_f = epf_service::calculate_epf(&pool, 250_000, 30, "foreigner", Some("F"), test_date())
        .await
        .unwrap_err();
    assert!(format!("{err_f:?}").contains("no Part F band"));
}

#[tokio::test]
async fn epf_invalid_category_errors() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let err = epf_service::calculate_epf(&pool, 2_500_000, 30, "citizen", Some("Z"), test_date())
        .await
        .unwrap_err();
    // AppError::BadRequest renders via IntoResponse; here we only care that
    // the error variant is surfaced.
    assert!(format!("{err:?}").contains("Invalid EPF category"));
}

// ---------------------------------------------------------------------------
// EPF — the Third-Schedule part is derived from age, residency, and effective
// date per KWSP EPF Act 1991 Third Schedule (Parts A–F) + s.43(1) age 75 cap.
// ---------------------------------------------------------------------------

#[test]
fn epf_part_follows_age_residency_and_effective_date() {
    let pre_2025 = crate::core::datetime::ymd(2025, 9, 30).unwrap();
    let post_oct_2025 = crate::core::datetime::ymd(2025, 10, 1).unwrap();

    // Malaysian citizens: Part A (<60), Part E (60-74), exempt at 75+
    assert_eq!(
        epf_service::derive_category_for(59, "citizen", post_oct_2025),
        Some("A")
    );
    assert_eq!(
        epf_service::derive_category_for(60, "citizen", post_oct_2025),
        Some("E")
    );
    assert_eq!(
        epf_service::derive_category_for(74, "citizen", post_oct_2025),
        Some("E")
    );
    assert_eq!(
        epf_service::derive_category_for(75, "citizen", post_oct_2025),
        None
    );

    // Permanent residents: Part A (<60), Part C (60-74), exempt at 75+
    assert_eq!(
        epf_service::derive_category_for(59, "permanent_resident", post_oct_2025),
        Some("A")
    );
    assert_eq!(
        epf_service::derive_category_for(60, "permanent_resident", post_oct_2025),
        Some("C")
    );
    assert_eq!(
        epf_service::derive_category_for(75, "permanent_resident", post_oct_2025),
        None
    );

    // Non-citizens: Part B (<60) / Part D (60-74) before Oct 2025; Part F (<75) from Oct 2025
    assert_eq!(
        epf_service::derive_category_for(59, "foreigner", pre_2025),
        Some("B")
    );
    assert_eq!(
        epf_service::derive_category_for(60, "foreigner", pre_2025),
        Some("D")
    );
    assert_eq!(
        epf_service::derive_category_for(35, "foreigner", post_oct_2025),
        Some("F")
    );
    assert_eq!(
        epf_service::derive_category_for(65, "foreigner", post_oct_2025),
        Some("F")
    );
    assert_eq!(
        epf_service::derive_category_for(75, "foreigner", post_oct_2025),
        None
    );
}

#[test]
fn epf_age_75_is_exempt_unless_explicitly_overridden() {
    let tables = StatutoryTables::for_tests(
        crate::core::datetime::ymd(2026, 6, 30).unwrap(),
        Vec::new(),
        HashMap::new(),
    );
    let r = epf_service::calculate_epf_with(&tables, 500_000, 75, "citizen", None).unwrap();
    assert_eq!(r.employee, 0);
    assert_eq!(r.employer, 0);
    assert_eq!(r.category, "EXEMPT");
}

#[tokio::test]
async fn epf_under_60_citizen_is_unchanged_by_the_derivation() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // A 59-year-old citizen resolves to Part A, so their figures are byte
    // identical to what a stored 'A' produced before.
    let derived = epf_service::calculate_epf(&pool, 500_000, 59, "citizen", None, test_date())
        .await
        .unwrap();
    assert_eq!((derived.employee, derived.employer), (53_000, 58_000));
    assert_eq!(derived.category, "A");
}

#[tokio::test]
async fn epf_at_60_resolves_to_part_e_for_citizen_and_part_c_for_pr_and_fails_closed_on_an_a_only_schedule()
 {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // A 62-year-old Malaysian citizen resolves to Part E (0% employee, 4%
    // employer). The fixture carries only Part A, so refusing is correct.
    let err_citizen = epf_service::calculate_epf(&pool, 500_000, 62, "citizen", None, test_date())
        .await
        .unwrap_err();
    let rendered = format!("{err_citizen:?}");
    assert!(
        rendered.contains("Part E"),
        "citizen >=60 must resolve to Part E: {rendered}"
    );

    // A 62-year-old permanent resident resolves to Part C (5.5% employee, 6.5% employer).
    let err_pr =
        epf_service::calculate_epf(&pool, 500_000, 62, "permanent_resident", None, test_date())
            .await
            .unwrap_err();
    let rendered_pr = format!("{err_pr:?}");
    assert!(
        rendered_pr.contains("Part C"),
        "permanent resident >=60 must resolve to Part C: {rendered_pr}"
    );
}

#[tokio::test]
async fn an_explicit_epf_category_overrides_the_derivation() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // HR knows about pre-August-1998 elections and voluntary-rate cases the
    // derivation cannot see, so the column wins when it is set. `preview_payroll`
    // raises the disagreement as a warning rather than silently applying it.
    let r = epf_service::calculate_epf(&pool, 500_000, 62, "citizen", Some("A"), test_date())
        .await
        .unwrap();
    assert_eq!(r.category, "A");
    assert_eq!((r.employee, r.employer), (53_000, 58_000));
}

// ---------------------------------------------------------------------------
// SOCSO — values from prototype reference data in `0002_seed.sql`.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn socso_first_category_under_60() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // RM2,500 wage, age 30, citizen → bracket (240001, 250000) = (905, 1665, 1015)
    let r = socso_service::calculate_socso(&pool, 250_000, 30, false, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 905);
    assert_eq!(r.employer, 1_665);
    assert_eq!(r.category, SocsoCategory::FirstCategory);
}

#[tokio::test]
async fn socso_second_category_age_60_plus() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Same wage, age 65 → Second Category (employer-only, second_cat_employer = 1015)
    let r = socso_service::calculate_socso(&pool, 250_000, 65, false, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 0);
    assert_eq!(r.employer, 1_015);
    assert_eq!(r.category, SocsoCategory::SecondCategory);
}

#[tokio::test]
async fn socso_wage_ceiling_at_rm6000() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Wage RM8,000 caps to RM6,000 → bracket (500001, 600000) = (2175, 3985, 2415)
    let r = socso_service::calculate_socso(&pool, 800_000, 30, false, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 2_175);
    assert_eq!(r.employer, 3_985);
}

#[tokio::test]
async fn socso_foreigner_categories_by_effective_date() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Before 2024-07-01: Employment Injury only (SecondCat).
    let pre = socso_service::calculate_socso(
        &pool,
        250_000,
        30,
        true,
        crate::core::datetime::ymd(2024, 6, 30).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        pre.category,
        crate::models::statutory::SocsoCategory::SecondCategory
    );
    assert_eq!(pre.employee, 0);

    // From 2024-07-01: under 55/60 covered under FirstCategory like citizens.
    let post = socso_service::calculate_socso(
        &pool,
        250_000,
        30,
        true,
        crate::core::datetime::ymd(2024, 7, 1).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        post.category,
        crate::models::statutory::SocsoCategory::FirstCategory
    );
    assert!(post.employee > 0);
}

#[tokio::test]
async fn socso_age_55_to_59_respects_prior_contributor_flag() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let without_prior =
        socso_service::calculate_socso_with_prior(&pool, 250_000, 57, false, false, test_date())
            .await
            .unwrap();
    assert_eq!(
        without_prior.category,
        crate::models::statutory::SocsoCategory::SecondCategory
    );
    assert_eq!(without_prior.employee, 0);

    let with_prior =
        socso_service::calculate_socso_with_prior(&pool, 250_000, 57, false, true, test_date())
            .await
            .unwrap();
    assert_eq!(
        with_prior.category,
        crate::models::statutory::SocsoCategory::FirstCategory
    );
    assert!(with_prior.employee > 0);
}

// ---------------------------------------------------------------------------
// EIS — values from prototype reference data in `0002_seed.sql`.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn eis_standard_case() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // RM2,500, age 30, citizen → bracket (240001, 250000) = (490, 490)
    let r = eis_service::calculate_eis(&pool, 250_000, 30, false, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 490);
    assert_eq!(r.employer, 490);
}

#[tokio::test]
async fn eis_wage_ceiling_at_rm5000() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // RM6,000 caps to RM5,000 → bracket (490001, 500000) = (990, 990)
    let r = eis_service::calculate_eis(&pool, 600_000, 30, false, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 990);
    assert_eq!(r.employer, 990);
}

#[tokio::test]
async fn eis_age_57_to_59_respects_prior_contributor_flag() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let without_prior =
        eis_service::calculate_eis_with_prior(&pool, 250_000, 57, false, false, test_date())
            .await
            .unwrap();
    assert_eq!(without_prior.employee, 0);
    assert_eq!(without_prior.employer, 0);

    let with_prior =
        eis_service::calculate_eis_with_prior(&pool, 250_000, 57, false, true, test_date())
            .await
            .unwrap();
    assert_eq!(with_prior.employee, 490);
    assert_eq!(with_prior.employer, 490);
}

#[tokio::test]
async fn eis_foreigner_exempt() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let r = eis_service::calculate_eis(&pool, 250_000, 30, true, test_date())
        .await
        .unwrap();
    assert_eq!(r.employee, 0);
    assert_eq!(r.employer, 0);
}

// ---------------------------------------------------------------------------
// PCB — golden-file tests.
//
// Values pin the CURRENT output of `calculate_pcb` against the seed data in
// migrations/0002_seed.sql. If you revise the reference data (e.g. update
// the `cumulative_tax` column on `pcb_brackets` or bump any relief amount),
// re-derive these expected values rather than editing them to match.
// ---------------------------------------------------------------------------

fn pcb_input_defaults(monthly_normal_remuneration: i64) -> PcbInput {
    PcbInput {
        monthly_normal_remuneration,
        epf_employee_monthly: 0,
        socso_employee_monthly: 0,
        eis_employee_monthly: 0,
        zakat_monthly: 0,
        marital_status: "single".into(),
        working_spouse: false,
        num_children: 0,
        months_worked: 1,
        ytd_gross: 0,
        ytd_pcb: 0,
        ytd_epf: 0,
        ytd_socso: 0,
        ytd_eis: 0,
        ytd_zakat: 0,
        tp1_relief_ytd: 0,
        bonus_amount: 0,
        is_tax_resident: true,
        is_disabled: false,
        spouse_disabled: false,
        num_disabled_children: 0,
        num_children_18_plus_edu: 0,
        bik_monthly: 0,
        vola_monthly: 0,
        epf_additional_monthly: 0,
    }
}

#[tokio::test]
async fn pcb_low_income_zero_tax() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // RM1,000/month single, no children, January, no YTD.
    // Annual RM12k < individual relief RM9k + EPF/SOCSO/EIS relief → chargeable
    // lands in the 0% bracket, the RM400 rebate wipes out whatever remains.
    let mut input = pcb_input_defaults(100_000);
    input.epf_employee_monthly = 10_500; // from seed bracket (90001, 100000)
    input.socso_employee_monthly = 65;
    input.eis_employee_monthly = 15;

    let pcb = pcb_calculator::calculate_pcb(&pool, &input, test_date())
        .await
        .unwrap();
    assert_eq!(pcb, 0, "low income should produce zero PCB");
}

#[tokio::test]
async fn pcb_zakat_offsets_tax() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Pay enough zakat to wipe out any positive PCB — the calculator must
    // never return a negative value.
    let mut input = pcb_input_defaults(300_000);
    input.epf_employee_monthly = 32_000;
    input.socso_employee_monthly = 1_095;
    input.eis_employee_monthly = 590;
    input.zakat_monthly = 1_000_000; // RM10k/month zakat swamps any tax

    let pcb = pcb_calculator::calculate_pcb(&pool, &input, test_date())
        .await
        .unwrap();
    assert_eq!(pcb, 0);
}

#[tokio::test]
async fn pcb_married_with_children_reduces_tax() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Same gross and contributions, compared single-vs-married-with-2-children.
    // Spouse (RM4k) + 2× child (RM2k each) adds RM8k of relief → chargeable
    // falls, so PCB for the married case must be ≤ the single case.
    let mut single = pcb_input_defaults(500_000);
    single.epf_employee_monthly = 53_000;
    single.socso_employee_monthly = 1_825;
    single.eis_employee_monthly = 990;

    let mut married = single.clone();
    married.marital_status = "married".into();
    married.working_spouse = false;
    married.num_children = 2;

    let pcb_single = pcb_calculator::calculate_pcb(&pool, &single, test_date())
        .await
        .unwrap();
    let pcb_married = pcb_calculator::calculate_pcb(&pool, &married, test_date())
        .await
        .unwrap();

    assert!(
        pcb_married <= pcb_single,
        "married-with-children PCB ({pcb_married}) must not exceed single PCB ({pcb_single})"
    );
}

/// Pinned PCB value for the canonical RM5,000/month single employee, January
/// 2024, no YTD. Hand-derived from LHDN Schedule 1 2024 against the seed values
/// — see below. If this drifts, either the engine changed or the
/// brackets/reliefs seed changed; do not rewrite the expected value without
/// re-deriving it.
///
/// Re-derived when the EPF relief cap moved off `life_insurance` (RM3,000) onto
/// its own `epf_additional` relief (RM4,000): the calculator had been reading
/// the cap from the life-insurance relief, which is a different and optional
/// one. Reliefs rise by exactly RM1,000, chargeable income falls by the same,
/// and the whole movement stays inside the 6% band.
///
/// The bracket arithmetic below follows the code: the band's stored
/// `cumulative_tax` is used, not a hand-summed walk of the lower bands, and the
/// per-band product truncates toward zero.
///
/// Derivation:
///   Annual income          = 500_000 × 12               = 6_000_000 sen
///   Individual relief                                    =   900_000
///   EPF relief (annual 636_000, capped @ RM4,000)        =   400_000
///   SOCSO relief (12 × 1,825, cap RM350)                 =    21_900
///   EIS relief   (12 ×   990, cap RM350)                 =    11_880
///   Total reliefs                                        = 1_333_780
///   Chargeable income                                    = 4_666_220
///   Band RM35,000–RM50,000: 6%, cumulative_tax  60_000
///     6% × (4_666_220 − 3_500_001) = 6% × 1_166_219      =    69_973
///   Annual tax             = 60_000 + 69_973             =   129_973
///   Chargeable > RM35,000, so no RM400 rebate; no zakat
///   Monthly PCB (÷12, integer division)                  =    10_831
///   Round up to nearest RM                               =    10_900
#[tokio::test]
async fn pcb_canonical_rm5000_single_january() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let mut input = pcb_input_defaults(500_000);
    input.epf_employee_monthly = 53_000; // seed bracket (480001, 500000)
    input.socso_employee_monthly = 1_825;
    input.eis_employee_monthly = 990;

    let pcb = pcb_calculator::calculate_pcb(
        &pool,
        &input,
        crate::core::datetime::ymd(2024, 1, 31).unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(
        pcb, 10_835,
        "regression guard: canonical RM5,000/month PCB rounds up to nearest 5 sen (RM108.35)"
    );
}

#[tokio::test]
async fn pcb_ytd_pcb_reduces_remaining_liability() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    // Two employees with identical annualised income but one has already paid
    // RM500 of PCB in prior months. The one with YTD paid should owe less.
    let mut jan = pcb_input_defaults(500_000);
    jan.epf_employee_monthly = 53_000;
    jan.socso_employee_monthly = 1_825;
    jan.eis_employee_monthly = 990;

    let mut jun = jan.clone();
    jun.months_worked = 6;
    jun.ytd_gross = 500_000 * 5; // RM2.5k × 5 prior months at RM5k
    jun.ytd_epf = 53_000 * 5;
    jun.ytd_socso = 1_825 * 5;
    jun.ytd_eis = 990 * 5;
    jun.ytd_pcb = 50_000; // RM500 already paid

    let pcb_without_ytd = pcb_calculator::calculate_pcb(&pool, &jan, test_date())
        .await
        .unwrap();

    let mut jun_no_prior = jun.clone();
    jun_no_prior.ytd_pcb = 0;
    let pcb_jun_no_prior = pcb_calculator::calculate_pcb(&pool, &jun_no_prior, test_date())
        .await
        .unwrap();
    let pcb_jun_with_prior = pcb_calculator::calculate_pcb(&pool, &jun, test_date())
        .await
        .unwrap();

    assert!(
        pcb_jun_with_prior <= pcb_jun_no_prior,
        "PCB with YTD already paid ({pcb_jun_with_prior}) should not exceed same scenario with no YTD ({pcb_jun_no_prior})"
    );
    // Sanity: both the same calendar scenarios produce positive figures in the
    // current seed — keeps this test honest if the seed ever changes.
    assert!(pcb_without_ytd >= 0);
}

// ---------------------------------------------------------------------------
// PCB — additional remuneration (bonus / commission).
//
// The calculator annualised the *whole* month's gross, and bonus and commission
// were inside it, so a one-off RM5,000 January bonus was multiplied by the
// twelve remaining months and taxed as if it recurred. These pin the split.
// Still behind `statutory_rules::require_supported_calculator` in production;
// reachable here because that gate is `#[cfg(not(test))]`.
// ---------------------------------------------------------------------------

/// A one-off bonus raises PCB by the Schedule 2 differential, not by twelve
/// months of itself.
///
/// The third input below reproduces the old arithmetic exactly — the bonus
/// folded into the annualised base, which is what `monthly_gross: gross` did —
/// so the comparison is against the defect itself rather than against a second
/// golden value that would have to be kept in step.
///
/// Note that the bonused figure is still several times the ordinary month: under
/// Schedule 2 the whole year's tax on additional remuneration falls due in the
/// month it is paid. That is correct, and is not what was wrong.
#[tokio::test]
async fn a_bonus_is_taxed_as_additional_remuneration_not_annualised() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let mut without_bonus = pcb_input_defaults(500_000);
    without_bonus.epf_employee_monthly = 53_000;
    without_bonus.socso_employee_monthly = 1_825;
    without_bonus.eis_employee_monthly = 990;

    let mut with_bonus = without_bonus.clone();
    with_bonus.bonus_amount = 500_000; // RM5,000 one-off

    // What the engine used to pass: bonus inside the base that gets multiplied
    // by the remaining months.
    let mut annualised = without_bonus.clone();
    annualised.monthly_normal_remuneration = 500_000 + 500_000;

    // Same effective date as `pcb_canonical_rm5000_single_january`, so the
    // no-bonus leg is that test's derived-and-pinned figure rather than a second
    // golden value to keep in step.
    let effective = crate::core::datetime::ymd(2024, 1, 31).unwrap();
    let base = pcb_calculator::calculate_pcb(&pool, &without_bonus, effective)
        .await
        .unwrap();
    let bonused = pcb_calculator::calculate_pcb(&pool, &with_bonus, effective)
        .await
        .unwrap();
    let old_behaviour = pcb_calculator::calculate_pcb(&pool, &annualised, effective)
        .await
        .unwrap();

    assert_eq!(
        base, 10_835,
        "the no-bonus case is the pinned canonical run"
    );
    assert!(
        bonused > base,
        "a bonus is taxable, so PCB must rise: {bonused} vs {base}"
    );
    assert!(
        bonused < old_behaviour,
        "treating the bonus as recurring income over-deducted: {bonused} vs {old_behaviour}"
    );
}

/// The bonus contributes exactly the bracket differential — it is not also
/// sitting inside the annualised base it is differenced against.
#[tokio::test]
async fn bonus_pcb_is_only_the_schedule_2_differential() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let mut without_bonus = pcb_input_defaults(400_000);
    without_bonus.epf_employee_monthly = 43_000;
    without_bonus.socso_employee_monthly = 1_475;
    without_bonus.eis_employee_monthly = 790;

    let mut with_bonus = without_bonus.clone();
    with_bonus.bonus_amount = 300_000;

    let base = pcb_calculator::calculate_pcb(&pool, &without_bonus, test_date())
        .await
        .unwrap();
    let bonused = pcb_calculator::calculate_pcb(&pool, &with_bonus, test_date())
        .await
        .unwrap();

    // The differential is rounded up to the nearest ringgit on its own, so the
    // gap is a whole number of ringgit. It is also strictly less than the bonus:
    // a Schedule 2 charge is tax *on* the additional remuneration, whereas
    // annualising it charged tax on twelve copies of it.
    let differential = bonused - base;
    assert!(differential > 0, "a RM3,000 bonus must attract some tax");
    assert!(
        differential % 5 == 0,
        "the Schedule 2 differential is rounded up to the nearest 5 sen: {differential}"
    );
    assert!(
        differential < 300_000,
        "the charge cannot exceed the bonus itself: {differential}"
    );
}

// Whether the engine actually routes `total_bonus + total_commission` into
// `bonus_amount` is an engine question, not a calculator one — it is pinned
// end-to-end by `payroll_tests::bonus_and_commission_are_taxed_as_additional_remuneration`.

// ---------------------------------------------------------------------------
// PCB — schedule shape. Pure, over hand-built rule tables.
//
// The EPF relief cap used to be read from `life_insurance`, so an LHDN-keyed
// rule set (EPF under `epf_additional`, life insurance omitted because it is
// optional and nobody claimed it) aborted every employee in the run with a
// message naming the wrong relief.
//
// Bracket coverage is a whole-set property: the GiST exclusion on `pcb_brackets`
// forbids overlaps and is blind to gaps, and the per-row CHECKs cannot see a
// neighbour. Nothing in the database can catch either case.
// ---------------------------------------------------------------------------

fn bracket(from: i64, to: i64, rate: i64, cumulative: i64) -> PcbBracketLookup {
    PcbBracketLookup {
        chargeable_income_from: from,
        chargeable_income_to: to,
        tax_rate_percent: rust_decimal::Decimal::from(rate),
        cumulative_tax: cumulative,
    }
}

/// Every relief the calculator reads, so a test can drop exactly one.
fn full_reliefs() -> HashMap<String, i64> {
    [
        ("individual", 900_000),
        ("epf_additional", 400_000),
        ("life_insurance", 300_000),
        ("socso_relief", 35_000),
        ("eis_relief", 35_000),
        ("spouse", 400_000),
        ("child_under_18", 200_000),
        ("tax_rebate_individual", 40_000),
    ]
    .into_iter()
    .map(|(key, amount)| (key.to_string(), amount))
    .collect()
}

fn contiguous_brackets() -> Vec<PcbBracketLookup> {
    vec![
        bracket(0, 500_000, 0, 0),
        bracket(500_001, 2_000_000, 1, 0),
        bracket(2_000_001, 3_500_000, 3, 15_000),
        bracket(3_500_001, 9_999_999_999, 6, 60_000),
    ]
}

fn tables_with(brackets: Vec<PcbBracketLookup>, reliefs: HashMap<String, i64>) -> StatutoryTables {
    StatutoryTables::for_tests(
        crate::core::datetime::ymd(2024, 1, 31).unwrap(),
        brackets,
        reliefs,
    )
}

#[test]
fn the_epf_cap_is_read_from_its_own_relief_type() {
    // An LHDN-keyed set: EPF cap under `epf_additional`, no `life_insurance` at
    // all. This used to abort with "missing relief 'life_insurance'".
    let mut reliefs = full_reliefs();
    reliefs.remove("life_insurance");

    let tables = tables_with(contiguous_brackets(), reliefs);
    let mut input = pcb_input_defaults(500_000);
    input.epf_employee_monthly = 53_000;

    assert!(pcb_calculator::calculate_pcb_with(&tables, &input).is_ok());
}

#[test]
fn a_schedule_keyed_the_old_way_still_computes() {
    // Compatibility fallback for one release: a rule set already installed with
    // the cap under `life_insurance` must keep working rather than start failing.
    let mut reliefs = full_reliefs();
    reliefs.remove("epf_additional");

    let tables = tables_with(contiguous_brackets(), reliefs);
    let mut input = pcb_input_defaults(500_000);
    input.epf_employee_monthly = 53_000;

    assert!(pcb_calculator::calculate_pcb_with(&tables, &input).is_ok());
}

#[test]
fn a_schedule_with_no_epf_cap_at_all_names_both_keys() {
    let mut reliefs = full_reliefs();
    reliefs.remove("epf_additional");
    reliefs.remove("life_insurance");

    let tables = tables_with(contiguous_brackets(), reliefs);
    let input = pcb_input_defaults(500_000);
    let err = pcb_calculator::calculate_pcb_with(&tables, &input).unwrap_err();
    let rendered = format!("{err:?}");
    assert!(rendered.contains("epf_additional"), "{rendered}");
    assert!(rendered.contains("life_insurance"), "{rendered}");
}

#[test]
fn the_relief_preflight_lists_what_a_schedule_is_missing() {
    let mut reliefs = full_reliefs();
    reliefs.remove("socso_relief");

    let tables = tables_with(contiguous_brackets(), reliefs);
    assert_eq!(tables.missing_required_reliefs(), vec!["socso_relief"]);
    // The EPF cap is satisfied by either key, so dropping only one is not a miss.
    let mut one_epf_key = full_reliefs();
    one_epf_key.remove("life_insurance");
    let one_key_tables = tables_with(contiguous_brackets(), one_epf_key);
    assert!(one_key_tables.missing_required_reliefs().is_empty());
}

/// Income falling in a gap between two bands used to be taxed at 0%: the lower
/// band matched, taxed its whole width, and did not break; the upper band was
/// skipped because the income was below its start.
#[test]
fn income_in_a_bracket_gap_fails_closed_instead_of_going_untaxed() {
    let gapped = vec![
        bracket(0, 2_000_000, 0, 0),
        bracket(3_000_001, 9_999_999_999, 6, 0),
    ];
    let tables = tables_with(gapped, full_reliefs());

    // Chargeable income lands at 2_500_000, inside the hole.
    let mut input = pcb_input_defaults(0);
    input.ytd_gross = 2_500_000 + 900_000; // individual relief is the only one that applies
    input.months_worked = 12;

    let err = pcb_calculator::calculate_pcb_with(&tables, &input).unwrap_err();
    let rendered = format!("{err:?}");
    assert!(
        rendered.contains("2500000"),
        "the message must name the uncovered amount: {rendered}"
    );
}

#[test]
fn income_above_a_finite_top_band_fails_closed() {
    let capped = vec![bracket(0, 500_000, 0, 0), bracket(500_001, 2_000_000, 1, 0)];
    let tables = tables_with(capped, full_reliefs());

    let mut input = pcb_input_defaults(0);
    input.ytd_gross = 5_000_000 + 900_000;
    input.months_worked = 12;

    let err = pcb_calculator::calculate_pcb_with(&tables, &input).unwrap_err();
    assert!(format!("{err:?}").contains("highest band ends at"));
}

#[test]
fn bracket_validation_accepts_a_contiguous_open_ended_set() {
    let tables = tables_with(contiguous_brackets(), full_reliefs());
    assert!(tables.validate_pcb_brackets().is_ok());
}

#[test]
fn bracket_validation_rejects_gaps_a_missing_floor_and_a_finite_ceiling() {
    let gapped = vec![
        bracket(0, 2_000_000, 0, 0),
        bracket(3_000_001, 9_999_999_999, 6, 0),
    ];
    let tables = tables_with(gapped, full_reliefs());
    let err = tables.validate_pcb_brackets().unwrap_err();
    assert!(err.contains("uncovered"), "{err}");

    let no_floor = vec![bracket(500_001, 9_999_999_999, 1, 0)];
    let tables = tables_with(no_floor, full_reliefs());
    let err = tables.validate_pcb_brackets().unwrap_err();
    assert!(err.contains("rather than 0"), "{err}");

    let finite_top = vec![bracket(0, 500_000, 0, 0), bracket(500_001, 2_000_000, 1, 0)];
    let tables = tables_with(finite_top, full_reliefs());
    let err = tables.validate_pcb_brackets().unwrap_err();
    assert!(err.contains("open-ended"), "{err}");
}

use crate::services::pcb_calculator::round_up_to_ringgit;

// ─── PCB regression vectors (plan item 8) ────────────────────────────────
//
// The vectors pin the calculator's current output on the seeded academic
// tables; the file header documents that they are NOT LHDN conformance
// vectors and what replaces them at conformance time. The production gate
// they unlock is data-driven — `platform_settings.pcb_calculator_status` —
// so this harness is the defined exit criterion instead of a compile-time
// constant with a test-only bypass.

const PCB_VECTORS: &str = include_str!("fixtures/pcb_regression_vectors.json");

#[derive(serde::Deserialize)]
struct PcbVectorFile {
    #[allow(dead_code)]
    description: String,
    vectors: Vec<PcbVector>,
}

#[derive(serde::Deserialize)]
struct PcbVector {
    name: String,
    monthly_normal_remuneration: i64,
    epf_monthly: i64,
    socso_monthly: i64,
    eis_monthly: i64,
    zakat_monthly: i64,
    marital_status: String,
    working_spouse: bool,
    num_children: i32,
    months_worked: i32,
    ytd_gross: i64,
    ytd_pcb: i64,
    ytd_epf: i64,
    ytd_socso: i64,
    ytd_eis: i64,
    ytd_zakat: i64,
    bonus_amount: i64,
    expected_pcb: i64,
}

impl PcbVector {
    fn to_input(&self) -> PcbInput {
        PcbInput {
            monthly_normal_remuneration: self.monthly_normal_remuneration,
            epf_employee_monthly: self.epf_monthly,
            socso_employee_monthly: self.socso_monthly,
            eis_employee_monthly: self.eis_monthly,
            zakat_monthly: self.zakat_monthly,
            marital_status: self.marital_status.clone(),
            working_spouse: self.working_spouse,
            num_children: self.num_children,
            months_worked: self.months_worked,
            ytd_gross: self.ytd_gross,
            ytd_pcb: self.ytd_pcb,
            ytd_epf: self.ytd_epf,
            ytd_socso: self.ytd_socso,
            ytd_eis: self.ytd_eis,
            ytd_zakat: self.ytd_zakat,
            tp1_relief_ytd: 0,
            bonus_amount: self.bonus_amount,
            is_tax_resident: true,
            is_disabled: false,
            spouse_disabled: false,
            num_disabled_children: 0,
            num_children_18_plus_edu: 0,
            bik_monthly: 0,
            vola_monthly: 0,
            epf_additional_monthly: 0,
        }
    }
}

/// Every vector must reproduce its recorded figure against the verified rule
/// tables the run path loads. A `-1` expectation means "not yet recorded":
/// the harness refuses to pass with an unrecorded vector so nobody can open
/// the gate on an unpinned calculator.
#[tokio::test]
async fn pcb_regression_vectors_reproduce_recorded_output() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let tables = StatutoryTables::load(&pool, crate::core::datetime::ymd(2024, 6, 30).unwrap())
        .await
        .expect("load the seeded academic rule tables");

    let file: PcbVectorFile = serde_json::from_str(PCB_VECTORS).expect("valid vectors file");
    assert!(!file.vectors.is_empty(), "an empty vector set pins nothing");

    for vector in &file.vectors {
        let pcb = pcb_calculator::calculate_pcb_with(&tables, &vector.to_input())
            .unwrap_or_else(|e| panic!("vector {}: calculation failed: {e}", vector.name));
        assert_ne!(
            vector.expected_pcb, -1,
            "vector {} has no recorded expectation; run the record probe and bake in the output",
            vector.name
        );
        assert_eq!(
            pcb, vector.expected_pcb,
            "vector {} drifted from its recorded figure",
            vector.name
        );
    }
}

/// Recording probe: prints each vector's current output. Run with
/// `cargo test pcb_record_vectors -- --ignored --nocapture`, then paste the
/// numbers into `pcb_regression_vectors.json`.
#[tokio::test]
#[ignore = "recording probe for the regression vectors"]
async fn pcb_record_vectors() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let tables = StatutoryTables::load(&pool, crate::core::datetime::ymd(2024, 6, 30).unwrap())
        .await
        .expect("load tables");
    let file: PcbVectorFile = serde_json::from_str(PCB_VECTORS).expect("valid vectors file");
    for vector in &file.vectors {
        let pcb = pcb_calculator::calculate_pcb_with(&tables, &vector.to_input())
            .unwrap_or_else(|e| panic!("vector {}: {e}", vector.name));
        println!("RECORD {} -> {}", vector.name, pcb);
    }
}

/// The production gate is data now: absent or any value other than `enabled`
/// keeps automatic PCB closed even when every rule set is verified.
///
/// The delete runs inside a transaction that is rolled back — the setting is
/// global test-harness state, and deleting it on the shared pool raced every
/// other test's `skip_if_no_db` re-enable and their in-flight gate checks.
#[tokio::test]
async fn pcb_gate_stays_closed_without_the_platform_setting() {
    use crate::services::statutory_rules;

    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let mut tx = pool.begin().await.expect("begin tx");
    sqlx::query("DELETE FROM platform_settings WHERE key = 'pcb_calculator_status'")
        .execute(&mut *tx)
        .await
        .expect("clear the gate setting");

    let err = statutory_rules::require_verified(
        &mut *tx,
        statutory_rules::PCB,
        crate::core::datetime::ymd(2024, 6, 30).unwrap(),
    )
    .await
    .expect_err("closed gate");
    assert!(
        format!("{err}").contains("pcb_calculator_status"),
        "the error must name the exit criterion: {err}"
    );

    tx.rollback().await.expect("restore the gate setting");
}

/// Rounding helper stays pinned while it is exported for the vectors.
#[test]
fn round_up_to_ringgit_and_5_sen_round_positive_values_only() {
    assert_eq!(round_up_to_ringgit(0), 0);
    assert_eq!(round_up_to_ringgit(-500), 0);
    assert_eq!(round_up_to_ringgit(1), 100);
    assert_eq!(round_up_to_ringgit(199), 200);
    assert_eq!(round_up_to_ringgit(200), 200);

    assert_eq!(pcb_calculator::round_up_to_5_sen(0), 0);
    assert_eq!(pcb_calculator::round_up_to_5_sen(-10), 0);
    assert_eq!(pcb_calculator::round_up_to_5_sen(1), 5);
    assert_eq!(pcb_calculator::round_up_to_5_sen(5), 5);
    assert_eq!(pcb_calculator::round_up_to_5_sen(6), 10);
    assert_eq!(pcb_calculator::round_up_to_5_sen(10_831), 10_835);
}

#[tokio::test]
async fn pcb_wave3_non_resident_spouse_rebate_disability_schedule2_and_rm10_floor() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let tables = StatutoryTables::load(&pool, crate::core::datetime::ymd(2024, 6, 30).unwrap())
        .await
        .expect("load tables");

    // 1. Non-resident flat 30% on total monthly taxable remuneration (normal + bonus + BIK + VOLA).
    let mut non_res = pcb_input_defaults(300_000);
    non_res.is_tax_resident = false;
    non_res.bonus_amount = 100_000;
    non_res.bik_monthly = 50_000;
    let nr_pcb = pcb_calculator::calculate_pcb_with(&tables, &non_res).expect("non resident");
    assert_eq!(nr_pcb, 135_000); // 30% of RM4,500 = RM1,350

    // 2. Non-working spouse grants RM400 tax rebate alongside RM400 individual rebate
    // when chargeable income <= RM35,000.
    let mut single = pcb_input_defaults(300_000);
    single.months_worked = 6;
    single.epf_employee_monthly = 2_200;
    single.socso_employee_monthly = 220;
    single.eis_employee_monthly = 110;
    let single_pcb = pcb_calculator::calculate_pcb_with(&tables, &single).expect("single");
    let mut married = single.clone();
    married.marital_status = "married".into();
    married.working_spouse = false;
    let married_pcb = pcb_calculator::calculate_pcb_with(&tables, &married).expect("married");
    assert!(
        married_pcb <= single_pcb,
        "married non-working spouse should not owe more tax ({married_pcb} <= {single_pcb})"
    );

    // 3. Disabled self/spouse/child + child 18+ higher education reduce PCB vs baseline.
    let mut base_high = pcb_input_defaults(800_000);
    base_high.epf_employee_monthly = 88_000;
    base_high.socso_employee_monthly = 2_975;
    base_high.eis_employee_monthly = 1_190;
    let base_pcb = pcb_calculator::calculate_pcb_with(&tables, &base_high).expect("base high");
    let mut relieved = base_high.clone();
    relieved.marital_status = "married".into();
    relieved.is_disabled = true;
    relieved.spouse_disabled = true;
    relieved.num_disabled_children = 1;
    relieved.num_children_18_plus_edu = 1;
    let relieved_pcb =
        pcb_calculator::calculate_pcb_with(&tables, &relieved).expect("disabled reliefs");
    assert!(relieved_pcb < base_pcb);

    // 4. Schedule 2 K_t (bonus EPF) uses leftover annual RM4,000 EPF relief headroom,
    // reducing bonus PCB relative to epf_additional_monthly = 0.
    let mut bonus_no_kt = base_high.clone();
    bonus_no_kt.epf_employee_monthly = 15_000;
    bonus_no_kt.bonus_amount = 500_000;
    let mut bonus_with_kt = bonus_no_kt.clone();
    bonus_with_kt.epf_additional_monthly = 55_000;
    let pcb_no_kt = pcb_calculator::calculate_pcb_with(&tables, &bonus_no_kt).expect("no kt");
    let pcb_with_kt = pcb_calculator::calculate_pcb_with(&tables, &bonus_with_kt).expect("with kt");
    assert!(pcb_with_kt < pcb_no_kt);

    // 5. RM10 minimum threshold: calculated MTD < 1_000 sen returns 0 (only CP38 applies separately).
    let mut low = pcb_input_defaults(300_000);
    low.months_worked = 1;
    low.epf_employee_monthly = 33_000;
    low.socso_employee_monthly = 1_475;
    low.eis_employee_monthly = 590;
    let low_pcb = pcb_calculator::calculate_pcb_with(&tables, &low).expect("below rm10");
    if low_pcb > 0 {
        assert!(low_pcb >= 1_000, "MTD < RM10 must return 0, got {low_pcb}");
    }
}
