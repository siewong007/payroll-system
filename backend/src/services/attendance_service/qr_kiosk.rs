use std::net::IpAddr;
use std::time::Duration;

use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::auto_close;
use super::checkin::{
    determine_checkin_status, ensure_no_active_checkin, insert_checkin, observe_network,
    push_unique_flag, redact_attendance_for_audit, status_for_locked_checkin,
};
use super::photo::{cleanup_stored_photo, parse_photo_payload, store_attendance_photo_bytes};
use super::settings::{get_company_timezone, get_effective_method_on};
use super::{
    CONSOLE_QR_TOKEN_TTL_SECONDS, CheckInContext, KIOSK_QR_TOKEN_TTL_SECONDS,
    MAX_ATTENDANCE_PHOTOS_PER_EMPLOYEE_PER_DAY, PERSONAL_QR_TOKEN_TTL_SECONDS,
    QR_TOKEN_CLAIM_TTL_SECONDS, QR_TOKEN_MAX_LIFETIME_SECONDS, QR_TOKEN_ROTATION_GRACE_SECONDS,
};
use crate::core::crypto::sha256_hex;
use crate::core::error::{AppError, AppResult};
use crate::models::attendance::{
    AttendanceRecord, ClaimQrResponse, CreatePersonalQrRequest, KioskCheckInRequest,
    KioskCheckInResponse, PersonalQrResponse, QrTokenResponse,
};
use crate::models::attendance_kiosk::{KioskCredential, VerifyKioskPinResponse};
use crate::repositories::attendance_records::{CheckInInsertParams, CheckOutUpdateParams};
use crate::repositories::{
    attendance_kiosk_credentials, attendance_personal_qr_tokens, attendance_qr_token_claims,
    attendance_qr_tokens, attendance_records, companies, employees, user_sessions,
};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::{attendance_device_service, attendance_network_service, settings_service};

// ─── QR Token Management ───

/// Issues a fresh QR token, retiring the previous one from the same display
/// surface. `kiosk_credential_id` is `None` for the admin console; each kiosk
/// retires only its own tokens, so kiosks on staggered refresh cycles no longer
/// revoke each other's still-displayed codes.
async fn mint_qr_token_on(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    company_id: Uuid,
    frontend_url: &str,
    kiosk_credential_id: Option<Uuid>,
) -> AppResult<QrTokenResponse> {
    let ttl_seconds = if let Some(kiosk_id) = kiosk_credential_id {
        attendance_qr_tokens::retire_for_kiosk_rotation(
            &mut **tx,
            company_id,
            kiosk_id,
            QR_TOKEN_ROTATION_GRACE_SECONDS,
            QR_TOKEN_MAX_LIFETIME_SECONDS,
        )
        .await?;
        KIOSK_QR_TOKEN_TTL_SECONDS
    } else {
        attendance_qr_tokens::revoke_unused_for_issuer(&mut **tx, company_id, None).await?;
        CONSOLE_QR_TOKEN_TTL_SECONDS
    };

    let token = Uuid::new_v4().to_string().replace('-', "");
    let token_hash = sha256_hex(token.as_bytes());
    let expires_at = OffsetDateTime::now_utc() + time::Duration::seconds(ttl_seconds);

    attendance_qr_tokens::insert(
        &mut **tx,
        company_id,
        &token_hash,
        expires_at,
        kiosk_credential_id,
    )
    .await?;

    let scan_url = format!(
        "{}/attendance/scan#token={}",
        frontend_url.trim_end_matches('/'),
        token
    );

    Ok(QrTokenResponse {
        token,
        expires_at,
        scan_url,
        ttl_seconds,
        company_name: None,
        timezone: None,
        pin_locked: None,
        festive_theme: None,
        festive_motion_enabled: None,
    })
}

pub async fn generate_qr_token(
    pool: &PgPool,
    company_id: Uuid,
    frontend_url: &str,
    kiosk_credential_id: Option<Uuid>,
) -> AppResult<QrTokenResponse> {
    let mut tx = pool.begin().await?;
    let resp = mint_qr_token_on(&mut tx, company_id, frontend_url, kiosk_credential_id).await?;
    tx.commit().await?;
    Ok(resp)
}

pub const QR_EXPIRED_MSG: &str = "Code expired, scan the new code on the kiosk";
pub const QR_INVALID_OR_USED_MSG: &str = "This code is invalid or has already been used";
pub const QR_REASON_WRONG_COMPANY: &str = "qr_wrong_company";
pub const QR_REASON_EXPIRED: &str = "qr_expired";
pub const QR_REASON_INVALID_OR_USED: &str = "qr_invalid_or_used";
pub const QR_REASON_NOT_ENABLED: &str = "qr_not_enabled";
pub const QR_REASON_GEOFENCE: &str = "qr_geofence";
pub const QR_REASON_NETWORK: &str = "qr_network";
pub const QR_REASON_ALREADY_CHECKED_IN: &str = "qr_already_checked_in";
pub const QR_REASON_DEVICE: &str = "qr_device";
pub const QR_REASON_PHOTO: &str = "qr_photo";
pub const QR_REASON_STALE_SESSION: &str = "qr_stale_session";
const QR_TOKEN_PREFIX_LEN: usize = 8;

/// Client-facing copy when the scanned code belongs to a different company.
pub fn qr_wrong_company_msg(company_name: &str) -> String {
    format!(
        "You're signed in to {company_name}. This code is for a different workplace, so scan your own workplace's kiosk."
    )
}

