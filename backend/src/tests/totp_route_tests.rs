//! End-to-end coverage for TOTP 2FA: enroll → confirm → password login is
//! gated → `/auth/2fa/verify` completes the session. Exercises the real
//! HTTP routes so a regression in the `auth_service::complete_login` chokepoint
//! (the single place 2FA is enforced across all login methods) would show up
//! here, not just in unit tests of the pieces.

use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use totp_rs::{Algorithm, Builder, Secret};
use tower::ServiceExt;
use uuid::Uuid;

use crate::core::auth::create_token;
use crate::core::crypto;
use crate::repositories::user_totp;
use crate::services::{session_service, totp_service};
use crate::tests::route_auth_tests::{JWT_SECRET, TOTP_ENCRYPTION_KEY, app_for};
use crate::tests::support::{seed_company, seed_user, skip_if_no_db};

async fn seed_user_with_role_and_password(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    role: &str,
    email: &str,
    password: &str,
) -> Uuid {
    let user_id = Uuid::new_v4();
    // Low bcrypt cost — this only needs to be a real, verifiable hash, not
    // production-strength; keeps the test fast.
    let hash = bcrypt::hash(password, 4).expect("hash test password");
    sqlx::query(
        r#"INSERT INTO users (id, email, password_hash, full_name, roles, company_id)
           VALUES ($1, $2, $3, 'Totp Test User', ARRAY[$4]::VARCHAR(50)[], $5)"#,
    )
    .bind(user_id)
    .bind(email)
    .bind(&hash)
    .bind(role)
    .bind(company_id)
    .execute(pool)
    .await
    .expect("insert user");
    sqlx::query(
        "INSERT INTO user_companies (user_id, company_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(company_id)
    .execute(pool)
    .await
    .expect("insert user company");
    user_id
}

async fn seed_user_with_password(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    email: &str,
    password: &str,
) -> Uuid {
    seed_user_with_role_and_password(pool, company_id, "admin", email, password).await
}

fn json_request_from_ip(
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
    last_octet: u8,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        // Left entry is what the caller claimed, right entry is what the proxy
        // appended. `app_for` runs with `trust_proxy_headers: true`, so
        // `core::client_ip` keys rate limiting and audit IP on the right-most entry.
        .header(
            "x-forwarded-for",
            format!("198.51.100.99, 203.0.113.{last_octet}"),
        )
        .header(header::USER_AGENT, "PayrollTotpTest/1.0");
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let mut req = builder
        .body(Body::from(body.to_string()))
        .expect("build request");
    // tower_governor's default PeerIpKeyExtractor reads this extension —
    // never populated when testing via `Router::oneshot` (no real listener).
    req.extensions_mut().insert(ConnectInfo(SocketAddr::from((
        [203, 0, 113, last_octet],
        12345,
    ))));
    req
}

fn json_request(method: &str, uri: &str, token: Option<&str>, body: &str) -> Request<Body> {
    json_request_from_ip(method, uri, token, body, 10)
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        panic!(
            "response body should be JSON: {e}; status={status}; raw={:?}",
            String::from_utf8_lossy(&bytes)
        )
    })
}

fn code_for_secret(secret_b32: &str) -> String {
    code_for_secret_offset(secret_b32, 0)
}

fn code_for_secret_offset(secret_b32: &str, offset_secs: i64) -> String {
    let secret = Secret::try_from_base32(secret_b32).expect("valid base32 secret");
    let totp = Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_digits(6)
        .with_skew(1)
        .with_step_duration(30)
        .with_secret(secret)
        .with_account_name("test")
        .build()
        .expect("build totp");
    let ts = (time::OffsetDateTime::now_utc().unix_timestamp() + offset_secs).max(0) as u64;
    totp.generate(ts).to_string()
}

