use std::collections::HashMap;

use rust_decimal::Decimal;
use uuid::Uuid;

use super::types::{RunInputs, RunPeriod, checked_add_money};
use crate::core::error::{AppError, AppResult};
use crate::models::payroll::{
    BulkPayrollData, PayableClaim, PayableOvertime, PayslipSourceLine, SameMonthPriorTotals,
    Tp3Totals, YtdTotals,
};
use crate::repositories::reads::payroll as payroll_reads;
use crate::repositories::{
    claims, company_work_schedules, employees as employee_repo, opening_balances,
    overtime_applications, tp3_records,
};
use crate::services::settings_service;
use crate::services::statutory_rules;
use crate::services::statutory_tables::StatutoryTables;

/// Read the employees and every prefetched input a run needs.
///
/// Everything is read on the ONE connection the caller supplies —
/// `process_payroll` passes the connection its write transaction is using, and
/// `preview_payroll` a pooled one. It used to take the pool as well and load the
/// statutory snapshot and the overtime settings through it, which meant every
/// in-flight run pinned two of the pool's ten connections while holding a
/// transaction: ten overlapping runs each waited the full acquire timeout for an
/// eleventh, rolled back after computing every payslip, and starved every
/// unrelated request in the window.
pub(super) async fn gather_run_inputs(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    payroll_group_id: Uuid,
    period: &RunPeriod,
    selected_employee_ids: Option<&[Uuid]>,
    lock_rows: bool,
    replay_run_id: Option<Uuid>,
) -> AppResult<RunInputs> {
    let RunPeriod {
        year,
        month,
        run_type,
        tax_year,
        period_start,
        period_end,
        effective_date,
        ..
    } = *period;

    let only_resigned_in_period = run_type == "final_settlement" && selected_employee_ids.is_none();
    let is_regular_or_final = matches!(run_type, "regular" | "final_settlement");
    let includes_claims = matches!(run_type, "regular" | "final_settlement" | "off_cycle");

    let mut employees = employee_repo::list_for_payroll_run_filtered(
        &mut *conn,
        company_id,
        payroll_group_id,
        period_end,
        period_start,
        selected_employee_ids,
        only_resigned_in_period,
    )
    .await?;

    if lock_rows {
        let initial_ids: Vec<Uuid> = employees.iter().map(|e| e.id).collect();
        employee_repo::lock_many_for_update(&mut *conn, &initial_ids, company_id).await?;
        // Re-read under lock so edits committed immediately prior under READ COMMITTED
        // (salary, resignation, group assignment) are never read stale.
        employees = employee_repo::list_for_payroll_run_filtered(
            &mut *conn,
            company_id,
            payroll_group_id,
            period_end,
            period_start,
            selected_employee_ids,
            only_resigned_in_period,
        )
        .await?;
        let final_ids: Vec<Uuid> = employees.iter().map(|e| e.id).collect();
        if final_ids != initial_ids {
            employee_repo::lock_many_for_update(&mut *conn, &final_ids, company_id).await?;
        }
    }

    // The rows the population predicate holds out for an unexplained reason.
    // Not an error here — `preview_payroll` reports them per employee and
    // `process_payroll` refuses on them, so the operator sees who and why.
    let excluded_inactive = if run_type == "regular" {
        employee_repo::list_inactive_without_resignation_for_run(
            &mut *conn,
            company_id,
            payroll_group_id,
            period_end,
        )
        .await?
    } else {
        Vec::new()
    };

    let employee_ids: Vec<Uuid> = employees.iter().map(|e| e.id).collect();

    // Lock mutable source rows when running inside a write transaction (process_payroll);
    // preview runs read-only and skips row locks so it never blocks active writes.
    // Canonical order: employees -> claims -> overtime_applications -> payroll_entries.
    if lock_rows {
        if includes_claims {
            claims::lock_payable(&mut *conn, &employee_ids, company_id, period_end).await?;
        }
        if is_regular_or_final {
            overtime_applications::lock_payable(&mut *conn, &employee_ids, company_id, period_end)
                .await?;
        }
    }

    // Read path: a stored zone Postgres would reject degrades to the platform
    // default with a warning rather than aborting the run's `AT TIME ZONE`
    // mid-transaction. The fallback itself is defined once, in `core::timezone`.
    let tz = crate::core::timezone::sanitize(
        company_work_schedules::find_default_timezone(&mut *conn, company_id).await?,
    );

    // 1. Batch fetch every recurring allowance/deduction line overlapping the
    // period. `compute_payslip` prorates each against its own effective window
    // and sums the results, so there is no separate totals query to drift from.
    // Non-regular runs (bonus/commission/off-cycle) still read recurring taxable
    // allowances so Schedule 2 bonus PCB uses the employee's full regular base.
    let mut recurring_lines_map: HashMap<Uuid, Vec<_>> = HashMap::new();
    let mut recurring_taxable_allowances_map: HashMap<Uuid, i64> = HashMap::new();
    if !employee_ids.is_empty() {
        let recurring_lines = payroll_reads::recurring_allowance_lines(
            &mut *conn,
            &employee_ids,
            period_start,
            period_end,
        )
        .await?;
        for line in recurring_lines {
            if line.category == "earning" && line.is_taxable {
                let slot = recurring_taxable_allowances_map
                    .entry(line.employee_id)
                    .or_insert(0);
                *slot = checked_add_money(*slot, line.amount, "recurring_taxable_allowances")?;
            }
            if is_regular_or_final {
                recurring_lines_map
                    .entry(line.employee_id)
                    .or_default()
                    .push(line);
            }
        }
    }

    // 2. Batch fetch staged payroll entries from one consistent snapshot.
    let raw_staged = if let Some(run_id) = replay_run_id {
        payroll_reads::staged_entries_replayed_for_run(&mut *conn, run_id).await?
    } else if lock_rows {
        payroll_reads::lock_and_load_staged_entries_for_run(&mut *conn, &employee_ids, year, month)
            .await?
    } else {
        payroll_reads::staged_entries_for_run(&mut *conn, &employee_ids, year, month).await?
    };
    let staged_rows: Vec<_> = raw_staged
        .into_iter()
        .filter(|row| match run_type {
            "bonus" => row.item_type == "bonus",
            "commission" => row.item_type == "commission",
            "off_cycle" => !matches!(
                row.item_type.as_str(),
                "overtime" | "unpaid_leave" | "attendance_unpaid_absence"
            ),
            _ => true,
        })
        .collect();

    let mut variable_earnings_map = HashMap::new();
    let mut taxable_variable_earnings_map = HashMap::new();
    let mut epf_variable_earnings_map = HashMap::new();
    let mut socso_variable_earnings_map = HashMap::new();
    let mut eis_variable_earnings_map = HashMap::new();
    let mut hrdf_variable_earnings_map = HashMap::new();
    let mut variable_deductions_map = HashMap::new();
    // Already counted inside `variable_deductions` above. Tracked separately so the
    // payslip can store the figure in its own column and label its own line,
    // rather than leaving it anonymous inside `total_other_deductions`.
    let mut unpaid_leave_map: HashMap<Uuid, (i64, Decimal)> = HashMap::new();
    let mut entry_lines_map: HashMap<Uuid, Vec<PayslipSourceLine>> = HashMap::new();
    let mut monthly_allowances_map = HashMap::new();
    let mut bonus_commission_map: HashMap<Uuid, (i64, i64)> = HashMap::new();
    let mut taxable_bonus_commission_map: HashMap<Uuid, (i64, i64)> = HashMap::new();
    let mut epf_additional_map = HashMap::new();
    let mut socso_additional_map = HashMap::new();
    let mut eis_additional_map = HashMap::new();
    let mut bonus_epf_earnings_map = HashMap::new();
    let mut staged_entry_ids_map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();

    for row in staged_rows {
        staged_entry_ids_map
            .entry(row.employee_id)
            .or_default()
            .push(row.id);

        // Approved overtime stages a marker row (`item_type = 'overtime'`) so
        // `mark_processed` can retire it; monetary OT comes from `approved_ot_totals`.
        if row.item_type == "overtime" {
            continue;
        }

        if row.category == "earning" {
            let entry_earn = variable_earnings_map.entry(row.employee_id).or_insert(0);
            *entry_earn = checked_add_money(*entry_earn, row.amount, "variable_earnings")?;
            if row.is_taxable {
                let entry_tax_earn = taxable_variable_earnings_map
                    .entry(row.employee_id)
                    .or_insert(0);
                *entry_tax_earn =
                    checked_add_money(*entry_tax_earn, row.amount, "taxable_variable_earnings")?;
            }
            if row.subject_to_epf {
                let slot = epf_variable_earnings_map
                    .entry(row.employee_id)
                    .or_insert(0);
                *slot = checked_add_money(*slot, row.amount, "epf_variable_earnings")?;
            }
            if row.subject_to_socso {
                let slot = socso_variable_earnings_map
                    .entry(row.employee_id)
                    .or_insert(0);
                *slot = checked_add_money(*slot, row.amount, "socso_variable_earnings")?;
            }
            if row.subject_to_eis {
                let slot = eis_variable_earnings_map
                    .entry(row.employee_id)
                    .or_insert(0);
                *slot = checked_add_money(*slot, row.amount, "eis_variable_earnings")?;
            }
            if row.subject_to_hrdf {
                let slot = hrdf_variable_earnings_map
                    .entry(row.employee_id)
                    .or_insert(0);
                *slot = checked_add_money(*slot, row.amount, "hrdf_variable_earnings")?;
            }
            if matches!(row.item_type.as_str(), "allowance" | "monthly_allowance") {
                let entry_allow = monthly_allowances_map.entry(row.employee_id).or_insert(0);
                *entry_allow = checked_add_money(*entry_allow, row.amount, "monthly_allowances")?;
            } else if row.item_type == "bonus" {
                let bc = bonus_commission_map
                    .entry(row.employee_id)
                    .or_insert((0, 0));
                bc.0 = checked_add_money(bc.0, row.amount, "total_bonus")?;
                if row.is_taxable {
                    let tbc = taxable_bonus_commission_map
                        .entry(row.employee_id)
                        .or_insert((0, 0));
                    tbc.0 = checked_add_money(tbc.0, row.amount, "taxable_bonus")?;
                }
                if row.subject_to_epf {
                    let slot = epf_additional_map.entry(row.employee_id).or_insert(0);
                    *slot = checked_add_money(*slot, row.amount, "epf_bonus")?;
                    let bonus_slot = bonus_epf_earnings_map.entry(row.employee_id).or_insert(0);
                    *bonus_slot = checked_add_money(*bonus_slot, row.amount, "epf_bonus_proviso")?;
                }
                if row.subject_to_socso {
                    let slot = socso_additional_map.entry(row.employee_id).or_insert(0);
                    *slot = checked_add_money(*slot, row.amount, "socso_bonus")?;
                }
                if row.subject_to_eis {
                    let slot = eis_additional_map.entry(row.employee_id).or_insert(0);
                    *slot = checked_add_money(*slot, row.amount, "eis_bonus")?;
                }
            } else if row.item_type == "commission" {
                let bc = bonus_commission_map
                    .entry(row.employee_id)
                    .or_insert((0, 0));
                bc.1 = checked_add_money(bc.1, row.amount, "total_commission")?;
                if row.is_taxable {
                    let tbc = taxable_bonus_commission_map
                        .entry(row.employee_id)
                        .or_insert((0, 0));
                    tbc.1 = checked_add_money(tbc.1, row.amount, "taxable_commission")?;
                }
                if row.subject_to_epf {
                    let slot = epf_additional_map.entry(row.employee_id).or_insert(0);
                    *slot = checked_add_money(*slot, row.amount, "epf_commission")?;
                }
                if row.subject_to_socso {
                    let slot = socso_additional_map.entry(row.employee_id).or_insert(0);
                    *slot = checked_add_money(*slot, row.amount, "socso_commission")?;
                }
                if row.subject_to_eis {
                    let slot = eis_additional_map.entry(row.employee_id).or_insert(0);
                    *slot = checked_add_money(*slot, row.amount, "eis_commission")?;
                }
            }
        } else {
            let entry_ded = variable_deductions_map.entry(row.employee_id).or_insert(0);
            *entry_ded = checked_add_money(*entry_ded, row.amount, "variable_deductions")?;
            if matches!(
                row.item_type.as_str(),
                "unpaid_leave" | "attendance_unpaid_absence"
            ) {
                let ul = unpaid_leave_map
                    .entry(row.employee_id)
                    .or_insert((0, Decimal::ZERO));
                ul.0 = checked_add_money(ul.0, row.amount, "unpaid_leave_deduction")?;
                if let Some(q) = row.quantity {
                    ul.1 = ul.1.checked_add(q).ok_or_else(|| {
                        AppError::BadRequest(
                            "Payroll calculation overflow in unpaid_leave_days".into(),
                        )
                    })?;
                }
            }
        }

        entry_lines_map
            .entry(row.employee_id)
            .or_default()
            .push(PayslipSourceLine {
                id: Some(row.id),
                pay_component_id: row.pay_component_id,
                employee_id: row.employee_id,
                category: row.category,
                item_type: row.item_type,
                description: row.description,
                amount: row.amount,
                is_taxable: row.is_taxable,
                subject_to_epf: row.subject_to_epf,
                subject_to_socso: row.subject_to_socso,
                subject_to_eis: row.subject_to_eis,
                subject_to_hrdf: row.subject_to_hrdf,
                tax_exempt_cap_sen: row.tax_exempt_cap_sen,
                proration_mode: "none".into(),
                effective_from: None,
                effective_to: None,
            });
    }

    let ot_settings = settings_service::overtime_settings_on(&mut *conn, company_id).await;

    // 3. Batch fetch attendance OT hours, bucketed by the local date's type
    let mut attendance_ot_map: HashMap<Uuid, Vec<(String, Decimal)>> = HashMap::new();
    if is_regular_or_final {
        for row in payroll_reads::attendance_ot_hours(
            &mut *conn,
            company_id,
            &employee_ids,
            period_start,
            period_end,
            &tz,
            ot_settings.max_overtime_hours_per_day,
        )
        .await?
        {
            if row.hours > Decimal::ZERO {
                attendance_ot_map
                    .entry(row.employee_id)
                    .or_default()
                    .push((row.day_type, row.hours));
            }
        }
    }

    // 3b. Batch fetch exact approved & unpaid overtime applications
    let mut approved_ot_map: HashMap<Uuid, Vec<PayableOvertime>> = HashMap::new();
    if is_regular_or_final {
        let ot_rows = if let Some(run_id) = replay_run_id {
            payroll_reads::payable_overtime_replayed_for_run(&mut *conn, run_id).await?
        } else {
            payroll_reads::payable_overtime_applications(
                &mut *conn,
                &employee_ids,
                company_id,
                period_end,
            )
            .await?
        };
        for row in ot_rows {
            approved_ot_map
                .entry(row.employee_id)
                .or_default()
                .push(row);
        }
    }

    // 3c. Batch fetch the approved claims this run will reimburse. Carry-forward
    // rather than period-bounded, so a claim approved after its own expense
    // month closed is picked up here instead of never being paid at all.
    let mut claims_map: HashMap<Uuid, Vec<PayableClaim>> = HashMap::new();
    if includes_claims {
        let claim_rows = if let Some(run_id) = replay_run_id {
            payroll_reads::payable_claims_replayed_for_run(&mut *conn, run_id).await?
        } else {
            payroll_reads::payable_claims(&mut *conn, &employee_ids, company_id, period_end).await?
        };
        for claim in claim_rows {
            claims_map.entry(claim.employee_id).or_default().push(claim);
        }
    }

    // For bonus/commission/off_cycle runs without an explicit employee list,
    // retain only employees who actually have staged items or claims to settle.
    if !is_regular_or_final && selected_employee_ids.is_none() {
        employees.retain(|emp| {
            staged_entry_ids_map.contains_key(&emp.id) || claims_map.contains_key(&emp.id)
        });
    }
    let employee_ids: Vec<Uuid> = employees.iter().map(|e| e.id).collect();

    // 4. Batch fetch TP3 data (keyed by tax year)
    let tp3_map: HashMap<Uuid, Tp3Totals> =
        tp3_records::list_ytd_for_employees(&mut *conn, &employee_ids, tax_year)
            .await?
            .into_iter()
            .map(|r| {
                (
                    r.employee_id,
                    (
                        r.previous_income_ytd,
                        r.previous_epf_ytd,
                        r.previous_pcb_ytd,
                        r.previous_socso_ytd,
                        r.previous_zakat_ytd,
                    ),
                )
            })
            .collect();

    // 5. Batch fetch YTD figures (prior committed runs + reconciled opening balances)
    let mut ytd_map: HashMap<Uuid, YtdTotals> = HashMap::new();
    let mut taxable_ytd_gross_map: HashMap<Uuid, i64> = HashMap::new();
    let mut tp1_relief_ytd_map: HashMap<Uuid, i64> = HashMap::new();

    for r in payroll_reads::payroll_ytd_for_run(
        &mut *conn,
        company_id,
        &employee_ids,
        tax_year,
        year,
        month,
        true,
        replay_run_id,
    )
    .await?
    {
        ytd_map.insert(
            r.employee_id,
            (
                r.gross,
                r.pcb,
                r.epf,
                r.socso,
                r.eis,
                r.zakat,
                r.net,
                r.lindung_24h,
                r.cp38,
            ),
        );
        taxable_ytd_gross_map.insert(r.employee_id, r.taxable_gross);
    }

    for ob in opening_balances::reconciled_ytd_for_employees(
        &mut *conn,
        company_id,
        &employee_ids,
        tax_year,
        year,
        month,
    )
    .await?
    {
        let entry = ytd_map
            .entry(ob.employee_id)
            .or_insert((0, 0, 0, 0, 0, 0, 0, 0, 0));
        entry.0 = checked_add_money(entry.0, ob.gross_ytd, "opening_gross_ytd")?;
        entry.1 = checked_add_money(entry.1, ob.pcb_ytd, "opening_pcb_ytd")?;
        entry.2 = checked_add_money(entry.2, ob.epf_employee_ytd, "opening_epf_ytd")?;
        entry.3 = checked_add_money(entry.3, ob.socso_employee_ytd, "opening_socso_ytd")?;
        entry.4 = checked_add_money(entry.4, ob.eis_employee_ytd, "opening_eis_ytd")?;
        entry.5 = checked_add_money(entry.5, ob.zakat_ytd, "opening_zakat_ytd")?;
        entry.6 = checked_add_money(entry.6, ob.net_ytd, "opening_net_ytd")?;
        entry.7 = checked_add_money(
            entry.7,
            ob.lindung_24h_employee_ytd,
            "opening_lindung_24h_ytd",
        )?;
        entry.8 = checked_add_money(entry.8, ob.cp38_ytd, "opening_cp38_ytd")?;

        let tax_entry = taxable_ytd_gross_map.entry(ob.employee_id).or_insert(0);
        *tax_entry = checked_add_money(*tax_entry, ob.taxable_gross_ytd, "opening_taxable_ytd")?;

        if ob.tp1_relief_ytd > 0 {
            let tp1_entry = tp1_relief_ytd_map.entry(ob.employee_id).or_insert(0);
            *tp1_entry = checked_add_money(*tp1_entry, ob.tp1_relief_ytd, "opening_tp1_ytd")?;
        }
    }

    let tax_month = if tax_year == year { month } else { 1 };
    for (emp_id, tp1_total) in opening_balances::tp1_totals_up_to_month(
        &mut *conn,
        company_id,
        &employee_ids,
        tax_year,
        tax_month,
    )
    .await?
    {
        let tp1_entry = tp1_relief_ytd_map.entry(emp_id).or_insert(0);
        *tp1_entry = checked_add_money(*tp1_entry, tp1_total, "tp1_relief_ytd")?;
    }

    let mut cp38_monthly_map: HashMap<Uuid, i64> = HashMap::new();
    for (emp_id, cp38_total) in opening_balances::active_cp38_totals_for_period(
        &mut *conn,
        company_id,
        &employee_ids,
        tax_year,
        tax_month,
    )
    .await?
    {
        let entry = cp38_monthly_map.entry(emp_id).or_insert(0);
        *entry = checked_add_money(*entry, cp38_total, "cp38_monthly")?;
    }

    // Read every rule table once. The per-employee calculators are pure over
    // this snapshot, so a run is not held open across ~15 statutory round trips
    // per employee.
    let mut ytd_component_earnings: HashMap<Uuid, HashMap<Uuid, i64>> = HashMap::new();
    for row in payroll_reads::ytd_component_earnings(
        &mut *conn,
        company_id,
        &employee_ids,
        tax_year,
        year,
        month,
        replay_run_id,
    )
    .await?
    {
        ytd_component_earnings
            .entry(row.employee_id)
            .or_default()
            .insert(row.pay_component_id, row.total_amount);
    }
    let same_month_prior: HashMap<Uuid, SameMonthPriorTotals> =
        payroll_reads::same_month_prior_statutory(
            &mut *conn,
            company_id,
            &employee_ids,
            period.contribution_year,
            period.contribution_month,
            period.run_type != "regular",
            replay_run_id,
        )
        .await?
        .into_iter()
        .map(|row| {
            (
                row.employee_id,
                SameMonthPriorTotals {
                    epf_wage: row.epf_wage,
                    epf_employee: row.epf_employee,
                    epf_employer: row.epf_employer,
                    socso_wage: row.socso_wage,
                    socso_employee: row.socso_employee,
                    socso_employer: row.socso_employer,
                    eis_wage: row.eis_wage,
                    eis_employee: row.eis_employee,
                    eis_employer: row.eis_employer,
                    lindung_24h_employee: row.lindung_24h_employee,
                    hrdf_wage: row.hrdf_wage,
                    hrdf_levy: row.hrdf_levy,
                    epf_bonus_wage: row.epf_bonus_wage,
                    has_prior_regular_run: row.has_prior_regular_run,
                },
            )
        })
        .collect();
    let (hrdf_enabled, _, hrdf_rate_percent) =
        crate::services::statutory_export_service::resolve_hrdf_policy_on(&mut *conn, company_id)
            .await?;

    let statutory = StatutoryTables::load_on_for_tax_year(
        &mut *conn,
        effective_date,
        period.pay_date,
        tax_year,
    )
    .await?;

    Ok(RunInputs {
        employees,
        bulk: BulkPayrollData {
            recurring_lines: recurring_lines_map,
            entry_lines: entry_lines_map,
            variable_earnings: variable_earnings_map,
            taxable_variable_earnings: taxable_variable_earnings_map,
            epf_variable_earnings: epf_variable_earnings_map,
            socso_variable_earnings: socso_variable_earnings_map,
            eis_variable_earnings: eis_variable_earnings_map,
            hrdf_variable_earnings: hrdf_variable_earnings_map,
            variable_deductions: variable_deductions_map,
            unpaid_leave: unpaid_leave_map,
            attendance_ot_hours: attendance_ot_map,
            approved_ot: approved_ot_map,
            approved_claims: claims_map,
            tp3: tp3_map,
            ytd: ytd_map,
            taxable_ytd_gross: taxable_ytd_gross_map,
            tp1_relief_ytd: tp1_relief_ytd_map,
            cp38_monthly: cp38_monthly_map,
            monthly_allowances: monthly_allowances_map,
            bonus_commission: bonus_commission_map,
            taxable_bonus_commission: taxable_bonus_commission_map,
            epf_additional: epf_additional_map,
            socso_additional: socso_additional_map,
            eis_additional: eis_additional_map,
            bonus_epf_earnings: bonus_epf_earnings_map,
            recurring_taxable_allowances: recurring_taxable_allowances_map,
            staged_entry_ids: staged_entry_ids_map,
            ytd_component_earnings,
            same_month_prior,
            hrdf_enabled,
            hrdf_rate_percent,
            ot_settings: ot_settings.clone(),
        },
        statutory,
        ot_settings,
        tz,
        excluded_inactive,
    })
}

