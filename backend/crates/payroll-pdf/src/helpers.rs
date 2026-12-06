use std::collections::BTreeMap;
use std::sync::Arc;

use crate::error::PdfError;
use crate::writer::{FontSlot, PageOp};

pub fn needs_cjk_fallback(c: char) -> bool {
    let cp = c as u32;
    (0x2E80..=0x9FFF).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE30..=0xFE4F).contains(&cp)
        || (0xFF00..=0xFFEF).contains(&cp)
        || (0x20000..=0x2A6DF).contains(&cp)
}

/// Mask Malaysian IC / NRIC numbers leaving only the last 4 visible digits.
pub fn mask_ic(ic: &str) -> String {
    let trimmed = ic.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let total_alnum = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .count();
    let keep_from = total_alnum.saturating_sub(4);
    let mut seen = 0usize;
    trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                let out = if seen >= keep_from { c } else { '*' };
                seen += 1;
                out
            } else {
                c
            }
        })
        .collect()
}

/// Mask bank account numbers leaving only the last 4 visible characters.
pub fn mask_bank_account(account: &str) -> String {
    let trimmed = account.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let keep_from = chars.len().saturating_sub(4);
    chars
        .into_iter()
        .enumerate()
        .map(|(idx, c)| {
            if idx >= keep_from || c == '-' || c == ' ' {
                c
            } else {
                '*'
            }
        })
        .collect()
}

/// Derive a PDF open password from the last 6 alphanumeric characters of the
/// employee's IC number (falling back to passport number).
pub fn derive_ic_last6_password(ic: Option<&str>, passport: Option<&str>) -> Option<String> {
    let doc = ic
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| passport.map(str::trim).filter(|s| !s.is_empty()))?;
    let alnum: Vec<char> = doc.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if alnum.len() < 4 {
        return None;
    }
    let start = alnum.len().saturating_sub(6);
    Some(alnum[start..].iter().collect())
}

pub fn generate_pdf_owner_password() -> Result<String, PdfError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| PdfError::Rng(format!("Failed to generate PDF owner password: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub(crate) fn build_encryption_state(
    file_key: &mut [u8; 32],
    user_password: &str,
    owner_password: &str,
) -> Result<lopdf::EncryptionState, PdfError> {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};

    getrandom::fill(file_key)
        .map_err(|e| PdfError::Rng(format!("PDF encryption RNG failed: {e}")))?;

    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        file_encryption_key: file_key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password,
        user_password,
        permissions: Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY,
    })
    .map_err(|e| PdfError::Encryption(format!("PDF encryption setup error: {e}")))
}

/// Encrypt pre-rendered PDF bytes with AES-256 (PDF 2.0 / R6) using `lopdf`.
pub fn encrypt_pdf_aes256(
    pdf_bytes: &[u8],
    user_password: &str,
    owner_password: &str,
) -> Result<Vec<u8>, PdfError> {
    let mut doc = lopdf::Document::load_mem(pdf_bytes)
        .map_err(|e| PdfError::Encryption(format!("PDF load error for encryption: {e}")))?;
    let mut file_key = [0u8; 32];
    let state = build_encryption_state(&mut file_key, user_password, owner_password)?;

    doc.encrypt(&state)
        .map_err(|e| PdfError::Encryption(format!("PDF encryption error: {e}")))?;

    let mut out = Vec::new();
    doc.save_to(&mut out)
        .map_err(|e| PdfError::Encryption(format!("Encrypted PDF save error: {e}")))?;
    Ok(out)
}

/// Convert sen (i64) to formatted RM string e.g. "1,234.56"
pub fn sen_to_rm(sen: i64) -> String {
    let abs = sen.unsigned_abs();
    let ringgit = abs / 100;
    let cents = abs % 100;
    let int_str = ringgit.to_string();
    let len = int_str.len();
    let mut result = String::with_capacity(len + len / 3 + 5);
    if sen < 0 {
        result.push('-');
    }
    for (i, b) in int_str.bytes().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(b as char);
    }
    result.push('.');
    result.push((b'0' + (cents / 10) as u8) as char);
    result.push((b'0' + (cents % 10) as u8) as char);
    result
}

/// Employment income the named EA / payslip categories do not account for.
pub fn unclassified_earnings(
    gross: i64,
    basic: i64,
    allowances: i64,
    overtime: i64,
    bonus: i64,
    commission: i64,
) -> i64 {
    gross - basic - allowances - overtime - bonus - commission
}

pub fn add_text(ops: &mut Vec<PageOp>, slot: FontSlot, size: f32, x: f32, y: f32, text: &str) {
    ops.push(PageOp::Text {
        slot,
        size_pt: size,
        x_mm: x,
        y_mm: y,
        text: text.to_string(),
    });
}

pub fn add_text_right(
    ops: &mut Vec<PageOp>,
    slot: FontSlot,
    size: f32,
    right_x: f32,
    y: f32,
    text: &str,
) {
    let approx_width = text.chars().count() as f32 * size * 0.22;
    let x = (right_x - approx_width).max(10.0);
    add_text(ops, slot, size, x, y, text);
}

pub fn add_text_unicode(
    ops: &mut Vec<PageOp>,
    has_cjk: bool,
    bold: bool,
    size: f32,
    x: f32,
    y: f32,
    text: &str,
) {
    add_text(ops, FontSlot::pick(has_cjk, text, bold), size, x, y, text);
}

pub fn add_text_right_unicode(
    ops: &mut Vec<PageOp>,
    has_cjk: bool,
    bold: bool,
    size: f32,
    right_x: f32,
    y: f32,
    text: &str,
) {
    add_text_right(
        ops,
        FontSlot::pick(has_cjk, text, bold),
        size,
        right_x,
        y,
        text,
    );
}

pub fn draw_line(ops: &mut Vec<PageOp>, x1: f32, x2: f32, y: f32) {
    ops.push(PageOp::HLine {
        x1_mm: x1,
        x2_mm: x2,
        y_mm: y,
    });
}

#[allow(clippy::too_many_arguments)]
pub fn draw_row(
    ops: &mut Vec<PageOp>,
    size: f32,
    left_x: f32,
    right_x: f32,
    y: f32,
    label: &str,
    value: &str,
    bold: bool,
) {
    let slot = if bold {
        FontSlot::Bold
    } else {
        FontSlot::Regular
    };
    add_text(ops, slot, size, left_x, y, label);
    add_text_right(ops, slot, size, right_x, y, value);
}
