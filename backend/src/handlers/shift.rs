//! Shift templates and per-employee shift schedules (company-scoped; gated on
//! `ManageWorkSchedules`, like the company default schedule).

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::NaiveDate;
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::shift::{
    BulkShiftPreview, BulkShiftPublished, BulkShiftRequest, EmployeeShiftDetail,
    PublishBulkShiftRequest, SaveEmployeeShiftsRequest, SetShiftOffDaysRequest,
    SetShiftOffDaysResult, ShiftOverviewQuery, ShiftOverviewResponse, ShiftTemplate,
    ShiftTemplateRequest,
};
use crate::services::{audit_service::AuditRequestMeta, shift_schedule_service};

/// GET /shift-templates
pub async fn list_templates(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<ShiftTemplate>>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::list_templates(&state.pool, company_id).await?,
    ))
}

/// POST /shift-templates
pub async fn create_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<ShiftTemplateRequest>,
) -> AppResult<Json<ShiftTemplate>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let template = shift_schedule_service::create_template(
        &state.pool,
        company_id,
        &req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(template))
}

/// PUT /shift-templates/{id}
pub async fn update_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ShiftTemplateRequest>,
) -> AppResult<Json<ShiftTemplate>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let template = shift_schedule_service::update_template(
        &state.pool,
        company_id,
        id,
        &req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(template))
}

/// DELETE /shift-templates/{id}
pub async fn delete_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    shift_schedule_service::delete_template(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// GET /employee-shifts?date=YYYY-MM-DD — every active staff member's shift on a date.
pub async fn overview(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ShiftOverviewQuery>,
) -> AppResult<Json<ShiftOverviewResponse>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    Ok(Json(
        shift_schedule_service::overview(&state.pool, company_id, q.date, hide_archived).await?,
    ))
}

/// GET /employee-shifts/{employee_id}
pub async fn get_employee(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(employee_id): Path<Uuid>,
) -> AppResult<Json<EmployeeShiftDetail>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::get_employee_shifts(&state.pool, company_id, employee_id).await?,
    ))
}

/// PUT /employee-shifts/{employee_id} — save a week from `effective_from`.
pub async fn save_employee(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(employee_id): Path<Uuid>,
    Json(req): Json<SaveEmployeeShiftsRequest>,
) -> AppResult<Json<EmployeeShiftDetail>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::save_employee_shifts(
            &state.pool,
            company_id,
            employee_id,
            &req,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}

/// DELETE /employee-shifts/{employee_id}/versions/{effective_from} — drop an
/// upcoming (not yet started) change.
pub async fn delete_employee_version(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((employee_id, effective_from)): Path<(Uuid, NaiveDate)>,
) -> AppResult<Json<EmployeeShiftDetail>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::delete_employee_shift_version(
            &state.pool,
            company_id,
            employee_id,
            effective_from,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}

/// PUT /employee-shifts/off-days — one date off, or back on the usual shift.
pub async fn set_off_days(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<SetShiftOffDaysRequest>,
) -> AppResult<Json<SetShiftOffDaysResult>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::set_off_days(
            &state.pool,
            company_id,
            &req,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}

pub async fn preview_bulk(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(batch): Json<BulkShiftRequest>,
) -> AppResult<Json<BulkShiftPreview>> {
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::preview_bulk(&state.pool, auth.company_id()?, &batch).await?,
    ))
}

pub async fn publish_bulk(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(request): Json<PublishBulkShiftRequest>,
) -> AppResult<Json<BulkShiftPublished>> {
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::publish_bulk(
            &state.pool,
            auth.company_id()?,
            &request,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}

#[derive(serde::Deserialize)]
pub struct RosterTemplateQuery {
    week_of: Option<NaiveDate>,
}

pub async fn download_roster_template(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<RosterTemplateQuery>,
) -> AppResult<impl axum::response::IntoResponse> {
    use axum::http::header;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let bytes = shift_schedule_service::import::download_template(
        &state.pool,
        auth.company_id()?,
        query.week_of,
    )
    .await?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=weekly-roster.xlsx",
            ),
        ],
        bytes,
    ))
}

pub async fn preview_roster_import(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(date): Query<RosterImportDate>,
    bytes: axum::body::Bytes,
) -> AppResult<Json<crate::models::shift::RosterImportPreview>> {
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let company = auth.company_id()?;
    let today = shift_schedule_service::company_today(&state.pool, company).await?;
    let batch = tokio::task::spawn_blocking(move || {
        shift_schedule_service::import::parse_roster_workbook(
            &bytes,
            date.effective_from,
            today,
            date.scope,
        )
    })
    .await
    .map_err(|error| crate::core::error::AppError::Internal(error.to_string()))??;
    Ok(Json(
        shift_schedule_service::import::preview_import(&state.pool, company, batch).await?,
    ))
}

#[derive(serde::Deserialize)]
pub struct RosterImportDate {
    #[serde(default)]
    scope: crate::models::shift::RosterScope,
    effective_from: NaiveDate,
}

pub async fn publish_roster_import(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(request): Json<crate::models::shift::PublishRosterImport>,
) -> AppResult<Json<BulkShiftPublished>> {
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::import::publish_import(
            &state.pool,
            auth.company_id()?,
            &request,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}
