//! Data access for the `user_companies` link table.
//!
//! Partial: seeded with what `employee_service` needs. Other domains add their own.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;

/// Idempotent link insert (`ON CONFLICT DO NOTHING`); safe to call repeatedly.
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO user_companies (user_id, company_id)
        VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
        user_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Idempotent set-based link insert: one round trip regardless of how many
/// companies are assigned. Replaces the per-company `insert` loops, which cost
/// one statement each and could not be made atomic without a transaction.
pub async fn insert_many(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_ids: &[Uuid],
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO user_companies (user_id, company_id)
        SELECT $1, cid FROM UNNEST($2::uuid[]) AS cid
        ON CONFLICT DO NOTHING"#,
        user_id,
        company_ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// True if the user is linked to the given active company.
pub async fn user_has_company(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let found = sqlx::query_scalar!(
        r#"SELECT uc.user_id
           FROM user_companies uc
           JOIN companies c ON c.id = uc.company_id
           WHERE uc.user_id = $1 AND uc.company_id = $2 AND c.is_active = TRUE"#,
        user_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// First remaining active company membership for `user_id` in deterministic order.
pub async fn first_company_for_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let cid = sqlx::query_scalar!(
        r#"SELECT uc.company_id
           FROM user_companies uc
           JOIN companies c ON c.id = uc.company_id
           WHERE uc.user_id = $1 AND c.is_active = TRUE
           ORDER BY uc.company_id
           LIMIT 1"#,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(cid)
}

pub async fn delete_by_user(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
) -> AppResult<()> {
    sqlx::query!("DELETE FROM user_companies WHERE user_id = $1", user_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Remove company memberships no longer in `keep_company_ids` without touching
/// retained companies (so the cleanup trigger never wipes group memberships or
/// notifications in retained companies).
pub async fn delete_removed(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    keep_company_ids: &[Uuid],
) -> AppResult<()> {
    sqlx::query!(
        "DELETE FROM user_companies WHERE user_id = $1 AND NOT (company_id = ANY($2::uuid[]))",
        user_id,
        keep_company_ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Remove the employee's company membership from every login linked to the
/// employee (employee-only and staff logins alike), leaving any other company
/// memberships on a staff login intact.
pub async fn delete_by_employee(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "DELETE FROM user_companies WHERE company_id = $2 AND user_id IN (SELECT id FROM users WHERE employee_id = $1)",
        employee_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert_batch(
    executor: impl Executor<'_, Database = Postgres>,
    user_ids: &[Uuid],
    company_id: Uuid,
) -> AppResult<()> {
    if user_ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO user_companies (user_id, company_id)
           SELECT uid, $2 FROM UNNEST($1::uuid[]) AS t(uid)
           ON CONFLICT DO NOTHING"#,
        user_ids,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}
