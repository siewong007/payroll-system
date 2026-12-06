use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DocumentCategory {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Document {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub file_name: String,
    pub file_url: String,
    pub file_size: Option<i64>,
    pub mime_type: Option<String>,
    pub status: String,
    pub issue_date: Option<Date>,
    pub expiry_date: Option<Date>,
    pub is_confidential: Option<bool>,
    pub tags: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub deleted_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    // Joined fields
    pub employee_name: Option<String>,
    pub employee_number: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDocumentRequest {
    pub employee_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub file_name: String,
    pub file_url: String,
    pub file_size: Option<i64>,
    pub mime_type: Option<String>,
    pub issue_date: Option<Date>,
    pub expiry_date: Option<Date>,
    pub is_confidential: Option<bool>,
    pub tags: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateDocumentRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub clear_description: Option<bool>,
    pub category_id: Option<Uuid>,
    pub clear_category_id: Option<bool>,
    pub status: Option<String>,
    pub issue_date: Option<Date>,
    pub clear_issue_date: Option<bool>,
    pub expiry_date: Option<Date>,
    pub clear_expiry_date: Option<bool>,
    pub is_confidential: Option<bool>,
    pub tags: Option<String>,
    pub clear_tags: Option<bool>,
    pub file_name: Option<String>,
    pub file_url: Option<String>,
    pub file_size: Option<i64>,
    pub mime_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDocumentCategoryRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateDocumentCategoryRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub clear_description: Option<bool>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct DocumentCategoryListQuery {
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct DeleteDocumentCategoryResponse {
    pub deleted: bool,
    pub deactivated: bool,
}

#[derive(Debug, Deserialize)]
pub struct DocumentListQuery {
    pub employee_id: Option<Uuid>,
    pub company_wide: Option<bool>,
    pub category_id: Option<Uuid>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ExpiringQuery {
    pub days: Option<i32>,
}
