use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

#[derive(Debug, Default, Deserialize)]
pub struct StatusQuery {
    pub status: Option<String>,
    /// Page number (1-based, default 1)
    pub page: Option<i64>,
    /// Items per page (default 25, max 200)
    pub per_page: Option<i64>,
    /// Optional case-insensitive text search across employee/item fields
    pub search: Option<String>,
    /// Optional exact (case-insensitive) department filter
    pub department: Option<String>,
    /// Optional start date filter (inclusive)
    pub date_from: Option<Date>,
    /// Optional end date filter (inclusive)
    pub date_to: Option<Date>,
    /// Optional type filter (leave_type_id/name, claim category, or ot_type)
    pub item_type: Option<String>,
    /// Optional visibility scope (`team` = direct reports + delegated reports; `all` = company-wide)
    pub scope: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct ApprovalFilter {
    pub status: Option<String>,
    pub search: Option<String>,
    pub department: Option<String>,
    pub date_from: Option<Date>,
    pub date_to: Option<Date>,
    pub item_type: Option<String>,
    pub manager_employee_ids: Option<Vec<Uuid>>,
}

impl ApprovalFilter {
    pub fn search_like_pattern(&self) -> Option<String> {
        self.search.as_deref().map(|raw| {
            let escaped = raw
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            format!("%{escaped}%")
        })
    }
}

fn clean_filter_opt(raw: &Option<String>) -> Option<String> {
    raw.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

impl StatusQuery {
    /// Resolved `(page, per_page, offset)` for the approval inboxes.
    pub fn pagination(&self) -> (i64, i64, i64) {
        let per_page = self.per_page.unwrap_or(25).clamp(1, 200);
        let page = self.page.unwrap_or(1).clamp(1, 100_000);
        (page, per_page, (page - 1).saturating_mul(per_page))
    }

    pub fn filter(&self) -> ApprovalFilter {
        ApprovalFilter {
            status: clean_filter_opt(&self.status),
            search: clean_filter_opt(&self.search),
            department: clean_filter_opt(&self.department),
            date_from: self.date_from,
            date_to: self.date_to,
            item_type: clean_filter_opt(&self.item_type),
            manager_employee_ids: None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AdminLeaveRequest {
    pub employee_id: Uuid,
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
pub struct AdminClaimRequest {
    pub employee_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub amount: i64,
    pub category: Option<String>,
    pub receipt_url: Option<String>,
    pub receipt_file_name: Option<String>,
    pub expense_date: Date,
}

#[derive(Debug, Deserialize)]
pub struct AdminOvertimeRequest {
    pub employee_id: Uuid,
    pub ot_date: Date,
    pub start_time: String,
    pub end_time: String,
    pub hours: rust_decimal::Decimal,
    pub ot_type: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReviewRequest {
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BulkApprovalRequest {
    pub ids: Vec<Uuid>,
    pub action: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BulkApprovalError {
    pub id: Uuid,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BulkApprovalResponse {
    pub succeeded: Vec<Uuid>,
    pub failed: Vec<BulkApprovalError>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LeaveRequestWithEmployee {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub leave_type_id: Uuid,
    pub start_date: time::Date,
    pub end_date: time::Date,
    pub days: rust_decimal::Decimal,
    pub half_day_session: Option<String>,
    pub year_allocations: Option<serde_json::Value>,
    pub reason: Option<String>,
    pub status: String,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<time::OffsetDateTime>,
    pub review_notes: Option<String>,
    pub attachment_url: Option<String>,
    pub attachment_name: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(skip_serializing)]
    pub editor_ids: Vec<Uuid>,
    pub current_approval_level: i32,
    pub required_approval_levels: i32,
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<time::OffsetDateTime>,
    pub level1_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_role_snapshot: Option<String>,
    pub leave_type_name: Option<String>,
    pub employee_name: Option<String>,
    pub employee_number: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EmployeeEmailInfo {
    pub full_name: String,
    pub email: Option<String>,
    pub company_name: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct OvertimeWithEmployee {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub ot_date: time::Date,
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
    pub reviewed_at: Option<time::OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(skip_serializing)]
    pub editor_ids: Vec<Uuid>,
    pub payroll_run_id: Option<Uuid>,
    pub current_approval_level: i32,
    pub required_approval_levels: i32,
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<time::OffsetDateTime>,
    pub level1_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_role_snapshot: Option<String>,
    pub employee_name: Option<String>,
    pub employee_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ClaimWithEmployee {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub amount: i64,
    pub category: Option<String>,
    pub receipt_url: Option<String>,
    pub receipt_file_name: Option<String>,
    pub expense_date: time::Date,
    pub status: String,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub submitted_at: Option<time::OffsetDateTime>,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<time::OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
    /// Between `updated_at` and the joined employee columns: the reads select
    /// `c.*`, and the column was added by `ALTER TABLE`.
    pub payroll_run_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(skip_serializing)]
    pub editor_ids: Vec<Uuid>,
    pub current_approval_level: i32,
    pub required_approval_levels: i32,
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<time::OffsetDateTime>,
    pub level1_review_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_role_snapshot: Option<String>,
    pub employee_name: Option<String>,
    pub employee_number: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingApprovalCountResponse {
    pub pending_leave: i64,
    pub pending_claims: i64,
    pub pending_overtime: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalRule {
    pub id: Uuid,
    pub company_id: Uuid,
    pub entity_type: String,
    pub min_amount_sen: i64,
    pub min_days: rust_decimal::Decimal,
    pub required_levels: i32,
    pub escalate_role: Option<String>,
    pub is_active: bool,
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateApprovalRuleRequest {
    pub entity_type: String,
    #[serde(default)]
    pub min_amount_sen: i64,
    #[serde(default)]
    pub min_days: rust_decimal::Decimal,
    pub required_levels: i32,
    pub escalate_role: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateApprovalRuleRequest {
    pub min_amount_sen: Option<i64>,
    pub min_days: Option<rust_decimal::Decimal>,
    pub required_levels: Option<i32>,
    pub escalate_role: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalDelegation {
    pub id: Uuid,
    pub company_id: Uuid,
    pub delegator_user_id: Uuid,
    pub delegate_user_id: Uuid,
    pub scope: String,
    pub starts_at: Date,
    pub ends_at: Date,
    pub reason: Option<String>,
    pub is_active: bool,
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
    pub delegator_name: Option<String>,
    pub delegate_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateApprovalDelegationRequest {
    pub delegator_user_id: Option<Uuid>,
    pub delegate_user_id: Uuid,
    pub scope: Option<String>,
    pub starts_at: Date,
    pub ends_at: Date,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PendingSalaryChange {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee_name: String,
    pub employee_number: String,
    pub department: Option<String>,
    pub old_salary: i64,
    pub new_salary: i64,
    pub effective_date: Date,
    pub change_type: String,
    pub reason: Option<String>,
    pub notes: Option<String>,
    pub approval_status: String,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeChangeRequest {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub requested_by: Uuid,
    pub request_type: String,
    pub payload: serde_json::Value,
    pub reason: Option<String>,
    pub status: String,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<time::OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
    pub employee_name: Option<String>,
    pub employee_number: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEmployeeChangeRequest {
    pub request_type: String,
    pub payload: serde_json::Value,
    pub reason: Option<String>,
}
