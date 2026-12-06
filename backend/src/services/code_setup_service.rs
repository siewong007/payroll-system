//! Unified master reference data ("Code Setup") service.

use std::collections::HashSet;

use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::code_setup::{
    CodeGroup, CodeItem, CreateCodeItemRequest, DeleteCodeItemOutcome, UpdateCodeItemRequest,
};
use crate::repositories::code_items;
use crate::services::audit_service::{self, AuditRequestMeta};

fn validate_code(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::Validation(
            "Code must be 1 to 64 characters.".into(),
        ));
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return Err(AppError::Validation("Code cannot be blank.".into()));
    };
    if !first.is_ascii_alphanumeric() {
        return Err(AppError::Validation(
            "Code must start with an ASCII letter or digit.".into(),
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ' ' | '/' | '-')) {
        return Err(AppError::Validation(
            "Code may only contain ASCII letters, digits, spaces, and . _ / - characters.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_label(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 150 {
        return Err(AppError::Validation(
            "Label must be 1 to 150 characters.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_json_object(
    val: Option<serde_json::Value>,
    field: &str,
) -> AppResult<serde_json::Value> {
    match val {
        None => Ok(serde_json::json!({})),
        Some(v) if v.is_object() => Ok(v),
        Some(_) => Err(AppError::Validation(format!(
            "{field} must be a JSON object."
        ))),
    }
}

fn validate_effective_dates(from: Option<Date>, to: Option<Date>) -> AppResult<()> {
    if let (Some(f), Some(t)) = (from, to)
        && t < f
    {
        return Err(AppError::Validation(
            "Effective end date cannot be earlier than start date.".into(),
        ));
    }
    Ok(())
}

fn ensure_group_editable(group: &CodeGroup) -> AppResult<()> {
    if group.scope == "system" || !group.is_user_editable {
        return Err(AppError::Forbidden(format!(
            "Code group '{}' is system-managed and cannot be modified.",
            group.code
        )));
    }
    Ok(())
}

fn map_unique_conflict(err: AppError) -> AppError {
    if let AppError::Database(ref db_err) = err
        && let Some(pg) = db_err.as_database_error()
        && pg.code().as_deref() == Some("23505")
    {
        return AppError::Conflict(
            "A code item with this code already exists in this group.".into(),
        );
    }
    err
}

pub async fn list_groups(pool: &PgPool) -> AppResult<Vec<CodeGroup>> {
    code_items::list_groups(pool).await
}

pub async fn list_items(
    pool: &PgPool,
    company_id: Uuid,
    groups_csv: Option<&str>,
    include_inactive: bool,
) -> AppResult<Vec<CodeItem>> {
    let parsed_groups: Option<Vec<String>> = groups_csv.and_then(|raw| {
        let list: Vec<String> = raw
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        if list.is_empty() { None } else { Some(list) }
    });

    let items =
        code_items::list_for_company(pool, company_id, parsed_groups.as_deref(), include_inactive)
            .await?;

    if include_inactive {
        return Ok(items);
    }

    let today = crate::services::attendance_service::company_today(pool, company_id).await;
    let active_today: Vec<CodeItem> = items
        .into_iter()
        .filter(|item| {
            item.effective_from.is_none_or(|from| from <= today)
                && item.effective_to.is_none_or(|to| to >= today)
        })
        .collect();

    // For hybrid groups, a company-owned item with matching (group_code, lower(code))
    // overrides the system default when rendering active picker options.
    let company_overrides: HashSet<(String, String)> = active_today
        .iter()
        .filter(|item| item.company_id.is_some())
        .map(|item| {
            (
                item.group_code.clone(),
                item.code.trim().to_ascii_lowercase(),
            )
        })
        .collect();

    Ok(active_today
        .into_iter()
        .filter(|item| {
            item.company_id.is_some()
                || !company_overrides.contains(&(
                    item.group_code.clone(),
                    item.code.trim().to_ascii_lowercase(),
                ))
        })
        .collect())
}

pub async fn create(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateCodeItemRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<CodeItem> {
    let group_code = req.group_code.trim().to_ascii_uppercase();
    let group = code_items::get_group(pool, &group_code)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Code group '{group_code}' not found.")))?;
    ensure_group_editable(&group)?;

    let code = validate_code(&req.code)?;
    let label = validate_label(&req.label)?;
    let labels_i18n = validate_json_object(req.labels_i18n, "labels_i18n")?;
    let metadata = validate_json_object(req.metadata, "metadata")?;
    validate_effective_dates(req.effective_from, req.effective_to)?;
    let sort_order = req.sort_order.unwrap_or(100);

    let mut tx = pool.begin().await?;
    let created = code_items::insert(
        &mut *tx,
        company_id,
        &group.code,
        &code,
        &label,
        &labels_i18n,
        &metadata,
        sort_order,
        req.effective_from,
        req.effective_to,
        actor_id,
    )
    .await
    .map_err(map_unique_conflict)?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "code_item_created",
        "code_item",
        Some(created.id),
        None,
        Some(serde_json::json!({
            "group_code": created.group_code,
            "code": created.code,
            "label": created.label,
            "sort_order": created.sort_order,
        })),
        Some("Created code item"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(created)
}

pub async fn update(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    req: UpdateCodeItemRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<CodeItem> {
    let mut tx = pool.begin().await?;
    let existing = code_items::get_for_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Code item not found".into()))?;

    let group = code_items::get_group(&mut *tx, &existing.group_code)
        .await?
        .ok_or_else(|| AppError::NotFound("Code group not found".into()))?;
    ensure_group_editable(&group)?;

    if existing.is_system
        && let Some(ref requested_code) = req.code
        && requested_code.trim() != existing.code
    {
        return Err(AppError::Forbidden(
            "System default code identifiers cannot be renamed.".into(),
        ));
    }

    let code = match req.code {
        Some(c) => validate_code(&c)?,
        None => existing.code.clone(),
    };
    let label = match req.label {
        Some(l) => validate_label(&l)?,
        None => existing.label.clone(),
    };
    let labels_i18n = match req.labels_i18n {
        Some(v) => validate_json_object(Some(v), "labels_i18n")?,
        None => existing.labels_i18n.clone(),
    };
    let metadata = match req.metadata {
        Some(v) => validate_json_object(Some(v), "metadata")?,
        None => existing.metadata.clone(),
    };
    let sort_order = req.sort_order.unwrap_or(existing.sort_order);
    let is_active = req.is_active.unwrap_or(existing.is_active);
    let effective_from = if req.clear_effective_from == Some(true) {
        None
    } else {
        req.effective_from.or(existing.effective_from)
    };
    let effective_to = if req.clear_effective_to == Some(true) {
        None
    } else {
        req.effective_to.or(existing.effective_to)
    };
    validate_effective_dates(effective_from, effective_to)?;

    let updated = code_items::update(
        &mut *tx,
        id,
        company_id,
        &code,
        &label,
        &labels_i18n,
        &metadata,
        sort_order,
        is_active,
        effective_from,
        effective_to,
        actor_id,
    )
    .await
    .map_err(map_unique_conflict)?
    .ok_or_else(|| AppError::NotFound("Code item not found".into()))?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "code_item_updated",
        "code_item",
        Some(updated.id),
        Some(serde_json::json!({
            "group_code": existing.group_code,
            "code": existing.code,
            "label": existing.label,
            "is_active": existing.is_active,
        })),
        Some(serde_json::json!({
            "group_code": updated.group_code,
            "code": updated.code,
            "label": updated.label,
            "is_active": updated.is_active,
        })),
        Some("Updated code item"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

pub async fn remove(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DeleteCodeItemOutcome> {
    let mut tx = pool.begin().await?;
    let existing = code_items::get_for_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Code item not found".into()))?;

    let group = code_items::get_group(&mut *tx, &existing.group_code)
        .await?
        .ok_or_else(|| AppError::NotFound("Code group not found".into()))?;
    ensure_group_editable(&group)?;

    let outcome = if existing.is_system {
        code_items::deactivate(&mut *tx, id, company_id, actor_id).await?;
        DeleteCodeItemOutcome {
            deleted: false,
            deactivated: true,
        }
    } else {
        code_items::delete(&mut *tx, id, company_id).await?;
        DeleteCodeItemOutcome {
            deleted: true,
            deactivated: false,
        }
    };

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        if outcome.deactivated {
            "code_item_deactivated"
        } else {
            "code_item_deleted"
        },
        "code_item",
        Some(id),
        Some(serde_json::json!({
            "group_code": existing.group_code,
            "code": existing.code,
            "label": existing.label,
        })),
        None,
        Some(if outcome.deactivated {
            "Deactivated system code item"
        } else {
            "Deleted code item"
        }),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(outcome)
}
