use sqlx::PgPool;
use uuid::Uuid;

use super::mailer::{SharedMailer, mailbox};
use super::templates::{escape_html, redact_smtp_error, sanitize_header_text};
use crate::core::config::AppConfig;
use crate::core::error::{AppError, AppResult};
use crate::models::email::EmailLog;
use crate::repositories::{email_logs, notification_preferences, users};

pub async fn should_email_employee(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    category: &str,
) -> bool {
    let Ok(Some(user_id)) = users::active_id_for_employee(pool, employee_id).await else {
        return true;
    };
    let Ok(map) =
        notification_preferences::get_channels_for_users(pool, company_id, &[user_id], category)
            .await
    else {
        return true;
    };
    map.get(&user_id).is_none_or(|&(_, _, email)| email)
}

pub fn rejection_email_html(
    employee_name: &str,
    company_name: &str,
    request_type: &str,
    details: &[(&str, &str)],
    notes: Option<&str>,
) -> String {
    let note_section = match notes.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => format!(
            r#"<p style="font-size: 13px; color: #991b1b; background: #fef2f2; padding: 10px 14px; border-radius: 8px;"><strong>Reason:</strong> {}</p>"#,
            escape_html(n)
        ),
        None => String::new(),
    };
    let req_escaped = escape_html(request_type);
    let req_lower = escape_html(&request_type.to_lowercase());
    let employee_name = escape_html(employee_name);
    let company_name = escape_html(company_name);
    let details_html = details
        .iter()
        .map(|(k, v)| format!("<strong>{}:</strong> {}", escape_html(k), escape_html(v)))
        .collect::<Vec<_>>()
        .join("<br>");

    format!(
        r#"<!DOCTYPE html>
<html>
<head><meta charset="utf-8"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px; color: #333;">
  <div style="background: #000; color: #fff; padding: 24px; border-radius: 12px 12px 0 0; text-align: center;">
    <h1 style="margin: 0; font-size: 24px;">{req_escaped} Not Approved</h1>
  </div>
  <div style="border: 1px solid #e5e7eb; border-top: none; padding: 24px; border-radius: 0 0 12px 12px;">
    <p>Dear <strong>{employee_name}</strong>,</p>
    <p>Your {req_lower} request has been <span style="color: #dc2626; font-weight: 600;">declined</span>.</p>
    <div style="background: #f9fafb; border: 1px solid #e5e7eb; border-radius: 8px; padding: 16px; margin: 16px 0;">
      <p style="margin: 0; font-size: 14px;">{details_html}</p>
    </div>
    {note_section}
    <p style="margin-top: 24px;">Best regards,<br><strong>{company_name} HR Team</strong></p>
  </div>
  <p style="text-align: center; font-size: 12px; color: #9ca3af; margin-top: 16px;">
    This is an automated message from PayrollMY.
  </p>
</body>
</html>"#
    )
}

pub async fn dispatch_shift_published_emails(
    mailer: &SharedMailer,
    config: &AppConfig,
    pool: &PgPool,
    company_id: Uuid,
    employee_ids: &[Uuid],
    summary: &str,
    actor_id: Uuid,
) {
    if employee_ids.is_empty() || !mailer.is_enabled() {
        return;
    }
    let Ok(company) = crate::services::company_service::get_company(pool, company_id).await else {
        return;
    };
    for &emp_id in employee_ids {
        if !should_email_employee(pool, company_id, emp_id, "shifts").await {
            continue;
        }
        let Ok(Some(emp)) =
            crate::repositories::reads::approvals::employee_email_info(pool, emp_id).await
        else {
            continue;
        };
        let Some(recipient_email) = emp.email.as_deref().filter(|e| !e.trim().is_empty()) else {
            continue;
        };
        let body = shift_published_email_html(
            &emp.full_name,
            &company.name,
            summary,
            &config.frontend_url,
        );
        let _ = crate::services::email_service::enqueue_email_with_mailer(
            mailer,
            pool,
            company_id,
            Some(emp_id),
            None,
            "shift_published",
            recipient_email,
            &emp.full_name,
            "Work Schedule Updated",
            &body,
            actor_id,
        )
        .await;
    }
}

