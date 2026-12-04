//! Data access for short-lived WebCrypto attendance device challenges.

use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;

pub struct ConsumedDeviceChallenge {
    pub nonce: String,
    pub session_id: Option<Uuid>,
    pub cookie_device_id: Option<Uuid>,
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    user_id: Uuid,
    employee_id: Uuid,
    nonce: &str,
    purpose: &str,
    expires_at: DateTime<Utc>,
) -> AppResult<Uuid> {
    insert_with_context(
        executor,
        company_id,
        user_id,
        employee_id,
        nonce,
        purpose,
        expires_at,
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_with_context(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    user_id: Uuid,
    employee_id: Uuid,
    nonce: &str,
    purpose: &str,
    expires_at: DateTime<Utc>,
    session_id: Option<Uuid>,
    cookie_device_id: Option<Uuid>,
) -> AppResult<Uuid> {
    let id = sqlx::query_scalar!(
        r#"INSERT INTO attendance_device_challenges
           (company_id, user_id, employee_id, nonce, purpose, expires_at, session_id, cookie_device_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           RETURNING id"#,
        company_id,
        user_id,
        employee_id,
        nonce,
        purpose,
        expires_at,
        session_id,
        cookie_device_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(id)
}

pub async fn consume_for_user(
    executor: impl Executor<'_, Database = Postgres>,
    challenge_id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
    employee_id: Uuid,
    purpose: &str,
) -> AppResult<Option<String>> {
    Ok(consume_for_user_with_context(
        executor,
        challenge_id,
        company_id,
        user_id,
        employee_id,
        purpose,
    )
    .await?
    .map(|row| row.nonce))
}

pub async fn consume_for_user_with_context(
    executor: impl Executor<'_, Database = Postgres>,
    challenge_id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
    employee_id: Uuid,
    purpose: &str,
) -> AppResult<Option<ConsumedDeviceChallenge>> {
    let row = sqlx::query_as!(
        ConsumedDeviceChallenge,
        r#"DELETE FROM attendance_device_challenges
           WHERE id = $1
             AND company_id = $2
             AND user_id = $3
             AND employee_id = $5
             AND purpose = $4
             AND expires_at >= NOW()
           RETURNING nonce, session_id, cookie_device_id"#,
        challenge_id,
        company_id,
        user_id,
        purpose,
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn purge_expired(executor: impl Executor<'_, Database = Postgres>) -> AppResult<u64> {
    let res = sqlx::query!("DELETE FROM attendance_device_challenges WHERE expires_at < NOW()")
        .execute(executor)
        .await?;
    Ok(res.rows_affected())
}
