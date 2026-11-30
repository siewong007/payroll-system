//! Super-admin "generate password reset link" endpoint and service.
//!
//! Covers the invariants the feature is built around: the same hashing and
//! one-hour expiry as self-service forgot-password, unused tokens are
//! invalidated first, only super_admin may mint a link (and must step up),
//! and the raw token never appears in the audit log.

use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use chrono::{Duration, Utc};
use tower::ServiceExt;
use uuid::Uuid;

use crate::models::audit::AuditRequestMeta;
use crate::services::password_reset_service;
use crate::tests::route_auth_tests::app_for;
use crate::tests::support::{seed_company, seed_user, skip_if_no_db};

const ACTOR_PASSWORD: &str = "Sup3rSecretPassw0rd";

fn json_request(method: &str, uri: &str, token: Option<&str>, body: &str) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", "203.0.113.10")
        .header(header::USER_AGENT, "AdminResetLinkTest/1.0");
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let mut req = builder
        .body(Body::from(body.to_string()))
        .expect("build request");
    req.extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([203, 0, 113, 10], 12345))));
    req
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| panic!("response body should be JSON; status={status}"))
}

/// Panic without echoing token material if an audit/log payload leaked one.
fn assert_no_token_material(value: &serde_json::Value, what: &str) {
    let dumped = value.to_string();
    if dumped.contains("rst_")
        || value.get("token").is_some()
        || value.get("reset_url").is_some()
        || value.get("raw_token").is_some()
    {
        panic!("{what} contained reset token material");
    }
}

fn assert_reset_url_shape(url: &str, frontend: &str) {
    let prefix = format!("{frontend}/reset-password#token=rst_");
    if !url.starts_with(&prefix) {
        panic!("reset URL did not use the expected frontend path and token prefix");
    }
}

async fn super_admin_with_password(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    password: &str,
) -> (String, Uuid) {
    let (token, user_id) =
        crate::tests::route_auth_tests::token_and_user_for(pool, company_id, "super_admin").await;
    let hash = bcrypt::hash(password, 4).expect("hash test password");
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(&hash)
        .bind(user_id)
        .execute(pool)
        .await
        .expect("set caller password");
    (token, user_id)
}

#[test]
fn reset_link_url_trims_trailing_slash_and_uses_hash() {
    let url = password_reset_service::reset_link_url("https://payrollmy.com/", "rst_example_token");
    assert_eq!(
        url,
        "https://payrollmy.com/reset-password#token=rst_example_token"
    );
}

#[test]
fn admin_reset_link_debug_redacts_the_url() {
    let issued = password_reset_service::AdminResetLink {
        reset_url: "https://payrollmy.com/reset-password#token=rst_secret_secret".into(),
        expires_at: Utc::now(),
    };
    let debug = format!("{issued:?}");
    assert!(debug.contains("[redacted]"), "Debug should redact the URL");
    if debug.contains("rst_secret") || debug.contains("reset-password#token=") {
        panic!("AdminResetLink Debug leaked token material");
    }
}

