use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::statutory::{CompanyStatutoryInfo, FormESummary, StatutoryRow};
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
