use axum::{
    Json,
    extract::{Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::models::email::{
    CreateEmailTemplateRequest, EmailLogQuery, EmailLogSummary, EmailTemplate,
    PreviewLetterRequest, PreviewLetterResponse, SendBulkLettersRequest, SendBulkLettersResponse,
    SendLetterRequest, TemplateQuery, UpdateEmailTemplateRequest,
};
use crate::models::pagination::PaginatedResponse;
use crate::services::{
    audit_service::{self, AuditRequestMeta},
    company_service, email_service, employee_service,
};

/// Records an outbound letter on the audit trail.
///
/// `email_logs` already holds the message, but it is a separate table the audit
/// screen never reads — so sending mail on the company's behalf, one of the few
/// outward-facing actions in the system, left no trace where an auditor looks.
/// The body is deliberately not copied: it is already in `email_logs`, and
/// letters carry salary and disciplinary content that has no business being
/// duplicated into a table with a wider audience.
async fn audit_letter_sent(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    actor_id: Uuid,
    log: &EmailLogSummary,
    audit_meta: &AuditRequestMeta,
) {
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "send",
        "letter",
        Some(log.id),
        None,
        Some(serde_json::json!({
            "letter_type": log.letter_type,
            "recipient_email": log.recipient_email,
            "employee_id": log.employee_id,
            "subject": log.subject,
            "status": log.status,
        })),
        Some(&format!("Letter sent: {}", log.letter_type)),
        Some(audit_meta),
    )
    .await;
}

/// Turn a recorded-but-unsent letter into a non-2xx answer.
///
/// `email_service::send_email` returns `Ok(log)` for both SMTP failures and the
/// SMTP-not-configured default, so the handler used to answer 200 with
/// `status: "failed"` in the body — and the composer, which branches on the HTTP
/// status like every other mutation, cleared the form and told the operator the
/// letter had gone. On a deployment without SMTP that is *every* letter.
///
/// Called after the audit row is written, deliberately: the `email_logs` row and
/// the audit entry are the evidence of the attempt and must survive the failure.
/// `BadGateway` (502) is the variant that surfaces its message to the client and
/// says the fault is upstream rather than in the request.
pub(crate) fn send_outcome(
    log: EmailLogSummary,
) -> AppResult<(axum::http::StatusCode, Json<EmailLogSummary>)> {
    match log.status.as_str() {
        "sent" => Ok((axum::http::StatusCode::OK, Json(log))),
        "pending" => Ok((axum::http::StatusCode::ACCEPTED, Json(log))),
        _ => Err(AppError::BadGateway(format!(
            "The letter was not sent: {}",
            log.error_message
                .as_deref()
                .unwrap_or("the mail server rejected it")
        ))),
    }
}

// ── Templates ──────────────────────────────────────────────────────────

fn authorize_template_read(auth: &AuthUser) -> AppResult<Uuid> {
    if !auth.can(Permission::ViewEmailLogs)
        && !auth.can(Permission::ManageEmailTemplates)
        && !auth.can(Permission::SendLetters)
    {
        return Err(AppError::Forbidden(
            "You do not have permission to view email templates".into(),
        ));
    }
    auth.company_id()
}

pub async fn list_templates(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<TemplateQuery>,
) -> AppResult<Json<Vec<EmailTemplate>>> {
    let company_id = authorize_template_read(&auth)?;

    let templates =
        email_service::list_templates(&state.pool, company_id, query.letter_type.as_deref())
            .await?;
    Ok(Json(templates))
}

pub async fn get_template(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<EmailTemplate>> {
    let company_id = authorize_template_read(&auth)?;

    let template = email_service::get_template(&state.pool, id, company_id).await?;
    Ok(Json(template))
}

pub async fn create_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateEmailTemplateRequest>,
) -> AppResult<Json<EmailTemplate>> {
    auth.require_permission(Permission::ManageEmailTemplates)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    if !email_service::is_valid_letter_type_for_company(&state.pool, company_id, &req.letter_type)
        .await?
    {
        return Err(AppError::Validation(format!(
            "Invalid letter type: {}",
            req.letter_type
        )));
    }

    let template =
        email_service::create_template(&state.pool, company_id, req, auth.0.sub, Some(&audit_meta))
            .await?;
    Ok(Json(template))
}

pub async fn update_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateEmailTemplateRequest>,
) -> AppResult<Json<EmailTemplate>> {
    auth.require_permission(Permission::ManageEmailTemplates)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let template = email_service::update_template(
        &state.pool,
        id,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(template))
}

pub async fn delete_template(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageEmailTemplates)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    email_service::delete_template(&state.pool, id, company_id, auth.0.sub, Some(&audit_meta))
        .await?;
    Ok(Json(serde_json::json!({"message": "Template deleted"})))
}

// ── Preview & Send ─────────────────────────────────────────────────────

