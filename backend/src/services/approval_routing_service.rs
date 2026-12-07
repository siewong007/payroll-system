//! Multi-level approval routing rules, out-of-office reviewer delegations,
//! manager hierarchy scope resolution, and four-eyes salary change approvals.

use std::collections::{HashSet, VecDeque};

use rust_decimal::Decimal;
use sqlx::{Executor, PgPool, Postgres};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::permission::{Permission, roles_grant};
use crate::models::approval::{
    ApprovalDelegation, ApprovalRule, CreateApprovalDelegationRequest, CreateApprovalRuleRequest,
    PendingSalaryChange, UpdateApprovalRuleRequest,
};
use crate::models::employee::SalaryHistory;
use crate::repositories::{
    approval_delegations, approval_rules, employees as employee_repo, salary_history,
    user_companies, user_groups, users as user_repo,
};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::notification_service;

const VALID_ENTITY_TYPES: &[&str] = &["leave", "claim", "overtime"];
const VALID_ESCALATE_ROLES: &[&str] = &["hr_manager", "finance", "admin", "super_admin"];
const VALID_DELEGATION_SCOPES: &[&str] = &["all", "leave", "claim", "overtime"];

fn validate_entity_type(raw: &str) -> AppResult<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "leave" => Ok("leave"),
        "claim" => Ok("claim"),
        "overtime" => Ok("overtime"),
        _ => Err(AppError::BadRequest(
            "Invalid entity_type; expected 'leave', 'claim', or 'overtime'".into(),
        )),
    }
}

fn validate_escalate_role(levels: i32, raw: Option<&str>) -> AppResult<Option<String>> {
    if levels == 1 {
        return Ok(None);
    }
    if levels != 2 {
        return Err(AppError::BadRequest(
            "required_levels must be 1 or 2".into(),
        ));
    }
    let role = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest("escalate_role is required when required_levels is 2".into())
        })?
        .to_ascii_lowercase();
    if !VALID_ESCALATE_ROLES.contains(&role.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid escalate_role '{}'; expected one of: {}",
            role,
            VALID_ESCALATE_ROLES.join(", ")
        )));
    }
    Ok(Some(role))
}

// ─── Approval Routing Rules ──────────────────────────────────────────────────

pub async fn list_rules(pool: &PgPool, company_id: Uuid) -> AppResult<Vec<ApprovalRule>> {
    approval_rules::list_for_company(pool, company_id).await
}

pub async fn create_rule(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateApprovalRuleRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ApprovalRule> {
    let entity_type = validate_entity_type(&req.entity_type)?;
    if req.min_amount_sen < 0 || req.min_days < Decimal::ZERO {
        return Err(AppError::BadRequest(
            "Approval thresholds cannot be negative".into(),
        ));
    }
    let escalate_role = validate_escalate_role(req.required_levels, req.escalate_role.as_deref())?;
    let rule = approval_rules::insert(
        pool,
        company_id,
        entity_type,
        req.min_amount_sen,
        req.min_days,
        req.required_levels,
        escalate_role.as_deref(),
        req.is_active.unwrap_or(true),
        actor_id,
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create_approval_rule",
        "approval_rule",
        Some(rule.id),
        None,
        Some(serde_json::to_value(&rule).unwrap_or_default()),
        Some(&format!("Created approval routing rule for {entity_type}")),
        audit_meta,
    )
    .await;

    Ok(rule)
}

pub async fn update_rule(
    pool: &PgPool,
    company_id: Uuid,
    rule_id: Uuid,
    req: UpdateApprovalRuleRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ApprovalRule> {
    if req.min_amount_sen.is_some_and(|v| v < 0) || req.min_days.is_some_and(|v| v < Decimal::ZERO)
    {
        return Err(AppError::BadRequest(
            "Approval thresholds cannot be negative".into(),
        ));
    }
    if let Some(levels) = req.required_levels {
        let _ = validate_escalate_role(levels, req.escalate_role.as_deref())?;
    } else if let Some(ref role) = req.escalate_role {
        let trimmed = role.trim().to_ascii_lowercase();
        if !VALID_ESCALATE_ROLES.contains(&trimmed.as_str()) {
            return Err(AppError::BadRequest("Invalid escalate_role".into()));
        }
    }

    let role_clean = req
        .escalate_role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let updated = approval_rules::update(
        pool,
        rule_id,
        company_id,
        req.min_amount_sen,
        req.min_days,
        req.required_levels,
        role_clean.as_deref(),
        req.is_active,
    )
    .await?
    .ok_or_else(|| AppError::NotFound("Approval rule not found".into()))?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "update_approval_rule",
        "approval_rule",
        Some(updated.id),
        None,
        Some(serde_json::to_value(&updated).unwrap_or_default()),
        Some("Updated approval routing rule"),
        audit_meta,
    )
    .await;

    Ok(updated)
}

pub async fn delete_rule(
    pool: &PgPool,
    company_id: Uuid,
    rule_id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let rows = approval_rules::delete(pool, rule_id, company_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Approval rule not found".into()));
    }
    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete_approval_rule",
        "approval_rule",
        Some(rule_id),
        None,
        None,
        Some("Deleted approval routing rule"),
        audit_meta,
    )
    .await;
    Ok(())
}