#[tokio::test]
async fn totp_setup_gates_login_until_code_is_verified() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    // Password logins below are policy-sensitive: see POLICY_SENSITIVE_LOGINS.
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;

    let company_id = seed_company(&pool).await;
    let email = format!("totp-{}@example.invalid", Uuid::new_v4());
    let password = "Sup3rSecretPassw0rd";
    let user_id = seed_user_with_password(&pool, company_id, &email, password).await;
    let (session_id, _) = session_service::create_session(&pool, user_id, None, None)
        .await
        .expect("create test session");

    let auth_token = create_token(
        user_id,
        &email,
        &["admin".to_string()],
        Some(company_id),
        None,
        session_id,
        JWT_SECRET,
        1,
    )
    .expect("create jwt");

    let app = app_for(pool).await;

    // Enroll.
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/2fa/setup/begin",
            Some(&auth_token),
            "",
        ))
        .await
        .expect("setup/begin response");
    assert_eq!(resp.status(), StatusCode::OK);
    let setup = body_json(resp).await;
    let secret = setup["secret"]
        .as_str()
        .expect("secret present")
        .to_string();
    assert!(
        setup["otpauth_url"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://")
    );

    // Confirm with the previous-step code + step-up password — enables 2FA and returns
    // backup codes, leaving the current step unused for the immediate login below.
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/2fa/setup/confirm",
            Some(&auth_token),
            &format!(
                r#"{{"code":"{}","password":"{password}"}}"#,
                code_for_secret_offset(&secret, -30)
            ),
        ))
        .await
        .expect("setup/confirm response");
    assert_eq!(resp.status(), StatusCode::OK);
    let confirm = body_json(resp).await;
    let backup_codes = confirm["backup_codes"]
        .as_array()
        .expect("backup codes array");
    assert_eq!(backup_codes.len(), 10);

    // Password login now returns a pending-MFA marker, not a session.
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/login",
            None,
            &format!(r#"{{"email":"{email}","password":"{password}"}}"#),
        ))
        .await
        .expect("login response");
    let login_status = resp.status();
    let login_body = body_json(resp).await;
    assert_eq!(login_status, StatusCode::OK, "login body: {login_body}");
    assert_eq!(login_body["requires_2fa"], serde_json::json!(true));
    let mfa_token = login_body["mfa_token"]
        .as_str()
        .expect("mfa_token present")
        .to_string();
    assert!(login_body.get("token").is_none());

    // A wrong code is rejected and does not grant a session.
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/2fa/verify",
            None,
            &format!(r#"{{"mfa_token":"{mfa_token}","code":"000000"}}"#),
        ))
        .await
        .expect("verify (wrong code) response");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // The correct code completes the session.
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/2fa/verify",
            None,
            &format!(
                r#"{{"mfa_token":"{mfa_token}","code":"{}"}}"#,
                code_for_secret(&secret)
            ),
        ))
        .await
        .expect("verify response");
    assert_eq!(resp.status(), StatusCode::OK);
    let verified = body_json(resp).await;
    assert!(verified["token"].as_str().is_some());
    assert_eq!(verified["user"]["email"], serde_json::json!(email));
}

// ─── Break-glass reset (super_admin) ───
//
// The scenario: an employee lost their authenticator (or a pre-v2 key bug
// encrypted their secret under a since-rotated JWT secret) and only a
// super_admin can restore access — without direct database access.

/// Enrolls a fresh user with `role` in 2FA through the real service functions.
async fn enroll_target_with_role(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    role: &str,
) -> (Uuid, String, String, Vec<String>) {
    let email = format!("totp-reset-{}@example.invalid", Uuid::new_v4());
    let password = "Sup3rSecretPassw0rd";
    let user_id = seed_user_with_role_and_password(pool, company_id, role, &email, password).await;
    let user = crate::services::auth_service::get_user_by_id(pool, user_id)
        .await
        .expect("load target user");
    let setup = totp_service::begin_setup(pool, &user, TOTP_ENCRYPTION_KEY)
        .await
        .expect("begin 2FA setup");
    let codes = totp_service::confirm_setup(
        pool,
        user_id,
        &code_for_secret_offset(&setup.secret, -30),
        TOTP_ENCRYPTION_KEY,
        None,
    )
    .await
    .expect("confirm 2FA setup");
    (user_id, email, password.to_string(), codes)
}

async fn enroll_target(
    pool: &sqlx::PgPool,
    company_id: Uuid,
) -> (Uuid, String, String, Vec<String>) {
    enroll_target_with_role(pool, company_id, "admin").await
}

/// A super_admin whose stored hash is a real bcrypt hash of `password`, so the
/// handler's re-confirmation step can actually verify it. The shared
/// `seed_user` fixture writes a non-bcrypt placeholder, which no real account
/// would have.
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

