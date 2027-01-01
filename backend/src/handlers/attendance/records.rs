use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{Response, StatusCode, header},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::models::attendance::{
    AttendanceAnomalyDismissal, AttendanceExportQuery, AttendanceListQuery,
    AttendanceMethodResponse, AttendanceRecord, AttendanceRecordWithEmployee,
    AttendanceSummaryItem, AttendanceSummaryQuery, CreateAnomalyDismissalRequest,
    ManualAttendanceRequest, PaginatedAttendance, SetAttendanceMethodRequest,
    SetCompanyAttendanceMethodRequest, UpdateAttendanceRecordRequest,
};
use crate::services::{
    attendance_break_service, attendance_service, audit_service::AuditRequestMeta,
};

// ─── Effective Method ───

/// Returns the effective attendance method for the caller's company, plus the
/// geofence mode and company timezone the clients need to behave well.
pub async fn get_attendance_method(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<AttendanceMethodResponse>> {
    let company_id = auth.company_id()?;

    let resp = attendance_service::get_attendance_bootstrap(&state.pool, company_id).await?;
    Ok(Json(resp))
}

// ─── Platform (super_admin only) ───

pub async fn get_platform_method(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManagePlatformSettings)?;

    let method = attendance_service::get_platform_attendance_method(&state.pool).await?;
    let allow_override = attendance_service::get_platform_allow_override(&state.pool).await?;

    Ok(Json(serde_json::json!({
        "method": method,
        "allow_company_override": allow_override,
    })))
}

pub async fn set_platform_method(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<SetAttendanceMethodRequest>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManagePlatformSettings)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        req.actor_password.as_deref(),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;

    attendance_service::set_platform_attendance_method(
        &state.pool,
        &req.method,
        req.allow_company_override.unwrap_or(false),
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;

    Ok(Json(serde_json::json!({ "ok": true })))
}

// ─── Company override (admin) ───

pub async fn set_company_method(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<SetCompanyAttendanceMethodRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::SetCompanyAttendanceMethod)?;

    attendance_service::set_company_attendance_method(
        &state.pool,
        company_id,
        req.method.as_deref(),
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;

    Ok(Json(serde_json::json!({ "ok": true })))
}

// ─── Today's Status (employee) ───

pub async fn my_today(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    let mut record =
        attendance_service::get_today_checkin(&state.pool, employee_id, company_id).await?;
    if let Some(ref mut rec) = record {
        rec.redact_for_employee();
    }

    let schedule = crate::services::shift_schedule_service::current_attendance_schedule(
        &state.pool,
        employee_id,
        company_id,
    )
    .await?;
    Ok(Json(
        serde_json::json!({ "record": record, "schedule": schedule }),
    ))
}

// ─── My Attendance History (employee portal) ───

pub async fn my_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AttendanceListQuery>,
) -> AppResult<Json<PaginatedAttendance<AttendanceRecord>>> {
    let employee_id = auth.employee_id()?;
    let company_id = auth.company_id()?;

    let mut result =
        attendance_service::get_my_attendance(&state.pool, employee_id, company_id, &q).await?;
    for rec in &mut result.data {
        rec.redact_for_employee();
    }
    Ok(Json(result))
}

// ─── Admin: List All Records ───

pub async fn list_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AttendanceListQuery>,
) -> AppResult<Json<PaginatedAttendance<AttendanceRecordWithEmployee>>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;

    let result = attendance_service::list_attendance(&state.pool, company_id, &q).await?;
    Ok(Json(result))
}

// ─── Admin: Manual Entry ───

pub async fn manual_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<ManualAttendanceRequest>,
) -> AppResult<Json<AttendanceRecord>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageAttendance)?;

    let record = attendance_service::manual_attendance(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(record))
}

// ─── Attendance Summary ───

pub async fn attendance_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AttendanceSummaryQuery>,
) -> AppResult<Json<Vec<AttendanceSummaryItem>>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;

    let items = attendance_service::get_attendance_summary(&state.pool, company_id, &q).await?;
    Ok(Json(items))
}

// ─── Per-employee monthly attendance ───

