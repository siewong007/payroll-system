//! Data access for `approval_delegations` (out-of-office reviewer delegates).

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::approval::ApprovalDelegation;

pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    delegator_filter: Option<Uuid>,
    hide_privileged: bool,
) -> AppResult<Vec<ApprovalDelegation>> {
    let rows = sqlx::query_as!(
        ApprovalDelegation,
        r#"SELECT d.id, d.company_id, d.delegator_user_id, d.delegate_user_id,
               d.scope, d.starts_at, d.ends_at, d.reason, d.is_active,
               d.created_by, d.created_at, d.updated_at,
               u1.full_name AS "delegator_name?",
               u2.full_name AS "delegate_name?"
           FROM approval_delegations d
           JOIN users u1 ON u1.id = d.delegator_user_id
           JOIN users u2 ON u2.id = d.delegate_user_id
           WHERE d.company_id = $1
             AND ($2::uuid IS NULL OR d.delegator_user_id = $2 OR d.delegate_user_id = $2)
             AND (
                 $3::bool IS NOT TRUE
                 OR (
                     u1.deleted_at IS NULL AND u1.archived_at IS NULL
                     AND u2.deleted_at IS NULL AND u2.archived_at IS NULL
                     AND NOT (u1.roles && ARRAY['admin', 'super_admin']::varchar[])
                     AND NOT (u2.roles && ARRAY['admin', 'super_admin']::varchar[])
                 )
             )
           ORDER BY d.starts_at DESC, d.created_at DESC"#,
        company_id,
        delegator_filter,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    delegator_user_id: Uuid,
    delegate_user_id: Uuid,
    scope: &str,
    starts_at: Date,
    ends_at: Date,
    reason: Option<&str>,
    created_by: Uuid,
) -> AppResult<ApprovalDelegation> {
    let row = sqlx::query_as!(
        ApprovalDelegation,
        r#"WITH ins AS (
               INSERT INTO approval_delegations
                   (company_id, delegator_user_id, delegate_user_id, scope, starts_at, ends_at, reason, created_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
               RETURNING id, company_id, delegator_user_id, delegate_user_id,
                   scope, starts_at, ends_at, reason, is_active, created_by, created_at, updated_at
           )
           SELECT ins.id AS "id!", ins.company_id AS "company_id!",
               ins.delegator_user_id AS "delegator_user_id!", ins.delegate_user_id AS "delegate_user_id!",
               ins.scope AS "scope!", ins.starts_at AS "starts_at!", ins.ends_at AS "ends_at!",
               ins.reason, ins.is_active AS "is_active!", ins.created_by,
               ins.created_at AS "created_at!", ins.updated_at AS "updated_at!",
               u1.full_name AS "delegator_name?", u2.full_name AS "delegate_name?"
           FROM ins
           JOIN users u1 ON u1.id = ins.delegator_user_id
           JOIN users u2 ON u2.id = ins.delegate_user_id"#,
        company_id,
        delegator_user_id,
        delegate_user_id,
        scope,
        starts_at,
        ends_at,
        reason,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn get(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<ApprovalDelegation>> {
    let row = sqlx::query_as!(
        ApprovalDelegation,
        r#"SELECT d.id, d.company_id, d.delegator_user_id, d.delegate_user_id,
               d.scope, d.starts_at, d.ends_at, d.reason, d.is_active,
               d.created_by, d.created_at, d.updated_at,
               u1.full_name AS "delegator_name?",
               u2.full_name AS "delegate_name?"
           FROM approval_delegations d
           JOIN users u1 ON u1.id = d.delegator_user_id
           JOIN users u2 ON u2.id = d.delegate_user_id
           WHERE d.id = $1 AND d.company_id = $2"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM approval_delegations WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

/// Linked `employees.id` values for every user whose active delegation empowers
/// `delegate_user_id` on `as_of_date` for `entity_type` (`'leave'|'claim'|'overtime'`).
pub async fn active_delegator_employee_ids(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    delegate_user_id: Uuid,
    entity_type: &str,
    as_of_date: Date,
) -> AppResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"SELECT DISTINCT u.employee_id AS "employee_id!"
           FROM approval_delegations d
           JOIN users u ON u.id = d.delegator_user_id
           WHERE d.company_id = $1
             AND d.delegate_user_id = $2
             AND d.is_active = TRUE
             AND d.starts_at <= $4
             AND d.ends_at >= $4
             AND (d.scope = 'all' OR d.scope = $3)
             AND u.employee_id IS NOT NULL
             AND u.deleted_at IS NULL
             AND u.archived_at IS NULL
             AND u.is_active = TRUE"#,
        company_id,
        delegate_user_id,
        entity_type,
        as_of_date,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids)
}
