//! Data access for the `attendance_qr_tokens` table.

use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::attendance::AttendanceQrToken;

/// Revoke (mark used) the currently-active tokens issued by one display surface.
///
/// Scoped to `kiosk_credential_id` (NULL = the admin console) so that several
/// kiosks in one company do not revoke each other's still-displayed codes.
pub async fn revoke_unused_for_issuer(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    kiosk_credential_id: Option<Uuid>,
) -> AppResult<()> {
    match kiosk_credential_id {
        Some(kiosk_id) => {
            sqlx::query!(
                "UPDATE attendance_qr_tokens SET used = TRUE
                 WHERE company_id = $1 AND used = FALSE AND kiosk_credential_id = $2",
                company_id,
                kiosk_id,
            )
            .execute(executor)
            .await?;
        }
        None => {
            sqlx::query!(
                "UPDATE attendance_qr_tokens SET used = TRUE
                 WHERE company_id = $1 AND used = FALSE AND kiosk_credential_id IS NULL",
                company_id,
            )
            .execute(executor)
            .await?;
        }
    }
    Ok(())
}

/// Retire tokens during a kiosk rotation while leaving the single most-recent
/// active token valid for a short grace window (`grace_seconds`) so employees
/// already mid-scan or completing Face ID are not rejected at the boundary.
pub async fn retire_for_kiosk_rotation(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    kiosk_credential_id: Uuid,
    grace_seconds: i64,
    max_lifetime_seconds: i64,
) -> AppResult<()> {
    sqlx::query!(
        r#"WITH latest AS (
               SELECT id
               FROM attendance_qr_tokens
               WHERE company_id = $1
                 AND kiosk_credential_id = $2
                 AND used = FALSE
                 AND expires_at >= NOW()
               ORDER BY created_at DESC
               LIMIT 1
           )
           UPDATE attendance_qr_tokens t
           SET used = CASE
                   WHEN t.id IN (SELECT id FROM latest) THEN FALSE
                   ELSE TRUE
               END,
               expires_at = CASE
                   WHEN t.id IN (SELECT id FROM latest)
                       THEN LEAST(
                           t.created_at + make_interval(secs => $4::double precision),
                           NOW() + make_interval(secs => $3::double precision)
                       )
                   ELSE t.expires_at
               END
           WHERE t.company_id = $1
             AND t.kiosk_credential_id = $2
             AND t.used = FALSE"#,
        company_id,
        kiosk_credential_id,
        grace_seconds as f64,
        max_lifetime_seconds as f64,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    token: &str,
    expires_at: OffsetDateTime,
    kiosk_credential_id: Option<Uuid>,
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO attendance_qr_tokens (company_id, token, expires_at, kiosk_credential_id)
         VALUES ($1, $2, $3, $4)",
        company_id,
        token,
        expires_at,
        kiosk_credential_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Purge tokens that expired more than `retain_days` ago and were never used
/// for a check-in (no attendance_records row references them). Referenced
/// tokens are kept as history. A kiosk mints ~288 rows/day, so without this
/// the table grows without bound. The NOT EXISTS probe is served by the
/// partial index on attendance_records(qr_token_id).
pub async fn purge_expired(pool: &sqlx::PgPool, retain_days: i32) -> AppResult<u64> {
    let mut total = 0u64;
    loop {
        let result = sqlx::query!(
            r#"DELETE FROM attendance_qr_tokens
               WHERE ctid IN (
                   SELECT t.ctid FROM attendance_qr_tokens t
                   WHERE t.expires_at < NOW() - ($1::int * INTERVAL '1 day')
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records ar WHERE ar.qr_token_id = t.id
                     )
                   LIMIT 1000
               )"#,
            retain_days,
        )
        .execute(pool)
        .await?;
        let deleted = result.rows_affected();
        total += deleted;
        if deleted < 1000 {
            break;
        }
    }
    Ok(total)
}

/// Whether this token was minted by a kiosk credential rather than the admin
/// console.
///
/// The attendance network learner treats a kiosk-minted token as corroboration:
/// the code was displayed by a device that is physically in the building and
/// holds a secret the employee does not, so it is not something an employee can
/// manufacture from home. A console-minted token proves nothing of the sort —
/// an administrator can generate one anywhere.
pub async fn is_kiosk_minted(
    executor: impl Executor<'_, Database = Postgres>,
    token_id: Uuid,
) -> AppResult<bool> {
    let minted = sqlx::query_scalar!(
        r#"SELECT (kiosk_credential_id IS NOT NULL) AS "minted!"
           FROM attendance_qr_tokens WHERE id = $1"#,
        token_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(minted.unwrap_or(false))
}

pub async fn find_by_token(
    executor: impl Executor<'_, Database = Postgres>,
    token: &str,
) -> AppResult<Option<AttendanceQrToken>> {
    let row = sqlx::query_as!(
        AttendanceQrToken,
        "SELECT id, company_id, token, expires_at, used, kiosk_credential_id, created_at
         FROM attendance_qr_tokens WHERE token = $1",
        token,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
