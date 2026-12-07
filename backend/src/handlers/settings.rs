use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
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

const KNOWN_SETTING_CATEGORIES: &[&str] =
    &["payroll", "statutory", "system", "notifications", "email"];

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Query(query): Query<SettingsQuery>,
) -> AppResult<Response> {
    let company_id = auth.authorize(Permission::ManageCompanySettings)?;
    let payroll_priv = auth.is_payroll_privileged();
    let cache_key = match query.category.as_deref().map(str::trim) {
        None => Some(format!("settings:{company_id}::{payroll_priv}")),
        Some(cat) if KNOWN_SETTING_CATEGORIES.contains(&cat) => {
            Some(format!("settings:{company_id}:{cat}:{payroll_priv}"))
        }
        Some(_) => None,
    };

    if let Some(ref key) = cache_key
        && let Some(cached) = state.cache.get(key)
    {
        return Ok(cached_json_response(&headers, &cached, "private, no-cache"));
    }

    let mut settings =
        settings_service::get_all_settings(&state.pool, company_id, query.category.as_deref())
            .await?;

    if !payroll_priv {
        settings.retain(|s| s.category != "payroll" && s.category != "statutory");
    }

    if let Some(key) = cache_key {
        let entry = state.cache.put_json(
            key,
            Some(company_id),
            "settings",
            &settings,
            Duration::from_secs(300),
        )?;
        return Ok(cached_json_response(&headers, &entry, "private, no-cache"));
    }

    Ok(Json(settings).into_response())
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
