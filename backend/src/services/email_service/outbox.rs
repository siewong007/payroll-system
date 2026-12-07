use std::collections::HashSet;

use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::mailer::{
    EmailOptions, SharedMailer, get_outbox_attachment, load_company_attachment,
    load_verified_outbox_attachment, mailbox, normalize_address_list, normalize_reply_to,
    remove_outbox_attachment, store_outbox_attachment,
};
use super::templates::{
    LetterVariables, employee_letter_variables, ensure_letter_variable_permissions,
    redact_smtp_error, sanitize_header_text, substitute_letter_variables,
    substitute_letter_variables_html,
};
use crate::core::config::AppConfig;
use crate::core::error::{AppError, AppResult};
use crate::models::email::{
    BulkLetterFailure, EmailLog, EmailLogSummary, SendBulkLettersRequest, SendBulkLettersResponse,
};
use crate::repositories::email_logs;
use crate::services::audit_service::{self, AuditRequestMeta};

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
        let send_res = if let Some(item_id) = row.payslip_item_id {
            match crate::services::payslip_pdf_service::generate_payslip_pdf_by_item_id(
                pool, item_id,
            )
            .await
            {
                Ok((pdf_bytes, filename)) => {
                    mailer
                        .send_raw_with_attachment(
                            recipient_name,
                            &row.recipient_email,
                            &row.subject,
                            &row.body_html,
                            &filename,
                            "application/pdf",
                            pdf_bytes,
                        )
                        .await
                }
                Err(e) => Err(format!("Payslip PDF render error: {e}")),
            }
        } else {
            let att_res = match get_outbox_attachment(row.id) {
                Some(att) => Ok(Some(att)),
                None => match row.attachment_upload_url.as_deref() {
                    Some(url) => load_verified_outbox_attachment(
                        pool,
                        row.company_id,
                        Some(url),
                        row.attachment_filename.as_deref(),
                    )
                    .await
                    .map_err(|e| format!("Attachment reload failed: {}", e.client_response().1)),
                    None => Ok(None),
                },
            };
            match att_res {
                Ok(att) => {
                    let opts = EmailOptions {
                        cc_emails: row.cc_emails.as_deref(),
                        bcc_emails: row.bcc_emails.as_deref(),
                        reply_to: row.reply_to.as_deref(),
                        attachment: att,
                    };
                    mailer
                        .send_raw_with_options(
                            recipient_name,
                            &row.recipient_email,
                            &row.subject,
                            &row.body_html,
                            &opts,
                        )
                        .await
                }
                Err(err) => Err(err),
            }
        };
        match send_res {
            Ok(()) => {
                remove_outbox_attachment(row.id);
                email_logs::mark_sent(pool, row.id).await?;
                sent += 1;
            }
            Err(err) => {
                failed += 1;
                let safe_err = redact_smtp_error(&err);
                if row.attempts >= row.max_attempts {
                    remove_outbox_attachment(row.id);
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

#[allow(clippy::too_many_arguments)]
pub async fn send_bulk_letters(
    mailer: &SharedMailer,
    pool: &PgPool,
    company_id: Uuid,
    req: SendBulkLettersRequest,
    hide_privileged: bool,
    allow_payroll: bool,
    allow_personal: bool,
    upload_access: &crate::models::upload::UploadAccess,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<SendBulkLettersResponse> {
    ensure_letter_variable_permissions(
        &req.subject,
        &req.body_html,
        allow_payroll,
        allow_personal,
    )?;
    if req.employee_ids.is_empty() {
        return Err(AppError::BadRequest(
            "Select at least one employee to send bulk letters.".into(),
        ));
    }
    let mut seen = HashSet::with_capacity(req.employee_ids.len());
    let mut emp_ids = Vec::with_capacity(req.employee_ids.len());
    for id in req.employee_ids {
        if seen.insert(id) {
            emp_ids.push(id);
        }
    }
    if emp_ids.len() > 100 {
        return Err(AppError::BadRequest(
            "Bulk letters are limited to 100 employees per request.".into(),
        ));
    }

    let cc_norm = normalize_address_list(req.cc_emails.as_deref(), "CC")?;
    let bcc_norm = normalize_address_list(req.bcc_emails.as_deref(), "BCC")?;
    let reply_to_norm = normalize_reply_to(req.reply_to.as_deref())?;
    let attachment = load_company_attachment(
        pool,
        upload_access,
        req.attachment_url.as_deref(),
        req.attachment_filename.as_deref(),
    )
    .await?;
    let attachment_filename = attachment.as_ref().map(|a| a.filename.clone());
    let normalized_attachment_url = attachment.as_ref().and_then(|_| {
        req.attachment_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    });

    let company = crate::services::company_service::get_company(pool, company_id).await?;
    let today = crate::services::attendance_service::company_today(pool, company_id).await;
    let smtp_active = mailer.is_enabled();

    let mut queued = 0usize;
    let mut skipped = 0usize;
    let mut errors = Vec::new();

    for emp_id in emp_ids {
        let emp = match crate::services::employee_service::get_visible_employee(
            pool,
            emp_id,
            company_id,
            hide_privileged,
        )
        .await
        {
            Ok(e) => e,
            Err(err) => {
                errors.push(BulkLetterFailure {
                    employee_id: emp_id,
                    error: err.client_response().1,
                });
                continue;
            }
        };
        if emp.archived_at.is_some() {
            errors.push(BulkLetterFailure {
                employee_id: emp_id,
                error: "Cannot send bulk letters to an archived employee".into(),
            });
            continue;
        }

        let Some(recipient_email) = emp
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            skipped += 1;
            continue;
        };
        let clean_name = sanitize_header_text(&emp.full_name);
        if mailbox(&clean_name, recipient_email).is_err() {
            errors.push(BulkLetterFailure {
                employee_id: emp_id,
                error: format!("{recipient_email} is not a valid email address"),
            });
            continue;
        }

        let (basic_salary, ic_number, date_resigned, today_date, company_address, probation_end) =
            employee_letter_variables(&emp, &company, today);
        let effective_basic_salary = if allow_payroll { &basic_salary } else { "" };
        let effective_ic_number = if allow_personal { &ic_number } else { "" };
        let date_joined = emp.date_joined.to_string();
        let vars = LetterVariables {
            employee_name: &emp.full_name,
            employee_number: &emp.employee_number,
            employee_email: recipient_email,
            designation: emp.designation.as_deref().unwrap_or(""),
            department: emp.department.as_deref().unwrap_or(""),
            date_joined: &date_joined,
            company_name: &company.name,
            basic_salary: effective_basic_salary,
            ic_number: effective_ic_number,
            date_resigned: &date_resigned,
            today_date: &today_date,
            company_address: &company_address,
            probation_end_date: &probation_end,
        };
        let subject = sanitize_header_text(&substitute_letter_variables(&req.subject, &vars));
        let body_html = substitute_letter_variables_html(&req.body_html, &vars);

        let log_res = if smtp_active {
            email_logs::insert_queued_with_options(
                pool,
                company_id,
                Some(emp.id),
                req.template_id,
                &req.letter_type,
                recipient_email,
                &clean_name,
                &subject,
                &body_html,
                cc_norm.as_deref(),
                bcc_norm.as_deref(),
                reply_to_norm.as_deref(),
                attachment_filename.as_deref(),
                normalized_attachment_url,
                actor_id,
            )
            .await
        } else {
            email_logs::insert_with_delivery_state_and_options(
                pool,
                company_id,
                Some(emp.id),
                req.template_id,
                &req.letter_type,
                recipient_email,
                &clean_name,
                &subject,
                &body_html,
                "failed",
                Some("SMTP not configured"),
                0,
                0,
                None,
                cc_norm.as_deref(),
                bcc_norm.as_deref(),
                reply_to_norm.as_deref(),
                attachment_filename.as_deref(),
                normalized_attachment_url,
                actor_id,
            )
            .await
        };

        match log_res {
            Ok(log) => {
                if smtp_active {
                    if let Some(ref att) = attachment {
                        store_outbox_attachment(log.id, att.clone());
                    }
                    queued += 1;
                } else {
                    errors.push(BulkLetterFailure {
                        employee_id: emp_id,
                        error: "SMTP not configured".into(),
                    });
                }
            }
            Err(err) => errors.push(BulkLetterFailure {
                employee_id: emp_id,
                error: err.client_response().1,
            }),
        }
    }

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "bulk_send",
        "letter",
        None,
        None,
        Some(serde_json::json!({
            "letter_type": req.letter_type,
            "queued": queued,
            "skipped": skipped,
            "error_count": errors.len(),
        })),
        Some(&format!("Queued {queued} bulk letter(s)")),
        audit_meta,
    )
    .await;

    Ok(SendBulkLettersResponse {
        queued,
        skipped,
        errors,
    })
}

pub async fn retry_email_log(
    pool: &PgPool,
    company_id: Uuid,
    log_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmailLogSummary> {
    let existing = email_logs::get_by_id(pool, log_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Email log not found".into()))?;
    if existing.status != "failed" {
        return Err(AppError::BadRequest(
            "Only failed emails can be retried.".into(),
        ));
    }
    if existing.max_attempts == 1 && existing.letter_type == "welcome" {
        return Err(AppError::BadRequest(
            "Welcome emails with redacted credentials cannot be retried; use Provision Account or Password Reset instead.".into(),
        ));
    }
    let updated = email_logs::requeue_failed(pool, log_id, company_id)
        .await?
        .ok_or_else(|| AppError::Conflict("Email log status changed before retry".into()))?;
    let summary = EmailLogSummary::from(updated);
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "retry",
        "email_log",
        Some(summary.id),
        None,
        Some(serde_json::json!({
            "letter_type": summary.letter_type,
            "recipient_email": summary.recipient_email,
        })),
        Some("Re-queued failed email for delivery"),
        audit_meta,
    )
    .await;
    Ok(summary)
}

pub async fn dispatch_run_payslip_emails(
    pool: &PgPool,
    mailer: &SharedMailer,
    company_id: Uuid,
    run_id: Uuid,
    actor_user_id: Uuid,
) -> AppResult<crate::models::payroll::PayslipEmailDispatchResponse> {
    let run = crate::repositories::payroll_runs::get_for_company(pool, run_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Payroll run not found".into()))?;
    if !matches!(run.status.as_str(), "approved" | "paid") {
        return Err(AppError::BadRequest(
            "Payslip emails are only available for approved or paid payroll runs".into(),
        ));
    }

    let targets =
        crate::repositories::reads::payslip::run_payslip_email_targets(pool, company_id, run_id)
            .await?;
    let smtp_disabled = !mailer.is_enabled();
    if smtp_disabled {
        let skipped_no_email = targets
            .iter()
            .filter(|t| {
                t.email
                    .as_deref()
                    .map(str::trim)
                    .is_none_or(|e| e.is_empty())
            })
            .count();
        return Ok(crate::models::payroll::PayslipEmailDispatchResponse {
            queued: 0,
            skipped_no_email,
            smtp_disabled: true,
        });
    }

    let company = crate::repositories::reads::payslip::company_by_id(pool, company_id).await?;
    let password_protected = company.payslip_pdf_password_mode == "ic_last6";
    let company_esc = ammonia::clean_text(&company.name);
    let subject = format!(
        "{} — Payslip for {:02}/{}",
        company.name, run.period_month, run.period_year
    );

    let mut queued = 0usize;
    let mut skipped_no_email = 0usize;
    for target in targets {
        let Some(email) = target
            .email
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
        else {
            skipped_no_email += 1;
            continue;
        };
        let clean_name = sanitize_header_text(&target.full_name);
        if mailbox(&clean_name, email).is_err() {
            skipped_no_email += 1;
            continue;
        }
        let name_esc = ammonia::clean_text(&target.full_name);
        let password_note = if password_protected {
            "<p>For your privacy, the attached PDF is password-protected using the <strong>last 6 digits/characters of your IC or Passport number</strong>.</p>"
        } else {
            ""
        };
        let body_html = format!(
            "<p>Dear {name_esc},</p><p>Please find attached your official payslip for <strong>{:02}/{}</strong> from {company_esc}.</p>{password_note}<p>You may also view and download your payslips anytime via the Employee Portal.</p>",
            run.period_month, run.period_year
        );

        email_logs::insert_queued_with_payslip(
            pool,
            company_id,
            target.employee_id,
            email,
            &clean_name,
            &subject,
            &body_html,
            target.payroll_item_id,
            actor_user_id,
        )
        .await?;
        queued += 1;
    }

    Ok(crate::models::payroll::PayslipEmailDispatchResponse {
        queued,
        skipped_no_email,
        smtp_disabled: false,
    })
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