/// First 8 hex characters of the SHA-256 of the raw token. Never log the raw token.
pub fn qr_token_prefix(raw_token: &str) -> String {
    sha256_hex(raw_token.as_bytes())
        .chars()
        .take(QR_TOKEN_PREFIX_LEN)
        .collect()
}

pub fn log_qr_rejection(
    reason: &'static str,
    user_id: Option<Uuid>,
    company_id: Option<Uuid>,
    kiosk_id: Option<Uuid>,
    token_prefix: Option<&str>,
) {
    tracing::warn!(
        reason,
        user_id = ?user_id,
        company_id = ?company_id,
        kiosk_id = ?kiosk_id,
        token_prefix,
        "QR request rejected"
    );
}

fn qr_reject(
    reason: &'static str,
    user_id: Option<Uuid>,
    company_id: Option<Uuid>,
    kiosk_id: Option<Uuid>,
    token_prefix: Option<&str>,
    msg: impl Into<String>,
) -> AppError {
    log_qr_rejection(reason, user_id, company_id, kiosk_id, token_prefix);
    AppError::BadRequest(msg.into())
}

async fn signed_in_company_name(pool: &PgPool, company_id: Uuid) -> String {
    match companies::get(pool, company_id).await {
        Ok(Some(company)) if !company.name.trim().is_empty() => company.name,
        _ => "your company".to_string(),
    }
}

/// Map a post-token QR check-in failure (geofence, device, etc.) to a reason
/// code. Token failures already log inside the validators and return `None`
/// here so they are not logged twice.
pub fn classify_qr_checkin_reject_reason(err: &AppError) -> Option<&'static str> {
    let msg = match err {
        AppError::BadRequest(m) | AppError::Conflict(m) | AppError::Forbidden(m) => m.as_str(),
        _ => return None,
    };
    let m = msg.to_ascii_lowercase();
    if m.contains("already checked in") {
        return Some(QR_REASON_ALREADY_CHECKED_IN);
    }
    if m.contains("never checked out") || m.contains("more than 24 hours") {
        return Some(QR_REASON_STALE_SESSION);
    }
    if m.contains("approved office location")
        || m.contains("geofence")
        || m.contains("location is required")
    {
        return Some(QR_REASON_GEOFENCE);
    }
    if m.contains("approved office network") {
        return Some(QR_REASON_NETWORK);
    }
    if m.contains("attendance device")
        || m.contains("device has been revoked")
        || m.contains("pending hr approval")
        || m.contains("device ownership")
    {
        return Some(QR_REASON_DEVICE);
    }
    if m.contains("photo is required") {
        return Some(QR_REASON_PHOTO);
    }
    if m.contains("not enabled for this company") {
        return Some(QR_REASON_NOT_ENABLED);
    }
    if m.contains("scan the new code")
        || m.contains("different workplace")
        || m.contains("not valid for your workplace")
        || m.contains("invalid or has already been used")
    {
        return None;
    }
    Some("qr_rejected")
}

/// Validate a QR token without consuming it — multiple employees may check in with the
/// same active token during its TTL window. The `used` flag means admin-revoked (a new
/// token was generated), not employee-scanned.
pub async fn validate_qr_token_for_employee(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Option<Uuid>,
) -> AppResult<Uuid> {
    let (token_id, _) =
        validate_qr_token_details(pool, token, company_id, employee_id, user_id).await?;
    Ok(token_id)
}

pub async fn validate_qr_token(pool: &PgPool, token: &str, company_id: Uuid) -> AppResult<Uuid> {
    validate_qr_token_at(pool, token, company_id, OffsetDateTime::now_utc()).await
}

/// Same as [`validate_qr_token`], evaluated at an explicit instant so tests can
/// walk the rotation timeline without sleeping.
pub async fn validate_qr_token_at(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    at: OffsetDateTime,
) -> AppResult<Uuid> {
    let (token_id, _) = validate_live_qr_token(pool, token, company_id, None, at).await?;
    Ok(token_id)
}

pub(super) async fn validate_qr_token_details(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Option<Uuid>,
) -> AppResult<(Uuid, Option<Uuid>)> {
    validate_qr_token_details_at(
        pool,
        token,
        company_id,
        employee_id,
        user_id,
        OffsetDateTime::now_utc(),
    )
    .await
}

pub(super) async fn validate_qr_token_details_at(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Option<Uuid>,
    at: OffsetDateTime,
) -> AppResult<(Uuid, Option<Uuid>)> {
    let prefix = qr_token_prefix(token);
    let row = load_qr_token(pool, token).await?;
    let Some(t) = row else {
        return Err(qr_reject(
            QR_REASON_INVALID_OR_USED,
            user_id,
            Some(company_id),
            None,
            Some(&prefix),
            QR_INVALID_OR_USED_MSG,
        ));
    };
    if t.company_id != company_id {
        let name = signed_in_company_name(pool, company_id).await;
        log_qr_rejection(
            QR_REASON_WRONG_COMPANY,
            user_id,
            Some(company_id),
            t.kiosk_credential_id,
            Some(&prefix),
        );
        return Err(AppError::BadRequest(format!(
            "You're signed in to {company_name}. This code is for a different workplace, so scan your own workplace's kiosk.",
            company_name = name
        )));
    }
    if attendance_qr_token_claims::employee_already_used_token(pool, t.id, employee_id).await? {
        return Err(qr_reject(
            QR_REASON_INVALID_OR_USED,
            user_id,
            Some(company_id),
            t.kiosk_credential_id,
            Some(&prefix),
            QR_INVALID_OR_USED_MSG,
        ));
    }
    if let Some(claim) =
        attendance_qr_token_claims::find_for_employee(pool, t.id, employee_id).await?
        && claim.consumed_at.is_none()
        && claim.expires_at >= at
    {
        return Ok((t.id, t.kiosk_credential_id));
    }
    if !t.used && t.expires_at >= at {
        return Ok((t.id, t.kiosk_credential_id));
    }
    Err(qr_reject(
        QR_REASON_EXPIRED,
        user_id,
        Some(company_id),
        t.kiosk_credential_id,
        Some(&prefix),
        QR_EXPIRED_MSG,
    ))
}

