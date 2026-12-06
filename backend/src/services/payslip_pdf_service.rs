use std::collections::HashMap;

use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::payroll::PayrollItemDetail;
use crate::models::payslip::{CompanyInfo, PayslipData};
use crate::repositories::payroll_item_details;
use crate::repositories::reads::payslip as payslip_reads;
use crate::services::pdf_helpers::{
    derive_ic_last6_password, host_font_set, load_company_logo_bytes, map_pdf_error,
    mask_bank_account, mask_ic,
};

pub use payroll_pdf::safe_payslip_filename;

/// Limit concurrent synchronous `printpdf` renders across tokio blocking threads.
static PDF_RENDER_SEMAPHORE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

#[derive(Debug, Serialize)]
pub struct BulkPayslipsRenderResponse {
    pub exceeds_cap: bool,
    pub total_count: usize,
    pub payload: Option<payroll_pdf::BulkPayslipsRenderPayload>,
}

pub(crate) async fn run_pdf_render<F>(f: F) -> AppResult<Vec<u8>>
where
    F: FnOnce() -> AppResult<Vec<u8>> + Send + 'static,
{
    let _permit = PDF_RENDER_SEMAPHORE
        .acquire()
        .await
        .map_err(|_| AppError::Internal("PDF render semaphore closed".into()))?;
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Internal(format!("PDF render task failed: {}", e)))?
}

fn to_company_pdf_info(company: &CompanyInfo) -> payroll_pdf::CompanyPdfInfo {
    payroll_pdf::CompanyPdfInfo {
        name: company.name.clone(),
        registration_number: company.registration_number.clone(),
        address_line1: company.address_line1.clone(),
        address_line2: company.address_line2.clone(),
        city: company.city.clone(),
        state: company.state.clone(),
        postcode: company.postcode.clone(),
        logo_url: company.logo_url.clone(),
        payslip_mask_sensitive: company.payslip_mask_sensitive,
        payslip_pdf_password_mode: company.payslip_pdf_password_mode.clone(),
    }
}

fn to_pdf_payslip_data(data: &PayslipData, mask_sensitive: bool) -> payroll_pdf::PayslipData {
    let ic_number = data.ic_number.as_deref().map(|v| {
        if mask_sensitive {
            mask_ic(v)
        } else {
            v.to_string()
        }
    });
    let passport_number = data.passport_number.as_deref().map(|v| {
        if mask_sensitive {
            mask_ic(v)
        } else {
            v.to_string()
        }
    });
    let bank_account_number = data.bank_account_number.as_deref().map(|v| {
        if mask_sensitive {
            mask_bank_account(v)
        } else {
            v.to_string()
        }
    });

    payroll_pdf::PayslipData {
        employee_name: data.employee_name.clone(),
        employee_number: data.employee_number.clone(),
        ic_number,
        passport_number,
        department: data.department.clone(),
        designation: data.designation.clone(),
        bank_name: data.bank_name.clone(),
        bank_account_number,
        period_year: data.period_year,
        period_month: data.period_month,
        tax_year: data.tax_year,
        period_start: data.period_start.to_string(),
        period_end: data.period_end.to_string(),
        pay_date: data.pay_date.to_string(),
        basic_salary: data.basic_salary,
        gross_salary: data.gross_salary,
        total_allowances: data.total_allowances,
        total_overtime: data.total_overtime,
        total_bonus: data.total_bonus,
        total_commission: data.total_commission,
        total_claims: data.total_claims,
        epf_employee: data.epf_employee,
        epf_employer: data.epf_employer,
        socso_employee: data.socso_employee,
        socso_employer: data.socso_employer,
        eis_employee: data.eis_employee,
        eis_employer: data.eis_employer,
        lindung_24h_employee: data.lindung_24h_employee,
        hrdf_levy: data.hrdf_levy,
        pcb_amount: data.pcb_amount,
        cp38_amount: data.cp38_amount,
        zakat_amount: data.zakat_amount,
        ptptn_amount: data.ptptn_amount,
        tabung_haji_amount: data.tabung_haji_amount,
        total_loan_deductions: data.total_loan_deductions,
        total_other_deductions: data.total_other_deductions,
        unpaid_leave_deduction: data.unpaid_leave_deduction,
        total_deductions: data.total_deductions,
        net_salary: data.net_salary,
        employer_cost: data.employer_cost,
        ytd_gross: data.ytd_gross,
        ytd_epf_employee: data.ytd_epf_employee,
        ytd_pcb: data.ytd_pcb,
        ytd_cp38: data.ytd_cp38,
        ytd_socso_employee: data.ytd_socso_employee,
        ytd_eis_employee: data.ytd_eis_employee,
        ytd_lindung_24h_employee: data.ytd_lindung_24h_employee,
        ytd_zakat: data.ytd_zakat,
        ytd_net: data.ytd_net,
    }
}

