use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::datetime::ymd;
use crate::core::error::{AppError, AppResult};
use crate::models::payroll::PayrollRun;
use crate::models::payroll_intelligence::{
    CompensationSimulateRequest, CompensationSimulateResponse, EmployeeVarianceRow,
    HeadcountBridge, MarginalAnalysis, PayrollRunVarianceResponse, VarianceAnomaly, VarianceDriver,
    VarianceItemRow, VarianceRunSummary, VarianceTotalsDelta,
};
use crate::models::statutory::PcbInput;
use crate::repositories::reads::payroll as payroll_reads;
use crate::repositories::{employees, payroll_runs, statutory_rule_sets};
use crate::services::statutory_tables::StatutoryTables;
use crate::services::{
    eis_service, epf_service, lindung_24h_service, pcb_calculator, socso_service,
    statutory_export_service,
};

const MAX_SIMULATABLE_AMOUNT_SEN: i64 = 500_000_000;
const MARGINAL_INCREMENT_SEN: i64 = 10_000; // RM 100.00

fn delta_bps(baseline: i64, delta: i64) -> Option<i64> {
    if baseline <= 0 {
        return None;
    }
    let scaled = i128::from(delta) * 10_000;
    let half = i128::from(baseline) / 2;
    let rounded = if scaled >= 0 {
        (scaled + half) / i128::from(baseline)
    } else {
        (scaled - half) / i128::from(baseline)
    };
    i64::try_from(rounded).ok()
}

fn summarize_run(run: &PayrollRun, items: &[VarianceItemRow]) -> VarianceRunSummary {
    let total_hrdf_sen: i64 = items
        .iter()
        .fold(0i64, |acc, it| acc.saturating_add(it.hrdf_levy));
    VarianceRunSummary {
        id: run.id,
        period_year: run.period_year,
        period_month: run.period_month,
        run_type: run.run_type.clone(),
        run_sequence: run.run_sequence,
        status: run.status.clone(),
        pay_date: run.pay_date,
        employee_count: run.employee_count,
        total_gross_sen: run.total_gross,
        total_net_sen: run.total_net,
        total_employer_cost_sen: run.total_employer_cost,
        total_hrdf_sen,
    }
}

