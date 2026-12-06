//! Data access for the `push_outbox` delivery queue.

use sqlx::{Executor, PgPool, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::notification::PushOutboxBatchRow;

#[allow(clippy::too_many_arguments)]
pub async fn enqueue_for_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Option<Uuid>,
    notification_id: Option<Uuid>,
    title: &str,
    body: &str,
    url: &str,
    tag: Option<&str>,
) -> AppResult<u64> {
    enqueue_for_user_in_category(
        executor,
        user_id,
        company_id,
        notification_id,
        title,
        body,
        url,
        tag,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn enqueue_for_user_in_category(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Option<Uuid>,
    notification_id: Option<Uuid>,
    title: &str,
    body: &str,
    url: &str,
    tag: Option<&str>,
    category: Option<&str>,
) -> AppResult<u64> {
    let res = sqlx::query!(
        r#"INSERT INTO push_outbox (
            subscription_id, user_id, company_id, notification_id, title, body, url, tag
        )
        SELECT ps.id, ps.user_id, $2, $3, $4, $5, $6, $7
        FROM push_subscriptions ps
        JOIN users u ON u.id = ps.user_id
        LEFT JOIN user_sessions us ON us.id = ps.session_id
        WHERE ps.user_id = $1
          AND ps.revoked_at IS NULL
          AND u.is_active = TRUE
          AND u.deleted_at IS NULL
          AND u.archived_at IS NULL
          AND (ps.session_id IS NULL OR (us.revoked_at IS NULL AND us.expires_at > NOW()))
          AND (
              $8::text IS NULL OR $2::uuid IS NULL OR COALESCE(
                  (SELECT unp.push_enabled
                   FROM user_notification_preferences unp
                   WHERE unp.user_id = ps.user_id
                     AND unp.company_id = $2
                     AND unp.category = $8),
                  TRUE
              ) = TRUE
          )
          AND (
              $2::uuid IS NULL
              OR EXISTS (
                  SELECT 1 FROM user_companies uc
                  JOIN companies c ON c.id = uc.company_id
                  WHERE uc.user_id = ps.user_id
                    AND uc.company_id = $2
                    AND c.is_active = TRUE
              )
              OR (
                  'super_admin' = ANY(u.roles)
                  AND EXISTS (SELECT 1 FROM companies c WHERE c.id = $2 AND c.is_active = TRUE)
              )
          )
        ORDER BY ps.last_seen_at DESC NULLS LAST, ps.updated_at DESC, ps.id ASC
        LIMIT 20"#,
        user_id,
        company_id,
        notification_id,
        title,
        body,
        url,
        tag,
        category,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn enqueue_for_notifications(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    notification_ids: &[Uuid],
    title: &str,
    body: &str,
    url: &str,
    tag: Option<&str>,
) -> AppResult<u64> {
    if notification_ids.is_empty() {
        return Ok(0);
    }
    let res = sqlx::query!(
        r#"WITH eligible_subs AS (
            SELECT ps.id, ps.user_id,
                   ROW_NUMBER() OVER (
                       PARTITION BY ps.user_id
                       ORDER BY ps.last_seen_at DESC NULLS LAST, ps.updated_at DESC, ps.id ASC
                   ) AS rn
            FROM push_subscriptions ps
            JOIN users u ON u.id = ps.user_id
            LEFT JOIN user_sessions us ON us.id = ps.session_id
            WHERE ps.revoked_at IS NULL
              AND u.is_active = TRUE
              AND u.deleted_at IS NULL
              AND u.archived_at IS NULL
              AND (ps.session_id IS NULL OR (us.revoked_at IS NULL AND us.expires_at > NOW()))
              AND (
                  EXISTS (
                      SELECT 1 FROM user_companies uc
                      JOIN companies c ON c.id = uc.company_id
                      WHERE uc.user_id = ps.user_id
                        AND uc.company_id = $1
                        AND c.is_active = TRUE
                  )
                  OR (
                      'super_admin' = ANY(u.roles)
                      AND EXISTS (SELECT 1 FROM companies c WHERE c.id = $1 AND c.is_active = TRUE)
                  )
              )
        )
        INSERT INTO push_outbox (
            subscription_id, user_id, company_id, notification_id, title, body, url, tag
        )
        SELECT es.id, n.user_id, $1, n.id, $3, $4, $5, $6
        FROM notifications n
        JOIN eligible_subs es ON es.user_id = n.user_id AND es.rn <= 20
        WHERE n.id = ANY($2)
          AND n.company_id = $1
          AND COALESCE(
              (SELECT unp.push_enabled
               FROM user_notification_preferences unp
               WHERE unp.user_id = n.user_id
                 AND unp.company_id = $1
                 AND unp.category = (
                     CASE
                         WHEN LOWER(n.notification_type) LIKE 'payroll_%' OR LOWER(n.notification_type) LIKE 'payslip_%' THEN 'payroll'
                         WHEN LOWER(n.notification_type) LIKE 'leave_%' OR LOWER(n.notification_type) LIKE 'claim_%' OR LOWER(n.notification_type) LIKE 'overtime_%' THEN 'approvals'
                         WHEN LOWER(n.notification_type) LIKE 'shift_%' THEN 'shifts'
                         WHEN LOWER(n.notification_type) LIKE 'attendance_%' OR LOWER(n.notification_type) LIKE 'device_%' OR LOWER(n.notification_type) = 'auto_absent' THEN 'attendance'
                         WHEN LOWER(n.notification_type) LIKE 'compliance_%' THEN 'compliance'
                         ELSE 'system'
                     END
                 )),
              TRUE
          ) = TRUE"#,
        company_id,
        notification_ids,
        title,
        body,
        url,
        tag,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Claim a batch of due pending push rows using `FOR UPDATE SKIP LOCKED` and a
/// short 5-minute lease so concurrent workers do not double-send while HTTP I/O
/// is in flight.
pub async fn claim_pending_batch(pool: &PgPool, limit: i64) -> AppResult<Vec<PushOutboxBatchRow>> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query_as!(
        PushOutboxBatchRow,
        r#"WITH ranked AS (
            SELECT po.id, po.next_retry_at, po.created_at,
                   ROW_NUMBER() OVER (
                       PARTITION BY po.user_id
                       ORDER BY po.next_retry_at ASC, po.created_at ASC, po.id ASC
                   ) AS rn
            FROM push_outbox po
            WHERE po.status = 'pending'
              AND po.next_retry_at <= NOW()
        ),
        candidates AS (
            SELECT id, rn
            FROM ranked
            WHERE rn <= 5
            ORDER BY rn ASC, next_retry_at ASC, created_at ASC, id ASC
            LIMIT ($1::bigint * 4)
        ),
        claimed AS (
            SELECT po.id
            FROM push_outbox po
            JOIN candidates c ON c.id = po.id
            WHERE po.status = 'pending'
              AND po.next_retry_at <= NOW()
            ORDER BY c.rn ASC, po.next_retry_at ASC, po.created_at ASC, po.id ASC
            LIMIT $1
            FOR UPDATE OF po SKIP LOCKED
        ),
        leased AS (
            UPDATE push_outbox po
            SET next_retry_at = NOW() + INTERVAL '5 minutes'
            FROM claimed c
            WHERE po.id = c.id
            RETURNING po.id, po.subscription_id, po.user_id, po.company_id,
                      po.title, po.body, po.url, po.tag, po.attempts, po.max_attempts
        )
        SELECT l.id, l.subscription_id, l.user_id, l.company_id,
               l.title, l.body, l.url, l.tag, l.attempts, l.max_attempts,
               ps.endpoint, ps.p256dh, ps.auth,
               ps.revoked_at IS NOT NULL
                   OR ps.user_id <> l.user_id
                   OR u.is_active IS NOT TRUE
                   OR u.deleted_at IS NOT NULL
                   OR u.archived_at IS NOT NULL
                   OR (ps.session_id IS NOT NULL AND (us.revoked_at IS NOT NULL OR us.expires_at <= NOW()))
                   OR (
                       l.company_id IS NOT NULL
                       AND NOT EXISTS (
                           SELECT 1 FROM user_companies uc
                           JOIN companies c ON c.id = uc.company_id
                           WHERE uc.user_id = l.user_id
                             AND uc.company_id = l.company_id
                             AND c.is_active = TRUE
                       )
                       AND NOT (
                           'super_admin' = ANY(u.roles)
                           AND EXISTS (SELECT 1 FROM companies c WHERE c.id = l.company_id AND c.is_active = TRUE)
                       )
                   )
                   AS "is_revoked!",
               (SELECT COUNT(*) FROM notifications n
                WHERE n.user_id = l.user_id
                  AND (l.company_id IS NULL OR n.company_id = l.company_id)
                  AND n.is_read = FALSE) AS "unread_count!"
        FROM leased l
        JOIN push_subscriptions ps ON ps.id = l.subscription_id
        JOIN users u ON u.id = l.user_id
        LEFT JOIN user_sessions us ON us.id = ps.session_id
        ORDER BY l.id"#,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows)
}

pub async fn mark_sent_batch(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE push_outbox
         SET status = 'sent', attempts = attempts + 1, sent_at = NOW(), last_error = NULL
         WHERE id = ANY($1)",
        ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn mark_gone_batch(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
    errors: &[String],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE push_outbox po
         SET status = 'gone', attempts = po.attempts + 1, last_error = v.err
         FROM UNNEST($1::uuid[], $2::text[]) AS v(id, err)
         WHERE po.id = v.id",
        ids,
        errors,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn mark_retry_batch(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
    attempts: &[i32],
    next_retry_at: &[OffsetDateTime],
    errors: &[String],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE push_outbox po
         SET status = 'pending', attempts = v.attempts, next_retry_at = v.next_retry_at, last_error = v.err
         FROM UNNEST($1::uuid[], $2::int4[], $3::timestamptz[], $4::text[])
             AS v(id, attempts, next_retry_at, err)
         WHERE po.id = v.id",
        ids,
        attempts,
        next_retry_at,
        errors,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn mark_failed_batch(
    executor: impl Executor<'_, Database = Postgres>,
    ids: &[Uuid],
    attempts: &[i32],
    errors: &[String],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE push_outbox po
         SET status = 'failed', attempts = v.attempts, last_error = v.err
         FROM UNNEST($1::uuid[], $2::int4[], $3::text[]) AS v(id, attempts, err)
         WHERE po.id = v.id",
        ids,
        attempts,
        errors,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn purge_old(pool: &PgPool, retention_days: i32) -> AppResult<u64> {
    let mut total = 0u64;
    let days_str = retention_days.to_string();
    loop {
        let res = sqlx::query(
            r#"DELETE FROM push_outbox
               WHERE ctid IN (
                   SELECT ctid FROM push_outbox
                   WHERE created_at < NOW() - ($1 || ' days')::interval
                   LIMIT 1000
               )"#,
        )
        .bind(&days_str)
        .execute(pool)
        .await?;
        let deleted = res.rows_affected();
        total += deleted;
        if deleted < 1000 {
            break;
        }
    }
    Ok(total)
}