pub async fn monthly_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<attendance_service::MonthlyAttendanceQuery>,
) -> AppResult<Json<attendance_service::MonthlyAttendance>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;
    let employee_id = q
        .employee_id
        .ok_or_else(|| AppError::BadRequest("employee_id is required".into()))?;
    let m = attendance_service::monthly_attendance(
        &state.pool,
        company_id,
        employee_id,
        q.month.as_deref(),
    )
    .await?;
    Ok(Json(m))
}

pub async fn my_monthly_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<attendance_service::MonthlyAttendanceQuery>,
) -> AppResult<Json<attendance_service::MonthlyAttendance>> {
    let company_id = auth.company_id()?;
    let employee_id = auth.employee_id()?;
    let m = attendance_service::monthly_attendance(
        &state.pool,
        company_id,
        employee_id,
        q.month.as_deref(),
    )
    .await?;
    Ok(Json(m))
}

async fn monthly_xlsx_response(
    state: &AppState,
    company_id: Uuid,
    employee_id: Uuid,
    month: Option<&str>,
) -> AppResult<Response<Body>> {
    let (filename, bytes) =
        attendance_service::monthly_attendance_xlsx(&state.pool, company_id, employee_id, month)
            .await?;
    Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn export_monthly_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<attendance_service::MonthlyAttendanceQuery>,
) -> AppResult<Response<Body>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;
    let employee_id = q
        .employee_id
        .ok_or_else(|| AppError::BadRequest("employee_id is required".into()))?;
    monthly_xlsx_response(&state, company_id, employee_id, q.month.as_deref()).await
}

pub async fn export_my_monthly_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<attendance_service::MonthlyAttendanceQuery>,
) -> AppResult<Response<Body>> {
    let company_id = auth.company_id()?;
    let employee_id = auth.employee_id()?;
    monthly_xlsx_response(&state, company_id, employee_id, q.month.as_deref()).await
}

// ─── CSV Export ───

pub async fn export_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AttendanceExportQuery>,
) -> AppResult<Response<Body>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ViewAttendance)?;

    let csv = attendance_service::export_attendance_csv(&state.pool, company_id, &q).await?;

    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"attendance.csv\"",
        )
        .body(Body::from(csv))
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(response)
}

// ─── Admin: Edit/Correct Attendance Record ───

pub async fn update_attendance(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAttendanceRecordRequest>,
) -> AppResult<Json<AttendanceRecord>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageAttendance)?;

    let record = attendance_service::update_attendance_record(
        &state.pool,
        company_id,
        id,
        &req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(record))
}

// ─── Admin: Auto-Absent Backfill ───

/// Run the auto-absent marking for one past local date. Idempotent (dates
/// that already have records are skipped), so re-running is safe. Covers the
/// case where the daily job was down during its window.
pub async fn absent_run(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<crate::models::attendance::AbsentRunRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageAttendance)?;

    let marked =
        attendance_service::mark_absent_for_company_date(&state.pool, company_id, req.date).await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        &state.pool,
        Some(company_id),
        Some(auth.0.sub),
        "create",
        "attendance_record",
        None,
        None,
        Some(serde_json::json!({ "date": req.date, "marked": marked })),
        Some("Auto-absent marking run manually"),
        Some(&audit_meta),
    )
    .await;

    Ok(Json(
        serde_json::json!({ "marked": marked, "date": req.date }),
    ))
}

// ─── Paired Check-In Anomaly Dismissals ───

pub async fn list_anomaly_dismissals(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<AttendanceAnomalyDismissal>>> {
    let company_id = auth.authorize(Permission::ManageAttendance)?;
    Ok(Json(
        attendance_break_service::list_anomaly_dismissals(&state.pool, company_id).await?,
    ))
}

pub async fn create_anomaly_dismissal(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateAnomalyDismissalRequest>,
) -> AppResult<Json<AttendanceAnomalyDismissal>> {
    let company_id = auth.authorize(Permission::ManageAttendance)?;
    Ok(Json(
        attendance_break_service::create_anomaly_dismissal(
            &state.pool,
            company_id,
            auth.0.sub,
            req,
            Some(&audit_meta),
        )
        .await?,
    ))
}

pub async fn delete_anomaly_dismissal(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageAttendance)?;
    attendance_break_service::delete_anomaly_dismissal(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}
