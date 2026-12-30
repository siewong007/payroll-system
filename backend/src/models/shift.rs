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
    pub unpaid_break_minutes: Option<i32>,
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
    pub unpaid_break_minutes: Option<i32>,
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
    /// Present when the workbook uses the hotel Duty Roster layout. Rows then
    /// carry the roster name in \`employee_number\`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty_roster: Option<DutyRosterBatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DutyRosterBatch {
    pub week_start: Date,
    pub week_end: Date,
    /// Dates in the roster that are before today and therefore ignored.
    #[serde(default)]
    pub past_dates: Vec<Date>,
    /// Admin choices for roster names, keyed by the name as written.
    #[serde(default)]
    pub name_choices: Vec<DutyNameChoice>,
    /// Break notes and OFF/PH/AL labels, kept for the preview only.
    #[serde(default)]
    pub notes: Vec<DutyRosterNote>,
    /// Cells whose text could not be read as a shift or day off.
    #[serde(default)]
    pub unreadable: Vec<DutyRosterNote>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DutyNameChoice {
    pub name: String,
    pub employee_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DutyRosterNote {
    pub name: String,
    pub date: Date,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DutyRosterName {
    pub name: String,
    /// matched, ambiguous, unmatched or chosen
    pub status: String,
    pub employee_id: Option<Uuid>,
    pub candidates: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DutyRosterSkipped {
    pub name: String,
    pub reason: String,
    #[serde(default)]
    pub date: Option<Date>,
    pub detail: String,
}

#[derive(Serialize)]
pub struct DutyRosterReview {
    pub week_start: Date,
    pub week_end: Date,
    pub names: Vec<DutyRosterName>,
    pub skipped: Vec<DutyRosterSkipped>,
    pub notes: Vec<DutyRosterNote>,
    pub staff: Vec<RosterImportEmployee>,
}

#[derive(Serialize)]
pub struct RosterImportPreview {
    pub setting_changes: Vec<RosterSettingChange>,
    pub batch: RosterImportBatch,
    pub preview: BulkShiftPreview,
    pub staff: Vec<RosterImportEmployee>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duty_roster: Option<DutyRosterReview>,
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

// ─── Hospitality Week Roster, Dated Overrides, Copy Week & Portal Shifts ───

#[derive(Debug, Deserialize)]
pub struct WeekRosterQuery {
    pub start_date: Option<Date>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftComplianceWarning {
    pub code: String,
    pub severity: String,
    pub date: Option<Date>,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeekRosterCell {
    pub date: Date,
    pub day_of_week: i16,
    pub mode: ShiftDayMode,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub start_time: Option<Time>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub end_time: Option<Time>,
    pub grace_minutes: Option<i32>,
    pub unpaid_break_minutes: Option<i32>,
    pub shift_template_id: Option<Uuid>,
    pub template_name: Option<String>,
    pub scheduled_minutes: i32,
    pub off_once: bool,
    pub has_date_override: bool,
    pub is_holiday: bool,
    pub holiday_name: Option<String>,
    pub on_leave: bool,
    pub leave_type_name: Option<String>,
    pub leave_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeekRosterEmployee {
    pub employee_id: Uuid,
    pub full_name: String,
    pub employee_number: String,
    pub department: Option<String>,
    pub has_own_schedule: bool,
    pub current_effective_from: Option<Date>,
    pub next_effective_from: Option<Date>,
    pub weekly_scheduled_minutes: i32,
    pub rest_days_count: i32,
    pub monthly_ot_minutes: i64,
    pub warnings: Vec<ShiftComplianceWarning>,
    pub days: Vec<WeekRosterCell>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplateCoverageCount {
    pub template_id: Option<Uuid>,
    pub template_name: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DailyCoverageSummary {
    pub date: Date,
    pub scheduled_count: i64,
    pub off_count: i64,
    pub leave_count: i64,
    pub is_holiday: bool,
    pub holiday_name: Option<String>,
    pub by_template: Vec<TemplateCoverageCount>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeekRosterResponse {
    pub start_date: Date,
    pub end_date: Date,
    pub today: Date,
    pub company_default: Option<CompanyDefaultTiming>,
    pub employees: Vec<WeekRosterEmployee>,
    pub daily_coverage: Vec<DailyCoverageSummary>,
}

#[derive(Debug, Deserialize)]
pub struct SetDatedShiftRequest {
    pub date: Date,
    pub employee_ids: Vec<Uuid>,
    pub mode: ShiftDayMode,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub grace_minutes: Option<i32>,
    pub shift_template_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct SetDatedShiftResult {
    pub date: Date,
    pub updated: i64,
}

#[derive(Debug, Deserialize)]
pub struct CopyWeekRequest {
    pub source_start_date: Date,
    pub target_start_date: Date,
    #[serde(default)]
    pub employee_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Serialize)]
pub struct CopyWeekResult {
    pub source_start_date: Date,
    pub target_start_date: Date,
    pub updated_employees: usize,
    pub updated_days: usize,
}

#[derive(Debug, Deserialize)]
pub struct PortalShiftsQuery {
    pub start_date: Option<Date>,
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalShiftDay {
    pub date: Date,
    pub day_of_week: i16,
    pub mode: ShiftDayMode,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub start_time: Option<Time>,
    #[serde(default, with = "crate::core::datetime::serde_time::option")]
    pub end_time: Option<Time>,
    pub grace_minutes: Option<i32>,
    pub unpaid_break_minutes: Option<i32>,
    pub template_name: Option<String>,
    pub off_once: bool,
    pub has_date_override: bool,
    pub is_holiday: bool,
    pub holiday_name: Option<String>,
    pub on_leave: bool,
    pub leave_type_name: Option<String>,
    pub leave_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalShiftsResponse {
    pub start_date: Date,
    pub end_date: Date,
    pub timezone: String,
    pub company_default: Option<CompanyDefaultTiming>,
    pub days: Vec<PortalShiftDay>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EmployeeShiftRangeRow {
    pub employee_id: Uuid,
    pub full_name: String,
    pub employee_number: String,
    pub department: Option<String>,
    pub work_date: Date,
    pub row_is_active: Option<bool>,
    pub row_is_day_off: Option<bool>,
    pub row_is_open: Option<bool>,
    pub row_start_time: Option<Time>,
    pub row_end_time: Option<Time>,
    pub row_grace_minutes: Option<i32>,
    pub row_template_name: Option<String>,
    pub row_template_unpaid_break_minutes: Option<i32>,
    pub row_template_id: Option<Uuid>,
    pub off_once: bool,
    pub has_date_override: bool,
    pub current_effective_from: Option<Date>,
    pub next_effective_from: Option<Date>,
    pub leave_type_name: Option<String>,
    pub leave_status: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct EmployeeMonthlyOtRow {
    pub employee_id: Uuid,
    pub ot_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ShiftSwap {
    pub id: Uuid,
    pub company_id: Uuid,
    pub requester_employee_id: Uuid,
    pub target_employee_id: Uuid,
    pub requester_work_date: Date,
    pub target_work_date: Date,
    pub reason: Option<String>,
    pub status: String,
    pub peer_responded_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub peer_responded_at: Option<time::OffsetDateTime>,
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<time::OffsetDateTime>,
    pub review_notes: Option<String>,
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: time::OffsetDateTime,
    pub requester_name: Option<String>,
    pub requester_number: Option<String>,
    pub target_name: Option<String>,
    pub target_number: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateShiftSwapRequest {
    pub target_employee_id: Uuid,
    pub requester_work_date: Date,
    pub target_work_date: Date,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PeerRespondShiftSwapRequest {
    pub accept: bool,
    pub notes: Option<String>,
}
