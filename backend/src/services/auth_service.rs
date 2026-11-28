use sqlx::{Executor, PgPool, Postgres};
use uuid::Uuid;

use crate::core::auth::{MFA_PENDING_EXPIRY_MINUTES, create_mfa_pending_token, create_token};
use crate::core::error::{AppError, AppResult};
use crate::models::audit::AuditRequestMeta;
use crate::models::session::{LoginOutcome, LoginResponseWithRefresh};
use crate::models::user::{CodeLoginRequest, LoginRequest, User, UserResponse};
use crate::repositories::{
    employees, mfa_challenges, platform_settings, refresh_tokens, user_companies, user_groups,
    user_sessions, users,
};
use crate::services::{audit_service, session_service, totp_service};

const EMPLOYEE_DELETED_MSG: &str =
    "Your employee account has been deleted. Please contact your administrator.";

pub fn validate_password_strength(password: &str) -> AppResult<()> {
    if password.len() < 10 {
        return Err(AppError::Validation(
            "Password must be at least 10 characters".into(),
        ));
    }
    if password.len() > 72 {
        return Err(AppError::Validation(
            "Password must not exceed 72 bytes".into(),
        ));
    }
    let has_upper = password.chars().any(|c| c.is_uppercase());
    let has_lower = password.chars().any(|c| c.is_lowercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    if !has_upper || !has_lower || !has_digit {
        return Err(AppError::Validation(
            "Password must contain uppercase, lowercase, and a digit".into(),
        ));
    }
    Ok(())
}

/// Bcrypt cost 12 is ~250-400 ms of solid CPU. Run it on the blocking pool so it
/// cannot stall a Tokio worker thread — on the 1-2 vCPU production host, hashing
/// inline stalls every other in-flight request for the duration.
pub async fn hash_password(password: &str) -> AppResult<String> {
    let password = password.to_string();
    tokio::task::spawn_blocking(move || bcrypt::hash(&password, 12))
        .await
        .map_err(|e| AppError::Internal(format!("Password hashing task failed: {}", e)))?
        .map_err(|e| AppError::Internal(format!("Failed to hash password: {}", e)))
}

static DUMMY_BCRYPT_HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();

const MAX_STEP_UP_PASSWORD_ATTEMPTS: i32 = 5;
const REVOKE_ALL_STEP_UP_ATTEMPTS: i32 = 10;
const STEP_UP_LOCK_MINUTES: i64 = 15;

pub async fn verify_user_password(
    pool: &PgPool,
    user_id: Uuid,
    password: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<User> {
    verify_user_password_for_session(pool, user_id, None, password, audit_meta).await
}

pub async fn verify_user_password_for_session(
    pool: &PgPool,
    user_id: Uuid,
    session_id: Option<Uuid>,
    password: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<User> {
    verify_user_password_with_action(
        pool,
        user_id,
        session_id,
        password,
        "step_up_password_failed",
        "Step-up password confirmation failed",
        audit_meta,
    )
    .await
}

async fn verify_user_password_with_action(
    pool: &PgPool,
    user_id: Uuid,
    session_id: Option<Uuid>,
    password: &str,
    audit_action: &str,
    audit_description: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<User> {
    let user = get_user_by_id(pool, user_id).await?;
    if user
        .step_up_locked_until
        .is_some_and(|until| until > chrono::Utc::now())
    {
        return Err(AppError::TooManyRequests(
            "Too many failed password confirmations. Please wait 15 minutes and try again.".into(),
        ));
    }

    let valid = verify_password(password, &user.password_hash)
        .await
        .unwrap_or(false);
    if !valid {
        let attempts = users::record_failed_step_up_password(
            pool,
            user_id,
            MAX_STEP_UP_PASSWORD_ATTEMPTS,
            STEP_UP_LOCK_MINUTES,
        )
        .await
        .unwrap_or(MAX_STEP_UP_PASSWORD_ATTEMPTS);

        if attempts >= REVOKE_ALL_STEP_UP_ATTEMPTS {
            if let Ok(mut tx) = pool.begin().await {
                let _ = user_sessions::revoke_all_for_user(&mut *tx, user_id).await;
                let _ = refresh_tokens::revoke_all_for_user(&mut *tx, user_id).await;
                let _ = mfa_challenges::revoke_for_user(&mut *tx, user_id).await;
                let _ =
                    crate::repositories::push_subscriptions::revoke_all_for_user(&mut *tx, user_id)
                        .await;
                let _ = tx.commit().await;
            }
        } else if attempts >= MAX_STEP_UP_PASSWORD_ATTEMPTS
            && let Some(sid) = session_id
        {
            let _ = session_service::revoke_session(pool, user_id, sid).await;
        }

        let _ = audit_service::log_action_with_metadata(
            pool,
            user.company_id,
            Some(user.id),
            audit_action,
            "auth",
            Some(user.id),
            None::<serde_json::Value>,
            Some(serde_json::json!({
                "reason": "invalid_current_password",
                "attempts": attempts,
                "locked": attempts >= MAX_STEP_UP_PASSWORD_ATTEMPTS,
            })),
            Some(audit_description),
            audit_meta,
        )
        .await;

        if attempts >= MAX_STEP_UP_PASSWORD_ATTEMPTS {
            return Err(AppError::TooManyRequests(
                "Too many failed password confirmations. Please sign in again or wait 15 minutes."
                    .into(),
            ));
        }
        return Err(AppError::BadRequest("Current password is incorrect".into()));
    }

    if user.step_up_failed_attempts > 0 || user.step_up_locked_until.is_some() {
        let _ = users::clear_failed_step_up_passwords(pool, user_id).await;
    }
    Ok(user)
}

pub async fn verify_password(password: &str, hash: &str) -> Result<bool, bcrypt::BcryptError> {
    let password = password.to_string();
    let hash = hash.to_string();
    match tokio::task::spawn_blocking(move || bcrypt::verify(&password, &hash)).await {
        Ok(res) => res,
        Err(_) => Ok(false),
    }
}

async fn equalize_unknown_email_timing(password: &str) {
    let password = password.to_string();
    let _ = tokio::task::spawn_blocking(move || {
        let dummy = DUMMY_BCRYPT_HASH.get_or_init(|| {
            bcrypt::hash("dummy-timing-equalizer-password", 12).unwrap_or_default()
        });
        if !dummy.is_empty() {
            let _ = bcrypt::verify(&password, dummy);
        }
    })
    .await;
}

/// True if the user's linked employee (if any) is still active. Users with no linked
/// employee are always considered active.
///
/// Generic over the executor so `refresh_session` can run it against its own
/// transaction and revoke the token family in the same unit of work.
async fn linked_employee_active(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Option<Uuid>,
) -> AppResult<bool> {
    match employee_id {
        Some(eid) => Ok(matches!(
            employees::get_active_status(executor, eid).await?,
            Some(true)
        )),
        None => Ok(true),
    }
}

pub async fn login(
    pool: &PgPool,
    req: LoginRequest,
    user_agent: Option<&str>,
    jwt_secret: &str,
    jwt_expiry: i64,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginOutcome> {
    let user = match users::find_active_by_email(pool, &req.email).await? {
        Some(user) => user,
        None => {
            equalize_unknown_email_timing(&req.password).await;
            // Recorded against no user: the trail must answer "was this
            // address probed" even when the address matched nobody. The
            // attempted email is deliberately stored — that is exactly what
            // an investigator needs, and login failures are already public
            // knowledge to whoever typed it.
            let _ = audit_service::log_action_with_metadata(
                pool,
                None,
                None,
                "login_failed",
                "auth",
                None,
                None::<serde_json::Value>,
                Some(serde_json::json!({
                    "email": crate::core::redact::email(&req.email),
                    "reason": "unknown_email",
                    "method": "password",
                })),
                Some("Failed login attempt"),
                audit_meta,
            )
            .await;
            return Err(AppError::Unauthorized("Invalid email or password".into()));
        }
    };

    if user
        .login_locked_until
        .is_some_and(|until| until > chrono::Utc::now())
    {
        equalize_unknown_email_timing(&req.password).await;
        let _ = audit_service::log_action_with_metadata(
            pool,
            user.company_id,
            Some(user.id),
            "login_failed",
            "auth",
            Some(user.id),
            None::<serde_json::Value>,
            Some(serde_json::json!({
                "email": crate::core::redact::email(&req.email),
                "reason": "account_locked",
                "method": "password",
            })),
            Some("Failed login attempt"),
            audit_meta,
        )
        .await;
        return Err(AppError::Unauthorized("Invalid email or password".into()));
    }

    let valid = verify_password(&req.password, &user.password_hash)
        .await
        .map_err(|_| AppError::Internal("Password verification failed".into()))?;

    if !valid {
        let _ = users::record_failed_password_login(pool, user.id, 10, 15).await;
        let _ = audit_service::log_action_with_metadata(
            pool,
            user.company_id,
            Some(user.id),
            "login_failed",
            "auth",
            Some(user.id),
            None::<serde_json::Value>,
            Some(serde_json::json!({
                "email": crate::core::redact::email(&req.email),
                "reason": "invalid_password",
                "method": "password",
            })),
            Some("Failed login attempt"),
            audit_meta,
        )
        .await;
        return Err(AppError::Unauthorized("Invalid email or password".into()));
    }

    let _ = users::clear_failed_password_logins(pool, user.id).await;

    // The terminated-employee check lives in `get_active_user`, which
    // `complete_login` loads through — one gate covering every minting path
    // rather than one copy per caller.
    complete_login(
        pool, user.id, jwt_secret, jwt_expiry, user_agent, "password", audit_meta,
    )
    .await
}

/// Sign-in where the code is the whole credential: a current TOTP code or an
/// unused backup code stands in for password + second factor at once. Only
/// reachable for accounts with 2FA enabled — `verify_login_code` rejects the
/// rest — and the verified code means `complete_login` must NOT be used here:
/// it would issue a pending-MFA token and force the same code through
/// `/auth/2fa/verify`, where an already-consumed backup code can never pass.
///
/// Every rejection — unknown email, no 2FA, bad code — is the same generic
/// `Unauthorized`, so the endpoint answers only "was (email, code) valid".
pub async fn code_login(
    pool: &PgPool,
    req: CodeLoginRequest,
    user_agent: Option<&str>,
    jwt_secret: &str,
    jwt_expiry: i64,
    encryption_key: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginOutcome> {
    const INVALID: &str = "Invalid email or code";

    let reject = |user: Option<&User>, reason: &'static str| {
        let company_id = user.and_then(|u| u.company_id);
        let user_id = user.map(|u| u.id);
        audit_service::log_action_with_metadata(
            pool,
            company_id,
            user_id,
            "login_failed",
            "auth",
            user_id,
            None::<serde_json::Value>,
            Some(serde_json::json!({
                "email": crate::core::redact::email(&req.email),
                "reason": reason,
                "method": "code",
            })),
            Some("Failed login attempt"),
            audit_meta,
        )
    };

    let trimmed_code = req.code.trim();
    let is_totp_shape = totp_service::is_six_ascii_digits(trimmed_code);

    let user = match users::find_active_by_email(pool, &req.email).await? {
        Some(user) => user,
        None => {
            if !is_totp_shape {
                totp_service::equalize_backup_code_timing(trimmed_code).await;
            }
            let _ = reject(None, "unknown_email").await;
            return Err(AppError::Unauthorized(INVALID.into()));
        }
    };

    // get_active_user applies the terminated-employee gate — a portal account
    // whose employee record was deleted must not mint a session off a code.
    // Collapse any inactive/terminated rejection into the uniform INVALID error
    // so /auth/login/code never reveals whether an account exists or is deleted.
    let user = match get_active_user(pool, user.id).await {
        Ok(user) => user,
        Err(AppError::Unauthorized(_)) => {
            if !is_totp_shape {
                totp_service::equalize_backup_code_timing(trimmed_code).await;
            }
            let _ = reject(Some(&user), "inactive_or_deleted").await;
            return Err(AppError::Unauthorized(INVALID.into()));
        }
        Err(other) => return Err(other),
    };

    // Privileged/staff accounts (including any non-employee role or delegated
    // privileged group permission) may never use passwordless 1FA code sign-in,
    // even when platform 2FA enforcement is off — otherwise TOTP replaces
    // password+2FA.
    let has_non_employee_role = user.roles.iter().any(|r| r != "employee");
    if has_non_employee_role || user_requires_two_factor(pool, &user).await? {
        if !is_totp_shape {
            totp_service::equalize_backup_code_timing(trimmed_code).await;
        }
        let _ = reject(Some(&user), "code_login_blocked_for_privileged_account").await;
        return Err(AppError::Unauthorized(INVALID.into()));
    }

    if let Err(e) =
        totp_service::verify_code_login(pool, user.id, trimmed_code, encryption_key).await
    {
        return match e {
            AppError::Unauthorized(_) | AppError::TooManyRequests(_) => {
                let _ = reject(Some(&user), "invalid_code").await;
                Err(AppError::Unauthorized(INVALID.into()))
            }
            other => Err(other),
        };
    }

    // A 6-digit code matched the TOTP path; anything longer was a backup code.
    let method = if is_totp_shape { "totp" } else { "backup_code" };
    let session = issue_session(
        pool, user, jwt_secret, jwt_expiry, user_agent, method, audit_meta,
    )
    .await?;
    Ok(LoginOutcome::Session(session))
}

/// Mints a JWT + refresh token for an already-authenticated user: records
/// the login and issues tokens. Callers must have already verified the
/// user's identity (password, passkey, Google OAuth) AND, if applicable,
/// their second factor — this function does not gate on 2FA itself.
///
/// Every successful login of every kind ends here, which makes this the one
/// place a "login" audit row is written; `login_method` labels which
/// credential produced it. Best-effort: an audit failure must not strand an
/// authenticated user without their session.
pub async fn issue_session(
    pool: &PgPool,
    user: User,
    jwt_secret: &str,
    jwt_expiry: i64,
    user_agent: Option<&str>,
    login_method: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginResponseWithRefresh> {
    // The 2FA-completing path bypasses complete_login by design, so policy
    // runs here as well — after the code check, before anything is minted.
    enforce_two_factor_policy(pool, &user).await?;
    issue_session_verified(
        pool,
        user,
        jwt_secret,
        jwt_expiry,
        user_agent,
        login_method,
        audit_meta,
    )
    .await
}

async fn issue_session_verified(
    pool: &PgPool,
    user: User,
    jwt_secret: &str,
    jwt_expiry: i64,
    user_agent: Option<&str>,
    login_method: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginResponseWithRefresh> {
    users::update_last_login(pool, user.id).await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        user.company_id,
        Some(user.id),
        "login",
        "auth",
        Some(user.id),
        None::<serde_json::Value>,
        Some(serde_json::json!({ "method": login_method })),
        Some("Login succeeded"),
        audit_meta,
    )
    .await;

    let ip_address = audit_meta.and_then(|m| m.ip_address.as_deref());
    let (session_id, refresh_token) =
        session_service::create_session(pool, user.id, user_agent, ip_address).await?;
    let token = create_token(
        user.id,
        &user.email,
        &user.roles,
        user.company_id,
        user.employee_id,
        session_id,
        jwt_secret,
        jwt_expiry,
    )?;

    let user_response = build_user_response(pool, user).await?;
    Ok(LoginResponseWithRefresh {
        token,
        refresh_token,
        user: user_response,
    })
}

/// Build `UserResponse` including active-company `user_groups` grants (with
/// platform-only and restricted-role payroll caps filtered out identically to
/// `AuthUser`).
pub async fn build_user_response(pool: &PgPool, user: User) -> AppResult<UserResponse> {
    let user_id = user.id;
    let group_permissions = match user.company_id {
        Some(company_id) => {
            let keys = user_groups::effective_permissions(pool, user_id, company_id).await?;
            crate::core::permission::filter_group_permissions_for_roles(&user.roles, &keys)
        }
        None => Vec::new(),
    };
    let two_factor_enabled = totp_service::is_enabled(pool, user_id).await?;
    Ok(
        UserResponse::with_group_permissions(user, &group_permissions)
            .with_two_factor(two_factor_enabled),
    )
}

/// Single chokepoint for finishing any primary-auth flow (password, passkey,
/// Google OAuth). If the account has TOTP 2FA enabled, no JWT is issued yet
/// — a short-lived MFA-pending token is returned instead, and the caller
/// must complete `/auth/2fa/verify` to get a real session. Every login path
/// MUST route through this function; bypassing it defeats 2FA entirely.
pub async fn complete_login(
    pool: &PgPool,
    user_id: Uuid,
    jwt_secret: &str,
    jwt_expiry: i64,
    user_agent: Option<&str>,
    login_method: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginOutcome> {
    let user = get_active_user(pool, user_id).await?;

    // Enforcement runs BEFORE the MFA branch: a privileged user with no
    // enrolment has no second factor to complete and must be stopped here.
    enforce_two_factor_policy(pool, &user).await?;

    if totp_service::is_enabled(pool, user.id).await? {
        let (mfa_token, jti) = create_mfa_pending_token(user.id, jwt_secret)?;
        let expires_at = chrono::Utc::now() + chrono::Duration::minutes(MFA_PENDING_EXPIRY_MINUTES);
        mfa_challenges::insert(pool, jti, user.id, expires_at).await?;
        return Ok(LoginOutcome::MfaRequired { mfa_token });
    }

    let session = issue_session_verified(
        pool,
        user,
        jwt_secret,
        jwt_expiry,
        user_agent,
        login_method,
        audit_meta,
    )
    .await?;
    Ok(LoginOutcome::Session(session))
}

/// Verify a refresh token, rotate it, and mint a fresh JWT. Returns the new JWT, the
/// new raw refresh token (for the cookie), and the user.
pub async fn refresh_session(
    pool: &PgPool,
    raw_token: &str,
    jwt_secret: &str,
    jwt_expiry: i64,
    ip_address: Option<&str>,
) -> AppResult<LoginResponseWithRefresh> {
    // The retire, the checks and the successor share one transaction. As three
    // autocommit statements, two concurrent refreshes both passed the read and
    // both inserted, leaving a second live credential on the session that
    // `/auth/sessions` can neither show nor revoke.
    let mut tx = pool.begin().await?;

    let Some(token) = session_service::consume_for_rotation(&mut tx, raw_token).await? else {
        // Nothing was written; roll back before classifying, because the
        // classification may itself need to revoke the family.
        tx.rollback().await?;
        return Err(session_service::classify_rotation_miss(pool, raw_token).await);
    };

    let Some(mut user) = users::get_active_by_id(&mut *tx, token.user_id).await? else {
        user_sessions::revoke(&mut *tx, token.user_id, token.session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, token.session_id).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized("User not found or inactive".into()));
    };

    if !user_sessions::is_active(&mut *tx, user.id, token.session_id).await? {
        user_sessions::revoke(&mut *tx, user.id, token.session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, token.session_id).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized(
            "Session has expired or was revoked".into(),
        ));
    }

    if let Some(cid) = user.company_id
        && !user_companies::user_has_company(&mut *tx, user.id, cid).await?
    {
        if let Some(fallback_cid) =
            user_companies::first_company_for_user(&mut *tx, user.id).await?
        {
            users::update_active_company(&mut *tx, user.id, fallback_cid).await?;
            user.company_id = Some(fallback_cid);
        } else if user.roles.iter().any(|r| r == "super_admin") {
            users::clear_active_company(&mut *tx, user.id).await?;
            user.company_id = None;
        } else {
            user_sessions::revoke(&mut *tx, user.id, token.session_id).await?;
            refresh_tokens::revoke_for_session(&mut *tx, token.session_id).await?;
            tx.commit().await?;
            return Err(AppError::Unauthorized(
                "Session company access has been revoked".into(),
            ));
        }
    }

    // Checked inline rather than via `get_active_user` so a terminated employee
    // loses the entire token family, not just the one token they presented —
    // the old code revoked that single token and left the rest of the family
    // able to keep refreshing.
    if !linked_employee_active(&mut *tx, user.employee_id).await? {
        user_sessions::revoke(&mut *tx, user.id, token.session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, token.session_id).await?;
        // Committed, not rolled back: the revocation is the point of this path.
        tx.commit().await?;
        return Err(AppError::Unauthorized(EMPLOYEE_DELETED_MSG.into()));
    }

    if let Err(err) = enforce_two_factor_policy_with(&mut tx, &user).await {
        user_sessions::revoke(&mut *tx, user.id, token.session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, token.session_id).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized(err.client_response().1));
    }

    let new_refresh =
        session_service::issue_rotated(&mut tx, user.id, token.session_id, ip_address).await?;
    tx.commit().await?;

    let jwt = create_token(
        user.id,
        &user.email,
        &user.roles,
        user.company_id,
        user.employee_id,
        token.session_id,
        jwt_secret,
        jwt_expiry,
    )?;

    let user_response = build_user_response(pool, user).await?;
    Ok(LoginResponseWithRefresh {
        token: jwt,
        refresh_token: new_refresh,
        user: user_response,
    })
}

/// Fetch a user by id. A missing row is a server inconsistency (the caller is already
/// authenticated), surfaced as a 500 to match the previous `fetch_one` behavior.
pub async fn get_user_by_id(pool: &PgPool, user_id: Uuid) -> AppResult<User> {
    users::get_by_id(pool, user_id)
        .await?
        .ok_or_else(|| AppError::Internal("User not found".into()))
}

/// Fetch a user who is allowed to *hold a session*: the account must be active
/// and, if it is a portal account, its linked employee must still be active too.
///
/// The employee gate lives in the loader rather than in `complete_login`
/// because `complete_login` is not the only minter. `handlers/totp.rs`
/// completes the second half of a 2FA login by calling this function and
/// `issue_session` directly, so a gate one level up would still let a
/// terminated employee holding a valid `mfa_token` mint a full session.
/// Password, passkey and Google all reach it through `complete_login`;
/// `refresh_session` keeps its own copy inside its transaction so it can revoke
/// the whole token family rather than merely refuse.
///
/// Deliberately keyed on `employees.is_active` and not on the employment
/// window: a resigned employee still needs to collect their final payslip and
/// EA form, so locking out on `date_resigned` is a product decision, not a
/// security fix.
pub async fn get_active_user(pool: &PgPool, user_id: Uuid) -> AppResult<User> {
    let user = users::get_active_by_id(pool, user_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("User not found or inactive".into()))?;

    if !linked_employee_active(pool, user.employee_id).await? {
        return Err(AppError::Unauthorized(EMPLOYEE_DELETED_MSG.into()));
    }

    Ok(user)
}

pub async fn change_password(
    pool: &PgPool,
    user_id: Uuid,
    current_password: &str,
    new_password: &str,
    totp_code: Option<&str>,
    totp_encryption_key: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    change_password_for_session(
        pool,
        user_id,
        None,
        current_password,
        new_password,
        totp_code,
        totp_encryption_key,
        audit_meta,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn change_password_for_session(
    pool: &PgPool,
    user_id: Uuid,
    current_session_id: Option<Uuid>,
    current_password: &str,
    new_password: &str,
    totp_code: Option<&str>,
    totp_encryption_key: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let user = verify_user_password_with_action(
        pool,
        user_id,
        current_session_id,
        current_password,
        "password_change_failed",
        "Password change rejected",
        audit_meta,
    )
    .await?;

    totp_service::verify_step_up_if_enabled(
        pool,
        user_id,
        totp_code,
        totp_encryption_key,
        audit_meta,
    )
    .await?;

    validate_password_strength(new_password)?;
    if current_password == new_password {
        return Err(AppError::BadRequest(
            "New password must differ from current password".into(),
        ));
    }

    let new_hash = hash_password(new_password).await?;

    let mut tx = pool.begin().await?;
    users::update_password(&mut *tx, user_id, &new_hash).await?;
    // Changing the password must end every existing session, otherwise a stolen
    // refresh cookie outlives the change: refresh rotates it and `touch` keeps
    // extending the 30-day window, so the thief never loses access.
    user_sessions::revoke_all_for_user(&mut *tx, user_id).await?;
    refresh_tokens::revoke_all_for_user(&mut *tx, user_id).await?;
    mfa_challenges::revoke_for_user(&mut *tx, user_id).await?;
    crate::repositories::push_subscriptions::revoke_all_for_user(&mut *tx, user_id).await?;
    // In the same transaction as the change: a credential rotation and its
    // trail must stand or fall together (same rule as the break-glass reset).
    audit_service::log_action_with_metadata(
        &mut *tx,
        user.company_id,
        Some(user_id),
        "password_changed",
        "auth",
        Some(user_id),
        None::<serde_json::Value>,
        Some(serde_json::json!({ "sessions_revoked": true })),
        Some("Password changed; all sessions revoked"),
        audit_meta,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Roles whose holders can move tenant money, approve requests, or view/export
/// employee PII. Matches every role holding at least one permission in
/// [`TWO_FACTOR_REQUIRED_GROUP_PERMS`] so role grants and group grants cannot drift.
pub const TWO_FACTOR_REQUIRED_ROLES: &[&str] = &[
    "super_admin",
    "admin",
    "manager",
    "payroll_admin",
    "hr_manager",
    "finance",
    "exec",
];

pub(crate) const TWO_FACTOR_REQUIRED_GROUP_PERMS: &[&str] = &[
    "view_payroll",
    "manage_payroll_draft",
    "submit_payroll",
    "approve_payroll",
    "mark_payroll_paid",
    "view_employees",
    "manage_employees",
    "import_employees",
    "view_salary_history",
    "view_approvals",
    "manage_approvals",
    "view_reports",
    "view_statutory_exports",
    "view_documents",
    "manage_documents",
    "view_email_logs",
    "manage_email_templates",
    "send_letters",
    "manage_company_settings",
    "manage_attendance",
    "manage_attendance_networks",
    "manage_kiosks",
    "set_company_attendance_method",
    "manage_work_schedules",
    "manage_geofence",
    "view_user_directory",
    "view_audit_log",
];

pub const ENFORCE_2FA_KEY: &str = "enforce_2fa";
pub const ENFORCE_2FA_GRACE_UNTIL_KEY: &str = "enforce_2fa_grace_until";

/// Whether platform 2FA enforcement is active AND any grace period has expired.
pub(crate) async fn is_hard_2fa_enforced(conn: &mut sqlx::PgConnection) -> AppResult<bool> {
    let settings: std::collections::HashMap<String, String> =
        platform_settings::get_values_for_keys(
            &mut *conn,
            &[ENFORCE_2FA_KEY, ENFORCE_2FA_GRACE_UNTIL_KEY],
        )
        .await?
        .into_iter()
        .collect();
    if settings.get(ENFORCE_2FA_KEY).map(String::as_str) != Some("true") {
        return Ok(false);
    }
    let grace = settings.get(ENFORCE_2FA_GRACE_UNTIL_KEY).cloned();
    if let Some(until) = parse_grace(grace)
        && chrono::Utc::now().date_naive() <= until
    {
        return Ok(false);
    }
    Ok(true)
}

async fn user_requires_two_factor<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    user: &User,
) -> AppResult<bool> {
    if user
        .roles
        .iter()
        .any(|r| TWO_FACTOR_REQUIRED_ROLES.contains(&r.as_str()))
    {
        return Ok(true);
    }

    let perms: Vec<String> = TWO_FACTOR_REQUIRED_GROUP_PERMS
        .iter()
        .map(|s| s.to_string())
        .collect();
    user_groups::user_has_any_active_permission(executor, user.id, &perms).await
}

/// Prevent disabling 2FA when platform 2FA enforcement is active for the user's
/// roles or delegated group capabilities.
pub async fn require_two_factor_not_enforced(pool: &PgPool, user: &User) -> AppResult<()> {
    let enabled = platform_settings_value(pool, ENFORCE_2FA_KEY)
        .await?
        .as_deref()
        == Some("true");
    if !enabled {
        return Ok(());
    }
    if user_requires_two_factor(pool, user).await? {
        return Err(AppError::Forbidden(
            "Two-factor authentication cannot be disabled while platform 2FA enforcement applies to your account".into(),
        ));
    }
    Ok(())
}

/// The enforcement check shared by every session-minting path.
///
/// Semantics: with `enforce_2fa` unset/false nothing changes — TOTP stays
/// opt-in exactly as today. Once enabled, a privileged role without an
/// enabled enrolment is refused at login with an actionable message, unless
/// `enforce_2fa_grace_until` (ISO date) names a day in the future: during the
/// grace window the login proceeds but every refusal-to-be is audit-warned,
/// so the operator can see who will be locked out on cutover. Enrollment
/// itself requires a session, so a hard cut without grace would lock out the
/// very people needed to fix it.
pub(crate) async fn enforce_two_factor_policy(pool: &PgPool, user: &User) -> AppResult<()> {
    let mut conn = pool.acquire().await?;
    enforce_two_factor_policy_with(&mut conn, user).await
}

pub(crate) async fn enforce_two_factor_policy_with(
    conn: &mut sqlx::PgConnection,
    user: &User,
) -> AppResult<()> {
    if !user_requires_two_factor(&mut *conn, user).await? {
        return Ok(());
    }

    let settings: std::collections::HashMap<String, String> =
        platform_settings::get_values_for_keys(
            &mut *conn,
            &[ENFORCE_2FA_KEY, ENFORCE_2FA_GRACE_UNTIL_KEY],
        )
        .await?
        .into_iter()
        .collect();

    if settings.get(ENFORCE_2FA_KEY).map(String::as_str) != Some("true") {
        return Ok(());
    }

    if totp_service::is_enabled(&mut *conn, user.id).await? {
        return Ok(());
    }

    let grace = settings.get(ENFORCE_2FA_GRACE_UNTIL_KEY).cloned();
    if let Some(until) = parse_grace(grace) {
        let now_utc_date = chrono::Utc::now().date_naive();
        if now_utc_date <= until {
            let _ = crate::services::audit_service::log_action_with_metadata(
                &mut *conn,
                user.company_id,
                Some(user.id),
                "two_factor_overdue",
                "auth",
                Some(user.id),
                None::<serde_json::Value>,
                Some(serde_json::json!({ "grace_until": until.to_string() })),
                Some("Privileged account signed in without required 2FA during the grace window"),
                None,
            )
            .await;
            return Ok(());
        }
    }

    Err(AppError::Validation(format!(
        "Two-factor authentication is required for your role ({}) and no second factor is enrolled. Enrol via 2FA settings; the grace window (if any) has passed.",
        user.roles.join(", ")
    )))
}

/// Current enforcement policy plus the privileged accounts it would refuse —
/// the admin visibility half of plan item 36.
pub async fn get_two_factor_policy(
    pool: &PgPool,
) -> AppResult<crate::models::totp::TwoFactorPolicyResponse> {
    let enforce = platform_settings_value(pool, ENFORCE_2FA_KEY)
        .await?
        .as_deref()
        == Some("true");
    let grace_until =
        parse_grace(platform_settings_value(pool, ENFORCE_2FA_GRACE_UNTIL_KEY).await?);

    let required_roles: Vec<String> = TWO_FACTOR_REQUIRED_ROLES
        .iter()
        .map(|s| s.to_string())
        .collect();
    let required_perms: Vec<String> = TWO_FACTOR_REQUIRED_GROUP_PERMS
        .iter()
        .map(|s| s.to_string())
        .collect();
    let non_compliant =
        users::list_two_factor_non_compliant_emails(pool, &required_roles, &required_perms).await?;

    Ok(crate::models::totp::TwoFactorPolicyResponse {
        enforce,
        grace_until,
        non_compliant,
    })
}

/// Write the enforcement policy. Guardrails mirror `enforce_two_factor_policy`
/// semantics: a past date is meaningless, and a hard cut (`grace_until: null`)
/// is refused while any active privileged account still lacks an enrolment —
/// enrolment itself needs a session, so that cut would lock out exactly the
/// people needed to undo it.
pub async fn set_two_factor_policy(
    pool: &PgPool,
    req: crate::models::totp::TwoFactorPolicyRequest,
    actor: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<crate::models::totp::TwoFactorPolicyResponse> {
    if req.enforce
        && let Some(until) = req.grace_until
        && until < chrono::Utc::now().date_naive()
    {
        return Err(AppError::Validation(
            "grace_until must be today or a future date".into(),
        ));
    }

    let effective_grace = if req.enforce { req.grace_until } else { None };
    let status = get_two_factor_policy(pool).await?;
    if req.enforce && effective_grace.is_none() && !status.non_compliant.is_empty() {
        return Err(AppError::Validation(format!(
            "Cannot enable enforcement without a grace window: {} privileged account(s) still lack an enrolment ({})",
            status.non_compliant.len(),
            status.non_compliant.join(", ")
        )));
    }

    let mut tx = pool.begin().await?;
    crate::repositories::platform_settings::set_value(
        &mut *tx,
        ENFORCE_2FA_KEY,
        if req.enforce { "true" } else { "false" },
        Some(actor),
    )
    .await?;
    match effective_grace {
        Some(until) => {
            crate::repositories::platform_settings::set_value(
                &mut *tx,
                ENFORCE_2FA_GRACE_UNTIL_KEY,
                &until.to_string(),
                Some(actor),
            )
            .await?;
        }
        None => {
            crate::repositories::platform_settings::delete_key(
                &mut *tx,
                ENFORCE_2FA_GRACE_UNTIL_KEY,
            )
            .await?;
        }
    }

    audit_service::log_action_with_metadata(
        &mut *tx,
        None,
        Some(actor),
        "two_factor_policy_updated",
        "platform_setting",
        None,
        Some(serde_json::json!({
            "enforce": status.enforce,
            "grace_until": status.grace_until.map(|d| d.to_string()),
        })),
        Some(serde_json::json!({
            "enforce": req.enforce,
            "grace_until": effective_grace.map(|d| d.to_string()),
        })),
        Some("Platform 2FA enforcement policy changed"),
        audit_meta,
    )
    .await?;
    tx.commit().await?;

    get_two_factor_policy(pool).await
}

async fn platform_settings_value(pool: &PgPool, key: &str) -> AppResult<Option<String>> {
    crate::repositories::platform_settings::get_value(pool, key).await
}

fn parse_grace(raw: Option<String>) -> Option<chrono::NaiveDate> {
    raw.as_deref()
        .and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::permission::{ALL_ROLES, role_permissions};

    #[test]
    fn two_factor_required_roles_cover_every_role_with_sensitive_permissions() {
        for &role in ALL_ROLES {
            let has_sensitive_perm = role_permissions(role)
                .iter()
                .any(|p| TWO_FACTOR_REQUIRED_GROUP_PERMS.contains(&p.as_str()));
            if has_sensitive_perm {
                assert!(
                    TWO_FACTOR_REQUIRED_ROLES.contains(&role),
                    "role {role} holds sensitive permissions and must be in TWO_FACTOR_REQUIRED_ROLES"
                );
            }
        }
        assert!(TWO_FACTOR_REQUIRED_ROLES.contains(&"hr_manager"));
        assert!(TWO_FACTOR_REQUIRED_ROLES.contains(&"exec"));
        assert!(!TWO_FACTOR_REQUIRED_ROLES.contains(&"employee"));
    }
}