#[tokio::test]
async fn break_glass_reset_unlocks_login_and_revokes_sessions() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    // Password logins below are policy-sensitive: see POLICY_SENSITIVE_LOGINS.
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;
    let company_id = seed_company(&pool).await;
    let (target_id, email, _, _) = enroll_target(&pool, company_id).await;

    // A live session the target holds when the reset lands must not survive it.
    let (session_id, _) = session_service::create_session(&pool, target_id, None, None)
        .await
        .expect("create target session");

    let (caller_token, _caller_id) =
        super_admin_with_password(&pool, company_id, "Sup3rSecretPassw0rd").await;
    let app = app_for(pool.clone()).await;

    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{target_id}/2fa/reset"),
            Some(&caller_token),
            r#"{"password":"Sup3rSecretPassw0rd"}"#,
        ))
        .await
        .expect("reset response");
    assert_eq!(resp.status(), StatusCode::OK);

    // Password login is no longer gated by a second factor.
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/login",
            None,
            &format!(r#"{{"email":"{email}","password":"Sup3rSecretPassw0rd"}}"#),
        ))
        .await
        .expect("post-reset login response");
    assert_eq!(resp.status(), StatusCode::OK);
    let login = body_json(resp).await;
    assert!(
        login["token"].as_str().is_some(),
        "expected a session token after break-glass reset: {login}"
    );

    // The pre-existing session was revoked with the credential.
    let revoked_at: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT revoked_at FROM user_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&pool)
            .await
            .expect("load target session");
    assert!(revoked_at.is_some(), "live session must be revoked");
}

#[tokio::test]
async fn break_glass_reset_is_super_admin_only_and_leaves_2fa_intact_when_denied() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    // Password logins below are policy-sensitive: see POLICY_SENSITIVE_LOGINS.
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;
    let company_id = seed_company(&pool).await;
    let (target_id, email, password, _) = enroll_target(&pool, company_id).await;
    let caller_token = crate::tests::route_auth_tests::token_for(&pool, company_id, "admin").await;

    let resp = app_for(pool.clone())
        .await
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{target_id}/2fa/reset"),
            Some(&caller_token),
            r#"{"password":"whatever"}"#,
        ))
        .await
        .expect("reset response");
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // A denied reset must not have touched the enrolment: login still gates.
    let resp = app_for(pool)
        .await
        .oneshot(json_request(
            "POST",
            "/api/auth/login",
            None,
            &format!(r#"{{"email":"{email}","password":"{password}"}}"#),
        ))
        .await
        .expect("login response");
    let login = body_json(resp).await;
    assert_eq!(login["requires_2fa"], serde_json::json!(true));
}

#[tokio::test]
async fn break_glass_reset_requires_the_callers_real_password() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (target_id, _, _, _) = enroll_target(&pool, company_id).await;
    let (caller_token, _) =
        super_admin_with_password(&pool, company_id, "Sup3rSecretPassw0rd").await;

    let resp = app_for(pool)
        .await
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{target_id}/2fa/reset"),
            Some(&caller_token),
            r#"{"password":"NotTheCallersPassword"}"#,
        ))
        .await
        .expect("reset response");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn break_glass_reset_refuses_to_target_the_caller_themselves() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (caller_token, caller_id) =
        crate::tests::route_auth_tests::token_and_user_for(&pool, company_id, "super_admin").await;

    let resp = app_for(pool)
        .await
        .oneshot(json_request(
            "POST",
            &format!("/api/admin/users/{caller_id}/2fa/reset"),
            Some(&caller_token),
            r#"{"password":"Sup3rSecretPassw0rd"}"#,
        ))
        .await
        .expect("reset response");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn login_falls_back_to_backup_codes_when_the_totp_secret_is_unreadable() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    // Password logins below are policy-sensitive: see POLICY_SENSITIVE_LOGINS.
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;
    let company_id = seed_company(&pool).await;
    let (target_id, email, password, backup_codes) = enroll_target(&pool, company_id).await;

    // Simulate ciphertext nobody can open any more (e.g. written under a key
    // that no longer exists).
    sqlx::query(
        "UPDATE user_totp SET secret_encrypted = 'not-valid-ciphertext' WHERE user_id = $1",
    )
    .bind(target_id)
    .execute(&pool)
    .await
    .expect("corrupt stored secret");

    let app = app_for(pool).await;

    // Password login still hands out the pending-MFA marker…
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/login",
            None,
            &format!(r#"{{"email":"{email}","password":"{password}"}}"#),
        ))
        .await
        .expect("login response");
    assert_eq!(resp.status(), StatusCode::OK);
    let login = body_json(resp).await;
    let mfa_token = login["mfa_token"]
        .as_str()
        .expect("mfa_token present")
        .to_string();

    // …and an unused backup code must still get in, even though the TOTP path
    // errored rather than merely rejecting the code.
    let resp = app
        .oneshot(json_request(
            "POST",
            "/api/auth/2fa/verify",
            None,
            &format!(
                r#"{{"mfa_token":"{mfa_token}","code":"{}"}}"#,
                backup_codes[0]
            ),
        ))
        .await
        .expect("verify response");
    assert_eq!(resp.status(), StatusCode::OK);
    let verified = body_json(resp).await;
    assert!(
        verified["token"].as_str().is_some(),
        "backup code must complete login when the TOTP secret is unreadable"
    );
}

