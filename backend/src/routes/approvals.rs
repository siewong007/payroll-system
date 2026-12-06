use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
};

use crate::core::app_state::AppState;
use crate::handlers::{approval, calendar};

pub(super) fn import_routes() -> Router<AppState> {
    Router::new()
        .route("/calendar/import-ics", post(calendar::import_ics))
        .route(
            "/calendar/import-ics-file",
            post(calendar::import_ics_file)
                .layer(DefaultBodyLimit::max(calendar::ICS_REQUEST_MAX_BYTES)),
        )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/approvals/pending-count", get(approval::pending_counts))
        .route(
            "/approvals/leave",
            get(approval::list_leave_requests).post(approval::create_leave_request),
        )
        .route(
            "/approvals/leave/{id}",
            put(approval::update_leave_request).delete(approval::delete_leave_request),
        )
        .route(
            "/approvals/leave/{id}/cancel",
            put(approval::cancel_leave_request),
        )
        .route(
            "/approvals/leave/bulk-action",
            post(approval::bulk_leave_action),
        )
        .route(
            "/approvals/leave/{id}/approve",
            put(approval::approve_leave),
        )
        .route("/approvals/leave/{id}/reject", put(approval::reject_leave))
        .route(
            "/approvals/claims",
            get(approval::list_claims).post(approval::create_claim),
        )
        .route(
            "/approvals/claims/bulk-action",
            post(approval::bulk_claims_action),
        )
        .route(
            "/approvals/claims/{id}",
            put(approval::update_claim).delete(approval::delete_claim),
        )
        .route("/approvals/claims/{id}/cancel", put(approval::cancel_claim))
        .route(
            "/approvals/claims/{id}/approve",
            put(approval::approve_claim),
        )
        .route("/approvals/claims/{id}/reject", put(approval::reject_claim))
        .route(
            "/approvals/overtime",
            get(approval::list_overtime).post(approval::create_overtime),
        )
        .route(
            "/approvals/overtime/bulk-action",
            post(approval::bulk_overtime_action),
        )
        .route(
            "/approvals/overtime/{id}",
            put(approval::update_overtime).delete(approval::delete_overtime),
        )
        .route(
            "/approvals/overtime/{id}/cancel",
            put(approval::cancel_overtime),
        )
        .route(
            "/approvals/overtime/{id}/approve",
            put(approval::approve_overtime),
        )
        .route(
            "/approvals/overtime/{id}/reject",
            put(approval::reject_overtime),
        )
        .route(
            "/calendar/holidays",
            get(calendar::list_holidays).post(calendar::create_holiday),
        )
        .route(
            "/calendar/holidays/{id}",
            get(calendar::get_holiday)
                .put(calendar::update_holiday)
                .delete(calendar::delete_holiday),
        )
        .route(
            "/calendar/working-days",
            get(calendar::get_working_days).put(calendar::update_working_days),
        )
        .route("/calendar/month", get(calendar::get_month_calendar))
        .route(
            "/approvals/rules",
            get(approval::list_approval_rules).post(approval::create_approval_rule),
        )
        .route(
            "/approvals/rules/{id}",
            put(approval::update_approval_rule).delete(approval::delete_approval_rule),
        )
        .route(
            "/approvals/delegations",
            get(approval::list_approval_delegations).post(approval::create_approval_delegation),
        )
        .route(
            "/approvals/delegations/{id}",
            delete(approval::delete_approval_delegation),
        )
        .route(
            "/approvals/salary-changes",
            get(approval::list_pending_salary_changes),
        )
        .route(
            "/approvals/salary-changes/{id}/approve",
            post(approval::approve_salary_change),
        )
        .route(
            "/approvals/salary-changes/{id}/reject",
            post(approval::reject_salary_change),
        )
        .route(
            "/approvals/profile-changes",
            get(approval::list_profile_change_requests),
        )
        .route(
            "/approvals/profile-changes/{id}/approve",
            post(approval::approve_profile_change_request),
        )
        .route(
            "/approvals/profile-changes/{id}/reject",
            post(approval::reject_profile_change_request),
        )
}
