use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::payroll::checked_round_sen;
use crate::models::statutory::{
    CompanyStatutoryInfo, FormESummary, HrdfEmployeeRow, HrdfSummaryReport, StatutoryExportFile,
    StatutoryPreflightIssue, StatutoryPreflightReport, StatutoryRow,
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

fn persisted_or_epf_wage(row: &StatutoryRow) -> i64 {
    row.epf_wage.unwrap_or_else(|| {
        (row.gross_salary - row.total_overtime - row.unpaid_leave_deduction).max(0)
    })
}

fn persisted_or_socso_wage(row: &StatutoryRow) -> i64 {
    row.socso_wage
        .unwrap_or_else(|| (row.gross_salary - row.unpaid_leave_deduction).max(0))
}

fn persisted_or_eis_wage(row: &StatutoryRow) -> i64 {
    row.eis_wage
        .unwrap_or_else(|| (row.gross_salary - row.unpaid_leave_deduction).max(0))
}

fn normalize_export_format(format: Option<&str>, default: &str) -> String {
    format
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
        .to_ascii_lowercase()
}

pub async fn export_epf(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    Ok(export_epf_with_format(pool, company_id, year, month, None)
        .await?
        .bytes)
}

pub async fn export_epf_with_format(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
    format: Option<&str>,
) -> AppResult<StatutoryExportFile> {
    let fmt = normalize_export_format(format, "csv");
    if !matches!(fmt.as_str(), "csv" | "iakaun") {
        return Err(AppError::BadRequest("Unsupported export format".into()));
    }
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let mut wtr = csv::Writer::from_writer(Vec::new());
    if fmt == "iakaun" {
        wtr.write_record([
            "Employer EPF No",
            "Contribution Month",
            "Member No",
            "IC / Passport",
            "Member Name",
            "Wages (RM)",
            "Employer Share (RM)",
            "Employee Share (RM)",
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    } else {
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
    }

    let employer_epf = text_field(company.epf_number.as_deref().unwrap_or(""));
    let period_mm_yyyy = format!("{month:02}/{year}");
    for row in &rows {
        if row.epf_employee == 0 && row.epf_employer == 0 {
            continue;
        }
        let epf_wages = persisted_or_epf_wage(row);
        if fmt == "iakaun" {
            wtr.write_record([
                employer_epf.as_str(),
                period_mm_yyyy.as_str(),
                &text_field(row.epf_number.as_deref().unwrap_or("")),
                &text_field(ic_or_passport(row)),
                &text_field(&row.employee_name),
                &sen_to_plain_rm(epf_wages),
                &sen_to_plain_rm(row.epf_employer),
                &sen_to_plain_rm(row.epf_employee),
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
        } else {
            wtr.write_record([
                employer_epf.as_str(),
                &text_field(row.epf_number.as_deref().unwrap_or("")),
                &text_field(ic_or_passport(row)),
                &text_field(&row.employee_name),
                &sen_to_plain_rm(epf_wages),
                &sen_to_plain_rm(row.epf_employee),
                &sen_to_plain_rm(row.epf_employer),
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
        }
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    let filename = if fmt == "iakaun" {
        format!("EPF_iAkaun_{year}_{month:02}.csv")
    } else {
        format!("EPF_Export_{year}_{month:02}.csv")
    };
    Ok(StatutoryExportFile {
        bytes,
        content_type: "text/csv; charset=utf-8",
        filename,
        format: fmt,
    })
}

pub async fn export_socso(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    Ok(
        export_socso_with_format(pool, company_id, year, month, None)
            .await?
            .bytes,
    )
}

pub async fn export_socso_with_format(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
    format: Option<&str>,
) -> AppResult<StatutoryExportFile> {
    let fmt = normalize_export_format(format, "csv");
    if !matches!(fmt.as_str(), "csv" | "assist") {
        return Err(AppError::BadRequest("Unsupported export format".into()));
    }
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    let employer_socso = cp39_field(company.socso_code.as_deref().unwrap_or(""));
    if fmt == "assist" {
        let mut out = String::new();
        out.push_str(&format!(
            "H|{}|{:02}{}|SOCSO_BORANG_8A\n",
            employer_socso, month, year
        ));
        for row in &rows {
            if row.socso_employee == 0 && row.socso_employer == 0 {
                continue;
            }
            let wages = persisted_or_socso_wage(row);
            out.push_str(&format!(
                "D|{}|{}|{}|{}|{}|{}|{}\n",
                employer_socso,
                cp39_field(row.socso_number.as_deref().unwrap_or("")),
                cp39_field(ic_or_passport(row)),
                cp39_field(&row.employee_name),
                sen_to_plain_rm(wages),
                sen_to_plain_rm(row.socso_employee),
                sen_to_plain_rm(row.socso_employer),
            ));
        }
        return Ok(StatutoryExportFile {
            bytes: out.into_bytes(),
            content_type: "text/plain; charset=utf-8",
            filename: format!("SOCSO_ASSIST_{year}_{month:02}.txt"),
            format: fmt,
        });
    }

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

    let employer_socso_csv = text_field(company.socso_code.as_deref().unwrap_or(""));
    for row in &rows {
        if row.socso_employee == 0 && row.socso_employer == 0 {
            continue;
        }
        let wages = persisted_or_socso_wage(row);
        wtr.write_record([
            employer_socso_csv.clone(),
            text_field(row.socso_number.as_deref().unwrap_or("")),
            text_field(ic_or_passport(row)),
            text_field(&row.employee_name),
            sen_to_plain_rm(wages),
            sen_to_plain_rm(row.socso_employee),
            sen_to_plain_rm(row.socso_employer),
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    Ok(StatutoryExportFile {
        bytes,
        content_type: "text/csv; charset=utf-8",
        filename: format!("SOCSO_Export_{year}_{month:02}.csv"),
        format: fmt,
    })
}

pub async fn export_eis(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    Ok(export_eis_with_format(pool, company_id, year, month, None)
        .await?
        .bytes)
}

pub async fn export_eis_with_format(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
    format: Option<&str>,
) -> AppResult<StatutoryExportFile> {
    let fmt = normalize_export_format(format, "csv");
    if !matches!(fmt.as_str(), "csv" | "assist") {
        return Err(AppError::BadRequest("Unsupported export format".into()));
    }
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    if fmt == "assist" {
        let employer_eis = cp39_field(company.eis_code.as_deref().unwrap_or(""));
        let mut out = String::new();
        out.push_str(&format!(
            "H|{}|{:02}{}|EIS_ASSIST\n",
            employer_eis, month, year
        ));
        for row in &rows {
            if row.eis_employee == 0 && row.eis_employer == 0 {
                continue;
            }
            let wages = persisted_or_eis_wage(row);
            out.push_str(&format!(
                "D|{}|{}|{}|{}|{}|{}|{}\n",
                employer_eis,
                cp39_field(row.eis_number.as_deref().unwrap_or("")),
                cp39_field(ic_or_passport(row)),
                cp39_field(&row.employee_name),
                sen_to_plain_rm(wages),
                sen_to_plain_rm(row.eis_employee),
                sen_to_plain_rm(row.eis_employer),
            ));
        }
        return Ok(StatutoryExportFile {
            bytes: out.into_bytes(),
            content_type: "text/plain; charset=utf-8",
            filename: format!("EIS_ASSIST_{year}_{month:02}.txt"),
            format: fmt,
        });
    }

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
        let wages = persisted_or_eis_wage(row);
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

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {}", e)))?;
    Ok(StatutoryExportFile {
        bytes,
        content_type: "text/csv; charset=utf-8",
        filename: format!("EIS_Export_{year}_{month:02}.csv"),
        format: fmt,
    })
}

pub async fn export_pcb_cp39(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<Vec<u8>> {
    Ok(export_pcb_with_format(pool, company_id, year, month, None)
        .await?
        .bytes)
}

pub async fn export_pcb_with_format(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
    format: Option<&str>,
) -> AppResult<StatutoryExportFile> {
    let fmt = normalize_export_format(format, "cp39");
    if !matches!(fmt.as_str(), "cp39" | "ecp39" | "csv") {
        return Err(AppError::BadRequest("Unsupported export format".into()));
    }
    let (company, rows) = get_statutory_data(pool, company_id, year, month).await?;

    if fmt == "csv" {
        let mut wtr = csv::Writer::from_writer(Vec::new());
        wtr.write_record([
            "Employer TIN",
            "Employee No",
            "Employee TIN",
            "IC / Passport",
            "Employee Name",
            "MTD / PCB (RM)",
            "CP38 (RM)",
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
        let employer_tin = text_field(company.tax_number.as_deref().unwrap_or(""));
        for row in &rows {
            if row.pcb_amount == 0 && row.cp38_amount == 0 {
                continue;
            }
            wtr.write_record([
                employer_tin.as_str(),
                &text_field(&row.employee_number),
                &text_field(row.tax_identification_number.as_deref().unwrap_or("")),
                &text_field(ic_or_passport(row)),
                &text_field(&row.employee_name),
                &sen_to_plain_rm(row.pcb_amount),
                &sen_to_plain_rm(row.cp38_amount),
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
        }
        let bytes = wtr
            .into_inner()
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
        return Ok(StatutoryExportFile {
            bytes,
            content_type: "text/csv; charset=utf-8",
            filename: format!("PCB_CP39_{year}_{month:02}.csv"),
            format: fmt,
        });
    }

    let mut output = String::new();
    // CP39 / e-CP39 is a pipe-delimited fixed-shape record built by interpolation:
    // every interpolated field is sanitised via `cp39_field` so `|` or newlines
    // cannot split a record.
    let tax_no = cp39_field(company.tax_number.as_deref().unwrap_or(""));
    if fmt == "ecp39" {
        output.push_str(&format!(
            "H|E|{tax_no}|{year}{month:02}|{}\n",
            cp39_field(&company.name)
        ));
    } else {
        output.push_str(&format!(
            "H|{tax_no}|{:02}{}|{}\n",
            month,
            year,
            cp39_field(&company.name)
        ));
    }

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
        if fmt == "ecp39" {
            let new_ic = cp39_field(row.ic_number.as_deref().unwrap_or(""));
            let passport = cp39_field(row.passport_number.as_deref().unwrap_or(""));
            let country = if row.residency_status == "foreign_worker" || !passport.is_empty() {
                "INT"
            } else {
                "MYS"
            };
            // D|TIN|WifeCode|Name|OldIC|NewIC|Passport|Country|MTD|CP38
            output.push_str(&format!(
                "D|{}|0|{}||{}|{}|{}|{}|{}\n",
                cp39_field(row.tax_identification_number.as_deref().unwrap_or("")),
                name,
                new_ic,
                passport,
                country,
                sen_to_plain_rm(row.pcb_amount),
                sen_to_plain_rm(row.cp38_amount),
            ));
        } else {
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
    }

    let filename = if fmt == "ecp39" {
        format!("eCP39_PCB_{year}_{month:02}.txt")
    } else {
        format!("CP39_PCB_{year}_{month:02}.txt")
    };
    Ok(StatutoryExportFile {
        bytes: output.into_bytes(),
        content_type: "text/plain; charset=utf-8",
        filename,
        format: fmt,
    })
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
    Ok(export_cp8d_with_format(pool, company_id, tax_year, None)
        .await?
        .bytes)
}

pub async fn export_cp8d_with_format(
    pool: &PgPool,
    company_id: Uuid,
    tax_year: i32,
    format: Option<&str>,
) -> AppResult<StatutoryExportFile> {
    let fmt = normalize_export_format(format, "csv");
    if !matches!(fmt.as_str(), "csv" | "epraisi") {
        return Err(AppError::BadRequest("Unsupported export format".into()));
    }
    let summary = get_form_e_summary(pool, company_id, tax_year).await?;
    if summary.rows.is_empty() {
        return Err(AppError::NotFound(
            "No Form E / CP8D records found for this tax year".into(),
        ));
    }

    if fmt == "epraisi" {
        let mut out = String::new();
        out.push_str(&format!(
            "H|E|{}|{}|{}|{}\n",
            cp39_field(summary.employer_tax_number.as_deref().unwrap_or("")),
            tax_year,
            summary.total_employees,
            cp39_field(&summary.employer_name),
        ));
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
            out.push_str(&format!(
                "D|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
                cp39_field(&r.employee_number),
                cp39_field(&r.employee_name),
                cp39_field(id_doc),
                cp39_field(r.tax_identification_number.as_deref().unwrap_or("")),
                r.months_worked,
                sen_to_plain_rm(r.gross_remuneration),
                sen_to_plain_rm(r.epf_employee),
                sen_to_plain_rm(r.pcb_amount),
                sen_to_plain_rm(r.cp38_amount),
                sen_to_plain_rm(r.zakat_amount),
            ));
        }
        return Ok(StatutoryExportFile {
            bytes: out.into_bytes(),
            content_type: "text/plain; charset=utf-8",
            filename: format!("CP8D_ePraisi_{tax_year}.txt"),
            format: fmt,
        });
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

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    Ok(StatutoryExportFile {
        bytes,
        content_type: "text/csv; charset=utf-8",
        filename: format!("CP8D_FormE_{tax_year}.csv"),
        format: fmt,
    })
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
    let mut conn = pool.acquire().await?;
    resolve_hrdf_policy_on(&mut conn, company_id).await
}

pub(crate) async fn resolve_hrdf_policy_on(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
) -> AppResult<(bool, Option<String>, Decimal)> {
    let info = statutory_reads::company_hrdf_info(&mut *conn, company_id).await?;
    let enabled_setting =
        company_settings::get(&mut *conn, company_id, "statutory", "hrdf_enabled").await?;
    let rate_setting =
        company_settings::get(&mut *conn, company_id, "statutory", "hrdf_rate").await?;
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
        let (liable_wages, levy_amount) = if let Some(persisted_wage) = row.hrdf_wage {
            (persisted_wage.max(0), row.hrdf_levy.max(0))
        } else {
            let liable_wages = (row.gross_salary - row.unpaid_leave_deduction).max(0);
            let levy_amount = if rate_percent > Decimal::ZERO && liable_wages > 0 {
                checked_round_sen(Decimal::from(liable_wages) * rate_percent / hundred)?
            } else {
                0
            };
            (liable_wages, levy_amount)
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
    Ok(export_hrdf_with_format(pool, company_id, year, month, None)
        .await?
        .bytes)
}

pub async fn export_hrdf_with_format(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
    format: Option<&str>,
) -> AppResult<StatutoryExportFile> {
    let fmt = normalize_export_format(format, "csv");
    if !matches!(fmt.as_str(), "csv" | "etris") {
        return Err(AppError::BadRequest("Unsupported export format".into()));
    }
    let report = get_hrdf_summary(pool, company_id, year, month).await?;
    if !report.hrdf_enabled {
        return Err(AppError::BadRequest(
            "HRD Corp levy is not enabled for this company".into(),
        ));
    }
    if report.employees.is_empty() {
        return Err(AppError::NotFound(
            "No HRD Corp liable payroll records found for this period".into(),
        ));
    }

    let mut wtr = csv::Writer::from_writer(Vec::new());
    if fmt == "etris" {
        wtr.write_record([
            "Employer Code",
            "Contribution Period",
            "IC / MyKad",
            "Employee Name",
            "Total Wages (RM)",
            "Levy Rate (%)",
            "Levy Amount (RM)",
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    } else {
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
    }

    let employer_no = text_field(report.hrdf_number.as_deref().unwrap_or(""));
    let rate_str = report.rate_percent.normalize().to_string();
    let period_mm_yyyy = format!("{month:02}/{year}");

    for emp in &report.employees {
        if fmt == "etris" {
            wtr.write_record([
                employer_no.as_str(),
                period_mm_yyyy.as_str(),
                &text_field(emp.ic_number.as_deref().unwrap_or("")),
                &text_field(&emp.employee_name),
                &sen_to_plain_rm(emp.liable_wages),
                rate_str.as_str(),
                &sen_to_plain_rm(emp.levy_amount),
            ])
            .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
        } else {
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
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    Ok(StatutoryExportFile {
        bytes,
        content_type: "text/csv; charset=utf-8",
        filename: format!("HRDF_eTRiS_{year}_{month:02}.csv"),
        format: fmt,
    })
}

pub async fn statutory_preflight(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    month: i32,
) -> AppResult<StatutoryPreflightReport> {
    let ((hrdf_enabled, hrdf_number, _), company, rows) = tokio::try_join!(
        resolve_hrdf_policy(pool, company_id),
        statutory_reads::company_statutory_info(pool, company_id),
        statutory_reads::statutory_rows(pool, company_id, year, month),
    )?;

    let mut issues: Vec<StatutoryPreflightIssue> = Vec::new();
    let missing = |opt: &Option<String>| opt.as_deref().map(str::trim).unwrap_or("").is_empty();

    if rows.is_empty() {
        issues.push(StatutoryPreflightIssue {
            severity: "error".into(),
            agency: "GENERAL".into(),
            code: "no_committed_payroll".into(),
            employee_id: None,
            employee_number: None,
            employee_name: None,
            message: format!(
                "No approved or paid payroll runs found for contribution period {month:02}/{year}"
            ),
        });
    } else {
        let has_epf = rows
            .iter()
            .any(|r| r.epf_employee > 0 || r.epf_employer > 0);
        let has_socso = rows
            .iter()
            .any(|r| r.socso_employee > 0 || r.socso_employer > 0);
        let has_eis = rows
            .iter()
            .any(|r| r.eis_employee > 0 || r.eis_employer > 0);
        let has_pcb = rows.iter().any(|r| r.pcb_amount > 0 || r.cp38_amount > 0);

        if has_epf && missing(&company.epf_number) {
            issues.push(StatutoryPreflightIssue {
                severity: "error".into(),
                agency: "EPF".into(),
                code: "missing_employer_epf".into(),
                employee_id: None,
                employee_number: None,
                employee_name: None,
                message: "Company EPF Employer Reference No is missing in Company Settings".into(),
            });
        }
        if has_socso && missing(&company.socso_code) {
            issues.push(StatutoryPreflightIssue {
                severity: "error".into(),
                agency: "SOCSO".into(),
                code: "missing_employer_socso".into(),
                employee_id: None,
                employee_number: None,
                employee_name: None,
                message: "Company SOCSO Employer Code is missing in Company Settings".into(),
            });
        }
        if has_eis && missing(&company.eis_code) {
            issues.push(StatutoryPreflightIssue {
                severity: "error".into(),
                agency: "EIS".into(),
                code: "missing_employer_eis".into(),
                employee_id: None,
                employee_number: None,
                employee_name: None,
                message: "Company EIS Employer Code is missing in Company Settings".into(),
            });
        }
        if has_pcb && missing(&company.tax_number) {
            issues.push(StatutoryPreflightIssue {
                severity: "error".into(),
                agency: "LHDN".into(),
                code: "missing_employer_tin".into(),
                employee_id: None,
                employee_number: None,
                employee_name: None,
                message: "Company Employer Tax Number (E-No) is missing in Company Settings".into(),
            });
        }
        if hrdf_enabled && missing(&hrdf_number) {
            issues.push(StatutoryPreflightIssue {
                severity: "warning".into(),
                agency: "HRDF".into(),
                code: "missing_employer_hrdf".into(),
                employee_id: None,
                employee_number: None,
                employee_name: None,
                message: "Company HRD Corp registration number is not configured".into(),
            });
        }

        for r in &rows {
            if ic_or_passport(r).is_empty() {
                issues.push(StatutoryPreflightIssue {
                    severity: "error".into(),
                    agency: "GENERAL".into(),
                    code: "missing_employee_id_doc".into(),
                    employee_id: Some(r.employee_id),
                    employee_number: Some(r.employee_number.clone()),
                    employee_name: Some(r.employee_name.clone()),
                    message: format!(
                        "{} ({}) is missing IC and Passport number",
                        r.employee_name, r.employee_number
                    ),
                });
            }
            if (r.epf_employee > 0 || r.epf_employer > 0) && missing(&r.epf_number) {
                issues.push(StatutoryPreflightIssue {
                    severity: "warning".into(),
                    agency: "EPF".into(),
                    code: "missing_employee_epf".into(),
                    employee_id: Some(r.employee_id),
                    employee_number: Some(r.employee_number.clone()),
                    employee_name: Some(r.employee_name.clone()),
                    message: format!(
                        "{} ({}) has EPF contributions without an EPF member number",
                        r.employee_name, r.employee_number
                    ),
                });
            }
            if (r.socso_employee > 0 || r.socso_employer > 0) && missing(&r.socso_number) {
                issues.push(StatutoryPreflightIssue {
                    severity: "warning".into(),
                    agency: "SOCSO".into(),
                    code: "missing_employee_socso".into(),
                    employee_id: Some(r.employee_id),
                    employee_number: Some(r.employee_number.clone()),
                    employee_name: Some(r.employee_name.clone()),
                    message: format!(
                        "{} ({}) has SOCSO contributions without a SOCSO number",
                        r.employee_name, r.employee_number
                    ),
                });
            }
            if (r.pcb_amount > 0 || r.cp38_amount > 0) && missing(&r.tax_identification_number) {
                issues.push(StatutoryPreflightIssue {
                    severity: "error".into(),
                    agency: "LHDN".into(),
                    code: "missing_employee_tin".into(),
                    employee_id: Some(r.employee_id),
                    employee_number: Some(r.employee_number.clone()),
                    employee_name: Some(r.employee_name.clone()),
                    message: format!(
                        "{} ({}) has MTD/PCB or CP38 deductions without a Tax Identification Number (TIN)",
                        r.employee_name, r.employee_number
                    ),
                });
            }
        }
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warning_count = issues.iter().filter(|i| i.severity == "warning").count();
    Ok(StatutoryPreflightReport {
        year,
        month,
        employee_count: rows.len(),
        ready: error_count == 0,
        error_count,
        warning_count,
        issues,
    })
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