// ─── Code sign-in (first-factor TOTP / backup code) ───
//
// `/auth/login/code` lets a user sign in with their authenticator code or a
// backup code instead of a password. The code is both factors in one, so the
// endpoint must issue a real session directly — routing it through
// `complete_login` would hand back a pending-MFA marker and a backup code
// already consumed by the first check would fail the second.

/// Enrolls an unprivileged employee user and also returns the raw TOTP secret,
/// so a test can mint a *current* code to sign in with via `/auth/login/code`.
async fn enroll_and_get_secret(
    pool: &sqlx::PgPool,
    company_id: Uuid,
) -> (Uuid, String, String, Vec<String>) {
    enroll_and_get_secret_for_role(pool, company_id, "employee").await
}

async fn enroll_and_get_secret_for_role(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    role: &str,
) -> (Uuid, String, String, Vec<String>) {
    let email = format!("totp-code-login-{}@example.invalid", Uuid::new_v4());
    let password = "Sup3rSecretPassw0rd";
    let user_id = seed_user_with_role_and_password(pool, company_id, role, &email, password).await;
    let user = crate::services::auth_service::get_user_by_id(pool, user_id)
        .await
        .expect("load target user");
    let setup = totp_service::begin_setup(pool, &user, TOTP_ENCRYPTION_KEY)
        .await
        .expect("begin 2FA setup");
    let codes = totp_service::confirm_setup(
        pool,
        user_id,
        &code_for_secret_offset(&setup.secret, -30),
        TOTP_ENCRYPTION_KEY,
        None,
    )
    .await
    .expect("confirm 2FA setup");
    (user_id, email, setup.secret, codes)
}

#[tokio::test]
async fn code_login_with_a_totp_code_issues_a_full_session() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;
    let company_id = seed_company(&pool).await;
    let (_user_id, email, secret, _codes) = enroll_and_get_secret(&pool, company_id).await;

    let resp = app_for(pool)
        .await
        .oneshot(json_request(
            "POST",
            "/api/auth/login/code",
            None,
            &format!(
                r#"{{"email":"{email}","code":"{}"}}"#,
                code_for_secret(&secret)
            ),
        ))
        .await
        .expect("code login response");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert!(
        body["token"].as_str().is_some(),
        "code login must issue a session, not a pending-MFA marker: {body}"
    );
    assert!(body.get("requires_2fa").is_none());
    assert_eq!(body["user"]["email"], serde_json::json!(email));
}

