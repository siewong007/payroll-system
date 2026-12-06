//! Company leave type management (EA 1955 system defaults + custom company types).

use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::portal::{
    CreateLeaveTypeRequest, LeaveTenureTier, LeaveType, UpdateLeaveTypeRequest,
};
use crate::repositories::leave_types;
use crate::services::audit_service::{self, AuditRequestMeta};

fn validate_count_mode(raw: Option<&str>, fallback: &str) -> AppResult<String> {
    let mode = raw.map(str::trim).unwrap_or(fallback);
    if !matches!(mode, "working_days" | "calendar_days") {
        return Err(AppError::Validation(
            "Leave count mode must be 'working_days' or 'calendar_days'.".into(),
        ));
    }
    Ok(mode.to_string())
}

fn validate_tenure_tiers(tiers: &[LeaveTenureTier]) -> AppResult<Option<serde_json::Value>> {
    if tiers.is_empty() {
        return Ok(None);
    }
    let mut sorted = tiers.to_vec();
    sorted.sort_by_key(|t| t.min_years);
    for (idx, tier) in sorted.iter().enumerate() {
        if tier.min_years < 0 {
            return Err(AppError::Validation(
                "Tenure tier minimum years must be 0 or greater.".into(),
            ));
        }
        if let Some(max_y) = tier.max_years
            && max_y <= tier.min_years
        {
            return Err(AppError::Validation(
                "Tenure tier max years must be greater than min years.".into(),
            ));
        }
        validate_non_negative_days(tier.days, "tier.days")?;
        if let Some(next) = sorted.get(idx + 1) {
            let overlaps = match tier.max_years {
                None => true,
                Some(max_y) => next.min_years < max_y,
            };
            if overlaps {
                return Err(AppError::Validation(
                    "Tenure tiers must not overlap.".into(),
                ));
            }
        }
    }
    let val = serde_json::to_value(&sorted)
        .map_err(|e| AppError::Internal(format!("Serialize tenure_tiers: {e}")))?;
    Ok(Some(val))
}

fn validate_non_negative_days(value: Decimal, field: &str) -> AppResult<Decimal> {
    let min = Decimal::ZERO;
    let max = Decimal::from(365);
    if value < min || value > max {
        return Err(AppError::Validation(format!(
            "{field} must be between 0 and 365 days."
        )));
    }
    Ok(value.round_dp(1))
}

