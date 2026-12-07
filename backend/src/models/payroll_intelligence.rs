use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct PayrollRunVarianceQuery {
    pub baseline_run_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceRunSummary {
    pub id: Uuid,
    pub period_year: i32,
    pub period_month: i32,
    pub run_type: String,
    pub run_sequence: i32,
    pub status: String,
    pub pay_date: Date,
    pub employee_count: i32,
    pub total_gross_sen: i64,
    pub total_net_sen: i64,
    pub total_employer_cost_sen: i64,
    pub total_hrdf_sen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceTotalsDelta {
    pub gross_delta_sen: i64,
    pub net_delta_sen: i64,
    pub employer_cost_delta_sen: i64,
    pub hrdf_delta_sen: i64,
    pub headcount_delta: i32,
    pub gross_delta_bps: Option<i64>,
    pub net_delta_bps: Option<i64>,
    pub employer_cost_delta_bps: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadcountBridge {
    pub retained_count: usize,
    pub joiner_count: usize,
    pub leaver_count: usize,
    pub joiner_gross_impact_sen: i64,
    pub leaver_gross_impact_sen: i64,
    pub retained_gross_delta_sen: i64,
    pub joiner_net_impact_sen: i64,
    pub leaver_net_impact_sen: i64,
    pub retained_net_delta_sen: i64,
    pub reconciles_gross: bool,
    pub reconciles_net: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceDriver {
    pub key: String,
    pub label: String,
    pub category: String,
    pub baseline_sen: i64,
    pub current_sen: i64,
    pub delta_sen: i64,
    pub delta_bps: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceAnomaly {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub kind: String,
    pub severity: String,
    pub baseline_sen: i64,
    pub current_sen: i64,
    pub delta_sen: i64,
    pub delta_bps: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeVarianceRow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub status: String,
    pub baseline_gross_sen: i64,
    pub current_gross_sen: i64,
    pub gross_delta_sen: i64,
    pub baseline_net_sen: i64,
    pub current_net_sen: i64,
    pub net_delta_sen: i64,
    pub net_delta_bps: Option<i64>,
    pub baseline_pcb_sen: i64,
    pub current_pcb_sen: i64,
    pub pcb_delta_sen: i64,
    pub employer_cost_delta_sen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollRunVarianceResponse {
    pub current_run: VarianceRunSummary,
    pub baseline_run: Option<VarianceRunSummary>,
    pub totals_delta: VarianceTotalsDelta,
    pub headcount_bridge: HeadcountBridge,
    pub drivers: Vec<VarianceDriver>,
    pub anomalies: Vec<VarianceAnomaly>,
    pub employee_variances: Vec<EmployeeVarianceRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct VarianceItemRow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub department: Option<String>,
    pub basic_salary: i64,
    pub gross_salary: i64,
    pub total_allowances: i64,
    pub total_overtime: i64,
    pub total_bonus: i64,
    pub total_commission: i64,
    pub total_claims: i64,
    pub unpaid_leave_deduction: i64,
    pub epf_employee: i64,
    pub epf_employer: i64,
    pub socso_employee: i64,
    pub socso_employer: i64,
    pub eis_employee: i64,
    pub eis_employer: i64,
    pub lindung_24h_employee: i64,
    pub pcb_amount: i64,
    pub cp38_amount: i64,
    pub zakat_amount: i64,
    pub other_deductions: i64,
    pub total_deductions: i64,
    pub net_salary: i64,
    pub employer_cost: i64,
    pub hrdf_levy: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompensationSimulateRequest {
    pub mode: String,
    pub amount_sen: i64,
    #[serde(default)]
    pub employee_id: Option<Uuid>,
    #[serde(default)]
    pub monthly_taxable_allowances_sen: i64,
    #[serde(default)]
    pub monthly_non_taxable_allowances_sen: i64,
    #[serde(default)]
    pub bonus_sen: i64,
    #[serde(default)]
    pub commission_sen: i64,
    #[serde(default)]
    pub overtime_sen: i64,
    #[serde(default)]
    pub bik_monthly_sen: i64,
    #[serde(default)]
    pub vola_monthly_sen: i64,
    pub month: Option<i32>,
    pub tax_year: Option<i32>,
    pub age: Option<i32>,
    pub residency_status: Option<String>,
    pub epf_category: Option<String>,
    pub is_tax_resident: Option<bool>,
    pub marital_status: Option<String>,
    pub working_spouse: Option<bool>,
    pub num_children: Option<i32>,
    pub num_children_18_plus_edu: Option<i32>,
    pub num_disabled_children: Option<i32>,
    pub is_disabled: Option<bool>,
    pub spouse_disabled: Option<bool>,
    pub zakat_monthly_sen: Option<i64>,
    pub hrdf_applicable: Option<bool>,
    pub lindung_24h_opted_out: Option<bool>,
    pub socso_prior_contributor: Option<bool>,
    pub eis_prior_contributor: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarginalAnalysis {
    pub increment_gross_sen: i64,
    pub delta_net_sen: i64,
    pub delta_employer_cost_sen: i64,
    pub marginal_keep_bps: i64,
    pub marginal_employer_multiplier_bps: i64,
    pub epf_bonus_proviso_triggered: bool,
    pub nearest_cliff_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompensationSimulateResponse {
    pub mode: String,
    pub target_net_sen: Option<i64>,
    pub solved_basic_salary_sen: i64,
    pub gross_salary_sen: i64,
    pub taxable_gross_sen: i64,
    pub epf_wage_sen: i64,
    pub socso_wage_sen: i64,
    pub eis_wage_sen: i64,
    pub epf_category: String,
    pub epf_employee_sen: i64,
    pub epf_employer_sen: i64,
    pub socso_employee_sen: i64,
    pub socso_employer_sen: i64,
    pub eis_employee_sen: i64,
    pub eis_employer_sen: i64,
    pub lindung_24h_employee_sen: i64,
    pub pcb_sen: i64,
    pub zakat_sen: i64,
    pub total_employee_deductions_sen: i64,
    pub net_salary_sen: i64,
    pub net_variance_sen: i64,
    pub hrdf_levy_sen: i64,
    pub employer_statutory_sen: i64,
    pub total_employer_cost_sen: i64,
    pub effective_take_home_bps: i64,
    pub effective_tax_bps: i64,
    pub exact_net_achieved: bool,
    pub discrete_cliff_detected: bool,
    pub marginal: MarginalAnalysis,
}