#[tokio::test]
async fn code_login_with_a_backup_code_issues_a_session_and_consumes_the_code() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;
    let company_id = seed_company(&pool).await;
    let (_user_id, email, _secret, backup_codes) =
        enroll_target_with_role(&pool, company_id, "employee").await;
    let app = app_for(pool).await;

    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/login/code",
            None,
            &format!(r#"{{"email":"{email}","code":"{}"}}"#, backup_codes[0]),
        ))
        .await
        .expect("code login response");
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(body_json(resp).await["token"].as_str().is_some());

    // Backup codes are single-use: the same code must not sign in twice.
    let resp = app
        .oneshot(json_request(
            "POST",
            "/api/auth/login/code",
            None,
            &format!(r#"{{"email":"{email}","code":"{}"}}"#, backup_codes[0]),
        ))
        .await
        .expect("replayed backup code response");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn code_login_rejects_bad_code_unknown_email_and_no_2fa_identically() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (_id, email, _secret, _codes) =
        enroll_target_with_role(&pool, company_id, "employee").await;
    let no_2fa_email = format!("totp-none-{}@example.invalid", Uuid::new_v4());
    seed_user_with_role_and_password(
        &pool,
        company_id,
        "employee",
        &no_2fa_email,
        "Sup3rSecretPassw0rd",
    )
    .await;
    let app = app_for(pool).await;

    let mut bodies = Vec::new();
    for (probe_email, code) in [
        (email.as_str(), "000000"),
        ("nobody@example.invalid", "123456"),
        (no_2fa_email.as_str(), "123456"),
    ] {
        let resp = app
            .clone()
            .oneshot(json_request(
                "POST",
                "/api/auth/login/code",
                None,
                &format!(r#"{{"email":"{probe_email}","code":"{code}"}}"#),
            ))
            .await
            .expect("code login response");
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        bodies.push(body_json(resp).await);
    }
    // Wrong code, unknown email and "no 2FA on this account" must be
    // indistinguishable — the endpoint answers whether (email, code) is
    // valid, nothing else.
    assert_eq!(bodies[0], bodies[1]);
    assert_eq!(bodies[1], bodies[2]);
    assert_eq!(
        bodies[0]["error"],
        serde_json::json!("Invalid email or code")
    );
}

#[tokio::test]
async fn code_login_rejects_privileged_roles_and_isolates_lockout_counters() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let app = app_for(pool.clone()).await;

    for (idx, role) in [
        "admin",
        "manager",
        "payroll_admin",
        "hr_manager",
        "finance",
        "exec",
        "super_admin",
    ]
    .into_iter()
    .enumerate()
    {
        let (_id, email, secret, _codes) =
            enroll_and_get_secret_for_role(&pool, company_id, role).await;
        let resp = app
            .clone()
            .oneshot(json_request_from_ip(
                "POST",
                "/api/auth/login/code",
                None,
                &format!(
                    r#"{{"email":"{email}","code":"{}"}}"#,
                    code_for_secret(&secret)
                ),
                20 + idx as u8,
            ))
            .await
            .expect("privileged code login attempt");
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "privileged role {role} must never bypass password via /auth/login/code"
        );
    }

    // Repeated wrong attempts on /auth/login/code increment only code_login_failed_attempts,
    // leaving password+2FA failed_attempts untouched. Use a fresh router instance so the
    // IP rate-limiter burst (5/IP) from the privileged-role loop above doesn't return 429.
    let app = app_for(pool.clone()).await;
    let (emp_id, emp_email, _emp_secret, _codes) = enroll_and_get_secret(&pool, company_id).await;
    for _ in 0..5 {
        let resp = app
            .clone()
            .oneshot(json_request(
                "POST",
                "/api/auth/login/code",
                None,
                &format!(r#"{{"email":"{emp_email}","code":"000000"}}"#),
            ))
            .await
            .expect("bad code login");
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
    let row = user_totp::find_by_user(&pool, emp_id)
        .await
        .expect("load user_totp")
        .expect("totp row");
    assert_eq!(row.failed_attempts, 0);
    assert_eq!(row.code_login_failed_attempts, 5);
}

/// The startup migration: a row encrypted under the old JWT-derived key is
/// re-encrypted under `TOTP_ENCRYPTION_KEY`, and rows already under the
/// dedicated key are left byte-identical by a second pass.
#[tokio::test]
async fn startup_reencryption_migrates_legacy_rows_and_is_idempotent() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let email = format!("totp-rekey-{}@example.invalid", Uuid::new_v4());
    let user_id = seed_user_with_password(&pool, company_id, &email, "Sup3rSecretPassw0rd").await;

    // A row exactly as the pre-v2 writer would have left it.
    let secret_b32 = "JBSWY3DPEHPK3PXP";
    let legacy_encrypted =
        crypto::encrypt_with_legacy_jwt_derivation(secret_b32, JWT_SECRET).expect("legacy write");
    user_totp::upsert_pending(&pool, user_id, &legacy_encrypted)
        .await
        .expect("insert legacy row");

    totp_service::reencrypt_all(&pool, TOTP_ENCRYPTION_KEY, JWT_SECRET)
        .await
        .expect("re-encryption pass");

    let row = user_totp::find_by_user(&pool, user_id)
        .await
        .expect("find row")
        .expect("row exists");
    let decrypted =
        crypto::decrypt_secret_for_user(&row.secret_encrypted, TOTP_ENCRYPTION_KEY, user_id)
            .expect("decrypt under dedicated key");
    assert_eq!(decrypted, secret_b32);
    // The legacy derivation must no longer be able to read it either way.
    assert!(crypto::decrypt_with_legacy_jwt_derivation(&row.secret_encrypted, JWT_SECRET).is_err());

    // A second pass skips already-migrated rows — the ciphertext is unchanged.
    totp_service::reencrypt_all(&pool, TOTP_ENCRYPTION_KEY, JWT_SECRET)
        .await
        .expect("second pass");
    let row_after = user_totp::find_by_user(&pool, user_id)
        .await
        .expect("find row")
        .expect("row exists");
    assert_eq!(row.secret_encrypted, row_after.secret_encrypted);
}

// ─── Platform 2FA enforcement policy (plan item 36) ───
//
// With `enforce_2fa` off (the default) TOTP stays opt-in. Once on, every
// privileged role must hold a working enrolment before a session is minted;
// a grace window lets logins through but audits each one as overdue.

use crate::repositories::platform_settings;

