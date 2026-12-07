mod compute;
mod gather;
mod persist;
#[cfg(test)]
mod tests;
mod types;

use std::collections::HashMap;

use sqlx::PgPool;
use time::Date;
use tracing::info;
use uuid::Uuid;

use compute::{
    calculate_age, compute_all, statutory_minimum_daily_wage_sen,
    statutory_minimum_hourly_wage_sen, statutory_minimum_wage_sen, trim_decimal,
};
use gather::{gather_run_inputs, statutory_schedule_problems};
use persist::persist_all_payslips;
pub(crate) use types::normalize_run_type;
use types::{ComputedPayslip, RunInputs, RunPeriod, RunTotals, checked_add_money, format_period};

use crate::core::error::{AppError, AppResult};
use crate::models::payroll::{
    PayableClaim, PayrollDiagnostic, PayrollPreview, PayrollPreviewEmployee, PayrollRun,
};
use crate::repositories::reads::payroll as payroll_reads;
use crate::repositories::{opening_balances, payroll_runs};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::{epf_service, statutory_rules};

/// Render collected per-employee failures as one message.
///
/// Capped because a misconfigured rule set fails every employee, and a response
/// listing a thousand identical lines is no more actionable than ten.
fn format_failures(failures: &[PayrollDiagnostic]) -> String {
    const SHOWN: usize = 10;

    let mut message = format!(
        "Payroll cannot be processed: {} of the selected employees could not be calculated. Nothing has been saved.",
        failures.len()
    );
    for failure in failures.iter().take(SHOWN) {
        message.push_str(&format!(
            "\n• {} {}: {}",
            failure.employee_number.as_deref().unwrap_or(""),
            failure.employee_name.as_deref().unwrap_or(""),
            failure.message
        ));
    }
    if failures.len() > SHOWN {
        message.push_str(&format!(
            "\n… and {} more. Use the payroll preview to see the full list.",
            failures.len() - SHOWN
        ));
    }
    message
}

/// Compute a payroll run without writing anything.
///
/// Same inputs, same arithmetic and the same fail-closed statutory gate as
/// `process_payroll`, so what the operator reviews is what would be committed.
pub async fn preview_payroll(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    pay_date: Date,
) -> AppResult<PayrollPreview> {
    preview_payroll_with_dimensions(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        pay_date,
        None,
        None,
        None,
    )
    .await
}

