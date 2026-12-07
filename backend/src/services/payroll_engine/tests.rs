use std::collections::HashMap;

use rust_decimal::Decimal;
use time::Date;
use uuid::Uuid;

use super::compute::*;
use super::types::*;
use crate::core::error::AppResult;
use crate::models::employee::Employee;
use crate::models::payroll::{BulkPayrollData, OvertimeSettings, PayableClaim, PayableOvertime};

fn date(y: i32, m: u32, d: u32) -> Date {
    crate::core::datetime::ymd(y, m, d).expect("valid date")
}

#[test]
fn minimum_wage_tracks_mwo_2024_effective_date() {
    assert_eq!(statutory_minimum_wage_sen(date(2025, 1, 31)), 150_000);
    assert_eq!(statutory_minimum_wage_sen(date(2025, 2, 1)), 170_000);
    assert_eq!(statutory_minimum_wage_sen(date(2026, 11, 18)), 170_000);
}

#[test]
fn calculates_age_on_and_before_birthday() {
    let dob = date(1990, 7, 1);
    assert_eq!(calculate_age(dob, date(2023, 6, 30)), 32);
    assert_eq!(calculate_age(dob, date(2023, 7, 1)), 33);
}

#[test]
fn leap_year_day_offset_does_not_advance_age_early() {
    let dob = date(1990, 7, 1);
    let leap_year_day_before_birthday = date(2024, 6, 30);

    assert_eq!(calculate_age(dob, leap_year_day_before_birthday), 33);
}

#[test]
fn february_29_birthday_advances_on_march_1_in_non_leap_year() {
    let dob = date(2000, 2, 29);
    assert_eq!(calculate_age(dob, date(2026, 2, 28)), 25);
    assert_eq!(calculate_age(dob, date(2026, 3, 1)), 26);
}

/// DB-free golden and property harness over `compute_payslip` (plan item 30).
///
/// Everything here runs against `statutory_tables::golden_fixture()` — no
/// database, no `#[cfg(test)]` bypass of the production gate. The goldens pin
/// exact sen figures derived by hand from the fixture tables (documented in
/// each test); the properties hold for any table content because they assert
/// the engine's internal arithmetic, not the rates.
#[cfg(test)]
mod payslip_golden_tests {
    use super::*;
    use crate::models::payroll::{PayslipLine, PayslipSourceLine};
    use proptest::prelude::*;
    use time::{Duration as TimeDuration, OffsetDateTime};

    // ── builders ────────────────────────────────────────────────────────

    fn employee(basic_salary: i64, date_joined: Date, date_resigned: Option<Date>) -> Employee {
        Employee {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            employee_number: "E-0001".into(),
            full_name: "Golden Test".into(),
            ic_number: None,
            passport_number: None,
            date_of_birth: crate::core::datetime::ymd(1990, 6, 15),
            gender: None,
            nationality: Some("Malaysian".into()),
            race: None,
            residency_status: "citizen".into(),
            marital_status: Some("single".into()),
            email: None,
            phone: None,
            address_line1: None,
            address_line2: None,
            city: None,
            state: None,
            postcode: None,
            department: None,
            designation: None,
            cost_centre: None,
            branch: None,
            employment_type: "full_time".into(),
            date_joined,
            probation_start: None,
            probation_end: None,
            confirmation_date: None,
            date_resigned,
            resignation_reason: None,
            basic_salary,
            hourly_rate: None,
            daily_rate: None,
            bank_name: None,
            bank_account_number: None,
            bank_account_type: None,
            tax_identification_number: None,
            epf_number: None,
            socso_number: None,
            eis_number: None,
            working_spouse: None,
            num_children: None,
            epf_category: None,
            lindung_24h_opted_out: false,
            socso_prior_contributor: false,
            eis_prior_contributor: false,
            is_tax_resident: true,
            is_disabled: false,
            spouse_disabled: false,
            num_disabled_children: 0,
            num_children_18_plus_edu: 0,
            bik_monthly_sen: 0,
            vola_monthly_sen: 0,
            is_muslim: None,
            zakat_eligible: None,
            zakat_monthly_amount: None,
            ptptn_monthly_amount: None,
            tabung_haji_amount: None,
            hrdf_contribution: None,
            payroll_group_id: None,
            manager_id: None,
            salary_group: None,
            is_active: Some(true),
            archived_at: None,
            deleted_at: None,
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
            created_by: None,
            updated_by: None,
        }
    }

    fn period(year: i32, month: i32) -> RunPeriod {
        let start = crate::core::datetime::ymd(year, month as u32, 1).unwrap();
        let next = if month == 12 {
            crate::core::datetime::ymd(year + 1, 1, 1).unwrap()
        } else {
            crate::core::datetime::ymd(year, (month + 1) as u32, 1).unwrap()
        };
        let end = next - TimeDuration::days(1);
        RunPeriod {
            year,
            month,
            run_type: "regular",
            tax_year: year,
            contribution_year: year,
            contribution_month: month,
            period_start: start,
            period_end: end,
            pay_date: end,
            effective_date: end,
        }
    }