async fn validate_live_qr_token(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    user_id: Option<Uuid>,
    at: OffsetDateTime,
) -> AppResult<(Uuid, Option<Uuid>)> {
    let prefix = qr_token_prefix(token);
    let row = load_qr_token(pool, token).await?;
    let Some(t) = row else {
        return Err(qr_reject(
            QR_REASON_INVALID_OR_USED,
            user_id,
            Some(company_id),
            None,
            Some(&prefix),
            QR_INVALID_OR_USED_MSG,
        ));
    };
    if t.company_id != company_id {
        let name = signed_in_company_name(pool, company_id).await;
        log_qr_rejection(
            QR_REASON_WRONG_COMPANY,
            user_id,
            Some(company_id),
            t.kiosk_credential_id,
            Some(&prefix),
        );
        return Err(AppError::BadRequest(format!(
            "You're signed in to {company_name}. This code is for a different workplace, so scan your own workplace's kiosk.",
            company_name = name
        )));
    }
    if !t.used && t.expires_at >= at {
        return Ok((t.id, t.kiosk_credential_id));
    }
    Err(qr_reject(
        QR_REASON_EXPIRED,
        user_id,
        Some(company_id),
        t.kiosk_credential_id,
        Some(&prefix),
        QR_EXPIRED_MSG,
    ))
}

async fn load_qr_token(
    pool: &PgPool,
    token: &str,
) -> AppResult<Option<crate::models::attendance::AttendanceQrToken>> {
    let token_hash = sha256_hex(token.as_bytes());
    attendance_qr_tokens::find_by_token(pool, &token_hash).await
}

/// Reserve a still-valid token for this employee so GPS, device proof, or
/// Face ID can finish after the kiosk rotates the displayed code. The claim
/// is proven server-side; client timestamps are ignored. Other employees can
/// still claim or use the same kiosk token.
pub async fn claim_qr_token(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Option<Uuid>,
) -> AppResult<ClaimQrResponse> {
    claim_qr_token_at(
        pool,
        token,
        company_id,
        employee_id,
        user_id,
        OffsetDateTime::now_utc(),
    )
    .await
}

pub async fn claim_qr_token_at(
    pool: &PgPool,
    token: &str,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Option<Uuid>,
    at: OffsetDateTime,
) -> AppResult<ClaimQrResponse> {
    // A claim is only accepted while the displayed token is still live.
    // Completing check-in later is allowed via the claim window.
    let (token_id, kiosk_id) = validate_live_qr_token(pool, token, company_id, user_id, at).await?;
    if attendance_qr_token_claims::employee_already_used_token(pool, token_id, employee_id).await? {
        return Err(qr_reject(
            QR_REASON_INVALID_OR_USED,
            user_id,
            Some(company_id),
            kiosk_id,
            Some(&qr_token_prefix(token)),
            QR_INVALID_OR_USED_MSG,
        ));
    }
    let expires_at = at + time::Duration::seconds(QR_TOKEN_CLAIM_TTL_SECONDS);
    let claim = attendance_qr_token_claims::upsert_claim(
        pool,
        company_id,
        token_id,
        employee_id,
        at,
        expires_at,
    )
    .await?;
    if claim.consumed_at.is_some() {
        return Err(qr_reject(
            QR_REASON_INVALID_OR_USED,
            user_id,
            Some(company_id),
            kiosk_id,
            Some(&qr_token_prefix(token)),
            QR_INVALID_OR_USED_MSG,
        ));
    }
    let ttl_seconds = (claim.expires_at - at).whole_seconds().max(0);
    Ok(ClaimQrResponse {
        expires_at: claim.expires_at,
        ttl_seconds,
    })
}

pub(super) async fn mark_qr_token_consumed<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    company_id: Uuid,
    token_id: Uuid,
    employee_id: Uuid,
) -> AppResult<()> {
    attendance_qr_token_claims::mark_consumed(
        executor,
        company_id,
        token_id,
        employee_id,
        OffsetDateTime::now_utc(),
    )
    .await
}

// ─── Kiosk Credentials (public-URL kiosk display) ───

