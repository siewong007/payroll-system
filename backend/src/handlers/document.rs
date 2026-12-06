use axum::{
    Json,
    extract::{Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::models::document::{
    CreateDocumentCategoryRequest, CreateDocumentRequest, DeleteDocumentCategoryResponse, Document,
    DocumentCategory, DocumentCategoryListQuery, DocumentListQuery, ExpiringQuery,
    UpdateDocumentCategoryRequest, UpdateDocumentRequest,
};
use crate::models::pagination::PaginatedResponse;
use crate::services::audit_service::AuditRequestMeta;
use crate::services::document_service;

fn can_view_confidential(auth: &AuthUser) -> bool {
    auth.can(Permission::ManageEmployees) || auth.is_payroll_privileged()
}

fn hide_archived(auth: &AuthUser) -> bool {
    crate::services::user_service::hides_privileged_users(auth)
}

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<DocumentListQuery>,
) -> AppResult<Json<PaginatedResponse<Document>>> {
    auth.require_permission(Permission::ViewDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(per_page);

    let (documents, total) = document_service::list_documents(
        &state.pool,
        company_id,
        query.employee_id,
        query.company_wide,
        query.category_id,
        query.status.as_deref(),
        query.search.as_deref(),
        can_view_confidential(&auth),
        hide_archived(&auth),
        per_page,
        offset,
    )
    .await?;

    Ok(Json(PaginatedResponse {
        data: documents,
        total,
        page,
        per_page,
    }))
}

pub async fn get(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Document>> {
    auth.require_permission(Permission::ViewDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let doc = document_service::get_document(
        &state.pool,
        id,
        company_id,
        can_view_confidential(&auth),
        hide_archived(&auth),
    )
    .await?;
    Ok(Json(doc))
}

pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateDocumentRequest>,
) -> AppResult<Json<Document>> {
    auth.require_permission(Permission::ManageDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let doc = document_service::create_document(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        &access,
        hide_archived(&auth),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(doc))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateDocumentRequest>,
) -> AppResult<Json<Document>> {
    auth.require_permission(Permission::ManageDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let doc = document_service::update_document(
        &state.pool,
        id,
        company_id,
        req,
        auth.0.sub,
        &access,
        hide_archived(&auth),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(doc))
}

pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    document_service::soft_delete_document(
        &state.pool,
        id,
        company_id,
        can_view_confidential(&auth),
        hide_archived(&auth),
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({"message": "Document deleted"})))
}

pub async fn list_categories(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<DocumentCategoryListQuery>,
) -> AppResult<Json<Vec<DocumentCategory>>> {
    auth.require_permission(Permission::ViewDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let categories = document_service::list_categories(
        &state.pool,
        company_id,
        query.include_inactive == Some(true),
    )
    .await?;
    Ok(Json(categories))
}

pub async fn create_category(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateDocumentCategoryRequest>,
) -> AppResult<Json<DocumentCategory>> {
    auth.require_permission(Permission::ManageDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let cat = document_service::create_category(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(cat))
}

pub async fn update_category(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateDocumentCategoryRequest>,
) -> AppResult<Json<DocumentCategory>> {
    auth.require_permission(Permission::ManageDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let cat = document_service::update_category(
        &state.pool,
        id,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(cat))
}

pub async fn delete_category(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<DeleteDocumentCategoryResponse>> {
    auth.require_permission(Permission::ManageDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let res = document_service::delete_category(
        &state.pool,
        id,
        company_id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

pub async fn expiring(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ExpiringQuery>,
) -> AppResult<Json<Vec<Document>>> {
    auth.require_permission(Permission::ViewDocuments)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let days_override = query.days.map(|d| d.clamp(1, 3650));
    let docs = document_service::get_expiring_documents(
        &state.pool,
        company_id,
        days_override,
        can_view_confidential(&auth),
        hide_archived(&auth),
    )
    .await?;
    Ok(Json(docs))
}
