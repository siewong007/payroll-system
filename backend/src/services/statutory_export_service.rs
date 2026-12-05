use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::payroll::checked_round_sen;
use crate::models::statutory::{
    CompanyStatutoryInfo, FormESummary, HrdfEmployeeRow, HrdfSummaryReport, StatutoryRow,
};
use crate::repositories::company_settings;
use crate::repositories::reads::{ea_form as ea_reads, statutory as statutory_reads};
use crate::services::csv_helpers::{cp39_field, neutralize_formula, sen_to_plain_rm};

async fn get_statutory_data(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<(CompanyStatutoryInfo, Vec<StatutoryRow>)> {
    let company = statutory_reads::company_statutory_info(pool, company_id).await?;

    let rows = statutory_reads::statutory_rows(pool, company_id, year, month).await?;

    if rows.is_empty() {
        return Err(AppError::NotFound(
            "No approved or paid payroll found for this period".into(),
        ));
    }

    Ok((company, rows))
}

/// Every free-text column of these files is operator-entered — a name, an
/// agency reference — so all of them are formula-neutralised before they reach
/// the CSV writer. The writer still adds quoting where it is needed; the two are
/// orthogonal and compose.
fn text_field(value: &str) -> String {
    neutralize_formula(value)
}

fn ic_or_passport(row: &StatutoryRow) -> &str {
    row.ic_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            row.passport_number
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
}

pub async fn export_epf(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Employer EPF No",
        "Employee EPF No",
        "IC Number",
        "Employee Name",
        "Wages (RM)",
        "Employee Contribution (RM)",
        "Employer Contribution (RM)",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;

    let employer_epf = text_field(company.epf_number.as_deref().unwrap_or(""));
    for row in &rows {
        if row.epf_employee == 0 && row.epf_employer == 0 {
            continue;
        }
        let epf_wages = (row.gross_salary - row.total_overtime - row.unpaid_leave_deduction).max(0);
        wtr.write_record([
            employer_epf.clone(),
            text_field(row.epf_number.as_deref().unwrap_or("")),
            text_field(ic_or_passport(row)),
            text_field(&row.employee_name),
            sen_to_plain_rm(epf_wages),
            sen_to_plain_rm(row.epf_employee),
            sen_to_plain_rm(row.epf_employer),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))
}

pub async fn export_socso(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Employer SOCSO Code",
        "Employee SOCSO No",
        "IC Number",
        "Employee Name",
        "Wages (RM)",
        "Employee Contribution (RM)",
        "Employer Contribution (RM)",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;

    let employer_socso = text_field(company.socso_code.as_deref().unwrap_or(""));
    for row in &rows {
        if row.socso_employee == 0 && row.socso_employer == 0 {
            continue;
        }
        let wages = (row.gross_salary - row.unpaid_leave_deduction).max(0);
        wtr.write_record([
            employer_socso.clone(),
            text_field(row.socso_number.as_deref().unwrap_or("")),
            text_field(ic_or_passport(row)),
            text_field(&row.employee_name),
            sen_to_plain_rm(wages),
            sen_to_plain_rm(row.socso_employee),
            sen_to_plain_rm(row.socso_employer),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))
}

pub async fn export_eis(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Employer EIS Code",
        "Employee EIS No",
        "IC Number",
        "Employee Name",
        "Wages (RM)",
        "Employee Contribution (RM)",
        "Employer Contribution (RM)",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;

    let employer_eis = text_field(company.eis_code.as_deref().unwrap_or(""));
    for row in &rows {
        if row.eis_employee == 0 && row.eis_employer == 0 {
            continue;
        }
        let wages = (row.gross_salary - row.unpaid_leave_deduction).max(0);
        wtr.write_record([
            employer_eis.clone(),
            text_field(row.eis_number.as_deref().unwrap_or("")),
            text_field(ic_or_passport(row)),
            text_field(&row.employee_name),
            sen_to_plain_rm(wages),
            sen_to_plain_rm(row.eis_employee),
            sen_to_plain_rm(row.eis_employer),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))
}

pub async fn export_pcb_cp39(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let mut output = String::new();
    // CP39 is a pipe-delimited fixed-shape record built by interpolation, with
    // no escaping mechanism of its own: a `|` in a name yields seven fields and
    // a newline splits one employee across two records. Nothing validates the
    // file before the operator uploads it to LHDN, so every interpolated field
    // is sanitised here and a changed value is logged — a mangled name has to
    // stay traceable after submission.
    output.push_str(&format!(
        "H|{}|{:02}{}|{}\n",
        cp39_field(company.tax_number.as_deref().unwrap_or("")),
        month,
        year,
        cp39_field(&company.name)
    ));

    for row in &rows {
        if row.pcb_amount == 0 && row.cp38_amount == 0 {
            continue;
        }
        let name = cp39_field(&row.employee_name);
        if name != row.employee_name {
            tracing::warn!(
                original = %row.employee_name,
                sanitised = %name,
                "CP39 export: employee name contained a delimiter or control character"
            );
        }
        // D|Tax ID|IC Number|Employee Name|PCB Amount|CP38 Additional PCB
        output.push_str(&format!(
            "D|{}|{}|{}|{}|{}\n",
            cp39_field(row.tax_identification_number.as_deref().unwrap_or("")),
            cp39_field(ic_or_passport(row)),
            name,
            sen_to_plain_rm(row.pcb_amount),
            sen_to_plain_rm(row.cp38_amount),
        ));
    }

    Ok(output.into_bytes())
}

pub async fn export_lindung_24h(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Employer SOCSO Code",
        "IC / Passport",
        "Employee Name",
        "Wages (RM)",
        "LINDUNG 24 JAM Employee Contribution (RM)",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    let employer_socso = text_field(company.socso_code.as_deref().unwrap_or(""));
    for row in &rows {
        if row.lindung_24h_employee == 0 {
            continue;
        }
        let wages = (row.gross_salary - row.unpaid_leave_deduction).max(0);
        wtr.write_record([
            employer_socso.clone(),
            text_field(ic_or_passport(row)),
            text_field(&row.employee_name),
            sen_to_plain_rm(wages),
            sen_to_plain_rm(row.lindung_24h_employee),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))
}

pub async fn get_form_e_summary(
    pool: &PgPool,
    company_id: Uuid,
    tax_year: i32,
) -> AppResult<FormESummary> {
    let company = ea_reads::company_for_ea(pool, company_id).await?;
    let rows = statutory_reads::form_e_rows(pool, company_id, tax_year).await?;

    let mut total_gross_remuneration = 0i64;
    let mut total_epf_employee = 0i64;
    let mut total_pcb = 0i64;
    let mut total_cp38 = 0i64;
    let mut total_zakat = 0i64;
    for r in &rows {
        total_gross_remuneration = total_gross_remuneration
            .checked_add(r.gross_remuneration)
            .ok_or_else(|| AppError::Internal("Form E gross remuneration overflow".into()))?;
        total_epf_employee = total_epf_employee
            .checked_add(r.epf_employee)
            .ok_or_else(|| AppError::Internal("Form E EPF total overflow".into()))?;
        total_pcb = total_pcb
            .checked_add(r.pcb_amount)
            .ok_or_else(|| AppError::Internal("Form E PCB total overflow".into()))?;
        total_cp38 = total_cp38
            .checked_add(r.cp38_amount)
            .ok_or_else(|| AppError::Internal("Form E CP38 total overflow".into()))?;
        total_zakat = total_zakat
            .checked_add(r.zakat_amount)
            .ok_or_else(|| AppError::Internal("Form E zakat total overflow".into()))?;
    }

    Ok(FormESummary {
        tax_year,
        employer_name: company.name,
        employer_tax_number: company.tax_number,
        employer_registration_number: company.registration_number,
        total_employees: rows.len() as i32,
        total_gross_remuneration,
        total_epf_employee,
        total_pcb,
        total_cp38,
        total_zakat,
        rows,
    })
}

pub async fn export_cp8d(pool: &PgPool, company_id: Uuid, tax_year: i32) -> AppResult<Vec<u8>> {
    let summary = get_form_e_summary(pool, company_id, tax_year).await?;
    if summary.rows.is_empty() {
        return Err(AppError::NotFound(
            "No Form E / CP8D records found for this tax year".into(),
        ));
    }

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Tax Year",
        "Employer Name",
        "Employer Tax No",
        "Employee No",
        "Employee Name",
        "IC / Passport",
        "TIN",
        "Months Worked",
        "Gross Remuneration (RM)",
        "EPF Employee (RM)",
        "PCB / MTD (RM)",
        "CP38 (RM)",
        "Zakat (RM)",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    let employer_name = text_field(&summary.employer_name);
    let employer_tax = text_field(summary.employer_tax_number.as_deref().unwrap_or(""));
    let year_str = tax_year.to_string();

    for r in &summary.rows {
        let id_doc = r
            .ic_number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                r.passport_number
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("");
        wtr.write_record([
            year_str.as_str(),
            employer_name.as_str(),
            employer_tax.as_str(),
            &text_field(&r.employee_number),
            &text_field(&r.employee_name),
            &text_field(id_doc),
            &text_field(r.tax_identification_number.as_deref().unwrap_or("")),
            &r.months_worked.to_string(),
            &sen_to_plain_rm(r.gross_remuneration),
            &sen_to_plain_rm(r.epf_employee),
            &sen_to_plain_rm(r.pcb_amount),
            &sen_to_plain_rm(r.cp38_amount),
            &sen_to_plain_rm(r.zakat_amount),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))
}

fn parse_setting_bool(val: &serde_json::Value) -> Option<bool> {
    match val {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn parse_setting_decimal(val: &serde_json::Value) -> Option<Decimal> {
    match val {
        serde_json::Value::String(s) => s.trim().parse::<Decimal>().ok(),
        serde_json::Value::Number(n) => n.to_string().parse::<Decimal>().ok(),
        _ => None,
    }
}

async fn resolve_hrdf_policy(
    pool: &PgPool,
    company_id: Uuid,
) -> AppResult<(bool, Option<String>, Decimal)> {
    let (info, enabled_setting, rate_setting) = tokio::try_join!(
        statutory_reads::company_hrdf_info(pool, company_id),
        company_settings::get(pool, company_id, "statutory", "hrdf_enabled"),
        company_settings::get(pool, company_id, "statutory", "hrdf_rate"),
    )?;
    let setting_enabled = enabled_setting
        .as_ref()
        .and_then(|s| parse_setting_bool(&s.value))
        .unwrap_or(false);
    let enabled = info.hrdf_enabled.unwrap_or(false) || setting_enabled;
    let rate = rate_setting
        .as_ref()
        .and_then(|s| parse_setting_decimal(&s.value))
        .unwrap_or(Decimal::ONE)
        .clamp(Decimal::ZERO, Decimal::from(5));
    Ok((enabled, info.hrdf_number, rate))
}

fn build_hrdf_rows(
    wage_rows: Vec<statutory_reads::HrdfWageRow>,
    rate_percent: Decimal,
) -> AppResult<(Vec<HrdfEmployeeRow>, i64, i64)> {
    let hundred = Decimal::from(100);
    let mut employees = Vec::with_capacity(wage_rows.len());
    let mut total_liable_wages = 0i64;
    let mut total_levy = 0i64;

    for row in wage_rows {
        let liable_wages = (row.gross_salary - row.unpaid_leave_deduction).max(0);
        let levy_amount = if rate_percent > Decimal::ZERO && liable_wages > 0 {
            checked_round_sen(Decimal::from(liable_wages) * rate_percent / hundred)?
        } else {
            0
        };
        total_liable_wages = total_liable_wages.saturating_add(liable_wages);
        total_levy = total_levy.saturating_add(levy_amount);
        employees.push(HrdfEmployeeRow {
            employee_id: row.employee_id,
            employee_number: row.employee_number,
            employee_name: row.employee_name,
            ic_number: row.ic_number,
            liable_wages,
            levy_amount,
        });
    }

    Ok((employees, total_liable_wages, total_levy))
}

pub async fn get_hrdf_summary(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<HrdfSummaryReport> {
    let ((hrdf_enabled, hrdf_number, rate_percent), wage_rows) = tokio::try_join!(
        resolve_hrdf_policy(pool, company_id),
        statutory_reads::hrdf_liable_rows(pool, company_id, year, month),
    )?;
    let (employees, total_liable_wages, total_levy) = build_hrdf_rows(wage_rows, rate_percent)?;
    Ok(HrdfSummaryReport {
        year,
        month,
        hrdf_enabled,
        hrdf_number,
        rate_percent,
        eligible_employee_count: employees.len(),
        total_liable_wages,
        total_levy,
        employees,
    })
}

pub async fn export_hrdf(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    let report = get_hrdf_summary(pool, company_id, year, month).await?;
    if report.employees.is_empty() {
        return Err(AppError::NotFound(
            "No HRD Corp liable payroll records found for this period".into(),
        ));
    }

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Employer HRDF No",
        "Employee No",
        "IC Number",
        "Employee Name",
        "Liable Wages (RM)",
        "Levy Rate (%)",
        "HRDF Levy (RM)",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    let employer_no = text_field(report.hrdf_number.as_deref().unwrap_or(""));
    let rate_str = report.rate_percent.normalize().to_string();

    for emp in &report.employees {
        wtr.write_record([
            employer_no.as_str(),
            &text_field(&emp.employee_number),
            &text_field(emp.ic_number.as_deref().unwrap_or("")),
            &text_field(&emp.employee_name),
            &sen_to_plain_rm(emp.liable_wages),
            rate_str.as_str(),
            &sen_to_plain_rm(emp.levy_amount),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    }

    wtr.into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))
}

/// Computes total HRD Corp levy in sen for a single payroll run when HRDF is enabled.
pub async fn run_hrdf_levy_total(pool: &PgPool, company_id: Uuid, run_id: Uuid) -> AppResult<i64> {
    let ((enabled, _, rate_percent), wage_rows) = tokio::try_join!(
        resolve_hrdf_policy(pool, company_id),
        statutory_reads::hrdf_liable_rows_for_run(pool, run_id),
    )?;
    if !enabled {
        return Ok(0);
    }
    let (_, _, total_levy) = build_hrdf_rows(wage_rows, rate_percent)?;
    Ok(total_levy)
}
