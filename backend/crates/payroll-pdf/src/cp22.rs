use crate::error::PdfError;
use crate::helpers::*;
use crate::types::{Cp22Data, Cp22aData};
use crate::writer::{FontSlot, PageOp, ParsedFontSet, PdfDocBuilder};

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

fn truncate_line(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let head: String = text.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{head}...")
    }
}

pub fn write_kv(
    ops: &mut Vec<PageOp>,
    has_cjk: bool,
    left: f32,
    y: &mut f32,
    label: &str,
    value: &str,
) {
    add_text_unicode(ops, has_cjk, false, 9.0, left + 3.0, *y, label);
    add_text_unicode(
        ops,
        has_cjk,
        false,
        9.0,
        left + 48.0,
        *y,
        &truncate_line(value, 68),
    );
    *y -= 5.2;
}

pub fn render_cp22_pdf(data: &Cp22Data, font_set: &ParsedFontSet) -> Result<Vec<u8>, PdfError> {
    let mut doc = PdfDocBuilder::new(format!("CP22 - {}", data.employee_name));
    let has_cjk = font_set.cjk.is_some();
    let mut ops: Vec<PageOp> = Vec::new();
    let left = 15.0;
    let right = 195.0;
    let mut y = 280.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        14.0,
        left,
        y,
        "BORANG CP22 / FORM CP22",
    );
    y -= 5.0;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        left,
        y,
        "Notification of New Employee (Subsection 83(2) Income Tax Act 1967)",
    );
    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "SECTION A: EMPLOYER PARTICULARS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employer Name:",
        &data.company_name,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employer Tax No (E):",
        &data.company_tax_no,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Registration No:",
        &data.company_reg_no,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Address:",
        &data.company_address,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Contact:",
        &format!("{} / {}", data.company_phone, data.company_email),
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "SECTION B: NEW EMPLOYEE PARTICULARS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Full Name:",
        &data.employee_name,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employee No:",
        &data.employee_number,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "IC / MyKad No:",
        &data.ic_number,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Passport No:",
        &data.passport_number,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Date of Birth:",
        &data.date_of_birth,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Nationality / Residency:",
        &format!("{} ({})", data.nationality, data.residency_status),
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Marital Status / Children:",
        &format!("{} ({} children)", data.marital_status, data.num_children),
    );
    write_kv(&mut ops, has_cjk, left, &mut y, "LHDN TIN:", &data.tax_id);
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "EPF / SOCSO No:",
        &format!("{} / {}", data.epf_number, data.socso_number),
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Residential Address:",
        &data.employee_address,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Contact:",
        &format!("{} / {}", data.phone, data.email),
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "SECTION C: COMMENCEMENT & REMUNERATION",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Date Commenced:",
        &data.date_joined,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Department / Designation:",
        &format!("{} / {}", data.department, data.designation),
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employment Type:",
        &data.employment_type,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Monthly Basic Salary:",
        &format!("RM {}", sen_to_rm(data.basic_salary_sen)),
    );
    y -= 5.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.0,
        left,
        y,
        "EMPLOYER DECLARATION (SUBSECTION 83(2) ITA 1967)",
    );
    y -= 5.0;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.0,
        left,
        y,
        "Submit within 30 days of commencement of employment via LHDN e-CP22 / MyTax.",
    );

    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        7.0,
        left,
        18.0,
        "Generated by PayrollMY — Employer Notification Record (Form CP22)",
    );

    doc.push_page(ops);
    doc.finish(font_set, None)
}

