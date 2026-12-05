//! Data access for the `payroll_groups` table.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::payroll::PayrollGroup;

/// Active payroll groups for a company.
pub async fn list_active(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollGroup>> {
    let groups = sqlx::query_as!(
        PayrollGroup,
        "SELECT * FROM payroll_groups WHERE company_id = $1 AND is_active = TRUE ORDER BY name",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(groups)
}

/// Count of active payroll groups for a company.
pub async fn count_active(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM payroll_groups WHERE company_id = $1 AND is_active = TRUE"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Every payroll group ID belonging to `company_id`, for import validation.
pub async fn list_ids_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        "SELECT id FROM payroll_groups WHERE company_id = $1",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids)
}

/// All payroll groups for a company (including inactive), active first then alphabetical.
pub async fn list_all(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<PayrollGroup>> {
    let groups = sqlx::query_as!(
        PayrollGroup,
        "SELECT * FROM payroll_groups WHERE company_id = $1 ORDER BY is_active DESC, name ASC",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(groups)
}

/// Fetch one payroll group within `company_id`.
pub async fn find_by_id_in_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<PayrollGroup>> {
    let group = sqlx::query_as!(
        PayrollGroup,
        "SELECT * FROM payroll_groups WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(group)
}

/// Case-insensitive name uniqueness check inside a company.
pub async fn name_exists_in_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    name: &str,
    exclude_id: Option<Uuid>,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM payroll_groups
            WHERE company_id = $1
              AND LOWER(BTRIM(name)) = LOWER(BTRIM($2))
              AND ($3::uuid IS NULL OR id <> $3)
        ) AS "exists!""#,
        company_id,
        name,
        exclude_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    name: &str,
    description: Option<&str>,
    cutoff_day: i32,
    payment_day: i32,
    actor_id: Uuid,
) -> AppResult<PayrollGroup> {
    let group = sqlx::query_as!(
        PayrollGroup,
        r#"INSERT INTO payroll_groups (
            company_id, name, description, cutoff_day, payment_day, is_active, created_by, updated_by
        )
        VALUES ($1, $2, $3, $4, $5, TRUE, $6, $6)
        RETURNING *"#,
        company_id,
        name,
        description,
        cutoff_day,
        payment_day,
        actor_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(group)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    name: &str,
    description: Option<&str>,
    cutoff_day: i32,
    payment_day: i32,
    is_active: bool,
    actor_id: Uuid,
) -> AppResult<PayrollGroup> {
    let group = sqlx::query_as!(
        PayrollGroup,
        r#"UPDATE payroll_groups
        SET name = $3,
            description = $4,
            cutoff_day = $5,
            payment_day = $6,
            is_active = $7,
            updated_by = $8,
            updated_at = NOW()
        WHERE id = $1 AND company_id = $2
        RETURNING *"#,
        id,
        company_id,
        name,
        description,
        cutoff_day,
        payment_day,
        is_active,
        actor_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(group)
}

pub async fn is_referenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let used = sqlx::query_scalar!(
        r#"SELECT (
            EXISTS(
                SELECT 1 FROM employees
                WHERE company_id = $2 AND payroll_group_id = $1 AND deleted_at IS NULL
            ) OR EXISTS(
                SELECT 1 FROM payroll_runs
                WHERE company_id = $2 AND payroll_group_id = $1
            )
        ) AS "used!""#,
        id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(used)
}

pub async fn delete_unused(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM payroll_groups WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn deactivate(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    actor_id: Uuid,
) -> AppResult<PayrollGroup> {
    let group = sqlx::query_as!(
        PayrollGroup,
        r#"UPDATE payroll_groups
        SET is_active = FALSE, updated_by = $3, updated_at = NOW()
        WHERE id = $1 AND company_id = $2
        RETURNING *"#,
        id,
        company_id,
        actor_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(group)
}
