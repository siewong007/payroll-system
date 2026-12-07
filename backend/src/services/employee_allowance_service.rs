use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::employee::{
    CreateEmployeeAllowanceRequest, EmployeeAllowance, UpdateEmployeeAllowanceRequest,
};
use crate::models::payroll::MAX_MONEY_SEN;
use crate::repositories::{employee_allowances, employees, pay_components, users};
use crate::services::audit_service::{self, AuditRequestMeta};

fn validate_allowance_fields(
    category: &str,
    name: &str,
    description: Option<&str>,
    amount: i64,
    effective_from: Date,
    effective_to: Option<Date>,
) -> AppResult<()> {
    if !matches!(category, "earning" | "deduction") {
        return Err(AppError::Validation(
            "Allowance category must be 'earning' or 'deduction'".into(),
        ));
    }
    let name_len = name.trim().chars().count();
    if name_len == 0 || name_len > 100 {
        return Err(AppError::Validation(
            "Allowance name must be between 1 and 100 characters".into(),
        ));
    }
    if description.is_some_and(|d| d.trim().chars().count() > 255) {
        return Err(AppError::Validation(
            "Allowance description must be at most 255 characters".into(),
        ));
    }
    if amount <= 0 || amount > MAX_MONEY_SEN {
        return Err(AppError::Validation(format!(
            "Allowance amount must be between 1 and {} sen",
            MAX_MONEY_SEN
        )));
    }
    if let Some(to) = effective_to
        && to < effective_from
    {
        return Err(AppError::Validation(
            "Allowance effective_to cannot be earlier than effective_from".into(),
        ));
    }
    Ok(())
}

pub async fn list(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    hide_archived: bool,
) -> AppResult<Vec<EmployeeAllowance>> {
    if employees::name_and_number_visible(pool, employee_id, company_id, hide_archived)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("Employee not found".into()));
    }
    employee_allowances::list_for_employee(pool, company_id, employee_id).await
}

