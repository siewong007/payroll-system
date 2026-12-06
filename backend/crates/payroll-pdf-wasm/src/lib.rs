use std::cell::RefCell;

use payroll_pdf::{
    BulkPayslipsRenderPayload, Cp22Data, Cp22aData, EaFormData, FormESummary, ParsedFontSet,
    PayslipRenderPayload,
};
use wasm_bindgen::prelude::*;

thread_local! {
    static CACHED_FONTS: RefCell<Option<ParsedFontSet>> = const { RefCell::new(None) };
}

fn js_err(message: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&message.to_string())
}

fn init_fonts_inner(
    regular_font: &[u8],
    bold_font: &[u8],
    cjk_font: Option<&[u8]>,
) -> Result<(), String> {
    let parsed = ParsedFontSet::from_bytes(regular_font, bold_font, cjk_font)
        .map_err(|e| e.to_string())?
        .with_strict_glyphs(true);
    CACHED_FONTS.with(|slot| {
        *slot.borrow_mut() = Some(parsed);
    });
    Ok(())
}

fn with_cached_fonts<R>(f: impl FnOnce(&ParsedFontSet) -> Result<R, String>) -> Result<R, String> {
    CACHED_FONTS.with(|slot| {
        let borrow = slot.borrow();
        let fonts = borrow
            .as_ref()
            .ok_or_else(|| "PDF fonts are not initialized".to_string())?;
        f(fonts)
    })
}

fn render_payslip_inner(payload_json: &str, logo: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let payload: PayslipRenderPayload =
        serde_json::from_str(payload_json).map_err(|e| format!("Invalid payslip JSON: {e}"))?;
    with_cached_fonts(|fonts| {
        payroll_pdf::render_payslip_pdf(&payload, fonts, logo).map_err(|e| e.to_string())
    })
}