pub fn shift_published_email_html(
    employee_name: &str,
    company_name: &str,
    summary: &str,
    portal_url: &str,
) -> String {
    let employee_name = escape_html(employee_name);
    let company_name = escape_html(company_name);
    let summary = escape_html(summary);
    let shifts_url = escape_html(&format!(
        "{}/portal/shifts",
        portal_url.trim_end_matches('/')
    ));
    format!(
        r#"<!DOCTYPE html>
<html>
<head><meta charset="utf-8"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px; color: #333;">
  <div style="background: #000; color: #fff; padding: 24px; border-radius: 12px 12px 0 0; text-align: center;">
    <h1 style="margin: 0; font-size: 24px;">Work Schedule Updated</h1>
  </div>
  <div style="border: 1px solid #e5e7eb; border-top: none; padding: 24px; border-radius: 0 0 12px 12px;">
    <p>Hi <strong>{employee_name}</strong>,</p>
    <p>{summary}</p>
    <p style="text-align: center; margin: 24px 0;">
      <a href="{shifts_url}" style="background: #000; color: #fff; padding: 12px 32px; border-radius: 8px; text-decoration: none; font-weight: 600; display: inline-block;">
        View My Shifts
      </a>
    </p>
    <p style="margin-top: 24px;">Best regards,<br><strong>{company_name} HR Team</strong></p>
  </div>
  <p style="text-align: center; font-size: 12px; color: #9ca3af; margin-top: 16px;">
    This is an automated message from PayrollMY.
  </p>
</body>
</html>"#
    )
}

pub fn password_reset_html(user_name: &str, reset_url: &str) -> String {
    let user_name = escape_html(user_name);
    let reset_url = escape_html(reset_url);
    format!(
        r#"<!DOCTYPE html>
<html>
<head><meta charset="utf-8"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px; color: #333;">
  <div style="background: #000; color: #fff; padding: 24px; border-radius: 12px 12px 0 0; text-align: center;">
    <h1 style="margin: 0; font-size: 24px;">Password Reset</h1>
  </div>
  <div style="border: 1px solid #e5e7eb; border-top: none; padding: 24px; border-radius: 0 0 12px 12px;">
    <p>Hi <strong>{user_name}</strong>,</p>
    <p>We received a request to reset your password. Click the button below to set a new password:</p>
    <p style="text-align: center; margin: 24px 0;">
      <a href="{reset_url}" style="background: #000; color: #fff; padding: 12px 32px; border-radius: 8px; text-decoration: none; font-weight: 600; display: inline-block;">
        Reset Password
      </a>
    </p>
    <p style="font-size: 13px; color: #6b7280;">This link will expire in 1 hour. If you didn't request this, you can safely ignore this email.</p>
  </div>
  <p style="text-align: center; font-size: 12px; color: #9ca3af; margin-top: 16px;">
    This is an automated message from PayrollMY.
  </p>
</body>
</html>"#,
        user_name = user_name,
        reset_url = reset_url,
    )
}

// ── Welcome Email ──────────────────────────────────────────────────────

// ── Approval Notification Email ───────────────────────────────────────

pub fn approval_email_html(
    employee_name: &str,
    company_name: &str,
    approval_type: &str, // "Leave", "Claim"
    details: &[(&str, &str)],
    extra_note: &str, // e.g. "A salary deduction will be applied..." or ""
) -> String {
    let extra_section = if extra_note.is_empty() {
        String::new()
    } else {
        format!(
            r#"<p style="font-size: 13px; color: #d97706; background: #fffbeb; padding: 10px 14px; border-radius: 8px;">{}</p>"#,
            escape_html(extra_note)
        )
    };

    let approval_type_escaped = escape_html(approval_type);
    let approval_type_lower = escape_html(&approval_type.to_lowercase());
    let employee_name = escape_html(employee_name);
    let details = details
        .iter()
        .map(|(label, value)| {
            format!(
                "<strong>{}:</strong> {}",
                escape_html(label),
                escape_html(value)
            )
        })
        .collect::<Vec<_>>()
        .join("<br>");
    let company_name = escape_html(company_name);

    format!(
        r#"<!DOCTYPE html>
<html>
<head><meta charset="utf-8"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px; color: #333;">
  <div style="background: #000; color: #fff; padding: 24px; border-radius: 12px 12px 0 0; text-align: center;">
    <h1 style="margin: 0; font-size: 24px;">{approval_type_escaped} Approved</h1>
  </div>
  <div style="border: 1px solid #e5e7eb; border-top: none; padding: 24px; border-radius: 0 0 12px 12px;">
    <p>Dear <strong>{employee_name}</strong>,</p>
    <p>Your {approval_type_lower} request has been <span style="color: #059669; font-weight: 600;">approved</span>.</p>
    <div style="background: #f9fafb; border: 1px solid #e5e7eb; border-radius: 8px; padding: 16px; margin: 16px 0;">
      <p style="margin: 0; font-size: 14px;">{details}</p>
    </div>
    {extra_section}
    <p style="margin-top: 24px;">Best regards,<br><strong>{company_name} HR Team</strong></p>
  </div>
  <p style="text-align: center; font-size: 12px; color: #9ca3af; margin-top: 16px;">
    This is an automated message from PayrollMY.
  </p>
</body>
</html>"#,
    )
}

