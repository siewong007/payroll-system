use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::upload_path;
use crate::models::document::{
    CreateDocumentCategoryRequest, CreateDocumentRequest, DeleteDocumentCategoryResponse, Document,
    DocumentCategory, UpdateDocumentCategoryRequest, UpdateDocumentRequest,
};
use crate::repositories::documents as document_repo;
use crate::services::audit_service::{self, AuditRequestMeta};

#[allow(clippy::too_many_arguments)]
pub async fn list_documents(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    company_wide: Option<bool>,
    category_id: Option<Uuid>,
    status: Option<&str>,
    search: Option<&str>,
    include_confidential: bool,
    hide_archived: bool,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Document>, i64)> {
    let count = document_repo::count_filtered(
        pool,
        company_id,
        employee_id,
        company_wide,
        category_id,
        status,
        search,
        include_confidential,
        hide_archived,
    )
    .await?;

    let documents = document_repo::list_filtered(
        pool,
        company_id,
        employee_id,
        company_wide,
        category_id,
        status,
        search,
        include_confidential,
        hide_archived,
        limit,
        offset,
    )
    .await?;

    Ok((documents, count))
}

pub async fn get_document(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    can_view_confidential: bool,
    hide_archived: bool,
) -> AppResult<Document> {
    let doc = document_repo::get(pool, id, company_id, hide_archived)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".into()))?;
    if doc.is_confidential == Some(true) && !can_view_confidential {
        return Err(AppError::NotFound("Document not found".into()));
    }
    Ok(doc)
}

pub async fn create_document(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateDocumentRequest,
    created_by: Uuid,
    access: &crate::models::upload::UploadAccess,
    hide_archived: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Document> {
    let is_confidential = req.is_confidential == Some(true);
    if is_confidential && !access.can_view_confidential {
        return Err(AppError::Forbidden(
            "Managing employees or payroll permission required for confidential documents".into(),
        ));
    }
    if let Some(emp_id) = req.employee_id
        && crate::repositories::employees::name_and_number_visible(
            pool,
            emp_id,
            company_id,
            hide_archived,
        )
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    // `file_url` is free text from the client and ends up joined onto a
    // filesystem path by the delete and backup paths, so the shape is settled
    // here, before it can be persisted. `UpdateDocumentRequest` carries no
    // `file_url`, so this is the only write-time entry point for the column.
    upload_path::validate_file_url(&req.file_url)?;
    crate::services::upload_service::ensure_upload_attach_authorized(
        pool,
        access,
        Some(&req.file_url),
        is_confidential,
    )
    .await?;

    let id = Uuid::now_v7();
    let doc = document_repo::insert(pool, id, company_id, &req, created_by).await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(created_by),
        "create_document",
        "document",
        Some(doc.id),
        None,
        Some(serde_json::to_value(&doc).unwrap_or_default()),
        Some(&format!("Created document '{}'", doc.title)),
        audit_meta,
    )
    .await;
    Ok(doc)
}

#[allow(clippy::too_many_arguments)]
pub async fn update_document(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    req: UpdateDocumentRequest,
    updated_by: Uuid,
    access: &crate::models::upload::UploadAccess,
    hide_archived: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Document> {
    let existing = document_repo::get(pool, id, company_id, hide_archived)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".into()))?;
    if existing.is_confidential == Some(true) && !access.can_view_confidential {
        return Err(AppError::NotFound("Document not found".into()));
    }
    if req.is_confidential == Some(true) && !access.can_view_confidential {
        return Err(AppError::Forbidden(
            "Managing employees or payroll permission required for confidential documents".into(),
        ));
    }
    if req
        .status
        .as_deref()
        .is_some_and(|s| !matches!(s, "active" | "expired" | "archived"))
    {
        return Err(AppError::BadRequest(
            "Document status must be active, expired, or archived".into(),
        ));
    }
    let next_confidential = req
        .is_confidential
        .unwrap_or(existing.is_confidential == Some(true));
    if let Some(ref new_file_url) = req.file_url {
        upload_path::validate_file_url(new_file_url)?;
        if new_file_url != &existing.file_url {
            crate::services::upload_service::ensure_upload_attach_authorized(
                pool,
                access,
                Some(new_file_url),
                next_confidential,
            )
            .await?;
        }
    } else if req.is_confidential == Some(true) && existing.is_confidential != Some(true) {
        crate::services::upload_service::ensure_upload_attach_authorized(
            pool,
            access,
            Some(&existing.file_url),
            true,
        )
        .await?;
    }

    let replaced_old_url = req
        .file_url
        .as_ref()
        .filter(|u| *u != &existing.file_url)
        .map(|_| existing.file_url.clone());

    let updated = document_repo::update(pool, id, company_id, &req, updated_by)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".into()))?;

    if let Some(old_url) = replaced_old_url {
        cleanup_unreferenced_upload(pool, company_id, &old_url).await;
    }

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(updated_by),
        "update_document",
        "document",
        Some(updated.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&updated).unwrap_or_default()),
        Some(&format!("Updated document '{}'", updated.title)),
        audit_meta,
    )
    .await;
    Ok(updated)
}