fn render_bulk_payslips_inner(
    payload_json: &str,
    logo: Option<&[u8]>,
    on_progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<u8>, String> {
    let payload: BulkPayslipsRenderPayload = serde_json::from_str(payload_json)
        .map_err(|e| format!("Invalid bulk payslips JSON: {e}"))?;
    with_cached_fonts(|fonts| {
        payroll_pdf::render_bulk_payslips_pdf(&payload, fonts, logo, on_progress)
            .map_err(|e| e.to_string())
    })
}

fn render_ea_form_inner(data_json: &str) -> Result<Vec<u8>, String> {
    let data: EaFormData =
        serde_json::from_str(data_json).map_err(|e| format!("Invalid EA form JSON: {e}"))?;
    with_cached_fonts(|fonts| {
        payroll_pdf::render_ea_form_pdf(&data, fonts).map_err(|e| e.to_string())
    })
}

fn render_batch_ea_zip_inner(
    year: i32,
    items_json: &str,
    on_progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<u8>, String> {
    let items: Vec<EaFormData> =
        serde_json::from_str(items_json).map_err(|e| format!("Invalid batch EA JSON: {e}"))?;
    with_cached_fonts(|fonts| {
        payroll_pdf::render_batch_ea_zip(year, &items, fonts, on_progress)
            .map_err(|e| e.to_string())
    })
}

fn render_form_e_inner(summary_json: &str) -> Result<Vec<u8>, String> {
    let summary: FormESummary =
        serde_json::from_str(summary_json).map_err(|e| format!("Invalid Form E JSON: {e}"))?;
    with_cached_fonts(|fonts| {
        payroll_pdf::render_form_e_pdf(&summary, fonts).map_err(|e| e.to_string())
    })
}

fn render_cp22_inner(data_json: &str) -> Result<Vec<u8>, String> {
    let data: Cp22Data =
        serde_json::from_str(data_json).map_err(|e| format!("Invalid CP22 JSON: {e}"))?;
    with_cached_fonts(|fonts| payroll_pdf::render_cp22_pdf(&data, fonts).map_err(|e| e.to_string()))
}

fn render_cp22a_inner(data_json: &str) -> Result<Vec<u8>, String> {
    let data: Cp22aData =
        serde_json::from_str(data_json).map_err(|e| format!("Invalid CP22A JSON: {e}"))?;
    with_cached_fonts(|fonts| {
        payroll_pdf::render_cp22a_pdf(&data, fonts).map_err(|e| e.to_string())
    })
}

#[wasm_bindgen]
pub fn init_fonts(
    regular_font: &[u8],
    bold_font: &[u8],
    cjk_font: Option<Vec<u8>>,
) -> Result<(), JsValue> {
    init_fonts_inner(regular_font, bold_font, cjk_font.as_deref()).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_payslip_pdf(payload_json: &str, logo: Option<Vec<u8>>) -> Result<Vec<u8>, JsValue> {
    render_payslip_inner(payload_json, logo.as_deref()).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_bulk_payslips_pdf(
    payload_json: &str,
    logo: Option<Vec<u8>>,
    on_progress: Option<js_sys::Function>,
) -> Result<Vec<u8>, JsValue> {
    let mut cb = |done: usize, total: usize| {
        if let Some(ref func) = on_progress {
            let _ = func.call2(
                &JsValue::NULL,
                &JsValue::from(done as u32),
                &JsValue::from(total as u32),
            );
        }
    };
    render_bulk_payslips_inner(payload_json, logo.as_deref(), &mut cb).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_ea_form_pdf(data_json: &str) -> Result<Vec<u8>, JsValue> {
    render_ea_form_inner(data_json).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_batch_ea_zip(
    year: i32,
    items_json: &str,
    on_progress: Option<js_sys::Function>,
) -> Result<Vec<u8>, JsValue> {
    let mut cb = |done: usize, total: usize| {
        if let Some(ref func) = on_progress {
            let _ = func.call2(
                &JsValue::NULL,
                &JsValue::from(done as u32),
                &JsValue::from(total as u32),
            );
        }
    };
    render_batch_ea_zip_inner(year, items_json, &mut cb).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_form_e_pdf(summary_json: &str) -> Result<Vec<u8>, JsValue> {
    render_form_e_inner(summary_json).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_cp22_pdf(data_json: &str) -> Result<Vec<u8>, JsValue> {
    render_cp22_inner(data_json).map_err(js_err)
}

#[wasm_bindgen]
pub fn render_cp22a_pdf(data_json: &str) -> Result<Vec<u8>, JsValue> {
    render_cp22a_inner(data_json).map_err(js_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGULAR_FONT: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
    const BOLD_FONT: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");

    fn sample_company() -> payroll_pdf::CompanyPdfInfo {
        payroll_pdf::CompanyPdfInfo {
            name: "Aurelia Tech Sdn Bhd".into(),
            registration_number: Some("202001000123".into()),
            address_line1: Some("Level 10".into()),
            address_line2: None,
            city: Some("Kuala Lumpur".into()),
            state: Some("WP Kuala Lumpur".into()),
            postcode: Some("50000".into()),
            logo_url: None,
            payslip_mask_sensitive: true,
            payslip_pdf_password_mode: "ic_last6".into(),
        }
    }

    fn sample_payslip() -> payroll_pdf::PayslipData {
        payroll_pdf::PayslipData {
            employee_name: "Siti Aishah".into(),
            employee_number: "EMP001".into(),
            ic_number: Some("******-**-5678".into()),
            passport_number: None,
            department: Some("Engineering".into()),
            designation: Some("Engineer".into()),
            bank_name: Some("Maybank".into()),
            bank_account_number: Some("********5566".into()),
            period_year: 2026,
            period_month: 11,
            tax_year: 2026,
            period_start: "2026-11-01".into(),
            period_end: "2026-11-30".into(),
            pay_date: "2026-11-28".into(),
            basic_salary: 500_000,
            gross_salary: 500_000,
            total_allowances: 0,
            total_overtime: 0,
            total_bonus: 0,
            total_commission: 0,
            total_claims: 0,
            epf_employee: 55_000,
            epf_employer: 60_000,
            socso_employee: 1_975,
            socso_employer: 6_800,
            eis_employee: 790,
            eis_employer: 790,
            lindung_24h_employee: 0,
            hrdf_levy: 5_000,
            pcb_amount: 12_000,
            cp38_amount: 0,
            zakat_amount: 0,
            ptptn_amount: 0,
            tabung_haji_amount: 0,
            total_loan_deductions: 0,
            total_other_deductions: 0,
            unpaid_leave_deduction: 0,
            total_deductions: 69_765,
            net_salary: 430_235,
            employer_cost: 572_590,
            ytd_gross: 5_000_000,
            ytd_epf_employee: 550_000,
            ytd_pcb: 120_000,
            ytd_cp38: 0,
            ytd_socso_employee: 19_750,
            ytd_eis_employee: 7_900,
            ytd_lindung_24h_employee: 0,
            ytd_zakat: 0,
            ytd_net: 4_302_350,
        }
    }

    fn sample_ea() -> EaFormData {
        EaFormData {
            company_name: "Aurelia Tech Sdn Bhd".into(),
            company_reg_no: "202001000123".into(),
            company_tax_no: "E1234567890".into(),
            company_epf_no: "EPF-CO-001".into(),
            company_address: "50000 Kuala Lumpur".into(),
            employee_name: "Siti Aishah".into(),
            employee_number: "EMP001".into(),
            ic_number: "900102-14-5678".into(),
            tax_id: "SG111111".into(),
            epf_number: "EPF-1".into(),
            socso_number: "SOCSO-1".into(),
            employee_address: "Kuala Lumpur".into(),
            date_joined: "2022-01-01".into(),
            date_resigned: None,
            designation: "Engineer".into(),
            num_children: 1,
            ytd_basic: 6_000_000,
            ytd_allowances: 0,
            ytd_bonus: 0,
            ytd_commission: 0,
            ytd_overtime: 0,
            ytd_unpaid_leave: 0,
            ytd_non_taxable: 0,
            ytd_gross: 6_000_000,
            bik_annual: 0,
            vola_annual: 0,
            ea_box_b1a_salary: 6_000_000,
            ea_box_b1b_allowances: 0,
            ea_box_b1c_bonus: 0,
            ea_box_b1d_gratuity: 0,
            ea_box_b2_bik: 0,
            ea_box_b3_vola: 0,
            ea_box_f_exempt: 0,
            ytd_epf_employee: 660_000,
            ytd_socso_employee: 23_700,
            ytd_eis_employee: 9_480,
            ytd_lindung_24h_employee: 0,
            ytd_pcb: 144_000,
            ytd_cp38: 0,
            ytd_zakat: 0,
            tax_year: 2026,
            months_worked: 12,
        }
    }

    #[test]
    fn json_wrappers_render_valid_pdfs_and_zip_with_cached_fonts() {
        init_fonts_inner(REGULAR_FONT, BOLD_FONT, None).expect("init fonts");

        let payslip_json = serde_json::to_string(&PayslipRenderPayload {
            data: sample_payslip(),
            company: sample_company(),
            lines: vec![],
            filename: "Payslip_2026_11_EMP001.pdf".into(),
            pdf_user_password: Some("145678".into()),
        })
        .unwrap();
        let pdf = render_payslip_inner(&payslip_json, None).expect("payslip pdf");
        assert!(pdf.starts_with(b"%PDF-"));

        let bulk_json = serde_json::to_string(&BulkPayslipsRenderPayload {
            company: sample_company(),
            items: vec![payroll_pdf::BulkPayslipItem {
                data: sample_payslip(),
                lines: vec![],
            }],
        })
        .unwrap();
        let mut ticks = Vec::new();
        let bulk = render_bulk_payslips_inner(&bulk_json, None, &mut |d, t| ticks.push((d, t)))
            .expect("bulk pdf");
        assert!(bulk.starts_with(b"%PDF-"));
        assert_eq!(ticks, vec![(1, 1)]);

        let ea = sample_ea();
        let ea_pdf = render_ea_form_inner(&serde_json::to_string(&ea).unwrap()).expect("ea pdf");
        assert!(ea_pdf.starts_with(b"%PDF-"));

        let mut zip_ticks = Vec::new();
        let ea_zip = render_batch_ea_zip_inner(
            2026,
            &serde_json::to_string(&vec![ea]).unwrap(),
            &mut |d, t| zip_ticks.push((d, t)),
        )
        .expect("ea zip");
        assert!(ea_zip.starts_with(b"PK"));
        assert_eq!(zip_ticks, vec![(1, 1)]);

        let form_e_json = serde_json::to_string(&FormESummary {
            tax_year: 2026,
            employer_name: "Aurelia Tech Sdn Bhd".into(),
            employer_tax_number: Some("E123".into()),
            employer_registration_number: Some("202001000123".into()),
            total_employees: 1,
            total_gross_remuneration: 6_000_000,
            total_epf_employee: 660_000,
            total_pcb: 144_000,
            total_cp38: 0,
            total_zakat: 0,
        })
        .unwrap();
        assert!(
            render_form_e_inner(&form_e_json)
                .expect("form e")
                .starts_with(b"%PDF-")
        );
    }

    #[cfg(target_arch = "wasm32")]
    mod wasm_tests {
        use std::io::Cursor;

        use super::*;
        use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

        wasm_bindgen_test_configure!(run_in_browser);

        #[wasm_bindgen_test]
        fn renders_encrypted_payslip_and_batch_zip_in_browser_wasm() {
            init_fonts(REGULAR_FONT, BOLD_FONT, None).expect("init_fonts");

            let payslip_json = serde_json::to_string(&PayslipRenderPayload {
                data: sample_payslip(),
                company: sample_company(),
                lines: vec![],
                filename: "Payslip_2026_11_EMP001.pdf".into(),
                pdf_user_password: Some("145678".into()),
            })
            .unwrap();
            let encrypted = render_payslip_pdf(&payslip_json, None).expect("render_payslip_pdf");
            assert!(encrypted.starts_with(b"%PDF-"));
            let mut doc = lopdf::Document::load_mem(&encrypted).expect("load encrypted");
            assert!(doc.decrypt("000000").is_err());
            doc.decrypt("145678").expect("decrypt in browser wasm");

            let ea = sample_ea();
            let zip_bytes =
                render_batch_ea_zip(2026, &serde_json::to_string(&vec![ea]).unwrap(), None)
                    .expect("render_batch_ea_zip");
            assert!(zip_bytes.starts_with(b"PK"));
            let archive = zip::ZipArchive::new(Cursor::new(&zip_bytes)).expect("open zip");
            assert_eq!(archive.len(), 1);
        }
    }
}
