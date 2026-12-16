use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
};
use uuid::Uuid;

use super::{DeviceListQuery, extract_device_cookie_and_ua, json_with_cookie};
use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::attendance::{
    AttendanceAnomaliesQuery, AttendanceAnomaliesReport, AttendanceSecuritySettings,
    CreatePersonalQrRequest, DeviceChallengeRequest, EmployeeAttendanceDevice,
    EmployeeAttendanceDeviceWithEmployee, EnrollDeviceRequest, RevokeDeviceRequest,
    UpdateAttendanceSecuritySettingsRequest,
};
use crate::services::attendance_service::CheckInContext;
use crate::services::{
    attendance_device_service, attendance_service, audit_service::AuditRequestMeta,
};

// ─── Anti-Buddy-Punching: Bound Devices, Security Settings, Anomalies, Personal QR ───

pub async fn create_device_challenge(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(req): Json<DeviceChallengeRequest>,
) -> AppResult<axum::response::Response> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;
    let (cookie_id, set_cookie, _user_agent) = extract_device_cookie_and_ua(&headers, &state);
    let resp = attendance_device_service::issue_challenge_with_context(
        &state.pool,
        company_id,
        auth.0.sub,
        employee_id,
        &req.purpose,
        Some(auth.0.sid),
        Some(cookie_id),
    )
    .await?;
    Ok(json_with_cookie(resp, set_cookie))
}

pub async fn enroll_device(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    audit_meta: AuditRequestMeta,
    Json(req): Json<EnrollDeviceRequest>,
) -> AppResult<axum::response::Response> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;
    let (cookie_id, set_cookie, user_agent) = extract_device_cookie_and_ua(&headers, &state);
    let device = attendance_device_service::enroll_device(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        &req,
        Some(cookie_id),
        user_agent.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(json_with_cookie(device, set_cookie))
}

pub async fn my_devices(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<EmployeeAttendanceDevice>>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;
    let devices =
        attendance_device_service::list_my_devices(&state.pool, company_id, employee_id).await?;
    Ok(Json(devices))
}

pub async fn list_company_devices(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<DeviceListQuery>,
) -> AppResult<Json<Vec<EmployeeAttendanceDeviceWithEmployee>>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;
    let devices = attendance_device_service::list_company_devices(
        &state.pool,
        company_id,
        q.status.as_deref(),
    )
    .await?;
    Ok(Json(devices))
}

pub async fn approve_device(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<EmployeeAttendanceDevice>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageAttendance)?;
    let device = attendance_device_service::approve_device(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        auth.is_super_admin(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(device))
}

pub async fn revoke_device(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<RevokeDeviceRequest>>,
) -> AppResult<Json<EmployeeAttendanceDevice>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageAttendance)?;
    let reason = body.and_then(|Json(r)| r.reason);
    let device = attendance_device_service::revoke_device(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        reason.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(device))
}

pub async fn get_security_settings(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<AttendanceSecuritySettings>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;
    let settings =
        attendance_device_service::get_security_settings(&state.pool, company_id).await?;
    Ok(Json(settings))
}

pub async fn update_security_settings(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<UpdateAttendanceSecuritySettingsRequest>,
) -> AppResult<Json<AttendanceSecuritySettings>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageAttendance)?;
    let settings = attendance_device_service::update_security_settings(
        &state.pool,
        company_id,
        &req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(settings))
}

pub async fn get_anomalies(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AttendanceAnomaliesQuery>,
) -> AppResult<Json<AttendanceAnomaliesReport>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;
    let report = attendance_service::get_attendance_anomalies(&state.pool, company_id, &q).await?;
    Ok(Json(report))
}

pub async fn create_personal_qr(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(req): Json<CreatePersonalQrRequest>,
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
        device_proof: None,
        photo_base64: None,
        expected_record_id: None,
    };
    let resp = attendance_service::create_personal_qr_token(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        &req,
        &ctx,
    )
    .await?;
    Ok(json_with_cookie(resp, set_cookie))
}
