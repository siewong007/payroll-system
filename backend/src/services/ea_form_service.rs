use printpdf::*;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::ea_form::EaFormData;
use crate::repositories::reads::ea_form as ea_reads;
use crate::services::pdf_helpers::*;

pub use crate::models::ea_form::EaEmployeeSummary;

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

pub async fn generate_batch_ea_zip(
    pool: &PgPool,
    company_id: Uuid,
    year: i32,
) -> AppResult<Vec<u8>> {
    let employees = list_employees_for_ea(pool, company_id, year).await?;
    if employees.is_empty() {
        return Err(AppError::NotFound(
            "No EA form records found for the selected tax year".into(),
        ));
    }

    let mut items = Vec::with_capacity(employees.len());
    for emp in employees {
        items.push(get_ea_form_data(pool, company_id, emp.employee_id, year).await?);
    }

    crate::services::payslip_pdf_service::run_pdf_render(move || {
        use std::collections::HashSet;
        use std::io::{Cursor, Write};
        use zip::write::SimpleFileOptions;

        let mut buf = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            let mut seen_names = HashSet::new();

            for data in &items {
                let pdf = generate_ea_form_pdf(data)?;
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
                    .map_err(|e| AppError::Internal(format!("EA ZIP error: {e}")))?;
                writer
                    .write_all(&pdf)
                    .map_err(|e| AppError::Internal(format!("EA ZIP write error: {e}")))?;
            }

            writer
                .finish()
                .map_err(|e| AppError::Internal(format!("EA ZIP finish error: {e}")))?;
        }
        Ok(buf.into_inner())
    })
    .await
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

    Ok(EaFormData {
        company_name: company.name,
        company_reg_no: company.registration_number.unwrap_or_default(),
        company_tax_no: company.tax_number.unwrap_or_default(),
        company_epf_no: company.epf_number.unwrap_or_default(),
        company_address: company_addr.join(", "),
        employee_name: emp.full_name,
        employee_number: emp.employee_number,
        ic_number: emp.ic_number.unwrap_or_default(),
        tax_id: emp.tax_identification_number.unwrap_or_default(),
        epf_number: emp.epf_number.unwrap_or_default(),
        socso_number: emp.socso_number.unwrap_or_default(),
        employee_address: emp_addr.join(", "),
        date_joined: emp.date_joined.to_string(),
        ytd_basic: agg.ytd_basic,
        ytd_allowances: agg.ytd_allowances,
        ytd_bonus: agg.ytd_bonus,
        ytd_commission: agg.ytd_commission,
        ytd_overtime: agg.ytd_overtime,
        ytd_unpaid_leave: agg.ytd_unpaid_leave,
        ytd_non_taxable: agg.ytd_non_taxable,
        ytd_gross: agg.ytd_gross,
        ytd_epf_employee: agg.ytd_epf_employee,
        ytd_socso_employee: agg.ytd_socso_employee,
        ytd_eis_employee: agg.ytd_eis_employee,
        ytd_lindung_24h_employee: agg.ytd_lindung_24h_employee,
        ytd_pcb: agg.ytd_pcb,
        ytd_cp38: agg.ytd_cp38,
        ytd_zakat: agg.ytd_zakat,
        tax_year: year,
        months_worked: agg.months_worked as i32,
    })
}

