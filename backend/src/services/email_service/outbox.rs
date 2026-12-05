use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::mailer::{SharedMailer, mailbox};
use super::templates::{redact_smtp_error, sanitize_header_text};
use crate::core::config::AppConfig;
use crate::core::error::{AppError, AppResult};
use crate::models::email::EmailLog;
use crate::repositories::email_logs;

/// Queue an email in `email_logs` for background outbox delivery without
/// blocking the caller on SMTP, checking the prebuilt [`SharedMailer`] rather
/// than re-evaluating transport initialization per request.
#[allow(clippy::too_many_arguments)]
pub async fn enqueue_email_with_mailer(
    mailer: &SharedMailer,
    pool: &PgPool,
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
    let clean_subject = sanitize_header_text(subject);
    let clean_name = sanitize_header_text(recipient_name);
    let _ = mailbox(&clean_name, recipient_email).map_err(|_| {
        AppError::Validation(format!("{recipient_email} is not a valid email address"))
    })?;

    if !mailer.is_enabled() {
        return email_logs::insert_with_delivery_state(
            pool,
            company_id,
            employee_id,
            template_id,
            letter_type,
            recipient_email,
            &clean_name,
            &clean_subject,
            body_html,
            "failed",
            Some("SMTP not configured"),
            0,
            0,
            None,
            created_by,
        )
        .await;
    }

    email_logs::insert_queued(
        pool,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        &clean_name,
        &clean_subject,
        body_html,
        created_by,
    )
    .await
}

/// Queue an email in `email_logs` for background outbox delivery without
/// blocking the caller on SMTP.
#[allow(clippy::too_many_arguments)]
pub async fn enqueue_email(
    config: &AppConfig,
    pool: &PgPool,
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
    let mailer = SharedMailer::from_config(config);
    enqueue_email_with_mailer(
        &mailer,
        pool,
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
    .await
}

/// Deliver a batch of due outbox emails with exponential retry backoff
/// (`60s` -> `300s`, failing permanently on attempt `>= max_attempts`).
pub async fn process_outbox_batch(
    pool: &PgPool,
    mailer: &SharedMailer,
    limit: i64,
) -> AppResult<(usize, usize)> {
    if !mailer.is_enabled() {
        return Ok((0, 0));
    }
    let rows = email_logs::claim_due_outbox(pool, limit).await?;
    let mut sent = 0usize;
    let mut failed = 0usize;

    for row in rows {
        let recipient_name = row.recipient_name.as_deref().unwrap_or("");
        match mailer
            .send_raw(
                recipient_name,
                &row.recipient_email,
                &row.subject,
                &row.body_html,
            )
            .await
        {
            Ok(()) => {
                email_logs::mark_sent(pool, row.id).await?;
                sent += 1;
            }
            Err(err) => {
                failed += 1;
                let safe_err = redact_smtp_error(&err);
                if row.attempts >= row.max_attempts {
                    email_logs::mark_failed(pool, row.id, safe_err).await?;
                    tracing::error!(
                        email_id = %row.id,
                        attempts = row.attempts,
                        "Outbox email exceeded max attempts and was marked failed: {}",
                        err
                    );
                } else {
                    let backoff_secs =
                        60i64 * 5i64.saturating_pow((row.attempts - 1).max(0) as u32);
                    let next_retry =
                        OffsetDateTime::now_utc() + time::Duration::seconds(backoff_secs);
                    email_logs::schedule_retry(pool, row.id, row.attempts, next_retry, safe_err)
                        .await?;
                    tracing::warn!(
                        email_id = %row.id,
                        attempts = row.attempts,
                        next_retry_at = %next_retry,
                        "Outbox email send failed; scheduled retry: {}",
                        err
                    );
                }
            }
        }
    }

    Ok((sent, failed))
}

// ── System Email (no DB logging, no company context) ──────────────────

pub async fn send_system_email_with_retry(
    mailer: SharedMailer,
    recipient_email: String,
    recipient_name: String,
    subject: String,
    body_html: String,
) {
    if !mailer.is_enabled() {
        tracing::warn!(
            "SMTP not configured, skipping system email to {}",
            crate::core::redact::email(&recipient_email)
        );
        return;
    }

    const BACKOFF_SECS: [u64; 3] = [0, 5, 20];
    let mut last_err = String::new();
    for (idx, delay) in BACKOFF_SECS.iter().enumerate() {
        if *delay > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(*delay)).await;
        }
        match mailer
            .send_raw(&recipient_name, &recipient_email, &subject, &body_html)
            .await
        {
            Ok(()) => {
                tracing::info!(
                    attempt = idx + 1,
                    "System email sent to {}",
                    crate::core::redact::email(&recipient_email)
                );
                return;
            }
            Err(err) => {
                last_err = err;
                tracing::warn!(
                    attempt = idx + 1,
                    to = %crate::core::redact::email(&recipient_email),
                    error = %last_err,
                    "System email attempt failed"
                );
            }
        }
    }
    tracing::error!(
        to = %crate::core::redact::email(&recipient_email),
        error = %last_err,
        "Exhausted retries sending system email"
    );
}

// ── Password Reset Email ──────────────────────────────────────────────