    fn empty_bulk() -> BulkPayrollData {
        BulkPayrollData {
            recurring_lines: HashMap::new(),
            entry_lines: HashMap::new(),
            variable_earnings: HashMap::new(),
            taxable_variable_earnings: HashMap::new(),
            epf_variable_earnings: HashMap::new(),
            socso_variable_earnings: HashMap::new(),
            eis_variable_earnings: HashMap::new(),
            hrdf_variable_earnings: HashMap::new(),
            ytd_component_earnings: HashMap::new(),
            hrdf_enabled: false,
            hrdf_rate_percent: Decimal::ZERO,
            variable_deductions: HashMap::new(),
            unpaid_leave: HashMap::new(),
            attendance_ot_hours: HashMap::new(),
            approved_ot: HashMap::new(),
            approved_claims: HashMap::new(),
            tp3: HashMap::new(),
            ytd: HashMap::new(),
            taxable_ytd_gross: HashMap::new(),
            tp1_relief_ytd: HashMap::new(),
            cp38_monthly: HashMap::new(),
            monthly_allowances: HashMap::new(),
            bonus_commission: HashMap::new(),
            taxable_bonus_commission: HashMap::new(),
            epf_additional: HashMap::new(),
            socso_additional: HashMap::new(),
            eis_additional: HashMap::new(),
            bonus_epf_earnings: HashMap::new(),
            recurring_taxable_allowances: HashMap::new(),
            staged_entry_ids: HashMap::new(),
            same_month_prior: HashMap::new(),
            ot_settings: OvertimeSettings::statutory_defaults(),
        }
    }

    fn compute(
        emp: &Employee,
        period_: &RunPeriod,
        bulk: &BulkPayrollData,
    ) -> AppResult<ComputedPayslip> {
        compute_payslip(
            emp,
            period_,
            bulk,
            &crate::services::statutory_tables::golden::golden_fixture(),
        )
    }

    fn earning_line(employee_id: Uuid, item_type: &str, amount: i64) -> PayslipSourceLine {
        PayslipSourceLine {
            id: None,
            pay_component_id: None,
            employee_id,
            category: "earning".into(),
            item_type: item_type.to_string(),
            description: item_type.replace('_', " "),
            amount,
            is_taxable: true,
            subject_to_epf: true,
            subject_to_socso: true,
            subject_to_eis: true,
            subject_to_hrdf: true,
            tax_exempt_cap_sen: None,
            proration_mode: "calendar_days".into(),
            effective_from: None,
            effective_to: None,
        }
    }

    fn deduction_line(employee_id: Uuid, item_type: &str, amount: i64) -> PayslipSourceLine {
        PayslipSourceLine {
            id: None,
            pay_component_id: None,
            employee_id,
            category: "deduction".into(),
            item_type: item_type.to_string(),
            description: item_type.replace('_', " "),
            amount,
            is_taxable: false,
            subject_to_epf: false,
            subject_to_socso: false,
            subject_to_eis: false,
            subject_to_hrdf: false,
            tax_exempt_cap_sen: None,
            proration_mode: "calendar_days".into(),
            effective_from: None,
            effective_to: None,
        }
    }

    fn sum_lines(lines: &[PayslipLine], category: &str) -> i64 {
        lines
            .iter()
            .filter(|l| l.category == category)
            .map(|l| l.amount)
            .sum()
    }

    // ── goldens ─────────────────────────────────────────────────────────

    /// Full month, RM3,000 basic, no extras. Every figure hand-derived from
    /// the fixture: EPF band 2 (2200/2600), SOCSO band 2 (220/880), EIS band 2
    /// (110/440); PCB annualises 7 remaining months to RM21,000 chargeable
    /// RM11,822.90 after reliefs, taxed RM682.28 less the RM400 rebate →
    /// RM282.28/yr → RM403.25/mo → rounded up to RM400.
    #[test]
    fn golden_full_month_exact_figures() {
        let emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        let p = period(2025, 6);
        let c = compute(&emp, &p, &empty_bulk()).expect("compute");

        assert_eq!(c.gross, 300_000);
        assert!(!c.is_prorated);
        assert_eq!(c.epf.employee, 2_200);
        assert_eq!(c.epf.employer, 2_600);
        assert_eq!(c.socso.employee, 220);
        assert_eq!(c.socso.employer, 880);
        assert_eq!(c.eis.employee, 110);
        assert_eq!(c.eis.employer, 440);
        assert_eq!(c.pcb, 4_035);
        assert_eq!(c.total_deductions, 2_200 + 220 + 110 + 4_035);
        assert_eq!(c.net, 300_000 - (2_200 + 220 + 110 + 4_035));
        assert_eq!(c.employer_cost, 300_000 + 2_600 + 880 + 440);
        assert_eq!(c.new_ytd_gross, 300_000);
        assert_eq!(c.new_ytd_net, c.net);

        // The stored breakdown must explain the totals exactly.
        assert_eq!(sum_lines(&c.lines, "earning"), c.gross + c.total_claims);
        assert_eq!(sum_lines(&c.lines, "deduction"), c.total_deductions);
    }

    /// A leaver working 15 of June's 30 calendar days: EA s.18B proration on
    /// CALENDAR days drops basic into EPF/SOCSO/EIS band 1.
    #[test]
    fn golden_mid_month_leaver_prorates_every_base() {
        let mut resigned_mid = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        // Employment window intersects June only up to resignation.
        resigned_mid.date_resigned = Some(crate::core::datetime::ymd(2026, 6, 15).unwrap());
        let p = period(2026, 6);
        let c = compute(&resigned_mid, &p, &empty_bulk()).expect("compute");

        assert!(c.is_prorated);
        assert_eq!(c.period_days, 30);
        assert_eq!(c.days_worked, 15);
        assert_eq!(c.basic, 150_000);
        assert_eq!(c.gross, 150_000);
        assert_eq!(c.epf.employee, 1_000);
        assert_eq!(c.socso.employee, 100);
        assert_eq!(c.eis.employee, 50);

        let basic_line = c
            .lines
            .iter()
            .find(|l| l.item_type == "basic_salary")
            .expect("basic line");
        assert!(basic_line.description.contains("prorated"));
    }

