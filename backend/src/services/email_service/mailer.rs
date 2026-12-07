use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use lettre::address::AddressError;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::templates::{redact_smtp_error, sanitize_header_text};
use crate::core::config::AppConfig;
use crate::core::error::{AppError, AppResult};
use crate::core::upload_path;
use crate::models::email::EmailLog;
use crate::repositories::email_logs;
use crate::services::upload_service;

const MAX_LETTER_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;
const MAX_OUTBOX_CACHE_BYTES: usize = 16 * 1024 * 1024;
const OUTBOX_ATTACHMENT_TTL: Duration = Duration::from_secs(600);

#[derive(Clone)]
pub struct EmailAttachment {
    pub filename: String,
    pub content_type: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Default, Clone)]
pub struct EmailOptions<'a> {
    pub cc_emails: Option<&'a str>,
    pub bcc_emails: Option<&'a str>,
    pub reply_to: Option<&'a str>,
    pub attachment: Option<EmailAttachment>,
}

struct CachedOutboxAttachment {
    expires_at: Instant,
    attachment: EmailAttachment,
}

static OUTBOX_ATTACHMENTS: LazyLock<Mutex<HashMap<Uuid, CachedOutboxAttachment>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn store_outbox_attachment(log_id: Uuid, attachment: EmailAttachment) {
    let now = Instant::now();
    if let Ok(mut guard) = OUTBOX_ATTACHMENTS.lock() {
        guard.retain(|_, v| v.expires_at > now);
        // Count unique backing buffers (`Arc::as_ptr` as usize) so 100 bulk
        // recipients sharing one `Arc<[u8]>` count once toward the 16 MiB cap.
        let mut seen_ptrs = HashSet::new();
        let mut total_bytes = 0usize;
        for cached in guard.values() {
            let ptr = cached.attachment.bytes.as_ptr() as usize;
            if seen_ptrs.insert(ptr) {
                total_bytes = total_bytes.saturating_add(cached.attachment.bytes.len());
            }
        }
        let incoming_ptr = attachment.bytes.as_ptr() as usize;
        let projected = if seen_ptrs.contains(&incoming_ptr) {
            total_bytes
        } else {
            total_bytes.saturating_add(attachment.bytes.len())
        };
        if projected > MAX_OUTBOX_CACHE_BYTES {
            return;
        }
        guard.insert(
            log_id,
            CachedOutboxAttachment {
                expires_at: now + OUTBOX_ATTACHMENT_TTL,
                attachment,
            },
        );
    }
}

pub(super) fn get_outbox_attachment(log_id: Uuid) -> Option<EmailAttachment> {
    let now = Instant::now();
    let mut guard = OUTBOX_ATTACHMENTS.lock().ok()?;
    guard.retain(|_, v| v.expires_at > now);
    guard.get(&log_id).map(|v| v.attachment.clone())
}

pub(super) fn remove_outbox_attachment(log_id: Uuid) {
    let now = Instant::now();
    if let Ok(mut guard) = OUTBOX_ATTACHMENTS.lock() {
        guard.retain(|_, v| v.expires_at > now);
        guard.remove(&log_id);
        if guard.is_empty() && guard.capacity() > 64 {
            guard.shrink_to_fit();
        }
    }
}

pub fn html_to_plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    let mut skip_block: Option<&'static str> = None;

    for ch in html.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let tag = tag_buf.trim().to_ascii_lowercase();
                tag_buf.clear();
                let tag_name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("");
                if let Some(end_tag) = skip_block {
                    if tag.starts_with('/') && tag_name == end_tag {
                        skip_block = None;
                    }
                    continue;
                }
                if !tag.starts_with('/') && matches!(tag_name, "script" | "style") {
                    skip_block = Some(if tag_name == "script" {
                        "script"
                    } else {
                        "style"
                    });
                    continue;
                }
                if tag_name == "br"
                    || (tag.starts_with('/')
                        && matches!(
                            tag_name,
                            "p" | "div" | "tr" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                        ))
                {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                } else if !tag.starts_with('/') && tag_name == "li" {
                    out.push_str("- ");
                } else if matches!(tag_name, "td" | "th") && tag.starts_with('/') {
                    out.push(' ');
                }
            } else {
                tag_buf.push(ch);
            }
            continue;
        }
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if skip_block.is_some() {
            continue;
        }
        out.push(ch);
    }

    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'");

    decoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn normalize_address_list(raw: Option<&str>, field_label: &str) -> AppResult<Option<String>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut cleaned = Vec::new();
    for part in raw.split([',', ';']) {
        let addr_str = sanitize_header_text(part.trim());
        if addr_str.is_empty() {
            continue;
        }
        let _: Address = addr_str.parse().map_err(|_| {
            AppError::Validation(format!("Invalid {field_label} address: {addr_str}"))
        })?;
        cleaned.push(addr_str);
    }
    if cleaned.len() > 20 {
        return Err(AppError::Validation(format!(
            "Maximum 20 {field_label} addresses allowed per email"
        )));
    }
    if cleaned.is_empty() {
        Ok(None)
    } else {
        Ok(Some(cleaned.join(", ")))
    }
}

