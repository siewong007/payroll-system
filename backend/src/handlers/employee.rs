use axum::{
    Json,
    extract::{Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::models::employee::{
    CarryForwardRequest, CreateEmployeeAllowanceRequest, CreateEmployeeRequest, CreateTp3Request,
    Employee, EmployeeAllowance, InitBalancesQuery, ListQuery, SalaryHistory, Tp3Record,
    UpdateEmployeeAllowanceRequest, UpdateEmployeeRequest,
};
use crate::models::pagination::PaginatedResponse;
use crate::services::audit_service::AuditRequestMeta;
use crate::services::{employee_allowance_service, employee_service, portal_service};

fn hide_archived(auth: &AuthUser) -> bool {
    crate::services::user_service::hides_privileged_users(auth)
}

fn redact_payroll_fields(employee: &mut Employee) {
    employee.basic_salary = 0;
    employee.hourly_rate = None;
    employee.daily_rate = None;
    employee.tax_identification_number = None;
    employee.epf_number = None;
    employee.socso_number = None;
    employee.eis_number = None;
    employee.working_spouse = None;
    employee.num_children = None;
    employee.epf_category = None;
    employee.lindung_24h_opted_out = false;
    employee.socso_prior_contributor = false;
    employee.eis_prior_contributor = false;
    employee.is_tax_resident = true;
    employee.is_disabled = false;
    employee.spouse_disabled = false;
    employee.num_disabled_children = 0;
    employee.num_children_18_plus_edu = 0;
    employee.bik_monthly_sen = 0;
    employee.vola_monthly_sen = 0;
    employee.is_muslim = None;
    employee.zakat_eligible = None;
    employee.zakat_monthly_amount = None;
    employee.ptptn_monthly_amount = None;
    employee.tabung_haji_amount = None;
    employee.hrdf_contribution = None;
    employee.payroll_group_id = None;
    employee.salary_group = None;
    redact_bank_fields(employee);
}

/// Banking decides where salary lands, so it is payroll-sensitive on read as
/// well as on write: a caller without `ViewPayroll` (e.g. `hr_manager` or
/// `manager`, who still hold `ManageEmployees`) never receives these fields.
/// Applied through `redact_payroll_fields`, so every path that hides payroll
/// figures also hides banking.
fn redact_bank_fields(employee: &mut Employee) {
    employee.bank_name = None;
    employee.bank_account_number = None;
    employee.bank_account_type = None;
}

/// Identity and contact details. Separate from payroll figures because HR
/// roles legitimately need these while read-only roles (e.g. `exec`) do not.
/// Banking is deliberately NOT here: it is redacted with the payroll figures
/// (see `redact_bank_fields`), because a leaked bank account is what lets a
/// salary payment be redirected and HR roles without `ViewPayroll` have no
/// need to read it.
fn redact_personal_fields(employee: &mut Employee) {
    employee.ic_number = None;
    employee.passport_number = None;
    employee.date_of_birth = None;
    employee.phone = None;
    employee.address_line1 = None;
    employee.address_line2 = None;
    employee.city = None;
    employee.state = None;
    employee.postcode = None;
}

fn create_request_touches_payroll_fields(req: &CreateEmployeeRequest) -> bool {
    req.basic_salary != 0
        || req.hourly_rate.is_some()
        || req.daily_rate.is_some()
        || req.tax_identification_number.is_some()
        || req.epf_number.is_some()
        || req.socso_number.is_some()
        || req.eis_number.is_some()
        || req.working_spouse.is_some()
        || req.num_children.is_some()
        || req.epf_category.is_some()
        || req.lindung_24h_opted_out.is_some()
        || req.socso_prior_contributor.is_some()
        || req.eis_prior_contributor.is_some()
        || req.is_tax_resident.is_some()
        || req.is_disabled.is_some()
        || req.spouse_disabled.is_some()
        || req.num_disabled_children.is_some()
        || req.num_children_18_plus_edu.is_some()
        || req.bik_monthly_sen.is_some()
        || req.vola_monthly_sen.is_some()
        || req.is_muslim.is_some()
        || req.zakat_eligible.is_some()
        || req.zakat_monthly_amount.is_some()
        || req.ptptn_monthly_amount.is_some()
        || req.tabung_haji_amount.is_some()
        || req.payroll_group_id.is_some()
        || req.salary_group.is_some()
        // Banking decides where salary lands, so it is payroll-sensitive.
        || req.bank_name.is_some()
        || req.bank_account_number.is_some()
        || req.bank_account_type.is_some()
}

fn update_request_touches_payroll_fields(req: &UpdateEmployeeRequest) -> bool {
    req.basic_salary.is_some()
        || req.clear_epf_category == Some(true)
        || req.hourly_rate.is_some()
        || req.daily_rate.is_some()
        || req.tax_identification_number.is_some()
        || req.epf_number.is_some()
        || req.socso_number.is_some()
        || req.eis_number.is_some()
        || req.working_spouse.is_some()
        || req.num_children.is_some()
        || req.epf_category.is_some()
        || req.lindung_24h_opted_out.is_some()
        || req.socso_prior_contributor.is_some()
        || req.eis_prior_contributor.is_some()
        || req.is_tax_resident.is_some()
        || req.is_disabled.is_some()
        || req.spouse_disabled.is_some()
        || req.num_disabled_children.is_some()
        || req.num_children_18_plus_edu.is_some()
        || req.bik_monthly_sen.is_some()
        || req.vola_monthly_sen.is_some()
        || req.is_muslim.is_some()
        || req.zakat_eligible.is_some()
        || req.zakat_monthly_amount.is_some()
        || req.ptptn_monthly_amount.is_some()
        || req.tabung_haji_amount.is_some()
        || req.hrdf_contribution.is_some()
        || req.payroll_group_id.is_some()
        || req.clear_payroll_group_id == Some(true)
        || req.salary_group.is_some()
        || req.clear_salary_group == Some(true)
        // Banking decides where salary lands, so it is payroll-sensitive.
        || req.bank_name.is_some()
        || req.bank_account_number.is_some()
        || req.bank_account_type.is_some()
        // The clear flags wipe stored banking, which is just as sensitive as
        // overwriting it. Only an explicit `true` counts: `false` is a no-op.
        || req.clear_bank_name == Some(true)
        || req.clear_bank_account_number == Some(true)
}

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListQuery>,
) -> AppResult<Json<PaginatedResponse<Employee>>> {
    auth.require_permission(Permission::ViewEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let page = query.page.unwrap_or(1).clamp(1, 100_000);
    let per_page = query.per_page.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(per_page);

    let (mut employees, total) = employee_service::list_employees(
        &state.pool,
        company_id,
        query.search.as_deref(),
        query.department.as_deref(),
        query.is_active,
        per_page,
        offset,
        hide_archived(&auth),
    )
    .await?;

    let hide_payroll = !auth.is_payroll_privileged();
    let hide_personal = hide_payroll && !auth.can(Permission::ManageEmployees);
    for emp in &mut employees {
        if hide_payroll {
            redact_payroll_fields(emp);
        }
        if hide_personal {
            redact_personal_fields(emp);
        }
    }

    Ok(Json(PaginatedResponse {
        data: employees,
        total,
        page,
        per_page,
    }))
}

pub async fn get(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Employee>> {
    auth.require_permission(Permission::ViewEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let mut emp =
        employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
            .await?;
    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut emp);
        if !auth.can(Permission::ManageEmployees) {
            redact_personal_fields(&mut emp);
        }
    }
    Ok(Json(emp))
}

pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateEmployeeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageEmployees)?;
    if !auth.is_payroll_privileged() && create_request_touches_payroll_fields(&req) {
        return Err(AppError::Forbidden(
            "Payroll fields are not available for this role".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let (mut emp, account_info) = employee_service::create_employee(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;

    // Auto-send welcome email if a new user account was created. Composing it
    // is `email_service`'s job: the letter carries the account's initial
    // password and the service is what decides that the stored copy must not.
    let emailed = employee_service::dispatch_welcome_email_if_created(
        &state.mailer,
        &state.config,
        &state.pool,
        company_id,
        &emp,
        account_info.as_ref(),
        auth.0.sub,
    )
    .await?;

    let response_account = if emailed && state.mailer.is_enabled() && emp.email.is_some() {
        Some(serde_json::json!({
            "created": false,
            "email": emp.email,
            "role": "employee",
            "default_password": serde_json::Value::Null,
            "message": "If this email is eligible for a new portal account, login instructions will be sent by email.",
        }))
    } else {
        account_info.map(|info| serde_json::to_value(info).unwrap_or_default())
    };

    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut emp);
        if !auth.can(Permission::ManageEmployees) {
            redact_personal_fields(&mut emp);
        }
    }

    Ok(Json(serde_json::json!({
        "employee": emp,
        "account": response_account,
    })))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateEmployeeRequest>,
) -> AppResult<Json<Employee>> {
    auth.require_permission(Permission::ManageEmployees)?;
    if !auth.is_payroll_privileged() && update_request_touches_payroll_fields(&req) {
        return Err(AppError::Forbidden(
            "Payroll fields are not available for this role".into(),
        ));
    }
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
        .await?;

    employee_service::ensure_may_revoke_linked_logins(&state.pool, id, company_id, &auth.0.roles)
        .await?;

    let mut emp = employee_service::update_employee(
        &state.pool,
        id,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut emp);
        if !auth.can(Permission::ManageEmployees) {
            redact_personal_fields(&mut emp);
        }
    }
    Ok(Json(emp))
}

pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
        .await?;
    employee_service::ensure_may_revoke_linked_logins(&state.pool, id, company_id, &auth.0.roles)
        .await?;
    employee_service::soft_delete_employee(
        &state.pool,
        id,
        company_id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({"message": "Employee deleted"})))
}

