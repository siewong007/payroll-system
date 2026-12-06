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
    BulkRecordMeritEntriesRequest, BulkRecordMeritEntriesResponse, CreateMeritItemRequest,
    MeritEntryView, MeritItem, MeritItemRemoval, MeritLateSuggestion, MeritMonth, MeritMonthQuery,
    RecordMeritEntryRequest, UpdateMeritItemRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::merit_service;

fn authorize_view(auth: &AuthUser) -> AppResult<Uuid> {
    auth.require_permission(Permission::ViewMerit)?;
    auth.company_id()
}

fn authorize(auth: &AuthUser) -> AppResult<Uuid> {
    auth.require_permission(Permission::ManageMerit)?;
    auth.company_id()
}

async fn resolve_month(pool: &sqlx::PgPool, company_id: Uuid, query: &MeritMonthQuery) -> String {
    match query
        .month
        .as_deref()
        .map(str::trim)
        .filter(|month| !month.is_empty())
    {
        Some(month) => month.to_string(),
        None => merit_service::current_month_for_company(pool, company_id).await,
    }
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
    let company_id = authorize_view(&auth)?;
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
    let company_id = authorize_view(&auth)?;
    let month = resolve_month(&state.pool, company_id, &query).await;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let rows = merit_service::list_entries(
        &state.pool,
        company_id,
        &month,
        query.employee_id,
        hide_privileged,
    )
    .await?;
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
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let entry = merit_service::record_entry(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        hide_privileged,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(entry))
}

/// POST /merit/entries/bulk
pub async fn bulk_record_entries(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<BulkRecordMeritEntriesRequest>,
) -> AppResult<Json<BulkRecordMeritEntriesResponse>> {
    let company_id = authorize(&auth)?;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let res = merit_service::bulk_record_entries(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        hide_privileged,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

/// DELETE /merit/entries/{id}
pub async fn delete_entry(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = authorize(&auth)?;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    merit_service::delete_entry(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        hide_privileged,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

/// GET /merit/summary
pub async fn summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<MeritMonthQuery>,
) -> AppResult<Json<MeritMonth>> {
    let company_id = authorize_view(&auth)?;
    let month = resolve_month(&state.pool, company_id, &query).await;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let summary = merit_service::month_summary(
        &state.pool,
        company_id,
        &month,
        query.department.as_deref(),
        hide_privileged,
    )
    .await?;
    Ok(Json(summary))
}

/// GET /merit/export
pub async fn export_csv(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<MeritMonthQuery>,
) -> AppResult<axum::response::Response> {
    use axum::body::Body;
    use axum::http::{Response, StatusCode, header};

    let company_id = authorize_view(&auth)?;
    let month = resolve_month(&state.pool, company_id, &query).await;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let bytes = merit_service::export_month_csv(
        &state.pool,
        company_id,
        &month,
        query.department.as_deref(),
        hide_privileged,
    )
    .await?;
    let safe_month: String = month
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"Merit_Summary_{safe_month}.csv\""),
        )
        .body(Body::from(bytes))
        .map_err(|e| crate::core::error::AppError::Internal(format!("Response error: {e}")))
}

/// GET /merit/late-suggestions
pub async fn late_suggestions(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<MeritMonthQuery>,
) -> AppResult<Json<Vec<MeritLateSuggestion>>> {
    let company_id = authorize_view(&auth)?;
    let month = resolve_month(&state.pool, company_id, &query).await;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let rows =
        merit_service::late_suggestions(&state.pool, company_id, &month, hide_privileged).await?;
    Ok(Json(rows))
}
