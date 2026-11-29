use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;

use super::types::{ComputedPayslip, RunInputs, RunPeriod, checked_add_money, checked_sub_money};
use crate::core::error::{AppError, AppResult};
use crate::models::employee::Employee;
use crate::models::payroll::{
    BulkPayrollData, PayableClaim, PayableOvertime, PayrollDiagnostic, PayslipLine,
    checked_round_sen,
};
use crate::models::statutory::{EisContribution, EpfContribution, PcbInput, SocsoContribution};
use crate::services::statutory_tables::StatutoryTables;
use crate::services::{
    eis_service, epf_service, lindung_24h_service, pcb_calculator, socso_service,
};

/// Compute every employee, collecting failures instead of stopping at the first.
///
/// A run used to abort on the first employee whose figures could not be
/// produced â€” an over-staged deduction, a wage outside the verified bands â€” so
/// the operator fixed one, re-ran, and met the next. All of them are returned
/// together here.
pub(super) fn compute_all(
    employees: &[Employee],
    period: &RunPeriod,
    inputs: &RunInputs,
) -> (Vec<ComputedPayslip>, Vec<PayrollDiagnostic>) {
    let mut computed = Vec::with_capacity(employees.len());
    let mut failures = Vec::new();

    for emp in employees {
        match compute_payslip(emp, period, &inputs.bulk, &inputs.statutory) {
            Ok(payslip) => computed.push(payslip),
            Err(err) => failures.push(PayrollDiagnostic::for_employee(
                "employee_calculation_failed",
                err.client_response().1,
                emp.id,
                emp.employee_number.clone(),
                emp.full_name.clone(),
            )),
        }
    }

    (computed, failures)
}

