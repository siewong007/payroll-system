//! Data access for the `shift_templates` table.

use chrono::NaiveTime;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::ShiftTemplate;

pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ShiftTemplate>> {
    let rows = sqlx::query_as!(
        ShiftTemplate,
        "SELECT id, company_id, name, start_time, end_time, grace_minutes, created_at, updated_at
         FROM shift_templates WHERE company_id = $1 ORDER BY start_time, lower(name)",
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn get(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    id: Uuid,
) -> AppResult<Option<ShiftTemplate>> {
    let row = sqlx::query_as!(
        ShiftTemplate,
        "SELECT id, company_id, name, start_time, end_time, grace_minutes, created_at, updated_at
         FROM shift_templates WHERE company_id = $1 AND id = $2",
        company_id,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    name: &str,
    start_time: NaiveTime,
    end_time: NaiveTime,
    grace_minutes: i32,
) -> AppResult<ShiftTemplate> {
    let row = sqlx::query_as!(
        ShiftTemplate,
        "INSERT INTO shift_templates (company_id, name, start_time, end_time, grace_minutes)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id, company_id, name, start_time, end_time, grace_minutes, created_at, updated_at",
        company_id,
        name,
        start_time,
        end_time,
        grace_minutes,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    id: Uuid,
    name: &str,
    start_time: NaiveTime,
    end_time: NaiveTime,
    grace_minutes: i32,
) -> AppResult<Option<ShiftTemplate>> {
    let row = sqlx::query_as!(
        ShiftTemplate,
        "UPDATE shift_templates
         SET name = $3, start_time = $4, end_time = $5, grace_minutes = $6, updated_at = NOW()
         WHERE company_id = $1 AND id = $2
         RETURNING id, company_id, name, start_time, end_time, grace_minutes, created_at, updated_at",
        company_id,
        id,
        name,
        start_time,
        end_time,
        grace_minutes,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    id: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query!(
        "DELETE FROM shift_templates WHERE company_id = $1 AND id = $2",
        company_id,
        id,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}
