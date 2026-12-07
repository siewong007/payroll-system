use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

// Leave
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LeaveTenureTier {
    pub min_years: i32,
    pub max_years: Option<i32>,
    pub days: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LeaveType {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub default_days: rust_decimal::Decimal,
    pub is_paid: bool,
    pub is_active: bool,
    pub max_carry_forward: rust_decimal::Decimal,
    pub carry_forward_expiry_months: i32,
    pub is_system: bool,
    pub count_mode: String,
    pub prorate_mid_year: bool,
    pub requires_attachment: bool,
    pub tenure_tiers: Option<serde_json::Value>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LeaveBalance {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub leave_type_id: Uuid,
    pub year: i32,
    pub entitled_days: rust_decimal::Decimal,
    pub taken_days: rust_decimal::Decimal,
    pub pending_days: rust_decimal::Decimal,
    pub carried_forward: rust_decimal::Decimal,
    pub carry_forward_expires_at: Option<Date>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LeaveBalanceWithType {
    pub id: Uuid,
    pub leave_type_id: Uuid,
    pub leave_type_name: String,
    pub is_paid: bool,
    pub year: i32,
    pub entitled_days: rust_decimal::Decimal,
    pub taken_days: rust_decimal::Decimal,
    pub pending_days: rust_decimal::Decimal,
    pub carried_forward: rust_decimal::Decimal,
    pub available_carried_forward: rust_decimal::Decimal,
    pub carry_forward_expires_at: Option<Date>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LeaveRequest {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub leave_type_id: Uuid,
    pub start_date: Date,
    pub end_date: Date,
    pub days: rust_decimal::Decimal,
    pub half_day_session: Option<String>,
    pub year_allocations: Option<serde_json::Value>,
    pub reason: Option<String>,
    pub status: String,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<OffsetDateTime>,
    pub review_notes: Option<String>,
    pub attachment_url: Option<String>,
    pub attachment_name: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(skip_serializing)]
    pub editor_ids: Vec<Uuid>,
    pub current_approval_level: i32,
    pub required_approval_levels: i32,
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<OffsetDateTime>,
    pub level1_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_role_snapshot: Option<String>,
    // joined
    pub leave_type_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLeaveRequest {
    pub leave_type_id: Uuid,
    pub start_date: Date,
    pub end_date: Date,
    pub days: rust_decimal::Decimal,
    #[serde(default)]
    pub half_day_session: Option<String>,
    pub reason: Option<String>,
    pub attachment_url: Option<String>,
    pub attachment_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLeaveRequest {
    pub employee_id: Option<Uuid>,
    pub leave_type_id: Option<Uuid>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
    pub days: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub half_day_session: Option<String>,
    pub reason: Option<String>,
    pub attachment_url: Option<String>,
    pub attachment_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LeaveBalanceQuery {
    pub year: Option<i32>,
}

// Claims
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Claim {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub amount: i64,
    pub category: Option<String>,
    pub receipt_url: Option<String>,
    pub receipt_file_name: Option<String>,
    pub expense_date: Date,
    pub status: String,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub submitted_at: Option<OffsetDateTime>,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    /// The run that reimbursed this claim, set when it is marked `processed`.
    /// `claims` is the single authority for claim payment: this is the link
    /// `payroll_service::delete_run` reverts by, and the half of "not yet paid"
    /// that a status alone cannot express.
    ///
    /// Declared last because these queries use `SELECT *` / `RETURNING *` and
    /// the column was added by `ALTER TABLE`, so it arrives after `updated_at`.
    pub payroll_run_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(skip_serializing)]
    pub editor_ids: Vec<Uuid>,
    pub current_approval_level: i32,
    pub required_approval_levels: i32,
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<OffsetDateTime>,
    pub level1_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_role_snapshot: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateClaimRequest {
    pub title: String,
    pub description: Option<String>,
    pub amount: i64,
    pub category: Option<String>,
    pub receipt_url: Option<String>,
    pub receipt_file_name: Option<String>,
    pub expense_date: Date,
}

#[derive(Debug, Deserialize)]
pub struct UpdateClaimRequest {
    pub employee_id: Option<Uuid>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub amount: Option<i64>,
    pub category: Option<String>,
    pub receipt_url: Option<String>,
    pub receipt_file_name: Option<String>,
    pub expense_date: Option<Date>,
}

#[derive(Debug, Deserialize)]
pub struct ClaimQuery {
    pub status: Option<String>,
}

// Overtime Applications
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct OvertimeApplication {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub ot_date: Date,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: time::Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: time::Time,
    pub hours: rust_decimal::Decimal,
    pub ot_type: String,
    pub reason: Option<String>,
    pub status: String,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(skip_serializing)]
    pub editor_ids: Vec<Uuid>,
    pub payroll_run_id: Option<Uuid>,
    pub current_approval_level: i32,
    pub required_approval_levels: i32,
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<OffsetDateTime>,
    pub level1_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_role_snapshot: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateOvertimeRequest {
    pub ot_date: Date,
    pub start_time: String,
    pub end_time: String,
    pub hours: rust_decimal::Decimal,
    pub ot_type: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateOvertimeRequest {
    pub employee_id: Option<Uuid>,
    pub ot_date: Option<Date>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub hours: Option<rust_decimal::Decimal>,
    pub ot_type: Option<String>,
    pub reason: Option<String>,
}

// Payslip view for employee
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct MyPayslip {
    pub id: Uuid,
    pub payroll_run_id: Uuid,
    pub period_year: i32,
    pub period_month: i32,
    pub tax_year: i32,
    pub period_start: Date,
    pub period_end: Date,
    pub pay_date: Date,
    pub bank_name: Option<String>,
    pub bank_account_number: Option<String>,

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

#[derive(Debug, Deserialize)]
pub struct TeamCalendarQuery {
    pub year: Option<i32>,
    pub month: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct TeamLeaveEntry {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee_name: String,
    pub department: Option<String>,
    pub leave_type_name: String,
    pub start_date: Date,
    pub end_date: Date,
    pub days: rust_decimal::Decimal,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct LeaveTypesQuery {
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct CreateLeaveTypeRequest {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Leave type name must be 1 to 100 characters"
    ))]
    pub name: String,
    #[validate(length(max = 500, message = "Description must be at most 500 characters"))]
    pub description: Option<String>,
    pub default_days: rust_decimal::Decimal,
    pub is_paid: bool,
    pub max_carry_forward: Option<rust_decimal::Decimal>,
    #[validate(range(
        min = 0,
        max = 24,
        message = "Carry forward expiry must be between 0 and 24 months"
    ))]
    pub carry_forward_expiry_months: Option<i32>,
    #[serde(default)]
    pub count_mode: Option<String>,
    #[serde(default)]
    pub prorate_mid_year: Option<bool>,
    #[serde(default)]
    pub requires_attachment: Option<bool>,
    #[serde(default)]
    pub tenure_tiers: Option<Vec<LeaveTenureTier>>,
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct UpdateLeaveTypeRequest {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Leave type name must be 1 to 100 characters"
    ))]
    pub name: Option<String>,
    #[validate(length(max = 500, message = "Description must be at most 500 characters"))]
    pub description: Option<String>,
    pub clear_description: Option<bool>,
    pub default_days: Option<rust_decimal::Decimal>,
    pub is_paid: Option<bool>,
    pub is_active: Option<bool>,
    pub max_carry_forward: Option<rust_decimal::Decimal>,
    #[validate(range(
        min = 0,
        max = 24,
        message = "Carry forward expiry must be between 0 and 24 months"
    ))]
    pub carry_forward_expiry_months: Option<i32>,
    #[serde(default)]
    pub count_mode: Option<String>,
    #[serde(default)]
    pub prorate_mid_year: Option<bool>,
    #[serde(default)]
    pub requires_attachment: Option<bool>,
    #[serde(default)]
    pub tenure_tiers: Option<Vec<LeaveTenureTier>>,
    #[serde(default)]
    pub clear_tenure_tiers: Option<bool>,
}

/// Minimal PDPA-safe colleague directory item for Employee Self-Service
/// (e.g. selecting a peer for a shift swap without exposing PII/salary fields).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PortalColleague {
    pub id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
}
