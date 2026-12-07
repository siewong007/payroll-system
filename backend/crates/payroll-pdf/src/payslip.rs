use crate::error::PdfError;
use crate::helpers::*;
use crate::types::{
    BulkPayslipsRenderPayload, CompanyPdfInfo, PayslipData, PayslipLineItem, PayslipRenderPayload,
};
use crate::writer::{PageOp, ParsedFontSet, PdfDocBuilder};

pub fn safe_payslip_filename(year: i32, month: i32, employee_number: &str) -> String {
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
    let emp_part = if safe_emp.is_empty() {
        "employee"
    } else {
        &safe_emp
    };
    format!("Payslip_{year}_{month:02}_{emp_part}.pdf")
}

pub fn render_payslip_pdf(
    payload: &PayslipRenderPayload,
    font_set: &ParsedFontSet,
    logo_bytes: Option<&[u8]>,
) -> Result<Vec<u8>, PdfError> {
    let mut doc = PdfDocBuilder::new("Payslip");
    let logo_dims = doc.set_logo(logo_bytes);
    let has_cjk = font_set.cjk.is_some();

    let pages = render_payslip_ops(
        &payload.data,
        &payload.company,
        &payload.lines,
        has_cjk,
        logo_dims,
    );
    doc.push_pages(pages);

    let user_pw = payload
        .pdf_user_password
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            if payload.company.payslip_pdf_password_mode == "ic_last6" {
                derive_ic_last6_password(
                    payload.data.ic_number.as_deref(),
                    payload.data.passport_number.as_deref(),
                )
            } else {
                None
            }
        });

    doc.finish(font_set, user_pw.as_deref())
}

