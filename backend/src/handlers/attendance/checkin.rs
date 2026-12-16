use axum::{Json, extract::State, http::HeaderMap};

use super::{extract_device_cookie_and_ua, json_with_cookie};
use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::core::extract::ClientIp;
use crate::models::attendance::{
    AttendanceBreak, CheckInFaceIdRequest, CheckInQrFaceIdRequest, CheckInQrRequest,
    CheckOutRequest, ClaimQrRequest, ClaimQrResponse, CurrentBreaksResponse, QrTokenResponse,
    StartBreakRequest,
};
use crate::services::attendance_service::CheckInContext;
use crate::services::{
    attendance_break_service, attendance_service, audit_service::AuditRequestMeta,
};

fn reject_qr_method_disabled(
    user_id: uuid::Uuid,
    company_id: uuid::Uuid,
    token: Option<&str>,
    message: &str,
) -> AppError {
    attendance_service::log_qr_rejection(
        attendance_service::QR_REASON_NOT_ENABLED,
        Some(user_id),
        Some(company_id),
        None,
        token.map(attendance_service::qr_token_prefix).as_deref(),
    );
    AppError::BadRequest(message.into())
}

// ─── QR Code Generation (admin) ───

pub async fn generate_qr_token(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
) -> AppResult<Json<QrTokenResponse>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::GenerateAttendanceQr)?;

    // Also works for super_admin when managing a company
    // None: the admin console is its own display surface, so regenerating here
    // does not retire tokens shown on the physical kiosks.
    let resp = attendance_service::generate_qr_token(
        &state.pool,
        company_id,
        &state.config.frontend_url,
        None,
    )
    .await?;

    // Audit under its own entity type (a token mint is not a credential
    // creation), and never persist the live token or scan URL — an audit
    // reader must not gain a usable check-in token.
    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "create",
        "attendance_qr_token",
        None,
        None,
        Some(serde_json::json!({
            "expires_at": crate::core::datetime::format_rfc3339(resp.expires_at),
            "ttl_seconds": resp.ttl_seconds,
            "issuer": "console",
        })),
        Some("Generated new attendance QR token"),
        Some(&audit_meta),
    )
    .await;

    Ok(Json(resp))
}

// ─── Claim QR at decode time ───

pub async fn claim_qr_token(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ClaimQrRequest>,
) -> AppResult<Json<ClaimQrResponse>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    let effective = attendance_service::get_effective_method(&state.pool, company_id).await?;
    if effective.method != "qr_code" && effective.method != "qr_and_face_id" {
        return Err(reject_qr_method_disabled(
            auth.0.sub,
            company_id,
            Some(&req.token),
            "QR code check-in is not enabled for this company",
        ));
    }

    let resp = attendance_service::claim_qr_token(
        &state.pool,
        &req.token,
        company_id,
        employee_id,
        Some(auth.0.sub),
    )
    .await?;
    Ok(Json(resp))
}

// ─── Check In: QR ───

pub async fn check_in_qr(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    audit_meta: AuditRequestMeta,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<CheckInQrRequest>,
) -> AppResult<axum::response::Response> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    // Verify method is QR
    let effective = attendance_service::get_effective_method(&state.pool, company_id).await?;
    if effective.method != "qr_code" {
        return Err(reject_qr_method_disabled(
            auth.0.sub,
            company_id,
            Some(&req.token),
            "QR code check-in is not enabled for this company",
        ));
    }

    let (cookie_id, set_cookie, user_agent) = extract_device_cookie_and_ua(&headers, &state);
    let ctx = CheckInContext {
        user_id: Some(auth.0.sub),
        session_id: Some(auth.0.sid),
        cookie_device_id: Some(cookie_id),
        user_agent,
        passkey_id: None,
        passkey_is_synced: false,
        device_proof: req.device_proof,
        photo_base64: req.photo_base64,
        expected_record_id: None,
    };

    let mut record = attendance_service::check_in_qr_with_context(
        &state.pool,
        employee_id,
        company_id,
        &req.token,
        req.latitude,
        req.longitude,
        client_ip,
        &ctx,
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "create",
        "attendance_record",
        Some(record.id),
        None,
        Some(attendance_service::redact_attendance_for_audit(&record)),
        Some("Employee checked in via QR code"),
        Some(&audit_meta),
    )
    .await;

    record.redact_for_employee();
    Ok(json_with_cookie(record, set_cookie))
}

// ─── Check In: Face ID (and QR + Face ID) ───

