use axum::{
    Json,
    extract::{Path, Query, State},
};
use uuid::Uuid;

use crate::core::app_state::AppState;
use crate::core::auth::{AuthUser, Permission};
use crate::core::error::{AppError, AppResult};
use crate::models::approval::{
    AdminClaimRequest, AdminLeaveRequest, AdminOvertimeRequest, ApprovalDelegation, ApprovalRule,
    BulkApprovalRequest, BulkApprovalResponse, CreateApprovalDelegationRequest,
    CreateApprovalRuleRequest, EmployeeChangeRequest, PendingApprovalCountResponse,
    PendingSalaryChange, ReviewRequest, StatusQuery, UpdateApprovalRuleRequest,
};
use crate::models::employee::SalaryHistory;
use crate::models::pagination::PaginatedResponse;
use crate::models::portal::{
    Claim, CreateClaimRequest, CreateLeaveRequest, CreateOvertimeRequest, LeaveRequest,
    OvertimeApplication, UpdateClaimRequest, UpdateLeaveRequest, UpdateOvertimeRequest,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::{
    approval_routing_service,
    approval_service::{
        self, ClaimWithEmployee, LeaveRequestWithEmployee, OvertimeWithEmployee, Reviewer,
    },
    change_request_service,
};

/// Maker-checker context for the three `approve_*` handlers.
///
/// Built here rather than inside the services so `services/` keeps no
/// dependency on the Axum extractor. `super_admin` is the override anchor:
/// `Permission::ManageUsers` belongs to no role set except SUPER_ADMIN, so a
/// tenant cannot mint itself the role that lifts the guard.
fn reviewer(auth: &AuthUser) -> Reviewer {
    Reviewer {
        user_id: auth.0.sub,
        may_self_approve: auth.has_any_role(&["super_admin"]),
    }
}

async fn apply_scope_filter(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    auth: &AuthUser,
    scope: Option<&str>,
    entity_type: &str,
    filter: &mut crate::models::approval::ApprovalFilter,
) -> AppResult<()> {
    if scope
        .map(str::trim)
        .is_some_and(|s| s.eq_ignore_ascii_case("team"))
    {
        let manager_emp_ids = approval_routing_service::resolve_team_manager_employee_ids(
            pool,
            company_id,
            auth.0.sub,
            entity_type,
        )
        .await?;
        filter.manager_employee_ids = Some(manager_emp_ids);
    }
    Ok(())
}

// ─── Pending Counts ───

pub async fn pending_counts(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<PendingApprovalCountResponse>> {
    let company_id = auth.authorize(Permission::ViewApprovals)?;
    let counts = approval_service::get_pending_counts(&state.pool, company_id).await?;
    Ok(Json(counts))
}

// ─── Leave ───

pub async fn list_leave_requests(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<StatusQuery>,
) -> AppResult<Json<PaginatedResponse<LeaveRequestWithEmployee>>> {
    let company_id = auth.authorize(Permission::ViewApprovals)?;
    let (page, per_page, offset) = q.pagination();
    let mut filter = q.filter();
    apply_scope_filter(
        &state.pool,
        company_id,
        &auth,
        q.scope.as_deref(),
        "leave",
        &mut filter,
    )
    .await?;
    let (data, total) = approval_service::list_leave_requests_filtered(
        &state.pool,
        company_id,
        &filter,
        per_page,
        offset,
    )
    .await?;
    Ok(Json(PaginatedResponse {
        data,
        total,
        page,
        per_page,
    }))
}

pub async fn create_leave_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<AdminLeaveRequest>,
) -> AppResult<Json<LeaveRequest>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let leave = approval_service::create_leave_request_admin(
        &state.pool,
        company_id,
        req.employee_id,
        CreateLeaveRequest {
            leave_type_id: req.leave_type_id,
            start_date: req.start_date,
            end_date: req.end_date,
            days: req.days,
            half_day_session: req.half_day_session,
            reason: req.reason,
            attachment_url: req.attachment_url,
            attachment_name: req.attachment_name,
        },
        auth.0.sub,
        &access,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(leave))
}

pub async fn update_leave_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateLeaveRequest>,
) -> AppResult<Json<LeaveRequest>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let leave = approval_service::update_leave_request_admin(
        &state.pool,
        company_id,
        id,
        req,
        auth.0.sub,
        &access,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(leave))
}

