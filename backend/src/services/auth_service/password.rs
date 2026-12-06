use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::user::User;
use crate::repositories::{mfa_challenges, refresh_tokens, user_sessions, users};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::{session_service, totp_service};

pub(super) const EMPLOYEE_DELETED_MSG: &str =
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
    let (user, reservation) = users::reserve_step_up_password_attempt(
        pool,
        user_id,
        MAX_STEP_UP_PASSWORD_ATTEMPTS,
        STEP_UP_LOCK_MINUTES,
    )
    .await?;

    let attempts = match reservation {
        users::AttemptReservation::Locked => {
            return Err(AppError::TooManyRequests(
                "Too many failed password confirmations. Please wait 15 minutes and try again."
                    .into(),
            ));
        }
        users::AttemptReservation::Reserved { attempts } => attempts,
    };

    let valid = verify_password(password, &user.password_hash)
        .await
        .unwrap_or(false);
    if !valid {
        if attempts >= REVOKE_ALL_STEP_UP_ATTEMPTS {
            if let Ok(mut tx) = pool.begin().await {
                let _ = user_sessions::revoke_all_for_user(&mut *tx, user_id).await;
                let _ = refresh_tokens::revoke_all_for_user(&mut *tx, user_id).await;
                let _ = mfa_challenges::revoke_for_user(&mut *tx, user_id).await;
                let _ =
                    crate::repositories::push_subscriptions::revoke_all_for_user(&mut *tx, user_id)
                        .await;
                let _ = tx.commit().await;
                crate::core::notification_hub::NotificationHub::global()
                    .publish_revoke_user(user_id);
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

    let _ = users::clear_failed_step_up_passwords(pool, user_id).await;
    Ok(user)
}

pub async fn verify_password(password: &str, hash: &str) -> Result<bool, bcrypt::BcryptError> {
    if password.len() > 72 {
        return Ok(false);
    }
    let password = password.to_string();
    let hash = hash.to_string();
    match tokio::task::spawn_blocking(move || bcrypt::verify(&password, &hash)).await {
        Ok(res) => res,
        Err(_) => Ok(false),
    }
}

pub(super) async fn equalize_unknown_email_timing(password: &str) {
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
    crate::core::notification_hub::NotificationHub::global().publish_revoke_user(user_id);
    Ok(())
}