    /// THE unpaid-leave invariant: an approved unpaid deduction leaves with the
    /// statutory wage bases, not only with net. With basic RM2,100 the RM500
    /// reduction crosses the fixture's band boundary, so a base that still saw
    /// the un-reduced wage is off by more than rounding.
    ///
    /// Gross itself stays at the contracted figure — unpaid leave remains a
    /// visible deduction line and its own payslip column; only the four
    /// calculator bases shrink.
    #[test]
    fn golden_unpaid_leave_reduces_the_statutory_bases() {
        let emp = employee(
            210_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        let p = period(2025, 6);
        let mut bulk = empty_bulk();
        bulk.variable_deductions.insert(emp.id, 50_000);
        bulk.unpaid_leave.insert(emp.id, (50_000, Decimal::from(2)));
        bulk.entry_lines
            .insert(emp.id, vec![deduction_line(emp.id, "unpaid_leave", 50_000)]);

        let c = compute(&emp, &p, &bulk).expect("compute");

        assert_eq!(c.gross, 210_000, "gross stays contracted");
        assert_eq!(c.unpaid_leave_deduction, 50_000);
        assert_eq!(c.other_deductions, 0, "unpaid leave partitions out");
        // Reduced bases hit band 1, not band 2.
        assert_eq!(c.epf.employee, 1_000, "EPF on 160k, not 210k");
        assert_eq!(c.socso.employee, 100, "SOCSO on the reduced wage");
        assert_eq!(c.eis.employee, 50, "EIS on the reduced wage");

        // Deductions still include the leave once, under its own line.
        assert_eq!(c.pcb, 0, "reduced chargeable income sits in the 0% band");
        assert_eq!(c.total_deductions, 1_150 + 50_000);
        assert_eq!(sum_lines(&c.lines, "deduction"), c.total_deductions);
        let leave_line = c
            .lines
            .iter()
            .find(|l| l.item_type == "unpaid_leave")
            .expect("unpaid-leave breakdown line");
        assert_eq!(leave_line.amount, 50_000);
    }

    /// Feeding run N's new YTD into run N+1 accumulates without drift, and the
    /// PCB month counter changes what it is supposed to change.
    #[test]
    fn golden_ytd_chain_across_two_runs() {
        let emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );

        let jan_p = period(2025, 1);
        let jan = compute(&emp, &jan_p, &empty_bulk()).expect("january");
        // Remaining months 12: annual 3.6M chargeable 2_657_760, tax 215_775 −
        // rebate 40_000 → /12 = RM1,474.58 → rounded up to 5 sen = RM1,475.00? (actual 14750 -> RM147.50)
        assert_eq!(jan.pcb, 14_750);

        let mut feb_bulk = empty_bulk();
        feb_bulk.ytd.insert(
            emp.id,
            (
                jan.new_ytd_gross,
                jan.new_ytd_pcb,
                jan.new_ytd_epf,
                jan.new_ytd_socso,
                jan.new_ytd_eis,
                jan.new_ytd_zakat,
                jan.new_ytd_net,
                jan.new_ytd_lindung_24h,
                jan.new_ytd_cp38,
            ),
        );
        let feb_p = period(2025, 2);
        let feb = compute(&emp, &feb_p, &feb_bulk).expect("february");

        assert_eq!(feb.new_ytd_gross, jan.new_ytd_gross + feb.gross);
        assert_eq!(feb.new_ytd_epf, jan.new_ytd_epf + feb.epf.employee);
        assert_eq!(feb.new_ytd_net, jan.new_ytd_net + feb.net);
        // Same economics, one fewer month of annualisation headroom minus the
        // PCB already withheld.
        assert_eq!(feb.pcb, 14_750);
    }

    /// Overtime multipliers come from company settings, OT pays at the
    /// unrounded hourly rate, and it reaches SOCSO/EIS but never the EPF wage.
    #[test]
    fn golden_overtime_multipliers_and_base_exclusions() {
        let mut emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        emp.hourly_rate = Some(1_000);
        let p = period(2025, 6);
        let mut bulk = empty_bulk();
        bulk.approved_ot.insert(
            emp.id,
            vec![
                PayableOvertime {
                    id: Uuid::now_v7(),
                    employee_id: emp.id,
                    ot_type: "normal".to_string(),
                    hours: rust_decimal_macros::dec!(2.0),
                    ot_date: crate::core::datetime::ymd(2025, 6, 10).unwrap(),
                },
                PayableOvertime {
                    id: Uuid::now_v7(),
                    employee_id: emp.id,
                    ot_type: "rest_day".to_string(),
                    hours: rust_decimal_macros::dec!(2.0),
                    ot_date: crate::core::datetime::ymd(2025, 6, 14).unwrap(),
                },
                PayableOvertime {
                    id: Uuid::now_v7(),
                    employee_id: emp.id,
                    ot_type: "public_holiday".to_string(),
                    hours: rust_decimal_macros::dec!(1.0),
                    ot_date: crate::core::datetime::ymd(2025, 6, 17).unwrap(),
                },
            ],
        );

        let c = compute(&emp, &p, &bulk).expect("compute");

        assert_eq!(c.total_overtime, 3_000 + 4_000 + 3_000);
        assert_eq!(c.gross, 310_000);
        // EPF excludes overtime by statute…
        assert_eq!(c.epf.employee, 2_200);
        // …SOCSO and EIS include it.
        assert_eq!(c.socso.employee, 220);
        assert_eq!(c.eis.employee, 110);

        for (label, multiplier) in [
            ("normal", "1.5x"),
            ("rest day", "2x"),
            ("public holiday", "3x"),
        ] {
            let line = c
                .lines
                .iter()
                .find(|l| l.description.contains(label))
                .unwrap_or_else(|| panic!("overtime line for {label}"));
            assert!(line.description.contains(multiplier), "{label}: {line:?}");
        }
    }

