use axum::{
    Json,
    extract::{Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::core::extract::ValidatedJson;
use crate::models::code_setup::{
    CodeGroup, CodeItem, CodeListQuery, CreateCodeItemRequest, DeleteCodeItemOutcome,
    UpdateCodeItemRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::code_setup_service;

pub async fn list_groups(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<CodeGroup>>> {
    let _company_id = auth.company_id()?;
    let groups = code_setup_service::list_groups(&state.pool).await?;
    Ok(Json(groups))
}

pub async fn list_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<CodeListQuery>,
) -> AppResult<Json<Vec<CodeItem>>> {
    let company_id = auth.company_id()?;
    let include_inactive =
        q.include_inactive.unwrap_or(false) && auth.can(Permission::ManageCompanySettings);
    let items = code_setup_service::list_items(
        &state.pool,
        company_id,
        q.groups.as_deref(),
        include_inactive,
    )
    .await?;
    Ok(Json(items))
}

pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<CreateCodeItemRequest>,
) -> AppResult<Json<CodeItem>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let created =
        code_setup_service::create(&state.pool, company_id, req, auth.0.sub, Some(&meta)).await?;
    Ok(Json(created))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<UpdateCodeItemRequest>,
) -> AppResult<Json<CodeItem>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let updated =
        code_setup_service::update(&state.pool, company_id, id, req, auth.0.sub, Some(&meta))
            .await?;
    Ok(Json(updated))
}

pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
) -> AppResult<Json<DeleteCodeItemOutcome>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let outcome =
        code_setup_service::remove(&state.pool, company_id, id, auth.0.sub, Some(&meta)).await?;
    Ok(Json(outcome))
}
