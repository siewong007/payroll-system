use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::ea_form::{EaBoxTotals, EaCompanyRow, EaEmployeeRow, EaFormData, EaYtdTotals};
use crate::models::statutory::FormESummary;
use crate::repositories::reads::ea_form as ea_reads;
use crate::services::pdf_helpers::{host_font_set, map_pdf_error};

pub use crate::models::ea_form::EaEmployeeSummary;
pub use payroll_pdf::safe_ea_filename;

#[derive(Debug, Serialize)]
pub struct BatchEaRenderResponse {
    pub exceeds_cap: bool,
    pub year: i32,
    pub total_count: usize,
    pub items: Vec<EaFormData>,
}

pub async fn list_employees_for_ea(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<EaEmployeeSummary>> {
    ea_reads::list_employee_summaries(pool, company_id, year).await
}

pub async fn list_years_for_employee(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<i32>> {
    ea_reads::list_years_for_employee(pool, employee_id, company_id).await
}

pub async fn get_portal_ea_form_data(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    year: i32,
) -> AppResult<EaFormData> {
    let available = list_years_for_employee(pool, employee_id, company_id).await?;
    if !available.contains(&year) {
        return Err(AppError::NotFound(
            "No EA form available for the selected tax year".into(),
        ));
    }
    get_ea_form_data(pool, company_id, employee_id, year).await
}

pub async fn get_batch_ea_form_data(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
    max_items: Option<usize>,
) -> AppResult<BatchEaRenderResponse> {
    use std::collections::HashMap;

    let employees = list_employees_for_ea(pool, company_id, year).await?;
    if employees.is_empty() {
        return Err(AppError::NotFound(
            "No EA form records found for the selected tax year".into(),
        ));
    }
    let total_count = employees.len();
    if max_items.is_some_and(|cap| total_count > cap) {
        return Ok(BatchEaRenderResponse {
            exceeds_cap: true,
            year,
            total_count,
            items: Vec::new(),
        });
    }

    let employee_ids: Vec<Uuid> = employees.iter().map(|e| e.employee_id).collect();
    let (company, emp_rows, ytd_rows, box_rows) = tokio::try_join!(
        ea_reads::company_for_ea(pool, company_id),
        ea_reads::employees_for_ea_batch(pool, company_id, &employee_ids),
        ea_reads::ytd_totals_for_company(pool, company_id, year),
        ea_reads::ea_box_totals_for_company(pool, company_id, year),
    )?;
    let emp_map: HashMap<Uuid, EaEmployeeRow> =
        emp_rows.into_iter().map(|row| row.into_row()).collect();
    let ytd_map: HashMap<Uuid, EaYtdTotals> =
        ytd_rows.into_iter().map(|row| row.into_totals()).collect();
    let box_map: HashMap<Uuid, EaBoxTotals> = box_rows
        .into_iter()
        .map(|row| (row.employee_id, row))
        .collect();

    let mut items = Vec::with_capacity(employees.len());
    for emp_summary in employees {
        let emp = emp_map
            .get(&emp_summary.employee_id)
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
        let agg = ytd_map
            .get(&emp_summary.employee_id)
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
        let boxes = box_map.get(&emp_summary.employee_id);
        items.push(assemble_ea_form_data(&company, emp, agg, boxes, year));
    }

    Ok(BatchEaRenderResponse {
        exceeds_cap: false,
        year,
        total_count,
        items,
    })
}

pub async fn generate_batch_ea_zip(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<u8>> {
    let batch = get_batch_ea_form_data(pool, company_id, year, None).await?;
    let items = batch.items;

    crate::services::payslip_pdf_service::run_pdf_render(move || {
        let mut noop = |_, _| {};
        payroll_pdf::render_batch_ea_zip(year, &items, host_font_set(), &mut noop)
            .map_err(map_pdf_error)
    })
    .await
}

fn assemble_ea_form_data(
    company: &EaCompanyRow,
    emp: &EaEmployeeRow,
    agg: &EaYtdTotals,
    boxes: Option<&EaBoxTotals>,
    year: i32,
) -> EaFormData {
    let mut company_addr = vec![];
    if let Some(ref a) = company.address_line1 {
        company_addr.push(a.clone());
    }
    if let Some(ref a) = company.address_line2 {
        company_addr.push(a.clone());
    }
    let mut city_parts = vec![];
    if let Some(ref p) = company.postcode {
        city_parts.push(p.clone());
    }
    if let Some(ref c) = company.city {
        city_parts.push(c.clone());
    }
    if let Some(ref s) = company.state {
        city_parts.push(s.clone());
    }
    if !city_parts.is_empty() {
        company_addr.push(city_parts.join(", "));
    }

    let mut emp_addr = vec![];
    if let Some(ref a) = emp.address_line1 {
        emp_addr.push(a.clone());
    }
    if let Some(ref a) = emp.address_line2 {
        emp_addr.push(a.clone());
    }
    let mut emp_city = vec![];
    if let Some(ref p) = emp.postcode {
        emp_city.push(p.clone());
    }
    if let Some(ref c) = emp.city {
        emp_city.push(c.clone());
    }
    if let Some(ref s) = emp.state {
        emp_city.push(s.clone());
    }
    if !emp_city.is_empty() {
        emp_addr.push(emp_city.join(", "));
    }

    let months_i64 = agg.months_worked.max(0);
    let b = boxes.cloned().unwrap_or_default();
    let bik_annual = emp
        .bik_monthly_sen
        .saturating_mul(months_i64)
        .saturating_add(b.b2_bik);
    let vola_annual = emp
        .vola_monthly_sen
        .saturating_mul(months_i64)
        .saturating_add(b.b3_vola);

    EaFormData {
        company_name: company.name.clone(),
        company_reg_no: company.registration_number.clone().unwrap_or_default(),
        company_tax_no: company.tax_number.clone().unwrap_or_default(),
        company_epf_no: company.epf_number.clone().unwrap_or_default(),
        company_address: company_addr.join(", "),
        employee_name: emp.full_name.clone(),
        employee_number: emp.employee_number.clone(),
        ic_number: emp.ic_number.clone().unwrap_or_default(),
        tax_id: emp.tax_identification_number.clone().unwrap_or_default(),
        epf_number: emp.epf_number.clone().unwrap_or_default(),
        socso_number: emp.socso_number.clone().unwrap_or_default(),
        employee_address: emp_addr.join(", "),
        date_joined: emp.date_joined.to_string(),
        date_resigned: emp.date_resigned.map(|d| d.to_string()),
        designation: emp.designation.clone().unwrap_or_else(|| "-".into()),
        num_children: emp.num_children.unwrap_or(0),
        ytd_basic: agg.ytd_basic,
        ytd_allowances: agg.ytd_allowances,
        ytd_bonus: agg.ytd_bonus,
        ytd_commission: agg.ytd_commission,
        ytd_overtime: agg.ytd_overtime,
        ytd_unpaid_leave: agg.ytd_unpaid_leave,
        ytd_non_taxable: agg.ytd_non_taxable,
        ytd_gross: agg.ytd_gross,
        bik_annual,
        vola_annual,
        ea_box_b1a_salary: if b.b1a_salary > 0 {
            b.b1a_salary
        } else {
            agg.ytd_basic + agg.ytd_overtime + agg.ytd_commission
        },
        ea_box_b1b_allowances: if b.b1b_allowances > 0 {
            b.b1b_allowances
        } else {
            agg.ytd_allowances
        },
        ea_box_b1c_bonus: if b.b1c_bonus > 0 {
            b.b1c_bonus
        } else {
            agg.ytd_bonus
        },
        ea_box_b1d_gratuity: b.b1d_gratuity,
        ea_box_b2_bik: bik_annual,
        ea_box_b3_vola: vola_annual,
        ea_box_f_exempt: b.f_exempt.max(agg.ytd_non_taxable),
        ytd_epf_employee: agg.ytd_epf_employee,
        ytd_socso_employee: agg.ytd_socso_employee,
        ytd_eis_employee: agg.ytd_eis_employee,
        ytd_lindung_24h_employee: agg.ytd_lindung_24h_employee,
        ytd_pcb: agg.ytd_pcb,
        ytd_cp38: agg.ytd_cp38,
        ytd_zakat: agg.ytd_zakat,
        tax_year: year,
        months_worked: agg.months_worked as i32,
    }
}

pub async fn get_ea_form_data(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    year: i32,
) -> AppResult<EaFormData> {
    let company = ea_reads::company_for_ea(pool, company_id).await?;

    let emp = ea_reads::employee_for_ea(pool, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;

    let agg = ea_reads::ytd_totals(pool, employee_id, company_id, year).await?;
    let boxes_list = ea_reads::ea_box_totals_for_company(pool, company_id, year).await?;
    let boxes = boxes_list
        .into_iter()
        .find(|b| b.employee_id == employee_id);

    Ok(assemble_ea_form_data(
        &company,
        &emp,
        &agg,
        boxes.as_ref(),
        year,
    ))
}

pub fn generate_ea_form_pdf(data: &EaFormData) -> AppResult<Vec<u8>> {
    payroll_pdf::render_ea_form_pdf(data, host_font_set()).map_err(map_pdf_error)
}

pub fn to_pdf_form_e_summary(summary: &FormESummary) -> payroll_pdf::FormESummary {
    payroll_pdf::FormESummary {
        tax_year: summary.tax_year,
        employer_name: summary.employer_name.clone(),
        employer_tax_number: summary.employer_tax_number.clone(),
        employer_registration_number: summary.employer_registration_number.clone(),
        total_employees: summary.total_employees,
        total_gross_remuneration: summary.total_gross_remuneration,
        total_epf_employee: summary.total_epf_employee,
        total_pcb: summary.total_pcb,
        total_cp38: summary.total_cp38,
        total_zakat: summary.total_zakat,
    }
}

pub async fn generate_form_e_pdf(
    pool: &PgPool,
    company_id: Uuid,
    tax_year: i32,
) -> AppResult<(Vec<u8>, String)> {
    let summary =
        crate::services::statutory_export_service::get_form_e_summary(pool, company_id, tax_year)
            .await?;
    let bytes =
        crate::services::payslip_pdf_service::run_pdf_render(move || render_form_e_pdf(&summary))
            .await?;
    let filename = format!("Borang_FormE_{tax_year}.pdf");
    Ok((bytes, filename))
}

pub fn render_form_e_pdf(summary: &FormESummary) -> AppResult<Vec<u8>> {
    let dto = to_pdf_form_e_summary(summary);
    payroll_pdf::render_form_e_pdf(&dto, host_font_set()).map_err(map_pdf_error)
}