pub fn normalize_reply_to(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let clean = sanitize_header_text(raw);
    let _: Address = clean
        .parse()
        .map_err(|_| AppError::Validation(format!("Invalid reply_to address: {clean}")))?;
    Ok(Some(clean))
}

fn parse_mailboxes(raw: Option<&str>) -> Result<Vec<Mailbox>, String> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for part in raw.split([',', ';']) {
        let addr_str = sanitize_header_text(part.trim());
        if addr_str.is_empty() {
            continue;
        }
        let mb =
            mailbox("", &addr_str).map_err(|e| format!("Invalid address '{addr_str}': {e}"))?;
        out.push(mb);
    }
    Ok(out)
}

fn content_type_for_filename(filename: &str) -> String {
    match upload_service::extension_of(filename).as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    }
    .to_string()
}

pub async fn load_company_attachment(
    pool: &PgPool,
    access: &crate::models::upload::UploadAccess,
    attachment_url: Option<&str>,
    override_filename: Option<&str>,
) -> AppResult<Option<EmailAttachment>> {
    let Some(url) = attachment_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    upload_service::ensure_upload_attach_authorized(pool, access, Some(url), false).await?;
    read_company_attachment_file(url, override_filename).await
}

/// Reload an attachment already persisted on an `email_logs` outbox row during
/// background retry delivery (original upload authorization ran at enqueue time).
pub(super) async fn load_verified_outbox_attachment(
    pool: &PgPool,
    company_id: Uuid,
    attachment_url: Option<&str>,
    override_filename: Option<&str>,
) -> AppResult<Option<EmailAttachment>> {
    let Some(url) = attachment_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    upload_service::ensure_upload_belongs_to_company(pool, company_id, Some(url)).await?;
    read_company_attachment_file(url, override_filename).await
}

