//! Employee self-service (ESS) profile, bank, and tax-relief change requests
//! with HR maker-checker approval and transactional application.

use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::approval::{CreateEmployeeChangeRequest, EmployeeChangeRequest};
use crate::models::employee::UpdateEmployeeRequest;
use crate::models::payroll::MAX_MONEY_SEN;
use crate::repositories::{employee_change_requests, employees, users};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::notification_service;

fn sanitize_string_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    max_len: usize,
) -> AppResult<Option<String>> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > max_len {
                return Err(AppError::Validation(format!(
                    "Field '{key}' exceeds maximum length of {max_len} characters"
                )));
            }
            Ok(Some(trimmed.to_string()))
        }
        Some(_) => Err(AppError::Validation(format!(
            "Field '{key}' must be a string"
        ))),
    }
}

fn sanitize_bool_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> AppResult<Option<bool>> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(AppError::Validation(format!(
            "Field '{key}' must be a boolean"
        ))),
    }
}

fn sanitize_i32_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    min: i32,
    max: i32,
) -> AppResult<Option<i32>> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(n)) => {
            let v = n
                .as_i64()
                .and_then(|x| i32::try_from(x).ok())
                .ok_or_else(|| AppError::Validation(format!("Field '{key}' must be an integer")))?;
            if !(min..=max).contains(&v) {
                return Err(AppError::Validation(format!(
                    "Field '{key}' must be between {min} and {max}"
                )));
            }
            Ok(Some(v))
        }
        Some(_) => Err(AppError::Validation(format!(
            "Field '{key}' must be an integer"
        ))),
    }
}

fn sanitize_sen_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> AppResult<Option<i64>> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(n)) => {
            let v = n
                .as_i64()
                .ok_or_else(|| AppError::Validation(format!("Field '{key}' must be an integer")))?;
            if !(0..=MAX_MONEY_SEN).contains(&v) {
                return Err(AppError::Validation(format!(
                    "Field '{key}' must be between 0 and {MAX_MONEY_SEN} sen"
                )));
            }
            Ok(Some(v))
        }
        Some(_) => Err(AppError::Validation(format!(
            "Field '{key}' must be an integer"
        ))),
    }
}

/// Validate and normalize payload against strict allowlisted fields for each `request_type`.
fn validate_and_build_update(
    request_type: &str,
    raw_payload: &serde_json::Value,
) -> AppResult<(serde_json::Value, UpdateEmployeeRequest)> {
    let obj = raw_payload.as_object().ok_or_else(|| {
        AppError::Validation("Change request payload must be a JSON object".into())
    })?;
    let mut sanitized = serde_json::Map::new();
    let mut update = UpdateEmployeeRequest::default();

    match request_type {
        "bank_account" => {
            if let Some(v) = sanitize_string_field(obj, "bank_name", 100)? {
                sanitized.insert("bank_name".into(), v.clone().into());
                update.bank_name = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "bank_account_number", 50)? {
                sanitized.insert("bank_account_number".into(), v.clone().into());
                update.bank_account_number = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "bank_account_type", 20)? {
                let lower = v.to_ascii_lowercase();
                if !matches!(lower.as_str(), "savings" | "current") {
                    return Err(AppError::Validation(
                        "bank_account_type must be 'savings' or 'current'".into(),
                    ));
                }
                sanitized.insert("bank_account_type".into(), lower.clone().into());
                update.bank_account_type = Some(lower);
            }
        }
        "contact_details" => {
            if let Some(v) = sanitize_string_field(obj, "phone", 20)? {
                sanitized.insert("phone".into(), v.clone().into());
                update.phone = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "email", 255)? {
                sanitized.insert("email".into(), v.clone().into());
                update.email = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "address_line1", 255)? {
                sanitized.insert("address_line1".into(), v.clone().into());
                update.address_line1 = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "address_line2", 255)? {
                sanitized.insert("address_line2".into(), v.clone().into());
                update.address_line2 = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "city", 100)? {
                sanitized.insert("city".into(), v.clone().into());
                update.city = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "state", 50)? {
                sanitized.insert("state".into(), v.clone().into());
                update.state = Some(v);
            }
            if let Some(v) = sanitize_string_field(obj, "postcode", 10)? {
                sanitized.insert("postcode".into(), v.clone().into());
                update.postcode = Some(v);
            }
        }
        "tax_relief" => {
            if let Some(v) = sanitize_string_field(obj, "marital_status", 20)? {
                let lower = v.to_ascii_lowercase();
                if !matches!(
                    lower.as_str(),
                    "single" | "married" | "divorced" | "widowed"
                ) {
                    return Err(AppError::Validation(
                        "marital_status must be one of: single, married, divorced, widowed".into(),
                    ));
                }
                sanitized.insert("marital_status".into(), lower.clone().into());
                update.marital_status = Some(lower);
            }
            if let Some(b) = sanitize_bool_field(obj, "working_spouse")? {
                sanitized.insert("working_spouse".into(), b.into());
                update.working_spouse = Some(b);
            }
            if let Some(n) = sanitize_i32_field(obj, "num_children", 0, 30)? {
                sanitized.insert("num_children".into(), n.into());
                update.num_children = Some(n);
            }
            if let Some(b) = sanitize_bool_field(obj, "is_disabled")? {
                sanitized.insert("is_disabled".into(), b.into());
                update.is_disabled = Some(b);
            }
            if let Some(b) = sanitize_bool_field(obj, "spouse_disabled")? {
                sanitized.insert("spouse_disabled".into(), b.into());
                update.spouse_disabled = Some(b);
            }
            if let Some(n) = sanitize_i32_field(obj, "num_disabled_children", 0, 20)? {
                sanitized.insert("num_disabled_children".into(), n.into());
                update.num_disabled_children = Some(n);
            }
            if let Some(n) = sanitize_i32_field(obj, "num_children_18_plus_edu", 0, 20)? {
                sanitized.insert("num_children_18_plus_edu".into(), n.into());
                update.num_children_18_plus_edu = Some(n);
            }
            if let Some(b) = sanitize_bool_field(obj, "zakat_eligible")? {
                sanitized.insert("zakat_eligible".into(), b.into());
                update.zakat_eligible = Some(b);
            }
            if let Some(v) = sanitize_sen_field(obj, "zakat_monthly_amount")? {
                sanitized.insert("zakat_monthly_amount".into(), v.into());
                update.zakat_monthly_amount = Some(v);
            }
            if let Some(v) = sanitize_sen_field(obj, "ptptn_monthly_amount")? {
                sanitized.insert("ptptn_monthly_amount".into(), v.into());
                update.ptptn_monthly_amount = Some(v);
            }
        }
        _ => {
            return Err(AppError::Validation(
                "request_type must be 'bank_account', 'contact_details', or 'tax_relief'".into(),
            ));
        }
    }

    if sanitized.is_empty() {
        return Err(AppError::Validation(
            "Provide at least one valid updated field for this change request.".into(),
        ));
    }

    Ok((serde_json::Value::Object(sanitized), update))
}

