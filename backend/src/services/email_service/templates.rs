use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::company::Company;
use crate::models::email::{
    CreateEmailTemplateRequest, EmailLogQuery, EmailLogSummary, EmailTemplate, LETTER_TYPES,
    UpdateEmailTemplateRequest,
};
use crate::models::employee::Employee;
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

pub async fn list_email_logs_filtered(
    pool: &PgPool,
    company_id: Uuid,
    query: &EmailLogQuery,
    hide_archived: bool,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<EmailLogSummary>, i64)> {
    let tz = crate::services::attendance_service::get_company_timezone(pool, company_id).await;
    let zone =
        crate::core::timezone::parse(&tz).unwrap_or_else(crate::core::timezone::default_zone);
    let from_utc = query
        .date_from
        .map(|d| crate::core::timezone::local_midnight_utc(d, &zone));
    let to_utc = query
        .date_to
        .and_then(|d| d.next_day())
        .map(|d| crate::core::timezone::local_midnight_utc(d, &zone));
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let letter_type = query
        .letter_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let search_pattern = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", crate::repositories::escape_like(s)));

    let total = email_logs::count_filtered(
        pool,
        company_id,
        query.employee_id,
        status,
        letter_type,
        search_pattern.as_deref(),
        from_utc,
        to_utc,
        hide_archived,
    )
    .await?;
    let logs = email_logs::list_filtered(
        pool,
        company_id,
        query.employee_id,
        status,
        letter_type,
        search_pattern.as_deref(),
        from_utc,
        to_utc,
        hide_archived,
        limit,
        offset,
    )
    .await?;
    Ok((logs, total))
}

pub async fn is_valid_letter_type_for_company(
    pool: &PgPool,
    company_id: Uuid,
    letter_type: &str,
) -> AppResult<bool> {
    let candidate = letter_type.trim();
    if candidate.is_empty() {
        return Ok(false);
    }
    let items = crate::services::code_setup_service::list_items(
        pool,
        company_id,
        Some("LETTER_TYPE"),
        false,
    )
    .await?;
    if items.is_empty() {
        return Ok(LETTER_TYPES
            .iter()
            .any(|t| t.eq_ignore_ascii_case(candidate)));
    }
    Ok(items
        .iter()
        .any(|item| item.code.trim().eq_ignore_ascii_case(candidate))
        || LETTER_TYPES
            .iter()
            .any(|t| t.eq_ignore_ascii_case(candidate)))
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
static EMAIL_HTML_SANITIZER: std::sync::LazyLock<ammonia::Builder<'static>> =
    std::sync::LazyLock::new(|| {
        let mut builder = ammonia::Builder::default();
        builder.rm_tags(["img"]);
        builder.url_schemes(std::collections::HashSet::from(["https", "http", "mailto"]));
        builder
    });

pub fn sanitize_email_html(html: &str) -> String {
    EMAIL_HTML_SANITIZER.clean(html).to_string()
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

/// 13 supported letter merge variables.
#[derive(Debug, Default, Clone)]
pub struct LetterVariables<'a> {
    pub employee_name: &'a str,
    pub employee_number: &'a str,
    pub employee_email: &'a str,
    pub designation: &'a str,
    pub department: &'a str,
    pub date_joined: &'a str,
    pub company_name: &'a str,
    pub basic_salary: &'a str,
    pub ic_number: &'a str,
    pub date_resigned: &'a str,
    pub today_date: &'a str,
    pub company_address: &'a str,
    pub probation_end_date: &'a str,
}

pub fn format_sen_rm(sen: i64) -> String {
    let sign = if sen < 0 { "-" } else { "" };
    let abs = sen.unsigned_abs();
    let ringgit = abs / 100;
    let cents = abs % 100;
    let digits = ringgit.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            formatted.push(',');
        }
        formatted.push(ch);
    }
    let grouped: String = formatted.chars().rev().collect();
    format!("{sign}RM {grouped}.{cents:02}")
}

pub fn format_company_address(company: &Company) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in [
        company.address_line1.as_deref(),
        company.address_line2.as_deref(),
    ] {
        if let Some(p) = part.map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(p.to_string());
        }
    }
    let city_line = [company.postcode.as_deref(), company.city.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !city_line.is_empty() {
        parts.push(city_line);
    }
    for part in [company.state.as_deref(), company.country.as_deref()] {
        if let Some(p) = part.map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(p.to_string());
        }
    }
    parts.join(", ")
}