/// What the stored copy of a welcome letter shows where the password was.
pub const WELCOME_LOG_PASSWORD_PLACEHOLDER: &str =
    "(initial password sent to the employee — not recorded)";

/// The welcome letter as the employee receives it, credential included.
pub fn default_welcome_html(
    employee_name: &str,
    company_name: &str,
    frontend_url: &str,
    login_email: &str,
    default_password: &str,
) -> String {
    welcome_html(
        employee_name,
        company_name,
        frontend_url,
        login_email,
        default_password,
    )
}

/// The copy of the welcome letter kept in `email_logs`.
///
/// Identical to the sent message except for the password cell. The initial
/// password *is* the employee's IC number, and `email_logs` is readable by
/// every role holding `ViewEmailLogs` — including `exec`, whose view of the
/// employee record has `ic_number` stripped for exactly this reason. The log
/// still proves what was sent, to whom, and when; only the credential is
/// withheld.
pub fn welcome_log_html(
    employee_name: &str,
    company_name: &str,
    frontend_url: &str,
    login_email: &str,
) -> String {
    welcome_html(
        employee_name,
        company_name,
        frontend_url,
        login_email,
        WELCOME_LOG_PASSWORD_PLACEHOLDER,
    )
}

/// Compose and send the welcome letter for a freshly provisioned portal account.
///
/// Always stores the password-redacted body in `email_logs` with `max_attempts = 1`
/// so the DB outbox worker can never re-send a redacted letter; when SMTP is
/// enabled, transient retries happen solely in-memory with the credential.
#[allow(clippy::too_many_arguments)]
pub async fn send_welcome_email(
    mailer: &SharedMailer,
    config: &AppConfig,
    pool: &PgPool,
    company_id: Uuid,
    company_name: &str,
    employee_id: Uuid,
    employee_name: &str,
    login_email: &str,
    default_password: &str,
    created_by: Uuid,
) -> AppResult<EmailLog> {
    let clean_subject = sanitize_header_text(&format!("Welcome to {} - PayrollMY", company_name));
    let clean_name = sanitize_header_text(employee_name);
    let _ = mailbox(&clean_name, login_email)
        .map_err(|_| AppError::Validation(format!("{login_email} is not a valid email address")))?;

    let body_html = default_welcome_html(
        employee_name,
        company_name,
        &config.frontend_url,
        login_email,
        default_password,
    );
    let stored_body_html = welcome_log_html(
        employee_name,
        company_name,
        &config.frontend_url,
        login_email,
    );

    // Notice `next_retry_at = NULL` and `max_attempts = 1`: DB outbox never
    // picks up redacted welcome logs; retries run in-memory below.
    if !config.smtp_enabled() || !mailer.is_enabled() {
        return email_logs::insert_with_delivery_state(
            pool,
            company_id,
            Some(employee_id),
            None,
            "welcome",
            login_email,
            &clean_name,
            &clean_subject,
            &stored_body_html,
            "failed",
            Some("SMTP not configured"),
            0,
            1,
            None,
            created_by,
        )
        .await;
    }

    let log = email_logs::insert_with_delivery_state(
        pool,
        company_id,
        Some(employee_id),
        None,
        "welcome",
        login_email,
        &clean_name,
        &clean_subject,
        &stored_body_html,
        "pending",
        None,
        0,
        1,
        None,
        created_by,
    )
    .await?;

    let mailer = mailer.clone();
    let pool = pool.clone();
    let log_id = log.id;
    let to_email = login_email.to_string();
    let subject = clean_subject;
    tokio::spawn(async move {
        const BACKOFF_SECS: [u64; 3] = [0, 5, 20];
        let mut last_err = String::new();
        for delay in BACKOFF_SECS {
            if delay > 0 {
                tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
            }
            match mailer
                .send_raw(&clean_name, &to_email, &subject, &body_html)
                .await
            {
                Ok(()) => {
                    let _ = email_logs::mark_sent(&pool, log_id).await;
                    tracing::info!(
                        email_id = %log_id,
                        to = %crate::core::redact::email(&to_email),
                        "Welcome email sent"
                    );
                    return;
                }
                Err(err) => {
                    last_err = err;
                }
            }
        }
        let safe_err = redact_smtp_error(&last_err);
        let _ = email_logs::mark_failed(&pool, log_id, safe_err).await;
        tracing::error!(
            email_id = %log_id,
            error = %last_err,
            "Failed to send welcome email after retries"
        );
    });

    Ok(log)
}

