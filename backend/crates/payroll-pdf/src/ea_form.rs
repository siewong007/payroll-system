use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;

use crate::error::PdfError;
use crate::helpers::*;
use crate::types::{EaFormData, FormESummary};
use crate::writer::{BatchFontCache, FontSlot, PageOp, ParsedFontSet, PdfDocBuilder};

pub fn safe_ea_filename(year: i32, employee_number: &str) -> String {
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
    format!(
        "EA_Form_{}_{}.pdf",
        year,
        if safe_emp.is_empty() {
            "employee"
        } else {
            &safe_emp
        }
    )
}

fn build_ea_form_doc(data: &EaFormData, has_cjk: bool) -> Result<PdfDocBuilder, PdfError> {
    let mut doc = PdfDocBuilder::new(format!(
        "EA Form {} - {}",
        data.tax_year, data.employee_name
    ));

    let mut ops: Vec<PageOp> = Vec::new();
    let left = 15.0;
    let right = 195.0;
    let mid = 105.0;
    let mut y = 282.0;

    // Header (C.P.8A)
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        13.0,
        left,
        y,
        "C.P.8A (Pin.) — BORANG EA / FORM EA",
    );
    y -= 4.8;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left,
        y,
        &format!(
            "Penyata Saraan Daripada Penggajian / Statement of Remuneration — Year Ended 31 Dec {}",
            data.tax_year
        ),
    );
    y -= 4.0;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        7.5,
        left,
        y,
        &format!(
            "Employer: {} | Employer E-No: {} | Reg No: {} | EPF No: {}",
            data.company_name, data.company_tax_no, data.company_reg_no, data.company_epf_no
        ),
    );
    y -= 4.5;
    draw_line(&mut ops, left, right, y);
    y -= 6.5;

    // SECTION A: Employee Particulars
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.5,
        left,
        y,
        "SECTION A: PARTICULARS OF EMPLOYEE / BUTIRAN PEKERJA",
    );
    y -= 5.2;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 2.0,
        y,
        "1. Full Name:",
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 35.0,
        y,
        &data.employee_name,
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        mid,
        y,
        &format!("Staff No: {}", data.employee_number),
    );
    y -= 4.6;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 2.0,
        y,
        "2. Designation:",
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 35.0,
        y,
        &data.designation,
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        mid,
        y,
        &format!("IC / Passport: {}", data.ic_number),
    );
    y -= 4.6;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 2.0,
        y,
        "3. TIN (No. Cukai):",
    );
    add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 35.0, y, &data.tax_id);
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        mid,
        y,
        &format!("EPF No: {} | SOCSO: {}", data.epf_number, data.socso_number),
    );
    y -= 4.6;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 2.0,
        y,
        &format!("4. Children for Relief: {}", data.num_children),
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        mid,
        y,
        &format!(
            "Commenced: {}{}",
            data.date_joined,
            data.date_resigned
                .as_deref()
                .map(|d| format!(" | Ceased: {d}"))
                .unwrap_or_default()
        ),
    );
    y -= 4.6;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.0,
        left + 2.0,
        y,
        &format!("5. Address: {}", data.employee_address),
    );
    y -= 5.5;
    draw_line(&mut ops, left, right, y);
    y -= 6.5;

    // SECTION B: Employment Income, Benefits and Living Accommodation
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.5,
        left,
        y,
        "SECTION B: EMPLOYMENT INCOME, BENEFITS AND LIVING ACCOMMODATION",
    );
    y -= 5.5;

    let mut section_b: Vec<(&str, &str, i64)> = vec![
        (
            "1(a)",
            "Gross salary, wages, overtime, commission",
            data.ytd_basic + data.ytd_overtime + data.ytd_commission,
        ),
        (
            "1(b)",
            "Allowances / Fees / Service charge",
            data.ytd_allowances,
        ),
        (
            "1(c)",
            "Gross tips, perquisites, bonus",
            data.ytd_bonus + data.ea_box_b1d_gratuity,
        ),
    ];
    if data.ytd_unpaid_leave != 0 {
        section_b.push((
            "1(d)",
            "Less: Unpaid leave wage deduction",
            -data.ytd_unpaid_leave,
        ));
    }
    if data.ytd_non_taxable != 0 {
        section_b.push((
            "1(e)",
            "Less: Tax-exempt allowances (see Section F)",
            -data.ytd_non_taxable,
        ));
    }
    let unclassified = unclassified_earnings(
        data.ytd_gross + data.ytd_unpaid_leave + data.ytd_non_taxable
            - data.bik_annual
            - data.vola_annual
            - data.ea_box_b1d_gratuity,
        data.ytd_basic,
        data.ytd_allowances,
        data.ytd_overtime,
        data.ytd_bonus,
        data.ytd_commission,
    )
    .max(0);
    if unclassified != 0 {
        section_b.push(("1(f)", "Other employment remuneration", unclassified));
    }
    section_b.push(("2", "Value of benefits-in-kind (BIK)", data.bik_annual));
    section_b.push((
        "3",
        "Value of living accommodation (VOLA)",
        data.vola_annual,
    ));

    for (code, label, amount) in &section_b {
        add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 2.0, y, code);
        add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 14.0, y, label);
        add_text_right_unicode(
            &mut ops,
            has_cjk,
            false,
            8.5,
            right,
            y,
            &format!("RM {}", sen_to_rm(*amount)),
        );
        y -= 4.6;
    }

    y -= 1.0;
    draw_line(&mut ops, mid + 20.0, right, y + 1.0);
    y -= 4.8;
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        8.8,
        left + 2.0,
        y,
        "TOTAL TAXABLE EMPLOYMENT INCOME (SECTIONS B)",
    );
    add_text_right_unicode(
        &mut ops,
        has_cjk,
        true,
        8.8,
        right,
        y,
        &format!("RM {}", sen_to_rm(data.ytd_gross)),
    );
    y -= 5.8;
    draw_line(&mut ops, left, right, y);
    y -= 6.5;

    // SECTION C: Pension / Annuities
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.5,
        left,
        y,
        "SECTION C: PENSION / ANNUITIES OR OTHER PERIODICAL PAYMENTS",
    );
    y -= 5.0;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 2.0,
        y,
        "Total Pension & Annuities:",
    );
    add_text_right_unicode(&mut ops, has_cjk, false, 8.5, right, y, "RM 0.00");
    y -= 5.5;
    draw_line(&mut ops, left, right, y);
    y -= 6.5;

    // SECTION D: Total Tax Deductions
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.5,
        left,
        y,
        "SECTION D: TOTAL DEDUCTIONS / JUMLAH POTONGAN CUKAI",
    );
    y -= 5.2;
    for (code, label, amount) in [
        (
            "D1",
            "Monthly Tax Deductions (PCB/MTD) remitted to LHDN",
            data.ytd_pcb,
        ),
        ("D2", "CP38 Tax Arrears Deductions", data.ytd_cp38),
        ("D3", "Zakat paid via salary deduction", data.ytd_zakat),
    ] {
        add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 2.0, y, code);
        add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 14.0, y, label);
        add_text_right_unicode(
            &mut ops,
            has_cjk,
            false,
            8.5,
            right,
            y,
            &format!("RM {}", sen_to_rm(amount)),
        );
        y -= 4.6;
    }
    y -= 5.0;
    draw_line(&mut ops, left, right, y);
    y -= 6.5;

    // SECTION E: Approved Funds / PERKESO Contributions by Employee
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.5,
        left,
        y,
        "SECTION E: CONTRIBUTIONS PAID BY EMPLOYEE TO APPROVED PROVIDENT FUNDS & PERKESO",
    );
    y -= 5.2;
    let socso_eis_total =
        data.ytd_socso_employee + data.ytd_eis_employee + data.ytd_lindung_24h_employee;
    for (code, label, amount) in [
        (
            "E1",
            "EPF / KWSP (Employee Contribution)",
            data.ytd_epf_employee,
        ),
        (
            "E2",
            "SOCSO, EIS & LINDUNG 24/7 (Employee Contribution)",
            socso_eis_total,
        ),
    ] {
        add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 2.0, y, code);
        add_text_unicode(&mut ops, has_cjk, false, 8.5, left + 14.0, y, label);
        add_text_right_unicode(
            &mut ops,
            has_cjk,
            false,
            8.5,
            right,
            y,
            &format!("RM {}", sen_to_rm(amount)),
        );
        y -= 4.6;
    }
    y -= 5.0;
    draw_line(&mut ops, left, right, y);
    y -= 6.5;

    // SECTION F: Total Tax-Exempt Allowances / Perquisites / Gifts / Benefits
    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        9.5,
        left,
        y,
        "SECTION F: TOTAL TAX-EXEMPT ALLOWANCES / PERQUISITES / GIFTS / BENEFITS",
    );
    y -= 5.2;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left + 2.0,
        y,
        "Total Tax-Exempt Allowances / Elaun Dikecualikan Cukai:",
    );
    add_text_right_unicode(
        &mut ops,
        has_cjk,
        true,
        8.5,
        right,
        y,
        &format!("RM {}", sen_to_rm(data.ea_box_f_exempt)),
    );

    let total_deductions = [
        data.ytd_epf_employee,
        data.ytd_socso_employee,
        data.ytd_eis_employee,
        data.ytd_lindung_24h_employee,
        data.ytd_pcb,
        data.ytd_cp38,
        data.ytd_zakat,
    ]
    .into_iter()
    .try_fold(0i64, i64::checked_add)
    .ok_or_else(|| PdfError::Overflow("EA deduction total overflow".into()))?;
    let net = data
        .ytd_gross
        .checked_sub(total_deductions)
        .ok_or_else(|| PdfError::Overflow("EA net remuneration overflow".into()))?;
    y -= 6.5;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.0,
        left + 2.0,
        y,
        &format!(
            "Months Employed in {}: {} | Net Remuneration after Statutory Deductions: RM {}",
            data.tax_year,
            data.months_worked,
            sen_to_rm(net)
        ),
    );

    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        7.0,
        left,
        20.0,
        "Prepared pursuant to Subsection 83(1A), Income Tax Act 1967 (Borang C.P.8A).",
    );
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        7.0,
        left,
        15.0,
        &format!(
            "Generated by PayrollMY for Year of Assessment {}",
            data.tax_year
        ),
    );

    doc.push_page(ops);
    Ok(doc)
}

