use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Company {
    pub id: Uuid,
    pub name: String,
    pub registration_number: Option<String>,
    pub tax_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_code: Option<String>,
    pub eis_code: Option<String>,
    pub hrdf_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub logo_url: Option<String>,
    pub hrdf_enabled: Option<bool>,
    pub unpaid_leave_divisor: Option<i32>,
    pub bank_originator_code: Option<String>,
    pub payslip_mask_sensitive: bool,
    pub payslip_pdf_password_mode: String,
    pub festive_theme: String,
    pub festive_motion_enabled: bool,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCompanyRequest {
    pub name: String,
    pub registration_number: Option<String>,
    pub tax_number: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateCompanyRequest {
    pub name: Option<String>,
    pub registration_number: Option<String>,
    pub tax_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_code: Option<String>,
    pub eis_code: Option<String>,
    pub hrdf_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub logo_url: Option<String>,
    pub hrdf_enabled: Option<bool>,
    pub unpaid_leave_divisor: Option<i32>,
    pub clear_unpaid_leave_divisor: Option<bool>,
    pub bank_originator_code: Option<String>,
    pub payslip_mask_sensitive: Option<bool>,
    pub payslip_pdf_password_mode: Option<String>,
    pub festive_theme: Option<String>,
    pub festive_motion_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeConfigResponse {
    pub festive_theme: String,
    pub festive_motion_enabled: bool,
    pub effective_festive_theme: String,
    pub effective_festive_motion_enabled: bool,
    pub inherits_platform: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateThemeConfigRequest {
    pub festive_theme: Option<String>,
    pub festive_motion_enabled: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct CompanyStats {
    pub total_employees: i64,
    pub total_departments: i64,
    pub total_payroll_groups: i64,
    pub total_documents: i64,
}
