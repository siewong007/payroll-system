use axum::{
    Router,
    routing::{delete, get, post, put},
};

use crate::core::app_state::AppState;
use crate::handlers::{auth, oauth2, passkey, permission, totp};

pub(super) fn public_auth_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/login/code", post(auth::code_login))
        .route("/auth/reset-password", post(auth::reset_password))
        .route(
            "/auth/validate-reset-token",
            post(auth::validate_reset_token),
        )
        .route("/auth/2fa/verify", post(totp::verify_login))
        .route("/auth/passkey/check", post(passkey::check_passkey))
        .route(
            "/auth/passkey/discoverable/begin",
            post(passkey::discoverable_auth_begin),
        )
        .route(
            "/auth/passkey/discoverable/complete",
            post(passkey::discoverable_auth_complete),
        )
}

pub(super) fn forgot_routes() -> Router<AppState> {
    Router::new().route("/auth/forgot-password", post(auth::forgot_password))
}

pub(super) fn oauth2_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/auth/oauth2/google/authorize",
            post(oauth2::google_authorize),
        )
        .route("/auth/oauth2/google/callback", get(oauth2::google_callback))
}

pub(super) fn session_auth_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/refresh", post(auth::refresh_token))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/sessions/others", delete(auth::revoke_other_sessions))
        .route("/auth/sessions/{session_id}", delete(auth::revoke_session))
        .route("/auth/switch-company", put(auth::switch_company))
        .route("/auth/change-password", put(auth::change_password))
        .route("/auth/2fa/setup/begin", post(totp::setup_begin))
        .route("/auth/2fa/setup/confirm", post(totp::setup_confirm))
        .route("/auth/2fa/disable", post(totp::disable))
        .route(
            "/auth/2fa/backup-codes/regenerate",
            post(totp::regenerate_backup_codes),
        )
        .route(
            "/auth/passkey/register/begin",
            post(passkey::registration_begin),
        )
        .route(
            "/auth/passkey/register/complete",
            post(passkey::registration_complete),
        )
        .route(
            "/auth/passkeys/{id}",
            put(passkey::rename_passkey).delete(passkey::delete_passkey),
        )
        .route("/auth/oauth2/google/link", post(oauth2::link_google))
        .route(
            "/auth/oauth2/accounts/{provider}",
            delete(oauth2::unlink_provider),
        )
}

pub(super) fn unthrottled_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/me", get(auth::me))
        .route("/auth/sessions", get(auth::list_sessions))
        .route("/auth/my-companies", get(auth::my_companies))
        .route("/auth/passkeys", get(passkey::list_passkeys))
        .route("/auth/2fa/status", get(totp::status))
        .route("/auth/oauth2/providers", get(oauth2::list_providers))
        .route("/auth/oauth2/accounts", get(oauth2::my_linked_accounts))
}

pub(super) fn reference_routes() -> Router<AppState> {
    Router::new().route("/auth/permissions/matrix", get(permission::matrix))
}
