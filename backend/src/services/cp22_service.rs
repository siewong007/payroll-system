//! LHDN Form CP22 (notification of new employee) and Form CP22A
//! (notification of cessation of employment) data & PDF generation.

use chrono::Datelike;
use printpdf::*;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::repositories::reads::{cp22 as cp22_reads, ea_form as ea_reads};
use crate::services::pdf_helpers::*;

#[derive(Debug, Clone, Serialize)]
pub struct Cp22Data {
    pub company_name: String,
    pub company_reg_no: String,
    pub company_tax_no: String,
    pub company_address: String,
    pub company_phone: String,
    pub company_email: String,
    pub employee_number: String,
    pub employee_name: String,
    pub ic_number: String,
    pub passport_number: String,
    pub date_of_birth: String,
    pub nationality: String,
    pub residency_status: String,
    pub marital_status: String,
    pub num_children: i32,
    pub tax_id: String,
    pub epf_number: String,
    pub socso_number: String,
    pub employee_address: String,
    pub phone: String,
    pub email: String,
    pub department: String,
    pub designation: String,
    pub employment_type: String,
    pub date_joined: String,
    pub basic_salary_sen: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Cp22aData {
    pub base: Cp22Data,
    pub tax_year: i32,
    pub date_resigned: String,
    pub resignation_reason: String,
    pub months_worked: i32,
    pub ytd_gross: i64,
    pub ytd_basic: i64,
    pub ytd_allowances: i64,
    pub ytd_bonus: i64,
    pub ytd_commission: i64,
    pub ytd_overtime: i64,
    pub ytd_epf_employee: i64,
    pub ytd_pcb: i64,
    pub ytd_cp38: i64,
    pub ytd_zakat: i64,
}

pub fn safe_cp22_filename(form_code: &str, employee_number: &str, year: Option<i32>) -> String {
    let safe_emp: String = employee_number
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let suffix = if safe_emp.is_empty() {
        "employee"
    } else {
        &safe_emp
    };
    match year {
        Some(y) => format!("{}_{}_{}.pdf", form_code, y, suffix),
        None => format!("{}_{}.pdf", form_code, suffix),
    }
}

fn format_address(
    line1: Option<&str>,
    line2: Option<&str>,
    postcode: Option<&str>,
    city: Option<&str>,
    state: Option<&str>,
) -> String {
    let mut parts = Vec::new();
    if let Some(a) = line1.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(a.to_string());
    }
    if let Some(a) = line2.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(a.to_string());
    }
    let mut city_parts = Vec::new();
    if let Some(p) = postcode.map(str::trim).filter(|s| !s.is_empty()) {
        city_parts.push(p.to_string());
    }
    if let Some(c) = city.map(str::trim).filter(|s| !s.is_empty()) {
        city_parts.push(c.to_string());
    }
    if let Some(s) = state.map(str::trim).filter(|s| !s.is_empty()) {
        city_parts.push(s.to_string());
    }
    if !city_parts.is_empty() {
        parts.push(city_parts.join(", "));
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(", ")
    }
}

fn build_cp22_data(
    company: cp22_reads::Cp22CompanyContext,
    emp: cp22_reads::Cp22EmployeeContext,
) -> Cp22Data {
    let company_address = format_address(
        company.address_line1.as_deref(),
        company.address_line2.as_deref(),
        company.postcode.as_deref(),
        company.city.as_deref(),
        company.state.as_deref(),
    );
    let employee_address = format_address(
        emp.address_line1.as_deref(),
        emp.address_line2.as_deref(),
        emp.postcode.as_deref(),
        emp.city.as_deref(),
        emp.state.as_deref(),
    );
    Cp22Data {
        company_name: company.name,
        company_reg_no: company.registration_number.unwrap_or_else(|| "-".into()),
        company_tax_no: company.tax_number.unwrap_or_else(|| "-".into()),
        company_address,
        company_phone: company.phone.unwrap_or_else(|| "-".into()),
        company_email: company.email.unwrap_or_else(|| "-".into()),
        employee_number: emp.employee_number,
        employee_name: emp.full_name,
        ic_number: emp.ic_number.unwrap_or_else(|| "-".into()),
        passport_number: emp.passport_number.unwrap_or_else(|| "-".into()),
        date_of_birth: emp
            .date_of_birth
            .map(|d| d.to_string())
            .unwrap_or_else(|| "-".into()),
        nationality: emp.nationality.unwrap_or_else(|| "-".into()),
        residency_status: emp.residency_status,
        marital_status: emp.marital_status,
        num_children: emp.num_children.unwrap_or(0),
        tax_id: emp.tax_identification_number.unwrap_or_else(|| "-".into()),
        epf_number: emp.epf_number.unwrap_or_else(|| "-".into()),
        socso_number: emp.socso_number.unwrap_or_else(|| "-".into()),
        employee_address,
        phone: emp.phone.unwrap_or_else(|| "-".into()),
        email: emp.email.unwrap_or_else(|| "-".into()),
        department: emp.department.unwrap_or_else(|| "-".into()),
        designation: emp.designation.unwrap_or_else(|| "-".into()),
        employment_type: emp.employment_type,
        date_joined: emp.date_joined.to_string(),
        basic_salary_sen: emp.basic_salary,
    }
}

