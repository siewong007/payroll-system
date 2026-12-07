use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayslipData {
    pub employee_name: String,
    pub employee_number: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub department: Option<String>,
    pub designation: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account_number: Option<String>,
    pub period_year: i32,
    pub period_month: i32,
    pub tax_year: i32,
    pub period_start: String,
    pub period_end: String,
    pub pay_date: String,
    pub basic_salary: i64,
    pub gross_salary: i64,
    pub total_allowances: i64,
    pub total_overtime: i64,
    pub total_bonus: i64,
    pub total_commission: i64,
    pub total_claims: i64,
    pub epf_employee: i64,
    pub epf_employer: i64,
    pub socso_employee: i64,
    pub socso_employer: i64,
    pub eis_employee: i64,
    pub eis_employer: i64,
    pub lindung_24h_employee: i64,
    pub hrdf_levy: i64,
    pub pcb_amount: i64,
    pub cp38_amount: i64,
    pub zakat_amount: i64,
    pub ptptn_amount: i64,
    pub tabung_haji_amount: i64,
    pub total_loan_deductions: i64,
    pub total_other_deductions: i64,
    pub unpaid_leave_deduction: i64,
    pub total_deductions: i64,
    pub net_salary: i64,
    pub employer_cost: i64,
    pub ytd_gross: i64,
    pub ytd_epf_employee: i64,
    pub ytd_pcb: i64,
    pub ytd_cp38: i64,
    pub ytd_socso_employee: i64,
    pub ytd_eis_employee: i64,
    pub ytd_lindung_24h_employee: i64,
    pub ytd_zakat: i64,
    pub ytd_net: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyPdfInfo {
    pub name: String,
    pub registration_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub logo_url: Option<String>,
    pub payslip_mask_sensitive: bool,
    pub payslip_pdf_password_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayslipLineItem {
    pub category: String,
    pub item_type: String,
    pub description: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayslipRenderPayload {
    pub data: PayslipData,
    pub company: CompanyPdfInfo,
    pub lines: Vec<PayslipLineItem>,
    pub filename: String,
    pub pdf_user_password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkPayslipItem {
    pub data: PayslipData,
    pub lines: Vec<PayslipLineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkPayslipsRenderPayload {
    pub company: CompanyPdfInfo,
    pub items: Vec<BulkPayslipItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EaFormData {
    pub company_name: String,
    pub company_reg_no: String,
    pub company_tax_no: String,
    pub company_epf_no: String,
    pub company_address: String,
    pub employee_name: String,
    pub employee_number: String,
    pub ic_number: String,
    pub tax_id: String,
    pub epf_number: String,
    pub socso_number: String,
    pub employee_address: String,
    pub date_joined: String,
    pub date_resigned: Option<String>,
    pub designation: String,
    pub num_children: i32,
    pub ytd_basic: i64,
    pub ytd_allowances: i64,
    pub ytd_bonus: i64,
    pub ytd_commission: i64,
    pub ytd_overtime: i64,
    pub ytd_unpaid_leave: i64,
    pub ytd_non_taxable: i64,
    pub ytd_gross: i64,
    pub bik_annual: i64,
    pub vola_annual: i64,
    pub ea_box_b1a_salary: i64,
    pub ea_box_b1b_allowances: i64,
    pub ea_box_b1c_bonus: i64,
    pub ea_box_b1d_gratuity: i64,
    pub ea_box_b2_bik: i64,
    pub ea_box_b3_vola: i64,
    pub ea_box_f_exempt: i64,
    pub ytd_epf_employee: i64,
    pub ytd_socso_employee: i64,
    pub ytd_eis_employee: i64,
    pub ytd_lindung_24h_employee: i64,
    pub ytd_pcb: i64,
    pub ytd_cp38: i64,
    pub ytd_zakat: i64,
    pub tax_year: i32,
    pub months_worked: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormESummary {
    pub tax_year: i32,
    pub employer_name: String,
    pub employer_tax_number: Option<String>,
    pub employer_registration_number: Option<String>,
    pub total_employees: i32,
    pub total_gross_remuneration: i64,
    pub total_epf_employee: i64,
    pub total_pcb: i64,
    pub total_cp38: i64,
    pub total_zakat: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cp22Data {
    pub company_name: String,
    pub company_reg_no: String,
    pub company_tax_no: String,
    pub company_address: String,
    pub company_phone: String,
    pub company_email: String,
    pub employee_number: String,
    pub employee_name: String,
    pub ic_number: String,
    pub passport_number: String,
    pub date_of_birth: String,
    pub nationality: String,
    pub residency_status: String,
    pub marital_status: String,
    pub num_children: i32,
    pub tax_id: String,
    pub epf_number: String,
    pub socso_number: String,
    pub employee_address: String,
    pub phone: String,
    pub email: String,
    pub department: String,
    pub designation: String,
    pub employment_type: String,
    pub date_joined: String,
    pub basic_salary_sen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cp22aData {
    pub base: Cp22Data,
    pub tax_year: i32,
    pub date_resigned: String,
    pub resignation_reason: String,
    pub months_worked: i32,
    pub ytd_gross: i64,
    pub ytd_basic: i64,
    pub ytd_allowances: i64,
    pub ytd_bonus: i64,
    pub ytd_commission: i64,
    pub ytd_overtime: i64,
    pub ytd_unpaid_leave: i64,
    pub ytd_non_taxable: i64,
    pub ytd_epf_employee: i64,
    pub ytd_pcb: i64,
    pub ytd_cp38: i64,
    pub ytd_zakat: i64,
    #[serde(default)]
    pub bik_annual: i64,
    #[serde(default)]
    pub vola_annual: i64,
}
