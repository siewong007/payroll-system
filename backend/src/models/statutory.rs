use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use validator::Validate;

/// One row of the effective-dated EPF Third Schedule.
///
/// The band rows below back `services::statutory_tables`, which loads every
/// applicable band once per payroll run instead of issuing one wage lookup per
/// employee. `effective_from` is carried because band selection is
/// newest-schedule-wins, exactly as the per-wage SQL lookups resolve it.
#[derive(Debug, Clone)]
pub struct EpfBand {
    pub category: String,
    pub wage_from: i64,
    pub wage_to: i64,
    pub employee_contribution: i64,
    pub employer_contribution: i64,
    pub effective_from: Date,
}

#[derive(Debug, Clone)]
pub struct SocsoBand {
    pub wage_from: i64,
    pub wage_to: i64,
    pub first_cat_employee: i64,
    pub first_cat_employer: i64,
    pub second_cat_employer: i64,
    pub effective_from: Date,
}

#[derive(Debug, Clone)]
pub struct EisBand {
    pub wage_from: i64,
    pub wage_to: i64,
    pub employee_contribution: i64,
    pub employer_contribution: i64,
    pub effective_from: Date,
}

#[derive(Debug, Clone)]
pub struct Lindung24hBand {
    pub wage_from: i64,
    pub wage_to: i64,
    pub employee_contribution: i64,
    pub effective_from: Date,
}

/// A verified rule set covering the run's effective date, recorded on the run so
/// the figures stay explainable after the rule tables change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedRuleSet {
    pub rule_code: String,
    pub rule_set_id: Uuid,
    pub dataset_key: String,
    pub source_version: Option<String>,
    pub source_sha256: Option<String>,
    pub effective_from: Date,
    pub effective_to: Option<Date>,
}

#[derive(Debug, Clone)]
pub struct PcbBracketLookup {
    pub chargeable_income_from: i64,
    pub chargeable_income_to: i64,
    pub tax_rate_percent: rust_decimal::Decimal,
    pub cumulative_tax: i64,
}

#[derive(Debug, Clone)]
pub struct EpfContribution {
    pub employee: i64,
    pub employer: i64,
    /// The Third-Schedule part these figures came from — derived from age and
    /// residency unless the employee record carries an explicit override.
    /// Returned rather than assumed so a run can record what it actually applied
    /// and the preview can flag an override that disagrees with the derivation.
    pub category: String,
}

#[derive(Debug, Clone)]
pub struct EisContribution {
    pub employee: i64,
    pub employer: i64,
}

#[derive(Debug, Clone)]
pub struct Lindung24hContribution {
    pub employee: i64,
}

#[derive(Debug, Clone)]
pub struct SocsoContribution {
    pub employee: i64,
    pub employer: i64,
    pub category: SocsoCategory,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SocsoCategory {
    FirstCategory,
    SecondCategory,
    Exempt,
}

#[derive(Debug, Clone)]
pub struct PcbInput {
    /// This month's *normal* remuneration — the part that recurs and is
    /// therefore meaningful to annualise. Deliberately not named `monthly_gross`
    /// any more: the field's contract changed, and a silent semantic change on
    /// an unchanged name is how the annualised-bonus defect would come back.
    pub monthly_normal_remuneration: i64,
    pub epf_employee_monthly: i64,
    pub socso_employee_monthly: i64,
    pub eis_employee_monthly: i64,
    pub zakat_monthly: i64,
    pub marital_status: String,
    pub working_spouse: bool,
    pub num_children: i32,
    pub months_worked: i32,
    pub ytd_gross: i64,
    pub ytd_pcb: i64,
    pub ytd_epf: i64,
    pub ytd_socso: i64,
    pub ytd_eis: i64,
    pub ytd_zakat: i64,
    /// Optional TP1 individual deduction claims declared during the tax year.
    pub tp1_relief_ytd: i64,
    /// This month's *additional* remuneration (bonus, commission), taxed by the
    /// Schedule 2 differential rather than annualised.
    ///
    /// There is no companion `is_bonus_month` flag: it was a boolean whose only
    /// two writers both said `false`, so the Schedule 2 path was unreachable and
    /// the guard read as a feature rather than as the trap it was. `> 0` is the
    /// same question with nothing to get out of step with.
    pub bonus_amount: i64,
    pub is_tax_resident: bool,
    pub is_disabled: bool,
    pub spouse_disabled: bool,
    pub num_disabled_children: i32,
    pub num_children_18_plus_edu: i32,
    pub bik_monthly: i64,
    pub vola_monthly: i64,
    pub epf_additional_monthly: i64,
}

#[derive(Debug, sqlx::FromRow)]
pub struct StatutoryRow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub residency_status: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub tax_identification_number: Option<String>,
    pub epf_number: Option<String>,
    pub socso_number: Option<String>,
    pub eis_number: Option<String>,
    pub gross_salary: i64,
    pub total_overtime: i64,
    pub unpaid_leave_deduction: i64,
    pub epf_wage: Option<i64>,
    pub socso_wage: Option<i64>,
    pub eis_wage: Option<i64>,
    pub hrdf_wage: Option<i64>,
    pub hrdf_levy: i64,
    pub epf_employee: i64,
    pub epf_employer: i64,
    pub socso_employee: i64,
    pub socso_employer: i64,
    pub eis_employee: i64,
    pub eis_employer: i64,
    pub lindung_24h_employee: i64,
    pub pcb_amount: i64,
    pub cp38_amount: i64,
}