/// Compute a single employee's payslip. Pure â€” no database access.
///
/// Split out from persistence so the same arithmetic backs both the committed
/// run and the preview, and so a failure here is a value the caller can collect
/// rather than an abort that discards the other employees' results.
pub(super) fn compute_payslip(
    emp: &Employee,
    period: &RunPeriod,
    bulk: &BulkPayrollData,
    statutory: &StatutoryTables,
) -> AppResult<ComputedPayslip> {
    let RunPeriod {
        year,
        month,
        tax_year,
        period_start: _period_start,
        period_end: _period_end,
        effective_date,
        ..
    } = *period;

    // SOCSO's First/Second category split, its 55-59 guard and the EIS 57-59 /
    // 60+ branches are all age-based, and the substituted default of 30 cleared
    // every one of them: a 62-year-old with no date of birth on record was rated
    // as a 30-year-old and had an employee contribution deducted they are exempt
    // from. Fail closed — an unlawful deduction is worse than a blocked run, and
    // the preview names every affected employee before it gets this far.
    let age = match emp.date_of_birth {
        Some(dob) => calculate_age(dob, effective_date),
        None => {
            return Err(AppError::Validation(format!(
                "Employee {} ({}) has no date of birth on record. SOCSO and EIS eligibility is age-based and cannot be assumed. Add the date of birth on the employee record, then re-run the preview.",
                emp.employee_number, emp.full_name
            )));
        }
    };
    let is_foreigner = emp.residency_status == "foreigner";

    // Gross salary = basic + recurring allowances + overtime
    // Prorate an incomplete month. Employment Act 1955 s.18B uses CALENDAR days
    // for an incomplete month (monthly wages Ã· days in the month Ã— days eligible),
    // not working days â€” so `working_days` below is deliberately the calendar-day
    // count of the period. Employees selected for the run may have joined after
    // period_start or resigned before period_end; paying the full basic in those
    // months also over-stated every statutory contribution derived from gross.
    let period_days = (_period_end - _period_start).num_days() + 1;
    let worked_from = emp.date_joined.max(_period_start);
    let worked_to = emp
        .date_resigned
        .map_or(_period_end, |resigned| resigned.min(_period_end));
    let days_worked = ((worked_to - worked_from).num_days() + 1).clamp(0, period_days);
    let is_prorated = days_worked < period_days;

    let basic = if is_prorated {
        checked_round_sen(
            Decimal::from(emp.basic_salary) * Decimal::from(days_worked)
                / Decimal::from(period_days),
        )?
    } else {
        emp.basic_salary
    };

    let monthly_allowances = *bulk.monthly_allowances.get(&emp.id).unwrap_or(&0);
    let variable_earnings = *bulk.variable_earnings.get(&emp.id).unwrap_or(&0);
    let taxable_variable_earnings = *bulk.taxable_variable_earnings.get(&emp.id).unwrap_or(&0);
    let (total_bonus, total_commission) = *bulk.bonus_commission.get(&emp.id).unwrap_or(&(0, 0));
    let (taxable_bonus, taxable_commission) = *bulk
        .taxable_bonus_commission
        .get(&emp.id)
        .unwrap_or(&(0, 0));
    let variable_deductions = *bulk.variable_deductions.get(&emp.id).unwrap_or(&0);
    let (unpaid_leave_deduction, unpaid_leave_days) = *bulk
        .unpaid_leave
        .get(&emp.id)
        .unwrap_or(&(0, Decimal::ZERO));

    // Overtime is rated through `OvertimeSettings::rate_overtime`, which the
    // approval path calls too — the hourly rate stays unrounded and only the
    // final amount is rounded, once.
    let ot = &bulk.ot_settings;

    // Recurring allowances and deductions, prorated per line.
    //
    // The read selects every line whose effective window *overlaps* the period,
    // which is what stops a leaver's correctly-ended allowance from being dropped
    // outright. An overlapping line still need not cover the whole period, and
    // EA1955 s.18B prorates an incomplete month on CALENDAR days — basic above is
    // already prorated that way, and an allowance whose own window closes
    // mid-month is incomplete for exactly the same reason. The window is
    // intersected with the employment window so a mid-month joiner's allowance is
    // not paid for days they were not employed.
    //
    // A full-month employee with an open-ended allowance gets
    // `covered_days == period_days` and the untouched configured amount, so the
    // common case is byte-identical to before.
    //
    // Deliberately not implemented: a per-allowance opt-out for fixed
    // non-prorated allowances. That needs a schema column and a UI neither of
    // which exists.
    let mut allowances_total = 0i64;
    let mut taxable_allowances = 0i64;
    let mut recurring_deductions = 0i64;
    let mut recurring_lines: Vec<PayslipLine> = Vec::new();
    for line in bulk.recurring_lines.get(&emp.id).into_iter().flatten() {
        let covered_from = line.effective_from.unwrap_or(worked_from).max(worked_from);
        let covered_to = line.effective_to.unwrap_or(worked_to).min(worked_to);
        let covered_days = ((covered_to - covered_from).num_days() + 1).clamp(0, period_days);

        let (amount, description) = if covered_days == period_days {
            (line.amount, line.description.clone())
        } else {
            (
                checked_round_sen(
                    Decimal::from(line.amount) * Decimal::from(covered_days)
                        / Decimal::from(period_days),
                )?,
                format!(
                    "{} (prorated — {} of {} days)",
                    line.description, covered_days, period_days
                ),
            )
        };

        if line.category == "earning" {
            allowances_total = checked_add_money(allowances_total, amount, "allowances")?;
            if line.is_taxable {
                taxable_allowances =
                    checked_add_money(taxable_allowances, amount, "taxable_allowances")?;
            }
            let earning = PayslipLine::earning(&line.item_type, description, amount);
            recurring_lines.push(earning.taxable(line.is_taxable));
        } else {
            recurring_deductions =
                checked_add_money(recurring_deductions, amount, "recurring_deductions")?;
            recurring_lines.push(PayslipLine::deduction(&line.item_type, description, amount));
        }
    }

    // Overtime lines are built alongside the figures: an OT amount is a product
    // of hours, an hourly rate derived from company settings, and a type
    // multiplier, none of which survive in `total_overtime` alone.
    let mut overtime_lines: Vec<PayslipLine> = Vec::new();

    // Attendance-based OT (records without approved OT applications), rated
    // by what the local date was worth: rest-day and public-holiday shifts
    // earn their own multipliers instead of 1.5x across the board.
    let attendance_ot_pay = match bulk.attendance_ot_hours.get(&emp.id) {
        Some(buckets) => {
            let mut total = 0i64;
            for &(ref ot_type, hours) in buckets {
                let multiplier = ot.multiplier_for(ot_type);
                let rating =
                    ot.try_rate_overtime(emp.hourly_rate, emp.basic_salary, ot_type, hours)?;
                overtime_lines.push(PayslipLine::earning(
                    "overtime",
                    format!(
                        "Overtime (attendance, {}) — {} h @ {}x",
                        ot_type.replace('_', " "),
                        trim_decimal(hours),
                        trim_decimal(multiplier)
                    ),
                    rating.amount_sen,
                ));
                total = checked_add_money(total, rating.amount_sen, "attendance_overtime")?;
            }
            total
        }
        None => 0,
    };

    // Approved OT applications with type-based rate multipliers (exact IDs captured for atomic retirement)
    let payable_overtime: &[PayableOvertime] = bulk
        .approved_ot
        .get(&emp.id)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let approved_ot_pay = if !payable_overtime.is_empty() {
        let mut by_type: std::collections::BTreeMap<(u8, &str), Decimal> =
            std::collections::BTreeMap::new();
        for entry in payable_overtime {
            let rank = match entry.ot_type.as_str() {
                "normal" => 0,
                "rest_day" => 1,
                "public_holiday" => 2,
                _ => 3,
            };
            let slot = by_type
                .entry((rank, entry.ot_type.as_str()))
                .or_insert(Decimal::ZERO);
            *slot = slot.checked_add(entry.hours).ok_or_else(|| {
                AppError::BadRequest(
                    "Payroll calculation overflow in approved_overtime_hours".into(),
                )
            })?;
        }
        let mut total = 0i64;
        for ((_, ot_type), hours) in by_type {
            let multiplier = ot.multiplier_for(ot_type);
            let rating = ot.try_rate_overtime(emp.hourly_rate, emp.basic_salary, ot_type, hours)?;
            let amount = rating.amount_sen;
            overtime_lines.push(PayslipLine::earning(
                "overtime",
                format!(
                    "Overtime ({}) — {} h @ {}x",
                    ot_type.replace('_', " "),
                    trim_decimal(hours),
                    trim_decimal(multiplier)
                ),
                amount,
            ));
            total = checked_add_money(total, amount, "approved_overtime")?;
        }
        total
    } else {
        0
    };

    let total_overtime = checked_add_money(attendance_ot_pay, approved_ot_pay, "total_overtime")?;

    // Approved claims (reimbursements, not part of gross â€” added to net)
    // Summed from the individual rows rather than read as a pre-aggregated
    // total, so `persist_payslip` can mark exactly these claims paid.
    let payable_claims: &[PayableClaim] = bulk
        .approved_claims
        .get(&emp.id)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut total_claims = 0i64;
    for claim in payable_claims {
        total_claims = checked_add_money(total_claims, claim.amount, "claims")?;
    }

    // EPF Act 1991 s.2 excludes overtime from "wages"; ESSA 1969 s.2 and EIS Act
    // 2017 s.2 both include it, and MTD is computed on total taxable
    // remuneration. One shared `gross` therefore cannot serve all four â€” it
    // resolved every OT-carrying payslip in an inflated EPF Third Schedule band.
    // Claims are outside both bases: they are reimbursements paid on top of net,
    // not remuneration. `gross` is derived from `epf_wage` rather than the
    // reverse so no later edit can subtract the two apart.
    let epf_wage = checked_add_money(
        checked_add_money(basic, allowances_total, "epf_wage")?,
        variable_earnings,
        "epf_wage",
    )?;
    let gross = checked_add_money(epf_wage, total_overtime, "gross")?;

    // Unpaid leave leaves WITH the money the statutory calculators see. It is
    // staged as a deduction, so without this it reduced only net while
    // EPF/SOCSO/EIS/PCB charged on wages the employee did not receive: the
    // employer over-remitted and the employee was over-deducted on every
    // unpaid-leave month. Gross itself stays at the contracted figure, so the
    // leave remains a visible deduction under its own name. A mid-month
    // joiner is not double-reduced: proration shrinks `basic` for days before
    // employment, while an approved leave request can only cover days inside it.
    let wage_reduction = unpaid_leave_deduction.max(0);
    let statutory_epf_wage = (epf_wage - wage_reduction).max(0);
    let statutory_socso_eis_wage = (gross - wage_reduction).max(0);
    let total_allowances =
        checked_add_money(allowances_total, monthly_allowances, "total_allowances")?;

    // `is_taxable` narrows the PCB base and NOTHING else, deliberately. It is an
    // income-tax flag — the payslip drawer badges the line as not taxed — and
    // EPF Act 1991 s.2, ESSA 1969 s.2 and the EIS Act have their own, different
    // exclusion lists (travelling allowance, gratuity, service charge, payment in
    // lieu of notice) that no column in this schema expresses. Narrowing three
    // more bases off a flag that does not mean that would be a larger error than
    // the one being fixed. Overtime is always taxable.
    let taxable_gross = checked_sub_money(
        checked_add_money(
            checked_add_money(
                checked_add_money(basic, taxable_allowances, "taxable_gross")?,
                taxable_variable_earnings,
                "taxable_gross",
            )?,
            total_overtime,
            "taxable_gross",
        )?,
        wage_reduction,
        "taxable_gross",
    )?
    .max(0);

    // EPF / SOCSO / EIS / LINDUNG 24 JAM — resolved from the run's rule snapshot, no I/O.
    let epf = epf_service::calculate_epf_with(
        statutory,
        statutory_epf_wage,
        age,
        &emp.residency_status,
        emp.epf_category.as_deref(),
    )?;
    let socso = socso_service::calculate_socso_with(
        statutory,
        statutory_socso_eis_wage,
        age,
        is_foreigner,
    )?;
    let eis =
        eis_service::calculate_eis_with(statutory, statutory_socso_eis_wage, age, is_foreigner)?;
    let lindung_24h = lindung_24h_service::calculate_lindung_24h_with(
        statutory,
        statutory_socso_eis_wage,
        is_foreigner,
        emp.lindung_24h_opted_out,
    )?;

    // Get YTD figures (from previous months + reconciled opening balances in this tax year)
    let (
        ytd_gross,
        ytd_pcb,
        ytd_epf,
        ytd_socso,
        ytd_eis,
        ytd_zakat,
        ytd_net,
        ytd_lindung_24h,
        ytd_cp38,
    ) = *bulk
        .ytd
        .get(&emp.id)
        .unwrap_or(&(0, 0, 0, 0, 0, 0, 0, 0, 0));
    let ytd_taxable_gross = *bulk.taxable_ytd_gross.get(&emp.id).unwrap_or(&ytd_gross);
    let tp1_relief_ytd = *bulk.tp1_relief_ytd.get(&emp.id).unwrap_or(&0);
    let cp38 = *bulk.cp38_monthly.get(&emp.id).unwrap_or(&0);

    // Get TP3 data if exists
    let (tp3_income, tp3_epf, tp3_pcb, tp3_socso, tp3_zakat) =
        *bulk.tp3.get(&emp.id).unwrap_or(&(0, 0, 0, 0, 0));

    // Zakat
    let zakat = if emp.zakat_eligible.unwrap_or(false) {
        emp.zakat_monthly_amount.unwrap_or(0)
    } else {
        0
    };

    // PCB (cross-year cash-basis payment in a new tax year begins at month 1 of that tax year)
    let pcb_month = if tax_year == year { month } else { 1 };
    let additional_total = checked_add_money(total_bonus, total_commission, "additional_total")?;
    let taxable_additional =
        checked_add_money(taxable_bonus, taxable_commission, "taxable_additional")?;
    let bonus_amount = taxable_additional.min(taxable_gross);
    let normal_remuneration =
        checked_sub_money(taxable_gross, bonus_amount, "normal_remuneration")?;
    let (pcb_epf_monthly, pcb_socso_monthly, pcb_eis_monthly) = if additional_total > 0 {
        let normal_epf_wage =
            checked_sub_money(statutory_epf_wage, additional_total, "normal_epf_wage")?.max(0);
        let normal_se_wage =
            checked_sub_money(statutory_socso_eis_wage, additional_total, "normal_se_wage")?.max(0);
        let n_epf = epf_service::calculate_epf_with(
            statutory,
            normal_epf_wage,
            age,
            &emp.residency_status,
            emp.epf_category.as_deref(),
        )?;
        let n_socso =
            socso_service::calculate_socso_with(statutory, normal_se_wage, age, is_foreigner)?;
        let n_eis = eis_service::calculate_eis_with(statutory, normal_se_wage, age, is_foreigner)?;
        (n_epf.employee, n_socso.employee, n_eis.employee)
    } else {
        (epf.employee, socso.employee, eis.employee)
    };
    let pcb_input = PcbInput {
        monthly_normal_remuneration: normal_remuneration,
        epf_employee_monthly: pcb_epf_monthly,
        socso_employee_monthly: pcb_socso_monthly,
        eis_employee_monthly: pcb_eis_monthly,
        zakat_monthly: zakat,
        marital_status: emp
            .marital_status
            .clone()
            .unwrap_or_else(|| "single".into()),
        working_spouse: emp.working_spouse.unwrap_or(false),
        num_children: emp.num_children.unwrap_or(0),
        months_worked: pcb_month,
        ytd_gross: checked_add_money(ytd_taxable_gross, tp3_income, "ytd_taxable_plus_tp3")?,
        ytd_pcb: checked_add_money(ytd_pcb, tp3_pcb, "ytd_pcb_plus_tp3")?,
        ytd_epf: checked_add_money(ytd_epf, tp3_epf, "ytd_epf_plus_tp3")?,
        ytd_socso: checked_add_money(ytd_socso, tp3_socso, "ytd_socso_plus_tp3")?,
        ytd_eis,
        ytd_zakat: checked_add_money(ytd_zakat, tp3_zakat, "ytd_zakat_plus_tp3")?,
        tp1_relief_ytd,
        bonus_amount,
    };

    let pcb = pcb_calculator::calculate_pcb_with(statutory, &pcb_input)?;

    // PTPTN and Tabung Haji
    let ptptn = emp.ptptn_monthly_amount.unwrap_or(0);
    let tabung_haji = emp.tabung_haji_amount.unwrap_or(0);

    // Total deductions
    let total_deductions = [
        epf.employee,
        socso.employee,
        eis.employee,
        lindung_24h.employee,
        pcb,
        cp38,
        zakat,
        ptptn,
        tabung_haji,
        recurring_deductions,
        variable_deductions,
    ]
    .into_iter()
    .try_fold(0i64, |acc, v| checked_add_money(acc, v, "total_deductions"))?;

    let gross_plus_claims = checked_add_money(gross, total_claims, "gross_plus_claims")?;
    let net = checked_sub_money(gross_plus_claims, total_deductions, "net")?;
    // Deductions are not bounded by gross (an over-staged unpaid-leave or loan
    // entry is enough), and a negative net silently becomes a negative payslip
    // and a negative run total. Payroll fails closed so the operator fixes the
    // entry rather than shipping the figure.
    if net < 0 {
        return Err(AppError::BadRequest(format!(
            "Employee {} has deductions ({}) exceeding gross plus claims ({}), which would produce a negative net salary. Review the staged deductions for this period.",
            emp.employee_number, total_deductions, gross_plus_claims
        )));
    }
    let employer_cost = [gross, epf.employer, socso.employer, eis.employer]
        .into_iter()
        .try_fold(0i64, |acc, v| checked_add_money(acc, v, "employer_cost"))?;

    // New YTD
    let new_ytd_gross = checked_add_money(ytd_gross, gross, "ytd_gross")?;
    let new_ytd_epf = checked_add_money(ytd_epf, epf.employee, "ytd_epf")?;
    let new_ytd_pcb = checked_add_money(ytd_pcb, pcb, "ytd_pcb")?;
    let new_ytd_socso = checked_add_money(ytd_socso, socso.employee, "ytd_socso")?;
    let new_ytd_eis = checked_add_money(ytd_eis, eis.employee, "ytd_eis")?;
    let new_ytd_lindung_24h =
        checked_add_money(ytd_lindung_24h, lindung_24h.employee, "ytd_lindung_24h")?;
    let new_ytd_cp38 = checked_add_money(ytd_cp38, cp38, "ytd_cp38")?;
    let new_ytd_zakat = checked_add_money(ytd_zakat, zakat, "ytd_zakat")?;
    let new_ytd_net = checked_add_money(ytd_net, net, "ytd_net")?;

    // The breakdown that explains every figure above, built while the inputs are
    // still in scope. Persisted alongside the item so a payslip can never exist
    // without the lines that justify it.
    let lines = build_payslip_lines(
        emp,
        bulk,
        basic,
        is_prorated,
        days_worked,
        period_days,
        recurring_lines,
        overtime_lines,
        payable_claims,
        &epf,
        &socso,
        &eis,
        lindung_24h.employee,
        pcb,
        cp38,
        zakat,
        ptptn,
        tabung_haji,
    );

    Ok(ComputedPayslip {
        employee_id: emp.id,
        basic,
        gross,
        taxable_gross,
        total_allowances,
        total_overtime,
        total_claims,
        claim_ids: payable_claims.iter().map(|claim| claim.id).collect(),
        overtime_ids: payable_overtime.iter().map(|ot| ot.id).collect(),
        entry_ids: bulk
            .staged_entry_ids
            .get(&emp.id)
            .cloned()
            .unwrap_or_default(),
        epf,
        socso,
        eis,
        lindung_24h,
        pcb,
        cp38,
        zakat,
        ptptn,
        tabung_haji,
        // Unpaid leave stays inside `total_deductions` (it is already summed into
        // `variable_deductions`) but comes back out of the other-deductions
        // bucket, so the two partition. The invariant the portal depends on:
        // `total_other_deductions + unpaid_leave_deduction` equals what
        // `total_other_deductions` alone used to be.
        other_deductions: checked_sub_money(
            checked_add_money(
                recurring_deductions,
                variable_deductions,
                "combined_other_deductions",
            )?,
            unpaid_leave_deduction,
            "other_deductions",
        )?,
        unpaid_leave_deduction,
        unpaid_leave_days,
        total_deductions,
        net,
        employer_cost,
        new_ytd_gross,
        new_ytd_epf,
        new_ytd_pcb,
        new_ytd_socso,
        new_ytd_eis,
        new_ytd_lindung_24h,
        new_ytd_cp38,
        new_ytd_zakat,
        new_ytd_net,
        total_bonus,
        total_commission,
        period_days,
        days_worked,
        is_prorated,
        lines,
    })
}