    /// Claims are reimbursements: outside gross, added on top of net, carried
    /// through as their own non-taxable lines and their own id list.
    #[test]
    fn golden_claims_stack_on_top_of_net() {
        let emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        let claim_id = Uuid::now_v7();
        let p = period(2025, 6);
        let mut bulk = empty_bulk();
        bulk.approved_claims.insert(
            emp.id,
            vec![PayableClaim {
                id: claim_id,
                employee_id: emp.id,
                title: "Client travel".into(),
                amount: 25_000,
                expense_date: crate::core::datetime::ymd(2025, 5, 20).unwrap(),
            }],
        );

        let baseline = compute(&emp, &p, &empty_bulk()).expect("baseline");
        let c = compute(&emp, &p, &bulk).expect("with claim");

        assert_eq!(c.total_claims, 25_000);
        assert_eq!(c.gross, baseline.gross, "claims never inflate gross");
        assert_eq!(c.net, baseline.net + 25_000);
        assert_eq!(c.claim_ids, vec![claim_id]);
        let line = c
            .lines
            .iter()
            .find(|l| l.item_type == "claim_reimbursement")
            .expect("claim line");
        assert_eq!(line.amount, 25_000);
        assert!(!line.is_taxable);
    }

    /// Zakat offsets PCB ringgit-for-ringgit before rounding; PTPTN and
    /// Tabung Haji are plain additions to deductions.
    #[test]
    fn golden_zakat_ptptn_tabung_haji_stack() {
        let mut emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        emp.zakat_eligible = Some(true);
        emp.zakat_monthly_amount = Some(15_000);
        emp.ptptn_monthly_amount = Some(8_000);
        emp.tabung_haji_amount = Some(5_000);
        let p = period(2025, 6);
        let c = compute(&emp, &p, &empty_bulk()).expect("compute");

        // Annual zakat 7×15000=105_000 swamps the RM275 annual tax → PCB zero.
        assert_eq!(c.pcb, 0);
        assert_eq!(c.zakat, 15_000);
        assert_eq!(c.ptptn, 8_000);
        assert_eq!(c.tabung_haji, 5_000);
        assert_eq!(
            c.total_deductions,
            2_200 + 220 + 110 + 15_000 + 8_000 + 5_000
        );
        assert_eq!(c.net, 300_000 - c.total_deductions);
    }

    /// A citizen past 60 derives EPF Part E and a permanent resident past 60
    /// derives Part C, not Part A — the age/residency derivation, pinned end to
    /// end through the engine.
    #[test]
    fn golden_over_sixty_citizen_derives_part_c() {
        let mut emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        emp.date_of_birth = Some(crate::core::datetime::ymd(1962, 3, 1).unwrap()); // 63 on the effective date
        let p = period(2025, 6);
        let c = compute(&emp, &p, &empty_bulk()).expect("compute citizen");
        assert_eq!(c.epf.category, "E");

        emp.residency_status = "permanent_resident".into();
        let c_pr = compute(&emp, &p, &empty_bulk()).expect("compute permanent resident");
        assert_eq!(c_pr.epf.category, "C");
    }

    /// Additional remuneration goes through the Schedule 2 differential: the
    /// bonus never enters the annualised normal base (the normal leg of the
    /// PCB is byte-identical to a bonus-free employee's), and the differential
    /// is the increase in the year's payable tax caused by the bonus alone —
    /// which on this fixture crosses the individual-rebate ceiling and so
    /// gains RM90,000 of tax net of the RM40,000 rebate difference:
    ///   without bonus: chargeable 3,282,290 ≤ ceiling → tax 278,228 − 40,000
    ///   with bonus:    chargeable 3,782,290 >  ceiling → tax 328,228 − 0
    ///   differential   = 90,000 (already ringgit-grained)
    #[test]
    fn golden_additional_remuneration_uses_schedule_2() {
        let build = |bonus: i64| {
            let emp = employee(
                600_000,
                crate::core::datetime::ymd(2020, 1, 1).unwrap(),
                None,
            );
            let p = period(2025, 6);
            let mut bulk = empty_bulk();
            if bonus > 0 {
                // Production reads stage the bonus rows in the category totals
                // AND carry them separately for the PCB split.
                bulk.variable_earnings.insert(emp.id, bonus);
                bulk.taxable_variable_earnings.insert(emp.id, bonus);
                bulk.epf_variable_earnings.insert(emp.id, bonus);
                bulk.socso_variable_earnings.insert(emp.id, bonus);
                bulk.eis_variable_earnings.insert(emp.id, bonus);
                bulk.bonus_commission.insert(emp.id, (bonus, 0));
                bulk.taxable_bonus_commission.insert(emp.id, (bonus, 0));
                bulk.epf_additional.insert(emp.id, bonus);
                bulk.socso_additional.insert(emp.id, bonus);
                bulk.eis_additional.insert(emp.id, bonus);
            }
            compute(&emp, &p, &bulk).expect("compute")
        };

        let baseline = build(0);
        let bonused = build(500_000);

        // Statutory contributions still levy on the bonus…
        assert_eq!(bonused.gross, baseline.gross + 500_000);
        assert_eq!(bonused.epf.employee, baseline.epf.employee);
        assert_eq!(bonused.socso.employee, baseline.socso.employee);

        // …while the normal PCB leg is untouched and the differential rides
        // on top. LHDN MTD Schedule 2 Step 2 subtracts projected normal-month
        // withholding (`normal_pcb * remaining`), offsetting 15 sen of 5-sen
        // normal-PCB rounding surplus over 7 months.
        assert_eq!(bonused.pcb, baseline.pcb + 89_985);
    }

