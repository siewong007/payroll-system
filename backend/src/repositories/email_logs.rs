//! Data access for the `email_logs` table.
//
// NOTE: the send-status updates keep their original (over-)indentation so their
// text is byte-identical to the offline `.sqlx` cache (they were nested inside
// the SMTP send if/match in email_service).

use sqlx::{Executor, PgPool, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::email::{EmailLog, EmailLogSummary};

pub async fn count(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    hide_archived: bool,
) -> AppResult<i64> {
    count_filtered(
        executor,
        company_id,
        employee_id,
        None,
        None,
        None,
        None,
        None,
        hide_archived,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn count_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    status: Option<&str>,
    letter_type: Option<&str>,
    search_pattern: Option<&str>,
    from_utc: Option<OffsetDateTime>,
    to_utc: Option<OffsetDateTime>,
    hide_archived: bool,
) -> AppResult<i64> {
    let total = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!"
        FROM email_logs el
        LEFT JOIN employees e ON e.id = el.employee_id
        WHERE el.company_id = $1
          AND ($2::uuid IS NULL OR el.employee_id = $2)
          AND ($3::text IS NULL OR el.status = $3)
          AND ($4::text IS NULL OR el.letter_type = $4)
          AND ($5::text IS NULL OR el.recipient_email ILIKE $5 ESCAPE '\' OR COALESCE(el.recipient_name, '') ILIKE $5 ESCAPE '\' OR el.subject ILIKE $5 ESCAPE '\')
          AND ($6::timestamptz IS NULL OR el.created_at >= $6)
          AND ($7::timestamptz IS NULL OR el.created_at < $7)
          AND ($8::bool IS NOT TRUE OR e.id IS NULL OR e.archived_at IS NULL)"#,
        company_id,
        employee_id,
        status,
        letter_type,
        search_pattern,
        from_utc,
        to_utc,
        hide_archived,
    )
    .fetch_one(executor)
    .await?;
    Ok(total)
}

pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    hide_archived: bool,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<EmailLogSummary>> {
    list_filtered(
        executor,
        company_id,
        employee_id,
        None,
        None,
        None,
        None,
        None,
        hide_archived,
        limit,
        offset,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn list_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    status: Option<&str>,
    letter_type: Option<&str>,
    search_pattern: Option<&str>,
    from_utc: Option<OffsetDateTime>,
    to_utc: Option<OffsetDateTime>,
    hide_archived: bool,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<EmailLogSummary>> {
    let logs = sqlx::query_as!(
        EmailLogSummary,
        r#"SELECT el.id, el.company_id, el.employee_id, el.template_id, el.letter_type,
            el.recipient_email, el.recipient_name, el.subject, el.status, el.error_message,
            el.sent_at, el.created_at, el.created_by,
            el.cc_emails, el.bcc_emails, el.reply_to, el.attachment_filename
        FROM email_logs el
        LEFT JOIN employees e ON e.id = el.employee_id
        WHERE el.company_id = $1
          AND ($2::uuid IS NULL OR el.employee_id = $2)
          AND ($3::text IS NULL OR el.status = $3)
          AND ($4::text IS NULL OR el.letter_type = $4)
          AND ($5::text IS NULL OR el.recipient_email ILIKE $5 ESCAPE '\' OR COALESCE(el.recipient_name, '') ILIKE $5 ESCAPE '\' OR el.subject ILIKE $5 ESCAPE '\')
          AND ($6::timestamptz IS NULL OR el.created_at >= $6)
          AND ($7::timestamptz IS NULL OR el.created_at < $7)
          AND ($8::bool IS NOT TRUE OR e.id IS NULL OR e.archived_at IS NULL)
        ORDER BY el.created_at DESC
        LIMIT $9 OFFSET $10"#,
        company_id,
        employee_id,
        status,
        letter_type,
        search_pattern,
        from_utc,
        to_utc,
        hide_archived,
        limit,
        offset,
    )
    .fetch_all(executor)
    .await?;
    Ok(logs)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_with_delivery_state_and_options(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    template_id: Option<Uuid>,
    letter_type: &str,
    recipient_email: &str,
    recipient_name: &str,
    subject: &str,
    body_html: &str,
    status: &str,
    error_message: Option<&str>,
    attempts: i32,
    max_attempts: i32,
    next_retry_at: Option<OffsetDateTime>,
    cc_emails: Option<&str>,
    bcc_emails: Option<&str>,
    reply_to: Option<&str>,
    attachment_filename: Option<&str>,
    attachment_upload_url: Option<&str>,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"INSERT INTO email_logs
        (company_id, employee_id, template_id, letter_type, recipient_email, recipient_name,
         subject, body_html, status, error_message, attempts, max_attempts, next_retry_at,
         cc_emails, bcc_emails, reply_to, attachment_filename, attachment_upload_url, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
        RETURNING *"#,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        status,
        error_message,
        attempts,
        max_attempts,
        next_retry_at,
        cc_emails,
        bcc_emails,
        reply_to,
        attachment_filename,
        attachment_upload_url,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(log)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_queued_with_options(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    template_id: Option<Uuid>,
    letter_type: &str,
    recipient_email: &str,
    recipient_name: &str,
    subject: &str,
    body_html: &str,
    cc_emails: Option<&str>,
    bcc_emails: Option<&str>,
    reply_to: Option<&str>,
    attachment_filename: Option<&str>,
    attachment_upload_url: Option<&str>,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"INSERT INTO email_logs
        (company_id, employee_id, template_id, letter_type, recipient_email, recipient_name,
         subject, body_html, status, error_message, attempts, max_attempts, next_retry_at,
         cc_emails, bcc_emails, reply_to, attachment_filename, attachment_upload_url, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', NULL, 0, 3, NOW(), $9, $10, $11, $12, $13, $14)
        RETURNING *"#,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        cc_emails,
        bcc_emails,
        reply_to,
        attachment_filename,
        attachment_upload_url,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(log)
}

pub async fn get_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<EmailLog>> {
    let row = sqlx::query_as!(
        EmailLog,
        "SELECT * FROM email_logs WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn requeue_failed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<EmailLog>> {
    let row = sqlx::query_as!(
        EmailLog,
        r#"UPDATE email_logs
           SET status = 'pending',
               attempts = 0,
               max_attempts = GREATEST(max_attempts, 3),
               next_retry_at = NOW(),
               error_message = NULL
           WHERE id = $1
             AND company_id = $2
             AND status = 'failed'
             AND max_attempts <> 1
           RETURNING *"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_with_delivery_state(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    template_id: Option<Uuid>,
    letter_type: &str,
    recipient_email: &str,
    recipient_name: &str,
    subject: &str,
    body_html: &str,
    status: &str,
    error_message: Option<&str>,
    attempts: i32,
    max_attempts: i32,
    next_retry_at: Option<OffsetDateTime>,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"INSERT INTO email_logs
        (company_id, employee_id, template_id, letter_type, recipient_email, recipient_name,
         subject, body_html, status, error_message, attempts, max_attempts, next_retry_at, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
        RETURNING *"#,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        status,
        error_message,
        attempts,
        max_attempts,
        next_retry_at,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(log)
}

/// Insert an immediately-due outbox row stamped with PostgreSQL's `NOW()` clock
/// so `claim_due_outbox` (`next_retry_at <= NOW()`) is never skipped by app/DB clock skew.
#[allow(clippy::too_many_arguments)]
pub async fn insert_queued(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    template_id: Option<Uuid>,
    letter_type: &str,
    recipient_email: &str,
    recipient_name: &str,
    subject: &str,
    body_html: &str,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"INSERT INTO email_logs
        (company_id, employee_id, template_id, letter_type, recipient_email, recipient_name,
         subject, body_html, status, error_message, attempts, max_attempts, next_retry_at, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', NULL, 0, 3, NOW(), $9)
        RETURNING *"#,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(log)
}

/// Insert an immediately-due outbox row with an attached payslip PDF reference (`payslip_item_id`).
#[allow(clippy::too_many_arguments)]
pub async fn insert_queued_with_payslip(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    recipient_email: &str,
    recipient_name: &str,
    subject: &str,
    body_html: &str,
    payslip_item_id: Uuid,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"INSERT INTO email_logs
        (company_id, employee_id, template_id, letter_type, recipient_email, recipient_name,
         subject, body_html, status, error_message, attempts, max_attempts, next_retry_at, payslip_item_id, created_by)
        VALUES ($1, $2, NULL, 'payslip', $3, $4, $5, $6, 'pending', NULL, 0, 3, NOW(), $7, $8)
        RETURNING *"#,
        company_id,
        employee_id,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        payslip_item_id,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(log)
}

/// Record a new email as `pending` before the SMTP send is attempted.
#[allow(clippy::too_many_arguments)]
pub async fn insert_pending(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    template_id: Option<Uuid>,
    letter_type: &str,
    recipient_email: &str,
    recipient_name: &str,
    subject: &str,
    body_html: &str,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    insert_with_delivery_state(
        executor,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        "pending",
        None,
        0,
        3,
        None,
        created_by,
    )
    .await
}

/// Mark a log `failed` because SMTP is not configured.
pub async fn mark_failed_not_configured(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<EmailLog> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"UPDATE email_logs
           SET status = 'failed', error_message = 'SMTP not configured', next_retry_at = NULL
           WHERE id = $1 RETURNING *"#,
        id,
    )
    .fetch_one(executor)
    .await?;
    Ok(log)
}

/// Mark a log `sent` after a successful SMTP send.
pub async fn mark_sent(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
) -> AppResult<Option<EmailLog>> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"UPDATE email_logs
           SET status = 'sent', sent_at = NOW(), error_message = NULL,
               next_retry_at = NULL, attempts = GREATEST(attempts, 1)
           WHERE id = $1 AND status = 'pending' RETURNING *"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(log)
}

/// Schedule an automatic retry for a queued email after an SMTP failure.
pub async fn schedule_retry(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    attempts: i32,
    next_retry_at: OffsetDateTime,
    error_message: &str,
) -> AppResult<Option<EmailLog>> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"UPDATE email_logs
           SET status = 'pending', attempts = $2, next_retry_at = $3, error_message = $4
           WHERE id = $1 AND status = 'pending' RETURNING *"#,
        id,
        attempts,
        next_retry_at,
        error_message,
    )
    .fetch_optional(executor)
    .await?;
    Ok(log)
}

/// Mark a log `failed` with the SMTP error message.
pub async fn mark_failed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    error_message: &str,
) -> AppResult<Option<EmailLog>> {
    let log = sqlx::query_as!(
        EmailLog,
        r#"UPDATE email_logs
           SET status = 'failed', error_message = $2, next_retry_at = NULL
           WHERE id = $1 AND status = 'pending' RETURNING *"#,
        id,
        error_message,
    )
    .fetch_optional(executor)
    .await?;
    Ok(log)
}

/// Claim up to `limit` due outbox rows using `FOR UPDATE SKIP LOCKED`, bumping
/// `attempts` and pushing `next_retry_at` 5 minutes forward as a visibility
/// lease so crashed workers do not drop retries and concurrent workers never
/// double-send.
pub async fn claim_due_outbox(pool: &PgPool, limit: i64) -> AppResult<Vec<EmailLog>> {
    let mut tx = pool.begin().await?;
    // Any row whose worker crashed — either on its final retry attempt or
    // during an un-leased initial/welcome attempt older than 5 minutes —
    // must not stay stuck in 'pending' forever.
    sqlx::query!(
        r#"UPDATE email_logs
           SET status = 'failed',
               next_retry_at = NULL,
               error_message = COALESCE(error_message, 'Delivery worker lease expired')
           WHERE status = 'pending'
             AND (
                 (next_retry_at IS NOT NULL AND next_retry_at <= NOW() AND attempts >= max_attempts)
                 OR (next_retry_at IS NULL AND created_at < NOW() - INTERVAL '5 minutes')
             )"#
    )
    .execute(&mut *tx)
    .await?;
    let rows = sqlx::query_as!(
        EmailLog,
        r#"WITH claimed AS (
               SELECT id
               FROM email_logs
               WHERE status = 'pending'
                 AND next_retry_at IS NOT NULL
                 AND next_retry_at <= NOW()
                 AND attempts < max_attempts
                 AND max_attempts > 1
               ORDER BY next_retry_at ASC, created_at ASC
               LIMIT $1
               FOR UPDATE SKIP LOCKED
           )
           UPDATE email_logs e
           SET attempts = e.attempts + 1,
               next_retry_at = NOW() + INTERVAL '5 minutes'
           FROM claimed
           WHERE e.id = claimed.id
           RETURNING e.*"#,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows)
}

/// Delete email log rows older than the retention window (plan item 26).
pub async fn purge_older_than(pool: &sqlx::PgPool, days: i32) -> AppResult<u64> {
    let mut total = 0u64;
    let days_str = days.to_string();
    loop {
        let result = sqlx::query(
            r#"DELETE FROM email_logs
               WHERE ctid IN (
                   SELECT ctid FROM email_logs
                   WHERE created_at < NOW() - ($1 || ' days')::interval
                   LIMIT 1000
               )"#,
        )
        .bind(&days_str)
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
