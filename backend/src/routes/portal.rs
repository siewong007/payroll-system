use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
};

use crate::core::app_state::AppState;
use crate::handlers::{dashboard, notification, portal};

pub(super) fn session_ops_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/notifications/subscriptions",
            get(notification::list_subscriptions)
                .post(notification::upsert_subscription)
                .delete(notification::delete_subscription),
        )
        .route(
            "/notifications/subscriptions/{id}",
            delete(notification::delete_subscription_by_id),
        )
        .route("/notifications/test-push", post(notification::test_push))
}

pub(super) fn claims_routes() -> Router<AppState> {
    Router::new().route(
        "/portal/claims",
        get(portal::list_claims).post(portal::create_claim),
    )
}

pub(super) fn export_routes() -> Router<AppState> {
    Router::new()
        .route("/uploads/{filename}", get(portal::serve_upload))
        .route("/portal/leave/export-ics", get(portal::export_leave_ics))
        .route("/portal/shifts/ics", get(portal::export_shifts_ics))
        .route(
            "/portal/payslips/{id}/pdf",
            get(portal::download_payslip_pdf),
        )
        .route(
            "/portal/payslips/{id}/render-data",
            get(portal::get_payslip_render_data),
        )
        .route("/portal/ea-form", get(portal::download_my_ea_form))
        .route(
            "/portal/ea-form/render-data",
            get(portal::get_my_ea_form_render_data),
        )
}

pub(super) fn upload_routes() -> Router<AppState> {
    Router::new().route(
        "/uploads",
        post(portal::upload_file).layer(DefaultBodyLimit::max(portal::UPLOAD_REQUEST_MAX_BYTES)),
    )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/portal/profile", get(portal::get_profile))
        .route(
            "/portal/profile/change-requests",
            get(portal::list_profile_change_requests).post(portal::create_profile_change_request),
        )
        .route(
            "/portal/profile/change-requests/{id}",
            delete(portal::cancel_profile_change_request),
        )
        .route("/portal/documents", get(portal::my_documents))
        .route("/portal/payslips", get(portal::list_payslips))
        .route("/portal/ea-forms", get(portal::list_my_ea_years))
        .route("/portal/leave/types", get(portal::leave_types))
        .route("/portal/leave/balances", get(portal::leave_balances))
        .route(
            "/portal/leave/requests",
            get(portal::leave_requests).post(portal::create_leave),
        )
        .route("/portal/leave/requests/{id}", delete(portal::delete_leave))
        .route(
            "/portal/leave/requests/{id}/cancel",
            put(portal::cancel_leave),
        )
        .route("/portal/teams", get(portal::my_teams))
        .route("/portal/colleagues", get(portal::list_colleagues))
        .route("/portal/team-calendar", get(portal::team_calendar))
        .route("/portal/holidays", get(portal::portal_holidays))
        .route("/portal/working-days", get(portal::portal_working_days))
        .route("/portal/shifts", get(portal::my_shifts))
        .route(
            "/portal/shift-swaps",
            get(portal::list_my_shift_swaps).post(portal::create_shift_swap),
        )
        .route(
            "/portal/shift-swaps/{id}/peer-respond",
            post(portal::peer_respond_shift_swap),
        )
        .route(
            "/portal/shift-swaps/{id}/cancel",
            post(portal::cancel_shift_swap),
        )
        .route("/portal/claims/{id}/submit", put(portal::submit_claim))
        .route("/portal/claims/{id}/cancel", put(portal::cancel_claim))
        .route("/portal/claims/{id}", delete(portal::delete_claim))
        .route(
            "/portal/overtime",
            get(portal::list_overtime).post(portal::create_overtime),
        )
        .route("/portal/overtime/{id}/cancel", put(portal::cancel_overtime))
        .route("/portal/overtime/{id}", delete(portal::delete_overtime))
        .route("/dashboard/summary", get(dashboard::summary))
        .route("/dashboard/hr-alerts", get(dashboard::hr_alerts))
        .route("/notifications", get(notification::list))
        .route("/notifications/stream", get(notification::stream))
        .route("/notifications/{id}", delete(notification::delete_one))
        .route(
            "/notifications/preferences",
            get(notification::get_preferences).put(notification::update_preferences),
        )
        .route("/notifications/count", get(notification::count))
        .route("/notifications/read-all", put(notification::mark_all_read))
        .route("/notifications/{id}/read", put(notification::mark_read))
        .route("/notifications/push-config", get(notification::push_config))
}