fn to_pdf_line_items(lines: &[PayrollItemDetail]) -> Vec<payroll_pdf::PayslipLineItem> {
    lines
        .iter()
        .map(|l| payroll_pdf::PayslipLineItem {
            category: l.category.clone(),
            item_type: l.item_type.clone(),
            description: l.description.clone(),
            amount: l.amount,
        })
        .collect()
}

pub fn build_payslip_render_payload(
    data: &PayslipData,
    company: &CompanyInfo,
    lines: &[PayrollItemDetail],
    filename: String,
) -> payroll_pdf::PayslipRenderPayload {
    // Derive user password from unmasked IC/passport BEFORE applying PDPA masking.
    let pdf_user_password = if company.payslip_pdf_password_mode == "ic_last6" {
        derive_ic_last6_password(data.ic_number.as_deref(), data.passport_number.as_deref())
    } else {
        None
    };

    payroll_pdf::PayslipRenderPayload {
        data: to_pdf_payslip_data(data, company.payslip_mask_sensitive),
        company: to_company_pdf_info(company),
        lines: to_pdf_line_items(lines),
        filename,
        pdf_user_password,
    }
}

pub fn build_bulk_payslips_render_payload(
    company: &CompanyInfo,
    payslips: &[(Uuid, PayslipData)],
    lines_by_item: &HashMap<Uuid, Vec<PayrollItemDetail>>,
) -> payroll_pdf::BulkPayslipsRenderPayload {
    let items = payslips
        .iter()
        .map(|(item_id, slip)| {
            let lines = lines_by_item.get(item_id).map_or(&[][..], Vec::as_slice);
            payroll_pdf::BulkPayslipItem {
                data: to_pdf_payslip_data(slip, company.payslip_mask_sensitive),
                lines: to_pdf_line_items(lines),
            }
        })
        .collect();

    payroll_pdf::BulkPayslipsRenderPayload {
        company: to_company_pdf_info(company),
        items,
    }
}

pub async fn get_portal_payslip_render_payload(
    pool: &PgPool,
    payslip_id: Uuid,
    employee_id: Uuid,
) -> AppResult<payroll_pdf::PayslipRenderPayload> {
    let (data, company) =
        payslip_reads::payslip_and_company_for_employee(pool, payslip_id, employee_id)
            .await?
            .ok_or_else(|| AppError::NotFound("Payslip not found".into()))?;
    let lines = payroll_item_details::list_for_item(pool, payslip_id).await?;
    let filename =
        safe_payslip_filename(data.period_year, data.period_month, &data.employee_number);
    Ok(build_payslip_render_payload(
        &data, &company, &lines, filename,
    ))
}

pub async fn get_run_employee_payslip_render_payload(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    employee_id: Uuid,
) -> AppResult<payroll_pdf::PayslipRenderPayload> {
    let (item_id, data, company) =
        payslip_reads::payslip_and_company_for_run_employee(pool, company_id, run_id, employee_id)
            .await?
            .ok_or_else(|| AppError::NotFound("Payslip not found".into()))?;
    let lines = payroll_item_details::list_for_item(pool, item_id).await?;
    let filename =
        safe_payslip_filename(data.period_year, data.period_month, &data.employee_number);
    Ok(build_payslip_render_payload(
        &data, &company, &lines, filename,
    ))
}