pub async fn compute_run_variance(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    baseline_run_id: Option<Uuid>,
) -> AppResult<PayrollRunVarianceResponse> {
    let current_run = payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;

    let baseline_run = match baseline_run_id {
        Some(base_id) => {
            if base_id == run_id {
                return Err(AppError::BadRequest(
                    "Baseline payroll run must differ from current run".into(),
                ));
            }
            let r = payroll_runs::get_for_company(pool, base_id, company_id)
                .await?
                .ok_or_else(|| AppError::NotFound("Baseline payroll run not found".into()))?;
            if r.status == "cancelled" {
                return Err(AppError::BadRequest(
                    "Cancelled payroll run cannot be used as variance baseline".into(),
                ));
            }
            Some(r)
        }
        None => {
            payroll_reads::find_previous_baseline_run(
                pool,
                company_id,
                current_run.payroll_group_id,
                &current_run.run_type,
                current_run.id,
                current_run.period_year,
                current_run.period_month,
                current_run.run_sequence,
            )
            .await?
        }
    };

    let current_items =
        payroll_reads::list_run_items_for_variance(pool, company_id, run_id).await?;
    let baseline_items = match baseline_run.as_ref() {
        Some(base) => payroll_reads::list_run_items_for_variance(pool, company_id, base.id).await?,
        None => Vec::new(),
    };

    let current_summary = summarize_run(&current_run, &current_items);
    let baseline_summary = baseline_run
        .as_ref()
        .map(|r| summarize_run(r, &baseline_items));

    let cur_map: HashMap<Uuid, &VarianceItemRow> =
        current_items.iter().map(|i| (i.employee_id, i)).collect();
    let base_map: HashMap<Uuid, &VarianceItemRow> =
        baseline_items.iter().map(|i| (i.employee_id, i)).collect();

    let all_emp_ids: BTreeSet<Uuid> = cur_map.keys().chain(base_map.keys()).copied().collect();

    let mut retained_count = 0usize;
    let mut joiner_count = 0usize;
    let mut leaver_count = 0usize;
    let mut joiner_gross_impact_sen = 0i64;
    let mut leaver_gross_impact_sen = 0i64;
    let mut retained_gross_delta_sen = 0i64;
    let mut joiner_net_impact_sen = 0i64;
    let mut leaver_net_impact_sen = 0i64;
    let mut retained_net_delta_sen = 0i64;

    let mut anomalies = Vec::new();
    let mut employee_variances = Vec::with_capacity(all_emp_ids.len());

    let cur_item_gross_sum: i64 = current_items
        .iter()
        .fold(0i64, |acc, r| acc.saturating_add(r.gross_salary));
    let base_item_gross_sum: i64 = baseline_items
        .iter()
        .fold(0i64, |acc, r| acc.saturating_add(r.gross_salary));
    let cur_item_net_sum: i64 = current_items
        .iter()
        .fold(0i64, |acc, r| acc.saturating_add(r.net_salary));
    let base_item_net_sum: i64 = baseline_items
        .iter()
        .fold(0i64, |acc, r| acc.saturating_add(r.net_salary));

    for emp_id in all_emp_ids {
        match (
            cur_map.get(&emp_id).copied(),
            base_map.get(&emp_id).copied(),
        ) {
            (Some(c), Some(b)) => {
                retained_count += 1;
                let gross_delta = c.gross_salary - b.gross_salary;
                let net_delta = c.net_salary - b.net_salary;
                let pcb_delta = c.pcb_amount - b.pcb_amount;
                let cost_delta = (c.employer_cost + c.hrdf_levy) - (b.employer_cost + b.hrdf_levy);
                let net_bps = delta_bps(b.net_salary, net_delta);
                let pcb_bps = delta_bps(b.pcb_amount, pcb_delta);

                retained_gross_delta_sen = retained_gross_delta_sen.saturating_add(gross_delta);
                retained_net_delta_sen = retained_net_delta_sen.saturating_add(net_delta);

                if c.net_salary <= 0 {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: "negative_or_zero_net".into(),
                        severity: "high".into(),
                        baseline_sen: b.net_salary,
                        current_sen: c.net_salary,
                        delta_sen: net_delta,
                        delta_bps: net_bps,
                    });
                } else if let Some(pct) = net_bps
                    && pct.abs() >= 1500
                    && net_delta.abs() >= 20_000
                {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: if net_delta >= 0 {
                            "net_pay_spike".into()
                        } else {
                            "net_pay_drop".into()
                        },
                        severity: if pct.abs() >= 3000 { "high" } else { "medium" }.into(),
                        baseline_sen: b.net_salary,
                        current_sen: c.net_salary,
                        delta_sen: net_delta,
                        delta_bps: net_bps,
                    });
                }

                if pcb_delta >= 10_000 && (b.pcb_amount == 0 || pcb_bps.unwrap_or(0) >= 3000) {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: "pcb_jump".into(),
                        severity: if pcb_delta >= 50_000 {
                            "high"
                        } else {
                            "medium"
                        }
                        .into(),
                        baseline_sen: b.pcb_amount,
                        current_sen: c.pcb_amount,
                        delta_sen: pcb_delta,
                        delta_bps: pcb_bps,
                    });
                }

                if c.basic_salary > 0
                    && i128::from(c.total_overtime) * 100 >= i128::from(c.basic_salary) * 30
                {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: "high_overtime".into(),
                        severity: "medium".into(),
                        baseline_sen: b.total_overtime,
                        current_sen: c.total_overtime,
                        delta_sen: c.total_overtime - b.total_overtime,
                        delta_bps: delta_bps(b.total_overtime, c.total_overtime - b.total_overtime),
                    });
                }

                if c.unpaid_leave_deduction > b.unpaid_leave_deduction
                    && c.unpaid_leave_deduction >= 10_000
                {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: "unpaid_leave_impact".into(),
                        severity: "info".into(),
                        baseline_sen: b.unpaid_leave_deduction,
                        current_sen: c.unpaid_leave_deduction,
                        delta_sen: c.unpaid_leave_deduction - b.unpaid_leave_deduction,
                        delta_bps: delta_bps(
                            b.unpaid_leave_deduction,
                            c.unpaid_leave_deduction - b.unpaid_leave_deduction,
                        ),
                    });
                }

                employee_variances.push(EmployeeVarianceRow {
                    employee_id: emp_id,
                    employee_number: c.employee_number.clone(),
                    employee_name: c.employee_name.clone(),
                    department: c.department.clone(),
                    status: "retained".into(),
                    baseline_gross_sen: b.gross_salary,
                    current_gross_sen: c.gross_salary,
                    gross_delta_sen: gross_delta,
                    baseline_net_sen: b.net_salary,
                    current_net_sen: c.net_salary,
                    net_delta_sen: net_delta,
                    net_delta_bps: net_bps,
                    baseline_pcb_sen: b.pcb_amount,
                    current_pcb_sen: c.pcb_amount,
                    pcb_delta_sen: pcb_delta,
                    employer_cost_delta_sen: cost_delta,
                });
            }
            (Some(c), None) => {
                joiner_count += 1;
                joiner_gross_impact_sen = joiner_gross_impact_sen.saturating_add(c.gross_salary);
                joiner_net_impact_sen = joiner_net_impact_sen.saturating_add(c.net_salary);

                if baseline_summary.is_some() {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: "new_joiner".into(),
                        severity: "info".into(),
                        baseline_sen: 0,
                        current_sen: c.net_salary,
                        delta_sen: c.net_salary,
                        delta_bps: None,
                    });
                }
                if c.net_salary <= 0 {
                    anomalies.push(VarianceAnomaly {
                        employee_id: emp_id,
                        employee_number: c.employee_number.clone(),
                        employee_name: c.employee_name.clone(),
                        department: c.department.clone(),
                        kind: "negative_or_zero_net".into(),
                        severity: "high".into(),
                        baseline_sen: 0,
                        current_sen: c.net_salary,
                        delta_sen: c.net_salary,
                        delta_bps: None,
                    });
                }

                employee_variances.push(EmployeeVarianceRow {
                    employee_id: emp_id,
                    employee_number: c.employee_number.clone(),
                    employee_name: c.employee_name.clone(),
                    department: c.department.clone(),
                    status: "joiner".into(),
                    baseline_gross_sen: 0,
                    current_gross_sen: c.gross_salary,
                    gross_delta_sen: c.gross_salary,
                    baseline_net_sen: 0,
                    current_net_sen: c.net_salary,
                    net_delta_sen: c.net_salary,
                    net_delta_bps: None,
                    baseline_pcb_sen: 0,
                    current_pcb_sen: c.pcb_amount,
                    pcb_delta_sen: c.pcb_amount,
                    employer_cost_delta_sen: c.employer_cost + c.hrdf_levy,
                });
            }
            (None, Some(b)) => {
                leaver_count += 1;
                leaver_gross_impact_sen = leaver_gross_impact_sen.saturating_add(b.gross_salary);
                leaver_net_impact_sen = leaver_net_impact_sen.saturating_add(b.net_salary);

                anomalies.push(VarianceAnomaly {
                    employee_id: emp_id,
                    employee_number: b.employee_number.clone(),
                    employee_name: b.employee_name.clone(),
                    department: b.department.clone(),
                    kind: "leaver".into(),
                    severity: "info".into(),
                    baseline_sen: b.net_salary,
                    current_sen: 0,
                    delta_sen: -b.net_salary,
                    delta_bps: Some(-10_000),
                });

                employee_variances.push(EmployeeVarianceRow {
                    employee_id: emp_id,
                    employee_number: b.employee_number.clone(),
                    employee_name: b.employee_name.clone(),
                    department: b.department.clone(),
                    status: "leaver".into(),
                    baseline_gross_sen: b.gross_salary,
                    current_gross_sen: 0,
                    gross_delta_sen: -b.gross_salary,
                    baseline_net_sen: b.net_salary,
                    current_net_sen: 0,
                    net_delta_sen: -b.net_salary,
                    net_delta_bps: Some(-10_000),
                    baseline_pcb_sen: b.pcb_amount,
                    current_pcb_sen: 0,
                    pcb_delta_sen: -b.pcb_amount,
                    employer_cost_delta_sen: -(b.employer_cost + b.hrdf_levy),
                });
            }
            (None, None) => {}
        }
    }

    employee_variances.sort_by(|a, b| {
        b.net_delta_sen
            .abs()
            .cmp(&a.net_delta_sen.abs())
            .then_with(|| a.employee_number.cmp(&b.employee_number))
    });
    anomalies.sort_by(|a, b| {
        let rank = |s: &str| match s {
            "high" => 0,
            "medium" => 1,
            _ => 2,
        };
        rank(&a.severity)
            .cmp(&rank(&b.severity))
            .then_with(|| b.delta_sen.abs().cmp(&a.delta_sen.abs()))
    });

    let base_gross = baseline_summary.as_ref().map_or(0, |s| s.total_gross_sen);
    let base_net = baseline_summary.as_ref().map_or(0, |s| s.total_net_sen);
    let base_cost = baseline_summary
        .as_ref()
        .map_or(0, |s| s.total_employer_cost_sen);
    let base_hrdf = baseline_summary.as_ref().map_or(0, |s| s.total_hrdf_sen);
    let base_hc = baseline_summary.as_ref().map_or(0, |s| s.employee_count);

    let gross_delta_sen = cur_item_gross_sum - base_item_gross_sum;
    let net_delta_sen = cur_item_net_sum - base_item_net_sum;

    let totals_delta = VarianceTotalsDelta {
        gross_delta_sen: current_summary.total_gross_sen - base_gross,
        net_delta_sen: current_summary.total_net_sen - base_net,
        employer_cost_delta_sen: current_summary.total_employer_cost_sen - base_cost,
        hrdf_delta_sen: current_summary.total_hrdf_sen - base_hrdf,
        headcount_delta: current_summary.employee_count - base_hc,
        gross_delta_bps: delta_bps(base_gross, current_summary.total_gross_sen - base_gross),
        net_delta_bps: delta_bps(base_net, current_summary.total_net_sen - base_net),
        employer_cost_delta_bps: delta_bps(
            base_cost,
            current_summary.total_employer_cost_sen - base_cost,
        ),
    };

    let headcount_bridge = HeadcountBridge {
        retained_count,
        joiner_count,
        leaver_count,
        joiner_gross_impact_sen,
        leaver_gross_impact_sen,
        retained_gross_delta_sen,
        joiner_net_impact_sen,
        leaver_net_impact_sen,
        retained_net_delta_sen,
        reconciles_gross: joiner_gross_impact_sen - leaver_gross_impact_sen
            + retained_gross_delta_sen
            == gross_delta_sen,
        reconciles_net: joiner_net_impact_sen - leaver_net_impact_sen + retained_net_delta_sen
            == net_delta_sen,
    };

    let sum_items = |rows: &[VarianceItemRow], f: fn(&VarianceItemRow) -> i64| -> i64 {
        rows.iter().fold(0i64, |acc, r| acc.saturating_add(f(r)))
    };

    type DriverSpec = (
        &'static str,
        &'static str,
        &'static str,
        fn(&VarianceItemRow) -> i64,
    );
    let driver_specs: [DriverSpec; 19] = [
        ("basic_salary", "Basic Salary", "earning", |r| {
            r.basic_salary
        }),
        ("allowances", "Allowances", "earning", |r| {
            r.total_allowances
        }),
        ("overtime", "Overtime", "earning", |r| r.total_overtime),
        ("bonus", "Bonus", "earning", |r| r.total_bonus),
        ("commission", "Commission", "earning", |r| {
            r.total_commission
        }),
        ("claims", "Reimbursements / Claims", "earning", |r| {
            r.total_claims
        }),
        ("unpaid_leave", "Unpaid Leave", "deduction", |r| {
            r.unpaid_leave_deduction
        }),
        ("epf_ee", "EPF (Employee)", "deduction", |r| r.epf_employee),
        ("socso_ee", "SOCSO (Employee)", "deduction", |r| {
            r.socso_employee
        }),
        ("eis_ee", "EIS (Employee)", "deduction", |r| r.eis_employee),
        ("lindung_ee", "LINDUNG 24h", "deduction", |r| {
            r.lindung_24h_employee
        }),
        ("pcb", "PCB / MTD", "deduction", |r| r.pcb_amount),
        ("cp38", "CP38", "deduction", |r| r.cp38_amount),
        ("zakat", "Zakat", "deduction", |r| r.zakat_amount),
        ("other_deductions", "Other Deductions", "deduction", |r| {
            r.other_deductions
        }),
        ("epf_er", "EPF (Employer)", "statutory_er", |r| {
            r.epf_employer
        }),
        ("socso_er", "SOCSO (Employer)", "statutory_er", |r| {
            r.socso_employer
        }),
        ("eis_er", "EIS (Employer)", "statutory_er", |r| {
            r.eis_employer
        }),
        ("hrdf_levy", "HRDF Levy", "levy", |r| r.hrdf_levy),
    ];

    let drivers: Vec<VarianceDriver> = driver_specs
        .into_iter()
        .map(|(key, label, category, extractor)| {
            let base = sum_items(&baseline_items, extractor);
            let cur = sum_items(&current_items, extractor);
            let delta = cur - base;
            VarianceDriver {
                key: key.into(),
                label: label.into(),
                category: category.into(),
                baseline_sen: base,
                current_sen: cur,
                delta_sen: delta,
                delta_bps: delta_bps(base, delta),
            }
        })
        .collect();

    Ok(PayrollRunVarianceResponse {
        current_run: current_summary,
        baseline_run: baseline_summary,
        totals_delta,
        headcount_bridge,
        drivers,
        anomalies,
        employee_variances,
    })
}