pub fn employee_letter_variables(
    employee: &Employee,
    company: &Company,
    today: Date,
) -> (String, String, String, String, String, String) {
    (
        format_sen_rm(employee.basic_salary),
        employee
            .ic_number
            .as_deref()
            .or(employee.passport_number.as_deref())
            .unwrap_or("")
            .to_string(),
        employee
            .date_resigned
            .map(|d| d.to_string())
            .unwrap_or_default(),
        today.to_string(),
        format_company_address(company),
        employee
            .probation_end
            .map(|d| d.to_string())
            .unwrap_or_default(),
    )
}

/// Ensure the caller holds permissions required to render/send sensitive
/// employee placeholders (`{{basic_salary}}` requires payroll privileges;
/// `{{ic_number}}` requires `ManageEmployees` or payroll privileges).
pub fn ensure_letter_variable_permissions(
    subject: &str,
    body_html: &str,
    allow_payroll: bool,
    allow_personal: bool,
) -> AppResult<()> {
    let uses_salary =
        subject.contains("{{basic_salary}}") || body_html.contains("{{basic_salary}}");
    if uses_salary && !allow_payroll {
        return Err(AppError::Forbidden(
            "Payroll permission is required to include employee salary variables in letters".into(),
        ));
    }
    let uses_ic = subject.contains("{{ic_number}}") || body_html.contains("{{ic_number}}");
    if uses_ic && !allow_personal {
        return Err(AppError::Forbidden(
            "Employee management or payroll permission is required to include IC/passport variables in letters"
                .into(),
        ));
    }
    Ok(())
}

/// Replace all 13 template variables using a single-pass scan.
pub fn substitute_letter_variables(template: &str, vars: &LetterVariables<'_>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start..];
        if let Some(end_rel) = after_open[2..].find("}}") {
            let token_len = end_rel + 4;
            let token = &after_open[..token_len];
            let replacement = match token {
                "{{employee_name}}" => Some(vars.employee_name),
                "{{employee_number}}" => Some(vars.employee_number),
                "{{employee_email}}" => Some(vars.employee_email),
                "{{designation}}" => Some(vars.designation),
                "{{department}}" => Some(vars.department),
                "{{date_joined}}" => Some(vars.date_joined),
                "{{company_name}}" => Some(vars.company_name),
                "{{basic_salary}}" => Some(vars.basic_salary),
                "{{ic_number}}" => Some(vars.ic_number),
                "{{date_resigned}}" => Some(vars.date_resigned),
                "{{today_date}}" => Some(vars.today_date),
                "{{company_address}}" => Some(vars.company_address),
                "{{probation_end_date}}" => Some(vars.probation_end_date),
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

/// Substitute all 13 variables into an HTML letter template, escaping dynamic values and sanitizing markup.
pub fn substitute_letter_variables_html(template: &str, vars: &LetterVariables<'_>) -> String {
    let escaped = LetterVariables {
        employee_name: &escape_html(vars.employee_name),
        employee_number: &escape_html(vars.employee_number),
        employee_email: &escape_html(vars.employee_email),
        designation: &escape_html(vars.designation),
        department: &escape_html(vars.department),
        date_joined: &escape_html(vars.date_joined),
        company_name: &escape_html(vars.company_name),
        basic_salary: &escape_html(vars.basic_salary),
        ic_number: &escape_html(vars.ic_number),
        date_resigned: &escape_html(vars.date_resigned),
        today_date: &escape_html(vars.today_date),
        company_address: &escape_html(vars.company_address),
        probation_end_date: &escape_html(vars.probation_end_date),
    };
    let substituted = substitute_letter_variables(template, &escaped);
    sanitize_email_html(&substituted)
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
    substitute_letter_variables(
        template,
        &LetterVariables {
            employee_name,
            employee_number,
            employee_email,
            designation,
            department,
            date_joined,
            company_name,
            ..Default::default()
        },
    )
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
    substitute_letter_variables_html(
        template,
        &LetterVariables {
            employee_name,
            employee_number,
            employee_email,
            designation,
            department,
            date_joined,
            company_name,
            ..Default::default()
        },
    )
}
