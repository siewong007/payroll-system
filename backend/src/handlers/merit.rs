use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::merit::{
    CreateMeritItemRequest, MeritEntryView, MeritItem, MeritItemRemoval, MeritMonth,
    MeritMonthQuery, RecordMeritEntryRequest, UpdateMeritItemRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::merit_service;

fn authorize(auth: &AuthUser) -> AppResult<Uuid> {
    auth.require_permission(Permission::ManageMerit)?;
    auth.company_id()
}

fn month_of(query: &MeritMonthQuery) -> String {
    query
        .month
        .as_deref()
        .map(str::trim)
        .filter(|month| !month.is_empty())
        .map(str::to_string)
        .unwrap_or_else(merit_service::current_month)
}

#[derive(Debug, Deserialize)]
pub struct ItemListQuery {
    pub department: Option<String>,
    pub active_only: Option<bool>,
}

/// GET /merit/items
pub async fn list_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ItemListQuery>,
) -> AppResult<Json<Vec<MeritItem>>> {
    let company_id = authorize(&auth)?;
    let items = merit_service::list_items(
        &state.pool,
        company_id,
        query.department.as_deref(),
        query.active_only.unwrap_or(false),
    )
    .await?;
    Ok(Json(items))
}

/// POST /merit/items
pub async fn create_item(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateMeritItemRequest>,
) -> AppResult<Json<MeritItem>> {
    let company_id = authorize(&auth)?;
    let item =
        merit_service::create_item(&state.pool, company_id, req, auth.0.sub, Some(&audit_meta))
            .await?;
    Ok(Json(item))
}

/// PUT /merit/items/{id}
pub async fn update_item(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateMeritItemRequest>,
) -> AppResult<Json<MeritItem>> {
    let company_id = authorize(&auth)?;
    let item = merit_service::update_item(
        &state.pool,
        company_id,
        id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(item))
}

/// DELETE /merit/items/{id}
pub async fn remove_item(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<MeritItemRemoval>> {
    let company_id = authorize(&auth)?;
    let removal =
        merit_service::remove_item(&state.pool, company_id, id, auth.0.sub, Some(&audit_meta))
            .await?;
    Ok(Json(removal))
}

/// POST /merit/template
pub async fn apply_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = authorize(&auth)?;
    let items =
        merit_service::apply_hotel_sheet(&state.pool, company_id, auth.0.sub, Some(&audit_meta))
            .await?;
    Ok(Json(json!({ "items": items })))
}

/// GET /merit/entries
pub async fn list_entries(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<MeritMonthQuery>,
) -> AppResult<Json<Vec<MeritEntryView>>> {
    let company_id = authorize(&auth)?;
    let month = month_of(&query);
    let rows =
        merit_service::list_entries(&state.pool, company_id, &month, query.employee_id).await?;
    Ok(Json(rows))
}

/// POST /merit/entries
pub async fn record_entry(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<RecordMeritEntryRequest>,
) -> AppResult<Json<MeritEntryView>> {
    let company_id = authorize(&auth)?;
    let entry =
        merit_service::record_entry(&state.pool, company_id, req, auth.0.sub, Some(&audit_meta))
            .await?;
    Ok(Json(entry))
}

/// DELETE /merit/entries/{id}
pub async fn delete_entry(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = authorize(&auth)?;
    merit_service::delete_entry(&state.pool, company_id, id, auth.0.sub, Some(&audit_meta)).await?;
    Ok(Json(json!({ "ok": true })))
}

/// GET /merit/summary
pub async fn summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<MeritMonthQuery>,
) -> AppResult<Json<MeritMonth>> {
    let company_id = authorize(&auth)?;
    let month = month_of(&query);
    let summary =
        merit_service::month_summary(&state.pool, company_id, &month, query.department.as_deref())
            .await?;
    Ok(Json(summary))
}