/// Assemble the stored payslip breakdown for one employee.
///
/// The lines are exhaustive by construction: earnings sum to gross and
/// deductions sum to `total_deductions`, because each line is emitted from the
/// same value that fed those totals. Zero-valued lines are dropped so a payslip
/// does not list deductions the employee does not have â€” basic salary is kept
/// unconditionally, since a payslip with no basic line reads as missing data
/// rather than as a zero.
///
/// `is_statutory` marks the four amounts computed from verified statutory rule
/// sets (EPF, SOCSO, EIS, PCB). Zakat, PTPTN and Tabung Haji are configured
/// fixed amounts, so they are ordinary deductions here even though they are also
/// remitted onward.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_payslip_lines(
    emp: &Employee,
    bulk: &BulkPayrollData,
    basic: i64,
    is_prorated: bool,
    days_worked: i64,
    period_days: i64,
    // Recurring allowance/deduction lines, already prorated by the caller — the
    // paid figure, not the configured one, so the stored breakdown reconciles.
    recurring_lines: Vec<PayslipLine>,
    overtime_lines: Vec<PayslipLine>,
    payable_claims: &[PayableClaim],
    epf: &EpfContribution,
    socso: &SocsoContribution,
    eis: &EisContribution,
    lindung_24h: i64,
    pcb: i64,
    cp38: i64,
    zakat: i64,
    ptptn: i64,
    tabung_haji: i64,
) -> Vec<PayslipLine> {
    let mut lines = Vec::new();

    let basic_description = if is_prorated {
        format!(
            "Basic salary (prorated — {} of {} days)",
            days_worked, period_days
        )
    } else {
        "Basic salary".to_string()
    };
    lines.push(PayslipLine::earning(
        "basic_salary",
        basic_description,
        basic,
    ));

    let (mut earnings, mut deductions) = (Vec::new(), Vec::new());
    for line in recurring_lines {
        if line.category == "earning" {
            earnings.push(line);
        } else {
            deductions.push(line);
        }
    }
    // Labelled with the entry's own `item_type`, so an unpaid-leave deduction
    // reads as one in the drawer and on the PDF instead of being flattened into
    // "other deduction" alongside loans and advances. `payroll_item_details` has
    // a CHECK on `category` only, so the type is free to be the real one.
    for line in bulk.entry_lines.get(&emp.id).into_iter().flatten() {
        if line.category == "earning" {
            earnings.push(
                PayslipLine::earning(&line.item_type, line.description.clone(), line.amount)
                    .taxable(line.is_taxable),
            );
        } else {
            deductions.push(PayslipLine::deduction(
                &line.item_type,
                line.description.clone(),
                line.amount,
            ));
        }
    }

    lines.append(&mut earnings);
    lines.extend(overtime_lines);

    // One line per claim, not one aggregate. Selection is carry-forward, so a
    // July payslip can legitimately reimburse a June expense — naming the claim
    // and its expense date is the only way the employee can tell why.
    // Reimbursements are paid on top of net rather than forming part of gross,
    // so each line is recorded as non-taxable to match how the engine treats it.
    for claim in payable_claims {
        lines.push(
            PayslipLine::earning(
                "claim_reimbursement",
                format!("Claim: {} ({})", claim.title, claim.expense_date),
                claim.amount,
            )
            .taxable(false),
        );
    }

    lines.push(PayslipLine::deduction("epf", "EPF (employee)", epf.employee).statutory());
    lines.push(PayslipLine::deduction("socso", "SOCSO (employee)", socso.employee).statutory());
    lines.push(PayslipLine::deduction("eis", "EIS (employee)", eis.employee).statutory());
    lines.push(
        PayslipLine::deduction("lindung_24h", "LINDUNG 24 JAM (SKBBK)", lindung_24h).statutory(),
    );
    lines.push(PayslipLine::deduction("pcb", "PCB (monthly tax deduction)", pcb).statutory());
    lines.push(PayslipLine::deduction("cp38", "CP38 tax arrears deduction", cp38).statutory());
    lines.push(PayslipLine::deduction("zakat", "Zakat", zakat));
    lines.push(PayslipLine::deduction("ptptn", "PTPTN", ptptn));
    lines.push(PayslipLine::deduction(
        "tabung_haji",
        "Tabung Haji",
        tabung_haji,
    ));
    lines.append(&mut deductions);

    lines.retain(|line| line.amount != 0 || line.item_type == "basic_salary");
    lines
}