/// The policy keys are global platform state shared by every test against
/// this database — always restore the off/default state, even mid-test.
async fn set_policy_raw(pool: &sqlx::PgPool, enforce: &str, grace: Option<&str>) {
    platform_settings::set_value(
        pool,
        crate::services::auth_service::ENFORCE_2FA_KEY,
        enforce,
        None,
    )
    .await
    .expect("write enforce_2fa");
    match grace {
        Some(date) => platform_settings::set_value(
            pool,
            crate::services::auth_service::ENFORCE_2FA_GRACE_UNTIL_KEY,
            date,
            None,
        )
        .await
        .expect("write grace"),
        None => platform_settings::delete_key(
            pool,
            crate::services::auth_service::ENFORCE_2FA_GRACE_UNTIL_KEY,
        )
        .await
        .expect("clear grace"),
    }
}

/// Serialises every privileged *password* login in this file against the
/// enforcement test: the policy keys are global platform state, so a login
/// racing an enforce-on window would 422 for reasons unrelated to the code
/// under test. Lock holders keep their window short.
pub(crate) static POLICY_SENSITIVE_LOGINS: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

/// `body_json` caps at 64 KiB; a long-lived dev database accumulates
/// privileged seed users, so the policy's `non_compliant` array can outgrow
/// that. These policy tests read with a roomier ceiling instead of dragging
/// every other test's allocation up with them.
async fn policy_body(response: axum::response::Response) -> serde_json::Value {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("read policy body");
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|e| panic!("policy body should be JSON: {e}; status={status}"))
}

async fn login(app: &axum::Router, email: &str, password: &str) -> (StatusCode, serde_json::Value) {
    let resp = app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/auth/login",
            None,
            &format!(r#"{{"email":"{email}","password":"{password}"}}"#),
        ))
        .await
        .expect("login response");
    let status = resp.status();
    (status, body_json(resp).await)
}

#[tokio::test]
async fn two_factor_policy_is_platform_admin_gated() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_token = crate::tests::route_auth_tests::token_for(&pool, company_id, "admin").await;
    let super_token =
        crate::tests::route_auth_tests::token_for(&pool, company_id, "super_admin").await;
    let app = app_for(pool).await;

    // A company admin must not read or flip a platform-wide gate: the
    // non_compliant list names accounts across every tenant.
    for method in ["GET", "PUT"] {
        let resp = app
            .clone()
            .oneshot(json_request(
                method,
                "/api/admin/platform/2fa-policy",
                Some(&admin_token),
                r#"{"enforce":true,"grace_until":null}"#,
            ))
            .await
            .expect("policy response");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{method} as admin");
    }

    let resp = app
        .oneshot(json_request(
            "GET",
            "/api/admin/platform/2fa-policy",
            Some(&super_token),
            "",
        ))
        .await
        .expect("policy response");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = policy_body(resp).await;
    assert!(body["enforce"].is_boolean());
    assert!(body["non_compliant"].is_array());
}