#[derive(Debug, Clone)]
pub struct StatutoryExportFile {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub filename: String,
    pub format: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatutoryPreflightIssue {
    pub severity: String,
    pub agency: String,
    pub code: String,
    pub employee_id: Option<Uuid>,
    pub employee_number: Option<String>,
    pub employee_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatutoryPreflightReport {
    pub year: i32,
    pub month: i32,
    pub employee_count: usize,
    pub ready: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub issues: Vec<StatutoryPreflightIssue>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct CompanyStatutoryInfo {
    pub name: String,
    pub epf_number: Option<String>,
    pub socso_code: Option<String>,
    pub eis_code: Option<String>,
    pub tax_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FormERow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub ic_number: Option<String>,
    pub passport_number: Option<String>,
    pub tax_identification_number: Option<String>,
    pub gross_remuneration: i64,
    pub epf_employee: i64,
    pub pcb_amount: i64,
    pub cp38_amount: i64,
    pub zakat_amount: i64,
    pub months_worked: i32,
}

#[derive(Debug, Serialize)]
pub struct FormESummary {
    pub tax_year: i32,
    pub employer_name: String,
    pub employer_tax_number: Option<String>,
    pub employer_registration_number: Option<String>,
    pub total_employees: i32,
    pub total_gross_remuneration: i64,
    pub total_epf_employee: i64,
    pub total_pcb: i64,
    pub total_cp38: i64,
    pub total_zakat: i64,
    pub rows: Vec<FormERow>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StatutoryRuleSetSummary {
    pub id: Uuid,
    pub dataset_key: String,
    pub rule_code: String,
    pub effective_from: Date,
    pub effective_to: Option<Date>,
    pub status: String,
    pub source_url: Option<String>,
    pub source_version: Option<String>,
    pub source_sha256: Option<String>,
    pub verification_notes: Option<String>,
    #[serde(default, with = "crate::core::datetime::serde_rfc3339::option")]
    pub verified_at: Option<OffsetDateTime>,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "crate::core::datetime::serde_rfc3339")]
    pub updated_at: OffsetDateTime,
    pub row_count: i64,
    pub relief_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatutoryCoverageCheck {
    pub effective_date: Date,
    pub required_domains: Vec<String>,
    pub missing_domains: Vec<String>,
    pub verified_rule_sets: Vec<VerifiedRuleSet>,
    pub pcb_calculator_enabled: bool,
    pub automatic_payroll_ready: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatutoryGovernanceOverview {
    pub pcb_calculator_status: String,
    pub coverage_today: StatutoryCoverageCheck,
    pub coverage_next_year: StatutoryCoverageCheck,
    pub rule_sets: Vec<StatutoryRuleSetSummary>,
}

#[derive(Debug, Deserialize)]
pub struct StatutoryGovernanceQuery {
    pub date: Option<Date>,
}

#[derive(Deserialize, Validate)]
pub struct CloneStatutoryRuleSetRequest {
    pub source_rule_set_id: Uuid,
    #[validate(length(min = 3, max = 80, message = "dataset_key must be 3-80 characters"))]
    pub dataset_key: String,
    pub effective_from: Date,
    pub effective_to: Date,
    pub source_url: Option<String>,
    pub source_version: Option<String>,
    pub source_sha256: Option<String>,
    pub verification_notes: Option<String>,
    pub actor_password: Option<String>,
    pub actor_totp_code: Option<String>,
}

impl std::fmt::Debug for CloneStatutoryRuleSetRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloneStatutoryRuleSetRequest")
            .field("source_rule_set_id", &self.source_rule_set_id)
            .field("dataset_key", &self.dataset_key)
            .field("effective_from", &self.effective_from)
            .field("effective_to", &self.effective_to)
            .field("source_url", &self.source_url)
            .field("source_version", &self.source_version)
            .field("source_sha256", &self.source_sha256)
            .field("actor_password", &"***")
            .field("actor_totp_code", &"***")
            .finish()
    }
}

#[derive(Deserialize, Validate)]
pub struct VerifyStatutoryRuleSetRequest {
    pub effective_to: Date,
    #[validate(length(min = 1, max = 500, message = "source_url is required"))]
    pub source_url: String,
    #[validate(length(min = 1, max = 100, message = "source_version is required"))]
    pub source_version: String,
    #[validate(length(
        min = 64,
        max = 64,
        message = "source_sha256 must be 64 hex characters"
    ))]
    pub source_sha256: String,
    #[validate(length(min = 1, max = 2000, message = "verification_notes is required"))]
    pub verification_notes: String,
    pub actor_password: Option<String>,
    pub actor_totp_code: Option<String>,
}

