//! Employee-initiated peer shift swap workflow with manager approval.

use std::collections::HashMap;

use sqlx::PgPool;
use time::{Date, Time};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::shift::{CreateShiftSwapRequest, PeerRespondShiftSwapRequest, ShiftSwap};
use crate::repositories::employee_work_schedules::{self, NewScheduleRow};
use crate::repositories::{
    company_work_schedules, employees, shift_swaps, users, working_day_config,
};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::notification_service;
use crate::services::shift_schedule_service;

const ENTITY: &str = "shift_swap";

pub async fn list_my_swaps(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<ShiftSwap>> {
    shift_swaps::list_for_employee(pool, company_id, employee_id).await
}

pub async fn list_company_swaps(
    pool: &PgPool,
    company_id: Uuid,
    status: Option<&str>,
) -> AppResult<Vec<ShiftSwap>> {
    let cleaned = status.map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = cleaned
        && !matches!(
            s,
            "pending_peer" | "pending_manager" | "approved" | "rejected" | "cancelled"
        )
    {
        return Err(AppError::BadRequest(format!(
            "Invalid shift swap status filter '{s}'"
        )));
    }
    shift_swaps::list_for_company(pool, company_id, cleaned).await
}

pub async fn create_swap(
    pool: &PgPool,
    company_id: Uuid,
    requester_employee_id: Uuid,
    actor_user_id: Uuid,
    req: CreateShiftSwapRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ShiftSwap> {
    if requester_employee_id == req.target_employee_id {
        return Err(AppError::Validation(
            "You cannot request a shift swap with yourself".into(),
        ));
    }

    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if reason.as_deref().is_some_and(|r| r.chars().count() > 500) {
        return Err(AppError::Validation(
            "Shift swap reason must not exceed 500 characters".into(),
        ));
    }

    if !employees::exists_in_company(pool, req.target_employee_id, company_id).await? {
        return Err(AppError::NotFound("Target employee not found".into()));
    }

    let today = shift_schedule_service::company_today(pool, company_id).await?;
    if req.requester_work_date < today || req.target_work_date < today {
        return Err(AppError::Validation(
            "Shift swap dates cannot be in the past".into(),
        ));
    }

    let created = shift_swaps::insert(
        pool,
        company_id,
        requester_employee_id,
        req.target_employee_id,
        req.requester_work_date,
        req.target_work_date,
        reason.as_deref(),
        actor_user_id,
    )
    .await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_user_id),
        "create",
        ENTITY,
        Some(created.id),
        None,
        Some(serde_json::json!({
            "requester_employee_id": created.requester_employee_id,
            "target_employee_id": created.target_employee_id,
            "requester_work_date": created.requester_work_date.to_string(),
            "target_work_date": created.target_work_date.to_string(),
        })),
        Some("Shift swap requested"),
        audit_meta,
    )
    .await;

    let requester_label = created.requester_name.as_deref().unwrap_or("A colleague");
    let _ = notification_service::notify_employees_structured(
        pool,
        company_id,
        &[created.target_employee_id],
        "shift_swap_requested",
        "Shift Swap Request",
        &format!(
            "{} wants to swap shifts ({} <-> {}).",
            requester_label, created.requester_work_date, created.target_work_date
        ),
        Some(ENTITY),
        Some(created.id),
        Some("shifts.swap_requested"),
        Some(serde_json::json!({
            "requester": requester_label,
            "requester_date": created.requester_work_date.to_string(),
            "target_date": created.target_work_date.to_string(),
        })),
    )
    .await;

    Ok(created)
}

