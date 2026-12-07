//! Data access for the `leave_requests` table. Single-row reads here join
//! `leave_types` only to denormalize `leave_type_name` onto the `LeaveRequest`
//! model; the employee-facing list view lives in `reads::approvals`.

use rust_decimal::Decimal;
use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::portal::LeaveRequest;

#[allow(clippy::too_many_arguments)]
pub async fn insert_with_type(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    leave_type_id: Uuid,
    start_date: Date,
    end_date: Date,
    days: Decimal,
    half_day_session: Option<&str>,
    year_allocations: Option<serde_json::Value>,
    reason: Option<String>,
    attachment_url: Option<String>,
    attachment_name: Option<String>,
    created_by: Option<Uuid>,
) -> AppResult<LeaveRequest> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"WITH new_lr AS (
            INSERT INTO leave_requests
                (employee_id, company_id, leave_type_id, start_date, end_date, days, half_day_session, year_allocations, reason, attachment_url, attachment_name, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            RETURNING *
        )
        SELECT nlr.id, nlr.employee_id, nlr.company_id, nlr.leave_type_id,
            nlr.start_date, nlr.end_date, nlr.days, nlr.half_day_session, nlr.year_allocations,
            nlr.reason, nlr.status,
            nlr.reviewed_by, nlr.reviewed_at, nlr.review_notes,
            nlr.attachment_url, nlr.attachment_name,
            nlr.created_at, nlr.updated_at,
            nlr.created_by, nlr.updated_by, nlr.editor_ids,
            nlr.current_approval_level, nlr.required_approval_levels,
            nlr.level1_reviewed_by, nlr.level1_reviewed_at, nlr.level1_review_notes, nlr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM new_lr nlr
        JOIN leave_types lt ON nlr.leave_type_id = lt.id"#,
        employee_id,
        company_id,
        leave_type_id,
        start_date,
        end_date,
        days,
        half_day_session,
        year_allocations,
        reason,
        attachment_url,
        attachment_name,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(leave)
}

/// A pending request (with its type name), or `None` if missing/not editable.
/// Whether the employee already has a live request covering any of these dates.
///
/// `exclude_request_id` lets an edit ignore the row being edited. Only pending and
/// approved requests count — cancelled and rejected ones free their dates up.
/// Without this an employee could submit the same dates twice and have both
/// approved, deducting the balance twice for one absence.
pub async fn overlaps_existing(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    start_date: Date,
    end_date: Date,
    exclude_request_id: Option<Uuid>,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM leave_requests
            WHERE employee_id = $1
              AND status IN ('pending', 'approved')
              AND start_date <= $3
              AND end_date >= $2
              AND ($4::uuid IS NULL OR id <> $4)
        ) AS "exists!""#,
        employee_id,
        start_date,
        end_date,
        exclude_request_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn get_pending_with_type(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<LeaveRequest>> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        WHERE lr.id = $1 AND lr.company_id = $2 AND lr.status = 'pending'"#,
        request_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(leave)
}

pub async fn get_pending_with_type_for_update(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<LeaveRequest>> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        WHERE lr.id = $1 AND lr.company_id = $2 AND lr.status = 'pending'
        FOR UPDATE OF lr"#,
        request_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(leave)
}

/// A cancelled request (with its type name), or `None` if missing/not deletable.
pub async fn get_cancelled_with_type(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<LeaveRequest>> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        WHERE lr.id = $1 AND lr.company_id = $2 AND lr.status = 'cancelled'"#,
        request_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(leave)
}

/// A cancellable request (pending/approved/rejected) with its type name.
pub async fn get_cancellable_with_type(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<LeaveRequest>> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        WHERE lr.id = $1
          AND lr.company_id = $2
          AND lr.status IN ('pending', 'approved', 'rejected')
        FOR UPDATE OF lr"#,
        request_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(leave)
}