pub async fn get_bulk_payslips_render_payload(
    pool: &PgPool,
    payroll_run_id: Uuid,
    company_id: Uuid,
    max_items: Option<usize>,
) -> AppResult<BulkPayslipsRenderResponse> {
    let payslips = payslip_reads::payslips_for_run(pool, payroll_run_id, company_id).await?;
    if payslips.is_empty() {
        return Err(AppError::NotFound("No payroll items found".into()));
    }
    let total_count = payslips.len();
    if max_items.is_some_and(|cap| total_count > cap) {
        return Ok(BulkPayslipsRenderResponse {
            exceeds_cap: true,
            total_count,
            payload: None,
        });
    }

    let company = payslip_reads::company_by_id(pool, company_id).await?;
    let item_ids: Vec<Uuid> = payslips.iter().map(|(id, _)| *id).collect();
    let mut lines_by_item: HashMap<Uuid, Vec<PayrollItemDetail>> = HashMap::new();
    for line in payroll_item_details::list_for_items(pool, &item_ids).await? {
        lines_by_item
            .entry(line.payroll_item_id)
            .or_default()
            .push(line);
    }

    Ok(BulkPayslipsRenderResponse {
        exceeds_cap: false,
        total_count,
        payload: Some(build_bulk_payslips_render_payload(
            &company,
            &payslips,
            &lines_by_item,
        )),
    })
}

pub async fn generate_payslip_pdf(
    pool: &PgPool,
    payslip_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<u8>> {
    let payload = get_portal_payslip_render_payload(pool, payslip_id, employee_id).await?;
    run_pdf_render(move || {
        let logo = load_company_logo_bytes(payload.company.logo_url.as_deref());
        payroll_pdf::render_payslip_pdf(&payload, host_font_set(), logo.as_deref())
            .map_err(map_pdf_error)
    })
    .await
}

pub async fn generate_payslip_pdf_by_item_id(
    pool: &PgPool,
    item_id: Uuid,
) -> AppResult<(Vec<u8>, String)> {
    let (data, company) = payslip_reads::payslip_and_company_by_item_id(pool, item_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payslip not found".into()))?;
    let lines = payroll_item_details::list_for_item(pool, item_id).await?;
    let filename =
        safe_payslip_filename(data.period_year, data.period_month, &data.employee_number);
    let payload = build_payslip_render_payload(&data, &company, &lines, filename.clone());
    let bytes = run_pdf_render(move || {
        let logo = load_company_logo_bytes(payload.company.logo_url.as_deref());
        payroll_pdf::render_payslip_pdf(&payload, host_font_set(), logo.as_deref())
            .map_err(map_pdf_error)
    })
    .await?;
    Ok((bytes, filename))
}

pub async fn generate_payslip_pdf_for_run_employee(
    pool: &PgPool,
    company_id: Uuid,
    run_id: Uuid,
    employee_id: Uuid,
) -> AppResult<(Vec<u8>, String)> {
    let payload =
        get_run_employee_payslip_render_payload(pool, company_id, run_id, employee_id).await?;
    let filename = payload.filename.clone();
    let bytes = run_pdf_render(move || {
        let logo = load_company_logo_bytes(payload.company.logo_url.as_deref());
        payroll_pdf::render_payslip_pdf(&payload, host_font_set(), logo.as_deref())
            .map_err(map_pdf_error)
    })
    .await?;
    Ok((bytes, filename))
}

pub async fn generate_bulk_payslips(
    pool: &PgPool,
    payroll_run_id: Uuid,
    company_id: Uuid,
) -> AppResult<Vec<u8>> {
    let res = get_bulk_payslips_render_payload(pool, payroll_run_id, company_id, None).await?;
    let payload = res
        .payload
        .ok_or_else(|| AppError::NotFound("No payroll items found".into()))?;

    // printpdf is synchronous CPU work — rendering N pages inline would hold a
    // tokio worker thread (and the request's share of the 30s budget) hostage,
    // so the render runs on the blocking pool under the shared semaphore.
    run_pdf_render(move || {
        let logo = load_company_logo_bytes(payload.company.logo_url.as_deref());
        let mut noop = |_, _| {};
        payroll_pdf::render_bulk_payslips_pdf(&payload, host_font_set(), logo.as_deref(), &mut noop)
            .map_err(map_pdf_error)
    })
    .await
}
