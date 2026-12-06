use base64::{Engine as _, engine::general_purpose::STANDARD};
use sqlx::PgPool;
use uuid::Uuid;

use super::ATTENDANCE_PHOTO_MAX_BYTES;
use crate::core::error::{AppError, AppResult};
use crate::core::upload_path;
use crate::repositories::{attendance_records, uploaded_files};
use crate::services::upload_service;

// ─── Photo Capture Storage & Cleanup ───

fn strip_jpeg_metadata(bytes: &[u8]) -> AppResult<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(AppError::BadRequest("Invalid JPEG image data".into()));
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut pos = 2usize;

    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;

        if marker == 0x00 || (0xD0..=0xD8).contains(&marker) {
            out.push(0xFF);
            out.push(marker);
            continue;
        }
        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            break;
        }
        if marker == 0xDA {
            out.extend_from_slice(&[0xFF, 0xDA]);
            out.extend_from_slice(&bytes[pos..]);
            break;
        }

        if pos + 2 > bytes.len() {
            return Err(AppError::BadRequest("Invalid JPEG image data".into()));
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            return Err(AppError::BadRequest("Invalid JPEG image data".into()));
        }
        let strip_segment = (0xE1..=0xEF).contains(&marker) || marker == 0xFE;
        if !strip_segment {
            out.push(0xFF);
            out.push(marker);
            out.extend_from_slice(&bytes[pos..pos + seg_len]);
        }
        pos += seg_len;
    }

    Ok(out)
}

fn strip_png_metadata(bytes: &[u8]) -> AppResult<Vec<u8>> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[..8] != PNG_SIG {
        return Err(AppError::BadRequest("Invalid PNG image data".into()));
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(PNG_SIG);
    let mut pos = 8usize;
    let mut saw_ihdr = false;
    let mut saw_iend = false;

    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let chunk_type = &bytes[pos + 4..pos + 8];
        let total = 12usize
            .checked_add(len)
            .ok_or_else(|| AppError::BadRequest("Invalid PNG image data".into()))?;
        if pos + total > bytes.len() {
            return Err(AppError::BadRequest("Invalid PNG image data".into()));
        }
        if chunk_type == b"IHDR" {
            saw_ihdr = true;
        } else if chunk_type == b"IEND" {
            saw_iend = true;
        }
        let keep = matches!(
            chunk_type,
            b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"sRGB" | b"gAMA" | b"cHRM"
        );
        if keep {
            out.extend_from_slice(&bytes[pos..pos + total]);
        }
        pos += total;
        if chunk_type == b"IEND" {
            break;
        }
    }

    if !saw_ihdr || !saw_iend {
        return Err(AppError::BadRequest("Invalid PNG image data".into()));
    }
    Ok(out)
}

fn strip_webp_metadata(bytes: &[u8]) -> AppResult<Vec<u8>> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(AppError::BadRequest("Invalid WebP image data".into()));
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..12]);
    let mut pos = 12usize;
    let mut stripped_any = false;

    while pos + 8 <= bytes.len() {
        let fourcc = &bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let padded_len = chunk_len + (chunk_len & 1);
        let total = 8usize
            .checked_add(padded_len)
            .ok_or_else(|| AppError::BadRequest("Invalid WebP image data".into()))?;
        if pos + total > bytes.len() {
            return Err(AppError::BadRequest("Invalid WebP image data".into()));
        }
        if fourcc == b"EXIF" || fourcc == b"XMP " {
            stripped_any = true;
        } else {
            let chunk_start = out.len();
            out.extend_from_slice(&bytes[pos..pos + total]);
            if fourcc == b"VP8X" && chunk_len >= 1 {
                // Clear EXIF (bit 3) and XMP (bit 2) flags when metadata chunks are stripped.
                out[chunk_start + 8] &= !(0x08 | 0x04);
            }
        }
        pos += total;
    }

    if !stripped_any {
        return Ok(bytes.to_vec());
    }
    let riff_size = u32::try_from(out.len().saturating_sub(8))
        .map_err(|_| AppError::BadRequest("Invalid WebP image data".into()))?;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    Ok(out)
}

pub(super) fn strip_image_metadata(bytes: &[u8], ext: &str) -> AppResult<Vec<u8>> {
    match ext {
        "jpg" | "jpeg" => strip_jpeg_metadata(bytes),
        "png" => strip_png_metadata(bytes),
        "webp" => strip_webp_metadata(bytes),
        _ => Ok(bytes.to_vec()),
    }
}

