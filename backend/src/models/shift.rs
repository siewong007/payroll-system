//! Per-employee shift schedules and reusable shift templates.

use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ShiftTemplate {
    pub is_open: bool,
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct ShiftTemplateRequest {
    #[serde(default)]
    pub is_open: bool,
    pub name: String,
    /// "HH:MM"
    #[serde(default)]
    pub start_time: String,
    /// "HH:MM"; earlier than or equal to start means the shift ends next day.
    #[serde(default)]
    pub end_time: String,
    pub grace_minutes: Option<i32>,
}

/// One stored weekday row of one schedule version.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EmployeeScheduleRow {
    pub day_of_week: i16,
    pub effective_from: Date,
    pub is_active: bool,
    pub is_day_off: bool,
    pub is_open: bool,
    pub start_time: Time,
    pub end_time: Time,
    pub grace_minutes: i32,
    pub shift_template_id: Option<Uuid>,
    pub template_name: Option<String>,
    pub created_at: OffsetDateTime,
}

/// `default` = company default schedule, `work` = own shift, `off` = rest day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShiftDayMode {
    Default,
    Work,
    Off,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShiftDay {
    /// 0 = Sunday … 6 = Saturday
    pub day_of_week: i16,
    pub mode: ShiftDayMode,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub start_time: Option<Time>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub end_time: Option<Time>,
    pub grace_minutes: Option<i32>,
    pub shift_template_id: Option<Uuid>,
    pub template_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScheduleVersion {
    pub effective_from: Date,
    /// Always seven entries, Sunday first.
    pub days: Vec<ShiftDay>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub saved_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AttendanceSchedule {
    Open,
    Shift {
        start_time: Time,
        end_time: Time,
        overnight: bool,
        outside_hours: bool,
    },
    Off,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompanyDefaultTiming {
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmployeeShiftDetail {
    pub employee_id: Uuid,
    pub full_name: String,
    pub employee_number: String,
    /// Company-local date the "current" version is judged against.
    pub today: Date,
    pub company_default: Option<CompanyDefaultTiming>,
    /// Effective date of the version in force today, if any.
    pub current_effective_from: Option<Date>,
    /// Newest first.
    pub versions: Vec<ScheduleVersion>,
}

#[derive(Debug, Deserialize)]
pub struct ShiftDayInput {
    pub day_of_week: i16,
    pub mode: ShiftDayMode,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub grace_minutes: Option<i32>,
    pub shift_template_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct SaveEmployeeShiftsRequest {
    /// First date the new week applies. Today or later (company time).
    pub effective_from: Date,
    pub days: Vec<ShiftDayInput>,
}

#[derive(Debug, Deserialize)]
pub struct ShiftOverviewQuery {
    pub date: Option<Date>,
}

/// One staff member's shift for a given date, for the list view.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EmployeeShiftOverviewRow {
    pub employee_id: Uuid,
    pub full_name: String,
    pub employee_number: String,
    pub department: Option<String>,
    /// Weekday row in force on the date; all `None` when the employee has no
    /// own schedule for it (company default applies).
    pub row_is_active: Option<bool>,
    pub row_is_day_off: Option<bool>,
    pub row_is_open: Option<bool>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub row_start_time: Option<Time>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub row_end_time: Option<Time>,
    pub row_grace_minutes: Option<i32>,
    pub has_date_override: bool,
    pub row_template_id: Option<Uuid>,
    pub row_template_name: Option<String>,
    /// True when this date has a one-date off, independent of the weekly pattern.
    pub off_once: bool,
    pub current_effective_from: Option<Date>,
    pub next_effective_from: Option<Date>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmployeeShiftOverview {
    pub employee_id: Uuid,
    pub full_name: String,
    pub employee_number: String,
    pub department: Option<String>,
    pub mode: ShiftDayMode,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub start_time: Option<Time>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub end_time: Option<Time>,
    pub grace_minutes: Option<i32>,
    pub template_name: Option<String>,
    /// True when the employee has their own schedule version in force.
    pub has_own_schedule: bool,
    pub current_effective_from: Option<Date>,
    /// A saved change that starts after `date`, if any.
    pub next_effective_from: Option<Date>,
    /// This date is off on its own. Later weeks keep the usual weekday.
    pub off_once: bool,
}

/// Mark or clear a day off that applies to one date, not every later week.
#[derive(Debug, Deserialize)]
pub struct SetShiftOffDaysRequest {
    pub date: Date,
    pub employee_ids: Vec<Uuid>,
    pub off: bool,
}

#[derive(Debug, Serialize)]
pub struct SetShiftOffDaysResult {
    pub date: Date,
    pub updated: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftOverviewResponse {
    pub date: Date,
    pub company_default: Option<CompanyDefaultTiming>,
    pub employees: Vec<EmployeeShiftOverview>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BulkShiftRequest {
    pub employee_ids: Vec<Uuid>,
    pub template_id: Uuid,
    pub effective_from: Date,
    pub weekdays: Vec<i16>,
}

#[derive(Debug, Deserialize)]
pub struct PublishBulkShiftRequest {
    pub batch: BulkShiftRequest,
    pub token: String,
    pub replace_ids: Vec<Uuid>,
    pub exclude_ids: Vec<Uuid>,
}

#[derive(Serialize)]
pub struct BulkShiftPreview {
    pub token: String,
    pub employees: Vec<BulkShiftEmployee>,
    pub company_default: Option<CompanyDefaultTiming>,
}

#[derive(Serialize)]
pub struct BulkShiftEmployee {
    pub employee_id: Uuid,
    pub replaces_existing: bool,
    pub next_effective_from: Option<Date>,
    pub changes: Vec<BulkShiftDayChange>,
}

#[derive(Serialize)]
pub struct BulkShiftDayChange {
    pub before: ShiftDay,
    pub after: ShiftDay,
}

#[derive(Serialize)]
pub struct BulkShiftPublished {
    pub published: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RosterImportRow {
    pub row: usize,
    pub employee_number: String,
    /// Monday first. Empty cells retain the current assignment.
    pub weekdays: [String; 7],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterSetting {
    pub row: usize,
    pub template_id: Option<Uuid>,
    pub name: String,
    pub mode: String,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub grace_minutes: Option<i32>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RosterScope {
    #[default]
    WeekOnly,
    RepeatWeekly,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RosterImportBatch {
    #[serde(default)]
    pub scope: RosterScope,
    #[serde(default)]
    pub settings: Vec<RosterSetting>,
    pub effective_from: Date,
    pub rows: Vec<RosterImportRow>,
}

#[derive(Serialize)]
pub struct RosterImportPreview {
    pub setting_changes: Vec<RosterSettingChange>,
    pub batch: RosterImportBatch,
    pub preview: BulkShiftPreview,
    pub staff: Vec<RosterImportEmployee>,
}

#[derive(Serialize)]
pub struct RosterImportEmployee {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
}

#[derive(Debug, Deserialize)]
pub struct PublishRosterImport {
    pub batch: RosterImportBatch,
    pub token: String,
    pub replace_ids: Vec<Uuid>,
    pub exclude_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct RosterSettingChange {
    pub name: String,
    pub mode: ShiftDayMode,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub start_time: Option<Time>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub end_time: Option<Time>,
    pub grace_minutes: Option<i32>,
    pub created: bool,
}