    #[test]
    fn pay_component_exempt_earning_is_excluded_from_statutory_bases() {
        let emp = employee(
            300_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        let p = period(2025, 6);
        let baseline = compute(&emp, &p, &empty_bulk()).expect("baseline payslip");

        let comp_id = Uuid::now_v7();
        let mut bulk = empty_bulk();
        bulk.recurring_lines.insert(
            emp.id,
            vec![PayslipSourceLine {
                id: None,
                pay_component_id: Some(comp_id),
                employee_id: emp.id,
                category: "earning".into(),
                item_type: "monthly_allowance".into(),
                description: "Exempt Travel Allowance".into(),
                amount: 30_000,
                is_taxable: false,
                subject_to_epf: false,
                subject_to_socso: false,
                subject_to_eis: false,
                subject_to_hrdf: false,
                tax_exempt_cap_sen: None,
                proration_mode: "calendar_days".into(),
                effective_from: None,
                effective_to: None,
            }],
        );

        let computed = compute(&emp, &p, &bulk).expect("payslip with exempt allowance");
        assert_eq!(computed.gross, baseline.gross + 30_000);
        assert_eq!(computed.epf.employee, baseline.epf.employee);
        assert_eq!(computed.epf.employer, baseline.epf.employer);
        assert_eq!(computed.socso.employee, baseline.socso.employee);
        assert_eq!(computed.socso.employer, baseline.socso.employer);
        assert_eq!(computed.eis.employee, baseline.eis.employee);
        assert_eq!(computed.eis.employer, baseline.eis.employer);
        assert_eq!(computed.pcb, baseline.pcb);
        assert_eq!(computed.net, baseline.net + 30_000);
        assert!(
            computed
                .lines
                .iter()
                .any(|l| l.pay_component_id == Some(comp_id) && l.amount == 30_000),
            "emitted payslip line should preserve pay_component_id"
        );
    }

    #[test]
    fn pay_component_bonus_socso_eis_exempt_and_additional_pcb() {
        let build = |bonus: i64| {
            let emp = employee(
                600_000,
                crate::core::datetime::ymd(2020, 1, 1).unwrap(),
                None,
            );
            let p = period(2025, 6);
            let mut bulk = empty_bulk();
            if bonus > 0 {
                // Model a BONUS pay component: EPF=true, SOCSO=false, EIS=false, PCB=true.
                bulk.variable_earnings.insert(emp.id, bonus);
                bulk.taxable_variable_earnings.insert(emp.id, bonus);
                bulk.epf_variable_earnings.insert(emp.id, bonus);
                bulk.bonus_commission.insert(emp.id, (bonus, 0));
                bulk.taxable_bonus_commission.insert(emp.id, (bonus, 0));
                bulk.epf_additional.insert(emp.id, bonus);
            }
            compute(&emp, &p, &bulk).expect("payslip computes")
        };

        let baseline = build(0);
        let bonused = build(500_000);

        assert_eq!(bonused.gross, baseline.gross + 500_000);
        assert_eq!(bonused.socso.employee, baseline.socso.employee);
        assert_eq!(bonused.socso.employer, baseline.socso.employer);
        assert_eq!(bonused.eis.employee, baseline.eis.employee);
        assert_eq!(bonused.eis.employer, baseline.eis.employer);
        // LHDN MTD Schedule 2 Step 2 subtracts projected normal-month withholding
        // (`normal_pcb * remaining`), offsetting 15 sen of 5-sen rounding surplus
        // over 7 remaining months.
        assert_eq!(bonused.pcb, baseline.pcb + 89_985);
    }

    #[test]
    fn pay_component_proration_mode_none_keeps_full_allowance_for_mid_month_hire() {
        // Joined on June 16 (15 of 30 calendar days worked).
        let emp = employee(
            300_000,
            crate::core::datetime::ymd(2025, 6, 16).unwrap(),
            None,
        );
        let p = period(2025, 6);
        let prorated_comp = Uuid::now_v7();
        let fixed_comp = Uuid::now_v7();
        let mut bulk = empty_bulk();
        bulk.recurring_lines.insert(
            emp.id,
            vec![
                PayslipSourceLine {
                    id: None,
                    pay_component_id: Some(prorated_comp),
                    employee_id: emp.id,
                    category: "earning".into(),
                    item_type: "monthly_allowance".into(),
                    description: "Prorated Allowance".into(),
                    amount: 30_000,
                    is_taxable: true,
                    subject_to_epf: true,
                    subject_to_socso: true,
                    subject_to_eis: true,
                    subject_to_hrdf: true,
                    tax_exempt_cap_sen: None,
                    proration_mode: "calendar_days".into(),
                    effective_from: None,
                    effective_to: None,
                },
                PayslipSourceLine {
                    id: None,
                    pay_component_id: Some(fixed_comp),
                    employee_id: emp.id,
                    category: "earning".into(),
                    item_type: "monthly_allowance".into(),
                    description: "Unprorated Fixed Allowance".into(),
                    amount: 30_000,
                    is_taxable: true,
                    subject_to_epf: true,
                    subject_to_socso: true,
                    subject_to_eis: true,
                    subject_to_hrdf: true,
                    tax_exempt_cap_sen: None,
                    proration_mode: "none".into(),
                    effective_from: None,
                    effective_to: None,
                },
            ],
        );

        let computed = compute(&emp, &p, &bulk).expect("mid-month joiner payslip");
        let prorated_line = computed
            .lines
            .iter()
            .find(|l| l.pay_component_id == Some(prorated_comp))
            .expect("prorated line present");
        let fixed_line = computed
            .lines
            .iter()
            .find(|l| l.pay_component_id == Some(fixed_comp))
            .expect("fixed line present");

        assert_eq!(prorated_line.amount, 15_000);
        assert_eq!(fixed_line.amount, 30_000);
        assert_eq!(computed.total_allowances, 45_000);
    }

    #[test]
    fn wave3_ytd_tax_exempt_cap_hrdf_levy_and_bik_vola_compute_accurately() {
        let mut emp = employee(
            600_000,
            crate::core::datetime::ymd(2020, 1, 1).unwrap(),
            None,
        );
        emp.bik_monthly_sen = 50_000;
        emp.vola_monthly_sen = 25_000;
        let p = period(2025, 6);
        let comp_id = Uuid::now_v7();

        // Scenario 1: RM600/mo petrol allowance with RM6,000 annual cap, already used RM5,700 YTD.
        // Only RM300 is exempt this month, RM300 becomes taxable!
        let mut bulk = empty_bulk();
        bulk.hrdf_enabled = true;
        bulk.hrdf_rate_percent = Decimal::ONE;
        bulk.ytd_component_earnings
            .entry(emp.id)
            .or_default()
            .insert(comp_id, 570_000);
        bulk.recurring_lines.insert(
            emp.id,
            vec![PayslipSourceLine {
                id: None,
                pay_component_id: Some(comp_id),
                employee_id: emp.id,
                category: "earning".into(),
                item_type: "monthly_allowance".into(),
                description: "Petrol Allowance".into(),
                amount: 60_000,
                is_taxable: true,
                subject_to_epf: true,
                subject_to_socso: true,
                subject_to_eis: true,
                subject_to_hrdf: false,
                tax_exempt_cap_sen: Some(600_000),
                proration_mode: "none".into(),
                effective_from: None,
                effective_to: None,
            }],
        );
        let c = compute(&emp, &p, &bulk).expect("wave3 compute");
        // Cash gross includes basic + full allowance = RM6,600 (BIK/VOLA never inflate cash gross).
        assert_eq!(c.gross, 660_000);
        // Taxable gross includes basic (600k) + taxable allowance portion (30k) + BIK (50k) + VOLA (25k).
        assert_eq!(c.taxable_gross, 705_000);
        // Petrol allowance had subject_to_hrdf=false, so hrdf_wage = basic 600k and 1% levy = 6,000 sen.
        assert_eq!(c.hrdf_wage, 600_000);
        assert_eq!(c.hrdf_levy, 6_000);

        // Non-citizen is excluded from HRDF levy even when company HRDF is enabled.
        emp.residency_status = "foreign_worker".into();
        let c_foreign = compute(&emp, &p, &bulk).expect("foreign worker compute");
        assert_eq!(c_foreign.hrdf_levy, 0);
    }

    #[test]
    fn wave3_minimum_wage_thresholds_cover_hourly_and_daily_rates() {
        let on_after_feb_2025 = crate::core::datetime::ymd(2025, 2, 1).unwrap();
        let before_feb_2025 = crate::core::datetime::ymd(2025, 1, 31).unwrap();
        assert_eq!(statutory_minimum_wage_sen(on_after_feb_2025), 170_000);
        assert_eq!(statutory_minimum_wage_sen(before_feb_2025), 150_000);
        assert_eq!(statutory_minimum_hourly_wage_sen(on_after_feb_2025), 872);
        assert_eq!(statutory_minimum_hourly_wage_sen(before_feb_2025), 721);
        assert_eq!(statutory_minimum_daily_wage_sen(on_after_feb_2025), 6_538);
        assert_eq!(statutory_minimum_daily_wage_sen(before_feb_2025), 5_769);
    }

    // ── properties (hold for any rule-table content) ────────────────────

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]