/// Start the WebAuthn assertion ceremony for a face-id or combined qr_and_face_id
/// check-in. The completing call is `check_in_face_id` or `check_in_qr_face_id`.
pub async fn check_in_face_id_begin(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<crate::models::attendance::FaceIdBeginResponse>> {
    // Same preconditions as the completing call, checked early for a clear error.
    auth.employee_id()?;
    let company_id = auth.company_id()?;

    let effective = attendance_service::get_effective_method(&state.pool, company_id).await?;
    if effective.method != "face_id" && effective.method != "qr_and_face_id" {
        return Err(AppError::BadRequest(
            "Face ID check-in is not enabled for this company".into(),
        ));
    }

    let resp = attendance_service::face_id_begin(&state.pool, &state.webauthn, auth.0.sub).await?;
    Ok(Json(resp))
}

pub async fn check_in_face_id(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    audit_meta: AuditRequestMeta,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<CheckInFaceIdRequest>,
) -> AppResult<axum::response::Response> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    // Verify method is face_id
    let effective = attendance_service::get_effective_method(&state.pool, company_id).await?;
    if effective.method != "face_id" {
        return Err(AppError::BadRequest(
            "Face ID check-in is not enabled for this company".into(),
        ));
    }

    // Verify the passkey assertion server-side against this user's registered
    // credentials. A record whose method claims biometric presence must not be
    // creatable with a bare JWT.
    let face_id_info = attendance_service::face_id_verify(
        &state.pool,
        &state.webauthn,
        auth.0.sub,
        req.challenge_id,
        &req.credential,
    )
    .await?;

    let (cookie_id, set_cookie, user_agent) = extract_device_cookie_and_ua(&headers, &state);
    let ctx = CheckInContext {
        user_id: Some(auth.0.sub),
        session_id: Some(auth.0.sid),
        cookie_device_id: Some(cookie_id),
        user_agent,
        passkey_id: Some(face_id_info.passkey_id),
        passkey_is_synced: face_id_info.is_synced,
        device_proof: req.device_proof,
        photo_base64: req.photo_base64,
        expected_record_id: None,
    };

    let mut record = attendance_service::check_in_face_id_with_context(
        &state.pool,
        employee_id,
        company_id,
        req.latitude,
        req.longitude,
        client_ip,
        &ctx,
    )
    .await?;

    // Audit parity with the QR path.
    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "create",
        "attendance_record",
        Some(record.id),
        None,
        Some(attendance_service::redact_attendance_for_audit(&record)),
        Some("Employee checked in via Face ID"),
        Some(&audit_meta),
    )
    .await;

    record.redact_for_employee();
    Ok(json_with_cookie(record, set_cookie))
}

pub async fn check_in_qr_face_id(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    audit_meta: AuditRequestMeta,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<CheckInQrFaceIdRequest>,
) -> AppResult<axum::response::Response> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    let effective = attendance_service::get_effective_method(&state.pool, company_id).await?;
    if effective.method != "qr_and_face_id" {
        return Err(reject_qr_method_disabled(
            auth.0.sub,
            company_id,
            Some(&req.token),
            "Combined QR + Face ID check-in is not enabled for this company",
        ));
    }

    // Validate QR token first so an expired QR does not burn the WebAuthn challenge.
    attendance_service::validate_qr_token_for_employee(
        &state.pool,
        &req.token,
        company_id,
        employee_id,
        Some(auth.0.sub),
    )
    .await?;

    let face_id_info = attendance_service::face_id_verify(
        &state.pool,
        &state.webauthn,
        auth.0.sub,
        req.challenge_id,
        &req.credential,
    )
    .await?;

    let (cookie_id, set_cookie, user_agent) = extract_device_cookie_and_ua(&headers, &state);
    let ctx = CheckInContext {
        user_id: Some(auth.0.sub),
        session_id: Some(auth.0.sid),
        cookie_device_id: Some(cookie_id),
        user_agent,
        passkey_id: Some(face_id_info.passkey_id),
        passkey_is_synced: face_id_info.is_synced,
        device_proof: req.device_proof,
        photo_base64: req.photo_base64,
        expected_record_id: None,
    };

    let mut record = attendance_service::check_in_qr_face_id(
        &state.pool,
        employee_id,
        company_id,
        &req.token,
        req.latitude,
        req.longitude,
        client_ip,
        &ctx,
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "create",
        "attendance_record",
        Some(record.id),
        None,
        Some(attendance_service::redact_attendance_for_audit(&record)),
        Some("Employee checked in via QR code and Face ID"),
        Some(&audit_meta),
    )
    .await;

    record.redact_for_employee();
    Ok(json_with_cookie(record, set_cookie))
}

// ─── Check Out ───

pub async fn check_out(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    audit_meta: AuditRequestMeta,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<CheckOutRequest>,
) -> AppResult<axum::response::Response> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    let (cookie_id, set_cookie, user_agent) = extract_device_cookie_and_ua(&headers, &state);
    let ctx = CheckInContext {
        user_id: Some(auth.0.sub),
        session_id: Some(auth.0.sid),
        cookie_device_id: Some(cookie_id),
        user_agent,
        passkey_id: None,
        passkey_is_synced: false,
        device_proof: req.device_proof,
        photo_base64: req.photo_base64,
        expected_record_id: req.expected_record_id,
    };

    let mut record = attendance_service::check_out_with_context(
        &state.pool,
        employee_id,
        company_id,
        req.latitude,
        req.longitude,
        client_ip,
        &ctx,
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "update",
        "attendance_record",
        Some(record.id),
        None,
        Some(attendance_service::redact_attendance_for_audit(&record)),
        Some("Employee checked out"),
        Some(&audit_meta),
    )
    .await;

    record.redact_for_employee();
    Ok(json_with_cookie(record, set_cookie))
}

// ─── Break Punches ───

pub async fn current_breaks(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<CurrentBreaksResponse>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;
    Ok(Json(
        attendance_break_service::get_current_breaks(&state.pool, company_id, employee_id).await?,
    ))
}

pub async fn start_break(
    State(state): State<AppState>,
    auth: AuthUser,
    body: Option<Json<StartBreakRequest>>,
) -> AppResult<Json<AttendanceBreak>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;
    let req = body.map(|Json(b)| b).unwrap_or_default();
    Ok(Json(
        attendance_break_service::start_break(&state.pool, company_id, employee_id, req).await?,
    ))
}

pub async fn end_break(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<AttendanceBreak>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;
    Ok(Json(
        attendance_break_service::end_break(&state.pool, company_id, employee_id).await?,
    ))
}