pub async fn delete_leave_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    approval_service::delete_leave_request_admin(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn cancel_leave_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<LeaveRequest>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let leave = approval_service::cancel_leave_request_admin(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(leave))
}

fn ensure_approval_reviewer(auth: &AuthUser) -> AppResult<(Uuid, bool)> {
    let can_l1 = auth.can(Permission::ManageApprovals);
    if !can_l1 && !auth.has_any_role(&["finance"]) {
        return Err(AppError::Forbidden(
            "You do not have permission to approve requests".into(),
        ));
    }
    let company_id = auth.company_id()?;
    Ok((company_id, can_l1))
}

fn ensure_approval_rule_admin(auth: &AuthUser) -> AppResult<Uuid> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    if !auth.is_super_admin() && !auth.has_any_role(&["admin"]) {
        return Err(AppError::Forbidden(
            "Only company administrators may configure multi-level approval rules".into(),
        ));
    }
    Ok(company_id)
}

pub async fn approve_leave(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewRequest>,
) -> AppResult<Json<LeaveRequest>> {
    let (company_id, can_l1) = ensure_approval_reviewer(&auth)?;
    let lr = approval_service::approve_leave_with_mailer_checked(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        reviewer(&auth),
        can_l1,
        req.notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(lr))
}

pub async fn reject_leave(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewRequest>,
) -> AppResult<Json<LeaveRequest>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let lr = approval_service::reject_leave_with_mailer(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        auth.0.sub,
        req.notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(lr))
}

// ─── Claims ───

pub async fn list_claims(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<StatusQuery>,
) -> AppResult<Json<PaginatedResponse<ClaimWithEmployee>>> {
    let company_id = auth.authorize(Permission::ViewApprovals)?;
    let (page, per_page, offset) = q.pagination();
    let mut filter = q.filter();
    apply_scope_filter(
        &state.pool,
        company_id,
        &auth,
        q.scope.as_deref(),
        "claim",
        &mut filter,
    )
    .await?;
    let (data, total) =
        approval_service::list_claims_filtered(&state.pool, company_id, &filter, per_page, offset)
            .await?;
    Ok(Json(PaginatedResponse {
        data,
        total,
        page,
        per_page,
    }))
}

pub async fn create_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<AdminClaimRequest>,
) -> AppResult<Json<Claim>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let claim = approval_service::create_claim_admin(
        &state.pool,
        company_id,
        req.employee_id,
        CreateClaimRequest {
            title: req.title,
            description: req.description,
            amount: req.amount,
            category: req.category,
            receipt_url: req.receipt_url,
            receipt_file_name: req.receipt_file_name,
            expense_date: req.expense_date,
        },
        auth.0.sub,
        &access,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(claim))
}

pub async fn update_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateClaimRequest>,
) -> AppResult<Json<ClaimWithEmployee>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let access = crate::services::upload_service::access_from_auth(&auth, company_id);
    let claim = approval_service::update_claim_admin(
        &state.pool,
        company_id,
        id,
        req,
        auth.0.sub,
        &access,
        Some(&audit_meta),
    )
    .await?;
    let enriched =
        approval_service::get_claim_with_employee_by_id(&state.pool, company_id, claim.id).await?;
    Ok(Json(enriched))
}

pub async fn delete_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    approval_service::delete_claim_admin(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn cancel_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Claim>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let claim = approval_service::cancel_claim_admin(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(claim))
}

pub async fn approve_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewRequest>,
) -> AppResult<Json<Claim>> {
    let (company_id, can_l1) = ensure_approval_reviewer(&auth)?;
    let claim = approval_service::approve_claim_with_mailer_checked(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        reviewer(&auth),
        can_l1,
        req.notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(claim))
}

pub async fn reject_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewRequest>,
) -> AppResult<Json<Claim>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let claim = approval_service::reject_claim_with_mailer(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        auth.0.sub,
        req.notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(claim))
}

// ─── Overtime ───

pub async fn list_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<StatusQuery>,
) -> AppResult<Json<PaginatedResponse<OvertimeWithEmployee>>> {
    let company_id = auth.authorize(Permission::ViewApprovals)?;
    let (page, per_page, offset) = q.pagination();
    let mut filter = q.filter();
    apply_scope_filter(
        &state.pool,
        company_id,
        &auth,
        q.scope.as_deref(),
        "overtime",
        &mut filter,
    )
    .await?;
    let (data, total) = approval_service::list_overtime_filtered(
        &state.pool,
        company_id,
        &filter,
        per_page,
        offset,
    )
    .await?;
    Ok(Json(PaginatedResponse {
        data,
        total,
        page,
        per_page,
    }))
}

