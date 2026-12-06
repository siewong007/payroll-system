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
use crate::models::pay_component::{
    CreatePayComponentRequest, DeletePayComponentOutcome, PayComponent, PayComponentListQuery,
    UpdatePayComponentRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::pay_component_service;

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Query(q): Query<PayComponentListQuery>,
) -> AppResult<Response> {
    if !auth.can(Permission::ViewPayroll) && !auth.can(Permission::ManagePayrollDraft) {
        return Err(AppError::Forbidden(
            "You do not have permission to view pay components".into(),
        ));
    }
    let company_id = auth.company_id()?;
    let include_inactive =
        q.include_inactive.unwrap_or(false) && auth.can(Permission::ManagePayrollDraft);
    let key = format!(
        "pay_components:{company_id}:{}:{include_inactive}",
        q.category.as_deref().unwrap_or("")
    );
    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let items = pay_component_service::list(
                &state.pool,
                company_id,
                q.category.as_deref(),
                include_inactive,
            )
            .await?;
            state.cache.put_json(
                key,
                Some(company_id),
                "pay_components",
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
    ValidatedJson(req): ValidatedJson<CreatePayComponentRequest>,
) -> AppResult<Json<PayComponent>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let created =
        pay_component_service::create(&state.pool, company_id, req, auth.0.sub, Some(&meta))
            .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "pay_components");
    Ok(Json(created))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<UpdatePayComponentRequest>,
) -> AppResult<Json<PayComponent>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let updated =
        pay_component_service::update(&state.pool, company_id, id, req, auth.0.sub, Some(&meta))
            .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "pay_components");
    Ok(Json(updated))
}

pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    meta: AuditRequestMeta,
) -> AppResult<Json<DeletePayComponentOutcome>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let outcome =
        pay_component_service::remove(&state.pool, company_id, id, auth.0.sub, Some(&meta)).await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "pay_components");
    Ok(Json(outcome))
}