pub async fn preview_letter(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<PreviewLetterRequest>,
) -> AppResult<Json<PreviewLetterResponse>> {
    if !auth.can(Permission::ManageEmailTemplates) && !auth.can(Permission::SendLetters) {
        return Err(AppError::Forbidden(
            "Not authorized: email template or letter sending permission required".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let allow_payroll = auth.is_payroll_privileged();
    let allow_personal = auth.can(Permission::ManageEmployees) || allow_payroll;
    email_service::ensure_letter_variable_permissions(
        &req.subject,
        &req.body_html,
        allow_payroll,
        allow_personal,
    )?;

    let company = company_service::get_company(&state.pool, company_id).await?;
    let today = crate::services::attendance_service::company_today(&state.pool, company_id).await;
    let today_str = today.to_string();
    let company_addr = email_service::format_company_address(&company);

    if let Some(employee_id) = req.employee_id {
        auth.require_permission(Permission::ViewEmployees)?;
        let employee = employee_service::get_visible_employee(
            &state.pool,
            employee_id,
            company_id,
            crate::services::user_service::hides_privileged_users(&auth),
        )
        .await?;

        let (basic_salary, ic_number, date_resigned, today_date, company_address, probation_end) =
            email_service::employee_letter_variables(&employee, &company, today);
        let effective_basic_salary = if allow_payroll { &basic_salary } else { "" };
        let effective_ic_number = if allow_personal { &ic_number } else { "" };
        let date_joined = employee.date_joined.to_string();
        let vars = email_service::LetterVariables {
            employee_name: &employee.full_name,
            employee_number: &employee.employee_number,
            employee_email: employee.email.as_deref().unwrap_or(""),
            designation: employee.designation.as_deref().unwrap_or(""),
            department: employee.department.as_deref().unwrap_or(""),
            date_joined: &date_joined,
            company_name: &company.name,
            basic_salary: effective_basic_salary,
            ic_number: effective_ic_number,
            date_resigned: &date_resigned,
            today_date: &today_date,
            company_address: &company_address,
            probation_end_date: &probation_end,
        };

        let subject = email_service::substitute_letter_variables(&req.subject, &vars);
        let body_html = email_service::substitute_letter_variables_html(&req.body_html, &vars);

        Ok(Json(PreviewLetterResponse {
            subject,
            body_html,
            recipient_email: employee.email.unwrap_or_default(),
            recipient_name: employee.full_name,
        }))
    } else {
        if !auth.can(Permission::ManageEmployees) && !auth.is_super_admin() {
            return Err(AppError::Forbidden(
                "Managing employees permission required to preview emails to arbitrary recipients"
                    .into(),
            ));
        }
        let recipient_email = req.recipient_email.as_deref().unwrap_or_default();
        let recipient_name = req.recipient_name.as_deref().unwrap_or_default();

        if recipient_email.is_empty() {
            return Err(AppError::BadRequest("Recipient email is required".into()));
        }

        let vars = email_service::LetterVariables {
            employee_name: recipient_name,
            employee_email: recipient_email,
            company_name: &company.name,
            today_date: &today_str,
            company_address: &company_addr,
            ..Default::default()
        };

        let subject = email_service::substitute_letter_variables(&req.subject, &vars);
        let body_html = email_service::substitute_letter_variables_html(&req.body_html, &vars);

        Ok(Json(PreviewLetterResponse {
            subject,
            body_html,
            recipient_email: recipient_email.to_string(),
            recipient_name: recipient_name.to_string(),
        }))
    }
}

/// Answers with the log summary rather than the log row: the composer already
/// holds the body it just submitted, so returning it again would be the one
/// remaining route by which a stored body reaches the wire.
pub async fn send_letter(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<SendLetterRequest>,
) -> AppResult<(axum::http::StatusCode, Json<EmailLogSummary>)> {
    auth.require_permission(Permission::SendLetters)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let allow_payroll = auth.is_payroll_privileged();
    let allow_personal = auth.can(Permission::ManageEmployees) || allow_payroll;
    email_service::ensure_letter_variable_permissions(
        &req.subject,
        &req.body_html,
        allow_payroll,
        allow_personal,
    )?;

    if !email_service::is_valid_letter_type_for_company(&state.pool, company_id, &req.letter_type)
        .await?
    {
        return Err(AppError::Validation(format!(
            "Invalid letter type: {}",
            req.letter_type
        )));
    }

    let upload_access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let attachment = email_service::load_company_attachment(
        &state.pool,
        &upload_access,
        req.attachment_url.as_deref(),
        req.attachment_filename.as_deref(),
    )
    .await?;
    let options = email_service::EmailOptions {
        cc_emails: req.cc_emails.as_deref(),
        bcc_emails: req.bcc_emails.as_deref(),
        reply_to: req.reply_to.as_deref(),
        attachment,
    };

    let company = company_service::get_company(&state.pool, company_id).await?;
    let today = crate::services::attendance_service::company_today(&state.pool, company_id).await;
    let today_str = today.to_string();
    let company_addr = email_service::format_company_address(&company);

    if let Some(employee_id) = req.employee_id {
        auth.require_permission(Permission::ViewEmployees)?;
        let employee = employee_service::get_visible_employee(
            &state.pool,
            employee_id,
            company_id,
            crate::services::user_service::hides_privileged_users(&auth),
        )
        .await?;

        let recipient_email = employee
            .email
            .as_deref()
            .ok_or_else(|| AppError::BadRequest("Employee has no email address".into()))?;

        let (basic_salary, ic_number, date_resigned, today_date, company_address, probation_end) =
            email_service::employee_letter_variables(&employee, &company, today);
        let effective_basic_salary = if allow_payroll { &basic_salary } else { "" };
        let effective_ic_number = if allow_personal { &ic_number } else { "" };
        let date_joined = employee.date_joined.to_string();
        let vars = email_service::LetterVariables {
            employee_name: &employee.full_name,
            employee_number: &employee.employee_number,
            employee_email: recipient_email,
            designation: employee.designation.as_deref().unwrap_or(""),
            department: employee.department.as_deref().unwrap_or(""),
            date_joined: &date_joined,
            company_name: &company.name,
            basic_salary: effective_basic_salary,
            ic_number: effective_ic_number,
            date_resigned: &date_resigned,
            today_date: &today_date,
            company_address: &company_address,
            probation_end_date: &probation_end,
        };

        let subject = email_service::substitute_letter_variables(&req.subject, &vars);
        let body_html = email_service::substitute_letter_variables_html(&req.body_html, &vars);

        let log = email_service::send_letter_email(
            &state.mailer,
            &state.config,
            &state.pool,
            company_id,
            Some(employee_id),
            req.template_id,
            &req.letter_type,
            recipient_email,
            &employee.full_name,
            &subject,
            &body_html,
            options,
            auth.0.sub,
        )
        .await?;
        let log = EmailLogSummary::from(log);

        audit_letter_sent(&state.pool, company_id, auth.0.sub, &log, &audit_meta).await;
        send_outcome(log)
    } else {
        if !auth.can(Permission::ManageEmployees) && !auth.is_super_admin() {
            return Err(AppError::Forbidden(
                "Managing employees permission required to send emails to arbitrary addresses"
                    .into(),
            ));
        }
        let recipient_email = req
            .recipient_email
            .as_deref()
            .filter(|e| !e.is_empty())
            .ok_or_else(|| AppError::BadRequest("Recipient email is required".into()))?;
        let recipient_name = req.recipient_name.as_deref().unwrap_or("");

        let vars = email_service::LetterVariables {
            employee_name: recipient_name,
            employee_email: recipient_email,
            company_name: &company.name,
            today_date: &today_str,
            company_address: &company_addr,
            ..Default::default()
        };

        let subject = email_service::substitute_letter_variables(&req.subject, &vars);
        let body_html = email_service::substitute_letter_variables_html(&req.body_html, &vars);

        let log = email_service::send_letter_email(
            &state.mailer,
            &state.config,
            &state.pool,
            company_id,
            None,
            req.template_id,
            &req.letter_type,
            recipient_email,
            recipient_name,
            &subject,
            &body_html,
            options,
            auth.0.sub,
        )
        .await?;
        let log = EmailLogSummary::from(log);

        audit_letter_sent(&state.pool, company_id, auth.0.sub, &log, &audit_meta).await;
        send_outcome(log)
    }
}

pub async fn send_bulk_letters(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<SendBulkLettersRequest>,
) -> AppResult<Json<SendBulkLettersResponse>> {
    auth.require_permission(Permission::SendLetters)?;
    auth.require_permission(Permission::ViewEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    if !email_service::is_valid_letter_type_for_company(&state.pool, company_id, &req.letter_type)
        .await?
    {
        return Err(AppError::Validation(format!(
            "Invalid letter type: {}",
            req.letter_type
        )));
    }

    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let allow_payroll = auth.is_payroll_privileged();
    let allow_personal = auth.can(Permission::ManageEmployees) || allow_payroll;
    let upload_access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let res = email_service::send_bulk_letters(
        &state.mailer,
        &state.pool,
        company_id,
        req,
        hide_archived,
        allow_payroll,
        allow_personal,
        &upload_access,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

// ── Email Logs ─────────────────────────────────────────────────────────

pub async fn list_email_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<EmailLogQuery>,
) -> AppResult<Json<PaginatedResponse<EmailLogSummary>>> {
    auth.require_permission(Permission::ViewEmailLogs)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(per_page);

    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let (logs, total) = email_service::list_email_logs_filtered(
        &state.pool,
        company_id,
        &query,
        hide_archived,
        per_page,
        offset,
    )
    .await?;

    Ok(Json(PaginatedResponse {
        data: logs,
        total,
        page,
        per_page,
    }))
}

pub async fn retry_email_log(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<EmailLogSummary>> {
    auth.require_permission(Permission::SendLetters)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let log =
        email_service::retry_email_log(&state.pool, company_id, id, auth.0.sub, Some(&audit_meta))
            .await?;
    Ok(Json(log))
}
