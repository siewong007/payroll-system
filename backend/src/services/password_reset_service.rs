use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::core::crypto::sha256_hex;
use crate::core::error::{AppError, AppResult};
use crate::models::audit::AuditRequestMeta;
use crate::repositories::{
    mfa_challenges, password_reset_requests, refresh_tokens, user_sessions, users,
};
use crate::services::audit_service;

const RESET_TOKEN_HOURS: i64 = 1;

/// User requests a password reset. Generates a token immediately (no admin approval).
/// Returns Some((user_email, user_full_name, raw_token)) if the email exists, None otherwise.
pub async fn request_reset(
    pool: &PgPool,
    email: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<Option<(String, String, String)>> {
    // Find user by email
    let Some(contact) = users::find_active_contact_by_email(pool, email).await? else {
        return Ok(None);
    };

    let mut tx = pool.begin().await?;
    let locked = users::lock_for_update(&mut *tx, &[contact.id]).await?;
    let Some(user) = locked.into_iter().next() else {
        return Ok(None);
    };

    // Expire any existing pending/approved requests for this user atomically.
    password_reset_requests::expire_pending_for_user(&mut *tx, contact.id).await?;

    let (raw_token, token_hash, expires_at) = mint_reset_token();
    password_reset_requests::insert_approved(&mut *tx, contact.id, &token_hash, expires_at).await?;
    tx.commit().await?;

    // The request is an unauthenticated probe of a known address — exactly the
    // signal an incident review needs. Recorded against the user (company scope
    // resolved separately) but never surfaced to the requester.
    let company_id = user.company_id;
    let _ = audit_service::log_action_with_metadata(
        pool,
        company_id,
        Some(contact.id),
        "password_reset_requested",
        "auth",
        Some(contact.id),
        None::<serde_json::Value>,
        Some(serde_json::json!({
            "email": crate::core::redact::email(&contact.email),
            "expires_at": crate::core::datetime::format_rfc3339(expires_at),
        })),
        Some("Password reset requested"),
        audit_meta,
    )
    .await;

    Ok(Some((contact.email, contact.full_name, raw_token)))
}

/// Validates a reset token and returns the user_id.
pub async fn validate_reset_token(pool: &PgPool, raw_token: &str) -> AppResult<Uuid> {
    let token_hash = sha256_hex(raw_token.as_bytes());

    password_reset_requests::find_user_id_by_valid_token(pool, &token_hash)
        .await?
        .ok_or_else(|| AppError::BadRequest("Invalid or expired reset link".into()))
}

/// Resets the user's password using a valid reset token.
pub async fn reset_password(
    pool: &PgPool,
    raw_token: &str,
    new_password: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    super::auth_service::validate_password_strength(new_password)?;

    let token_hash = sha256_hex(raw_token.as_bytes());

    // Pre-check before spending bcrypt CPU, then claim atomically in the transaction.
    let _ = password_reset_requests::find_by_valid_token(pool, &token_hash)
        .await?
        .ok_or_else(|| AppError::BadRequest("Invalid or expired reset link".into()))?;

    let password_hash = super::auth_service::hash_password(new_password).await?;

    // Update password, atomically consume the request, and revoke active sessions.
    // user_sessions must be revoked too: `AuthUser` admits a bearer token while
    // its session row is unrevoked, so revoking only refresh_tokens would leave
    // a stolen access JWT usable until it expires.
    let mut tx = pool.begin().await?;
    let request = password_reset_requests::consume_valid_token(&mut *tx, &token_hash)
        .await?
        .ok_or_else(|| AppError::BadRequest("Invalid or expired reset link".into()))?;
    users::set_password(&mut *tx, request.user_id, &password_hash).await?;
    user_sessions::revoke_all_for_user(&mut *tx, request.user_id).await?;
    refresh_tokens::revoke_all_for_user(&mut *tx, request.user_id).await?;
    mfa_challenges::revoke_for_user(&mut *tx, request.user_id).await?;
    crate::repositories::push_subscriptions::revoke_all_for_user(&mut *tx, request.user_id).await?;

    // Same-transaction audit, same rule as change_password and the break-glass
    // reset: a completed credential rotation carries its own evidence.
    let company_id = users::get_by_id(&mut *tx, request.user_id)
        .await?
        .and_then(|u| u.company_id);
    audit_service::log_action_with_metadata(
        &mut *tx,
        company_id,
        Some(request.user_id),
        "password_reset_completed",
        "auth",
        Some(request.user_id),
        None::<serde_json::Value>,
        Some(serde_json::json!({ "sessions_revoked": true })),
        Some("Password reset via email link; all sessions revoked"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    crate::core::notification_hub::NotificationHub::global().publish_revoke_user(request.user_id);

    Ok(())
}

fn mint_reset_token() -> (String, String, time::OffsetDateTime) {
    let raw_token = format!("rst_{}_{}", Uuid::new_v4(), Uuid::new_v4());
    let token_hash = sha256_hex(raw_token.as_bytes());
    let expires_at = OffsetDateTime::now_utc() + Duration::hours(RESET_TOKEN_HOURS);
    (raw_token, token_hash, expires_at)
}

/// Frontend URL used in forgot-password emails and the admin-generated link.
/// The token lives in the URL hash so it is not sent to the API as a query
/// string (and is therefore less likely to land in access logs).
pub fn reset_link_url(frontend_url: &str, raw_token: &str) -> String {
    format!(
        "{}/reset-password#token={}",
        frontend_url.trim().trim_end_matches('/'),
        raw_token
    )
}

/// A one-hour reset link minted by a super_admin for a specific active user.
/// The raw token is returned once to the caller so they can deliver it out of
/// band; it is never written to the audit log or to application logs.
pub struct AdminResetLink {
    pub reset_url: String,
    pub expires_at: time::OffsetDateTime,
}

impl std::fmt::Debug for AdminResetLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminResetLink")
            .field("reset_url", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

pub async fn generate_admin_reset_link(
    pool: &PgPool,
    target_user_id: Uuid,
    actor_id: Uuid,
    frontend_url: &str,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<AdminResetLink> {
    let Some(user) = users::get_active_by_id(pool, target_user_id).await? else {
        return Err(AppError::NotFound("User not found".into()));
    };

    let mut tx = pool.begin().await?;
    let locked = users::lock_for_update(&mut *tx, &[user.id]).await?;
    let Some(locked_user) = locked.into_iter().next() else {
        return Err(AppError::NotFound("User not found".into()));
    };
    if locked_user.is_active != Some(true) {
        return Err(AppError::NotFound("User not found".into()));
    }

    password_reset_requests::expire_pending_for_user(&mut *tx, locked_user.id).await?;
    let (raw_token, token_hash, expires_at) = mint_reset_token();
    password_reset_requests::insert_approved(&mut *tx, locked_user.id, &token_hash, expires_at)
        .await?;

    // Actor is the administrator; entity is the target account. The redacted
    // email and expiry are enough for an incident review — never the token.
    audit_service::log_action_with_metadata(
        &mut *tx,
        locked_user.company_id,
        Some(actor_id),
        "password_reset_link_generated",
        "auth",
        Some(locked_user.id),
        None::<serde_json::Value>,
        Some(serde_json::json!({
            "email": crate::core::redact::email(&locked_user.email),
            "expires_at": crate::core::datetime::format_rfc3339(expires_at),
        })),
        Some("Administrator generated a password reset link"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;

    Ok(AdminResetLink {
        reset_url: reset_link_url(frontend_url, &raw_token),
        expires_at,
    })
}