pub async fn list_my_requests(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<EmployeeChangeRequest>> {
    employee_change_requests::list_for_employee(pool, company_id, employee_id).await
}

pub async fn submit_request(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Uuid,
    req: CreateEmployeeChangeRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeChangeRequest> {
    let request_type = req.request_type.trim().to_ascii_lowercase();
    let (sanitized_payload, _) = validate_and_build_update(&request_type, &req.payload)?;
    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let created = employee_change_requests::insert(
        pool,
        company_id,
        employee_id,
        user_id,
        &request_type,
        &sanitized_payload,
        reason.as_deref(),
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(user_id),
        "profile_change_requested",
        "employee_change_request",
        Some(created.id),
        None,
        Some(serde_json::to_value(&created).unwrap_or_default()),
        Some(&format!("Submitted ESS {request_type} change request")),
        audit_meta,
    )
    .await;

    let emp_name = created.employee_name.as_deref().unwrap_or("An employee");
    let _ = notification_service::notify_admins(
        pool,
        company_id,
        "profile_change_submitted",
        "Profile Change Request Submitted",
        &format!(
            "{emp_name} submitted a {} change request for HR review.",
            request_type.replace('_', " ")
        ),
        Some("employee_change_request"),
        Some(created.id),
    )
    .await;

    Ok(created)
}

pub async fn cancel_my_request(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    id: Uuid,
    user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let rows =
        employee_change_requests::cancel_pending_for_employee(pool, id, company_id, employee_id)
            .await?;
    if rows == 0 {
        return Err(AppError::NotFound(
            "Pending profile change request not found".into(),
        ));
    }
    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(user_id),
        "profile_change_cancelled",
        "employee_change_request",
        Some(id),
        None,
        None,
        Some("Cancelled own ESS profile change request"),
        audit_meta,
    )
    .await;
    Ok(())
}

fn redact_change_request_payload(
    row: &mut EmployeeChangeRequest,
    can_payroll: bool,
    can_personal: bool,
) {
    let should_redact = match row.request_type.as_str() {
        "bank_account" | "tax_relief" => !can_payroll,
        "contact_details" => !can_personal,
        _ => true,
    };
    if !should_redact {
        return;
    }
    if let Some(obj) = row.payload.as_object_mut() {
        for v in obj.values_mut() {
            *v = serde_json::Value::String("[REDACTED]".to_string());
        }
    } else {
        row.payload = serde_json::Value::String("[REDACTED]".to_string());
    }
}

pub async fn list_company_requests(
    pool: &PgPool,
    company_id: Uuid,
    status: Option<&str>,
    hide_privileged: bool,
    can_payroll: bool,
    can_personal: bool,
) -> AppResult<Vec<EmployeeChangeRequest>> {
    let status_clean = status
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let mut rows = employee_change_requests::list_for_company(
        pool,
        company_id,
        status_clean.as_deref(),
        hide_privileged,
    )
    .await?;
    for row in &mut rows {
        redact_change_request_payload(row, can_payroll, can_personal);
    }
    Ok(rows)
}

#[allow(clippy::too_many_arguments)]
pub async fn approve_request(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    reviewer_id: Uuid,
    may_self_approve: bool,
    hide_privileged: bool,
    can_payroll: bool,
    notes: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeChangeRequest> {
    let clean_notes = notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let mut tx = pool.begin().await?;
    let req_row =
        employee_change_requests::get_pending_locked(&mut *tx, id, company_id, hide_privileged)
            .await?
            .ok_or_else(|| {
                AppError::NotFound(
                    "Pending profile change request not found or already reviewed".into(),
                )
            })?;

    if matches!(req_row.request_type.as_str(), "bank_account" | "tax_relief") && !can_payroll {
        return Err(AppError::Forbidden(
            "Payroll permission is required to review bank account or tax relief change requests"
                .into(),
        ));
    }

    if req_row.requested_by == reviewer_id && !may_self_approve {
        return Err(AppError::Forbidden(
            "You cannot approve a profile change request you submitted yourself.".into(),
        ));
    }

    let (_, update) = validate_and_build_update(&req_row.request_type, &req_row.payload)?;
    if let Some(ref new_email) = update.email
        && employees::exists_by_normalized_email(
            &mut *tx,
            company_id,
            new_email,
            Some(req_row.employee_id),
        )
        .await?
    {
        return Err(AppError::Conflict(
            "Another active employee already uses that email address.".into(),
        ));
    }

    let existing_emp = employees::get_locked(&mut *tx, req_row.employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    if existing_emp.archived_at.is_some() {
        return Err(AppError::BadRequest(
            "Cannot apply profile changes to an archived employee".into(),
        ));
    }
    let updated_emp = employees::update(
        &mut *tx,
        req_row.employee_id,
        company_id,
        &update,
        reviewer_id,
    )
    .await?;

    let approved = employee_change_requests::mark_reviewed(
        &mut *tx,
        id,
        company_id,
        "approved",
        reviewer_id,
        clean_notes.as_deref(),
    )
    .await?
    .ok_or_else(|| {
        AppError::NotFound("Pending profile change request not found or already reviewed".into())
    })?;

    tx.commit().await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(reviewer_id),
        "profile_change_approved",
        "employee_change_request",
        Some(approved.id),
        Some(serde_json::to_value(&existing_emp).unwrap_or_default()),
        Some(serde_json::to_value(&updated_emp).unwrap_or_default()),
        Some(&format!(
            "Approved ESS {} change for employee {}",
            approved.request_type, approved.employee_id
        )),
        audit_meta,
    )
    .await;

    if let Ok(Some(uid)) = users::active_id_for_employee(pool, approved.employee_id).await {
        let _ = notification_service::create_notification(
            pool,
            uid,
            company_id,
            "profile_change_approved",
            "Profile Change Approved",
            &format!(
                "Your {} update request has been approved and applied.",
                approved.request_type.replace('_', " ")
            ),
            Some("employee_change_request"),
            Some(approved.id),
        )
        .await;
    }

    Ok(approved)
}

#[allow(clippy::too_many_arguments)]
pub async fn reject_request(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    reviewer_id: Uuid,
    hide_privileged: bool,
    can_payroll: bool,
    notes: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeChangeRequest> {
    let clean_notes = notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let mut tx = pool.begin().await?;
    let req_row =
        employee_change_requests::get_pending_locked(&mut *tx, id, company_id, hide_privileged)
            .await?
            .ok_or_else(|| {
                AppError::NotFound(
                    "Pending profile change request not found or already reviewed".into(),
                )
            })?;

    if matches!(req_row.request_type.as_str(), "bank_account" | "tax_relief") && !can_payroll {
        return Err(AppError::Forbidden(
            "Payroll permission is required to review bank account or tax relief change requests"
                .into(),
        ));
    }

    let rejected = employee_change_requests::mark_reviewed(
        &mut *tx,
        id,
        company_id,
        "rejected",
        reviewer_id,
        clean_notes.as_deref(),
    )
    .await?
    .ok_or_else(|| {
        AppError::NotFound("Pending profile change request not found or already reviewed".into())
    })?;
    tx.commit().await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(reviewer_id),
        "profile_change_rejected",
        "employee_change_request",
        Some(rejected.id),
        None,
        Some(serde_json::to_value(&rejected).unwrap_or_default()),
        Some(&format!(
            "Rejected ESS {} change for employee {}",
            rejected.request_type, rejected.employee_id
        )),
        audit_meta,
    )
    .await;

    if let Ok(Some(uid)) = users::active_id_for_employee(pool, rejected.employee_id).await {
        let _ = notification_service::create_notification(
            pool,
            uid,
            company_id,
            "profile_change_rejected",
            "Profile Change Rejected",
            &format!(
                "Your {} update request was rejected.",
                rejected.request_type.replace('_', " ")
            ),
            Some("employee_change_request"),
            Some(rejected.id),
        )
        .await;
    }

    Ok(rejected)
}
