use sqlx::{Executor, PgPool, Postgres};
use uuid::Uuid;

use super::password::{EMPLOYEE_DELETED_MSG, equalize_unknown_email_timing, verify_password};
use super::two_factor_policy::{
    enforce_two_factor_policy, enforce_two_factor_policy_with, user_requires_two_factor,
};
use crate::core::auth::{MFA_PENDING_EXPIRY_MINUTES, create_mfa_pending_token, create_token};
use crate::core::error::{AppError, AppResult};
use crate::models::audit::AuditRequestMeta;
use crate::models::session::{LoginOutcome, LoginResponseWithRefresh};
use crate::models::user::{CodeLoginRequest, LoginRequest, User, UserResponse};
use crate::repositories::{
    employees, mfa_challenges, refresh_tokens, user_companies, user_groups, user_sessions, users,
};
use crate::services::{audit_service, session_service, totp_service};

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

    let reservation = users::reserve_password_login_attempt(pool, user.id, 10, 15).await?;
    if matches!(reservation, users::AttemptReservation::Locked) {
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
    // rather than one copy per caller. Passing `user.password_hash` closes the
    // TOCTOU window if the password is reset mid-login.
    complete_login_with_expected_hash(
        pool,
        user.id,
        Some(&user.password_hash),
        jwt_secret,
        jwt_expiry,
        user_agent,
        "password",
        audit_meta,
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
    issue_session_verified(
        pool,
        user,
        None,
        jwt_secret,
        jwt_expiry,
        user_agent,
        login_method,
        audit_meta,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn issue_session_verified(
    pool: &PgPool,
    user: User,
    expected_password_hash: Option<&str>,
    jwt_secret: &str,
    jwt_expiry: i64,
    user_agent: Option<&str>,
    login_method: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginResponseWithRefresh> {
    let ip_address = audit_meta.and_then(|m| m.ip_address.as_deref());
    let mut tx = pool.begin().await?;

    // Lock the user row `FOR UPDATE` and re-verify active/unarchived status,
    // linked employee active status, password hash currency, and 2FA policy inside
    // the exact transaction that creates the session + refresh token.
    let locked_user = users::lock_active_by_id(&mut *tx, user.id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("User not found or inactive".into()))?;

    if !linked_employee_active(&mut *tx, locked_user.employee_id).await? {
        return Err(AppError::Unauthorized(EMPLOYEE_DELETED_MSG.into()));
    }

    if let Some(expected_hash) = expected_password_hash
        && locked_user.password_hash != expected_hash
    {
        return Err(AppError::Unauthorized(
            "Credentials changed during sign-in; please sign in again".into(),
        ));
    }

    enforce_two_factor_policy_with(&mut tx, &locked_user).await?;

    users::update_last_login(&mut *tx, locked_user.id).await?;

    let (session_id, refresh_token) =
        session_service::create_session_in_tx(&mut tx, locked_user.id, user_agent, ip_address)
            .await?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        locked_user.company_id,
        Some(locked_user.id),
        "login",
        "auth",
        Some(locked_user.id),
        None::<serde_json::Value>,
        Some(serde_json::json!({ "method": login_method })),
        Some("Login succeeded"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;

    let token = create_token(
        locked_user.id,
        &locked_user.email,
        &locked_user.roles,
        locked_user.company_id,
        locked_user.employee_id,
        session_id,
        jwt_secret,
        jwt_expiry,
    )?;

    let user_response = build_user_response(pool, locked_user).await?;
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
    complete_login_with_expected_hash(
        pool,
        user_id,
        None,
        jwt_secret,
        jwt_expiry,
        user_agent,
        login_method,
        audit_meta,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn complete_login_with_expected_hash(
    pool: &PgPool,
    user_id: Uuid,
    expected_password_hash: Option<&str>,
    jwt_secret: &str,
    jwt_expiry: i64,
    user_agent: Option<&str>,
    login_method: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LoginOutcome> {
    let user = get_active_user(pool, user_id).await?;
    if let Some(expected_hash) = expected_password_hash
        && user.password_hash != expected_hash
    {
        return Err(AppError::Unauthorized(
            "Credentials changed during sign-in; please sign in again".into(),
        ));
    }

    // Enforcement runs BEFORE the MFA branch: a privileged user with no
    // enrolment has no second factor to complete and must be stopped here.
    enforce_two_factor_policy(pool, &user).await?;

    if totp_service::is_enabled(pool, user.id).await? {
        let (mfa_token, jti) = create_mfa_pending_token(user.id, jwt_secret)?;
        let expires_at =
            time::OffsetDateTime::now_utc() + time::Duration::minutes(MFA_PENDING_EXPIRY_MINUTES);
        mfa_challenges::insert(pool, jti, user.id, expires_at).await?;
        return Ok(LoginOutcome::MfaRequired { mfa_token });
    }

    let session = issue_session_verified(
        pool,
        user,
        expected_password_hash,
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
    // Resolve the owner read-only first so the transaction can acquire row locks in
    // canonical revocation order (`users FOR UPDATE -> user_sessions FOR UPDATE ->
    // refresh_tokens::consume_active`) and never deadlock against password resets,
    // account archival, or session revocations.
    let Some((user_id, session_id)) = session_service::find_active_owner(pool, raw_token).await?
    else {
        return Err(session_service::classify_rotation_miss(pool, raw_token).await);
    };

    let mut tx = pool.begin().await?;

    let locked = users::lock_by_id(&mut *tx, user_id).await?;
    let session_active = user_sessions::lock_by_id(&mut *tx, user_id, session_id).await?;

    let Some(locked) = locked.filter(|l| l.is_eligible) else {
        user_sessions::revoke(&mut *tx, user_id, session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, session_id).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized("User not found or inactive".into()));
    };
    let mut user = locked.user;

    if !matches!(session_active, Some(true)) {
        user_sessions::revoke(&mut *tx, user.id, session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, session_id).await?;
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
            user_sessions::revoke(&mut *tx, user.id, session_id).await?;
            refresh_tokens::revoke_for_session(&mut *tx, session_id).await?;
            tx.commit().await?;
            return Err(AppError::Unauthorized(
                "Session company access has been revoked".into(),
            ));
        }
    }

    // Checked inline rather than via `get_active_user` so a terminated employee
    // loses the entire token family, not just the one token they presented.
    if !linked_employee_active(&mut *tx, user.employee_id).await? {
        user_sessions::revoke(&mut *tx, user.id, session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, session_id).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized(EMPLOYEE_DELETED_MSG.into()));
    }

    if let Err(err) = enforce_two_factor_policy_with(&mut tx, &user).await {
        user_sessions::revoke(&mut *tx, user.id, session_id).await?;
        refresh_tokens::revoke_for_session(&mut *tx, session_id).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized(err.client_response().1));
    }

    let Some(token) = session_service::consume_for_rotation(&mut tx, raw_token).await? else {
        tx.rollback().await?;
        return Err(session_service::classify_rotation_miss(pool, raw_token).await);
    };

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
