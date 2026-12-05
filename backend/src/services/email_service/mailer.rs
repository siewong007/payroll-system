use lettre::address::AddressError;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::templates::{redact_smtp_error, sanitize_header_text};
use crate::core::config::AppConfig;
use crate::core::error::{AppError, AppResult};
use crate::models::email::EmailLog;
use crate::repositories::email_logs;

// ── Send Email via SMTP ────────────────────────────────────────────────

/// A `Mailbox` built from the display name and the address separately.
///
/// Deliberately not `format!("{name} <{email}>").parse()`, which made the
/// display name part of the *address* grammar: an admin-entered recipient name
/// of `Foo <bar>` — or one carrying a comma or a newline — failed to parse, and
/// on the old ordering that failure orphaned an `email_logs` row at `pending`.
/// `Mailbox` quotes the name itself, so the header-injection shape stops being
/// expressible as a side effect.
pub(super) fn mailbox(name: &str, email: &str) -> Result<Mailbox, AddressError> {
    let address: Address = email.parse()?;
    let clean_name = sanitize_header_text(name);
    let display_name = if clean_name.trim().is_empty() {
        None
    } else {
        Some(clean_name)
    };
    Ok(Mailbox::new(display_name, address))
}

/// The configured SMTP relay.
///
/// Fallible, so it is built before anything is written to `email_logs` rather
/// than between the insert and the send. Only called once `smtp_enabled()` has
/// answered true, but it reads the config defensively so a half-configured
/// deployment produces a 500 with a message rather than a panic.
/// Maximum concurrent in-flight SMTP send operations per API instance.
pub(super) const MAX_CONCURRENT_SMTP_SENDS: usize = 6;

pub(super) fn build_transport(config: &AppConfig) -> AppResult<AsyncSmtpTransport<Tokio1Executor>> {
    let smtp_host = config.smtp_host.as_deref().unwrap_or_default();
    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(smtp_host)
        .map_err(|e| AppError::Internal(format!("SMTP connection error: {}", e)))?
        .port(config.smtp_port.unwrap_or(587))
        .timeout(Some(std::time::Duration::from_secs(15)));

    if let (Some(user), Some(pass)) = (&config.smtp_username, &config.smtp_password) {
        builder = builder.credentials(Credentials::new(user.clone(), pass.clone()));
    }

    Ok(builder.build())
}

/// The `From:` mailbox, from config. An error here is a deployment fault, not
/// the caller's, hence `Internal` rather than `Validation`.
pub(super) fn from_mailbox(config: &AppConfig) -> AppResult<Mailbox> {
    let from_name = config.smtp_from_name.as_deref().unwrap_or("PayrollMY");
    let from_email = config.smtp_from_email.as_deref().unwrap_or_default();
    mailbox(from_name, from_email)
        .map_err(|e| AppError::Internal(format!("Invalid from address: {}", e)))
}

#[derive(Clone)]
struct MailerInner {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    semaphore: std::sync::Arc<tokio::sync::Semaphore>,
}

/// Shared, pooled SMTP transport built once at boot and cloned cheaply via
/// `AppState`.
#[derive(Clone)]
pub struct SharedMailer {
    inner: Option<MailerInner>,
    init_error: Option<String>,
}

impl SharedMailer {
    pub fn from_config(config: &AppConfig) -> Self {
        if !config.smtp_enabled() {
            return Self {
                inner: None,
                init_error: None,
            };
        }
        let from = match from_mailbox(config) {
            Ok(m) => m,
            Err(e) => {
                let msg = format!("{e}");
                tracing::error!(error = %msg, "Invalid SMTP From address; mailer disabled");
                return Self {
                    inner: None,
                    init_error: Some(msg),
                };
            }
        };
        let transport = match build_transport(config) {
            Ok(t) => t,
            Err(e) => {
                let msg = format!("{e}");
                tracing::error!(error = %msg, "Failed to initialize SMTP transport; mailer disabled");
                return Self {
                    inner: None,
                    init_error: Some(msg),
                };
            }
        };
        Self {
            inner: Some(MailerInner {
                transport,
                from,
                semaphore: std::sync::Arc::new(tokio::sync::Semaphore::new(
                    MAX_CONCURRENT_SMTP_SENDS,
                )),
            }),
            init_error: None,
        }
    }

    pub fn disabled() -> Self {
        Self {
            inner: None,
            init_error: None,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.is_some()
    }

    pub(super) async fn send_raw(
        &self,
        to_name: &str,
        to_email: &str,
        subject: &str,
        body_html: &str,
    ) -> Result<(), String> {
        let Some(ref inner) = self.inner else {
            return Err(self
                .init_error
                .clone()
                .unwrap_or_else(|| "SMTP not configured".to_string()));
        };
        let clean_subject = sanitize_header_text(subject);
        let to =
            mailbox(to_name, to_email).map_err(|e| format!("Invalid recipient address: {e}"))?;
        let email = Message::builder()
            .from(inner.from.clone())
            .to(to)
            .subject(&clean_subject)
            .header(ContentType::TEXT_HTML)
            .body(body_html.to_string())
            .map_err(|e| format!("Failed to build email: {e}"))?;
        let _permit = inner
            .semaphore
            .acquire()
            .await
            .map_err(|_| "SMTP mailer semaphore closed".to_string())?;
        inner
            .transport
            .send(email)
            .await
            .map(|_| ())
            .map_err(|e| format!("{e}"))
    }
}

/// Send a letter using the shared mailer and record it in `email_logs`.
#[allow(clippy::too_many_arguments)]
pub async fn send_email(
    mailer: &SharedMailer,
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
    let clean_subject = sanitize_header_text(subject);
    let clean_name = sanitize_header_text(recipient_name);
    let _ = mailbox(&clean_name, recipient_email).map_err(|_| {
        AppError::Validation(format!("{recipient_email} is not a valid email address"))
    })?;

    if !config.smtp_enabled() || !mailer.is_enabled() {
        let log = email_logs::insert_with_delivery_state(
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
        .await?;
        tracing::warn!("SMTP not configured, email logged but not sent: {}", log.id);
        return Ok(log);
    }

    let log = email_logs::insert_with_delivery_state(
        pool,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        &clean_name,
        &clean_subject,
        body_html,
        "pending",
        None,
        1,
        3,
        Some(OffsetDateTime::now_utc() + time::Duration::minutes(5)),
        created_by,
    )
    .await?;

    match mailer
        .send_raw(&clean_name, recipient_email, &clean_subject, body_html)
        .await
    {
        Ok(()) => {
            let log = email_logs::mark_sent(pool, log.id).await?.unwrap_or(log);
            tracing::info!(
                "Email sent successfully: {} to {}",
                log.id,
                crate::core::redact::email(recipient_email)
            );
            Ok(log)
        }
        Err(error_msg) => {
            let next_retry = OffsetDateTime::now_utc() + time::Duration::seconds(60);
            let safe_err = redact_smtp_error(&error_msg);
            let log = email_logs::schedule_retry(pool, log.id, 1, next_retry, safe_err)
                .await?
                .unwrap_or(log);
            tracing::warn!(
                email_id = %log.id,
                error = %error_msg,
                "Initial SMTP delivery failed; queued in outbox for retry"
            );
            Ok(log)
        }
    }
}
