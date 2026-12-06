//! Company-scoped Pay Components catalog with statutory and proration rules.

use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::pay_component::{
    CreatePayComponentRequest, DeletePayComponentOutcome, PayComponent, UpdatePayComponentRequest,
};
use crate::models::payroll::MAX_MONEY_SEN;
use crate::repositories::pay_components;
use crate::services::audit_service::{self, AuditRequestMeta};

const RESERVED_ITEM_TYPES: &[&str] = &[
    "overtime",
    "claim_reimbursement",
    "unpaid_leave",
    "attendance_unpaid_absence",
    "basic_salary",
    "pcb",
    "epf",
    "socso",
    "eis",
    "lindung_24h",
    "cp38",
    "zakat",
    "ptptn",
    "tabung_haji",
];

fn validate_code(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_ascii_uppercase();
    if !(2..=50).contains(&normalized.len()) {
        return Err(AppError::Validation(
            "Pay component code must be 2 to 50 characters.".into(),
        ));
    }
    let mut chars = normalized.chars();
    let Some(first) = chars.next() else {
        return Err(AppError::Validation(
            "Pay component code cannot be blank.".into(),
        ));
    };
    if !first.is_ascii_uppercase()
        || !chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(AppError::Validation(
            "Pay component code must start with A-Z and use only A-Z, 0-9, and _.".into(),
        ));
    }
    Ok(normalized)
}