pub fn render_bulk_payslips_pdf(
    payload: &BulkPayslipsRenderPayload,
    font_set: &ParsedFontSet,
    logo_bytes: Option<&[u8]>,
    on_progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<u8>, PdfError> {
    if payload.items.is_empty() {
        return Err(PdfError::Empty("No payroll items found".into()));
    }

    let mut main_doc = PdfDocBuilder::new("Payslips");
    let logo_dims = main_doc.set_logo(logo_bytes);
    let has_cjk = font_set.cjk.is_some();
    let total = payload.items.len();

    for (idx, item) in payload.items.iter().enumerate() {
        main_doc.push_pages(render_payslip_ops(
            &item.data,
            &payload.company,
            &item.lines,
            has_cjk,
            logo_dims,
        ));
        on_progress(idx + 1, total);
    }

    if main_doc.is_empty() {
        return Err(PdfError::Empty("No payslips generated".into()));
    }

    main_doc.finish(font_set, None)
}

#[allow(clippy::too_many_arguments)]
fn draw_row_f(
    ops: &mut Vec<PageOp>,
    has_cjk: bool,
    size: f32,
    left_x: f32,
    right_x: f32,
    y: f32,
    label: &str,
    value: &str,
    bold: bool,
) {
    add_text_unicode(ops, has_cjk, bold, size, left_x, y, label);
    add_text_right_unicode(ops, has_cjk, bold, size, right_x, y, value);
}

struct PayslipSections {
    earnings: Vec<(String, i64)>,
    payments: Vec<(String, i64)>,
    deductions: Vec<(String, i64)>,
}

fn payslip_sections(data: &PayslipData, lines: &[PayslipLineItem]) -> PayslipSections {
    if !lines.is_empty() {
        let mut sections = PayslipSections {
            earnings: Vec::new(),
            payments: Vec::new(),
            deductions: Vec::new(),
        };
        for line in lines {
            let row = (line.description.clone(), line.amount);
            match (line.category.as_str(), line.item_type.as_str()) {
                ("earning", "claim_reimbursement") => sections.payments.push(row),
                ("earning", _) => sections.earnings.push(row),
                _ => sections.deductions.push(row),
            }
        }
        return sections;
    }

    let residual = unclassified_earnings(
        data.gross_salary,
        data.basic_salary,
        data.total_allowances,
        data.total_overtime,
        data.total_bonus,
        data.total_commission,
    );

    let mut earnings: Vec<(String, i64)> = vec![
        ("Basic Salary".to_string(), data.basic_salary),
        ("Allowances".to_string(), data.total_allowances),
        ("Overtime".to_string(), data.total_overtime),
        ("Bonus".to_string(), data.total_bonus),
        ("Commission".to_string(), data.total_commission),
    ];
    if residual != 0 {
        earnings.push(("Other Earnings".to_string(), residual));
    }

    PayslipSections {
        earnings,
        payments: vec![("Reimbursements".to_string(), data.total_claims)],
        deductions: vec![
            ("EPF (Employee)".to_string(), data.epf_employee),
            ("SOCSO (Employee)".to_string(), data.socso_employee),
            ("EIS (Employee)".to_string(), data.eis_employee),
            (
                "LINDUNG 24 JAM (SKBBK)".to_string(),
                data.lindung_24h_employee,
            ),
            ("PCB / Income Tax".to_string(), data.pcb_amount),
            ("CP38 Tax Arrears".to_string(), data.cp38_amount),
            ("Zakat".to_string(), data.zakat_amount),
            ("PTPTN".to_string(), data.ptptn_amount),
            ("Tabung Haji".to_string(), data.tabung_haji_amount),
            ("Loan Deductions".to_string(), data.total_loan_deductions),
            ("Other Deductions".to_string(), data.total_other_deductions),
            ("Unpaid Leave".to_string(), data.unpaid_leave_deduction),
        ],
    }
}

fn render_payslip_ops(
    data: &PayslipData,
    company: &CompanyPdfInfo,
    lines: &[PayslipLineItem],
    has_cjk: bool,
    logo: Option<(usize, usize)>,
) -> Vec<Vec<PageOp>> {
    let sections = payslip_sections(data, lines);

    let mut pages: Vec<Vec<PageOp>> = Vec::new();
    let mut ops: Vec<PageOp> = Vec::new();
    let left = 20.0;
    let right = 190.0;
    let mut y = 275.0;

    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let month_name = months.get((data.period_month - 1) as usize).unwrap_or(&"");
    let header_title = format!(
        "PAYSLIP (continued) - {} {} - {} ({})",
        month_name, data.period_year, data.employee_name, data.employee_number
    );
    let ensure_space =
        |needed_mm: f32, y: &mut f32, ops: &mut Vec<PageOp>, pages: &mut Vec<Vec<PageOp>>| {
            if *y - needed_mm < 25.0 {
                add_text_unicode(
                    ops,
                    has_cjk,
                    false,
                    7.0,
                    left,
                    15.0,
                    "This is a computer-generated payslip. No signature is required.",
                );
                pages.push(std::mem::take(ops));
                *y = 275.0;
                add_text_unicode(ops, has_cjk, true, 10.0, left, *y, &header_title);
                *y -= 5.0;
                draw_line(ops, left, right, *y);
                *y -= 7.0;
            }
        };

    // Optional Company Logo (top-right, bounded 28mm x 14mm)
    if let Some((px_w, px_h)) = logo
        && px_w > 0
        && px_h > 0
    {
        let nat_w_mm = (px_w as f32) * 25.4 / 72.0;
        let nat_h_mm = (px_h as f32) * 25.4 / 72.0;
        let scale = (28.0 / nat_w_mm).min(14.0 / nat_h_mm).min(1.0);
        let draw_w_mm = nat_w_mm * scale;
        let draw_h_mm = nat_h_mm * scale;
        ops.push(PageOp::Logo {
            x_mm: right - draw_w_mm,
            y_mm: 282.0 - draw_h_mm,
            w_mm: draw_w_mm,
            h_mm: draw_h_mm,
        });
    }

    // Company header
    add_text_unicode(&mut ops, has_cjk, true, 14.0, left, y, &company.name);
    y -= 5.0;
    if let Some(ref reg) = company.registration_number {
        add_text_unicode(
            &mut ops,
            has_cjk,
            false,
            8.0,
            left,
            y,
            &format!("Reg No: {}", reg),
        );
        y -= 4.0;
    }
    let mut addr_parts = vec![];
    if let Some(ref a) = company.address_line1 {
        addr_parts.push(a.clone());
    }
    if let Some(ref a) = company.address_line2 {
        addr_parts.push(a.clone());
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
        addr_parts.push(city_parts.join(", "));
    }
    if !addr_parts.is_empty() {
        add_text_unicode(
            &mut ops,
            has_cjk,
            false,
            8.0,
            left,
            y,
            &addr_parts.join(", "),
        );
        y -= 4.0;
    }

    y -= 4.0;
    draw_line(&mut ops, left, right, y);
    y -= 6.0;

    // Payslip title
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        12.0,
        left,
        y,
        &format!("PAYSLIP - {} {}", month_name, data.period_year),
    );
    y -= 8.0;

    // Employee info
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        left,
        y,
        &format!("Employee: {}", data.employee_name),
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        110.0,
        y,
        &format!("Employee No: {}", data.employee_number),
    );
    y -= 5.0;
    let display_id = data
        .ic_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            data.passport_number
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        });
    if let Some(id_val) = display_id {
        let shown = if company.payslip_mask_sensitive {
            mask_ic(id_val)
        } else {
            id_val.to_string()
        };
        add_text_unicode(
            &mut ops,
            has_cjk,
            false,
            9.0,
            left,
            y,
            &format!("IC / ID: {}", shown),
        );
    }
    if let Some(ref dept) = data.department {
        add_text_unicode(
            &mut ops,
            has_cjk,
            false,
            9.0,
            110.0,
            y,
            &format!("Department: {}", dept),
        );
    }
    y -= 5.0;
    if let Some(ref desig) = data.designation {
        add_text_unicode(
            &mut ops,
            has_cjk,
            false,
            9.0,
            left,
            y,
            &format!("Designation: {}", desig),
        );
    }
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        110.0,
        y,
        &format!("Pay Date: {}", data.pay_date),
    );
    y -= 5.0;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        left,
        y,
        &format!("Pay Period: {} to {}", data.period_start, data.period_end),
    );
    y -= 8.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    // Earnings
    ensure_space(16.0, &mut y, &mut ops, &mut pages);
    add_text_unicode(&mut ops, has_cjk, true, 10.0, left, y, "EARNINGS");
    add_text_right_unicode(&mut ops, has_cjk, true, 10.0, right, y, "RM");
    y -= 6.0;

    for (label, amount) in &sections.earnings {
        if *amount != 0 {
            ensure_space(6.0, &mut y, &mut ops, &mut pages);
            draw_row_f(
                &mut ops,
                has_cjk,
                9.0,
                left + 5.0,
                right,
                y,
                label,
                &sen_to_rm(*amount),
                false,
            );
            y -= 5.0;
        }
    }
    ensure_space(10.0, &mut y, &mut ops, &mut pages);
    draw_line(&mut ops, left, right, y + 1.0);
    y -= 5.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        9.0,
        left,
        right,
        y,
        "TOTAL EARNINGS",
        &sen_to_rm(data.gross_salary),
        true,
    );
    y -= 8.0;

    // Payments (claims)
    if data.total_claims > 0 {
        ensure_space(16.0, &mut y, &mut ops, &mut pages);
        add_text_unicode(&mut ops, has_cjk, true, 10.0, left, y, "PAYMENTS");
        y -= 6.0;
        for (label, amount) in &sections.payments {
            if *amount != 0 {
                ensure_space(6.0, &mut y, &mut ops, &mut pages);
                draw_row_f(
                    &mut ops,
                    has_cjk,
                    9.0,
                    left + 5.0,
                    right,
                    y,
                    label,
                    &sen_to_rm(*amount),
                    false,
                );
                y -= 5.0;
            }
        }
        ensure_space(10.0, &mut y, &mut ops, &mut pages);
        draw_line(&mut ops, left, right, y + 1.0);
        y -= 5.0;
        draw_row_f(
            &mut ops,
            has_cjk,
            9.0,
            left,
            right,
            y,
            "TOTAL PAYMENTS",
            &sen_to_rm(data.total_claims),
            true,
        );
        y -= 8.0;
    }

    // Deductions
    ensure_space(16.0, &mut y, &mut ops, &mut pages);
    add_text_unicode(&mut ops, has_cjk, true, 10.0, left, y, "DEDUCTIONS");
    y -= 6.0;
    for (label, amount) in &sections.deductions {
        if *amount != 0 {
            ensure_space(6.0, &mut y, &mut ops, &mut pages);
            draw_row_f(
                &mut ops,
                has_cjk,
                9.0,
                left + 5.0,
                right,
                y,
                label,
                &format!("-{}", sen_to_rm(*amount)),
                false,
            );
            y -= 5.0;
        }
    }
    ensure_space(10.0, &mut y, &mut ops, &mut pages);
    draw_line(&mut ops, left, right, y + 1.0);
    y -= 5.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        9.0,
        left,
        right,
        y,
        "TOTAL DEDUCTIONS",
        &format!("-{}", sen_to_rm(data.total_deductions)),
        true,
    );
    y -= 10.0;

    // Net Salary
    ensure_space(16.0, &mut y, &mut ops, &mut pages);
    draw_line(&mut ops, left, right, y + 2.0);
    y -= 2.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        11.0,
        left,
        right,
        y,
        "NET SALARY",
        &format!("RM {}", sen_to_rm(data.net_salary)),
        true,
    );
    y -= 4.0;
    draw_line(&mut ops, left, right, y);
    y -= 10.0;

    // Bank info
    if let (Some(bank), Some(acc)) = (&data.bank_name, &data.bank_account_number) {
        ensure_space(10.0, &mut y, &mut ops, &mut pages);
        let acc_display = if company.payslip_mask_sensitive {
            mask_bank_account(acc)
        } else {
            acc.clone()
        };
        add_text_unicode(
            &mut ops,
            has_cjk,
            false,
            8.0,
            left,
            y,
            &format!("Paid by bank transfer: {} (Acc: {})", bank, acc_display),
        );
        y -= 8.0;
    }

    // Employer Contributions
    ensure_space(34.0, &mut y, &mut ops, &mut pages);
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "EMPLOYER CONTRIBUTIONS",
    );
    y -= 6.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        9.0,
        left + 5.0,
        right,
        y,
        "EPF (Employer)",
        &sen_to_rm(data.epf_employer),
        false,
    );
    y -= 5.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        9.0,
        left + 5.0,
        right,
        y,
        "SOCSO (Employer)",
        &sen_to_rm(data.socso_employer),
        false,
    );
    y -= 5.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        9.0,
        left + 5.0,
        right,
        y,
        "EIS (Employer)",
        &sen_to_rm(data.eis_employer),
        false,
    );
    if data.hrdf_levy > 0 {
        y -= 5.0;
        draw_row_f(
            &mut ops,
            has_cjk,
            9.0,
            left + 5.0,
            right,
            y,
            "HRD Corp Levy (Employer)",
            &sen_to_rm(data.hrdf_levy),
            false,
        );
    }
    y -= 5.0;
    draw_line(&mut ops, left, right, y + 1.0);
    y -= 5.0;
    draw_row_f(
        &mut ops,
        has_cjk,
        9.0,
        left,
        right,
        y,
        "TOTAL EMPLOYER COST",
        &sen_to_rm(data.employer_cost.saturating_add(data.hrdf_levy)),
        true,
    );
    y -= 10.0;

    // YTD Summary
    ensure_space(16.0, &mut y, &mut ops, &mut pages);
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        &format!("YEAR-TO-DATE (Jan - Dec {})", data.tax_year),
    );
    y -= 6.0;
    for (label, amount) in &[
        ("YTD Gross", data.ytd_gross),
        ("YTD EPF (Employee)", data.ytd_epf_employee),
        ("YTD SOCSO (Employee)", data.ytd_socso_employee),
        ("YTD EIS (Employee)", data.ytd_eis_employee),
        ("YTD LINDUNG 24 JAM", data.ytd_lindung_24h_employee),
        ("YTD PCB", data.ytd_pcb),
        ("YTD CP38", data.ytd_cp38),
        ("YTD Zakat", data.ytd_zakat),
        ("YTD Net", data.ytd_net),
    ] {
        if *amount > 0 {
            ensure_space(6.0, &mut y, &mut ops, &mut pages);
            draw_row_f(
                &mut ops,
                has_cjk,
                9.0,
                left + 5.0,
                right,
                y,
                label,
                &sen_to_rm(*amount),
                false,
            );
            y -= 5.0;
        }
    }

    // Footer
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        7.0,
        left,
        15.0,
        "This is a computer-generated payslip. No signature is required.",
    );
    pages.push(ops);

    pages
}