/// Whole-schedule problems that would otherwise fail every employee identically.
///
/// The bracket contiguity rule and the relief inventory are both properties of
/// the set, which no per-row database constraint can express — the GiST exclusion
/// on `pcb_brackets` forbids overlaps and is blind to gaps.
pub(super) fn statutory_schedule_problems(statutory: &StatutoryTables) -> Vec<String> {
    let mut problems = Vec::new();

    if let Err(problem) = statutory.validate_pcb_brackets() {
        problems.push(format!(
            "The verified PCB tax brackets are not usable: {problem}. Load a corrected PCB rule set before processing."
        ));
    }

    let missing = statutory.missing_required_reliefs();
    if !missing.is_empty() {
        problems.push(format!(
            "The verified PCB rule set is missing {} the calculator reads: {}. Every employee would fail identically.",
            if missing.len() == 1 { "a relief" } else { "reliefs" },
            missing.join(", ")
        ));
    }

    if statutory.effective_date >= statutory_rules::LINDUNG_24H_EFFECTIVE_FROM
        && !statutory.has_lindung_24h_schedule()
    {
        problems.push(
            "No verified LINDUNG 24 JAM (SKBBK) contribution bands are configured for this effective date. Load an official PERKESO LINDUNG 24 JAM schedule before processing."
                .into(),
        );
    }

    problems
}