pub fn render_cp22a_pdf(data: &Cp22aData, font_set: &ParsedFontSet) -> Result<Vec<u8>, PdfError> {
    let mut doc = PdfDocBuilder::new(format!(
        "CP22A {} - {}",
        data.tax_year, data.base.employee_name
    ));
    let has_cjk = font_set.cjk.is_some();
    let mut ops: Vec<PageOp> = Vec::new();
    let left = 15.0;
    let right = 195.0;
    let mut y = 280.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        14.0,
        left,
        y,
        "BORANG CP22A / FORM CP22A",
    );
    y -= 5.0;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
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

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "SECTION A: EMPLOYER PARTICULARS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employer Name:",
        &data.base.company_name,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employer Tax No (E):",
        &data.base.company_tax_no,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Registration No:",
        &data.base.company_reg_no,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Address:",
        &data.base.company_address,
    );
    y -= 3.0;
    draw_line(&mut ops, left, right, y);
    y -= 7.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "SECTION B: EMPLOYEE & CESSATION DETAILS",
    );
    y -= 6.0;
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Full Name:",
        &data.base.employee_name,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Employee No / IC:",
        &format!("{} / {}", data.base.employee_number, data.base.ic_number),
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Passport / TIN:",
        &format!("{} / {}", data.base.passport_number, data.base.tax_id),
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Designation:",
        &data.base.designation,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Date Joined:",
        &data.base.date_joined,
    );
    write_kv(
        &mut ops,
        has_cjk,
        left,
        &mut y,
        "Date of Cessation:",
        &data.date_resigned,
    );
    write_kv(
        &mut ops,
        has_cjk,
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
        FontSlot::Bold,
        10.0,
        left,
        y,
        &format!(
            "SECTION C: YEAR {} REMUNERATION & DEDUCTIONS ({} months)",
            data.tax_year, data.months_worked
        ),
    );
    let component_sum = data.ytd_basic
        + data.ytd_allowances
        + data.ytd_bonus
        + data.ytd_commission
        + data.ytd_overtime;
    let other_taxable = (data.ytd_gross
        - data.bik_annual
        - data.vola_annual
        - (component_sum - data.ytd_unpaid_leave - data.ytd_non_taxable))
        .max(0);
    let bik_vola_total = data.bik_annual.saturating_add(data.vola_annual);
    let extra_rows = usize::from(other_taxable != 0)
        + usize::from(data.ytd_unpaid_leave != 0)
        + usize::from(data.ytd_non_taxable != 0)
        + usize::from(bik_vola_total != 0);
    let row_step = if extra_rows > 0 { 4.3 } else { 5.0 };

    y -= 6.0;
    draw_row(
        &mut ops,
        9.0,
        left + 3.0,
        right,
        y,
        "Basic Salary YTD",
        &format!("RM {}", sen_to_rm(data.ytd_basic)),
        false,
    );
    y -= row_step;
    draw_row(
        &mut ops,
        9.0,
        left + 3.0,
        right,
        y,
        "Allowances YTD",
        &format!("RM {}", sen_to_rm(data.ytd_allowances)),
        false,
    );
    y -= row_step;
    draw_row(
        &mut ops,
        9.0,
        left + 3.0,
        right,
        y,
        "Bonus & Commission YTD",
        &format!("RM {}", sen_to_rm(data.ytd_bonus + data.ytd_commission)),
        false,
    );
    y -= row_step;
    draw_row(
        &mut ops,
        9.0,
        left + 3.0,
        right,
        y,
        "Overtime YTD",
        &format!("RM {}", sen_to_rm(data.ytd_overtime)),
        false,
    );
    if other_taxable != 0 {
        y -= row_step;
        draw_row(
            &mut ops,
            9.0,
            left + 3.0,
            right,
            y,
            "Other Taxable Remuneration YTD",
            &format!("RM {}", sen_to_rm(other_taxable)),
            false,
        );
    }
    if data.ytd_unpaid_leave != 0 {
        y -= row_step;
        draw_row(
            &mut ops,
            9.0,
            left + 3.0,
            right,
            y,
            "Less: Unpaid Leave YTD",
            &format!("-RM {}", sen_to_rm(data.ytd_unpaid_leave)),
            false,
        );
    }
    if data.ytd_non_taxable != 0 {
        y -= row_step;
        draw_row(
            &mut ops,
            9.0,
            left + 3.0,
            right,
            y,
            "Less: Tax-Exempt Allowances YTD",
            &format!("-RM {}", sen_to_rm(data.ytd_non_taxable)),
            false,
        );
    }
    if bik_vola_total != 0 {
        y -= row_step;
        draw_row(
            &mut ops,
            9.0,
            left + 3.0,
            right,
            y,
            "Benefits-in-Kind & VOLA YTD",
            &format!("RM {}", sen_to_rm(bik_vola_total)),
            false,
        );
    }
    y -= 5.2;
    draw_row(
        &mut ops,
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
        FontSlot::Bold,
        9.0,
        left,
        y,
        "EMPLOYER DECLARATION (SUBSECTION 83(3) ITA 1967)",
    );
    y -= 5.0;
    add_text(
        &mut ops,
        FontSlot::Regular,
        8.0,
        left,
        y,
        "Notify LHDN via e-SPC at least 30 days before cessation when tax clearance applies.",
    );

    add_text(
        &mut ops,
        FontSlot::Regular,
        7.0,
        left,
        18.0,
        &format!(
            "Generated by PayrollMY — Cessation Notification Record (Form CP22A, {})",
            data.tax_year
        ),
    );

    doc.push_page(ops);
    doc.finish(font_set, None)
}
