//! Data access for persistent per-device user sessions.

use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::session::UserSession;

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    user_id: Uuid,
    user_agent: Option<&str>,
    ip_address: Option<&str>,
    expires_at: OffsetDateTime,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO user_sessions (id, user_id, user_agent, ip_address, expires_at) VALUES ($1, $2, $3, $4::inet, $5)",
    )
    .bind(id)
    .bind(user_id)
    .bind(user_agent)
    .bind(ip_address)
    .bind(expires_at)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn is_active(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    session_id: Uuid,
) -> AppResult<bool> {
    let found = sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM user_sessions WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > NOW() AND created_at > NOW() - INTERVAL '30 days'",
    ).bind(session_id).bind(user_id).fetch_optional(executor).await?;
    Ok(found.is_some())
}

/// Lock a `user_sessions` row `FOR UPDATE` and report whether it is active
/// (unrevoked, unexpired, within the 30-day hard cap).
pub async fn lock_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    session_id: Uuid,
) -> AppResult<Option<bool>> {
    let active = sqlx::query_scalar!(
        r#"SELECT (revoked_at IS NULL AND expires_at > NOW() AND created_at > NOW() - INTERVAL '30 days') AS "active!"
           FROM user_sessions
           WHERE id = $1 AND user_id = $2
           FOR UPDATE"#,
        session_id,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(active)
}

/// Lock an active `user_sessions` row `FOR UPDATE`.
#[allow(dead_code)]
pub async fn lock_active(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    session_id: Uuid,
) -> AppResult<Option<OffsetDateTime>> {
    let expires_at = sqlx::query_scalar!(
        r#"SELECT expires_at
           FROM user_sessions
           WHERE id = $1 AND user_id = $2
             AND revoked_at IS NULL
             AND expires_at > NOW()
             AND created_at > NOW() - INTERVAL '30 days'
           FOR UPDATE"#,
        session_id,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(expires_at)
}

pub async fn list_active(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<Vec<UserSession>> {
    Ok(sqlx::query_as::<_, UserSession>(
        "SELECT id, user_id, user_agent, ip_address::text AS ip_address, created_at, last_seen_at, expires_at FROM user_sessions WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW() ORDER BY last_seen_at DESC",
    ).bind(user_id).fetch_all(executor).await?)
}

pub async fn revoke(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    session_id: Uuid,
) -> AppResult<bool> {
    let result = sqlx::query("UPDATE user_sessions SET revoked_at = NOW() WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL")
        .bind(session_id).bind(user_id).execute(executor).await?;
    Ok(result.rows_affected() > 0)
}

pub async fn revoke_others(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    current_session_id: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query("UPDATE user_sessions SET revoked_at = NOW() WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL")
        .bind(user_id).bind(current_session_id).execute(executor).await?;
    Ok(result.rows_affected())
}

/// Revokes every live session for a user. Used when the credential itself
/// changes (password change/reset), where no existing session may survive.
pub async fn revoke_all_for_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query(
        "UPDATE user_sessions SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

/// Revokes every live session for any user linked to the given employee.
pub async fn revoke_by_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query!(
        "UPDATE user_sessions SET revoked_at = NOW() WHERE user_id IN (SELECT id FROM users WHERE employee_id = $1) AND revoked_at IS NULL",
        employee_id,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn touch(
    executor: impl Executor<'_, Database = Postgres>,
    session_id: Uuid,
    expires_at: OffsetDateTime,
    ip_address: Option<&str>,
) -> AppResult<OffsetDateTime> {
    let clamped = sqlx::query_scalar::<_, OffsetDateTime>(
        "UPDATE user_sessions SET last_seen_at = NOW(), expires_at = LEAST($2, created_at + INTERVAL '30 days'), ip_address = COALESCE($3::inet, ip_address) WHERE id = $1 AND revoked_at IS NULL RETURNING expires_at",
    )
    .bind(session_id)
    .bind(expires_at)
    .bind(ip_address)
    .fetch_one(executor)
    .await?;
    Ok(clamped)
}

/// Delete sessions that ended long ago: revoked ones past the short window,
/// unrevoked-but-inactive ones past the long one (plan item 26). A live
/// session row is the session — nothing here touches those.
pub async fn purge_stale(
    executor: impl Executor<'_, Database = Postgres>,
    revoked_retention_days: i32,
    inactive_retention_days: i32,
) -> AppResult<u64> {
    let result = sqlx::query(
        r#"DELETE FROM user_sessions
           WHERE (revoked_at IS NOT NULL AND revoked_at < NOW() - ($1 || ' days')::interval)
              OR last_seen_at < NOW() - ($2 || ' days')::interval"#,
    )
    .bind(revoked_retention_days.to_string())
    .bind(inactive_retention_days.to_string())
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

/// True when `session_id` was created in the last 5 minutes AND the user has
/// another session created within the last 30 days that is either older than
/// 1 hour or has a different user-agent (indicates a brand-new login on a
/// buddy's device shortly before checking in).
pub async fn is_fresh_with_prior_session(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    session_id: Uuid,
) -> AppResult<bool> {
    let flagged = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1
               FROM user_sessions cur
               WHERE cur.id = $1
                 AND cur.user_id = $2
                 AND cur.created_at > NOW() - INTERVAL '5 minutes'
                 AND EXISTS (
                     SELECT 1
                     FROM user_sessions prev
                     WHERE prev.user_id = $2
                       AND prev.id <> cur.id
                       AND prev.created_at > NOW() - INTERVAL '30 days'
                       AND (
                           prev.created_at < NOW() - INTERVAL '1 hour'
                           OR COALESCE(prev.user_agent, '') <> COALESCE(cur.user_agent, '')
                       )
                 )
           ) AS "flagged!""#,
        session_id,
        user_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(flagged)
}