/// Preview a payroll run with explicit tax year and statutory contribution period
/// dimensions (defaulting `tax_year` to `pay_date.year()` and contribution month
/// to `(year, month)`).
#[allow(clippy::too_many_arguments)]
pub async fn preview_payroll_with_dimensions(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    pay_date: Date,
    tax_year: Option<i32>,
    contribution_year: Option<i32>,
    contribution_month: Option<i32>,
) -> AppResult<PayrollPreview> {
    preview_payroll_with_options(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        "regular",
        None,
        pay_date,
        tax_year,
        contribution_year,
        contribution_month,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn preview_payroll_with_options(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    run_type: &str,
    selected_employee_ids: Option<&[Uuid]>,
    pay_date: Date,
    tax_year: Option<i32>,
    contribution_year: Option<i32>,
    contribution_month: Option<i32>,
) -> AppResult<PayrollPreview> {
    preview_payroll_with_replay_options(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        run_type,
        selected_employee_ids,
        pay_date,
        tax_year,
        contribution_year,
        contribution_month,
        None,
    )
    .await
}

pub async fn preview_payroll_for_validation(
    pool: &PgPool,
    company_id: Uuid,
    run: &PayrollRun,
) -> AppResult<PayrollPreview> {
    preview_payroll_with_replay_options(
        pool,
        company_id,
        run.payroll_group_id,
        run.period_year,
        run.period_month,
        &run.run_type,
        run.employee_ids.as_deref(),
        run.pay_date,
        Some(run.tax_year),
        Some(run.contribution_year),
        Some(run.contribution_month),
        Some(run.id),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn preview_payroll_with_replay_options(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    run_type: &str,
    selected_employee_ids: Option<&[Uuid]>,
    pay_date: Date,
    tax_year: Option<i32>,
    contribution_year: Option<i32>,
    contribution_month: Option<i32>,
    replay_run_id: Option<Uuid>,
) -> AppResult<PayrollPreview> {
    let run_type = normalize_run_type(run_type)?;
    let period = RunPeriod::resolve_with_dimensions_and_type(
        year,
        month,
        run_type,
        pay_date,
        tax_year,
        contribution_year,
        contribution_month,
    )?;
    let mut blocking = Vec::new();

    if replay_run_id.is_none()
        && run_type == "regular"
        && payroll_runs::count_active_for_period(pool, company_id, payroll_group_id, year, month)
            .await?
            > 0
    {
        blocking.push(PayrollDiagnostic::run(
            "duplicate_period",
            "A regular payroll run already exists for this group and period. Delete the existing run before processing again, or choose an off-cycle/bonus/commission run type.",
        ));
    }

    // Report the statutory gate as a diagnostic rather than an error: the
    // operator should still see who would be paid and what else is wrong.
    if let Err(err) = statutory_rules::require_all_verified(pool, period.effective_date).await {
        match err {
            AppError::Validation(msg) => {
                blocking.push(PayrollDiagnostic::run("statutory_rules", msg));
                return Ok(PayrollPreview {
                    payroll_group_id,
                    period_year: year,
                    period_month: month,
                    run_type: run_type.to_string(),
                    tax_year: period.tax_year,
                    contribution_year: period.contribution_year,
                    contribution_month: period.contribution_month,
                    period_start: period.period_start,
                    period_end: period.period_end,
                    pay_date,
                    employee_count: 0,
                    payable_count: 0,
                    total_gross: 0,
                    total_net: 0,
                    total_employer_cost: 0,
                    total_epf_employee: 0,
                    total_epf_employer: 0,
                    total_socso_employee: 0,
                    total_socso_employer: 0,
                    total_eis_employee: 0,
                    total_eis_employer: 0,
                    total_lindung_24h_employee: 0,
                    total_pcb: 0,
                    total_cp38: 0,
                    total_zakat: 0,
                    can_process: false,
                    blocking,
                    warnings: Vec::new(),
                    employees: Vec::new(),
                });
            }
            other => return Err(other),
        }
    }

    let mut conn = pool.acquire().await?;
    if opening_balances::has_unreconciled_draft_for_year(&mut *conn, company_id, period.tax_year)
        .await?
    {
        blocking.push(PayrollDiagnostic::run(
            "unreconciled_opening_balances",
            format!(
                "An unreconciled opening balance batch exists for tax year {}. Review and reconcile it (four-eyes approval required) before processing payroll.",
                period.tax_year
            ),
        ));
    }

    let inputs = gather_run_inputs(
        &mut conn,
        company_id,
        payroll_group_id,
        &period,
        selected_employee_ids,
        false,
        replay_run_id,
    )
    .await?;

    // Schedule-shaped problems, reported once for the run instead of once per
    // employee. Both would otherwise surface as N identical per-employee
    // validation failures with nothing saying what to fix.
    for problem in statutory_schedule_problems(&inputs.statutory) {
        blocking.push(PayrollDiagnostic::run("statutory_schedule", problem));
    }

    // A run that predates a committed one corrupts that run's frozen YTD.
    // Reported here so the operator never reaches the error in `process_payroll`.
    let employee_ids: Vec<Uuid> = inputs.employees.iter().map(|emp| emp.id).collect();
    for row in payroll_reads::employees_with_later_committed_run(
        &mut *conn,
        &employee_ids,
        company_id,
        period.tax_year,
        year,
        month,
    )
    .await?
    {
        blocking.push(
            PayrollDiagnostic::for_employee(
                "later_run_exists",
                format!(
                    "Already paid by a run for {}. That run's year-to-date figures and PCB annualisation assumed this period was already included, and nothing recomputes them, so this period cannot be inserted behind it. Delete the later run first if it must be re-created.",
                    format_period(row.earliest_later_period)
                ),
                row.employee_id,
                row.employee_number,
                row.employee_name,
            )
            .with_params(&[("period", format_period(row.earliest_later_period))]),
        );
    }

    if matches!(run_type, "regular" | "final_settlement") {
        for row in payroll_reads::employees_already_paid_in_period(
            &mut *conn,
            &employee_ids,
            company_id,
            year,
            month,
            replay_run_id,
        )
        .await?
        {
            blocking.push(
                PayrollDiagnostic::for_employee(
                    "already_paid_in_period",
                    format!(
                        "Already included in another regular payroll run for {:02}/{}. Remove them from one group or cancel the other run to avoid duplicate payment.",
                        month, year
                    ),
                    row.employee_id,
                    row.employee_number,
                    row.employee_name,
                )
                .with_params(&[("period", format_period(row.earliest_later_period))]),
            );
        }
    }

    if inputs.employees.is_empty() {
        let msg = match run_type {
            "bonus" => {
                "No employees have staged bonus entries in this payroll group for the selected period."
            }
            "commission" => {
                "No employees have staged commission entries in this payroll group for the selected period."
            }
            "off_cycle" => {
                "No employees have staged off-cycle entries or payable claims in this payroll group for the selected period."
            }
            "final_settlement" => {
                "No employees with a resignation date inside this period were found in this payroll group."
            }
            _ => "No active employees found in this payroll group for the selected period.",
        };
        blocking.push(PayrollDiagnostic::run("no_employees", msg));
    }

    // Deactivating a leaver is how a termination is recorded, so the population
    // selects on the employment window rather than the flag. An inactive row
    // with no resignation date says nothing either way, and guessing is how the
    // final payslip used to disappear. Blocking rather than advisory: there is
    // no figure to preview for these employees, only a decision to make.
    for (id, number, name) in &inputs.excluded_inactive {
        blocking.push(PayrollDiagnostic::for_employee(
            "inactive_without_resignation_date",
            "This employee is marked inactive but has no resignation date, so payroll cannot tell whether they are owed a final payslip. Set their resignation date to pay them for the days worked, re-activate them, or clear their payroll group to leave them out deliberately.",
            *id,
            number.clone(),
            name.clone(),
        ));
    }

    let (computed, failures) = compute_all(&inputs.employees, &period, &inputs);
    let computed_by_employee: HashMap<Uuid, &ComputedPayslip> =
        computed.iter().map(|c| (c.employee_id, c)).collect();
    let failure_by_employee: HashMap<Uuid, &PayrollDiagnostic> = failures
        .iter()
        .filter_map(|f| f.employee_id.map(|id| (id, f)))
        .collect();

    let mut warnings = Vec::new();
    if period.tax_year != year {
        warnings.push(
            PayrollDiagnostic::run(
                "cross_year_payment",
                format!(
                    "Wage period {:02}/{} has pay date {} in tax year {} (statutory contribution period {:02}/{}).",
                    month,
                    year,
                    pay_date,
                    period.tax_year,
                    period.contribution_month,
                    period.contribution_year
                ),
            )
            .with_params(&[
                ("tax_year", period.tax_year.to_string()),
                ("contribution_year", period.contribution_year.to_string()),
                ("contribution_month", period.contribution_month.to_string()),
            ]),
        );
    }

    // A month this group never ran leaves a hole in every later payslip's
    // year-to-date, and PCB's `remaining_months` over-counts against it — so the
    // year under-withholds. No ordering rule can repair that after the fact,
    // which is why it is advisory: a mid-year adopter's first run legitimately
    // has no prior months, and only the operator knows which case this is.
    let committed_months =
        payroll_reads::committed_months_for_group(&mut *conn, company_id, payroll_group_id, year)
            .await?;
    for emp in &inputs.employees {
        let first_owed = if emp.date_joined.year() == year {
            emp.date_joined.month() as i32
        } else if emp.date_joined.year() < year {
            1
        } else {
            month
        };
        let skipped: Vec<String> = (first_owed..month)
            .filter(|m| !committed_months.contains(m))
            .map(|m| format!("{m:02}/{year}"))
            .collect();
        if !skipped.is_empty() {
            warnings.push(
                PayrollDiagnostic::for_employee(
                    "missing_earlier_period",
                    format!(
                        "No committed payroll run for {} in this group. This period's PCB annualises over the remaining months as if those were already paid, so the year will under-withhold unless they are run or the employee genuinely was not owed them.",
                        skipped.join(", ")
                    ),
                    emp.id,
                    emp.employee_number.clone(),
                    emp.full_name.clone(),
                )
                .with_params(&[("periods", skipped.join(", "))]),
            );
        }
    }

    for emp in &inputs.employees {
        // Blocking, not advisory: SOCSO category and the EIS 57-59 / 60+
        // branches are all age-based, and there is no defensible age to assume.
        // The run refuses in `compute_payslip` for the same reason, so reporting
        // it as a warning here would promise a preview that cannot be processed.
        if emp.date_of_birth.is_none() {
            blocking.push(PayrollDiagnostic::for_employee(
                "missing_date_of_birth",
                "No date of birth on record. SOCSO category and EIS eligibility are age-based, so this employee cannot be rated. Open the employee record, set the date of birth, and preview again.",
                emp.id,
                emp.employee_number.clone(),
                emp.full_name.clone(),
            ));
        }
        // `compute_payslip` is pure and cannot emit diagnostics, so the
        // comparison between the stored EPF category and the one derived from age,
        // residency, and effective date belongs here. The column is honoured — HR
        // knows about pre-1998 elections or domestic-worker cases the derivation
        // cannot see — but a disagreement is worth a look, because the usual
        // cause is a default of 'A' left on an employee who has since turned 60
        // (Part E/C) or reached 75 (exempt under EPF Act 1991 s.43(1)).
        if let (Some(dob), Some(stored)) = (emp.date_of_birth, emp.epf_category.as_deref()) {
            let trimmed = stored.trim();
            if !trimmed.is_empty() {
                let derived = epf_service::derive_category_for(
                    calculate_age(dob, period.effective_date),
                    &emp.residency_status,
                    period.effective_date,
                )
                .unwrap_or("EXEMPT");
                if trimmed != derived {
                    warnings.push(
                        PayrollDiagnostic::for_employee(
                            "epf_category_override",
                            format!(
                                "EPF category {trimmed} is set on the employee record, but their age and residency resolve to Part {derived}. The record wins; clear it to use Part {derived}."
                            ),
                            emp.id,
                            emp.employee_number.clone(),
                            emp.full_name.clone(),
                        )
                        .with_params(&[
                            ("stored", trimmed.to_string()),
                            ("derived", derived.to_string()),
                        ]),
                    );
                }
            }
        }
        // Advisory check under Minimum Wages Order 2024 [P.U. (A) 376/2024]:
        // RM1,700/month from 1 Feb 2025 (universal from 1 Aug 2025; RM1,500 prior).
        // Part-time and internship/apprenticeship records are excluded because
        // MWO 2024 rates part-time by hourly floor (RM8.72/h) and exempts
        // statutory apprenticeship contracts under EA 1955 s.2.
        let min_wage_sen = statutory_minimum_wage_sen(period.effective_date);
        let is_full_time_standard = !matches!(emp.employment_type.as_str(), "part_time" | "intern");
        if is_full_time_standard && emp.basic_salary > 0 && emp.basic_salary < min_wage_sen {
            warnings.push(
                PayrollDiagnostic::for_employee(
                    "below_minimum_wage",
                    format!(
                        "Contracted basic salary ({} sen) is below the statutory monthly minimum wage floor ({} sen) for {}. Verify whether a lawful exemption or part-time arrangement applies.",
                        emp.basic_salary, min_wage_sen, period.effective_date
                    ),
                    emp.id,
                    emp.employee_number.clone(),
                    emp.full_name.clone(),
                )
                .with_params(&[
                    ("salary", emp.basic_salary.to_string()),
                    ("minimum", min_wage_sen.to_string()),
                ]),
            );
        }
        if emp.employment_type != "intern" {
            let min_hourly = statutory_minimum_hourly_wage_sen(period.effective_date);
            if let Some(hourly) = emp.hourly_rate.filter(|&h| h > 0 && h < min_hourly) {
                warnings.push(
                    PayrollDiagnostic::for_employee(
                        "below_minimum_wage",
                        format!(
                            "Contracted hourly rate ({} sen/h) is below the statutory hourly minimum wage floor ({} sen/h) for {}.",
                            hourly, min_hourly, period.effective_date
                        ),
                        emp.id,
                        emp.employee_number.clone(),
                        emp.full_name.clone(),
                    )
                    .with_params(&[
                        ("salary", hourly.to_string()),
                        ("minimum", min_hourly.to_string()),
                    ]),
                );
            }
            let min_daily = statutory_minimum_daily_wage_sen(period.effective_date);
            if let Some(daily) = emp.daily_rate.filter(|&d| d > 0 && d < min_daily) {
                warnings.push(
                    PayrollDiagnostic::for_employee(
                        "below_minimum_wage",
                        format!(
                            "Contracted daily rate ({} sen/day) is below the statutory daily minimum wage floor ({} sen/day) for {}.",
                            daily, min_daily, period.effective_date
                        ),
                        emp.id,
                        emp.employee_number.clone(),
                        emp.full_name.clone(),
                    )
                    .with_params(&[
                        ("salary", daily.to_string()),
                        ("minimum", min_daily.to_string()),
                    ]),
                );
            }
        }
        if emp
            .bank_account_number
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            warnings.push(PayrollDiagnostic::for_employee(
                "missing_bank_account",
                "No bank account on record, so this payslip cannot be paid by bank transfer.",
                emp.id,
                emp.employee_number.clone(),
                emp.full_name.clone(),
            ));
        }
    }

    // Entries staged against someone this run will not pay stay unprocessed and
    // roll forward silently — the operator has no other place to notice.
    for orphan in payroll_reads::staged_entries_outside_run(
        &mut *conn,
        company_id,
        payroll_group_id,
        year,
        month,
        period.period_start,
        period.period_end,
    )
    .await?
    {
        warnings.push(
            PayrollDiagnostic::for_employee(
                "staged_entries_not_in_run",
                format!(
                    "{} staged {} totalling {} sen will not be paid by this run — this employee is not in the selected payroll group for this period.",
                    orphan.entry_count,
                    if orphan.entry_count == 1 { "entry" } else { "entries" },
                    orphan.total_amount
                ),
                orphan.employee_id,
                orphan.employee_number,
                orphan.employee_name,
            )
            .with_params(&[
                ("count", orphan.entry_count.to_string()),
                ("total", orphan.total_amount.to_string()),
            ]),
        );
    }

    // Claim selection is carry-forward, so the first run after this change
    // sweeps every claim that was stuck 'approved' because it was approved after
    // its own expense month closed. That money is owed, but the run total will
    // jump against any hand-forecast, so say so before it commits rather than
    // after.
    for emp in &inputs.employees {
        let Some(claims_for_employee) = inputs.bulk.approved_claims.get(&emp.id) else {
            continue;
        };
        let earlier: Vec<&PayableClaim> = claims_for_employee
            .iter()
            .filter(|claim| claim.expense_date < period.period_start)
            .collect();
        let Some(oldest) = earlier.iter().map(|claim| claim.expense_date).min() else {
            continue;
        };
        let total = earlier.iter().try_fold(0i64, |acc, claim| {
            checked_add_money(acc, claim.amount, "claims_from_earlier_periods")
        })?;
        warnings.push(
            PayrollDiagnostic::for_employee(
                "claims_from_earlier_periods",
                format!(
                    "{} approved {} from before this period, totalling {} sen (oldest expense {}), will be reimbursed by this run. They were incurred earlier but never paid.",
                    earlier.len(),
                    if earlier.len() == 1 { "claim" } else { "claims" },
                    total,
                    oldest
                ),
                emp.id,
                emp.employee_number.clone(),
                emp.full_name.clone(),
            )
            .with_params(&[
                ("count", earlier.len().to_string()),
                ("total", total.to_string()),
                ("oldest", oldest.to_string()),
            ]),
        );
    }

    // The claims mirror of the staged-entry warning: a claim belonging to
    // someone outside the selected group is swept by no run at all, and stays
    // 'approved' with nothing to show for it.
    for orphan in payroll_reads::approved_claims_outside_run(
        &mut *conn,
        company_id,
        payroll_group_id,
        period.period_start,
        period.period_end,
    )
    .await?
    {
        warnings.push(
            PayrollDiagnostic::for_employee(
                "approved_claims_outside_run",
                format!(
                    "{} approved {} totalling {} sen will not be reimbursed by this run — this employee is not in the selected payroll group for this period.",
                    orphan.entry_count,
                    if orphan.entry_count == 1 { "claim" } else { "claims" },
                    orphan.total_amount
                ),
                orphan.employee_id,
                orphan.employee_number,
                orphan.employee_name,
            )
            .with_params(&[
                ("count", orphan.entry_count.to_string()),
                ("total", orphan.total_amount.to_string()),
            ]),
        );
    }

    // Overtime the check-out path refused to rate is silently absent from this
    // run's figures — the employee simply sees a smaller payslip. A warning
    // rather than a blocker: nothing unworked is being paid, so the run is safe
    // to commit; what is owed is an HR correction to the affected records.
    let ceiling = inputs.ot_settings.max_overtime_hours_per_day;
    for row in payroll_reads::unrated_overtime_records(
        &mut *conn,
        &employee_ids,
        period.period_start,
        period.period_end,
        &inputs.tz,
        ceiling,
    )
    .await?
    {
        warnings.push(
            PayrollDiagnostic::for_employee(
                "unrated_overtime",
                format!(
                    "{} attendance record(s) this period have overtime above the {} h/day ceiling (longest shift {} h) and were left unrated, so no overtime is paid for them. Correct the check-out times if the hours were genuinely worked.",
                    row.record_count,
                    trim_decimal(ceiling),
                    row.max_hours_worked.map(trim_decimal).unwrap_or_else(|| "?".into()),
                ),
                row.employee_id,
                row.employee_number,
                row.employee_name,
            )
            .with_params(&[
                ("count", row.record_count.to_string()),
                ("ceiling", trim_decimal(ceiling)),
                (
                    "max",
                    row.max_hours_worked
                        .map(trim_decimal)
                        .unwrap_or_else(|| "?".into()),
                ),
            ]),
        );
    }

    let mut totals = RunTotals::default();
    for emp in &inputs.employees {
        if let Some(c) = computed_by_employee.get(&emp.id) {
            totals.try_add(c)?;
        }
    }
    let employees = inputs
        .employees
        .iter()
        .map(|emp| {
            let computed = computed_by_employee.get(&emp.id);
            PayrollPreviewEmployee {
                employee_id: emp.id,
                employee_name: emp.full_name.clone(),
                employee_number: emp.employee_number.clone(),
                basic_salary: computed.map_or(0, |c| c.basic),
                total_allowances: computed.map_or(0, |c| c.total_allowances),
                total_overtime: computed.map_or(0, |c| c.total_overtime),
                total_claims: computed.map_or(0, |c| c.total_claims),
                gross_salary: computed.map_or(0, |c| c.gross),
                epf_employee: computed.map_or(0, |c| c.epf.employee),
                socso_employee: computed.map_or(0, |c| c.socso.employee),
                eis_employee: computed.map_or(0, |c| c.eis.employee),
                lindung_24h_employee: computed.map_or(0, |c| c.lindung_24h.employee),
                pcb_amount: computed.map_or(0, |c| c.pcb),
                cp38_amount: computed.map_or(0, |c| c.cp38),
                total_deductions: computed.map_or(0, |c| c.total_deductions),
                net_salary: computed.map_or(0, |c| c.net),
                employer_cost: computed.map_or(0, |c| c.employer_cost),
                working_days: computed.map_or(0, |c| c.period_days as i32),
                days_worked: computed.map_or(0, |c| c.days_worked),
                is_prorated: computed.is_some_and(|c| c.is_prorated),
                error: failure_by_employee.get(&emp.id).map(|f| f.message.clone()),
            }
        })
        .collect();

    // An employee already named by a specific blocking diagnostic above also
    // fails `compute_payslip` — that is what makes the diagnostic blocking — so
    // the generic "calculation failed" line would just repeat it in less useful
    // words. Keyed on the employee rather than on any one diagnostic code, so a
    // later specific diagnostic gets the same treatment for free. The per-row
    // `error` in the projected-payslip table is built from `failures` above and
    // is unaffected, so the operator still sees which row is at fault.
    let already_reported: std::collections::HashSet<Uuid> =
        blocking.iter().filter_map(|d| d.employee_id).collect();
    blocking.extend(failures.into_iter().filter(|f| {
        f.employee_id
            .is_none_or(|id| !already_reported.contains(&id))
    }));

    Ok(PayrollPreview {
        payroll_group_id,
        period_year: year,
        period_month: month,
        run_type: run_type.to_string(),
        tax_year: period.tax_year,
        contribution_year: period.contribution_year,
        contribution_month: period.contribution_month,
        period_start: period.period_start,
        period_end: period.period_end,
        pay_date,
        employee_count: inputs.employees.len() as i32,
        payable_count: computed.len() as i32,
        total_gross: totals.total_gross,
        total_net: totals.total_net,
        total_employer_cost: totals.total_employer_cost,
        total_epf_employee: totals.total_epf_ee,
        total_epf_employer: totals.total_epf_er,
        total_socso_employee: totals.total_socso_ee,
        total_socso_employer: totals.total_socso_er,
        total_eis_employee: totals.total_eis_ee,
        total_eis_employer: totals.total_eis_er,
        total_lindung_24h_employee: totals.total_lindung_24h_ee,
        total_pcb: totals.total_pcb,
        total_cp38: totals.total_cp38,
        total_zakat: totals.total_zakat,
        can_process: blocking.is_empty(),
        blocking,
        warnings,
        employees,
    })
}

/// Process payroll for a group in a given period.
///
/// 1. Fetch all active employees in the payroll group
/// 2. For each employee, calculate gross, statutory deductions, net
/// 3. Create PayrollRun + PayrollItems in a transaction
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
#[tracing::instrument(
    name = "payroll.process",
    skip(pool, notes),
    fields(
        company_id = %company_id,
        payroll_group_id = %payroll_group_id,
        year,
        month,
        run_id = tracing::field::Empty,
        employee_count = tracing::field::Empty,
    ),
)]
pub async fn process_payroll(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    pay_date: Date,
    processed_by: Uuid,
    notes: Option<String>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayrollRun> {
    process_payroll_inner_with_dimensions(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        pay_date,
        None,
        None,
        None,
        processed_by,
        notes,
        audit_meta,
        None,
    )
    .await
}

/// `process_payroll` with an optional progress reporter — the job executor
/// passes one so a polled status can show the run advancing; tests and the
/// synchronous path pass `None`.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub(crate) async fn process_payroll_inner(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    pay_date: Date,
    processed_by: Uuid,
    notes: Option<String>,
    audit_meta: Option<&AuditRequestMeta>,
    progress: Option<&crate::services::job_service::JobProgress>,
) -> AppResult<PayrollRun> {
    process_payroll_inner_with_dimensions(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        pay_date,
        None,
        None,
        None,
        processed_by,
        notes,
        audit_meta,
        progress,
    )
    .await
}

/// `process_payroll_inner` with explicit `tax_year`, `contribution_year`, and
/// `contribution_month` overrides for cross-year payment separation.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn process_payroll_inner_with_dimensions(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    pay_date: Date,
    tax_year: Option<i32>,
    contribution_year: Option<i32>,
    contribution_month: Option<i32>,
    processed_by: Uuid,
    notes: Option<String>,
    audit_meta: Option<&AuditRequestMeta>,
    progress: Option<&crate::services::job_service::JobProgress>,
) -> AppResult<PayrollRun> {
    process_payroll_inner_with_options(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        "regular",
        None,
        pay_date,
        tax_year,
        contribution_year,
        contribution_month,
        processed_by,
        notes,
        audit_meta,
        progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn process_payroll_inner_with_options(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    run_type: &str,
    selected_employee_ids: Option<&[Uuid]>,
    pay_date: Date,
    tax_year: Option<i32>,
    contribution_year: Option<i32>,
    contribution_month: Option<i32>,
    processed_by: Uuid,
    notes: Option<String>,
    audit_meta: Option<&AuditRequestMeta>,
    progress: Option<&crate::services::job_service::JobProgress>,
) -> AppResult<PayrollRun> {
    process_payroll_inner_with_options_fenced(
        pool,
        company_id,
        payroll_group_id,
        year,
        month,
        run_type,
        selected_employee_ids,
        pay_date,
        tax_year,
        contribution_year,
        contribution_month,
        processed_by,
        notes,
        audit_meta,
        progress,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn process_payroll_inner_with_options_fenced(
    pool: &PgPool,
    company_id: Uuid,
    payroll_group_id: Uuid,
    year: i32,
    month: i32,
    run_type: &str,
    selected_employee_ids: Option<&[Uuid]>,
    pay_date: Date,
    tax_year: Option<i32>,
    contribution_year: Option<i32>,
    contribution_month: Option<i32>,
    processed_by: Uuid,
    notes: Option<String>,
    audit_meta: Option<&AuditRequestMeta>,
    progress: Option<&crate::services::job_service::JobProgress>,
    lease_fence: Option<crate::services::job_service::LeaseFence>,
) -> AppResult<PayrollRun> {
    let run_type = normalize_run_type(run_type)?;
    // Check for existing regular run
    if run_type == "regular" {
        let existing =
            payroll_runs::count_active_for_period(pool, company_id, payroll_group_id, year, month)
                .await?;

        if existing > 0 {
            return Err(AppError::Conflict(
                "Payroll already exists for this period. Delete the eligible existing run first."
                    .into(),
            ));
        }
    }

    let period = RunPeriod::resolve_with_dimensions_and_type(
        year,
        month,
        run_type,
        pay_date,
        tax_year,
        contribution_year,
        contribution_month,
    )?;
    let effective_date = period.effective_date;

    // Validate the statutory domains once per run. Individual lookups remain
    // linked to verified rule-set IDs, so this avoids extra metadata queries
    // for every employee without weakening fail-closed use.
    statutory_rules::require_all_verified(pool, effective_date).await?;

    // Begin transaction and acquire a tax-year-level advisory lock so concurrent
    // payroll runs and cancellations/deletions/PCB edits in the same company and
    // tax year serialize cleanly without corrupting YTD figures.
    let mut tx = pool.begin().await?;
    payroll_runs::acquire_tax_year_lock(&mut *tx, company_id, period.tax_year).await?;
    if run_type == "regular"
        && payroll_runs::count_active_for_period(
            &mut *tx,
            company_id,
            payroll_group_id,
            year,
            month,
        )
        .await?
            > 0
    {
        return Err(AppError::Conflict(
            "Payroll already exists for this period. Delete the eligible existing run first."
                .into(),
        ));
    }

    if opening_balances::has_unreconciled_draft_for_year(&mut *tx, company_id, period.tax_year)
        .await?
    {
        return Err(AppError::Validation(format!(
            "Payroll cannot be processed for tax year {}: an unreconciled opening balance batch exists. Reconcile or supersede it first. Nothing has been saved.",
            period.tax_year
        )));
    }

    if crate::repositories::payroll_groups::find_by_id_in_company(
        &mut *tx,
        payroll_group_id,
        company_id,
    )
    .await?
    .is_none()
    {
        return Err(AppError::NotFound("Payroll group not found".into()));
    }

    // Create payroll run
    let run_id = Uuid::now_v7();
    tracing::Span::current().record("run_id", tracing::field::display(run_id));
    let insert_result = payroll_runs::insert_processing_with_dimensions_and_type(
        &mut *tx,
        run_id,
        company_id,
        payroll_group_id,
        year,
        month,
        run_type,
        selected_employee_ids,
        period.tax_year,
        period.contribution_year,
        period.contribution_month,
        period.period_start,
        period.period_end,
        pay_date,
        processed_by,
        notes,
    )
    .await;

    if let Err(err) = insert_result {
        let duplicate_period = matches!(
            &err,
            AppError::Database(sqlx::Error::Database(db_err))
                if matches!(
                    db_err.constraint(),
                    Some("payroll_runs_one_active_period")
                        | Some("payroll_runs_one_active_regular_period")
                        | Some("payroll_runs_active_seq_unique")
                        | Some("payroll_runs_company_id_payroll_group_id_period_year_period_key")
                )
        );
        if duplicate_period {
            return Err(AppError::Conflict(
                "Payroll already exists for this period. Delete the eligible existing run first."
                    .into(),
            ));
        }
        return Err(err);
    }

    let inputs = gather_run_inputs(
        &mut tx,
        company_id,
        payroll_group_id,
        &period,
        selected_employee_ids,
        true,
        None,
    )
    .await?;
    let RunInputs {
        employees,
        bulk: bulk_data,
        statutory,
        ot_settings,
        tz,
        excluded_inactive,
    } = inputs;

    // Fail closed on employees the population held out for an unexplained
    // reason. Paying them a full month or omitting them are both guesses, and
    // the second one is the defect this replaced. The transaction is already
    // open, so returning here drops `tx` un-committed and the `payroll_runs` row
    // inserted above is rolled back with it.
    if !excluded_inactive.is_empty() {
        let named: String = excluded_inactive
            .iter()
            .take(10)
            .map(|(_, number, name)| format!("\n• {number} {name}"))
            .collect();
        return Err(AppError::BadRequest(format!(
            "Payroll cannot be processed: {} employee(s) in this group are inactive with no resignation date, so it is not known whether they are owed a final payslip. Set a resignation date, re-activate them, or clear their payroll group to leave them out deliberately. Nothing has been saved.{}",
            excluded_inactive.len(),
            named
        )));
    }

    if employees.is_empty() {
        return Err(AppError::BadRequest(
            "No active employees found in this payroll group for the selected period".into(),
        ));
    }

    // Same run-level statutory gate the preview reports, so a misconfigured
    // schedule stops the run once rather than failing every employee.
    let schedule_problems = statutory_schedule_problems(&statutory);
    if !schedule_problems.is_empty() {
        return Err(AppError::BadRequest(format!(
            "Payroll cannot be processed. Nothing has been saved.\n• {}",
            schedule_problems.join("\n• ")
        )));
    }

    // Refuse to insert a period behind a run that already committed. That run's
    // `payroll_items.ytd_*` are frozen and printed, and its PCB annualisation
    // already assumed these months were in them — nothing recomputes either. A
    // GAP is legitimate (a group may simply not have been owed February), so the
    // guard is on the later run, not on the gap. Scoped to the employees in this
    // run, so a group whose membership changed does not block on someone who has
    // left it. The transaction is open; returning drops `tx` un-committed and the
    // `payroll_runs` row inserted above goes with it.
    let employee_ids: Vec<Uuid> = employees.iter().map(|emp| emp.id).collect();
    let later_runs = payroll_reads::employees_with_later_committed_run(
        &mut *tx,
        &employee_ids,
        company_id,
        period.tax_year,
        year,
        month,
    )
    .await?;
    if !later_runs.is_empty() {
        let named: String = later_runs
            .iter()
            .take(10)
            .map(|row| {
                format!(
                    "\n• {} {} — already paid by the run for {}",
                    row.employee_number,
                    row.employee_name,
                    format_period(row.earliest_later_period)
                )
            })
            .collect();
        return Err(AppError::Conflict(format!(
            "Payroll for {:02}/{} cannot be processed: {} employee(s) already appear in a LATER committed run, whose year-to-date figures and PCB were computed as if this period were already paid. Delete the later run first, then process this one and re-create it. Nothing has been saved.{}",
            month,
            year,
            later_runs.len(),
            named
        )));
    }

    let same_period_runs = if matches!(run_type, "regular" | "final_settlement") {
        payroll_reads::employees_already_paid_in_period(
            &mut *tx,
            &employee_ids,
            company_id,
            year,
            month,
            Some(run_id),
        )
        .await?
    } else {
        Vec::new()
    };
    if !same_period_runs.is_empty() {
        let named: String = same_period_runs
            .iter()
            .take(10)
            .map(|row| format!("\n• {} {}", row.employee_number, row.employee_name))
            .collect();
        return Err(AppError::Conflict(format!(
            "Payroll for {:02}/{} cannot be processed: {} employee(s) already belong to another active run in this period (e.g. transferred between payroll groups mid-month). Nothing has been saved.{}",
            month,
            year,
            same_period_runs.len(),
            named
        )));
    }

    tracing::Span::current().record("employee_count", employees.len());
    info!(employees = employees.len(), "starting payroll run");

    // Compute everyone first. Nothing is written until every employee succeeds,
    // and a failure reports all of them rather than only the first — the old
    // loop aborted mid-run, so fixing one problem just revealed the next.
    let inputs = RunInputs {
        employees,
        bulk: bulk_data,
        statutory,
        ot_settings,
        tz,
        excluded_inactive,
    };
    let (computed, failures) = compute_all(&inputs.employees, &period, &inputs);

    if !failures.is_empty() {
        return Err(AppError::BadRequest(format_failures(&failures)));
    }

    if let Some(p) = progress {
        p.set_total(inputs.employees.len() as i32).await;
    }

    let mut totals = RunTotals::default();
    for payslip in &computed {
        totals.try_add(payslip)?;
    }
    persist_all_payslips(&mut tx, run_id, &inputs.employees, &computed).await?;
    if let Some(p) = progress {
        p.tick(inputs.employees.len() as i32).await;
    }

    let RunTotals {
        total_gross,
        total_net,
        total_employer_cost,
        total_epf_ee,
        total_epf_er,
        total_socso_ee,
        total_socso_er,
        total_eis_ee,
        total_eis_er,
        total_lindung_24h_ee,
        total_pcb,
        total_cp38,
        total_zakat,
    } = totals;
    let employees = &inputs.employees;
    let statutory = &inputs.statutory;
    let ot_settings = &inputs.ot_settings;

    // Update run totals
    payroll_runs::update_totals_full(
        &mut *tx,
        run_id,
        total_gross,
        total_net,
        total_employer_cost,
        total_epf_ee,
        total_epf_er,
        total_socso_ee,
        total_socso_er,
        total_eis_ee,
        total_eis_er,
        total_lindung_24h_ee,
        total_pcb,
        total_cp38,
        total_zakat,
        employees.len() as i32,
    )
    .await?;

    // Record what produced these figures. The statutory tables and the company
    // overtime settings are both mutable, so without this a later rule import or
    // settings change leaves the run's numbers unreproducible. The EPF parts are
    // in here because they are now DERIVED from age and residency rather than
    // read from a column, so "which parts did this run need" is not recoverable
    // from the employee records alone once someone has a birthday.
    let mut epf_parts: Vec<String> = computed
        .iter()
        .map(|payslip| payslip.epf.category.clone())
        .collect();
    epf_parts.sort();
    epf_parts.dedup();

    payroll_runs::set_calculation_snapshot(
        &mut *tx,
        run_id,
        serde_json::json!({
            "effective_date": effective_date,
            "pay_date": pay_date,
            "tax_year": period.tax_year,
            "contribution_year": period.contribution_year,
            "contribution_month": period.contribution_month,
            "statutory_rule_sets": statutory.rule_sets(),
            "overtime_settings": ot_settings,
            "epf_categories": epf_parts,
        }),
    )
    .await?;

    // Atomic audit trail within the payroll creation transaction so a committed
    // payroll run cannot lose its audit entry if the process exits right after commit.
    crate::services::audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(processed_by),
        "process",
        "payroll_run",
        Some(run_id),
        None,
        Some(serde_json::json!({
            "year": year,
            "month": month,
            "tax_year": period.tax_year,
            "contribution_year": period.contribution_year,
            "contribution_month": period.contribution_month,
            "total_gross": total_gross,
            "total_net": total_net,
            "total_lindung_24h_employee": total_lindung_24h_ee,
            "total_cp38": total_cp38,
            "employee_count": employees.len()
        })),
        Some(&format!("Processed payroll for {:02}/{}", month, year)),
        audit_meta,
    )
    .await?;

    if let Some(fence) = lease_fence {
        fence.verify_in_tx(&mut tx).await?;
    }

    tx.commit().await?;

    info!(
        total_gross,
        total_net, total_pcb, total_employer_cost, "payroll run committed"
    );

    // Return the completed run
    let run = payroll_runs::get_by_id(pool, run_id)
        .await?
        .ok_or_else(|| AppError::Internal("Payroll run not found after creation".into()))?;

    Ok(run)
}
