use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::preview::PayrollDiagnostic;

// ─── External-verified payroll import & parallel-run validation ───

#[derive(Debug, Clone, Deserialize)]
pub struct ExternalPayrollItemInput {
    pub employee_id: Uuid,
    pub basic_salary: i64,
    pub gross_salary: i64,
    pub taxable_gross: Option<i64>,
    #[serde(default)]
    pub total_allowances: i64,
    #[serde(default)]
    pub total_overtime: i64,
    #[serde(default)]
    pub total_bonus: i64,
    #[serde(default)]
    pub total_commission: i64,
    #[serde(default)]
    pub total_claims: i64,
    pub epf_employee: i64,
    pub epf_employer: i64,
    pub socso_employee: i64,
    pub socso_employer: i64,
    pub eis_employee: i64,
    pub eis_employer: i64,
    #[serde(default)]
    pub lindung_24h_employee: i64,
    pub pcb_amount: i64,
    #[serde(default)]
    pub cp38_amount: i64,
    #[serde(default)]
    pub zakat_amount: i64,
    #[serde(default)]
    pub ptptn_amount: i64,
    #[serde(default)]
    pub tabung_haji_amount: i64,
    #[serde(default)]
    pub total_other_deductions: i64,
    pub total_deductions: i64,
    pub net_salary: i64,
    pub employer_cost: Option<i64>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct ImportExternalPayrollRequest {
    pub payroll_group_id: Uuid,
    pub period_year: i32,
    pub period_month: i32,
    pub pay_date: Option<Date>,
    pub tax_year: Option<i32>,
    pub contribution_year: Option<i32>,
    pub contribution_month: Option<i32>,
    pub external_source_system: String,
    pub external_source_sha256: Option<String>,
    pub external_review_notes: Option<String>,
    pub notes: Option<String>,
    #[serde(default = "default_true")]
    pub consume_staged_inputs: bool,
    pub items: Vec<ExternalPayrollItemInput>,
}

#[derive(Debug, Serialize)]
pub struct ParallelValidateEmployeeDiff {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub stored_gross: i64,
    pub preview_gross: i64,
    pub stored_epf_employee: i64,
    pub preview_epf_employee: i64,
    pub stored_socso_employee: i64,
    pub preview_socso_employee: i64,
    pub stored_eis_employee: i64,
    pub preview_eis_employee: i64,
    pub stored_lindung_24h_employee: i64,
    pub preview_lindung_24h_employee: i64,
    pub stored_pcb: i64,
    pub preview_pcb: i64,
    pub stored_cp38: i64,
    pub preview_cp38: i64,
    pub stored_net: i64,
    pub preview_net: i64,
    pub max_abs_diff_sen: i64,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ParallelValidatePayrollResponse {
    pub payroll_run_id: Uuid,
    pub period_year: i32,
    pub period_month: i32,
    pub tax_year: i32,
    pub calculation_mode: String,
    pub can_compare: bool,
    pub blocking: Vec<PayrollDiagnostic>,
    pub warnings: Vec<PayrollDiagnostic>,
    pub matched_employees: i32,
    pub mismatched_employees: i32,
    pub total_net_diff_sen: i64,
    pub total_pcb_diff_sen: i64,
    pub diffs: Vec<ParallelValidateEmployeeDiff>,
}