/// Mint a kiosk credential. Returns the model and the plaintext secret. The plaintext
/// is the only chance the caller has to learn the secret — the server stores only its
/// hash. Caller must surface it to the admin once and then drop it.
/// Create a named kiosk credential without a PIN lock.
pub async fn create_kiosk_credential(
    pool: &PgPool,
    company_id: Uuid,
    label: &str,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<(KioskCredential, String)> {
    create_kiosk_credential_with_pin(pool, company_id, label, None, created_by, audit_meta).await
}

/// Create a named kiosk credential with an optional 4–8 digit PIN lock.
pub async fn create_kiosk_credential_with_pin(
    pool: &PgPool,
    company_id: Uuid,
    label: &str,
    pin: Option<&str>,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<(KioskCredential, String)> {
    let label = label.trim();
    if label.is_empty() || label.len() > 100 {
        return Err(AppError::BadRequest(
            "Label must be 1–100 characters".into(),
        ));
    }

    let pin_hash = match pin.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => {
            if !(4..=8).contains(&p.len()) || !p.chars().all(|c| c.is_ascii_digit()) {
                return Err(AppError::BadRequest(
                    "Kiosk PIN must be 4–8 numeric digits".into(),
                ));
            }
            Some(crate::services::auth_service::hash_password(p).await?)
        }
        None => None,
    };

    // 64 hex chars = ~244 bits of entropy (2 × Uuid v4). Mirrors the existing token
    // shape used by `generate_qr_token`. Way beyond brute-forceable, especially with
    // the route-level rate limit.
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let token_hash = sha256_hex(secret.as_bytes());
    let token_prefix = token_hash[..8].to_string();

    let cred = attendance_kiosk_credentials::insert(
        pool,
        company_id,
        label,
        &token_hash,
        &token_prefix,
        pin_hash.as_deref(),
        created_by,
    )
    .await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(created_by),
        "create",
        "attendance_kiosk_credential",
        Some(cred.id),
        None,
        Some(serde_json::json!({
            "id": cred.id,
            "company_id": cred.company_id,
            "label": cred.label,
            "token_prefix": cred.token_prefix,
        })),
        Some("Attendance kiosk credential created"),
        audit_meta,
    )
    .await;

    Ok((cred, secret))
}

pub async fn list_kiosk_credentials(
    pool: &PgPool,
    company_id: Uuid,
) -> AppResult<Vec<KioskCredential>> {
    attendance_kiosk_credentials::list_for_company(pool, company_id).await
}

pub async fn revoke_kiosk_credential(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    revoked_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = attendance_kiosk_credentials::get_active_for_company(pool, id, company_id)
        .await?
        .ok_or_else(|| {
            AppError::NotFound("Kiosk credential not found or already revoked".into())
        })?;

    let mut tx = pool.begin().await?;
    let revoked = attendance_kiosk_credentials::revoke(&mut *tx, id, company_id).await?;
    if !revoked {
        return Err(AppError::NotFound(
            "Kiosk credential not found or already revoked".into(),
        ));
    }
    attendance_qr_tokens::revoke_unused_for_issuer(&mut *tx, company_id, Some(id)).await?;
    tx.commit().await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(revoked_by),
        "revoke",
        "attendance_kiosk_credential",
        Some(id),
        Some(serde_json::json!({
            "id": existing.id,
            "company_id": existing.company_id,
            "label": existing.label,
            "token_prefix": existing.token_prefix,
            "revoked_at": existing.revoked_at.map(crate::core::datetime::format_rfc3339),
        })),
        Some(serde_json::json!({ "revoked": true })),
        Some("Attendance kiosk credential revoked"),
        audit_meta,
    )
    .await;

    Ok(())
}

/// Validate a kiosk secret presented by an unauthenticated tablet, then mint a fresh
/// QR token for that kiosk's company. Reuses `generate_qr_token` so the QR rotation
/// behaviour stays identical across the admin-logged-in flow and the public flow.
///
/// SECURITY: never log the presented secret. On rejection, sleep briefly to flatten
/// any timing variance between "no such hash" and "found but revoked".
pub async fn generate_qr_via_kiosk(
    pool: &PgPool,
    presented_secret: &str,
    frontend_url: &str,
    client_ip: Option<&str>,
) -> AppResult<(QrTokenResponse, Uuid)> {
    let hash = sha256_hex(presented_secret.as_bytes());
    let mut tx = pool.begin().await?;
    let cred = attendance_kiosk_credentials::find_active_by_hash_locked(&mut *tx, &hash).await?;

    let cred = match cred {
        Some(c) => c,
        None => {
            drop(tx);
            tokio::time::sleep(Duration::from_millis(150)).await;
            return Err(AppError::Unauthorized("Invalid kiosk credential".into()));
        }
    };

    let mut resp = mint_qr_token_on(&mut tx, cred.company_id, frontend_url, Some(cred.id)).await?;
    tx.commit().await?;

    let company = companies::get(pool, cred.company_id).await?;
    let timezone = get_company_timezone(pool, cred.company_id).await;
    resp.company_name = company.as_ref().map(|c| c.name.clone());
    resp.timezone = Some(timezone);
    resp.pin_locked = Some(cred.has_pin);
    if let Ok(resolved) =
        crate::services::company_service::get_company_theme(pool, cred.company_id).await
    {
        resp.festive_theme = Some(resolved.effective_festive_theme);
        resp.festive_motion_enabled = Some(resolved.effective_festive_motion_enabled);
    } else {
        resp.festive_theme = company.as_ref().map(|c| c.festive_theme.clone());
        resp.festive_motion_enabled = company.as_ref().map(|c| c.festive_motion_enabled);
    }

    // Best-effort heartbeat; failure to record this should not block the kiosk.
    if let Err(e) = attendance_kiosk_credentials::mark_used(pool, cred.id, client_ip).await {
        tracing::warn!("Failed to update kiosk last_used: {}", e);
    }

    Ok((resp, cred.company_id))
}