/// Render a `Decimal` without trailing zeros, for descriptions like "3 h @ 1.5x".
pub(super) fn trim_decimal(value: Decimal) -> String {
    value.normalize().to_string()
}

/// National monthly minimum wage floor in sen for `as_of`:
/// - From `2025-02-01` onward: **RM1,700.00** (`170_000` sen) under the
///   *Minimum Wages Order 2024 [P.U. (A) 376/2024]* (*National Wages
///   Consultative Council Act 2011, Act 732*; universal across all employers
///   including micro-enterprises <5 employees from `2025-08-01`).
/// - Before `2025-02-01`: **RM1,500.00** (`150_000` sen) under the *Minimum
///   Wages Order 2022 [P.U. (A) 140/2022]*.
pub(super) fn statutory_minimum_wage_sen(as_of: NaiveDate) -> i64 {
    const MWO_2024_EFFECTIVE: NaiveDate = match NaiveDate::from_ymd_opt(2025, 2, 1) {
        Some(d) => d,
        None => unreachable!(),
    };
    if as_of >= MWO_2024_EFFECTIVE {
        170_000
    } else {
        150_000
    }
}

/// Takes a `NaiveDate`, not an `Option`, so the "assume 30" fallback this
/// function used to carry is unrepresentable. The caller decides what a missing
/// date of birth means, and for payroll it means the employee cannot be rated.
pub(super) fn calculate_age(dob: NaiveDate, as_of: NaiveDate) -> i32 {
    let mut age = as_of.year() - dob.year();
    if (as_of.month(), as_of.day()) < (dob.month(), dob.day()) {
        age -= 1;
    }
    age
}