#[derive(Debug, Clone)]
struct SimEval {
    basic_salary_sen: i64,
    gross_salary_sen: i64,
    taxable_gross_sen: i64,
    epf_wage_sen: i64,
    socso_wage_sen: i64,
    eis_wage_sen: i64,
    epf_category: String,
    epf_employee_sen: i64,
    epf_employer_sen: i64,
    socso_employee_sen: i64,
    socso_employer_sen: i64,
    eis_employee_sen: i64,
    eis_employer_sen: i64,
    lindung_24h_employee_sen: i64,
    pcb_sen: i64,
    zakat_sen: i64,
    total_employee_deductions_sen: i64,
    net_salary_sen: i64,
    hrdf_levy_sen: i64,
    employer_statutory_sen: i64,
    total_employer_cost_sen: i64,
}

struct SimProfile {
    monthly_taxable_allowances_sen: i64,
    monthly_non_taxable_allowances_sen: i64,
    bonus_sen: i64,
    commission_sen: i64,
    overtime_sen: i64,
    bik_monthly_sen: i64,
    vola_monthly_sen: i64,
    month: i32,
    age: i32,
    residency_status: String,
    epf_category: Option<String>,
    is_tax_resident: bool,
    marital_status: String,
    working_spouse: bool,
    num_children: i32,
    num_children_18_plus_edu: i32,
    num_disabled_children: i32,
    is_disabled: bool,
    spouse_disabled: bool,
    zakat_monthly_sen: i64,
    hrdf_enabled: bool,
    hrdf_rate: Decimal,
    lindung_24h_opted_out: bool,
    socso_prior_contributor: bool,
    eis_prior_contributor: bool,
}