/// Verify the optional PIN configured on a kiosk credential before unlocking
/// mode-switching or unpairing on a shared kiosk tablet.
pub async fn verify_kiosk_pin(
    pool: &PgPool,
    presented_secret: &str,
    pin: &str,
) -> AppResult<VerifyKioskPinResponse> {
    let hash = sha256_hex(presented_secret.as_bytes());
    let row = attendance_kiosk_credentials::find_pin_hash_by_token_hash(pool, &hash).await?;
    let (_id, pin_hash) = match row {
        Some(r) => r,
        None => {
            tokio::time::sleep(Duration::from_millis(150)).await;
            return Err(AppError::Unauthorized("Invalid kiosk credential".into()));
        }
    };
    let valid = match pin_hash {
        Some(stored_hash) => {
            crate::services::auth_service::verify_password(pin.trim(), &stored_hash)
                .await
                .unwrap_or(false)
        }
        None => true,
    };
    if !valid {
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Ok(VerifyKioskPinResponse { valid })
}

// ─── Personal Rotating QR & Kiosk Camera Check-In ───

pub async fn create_personal_qr_token(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Uuid,
    req: &CreatePersonalQrRequest,
    ctx: &CheckInContext,
) -> AppResult<PersonalQrResponse> {
    let action = match req.action.as_deref().map(str::trim) {
        Some("check_in") => "check_in".to_string(),
        Some("check_out") => "check_out".to_string(),
        Some(_) => {
            return Err(AppError::BadRequest(
                "Personal QR action must be 'check_in' or 'check_out'".into(),
            ));
        }
        None => {
            if attendance_records::find_latest_open_24h(pool, employee_id, company_id)
                .await?
                .is_some()
            {
                "check_out".to_string()
            } else {
                "check_in".to_string()
            }
        }
    };

    let security = attendance_device_service::get_security_settings(pool, company_id).await?;
    if action == "check_in" && security.photo_mode == "none" {
        return Err(AppError::Forbidden(
            "Kiosk camera check-in requires attendance photo verification to be enabled.".into(),
        ));
    }

    let device_outcome = attendance_device_service::verify_device_for_action_with_session(
        pool,
        company_id,
        employee_id,
        user_id,
        "personal_qr",
        req.device_proof.as_ref(),
        ctx.session_id,
        ctx.cookie_device_id,
        action != "check_out",
    )
    .await?;

    let token = Uuid::new_v4().simple().to_string();
    let token_hash = sha256_hex(token.as_bytes());
    let expires_at =
        OffsetDateTime::now_utc() + time::Duration::seconds(PERSONAL_QR_TOKEN_TTL_SECONDS);

    let mut tx = pool.begin().await?;
    employees::lock_for_update(&mut *tx, employee_id, company_id).await?;
    attendance_personal_qr_tokens::revoke_active_for_employee(&mut *tx, company_id, employee_id)
        .await?;
    attendance_personal_qr_tokens::insert(
        &mut *tx,
        company_id,
        employee_id,
        user_id,
        &token_hash,
        &action,
        device_outcome.verified_device_id,
        ctx.cookie_device_id,
        ctx.session_id,
        ctx.passkey_id,
        ctx.user_agent.as_deref(),
        expires_at,
    )
    .await?;
    tx.commit().await?;

    Ok(PersonalQrResponse {
        qr_payload: format!("payroll-kiosk:{token}"),
        token,
        action,
        expires_at,
        ttl_seconds: PERSONAL_QR_TOKEN_TTL_SECONDS,
    })
}

pub async fn kiosk_camera_check_in(
    pool: &PgPool,
    presented_kiosk_secret: &str,
    req: &KioskCheckInRequest,
    kiosk_client_ip: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<KioskCheckInResponse> {
    let candidate_photo = req
        .photo_base64
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let parsed_candidate_photo = match candidate_photo {
        Some(raw) => Some(parse_photo_payload(raw)?),
        None => None,
    };

    let raw_token = req
        .personal_token
        .trim()
        .strip_prefix("payroll-kiosk:")
        .unwrap_or(req.personal_token.trim());
    if raw_token.is_empty() {
        return Err(AppError::BadRequest(
            "Invalid or expired personal attendance QR pass".into(),
        ));
    }

    let kiosk_hash = sha256_hex(presented_kiosk_secret.as_bytes());
    let cred = attendance_kiosk_credentials::find_active_by_hash(pool, &kiosk_hash).await?;
    let cred = match cred {
        Some(c) => c,
        None => {
            tokio::time::sleep(Duration::from_millis(150)).await;
            return Err(AppError::Unauthorized("Invalid kiosk credential".into()));
        }
    };

    let mut tx = pool.begin().await?;
    let security = companies::get_attendance_security_settings(&mut *tx, cred.company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Company not found".into()))?;
    let raw_photo = if security.photo_mode == "none" {
        None
    } else {
        candidate_photo
    };

    let token_hash = sha256_hex(raw_token.as_bytes());
    let personal = attendance_personal_qr_tokens::consume_by_hash_for_company(
        &mut *tx,
        &token_hash,
        cred.company_id,
    )
    .await?
    .ok_or_else(|| AppError::BadRequest("Invalid or expired personal attendance QR pass".into()))?;

    let employee = employees::get(&mut *tx, personal.employee_id, cred.company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee profile not found".into()))?;
    if employee.is_active != Some(true)
        || employee.deleted_at.is_some()
        || employee.archived_at.is_some()
    {
        return Err(AppError::Forbidden(
            "Employee account is inactive or archived.".into(),
        ));
    }

    let effective = get_effective_method_on(&mut tx, cred.company_id).await?;
    let requires_biometric_photo =
        matches!(effective.method.as_str(), "face_id" | "qr_and_face_id");
    if personal.action == "check_in" {
        if security.photo_mode == "none" {
            return Err(AppError::Forbidden(
                "Kiosk camera check-in requires attendance photo verification to be enabled."
                    .into(),
            ));
        }
        if raw_photo.is_none() {
            return Err(AppError::BadRequest(
                if requires_biometric_photo {
                    "A live kiosk snapshot photo is required for this company"
                } else {
                    "A live kiosk snapshot photo is required for kiosk check-in"
                }
                .into(),
            ));
        }
    }

    tx.commit().await?;

    let tz = get_company_timezone(pool, cred.company_id).await;

    // Validate open-session preconditions BEFORE writing any photo to disk.
    let preloaded_open = if personal.action == "check_out" {
        let open =
            attendance_records::find_latest_open_24h(pool, personal.employee_id, cred.company_id)
                .await?;
        let Some(open_rec) = open else {
            return match attendance_records::find_open_with_local_date(
                pool,
                personal.employee_id,
                &tz,
            )
            .await?
            {
                Some(info)
                    if info.record.company_id == cred.company_id
                        && info.record.check_in_at <= personal.created_at =>
                {
                    Err(AppError::BadRequest(format!(
                        "Your session from {} is more than 24 hours old and can no longer be closed here. Ask an administrator to correct it.",
                        info.local_date
                    )))
                }
                Some(_) => Err(AppError::Conflict(
                    "Your previous check-in session was already closed. Refresh attendance to see your current status."
                        .into(),
                )),
                _ => Err(AppError::BadRequest(
                    "No active check-in found. Please check in before checking out.".into(),
                )),
            };
        };
        if open_rec.check_in_at > personal.created_at {
            return Err(AppError::Conflict(
                "Your previous check-in session was already closed. Refresh attendance to see your current status."
                    .into(),
            ));
        }
        Some(open_rec)
    } else {
        ensure_no_active_checkin(pool, personal.employee_id, &tz).await?;
        if !security.allow_split_shifts
            && attendance_records::exists_completed_checkin_today(pool, personal.employee_id, &tz)
                .await?
        {
            return Err(AppError::BadRequest(
                "You have already completed a shift today. Split shifts are disabled for this company."
                    .into(),
            ));
        }
        None
    };

    let parsed_kiosk_ip = kiosk_client_ip.and_then(|s| s.parse::<IpAddr>().ok());
    let offsite_network = if personal.action == "check_out" {
        Some(
            attendance_network_service::flag_for_checkout(pool, cred.company_id, parsed_kiosk_ip)
                .await?,
        )
    } else {
        attendance_network_service::validate_for_checkin(
            pool,
            cred.company_id,
            personal.employee_id,
            parsed_kiosk_ip,
        )
        .await?
    };

    let stored_photo = match parsed_candidate_photo
        .as_ref()
        .filter(|_| security.photo_mode != "none")
    {
        Some((bytes, ext)) => {
            if attendance_records::count_photos_for_employee_today(
                pool,
                cred.company_id,
                personal.employee_id,
                &tz,
            )
            .await?
                >= MAX_ATTENDANCE_PHOTOS_PER_EMPLOYEE_PER_DAY
            {
                return Err(AppError::BadRequest(
                    "Daily attendance photo limit reached.".into(),
                ));
            }
            Some(
                store_attendance_photo_bytes(
                    pool,
                    cred.company_id,
                    Some(personal.user_id),
                    bytes,
                    ext,
                )
                .await?,
            )
        }
        None => None,
    };
    let photo_url = stored_photo.as_ref().map(|(_, url)| url.as_str());
    let photo_captured = photo_url.is_some();

    let cookie_changed = if let Some(dev_id) = personal.device_id {
        crate::repositories::employee_attendance_devices::find_for_employee_by_id(
            pool,
            dev_id,
            cred.company_id,
            personal.employee_id,
        )
        .await?
        .is_some_and(|d| {
            d.cookie_device_id
                .is_some_and(|stored| Some(stored) != personal.cookie_device_id)
        })
    } else {
        false
    };

    let outcome: Result<(AttendanceRecord, OffsetDateTime, String), AppError> = async {
        if personal.action == "check_out" {
            let max_overtime_hours = settings_service::overtime_settings(pool, cred.company_id)
                .await
                .max_overtime_hours_per_day;
            let untrusted = security.device_mode != "none" && personal.device_id.is_none();
            let mut flags = Vec::new();
            if untrusted {
                push_unique_flag(&mut flags, "untrusted_device");
            }
            if cookie_changed {
                push_unique_flag(&mut flags, "device_cookie_changed");
            }
            if let Some(ref open) = preloaded_open {
                if let Some(in_dev) = open.check_in_device_id {
                    if personal.device_id != Some(in_dev) {
                        push_unique_flag(&mut flags, "device_mismatch");
                    }
                } else if let (Some(in_cookie), Some(out_cookie)) =
                    (open.check_in_cookie_id, personal.cookie_device_id)
                    && in_cookie != out_cookie
                {
                    push_unique_flag(&mut flags, "device_mismatch");
                }
            }

            let mut check_tx = pool.begin().await?;
            let mut shared_other_ids = Vec::new();
            if let Some(cookie_id) = personal.cookie_device_id {
                shared_other_ids = attendance_records::find_other_employee_records_by_cookie_24h(
                    &mut *check_tx,
                    cred.company_id,
                    personal.employee_id,
                    cookie_id,
                )
                .await?;
                if !shared_other_ids.is_empty() {
                    push_unique_flag(&mut flags, "shared_device");
                }
            }
            let updated = attendance_records::check_out_with_context(
                &mut check_tx,
                &CheckOutUpdateParams {
                    employee_id: personal.employee_id,
                    expected_record_id: preloaded_open.as_ref().map(|r| r.id),
                    latitude: None,
                    longitude: None,
                    company_id: cred.company_id,
                    tz: &tz,
                    outside_geofence: false,
                    offsite_network: offsite_network == Some(true),
                    max_overtime_hours,
                    session_id: personal.session_id,
                    device_id: personal.device_id,
                    cookie_id: personal.cookie_device_id,
                    user_agent: personal.user_agent.as_deref(),
                    untrusted_device: untrusted,
                    anomaly_flags: &flags,
                    photo_url,
                },
            )
            .await?;
            match updated {
                Some(rec) => {
                    if !shared_other_ids.is_empty() {
                        attendance_records::append_anomaly_flag(
                            &mut *check_tx,
                            &shared_other_ids,
                            "shared_device",
                        )
                        .await?;
                    }
                    check_tx.commit().await?;
                    let ts = rec.check_out_at.unwrap_or(rec.updated_at);
                    let st = rec.status.clone();
                    Ok((rec, ts, st))
                }
                None => {
                    match attendance_records::find_open_with_local_date(
                        pool,
                        personal.employee_id,
                        &tz,
                    )
                    .await?
                    {
                        Some(info)
                            if preloaded_open
                                .as_ref()
                                .is_some_and(|open| open.id == info.record.id)
                                && info.record.company_id == cred.company_id =>
                        {
                            Err(AppError::BadRequest(format!(
                                "Your session from {} is more than 24 hours old and can no longer be closed here. Ask an administrator to correct it.",
                                info.local_date
                            )))
                        }
                        _ => Err(AppError::Conflict(
                            "Your previous check-in session was already closed. Refresh attendance to see your current status."
                                .into(),
                        )),
                    }
                }
            }
        } else {
            let status =
                determine_checkin_status(pool, personal.employee_id, cred.company_id, &tz).await?;
            let untrusted = if security.device_mode == "none" {
                None
            } else {
                Some(personal.device_id.is_none())
            };
            let mut flags = Vec::new();
            if untrusted == Some(true) {
                push_unique_flag(&mut flags, "untrusted_device");
            }
            if cookie_changed {
                push_unique_flag(&mut flags, "device_cookie_changed");
            }
            if let Some(session_id) = personal.session_id
                && user_sessions::is_fresh_with_prior_session(pool, personal.user_id, session_id)
                    .await
                    .unwrap_or(false)
            {
                push_unique_flag(&mut flags, "fresh_session");
            }

            let (rec, closed_prior_id) = insert_checkin(pool, personal.employee_id, &tz, || async {
                let mut in_tx = pool.begin().await?;
                employees::lock_for_update(&mut *in_tx, personal.employee_id, cred.company_id)
                    .await?;
                let closed_prior_id = auto_close::close_stale_for_employee_in_tx(
                    &mut in_tx,
                    cred.company_id,
                    personal.employee_id,
                    &tz,
                )
                .await?;
                if !security.allow_split_shifts
                    && attendance_records::exists_completed_checkin_today(
                        &mut *in_tx,
                        personal.employee_id,
                        &tz,
                    )
                    .await?
                {
                    return Err(AppError::BadRequest(
                        "You have already completed a shift today. Split shifts are disabled for this company."
                            .into(),
                    ));
                }
                let mut tx_flags = flags.clone();
                let mut shared_other_ids = Vec::new();
                if let Some(cookie_id) = personal.cookie_device_id {
                    shared_other_ids =
                        attendance_records::find_other_employee_records_by_cookie_24h(
                            &mut *in_tx,
                            cred.company_id,
                            personal.employee_id,
                            cookie_id,
                        )
                        .await?;
                    if !shared_other_ids.is_empty() {
                        push_unique_flag(&mut tx_flags, "shared_device");
                    }
                }

        let locked_status = status_for_locked_checkin(
            &mut in_tx, personal.employee_id, cred.company_id, &tz, &status,
        )
        .await?;
                let record = attendance_records::insert_checked_in(
                    &mut *in_tx,
                    &CheckInInsertParams {
                        company_id: cred.company_id,
                        employee_id: personal.employee_id,
                        method: "kiosk_photo",
                        status: &locked_status,
                        latitude: None,
                        longitude: None,
                        qr_token_id: None,
                        is_outside_geofence: false,
                        is_offsite_network: offsite_network,
                        session_id: personal.session_id,
                        device_id: personal.device_id,
                        cookie_id: personal.cookie_device_id,
                        passkey_id: personal.passkey_id,
                        user_agent: personal.user_agent.as_deref(),
                        is_untrusted_device: untrusted,
                        anomaly_flags: &tx_flags,
                        photo_url,
                    },
                )
                .await?;

                if !shared_other_ids.is_empty() {
                    attendance_records::append_anomaly_flag(
                        &mut *in_tx,
                        &shared_other_ids,
                        "shared_device",
                    )
                    .await?;
                }
                        attendance_records::sync_split_session_early_leave(&mut *in_tx, record.id, &tz, false).await?;

        attendance_records::delete_auto_absent_today(
                    &mut *in_tx,
                    personal.employee_id,
                    &tz,
                )
                .await?;
                in_tx.commit().await?;
                Ok((record, closed_prior_id))
            })
            .await?;

            if let Some(closed_id) = closed_prior_id {
                tracing::info!(
                    company_id = %cred.company_id,
                    employee_id = %personal.employee_id,
                    closed_record_id = %closed_id,
                    new_record_id = %rec.id,
                    "auto-closed stale prior-day session on kiosk camera check-in"
                );
                let _ = audit_service::log_action_with_metadata(
                    pool,
                    Some(cred.company_id),
                    Some(personal.user_id),
                    "auto_close",
                    "attendance_record",
                    Some(closed_id),
                    None,
                    Some(serde_json::json!({
                        "employee_id": personal.employee_id,
                        "auto_closed": true,
                        "replaced_by_record_id": rec.id,
                    })),
                    Some("Auto-closed stale prior-day attendance session on new check-in"),
                    audit_meta,
                )
                .await;
            }

            observe_network(
                pool,
                cred.company_id,
                personal.employee_id,
                parsed_kiosk_ip,
                offsite_network != Some(true),
            )
            .await;
            let ts = rec.check_in_at;
            let st = rec.status.clone();
            Ok((rec, ts, st))
        }
    }
    .await;

    let (record, timestamp, status) = match outcome {
        Ok(res) => {
            if let Some((ref stored_name, ref expected_url)) = stored_photo {
                let kept_url = if personal.action == "check_out" {
                    res.0.check_out_photo_url.as_deref()
                } else {
                    res.0.check_in_photo_url.as_deref()
                };
                if kept_url != Some(expected_url.as_str()) {
                    cleanup_stored_photo(pool, stored_name).await;
                }
            }
            res
        }
        Err(e) => {
            if let Some((ref stored_name, _)) = stored_photo {
                cleanup_stored_photo(pool, stored_name).await;
            }
            return Err(e);
        }
    };

    let _ = attendance_kiosk_credentials::mark_used(pool, cred.id, kiosk_client_ip).await;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(cred.company_id),
        Some(personal.user_id),
        if personal.action == "check_out" {
            "update"
        } else {
            "create"
        },
        "attendance_record",
        Some(record.id),
        None,
        Some(redact_attendance_for_audit(&record)),
        Some(if personal.action == "check_out" {
            "Employee checked out via Kiosk Camera"
        } else {
            "Employee checked in via Kiosk Camera"
        }),
        audit_meta,
    )
    .await;

    Ok(KioskCheckInResponse {
        action: personal.action,
        employee_name: employee.full_name,
        employee_number: employee.employee_number,
        timestamp,
        status,
        photo_captured,
    })
}

#[cfg(test)]
mod qr_reject_unit_tests {
    use super::{QR_TOKEN_PREFIX_LEN, qr_token_prefix, qr_wrong_company_msg};
    use crate::core::crypto::sha256_hex;
    use crate::core::error::AppError;

    #[test]
    fn wrong_company_message_names_the_signed_in_company() {
        let msg = qr_wrong_company_msg("Salim Inn");
        assert_eq!(
            msg,
            "You're signed in to Salim Inn. This code is for a different workplace, so scan your own workplace's kiosk."
        );
    }

    #[test]
    fn token_prefix_is_hash_prefix_and_never_the_raw_token() {
        let raw = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let prefix = qr_token_prefix(raw);
        assert_eq!(prefix.len(), QR_TOKEN_PREFIX_LEN);
        assert_eq!(prefix, &sha256_hex(raw.as_bytes())[..QR_TOKEN_PREFIX_LEN]);
        assert_ne!(prefix, &raw[..QR_TOKEN_PREFIX_LEN]);
    }

    #[test]
    fn classify_skips_token_errors_already_logged_and_flags_geofence() {
        use super::classify_qr_checkin_reject_reason;
        assert_eq!(
            classify_qr_checkin_reject_reason(&AppError::BadRequest(
                "Code expired, scan the new code on the kiosk".into()
            )),
            None
        );
        assert_eq!(
            classify_qr_checkin_reject_reason(&AppError::BadRequest(qr_wrong_company_msg(
                "Salim Inn"
            ))),
            None
        );
        assert_eq!(
            classify_qr_checkin_reject_reason(&AppError::BadRequest(String::from(
                "You are outside all approved office locations."
            ))),
            Some(super::QR_REASON_GEOFENCE)
        );
        assert_eq!(
            classify_qr_checkin_reject_reason(&AppError::BadRequest(
                "Location is required for check-in. Please enable location services.".into()
            )),
            Some(super::QR_REASON_GEOFENCE)
        );
    }
}