pub async fn evaluate_routing(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: &str,
    amount_sen: i64,
    days: Decimal,
) -> AppResult<(i32, Option<String>)> {
    if !VALID_ENTITY_TYPES.contains(&entity_type) {
        return Ok((1, None));
    }
    let rules = approval_rules::list_active_for_entity(executor, company_id, entity_type).await?;
    let mut requires_two = false;
    let mut escalate_role = None;
    for r in rules {
        if r.required_levels == 2 && amount_sen >= r.min_amount_sen && days >= r.min_days {
            requires_two = true;
            if escalate_role.is_none() {
                escalate_role = r.escalate_role;
            }
        }
    }
    Ok((if requires_two { 2 } else { 1 }, escalate_role))
}

#[allow(dead_code)]
pub async fn evaluate_required_levels(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: &str,
    amount_sen: i64,
    days: Decimal,
) -> AppResult<i32> {
    let (levels, _) = evaluate_routing(executor, company_id, entity_type, amount_sen, days).await?;
    Ok(levels)
}

pub async fn get_escalate_role_snapshot(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: &str,
    entity_id: Uuid,
) -> AppResult<Option<String>> {
    match entity_type {
        "leave" => Ok(sqlx::query_scalar!(
            "SELECT escalate_role_snapshot FROM leave_requests WHERE id = $1 AND company_id = $2",
            entity_id,
            company_id,
        )
        .fetch_optional(executor)
        .await?
        .flatten()),
        "claim" => Ok(sqlx::query_scalar!(
            "SELECT escalate_role_snapshot FROM claims WHERE id = $1 AND company_id = $2",
            entity_id,
            company_id,
        )
        .fetch_optional(executor)
        .await?
        .flatten()),
        "overtime" => Ok(sqlx::query_scalar!(
            "SELECT escalate_role_snapshot FROM overtime_applications WHERE id = $1 AND company_id = $2",
            entity_id,
            company_id,
        )
        .fetch_optional(executor)
        .await?
        .flatten()),
        _ => Ok(None),
    }
}

pub async fn matching_escalate_roles(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: &str,
    amount_sen: i64,
    days: Decimal,
) -> AppResult<Vec<String>> {
    let rules = approval_rules::list_active_for_entity(executor, company_id, entity_type).await?;
    let mut roles = Vec::new();
    for r in rules {
        if r.required_levels == 2
            && amount_sen >= r.min_amount_sen
            && days >= r.min_days
            && let Some(role) = r.escalate_role
            && !roles.contains(&role)
        {
            roles.push(role);
        }
    }
    Ok(roles)
}

// ─── Out-of-Office Approval Delegations ──────────────────────────────────────

pub async fn list_delegations(
    pool: &PgPool,
    company_id: Uuid,
    actor_id: Uuid,
    can_manage_all: bool,
    hide_privileged: bool,
) -> AppResult<Vec<ApprovalDelegation>> {
    let filter = (!can_manage_all).then_some(actor_id);
    approval_delegations::list_for_company(pool, company_id, filter, hide_privileged).await
}

