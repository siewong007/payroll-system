use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::models::opening_balance::{
    Cp38DirectiveRecord, CreateCp38DirectiveRequest, CreateTp1ClaimRequest,
    ImportOpeningBalanceBatchRequest, OpeningBalanceBatch, OpeningBalanceBatchDetail,
    ReconcileOpeningBalanceRequest, TaxYearQuery, Tp1CatalogItem, Tp1ClaimRecord,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::opening_balance_service;

fn mask_batch_privileged_actors(
    batch: &mut OpeningBalanceBatch,
    priv_ids: &std::collections::HashSet<Uuid>,
) {
    if priv_ids.contains(&batch.imported_by) {
        batch.imported_by = Uuid::nil();
    }
    if batch.reconciled_by.is_some_and(|id| priv_ids.contains(&id)) {
        batch.reconciled_by = None;
    }
}

async fn mask_batches_if_needed(
    pool: &sqlx::PgPool,
    auth: &AuthUser,
    batches: &mut [OpeningBalanceBatch],
) -> AppResult<()> {
    if !batches.is_empty() && crate::services::user_service::hides_privileged_users(auth) {
        let priv_ids = crate::repositories::users::privileged_user_ids(pool).await?;
        for b in batches {
            mask_batch_privileged_actors(b, &priv_ids);
        }
    }
    Ok(())
}

pub async fn import_batch(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<ImportOpeningBalanceBatchRequest>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;

    let mut detail = opening_balance_service::import_batch(
        &state.pool,
        company_id,
        auth.0.sub,
        req,
        Some(&audit_meta),
    )
    .await?;
    mask_batches_if_needed(&state.pool, &auth, std::slice::from_mut(&mut detail.batch)).await?;

    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn list_batches(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<TaxYearQuery>,
) -> AppResult<Json<Vec<OpeningBalanceBatch>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;

    let mut batches =
        opening_balance_service::list_batches(&state.pool, company_id, query.tax_year).await?;
    mask_batches_if_needed(&state.pool, &auth, &mut batches).await?;
    Ok(Json(batches))
}

pub async fn get_batch(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<OpeningBalanceBatchDetail>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;

    let mut detail = opening_balance_service::get_batch_detail(&state.pool, company_id, id).await?;
    mask_batches_if_needed(&state.pool, &auth, std::slice::from_mut(&mut detail.batch)).await?;
    Ok(Json(detail))
}

pub async fn reconcile_batch(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReconcileOpeningBalanceRequest>,
) -> AppResult<Json<OpeningBalanceBatch>> {
    auth.require_permission(Permission::ApprovePayroll)?;
    let company_id = auth.company_id()?;

    let mut batch = opening_balance_service::reconcile_batch(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        req,
        Some(&audit_meta),
    )
    .await?;
    mask_batches_if_needed(&state.pool, &auth, std::slice::from_mut(&mut batch)).await?;
    Ok(Json(batch))
}

pub async fn discard_batch(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;

    opening_balance_service::discard_draft_batch(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn create_tp1_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(employee_id): Path<Uuid>,
    Json(req): Json<CreateTp1ClaimRequest>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    let record = opening_balance_service::create_tp1_claim(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        hide_archived,
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn list_tp1_claims(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(employee_id): Path<Uuid>,
    Query(query): Query<TaxYearQuery>,
) -> AppResult<Json<Vec<Tp1ClaimRecord>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    Ok(Json(
        opening_balance_service::list_tp1_claims(
            &state.pool,
            company_id,
            employee_id,
            hide_archived,
            query.tax_year,
        )
        .await?,
    ))
}

pub async fn get_tp1_catalog(auth: AuthUser) -> AppResult<Json<Vec<Tp1CatalogItem>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    Ok(Json(opening_balance_service::get_tp1_catalog().to_vec()))
}

pub async fn delete_tp1_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((employee_id, claim_id)): Path<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    opening_balance_service::delete_tp1_claim(
        &state.pool,
        company_id,
        employee_id,
        claim_id,
        auth.0.sub,
        hide_archived,
        Some(&audit_meta),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn create_cp38_directive(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(employee_id): Path<Uuid>,
    Json(req): Json<CreateCp38DirectiveRequest>,
) -> AppResult<impl IntoResponse> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    let record = opening_balance_service::create_cp38_directive(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        hide_archived,
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn list_cp38_directives(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(employee_id): Path<Uuid>,
    Query(query): Query<TaxYearQuery>,
) -> AppResult<Json<Vec<Cp38DirectiveRecord>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    Ok(Json(
        opening_balance_service::list_cp38_directives(
            &state.pool,
            company_id,
            employee_id,
            hide_archived,
            query.tax_year,
        )
        .await?,
    ))
}

pub async fn deactivate_cp38_directive(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((employee_id, directive_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<Cp38DirectiveRecord>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    Ok(Json(
        opening_balance_service::deactivate_cp38_directive(
            &state.pool,
            company_id,
            employee_id,
            directive_id,
            auth.0.sub,
            hide_archived,
            Some(&audit_meta),
        )
        .await?,
    ))
}