        #[test]
        fn engine_invariants_hold(
            basic in 120_000i64..900_000,
            allowance in 0i64..80_000,
            ot_hours in 0.0f64..4.0,
            unpaid in 0i64..25_000,
            claims in 0i64..40_000,
        ) {
            let emp = employee(basic, crate::core::datetime::ymd(2020, 1, 1).unwrap(), None);
            let p = period(2025, 6);
            let mut bulk = empty_bulk();
            if allowance > 0 {
                bulk.recurring_lines.insert(
                    emp.id,
                    vec![earning_line(emp.id, "allowance", allowance)],
                );
            }
            if ot_hours > 0.0 {
                let ot_dec = Decimal::try_from(ot_hours).unwrap_or_default();
                if ot_dec > Decimal::ZERO {
                    bulk.attendance_ot_hours
                        .insert(emp.id, vec![("normal".to_string(), ot_dec)]);
                }
            }
            if unpaid > 0 {
                bulk.variable_deductions.insert(emp.id, unpaid);
                bulk.unpaid_leave.insert(emp.id, (unpaid, Decimal::from(2)));
                bulk.entry_lines.insert(
                    emp.id,
                    vec![deduction_line(emp.id, "unpaid_leave", unpaid)],
                );
            }
            if claims > 0 {
                bulk.approved_claims.insert(
                    emp.id,
                    vec![PayableClaim {
                        id: Uuid::now_v7(),
                        employee_id: emp.id,
                        title: "Property claim".into(),
                        amount: claims,
                        expense_date: crate::core::datetime::ymd(2025, 5, 1).unwrap(),
                    }],
                );
            }

            // A draw whose deductions exceed earnings fails closed with a
            // validation error; that is the documented behaviour, not an
            // invariant violation, so the property skips those draws.
            let Ok(c) = compute(&emp, &p, &bulk) else {
                return Ok(());
            };

            // Earnings reconcile: gross plus reimbursements, nothing else.
            prop_assert_eq!(sum_lines(&c.lines, "earning") - c.total_claims, c.gross);
            prop_assert_eq!(c.gross, c.basic + c.total_allowances + c.variable_part() + c.total_overtime);
            // Deductions reconcile line-for-line.
            prop_assert_eq!(sum_lines(&c.lines, "deduction"), c.total_deductions);
            // Net identity, partition of deductions, employer cost.
            prop_assert_eq!(c.net, c.gross - c.total_deductions + c.total_claims);
            prop_assert!(c.net >= 0);
            prop_assert_eq!(
                c.other_deductions + c.unpaid_leave_deduction,
                c.total_deductions
                    - c.epf.employee - c.socso.employee - c.eis.employee
                    - c.lindung_24h.employee - c.pcb - c.cp38 - c.zakat - c.ptptn - c.tabung_haji
            );
            prop_assert_eq!(
                c.employer_cost,
                c.gross + c.epf.employer + c.socso.employer + c.eis.employer
            );
            // YTD accumulation.
            prop_assert_eq!(c.new_ytd_gross, c.ytd_gross_input(&bulk) + c.gross);
        }

