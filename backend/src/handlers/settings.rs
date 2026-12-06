use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Response,
};

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::cache::cached_json_response;
use crate::core::error::{AppError, AppResult};
use crate::models::setting::{
    BulkUpdateSettingsRequest, CompanySetting, SettingsQuery, UpdateSettingRequest,
};
use crate::services::{audit_service::AuditRequestMeta, settings_service};

fn is_payroll_category(category: &str) -> bool {
    category == "payroll" || category == "statutory"
}

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Query(query): Query<SettingsQuery>,
) -> AppResult<Response> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let payroll_priv = auth.is_payroll_privileged();
    let key = format!(
        "settings:{company_id}:{}:{payroll_priv}",
        query.category.as_deref().unwrap_or("")
    );

    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let mut settings = settings_service::get_all_settings(
                &state.pool,
                company_id,
                query.category.as_deref(),
            )
            .await?;

            if !payroll_priv {
                settings.retain(|s| s.category != "payroll" && s.category != "statutory");
            }

            state.cache.put_json(
                key,
                Some(company_id),
                "settings",
                &settings,
                Duration::from_secs(300),
            )?
        }
    };

    Ok(cached_json_response(&headers, &entry, "private, no-cache"))
}

pub async fn get(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((category, key)): Path<(String, String)>,
) -> AppResult<Json<CompanySetting>> {
    auth.require_permission(Permission::ManageCompanySettings)?;
    if is_payroll_category(&category) && !auth.is_payroll_privileged() {
        return Err(AppError::Forbidden(
            "Payroll settings not available for this role".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let setting = settings_service::get_setting(&state.pool, company_id, &category, &key).await?;
    Ok(Json(setting))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((category, key)): Path<(String, String)>,
    audit_meta: AuditRequestMeta,
    Json(req): Json<UpdateSettingRequest>,
) -> AppResult<Json<CompanySetting>> {
    auth.require_permission(Permission::ManageCompanySettings)?;
    if is_payroll_category(&category) && !auth.is_payroll_privileged() {
        return Err(AppError::Forbidden(
            "Payroll settings not available for this role".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let setting = settings_service::update_setting(
        &state.pool,
        company_id,
        &category,
        &key,
        req.value,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "settings");
    Ok(Json(setting))
}

pub async fn bulk_update(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<BulkUpdateSettingsRequest>,
) -> AppResult<Json<Vec<CompanySetting>>> {
    auth.require_permission(Permission::ManageCompanySettings)?;
    if !auth.is_payroll_privileged()
        && req
            .settings
            .iter()
            .any(|s| is_payroll_category(&s.category))
    {
        return Err(AppError::Forbidden(
            "Payroll settings not available for this role".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let settings = settings_service::bulk_update_settings(
        &state.pool,
        company_id,
        req.settings,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    state
        .cache
        .invalidate_namespace(Some(company_id), "settings");
    Ok(Json(settings))
}