pub async fn salary_history(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<SalaryHistory>>> {
    auth.require_permission(Permission::ViewSalaryHistory)?;
    let company_id = auth.company_id()?;
    // Tenant isolation: confirm the employee belongs to the caller's company
    // before exposing salary history. `get_employee` is company-scoped and
    // returns NotFound for cross-tenant ids.
    employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
        .await?;
    let history = employee_service::get_salary_history(&state.pool, id, company_id).await?;
    Ok(Json(history))
}

pub async fn list_tp3(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<Tp3Record>>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
        .await?;
    let records = employee_service::list_tp3(&state.pool, id, company_id).await?;
    Ok(Json(records))
}

pub async fn create_tp3(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: crate::services::audit_service::AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<CreateTp3Request>,
) -> AppResult<Json<Tp3Record>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    // Tenant isolation: confirm the employee belongs to the caller's company
    // before writing a TP3 record. `get_employee` is company-scoped.
    employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
        .await?;
    let record = employee_service::create_tp3(
        &state.pool,
        id,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(record))
}

pub async fn initialize_balances(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Query(q): Query<InitBalancesQuery>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let emp =
        employee_service::get_visible_employee(&state.pool, id, company_id, hide_archived(&auth))
            .await?;
    let year = q
        .year
        .unwrap_or_else(|| time::OffsetDateTime::now_utc().year());
    let balances = portal_service::initialize_leave_balances_audited(
        &state.pool,
        id,
        company_id,
        emp.date_joined,
        year,
        Some(auth.0.sub),
        Some(&audit_meta),
    )
    .await?;

    Ok(Json(serde_json::json!({
        "message": format!("Initialized {} leave balances", balances.len()),
        "count": balances.len(),
    })))
}