async fn read_company_attachment_file(
    url: &str,
    override_filename: Option<&str>,
) -> AppResult<Option<EmailAttachment>> {
    let stored_name = url
        .strip_prefix(upload_path::UPLOAD_URL_PREFIX)
        .ok_or_else(|| AppError::BadRequest("Invalid attachment URL".into()))?;
    let raw_path = upload_path::stored_path(stored_name)?;
    let path = upload_path::confine_existing_file(&raw_path)
        .map_err(|_| AppError::BadRequest("Uploaded attachment file was not found".into()))?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| AppError::BadRequest("Uploaded attachment file was not found".into()))?;
    if bytes.len() > MAX_LETTER_ATTACHMENT_BYTES {
        return Err(AppError::BadRequest(
            "Email attachment must be 5 MB or smaller".into(),
        ));
    }
    let filename = override_filename
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_header_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| stored_name.to_string());
    let content_type = content_type_for_filename(stored_name);
    Ok(Some(EmailAttachment {
        filename,
        content_type,
        bytes: Arc::from(bytes),
    }))
}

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
    let port = config.smtp_port.unwrap_or(587);
    let transport_builder = if port == 465 {
        AsyncSmtpTransport::<Tokio1Executor>::relay(smtp_host)
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(smtp_host)
    };
    let mut builder = transport_builder
        .map_err(|e| AppError::Internal(format!("SMTP connection error: {}", e)))?
        .port(port)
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
        self.send_raw_with_options(
            to_name,
            to_email,
            subject,
            body_html,
            &EmailOptions::default(),
        )
        .await
    }

    pub(super) async fn send_raw_with_options(
        &self,
        to_name: &str,
        to_email: &str,
        subject: &str,
        body_html: &str,
        options: &EmailOptions<'_>,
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
        let mut msg_builder = Message::builder()
            .from(inner.from.clone())
            .to(to)
            .subject(&clean_subject);

        for cc in parse_mailboxes(options.cc_emails)? {
            msg_builder = msg_builder.cc(cc);
        }
        for bcc in parse_mailboxes(options.bcc_emails)? {
            msg_builder = msg_builder.bcc(bcc);
        }
        if let Some(reply_to_raw) = options.reply_to.map(str::trim).filter(|s| !s.is_empty()) {
            let clean_rt = sanitize_header_text(reply_to_raw);
            let rt_mb = mailbox("", &clean_rt)
                .map_err(|e| format!("Invalid reply-to address '{clean_rt}': {e}"))?;
            msg_builder = msg_builder.reply_to(rt_mb);
        }

        let plain = html_to_plain_text(body_html);
        let alt = MultiPart::alternative()
            .singlepart(SinglePart::plain(plain))
            .singlepart(SinglePart::html(body_html.to_string()));

        let email = if let Some(ref att) = options.attachment {
            let ct = ContentType::parse(&att.content_type)
                .unwrap_or_else(|_| ContentType::parse("application/octet-stream").unwrap());
            let attachment = Attachment::new(att.filename.clone()).body(att.bytes.to_vec(), ct);
            let mixed = MultiPart::mixed().multipart(alt).singlepart(attachment);
            msg_builder
                .multipart(mixed)
                .map_err(|e| format!("Failed to build multipart email: {e}"))?
        } else {
            msg_builder
                .multipart(alt)
                .map_err(|e| format!("Failed to build email: {e}"))?
        };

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

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn send_raw_with_attachment(
        &self,
        to_name: &str,
        to_email: &str,
        subject: &str,
        body_html: &str,
        attachment_filename: &str,
        attachment_content_type: &str,
        attachment_bytes: Vec<u8>,
    ) -> Result<(), String> {
        let opts = EmailOptions {
            attachment: Some(EmailAttachment {
                filename: attachment_filename.to_string(),
                content_type: attachment_content_type.to_string(),
                bytes: attachment_bytes.into(),
            }),
            ..Default::default()
        };
        self.send_raw_with_options(to_name, to_email, subject, body_html, &opts)
            .await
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
    send_letter_email(
        mailer,
        config,
        pool,
        company_id,
        employee_id,
        template_id,
        letter_type,
        recipient_email,
        recipient_name,
        subject,
        body_html,
        EmailOptions::default(),
        created_by,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn send_letter_email(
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
    options: EmailOptions<'_>,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let clean_subject = sanitize_header_text(subject);
    let clean_name = sanitize_header_text(recipient_name);
    let _ = mailbox(&clean_name, recipient_email).map_err(|_| {
        AppError::Validation(format!("{recipient_email} is not a valid email address"))
    })?;
    let cc_norm = normalize_address_list(options.cc_emails, "CC")?;
    let bcc_norm = normalize_address_list(options.bcc_emails, "BCC")?;
    let reply_to_norm = normalize_reply_to(options.reply_to)?;
    let attachment_filename = options
        .attachment
        .as_ref()
        .map(|a| sanitize_header_text(&a.filename));

    if !config.smtp_enabled() || !mailer.is_enabled() {
        let log = email_logs::insert_with_delivery_state_and_options(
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
            cc_norm.as_deref(),
            bcc_norm.as_deref(),
            reply_to_norm.as_deref(),
            attachment_filename.as_deref(),
            None,
            created_by,
        )
        .await?;
        tracing::warn!("SMTP not configured, email logged but not sent: {}", log.id);
        return Ok(log);
    }

    let log = email_logs::insert_with_delivery_state_and_options(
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
        cc_norm.as_deref(),
        bcc_norm.as_deref(),
        reply_to_norm.as_deref(),
        attachment_filename.as_deref(),
        None,
        created_by,
    )
    .await?;

    let send_opts = EmailOptions {
        cc_emails: cc_norm.as_deref(),
        bcc_emails: bcc_norm.as_deref(),
        reply_to: reply_to_norm.as_deref(),
        attachment: options.attachment,
    };

    match mailer
        .send_raw_with_options(
            &clean_name,
            recipient_email,
            &clean_subject,
            body_html,
            &send_opts,
        )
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
            if let Some(att) = send_opts.attachment {
                store_outbox_attachment(log.id, att);
            }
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
