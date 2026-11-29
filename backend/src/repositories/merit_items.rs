//! Data access for the `merit_items` table.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::merit::{MeritItem, MeritTemplateUpsert};

pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    department: Option<&str>,
    active_only: bool,
) -> AppResult<Vec<MeritItem>> {
    let items = sqlx::query_as!(
        MeritItem,
        r#"SELECT * FROM merit_items
           WHERE company_id = $1
             AND ($2::text IS NULL OR department = $2)
             AND (NOT $3 OR is_active)
           ORDER BY department, polarity DESC, sort_order, name"#,
        company_id,
        department,
        active_only,
    )
    .fetch_all(executor)
    .await?;
    Ok(items)
}

pub async fn get(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    item_id: Uuid,
) -> AppResult<Option<MeritItem>> {
    let item = sqlx::query_as!(
        MeritItem,
        "SELECT * FROM merit_items WHERE id = $1 AND company_id = $2",
        item_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(item)
}

pub async fn next_sort_order(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    department: &str,
) -> AppResult<i32> {
    let current = sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX(sort_order), 0) AS "next!"
           FROM merit_items
           WHERE company_id = $1 AND department = $2"#,
        company_id,
        department,
    )
    .fetch_one(executor)
    .await?;
    Ok(current.saturating_add(1))
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    department: &str,
    polarity: &str,
    name: &str,
    score_mode: &str,
    points: i32,
    guidance: Option<&str>,
    sort_order: i32,
) -> AppResult<MeritItem> {
    let item = sqlx::query_as!(
        MeritItem,
        r#"INSERT INTO merit_items
            (company_id, department, polarity, name, score_mode, points, guidance, sort_order)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           RETURNING *"#,
        company_id,
        department,
        polarity,
        name,
        score_mode,
        points,
        guidance,
        sort_order,
    )
    .fetch_one(executor)
    .await?;
    Ok(item)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    item_id: Uuid,
    department: &str,
    polarity: &str,
    name: &str,
    score_mode: &str,
    points: i32,
    guidance: Option<&str>,
    is_active: bool,
) -> AppResult<Option<MeritItem>> {
    let item = sqlx::query_as!(
        MeritItem,
        r#"UPDATE merit_items SET
               department = $3,
               polarity = $4,
               name = $5,
               score_mode = $6,
               points = $7,
               guidance = $8,
               is_active = $9,
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2
           RETURNING *"#,
        item_id,
        company_id,
        department,
        polarity,
        name,
        score_mode,
        points,
        guidance,
        is_active,
    )
    .fetch_optional(executor)
    .await?;
    Ok(item)
}

pub async fn set_active(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    item_id: Uuid,
    is_active: bool,
) -> AppResult<Option<MeritItem>> {
    let item = sqlx::query_as!(
        MeritItem,
        r#"UPDATE merit_items
           SET is_active = $3, updated_at = NOW()
           WHERE id = $1 AND company_id = $2
           RETURNING *"#,
        item_id,
        company_id,
        is_active,
    )
    .fetch_optional(executor)
    .await?;
    Ok(item)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    item_id: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query!(
        "DELETE FROM merit_items WHERE id = $1 AND company_id = $2",
        item_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn upsert_template(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    item: MeritTemplateUpsert<'_>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO merit_items
            (company_id, department, polarity, name, score_mode, points, guidance, template_key, sort_order)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
           ON CONFLICT (company_id, template_key) WHERE template_key IS NOT NULL
           DO UPDATE SET
               department = EXCLUDED.department,
               polarity = EXCLUDED.polarity,
               name = EXCLUDED.name,
               score_mode = EXCLUDED.score_mode,
               points = EXCLUDED.points,
               guidance = EXCLUDED.guidance,
               sort_order = EXCLUDED.sort_order,
               is_active = TRUE,
               updated_at = NOW()"#,
        company_id,
        item.department,
        item.polarity,
        item.name,
        item.score_mode,
        item.points,
        item.guidance,
        item.template_key,
        item.sort_order,
    )
    .execute(executor)
    .await?;
    Ok(())
}
