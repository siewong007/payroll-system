//! Data access for `attendance_qr_token_claims`.

use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::attendance::AttendanceQrTokenClaim;

pub async fn find_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    token_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Option<AttendanceQrTokenClaim>> {
    let row = sqlx::query_as!(
        AttendanceQrTokenClaim,
        r#"SELECT id, company_id, token_id, employee_id, claimed_at, expires_at, consumed_at
           FROM attendance_qr_token_claims
           WHERE token_id = $1 AND employee_id = $2"#,
        token_id,
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

/// Insert or refresh a claim for this employee. A consumed claim is left
/// untouched so the service can return "already used". An unexpired live
/// claim is returned as-is (idempotent). An expired unconsumed claim is
/// replaced with a new window starting at `now`.
pub async fn upsert_claim(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    token_id: Uuid,
    employee_id: Uuid,
    now: DateTime<Utc>,
    expires_at: DateTime<Utc>,
) -> AppResult<AttendanceQrTokenClaim> {
    let row = sqlx::query_as!(
        AttendanceQrTokenClaim,
        r#"INSERT INTO attendance_qr_token_claims (
               company_id, token_id, employee_id, claimed_at, expires_at
           )
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT (token_id, employee_id) DO UPDATE
           SET claimed_at = CASE
                   WHEN attendance_qr_token_claims.consumed_at IS NOT NULL
                       THEN attendance_qr_token_claims.claimed_at
                   WHEN attendance_qr_token_claims.expires_at >= $4
                       THEN attendance_qr_token_claims.claimed_at
                   ELSE EXCLUDED.claimed_at
               END,
               expires_at = CASE
                   WHEN attendance_qr_token_claims.consumed_at IS NOT NULL
                       THEN attendance_qr_token_claims.expires_at
                   WHEN attendance_qr_token_claims.expires_at >= $4
                       THEN attendance_qr_token_claims.expires_at
                   ELSE EXCLUDED.expires_at
               END
           RETURNING id, company_id, token_id, employee_id, claimed_at, expires_at, consumed_at"#,
        company_id,
        token_id,
        employee_id,
        now,
        expires_at,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

/// Mark the employee's claim consumed after a successful check-in.
/// Inserts a consumed row if they checked in without a prior claim, so the
/// same employee cannot reuse the token.
pub async fn mark_consumed(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    token_id: Uuid,
    employee_id: Uuid,
    now: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO attendance_qr_token_claims (
               company_id, token_id, employee_id, claimed_at, expires_at, consumed_at
           )
           VALUES ($1, $2, $3, $4, $4, $4)
           ON CONFLICT (token_id, employee_id) DO UPDATE
           SET consumed_at = COALESCE(attendance_qr_token_claims.consumed_at, EXCLUDED.consumed_at)"#,
        company_id,
        token_id,
        employee_id,
        now,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn employee_already_used_token(
    executor: impl Executor<'_, Database = Postgres>,
    token_id: Uuid,
    employee_id: Uuid,
) -> AppResult<bool> {
    let used = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1 FROM attendance_qr_token_claims
               WHERE token_id = $1 AND employee_id = $2 AND consumed_at IS NOT NULL
           ) OR EXISTS(
               SELECT 1 FROM attendance_records
               WHERE qr_token_id = $1 AND employee_id = $2
           ) AS "used!""#,
        token_id,
        employee_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(used)
}
