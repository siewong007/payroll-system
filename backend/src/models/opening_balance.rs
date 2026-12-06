use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OpeningBalanceBatch {
    pub id: Uuid,
    pub company_id: Uuid,
    pub tax_year: i32,
    pub as_of_month: i32,
    pub source_system: String,
    pub source_filename: Option<String>,
    pub source_sha256: String,
    pub status: String,
    pub employee_count: i32,
    pub control_total_gross: i64,
    pub control_total_taxable_gross: i64,
    pub control_total_pcb: i64,
    pub control_total_epf_employee: i64,
    pub control_total_epf_employer: i64,
    pub control_total_socso_employee: i64,
    pub control_total_socso_employer: i64,
    pub control_total_eis_employee: i64,
    pub control_total_eis_employer: i64,
    pub control_total_lindung_24h_employee: i64,
    pub control_total_cp38: i64,
    pub control_total_zakat: i64,
    pub notes: Option<String>,
    pub imported_by: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub imported_at: OffsetDateTime,
    pub reconciled_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reconciled_at: Option<OffsetDateTime>,
    pub reconciliation_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EmployeeOpeningBalanceView {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub tax_year: i32,
    pub as_of_month: i32,
    pub months_worked: i32,
    pub basic_ytd: i64,
    pub allowances_ytd: i64,
    pub bonus_ytd: i64,
    pub commission_ytd: i64,
    pub overtime_ytd: i64,
    pub unpaid_leave_ytd: i64,
    pub non_taxable_ytd: i64,
    pub gross_ytd: i64,
    pub taxable_gross_ytd: i64,
    pub epf_employee_ytd: i64,
    pub epf_employer_ytd: i64,
    pub socso_employee_ytd: i64,
    pub socso_employer_ytd: i64,
    pub eis_employee_ytd: i64,
    pub eis_employer_ytd: i64,
    pub lindung_24h_employee_ytd: i64,
    pub pcb_ytd: i64,
    pub cp38_ytd: i64,
    pub zakat_ytd: i64,
    pub net_ytd: i64,
    pub tp1_relief_ytd: i64,
    pub source_reference: Option<String>,
    pub raw_source_json: serde_json::Value,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub struct OpeningBalanceBatchDetail {
    pub batch: OpeningBalanceBatch,
    pub rows: Vec<EmployeeOpeningBalanceView>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct OpeningControlTotals {
    pub gross: i64,
    pub taxable_gross: i64,
    pub pcb: i64,
    pub epf_employee: i64,
    #[serde(default)]
    pub epf_employer: i64,
    pub socso_employee: i64,
    #[serde(default)]
    pub socso_employer: i64,
    pub eis_employee: i64,
    #[serde(default)]
    pub eis_employer: i64,
    #[serde(default)]
    pub lindung_24h_employee: i64,
    #[serde(default)]
    pub cp38: i64,
    #[serde(default)]
    pub zakat: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OpeningTp3Input {
    pub previous_employer_name: Option<String>,
    pub previous_income_ytd: i64,
    pub previous_epf_ytd: i64,
    pub previous_pcb_ytd: i64,
    pub previous_socso_ytd: i64,
    pub previous_zakat_ytd: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OpeningCp38Input {
    pub directive_reference: String,
    pub monthly_amount: i64,
    pub start_month: i32,
    pub end_month: i32,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OpeningLeaveBalanceInput {
    pub leave_type_code: String,
    pub entitled_days: Decimal,
    pub taken_days: Decimal,
    #[serde(default)]
    pub carried_forward: Decimal,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ImportOpeningBalanceRowInput {
    pub employee_id: Option<Uuid>,
    pub employee_number: Option<String>,
    pub months_worked: i32,
    #[serde(default)]
    pub basic_ytd: i64,
    #[serde(default)]
    pub allowances_ytd: i64,
    #[serde(default)]
    pub bonus_ytd: i64,
    #[serde(default)]
    pub commission_ytd: i64,
    #[serde(default)]
    pub overtime_ytd: i64,
    #[serde(default)]
    pub unpaid_leave_ytd: i64,
    #[serde(default)]
    pub non_taxable_ytd: i64,
    pub gross_ytd: i64,
    pub taxable_gross_ytd: i64,
    pub epf_employee_ytd: i64,
    #[serde(default)]
    pub epf_employer_ytd: i64,
    pub socso_employee_ytd: i64,
    #[serde(default)]
    pub socso_employer_ytd: i64,
    pub eis_employee_ytd: i64,
    #[serde(default)]
    pub eis_employer_ytd: i64,
    #[serde(default)]
    pub lindung_24h_employee_ytd: i64,
    pub pcb_ytd: i64,
    #[serde(default)]
    pub cp38_ytd: i64,
    #[serde(default)]
    pub zakat_ytd: i64,
    pub net_ytd: i64,
    #[serde(default)]
    pub tp1_relief_ytd: i64,
    pub source_reference: Option<String>,
    pub raw_source_json: Option<serde_json::Value>,
    pub tp3: Option<OpeningTp3Input>,
    pub cp38_directives: Option<Vec<OpeningCp38Input>>,
    pub leave_balances: Option<Vec<OpeningLeaveBalanceInput>>,
}

#[derive(Debug, Deserialize)]
pub struct ImportOpeningBalanceBatchRequest {
    pub tax_year: i32,
    pub as_of_month: i32,
    pub source_system: String,
    pub source_filename: Option<String>,
    pub source_sha256: Option<String>,
    pub control_totals: OpeningControlTotals,
    pub notes: Option<String>,
    pub rows: Vec<ImportOpeningBalanceRowInput>,
}

#[derive(Debug, Deserialize)]
pub struct ReconcileOpeningBalanceRequest {
    pub reconciliation_notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TaxYearQuery {
    pub tax_year: Option<i32>,
}

/// Reconciled opening YTD snapshot per employee consumed by the payroll engine.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OpeningYtdSummary {
    pub employee_id: Uuid,
    pub gross_ytd: i64,
    pub taxable_gross_ytd: i64,
    pub pcb_ytd: i64,
    pub epf_employee_ytd: i64,
    pub socso_employee_ytd: i64,
    pub eis_employee_ytd: i64,
    pub lindung_24h_employee_ytd: i64,
    pub cp38_ytd: i64,
    pub zakat_ytd: i64,
    pub net_ytd: i64,
    pub tp1_relief_ytd: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Tp1CatalogItem {
    pub code: &'static str,
    pub label: &'static str,
    pub annual_cap_sen: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Tp1ClaimRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub claim_month: i32,
    pub relief_code: String,
    pub amount_sen: i64,
    pub description: Option<String>,
    pub source_reference: Option<String>,
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateTp1ClaimRequest {
    pub tax_year: i32,
    pub claim_month: i32,
    pub relief_code: String,
    pub amount_sen: i64,
    pub description: Option<String>,
    pub source_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Cp38DirectiveRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub directive_reference: String,
    pub monthly_amount: i64,
    pub start_month: i32,
    pub end_month: i32,
    pub is_active: bool,
    pub notes: Option<String>,
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateCp38DirectiveRequest {
    pub tax_year: i32,
    pub directive_reference: String,
    pub monthly_amount: i64,
    pub start_month: i32,
    pub end_month: i32,
    pub notes: Option<String>,
}