#[tokio::test]
async fn generate_admin_reset_link_reuses_token_rules_and_audits_without_the_token() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let target_id = seed_user(&pool, company_id, "employee").await;
    let actor_id = seed_user(&pool, company_id, "super_admin").await;

    // A prior unused token must be invalidated when the admin mints a new one.
    let first = password_reset_service::generate_admin_reset_link(
        &pool,
        target_id,
        actor_id,
        "https://payrollmy.com",
        Some(&AuditRequestMeta {
            ip_address: Some("203.0.113.10".into()),
            user_agent: Some("AdminResetLinkTest/1.0".into()),
        }),
    )
    .await
    .expect("first link");
    assert_reset_url_shape(&first.reset_url, "https://payrollmy.com");
    let skew = first.expires_at - Utc::now();
    assert!(
        skew > Duration::minutes(55) && skew < Duration::minutes(65),
        "expiry must be about one hour"
    );

    let first_token = first
        .reset_url
        .split_once("#token=")
        .map(|(_, token)| token.to_string())
        .expect("token in first URL");

    let second = password_reset_service::generate_admin_reset_link(
        &pool,
        target_id,
        actor_id,
        "https://payrollmy.com",
        None,
    )
    .await
    .expect("second link");
    let second_token = second
        .reset_url
        .split_once("#token=")
        .map(|(_, token)| token.to_string())
        .expect("token in second URL");

    let first_valid = password_reset_service::validate_reset_token(&pool, &first_token).await;
    assert!(
        first_valid.is_err(),
        "the unused token must be invalidated by a later generate"
    );
    let second_user = password_reset_service::validate_reset_token(&pool, &second_token)
        .await
        .expect("latest token remains valid");
    assert_eq!(second_user, target_id);

    let row: Option<(
        Option<Uuid>,
        Option<Uuid>,
        Option<String>,
        Option<serde_json::Value>,
    )> = sqlx::query_as(
        "SELECT user_id, entity_id, description, new_values FROM audit_logs
             WHERE action = 'password_reset_link_generated' AND entity_id = $1
             ORDER BY created_at DESC LIMIT 1",
    )
    .bind(target_id)
    .fetch_optional(&pool)
    .await
    .expect("query audit row");
    let (user_id, entity_id, description, values) = row.expect("audit row");
    assert_eq!(user_id, Some(actor_id), "audit actor must be the admin");
    assert_eq!(
        entity_id,
        Some(target_id),
        "audit entity must be the target"
    );
    assert!(
        description.as_deref().is_some_and(|d| d
            .contains("Administrator generated a password reset link")
            && !d.contains("rst_")),
        "description must name the action and must not contain a token"
    );
    let values = values.expect("new_values");
    assert!(values.get("expires_at").is_some());
    assert!(values.get("email").is_some());
    assert_no_token_material(&values, "audit new_values");
}

#[tokio::test]
async fn generate_admin_reset_link_rejects_unknown_users() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor_id = seed_user(&pool, company_id, "super_admin").await;
    let err = password_reset_service::generate_admin_reset_link(
        &pool,
        Uuid::new_v4(),
        actor_id,
        "https://payrollmy.com",
        None,
    )
    .await
    .expect_err("unknown user");
    assert!(
        matches!(err, crate::core::error::AppError::NotFound(_)),
        "unknown user must be NotFound"
    );
}

#[tokio::test]
async fn endpoint_returns_the_link_to_a_stepped_up_super_admin_only() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let target_id = seed_user(&pool, company_id, "employee").await;
    let (caller_token, caller_id) =
        super_admin_with_password(&pool, company_id, ACTOR_PASSWORD).await;
    let app = app_for(pool.clone()).await;

    let denied = app
        .clone()
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{target_id}/password-reset-link"),
            Some(&caller_token),
            r#"{"password":"wrong-password"}"#,
        ))
        .await
        .expect("wrong password response");
    assert!(
        denied.status() == StatusCode::UNAUTHORIZED || denied.status() == StatusCode::BAD_REQUEST,
        "wrong step-up password must be rejected"
    );

    let ok = app
        .clone()
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{target_id}/password-reset-link"),
            Some(&caller_token),
            &format!(r#"{{"password":"{ACTOR_PASSWORD}"}}"#),
        ))
        .await
        .expect("generate response");
    assert_eq!(ok.status(), StatusCode::OK);
    let body = body_json(ok).await;
    let url = body["reset_url"].as_str().expect("reset_url string");
    // app_for uses http://localhost:5173 as FRONTEND_URL.
    assert_reset_url_shape(url, "http://localhost:5173");
    assert!(body["expires_at"].as_str().is_some());

    let admin_token = crate::tests::route_auth_tests::token_for(&pool, company_id, "admin").await;
    let forbidden = app
        .clone()
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{target_id}/password-reset-link"),
            Some(&admin_token),
            r#"{"password":"whatever"}"#,
        ))
        .await
        .expect("admin role response");
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    let missing = app
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{}/password-reset-link", Uuid::new_v4()),
            Some(&caller_token),
            &format!(r#"{{"password":"{ACTOR_PASSWORD}"}}"#),
        ))
        .await
        .expect("missing user response");
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    // Confirm the HTTP path wrote the audit row against the caller, not a token.
    let row: Option<(Option<Uuid>, Option<serde_json::Value>)> = sqlx::query_as(
        "SELECT user_id, new_values FROM audit_logs
         WHERE action = 'password_reset_link_generated' AND entity_id = $1
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(target_id)
    .fetch_optional(&pool)
    .await
    .expect("query audit row");
    let (user_id, values) = row.expect("audit row from HTTP generate");
    assert_eq!(user_id, Some(caller_id));
    assert_no_token_material(&values.expect("new_values"), "HTTP audit new_values");
}