pub(super) fn parse_photo_payload(raw: &str) -> AppResult<(Vec<u8>, &'static str)> {
    let trimmed = raw.trim();
    let (declared_ext, b64_part) = if let Some(rest) = trimmed.strip_prefix("data:") {
        let (header, data) = rest
            .split_once(',')
            .ok_or_else(|| AppError::BadRequest("Invalid attendance photo data".into()))?;
        let mime = header
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let ext = match mime.as_str() {
            "image/jpeg" | "image/jpg" => Some("jpg"),
            "image/png" => Some("png"),
            "image/webp" => Some("webp"),
            _ => {
                return Err(AppError::BadRequest(
                    "Attendance photo must be a JPEG, PNG, or WebP image".into(),
                ));
            }
        };
        (ext, data.trim())
    } else {
        (None, trimmed)
    };

    let bytes = STANDARD
        .decode(b64_part)
        .map_err(|_| AppError::BadRequest("Invalid attendance photo encoding".into()))?;
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Attendance photo is empty".into()));
    }
    if bytes.len() > ATTENDANCE_PHOTO_MAX_BYTES {
        return Err(AppError::BadRequest(
            "Attendance photo exceeds maximum size (512 KB)".into(),
        ));
    }

    let ext = match declared_ext {
        Some(ext) => ext,
        None => {
            if upload_service::validate_magic_bytes(&bytes, "jpg") {
                "jpg"
            } else if upload_service::validate_magic_bytes(&bytes, "png") {
                "png"
            } else if upload_service::validate_magic_bytes(&bytes, "webp") {
                "webp"
            } else {
                return Err(AppError::BadRequest(
                    "Attendance photo must be a JPEG, PNG, or WebP image".into(),
                ));
            }
        }
    };

    upload_service::validate_upload_bytes(&format!("photo.{ext}"), &bytes)?;
    let sanitized = strip_image_metadata(&bytes, ext)?;
    Ok((sanitized, ext))
}

pub(super) async fn store_attendance_photo_bytes(
    pool: &PgPool,
    company_id: Uuid,
    uploaded_by: Option<Uuid>,
    bytes: &[u8],
    ext: &str,
) -> AppResult<(String, String)> {
    let file_len = bytes.len() as i64;
    let company_bytes = uploaded_files::company_total_bytes(pool, company_id).await?;
    if company_bytes.saturating_add(file_len) > upload_service::MAX_COMPANY_UPLOAD_BYTES {
        return Err(AppError::BadRequest(
            "Company upload storage quota has been reached. Remove unused documents or contact support."
                .into(),
        ));
    }

    tokio::fs::create_dir_all(upload_path::UPLOAD_DIR)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to create upload dir: {e}")))?;

    let stored_name = format!("{}_att.{ext}", Uuid::new_v4());
    let file_path = upload_path::stored_path(&stored_name)?;
    tokio::fs::write(&file_path, bytes)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to save attendance photo: {e}")))?;

    if let Err(err) =
        uploaded_files::insert(pool, &stored_name, company_id, uploaded_by, file_len).await
    {
        let _ = tokio::fs::remove_file(&file_path).await;
        return Err(err);
    }

    let file_url = format!("{}{}", upload_path::UPLOAD_URL_PREFIX, stored_name);
    Ok((stored_name, file_url))
}

pub(super) async fn store_attendance_photo(
    pool: &PgPool,
    company_id: Uuid,
    uploaded_by: Option<Uuid>,
    raw_base64: &str,
) -> AppResult<(String, String)> {
    let (bytes, ext) = parse_photo_payload(raw_base64)?;
    store_attendance_photo_bytes(pool, company_id, uploaded_by, &bytes, ext).await
}

pub(super) async fn cleanup_stored_photo(pool: &PgPool, stored_name: &str) {
    let _ = uploaded_files::delete_by_stored_name(pool, stored_name).await;
    if let Ok(path) = upload_path::stored_path(stored_name)
        && let Ok(confined) = upload_path::confine_existing_file(&path)
    {
        let _ = tokio::fs::remove_file(&confined).await;
    }
}

pub async fn purge_expired_attendance_photos(pool: &PgPool) -> AppResult<u64> {
    let removed = attendance_records::purge_expired_photos(pool).await?;
    let count = removed.len() as u64;
    for stored_name in removed {
        if let Ok(path) = upload_path::stored_path(&stored_name)
            && let Ok(confined) = upload_path::confine_existing_file(&path)
        {
            let _ = tokio::fs::remove_file(&confined).await;
        }
    }
    Ok(count)
}
