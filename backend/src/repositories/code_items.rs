//! Data access for `code_groups` and `code_items`.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::code_setup::{CodeGroup, CodeItem};

pub async fn list_groups(
    executor: impl Executor<'_, Database = Postgres>,
) -> AppResult<Vec<CodeGroup>> {
    let groups = sqlx::query_as!(
        CodeGroup,
        r#"SELECT code, name, labels_i18n, scope, is_user_editable, description, sort_order, created_at
           FROM code_groups
           ORDER BY sort_order ASC, code ASC"#,
    )
    .fetch_all(executor)
    .await?;
    Ok(groups)
}

pub async fn get_group(
    executor: impl Executor<'_, Database = Postgres>,
    group_code: &str,
) -> AppResult<Option<CodeGroup>> {
    let group = sqlx::query_as!(
        CodeGroup,
        r#"SELECT code, name, labels_i18n, scope, is_user_editable, description, sort_order, created_at
           FROM code_groups
           WHERE code = $1"#,
        group_code,
    )
    .fetch_optional(executor)
    .await?;
    Ok(group)
}

pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    groups: Option<&[String]>,
    include_inactive: bool,
) -> AppResult<Vec<CodeItem>> {
    let filter_groups = groups.is_some();
    let group_slice: &[String] = groups.unwrap_or(&[]);
    let rows = sqlx::query_as!(
        CodeItem,
        r#"SELECT id, company_id, group_code, code, label, labels_i18n, metadata,
                  sort_order, is_system, is_active, effective_from, effective_to,
                  created_by, updated_by, created_at, updated_at
           FROM code_items
           WHERE (company_id IS NULL OR company_id = $1)
             AND ($2::bool = FALSE OR group_code = ANY($3))
             AND ($4::bool = TRUE OR is_active = TRUE)
           ORDER BY group_code ASC, sort_order ASC, label ASC, code ASC"#,
        company_id,
        filter_groups,
        group_slice,
        include_inactive,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn get_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<CodeItem>> {
    let row = sqlx::query_as!(
        CodeItem,
        r#"SELECT id, company_id, group_code, code, label, labels_i18n, metadata,
                  sort_order, is_system, is_active, effective_from, effective_to,
                  created_by, updated_by, created_at, updated_at
           FROM code_items
           WHERE id = $1 AND company_id = $2"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    group_code: &str,
    code: &str,
    label: &str,
    labels_i18n: &serde_json::Value,
    metadata: &serde_json::Value,
    sort_order: i32,
    effective_from: Option<Date>,
    effective_to: Option<Date>,
    actor_id: Uuid,
) -> AppResult<CodeItem> {
    let row = sqlx::query_as!(
        CodeItem,
        r#"INSERT INTO code_items (
               company_id, group_code, code, label, labels_i18n, metadata,
               sort_order, is_system, is_active, effective_from, effective_to,
               created_by, updated_by
           )
           VALUES ($1, $2, $3, $4, $5, $6, $7, FALSE, TRUE, $8, $9, $10, $10)
           RETURNING id, company_id, group_code, code, label, labels_i18n, metadata,
                     sort_order, is_system, is_active, effective_from, effective_to,
                     created_by, updated_by, created_at, updated_at"#,
        company_id,
        group_code,
        code,
        label,
        labels_i18n,
        metadata,
        sort_order,
        effective_from,
        effective_to,
        actor_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    code: &str,
    label: &str,
    labels_i18n: &serde_json::Value,
    metadata: &serde_json::Value,
    sort_order: i32,
    is_active: bool,
    effective_from: Option<Date>,
    effective_to: Option<Date>,
    actor_id: Uuid,
) -> AppResult<Option<CodeItem>> {
    let row = sqlx::query_as!(
        CodeItem,
        r#"UPDATE code_items
           SET code = $3,
               label = $4,
               labels_i18n = $5,
               metadata = $6,
               sort_order = $7,
               is_active = $8,
               effective_from = $9,
               effective_to = $10,
               updated_by = $11,
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2
           RETURNING id, company_id, group_code, code, label, labels_i18n, metadata,
                     sort_order, is_system, is_active, effective_from, effective_to,
                     created_by, updated_by, created_at, updated_at"#,
        id,
        company_id,
        code,
        label,
        labels_i18n,
        metadata,
        sort_order,
        is_active,
        effective_from,
        effective_to,
        actor_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn deactivate(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    actor_id: Uuid,
) -> AppResult<bool> {
    let res = sqlx::query!(
        r#"UPDATE code_items
           SET is_active = FALSE, updated_by = $3, updated_at = NOW()
           WHERE id = $1 AND company_id = $2"#,
        id,
        company_id,
        actor_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<bool> {
    let res = sqlx::query!(
        "DELETE FROM code_items WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected() > 0)
}