fn evaluate_compensation_point(
    tables: &StatutoryTables,
    p: &SimProfile,
    basic_salary_sen: i64,
) -> AppResult<SimEval> {
    let basic = basic_salary_sen.max(0);
    let additional = p.bonus_sen.saturating_add(p.commission_sen);
    let normal_epf_wage = basic.saturating_add(p.monthly_taxable_allowances_sen);
    let bonus_epf_wage = additional;
    let epf_wage = normal_epf_wage.saturating_add(bonus_epf_wage);

    let socso_wage = basic
        .saturating_add(p.monthly_taxable_allowances_sen)
        .saturating_add(p.monthly_non_taxable_allowances_sen)
        .saturating_add(p.overtime_sen)
        .saturating_add(p.commission_sen);
    let eis_wage = socso_wage;

    let gross = basic
        .saturating_add(p.monthly_taxable_allowances_sen)
        .saturating_add(p.monthly_non_taxable_allowances_sen)
        .saturating_add(additional)
        .saturating_add(p.overtime_sen);

    let taxable_gross = basic
        .saturating_add(p.monthly_taxable_allowances_sen)
        .saturating_add(additional)
        .saturating_add(p.overtime_sen);

    let epf = epf_service::calculate_epf_with_bonus_proviso(
        tables,
        epf_wage,
        normal_epf_wage,
        bonus_epf_wage,
        p.age,
        &p.residency_status,
        p.epf_category.as_deref(),
    )?;

    let is_foreigner = p.residency_status.eq_ignore_ascii_case("foreigner");
    let socso = socso_service::calculate_socso_with(
        tables,
        socso_wage,
        p.age,
        is_foreigner,
        p.socso_prior_contributor,
    )?;
    let eis = eis_service::calculate_eis_with(
        tables,
        eis_wage,
        p.age,
        is_foreigner,
        p.eis_prior_contributor,
    )?;
    let lindung = lindung_24h_service::calculate_lindung_24h_with(
        tables,
        socso_wage,
        is_foreigner,
        p.lindung_24h_opted_out,
    )?;

    let normal_remuneration = basic
        .saturating_add(p.monthly_taxable_allowances_sen)
        .saturating_add(p.overtime_sen);

    let (pcb_epf_monthly, pcb_socso_monthly, pcb_eis_monthly) = if additional > 0 {
        let n_epf = epf_service::calculate_epf_with(
            tables,
            normal_epf_wage,
            p.age,
            &p.residency_status,
            p.epf_category.as_deref(),
        )?;
        let n_socso_wage = socso_wage - p.commission_sen;
        let n_socso = socso_service::calculate_socso_with(
            tables,
            n_socso_wage,
            p.age,
            is_foreigner,
            p.socso_prior_contributor,
        )?;
        let n_eis = eis_service::calculate_eis_with(
            tables,
            n_socso_wage,
            p.age,
            is_foreigner,
            p.eis_prior_contributor,
        )?;
        (n_epf.employee, n_socso.employee, n_eis.employee)
    } else {
        (epf.employee, socso.employee, eis.employee)
    };
    let epf_additional_monthly = (epf.employee - pcb_epf_monthly).max(0);

    let pcb_input = PcbInput {
        monthly_normal_remuneration: normal_remuneration,
        epf_employee_monthly: pcb_epf_monthly,
        socso_employee_monthly: pcb_socso_monthly,
        eis_employee_monthly: pcb_eis_monthly,
        zakat_monthly: p.zakat_monthly_sen,
        marital_status: p.marital_status.clone(),
        working_spouse: p.working_spouse,
        num_children: p.num_children,
        months_worked: p.month,
        ytd_gross: 0,
        ytd_pcb: 0,
        ytd_epf: 0,
        ytd_socso: 0,
        ytd_eis: 0,
        ytd_zakat: 0,
        tp1_relief_ytd: 0,
        bonus_amount: additional,
        is_tax_resident: p.is_tax_resident,
        is_disabled: p.is_disabled,
        spouse_disabled: p.spouse_disabled,
        num_disabled_children: p.num_disabled_children,
        num_children_18_plus_edu: p.num_children_18_plus_edu,
        bik_monthly: p.bik_monthly_sen,
        vola_monthly: p.vola_monthly_sen,
        epf_additional_monthly,
    };
    let pcb_sen = pcb_calculator::calculate_pcb_with(tables, &pcb_input)?;

    let zakat_sen = p.zakat_monthly_sen.max(0);
    let total_employee_deductions_sen = epf
        .employee
        .saturating_add(socso.employee)
        .saturating_add(eis.employee)
        .saturating_add(lindung.employee)
        .saturating_add(pcb_sen)
        .saturating_add(zakat_sen);
    let net_salary_sen = gross - total_employee_deductions_sen;

    let hrdf_levy_sen = if p.hrdf_enabled {
        let hrdf_wage = basic.saturating_add(p.monthly_taxable_allowances_sen);
        (Decimal::from(hrdf_wage) * p.hrdf_rate)
            .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
            .unwrap_or(0)
            .max(0)
    } else {
        0
    };

    let employer_statutory_sen = epf
        .employer
        .saturating_add(socso.employer)
        .saturating_add(eis.employer);
    let total_employer_cost_sen = gross
        .saturating_add(employer_statutory_sen)
        .saturating_add(hrdf_levy_sen);

    Ok(SimEval {
        basic_salary_sen: basic,
        gross_salary_sen: gross,
        taxable_gross_sen: taxable_gross,
        epf_wage_sen: epf_wage,
        socso_wage_sen: socso_wage,
        eis_wage_sen: eis_wage,
        epf_category: epf.category,
        epf_employee_sen: epf.employee,
        epf_employer_sen: epf.employer,
        socso_employee_sen: socso.employee,
        socso_employer_sen: socso.employer,
        eis_employee_sen: eis.employee,
        eis_employer_sen: eis.employer,
        lindung_24h_employee_sen: lindung.employee,
        pcb_sen,
        zakat_sen,
        total_employee_deductions_sen,
        net_salary_sen,
        hrdf_levy_sen,
        employer_statutory_sen,
        total_employer_cost_sen,
    })
}