#[tokio::test]
async fn enforcement_refuses_hard_cut_and_gates_only_privileged_logins() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    // Hold the policy lock for the entire test (including the initial reset)
    // so concurrent policy-sensitive tests never interleave with global
    // `platform_settings` writes.
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;
    // The keys are global platform state: a previous failed run may have left
    // enforcement on, which would poison this test's baseline and every other
    // test's privileged logins. Always start from the documented default.
    set_policy_raw(&pool, "false", None).await;
    let company_id = seed_company(&pool).await;
    let email = format!("enforce-{}@example.invalid", Uuid::new_v4());
    let password = "Sup3rSecretPassw0rd";
    // Privileged (admin) with NO enrolment — the account a hard cut locks out.
    seed_user_with_password(&pool, company_id, &email, password).await;
    // An unprivileged colleague, to prove the gate is role-scoped.
    let staff_email = format!("staff-{}@example.invalid", Uuid::new_v4());
    let staff_password = "Sup3rSecretPassw0rd";
    {
        let id = Uuid::new_v4();
        let hash = bcrypt::hash(staff_password, 4).expect("hash test password");
        sqlx::query(
            r#"INSERT INTO users (id, email, password_hash, full_name, roles, company_id)
               VALUES ($1, $2, $3, 'Staff Test User', ARRAY['employee']::VARCHAR(50)[], $4)"#,
        )
        .bind(id)
        .bind(&staff_email)
        .bind(&hash)
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("insert staff user");
        sqlx::query(
            "INSERT INTO user_companies (user_id, company_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("insert staff user company");
        id
    };

    let (super_token, super_user_id) =
        crate::tests::route_auth_tests::token_and_user_for(&pool, company_id, "super_admin").await;
    let super_password = "SuperAdminStepUp1!";
    let super_hash = crate::services::auth_service::hash_password(super_password)
        .await
        .expect("hash super_admin password");
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(&super_hash)
        .bind(super_user_id)
        .execute(&pool)
        .await
        .expect("set super_admin password");
    let app = app_for(pool.clone()).await;

    // Confirm the gate is actually off before flipping it — every other login
    // test here already proves opt-in behaviour.
    let resp = app
        .clone()
        .oneshot(json_request(
            "GET",
            "/api/admin/platform/2fa-policy",
            Some(&super_token),
            "",
        ))
        .await
        .expect("policy response");
    assert_eq!(policy_body(resp).await["enforce"], serde_json::json!(false));

    // Visibility: the fresh privileged account shows up as non-compliant.
    let resp = app
        .clone()
        .oneshot(json_request(
            "GET",
            "/api/admin/platform/2fa-policy",
            Some(&super_token),
            "",
        ))
        .await
        .expect("policy response");
    assert_eq!(resp.status(), StatusCode::OK);
    let policy = policy_body(resp).await;
    assert!(
        policy["non_compliant"]
            .as_array()
            .expect("array")
            .iter()
            .any(|v| v == &serde_json::json!(email)),
        "expected {email} listed non-compliant: {policy}"
    );

    // Changing the platform 2FA policy without step-up password confirmation is refused.
    let unconfirmed = app
        .clone()
        .oneshot(json_request(
            "PUT",
            "/api/admin/platform/2fa-policy",
            Some(&super_token),
            r#"{"enforce":true,"grace_until":null}"#,
        ))
        .await
        .expect("unconfirmed policy response");
    assert_eq!(unconfirmed.status(), StatusCode::BAD_REQUEST);

    // A hard cut while anyone is non-compliant is refused at the API.
    let resp = app
        .clone()
        .oneshot(json_request(
            "PUT",
            "/api/admin/platform/2fa-policy",
            Some(&super_token),
            &format!(
                r#"{{"enforce":true,"grace_until":null,"actor_password":"{super_password}"}}"#
            ),
        ))
        .await
        .expect("hard cut response");
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // With a live grace window the same switch is accepted...
    let tomorrow = (time::OffsetDateTime::now_utc() + time::Duration::days(1))
        .date()
        .to_string();
    let resp = app
        .clone()
        .oneshot(json_request(
            "PUT",
            "/api/admin/platform/2fa-policy",
            Some(&super_token),
            &format!(r#"{{"enforce":true,"grace_until":"{tomorrow}","actor_password":"{super_password}"}}"#),
        ))
        .await
        .expect("grace switch response");
    assert_eq!(resp.status(), StatusCode::OK);

    // ...and the un-enrolled privileged login passes but is audit-flagged.
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let (status, body) = login(&app, &email, password).await;
    assert_eq!(status, StatusCode::OK, "grace login body: {body}");
    assert!(body["token"].as_str().is_some());
    let flagged: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM audit_logs WHERE action = 'two_factor_overdue' AND user_id = (
             SELECT id FROM users WHERE email = $1)",
    )
    .bind(&email)
    .fetch_optional(&pool)
    .await
    .expect("query audit row");
    assert!(flagged.is_some(), "grace-window login must be audited");

    // Cutover: clear the grace window; the same login is now refused before
    // any session exists, while the unprivileged colleague is unaffected.
    set_policy_raw(&pool, "true", None).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let (status, body) = login(&app, &email, password).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body: {body}");
    let message = serde_json::to_string(&body).unwrap_or_default();
    assert!(message.contains("Two-factor authentication"), "{message}");
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let (status, _) = login(&app, &staff_email, staff_password).await;
    assert_eq!(status, StatusCode::OK, "employee must not be gated");

    // Enrolment satisfies the gate: setup + confirm via the service layer,
    // then login reaches the familiar MFA-pending branch.
    let user = crate::services::auth_service::get_active_user(&pool, {
        sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
            .bind(&email)
            .fetch_one(&pool)
            .await
            .expect("load user id")
    })
    .await
    .expect("load user");
    let setup = totp_service::begin_setup(&pool, &user, TOTP_ENCRYPTION_KEY)
        .await
        .expect("begin setup");
    totp_service::confirm_setup(
        &pool,
        user.id,
        &code_for_secret(&setup.secret),
        TOTP_ENCRYPTION_KEY,
        None,
    )
    .await
    .expect("confirm setup");
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let (status, body) = login(&app, &email, password).await;
    assert_eq!(status, StatusCode::OK, "enrolled login body: {body}");
    assert_eq!(body["requires_2fa"], serde_json::json!(true));

    // Restore the shared default so other tests see an opt-in platform.
    set_policy_raw(&pool, "false", None).await;
}