#[allow(clippy::too_many_arguments)]
pub async fn update_full(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    leave_type_id: Uuid,
    start_date: Date,
    end_date: Date,
    days: Decimal,
    half_day_session: Option<&str>,
    year_allocations: Option<serde_json::Value>,
    reason: Option<String>,
    attachment_url: Option<String>,
    attachment_name: Option<String>,
    updated_by: Option<Uuid>,
) -> AppResult<Option<LeaveRequest>> {
    let updated = sqlx::query_as!(
        LeaveRequest,
        r#"UPDATE leave_requests
        SET employee_id = $3,
            leave_type_id = $4,
            start_date = $5,
            end_date = $6,
            days = $7,
            half_day_session = $8,
            year_allocations = $9,
            reason = CASE WHEN $10::text IS NULL THEN reason ELSE NULLIF($10, '') END,
            attachment_url = CASE WHEN $11::text IS NULL THEN attachment_url ELSE NULLIF($11, '') END,
            attachment_name = CASE WHEN $12::text IS NULL THEN attachment_name ELSE NULLIF($12, '') END,
            updated_by = COALESCE($13, updated_by),
            editor_ids = CASE
                WHEN $13::uuid IS NULL OR $13 = ANY(editor_ids) THEN editor_ids
                ELSE array_append(editor_ids, $13)
            END,
            updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'pending'
          AND EXISTS (
              SELECT 1 FROM employees e
              WHERE e.id = leave_requests.employee_id
                AND e.company_id = $2
                AND e.deleted_at IS NULL
                AND e.archived_at IS NULL
          )
        RETURNING *,
            (SELECT name FROM leave_types WHERE id = leave_type_id) AS "leave_type_name?""#,
        request_id,
        company_id,
        employee_id,
        leave_type_id,
        start_date,
        end_date,
        days,
        half_day_session,
        year_allocations,
        reason,
        attachment_url,
        attachment_name,
        updated_by,
    )
    .fetch_optional(executor)
    .await?;
    Ok(updated)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM leave_requests WHERE id = $1 AND company_id = $2 AND status = 'cancelled'",
        request_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Cancels a request, returning `None` if its status changed concurrently.
///
/// Same serialization point as `mark_cancelled`: the caller inspects status under
/// `FOR UPDATE OF lr` and refunds pending/taken days for that observed status, so
/// the update also requires `status = expected_status`.
pub async fn set_cancelled(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    expected_status: &str,
) -> AppResult<Option<LeaveRequest>> {
    let cancelled = sqlx::query_as!(
        LeaveRequest,
        r#"UPDATE leave_requests
        SET status = 'cancelled', updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = $3
        RETURNING *, (SELECT name FROM leave_types WHERE id = leave_type_id) AS "leave_type_name?""#,
        request_id,
        company_id,
        expected_status,
    )
    .fetch_optional(executor)
    .await?;
    Ok(cancelled)
}

/// Approve a pending request. `None` if it was not found or not pending.
pub async fn set_required_levels(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    required_levels: i32,
    escalate_role_snapshot: Option<&str>,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE leave_requests SET required_approval_levels = $3, escalate_role_snapshot = $4 WHERE id = $1 AND company_id = $2",
        request_id,
        company_id,
        required_levels,
        escalate_role_snapshot,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn update_approval_levels_and_reset(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    required_levels: i32,
    escalate_role_snapshot: Option<&str>,
    reset_level1: bool,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE leave_requests
        SET required_approval_levels = $3,
            escalate_role_snapshot = $4,
            current_approval_level = CASE WHEN $5 AND status = 'pending' THEN 1 ELSE current_approval_level END,
            level1_reviewed_by = CASE WHEN $5 AND status = 'pending' THEN NULL ELSE level1_reviewed_by END,
            level1_reviewed_at = CASE WHEN $5 AND status = 'pending' THEN NULL ELSE level1_reviewed_at END,
            level1_review_notes = CASE WHEN $5 AND status = 'pending' THEN NULL ELSE level1_review_notes END
        WHERE id = $1 AND company_id = $2"#,
        request_id,
        company_id,
        required_levels,
        escalate_role_snapshot,
        reset_level1,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Advance a 2-level pending leave request from level 1 to level 2.
pub async fn advance_level1(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    reviewer_id: Uuid,
    notes: Option<&str>,
) -> AppResult<Option<LeaveRequest>> {
    let lr = sqlx::query_as!(
        LeaveRequest,
        r#"UPDATE leave_requests lr SET
            current_approval_level = 2,
            level1_reviewed_by = $3,
            level1_reviewed_at = NOW(),
            level1_review_notes = $4,
            updated_at = NOW()
        WHERE lr.id = $1 AND lr.company_id = $2 AND lr.status = 'pending'
          AND lr.current_approval_level < lr.required_approval_levels
          AND EXISTS (
              SELECT 1 FROM employees e
              WHERE e.id = lr.employee_id
                AND e.company_id = $2
                AND e.deleted_at IS NULL
                AND e.archived_at IS NULL
          )
        RETURNING lr.*, (SELECT name FROM leave_types WHERE id = lr.leave_type_id) AS "leave_type_name?""#,
        request_id,
        company_id,
        reviewer_id,
        notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(lr)
}

/// Approve a pending request. `None` if it was not found or not pending.
pub async fn set_approved(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    reviewer_id: Uuid,
    notes: Option<&str>,
) -> AppResult<Option<LeaveRequest>> {
    let lr = sqlx::query_as!(
        LeaveRequest,
        r#"UPDATE leave_requests lr SET
            status = 'approved', reviewed_by = $3, reviewed_at = NOW(),
            review_notes = $4, updated_at = NOW()
        WHERE lr.id = $1 AND lr.company_id = $2 AND lr.status = 'pending'
          AND lr.current_approval_level = lr.required_approval_levels
          AND EXISTS (
              SELECT 1 FROM employees e
              WHERE e.id = lr.employee_id
                AND e.company_id = $2
                AND e.deleted_at IS NULL
                AND e.archived_at IS NULL
          )
        RETURNING lr.*, (SELECT name FROM leave_types WHERE id = lr.leave_type_id) AS "leave_type_name?""#,
        request_id,
        company_id,
        reviewer_id,
        notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(lr)
}

/// Reject a pending request. `None` if it was not found or not pending.
pub async fn set_rejected(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    company_id: Uuid,
    reviewer_id: Uuid,
    notes: Option<&str>,
) -> AppResult<Option<LeaveRequest>> {
    let lr = sqlx::query_as!(
        LeaveRequest,
        r#"UPDATE leave_requests SET
            status = 'rejected', reviewed_by = $3, reviewed_at = NOW(),
            review_notes = $4, updated_at = NOW()
        WHERE id = $1 AND company_id = $2 AND status = 'pending'
          AND EXISTS (
              SELECT 1 FROM employees e
              WHERE e.id = leave_requests.employee_id
                AND e.company_id = $2
                AND e.deleted_at IS NULL
                AND e.archived_at IS NULL
          )
        RETURNING *, (SELECT name FROM leave_types WHERE id = leave_type_id) AS "leave_type_name?""#,
        request_id,
        company_id,
        reviewer_id,
        notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(lr)
}

/// An employee's own leave requests (with type name), newest first (max 50).
///
/// `id` breaks ties on `created_at`, which a restored batch shares.
pub async fn list_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
) -> AppResult<Vec<LeaveRequest>> {
    let requests = sqlx::query_as!(
        LeaveRequest,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        WHERE lr.employee_id = $1
        ORDER BY lr.created_at DESC, lr.id DESC
        LIMIT 50"#,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(requests)
}

/// Self-service insert of a leave request (employee-submitted), returning it with
/// its type name.
#[allow(clippy::too_many_arguments)]
pub async fn insert_self_service(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    leave_type_id: Uuid,
    start_date: Date,
    end_date: Date,
    days: Decimal,
    half_day_session: Option<&str>,
    year_allocations: Option<serde_json::Value>,
    reason: Option<String>,
    attachment_url: Option<String>,
    attachment_name: Option<String>,
    created_by: Option<Uuid>,
) -> AppResult<LeaveRequest> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"WITH new_lr AS (
            INSERT INTO leave_requests (employee_id, company_id, leave_type_id, start_date, end_date, days, half_day_session, year_allocations, reason, attachment_url, attachment_name, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            RETURNING *
        )
        SELECT nlr.id AS "id!", nlr.employee_id AS "employee_id!", nlr.company_id AS "company_id!", nlr.leave_type_id AS "leave_type_id!",
            nlr.start_date AS "start_date!", nlr.end_date AS "end_date!", nlr.days AS "days!",
            nlr.half_day_session, nlr.year_allocations,
            nlr.reason, nlr.status AS "status!",
            nlr.reviewed_by, nlr.reviewed_at, nlr.review_notes,
            nlr.attachment_url, nlr.attachment_name,
            nlr.created_at AS "created_at!", nlr.updated_at AS "updated_at!",
            nlr.created_by, nlr.updated_by, nlr.editor_ids AS "editor_ids!",
            nlr.current_approval_level AS "current_approval_level!", nlr.required_approval_levels AS "required_approval_levels!",
            nlr.level1_reviewed_by, nlr.level1_reviewed_at, nlr.level1_review_notes, nlr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM new_lr nlr
        JOIN leave_types lt ON nlr.leave_type_id = lt.id"#,
        employee_id,
        company_id,
        leave_type_id,
        start_date,
        end_date,
        days,
        half_day_session,
        year_allocations,
        reason,
        attachment_url,
        attachment_name,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(leave)
}

/// A cancellable (pending/approved/rejected) request owned by an employee.
pub async fn get_cancellable_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Option<LeaveRequest>> {
    let leave = sqlx::query_as!(
        LeaveRequest,
        r#"SELECT lr.id, lr.employee_id, lr.company_id, lr.leave_type_id,
            lr.start_date, lr.end_date, lr.days, lr.half_day_session, lr.year_allocations,
            lr.reason, lr.status,
            lr.reviewed_by, lr.reviewed_at, lr.review_notes,
            lr.attachment_url, lr.attachment_name,
            lr.created_at, lr.updated_at,
            lr.created_by, lr.updated_by, lr.editor_ids,
            lr.current_approval_level, lr.required_approval_levels,
            lr.level1_reviewed_by, lr.level1_reviewed_at, lr.level1_review_notes, lr.escalate_role_snapshot,
            lt.name AS "leave_type_name?"
        FROM leave_requests lr
        JOIN leave_types lt ON lr.leave_type_id = lt.id
        WHERE lr.id = $1
          AND lr.employee_id = $2
          AND lr.status IN ('pending', 'approved', 'rejected')
        FOR UPDATE OF lr"#,
        request_id,
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(leave)
}

/// Cancels a request, returning false if its status changed concurrently.
///
/// Paired with `get_cancellable_for_employee` (`FOR UPDATE OF lr`): callers refund
/// days based on the locked row's `status`, so requiring `status = expected_status`
/// prevents double-refunds or stale pending/approved branch selection.
pub async fn mark_cancelled(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    expected_status: &str,
) -> AppResult<bool> {
    let result = sqlx::query!(
        "UPDATE leave_requests SET status = 'cancelled', updated_at = NOW() WHERE id = $1 AND status = $2",
        request_id,
        expected_status,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Delete an employee's own unreviewed cancelled request; returns rows removed (0 = not deletable).
pub async fn delete_cancelled_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    request_id: Uuid,
    employee_id: Uuid,
) -> AppResult<u64> {
    let rows = sqlx::query!(
        "DELETE FROM leave_requests WHERE id = $1 AND employee_id = $2 AND status = 'cancelled' AND reviewed_at IS NULL",
        request_id,
        employee_id,
    )
    .execute(executor)
    .await?
    .rows_affected();
    Ok(rows)
}

/// Approved leave requests overlapping `[start, end]` for active, visible
/// company employees (used by the Calendar leave overlay).
pub async fn list_approved_in_span(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: Date,
    end: Date,
    hide_archived: bool,
) -> AppResult<Vec<crate::models::calendar::CalendarLeaveOverlay>> {
    let rows = sqlx::query_as!(
        crate::models::calendar::CalendarLeaveOverlay,
        r#"SELECT lr.id, lr.employee_id, e.full_name AS employee_name,
                  e.employee_number, e.department, lt.name AS leave_type_name,
                  lr.start_date, lr.end_date, lr.days, lr.half_day_session
           FROM leave_requests lr
           JOIN employees e ON e.id = lr.employee_id
           JOIN leave_types lt ON lt.id = lr.leave_type_id
           WHERE lr.company_id = $1
             AND lr.status = 'approved'
             AND lr.start_date <= $3
             AND lr.end_date >= $2
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
             AND ($4::bool IS NOT TRUE OR NOT EXISTS (
                 SELECT 1 FROM users u
                 WHERE u.employee_id = e.id
                   AND u.company_id = $1
                   AND u.deleted_at IS NULL
                   AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
             ))
           ORDER BY lr.start_date ASC, e.full_name ASC"#,
        company_id,
        start,
        end,
        hide_archived,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
