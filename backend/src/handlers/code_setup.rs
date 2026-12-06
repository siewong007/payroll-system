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
use crate::core::error::AppResult;
use crate::core::extract::ValidatedJson;
use crate::models::code_setup::{
    CodeItem, CodeListQuery, CreateCodeItemRequest, DeleteCodeItemOutcome, UpdateCodeItemRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::code_setup_service;

pub async fn list_groups(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
) -> AppResult<Response> {
    let _company_id = auth.company_id()?;
    let key = "code_groups";
    let entry = match state.cache.get(key) {
        Some(cached) => cached,
        None => {
            let groups = code_setup_service::list_groups(&state.pool).await?;
            state.cache.put_json(
                key.to_string(),
                None,
                "code_groups",
                &groups,
                Duration::from_secs(600),
            )?
        }
    };
    Ok(cached_json_response(&headers, &entry, "private, no-cache"))
}

pub async fn list_items(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Query(q): Query<CodeListQuery>,
) -> AppResult<Response> {
    let company_id = auth.company_id()?;
    let include_inactive =
        q.include_inactive.unwrap_or(false) && auth.can(Permission::ManageCompanySettings);
    let key = format!(
        "code_items:{company_id}:{}:{include_inactive}",
        q.groups.as_deref().unwrap_or("")
    );
    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let items = code_setup_service::list_items(
                &state.pool,
                company_id,
                q.groups.as_deref(),
                include_inactive,
            )
            .await?;
            state.cache.put_json(
                key,
                Some(company_id),
                "code_items",
                &items,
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
    ValidatedJson(req): ValidatedJson<CreateCodeItemRequest>,
) -> AppResult<Json<CodeItem>> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let created =
        code_setup_service::create(&state.pool, company_id, req, auth.0.sub, Some(&meta)).await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "code_items");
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
    state
        .cache
        .invalidate_namespace(Some(company_id), "code_items");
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
    state
        .cache
        .invalidate_namespace(Some(company_id), "code_items");
    Ok(Json(outcome))
}
