//! Shift templates and per-employee shift schedules (company-scoped; gated on
//! `ManageWorkSchedules`, like the company default schedule).

use axum::{
    Json,
    extract::{Path, Query, State},
};
use time::Date;
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::shift::{
    BulkShiftPreview, BulkShiftPublished, BulkShiftRequest, CopyWeekRequest, CopyWeekResult,
    EmployeeShiftDetail, PublishBulkShiftRequest, SaveEmployeeShiftsRequest, SetDatedShiftRequest,
    SetDatedShiftResult, SetShiftOffDaysRequest, SetShiftOffDaysResult, ShiftOverviewQuery,
    ShiftOverviewResponse, ShiftTemplate, ShiftTemplateRequest, WeekRosterQuery,
    WeekRosterResponse,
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

/// GET /employee-shifts/week?start_date=YYYY-MM-DD — 7-day hospitality roster view.
pub async fn week_roster(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<WeekRosterQuery>,
) -> AppResult<Json<WeekRosterResponse>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    Ok(Json(
        shift_schedule_service::week_roster(&state.pool, company_id, q.start_date, hide_archived)
            .await?,
    ))
}

/// PUT /employee-shifts/dated — set any shift/open/off/default for one date only.
pub async fn set_dated_shifts(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<SetDatedShiftRequest>,
) -> AppResult<Json<SetDatedShiftResult>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::set_dated_shifts(
            &state.pool,
            company_id,
            &req,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
    ))
}

/// POST /employee-shifts/copy-week — copy effective shifts from source week to target week.
pub async fn copy_week(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CopyWeekRequest>,
) -> AppResult<Json<CopyWeekResult>> {
    let company_id = auth.company_id()?;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    Ok(Json(
        shift_schedule_service::copy_previous_week(
            &state.pool,
            company_id,
            &req,
            auth.0.sub,
            Some(&audit_meta),
        )
        .await?,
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
    let res = shift_schedule_service::save_employee_shifts(
        &state.pool,
        company_id,
        employee_id,
        &req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    crate::services::email_service::dispatch_shift_published_emails(
        &state.mailer,
        &state.config,
        &state.pool,
        company_id,
        &[employee_id],
        &format!(
            "Your weekly shift schedule effective {} has been updated.",
            req.effective_from
        ),
        auth.0.sub,
    )
    .await;
    Ok(Json(res))
}

/// DELETE /employee-shifts/{employee_id}/versions/{effective_from} — drop an
/// upcoming (not yet started) change.
pub async fn delete_employee_version(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((employee_id, effective_from)): Path<(Uuid, Date)>,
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
    let res = shift_schedule_service::set_off_days(
        &state.pool,
        company_id,
        &req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    if res.updated > 0 {
        let msg = if req.off {
            format!("You were scheduled off on {}.", req.date)
        } else {
            format!(
                "Your usual shift schedule on {} has been restored.",
                req.date
            )
        };
        crate::services::email_service::dispatch_shift_published_emails(
            &state.mailer,
            &state.config,
            &state.pool,
            company_id,
            &req.employee_ids,
            &msg,
            auth.0.sub,
        )
        .await;
    }
    Ok(Json(res))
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
    let company_id = auth.company_id()?;
    let res = shift_schedule_service::publish_bulk(
        &state.pool,
        company_id,
        &request,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    if res.published > 0 {
        let excluded: std::collections::HashSet<Uuid> =
            request.exclude_ids.iter().copied().collect();
        let target_ids: Vec<Uuid> = request
            .batch
            .employee_ids
            .iter()
            .copied()
            .filter(|id| !excluded.contains(id))
            .collect();
        crate::services::email_service::dispatch_shift_published_emails(
            &state.mailer,
            &state.config,
            &state.pool,
            company_id,
            &target_ids,
            &format!(
                "New shift schedule published effective {}.",
                request.batch.effective_from
            ),
            auth.0.sub,
        )
        .await;
    }
    Ok(Json(res))
}

#[derive(serde::Deserialize)]
pub struct RosterTemplateQuery {
    week_of: Option<Date>,
    layout: Option<String>,
}

pub async fn download_roster_template(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<RosterTemplateQuery>,
) -> AppResult<impl axum::response::IntoResponse> {
    use axum::http::header;
    auth.require_permission(Permission::ManageWorkSchedules)?;
    let duty = query.layout.as_deref() == Some("duty_roster");
    let bytes = if duty {
        shift_schedule_service::import::download_duty_roster_template(
            &state.pool,
            auth.company_id()?,
            query.week_of,
        )
        .await?
    } else {
        shift_schedule_service::import::download_template(
            &state.pool,
            auth.company_id()?,
            query.week_of,
        )
        .await?
    };
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            (
                header::CONTENT_DISPOSITION,
                if duty {
                    "attachment; filename=duty-roster.xlsx"
                } else {
                    "attachment; filename=weekly-roster.xlsx"
                },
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
    let name_choices = date.name_choices.clone();
    let mut batch = tokio::task::spawn_blocking(move || {
        shift_schedule_service::import::parse_roster_workbook(
            &bytes,
            date.effective_from,
            today,
            date.scope,
        )
    })
    .await
    .map_err(|error| crate::core::error::AppError::Internal(error.to_string()))??;
    if let (Some(duty), Some(choices)) = (batch.duty_roster.as_mut(), name_choices) {
        duty.name_choices = serde_json::from_str(&choices).map_err(|_| {
            crate::core::error::AppError::BadRequest("Invalid roster name choices".into())
        })?;
    }
    Ok(Json(
        shift_schedule_service::import::preview_import(&state.pool, company, batch, today).await?,
    ))
}

#[derive(serde::Deserialize)]
pub struct RosterImportDate {
    #[serde(default)]
    scope: crate::models::shift::RosterScope,
    effective_from: Date,
    /// JSON array of {name, employee_id} chosen by the admin for Duty Roster names.
    name_choices: Option<String>,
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

// ─── Shift Swaps (Manager Queue) ───

#[derive(serde::Deserialize)]
pub struct ShiftSwapQuery {
    pub status: Option<String>,
}

pub async fn list_shift_swaps(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ShiftSwapQuery>,
) -> AppResult<Json<Vec<crate::models::shift::ShiftSwap>>> {
    let company_id = auth.authorize(Permission::ViewAttendance)?;
    Ok(Json(
        crate::services::shift_swap_service::list_company_swaps(
            &state.pool,
            company_id,
            q.status.as_deref(),
        )
        .await?,
    ))
}

pub async fn approve_shift_swap(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<crate::models::approval::ReviewRequest>>,
) -> AppResult<Json<crate::models::shift::ShiftSwap>> {
    let company_id = auth.authorize(Permission::ManageWorkSchedules)?;
    let notes = body.and_then(|Json(r)| r.notes);
    Ok(Json(
        crate::services::shift_swap_service::approve_swap(
            &state.pool,
            company_id,
            id,
            auth.0.sub,
            notes.as_deref(),
            Some(&audit_meta),
        )
        .await?,
    ))
}

pub async fn reject_shift_swap(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<crate::models::approval::ReviewRequest>>,
) -> AppResult<Json<crate::models::shift::ShiftSwap>> {
    let company_id = auth.authorize(Permission::ManageWorkSchedules)?;
    let notes = body.and_then(|Json(r)| r.notes);
    Ok(Json(
        crate::services::shift_swap_service::reject_swap(
            &state.pool,
            company_id,
            id,
            auth.0.sub,
            notes.as_deref(),
            Some(&audit_meta),
        )
        .await?,
    ))
}
