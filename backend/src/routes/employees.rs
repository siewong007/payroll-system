use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post},
};

use crate::core::app_state::AppState;
use crate::handlers::{document, employee, employee_import, team};

pub(super) fn heavy_routes() -> Router<AppState> {
    Router::new().route(
        "/employees/import/confirm",
        post(employee_import::confirm_import),
    )
}

pub(super) fn export_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/employees/import/template",
            get(employee_import::download_template),
        )
        .route(
            "/employees/import/jobs/{id}/credentials",
            get(employee_import::download_credentials),
        )
}

pub(super) fn import_routes() -> Router<AppState> {
    Router::new().route(
        "/employees/import/validate",
        post(employee_import::validate_import).layer(DefaultBodyLimit::max(
            employee_import::IMPORT_REQUEST_MAX_BYTES,
        )),
    )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/employees", get(employee::list).post(employee::create))
        .route(
            "/employees/{id}",
            get(employee::get)
                .put(employee::update)
                .delete(employee::delete),
        )
        .route("/employees/{id}/archive", post(employee::archive))
        .route("/employees/{id}/unarchive", post(employee::unarchive))
        .route(
            "/employees/{id}/provision-account",
            post(employee::provision_account),
        )
        .route(
            "/employees/{id}/salary-history",
            get(employee::salary_history),
        )
        .route(
            "/employees/{id}/tp3",
            get(employee::list_tp3).post(employee::create_tp3),
        )
        .route(
            "/employees/{id}/allowances",
            get(employee::list_allowances).post(employee::create_allowance),
        )
        .route(
            "/employees/{id}/allowances/{allowance_id}",
            axum::routing::put(employee::update_allowance).delete(employee::delete_allowance),
        )
        .route(
            "/employees/{id}/leave-balances/initialize",
            post(employee::initialize_balances),
        )
        .route(
            "/employees/{id}/final-settlement",
            get(employee::final_settlement_preview),
        )
        .route(
            "/employees/{id}/final-settlement/stage",
            post(employee::stage_final_settlement),
        )
        .route("/leave/year-end", post(employee::process_carry_forward))
        // Documents (static routes before {id})
        .route("/documents", get(document::list).post(document::create))
        .route(
            "/documents/categories",
            get(document::list_categories).post(document::create_category),
        )
        .route(
            "/documents/categories/{id}",
            axum::routing::put(document::update_category).delete(document::delete_category),
        )
        .route("/documents/expiring", get(document::expiring))
        .route(
            "/documents/{id}",
            get(document::get)
                .put(document::update)
                .delete(document::delete),
        )
        // Teams
        .route("/teams", get(team::list_teams).post(team::create_team))
        .route(
            "/teams/{id}",
            get(team::get_team)
                .put(team::update_team)
                .delete(team::delete_team),
        )
        .route(
            "/teams/{id}/members",
            get(team::list_members).post(team::add_member),
        )
        .route(
            "/teams/{team_id}/members/{employee_id}",
            delete(team::remove_member),
        )
}
