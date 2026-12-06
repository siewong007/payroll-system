use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CodeGroup {
    pub code: String,
    pub name: String,
    pub labels_i18n: serde_json::Value,
    pub scope: String,
    pub is_user_editable: bool,
    pub description: Option<String>,
    pub sort_order: i32,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CodeItem {
    pub id: Uuid,
    pub company_id: Option<Uuid>,
    pub group_code: String,
    pub code: String,
    pub label: String,
    pub labels_i18n: serde_json::Value,
    pub metadata: serde_json::Value,
    pub sort_order: i32,
    pub is_system: bool,
    pub is_active: bool,
    pub effective_from: Option<Date>,
    pub effective_to: Option<Date>,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CodeListQuery {
    pub groups: Option<String>,
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct CreateCodeItemRequest {
    #[validate(length(min = 2, max = 50, message = "Code group must be 2 to 50 characters"))]
    pub group_code: String,
    #[validate(length(min = 1, max = 64, message = "Code must be 1 to 64 characters"))]
    pub code: String,
    #[validate(length(min = 1, max = 150, message = "Label must be 1 to 150 characters"))]
    pub label: String,
    pub labels_i18n: Option<serde_json::Value>,
    pub metadata: Option<serde_json::Value>,
    pub sort_order: Option<i32>,
    pub effective_from: Option<Date>,
    pub effective_to: Option<Date>,
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct UpdateCodeItemRequest {
    #[validate(length(min = 1, max = 64, message = "Code must be 1 to 64 characters"))]
    pub code: Option<String>,
    #[validate(length(min = 1, max = 150, message = "Label must be 1 to 150 characters"))]
    pub label: Option<String>,
    pub labels_i18n: Option<serde_json::Value>,
    pub metadata: Option<serde_json::Value>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
    pub effective_from: Option<Date>,
    pub effective_to: Option<Date>,
    pub clear_effective_from: Option<bool>,
    pub clear_effective_to: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct DeleteCodeItemOutcome {
    pub deleted: bool,
    pub deactivated: bool,
}
