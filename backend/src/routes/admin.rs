use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
};

use crate::core::app_state::AppState;
use crate::handlers::{
    admin, audit, backup, code_setup, company, email, leave_type, settings, user_group,
};

pub(super) fn session_ops_routes() -> Router<AppState> {
    Router::new()
        .route("/admin/users/{id}/2fa/reset", post(admin::reset_user_2fa))
        .route(
            "/admin/users/{id}/password-reset-link",
            post(admin::generate_password_reset_link),
        )
}

pub(super) fn step_up_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/user-groups",
            get(user_group::list_groups).post(user_group::create_group),
        )
        .route(
            "/user-groups/{id}",
            get(user_group::get_group)
                .put(user_group::update_group)
                .delete(user_group::delete_group),
        )
        .route(
            "/user-groups/{id}/members",
            get(user_group::list_members).post(user_group::add_member),
        )
        .route(
            "/user-groups/{group_id}/members/{user_id}",
            delete(user_group::remove_member),
        )
        .route(
            "/admin/companies",
            get(admin::list_companies).post(admin::create_company),
        )
        .route(
            "/admin/companies/{id}",
            put(admin::update_company).delete(admin::delete_company),
        )
        .route(
            "/admin/users",
            get(admin::list_users).post(admin::create_user),
        )
        .route(
            "/admin/users/{id}",
            put(admin::update_user).delete(admin::delete_user),
        )
        .route(
            "/admin/platform/2fa-policy",
            get(admin::get_2fa_policy).put(admin::set_2fa_policy),
        )
        .route(
            "/admin/platform/statutory-rules",
            get(admin::get_statutory_governance),
        )
        .route(
            "/admin/platform/statutory-rules/clone",
            post(admin::clone_statutory_rule_set),
        )
        .route(
            "/admin/platform/statutory-rules/{id}/verify",
            post(admin::verify_statutory_rule_set),
        )
        .route(
            "/admin/platform/statutory-rules/{id}/retire",
            post(admin::retire_statutory_rule_set),
        )
        .route(
            "/admin/platform/pcb-gate",
            put(admin::set_pcb_calculator_gate),
        )
}

pub(super) fn email_send_routes() -> Router<AppState> {
    Router::new()
        .route("/email/send", post(email::send_letter))
        .route("/email/send-bulk", post(email::send_bulk_letters))
}

pub(super) fn heavy_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/backup/import",
            post(backup::import_company)
                .layer(DefaultBodyLimit::max(backup::BACKUP_REQUEST_MAX_BYTES)),
        )
        .route(
            "/admin/backup/import-async",
            post(backup::import_company_async)
                .layer(DefaultBodyLimit::max(backup::BACKUP_REQUEST_MAX_BYTES)),
        )
}

pub(super) fn export_routes() -> Router<AppState> {
    Router::new()
        .route("/admin/backup/export", post(backup::export_company))
        .route("/audit-logs/export", get(audit::export_audit_logs))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/platform/health", get(admin::get_platform_health))
        .route(
            "/admin/platform/theme",
            get(admin::get_platform_theme).put(admin::update_platform_theme),
        )
        .route(
            "/leave-types",
            get(leave_type::list).post(leave_type::create),
        )
        .route(
            "/leave-types/{id}",
            put(leave_type::update).delete(leave_type::remove),
        )
        .route("/settings", get(settings::list).put(settings::bulk_update))
        .route(
            "/settings/{category}/{key}",
            get(settings::get).put(settings::update),
        )
        .route("/company", get(company::get).put(company::update))
        .route("/company/stats", get(company::stats))
        .route(
            "/company/theme",
            get(company::get_theme).put(company::update_theme),
        )
        .route(
            "/email/templates",
            get(email::list_templates).post(email::create_template),
        )
        .route(
            "/email/templates/{id}",
            get(email::get_template)
                .put(email::update_template)
                .delete(email::delete_template),
        )
        .route("/email/preview", post(email::preview_letter))
        .route("/email/logs", get(email::list_email_logs))
        .route("/email/logs/{id}/retry", post(email::retry_email_log))
        .route("/audit-logs", get(audit::list_audit_logs))
        .route("/audit-logs/filters", get(audit::list_filter_options))
        .route("/codes/groups", get(code_setup::list_groups))
        .route(
            "/codes",
            get(code_setup::list_items).post(code_setup::create),
        )
        .route(
            "/codes/{id}",
            put(code_setup::update).delete(code_setup::remove),
        )
}
