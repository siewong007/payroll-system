use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

/// An approved, not-yet-paid overtime application a run will pay.
#[derive(Debug, Clone)]
pub struct PayableOvertime {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub ot_type: String,
    pub hours: Decimal,
    pub ot_date: NaiveDate,
}

/// An approved, not-yet-paid claim a run will reimburse.
///
/// Selection is carry-forward (`expense_date <= period_end` AND
/// `payroll_run_id IS NULL`) rather than period-bounded, so a claim approved
/// after its own expense month closed is swept by the next run instead of
/// falling into a hole no run's window covers.
#[derive(Debug, Clone)]
pub struct PayableClaim {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub title: String,
    pub amount: i64,
    pub expense_date: NaiveDate,
}

#[derive(Debug)]
pub struct OrphanedEntryEmployee {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub entry_count: i64,
    pub total_amount: i64,
}

/// Closed attendance records in the period whose derived overtime was left
/// unrated, or predates the ceiling and still exceeds it.
///
/// Unrated hours are excluded from pay by construction (`SUM` skips NULL), so
/// the only way an employee learns a forgotten check-out cost them is if the
/// preview says so before the run commits.
#[derive(Debug)]
pub struct EmployeeUnratedOvertime {
    pub employee_id: Uuid,
    pub employee_number: String,
    pub employee_name: String,
    pub record_count: i64,
    pub max_hours_worked: Option<Decimal>,
}

/// A dry run of `process_payroll` — the same calculation, nothing written.
///
/// Processing used to be all-or-nothing and opaque: the operator picked a group
/// and a period and either got a committed run or a single error about the first
/// employee that failed, with no way to see who was included or what they would
/// be paid. Every employee is computed here, so all problems surface together.
#[derive(Debug, Serialize)]
pub struct PayrollPreview {
    pub payroll_group_id: Uuid,
    pub period_year: i32,
    pub period_month: i32,
    pub tax_year: i32,
    pub contribution_year: i32,
    pub contribution_month: i32,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub pay_date: NaiveDate,

    pub employee_count: i32,
    pub payable_count: i32,
    pub total_gross: i64,
    pub total_net: i64,
    pub total_employer_cost: i64,
    pub total_epf_employee: i64,
    pub total_epf_employer: i64,
    pub total_socso_employee: i64,
    pub total_socso_employer: i64,
    pub total_eis_employee: i64,
    pub total_eis_employer: i64,
    pub total_lindung_24h_employee: i64,
    pub total_pcb: i64,
    pub total_cp38: i64,
    pub total_zakat: i64,

    /// Whether `process_payroll` would succeed as things stand.
    pub can_process: bool,
    /// Problems that stop the run.
    pub blocking: Vec<PayrollDiagnostic>,
    /// Problems worth reviewing that do not stop the run.
    pub warnings: Vec<PayrollDiagnostic>,
    pub employees: Vec<PayrollPreviewEmployee>,
}

#[derive(Debug, Serialize)]
pub struct PayrollDiagnostic {
    /// Stable machine-readable identifier, so the UI can group or link without
    /// matching on prose.
    pub code: String,
    pub message: String,
    /// Structured interpolation payload for a localized rendering of `code`
    /// (period strings, counts, sen totals, ...), so a localized client does
    /// not have to parse `message` to recompose the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<std::collections::BTreeMap<String, String>>,
    pub employee_id: Option<Uuid>,
    pub employee_number: Option<String>,
    pub employee_name: Option<String>,
}

impl PayrollDiagnostic {
    pub fn run(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            params: None,
            employee_id: None,
            employee_number: None,
            employee_name: None,
        }
    }

    pub fn for_employee(
        code: &str,
        message: impl Into<String>,
        employee_id: Uuid,
        employee_number: impl Into<String>,
        employee_name: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            params: None,
            employee_id: Some(employee_id),
            employee_number: Some(employee_number.into()),
            employee_name: Some(employee_name.into()),
        }
    }

    pub fn with_params(mut self, params: &[(&str, String)]) -> Self {
        self.params = Some(
            params
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.clone()))
                .collect(),
        );
        self
    }
}

#[derive(Debug, Serialize)]
pub struct PayrollPreviewEmployee {
    pub employee_id: Uuid,
    pub employee_name: String,
    pub employee_number: String,
    pub basic_salary: i64,
    pub total_allowances: i64,
    pub total_overtime: i64,
    pub total_claims: i64,
    pub gross_salary: i64,
    pub epf_employee: i64,
    pub socso_employee: i64,
    pub eis_employee: i64,
    pub lindung_24h_employee: i64,
    pub pcb_amount: i64,
    pub cp38_amount: i64,
    pub total_deductions: i64,
    pub net_salary: i64,
    pub employer_cost: i64,
    pub working_days: i32,
    pub days_worked: i64,
    pub is_prorated: bool,
    /// Why this employee could not be computed, if they could not be. The
    /// remaining figures are zero when set.
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PayrollItemSummary {
    pub employee_id: Uuid,
    pub employee_name: String,
    pub employee_number: String,
    pub basic_salary: i64,
    pub total_allowances: i64,
    pub total_overtime: i64,
    pub total_claims: i64,
    pub gross_salary: i64,
    pub total_deductions: i64,
    pub net_salary: i64,
    pub epf_employee: i64,
    pub socso_employee: i64,
    pub eis_employee: i64,
    pub lindung_24h_employee: i64,
    pub pcb_amount: i64,
    pub cp38_amount: i64,
}