pub async fn process_carry_forward(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CarryForwardRequest>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let count = portal_service::process_year_end_carry_forward_audited(
        &state.pool,
        company_id,
        req.from_year,
        req.to_year,
        Some(auth.0.sub),
        Some(&audit_meta),
    )
    .await?;

    Ok(Json(serde_json::json!({
        "message": format!("Processed {} leave balance entries", count),
        "count": count,
    })))
}

pub async fn archive(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Employee>> {
    auth.require_permission(Permission::ManageEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let mut emp = employee_service::archive_employee(
        &state.pool,
        id,
        company_id,
        auth.0.sub,
        &auth.0.roles,
        Some(&audit_meta),
    )
    .await?;
    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut emp);
    }
    Ok(Json(emp))
}

pub async fn unarchive(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Employee>> {
    auth.require_permission(Permission::ManageEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;
    let mut emp = employee_service::unarchive_employee(
        &state.pool,
        id,
        company_id,
        auth.0.sub,
        &auth.0.roles,
        Some(&audit_meta),
    )
    .await?;
    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut emp);
    }
    Ok(Json(emp))
}

pub async fn final_settlement_preview(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<crate::models::employee::FinalSettlementQuery>,
) -> AppResult<Json<crate::models::employee::FinalSettlementPreview>> {
    auth.require_permission(Permission::ViewPayroll)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let preview = crate::services::offboarding_service::preview_final_settlement(
        &state.pool,
        company_id,
        id,
        q.resignation_date,
        hide_archived,
    )
    .await?;
    Ok(Json(preview))
}