pub async fn create_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<AdminOvertimeRequest>,
) -> AppResult<Json<OvertimeApplication>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let overtime = approval_service::create_overtime_admin(
        &state.pool,
        company_id,
        req.employee_id,
        CreateOvertimeRequest {
            ot_date: req.ot_date,
            start_time: req.start_time,
            end_time: req.end_time,
            hours: req.hours,
            ot_type: req.ot_type,
            reason: req.reason,
        },
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(overtime))
}

pub async fn update_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOvertimeRequest>,
) -> AppResult<Json<OvertimeWithEmployee>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let overtime = approval_service::update_overtime_admin(
        &state.pool,
        company_id,
        id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    let enriched =
        approval_service::get_overtime_with_employee_by_id(&state.pool, company_id, overtime.id)
            .await?;
    Ok(Json(enriched))
}

pub async fn delete_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    approval_service::delete_overtime_admin(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn cancel_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<OvertimeApplication>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let ot = approval_service::cancel_overtime_admin(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(ot))
}

pub async fn approve_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewRequest>,
) -> AppResult<Json<OvertimeApplication>> {
    let (company_id, can_l1) = ensure_approval_reviewer(&auth)?;
    let ot = approval_service::approve_overtime_with_mailer_checked(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        reviewer(&auth),
        can_l1,
        req.notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(ot))
}

pub async fn reject_overtime(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewRequest>,
) -> AppResult<Json<OvertimeApplication>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let ot = approval_service::reject_overtime_with_mailer(
        &state.pool,
        &state.mailer,
        company_id,
        id,
        auth.0.sub,
        req.notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(ot))
}

pub async fn bulk_leave_action(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<BulkApprovalRequest>,
) -> AppResult<Json<BulkApprovalResponse>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let res = approval_service::bulk_leave_action(
        &state.pool,
        &state.mailer,
        company_id,
        reviewer(&auth),
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

pub async fn bulk_claims_action(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<BulkApprovalRequest>,
) -> AppResult<Json<BulkApprovalResponse>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let res = approval_service::bulk_claims_action(
        &state.pool,
        &state.mailer,
        company_id,
        reviewer(&auth),
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

pub async fn bulk_overtime_action(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<BulkApprovalRequest>,
) -> AppResult<Json<BulkApprovalResponse>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let res = approval_service::bulk_overtime_action(
        &state.pool,
        &state.mailer,
        company_id,
        reviewer(&auth),
        req,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(res))
}

// ─── Multi-Level Approval Rules ───

pub async fn list_approval_rules(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<ApprovalRule>>> {
    let company_id = auth.authorize(Permission::ViewApprovals)?;
    let rules = approval_routing_service::list_rules(&state.pool, company_id).await?;
    Ok(Json(rules))
}

pub async fn create_approval_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateApprovalRuleRequest>,
) -> AppResult<Json<ApprovalRule>> {
    let company_id = ensure_approval_rule_admin(&auth)?;
    let rule = approval_routing_service::create_rule(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(rule))
}

pub async fn update_approval_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateApprovalRuleRequest>,
) -> AppResult<Json<ApprovalRule>> {
    let company_id = ensure_approval_rule_admin(&auth)?;
    let rule = approval_routing_service::update_rule(
        &state.pool,
        company_id,
        id,
        req,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(rule))
}

