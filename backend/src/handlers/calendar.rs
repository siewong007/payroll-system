use std::time::Duration;

use axum::{
    Json,
    extract::{Multipart, Path, Query, State},
    http::HeaderMap,
    response::Response,
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::cache::cached_json_response;
use crate::core::error::{AppError, AppResult, multipart_error, payload_too_large};
use crate::core::http_client;
use crate::models::calendar::{
    CreateHolidayRequest, DeleteHolidayQuery, Holiday, ImportIcsRequest, MonthCalendar, MonthQuery,
    UpdateHolidayRequest, UpdateWorkingDaysRequest, WorkingDayConfig, YearQuery,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::calendar_service;

/// Largest ICS file this endpoint will accept.
///
/// An alias rather than a second literal: the URL import enforces the same
/// ceiling while streaming the response, and two calendars arriving by two
/// routes must not be measured against two different numbers.
pub const ICS_FILE_MAX_BYTES: usize = http_client::MAX_ICS_BYTES;

/// The request ceiling attached to `/calendar/import-ics-file` in
/// `routes/mod.rs`: the file plus a megabyte for the multipart envelope.
pub const ICS_REQUEST_MAX_BYTES: usize = ICS_FILE_MAX_BYTES + 1024 * 1024;

// ─── Holidays ───

pub async fn list_holidays(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Query(q): Query<YearQuery>,
) -> AppResult<Response> {
    let company_id = auth.authorize(Permission::ViewCalendar)?;
    let year = q
        .year
        .unwrap_or_else(|| time::OffsetDateTime::now_utc().year());
    let key = format!("holidays:{company_id}:{year}");
    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let holidays = calendar_service::get_holidays(&state.pool, company_id, year).await?;
            state.cache.put_json(
                key,
                Some(company_id),
                "holidays",
                &holidays,
                Duration::from_secs(300),
            )?
        }
    };
    Ok(cached_json_response(&headers, &entry, "private, no-cache"))
}

pub async fn get_holiday(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Holiday>> {
    let company_id = auth.authorize(Permission::ViewCalendar)?;
    let holiday = calendar_service::get_holiday(&state.pool, company_id, id).await?;
    Ok(Json(holiday))
}

pub async fn create_holiday(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateHolidayRequest>,
) -> AppResult<Json<Holiday>> {
    let company_id = auth.authorize(Permission::ManageCalendar)?;
    let holiday = calendar_service::create_holiday(
        &state.pool,
        company_id,
        &req.name,
        req.date,
        req.holiday_type.as_deref().unwrap_or("public_holiday"),
        req.description.as_deref(),
        req.is_recurring.unwrap_or(false),
        req.state.as_deref(),
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "holidays");
    Ok(Json(holiday))
}

pub async fn update_holiday(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateHolidayRequest>,
) -> AppResult<Json<Holiday>> {
    let company_id = auth.authorize(Permission::ManageCalendar)?;
    let holiday = calendar_service::update_holiday(
        &state.pool,
        company_id,
        id,
        req.name.as_deref(),
        req.date,
        req.holiday_type.as_deref(),
        req.description.as_deref(),
        req.is_recurring,
        req.state.as_deref(),
        req.scope.as_deref(),
        req.occurrence_year,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "holidays");
    Ok(Json(holiday))
}

pub async fn delete_holiday(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Query(q): Query<DeleteHolidayQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageCalendar)?;
    calendar_service::delete_holiday(
        &state.pool,
        company_id,
        id,
        q.scope.as_deref(),
        q.occurrence_year,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "holidays");
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Working Days ───

pub async fn get_working_days(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<WorkingDayConfig>>> {
    let company_id = auth.authorize(Permission::ViewCalendar)?;
    let config = calendar_service::get_working_days(&state.pool, company_id).await?;
    Ok(Json(config))
}

pub async fn update_working_days(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<UpdateWorkingDaysRequest>,
) -> AppResult<Json<Vec<WorkingDayConfig>>> {
    let company_id = auth.authorize(Permission::ManageCalendar)?;
    let days: Vec<(i16, bool)> = req
        .days
        .iter()
        .map(|d| (d.day_of_week, d.is_working_day))
        .collect();
    let config = calendar_service::update_working_days_audited(
        &state.pool,
        company_id,
        &days,
        Some(auth.0.sub),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(config))
}

// ─── Month Calendar ───

pub async fn get_month_calendar(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<MonthCalendar>> {
    let company_id = auth.authorize(Permission::ViewCalendar)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let cal = calendar_service::get_month_calendar(
        &state.pool,
        company_id,
        q.year,
        q.month,
        hide_archived,
    )
    .await?;
    Ok(Json(cal))
}

// ─── ICS Import ───

pub async fn import_ics(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<ImportIcsRequest>,
) -> AppResult<Json<Vec<Holiday>>> {
    let company_id = auth.authorize(Permission::ManageCalendar)?;
    let holidays = calendar_service::import_from_ics(
        &state.pool,
        company_id,
        &req.url,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "holidays");
    Ok(Json(holidays))
}

// ─── ICS File Upload ───

pub async fn import_ics_file(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    mut multipart: Multipart,
) -> AppResult<Json<Vec<Holiday>>> {
    let company_id = auth.authorize(Permission::ManageCalendar)?;

    let field = multipart
        .next_field()
        .await
        .map_err(|e| multipart_error(&e, "the upload", ICS_REQUEST_MAX_BYTES))?
        .ok_or_else(|| AppError::BadRequest("No file provided".into()))?;

    let file_name = field.file_name().map(|s| s.to_string()).unwrap_or_default();
    let lower_name = file_name.to_ascii_lowercase();

    if !lower_name.ends_with(".ics") && !lower_name.ends_with(".ical") {
        return Err(AppError::BadRequest(
            "Only .ics or .ical files are accepted".into(),
        ));
    }

    let data = field
        .bytes()
        .await
        .map_err(|e| multipart_error(&e, "the calendar file", ICS_REQUEST_MAX_BYTES))?;

    // This handler had no size check at all; the ceiling above is the whole
    // request, this one is the calendar itself.
    if data.len() > ICS_FILE_MAX_BYTES {
        return Err(payload_too_large("The calendar file", ICS_FILE_MAX_BYTES));
    }

    let ics_text = String::from_utf8(data.to_vec())
        .map_err(|_| AppError::BadRequest("File is not valid UTF-8 text".into()))?;

    let holidays = calendar_service::import_from_ics_text(
        &state.pool,
        company_id,
        &ics_text,
        auth.0.sub,
        "file",
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "holidays");
    Ok(Json(holidays))
}