pub async fn get_cp22_data(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    hide_archived: bool,
) -> AppResult<Cp22Data> {
    let emp = cp22_reads::get_employee_cp22_context(pool, company_id, employee_id, hide_archived)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let company = cp22_reads::get_company_cp22_context(pool, company_id).await?;
    Ok(build_cp22_data(company, emp))
}

pub async fn get_cp22a_data(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    year: Option<i32>,
    hide_archived: bool,
) -> AppResult<Cp22aData> {
    let emp = cp22_reads::get_employee_cp22_context(pool, company_id, employee_id, hide_archived)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let date_resigned = emp.date_resigned.ok_or_else(|| {
        AppError::Validation(
            "Set a resignation date on the employee record before generating Form CP22A.".into(),
        )
    })?;
    let tax_year = year.unwrap_or_else(|| date_resigned.year());
    let reason = emp
        .resignation_reason
        .clone()
        .unwrap_or_else(|| "Cessation of employment".into());

    let company = cp22_reads::get_company_cp22_context(pool, company_id).await?;
    let ytd = ea_reads::ytd_totals(pool, employee_id, company_id, tax_year).await?;
    let base = build_cp22_data(company, emp);

    Ok(Cp22aData {
        base,
        tax_year,
        date_resigned: date_resigned.to_string(),
        resignation_reason: reason,
        months_worked: ytd.months_worked as i32,
        ytd_gross: ytd.ytd_gross,
        ytd_basic: ytd.ytd_basic,
        ytd_allowances: ytd.ytd_allowances,
        ytd_bonus: ytd.ytd_bonus,
        ytd_commission: ytd.ytd_commission,
        ytd_overtime: ytd.ytd_overtime,
        ytd_epf_employee: ytd.ytd_epf_employee,
        ytd_pcb: ytd.ytd_pcb,
        ytd_cp38: ytd.ytd_cp38,
        ytd_zakat: ytd.ytd_zakat,
    })
}

fn truncate_line(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let head: String = text.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{head}...")
    }
}

fn write_kv(
    ops: &mut Vec<Op>,
    font: &PdfFontHandle,
    left: f32,
    y: &mut f32,
    label: &str,
    value: &str,
) {
    add_text(ops, font, 9.0, left + 3.0, *y, label);
    add_text(ops, font, 9.0, left + 48.0, *y, &truncate_line(value, 68));
    *y -= 5.2;
}

pub fn generate_cp22_pdf(data: &Cp22Data) -> AppResult<Vec<u8>> {
    let font = PdfFontHandle::Builtin(BuiltinFont::Helvetica);
    let bold = PdfFontHandle::Builtin(BuiltinFont::HelveticaBold);
    let mut ops: Vec<Op> = Vec::new();
    let left = 15.0;
    let right = 195.0;
    let mut y = 280.0;

    add_text(&mut ops, &bold, 14.0, left, y, "BORANG CP22 / FORM CP22");
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left,
        y,
        "Notification of New Employee (Subsection 83(2) Income Tax Act 1967)",
    );
    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION A: EMPLOYER PARTICULARS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employer Name:",
        &data.company_name,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employer Tax No (E):",
        &data.company_tax_no,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Registration No:",
        &data.company_reg_no,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Address:",
        &data.company_address,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Contact:",
        &format!("{} / {}", data.company_phone, data.company_email),
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION B: NEW EMPLOYEE PARTICULARS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Full Name:",
        &data.employee_name,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employee No:",
        &data.employee_number,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "IC / MyKad No:",
        &data.ic_number,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Passport No:",
        &data.passport_number,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Date of Birth:",
        &data.date_of_birth,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Nationality / Residency:",
        &format!("{} ({})", data.nationality, data.residency_status),
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Marital Status / Children:",
        &format!("{} ({} children)", data.marital_status, data.num_children),
    );
    write_kv(&mut ops, &font, left, &mut y, "LHDN TIN:", &data.tax_id);
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "EPF / SOCSO No:",
        &format!("{} / {}", data.epf_number, data.socso_number),
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Residential Address:",
        &data.employee_address,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Contact:",
        &format!("{} / {}", data.phone, data.email),
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION C: COMMENCEMENT & REMUNERATION",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Date Commenced:",
        &data.date_joined,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Department / Designation:",
        &format!("{} / {}", data.department, data.designation),
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employment Type:",
        &data.employment_type,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Monthly Basic Salary:",
        &format!("RM {}", sen_to_rm(data.basic_salary_sen)),
    );
    y -= 5.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        9.0,
        left,
        y,
        "EMPLOYER DECLARATION (SUBSECTION 83(2) ITA 1967)",
    );
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        8.0,
        left,
        y,
        "Submit within 30 days of commencement of employment via LHDN e-CP22 / MyTax.",
    );

    add_text(
        &mut ops,
        &font,
        7.0,
        left,
        18.0,
        "Generated by PayrollMY — Employer Notification Record (Form CP22)",
    );

    let mut doc = PdfDocument::new(&format!("CP22 - {}", data.employee_name));
    doc.pages.push(PdfPage::new(Mm(210.0), Mm(297.0), ops));
    let mut warnings = Vec::new();
    Ok(doc.save(&PdfSaveOptions::default(), &mut warnings))
}