pub async fn delete_approval_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = ensure_approval_rule_admin(&auth)?;
    approval_routing_service::delete_rule(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

// ─── Out-of-Office Approval Delegations ───

pub async fn list_approval_delegations(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<ApprovalDelegation>>> {
    let company_id = auth.authorize(Permission::ViewApprovals)?;
    let can_manage_all = auth.can(Permission::ManageApprovals);
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let rows = approval_routing_service::list_delegations(
        &state.pool,
        company_id,
        auth.0.sub,
        can_manage_all,
        hide_privileged,
    )
    .await?;
    Ok(Json(rows))
}

pub async fn create_approval_delegation(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Json(req): Json<CreateApprovalDelegationRequest>,
) -> AppResult<Json<ApprovalDelegation>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let can_manage_all = auth.is_super_admin() || auth.has_any_role(&["admin"]);
    let row = approval_routing_service::create_delegation(
        &state.pool,
        company_id,
        req,
        auth.0.sub,
        can_manage_all,
        auth.is_super_admin(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(row))
}

pub async fn delete_approval_delegation(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let company_id = auth.authorize(Permission::ManageApprovals)?;
    let can_manage_all = auth.is_super_admin() || auth.has_any_role(&["admin"]);
    approval_routing_service::delete_delegation(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        can_manage_all,
        auth.is_super_admin(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

// ─── Four-Eyes Pending Salary Changes ───

fn ensure_salary_change_reviewer(auth: &AuthUser) -> AppResult<Uuid> {
    let company_id = auth.company_id()?;
    let allowed = auth.can(Permission::ApprovePayroll)
        || (auth.can(Permission::ManageEmployees) && auth.can(Permission::ViewSalaryHistory));
    if !allowed {
        return Err(AppError::Forbidden(
            "You do not have permission to approve or reject salary changes".into(),
        ));
    }
    Ok(company_id)
}

pub async fn list_pending_salary_changes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<PendingSalaryChange>>> {
    let company_id = auth.authorize(Permission::ViewSalaryHistory)?;
    let rows =
        approval_routing_service::list_pending_salary_changes(&state.pool, company_id).await?;
    Ok(Json(rows))
}

pub async fn approve_salary_change(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<ReviewRequest>>,
) -> AppResult<Json<SalaryHistory>> {
    let company_id = ensure_salary_change_reviewer(&auth)?;
    let notes = body.and_then(|Json(r)| r.notes);
    let rev = reviewer(&auth);
    let updated = approval_routing_service::approve_salary_change(
        &state.pool,
        company_id,
        id,
        rev.user_id,
        rev.may_self_approve,
        notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(updated))
}

pub async fn reject_salary_change(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<ReviewRequest>>,
) -> AppResult<Json<SalaryHistory>> {
    let company_id = ensure_salary_change_reviewer(&auth)?;
    let notes = body.and_then(|Json(r)| r.notes);
    let updated = approval_routing_service::reject_salary_change(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(updated))
}

// ─── ESS Profile / Bank / Tax-Relief Change Requests ───

#[derive(Debug, serde::Deserialize)]
pub struct ChangeRequestListQuery {
    pub status: Option<String>,
}

pub async fn list_profile_change_requests(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ChangeRequestListQuery>,
) -> AppResult<Json<Vec<EmployeeChangeRequest>>> {
    let company_id = auth.authorize(Permission::ViewEmployees)?;
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let can_payroll = auth.is_payroll_privileged();
    let can_personal = auth.can(Permission::ManageEmployees) || can_payroll;
    let rows = change_request_service::list_company_requests(
        &state.pool,
        company_id,
        q.status.as_deref(),
        hide_privileged,
        can_payroll,
        can_personal,
    )
    .await?;
    Ok(Json(rows))
}

pub async fn approve_profile_change_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<ReviewRequest>>,
) -> AppResult<Json<EmployeeChangeRequest>> {
    let company_id = auth.authorize(Permission::ManageEmployees)?;
    let notes = body.and_then(|Json(r)| r.notes);
    let rev = reviewer(&auth);
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let can_payroll = auth.is_payroll_privileged();
    let updated = change_request_service::approve_request(
        &state.pool,
        company_id,
        id,
        rev.user_id,
        rev.may_self_approve,
        hide_privileged,
        can_payroll,
        notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(updated))
}

pub async fn reject_profile_change_request(
    State(state): State<AppState>,
    auth: AuthUser,
    audit_meta: AuditRequestMeta,
    Path(id): Path<Uuid>,
    body: Option<Json<ReviewRequest>>,
) -> AppResult<Json<EmployeeChangeRequest>> {
    let company_id = auth.authorize(Permission::ManageEmployees)?;
    let notes = body.and_then(|Json(r)| r.notes);
    let hide_privileged = crate::services::user_service::hides_privileged_users(&auth);
    let can_payroll = auth.is_payroll_privileged();
    let updated = change_request_service::reject_request(
        &state.pool,
        company_id,
        id,
        auth.0.sub,
        hide_privileged,
        can_payroll,
        notes.as_deref(),
        Some(&audit_meta),
    )
    .await?;
    Ok(Json(updated))
}