#[allow(clippy::too_many_arguments)]
pub async fn create_delegation(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateApprovalDelegationRequest,
    actor_id: Uuid,
    can_manage_all: bool,
    actor_is_super_admin: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ApprovalDelegation> {
    let delegator_user_id = req.delegator_user_id.unwrap_or(actor_id);
    if !can_manage_all && delegator_user_id != actor_id {
        return Err(AppError::Forbidden(
            "You can only delegate your own approvals".into(),
        ));
    }
    if delegator_user_id == req.delegate_user_id {
        return Err(AppError::BadRequest(
            "You cannot delegate approvals to yourself".into(),
        ));
    }
    if req.ends_at < req.starts_at {
        return Err(AppError::BadRequest(
            "Delegation end date cannot be earlier than start date".into(),
        ));
    }
    let scope = req
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("all")
        .to_ascii_lowercase();
    if !VALID_DELEGATION_SCOPES.contains(&scope.as_str()) {
        return Err(AppError::BadRequest(
            "Invalid delegation scope; expected 'all', 'leave', 'claim', or 'overtime'".into(),
        ));
    }

    if !user_companies::user_has_company(pool, delegator_user_id, company_id).await? {
        return Err(AppError::NotFound(
            "Delegator user does not belong to this company".into(),
        ));
    }
    if !user_companies::user_has_company(pool, req.delegate_user_id, company_id).await? {
        return Err(AppError::NotFound(
            "Delegate user does not belong to this company".into(),
        ));
    }

    let delegator_user = user_repo::get_active_by_id(pool, delegator_user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("Delegator user is inactive or archived".into()))?;
    if !actor_is_super_admin
        && delegator_user_id != actor_id
        && delegator_user.roles.iter().any(|r| r == "super_admin")
    {
        return Err(AppError::Forbidden(
            "Only a super admin may manage approval delegations for a super admin".into(),
        ));
    }
    let delegate_user = user_repo::get_active_by_id(pool, req.delegate_user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("Delegate user is inactive or archived".into()))?;
    let raw_delegate_group_keys =
        user_groups::effective_permissions(pool, req.delegate_user_id, company_id).await?;
    let filtered_delegate_group_perms = crate::core::permission::filter_group_permissions_for_roles(
        &delegate_user.roles,
        &raw_delegate_group_keys,
    );
    let delegate_can_approve = roles_grant(&delegate_user.roles, Permission::ManageApprovals)
        || filtered_delegate_group_perms.contains(&Permission::ManageApprovals);
    if !delegate_can_approve {
        return Err(AppError::BadRequest(
            "Delegate user does not hold approval permissions in this company".into(),
        ));
    }

    let existing_delegations =
        approval_delegations::list_for_company(pool, company_id, None, false).await?;
    let mut visited = HashSet::from([req.delegate_user_id]);
    let mut queue = VecDeque::from([req.delegate_user_id]);
    while let Some(curr) = queue.pop_front() {
        for edge in &existing_delegations {
            if !edge.is_active
                || edge.delegator_user_id != curr
                || edge.starts_at > req.ends_at
                || edge.ends_at < req.starts_at
                || (scope != "all" && edge.scope != "all" && edge.scope != scope)
            {
                continue;
            }
            if edge.delegate_user_id == delegator_user_id {
                return Err(AppError::BadRequest(
                    "Approval delegation cannot create a cycle".into(),
                ));
            }
            if visited.insert(edge.delegate_user_id) {
                queue.push_back(edge.delegate_user_id);
            }
        }
    }

    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let created = approval_delegations::insert(
        pool,
        company_id,
        delegator_user_id,
        req.delegate_user_id,
        &scope,
        req.starts_at,
        req.ends_at,
        reason,
        actor_id,
    )
    .await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create_approval_delegation",
        "approval_delegation",
        Some(created.id),
        None,
        Some(serde_json::to_value(&created).unwrap_or_default()),
        Some("Created out-of-office approval delegation"),
        audit_meta,
    )
    .await;

    let _ = notification_service::create_notification(
        pool,
        created.delegate_user_id,
        company_id,
        "approval_delegated",
        "Approval Delegation Assigned",
        &format!(
            "You have been designated as approval delegate ({}) from {} to {}.",
            created.scope, created.starts_at, created.ends_at
        ),
        Some("approval_delegation"),
        Some(created.id),
    )
    .await;

    Ok(created)
}