pub async fn stage_final_settlement(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<crate::models::employee::StageFinalSettlementResponse>> {
    auth.require_permission(Permission::ManagePayrollDraft)?;
    let company_id = auth.company_id()?;
    let hide_archived = crate::services::user_service::hides_privileged_users(&auth);
    let res = crate::services::offboarding_service::stage_leave_encashment(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        hide_archived,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

pub async fn list_allowances(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(employee_id): Path<Uuid>,
) -> AppResult<Json<Vec<EmployeeAllowance>>> {
    let company_id = auth.authorize(Permission::ViewPayroll)?;
    let list = employee_allowance_service::list(
        &state.pool,
        company_id,
        employee_id,
        hide_archived(&auth),
    )
    .await?;
    Ok(Json(list))
}

pub async fn create_allowance(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(employee_id): Path<Uuid>,
    Json(req): Json<CreateEmployeeAllowanceRequest>,
) -> AppResult<Json<EmployeeAllowance>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let created = employee_allowance_service::create(
        &state.pool,
        company_id,
        employee_id,
        auth.0.sub,
        auth.is_super_admin(),
        hide_archived(&auth),
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(created))
}

pub async fn update_allowance(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((employee_id, allowance_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateEmployeeAllowanceRequest>,
) -> AppResult<Json<EmployeeAllowance>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    let updated = employee_allowance_service::update(
        &state.pool,
        company_id,
        employee_id,
        allowance_id,
        auth.0.sub,
        auth.is_super_admin(),
        hide_archived(&auth),
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(updated))
}

pub async fn delete_allowance(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path((employee_id, allowance_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManagePayrollDraft)?;
    employee_allowance_service::delete(
        &state.pool,
        company_id,
        employee_id,
        allowance_id,
        auth.0.sub,
        auth.is_super_admin(),
        hide_archived(&auth),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(
        serde_json::json!({ "message": "Employee allowance deleted" }),
    ))
}

pub async fn provision_account(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    auth.require_permission(Permission::ManageEmployees)?;
    let company_id = auth
        .0
        .company_id
        .ok_or_else(|| AppError::Forbidden("No company assigned".into()))?;

    let (mut emp, account_info) = employee_service::provision_account_for_employee(
        &state.pool,
        id,
        company_id,
        auth.0.sub,
        hide_archived(&auth),
        Some(&audit_meta),
    )
    .await?;

    let emailed = employee_service::dispatch_welcome_email_if_created(
        &state.mailer,
        &state.config,
        &state.pool,
        company_id,
        &emp,
        Some(&account_info),
        auth.0.sub,
    )
    .await?;

    let response_account = if emailed && state.mailer.is_enabled() && emp.email.is_some() {
        serde_json::json!({
            "created": false,
            "email": emp.email,
            "role": account_info.role,
            "default_password": serde_json::Value::Null,
            "message": "Login instructions have been sent by email.",
        })
    } else {
        serde_json::to_value(account_info).unwrap_or_default()
    };

    if !auth.is_payroll_privileged() {
        redact_payroll_fields(&mut emp);
    }

    Ok(Json(serde_json::json!({
        "employee": emp,
        "account": response_account,
    })))
}
