//! Data access for the `shift_templates` table.

use sqlx::{Executor, Postgres};
use time::Time;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::ShiftTemplate;

pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ShiftTemplate>> {
    let rows = sqlx::query_as!(
        ShiftTemplate,
        "SELECT id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_open, created_at, updated_at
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
        "SELECT id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_open, created_at, updated_at
         FROM shift_templates WHERE company_id = $1 AND id = $2",
        company_id,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub struct TemplateValues<'a> {
    pub name: &'a str,
    pub start: Time,
    pub end: Time,
    pub grace: i32,
    pub unpaid_break_minutes: Option<i32>,
    pub is_open: bool,
}

pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    id: Uuid,
    values: &TemplateValues<'_>,
) -> AppResult<ShiftTemplate> {
    Ok(sqlx::query_as!(
        ShiftTemplate,
        "INSERT INTO shift_templates (id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_open)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         RETURNING id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_open, created_at, updated_at",
        id, company_id, values.name, values.start, values.end, values.grace, values.unpaid_break_minutes, values.is_open
    ).fetch_one(executor).await?)
}

pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    id: Uuid,
    values: &TemplateValues<'_>,
) -> AppResult<Option<ShiftTemplate>> {
    Ok(sqlx::query_as!(
        ShiftTemplate,
        "UPDATE shift_templates SET name=$3,start_time=$4,end_time=$5,grace_minutes=$6,unpaid_break_minutes=$7,is_open=$8,updated_at=now()
         WHERE company_id=$1 AND id=$2
         RETURNING id, company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_open, created_at, updated_at",
        company_id, id, values.name, values.start, values.end, values.grace, values.unpaid_break_minutes, values.is_open
    ).fetch_optional(executor).await?)
}

pub async fn lock_for_import(conn: &mut sqlx::PgConnection, company_id: Uuid) -> AppResult<()> {
    // Serialize workbook imports, including concurrent creation of the first template.
    sqlx::query!(
        "SELECT id FROM companies WHERE id=$1 FOR UPDATE",
        company_id
    )
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query!(
        "SELECT id FROM shift_templates WHERE company_id=$1 ORDER BY id FOR UPDATE",
        company_id
    )
    .fetch_all(conn)
    .await?;
    Ok(())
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
