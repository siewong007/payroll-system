use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmailTemplate {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub letter_type: String,
    pub subject: String,
    pub body_html: String,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEmailTemplateRequest {
    pub name: String,
    pub letter_type: String,
    pub subject: String,
    pub body_html: String,
}

#[derive(Debug, Deserialize)]
pub struct TemplateQuery {
    pub letter_type: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct EmailLogQuery {
    pub employee_id: Option<Uuid>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub letter_type: Option<String>,
    pub date_from: Option<time::Date>,
    pub date_to: Option<time::Date>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEmailTemplateRequest {
    pub name: Option<String>,
    pub subject: Option<String>,
    pub body_html: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmailLog {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Option<Uuid>,
    pub template_id: Option<Uuid>,
    pub letter_type: String,
    pub recipient_email: String,
    pub recipient_name: Option<String>,
    pub subject: String,
    pub body_html: String,
    pub status: String,
    pub error_message: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub sent_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub attempts: i32,
    pub max_attempts: i32,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub next_retry_at: Option<OffsetDateTime>,
    pub payslip_item_id: Option<Uuid>,
    pub cc_emails: Option<String>,
    pub bcc_emails: Option<String>,
    pub reply_to: Option<String>,
    pub attachment_filename: Option<String>,
    pub attachment_upload_url: Option<String>,
}

/// An `email_logs` row without `body_html` — the shape every API response uses.
///
/// Letter bodies carry salary figures, disciplinary language and, for the
/// welcome letter, the account's initial credential, while the History table
/// renders six columns and none of them is the body. `SELECT *` is what let
/// `body_html` join the response silently when the column was added, so the
/// list query projects to this struct explicitly instead.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmailLogSummary {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Option<Uuid>,
    pub template_id: Option<Uuid>,
    pub letter_type: String,
    pub recipient_email: String,
    pub recipient_name: Option<String>,
    pub subject: String,
    pub status: String,
    pub error_message: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub sent_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub cc_emails: Option<String>,
    pub bcc_emails: Option<String>,
    pub reply_to: Option<String>,
    pub attachment_filename: Option<String>,
}

impl From<EmailLog> for EmailLogSummary {
    fn from(log: EmailLog) -> Self {
        Self {
            id: log.id,
            company_id: log.company_id,
            employee_id: log.employee_id,
            template_id: log.template_id,
            letter_type: log.letter_type,
            recipient_email: log.recipient_email,
            recipient_name: log.recipient_name,
            subject: log.subject,
            status: log.status,
            error_message: log.error_message,
            sent_at: log.sent_at,
            created_at: log.created_at,
            created_by: log.created_by,
            cc_emails: log.cc_emails,
            bcc_emails: log.bcc_emails,
            reply_to: log.reply_to,
            attachment_filename: log.attachment_filename,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SendLetterRequest {
    pub employee_id: Option<Uuid>,
    pub recipient_email: Option<String>,
    pub recipient_name: Option<String>,
    pub letter_type: String,
    pub subject: String,
    pub body_html: String,
    pub template_id: Option<Uuid>,
    #[serde(default)]
    pub cc_emails: Option<String>,
    #[serde(default)]
    pub bcc_emails: Option<String>,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub attachment_url: Option<String>,
    #[serde(default)]
    pub attachment_filename: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SendBulkLettersRequest {
    pub employee_ids: Vec<Uuid>,
    pub letter_type: String,
    pub subject: String,
    pub body_html: String,
    pub template_id: Option<Uuid>,
    #[serde(default)]
    pub cc_emails: Option<String>,
    #[serde(default)]
    pub bcc_emails: Option<String>,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub attachment_url: Option<String>,
    #[serde(default)]
    pub attachment_filename: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BulkLetterFailure {
    pub employee_id: Uuid,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct SendBulkLettersResponse {
    pub queued: usize,
    pub skipped: usize,
    pub errors: Vec<BulkLetterFailure>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewLetterRequest {
    pub employee_id: Option<Uuid>,
    pub recipient_email: Option<String>,
    pub recipient_name: Option<String>,
    pub subject: String,
    pub body_html: String,
}

#[derive(Debug, Serialize)]
pub struct PreviewLetterResponse {
    pub subject: String,
    pub body_html: String,
    pub recipient_email: String,
    pub recipient_name: String,
}

/// The valid letter types
pub const LETTER_TYPES: &[&str] = &[
    "welcome",
    "offer",
    "appointment",
    "warning",
    "termination",
    "promotion",
    "general",
    "payslip",
];

pub fn is_valid_letter_type(t: &str) -> bool {
    LETTER_TYPES.contains(&t)
}
