use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Response,
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::cache::cached_json_response;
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
    headers: HeaderMap,
    Query(q): Query<LeaveTypesQuery>,
) -> AppResult<Response> {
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
    let key = format!("leave_types:{company_id}:{include_inactive}");
    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let types = leave_type_service::list(&state.pool, company_id, include_inactive).await?;
            state.cache.put_json(
                key,
                Some(company_id),
                "leave_types",
                &types,
                Duration::from_secs(300),
            )?
        }
    };
    Ok(cached_json_response(&headers, &entry, "private, no-cache"))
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
    state
        .cache
        .invalidate_namespace(Some(company_id), "leave_types");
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
    state
        .cache
        .invalidate_namespace(Some(company_id), "leave_types");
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
    state
        .cache
        .invalidate_namespace(Some(company_id), "leave_types");
    Ok(Json(outcome))
}