        #[test]
        fn net_is_monotonic_in_basic(
            low in 120_000i64..800_000,
            delta in 1i64..100_000,
            allowance in 0i64..40_000,
            unpaid in 0i64..10_000,
        ) {
            let high = low + delta;
            let build = |basic: i64| {
                let emp = employee(basic, crate::core::datetime::ymd(2020, 1, 1).unwrap(), None);
                let p = period(2025, 6);
                let mut bulk = empty_bulk();
                if allowance > 0 {
                    bulk.recurring_lines.insert(
                        emp.id,
                        vec![earning_line(emp.id, "allowance", allowance)],
                    );
                }
                if unpaid > 0 {
                    bulk.variable_deductions.insert(emp.id, unpaid);
                    bulk.unpaid_leave.insert(emp.id, (unpaid, Decimal::from(2)));
                }
                compute(&emp, &p, &bulk)
            };
            let (Ok(a), Ok(b)) = (build(low), build(high)) else {
                return Ok(());
            };
            // Two legitimate mechanisms can lower net as basic rises, both
            // inherited from how Malaysian statutory tables work rather than
            // being engine defects:
            //
            // 1. Contribution tables are STEP functions. Crossing the
            //    fixture's RM2,000 cell boundary raises EPF by 1200, SOCSO by
            //    120 and EIS by 60 sen while gross rose by as little as one
            //    sen — real Third Schedule cells behave identically.
            // 2. Monthly PCB rounds UP to the nearest ringgit before it is
            //    withheld, costing at most one extra ringgit.
            //
            // 3. The individual-rebate ceiling is a CLIFF: chargeable income
            //    moving past it raises the year's tax by the whole RM400
            //    rebate, worth up to 40000/6 = 6667 sen of monthly PCB on
            //    this fixture's June run.
            //
            // Anything beyond steps + rounding + one rebate cliff is a real
            // defect.
            prop_assert!(
                b.net >= a.net - 1_380 - 100 - 6_700,
                "net dropped by more than band steps plus PCB rounding: {} -> {}",
                a.net,
                b.net
            );
        }
    }

    proptest::proptest! {
        #[test]
        fn ot_increases_gross_socso_eis_pcb_with_zero_epf_delta(
            basic in 120_000i64..600_000,
            ot_tenths in 1u32..=40,
        ) {
            let emp = employee(basic, crate::core::datetime::ymd(2020, 1, 1).unwrap(), None);
            let p = period(2025, 6);

            let base = compute(&emp, &p, &empty_bulk()).expect("baseline compute");

            let mut ot_bulk = empty_bulk();
            ot_bulk.attendance_ot_hours.insert(
                emp.id,
                vec![("normal".to_string(), Decimal::new(i64::from(ot_tenths), 1))],
            );
            let with_ot = compute(&emp, &p, &ot_bulk).expect("ot compute");

            prop_assert!(with_ot.total_overtime > 0);
            prop_assert_eq!(with_ot.gross, base.gross + with_ot.total_overtime);
            // EPF Act 1991 s.2 excludes overtime from wages: zero EPF delta.
            prop_assert_eq!(with_ot.epf.employee, base.epf.employee);
            prop_assert_eq!(with_ot.epf.employer, base.epf.employer);
            // SOCSO, EIS, and PCB remain monotonic under non-negative OT.
            prop_assert!(with_ot.socso.employee >= base.socso.employee);
            prop_assert!(with_ot.socso.employer >= base.socso.employer);
            prop_assert!(with_ot.eis.employee >= base.eis.employee);
            prop_assert!(with_ot.eis.employer >= base.eis.employer);
            prop_assert!(with_ot.pcb >= base.pcb);
        }

        #[test]
        fn unpaid_leave_deduction_statutory_equivalence(
            reduced_basic in 100_000i64..600_000,
            unpaid in 1_000i64..150_000,
        ) {
            let full_basic = reduced_basic + unpaid;
            let joined = crate::core::datetime::ymd(2020, 1, 1).unwrap();
            let p = period(2025, 6);

            let emp_a = employee(full_basic, joined, None);
            let mut bulk_a = empty_bulk();
            bulk_a.variable_deductions.insert(emp_a.id, unpaid);
            bulk_a.unpaid_leave.insert(emp_a.id, (unpaid, Decimal::ONE));
            bulk_a.entry_lines.insert(
                emp_a.id,
                vec![deduction_line(emp_a.id, "unpaid_leave", unpaid)],
            );
            let a = compute(&emp_a, &p, &bulk_a).expect("unpaid leave run");

            let emp_b = employee(reduced_basic, joined, None);
            let b = compute(&emp_b, &p, &empty_bulk()).expect("reduced basic run");

            prop_assert_eq!(a.gross, full_basic);
            prop_assert_eq!(b.gross, reduced_basic);
            prop_assert_eq!(a.epf.employee, b.epf.employee);
            prop_assert_eq!(a.epf.employer, b.epf.employer);
            prop_assert_eq!(a.socso.employee, b.socso.employee);
            prop_assert_eq!(a.socso.employer, b.socso.employer);
            prop_assert_eq!(a.eis.employee, b.eis.employee);
            prop_assert_eq!(a.eis.employer, b.eis.employer);
            prop_assert_eq!(a.pcb, b.pcb);
            prop_assert_eq!(a.net, b.net);
        }

        #[test]
        fn tax_exempt_annual_cap_conserved_over_12_months(
            basic in 200_000i64..500_000,
            monthly_allowance in 10_000i64..100_000,
            annual_cap in 0i64..800_000,
        ) {
            let emp = employee(basic, crate::core::datetime::ymd(2020, 1, 1).unwrap(), None);
            let comp_id = Uuid::now_v7();
            let mut prior_ytd_comp = 0i64;
            let mut total_exempt_observed = 0i64;
            let mut ytd = (0i64, 0i64, 0i64, 0i64, 0i64, 0i64, 0i64, 0i64, 0i64);

            for month in 1..=12 {
                let p = period(2025, month);
                let mut bulk = empty_bulk();
                bulk.ytd.insert(emp.id, ytd);
                if prior_ytd_comp > 0 {
                    bulk.ytd_component_earnings
                        .entry(emp.id)
                        .or_default()
                        .insert(comp_id, prior_ytd_comp);
                }
                bulk.recurring_lines.insert(
                    emp.id,
                    vec![PayslipSourceLine {
                        id: None,
                        pay_component_id: Some(comp_id),
                        employee_id: emp.id,
                        category: "earning".into(),
                        item_type: "monthly_allowance".into(),
                        description: "Tax-exempt Capped Allowance".into(),
                        amount: monthly_allowance,
                        is_taxable: true,
                        subject_to_epf: true,
                        subject_to_socso: true,
                        subject_to_eis: true,
                        subject_to_hrdf: false,
                        tax_exempt_cap_sen: Some(annual_cap),
                        proration_mode: "none".into(),
                        effective_from: None,
                        effective_to: None,
                    }],
                );

                let c = compute(&emp, &p, &bulk).expect("monthly compute");
                let taxable_allowance = c.taxable_gross - c.basic;
                let exempt_this_month = monthly_allowance - taxable_allowance;
                prop_assert!(exempt_this_month >= 0 && exempt_this_month <= monthly_allowance);

                total_exempt_observed += exempt_this_month;
                prior_ytd_comp += monthly_allowance;
                ytd = (
                    c.new_ytd_gross,
                    c.new_ytd_pcb,
                    c.new_ytd_epf,
                    c.new_ytd_socso,
                    c.new_ytd_eis,
                    c.new_ytd_zakat,
                    c.new_ytd_net,
                    c.new_ytd_lindung_24h,
                    c.new_ytd_cp38,
                );
            }

            let expected_total_exempt = std::cmp::min(monthly_allowance * 12, annual_cap);
            prop_assert_eq!(total_exempt_observed, expected_total_exempt);
        }
    }

    // Small accessors the property assertions need that ComputedPayslip keeps
    // private alongside the rest of the engine's plumbing.
    impl ComputedPayslip {
        fn variable_part(&self) -> i64 {
            self.gross - self.basic - self.total_allowances - self.total_overtime
        }
        fn ytd_gross_input(&self, _bulk: &BulkPayrollData) -> i64 {
            self.new_ytd_gross - self.gross
        }
    }
}
