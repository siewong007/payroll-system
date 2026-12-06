use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayComponent {
    pub id: Uuid,
    pub company_id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub category: String,
    pub item_type: String,
    pub subject_to_epf: bool,
    pub subject_to_socso: bool,
    pub subject_to_eis: bool,
    pub subject_to_pcb: bool,
    pub subject_to_hrdf: bool,
    pub tax_exempt_cap_sen: Option<i64>,
    pub proration_mode: String,
    pub ea_form_box: Option<String>,
    pub gl_account_code: Option<String>,
    pub sort_order: i32,
    pub is_system: bool,
    pub is_active: bool,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct PayComponentListQuery {
    pub category: Option<String>,
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct CreatePayComponentRequest {
    #[validate(length(min = 2, max = 50, message = "Code must be 2 to 50 characters"))]
    pub code: String,
    #[validate(length(min = 1, max = 120, message = "Name must be 1 to 120 characters"))]
    pub name: String,
    #[validate(length(max = 500, message = "Description must be at most 500 characters"))]
    pub description: Option<String>,
    pub category: String,
    #[validate(length(min = 1, max = 50, message = "Item type must be 1 to 50 characters"))]
    pub item_type: String,
    pub subject_to_epf: Option<bool>,
    pub subject_to_socso: Option<bool>,
    pub subject_to_eis: Option<bool>,
    pub subject_to_pcb: Option<bool>,
    pub subject_to_hrdf: Option<bool>,
    pub tax_exempt_cap_sen: Option<i64>,
    pub proration_mode: Option<String>,
    #[validate(length(max = 20, message = "EA form box must be at most 20 characters"))]
    pub ea_form_box: Option<String>,
    #[validate(length(max = 40, message = "GL account code must be at most 40 characters"))]
    pub gl_account_code: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, validator::Validate)]
pub struct UpdatePayComponentRequest {
    #[validate(length(min = 2, max = 50, message = "Code must be 2 to 50 characters"))]
    pub code: Option<String>,
    #[validate(length(min = 1, max = 120, message = "Name must be 1 to 120 characters"))]
    pub name: Option<String>,
    #[validate(length(max = 500, message = "Description must be at most 500 characters"))]
    pub description: Option<String>,
    pub clear_description: Option<bool>,
    pub category: Option<String>,
    #[validate(length(min = 1, max = 50, message = "Item type must be 1 to 50 characters"))]
    pub item_type: Option<String>,
    pub subject_to_epf: Option<bool>,
    pub subject_to_socso: Option<bool>,
    pub subject_to_eis: Option<bool>,
    pub subject_to_pcb: Option<bool>,
    pub subject_to_hrdf: Option<bool>,
    pub tax_exempt_cap_sen: Option<i64>,
    pub clear_tax_exempt_cap: Option<bool>,
    pub proration_mode: Option<String>,
    #[validate(length(max = 20, message = "EA form box must be at most 20 characters"))]
    pub ea_form_box: Option<String>,
    pub clear_ea_form_box: Option<bool>,
    #[validate(length(max = 40, message = "GL account code must be at most 40 characters"))]
    pub gl_account_code: Option<String>,
    pub clear_gl_account_code: Option<bool>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct DeletePayComponentOutcome {
    pub deleted: bool,
    pub deactivated: bool,
}
