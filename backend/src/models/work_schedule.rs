use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, Time};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WorkSchedule {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
    pub half_day_hours: rust_decimal::Decimal,
    pub timezone: String,
    /// Company-policy unpaid break subtracted before attendance-derived
    /// overtime is rated (plan item 12). Not statutory: companies differ.
    pub unpaid_break_minutes: i32,
    pub is_default: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateWorkScheduleRequest {
    pub name: Option<String>,
    /// HH:MM format, e.g. "09:00"
    pub start_time: String,
    /// HH:MM format, e.g. "18:00"
    pub end_time: String,
    /// Minutes of grace before marking late (default 15)
    pub grace_minutes: Option<i32>,
    /// Hours threshold for half-day (default 4.0)
    pub half_day_hours: Option<f64>,
    /// Unpaid break minutes (default 60)
    pub unpaid_break_minutes: Option<i32>,
    /// IANA timezone, e.g. "Asia/Kuala_Lumpur"
    pub timezone: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWorkScheduleRequest {
    pub name: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub grace_minutes: Option<i32>,
    pub half_day_hours: Option<f64>,
    pub timezone: Option<String>,
    pub unpaid_break_minutes: Option<i32>,
}