impl std::fmt::Debug for VerifyStatutoryRuleSetRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VerifyStatutoryRuleSetRequest")
            .field("effective_to", &self.effective_to)
            .field("source_url", &self.source_url)
            .field("source_version", &self.source_version)
            .field("source_sha256", &self.source_sha256)
            .field("actor_password", &"***")
            .field("actor_totp_code", &"***")
            .finish()
    }
}

#[derive(Deserialize, Validate)]
pub struct RetireStatutoryRuleSetRequest {
    #[validate(length(max = 500, message = "reason must be at most 500 characters"))]
    pub reason: Option<String>,
    pub actor_password: Option<String>,
    pub actor_totp_code: Option<String>,
}

impl std::fmt::Debug for RetireStatutoryRuleSetRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetireStatutoryRuleSetRequest")
            .field("reason", &self.reason)
            .field("actor_password", &"***")
            .field("actor_totp_code", &"***")
            .finish()
    }
}

#[derive(Deserialize, Validate)]
pub struct SetPcbGateRequest {
    pub enabled: bool,
    #[validate(length(
        max = 1000,
        message = "confirmation_note must be at most 1000 characters"
    ))]
    pub confirmation_note: Option<String>,
    pub actor_password: Option<String>,
    pub actor_totp_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct HrdfEmployeeRow {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub ic_number: Option<String>,
    pub liable_wages: i64,
    pub levy_amount: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HrdfSummaryReport {
    pub year: i32,
    pub month: i32,
    pub hrdf_enabled: bool,
    pub hrdf_number: Option<String>,
    pub rate_percent: rust_decimal::Decimal,
    pub eligible_employee_count: usize,
    pub total_liable_wages: i64,
    pub total_levy: i64,
    pub employees: Vec<HrdfEmployeeRow>,
}

impl std::fmt::Debug for SetPcbGateRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetPcbGateRequest")
            .field("enabled", &self.enabled)
            .field("confirmation_note", &self.confirmation_note)
            .field("actor_password", &"***")
            .field("actor_totp_code", &"***")
            .finish()
    }
}