#[allow(clippy::too_many_arguments)]
pub async fn create(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    actor_id: Uuid,
    actor_is_super_admin: bool,
    hide_archived: bool,
    req: CreateEmployeeAllowanceRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeAllowance> {
    let mut tx = pool.begin().await?;
    let (emp_name, emp_no) =
        employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
            .await?
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let is_self_target =
        users::is_employee_owned_by_user(&mut *tx, actor_id, employee_id, company_id).await?;
    if is_self_target && !actor_is_super_admin {
        return Err(AppError::Forbidden(
            "You cannot modify your own recurring allowances or deductions".into(),
        ));
    }

    let mut category = req
        .category
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let mut name = req.name.as_deref().map(str::trim).unwrap_or("").to_string();
    let mut is_taxable = req.is_taxable;

    if let Some(pc_id) = req.pay_component_id {
        let component = pay_components::get_for_company(&mut *tx, pc_id, company_id)
            .await?
            .ok_or_else(|| AppError::Validation("Pay component not found for company".into()))?;
        if !component.is_active {
            return Err(AppError::Validation(
                "Selected pay component is inactive".into(),
            ));
        }
        if category.is_empty() {
            category = component.category.clone();
        } else if category != component.category {
            return Err(AppError::Validation(
                "Allowance category must match the selected pay component category".into(),
            ));
        }
        if name.is_empty() {
            name = component.name.clone();
        }
        if is_taxable.is_none() {
            is_taxable = Some(component.subject_to_pcb);
        }
    } else if category.is_empty() {
        category = "earning".to_string();
    }

    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    validate_allowance_fields(
        &category,
        &name,
        description,
        req.amount,
        req.effective_from,
        req.effective_to,
    )?;

    let effective_taxable = is_taxable.unwrap_or(category == "earning");
    let effective_recurring = req.is_recurring.unwrap_or(true);
    let allowance_id = Uuid::now_v7();

    employee_allowances::create(
        &mut *tx,
        allowance_id,
        employee_id,
        company_id,
        req.pay_component_id,
        &category,
        &name,
        description,
        req.amount,
        effective_taxable,
        effective_recurring,
        req.effective_from,
        req.effective_to,
        actor_id,
    )
    .await?;

    let created = employee_allowances::find_by_id(&mut *tx, allowance_id, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::Internal("Created employee allowance not found".into()))?;

    let mut audit_new = serde_json::to_value(&created).unwrap_or_default();
    if is_self_target
        && actor_is_super_admin
        && let Some(obj) = audit_new.as_object_mut()
    {
        obj.insert(
            "self_allowance_override".into(),
            serde_json::Value::Bool(true),
        );
    }
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "create_employee_allowance",
        "employee_allowance",
        Some(created.id),
        None,
        Some(audit_new),
        Some(&format!(
            "Created recurring {} '{}' ({} sen) for {} {}",
            created.category, created.name, created.amount, emp_no, emp_name
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(created)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    allowance_id: Uuid,
    actor_id: Uuid,
    actor_is_super_admin: bool,
    hide_archived: bool,
    req: UpdateEmployeeAllowanceRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<EmployeeAllowance> {
    if req.clear_pay_component_id == Some(true) && req.pay_component_id.is_some() {
        return Err(AppError::BadRequest(
            "Cannot set and clear pay_component_id in the same request".into(),
        ));
    }
    if req.clear_effective_to == Some(true) && req.effective_to.is_some() {
        return Err(AppError::BadRequest(
            "Cannot set and clear effective_to in the same request".into(),
        ));
    }
    if req.clear_description == Some(true) && req.description.is_some() {
        return Err(AppError::BadRequest(
            "Cannot set and clear description in the same request".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    let (emp_name, emp_no) =
        employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
            .await?
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let is_self_target =
        users::is_employee_owned_by_user(&mut *tx, actor_id, employee_id, company_id).await?;
    if is_self_target && !actor_is_super_admin {
        return Err(AppError::Forbidden(
            "You cannot modify your own recurring allowances or deductions".into(),
        ));
    }

    let existing = employee_allowances::find_by_id(&mut *tx, allowance_id, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee allowance not found".into()))?;

    let next_component_id = if req.clear_pay_component_id == Some(true) {
        None
    } else {
        req.pay_component_id.or(existing.pay_component_id)
    };
    let mut next_category = req
        .category
        .as_deref()
        .map(str::trim)
        .unwrap_or(&existing.category)
        .to_string();
    let next_name = req
        .name
        .as_deref()
        .map(str::trim)
        .unwrap_or(&existing.name)
        .to_string();
    let mut next_taxable = req.is_taxable.unwrap_or(existing.is_taxable);

    if let Some(pc_id) = next_component_id
        && (req.pay_component_id.is_some() || req.category.is_some())
    {
        let component = pay_components::get_for_company(&mut *tx, pc_id, company_id)
            .await?
            .ok_or_else(|| AppError::Validation("Pay component not found for company".into()))?;
        if req.pay_component_id.is_some() && !component.is_active {
            return Err(AppError::Validation(
                "Selected pay component is inactive".into(),
            ));
        }
        if req.pay_component_id.is_some() && req.category.is_none() {
            next_category = component.category.clone();
        } else if next_category != component.category {
            return Err(AppError::Validation(
                "Allowance category must match the selected pay component category".into(),
            ));
        }
        if req.pay_component_id.is_some() && req.is_taxable.is_none() {
            next_taxable = component.subject_to_pcb;
        }
    }

    let next_description = if req.clear_description == Some(true) {
        None
    } else if let Some(ref d) = req.description {
        let trimmed = d.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    } else {
        existing.description.clone()
    };

    let next_amount = req.amount.unwrap_or(existing.amount);
    let next_recurring = req.is_recurring.unwrap_or(existing.is_recurring);
    let next_effective_from = req.effective_from.unwrap_or(existing.effective_from);
    let next_effective_to = if req.clear_effective_to == Some(true) {
        None
    } else {
        req.effective_to.or(existing.effective_to)
    };
    let next_active = req.is_active.unwrap_or(existing.is_active);

    validate_allowance_fields(
        &next_category,
        &next_name,
        next_description.as_deref(),
        next_amount,
        next_effective_from,
        next_effective_to,
    )?;

    employee_allowances::update(
        &mut *tx,
        allowance_id,
        employee_id,
        company_id,
        next_component_id,
        &next_category,
        &next_name,
        next_description.as_deref(),
        next_amount,
        next_taxable,
        next_recurring,
        next_effective_from,
        next_effective_to,
        next_active,
        actor_id,
    )
    .await?;

    let updated = employee_allowances::find_by_id(&mut *tx, allowance_id, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee allowance not found".into()))?;

    let mut audit_new = serde_json::to_value(&updated).unwrap_or_default();
    if is_self_target
        && actor_is_super_admin
        && let Some(obj) = audit_new.as_object_mut()
    {
        obj.insert(
            "self_allowance_override".into(),
            serde_json::Value::Bool(true),
        );
    }
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "update_employee_allowance",
        "employee_allowance",
        Some(updated.id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        Some(audit_new),
        Some(&format!(
            "Updated recurring {} '{}' ({} sen) for {} {}",
            updated.category, updated.name, updated.amount, emp_no, emp_name
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

#[allow(clippy::too_many_arguments)]
pub async fn delete(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    allowance_id: Uuid,
    actor_id: Uuid,
    actor_is_super_admin: bool,
    hide_archived: bool,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let (emp_name, emp_no) =
        employees::name_and_number_visible(&mut *tx, employee_id, company_id, hide_archived)
            .await?
            .ok_or_else(|| AppError::NotFound("Employee not found".into()))?;
    let is_self_target =
        users::is_employee_owned_by_user(&mut *tx, actor_id, employee_id, company_id).await?;
    if is_self_target && !actor_is_super_admin {
        return Err(AppError::Forbidden(
            "You cannot modify your own recurring allowances or deductions".into(),
        ));
    }

    let existing = employee_allowances::find_by_id(&mut *tx, allowance_id, employee_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Employee allowance not found".into()))?;

    employee_allowances::delete(&mut *tx, allowance_id, employee_id, company_id).await?;

    let audit_new = (is_self_target && actor_is_super_admin)
        .then(|| serde_json::json!({ "self_allowance_override": true }));
    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "delete_employee_allowance",
        "employee_allowance",
        Some(allowance_id),
        Some(serde_json::to_value(&existing).unwrap_or_default()),
        audit_new,
        Some(&format!(
            "Deleted recurring {} '{}' for {} {}",
            existing.category, existing.name, emp_no, emp_name
        )),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(())
}
