pub mod cp22;
pub mod ea_form;
pub mod error;
pub mod helpers;
pub mod payslip;
pub mod types;
pub mod writer;

pub use cp22::{render_cp22_pdf, render_cp22a_pdf, safe_cp22_filename, write_kv};
pub use ea_form::{render_batch_ea_zip, render_ea_form_pdf, render_form_e_pdf, safe_ea_filename};
pub use error::PdfError;
pub use helpers::{
    add_text, add_text_right, add_text_right_unicode, add_text_unicode, derive_ic_last6_password,
    draw_line, draw_row, encrypt_pdf_aes256, generate_pdf_owner_password, mask_bank_account,
    mask_ic, needs_cjk_fallback, sen_to_rm, unclassified_earnings,
};
pub use payslip::{render_bulk_payslips_pdf, render_payslip_pdf, safe_payslip_filename};
pub use types::{
    BulkPayslipItem, BulkPayslipsRenderPayload, CompanyPdfInfo, Cp22Data, Cp22aData, EaFormData,
    FormESummary, PayslipData, PayslipLineItem, PayslipRenderPayload,
};
pub use writer::{FontSlot, PageOp, ParsedFont, ParsedFontSet, PdfDocBuilder};

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const REGULAR_FONT: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
    const BOLD_FONT: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");

    fn test_fonts() -> ParsedFontSet {
        ParsedFontSet::from_static(REGULAR_FONT, BOLD_FONT, None).expect("parse bundled fonts")
    }

    fn tiny_png_2x2() -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer
            .write_image_data(&[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 128, 255, 255, 255, 0,
            ])
            .expect("png data");
        drop(writer);
        out
    }

    fn sample_company() -> CompanyPdfInfo {
        CompanyPdfInfo {
            name: "Aurelia Tech Sdn Bhd".into(),
            registration_number: Some("202001000123".into()),
            address_line1: Some("Level 10, Menara Golden".into()),
            address_line2: None,
            city: Some("Kuala Lumpur".into()),
            state: Some("WP Kuala Lumpur".into()),
            postcode: Some("50000".into()),
            logo_url: None,
            payslip_mask_sensitive: true,
            payslip_pdf_password_mode: "none".into(),
        }
    }

    fn sample_payslip(emp_no: &str, name: &str) -> PayslipData {
        PayslipData {
            employee_name: name.into(),
            employee_number: emp_no.into(),
            ic_number: Some("900102-14-5678".into()),
            passport_number: None,
            department: Some("Engineering".into()),
            designation: Some("Senior Engineer".into()),
            bank_name: Some("Maybank".into()),
            bank_account_number: Some("112233445566".into()),
            period_year: 2026,
            period_month: 11,
            tax_year: 2026,
            period_start: "2026-11-01".into(),
            period_end: "2026-11-30".into(),
            pay_date: "2026-11-28".into(),
            basic_salary: 500_000,
            gross_salary: 550_000,
            total_allowances: 25_000,
            total_overtime: 0,
            total_bonus: 0,
            total_commission: 0,
            total_claims: 12_000,
            epf_employee: 60_500,
            epf_employer: 66_000,
            socso_employee: 2_475,
            socso_employer: 8_665,
            eis_employee: 990,
            eis_employer: 990,
            lindung_24h_employee: 0,
            hrdf_levy: 5_500,
            pcb_amount: 15_000,
            cp38_amount: 0,
            zakat_amount: 0,
            ptptn_amount: 0,
            tabung_haji_amount: 0,
            total_loan_deductions: 0,
            total_other_deductions: 0,
            unpaid_leave_deduction: 0,
            total_deductions: 78_965,
            net_salary: 483_035,
            employer_cost: 631_155,
            ytd_gross: 5_500_000,
            ytd_epf_employee: 605_000,
            ytd_pcb: 150_000,
            ytd_cp38: 0,
            ytd_socso_employee: 24_750,
            ytd_eis_employee: 9_900,
            ytd_lindung_24h_employee: 0,
            ytd_zakat: 0,
            ytd_net: 4_830_350,
        }
    }

    fn sample_ea(emp_no: &str, name: &str) -> EaFormData {
        EaFormData {
            company_name: "Aurelia Tech Sdn Bhd".into(),
            company_reg_no: "202001000123".into(),
            company_tax_no: "E1234567890".into(),
            company_epf_no: "EPF-CO-001".into(),
            company_address: "50000 Kuala Lumpur".into(),
            employee_name: name.into(),
            employee_number: emp_no.into(),
            ic_number: "900102-14-5678".into(),
            tax_id: "SG111111".into(),
            epf_number: "EPF-A".into(),
            socso_number: "SOCSO-A".into(),
            employee_address: "10 Jalan Ampang".into(),
            date_joined: "2022-01-01".into(),
            date_resigned: None,
            designation: "Engineer".into(),
            num_children: 1,
            ytd_basic: 6_000_000,
            ytd_allowances: 300_000,
            ytd_bonus: 500_000,
            ytd_commission: 0,
            ytd_overtime: 0,
            ytd_unpaid_leave: 0,
            ytd_non_taxable: 0,
            ytd_gross: 6_800_000,
            bik_annual: 0,
            vola_annual: 0,
            ea_box_b1a_salary: 6_000_000,
            ea_box_b1b_allowances: 300_000,
            ea_box_b1c_bonus: 500_000,
            ea_box_b1d_gratuity: 0,
            ea_box_b2_bik: 0,
            ea_box_b3_vola: 0,
            ea_box_f_exempt: 0,
            ytd_epf_employee: 748_000,
            ytd_socso_employee: 29_700,
            ytd_eis_employee: 11_880,
            ytd_lindung_24h_employee: 0,
            ytd_pcb: 240_000,
            ytd_cp38: 0,
            ytd_zakat: 0,
            tax_year: 2026,
            months_worked: 12,
        }
    }

    fn sample_cp22() -> Cp22Data {
        Cp22Data {
            company_name: "Aurelia Tech Sdn Bhd".into(),
            company_reg_no: "202001000123".into(),
            company_tax_no: "E1234567890".into(),
            company_address: "50000 Kuala Lumpur".into(),
            company_phone: "03-12345678".into(),
            company_email: "hr@aurelia.my".into(),
            employee_number: "EMP001".into(),
            employee_name: "Siti Aishah".into(),
            ic_number: "900102-14-5678".into(),
            passport_number: "-".into(),
            date_of_birth: "1990-01-02".into(),
            nationality: "Malaysian".into(),
            residency_status: "resident".into(),
            marital_status: "married".into(),
            num_children: 1,
            tax_id: "SG111111".into(),
            epf_number: "EPF-1".into(),
            socso_number: "SOCSO-1".into(),
            employee_address: "Kuala Lumpur".into(),
            phone: "012-3456789".into(),
            email: "siti@aurelia.my".into(),
            department: "Engineering".into(),
            designation: "Engineer".into(),
            employment_type: "permanent".into(),
            date_joined: "2026-02-01".into(),
            basic_salary_sen: 500_000,
        }
    }

    #[test]
    fn formats_rm_masks_and_passwords() {
        assert_eq!(sen_to_rm(0), "0.00");
        assert_eq!(sen_to_rm(123_456), "1,234.56");
        assert_eq!(sen_to_rm(-100_000), "-1,000.00");
        assert_eq!(mask_ic("900102-14-5678"), "******-**-5678");
        assert_eq!(mask_bank_account("112233445566"), "********5566");
        assert_eq!(
            derive_ic_last6_password(Some("900102-14-5678"), None).as_deref(),
            Some("145678")
        );
        assert_eq!(
            unclassified_earnings(550_000, 500_000, 25_000, 0, 0, 0),
            25_000
        );
    }

    #[test]
    fn renders_single_and_encrypted_payslip_pdf_with_subset_fonts_and_png_logo() {
        let fonts = test_fonts();
        let logo = tiny_png_2x2();
        let payload = PayslipRenderPayload {
            data: sample_payslip("EMP001", "Siti Aishah"),
            company: sample_company(),
            lines: vec![],
            filename: "Payslip_2026_11_EMP001.pdf".into(),
            pdf_user_password: None,
        };
        let plain = render_payslip_pdf(&payload, &fonts, Some(&logo)).expect("plain payslip");
        assert!(plain.starts_with(b"%PDF-"));
        // Subsetted NotoSans Regular + Bold should stay well under 80 KB (vs ~350+ KB unsubsetted)
        assert!(
            plain.len() < 80 * 1024,
            "expected subsetted PDF < 80 KB, got {} B",
            plain.len()
        );
        let doc = lopdf::Document::load_mem(&plain).expect("lopdf load plain");
        assert!(!doc.get_pages().is_empty());
        let page_nums: Vec<u32> = doc.get_pages().keys().copied().collect();
        let text = doc.extract_text(&page_nums).expect("extract text");
        assert!(text.contains("EMP001"), "extracted: {text}");
        assert!(text.contains("Other Earnings"), "extracted: {text}");
        assert!(text.contains("Aurelia Tech Sdn Bhd"), "extracted: {text}");

        let mut encrypted_payload = payload;
        encrypted_payload.company.payslip_pdf_password_mode = "ic_last6".into();
        encrypted_payload.pdf_user_password = Some("145678".into());
        let encrypted =
            render_payslip_pdf(&encrypted_payload, &fonts, Some(&logo)).expect("encrypted payslip");
        assert!(encrypted.starts_with(b"%PDF-"));
        assert!(
            lopdf::Document::load_mem_with_options(
                &encrypted,
                lopdf::LoadOptions::with_password("000000"),
            )
            .is_err()
        );
        let right = lopdf::Document::load_mem_with_options(
            &encrypted,
            lopdf::LoadOptions::with_password("145678"),
        )
        .expect("decrypt with derived pw");
        let enc_pages: Vec<u32> = right.get_pages().keys().copied().collect();
        let enc_text = right
            .extract_text(&enc_pages)
            .expect("extract decrypted text");
        assert!(enc_text.contains("EMP001"), "enc_text={enc_text:?}");
    }

    #[test]
    fn renders_bulk_payslips_with_progress() {
        let fonts = test_fonts();
        let payload = BulkPayslipsRenderPayload {
            company: sample_company(),
            items: vec![
                BulkPayslipItem {
                    data: sample_payslip("EMP001", "Siti Aishah"),
                    lines: vec![],
                },
                BulkPayslipItem {
                    data: sample_payslip("EMP002", "Bala Subramaniam"),
                    lines: vec![],
                },
            ],
        };
        let mut ticks = Vec::new();
        let pdf = render_bulk_payslips_pdf(&payload, &fonts, None, &mut |done, total| {
            ticks.push((done, total));
        })
        .expect("bulk payslips");
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(ticks, vec![(1, 2), (2, 2)]);
        let doc = lopdf::Document::load_mem(&pdf).expect("load bulk pdf");
        assert!(doc.get_pages().len() >= 2);
    }

    #[test]
    fn renders_ea_form_zip_form_e_and_cp22_family_and_extracts_text() {
        let fonts = test_fonts();
        let ea1 = sample_ea("EMP001", "Siti Aishah");
        let ea2 = sample_ea("EMP001", "Siti Duplicate");
        let single_ea = render_ea_form_pdf(&ea1, &fonts).expect("single ea");
        assert!(single_ea.starts_with(b"%PDF-"));
        let ea_doc = lopdf::Document::load_mem(&single_ea).expect("load ea");
        let ea_text = ea_doc.extract_text(&[1]).expect("extract ea text");
        assert!(ea_text.contains("BORANG EA"));
        assert!(ea_text.contains("EMP001"));

        let mut zip_ticks = Vec::new();
        let zip_bytes = render_batch_ea_zip(2026, &[ea1, ea2], &fonts, &mut |done, total| {
            zip_ticks.push((done, total));
        })
        .expect("batch ea zip");
        assert!(zip_bytes.starts_with(b"PK"));
        assert_eq!(zip_ticks, vec![(1, 2), (2, 2)]);

        let mut archive = zip::ZipArchive::new(Cursor::new(&zip_bytes)).expect("read zip");
        assert_eq!(archive.len(), 2);
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let f = archive.by_index(i).expect("entry");
            assert_eq!(f.compression(), zip::CompressionMethod::Stored);
            names.push(f.name().expect("valid zip entry name").to_string());
        }
        assert_eq!(
            names,
            vec!["EA_Form_2026_EMP001.pdf", "EA_Form_2026_EMP001_2.pdf"]
        );

        let form_e = FormESummary {
            tax_year: 2026,
            employer_name: "Aurelia Tech Sdn Bhd".into(),
            employer_tax_number: Some("E1234567890".into()),
            employer_registration_number: Some("202001000123".into()),
            total_employees: 2,
            total_gross_remuneration: 13_600_000,
            total_epf_employee: 1_496_000,
            total_pcb: 480_000,
            total_cp38: 0,
            total_zakat: 0,
        };
        let form_e_pdf = render_form_e_pdf(&form_e, &fonts).expect("form e");
        assert!(form_e_pdf.starts_with(b"%PDF-"));
        let form_e_text = lopdf::Document::load_mem(&form_e_pdf)
            .expect("load form e")
            .extract_text(&[1])
            .expect("extract form e");
        assert!(form_e_text.contains("BORANG E"));

        let cp22 = sample_cp22();
        let cp22_pdf = render_cp22_pdf(&cp22, &fonts).expect("cp22");
        assert!(cp22_pdf.starts_with(b"%PDF-"));
        let cp22_text = lopdf::Document::load_mem(&cp22_pdf)
            .expect("load cp22")
            .extract_text(&[1])
            .expect("extract cp22");
        assert!(cp22_text.contains("BORANG CP22"));

        let cp22a = Cp22aData {
            base: cp22,
            tax_year: 2026,
            date_resigned: "2026-10-31".into(),
            resignation_reason: "Resignation".into(),
            months_worked: 10,
            ytd_gross: 5_000_000,
            ytd_basic: 4_500_000,
            ytd_allowances: 500_000,
            ytd_bonus: 0,
            ytd_commission: 0,
            ytd_overtime: 0,
            ytd_unpaid_leave: 0,
            ytd_non_taxable: 0,
            ytd_epf_employee: 550_000,
            ytd_pcb: 120_000,
            ytd_cp38: 0,
            ytd_zakat: 0,
            bik_annual: 0,
            vola_annual: 0,
        };
        let cp22a_pdf = render_cp22a_pdf(&cp22a, &fonts).expect("cp22a");
        assert!(cp22a_pdf.starts_with(b"%PDF-"));
        let cp22a_text = lopdf::Document::load_mem(&cp22a_pdf)
            .expect("load cp22a")
            .extract_text(&[1])
            .expect("extract cp22a");
        assert!(cp22a_text.contains("BORANG CP22A"));
    }

    #[test]
    fn batch_ea_zip_uses_stored_compression_and_unsupported_glyph_triggers_without_cjk_font() {
        let fonts = test_fonts();
        let ea_ok = sample_ea("EMP010", "Aisyah");
        let zip_bytes =
            render_batch_ea_zip(2026, &[ea_ok], &fonts, &mut |_, _| {}).expect("batch ea zip");
        let mut archive = zip::ZipArchive::new(Cursor::new(&zip_bytes)).expect("read zip");
        assert_eq!(archive.len(), 1);
        let entry = archive.by_index(0).expect("zip entry");
        assert_eq!(entry.compression(), zip::CompressionMethod::Stored);

        let ea_cjk = sample_ea("EMP011", "陈伟");
        // Default (server) font set tolerates missing CJK glyphs without failing.
        let server_pdf =
            render_ea_form_pdf(&ea_cjk, &fonts).expect("server mode tolerates missing CJK glyph");
        assert!(server_pdf.starts_with(b"%PDF-"));

        // Strict (WASM client) font set signals UnsupportedGlyph to trigger server fallback.
        let strict_fonts = test_fonts().with_strict_glyphs(true);
        let err = render_ea_form_pdf(&ea_cjk, &strict_fonts).expect_err(
            "non-Latin text without CJK font must return UnsupportedGlyph in strict mode",
        );
        assert!(
            matches!(err, PdfError::UnsupportedGlyph('陈')),
            "unexpected error: {err:?}"
        );
    }
}