fn welcome_html(
    employee_name: &str,
    company_name: &str,
    frontend_url: &str,
    login_email: &str,
    password_cell: &str,
) -> String {
    let employee_name = escape_html(employee_name);
    let company_name = escape_html(company_name);
    let frontend_url = escape_html(frontend_url.trim_end_matches('/'));
    let login_email = escape_html(login_email);
    let password_cell = escape_html(password_cell);
    format!(
        r#"<!DOCTYPE html>
<html>
<head><meta charset="utf-8"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px; color: #333;">
  <div style="background: #000; color: #fff; padding: 24px; border-radius: 12px 12px 0 0; text-align: center;">
    <h1 style="margin: 0; font-size: 24px;">Welcome to {company_name}</h1>
  </div>
  <div style="border: 1px solid #e5e7eb; border-top: none; padding: 24px; border-radius: 0 0 12px 12px;">
    <p>Dear <strong>{employee_name}</strong>,</p>
    <p>Welcome aboard! We're excited to have you join the team at <strong>{company_name}</strong>.</p>
    <p>An account has been created for you. Here are your login details:</p>
    <div style="background: #f9fafb; border: 1px solid #e5e7eb; border-radius: 8px; padding: 16px; margin: 16px 0;">
      <table style="width: 100%; border-collapse: collapse;">
        <tr>
          <td style="padding: 4px 8px; color: #6b7280; font-size: 14px;">Email</td>
          <td style="padding: 4px 8px; font-weight: 600; font-size: 14px;">{login_email}</td>
        </tr>
        <tr>
          <td style="padding: 4px 8px; color: #6b7280; font-size: 14px;">Password</td>
          <td style="padding: 4px 8px; font-weight: 600; font-family: monospace; font-size: 14px;">{password_cell}</td>
        </tr>
      </table>
    </div>
    <p style="font-size: 13px; color: #d97706; background: #fffbeb; padding: 10px 14px; border-radius: 8px;">You will be asked to change your password on first login.</p>
    <p>You can access the employee portal to view your payslips, submit leave requests, claims, and more:</p>
    <p style="text-align: center; margin: 24px 0;">
      <a href="{frontend_url}/login" style="background: #000; color: #fff; padding: 12px 32px; border-radius: 8px; text-decoration: none; font-weight: 600; display: inline-block;">
        Login to Employee Portal
      </a>
    </p>
    <p>If you have any questions, please reach out to your HR department.</p>
    <p style="margin-top: 24px;">Best regards,<br><strong>{company_name} HR Team</strong></p>
  </div>
  <p style="text-align: center; font-size: 12px; color: #9ca3af; margin-top: 16px;">
    This is an automated message from PayrollMY.
  </p>
</body>
</html>"#,
        company_name = company_name,
        employee_name = employee_name,
        frontend_url = frontend_url,
        login_email = login_email,
        password_cell = password_cell,
    )
}