pub async fn delete_delegation(
    pool: &PgPool,
    company_id: Uuid,
    delegation_id: Uuid,
    actor_id: Uuid,
    can_manage_all: bool,
    actor_is_super_admin: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let existing = approval_delegations::get(pool, delegation_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Approval delegation not found".into()))?;
    if !can_manage_all && existing.delegator_user_id != actor_id {
        return Err(AppError::Forbidden(
            "You can only delete your own delegations".into(),
        ));
    }
    if !actor_is_super_admin
        && existing.delegator_user_id != actor_id
        && let Some(delegator_user) = user_repo::get_by_id(pool, existing.delegator_user_id).await?
        && delegator_user.roles.iter().any(|r| r == "super_admin")
    {
        return Err(AppError::Forbidden(
            "Only a super admin may delete approval delegations for a super admin".into(),
        ));
    }
    approval_delegations::delete(pool, delegation_id, company_id).await?;
    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete_approval_delegation",
        "approval_delegation",
        Some(delegation_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        None,
        Some("Deleted out-of-office approval delegation"),
        audit_meta,
    )
    .await;
    Ok(())
}

/// Resolve every `employees.id` whose direct reports are visible under `scope=team`:
/// the caller's own linked employee ID plus active delegators empowering the caller today.
pub async fn resolve_team_manager_employee_ids(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
    entity_type: &str,
) -> AppResult<Vec<Uuid>> {
    let mut ids = HashSet::new();
    if let Some(user) = user_repo::get_by_id(pool, user_id).await?
        && let Some(emp_id) = user.employee_id
        && employee_repo::exists_in_company(pool, emp_id, company_id).await?
    {
        ids.insert(emp_id);
    }
    let today = crate::services::attendance_service::company_today(pool, company_id).await;
    for delegator_emp in approval_delegations::active_delegator_employee_ids(
        pool,
        company_id,
        user_id,
        entity_type,
        today,
    )
    .await?
    {
        ids.insert(delegator_emp);
    }
    Ok(ids.into_iter().collect())
}

// ─── Four-Eyes Pending Salary Change Approval ────────────────────────────────

pub async fn list_pending_salary_changes(
    pool: &PgPool,
    company_id: Uuid,
) -> AppResult<Vec<PendingSalaryChange>> {
    salary_history::list_pending_for_company(pool, company_id).await
}

pub async fn approve_salary_change(
    pool: &PgPool,
    company_id: Uuid,
    history_id: Uuid,
    reviewer_id: Uuid,
    may_self_approve: bool,
    notes: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<SalaryHistory> {
    let clean_notes = notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let mut tx = pool.begin().await?;
    let pending = salary_history::get_pending_locked(&mut *tx, history_id, company_id)
        .await?
        .ok_or_else(|| {
            AppError::NotFound("Pending salary change not found or already reviewed".into())
        })?;

    if pending.created_by == Some(reviewer_id) && !may_self_approve {
        return Err(AppError::Forbidden(
            "You cannot approve a salary change you initiated. Ask another authorized approver."
                .into(),
        ));
    }
    if !may_self_approve
        && user_repo::is_employee_owned_by_user(
            &mut *tx,
            reviewer_id,
            pending.employee_id,
            company_id,
        )
        .await?
    {
        return Err(AppError::Forbidden(
            "You cannot approve your own salary change. Ask another authorized approver.".into(),
        ));
    }
    let emp = employee_repo::get_locked(&mut *tx, pending.employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    if emp.archived_at.is_some() {
        return Err(AppError::BadRequest(
            "Cannot approve a salary change for an archived employee".into(),
        ));
    }

    let approved = salary_history::mark_approved(
        &mut *tx,
        history_id,
        company_id,
        reviewer_id,
        clean_notes.as_deref(),
    )
    .await?
    .ok_or_else(|| {
        AppError::NotFound("Pending salary change not found or already reviewed".into())
    })?;

    let has_newer = salary_history::has_newer_approved_effective_date(
        &mut *tx,
        pending.employee_id,
        company_id,
        pending.effective_date,
        pending.id,
    )
    .await?;
    if !has_newer {
        employee_repo::set_basic_salary(
            &mut *tx,
            approved.employee_id,
            company_id,
            approved.new_salary,
            reviewer_id,
        )
        .await?
        .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    }

    tx.commit().await?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(reviewer_id),
        "salary_change_approved",
        "salary_history",
        Some(approved.id),
        None,
        Some(serde_json::to_value(&approved).unwrap_or_default()),
        Some(&format!(
            "Approved salary change from {} to {} sen for employee {}",
            approved.old_salary, approved.new_salary, approved.employee_id
        )),
        audit_meta,
    )
    .await;

    if may_self_approve && pending.created_by == Some(reviewer_id) {
        let _ = crate::services::audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(reviewer_id),
            "self_approval_override",
            "salary_history",
            Some(approved.id),
            None,
            Some(serde_json::json!({ "employee_id": approved.employee_id })),
            Some("Super admin approved own initiated salary change (override logged)"),
            audit_meta,
        )
        .await;
    }

    Ok(approved)
}

pub async fn reject_salary_change(
    pool: &PgPool,
    company_id: Uuid,
    history_id: Uuid,
    reviewer_id: Uuid,
    notes: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<SalaryHistory> {
    let clean_notes = notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());
    let rejected = salary_history::mark_rejected(
        pool,
        history_id,
        company_id,
        reviewer_id,
        clean_notes.as_deref(),
    )
    .await?
    .ok_or_else(|| {
        AppError::NotFound("Pending salary change not found or already reviewed".into())
    })?;

    let _ = crate::services::audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(reviewer_id),
        "salary_change_rejected",
        "salary_history",
        Some(rejected.id),
        None,
        Some(serde_json::to_value(&rejected).unwrap_or_default()),
        Some(&format!(
            "Rejected salary change for employee {}",
            rejected.employee_id
        )),
        audit_meta,
    )
    .await;

    Ok(rejected)
}