pub fn generate_ea_form_pdf(data: &EaFormData) -> AppResult<Vec<u8>> {
    let font = PdfFontHandle::Builtin(BuiltinFont::Helvetica);
    let bold = PdfFontHandle::Builtin(BuiltinFont::HelveticaBold);

    let mut ops: Vec<Op> = Vec::new();
    let left = 15.0;
    let right = 195.0;
    let mid = 105.0;
    let mut y = 280.0;

    // Title
    add_text(&mut ops, &bold, 14.0, left, y, "BORANG EA / FORM EA");
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left,
        y,
        &format!(
            "Statement of Remuneration from Employment - Year {}",
            data.tax_year
        ),
    );
    y -= 4.0;
    add_text(
        &mut ops,
        &font,
        8.0,
        left,
        y,
        "Penyata Saraan Daripada Penggajian (Subseksyen 83(1A) Akta Cukai Pendapatan 1967)",
    );
    y -= 6.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    // Section A: Employer details
    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION A: EMPLOYER DETAILS / BUTIRAN MAJIKAN",
    );
    y -= 6.0;
    add_text(&mut ops, &font, 9.0, left + 3.0, y, "Employer Name:");
    add_text(&mut ops, &font, 9.0, left + 36.0, y, &data.company_name);
    y -= 5.0;
    add_text(&mut ops, &font, 9.0, left + 3.0, y, "Employer Tax No:");
    add_text(&mut ops, &font, 9.0, left + 36.0, y, &data.company_tax_no);
    add_text(
        &mut ops,
        &font,
        9.0,
        mid,
        y,
        &format!("EPF Ref No: {}", data.company_epf_no),
    );
    y -= 5.0;
    add_text(&mut ops, &font, 9.0, left + 3.0, y, "Reg No:");
    add_text(&mut ops, &font, 9.0, left + 36.0, y, &data.company_reg_no);
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left + 3.0,
        y,
        &format!("Address: {}", data.company_address),
    );
    y -= 8.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    // Section B: Employee details
    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION B: EMPLOYEE DETAILS / BUTIRAN PEKERJA",
    );
    y -= 6.0;
    add_text(&mut ops, &font, 9.0, left + 3.0, y, "Employee Name:");
    add_text(&mut ops, &font, 9.0, left + 36.0, y, &data.employee_name);
    y -= 5.0;
    add_text(&mut ops, &font, 9.0, left + 3.0, y, "IC Number:");
    add_text(&mut ops, &font, 9.0, left + 36.0, y, &data.ic_number);
    add_text(
        &mut ops,
        &font,
        9.0,
        mid,
        y,
        &format!("Tax Ref No: {}", data.tax_id),
    );
    y -= 5.0;
    add_text(&mut ops, &font, 9.0, left + 3.0, y, "EPF Number:");
    add_text(&mut ops, &font, 9.0, left + 36.0, y, &data.epf_number);
    add_text(
        &mut ops,
        &font,
        9.0,
        mid,
        y,
        &format!("SOCSO No: {}", data.socso_number),
    );
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left + 3.0,
        y,
        &format!("Address: {}", data.employee_address),
    );
    y -= 5.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left + 3.0,
        y,
        &format!("Date Commenced Employment: {}", data.date_joined),
    );
    y -= 8.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    // Section C: Employment income
    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION C: EMPLOYMENT INCOME / PENDAPATAN PENGGAJIAN",
    );
    y -= 7.0;

    let mut income_items: Vec<(&str, &str, i64)> = vec![
        ("1", "Salary / Wages / Gaji / Upah", data.ytd_basic),
        ("2", "Allowances / Elaun", data.ytd_allowances),
        ("3", "Bonus / Bonus", data.ytd_bonus),
        ("4", "Commission / Komisen", data.ytd_commission),
        ("5", "Overtime / Kerja Lebih Masa", data.ytd_overtime),
    ];

    if data.ytd_unpaid_leave != 0 {
        income_items.push((
            "6",
            "Less: Unpaid Leave / Cuti Tanpa Gaji",
            -data.ytd_unpaid_leave,
        ));
    }
    if data.ytd_non_taxable != 0 {
        income_items.push((
            "7",
            "Less: Tax-Exempt Allowances (See Sec. G)",
            -data.ytd_non_taxable,
        ));
    }

    let unclassified = unclassified_earnings(
        data.ytd_gross + data.ytd_unpaid_leave + data.ytd_non_taxable,
        data.ytd_basic,
        data.ytd_allowances,
        data.ytd_overtime,
        data.ytd_bonus,
        data.ytd_commission,
    );
    if unclassified != 0 {
        income_items.push(("8", "Other Remuneration / Saraan Lain", unclassified));
    }

    for (num, label, amount) in &income_items {
        add_text(&mut ops, &font, 9.0, left + 3.0, y, num);
        add_text(&mut ops, &font, 9.0, left + 12.0, y, label);
        add_text_right(
            &mut ops,
            &font,
            9.0,
            right,
            y,
            &format!("RM {}", sen_to_rm(*amount)),
        );
        y -= 5.0;
    }

    y -= 2.0;
    draw_line(&mut ops, mid + 20.0, right, y + 1.0);
    y -= 5.0;
    add_text(
        &mut ops,
        &bold,
        9.0,
        left + 3.0,
        y,
        "TOTAL EMPLOYMENT INCOME",
    );
    add_text_right(
        &mut ops,
        &bold,
        9.0,
        right,
        y,
        &format!("RM {}", sen_to_rm(data.ytd_gross)),
    );
    y -= 8.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    // Section D: Deductions
    add_text(
        &mut ops,
        &bold,
        10.0,
        left,
        y,
        "SECTION D: DEDUCTIONS / POTONGAN",
    );
    y -= 7.0;

    let mut deduction_items: Vec<(&str, &str, i64)> = vec![
        ("1", "EPF / KWSP (Employee)", data.ytd_epf_employee),
        ("2", "SOCSO / PERKESO (Employee)", data.ytd_socso_employee),
        ("3", "EIS / SIP (Employee)", data.ytd_eis_employee),
    ];
    if data.ytd_lindung_24h_employee > 0 {
        deduction_items.push((
            "4",
            "LINDUNG 24 JAM (SKBBK) (Employee)",
            data.ytd_lindung_24h_employee,
        ));
    }
    let pcb_num = if data.ytd_lindung_24h_employee > 0 {
        "5"
    } else {
        "4"
    };
    deduction_items.push((pcb_num, "Income Tax Deducted (PCB/MTD)", data.ytd_pcb));
    if data.ytd_cp38 > 0 {
        let cp38_num = if data.ytd_lindung_24h_employee > 0 {
            "6"
        } else {
            "5"
        };
        deduction_items.push((cp38_num, "CP38 Tax Arrears Deduction", data.ytd_cp38));
    }
    let zakat_num = match (data.ytd_lindung_24h_employee > 0, data.ytd_cp38 > 0) {
        (true, true) => "7",
        (true, false) | (false, true) => "6",
        (false, false) => "5",
    };
    deduction_items.push((zakat_num, "Zakat", data.ytd_zakat));

    for (num, label, amount) in &deduction_items {
        add_text(&mut ops, &font, 9.0, left + 3.0, y, num);
        add_text(&mut ops, &font, 9.0, left + 12.0, y, label);
        add_text_right(
            &mut ops,
            &font,
            9.0,
            right,
            y,
            &format!("RM {}", sen_to_rm(*amount)),
        );
        y -= 5.0;
    }

    y -= 2.0;
    draw_line(&mut ops, mid + 20.0, right, y + 1.0);
    y -= 5.0;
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
    .ok_or_else(|| AppError::Internal("EA deduction total overflow".into()))?;
    add_text(&mut ops, &bold, 9.0, left + 3.0, y, "TOTAL DEDUCTIONS");
    add_text_right(
        &mut ops,
        &bold,
        9.0,
        right,
        y,
        &format!("RM {}", sen_to_rm(total_deductions)),
    );
    y -= 8.0;
    draw_line(&mut ops, left, right, y);
    y -= 8.0;

    // Section E: Summary
    add_text(&mut ops, &bold, 10.0, left, y, "SECTION E: SUMMARY");
    y -= 7.0;
    add_text(
        &mut ops,
        &font,
        9.0,
        left + 3.0,
        y,
        &format!(
            "Months of Employment in {}: {}",
            data.tax_year, data.months_worked
        ),
    );
    y -= 5.0;
    let net = data
        .ytd_gross
        .checked_sub(total_deductions)
        .ok_or_else(|| AppError::Internal("EA net remuneration overflow".into()))?;
    add_text(&mut ops, &bold, 9.0, left + 3.0, y, "Net Remuneration:");
    add_text_right(
        &mut ops,
        &bold,
        9.0,
        right,
        y,
        &format!("RM {}", sen_to_rm(net)),
    );

    let mut pages: Vec<PdfPage> = Vec::new();
    let draw_footer = |ops: &mut Vec<Op>| {
        add_text(
            ops,
            &font,
            7.0,
            left,
            20.0,
            "This is a computer-generated EA Form. No signature is required.",
        );
        add_text(
            ops,
            &font,
            7.0,
            left,
            15.0,
            &format!("Generated by PayrollMY for tax year {}", data.tax_year),
        );
    };

    if data.ytd_non_taxable > 0 {
        if y < 46.0 {
            draw_footer(&mut ops);
            pages.push(PdfPage::new(Mm(210.0), Mm(297.0), ops));
            ops = Vec::new();
            y = 275.0;
        } else {
            y -= 8.0;
            draw_line(&mut ops, left, right, y);
            y -= 7.0;
        }
        add_text(
            &mut ops,
            &bold,
            10.0,
            left,
            y,
            "SECTION G: TAX-EXEMPT ALLOWANCES / PERQUISITES",
        );
        y -= 6.0;
        add_text(
            &mut ops,
            &font,
            9.0,
            left + 3.0,
            y,
            "Total Tax-Exempt Allowances / Elaun Dikecualikan Cukai",
        );
        add_text_right(
            &mut ops,
            &font,
            9.0,
            right,
            y,
            &format!("RM {}", sen_to_rm(data.ytd_non_taxable)),
        );
    }

    draw_footer(&mut ops);
    pages.push(PdfPage::new(Mm(210.0), Mm(297.0), ops));

    let mut doc = PdfDocument::new(&format!(
        "EA Form {} - {}",
        data.tax_year, data.employee_name
    ));
    doc.pages.extend(pages);

    let mut warnings = Vec::new();
    let bytes = doc.save(&PdfSaveOptions::default(), &mut warnings);
    Ok(bytes)
}
