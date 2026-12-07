//! LHDN Form CP22 (notification of new employee) and Form CP22A
//! (notification of cessation of employment) data & PDF generation.

use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::repositories::reads::{cp22 as cp22_reads, ea_form as ea_reads};
use crate::services::pdf_helpers::{host_font_set, map_pdf_error};

pub use payroll_pdf::{Cp22Data, Cp22aData, safe_cp22_filename};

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
    let boxes = ea_reads::ea_box_totals_for_employee(pool, company_id, tax_year, employee_id)
        .await?
        .unwrap_or_default();
    let regular_months_i64 = ytd.regular_months_worked.max(0);
    let bik_annual = emp
        .bik_monthly_sen
        .saturating_mul(regular_months_i64)
        .saturating_add(boxes.b2_bik);
    let vola_annual = emp
        .vola_monthly_sen
        .saturating_mul(regular_months_i64)
        .saturating_add(boxes.b3_vola);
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
        ytd_unpaid_leave: ytd.ytd_unpaid_leave,
        ytd_non_taxable: ytd.ytd_non_taxable,
        ytd_epf_employee: ytd.ytd_epf_employee,
        ytd_pcb: ytd.ytd_pcb,
        ytd_cp38: ytd.ytd_cp38,
        ytd_zakat: ytd.ytd_zakat,
        bik_annual,
        vola_annual,
    })
}

pub async fn list_cp22_queue(
    pool: &PgPool,
    company_id: Uuid,
    tax_year: i32,
    hide_archived: bool,
) -> AppResult<Vec<cp22_reads::Cp22QueueItem>> {
    let today = time::OffsetDateTime::now_utc().date();
    cp22_reads::list_cp22_queue(pool, company_id, tax_year, today, hide_archived).await
}

pub fn generate_cp22_pdf(data: &Cp22Data) -> AppResult<Vec<u8>> {
    payroll_pdf::render_cp22_pdf(data, host_font_set()).map_err(map_pdf_error)
}

pub fn generate_cp22a_pdf(data: &Cp22aData) -> AppResult<Vec<u8>> {
    payroll_pdf::render_cp22a_pdf(data, host_font_set()).map_err(map_pdf_error)
}