pub fn generate_cp22a_pdf(data: &Cp22aData) -> AppResult<Vec<u8>> {
    let font = PdfFontHandle::Builtin(BuiltinFont::Helvetica);
    let bold = PdfFontHandle::Builtin(BuiltinFont::HelveticaBold);
    let mut ops: Vec<Op> = Vec::new();
    let left = 15.0;
    let right = 195.0;
    let mut y = 280.0;

    add_text(&mut ops, &bold, 14.0, left, y, "BORANG CP22A / FORM CP22A");
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left,
        y,
        &format!(
            "Notification of Cessation of Employment (Subsection 83(3) ITA 1967) - Year {}",
            data.tax_year
        ),
    );
    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION A: EMPLOYER PARTICULARS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employer Name:",
        &data.base.company_name,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employer Tax No (E):",
        &data.base.company_tax_no,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Registration No:",
        &data.base.company_reg_no,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Address:",
        &data.base.company_address,
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION B: EMPLOYEE & CESSATION DETAILS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Full Name:",
        &data.base.employee_name,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Employee No / IC:",
        &format!("{} / {}", data.base.employee_number, data.base.ic_number),
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Passport / TIN:",
        &format!("{} / {}", data.base.passport_number, data.base.tax_id),
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Designation:",
        &data.base.designation,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Date Joined:",
        &data.base.date_joined,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Date of Cessation:",
        &data.date_resigned,
    );
    write_kv(
        &mut ops,
        &font,
        left,
        &mut y,
        "Reason for Cessation:",
        &data.resignation_reason,
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        &format!(
            "SECTION C: YEAR {} REMUNERATION & DEDUCTIONS ({} months)",
            data.tax_year, data.months_worked
        ),
    );
    y -= 6.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "Basic Salary YTD",
        &format!("RM {}", sen_to_rm(data.ytd_basic)),
        false,
    );
    y -= 5.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "Allowances YTD",
        &format!("RM {}", sen_to_rm(data.ytd_allowances)),
        false,
    );
    y -= 5.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "Bonus & Commission YTD",
        &format!("RM {}", sen_to_rm(data.ytd_bonus + data.ytd_commission)),
        false,
    );
    y -= 5.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "Overtime YTD",
        &format!("RM {}", sen_to_rm(data.ytd_overtime)),
        false,
    );
    y -= 5.5;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.5,
        left + 3.0,
        right,
        y,
        "Total Taxable Remuneration YTD",
        &format!("RM {}", sen_to_rm(data.ytd_gross)),
        true,
    );
    y -= 6.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "EPF Employee YTD",
        &format!("RM {}", sen_to_rm(data.ytd_epf_employee)),
        false,
    );
    y -= 5.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "PCB (MTD) Deducted YTD",
        &format!("RM {}", sen_to_rm(data.ytd_pcb)),
        false,
    );
    y -= 5.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "CP38 Deducted YTD",
        &format!("RM {}", sen_to_rm(data.ytd_cp38)),
        false,
    );
    y -= 5.0;
    draw_row(
        &mut ops,
        &font,
        &bold,
        9.0,
        left + 3.0,
        right,
        y,
        "Zakat Deducted YTD",
        &format!("RM {}", sen_to_rm(data.ytd_zakat)),
        false,
    );
    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text(
        &mut ops,
        &bold,
        9.0,
        left,
        y,
        "EMPLOYER DECLARATION (SUBSECTION 83(3) ITA 1967)",
    );
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        8.0,
        left,
        y,
        "Notify LHDN via e-SPC at least 30 days before cessation when tax clearance applies.",
    );

    add_text(
        &mut ops,
        &font,
        7.0,
        left,
        18.0,
        &format!(
            "Generated by PayrollMY — Cessation Notification Record (Form CP22A, {})",
            data.tax_year
        ),
    );

    let mut doc = PdfDocument::new(&format!(
        "CP22A {} - {}",
        data.tax_year, data.base.employee_name
    ));
    doc.pages.push(PdfPage::new(Mm(210.0), Mm(297.0), ops));
    let mut warnings = Vec::new();
    Ok(doc.save(&PdfSaveOptions::default(), &mut warnings))
}
