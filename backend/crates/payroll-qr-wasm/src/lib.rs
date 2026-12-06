use std::cell::RefCell;

use wasm_bindgen::prelude::*;

const MAX_QR_DIMENSION: usize = 2048;

thread_local! {
    static DECODER: RefCell<quircs::Quirc> = RefCell::new(quircs::Quirc::default());
    static LUMA_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn decode_with_shared_quirc(w: usize, h: usize, luma: &[u8]) -> Option<String> {
    DECODER.with(|cell| {
        let mut decoder = cell.borrow_mut();
        for code in decoder.identify(w, h, luma) {
            if let Ok(code) = code
                && let Ok(decoded) = code.decode()
                && let Ok(text) = String::from_utf8(decoded.payload)
            {
                return Some(text);
            }
        }
        None
    })
}

/// Decode a single QR code from an 8-bit grayscale (`width * height`) buffer.
///
/// Returns `None` if dimensions are zero or exceed `MAX_QR_DIMENSION`, the
/// buffer length mismatches, or no valid QR symbol is detected.
#[wasm_bindgen]
pub fn decode_qr_luma(width: u32, height: u32, luma: &[u8]) -> Option<String> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    if w == 0 || h == 0 || w > MAX_QR_DIMENSION || h > MAX_QR_DIMENSION {
        return None;
    }
    let expected = w.checked_mul(h)?;
    if luma.len() != expected {
        return None;
    }

    decode_with_shared_quirc(w, h, luma)
}

/// Decode a single QR code from an 8-bit RGBA (`width * height * 4`) buffer.
///
/// Converts RGBA to 8-bit luminance inside a reusable thread-local scratch
/// buffer before invoking `quircs`, avoiding main-thread pixel loops in JS.
#[wasm_bindgen]
pub fn decode_qr_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    if w == 0 || h == 0 || w > MAX_QR_DIMENSION || h > MAX_QR_DIMENSION {
        return None;
    }
    let pixel_count = w.checked_mul(h)?;
    let expected_rgba = pixel_count.checked_mul(4)?;
    if rgba.len() != expected_rgba {
        return None;
    }

    LUMA_SCRATCH.with(|cell| {
        let mut luma = cell.borrow_mut();
        luma.resize(pixel_count, 0);
        let (chunks, _) = rgba.as_chunks::<4>();
        for (dst, px) in luma.iter_mut().zip(chunks) {
            *dst = ((77 * u32::from(px[0]) + 150 * u32::from(px[1]) + 29 * u32::from(px[2])) >> 8)
                as u8;
        }
        decode_with_shared_quirc(w, h, &luma)
    })
}

#[cfg(test)]
mod tests {
    use super::{MAX_QR_DIMENSION, decode_qr_luma, decode_qr_rgba};
    use qrcodegen::{QrCode, QrCodeEcc};