pub fn render_ea_form_pdf(
    data: &EaFormData,
    font_set: &ParsedFontSet,
) -> Result<Vec<u8>, PdfError> {
    let doc = build_ea_form_doc(data, font_set.cjk.is_some())?;
    doc.finish(font_set, None)
}

pub fn render_batch_ea_zip(
    year: i32,
    items: &[EaFormData],
    font_set: &ParsedFontSet,
    on_progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<u8>, PdfError> {
    if items.is_empty() {
        return Err(PdfError::Empty(
            "No EA form records found for the selected tax year".into(),
        ));
    }

    let total = items.len();
    let has_cjk = font_set.cjk.is_some();
    let mut docs = Vec::with_capacity(total);
    let mut union_gids: BTreeMap<FontSlot, BTreeMap<u16, char>> = BTreeMap::new();
    for data in items {
        let doc = build_ea_form_doc(data, has_cjk)?;
        doc.collect_used_gids(font_set, &mut union_gids)?;
        docs.push(doc);
    }
    let font_cache = BatchFontCache::build(&union_gids, font_set)?;

    let mut buf = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buf);
        // Individual PDFs already flate-compress their font, image, and content streams.
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut seen_names = HashSet::new();

        for (idx, (data, doc)) in items.iter().zip(docs).enumerate() {
            let pdf = doc.finish_with_cache(font_set, &font_cache, None)?;
            let base = safe_ea_filename(year, &data.employee_number);
            let mut filename = base.clone();
            let mut suffix = 2usize;
            while !seen_names.insert(filename.clone()) {
                let stem = base.strip_suffix(".pdf").unwrap_or(&base);
                filename = format!("{stem}_{suffix}.pdf");
                suffix += 1;
            }
            writer
                .start_file(&filename, options)
                .map_err(|e| PdfError::Zip(format!("EA ZIP error: {e}")))?;
            writer
                .write_all(&pdf)
                .map_err(|e| PdfError::Zip(format!("EA ZIP write error: {e}")))?;
            on_progress(idx + 1, total);
        }

        writer
            .finish()
            .map_err(|e| PdfError::Zip(format!("EA ZIP finish error: {e}")))?;
    }
    Ok(buf.into_inner())
}

