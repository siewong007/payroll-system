use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::email::{
    CreateEmailTemplateRequest, EmailLogSummary, EmailTemplate, UpdateEmailTemplateRequest,
};
use crate::repositories::{email_logs, email_templates};
use crate::services::audit_service::{self, AuditRequestMeta};

// ── Template CRUD ──────────────────────────────────────────────────────

pub async fn list_templates(
    pool: &PgPool,
    company_id: Uuid,
    letter_type: Option<&str>,
) -> AppResult<Vec<EmailTemplate>> {
    email_templates::list(pool, company_id, letter_type).await
}

pub async fn get_template(pool: &PgPool, id: Uuid, company_id: Uuid) -> AppResult<EmailTemplate> {
    email_templates::get(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Template not found".into()))
}

pub async fn create_template(
    pool: &PgPool,
    company_id: Uuid,
    mut req: CreateEmailTemplateRequest,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmailTemplate> {
    req.body_html = sanitize_email_html(&req.body_html);
    let template = email_templates::insert(pool, company_id, &req, created_by).await?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(created_by),
        "create_email_template",
        "email_template",
        Some(template.id),
        None,
        Some(serde_json::to_value(&template).unwrap_or_default()),
        Some(&format!("Created email template '{}'", template.name)),
        audit_meta,
    )
    .await;
    Ok(template)
}

pub async fn update_template(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    mut req: UpdateEmailTemplateRequest,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmailTemplate> {
    let existing = email_templates::get(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Template not found".into()))?;
    if let Some(ref mut body_html) = req.body_html {
        *body_html = sanitize_email_html(body_html);
    }
    let updated = email_templates::update(pool, id, company_id, &req, updated_by)
        .await?
        .ok_or_else(|| AppError::NotFound("Template not found".into()))?;
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(updated_by),
        "update_email_template",
        "email_template",
        Some(updated.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(serde_json::to_value(&updated).unwrap_or_default()),
        Some(&format!("Updated email template '{}'", updated.name)),
        audit_meta,
    )
    .await;
    Ok(updated)
}

pub async fn delete_template(
    pool: &PgPool,
    id: Uuid,
    company_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = email_templates::get(pool, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Template not found".into()))?;
    if email_templates::delete(pool, id, company_id).await? == 0 {
        return Err(AppError::NotFound("Template not found".into()));
    }
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete_email_template",
        "email_template",
        Some(id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some(&format!("Deleted email template '{}'", existing.name)),
        audit_meta,
    )
    .await;
    Ok(())
}

// ── Email Logs ─────────────────────────────────────────────────────────

pub async fn list_email_logs(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<EmailLogSummary>, i64)> {
    list_email_logs_scoped(pool, company_id, employee_id, true, limit, offset).await
}

pub async fn list_email_logs_scoped(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Option<Uuid>,
    hide_archived: bool,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<EmailLogSummary>, i64)> {
    let total = email_logs::count(pool, company_id, employee_id, hide_archived).await?;
    let logs =
        email_logs::list(pool, company_id, employee_id, hide_archived, limit, offset).await?;
    Ok((logs, total))
}

// ── Variable Substitution ──────────────────────────────────────────────

/// Escape HTML meta-characters before interpolating untrusted values into HTML bodies or attributes.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn sanitize_header_text(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\r' | '\n') && !c.is_control())
        .collect()
}

/// Sanitize user-authored HTML email templates/bodies via `ammonia`, stripping
/// scripts, event handlers, forms, iframes, `<img>` tags (preventing remote
/// tracking pixels/IP leaks), stylesheets, and unsafe URI schemes while preserving
/// standard semantic formatting and `https`/`http`/`mailto` links.
pub fn sanitize_email_html(html: &str) -> String {
    let mut builder = ammonia::Builder::default();
    builder.rm_tags(["img"]);
    builder.url_schemes(std::collections::HashSet::from(["https", "http", "mailto"]));
    builder.clean(html).to_string()
}

pub(super) fn redact_smtp_error(raw: &str) -> &'static str {
    if raw == "SMTP not configured" {
        "SMTP not configured"
    } else if raw.starts_with("Invalid recipient address") {
        "Invalid recipient email address"
    } else {
        "SMTP delivery failed"
    }
}

/// Replace template variables like {{employee_name}}, {{company_name}}, etc.
///
/// Single-pass scan so a substituted value that itself contains `{{...}}` is
/// never expanded recursively on a subsequent replacement pass.
#[allow(clippy::too_many_arguments)]
pub fn substitute_variables(
    template: &str,
    employee_name: &str,
    employee_number: &str,
    employee_email: &str,
    designation: &str,
    department: &str,
    date_joined: &str,
    company_name: &str,
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start..];
        if let Some(end_rel) = after_open[2..].find("}}") {
            let token_len = end_rel + 4;
            let token = &after_open[..token_len];
            let replacement = match token {
                "{{employee_name}}" => Some(employee_name),
                "{{employee_number}}" => Some(employee_number),
                "{{employee_email}}" => Some(employee_email),
                "{{designation}}" => Some(designation),
                "{{department}}" => Some(department),
                "{{date_joined}}" => Some(date_joined),
                "{{company_name}}" => Some(company_name),
                _ => None,
            };
            if let Some(val) = replacement {
                out.push_str(val);
                rest = &after_open[token_len..];
            } else {
                out.push_str("{{");
                rest = &after_open[2..];
            }
        } else {
            out.push_str(after_open);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Substitute variables into an HTML letter template, escaping dynamic values and sanitizing markup.
#[allow(clippy::too_many_arguments)]
pub fn substitute_variables_html(
    template: &str,
    employee_name: &str,
    employee_number: &str,
    employee_email: &str,
    designation: &str,
    department: &str,
    date_joined: &str,
    company_name: &str,
) -> String {
    let substituted = substitute_variables(
        template,
        &escape_html(employee_name),
        &escape_html(employee_number),
        &escape_html(employee_email),
        &escape_html(designation),
        &escape_html(department),
        &escape_html(date_joined),
        &escape_html(company_name),
    );
    sanitize_email_html(&substituted)
}
