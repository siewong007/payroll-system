use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Employee {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_number: String,

    // Personal
    pub full_name: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub date_of_birth: Option<Date>,
    pub gender: Option<String>,
    pub nationality: Option<String>,
    pub race: Option<String>,
    pub residency_status: String,
    pub marital_status: Option<String>,

    // Contact
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,

    // Employment
    pub department: Option<String>,
    pub designation: Option<String>,
    pub cost_centre: Option<String>,
    pub branch: Option<String>,
    pub employment_type: String,
    pub date_joined: Date,
    pub probation_start: Option<Date>,
    pub probation_end: Option<Date>,
    pub confirmation_date: Option<Date>,
    pub date_resigned: Option<Date>,
    pub resignation_reason: Option<String>,

    // Salary (in sen)
    pub basic_salary: i64,
    pub hourly_rate: Option<i64>,
    pub daily_rate: Option<i64>,

    // Banking
    pub bank_name: Option<String>,
    pub bank_account_number: Option<String>,
    pub bank_account_type: Option<String>,

    // Statutory
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub eis_number: Option<String>,

    // Tax factors
    pub working_spouse: Option<bool>,
    pub num_children: Option<i32>,
    pub epf_category: Option<String>,
    pub lindung_24h_opted_out: bool,
    pub socso_prior_contributor: bool,
    pub eis_prior_contributor: bool,
    pub is_tax_resident: bool,
    pub is_disabled: bool,
    pub spouse_disabled: bool,
    pub num_disabled_children: i32,
    pub num_children_18_plus_edu: i32,
    pub bik_monthly_sen: i64,
    pub vola_monthly_sen: i64,

    // Islamic / special
    pub is_muslim: Option<bool>,
    pub zakat_eligible: Option<bool>,
    pub zakat_monthly_amount: Option<i64>,
    pub ptptn_monthly_amount: Option<i64>,
    pub tabung_haji_amount: Option<i64>,

    pub hrdf_contribution: Option<bool>,
    pub payroll_group_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub salary_group: Option<String>,

    pub is_active: Option<bool>,
    /// Set when an admin has archived this person. Managers and every role
    /// below admin are not shown the row. Distinct from `deleted_at`.
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub archived_at: Option<OffsetDateTime>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub deleted_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEmployeeRequest {
    pub employee_number: String,
    pub full_name: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub date_of_birth: Option<Date>,
    pub gender: Option<String>,
    pub nationality: Option<String>,
    pub race: Option<String>,
    pub residency_status: Option<String>,
    pub marital_status: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub department: Option<String>,
    pub designation: Option<String>,
    pub cost_centre: Option<String>,
    pub branch: Option<String>,
    pub employment_type: Option<String>,
    pub date_joined: Date,
    pub probation_start: Option<Date>,
    pub probation_end: Option<Date>,
    pub basic_salary: i64,
    pub hourly_rate: Option<i64>,
    pub daily_rate: Option<i64>,
    pub bank_name: Option<String>,
    pub bank_account_number: Option<String>,
    pub bank_account_type: Option<String>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub eis_number: Option<String>,
    pub working_spouse: Option<bool>,
    pub num_children: Option<i32>,
    pub epf_category: Option<String>,
    #[serde(default)]
    pub lindung_24h_opted_out: Option<bool>,
    #[serde(default)]
    pub socso_prior_contributor: Option<bool>,
    #[serde(default)]
    pub eis_prior_contributor: Option<bool>,
    #[serde(default)]
    pub is_tax_resident: Option<bool>,
    #[serde(default)]
    pub is_disabled: Option<bool>,
    #[serde(default)]
    pub spouse_disabled: Option<bool>,
    #[serde(default)]
    pub num_disabled_children: Option<i32>,
    #[serde(default)]
    pub num_children_18_plus_edu: Option<i32>,
    #[serde(default)]
    pub bik_monthly_sen: Option<i64>,
    #[serde(default)]
    pub vola_monthly_sen: Option<i64>,
    pub is_muslim: Option<bool>,
    pub zakat_eligible: Option<bool>,
    pub zakat_monthly_amount: Option<i64>,
    pub ptptn_monthly_amount: Option<i64>,
    pub tabung_haji_amount: Option<i64>,
    pub payroll_group_id: Option<Uuid>,
    #[serde(default)]
    pub manager_id: Option<Uuid>,
    pub salary_group: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub search: Option<String>,
    pub department: Option<String>,
    pub is_active: Option<bool>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct InitBalancesQuery {
    pub year: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct CarryForwardRequest {
    pub from_year: i32,
    pub to_year: i32,
}

#[derive(Debug, Serialize)]
pub struct EmployeeAccountInfo {
    pub created: bool,
    pub email: String,
    pub role: String,
    pub default_password: Option<String>,
    pub message: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateEmployeeRequest {
    pub full_name: Option<String>,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub date_of_birth: Option<Date>,
    pub gender: Option<String>,
    pub nationality: Option<String>,
    pub race: Option<String>,
    pub residency_status: Option<String>,
    pub marital_status: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub department: Option<String>,
    pub designation: Option<String>,
    pub cost_centre: Option<String>,
    pub branch: Option<String>,
    pub employment_type: Option<String>,
    pub probation_start: Option<Date>,
    pub probation_end: Option<Date>,
    pub confirmation_date: Option<Date>,
    pub date_resigned: Option<Date>,
    pub resignation_reason: Option<String>,
    pub basic_salary: Option<i64>,
    /// Classification written to `salary_history` when `basic_salary` changes;
    /// validated against the `salary_history_change_type_check` vocabulary.
    /// Ignored (with the salary unchanged) when `basic_salary` is absent.
    pub salary_change_type: Option<String>,
    /// Effective date for the `salary_history` row (defaults to company-local today).
    pub salary_effective_date: Option<Date>,
    /// Short reason recorded on the `salary_history` row (max 255 chars).
    pub salary_change_reason: Option<String>,
    /// Free-text context for the history row (`notes` column), max 500 chars.
    pub salary_change_notes: Option<String>,
    pub hourly_rate: Option<i64>,
    pub daily_rate: Option<i64>,
    pub bank_name: Option<String>,
    pub bank_account_number: Option<String>,
    pub bank_account_type: Option<String>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub eis_number: Option<String>,
    pub working_spouse: Option<bool>,
    pub num_children: Option<i32>,
    pub epf_category: Option<String>,
    #[serde(default)]
    pub lindung_24h_opted_out: Option<bool>,
    #[serde(default)]
    pub socso_prior_contributor: Option<bool>,
    #[serde(default)]
    pub eis_prior_contributor: Option<bool>,
    #[serde(default)]
    pub is_tax_resident: Option<bool>,
    #[serde(default)]
    pub is_disabled: Option<bool>,
    #[serde(default)]
    pub spouse_disabled: Option<bool>,
    #[serde(default)]
    pub num_disabled_children: Option<i32>,
    #[serde(default)]
    pub num_children_18_plus_edu: Option<i32>,
    #[serde(default)]
    pub bik_monthly_sen: Option<i64>,
    #[serde(default)]
    pub vola_monthly_sen: Option<i64>,
    pub is_muslim: Option<bool>,
    pub zakat_eligible: Option<bool>,
    pub zakat_monthly_amount: Option<i64>,
    pub ptptn_monthly_amount: Option<i64>,
    pub tabung_haji_amount: Option<i64>,
    pub hrdf_contribution: Option<bool>,
    pub payroll_group_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub salary_group: Option<String>,
    pub is_active: Option<bool>,
    /// Explicitly clear the resignation (un-terminate). `date_resigned: None`
    /// alone means "keep existing", so without this flag a recorded resignation
    /// could never be undone through the API. Clears `resignation_reason` with
    /// it — the reason is meaningless without a date. Same tri-state rationale
    /// as `clear_check_out` on an attendance correction.
    pub clear_date_resigned: Option<bool>,
    /// Explicitly clear `epf_category` so EPF reverts to age/residency/date derivation.
    pub clear_epf_category: Option<bool>,
    pub clear_payroll_group_id: Option<bool>,
    pub clear_department: Option<bool>,
    pub clear_designation: Option<bool>,
    pub clear_cost_centre: Option<bool>,
    pub clear_branch: Option<bool>,
    pub clear_phone: Option<bool>,
    pub clear_email: Option<bool>,
    pub clear_bank_name: Option<bool>,
    pub clear_bank_account_number: Option<bool>,
    pub clear_probation_end: Option<bool>,
    pub clear_confirmation_date: Option<bool>,
    pub clear_manager_id: Option<bool>,
    pub clear_salary_group: Option<bool>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SalaryHistory {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub old_salary: i64,
    pub new_salary: i64,
    pub effective_date: Date,
    pub reason: Option<String>,
    /// Why the salary changed, from the `salary_history_change_type_check`
    /// vocabulary (`new_hire`, `increment`, `promotion`, …). Rows written before
    /// the column existed carry the `adjustment` default.
    pub change_type: String,
    pub notes: Option<String>,
    /// Set when the change went through an approval step; NULL today, the
    /// anchor for a future salary-approval workflow.
    pub approved_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub approved_at: Option<OffsetDateTime>,
    pub approval_status: String,
    pub rejected_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub rejected_at: Option<OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Tp3Record {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub previous_employer_name: Option<String>,
    pub previous_income_ytd: i64,
    pub previous_epf_ytd: i64,
    pub previous_pcb_ytd: i64,
    pub previous_socso_ytd: i64,
    pub previous_zakat_ytd: i64,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTp3Request {
    pub tax_year: i32,
    pub previous_employer_name: Option<String>,
    pub previous_income_ytd: i64,
    pub previous_epf_ytd: i64,
    pub previous_pcb_ytd: i64,
    pub previous_socso_ytd: i64,
    pub previous_zakat_ytd: Option<i64>,
}

#[derive(Debug)]
pub struct Tp3Ytd {
    pub employee_id: Uuid,
    pub previous_income_ytd: i64,
    pub previous_epf_ytd: i64,
    pub previous_pcb_ytd: i64,
    /// Prior-employer SOCSO. Stored since the TP3 form was added but never read,
    /// so a mid-year hire lost their prior SOCSO relief (capped at RM350) and PCB
    /// came out slightly overstated.
    pub previous_socso_ytd: i64,
    pub previous_zakat_ytd: i64,
}

#[derive(Debug, Deserialize)]
pub struct FinalSettlementQuery {
    pub resignation_date: Option<Date>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FinalSettlementChecklist {
    pub has_resignation_date: bool,
    pub cp22a_ready: bool,
    pub has_open_attendance_session: bool,
    pub active_device_count: i64,
    pub is_archived: bool,
    pub encashment_already_staged: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FinalSettlementPreview {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub date_joined: Date,
    pub resignation_date: Date,
    pub is_what_if: bool,
    pub basic_salary_sen: i64,
    pub worked_days_in_final_month: i64,
    pub days_in_final_month: i64,
    pub prorated_salary_sen: i64,
    pub earned_annual_leave_days: rust_decimal::Decimal,
    pub unused_annual_leave_days: rust_decimal::Decimal,
    pub daily_orp_sen: i64,
    pub leave_encashment_sen: i64,
    pub pending_earnings_sen: i64,
    pub pending_deductions_sen: i64,
    pub estimated_gross_settlement_sen: i64,
    pub checklist: FinalSettlementChecklist,
}

#[derive(Debug, Clone, Serialize)]
pub struct StageFinalSettlementResponse {
    pub entry_id: Uuid,
    pub amount_sen: i64,
    pub unused_annual_leave_days: rust_decimal::Decimal,
    pub period_year: i32,
    pub period_month: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeAllowance {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub pay_component_id: Option<Uuid>,
    pub pay_component_code: Option<String>,
    pub pay_component_name: Option<String>,
    pub category: String,
    pub name: String,
    pub description: Option<String>,
    pub amount: i64,
    pub is_taxable: bool,
    pub is_recurring: bool,
    pub effective_from: Date,
    pub effective_to: Option<Date>,
    pub is_active: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateEmployeeAllowanceRequest {
    pub pay_component_id: Option<Uuid>,
    pub category: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub amount: i64,
    pub is_taxable: Option<bool>,
    pub is_recurring: Option<bool>,
    pub effective_from: Date,
    pub effective_to: Option<Date>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEmployeeAllowanceRequest {
    pub pay_component_id: Option<Uuid>,
    pub clear_pay_component_id: Option<bool>,
    pub category: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub clear_description: Option<bool>,
    pub amount: Option<i64>,
    pub is_taxable: Option<bool>,
    pub is_recurring: Option<bool>,
    pub effective_from: Option<Date>,
    pub effective_to: Option<Date>,
    pub clear_effective_to: Option<bool>,
    pub is_active: Option<bool>,
}