    fn render_qr_luma(text: &str, scale: usize, quiet: usize) -> (u32, u32, Vec<u8>) {
        let qr = QrCode::encode_text(text, QrCodeEcc::Medium).expect("QR encode");
        let size = usize::try_from(qr.size()).expect("non-negative size");
        let dim = (size + quiet * 2) * scale;
        let mut luma = vec![255u8; dim * dim];
        for y in 0..size {
            for x in 0..size {
                if qr.get_module(x as i32, y as i32) {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let py = (y + quiet) * scale + dy;
                            let px = (x + quiet) * scale + dx;
                            luma[py * dim + px] = 0;
                        }
                    }
                }
            }
        }
        (dim as u32, dim as u32, luma)
    }

    fn luma_to_rgba(luma: &[u8]) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(luma.len() * 4);
        for &v in luma {
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
        rgba
    }

    #[test]
    fn decodes_attendance_scan_url_token() {
        let payload = "https://payrollmy.com/attendance/scan#token=abc123def4567890";
        let (w, h, luma) = render_qr_luma(payload, 4, 4);
        assert_eq!(decode_qr_luma(w, h, &luma).as_deref(), Some(payload));
        let rgba = luma_to_rgba(&luma);
        assert_eq!(decode_qr_rgba(w, h, &rgba).as_deref(), Some(payload));
    }

    #[test]
    fn decodes_bare_kiosk_token_and_reuses_decoder_across_sizes() {
        let payload1 = "https://payrollmy.com/attendance/scan#token=first-pass";
        let (w1, h1, luma1) = render_qr_luma(payload1, 5, 4);
        assert_eq!(decode_qr_luma(w1, h1, &luma1).as_deref(), Some(payload1));

        let payload2 = "kiosk-token-001";
        let (w2, h2, luma2) = render_qr_luma(payload2, 4, 4);
        assert_eq!(decode_qr_luma(w2, h2, &luma2).as_deref(), Some(payload2));
        let rgba2 = luma_to_rgba(&luma2);
        assert_eq!(decode_qr_rgba(w2, h2, &rgba2).as_deref(), Some(payload2));
    }

    #[test]
    fn returns_none_on_blank_noise_zero_oversized_and_mismatched_buffers() {
        assert_eq!(decode_qr_luma(0, 64, &[]), None);
        assert_eq!(decode_qr_luma(64, 0, &[]), None);
        assert_eq!(decode_qr_luma(32, 32, &[255u8; 10]), None);
        assert_eq!(decode_qr_rgba(0, 64, &[]), None);
        assert_eq!(decode_qr_rgba(64, 0, &[]), None);
        assert_eq!(decode_qr_rgba(32, 32, &[255u8; 10]), None);

        let too_large = (MAX_QR_DIMENSION + 1) as u32;
        assert_eq!(decode_qr_luma(too_large, 1, &[]), None);
        assert_eq!(decode_qr_rgba(1, too_large, &[]), None);

        let blank = vec![255u8; 128 * 128];
        assert_eq!(decode_qr_luma(128, 128, &blank), None);
        let blank_rgba = luma_to_rgba(&blank);
        assert_eq!(decode_qr_rgba(128, 128, &blank_rgba), None);

        let mut noise = vec![0u8; 128 * 128];
        let mut state: u32 = 0x1234_5678;
        for byte in &mut noise {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *byte = (state >> 24) as u8;
        }
        assert_eq!(decode_qr_luma(128, 128, &noise), None);
    }

    #[cfg(target_arch = "wasm32")]
    mod wasm_tests {
        use super::{
            decodes_attendance_scan_url_token,
            decodes_bare_kiosk_token_and_reuses_decoder_across_sizes,
            returns_none_on_blank_noise_zero_oversized_and_mismatched_buffers,
        };
        use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

        wasm_bindgen_test_configure!(run_in_browser);

        #[wasm_bindgen_test]
        fn wasm_decodes_url_and_bare_token() {
            decodes_attendance_scan_url_token();
            decodes_bare_kiosk_token_and_reuses_decoder_across_sizes();
            returns_none_on_blank_noise_zero_oversized_and_mismatched_buffers();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    mod proptest_qr {
        use super::{
            MAX_QR_DIMENSION, decode_qr_luma, decode_qr_rgba, luma_to_rgba, render_qr_luma,
        };
        use proptest::prelude::*;

        fn prop_cases() -> u32 {
            std::env::var("PROPTEST_CASES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(64)
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: prop_cases(), .. ProptestConfig::default() })]

            #[test]
            fn qr_encode_then_decode_roundtrips_arbitrary_ascii_tokens(
                token in "[A-Za-z0-9_:/?#=-]{6,96}"
            ) {
                let (w, h, luma) = render_qr_luma(&token, 4, 4);
                let decoded_luma = decode_qr_luma(w, h, &luma);
                prop_assert_eq!(decoded_luma.as_deref(), Some(token.as_str()));
                let rgba = luma_to_rgba(&luma);
                let decoded_rgba = decode_qr_rgba(w, h, &rgba);
                prop_assert_eq!(decoded_rgba.as_deref(), Some(token.as_str()));
            }

            #[test]
            fn hostile_dimensions_and_buffers_never_panic(
                w in 0u32..=(MAX_QR_DIMENSION as u32 + 64),
                h in 0u32..=(MAX_QR_DIMENSION as u32 + 64),
                buf in proptest::collection::vec(any::<u8>(), 0..512),
            ) {
                let _ = decode_qr_luma(w, h, &buf);
                let _ = decode_qr_rgba(w, h, &buf);
            }
        }
    }
}