async fn resolve_simulation_tax_year(pool: &PgPool, requested: Option<i32>) -> AppResult<i32> {
    if let Some(y) = requested {
        return Ok(y);
    }
    let now_year = OffsetDateTime::now_utc().date().year();
    let sets = statutory_rule_sets::list_all_with_counts(pool).await?;
    let pcb_verified: Vec<(i32, Option<i32>)> = sets
        .iter()
        .filter(|s| s.rule_code == "pcb" && s.status == "verified")
        .map(|s| (s.effective_from.year(), s.effective_to.map(|d| d.year())))
        .collect();
    if pcb_verified
        .iter()
        .any(|(from_y, to_y)| now_year >= *from_y && to_y.is_none_or(|y| now_year <= y))
    {
        return Ok(now_year);
    }
    if let Some(latest_year) = pcb_verified
        .into_iter()
        .map(|(from_y, to_y)| to_y.unwrap_or(from_y))
        .max()
    {
        return Ok(latest_year);
    }
    Ok(now_year)
}

pub async fn simulate_compensation(
    pool: &PgPool,
    company_id: Uuid,
    req: CompensationSimulateRequest,
) -> AppResult<CompensationSimulateResponse> {
    if !matches!(req.mode.as_str(), "forward" | "gross_up") {
        return Err(AppError::BadRequest(
            "Simulation mode must be 'forward' or 'gross_up'".into(),
        ));
    }
    if req.amount_sen < 0 || req.amount_sen > MAX_SIMULATABLE_AMOUNT_SEN {
        return Err(AppError::BadRequest(
            "Simulation amount must be between RM 0 and RM 5,000,000".into(),
        ));
    }
    for (label, v) in [
        (
            "monthly_taxable_allowances_sen",
            req.monthly_taxable_allowances_sen,
        ),
        (
            "monthly_non_taxable_allowances_sen",
            req.monthly_non_taxable_allowances_sen,
        ),
        ("bonus_sen", req.bonus_sen),
        ("commission_sen", req.commission_sen),
        ("overtime_sen", req.overtime_sen),
        ("bik_monthly_sen", req.bik_monthly_sen),
        ("vola_monthly_sen", req.vola_monthly_sen),
    ] {
        if !(0..=MAX_SIMULATABLE_AMOUNT_SEN).contains(&v) {
            return Err(AppError::BadRequest(format!(
                "{label} must be between 0 and {MAX_SIMULATABLE_AMOUNT_SEN} sen"
            )));
        }
    }

    let month = req.month.unwrap_or(6);
    if !(1..=12).contains(&month) {
        return Err(AppError::BadRequest(
            "Contribution month must be between 1 and 12".into(),
        ));
    }

    let emp = match req.employee_id {
        Some(emp_id) => Some(
            employees::get(pool, emp_id, company_id)
                .await?
                .ok_or_else(|| AppError::NotFound("Employee not found".into()))?,
        ),
        None => None,
    };

    let tax_year = resolve_simulation_tax_year(pool, req.tax_year).await?;
    let effective_date = ymd(tax_year, month as u32, 15)
        .ok_or_else(|| AppError::BadRequest("Invalid tax year or month".into()))?;

    let mut conn = pool.acquire().await?;
    let (company_hrdf_enabled, _, hrdf_rate) =
        statutory_export_service::resolve_hrdf_policy_on(&mut conn, company_id).await?;
    let tables =
        StatutoryTables::load_on_for_tax_year(&mut conn, effective_date, effective_date, tax_year)
            .await?;

    let derived_age = emp.as_ref().and_then(|e| e.date_of_birth).map(|dob| {
        let mut a = effective_date.year() - dob.year();
        if (effective_date.month(), effective_date.day()) < (dob.month(), dob.day()) {
            a -= 1;
        }
        a.max(0)
    });

    let profile = SimProfile {
        monthly_taxable_allowances_sen: req.monthly_taxable_allowances_sen,
        monthly_non_taxable_allowances_sen: req.monthly_non_taxable_allowances_sen,
        bonus_sen: req.bonus_sen,
        commission_sen: req.commission_sen,
        overtime_sen: req.overtime_sen,
        bik_monthly_sen: if req.bik_monthly_sen > 0 {
            req.bik_monthly_sen
        } else {
            emp.as_ref().map_or(0, |e| e.bik_monthly_sen)
        },
        vola_monthly_sen: if req.vola_monthly_sen > 0 {
            req.vola_monthly_sen
        } else {
            emp.as_ref().map_or(0, |e| e.vola_monthly_sen)
        },
        month,
        age: req.age.or(derived_age).unwrap_or(30).clamp(16, 100),
        residency_status: req
            .residency_status
            .clone()
            .or_else(|| emp.as_ref().map(|e| e.residency_status.clone()))
            .unwrap_or_else(|| "citizen".into()),
        epf_category: req
            .epf_category
            .clone()
            .or_else(|| emp.as_ref().and_then(|e| e.epf_category.clone())),
        is_tax_resident: req
            .is_tax_resident
            .unwrap_or_else(|| emp.as_ref().is_none_or(|e| e.is_tax_resident)),
        marital_status: req
            .marital_status
            .clone()
            .or_else(|| emp.as_ref().and_then(|e| e.marital_status.clone()))
            .unwrap_or_else(|| "single".into()),
        working_spouse: req
            .working_spouse
            .unwrap_or_else(|| emp.as_ref().and_then(|e| e.working_spouse).unwrap_or(false)),
        num_children: req
            .num_children
            .unwrap_or_else(|| emp.as_ref().and_then(|e| e.num_children).unwrap_or(0))
            .clamp(0, 30),
        num_children_18_plus_edu: req
            .num_children_18_plus_edu
            .unwrap_or_else(|| emp.as_ref().map_or(0, |e| e.num_children_18_plus_edu))
            .clamp(0, 30),
        num_disabled_children: req
            .num_disabled_children
            .unwrap_or_else(|| emp.as_ref().map_or(0, |e| e.num_disabled_children))
            .clamp(0, 30),
        is_disabled: req
            .is_disabled
            .unwrap_or_else(|| emp.as_ref().is_some_and(|e| e.is_disabled)),
        spouse_disabled: req
            .spouse_disabled
            .unwrap_or_else(|| emp.as_ref().is_some_and(|e| e.spouse_disabled)),
        zakat_monthly_sen: req
            .zakat_monthly_sen
            .unwrap_or_else(|| {
                emp.as_ref()
                    .and_then(|e| e.zakat_monthly_amount)
                    .unwrap_or(0)
            })
            .max(0),
        hrdf_enabled: req.hrdf_applicable.unwrap_or_else(|| {
            company_hrdf_enabled
                && emp
                    .as_ref()
                    .and_then(|e| e.hrdf_contribution)
                    .unwrap_or(true)
        }),
        hrdf_rate,
        lindung_24h_opted_out: req
            .lindung_24h_opted_out
            .unwrap_or_else(|| emp.as_ref().is_some_and(|e| e.lindung_24h_opted_out)),
        socso_prior_contributor: req
            .socso_prior_contributor
            .unwrap_or_else(|| emp.as_ref().is_some_and(|e| e.socso_prior_contributor)),
        eis_prior_contributor: req
            .eis_prior_contributor
            .unwrap_or_else(|| emp.as_ref().is_some_and(|e| e.eis_prior_contributor)),
    };

    let (solved, target_net_sen, discrete_cliff_detected, exact_net_achieved) = if req.mode
        == "forward"
    {
        let ev = evaluate_compensation_point(&tables, &profile, req.amount_sen)?;
        (ev, None, false, true)
    } else {
        let target = req.amount_sen;
        let zero_ev = evaluate_compensation_point(&tables, &profile, 0)?;
        if zero_ev.net_salary_sen >= target {
            let exact = zero_ev.net_salary_sen == target;
            (zero_ev, Some(target), !exact, exact)
        } else {
            let mut lo = 0i64;
            let mut hi = target.clamp(100_000, MAX_SIMULATABLE_AMOUNT_SEN);
            while hi < MAX_SIMULATABLE_AMOUNT_SEN {
                let ev_hi = evaluate_compensation_point(&tables, &profile, hi)?;
                if ev_hi.net_salary_sen >= target {
                    break;
                }
                lo = hi;
                hi = hi.saturating_mul(2).min(MAX_SIMULATABLE_AMOUNT_SEN);
            }
            let hi_ev = evaluate_compensation_point(&tables, &profile, hi)?;
            if hi_ev.net_salary_sen < target {
                return Err(AppError::BadRequest(
                    "Target net pay exceeds maximum simulatable salary cap".into(),
                ));
            }

            while lo + 1 < hi {
                let mid = lo + (hi - lo) / 2;
                let ev_mid = evaluate_compensation_point(&tables, &profile, mid)?;
                if ev_mid.net_salary_sen >= target {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let b_star = hi;

            // Scan bounded discrete neighbourhood around b_star to capture any EPF/SOCSO/EIS/PCB
            // discrete table cliffs (e.g. crossing a RM20/RM100 band jumps employee deduction).
            let scan_start = b_star.saturating_sub(25_000);
            let scan_end = b_star
                .saturating_add(25_000)
                .min(MAX_SIMULATABLE_AMOUNT_SEN);
            let mut cliff_seen = false;
            let mut prev_coarse_net: Option<i64> = None;
            let mut candidate_windows: Vec<(i64, i64)> = vec![(
                b_star.saturating_sub(2_500),
                (b_star + 2_500).min(MAX_SIMULATABLE_AMOUNT_SEN),
            )];

            let mut x = scan_start;
            while x <= scan_end {
                let ev = evaluate_compensation_point(&tables, &profile, x)?;
                if let Some(prev) = prev_coarse_net {
                    if ev.net_salary_sen < prev {
                        cliff_seen = true;
                    }
                    if (prev < target && ev.net_salary_sen >= target)
                        || (prev >= target && ev.net_salary_sen < target)
                        || (ev.net_salary_sen - target).abs() <= 500
                    {
                        candidate_windows.push((
                            x.saturating_sub(500).max(scan_start),
                            (x + 500).min(scan_end),
                        ));
                    }
                }
                prev_coarse_net = Some(ev.net_salary_sen);
                x += 250;
            }

            let mut best_exact: Option<SimEval> = None;
            let mut best_above: Option<SimEval> = None;

            for (w_lo, w_hi) in candidate_windows {
                for b in w_lo..=w_hi {
                    let ev = evaluate_compensation_point(&tables, &profile, b)?;
                    if ev.net_salary_sen == target {
                        if best_exact
                            .as_ref()
                            .is_none_or(|cur| ev.basic_salary_sen < cur.basic_salary_sen)
                        {
                            best_exact = Some(ev);
                        }
                    } else if ev.net_salary_sen > target {
                        let is_better = best_above.as_ref().is_none_or(|cur| {
                            let d_new = ev.net_salary_sen - target;
                            let d_cur = cur.net_salary_sen - target;
                            d_new < d_cur
                                || (d_new == d_cur && ev.basic_salary_sen < cur.basic_salary_sen)
                        });
                        if is_better {
                            best_above = Some(ev);
                        }
                    }
                }
            }

            if let Some(exact) = best_exact {
                (exact, Some(target), cliff_seen, true)
            } else {
                let chosen = best_above.unwrap_or(hi_ev);
                (chosen, Some(target), true, false)
            }
        }
    };

    let plus_100 = evaluate_compensation_point(
        &tables,
        &profile,
        solved
            .basic_salary_sen
            .saturating_add(MARGINAL_INCREMENT_SEN),
    )?;
    let delta_net_sen = plus_100.net_salary_sen - solved.net_salary_sen;
    let delta_employer_cost_sen = plus_100.total_employer_cost_sen - solved.total_employer_cost_sen;

    let normal_epf_wage = solved
        .basic_salary_sen
        .saturating_add(profile.monthly_taxable_allowances_sen);
    let additional_wage = profile.bonus_sen.saturating_add(profile.commission_sen);
    let epf_bonus_proviso_triggered = solved.epf_category == "A"
        && additional_wage > 0
        && normal_epf_wage <= 500_000
        && solved.epf_wage_sen > 500_000;

    let net_variance_sen = target_net_sen.map_or(0, |t| solved.net_salary_sen - t);

    let marginal = MarginalAnalysis {
        increment_gross_sen: MARGINAL_INCREMENT_SEN,
        delta_net_sen,
        delta_employer_cost_sen,
        marginal_keep_bps: delta_bps(MARGINAL_INCREMENT_SEN, delta_net_sen).unwrap_or(0),
        marginal_employer_multiplier_bps: delta_bps(
            MARGINAL_INCREMENT_SEN,
            delta_employer_cost_sen,
        )
        .unwrap_or(0),
        epf_bonus_proviso_triggered,
        nearest_cliff_note: if discrete_cliff_detected {
            Some("Discrete statutory table step encountered near target net".into())
        } else {
            None
        },
    };

    Ok(CompensationSimulateResponse {
        mode: req.mode,
        target_net_sen,
        solved_basic_salary_sen: solved.basic_salary_sen,
        gross_salary_sen: solved.gross_salary_sen,
        taxable_gross_sen: solved.taxable_gross_sen,
        epf_wage_sen: solved.epf_wage_sen,
        socso_wage_sen: solved.socso_wage_sen,
        eis_wage_sen: solved.eis_wage_sen,
        epf_category: solved.epf_category,
        epf_employee_sen: solved.epf_employee_sen,
        epf_employer_sen: solved.epf_employer_sen,
        socso_employee_sen: solved.socso_employee_sen,
        socso_employer_sen: solved.socso_employer_sen,
        eis_employee_sen: solved.eis_employee_sen,
        eis_employer_sen: solved.eis_employer_sen,
        lindung_24h_employee_sen: solved.lindung_24h_employee_sen,
        pcb_sen: solved.pcb_sen,
        zakat_sen: solved.zakat_sen,
        total_employee_deductions_sen: solved.total_employee_deductions_sen,
        net_salary_sen: solved.net_salary_sen,
        net_variance_sen,
        hrdf_levy_sen: solved.hrdf_levy_sen,
        employer_statutory_sen: solved.employer_statutory_sen,
        total_employer_cost_sen: solved.total_employer_cost_sen,
        effective_take_home_bps: delta_bps(solved.gross_salary_sen, solved.net_salary_sen)
            .unwrap_or(0),
        effective_tax_bps: delta_bps(solved.gross_salary_sen, solved.pcb_sen).unwrap_or(0),
        exact_net_achieved,
        discrete_cliff_detected,
        marginal,
    })
}
