use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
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

const KNOWN_CODE_GROUPS: &[&str] = &[
    "BANK_ACCOUNT_TYPE",
    "BRANCH",
    "CLAIM_CATEGORY",
    "COST_CENTRE",
    "DEPARTMENT",
    "DESIGNATION",
    "LETTER_TYPE",
    "MY_BANK",
    "MY_STATE",
    "RESIGNATION_REASON",
    "SALARY_GROUP",
    "TEAM_TAG",
];

fn canonical_groups_cache_token(raw: Option<&str>) -> Option<String> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Some(String::new());
    };
    let mut tokens: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if !KNOWN_CODE_GROUPS.contains(&upper.as_str()) {
            return None;
        }
        tokens.push(upper);
    }
    if tokens.is_empty() {
        return Some(String::new());
    }
    tokens.sort();
    tokens.dedup();
    Some(tokens.join(","))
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
    let cache_key = canonical_groups_cache_token(q.groups.as_deref())
        .map(|canon| format!("code_items:{company_id}:{canon}:{include_inactive}"));
    if let Some(ref key) = cache_key
        && let Some(cached) = state.cache.get(key)
    {
        return Ok(cached_json_response(&headers, &cached, "private, no-cache"));
    }
    let items = code_setup_service::list_items(
        &state.pool,
        company_id,
        q.groups.as_deref(),
        include_inactive,
    )
    .await?;
    if let Some(key) = cache_key {
        let entry = state.cache.put_json(
            key,
            Some(company_id),
            "code_items",
            &items,
            Duration::from_secs(300),
        )?;
        return Ok(cached_json_response(&headers, &entry, "private, no-cache"));
    }
    Ok(Json(items).into_response())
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
