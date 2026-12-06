use std::time::Duration;

use axum::{
    Json,
    extract::{Query, State},
    http::HeaderMap,
    response::Response,
};

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::cache::cached_json_response;
use crate::core::error::{AppError, AppResult};
use crate::models::dashboard::{DashboardQuery, HrAlertsQuery, HrComplianceAlerts};
use crate::services::dashboard_service;

pub async fn summary(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Query(q): Query<DashboardQuery>,
) -> AppResult<Response> {
    auth.require_permission(Permission::ViewEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let can_access_payroll = auth.is_payroll_privileged();
    let can_view_approvals = auth.can(Permission::ViewApprovals);
    let can_view_attendance = auth.can(Permission::ViewAttendance);
    let window_days = q.window_days();
    let key = format!(
        "dashboard:{company_id}:{can_access_payroll}:{can_view_approvals}:{can_view_attendance}:{window_days}"
    );

    let entry = match state.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let summary = dashboard_service::summary(
                &state.pool,
                company_id,
                can_access_payroll,
                can_view_approvals,
                can_view_attendance,
                window_days,
            )
            .await?;
            state.cache.put_json(
                key,
                Some(company_id),
                "dashboard",
                &summary,
                Duration::from_secs(15),
            )?
        }
    };

    Ok(cached_json_response(&headers, &entry, "private, no-cache"))
}

pub async fn hr_alerts(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<HrAlertsQuery>,
) -> AppResult<Json<HrComplianceAlerts>> {
    let company_id = auth.authorize(Permission::ViewEmployees)?;
    let can_view_documents = auth.can(Permission::ViewDocuments);
    let include_confidential =
        auth.can(Permission::ManageEmployees) || auth.is_payroll_privileged();
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);

    Ok(Json(
        dashboard_service::hr_alerts(
            &state.pool,
            company_id,
            q.days.map(|d| d.clamp(1, 90)),
            can_view_documents,
            include_confidential,
            hide_archived,
        )
        .await?,
    ))
}
