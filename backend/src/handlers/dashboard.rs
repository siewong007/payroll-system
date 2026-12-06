use axum::{
    Json,
    extract::{Query, State},
};

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::models::dashboard::{
    DashboardQuery, DashboardSummary, HrAlertsQuery, HrComplianceAlerts,
};
use crate::services::dashboard_service;

pub async fn summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<DashboardQuery>,
) -> AppResult<Json<DashboardSummary>> {
    auth.require_permission(Permission::ViewEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let can_access_payroll = auth.is_payroll_privileged();
    let can_view_approvals = auth.can(Permission::ViewApprovals);
    let can_view_attendance = auth.can(Permission::ViewAttendance);

    Ok(Json(
        dashboard_service::summary(
            &state.pool,
            company_id,
            can_access_payroll,
            can_view_approvals,
            can_view_attendance,
            q.window_days(),
        )
        .await?,
    ))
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