pub fn render_form_e_pdf(
    summary: &FormESummary,
    font_set: &ParsedFontSet,
) -> Result<Vec<u8>, PdfError> {
    let mut doc = PdfDocBuilder::new(format!(
        "Borang E {} - {}",
        summary.tax_year, summary.employer_name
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
        "BORANG E / FORM E — EMPLOYER ANNUAL RETURN",
    );
    y -= 5.2;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        left,
        y,
        &format!(
            "Penyata Oleh Majikan (Seksyen 83(1) Akta Cukai Pendapatan 1967) — Year {}",
            summary.tax_year
        ),
    );
    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "PART A: EMPLOYER PARTICULARS",
    );
    y -= 6.0;
    for (label, value) in [
        ("Employer Name:", summary.employer_name.as_str()),
        (
            "Employer E-File Tax No:",
            summary.employer_tax_number.as_deref().unwrap_or("-"),
        ),
        (
            "SSM Registration No:",
            summary
                .employer_registration_number
                .as_deref()
                .unwrap_or("-"),
        ),
    ] {
        add_text_unicode(&mut ops, has_cjk, false, 9.0, left + 3.0, y, label);
        add_text_unicode(&mut ops, has_cjk, false, 9.0, left + 52.0, y, value);
        y -= 5.2;
    }

    y -= 4.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    add_text_unicode(
        &mut ops,
        has_cjk,
        true,
        10.0,
        left,
        y,
        "PART B: C.P.8D REMUNERATION & TAX DEDUCTION SUMMARY",
    );
    y -= 6.5;

    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        9.0,
        left + 3.0,
        y,
        "Number of Employees in C.P.8D Schedule",
    );
    add_text_right_unicode(
        &mut ops,
        has_cjk,
        true,
        9.0,
        right,
        y,
        &summary.total_employees.to_string(),
    );
    y -= 5.5;

    for (label, amt) in [
        ("Total Gross Remuneration", summary.total_gross_remuneration),
        (
            "Total EPF Employee Contributions",
            summary.total_epf_employee,
        ),
        ("Total Monthly Tax Deductions (PCB/MTD)", summary.total_pcb),
        ("Total CP38 Arrears Deductions", summary.total_cp38),
        ("Total Zakat via Salary Deduction", summary.total_zakat),
    ] {
        add_text_unicode(&mut ops, has_cjk, false, 9.0, left + 3.0, y, label);
        add_text_right_unicode(
            &mut ops,
            has_cjk,
            false,
            9.0,
            right,
            y,
            &format!("RM {}", sen_to_rm(amt)),
        );
        y -= 5.5;
    }

    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    add_text_unicode(&mut ops, has_cjk, true, 9.5, left, y, "DECLARATION");
    y -= 5.2;
    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        8.5,
        left,
        y,
        "Submit Borang E together with Form C.P.8D electronically via LHDN MyTax e-Filing by 31 March.",
    );

    add_text_unicode(
        &mut ops,
        has_cjk,
        false,
        7.0,
        left,
        16.0,
        &format!(
            "Generated by PayrollMY — Form E Cover Summary for YA {}",
            summary.tax_year
        ),
    );

    doc.push_page(ops);
    doc.finish(font_set, None)
}