fn validate_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 {
        return Err(AppError::Validation(
            "Pay component name must be 1 to 120 characters.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_category(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if !matches!(normalized.as_str(), "earning" | "deduction") {
        return Err(AppError::Validation(
            "Category must be 'earning' or 'deduction'.".into(),
        ));
    }
    Ok(normalized)
}

fn validate_item_type(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 50 {
        return Err(AppError::Validation(
            "Item type must be 1 to 50 characters.".into(),
        ));
    }
    if RESERVED_ITEM_TYPES.contains(&normalized.as_str()) {
        return Err(AppError::Validation(format!(
            "Item type '{normalized}' is reserved for system-generated payslip lines."
        )));
    }
    Ok(normalized)
}

fn validate_proration_mode(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if !matches!(normalized.as_str(), "calendar_days" | "none") {
        return Err(AppError::Validation(
            "Proration mode must be 'calendar_days' or 'none'.".into(),
        ));
    }
    Ok(normalized)
}

fn clean_opt(val: Option<&str>, max_len: usize, field: &str) -> AppResult<Option<String>> {
    match val.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max_len => Err(AppError::Validation(format!(
            "{field} must be at most {max_len} characters."
        ))),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn validate_tax_exempt_cap(cap: Option<i64>) -> AppResult<Option<i64>> {
    if let Some(v) = cap
        && !(0..=MAX_MONEY_SEN).contains(&v)
    {
        return Err(AppError::Validation(format!(
            "Tax-exempt cap must be between 0 and {MAX_MONEY_SEN} sen."
        )));
    }
    Ok(cap)
}

fn map_unique_conflict(err: AppError) -> AppError {
    if let AppError::Database(ref db_err) = err
        && let Some(pg) = db_err.as_database_error()
        && pg.code().as_deref() == Some("23505")
    {
        return AppError::Conflict("A pay component with this code already exists.".into());
    }
    err
}

pub async fn list(
    pool: &PgPool,
    company_id: Uuid,
    category: Option<&str>,
    include_inactive: bool,
) -> AppResult<Vec<PayComponent>> {
    let normalized_cat = match category.map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => Some(validate_category(c)?),
        None => None,
    };
    pay_components::list_for_company(
        pool,
        company_id,
        normalized_cat.as_deref(),
        include_inactive,
    )
    .await
}

pub async fn create(
    pool: &PgPool,
    company_id: Uuid,
    req: CreatePayComponentRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayComponent> {
    let code = validate_code(&req.code)?;
    let name = validate_name(&req.name)?;
    let description = clean_opt(req.description.as_deref(), 500, "description")?;
    let category = validate_category(&req.category)?;
    let item_type = validate_item_type(&req.item_type)?;
    let proration_mode = validate_proration_mode(req.proration_mode.as_deref().unwrap_or(
        if category == "earning" {
            "calendar_days"
        } else {
            "none"
        },
    ))?;
    let ea_form_box = clean_opt(req.ea_form_box.as_deref(), 20, "ea_form_box")?;
    let gl_account_code = clean_opt(req.gl_account_code.as_deref(), 40, "gl_account_code")?;
    let tax_exempt_cap_sen = validate_tax_exempt_cap(req.tax_exempt_cap_sen)?;

    let (subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf, cap) =
        if category == "deduction" {
            if req.subject_to_epf == Some(true)
                || req.subject_to_socso == Some(true)
                || req.subject_to_eis == Some(true)
                || req.subject_to_pcb == Some(true)
                || req.subject_to_hrdf == Some(true)
                || tax_exempt_cap_sen.is_some()
            {
                return Err(AppError::Validation(
                    "Deduction pay components cannot be flagged as subject to EPF/SOCSO/EIS/PCB/HRDF or carry a tax-exempt cap.".into(),
                ));
            }
            (false, false, false, false, false, None)
        } else {
            (
                req.subject_to_epf.unwrap_or(true),
                req.subject_to_socso.unwrap_or(true),
                req.subject_to_eis.unwrap_or(true),
                req.subject_to_pcb.unwrap_or(true),
                req.subject_to_hrdf.unwrap_or(true),
                tax_exempt_cap_sen,
            )
        };

    let sort_order = req.sort_order.unwrap_or(100);

    let mut tx = pool.begin().await?;
    let created = pay_components::insert(
        &mut *tx,
        company_id,
        &code,
        &name,
        description.as_deref(),
        &category,
        &item_type,
        subject_to_epf,
        subject_to_socso,
        subject_to_eis,
        subject_to_pcb,
        subject_to_hrdf,
        cap,
        &proration_mode,
        ea_form_box.as_deref(),
        gl_account_code.as_deref(),
        sort_order,
        actor_id,
    )
    .await
    .map_err(map_unique_conflict)?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "pay_component_created",
        "pay_component",
        Some(created.id),
        None,
        Some(serde_json::json!({
            "code": created.code,
            "name": created.name,
            "category": created.category,
            "item_type": created.item_type,
            "subject_to_epf": created.subject_to_epf,
            "subject_to_socso": created.subject_to_socso,
            "subject_to_eis": created.subject_to_eis,
            "subject_to_pcb": created.subject_to_pcb,
            "proration_mode": created.proration_mode,
        })),
        Some("Created pay component"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(created)
}

pub async fn update(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    req: UpdatePayComponentRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<PayComponent> {
    let mut tx = pool.begin().await?;
    let existing = pay_components::get_for_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Pay component not found".into()))?;

    if existing.is_system {
        if let Some(ref c) = req.code
            && c.trim().to_ascii_uppercase() != existing.code
        {
            return Err(AppError::Forbidden(
                "System default pay component codes cannot be renamed.".into(),
            ));
        }
        if let Some(ref cat) = req.category
            && cat.trim().to_ascii_lowercase() != existing.category
        {
            return Err(AppError::Forbidden(
                "System default pay component category cannot be changed.".into(),
            ));
        }
        if let Some(ref it) = req.item_type
            && it.trim().to_ascii_lowercase() != existing.item_type
        {
            return Err(AppError::Forbidden(
                "System default pay component item type cannot be changed.".into(),
            ));
        }
    }

    let code = match req.code {
        Some(c) => validate_code(&c)?,
        None => existing.code.clone(),
    };
    let name = match req.name {
        Some(n) => validate_name(&n)?,
        None => existing.name.clone(),
    };
    let description = if req.clear_description == Some(true) {
        None
    } else if req.description.is_some() {
        clean_opt(req.description.as_deref(), 500, "description")?
    } else {
        existing.description.clone()
    };
    let category = match req.category {
        Some(c) => validate_category(&c)?,
        None => existing.category.clone(),
    };
    let item_type = match req.item_type {
        Some(it) => validate_item_type(&it)?,
        None => existing.item_type.clone(),
    };
    let proration_mode = match req.proration_mode {
        Some(pm) => validate_proration_mode(&pm)?,
        None => existing.proration_mode.clone(),
    };
    let ea_form_box = if req.clear_ea_form_box == Some(true) {
        None
    } else if req.ea_form_box.is_some() {
        clean_opt(req.ea_form_box.as_deref(), 20, "ea_form_box")?
    } else {
        existing.ea_form_box.clone()
    };
    let gl_account_code = if req.clear_gl_account_code == Some(true) {
        None
    } else if req.gl_account_code.is_some() {
        clean_opt(req.gl_account_code.as_deref(), 40, "gl_account_code")?
    } else {
        existing.gl_account_code.clone()
    };
    let requested_cap = if req.clear_tax_exempt_cap == Some(true) {
        None
    } else if req.tax_exempt_cap_sen.is_some() {
        validate_tax_exempt_cap(req.tax_exempt_cap_sen)?
    } else {
        existing.tax_exempt_cap_sen
    };

    let (subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf, cap) =
        if category == "deduction" {
            if req.subject_to_epf == Some(true)
                || req.subject_to_socso == Some(true)
                || req.subject_to_eis == Some(true)
                || req.subject_to_pcb == Some(true)
                || req.subject_to_hrdf == Some(true)
                || requested_cap.is_some()
            {
                return Err(AppError::Validation(
                    "Deduction pay components cannot be flagged as subject to EPF/SOCSO/EIS/PCB/HRDF or carry a tax-exempt cap.".into(),
                ));
            }
            (false, false, false, false, false, None)
        } else {
            (
                req.subject_to_epf.unwrap_or(existing.subject_to_epf),
                req.subject_to_socso.unwrap_or(existing.subject_to_socso),
                req.subject_to_eis.unwrap_or(existing.subject_to_eis),
                req.subject_to_pcb.unwrap_or(existing.subject_to_pcb),
                req.subject_to_hrdf.unwrap_or(existing.subject_to_hrdf),
                requested_cap,
            )
        };

    let sort_order = req.sort_order.unwrap_or(existing.sort_order);
    let is_active = req.is_active.unwrap_or(existing.is_active);

    let updated = pay_components::update(
        &mut *tx,
        id,
        company_id,
        &code,
        &name,
        description.as_deref(),
        &category,
        &item_type,
        subject_to_epf,
        subject_to_socso,
        subject_to_eis,
        subject_to_pcb,
        subject_to_hrdf,
        cap,
        &proration_mode,
        ea_form_box.as_deref(),
        gl_account_code.as_deref(),
        sort_order,
        is_active,
        actor_id,
    )
    .await
    .map_err(map_unique_conflict)?
    .ok_or_else(|| AppError::NotFound("Pay component not found".into()))?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "pay_component_updated",
        "pay_component",
        Some(updated.id),
        Some(serde_json::json!({
            "code": existing.code,
            "name": existing.name,
            "subject_to_epf": existing.subject_to_epf,
            "subject_to_socso": existing.subject_to_socso,
            "subject_to_eis": existing.subject_to_eis,
            "subject_to_pcb": existing.subject_to_pcb,
            "proration_mode": existing.proration_mode,
            "is_active": existing.is_active,
        })),
        Some(serde_json::json!({
            "code": updated.code,
            "name": updated.name,
            "subject_to_epf": updated.subject_to_epf,
            "subject_to_socso": updated.subject_to_socso,
            "subject_to_eis": updated.subject_to_eis,
            "subject_to_pcb": updated.subject_to_pcb,
            "proration_mode": updated.proration_mode,
            "is_active": updated.is_active,
        })),
        Some("Updated pay component"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

pub async fn remove(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DeletePayComponentOutcome> {
    let mut tx = pool.begin().await?;
    let existing = pay_components::get_for_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Pay component not found".into()))?;

    let refs = pay_components::count_references(&mut *tx, id, company_id).await?;
    let outcome = if existing.is_system || refs > 0 {
        pay_components::deactivate(&mut *tx, id, company_id, actor_id).await?;
        DeletePayComponentOutcome {
            deleted: false,
            deactivated: true,
        }
    } else {
        pay_components::delete(&mut *tx, id, company_id).await?;
        DeletePayComponentOutcome {
            deleted: true,
            deactivated: false,
        }
    };

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        if outcome.deactivated {
            "pay_component_deactivated"
        } else {
            "pay_component_deleted"
        },
        "pay_component",
        Some(id),
        Some(serde_json::json!({
            "code": existing.code,
            "name": existing.name,
            "references": refs,
        })),
        None,
        Some(if outcome.deactivated {
            "Deactivated pay component"
        } else {
            "Deleted pay component"
        }),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(outcome)
}
