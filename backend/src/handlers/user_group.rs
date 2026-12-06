use axum::{
    Json,
    extract::{Path, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::core::extract::ValidatedJson;
use crate::models::user_company::StepUpConfirmRequest;
use crate::models::user_group::{
    AddUserGroupMemberRequest, CreateUserGroupRequest, UpdateUserGroupRequest, UserGroup,
    UserGroupMember, UserGroupWithDetail,
};
use crate::services::{audit_service::AuditRequestMeta, user_group_service, user_service};

// Managing a group means handing out capabilities, so it is gated on
// `ManageCompanyGroups` and constrained by monotonic delegation — an actor can
// never grant a capability they do not hold, nor any platform-only capability.

pub async fn list_groups(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<UserGroupWithDetail>>> {
    let company_id = auth.authorize(Permission::ViewUserDirectory)?;
    Ok(Json(
        user_group_service::list_groups(
            &state.pool,
            company_id,
            user_service::hides_privileged_users(&auth),
        )
        .await?,
    ))
}

pub async fn get_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<UserGroup>> {
    let company_id = auth.authorize(Permission::ViewUserDirectory)?;
    Ok(Json(
        user_group_service::get_group(
            &state.pool,
            company_id,
            id,
            user_service::hides_privileged_users(&auth),
        )
        .await?,
    ))
}

pub async fn create_group(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<CreateUserGroupRequest>,
) -> AppResult<Json<UserGroup>> {
    let company_id = auth.authorize(Permission::ManageCompanyGroups)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        req.actor_password.as_deref(),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    let group = user_group_service::create_group(
        &state.pool,
        company_id,
        &req.name,
        req.description.as_deref(),
        &req.permissions,
        &auth,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(group))
}

pub async fn update_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    audit_meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<UpdateUserGroupRequest>,
) -> AppResult<Json<UserGroup>> {
    let company_id = auth.authorize(Permission::ManageCompanyGroups)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        req.actor_password.as_deref(),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    let group = user_group_service::update_group(
        &state.pool,
        company_id,
        id,
        req.name.as_deref(),
        req.description.as_deref(),
        req.is_active,
        req.permissions.as_deref(),
        &auth,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(group))
}

pub async fn delete_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    audit_meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<StepUpConfirmRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageCompanyGroups)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        Some(&req.actor_password),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    user_group_service::delete_group(&state.pool, company_id, id, &auth, Some(&audit_meta)).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ─── Members ───

pub async fn list_members(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<Json<Vec<UserGroupMember>>> {
    let company_id = auth.authorize(Permission::ViewUserDirectory)?;
    Ok(Json(
        user_group_service::list_members(
            &state.pool,
            company_id,
            group_id,
            user_service::hides_privileged_users(&auth),
        )
        .await?,
    ))
}

pub async fn add_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    audit_meta: AuditRequestMeta,
    Json(req): Json<AddUserGroupMemberRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageCompanyGroups)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        req.actor_password.as_deref(),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    user_group_service::add_member(
        &state.pool,
        company_id,
        group_id,
        req.user_id,
        &auth,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn remove_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, member_id)): Path<(Uuid, Uuid)>,
    audit_meta: AuditRequestMeta,
    ValidatedJson(req): ValidatedJson<StepUpConfirmRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageCompanyGroups)?;
    crate::handlers::auth::require_step_up(
        &state,
        &auth,
        Some(&req.actor_password),
        req.actor_totp_code.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    user_group_service::remove_member(
        &state.pool,
        company_id,
        group_id,
        member_id,
        &auth,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
