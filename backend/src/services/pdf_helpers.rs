use std::sync::OnceLock;

use crate::core::error::AppError;

pub use payroll_pdf::{
    ParsedFont, ParsedFontSet, PdfError, derive_ic_last6_password, encrypt_pdf_aes256,
    generate_pdf_owner_password, mask_bank_account, mask_ic, sen_to_rm, unclassified_earnings,
};

const NOTO_SANS_REGULAR_BYTES: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");
const NOTO_SANS_BOLD_BYTES: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Bold.ttf");

static HOST_FONT_SET: OnceLock<ParsedFontSet> = OnceLock::new();

fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(env_path) = std::env::var("PDF_CJK_FONT_PATH")
        && !env_path.trim().is_empty()
    {
        candidates.push(env_path);
    }
    candidates.extend([
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_string(),
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc".to_string(),
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".to_string(),
        "/System/Library/Fonts/STHeiti Light.ttc".to_string(),
        "/System/Library/Fonts/PingFang.ttc".to_string(),
    ]);
    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path)
            && ParsedFont::from_bytes(&bytes).is_ok()
        {
            return Some(bytes);
        }
    }
    None
}

pub fn host_font_set() -> &'static ParsedFontSet {
    HOST_FONT_SET.get_or_init(|| {
        let cjk = load_cjk_font_bytes();
        ParsedFontSet::from_static(
            NOTO_SANS_REGULAR_BYTES,
            NOTO_SANS_BOLD_BYTES,
            cjk.as_deref(),
        )
        .expect("bundled NotoSans fonts must parse cleanly")
    })
}

pub fn load_company_logo_bytes(logo_url: Option<&str>) -> Option<Vec<u8>> {
    let url = logo_url?.trim();
    if url.is_empty() {
        return None;
    }
    let path = crate::core::upload_path::local_upload_path(url).ok()??;
    let confined = crate::core::upload_path::confine_existing_file(&path).ok()?;
    std::fs::read(confined).ok()
}

pub fn map_pdf_error(err: PdfError) -> AppError {
    match err {
        PdfError::Empty(msg) => AppError::NotFound(msg),
        other => AppError::Internal(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use payroll_pdf::{PageOp, PdfDocBuilder, add_text_unicode};

    #[test]
    fn groups_thousands_at_every_magnitude() {
        assert_eq!(sen_to_rm(99_999), "999.99");
        assert_eq!(sen_to_rm(100_000), "1,000.00");
        assert_eq!(sen_to_rm(99_999_999), "999,999.99");
        assert_eq!(sen_to_rm(100_000_000), "1,000,000.00");
        assert_eq!(sen_to_rm(123_456_789_012), "1,234,567,890.12");
    }

    #[test]
    fn never_emits_a_leading_separator() {
        for sen in [10_000, 10_000_000, 10_000_000_000] {
            let formatted = sen_to_rm(sen);
            assert!(
                !formatted.starts_with(','),
                "unexpected leading separator in {formatted}"
            );
        }
    }

    #[test]
    fn always_keeps_exactly_two_decimal_places() {
        for sen in [0, 5, 50, 500, 5_000, 100_000] {
            let formatted = sen_to_rm(sen);
            let decimals = formatted.split('.').nth(1).expect("a decimal part");
            assert_eq!(decimals.len(), 2, "{formatted} should have 2 decimals");
        }
    }

    #[test]
    fn negatives_keep_the_sign_outside_the_grouped_digits() {
        assert_eq!(sen_to_rm(-1), "-0.01");
        assert_eq!(sen_to_rm(-100_000), "-1,000.00");
        assert_eq!(sen_to_rm(-123_456_789), "-1,234,567.89");
    }

    #[test]
    fn a_negative_and_positive_amount_differ_only_by_the_sign() {
        for sen in [1_i64, 12_345, 100_000, 987_654_321] {
            assert_eq!(sen_to_rm(-sen), format!("-{}", sen_to_rm(sen)));
        }
    }

    #[test]
    fn formats_zero_without_a_sign() {
        assert_eq!(sen_to_rm(0), "0.00");
        assert!(!sen_to_rm(0).starts_with('-'));
    }

    #[test]
    fn embedded_unicode_fonts_and_aes256_encryption_round_trip() {
        let fonts = host_font_set();
        let mut doc = PdfDocBuilder::new("Unicode Security Test");
        let mut ops: Vec<PageOp> = Vec::new();
        add_text_unicode(
            &mut ops,
            fonts.cjk.is_some(),
            true,
            11.0,
            20.0,
            260.0,
            "Siti Aishah binti Tun Razak — Gaji Bulanan (RM 5,000.00)",
        );
        doc.push_page(ops);
        let pdf_bytes = doc.finish(fonts, None).expect("render pdf");
        assert!(pdf_bytes.starts_with(b"%PDF-"));

        assert_eq!(mask_ic("900102-14-5678"), "******-**-5678");
        assert_eq!(mask_bank_account("112233445566"), "********5566");
        assert_eq!(
            derive_ic_last6_password(Some("900102-14-5678"), None).as_deref(),
            Some("145678")
        );

        let encrypted =
            encrypt_pdf_aes256(&pdf_bytes, "145678", "owner-secret-key").expect("encrypt");
        let mut wrong_doc = lopdf::Document::load_mem(&encrypted).expect("load encrypted");
        assert!(wrong_doc.decrypt("000000").is_err());

        let mut right_doc = lopdf::Document::load_mem(&encrypted).expect("load encrypted");
        right_doc.decrypt("145678").expect("decrypt user pw");
    }
}