pub async fn peer_respond(
    pool: &PgPool,
    company_id: Uuid,
    swap_id: Uuid,
    responder_employee_id: Uuid,
    actor_user_id: Uuid,
    req: PeerRespondShiftSwapRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ShiftSwap> {
    let notes = req
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if notes.as_deref().is_some_and(|n| n.chars().count() > 500) {
        return Err(AppError::Validation(
            "Notes must not exceed 500 characters".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    let existing = shift_swaps::get_locked(&mut *tx, swap_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift swap request not found".into()))?;

    if existing.target_employee_id != responder_employee_id {
        return Err(AppError::Forbidden(
            "Only the requested colleague can respond to this shift swap".into(),
        ));
    }
    if existing.status != "pending_peer" {
        return Err(AppError::BadRequest(
            "This shift swap is no longer awaiting colleague response".into(),
        ));
    }

    let next_status = if req.accept {
        "pending_manager"
    } else {
        "rejected"
    };
    let updated = shift_swaps::set_peer_response(
        &mut *tx,
        swap_id,
        company_id,
        next_status,
        actor_user_id,
        notes.as_deref(),
    )
    .await?
    .ok_or_else(|| AppError::Conflict("Shift swap state changed concurrently".into()))?;
    tx.commit().await?;

    let action = if req.accept {
        "peer_accept"
    } else {
        "peer_reject"
    };
    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_user_id),
        action,
        ENTITY,
        Some(updated.id),
        Some(serde_json::json!({ "status": existing.status })),
        Some(serde_json::json!({ "status": updated.status, "notes": notes })),
        Some("Colleague responded to shift swap"),
        audit_meta,
    )
    .await;

    let target_label = updated.target_name.as_deref().unwrap_or("Your colleague");
    if req.accept {
        let _ = notification_service::notify_employees_structured(
            pool,
            company_id,
            &[updated.requester_employee_id],
            "shift_swap_peer_accepted",
            "Colleague Accepted Shift Swap",
            &format!(
                "{} accepted your shift swap ({} <-> {}). Pending manager approval.",
                target_label, updated.requester_work_date, updated.target_work_date
            ),
            Some(ENTITY),
            Some(updated.id),
            Some("shifts.swap_peer_accepted"),
            Some(serde_json::json!({
                "colleague": target_label,
                "requester_date": updated.requester_work_date.to_string(),
                "target_date": updated.target_work_date.to_string(),
            })),
        )
        .await;

        let requester_label = updated.requester_name.as_deref().unwrap_or("Employee");
        let _ = notification_service::notify_admins_structured(
            pool,
            company_id,
            "shift_swap_pending_approval",
            "Shift Swap Pending Approval",
            &format!(
                "{} and {} agreed to swap shifts ({} <-> {}).",
                requester_label,
                target_label,
                updated.requester_work_date,
                updated.target_work_date
            ),
            Some(ENTITY),
            Some(updated.id),
            Some("shifts.swap_pending_approval"),
            Some(serde_json::json!({
                "requester": requester_label,
                "target": target_label,
                "requester_date": updated.requester_work_date.to_string(),
                "target_date": updated.target_work_date.to_string(),
            })),
        )
        .await;
    } else {
        let _ = notification_service::notify_employees_structured(
            pool,
            company_id,
            &[updated.requester_employee_id],
            "shift_swap_rejected",
            "Shift Swap Declined",
            &format!(
                "{} declined your shift swap ({} <-> {}).",
                target_label, updated.requester_work_date, updated.target_work_date
            ),
            Some(ENTITY),
            Some(updated.id),
            Some("shifts.swap_rejected"),
            Some(serde_json::json!({
                "requester_date": updated.requester_work_date.to_string(),
                "target_date": updated.target_work_date.to_string(),
            })),
        )
        .await;
    }

    Ok(updated)
}

pub async fn cancel_swap(
    pool: &PgPool,
    company_id: Uuid,
    swap_id: Uuid,
    requester_employee_id: Uuid,
    actor_user_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let existing = shift_swaps::get_locked(&mut *tx, swap_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift swap request not found".into()))?;
    if existing.requester_employee_id != requester_employee_id {
        return Err(AppError::Forbidden(
            "Only the requester can cancel this shift swap".into(),
        ));
    }
    if !matches!(existing.status.as_str(), "pending_peer" | "pending_manager") {
        return Err(AppError::BadRequest(
            "Only pending shift swaps can be cancelled".into(),
        ));
    }
    let rows =
        shift_swaps::cancel_by_requester(&mut *tx, swap_id, company_id, requester_employee_id)
            .await?;
    if rows == 0 {
        return Err(AppError::Conflict(
            "Shift swap state changed concurrently".into(),
        ));
    }
    tx.commit().await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_user_id),
        "cancel",
        ENTITY,
        Some(swap_id),
        Some(serde_json::json!({ "status": existing.status })),
        Some(serde_json::json!({ "status": "cancelled" })),
        Some("Shift swap cancelled by requester"),
        audit_meta,
    )
    .await;

    Ok(())
}

async fn resolve_snapshot_row(
    conn: &mut sqlx::PgConnection,
    _company_id: Uuid,
    employee_id: Uuid,
    work_date: Date,
    default_timing: (Time, Time, i32),
    working_days: &HashMap<i16, bool>,
) -> AppResult<NewScheduleRow> {
    let dow = work_date.weekday().number_days_from_sunday() as i16;
    if let Some(eff) =
        employee_work_schedules::find_effective_for_swap(&mut *conn, employee_id, work_date).await?
        && eff.is_active
    {
        return Ok(NewScheduleRow {
            day_of_week: dow,
            is_active: true,
            is_day_off: eff.is_day_off,
            is_open: eff.is_open,
            start_time: eff.start_time,
            end_time: eff.end_time,
            grace_minutes: eff.grace_minutes,
            shift_template_id: eff.shift_template_id,
        });
    }

    let is_working = working_days
        .get(&dow)
        .copied()
        .unwrap_or(!(dow == 0 || dow == 6));
    Ok(NewScheduleRow {
        day_of_week: dow,
        is_active: true,
        is_day_off: !is_working,
        is_open: false,
        start_time: default_timing.0,
        end_time: default_timing.1,
        grace_minutes: default_timing.2,
        shift_template_id: None,
    })
}

pub async fn approve_swap(
    pool: &PgPool,
    company_id: Uuid,
    swap_id: Uuid,
    reviewer_id: Uuid,
    review_notes: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ShiftSwap> {
    let notes = review_notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if notes.as_deref().is_some_and(|n| n.chars().count() > 500) {
        return Err(AppError::Validation(
            "Review notes must not exceed 500 characters".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    let existing = shift_swaps::get_locked(&mut *tx, swap_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift swap request not found".into()))?;
    if existing.status != "pending_manager" {
        return Err(AppError::BadRequest(
            "Shift swap must be accepted by the colleague before manager approval".into(),
        ));
    }
    let today = shift_schedule_service::company_today(pool, company_id).await?;
    if existing.requester_work_date < today || existing.target_work_date < today {
        return Err(AppError::BadRequest(
            "Cannot approve a shift swap whose dates are in the past".into(),
        ));
    }

    let reviewer = users::get_by_id(&mut *tx, reviewer_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("User not found".into()))?;
    let is_super_admin = reviewer.roles.iter().any(|r| r == "super_admin");
    if !is_super_admin
        && (users::is_employee_owned_by_user(
            &mut *tx,
            reviewer_id,
            existing.requester_employee_id,
            company_id,
        )
        .await?
            || users::is_employee_owned_by_user(
                &mut *tx,
                reviewer_id,
                existing.target_employee_id,
                company_id,
            )
            .await?)
    {
        return Err(AppError::Forbidden(
            "You cannot approve your own shift swap request.".into(),
        ));
    }

    let locked_ids = employees::lock_pair_in_order(
        &mut *tx,
        company_id,
        &[existing.requester_employee_id, existing.target_employee_id],
    )
    .await?;
    if locked_ids.len() < 2 {
        return Err(AppError::BadRequest(
            "One or both employees are no longer active".into(),
        ));
    }

    let default_timing = company_work_schedules::find_default_timing(&mut *tx, company_id)
        .await?
        .unwrap_or_else(|| {
            (
                Time::from_hms(9, 0, 0).expect("valid time"),
                Time::from_hms(18, 0, 0).expect("valid time"),
                15,
            )
        });
    let working_days: HashMap<i16, bool> =
        working_day_config::list_for_company(&mut *tx, company_id)
            .await?
            .into_iter()
            .map(|w| (w.day_of_week, w.is_working_day))
            .collect();

    let requester_row = resolve_snapshot_row(
        &mut tx,
        company_id,
        existing.requester_employee_id,
        existing.requester_work_date,
        default_timing,
        &working_days,
    )
    .await?;
    let target_row = resolve_snapshot_row(
        &mut tx,
        company_id,
        existing.target_employee_id,
        existing.target_work_date,
        default_timing,
        &working_days,
    )
    .await?;

    // Requester gets target's shift on requester's date; target gets requester's shift on target's date.
    let mut row_for_requester = target_row;
    row_for_requester.day_of_week = existing
        .requester_work_date
        .weekday()
        .number_days_from_sunday() as i16;
    let mut row_for_target = requester_row;
    row_for_target.day_of_week = existing
        .target_work_date
        .weekday()
        .number_days_from_sunday() as i16;

    employee_work_schedules::upsert_date(
        &mut tx,
        company_id,
        existing.requester_employee_id,
        existing.requester_work_date,
        reviewer_id,
        &row_for_requester,
    )
    .await?;
    employee_work_schedules::upsert_date(
        &mut tx,
        company_id,
        existing.target_employee_id,
        existing.target_work_date,
        reviewer_id,
        &row_for_target,
    )
    .await?;

    let updated = shift_swaps::set_manager_decision(
        &mut *tx,
        swap_id,
        company_id,
        "approved",
        reviewer_id,
        notes.as_deref(),
    )
    .await?
    .ok_or_else(|| AppError::Conflict("Shift swap state changed concurrently".into()))?;
    tx.commit().await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(reviewer_id),
        "approve",
        ENTITY,
        Some(updated.id),
        Some(serde_json::json!({ "status": existing.status })),
        Some(serde_json::json!({
            "status": updated.status,
            "requester_employee_id": updated.requester_employee_id,
            "target_employee_id": updated.target_employee_id,
            "requester_work_date": updated.requester_work_date.to_string(),
            "target_work_date": updated.target_work_date.to_string(),
            "review_notes": notes,
        })),
        Some("Shift swap approved and dated schedules updated"),
        audit_meta,
    )
    .await;

    let _ = notification_service::notify_employees_structured(
        pool,
        company_id,
        &[updated.requester_employee_id, updated.target_employee_id],
        "shift_swap_approved",
        "Shift Swap Approved",
        &format!(
            "Your shift swap ({} <-> {}) has been approved.",
            updated.requester_work_date, updated.target_work_date
        ),
        Some(ENTITY),
        Some(updated.id),
        Some("shifts.swap_approved"),
        Some(serde_json::json!({
            "requester_date": updated.requester_work_date.to_string(),
            "target_date": updated.target_work_date.to_string(),
        })),
    )
    .await;

    Ok(updated)
}

pub async fn reject_swap(
    pool: &PgPool,
    company_id: Uuid,
    swap_id: Uuid,
    reviewer_id: Uuid,
    review_notes: Option<&str>,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<ShiftSwap> {
    let notes = review_notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if notes.as_deref().is_some_and(|n| n.chars().count() > 500) {
        return Err(AppError::Validation(
            "Review notes must not exceed 500 characters".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    let existing = shift_swaps::get_locked(&mut *tx, swap_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Shift swap request not found".into()))?;
    if existing.status != "pending_manager" {
        return Err(AppError::BadRequest(
            "Only colleague-accepted pending shift swaps can be rejected".into(),
        ));
    }
    let updated = shift_swaps::set_manager_decision(
        &mut *tx,
        swap_id,
        company_id,
        "rejected",
        reviewer_id,
        notes.as_deref(),
    )
    .await?
    .ok_or_else(|| AppError::Conflict("Shift swap state changed concurrently".into()))?;
    tx.commit().await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(reviewer_id),
        "reject",
        ENTITY,
        Some(updated.id),
        Some(serde_json::json!({ "status": existing.status })),
        Some(serde_json::json!({ "status": updated.status, "review_notes": notes })),
        Some("Shift swap rejected by manager"),
        audit_meta,
    )
    .await;

    let _ = notification_service::notify_employees_structured(
        pool,
        company_id,
        &[updated.requester_employee_id, updated.target_employee_id],
        "shift_swap_rejected",
        "Shift Swap Rejected",
        &format!(
            "Your shift swap ({} <-> {}) was not approved.",
            updated.requester_work_date, updated.target_work_date
        ),
        Some(ENTITY),
        Some(updated.id),
        Some("shifts.swap_rejected"),
        Some(serde_json::json!({
            "requester_date": updated.requester_work_date.to_string(),
            "target_date": updated.target_work_date.to_string(),
        })),
    )
    .await;

    Ok(updated)
}