fn validate_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 100 {
        return Err(AppError::Validation(
            "Leave type name must be 1 to 100 characters.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn map_unique_conflict(err: AppError) -> AppError {
    if let AppError::Database(ref db_err) = err
        && let Some(pg) = db_err.as_database_error()
        && pg.code().as_deref() == Some("23505")
    {
        return AppError::Conflict("A leave type with this name already exists.".into());
    }
    err
}

pub async fn list(
    pool: &PgPool,
    company_id: Uuid,
    include_inactive: bool,
) -> AppResult<Vec<LeaveType>> {
    if include_inactive {
        leave_types::list_all_for_company(pool, company_id).await
    } else {
        leave_types::list_active(pool, company_id).await
    }
}

pub async fn create(
    pool: &PgPool,
    company_id: Uuid,
    req: CreateLeaveTypeRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LeaveType> {
    let name = validate_name(&req.name)?;
    let default_days = validate_non_negative_days(req.default_days, "default_days")?;
    let max_carry_forward = validate_non_negative_days(
        req.max_carry_forward.unwrap_or(Decimal::ZERO),
        "max_carry_forward",
    )?;
    let carry_expiry = req.carry_forward_expiry_months.unwrap_or(3);
    if !(0..=24).contains(&carry_expiry) {
        return Err(AppError::Validation(
            "Carry forward expiry must be between 0 and 24 months.".into(),
        ));
    }
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let count_mode = validate_count_mode(req.count_mode.as_deref(), "working_days")?;
    let prorate_mid_year = req.prorate_mid_year.unwrap_or(true);
    let requires_attachment = req.requires_attachment.unwrap_or(false);
    let tenure_tiers = match req.tenure_tiers.as_deref() {
        Some(tiers) => validate_tenure_tiers(tiers)?,
        None => None,
    };

    let mut tx = pool.begin().await?;
    let created = leave_types::insert(
        &mut *tx,
        company_id,
        &name,
        description.as_deref(),
        default_days,
        req.is_paid,
        max_carry_forward,
        carry_expiry,
        &count_mode,
        prorate_mid_year,
        requires_attachment,
        tenure_tiers,
    )
    .await
    .map_err(map_unique_conflict)?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "leave_type_created",
        "leave_type",
        Some(created.id),
        None,
        Some(serde_json::json!({
            "name": created.name,
            "default_days": created.default_days,
            "is_paid": created.is_paid,
            "max_carry_forward": created.max_carry_forward,
            "carry_forward_expiry_months": created.carry_forward_expiry_months,
        })),
        Some("Created leave type"),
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
    req: UpdateLeaveTypeRequest,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<LeaveType> {
    let mut tx = pool.begin().await?;
    let existing = leave_types::find_by_id_in_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Leave type not found".into()))?;

    let next_name = match req.name {
        Some(raw) => validate_name(&raw)?,
        None => existing.name.clone(),
    };
    if existing.is_system && next_name != existing.name {
        return Err(AppError::Validation(
            "System leave types cannot be renamed.".into(),
        ));
    }

    let next_active = req.is_active.unwrap_or(existing.is_active);
    if existing.is_system && !next_active {
        return Err(AppError::Validation(
            "System leave types cannot be deactivated.".into(),
        ));
    }

    let next_default_days = match req.default_days {
        Some(v) => validate_non_negative_days(v, "default_days")?,
        None => existing.default_days,
    };
    let next_max_cf = match req.max_carry_forward {
        Some(v) => validate_non_negative_days(v, "max_carry_forward")?,
        None => existing.max_carry_forward,
    };
    let next_expiry = req
        .carry_forward_expiry_months
        .unwrap_or(existing.carry_forward_expiry_months);
    if !(0..=24).contains(&next_expiry) {
        return Err(AppError::Validation(
            "Carry forward expiry must be between 0 and 24 months.".into(),
        ));
    }

    let next_desc = if req.clear_description.unwrap_or(false) {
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
    let next_paid = req.is_paid.unwrap_or(existing.is_paid);
    let next_count_mode = validate_count_mode(req.count_mode.as_deref(), &existing.count_mode)?;
    let next_prorate = req.prorate_mid_year.unwrap_or(existing.prorate_mid_year);
    let next_requires_att = req
        .requires_attachment
        .unwrap_or(existing.requires_attachment);
    let next_tenure_tiers = if req.clear_tenure_tiers.unwrap_or(false) {
        None
    } else if let Some(ref tiers) = req.tenure_tiers {
        validate_tenure_tiers(tiers)?
    } else {
        existing.tenure_tiers.clone()
    };

    let updated = leave_types::update(
        &mut *tx,
        id,
        company_id,
        &next_name,
        next_desc.as_deref(),
        next_default_days,
        next_paid,
        next_active,
        next_max_cf,
        next_expiry,
        &next_count_mode,
        next_prorate,
        next_requires_att,
        next_tenure_tiers,
    )
    .await
    .map_err(map_unique_conflict)?;

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        "leave_type_updated",
        "leave_type",
        Some(updated.id),
        Some(serde_json::json!({
            "name": existing.name,
            "default_days": existing.default_days,
            "is_paid": existing.is_paid,
            "is_active": existing.is_active,
        })),
        Some(serde_json::json!({
            "name": updated.name,
            "default_days": updated.default_days,
            "is_paid": updated.is_paid,
            "is_active": updated.is_active,
        })),
        Some("Updated leave type"),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(updated)
}

#[derive(Debug, serde::Serialize)]
pub struct DeleteLeaveTypeOutcome {
    pub deleted: bool,
    pub deactivated: bool,
}

pub async fn remove(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<DeleteLeaveTypeOutcome> {
    let mut tx = pool.begin().await?;
    let existing = leave_types::find_by_id_in_company(&mut *tx, id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Leave type not found".into()))?;

    if existing.is_system {
        return Err(AppError::Validation(
            "System leave types cannot be deleted or deactivated.".into(),
        ));
    }

    let referenced = leave_types::is_referenced(&mut *tx, id, company_id).await?;
    let (action, outcome) = if referenced {
        leave_types::deactivate(&mut *tx, id, company_id).await?;
        (
            "leave_type_deactivated",
            DeleteLeaveTypeOutcome {
                deleted: false,
                deactivated: true,
            },
        )
    } else {
        leave_types::delete_unused(&mut *tx, id, company_id).await?;
        (
            "leave_type_deleted",
            DeleteLeaveTypeOutcome {
                deleted: true,
                deactivated: false,
            },
        )
    };

    audit_service::log_action_with_metadata(
        &mut *tx,
        Some(company_id),
        Some(actor_id),
        action,
        "leave_type",
        Some(id),
        Some(serde_json::json!({ "name": existing.name })),
        None,
        Some(if outcome.deactivated {
            "Deactivated referenced leave type"
        } else {
            "Deleted unused leave type"
        }),
        audit_meta,
    )
    .await?;

    tx.commit().await?;
    Ok(outcome)
}
