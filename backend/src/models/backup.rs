use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

#[derive(Deserialize, validator::Validate)]
pub struct ExportBackupRequest {
    pub company_id: Option<Uuid>,
    #[validate(length(min = 1, message = "Current password confirmation is required"))]
    pub actor_password: String,
    #[serde(default)]
    pub actor_totp_code: Option<String>,
}

impl std::fmt::Debug for ExportBackupRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExportBackupRequest")
            .field("company_id", &self.company_id)
            .field("actor_password", &"***")
            .field(
                "actor_totp_code",
                &self.actor_totp_code.as_ref().map(|_| "***"),
            )
            .finish()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BackupMetadata {
    pub format_version: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub exported_at: OffsetDateTime,
    pub source_company_id: Uuid,
    pub source_company_name: String,
    pub record_counts: HashMap<String, usize>,
    #[serde(default)]
    pub export_warnings: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CompanyBackup {
    pub metadata: BackupMetadata,
    pub company: CompanyExport,
    pub payroll_groups: Vec<PayrollGroupExport>,
    pub employees: Vec<EmployeeExport>,
    pub employee_allowances: Vec<EmployeeAllowanceExport>,
    pub salary_history: Vec<SalaryHistoryExport>,
    pub tp3_records: Vec<Tp3RecordExport>,
    pub leave_types: Vec<LeaveTypeExport>,
    pub leave_balances: Vec<LeaveBalanceExport>,
    pub leave_requests: Vec<LeaveRequestExport>,
    pub claims: Vec<ClaimExport>,
    pub overtime_applications: Vec<OvertimeExport>,
    pub payroll_runs: Vec<PayrollRunExport>,
    pub payroll_items: Vec<PayrollItemExport>,
    pub payroll_item_details: Vec<PayrollItemDetailExport>,
    pub payroll_entries: Vec<PayrollEntryExport>,
    pub document_categories: Vec<DocumentCategoryExport>,
    pub documents: Vec<DocumentExport>,
    pub teams: Vec<TeamExport>,
    pub team_members: Vec<TeamMemberExport>,
    pub holidays: Vec<HolidayExport>,
    pub working_day_config: Vec<WorkingDayConfigExport>,
    pub email_templates: Vec<EmailTemplateExport>,
    pub company_settings: Vec<CompanySettingExport>,
    // Attendance configuration, captured from format 1.1 onwards. `default` is
    // what lets a 1.0 archive — which has neither key — still deserialize.
    #[serde(default)]
    pub company_work_schedules: Vec<CompanyWorkScheduleExport>,
    #[serde(default)]
    pub company_locations: Vec<CompanyLocationExport>,
    #[serde(default)]
    pub code_items: Vec<CodeItemExport>,
    #[serde(default)]
    pub pay_components: Vec<PayComponentExport>,
    #[serde(default)]
    pub employee_tp1_claims: Vec<EmployeeTp1ClaimExport>,
    #[serde(default)]
    pub employee_cp38_directives: Vec<EmployeeCp38DirectiveExport>,
    #[serde(default)]
    pub payroll_opening_balance_batches: Vec<OpeningBalanceBatchExport>,
    #[serde(default)]
    pub employee_opening_balances: Vec<EmployeeOpeningBalanceExport>,
    #[serde(default)]
    pub shift_templates: Vec<ShiftTemplateExport>,
    #[serde(default)]
    pub employee_work_schedules: Vec<EmployeeWorkScheduleExport>,
    #[serde(default)]
    pub employee_shift_off_days: Vec<EmployeeShiftOffDayExport>,
    #[serde(default)]
    pub employee_dated_shifts: Vec<EmployeeDatedShiftExport>,
    #[serde(default)]
    pub holiday_exceptions: Vec<HolidayExceptionExport>,
    #[serde(default)]
    pub merit_items: Vec<MeritItemExport>,
    #[serde(default)]
    pub merit_entries: Vec<MeritEntryExport>,
    #[serde(default)]
    pub company_networks: Vec<CompanyNetworkExport>,
    #[serde(default)]
    pub user_groups: Vec<UserGroupExport>,
    #[serde(default)]
    pub user_group_permissions: Vec<UserGroupPermissionExport>,
    #[serde(default)]
    pub approval_rules: Vec<ApprovalRuleExport>,
    #[serde(default)]
    pub approval_delegations: Vec<ApprovalDelegationExport>,
    #[serde(default)]
    pub employee_change_requests: Vec<EmployeeChangeRequestExport>,
    #[serde(default)]
    pub shift_swaps: Vec<ShiftSwapExport>,
    #[serde(default)]
    pub attendance_anomaly_dismissals: Vec<AttendanceAnomalyDismissalExport>,
    #[serde(default)]
    pub files: HashMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportResult {
    pub new_company_id: Uuid,
    pub new_company_name: String,
    pub is_overwrite: bool,
    pub records_imported: HashMap<String, usize>,
    pub warnings: Vec<String>,
}

// --- Export structs (flat, no joined fields) ---

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CompanyExport {
    pub id: Uuid,
    pub name: String,
    pub registration_number: Option<String>,
    pub tax_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_code: Option<String>,
    pub eis_code: Option<String>,
    pub hrdf_number: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub logo_url: Option<String>,
    pub hrdf_enabled: Option<bool>,
    pub unpaid_leave_divisor: Option<i32>,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    // Attendance configuration, captured from format 1.1 onwards. `timezone` and
    // `geofence_mode` are NOT NULL in the database, so `None` here means "this
    // archive predates capture" rather than "the column was null" — a different
    // fact, and the one the importer branches on. `attendance_method` is the
    // exception: it is genuinely nullable, so `None` cannot distinguish the two,
    // and the importer therefore leaves an overwrite target's value in place.
    #[serde(default)]
    pub attendance_method: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub geofence_mode: Option<String>,
    #[serde(default)]
    pub attendance_network_mode: Option<String>,
    #[serde(default)]
    pub auto_absent_last_run_date: Option<Date>,
    #[serde(default)]
    pub attendance_device_mode: Option<String>,
    #[serde(default)]
    pub attendance_device_auto_approve_first: Option<bool>,
    #[serde(default)]
    pub attendance_photo_mode: Option<String>,
    #[serde(default)]
    pub attendance_photo_retention_days: Option<i32>,
    #[serde(default)]
    pub bank_originator_code: Option<String>,
    #[serde(default)]
    pub payslip_mask_sensitive: Option<bool>,
    #[serde(default)]
    pub payslip_pdf_password_mode: Option<String>,
    #[serde(default)]
    pub allow_split_shifts: Option<bool>,
    #[serde(default)]
    pub festive_theme: Option<String>,
    #[serde(default)]
    pub festive_motion_enabled: Option<bool>,
}

fn default_unpaid_break_minutes() -> i32 {
    60
}

fn default_carry_forward_expiry_months() -> i32 {
    3
}

fn default_count_mode() -> String {
    "working_days".to_string()
}

fn default_true() -> bool {
    true
}

fn default_approved() -> String {
    "approved".to_string()
}

fn default_one() -> i32 {
    1
}

/// A shift definition. The default one (`is_default`) is what the whole
/// attendance subsystem reads its timezone, lateness grace and half-day
/// threshold from, so an archive that cannot carry it silently relocates the
/// restored tenant to `provision_company_defaults`' Malaysian 09:00-18:00.
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CompanyWorkScheduleExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
    #[serde(default = "default_unpaid_break_minutes")]
    pub unpaid_break_minutes: i32,
    pub half_day_hours: rust_decimal::Decimal,
    pub timezone: String,
    pub is_default: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// A geofence anchor. `latitude`/`longitude` are `double precision` in the
/// schema and are coordinates rather than money, so `f64` is the faithful
/// mapping here.
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CompanyLocationExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub radius_meters: i32,
    pub is_active: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeTp1ClaimExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub claim_month: i32,
    pub relief_code: String,
    pub amount_sen: i64,
    pub description: Option<String>,
    pub source_reference: Option<String>,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeCp38DirectiveExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub directive_reference: String,
    pub monthly_amount: i64,
    pub start_month: i32,
    pub end_month: i32,
    pub is_active: bool,
    pub notes: Option<String>,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct OpeningBalanceBatchExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub tax_year: i32,
    pub as_of_month: i32,
    pub source_system: String,
    pub source_filename: Option<String>,
    pub source_sha256: String,
    pub status: String,
    pub employee_count: i32,
    pub control_total_gross: i64,
    pub control_total_taxable_gross: i64,
    pub control_total_pcb: i64,
    pub control_total_epf_employee: i64,
    pub control_total_epf_employer: i64,
    pub control_total_socso_employee: i64,
    pub control_total_socso_employer: i64,
    pub control_total_eis_employee: i64,
    pub control_total_eis_employer: i64,
    pub control_total_lindung_24h_employee: i64,
    pub control_total_cp38: i64,
    pub control_total_zakat: i64,
    pub notes: Option<String>,
    pub imported_by: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub imported_at: OffsetDateTime,
    #[serde(default)]
    pub reconciled_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reconciled_at: Option<OffsetDateTime>,
    pub reconciliation_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeOpeningBalanceExport {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub as_of_month: i32,
    pub months_worked: i32,
    pub basic_ytd: i64,
    pub allowances_ytd: i64,
    pub bonus_ytd: i64,
    pub commission_ytd: i64,
    pub overtime_ytd: i64,
    pub unpaid_leave_ytd: i64,
    pub non_taxable_ytd: i64,
    pub gross_ytd: i64,
    pub taxable_gross_ytd: i64,
    pub epf_employee_ytd: i64,
    pub epf_employer_ytd: i64,
    pub socso_employee_ytd: i64,
    pub socso_employer_ytd: i64,
    pub eis_employee_ytd: i64,
    pub eis_employer_ytd: i64,
    pub lindung_24h_employee_ytd: i64,
    pub pcb_ytd: i64,
    pub cp38_ytd: i64,
    pub zakat_ytd: i64,
    pub net_ytd: i64,
    pub tp1_relief_ytd: i64,
    pub source_reference: Option<String>,
    pub raw_source_json: serde_json::Value,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default)]
    pub staged_side_effects: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ShiftTemplateExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
    #[serde(default)]
    pub unpaid_break_minutes: Option<i32>,
    #[serde(default)]
    pub is_open: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeWorkScheduleExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub day_of_week: i16,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
    pub is_active: bool,
    pub effective_from: Date,
    #[serde(default)]
    pub is_day_off: bool,
    #[serde(default)]
    pub shift_template_id: Option<Uuid>,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(default)]
    pub is_open: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeShiftOffDayExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub work_date: Date,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeDatedShiftExport {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub work_date: Date,
    pub is_active: bool,
    pub is_open: bool,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub grace_minutes: i32,
    #[serde(default)]
    pub shift_template_id: Option<Uuid>,
    #[serde(default)]
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct HolidayExceptionExport {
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
    #[serde(default)]
    pub created_by: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct MeritItemExport {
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

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct MeritEntryExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub item_id: Uuid,
    pub occurred_on: Date,
    pub quantity: i32,
    pub points_applied: i32,
    pub note: Option<String>,
    #[serde(default)]
    pub recorded_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CompanyNetworkExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub label: String,
    pub network: String,
    pub prefix_len: i16,
    pub is_active: bool,
    #[serde(default)]
    pub approved_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub approved_at: OffsetDateTime,
    pub learned_from_observation: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserGroupExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(default)]
    pub updated_by: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserGroupPermissionExport {
    pub group_id: Uuid,
    pub permission: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub granted_at: OffsetDateTime,
    #[serde(default)]
    pub granted_by: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollGroupExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub cutoff_day: i32,
    pub payment_day: i32,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_number: String,
    pub full_name: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub date_of_birth: Option<Date>,
    pub gender: Option<String>,
    pub nationality: Option<String>,
    pub race: Option<String>,
    pub residency_status: String,
    pub marital_status: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub department: Option<String>,
    pub designation: Option<String>,
    pub cost_centre: Option<String>,
    pub branch: Option<String>,
    pub employment_type: String,
    pub date_joined: Date,
    pub probation_start: Option<Date>,
    pub probation_end: Option<Date>,
    pub confirmation_date: Option<Date>,
    pub date_resigned: Option<Date>,
    pub resignation_reason: Option<String>,
    pub basic_salary: i64,
    pub hourly_rate: Option<i64>,
    pub daily_rate: Option<i64>,
    pub bank_name: Option<String>,
    pub bank_account_number: Option<String>,
    pub bank_account_type: Option<String>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub eis_number: Option<String>,
    pub working_spouse: Option<bool>,
    pub num_children: Option<i32>,
    pub epf_category: Option<String>,
    #[serde(default)]
    pub lindung_24h_opted_out: Option<bool>,
    #[serde(default)]
    pub socso_prior_contributor: Option<bool>,
    #[serde(default)]
    pub eis_prior_contributor: Option<bool>,
    #[serde(default = "default_true")]
    pub is_tax_resident: bool,
    #[serde(default)]
    pub is_disabled: Option<bool>,
    #[serde(default)]
    pub spouse_disabled: Option<bool>,
    #[serde(default)]
    pub num_disabled_children: Option<i32>,
    #[serde(default)]
    pub num_children_18_plus_edu: Option<i32>,
    #[serde(default)]
    pub bik_monthly_sen: Option<i64>,
    #[serde(default)]
    pub vola_monthly_sen: Option<i64>,
    pub is_muslim: Option<bool>,
    pub zakat_eligible: Option<bool>,
    pub zakat_monthly_amount: Option<i64>,
    pub ptptn_monthly_amount: Option<i64>,
    pub tabung_haji_amount: Option<i64>,
    pub hrdf_contribution: Option<bool>,
    pub payroll_group_id: Option<Uuid>,
    pub salary_group: Option<String>,
    pub is_active: Option<bool>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub deleted_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    /// Absent on backups taken before archive existed.
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub archived_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub manager_id: Option<Uuid>,
    #[serde(default)]
    pub attendance_device_enrolled_once: bool,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeAllowanceExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    #[serde(default)]
    pub pay_component_id: Option<Uuid>,
    pub category: String,
    pub name: String,
    pub description: Option<String>,
    pub amount: i64,
    pub is_taxable: Option<bool>,
    pub is_recurring: Option<bool>,
    pub effective_from: Date,
    pub effective_to: Option<Date>,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct SalaryHistoryExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub old_salary: i64,
    pub new_salary: i64,
    pub effective_date: Date,
    pub reason: Option<String>,
    /// `#[serde(default)]` keeps backups written before migration 1025
    /// importable — their rows restore with the `adjustment` column default.
    #[serde(default)]
    pub change_type: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub approved_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub approved_at: Option<OffsetDateTime>,
    #[serde(default = "default_approved")]
    pub approval_status: String,
    #[serde(default)]
    pub rejected_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub rejected_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Tp3RecordExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub tax_year: i32,
    pub previous_employer_name: Option<String>,
    pub previous_income_ytd: i64,
    pub previous_epf_ytd: i64,
    pub previous_pcb_ytd: i64,
    pub previous_socso_ytd: i64,
    pub previous_zakat_ytd: i64,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct LeaveTypeExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub default_days: rust_decimal::Decimal,
    pub is_paid: bool,
    pub is_active: bool,
    #[serde(default)]
    pub max_carry_forward: rust_decimal::Decimal,
    #[serde(default = "default_carry_forward_expiry_months")]
    pub carry_forward_expiry_months: i32,
    #[serde(default)]
    pub is_system: bool,
    #[serde(default = "default_count_mode")]
    pub count_mode: String,
    #[serde(default = "default_true")]
    pub prorate_mid_year: bool,
    #[serde(default)]
    pub requires_attachment: bool,
    #[serde(default)]
    pub tenure_tiers: Option<serde_json::Value>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct LeaveBalanceExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub leave_type_id: Uuid,
    pub year: i32,
    pub entitled_days: rust_decimal::Decimal,
    pub taken_days: rust_decimal::Decimal,
    pub pending_days: rust_decimal::Decimal,
    pub carried_forward: rust_decimal::Decimal,
    #[serde(default)]
    pub carry_forward_expires_at: Option<Date>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct LeaveRequestExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub leave_type_id: Uuid,
    pub start_date: Date,
    pub end_date: Date,
    pub days: rust_decimal::Decimal,
    #[serde(default)]
    pub half_day_session: Option<String>,
    #[serde(default)]
    pub year_allocations: Option<serde_json::Value>,
    pub reason: Option<String>,
    pub status: String,
    pub review_notes: Option<String>,
    pub attachment_url: Option<String>,
    pub attachment_name: Option<String>,
    #[serde(default = "default_one")]
    pub current_approval_level: i32,
    #[serde(default = "default_one")]
    pub required_approval_levels: i32,
    #[serde(default)]
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub level1_review_notes: Option<String>,
    #[serde(default)]
    pub escalate_role_snapshot: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ClaimExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub amount: i64,
    pub category: Option<String>,
    pub receipt_url: Option<String>,
    pub receipt_file_name: Option<String>,
    pub expense_date: Date,
    pub status: String,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub submitted_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub payroll_run_id: Option<Uuid>,
    pub review_notes: Option<String>,
    #[serde(default = "default_one")]
    pub current_approval_level: i32,
    #[serde(default = "default_one")]
    pub required_approval_levels: i32,
    #[serde(default)]
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub level1_review_notes: Option<String>,
    #[serde(default)]
    pub escalate_role_snapshot: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct OvertimeExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    pub ot_date: Date,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub start_time: Time,
    #[serde(with = "crate::core::datetime::serde_time")]
    pub end_time: Time,
    pub hours: rust_decimal::Decimal,
    pub ot_type: String,
    pub reason: Option<String>,
    pub status: String,
    #[serde(default)]
    pub payroll_run_id: Option<Uuid>,
    pub review_notes: Option<String>,
    #[serde(default = "default_one")]
    pub current_approval_level: i32,
    #[serde(default = "default_one")]
    pub required_approval_levels: i32,
    #[serde(default)]
    pub level1_reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub level1_reviewed_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub level1_review_notes: Option<String>,
    #[serde(default)]
    pub escalate_role_snapshot: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollRunExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub payroll_group_id: Uuid,
    pub period_year: i32,
    pub period_month: i32,
    pub period_start: Date,
    pub period_end: Date,
    pub pay_date: Date,
    pub status: String,
    pub total_gross: i64,
    pub total_net: i64,
    pub total_employer_cost: i64,
    pub total_epf_employee: i64,
    pub total_epf_employer: i64,
    pub total_socso_employee: i64,
    pub total_socso_employer: i64,
    pub total_eis_employee: i64,
    pub total_eis_employer: i64,
    pub total_pcb: i64,
    pub total_zakat: i64,
    pub employee_count: i32,
    pub version: i32,
    pub notes: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub cancelled_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub cancel_reason: Option<String>,
    #[serde(default)]
    pub calculation_snapshot: Option<serde_json::Value>,
    #[serde(default)]
    pub tax_year: Option<i32>,
    #[serde(default)]
    pub contribution_year: Option<i32>,
    #[serde(default)]
    pub contribution_month: Option<i32>,
    #[serde(default)]
    pub total_lindung_24h_employee: i64,
    #[serde(default)]
    pub total_cp38: i64,
    #[serde(default)]
    pub run_type: Option<String>,
    #[serde(default)]
    pub run_sequence: Option<i32>,
    #[serde(default)]
    pub employee_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    pub calculation_mode: Option<String>,
    #[serde(default)]
    pub external_source_system: Option<String>,
    #[serde(default)]
    pub external_source_sha256: Option<String>,
    #[serde(default)]
    pub external_review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollItemExport {
    pub id: Uuid,
    pub payroll_run_id: Uuid,
    pub employee_id: Uuid,
    pub basic_salary: i64,
    pub gross_salary: i64,
    #[serde(default)]
    pub taxable_gross: Option<i64>,
    pub total_allowances: i64,
    pub total_overtime: i64,
    pub total_bonus: i64,
    pub total_commission: i64,
    pub total_claims: i64,
    pub epf_employee: i64,
    pub epf_employer: i64,
    pub socso_employee: i64,
    pub socso_employer: i64,
    pub eis_employee: i64,
    pub eis_employer: i64,
    #[serde(default)]
    pub lindung_24h_employee: i64,
    pub pcb_amount: i64,
    #[serde(default)]
    pub cp38_amount: i64,
    pub zakat_amount: i64,
    pub ptptn_amount: i64,
    pub tabung_haji_amount: i64,
    pub total_loan_deductions: i64,
    pub total_other_deductions: i64,
    pub unpaid_leave_deduction: i64,
    pub unpaid_leave_days: rust_decimal::Decimal,
    pub total_deductions: i64,
    pub net_salary: i64,
    pub employer_cost: i64,
    pub ytd_gross: i64,
    pub ytd_epf_employee: i64,
    pub ytd_pcb: i64,
    #[serde(default)]
    pub ytd_cp38: i64,
    pub ytd_socso_employee: i64,
    pub ytd_eis_employee: i64,
    #[serde(default)]
    pub ytd_lindung_24h_employee: i64,
    pub ytd_zakat: i64,
    pub ytd_net: i64,
    pub working_days: Option<i32>,
    pub days_worked: Option<rust_decimal::Decimal>,
    pub is_prorated: Option<bool>,
    #[serde(default)]
    pub epf_wage: Option<i64>,
    #[serde(default)]
    pub socso_wage: Option<i64>,
    #[serde(default)]
    pub eis_wage: Option<i64>,
    #[serde(default)]
    pub hrdf_wage: Option<i64>,
    #[serde(default)]
    pub hrdf_levy: Option<i64>,
    #[serde(default)]
    pub bank_name: Option<String>,
    #[serde(default)]
    pub bank_account_number: Option<String>,
    #[serde(default)]
    pub bank_account_type: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollItemDetailExport {
    pub id: Uuid,
    pub payroll_item_id: Uuid,
    #[serde(default)]
    pub pay_component_id: Option<Uuid>,
    pub category: String,
    pub item_type: String,
    pub description: String,
    pub amount: i64,
    pub is_taxable: Option<bool>,
    pub is_statutory: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollEntryExport {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub company_id: Uuid,
    #[serde(default)]
    pub pay_component_id: Option<Uuid>,
    pub period_year: i32,
    pub period_month: i32,
    pub category: String,
    pub item_type: String,
    pub description: Option<String>,
    pub amount: i64,
    pub quantity: Option<rust_decimal::Decimal>,
    pub rate: Option<i64>,
    pub is_taxable: Option<bool>,
    pub is_processed: Option<bool>,
    pub payroll_run_id: Option<Uuid>,
    #[serde(default)]
    pub overtime_application_id: Option<Uuid>,
    #[serde(default)]
    pub leave_request_id: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct DocumentCategoryExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub is_active: Option<bool>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct DocumentExport {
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
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct TeamExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub tag: String,
    pub is_active: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct TeamMemberExport {
    pub id: Uuid,
    pub team_id: Uuid,
    pub employee_id: Uuid,
    pub role: String,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub joined_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct HolidayExport {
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
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct WorkingDayConfigExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub day_of_week: i16,
    pub is_working_day: bool,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmailTemplateExport {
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
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CompanySettingExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub category: String,
    pub key: String,
    pub value: serde_json::Value,
    pub label: Option<String>,
    pub description: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CodeItemExport {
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
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayComponentExport {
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
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalRuleExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub entity_type: String,
    pub min_amount_sen: i64,
    pub min_days: rust_decimal::Decimal,
    pub required_levels: i32,
    pub escalate_role: Option<String>,
    pub is_active: bool,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalDelegationExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub delegator_user_id: Uuid,
    pub delegate_user_id: Uuid,
    pub scope: String,
    pub starts_at: Date,
    pub ends_at: Date,
    pub reason: Option<String>,
    pub is_active: bool,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct EmployeeChangeRequestExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub requested_by: Uuid,
    pub request_type: String,
    pub payload: serde_json::Value,
    pub reason: Option<String>,
    pub status: String,
    #[serde(default)]
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ShiftSwapExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub requester_employee_id: Uuid,
    pub target_employee_id: Uuid,
    pub requester_work_date: Date,
    pub target_work_date: Date,
    pub reason: Option<String>,
    pub status: String,
    #[serde(default)]
    pub peer_responded_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub peer_responded_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub reviewed_by: Option<Uuid>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub reviewed_at: Option<OffsetDateTime>,
    pub review_notes: Option<String>,
    #[serde(default)]
    pub created_by: Option<Uuid>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct AttendanceAnomalyDismissalExport {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_a_id: Uuid,
    pub employee_b_id: Uuid,
    pub reason: String,
    pub dismissed_by: Uuid,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub dismissed_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub expires_at: OffsetDateTime,
}
