//! Break punch tracking during active shifts and carpool anomaly dismissals.

use sqlx::PgPool;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::attendance::{
    AttendanceAnomalyDismissal, AttendanceBreak, CreateAnomalyDismissalRequest,
    CurrentBreaksResponse, StartBreakRequest,
};
use crate::repositories::{attendance_anomaly_dismissals, attendance_breaks, employees};
use crate::services::audit_service::{self, AuditRequestMeta};

pub async fn get_current_breaks(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<CurrentBreaksResponse> {
    let Some(record_id) =
        attendance_breaks::find_open_record_in_24h(pool, company_id, employee_id).await?
    else {
        return Ok(CurrentBreaksResponse {
            attendance_record_id: None,
            open_break: None,
            breaks: Vec::new(),
        });
    };

    let breaks = attendance_breaks::list_for_record(pool, company_id, record_id).await?;
    let open_break = breaks.iter().find(|b| b.ended_at.is_none()).cloned();
    Ok(CurrentBreaksResponse {
        attendance_record_id: Some(record_id),
        open_break,
        breaks,
    })
}

pub async fn start_break(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    req: StartBreakRequest,
) -> AppResult<AttendanceBreak> {
    let break_type = req
        .break_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "lunch".to_string());
    if !matches!(break_type.as_str(), "lunch" | "prayer" | "rest" | "other") {
        return Err(AppError::Validation("Invalid break type".into()));
    }

    let notes = req
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if notes.as_deref().is_some_and(|n| n.chars().count() > 200) {
        return Err(AppError::Validation(
            "Break notes must not exceed 200 characters".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    // Acquire the canonical employee lock before locking the attendance row so
    // break punches never deadlock with check-in's on-demand stale closer.
    employees::lock_for_update(&mut *tx, employee_id, company_id).await?;
    let record_id = attendance_breaks::lock_open_record_in_24h(&mut *tx, company_id, employee_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("No active check-in found to start a break".into()))?;

    if attendance_breaks::find_open_break_for_record(&mut *tx, company_id, record_id)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict("A break is already in progress".into()));
    }

    let created = match attendance_breaks::insert_open(
        &mut *tx,
        company_id,
        record_id,
        employee_id,
        &break_type,
        notes.as_deref(),
    )
    .await
    {
        Ok(created) => created,
        Err(AppError::Database(sqlx::Error::Database(ref db_err)))
            if db_err.code().as_deref() == Some("23505") =>
        {
            return Err(AppError::Conflict("A break is already in progress".into()));
        }
        Err(err) => return Err(err),
    };
    tx.commit().await?;
    Ok(created)
}

pub async fn end_break(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<AttendanceBreak> {
    let mut tx = pool.begin().await?;
    // Acquire employees -> attendance_records -> attendance_breaks in canonical
    // lock order so ending a break serializes cleanly with stale auto-close.
    employees::lock_for_update(&mut *tx, employee_id, company_id).await?;
    attendance_breaks::lock_open_record_for_employee(&mut *tx, company_id, employee_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("No active break to end".into()))?;
    let ended = attendance_breaks::close_open_for_employee(&mut *tx, company_id, employee_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("No active break to end".into()))?;
    tx.commit().await?;
    Ok(ended)
}

pub async fn list_anomaly_dismissals(
    pool: &PgPool,
    company_id: Uuid,
) -> AppResult<Vec<AttendanceAnomalyDismissal>> {
    attendance_anomaly_dismissals::list_for_company(pool, company_id).await
}

pub async fn create_anomaly_dismissal(
    pool: &PgPool,
    company_id: Uuid,
    actor_id: Uuid,
    req: CreateAnomalyDismissalRequest,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<AttendanceAnomalyDismissal> {
    if req.employee_a_id == req.employee_b_id {
        return Err(AppError::Validation(
            "Select two different employees".into(),
        ));
    }
    let reason = req.reason.trim();
    let len = reason.chars().count();
    if !(3..=500).contains(&len) {
        return Err(AppError::Validation(
            "Dismissal reason must be between 3 and 500 characters".into(),
        ));
    }
    let valid_days = req.valid_days.unwrap_or(90);
    if !(1..=365).contains(&valid_days) {
        return Err(AppError::Validation(
            "Dismissal duration must be between 1 and 365 days".into(),
        ));
    }

    if !employees::exists_in_company(pool, req.employee_a_id, company_id).await?
        || !employees::exists_in_company(pool, req.employee_b_id, company_id).await?
    {
        return Err(AppError::NotFound("Employee not found".into()));
    }

    let (emp_a, emp_b) = if req.employee_a_id < req.employee_b_id {
        (req.employee_a_id, req.employee_b_id)
    } else {
        (req.employee_b_id, req.employee_a_id)
    };

    let saved = attendance_anomaly_dismissals::upsert(
        pool, company_id, emp_a, emp_b, reason, actor_id, valid_days,
    )
    .await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "create",
        "attendance_anomaly_dismissal",
        Some(saved.id),
        None,
        Some(serde_json::json!({
            "employee_a_id": saved.employee_a_id,
            "employee_b_id": saved.employee_b_id,
            "reason": saved.reason,
            "valid_days": valid_days,
        })),
        Some("Paired check-in anomaly dismissed"),
        audit_meta,
    )
    .await;

    Ok(saved)
}

pub async fn delete_anomaly_dismissal(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    actor_id: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<()> {
    let rows = attendance_anomaly_dismissals::delete(pool, id, company_id).await?;
    if rows == 0 {
        return Err(AppError::NotFound("Anomaly dismissal not found".into()));
    }

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(actor_id),
        "delete",
        "attendance_anomaly_dismissal",
        Some(id),
        None,
        None,
        Some("Paired check-in anomaly dismissal removed"),
        audit_meta,
    )
    .await;

    Ok(())
}
