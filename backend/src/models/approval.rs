use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct StatusQuery {
    pub status: Option<String>,
    /// Page number (1-based, default 1)
    pub page: Option<i64>,
    /// Items per page (default 25, max 200)
    pub per_page: Option<i64>,
}

impl StatusQuery {
    /// Resolved `(page, per_page, offset)` for the approval inboxes.
    pub fn pagination(&self) -> (i64, i64, i64) {
        let per_page = self.per_page.unwrap_or(25).clamp(1, 200);
        let page = self.page.unwrap_or(1).clamp(1, 100_000);
        (page, per_page, (page - 1).saturating_mul(per_page))
    }
}

#[derive(Debug, Deserialize)]
pub struct AdminLeaveRequest {
    pub employee_id: Uuid,
    pub leave_type_id: Uuid,
    pub start_date: Date,
    pub end_date: Date,
    pub days: rust_decimal::Decimal,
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

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LeaveRequestWithEmployee {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub leave_type_id: Uuid,
    pub start_date: time::Date,
    pub end_date: time::Date,
    pub days: rust_decimal::Decimal,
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
