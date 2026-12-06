//! Data access for `shift_swaps` (peer + manager shift swap workflow).

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::ShiftSwap;

pub async fn list_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<ShiftSwap>> {
    let rows = sqlx::query_as!(
        ShiftSwap,
        r#"SELECT s.id, s.company_id, s.requester_employee_id, s.target_employee_id,
               s.requester_work_date, s.target_work_date, s.reason, s.status,
               s.peer_responded_by, s.peer_responded_at,
               s.reviewed_by, s.reviewed_at, s.review_notes,
               s.created_by, s.created_at, s.updated_at,
               er.full_name AS "requester_name?", er.employee_number AS "requester_number?",
               et.full_name AS "target_name?", et.employee_number AS "target_number?"
           FROM shift_swaps s
           JOIN employees er ON er.id = s.requester_employee_id
           JOIN employees et ON et.id = s.target_employee_id
           WHERE s.company_id = $1
             AND (s.requester_employee_id = $2 OR s.target_employee_id = $2)
           ORDER BY s.created_at DESC"#,
        company_id,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    status: Option<&str>,
) -> AppResult<Vec<ShiftSwap>> {
    let rows = sqlx::query_as!(
        ShiftSwap,
        r#"SELECT s.id, s.company_id, s.requester_employee_id, s.target_employee_id,
               s.requester_work_date, s.target_work_date, s.reason, s.status,
               s.peer_responded_by, s.peer_responded_at,
               s.reviewed_by, s.reviewed_at, s.review_notes,
               s.created_by, s.created_at, s.updated_at,
               er.full_name AS "requester_name?", er.employee_number AS "requester_number?",
               et.full_name AS "target_name?", et.employee_number AS "target_number?"
           FROM shift_swaps s
           JOIN employees er ON er.id = s.requester_employee_id AND er.deleted_at IS NULL AND er.archived_at IS NULL
           JOIN employees et ON et.id = s.target_employee_id AND et.deleted_at IS NULL AND et.archived_at IS NULL
           WHERE s.company_id = $1
             AND ($2::text IS NULL OR s.status = $2)
           ORDER BY s.created_at DESC"#,
        company_id,
        status,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    requester_employee_id: Uuid,
    target_employee_id: Uuid,
    requester_work_date: Date,
    target_work_date: Date,
    reason: Option<&str>,
    created_by: Uuid,
) -> AppResult<ShiftSwap> {
    let row = sqlx::query_as!(
        ShiftSwap,
        r#"WITH ins AS (
               INSERT INTO shift_swaps
                   (company_id, requester_employee_id, target_employee_id, requester_work_date, target_work_date, reason, created_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7)
               RETURNING id, company_id, requester_employee_id, target_employee_id,
                   requester_work_date, target_work_date, reason, status,
                   peer_responded_by, peer_responded_at, reviewed_by, reviewed_at,
                   review_notes, created_by, created_at, updated_at
           )
           SELECT ins.id AS "id!", ins.company_id AS "company_id!",
               ins.requester_employee_id AS "requester_employee_id!", ins.target_employee_id AS "target_employee_id!",
               ins.requester_work_date AS "requester_work_date!", ins.target_work_date AS "target_work_date!",
               ins.reason, ins.status AS "status!",
               ins.peer_responded_by, ins.peer_responded_at, ins.reviewed_by, ins.reviewed_at,
               ins.review_notes, ins.created_by, ins.created_at AS "created_at!", ins.updated_at AS "updated_at!",
               er.full_name AS "requester_name?", er.employee_number AS "requester_number?",
               et.full_name AS "target_name?", et.employee_number AS "target_number?"
           FROM ins
           JOIN employees er ON er.id = ins.requester_employee_id
           JOIN employees et ON et.id = ins.target_employee_id"#,
        company_id,
        requester_employee_id,
        target_employee_id,
        requester_work_date,
        target_work_date,
        reason,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn get_locked(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<ShiftSwap>> {
    let row = sqlx::query_as!(
        ShiftSwap,
        r#"SELECT s.id, s.company_id, s.requester_employee_id, s.target_employee_id,
               s.requester_work_date, s.target_work_date, s.reason, s.status,
               s.peer_responded_by, s.peer_responded_at,
               s.reviewed_by, s.reviewed_at, s.review_notes,
               s.created_by, s.created_at, s.updated_at,
               er.full_name AS "requester_name?", er.employee_number AS "requester_number?",
               et.full_name AS "target_name?", et.employee_number AS "target_number?"
           FROM shift_swaps s
           JOIN employees er ON er.id = s.requester_employee_id
           JOIN employees et ON et.id = s.target_employee_id
           WHERE s.id = $1 AND s.company_id = $2
           FOR UPDATE OF s"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn set_peer_response(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    next_status: &str,
    peer_user_id: Uuid,
    review_notes: Option<&str>,
) -> AppResult<Option<ShiftSwap>> {
    let row = sqlx::query_as!(
        ShiftSwap,
        r#"WITH upd AS (
               UPDATE shift_swaps
               SET status = $3,
                   peer_responded_by = $4,
                   peer_responded_at = NOW(),
                   review_notes = COALESCE($5, review_notes),
                   updated_at = NOW()
               WHERE id = $1 AND company_id = $2 AND status = 'pending_peer'
               RETURNING id, company_id, requester_employee_id, target_employee_id,
                   requester_work_date, target_work_date, reason, status,
                   peer_responded_by, peer_responded_at, reviewed_by, reviewed_at,
                   review_notes, created_by, created_at, updated_at
           )
           SELECT upd.id AS "id!", upd.company_id AS "company_id!",
               upd.requester_employee_id AS "requester_employee_id!", upd.target_employee_id AS "target_employee_id!",
               upd.requester_work_date AS "requester_work_date!", upd.target_work_date AS "target_work_date!",
               upd.reason, upd.status AS "status!",
               upd.peer_responded_by, upd.peer_responded_at, upd.reviewed_by, upd.reviewed_at,
               upd.review_notes, upd.created_by, upd.created_at AS "created_at!", upd.updated_at AS "updated_at!",
               er.full_name AS "requester_name?", er.employee_number AS "requester_number?",
               et.full_name AS "target_name?", et.employee_number AS "target_number?"
           FROM upd
           JOIN employees er ON er.id = upd.requester_employee_id
           JOIN employees et ON et.id = upd.target_employee_id"#,
        id,
        company_id,
        next_status,
        peer_user_id,
        review_notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn cancel_by_requester(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    requester_employee_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        r#"UPDATE shift_swaps
           SET status = 'cancelled', updated_at = NOW()
           WHERE id = $1 AND company_id = $2 AND requester_employee_id = $3
             AND status IN ('pending_peer', 'pending_manager')"#,
        id,
        company_id,
        requester_employee_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn set_manager_decision(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    next_status: &str,
    reviewed_by: Uuid,
    review_notes: Option<&str>,
) -> AppResult<Option<ShiftSwap>> {
    let row = sqlx::query_as!(
        ShiftSwap,
        r#"WITH upd AS (
               UPDATE shift_swaps
               SET status = $3,
                   reviewed_by = $4,
                   reviewed_at = NOW(),
                   review_notes = COALESCE($5, review_notes),
                   updated_at = NOW()
               WHERE id = $1 AND company_id = $2 AND status = 'pending_manager'
               RETURNING id, company_id, requester_employee_id, target_employee_id,
                   requester_work_date, target_work_date, reason, status,
                   peer_responded_by, peer_responded_at, reviewed_by, reviewed_at,
                   review_notes, created_by, created_at, updated_at
           )
           SELECT upd.id AS "id!", upd.company_id AS "company_id!",
               upd.requester_employee_id AS "requester_employee_id!", upd.target_employee_id AS "target_employee_id!",
               upd.requester_work_date AS "requester_work_date!", upd.target_work_date AS "target_work_date!",
               upd.reason, upd.status AS "status!",
               upd.peer_responded_by, upd.peer_responded_at, upd.reviewed_by, upd.reviewed_at,
               upd.review_notes, upd.created_by, upd.created_at AS "created_at!", upd.updated_at AS "updated_at!",
               er.full_name AS "requester_name?", er.employee_number AS "requester_number?",
               et.full_name AS "target_name?", et.employee_number AS "target_number?"
           FROM upd
           JOIN employees er ON er.id = upd.requester_employee_id
           JOIN employees et ON et.id = upd.target_employee_id"#,
        id,
        company_id,
        next_status,
        reviewed_by,
        review_notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
