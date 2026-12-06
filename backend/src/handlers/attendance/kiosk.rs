use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, header},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::core::extract::ValidatedJson;
use crate::models::attendance::{KioskCheckInRequest, KioskCheckInResponse, QrTokenResponse};
use crate::models::attendance_kiosk::{
    CreateKioskCredentialRequest, CreateKioskCredentialResponse, KioskCredential,
    VerifyKioskPinRequest, VerifyKioskPinResponse,
};
use crate::models::user_company::StepUpConfirmRequest;
use crate::services::{attendance_service, audit_service::AuditRequestMeta};

// ─── Kiosk Credentials (admin) ───

pub async fn create_kiosk_credential(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateKioskCredentialRequest>,
) -> AppResult<Json<CreateKioskCredentialResponse>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageKiosks)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        req.actor_password.as_deref(),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;

    let (credential, secret) = attendance_service::create_kiosk_credential_with_pin(
        &state.pool,
        company_id,
        &req.label,
        req.pin.as_deref(),
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;

    let public_url = format!(
        "{}/kiosk#{}",
        state.config.frontend_url.trim_end_matches('/'),
        secret
    );

    Ok(Json(CreateKioskCredentialResponse {
        credential,
        secret,
        public_url,
    }))
}

pub async fn list_kiosk_credentials(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<KioskCredential>>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageKiosks)?;

    let creds = attendance_service::list_kiosk_credentials(&state.pool, company_id).await?;
    Ok(Json(creds))
}

pub async fn revoke_kiosk_credential(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    ValidatedJson(req): ValidatedJson<StepUpConfirmRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageKiosks)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        Some(&req.actor_password),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;

    attendance_service::revoke_kiosk_credential(
        &state.pool,
        id,
        company_id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ─── Kiosk QR (PUBLIC — no AuthUser) ───

/// Pull the bearer secret out of the `Authorization` header. Accepts either
/// `Authorization: Kiosk <secret>` (preferred) or `Authorization: Bearer <secret>` so
/// existing axios setups that always send Bearer keep working without a special case
/// in the frontend interceptor.
fn extract_kiosk_secret(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let mut parts = raw.splitn(2, ' ');
    let scheme = parts.next()?;
    let value = parts.next()?.trim();
    if value.is_empty() {
        return None;
    }
    if scheme.eq_ignore_ascii_case("Kiosk") || scheme.eq_ignore_ascii_case("Bearer") {
        Some(value.to_string())
    } else {
        None
    }
}

/// Public endpoint. Reads the kiosk secret from the `Authorization` header,
/// validates it, and returns the same `QrTokenResponse` shape as the authenticated
/// `generate_qr_token`. NEVER log the presented secret.
pub async fn kiosk_qr(
    State(state): State<AppState>,
    audit_meta: AuditRequestMeta,
    headers: HeaderMap,
) -> AppResult<Json<QrTokenResponse>> {
    let secret = extract_kiosk_secret(&headers)
        .ok_or_else(|| AppError::Unauthorized("Missing kiosk credential".into()))?;

    // `last_used_ip` is forensic evidence about an unauthenticated surface, so
    // it resolves through the same `core::client_ip` path as the audit trail
    // and the rate limiter. The local helper this replaced read the left-most
    // `X-Forwarded-For` entry unconditionally — the one value the caller sets.
    let ip = audit_meta.ip_address.as_deref();

    let (resp, _company_id) = attendance_service::generate_qr_via_kiosk(
        &state.pool,
        &secret,
        &state.config.frontend_url,
        ip,
    )
    .await?;

    // No audit row per mint: an always-on kiosk refreshes ~288×/day, which
    // drowned the audit trail (mislabeled as credential creations, carrying
    // the live token). The credential's last_used_at/last_used_ip heartbeat —
    // updated by generate_qr_via_kiosk — is the kiosk activity record.

    Ok(Json(resp))
}

pub async fn kiosk_check_in(
    State(state): State<AppState>,
    audit_meta: AuditRequestMeta,
    headers: HeaderMap,
    Json(req): Json<KioskCheckInRequest>,
) -> AppResult<Json<KioskCheckInResponse>> {
    let secret = extract_kiosk_secret(&headers)
        .ok_or_else(|| AppError::Unauthorized("Missing kiosk credential".into()))?;
    let ip = audit_meta.ip_address.as_deref();
    let resp = attendance_service::kiosk_camera_check_in(
        &state.pool,
        &secret,
        &req,
        ip,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(resp))
}

pub async fn kiosk_verify_pin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<VerifyKioskPinRequest>,
) -> AppResult<Json<VerifyKioskPinResponse>> {
    let secret = extract_kiosk_secret(&headers)
        .ok_or_else(|| AppError::Unauthorized("Missing kiosk credential".into()))?;
    let resp = attendance_service::verify_kiosk_pin(&state.pool, &secret, &req.pin).await?;
    Ok(Json(resp))
}