#[tokio::test]
async fn backup_codes_use_keyed_o1_lookup_and_support_legacy_fallback() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let user_id = seed_user(&pool, company_id, "admin").await;
    let user = crate::services::auth_service::get_active_user(&pool, user_id)
        .await
        .expect("load user");

    let setup = totp_service::begin_setup(&pool, &user, TOTP_ENCRYPTION_KEY)
        .await
        .expect("begin setup");
    let backup_codes = totp_service::confirm_setup(
        &pool,
        user_id,
        &code_for_secret(&setup.secret),
        TOTP_ENCRYPTION_KEY,
        None,
    )
    .await
    .expect("confirm setup");

    // Every generated row must carry a non-null 64-char SHA-256 lookup hash.
    let lookup_hashes: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT code_lookup_hash FROM user_totp_backup_codes WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&pool)
    .await
    .expect("query backup lookup hashes");
    assert_eq!(lookup_hashes.len(), backup_codes.len());
    assert!(
        lookup_hashes
            .iter()
            .all(|h| h.as_ref().is_some_and(|s| s.len() == 64)),
        "expected every newly generated backup code to carry a 64-char SHA-256 lookup hash"
    );

    // Indexed lookup verifies a valid code once and rejects reuse.
    let first = &backup_codes[0];
    totp_service::verify_login_code(
        &pool,
        user_id,
        &first.to_ascii_lowercase(),
        TOTP_ENCRYPTION_KEY,
    )
    .await
    .expect("indexed backup code should verify case-insensitively");

    let reuse_err = totp_service::verify_login_code(&pool, user_id, first, TOTP_ENCRYPTION_KEY)
        .await
        .expect_err("used backup code must not verify twice");
    assert!(format!("{reuse_err:?}").contains("Invalid authentication code"));

    // Legacy row (code_lookup_hash IS NULL) remains valid via fallback scan.
    let legacy_code = "AB12-CD34-EF56-7890";
    let legacy_hash = bcrypt::hash(legacy_code, 4).expect("hash legacy backup code");
    sqlx::query(
        "INSERT INTO user_totp_backup_codes (user_id, code_hash, code_lookup_hash) VALUES ($1, $2, NULL)",
    )
    .bind(user_id)
    .bind(&legacy_hash)
    .execute(&pool)
    .await
    .expect("insert legacy backup code");

    totp_service::verify_login_code(&pool, user_id, legacy_code, TOTP_ENCRYPTION_KEY)
        .await
        .expect("legacy backup code with NULL lookup hash should verify via fallback");
}

#[tokio::test]
async fn totp_six_digit_code_never_falls_through_to_backup_codes() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let user_id = seed_user(&pool, company_id, "admin").await;

    let user = crate::services::auth_service::get_active_user(&pool, user_id)
        .await
        .expect("load user");

    let setup = totp_service::begin_setup(&pool, &user, TOTP_ENCRYPTION_KEY)
        .await
        .expect("begin setup");
    let current = code_for_secret(&setup.secret);
    let backup_codes =
        totp_service::confirm_setup(&pool, user_id, &current, TOTP_ENCRYPTION_KEY, None)
            .await
            .expect("confirm setup");

    // Pick a wrong 6-digit string and verify backup codes are not touched or scanned.
    let wrong_six = if current == "000000" {
        "111111"
    } else {
        "000000"
    };
    let err = totp_service::verify_login_code(&pool, user_id, wrong_six, TOTP_ENCRYPTION_KEY)
        .await
        .expect_err("wrong 6-digit TOTP code must fail");
    assert!(matches!(err, crate::core::error::AppError::Unauthorized(_)));

    let unused_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM user_totp_backup_codes WHERE user_id = $1 AND used_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&pool)
    .await
    .expect("count backup codes");
    assert_eq!(unused_count, backup_codes.len() as i64);

    // Real backup code still works once and blocks reuse cleanly.
    let code = &backup_codes[0];
    totp_service::verify_login_code(&pool, user_id, code, TOTP_ENCRYPTION_KEY)
        .await
        .expect("valid backup code should succeed");
    let reuse_err = totp_service::verify_login_code(&pool, user_id, code, TOTP_ENCRYPTION_KEY)
        .await
        .expect_err("backup code cannot be reused");
    assert!(matches!(
        reuse_err,
        crate::core::error::AppError::Unauthorized(_)
    ));
}
