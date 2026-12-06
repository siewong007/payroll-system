use axum::{
    Json,
    extract::{Query, State},
    http::header,
    response::IntoResponse,
};

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::services::audit_service::{
    self, AuditExportQuery, AuditFilterOptions, AuditFilterOptionsQuery, AuditLogQuery,
    AuditLogWithUser,
};

async fn apply_audit_redactions(
    state: &AppState,
    auth: &AuthUser,
    company_id: uuid::Uuid,
    hide_privileged: bool,
    logs: &mut [AuditLogWithUser],
) -> AppResult<()> {
    let priv_ids = if hide_privileged {
        Some(crate::repositories::users::privileged_user_ids(&state.pool).await?)
    } else {
        None
    };
    audit_service::redact_audit_logs(
        logs,
        !auth.is_payroll_privileged(),
        !auth.can(Permission::ManageEmployees),
        !auth.can(Permission::ViewEmailLogs),
        priv_ids.as_ref(),
    );
    if !auth.is_super_admin() {
        let mut allowed: std::collections::HashSet<uuid::Uuid> =
            crate::repositories::reads::user_management::list_companies_for_user(
                &state.pool,
                auth.0.sub,
            )
            .await?
            .into_iter()
            .map(|c| c.id)
            .collect();
        allowed.insert(company_id);
        audit_service::redact_foreign_company_ids(logs, &allowed);
    }
    Ok(())
}

pub async fn list_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AuditLogQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ViewAuditLog)?;
    let scope = audit_service::validate_scope(query.scope.as_deref(), auth.is_super_admin())?;
    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(25).clamp(1, 100);
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let (mut logs, total) = audit_service::list_audit_logs_with_scope(
        &state.pool,
        company_id,
        &query,
        scope,
        hide_privileged,
    )
    .await?;
    apply_audit_redactions(&state, &auth, company_id, hide_privileged, &mut logs).await?;

    let next_cursor_created_at = logs.last().and_then(|last| {
        last.created_at
            .format(&time::format_description::well_known::Rfc3339)
            .ok()
    });
    let next_cursor_id = logs.last().map(|last| last.id);

    Ok(Json(serde_json::json!({
        "data": logs,
        "total": total,
        "page": page,
        "per_page": per_page,
        "next_cursor_created_at": next_cursor_created_at,
        "next_cursor_id": next_cursor_id,
    })))
}

pub async fn export_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AuditExportQuery>,
) -> AppResult<impl IntoResponse> {
    let company_id = auth.authorize(Permission::ViewAuditLog)?;
    let scope = audit_service::validate_scope(query.scope.as_deref(), auth.is_super_admin())?;
    let format = query
        .format
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("csv");
    if !matches!(format, "csv" | "json") {
        return Err(AppError::BadRequest(
            "Invalid export format; expected csv or json".into(),
        ));
    }

    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let mut logs = audit_service::list_audit_logs_for_export_with_scope(
        &state.pool,
        company_id,
        &query,
        scope,
        hide_privileged,
    )
    .await?;
    apply_audit_redactions(&state, &auth, company_id, hide_privileged, &mut logs).await?;

    if format == "json" {
        let body = serde_json::to_vec(&logs)
            .map_err(|e| AppError::Internal(format!("Failed to serialize audit logs: {e}")))?;
        return Ok((
            [
                (header::CONTENT_TYPE, "application/json; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"audit-logs.json\"",
                ),
                (header::CACHE_CONTROL, "no-store"),
            ],
            body,
        ));
    }

    let csv_bytes = audit_service::render_audit_logs_csv(&logs)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"audit-logs.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv_bytes,
    ))
}

/// The values that actually appear in this company's audit trail, for the
/// filter dropdowns.
///
/// Gated on `ViewAuditLog` like the list itself: the set of entity types a
/// company has touched is a description of its activity, and the endpoint is
/// only useful to someone who can read the rows anyway.
pub async fn list_filter_options(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AuditFilterOptionsQuery>,
) -> AppResult<Json<AuditFilterOptions>> {
    let company_id = auth.authorize(Permission::ViewAuditLog)?;
    let scope = audit_service::validate_scope(query.scope.as_deref(), auth.is_super_admin())?;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let options = audit_service::list_filter_options_with_scope(
        &state.pool,
        company_id,
        scope,
        hide_privileged,
    )
    .await?;
    Ok(Json(options))
}