async fn cleanup_unreferenced_upload(pool: &PgPool, company_id: Uuid, file_url: &str) {
    match crate::repositories::reads::uploads::find_references(pool, company_id, file_url).await {
        Ok(remaining_refs) if remaining_refs.is_empty() => {
            match upload_path::local_upload_path(file_url) {
                Ok(Some(file_path)) => {
                    if let Ok(confined) = upload_path::confine_existing_file(&file_path) {
                        let _ = tokio::fs::remove_file(&confined).await;
                    }
                    if let Some(stored_name) = file_url.strip_prefix(upload_path::UPLOAD_URL_PREFIX)
                    {
                        let _ = crate::repositories::uploaded_files::delete_by_stored_name(
                            pool,
                            stored_name,
                        )
                        .await;
                    }
                }
                Ok(None) => {}
                Err(_) => tracing::warn!(
                    %file_url,
                    "refusing to unlink a document whose file_url is not a safe upload path"
                ),
            }
        }
        Ok(_) => {}
        Err(err) => {
            tracing::warn!(
                %file_url,
                error = %err,
                "skipping upload cleanup because reference lookup failed"
            );
        }
    }
}

pub async fn soft_delete_document(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    can_view_confidential: bool,
    hide_archived: bool,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = document_repo::get(pool, id, company_id, hide_archived)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".into()))?;
    if existing.is_confidential == Some(true) && !can_view_confidential {
        return Err(AppError::NotFound("Document not found".into()));
    }
    // Fetch the file_url before deleting so we can remove the file from disk
    let file_url = existing.file_url.clone();

    // Hard delete the record
    document_repo::delete(pool, id, company_id).await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete_document",
        "document",
        Some(id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some(&format!("Deleted document '{}'", existing.title)),
        audit_meta,
    )
    .await;

    // Only unlink the file from disk when no other claim, leave, document, or
    // company logo still references it.
    cleanup_unreferenced_upload(pool, company_id, &file_url).await;

    Ok(())
}

pub async fn list_categories(
    pool: &PgPool,
    company_id: Uuid,
    include_inactive: bool,
) -> AppResult<Vec<DocumentCategory>> {
    document_repo::list_categories(pool, company_id, include_inactive).await
}

pub async fn list_portal_documents(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<Document>> {
    document_repo::list_for_portal(pool, company_id, employee_id).await
}

pub async fn create_category(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateDocumentCategoryRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DocumentCategory> {
    let trimmed_name = req.name.trim();
    if trimmed_name.is_empty() || trimmed_name.chars().count() > 100 {
        return Err(AppError::BadRequest(
            "Category name must be between 1 and 100 characters".into(),
        ));
    }
    let clean_req = CreateDocumentCategoryRequest {
        name: trimmed_name.to_string(),
        description: req
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };
    let category = document_repo::insert_category(pool, company_id, &clean_req)
        .await
        .map_err(|e| {
            if let AppError::Database(sqlx::Error::Database(ref db_err)) = e
                && db_err.constraint() == Some("document_categories_company_id_name_key")
            {
                return AppError::Conflict("Category with this name already exists".into());
            }
            e
        })?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create_document_category",
        "document_category",
        Some(category.id),
        None,
        Some(serde_json::to_value(&category).unwrap_or_default()),
        Some(&format!("Created document category '{}'", category.name)),
        audit_meta,
    )
    .await;
    Ok(category)
}

pub async fn update_category(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    mut req: UpdateDocumentCategoryRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DocumentCategory> {
    let existing = document_repo::get_category(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Document category not found".into()))?;
    if let Some(ref name) = req.name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 100 {
            return Err(AppError::BadRequest(
                "Category name must be between 1 and 100 characters".into(),
            ));
        }
        req.name = Some(trimmed.to_string());
    }
    let updated = document_repo::update_category(pool, id, company_id, &req)
        .await
        .map_err(|e| {
            if let AppError::Database(sqlx::Error::Database(ref db_err)) = e
                && db_err.constraint() == Some("document_categories_company_id_name_key")
            {
                return AppError::Conflict("Category with this name already exists".into());
            }
            e
        })?
        .ok_or_else(|| AppError::NotFound("Document category not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update_document_category",
        "document_category",
        Some(updated.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&updated).unwrap_or_default()),
        Some(&format!("Updated document category '{}'", updated.name)),
        audit_meta,
    )
    .await;
    Ok(updated)
}

pub async fn delete_category(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DeleteDocumentCategoryResponse> {
    let existing = document_repo::get_category(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Document category not found".into()))?;
    let in_use = document_repo::count_documents_in_category(pool, id, company_id).await? > 0;
    if in_use {
        document_repo::deactivate_category(pool, id, company_id).await?;
    } else {
        document_repo::delete_category(pool, id, company_id).await?;
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        if in_use {
            "deactivate_document_category"
        } else {
            "delete_document_category"
        },
        "document_category",
        Some(id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some(&format!(
            "{} document category '{}'",
            if in_use { "Deactivated" } else { "Deleted" },
            existing.name
        )),
        audit_meta,
    )
    .await;
    Ok(DeleteDocumentCategoryResponse {
        deleted: !in_use,
        deactivated: in_use,
    })
}

pub async fn get_expiring_documents(
    pool: &PgPool,
    company_id: Uuid,
    days_override: Option<i32>,
    include_confidential: bool,
    hide_archived: bool,
) -> AppResult<Vec<Document>> {
    let default_days = crate::services::settings_service::positive_days_setting(
        pool,
        company_id,
        "notifications",
        "expiry_alert_days",
        30,
        3650,
    )
    .await;
    let days_ahead = days_override.unwrap_or(default_days).clamp(1, 3650);
    document_repo::expiring(
        pool,
        company_id,
        days_ahead,
        include_confidential,
        hide_archived,
    )
    .await
}
