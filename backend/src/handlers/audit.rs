use axum::{
    Json,
    extract::{Query, State},
};

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::AppResult;
use crate::services::audit_service::{self, AuditFilterOptions, AuditLogQuery};

pub async fn list_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AuditLogQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ViewAuditLog)?;
    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(25).clamp(1, 100);
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let priv_ids = if hide_privileged {
        Some(crate::repositories::users::privileged_user_ids(&state.pool).await?)
    } else {
        None
    };
    let (mut logs, total) =
        audit_service::list_audit_logs_scoped(&state.pool, company_id, &query, hide_privileged)
            .await?;
    audit_service::redact_audit_logs(
        &mut logs,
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
        audit_service::redact_foreign_company_ids(&mut logs, &allowed);
    }

    Ok(Json(serde_json::json!({
        "data": logs,
        "total": total,
        "page": page,
        "per_page": per_page,
    })))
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
) -> AppResult<Json<AuditFilterOptions>> {
    let company_id = auth.authorize(Permission::ViewAuditLog)?;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let options =
        audit_service::list_filter_options(&state.pool, company_id, hide_privileged).await?;
    Ok(Json(options))
}
