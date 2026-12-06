use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MeritItem {
    pub id: Uuid,
    pub company_id: Uuid,
    pub department: String,
    pub polarity: String,
    pub name: String,
    pub score_mode: String,
    pub points: i32,
    pub guidance: Option<String>,
    pub template_key: Option<String>,
    pub sort_order: i32,
    pub is_active: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct MeritTemplateUpsert<'a> {
    pub template_key: &'a str,
    pub department: &'a str,
    pub polarity: &'a str,
    pub name: &'a str,
    pub score_mode: &'a str,
    pub points: i32,
    pub guidance: Option<&'a str>,
    pub sort_order: i32,
}

#[derive(Debug, Deserialize)]
pub struct CreateMeritItemRequest {
    pub department: String,
    pub polarity: String,
    pub name: String,
    pub score_mode: String,
    pub points: i32,
    pub guidance: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMeritItemRequest {
    pub department: String,
    pub polarity: String,
    pub name: String,
    pub score_mode: String,
    pub points: i32,
    pub guidance: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Serialize)]
pub struct MeritItemRemoval {
    pub deleted: bool,
    pub deactivated: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MeritEntry {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub item_id: Uuid,
    pub occurred_on: Date,
    pub quantity: i32,
    pub points_applied: i32,
    pub note: Option<String>,
    pub recorded_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MeritEntryView {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub item_id: Uuid,
    pub occurred_on: Date,
    pub quantity: i32,
    pub points_applied: i32,
    pub note: Option<String>,
    pub recorded_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub item_name: String,
    pub polarity: String,
    pub score_mode: String,
    pub department: String,
    pub employee_name: String,
    pub employee_number: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RecordMeritEntryRequest {
    pub employee_id: Uuid,
    pub item_id: Uuid,
    pub occurred_on: Date,
    pub quantity: Option<i32>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BulkRecordMeritEntriesRequest {
    pub entries: Vec<RecordMeritEntryRequest>,
}

#[derive(Debug, Serialize)]
pub struct BulkRecordMeritEntriesResponse {
    pub created: Vec<MeritEntryView>,
    pub skipped_duplicates: usize,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MeritScoreTotals {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub merit_points: i64,
    pub demerit_points: i64,
}

#[derive(Debug, Serialize)]
pub struct MeritScore {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub merit_points: i64,
    pub demerit_points: i64,
    pub score: i64,
    pub band: String,
}

#[derive(Debug, Serialize)]
pub struct MeritMonth {
    pub month: String,
    pub base_score: i64,
    pub rows: Vec<MeritScore>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeritLateSuggestion {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub occurred_on: Date,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub check_in_at: OffsetDateTime,
    pub late_minutes: i32,
    pub already_recorded: bool,
    pub suggested_item_id: Option<Uuid>,
    pub suggested_points: Option<i32>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LateAttendanceRow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub department: Option<String>,
    pub check_in_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct MeritMonthQuery {
    pub month: Option<String>,
    pub department: Option<String>,
    pub employee_id: Option<Uuid>,
}
