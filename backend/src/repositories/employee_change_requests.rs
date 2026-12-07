//! Data access for `employee_change_requests` (ESS profile / bank / tax-relief change workflow).

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::approval::EmployeeChangeRequest;

pub async fn list_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<EmployeeChangeRequest>> {
    let rows = sqlx::query_as!(
        EmployeeChangeRequest,
        r#"SELECT r.id, r.company_id, r.employee_id, r.requested_by,
               r.request_type, r.payload, r.reason, r.status,
               r.reviewed_by, r.reviewed_at, r.review_notes,
               r.created_at, r.updated_at,
               e.full_name AS "employee_name?",
               e.employee_number AS "employee_number?"
           FROM employee_change_requests r
           JOIN employees e ON e.id = r.employee_id
           WHERE r.company_id = $1 AND r.employee_id = $2
           ORDER BY r.created_at DESC"#,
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
    hide_privileged: bool,
) -> AppResult<Vec<EmployeeChangeRequest>> {
    let rows = sqlx::query_as!(
        EmployeeChangeRequest,
        r#"SELECT r.id, r.company_id, r.employee_id, r.requested_by,
               r.request_type, r.payload, r.reason, r.status,
               r.reviewed_by, r.reviewed_at, r.review_notes,
               r.created_at, r.updated_at,
               e.full_name AS "employee_name?",
               e.employee_number AS "employee_number?"
           FROM employee_change_requests r
           JOIN employees e ON e.id = r.employee_id
           WHERE r.company_id = $1
             AND ($2::text IS NULL OR r.status = $2)
             AND (
                 $3::bool IS NOT TRUE
                 OR (
                     e.deleted_at IS NULL
                     AND e.archived_at IS NULL
                     AND NOT EXISTS (
                         SELECT 1 FROM users u
                         WHERE u.employee_id = e.id
                           AND u.deleted_at IS NULL
                           AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                     )
                 )
             )
           ORDER BY r.created_at DESC"#,
        company_id,
        status,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    requested_by: Uuid,
    request_type: &str,
    payload: &serde_json::Value,
    reason: Option<&str>,
) -> AppResult<EmployeeChangeRequest> {
    let row = sqlx::query_as!(
        EmployeeChangeRequest,
        r#"WITH ins AS (
               INSERT INTO employee_change_requests
                   (company_id, employee_id, requested_by, request_type, payload, reason)
               VALUES ($1, $2, $3, $4, $5, $6)
               RETURNING id, company_id, employee_id, requested_by, request_type,
                   payload, reason, status, reviewed_by, reviewed_at, review_notes,
                   created_at, updated_at
           )
           SELECT ins.id AS "id!", ins.company_id AS "company_id!",
               ins.employee_id AS "employee_id!", ins.requested_by AS "requested_by!",
               ins.request_type AS "request_type!", ins.payload AS "payload!",
               ins.reason, ins.status AS "status!",
               ins.reviewed_by, ins.reviewed_at, ins.review_notes,
               ins.created_at AS "created_at!", ins.updated_at AS "updated_at!",
               e.full_name AS "employee_name?",
               e.employee_number AS "employee_number?"
           FROM ins
           JOIN employees e ON e.id = ins.employee_id"#,
        company_id,
        employee_id,
        requested_by,
        request_type,
        payload,
        reason,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn cancel_pending_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        r#"UPDATE employee_change_requests
           SET status = 'cancelled', updated_at = NOW()
           WHERE id = $1 AND company_id = $2 AND employee_id = $3 AND status = 'pending'"#,
        id,
        company_id,
        employee_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn get_pending_locked(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    hide_privileged: bool,
) -> AppResult<Option<EmployeeChangeRequest>> {
    let row = sqlx::query_as!(
        EmployeeChangeRequest,
        r#"SELECT r.id, r.company_id, r.employee_id, r.requested_by,
               r.request_type, r.payload, r.reason, r.status,
               r.reviewed_by, r.reviewed_at, r.review_notes,
               r.created_at, r.updated_at,
               e.full_name AS "employee_name?",
               e.employee_number AS "employee_number?"
           FROM employee_change_requests r
           JOIN employees e ON e.id = r.employee_id
           WHERE r.id = $1 AND r.company_id = $2 AND r.status = 'pending'
             AND (
                 $3::bool IS NOT TRUE
                 OR (
                     e.deleted_at IS NULL
                     AND e.archived_at IS NULL
                     AND NOT EXISTS (
                         SELECT 1 FROM users u
                         WHERE u.employee_id = e.id
                           AND u.deleted_at IS NULL
                           AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                     )
                 )
             )
           FOR UPDATE OF r"#,
        id,
        company_id,
        hide_privileged,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn mark_reviewed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    status: &str,
    reviewed_by: Uuid,
    review_notes: Option<&str>,
) -> AppResult<Option<EmployeeChangeRequest>> {
    let row = sqlx::query_as!(
        EmployeeChangeRequest,
        r#"WITH upd AS (
               UPDATE employee_change_requests
               SET status = $3,
                   reviewed_by = $4,
                   reviewed_at = NOW(),
                   review_notes = $5,
                   updated_at = NOW()
               WHERE id = $1 AND company_id = $2 AND status = 'pending'
               RETURNING id, company_id, employee_id, requested_by, request_type,
                   payload, reason, status, reviewed_by, reviewed_at, review_notes,
                   created_at, updated_at
           )
           SELECT upd.id AS "id!", upd.company_id AS "company_id!",
               upd.employee_id AS "employee_id!", upd.requested_by AS "requested_by!",
               upd.request_type AS "request_type!", upd.payload AS "payload!",
               upd.reason, upd.status AS "status!",
               upd.reviewed_by, upd.reviewed_at, upd.review_notes,
               upd.created_at AS "created_at!", upd.updated_at AS "updated_at!",
               e.full_name AS "employee_name?",
               e.employee_number AS "employee_number?"
           FROM upd
           JOIN employees e ON e.id = upd.employee_id"#,
        id,
        company_id,
        status,
        reviewed_by,
        review_notes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
