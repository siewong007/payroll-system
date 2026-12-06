use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Holiday {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub date: Date,
    pub holiday_type: String,
    pub description: Option<String>,
    pub is_recurring: bool,
    pub state: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct YearQuery {
    pub year: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct MonthQuery {
    pub year: i32,
    pub month: u32,
}

#[derive(Debug, Deserialize)]
pub struct ImportIcsRequest {
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateHolidayRequest {
    pub name: String,
    pub date: Date,
    pub holiday_type: Option<String>,
    pub description: Option<String>,
    pub is_recurring: Option<bool>,
    pub state: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateHolidayRequest {
    pub name: Option<String>,
    pub date: Option<Date>,
    pub holiday_type: Option<String>,
    pub description: Option<String>,
    pub is_recurring: Option<bool>,
    pub state: Option<String>,
    pub scope: Option<String>,
    pub occurrence_year: Option<i32>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DeleteHolidayQuery {
    pub scope: Option<String>,
    pub occurrence_year: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct HolidayException {
    pub id: Uuid,
    pub company_id: Uuid,
    pub holiday_id: Uuid,
    pub occurrence_year: i32,
    pub override_date: Option<Date>,
    pub override_name: Option<String>,
    pub override_holiday_type: Option<String>,
    pub override_description: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WorkingDayConfig {
    pub id: Uuid,
    pub company_id: Uuid,
    pub day_of_week: i16,
    pub is_working_day: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWorkingDaysRequest {
    pub days: Vec<WorkingDayEntry>,
}

#[derive(Debug, Deserialize)]
pub struct WorkingDayEntry {
    pub day_of_week: i16,
    pub is_working_day: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CalendarLeaveOverlay {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee_name: String,
    pub employee_number: String,
    pub department: Option<String>,
    pub leave_type_name: String,
    pub start_date: Date,
    pub end_date: Date,
    pub days: rust_decimal::Decimal,
    pub half_day_session: Option<String>,
}

/// Calendar summary for a given month
#[derive(Debug, Serialize)]
pub struct MonthCalendar {
    pub year: i32,
    pub month: u32,
    pub working_days: i32,
    pub holidays: Vec<Holiday>,
    pub working_day_config: Vec<WorkingDayConfig>,
    pub leaves: Vec<CalendarLeaveOverlay>,
}
