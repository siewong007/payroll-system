use axum::{
    Json,
    extract::{Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::core::extract::ValidatedJson;
use crate::models::portal::{
    CreateLeaveTypeRequest, LeaveType, LeaveTypesQuery, UpdateLeaveTypeRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::leave_type_service::{self, DeleteLeaveTypeOutcome};

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<LeaveTypesQuery>,
) -> AppResult<Json<Vec<LeaveType>>> {
    if !auth.can(Permission::ManageCompanySettings)
        && !auth.can(Permission::ViewApprovals)
        && !auth.can(Permission::ViewEmployees)
    {
        return Err(AppError::Forbidden(
            "You do not have permission to view leave types".into(),
        ));
    }
    let company_id = auth.company_id()?;
    let include_inactive =
        q.include_inactive.unwrap_or(false) && auth.can(Permission::ManageCompanySettings);
    let types = leave_type_service::list(&state.pool, company_id, include_inactive).await?;
    Ok(Json(types))
}

pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<CreateLeaveTypeRequest>,
) -> AppResult<Json<LeaveType>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let created =
        leave_type_service::create(&state.pool, company_id, req, auth.0.sub, Some(&meta)).await?;
    Ok(Json(created))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<UpdateLeaveTypeRequest>,
) -> AppResult<Json<LeaveType>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let updated =
        leave_type_service::update(&state.pool, company_id, id, req, auth.0.sub, Some(&meta))
            .await?;
    Ok(Json(updated))
}

pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
) -> AppResult<Json<DeleteLeaveTypeOutcome>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let outcome =
        leave_type_service::remove(&state.pool, company_id, id, auth.0.sub, Some(&meta)).await?;
    Ok(Json(outcome))
}
