//! Data access for `approval_rules` (multi-level approval routing thresholds).

use rust_decimal::Decimal;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::approval::ApprovalRule;

pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<ApprovalRule>> {
    let rows = sqlx::query_as!(
        ApprovalRule,
        r#"SELECT id, company_id, entity_type, min_amount_sen, min_days,
               required_levels, escalate_role, is_active, created_by, created_at, updated_at
           FROM approval_rules
           WHERE company_id = $1
           ORDER BY entity_type ASC, min_amount_sen ASC, min_days ASC, created_at ASC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn list_active_for_entity(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: &str,
) -> AppResult<Vec<ApprovalRule>> {
    let rows = sqlx::query_as!(
        ApprovalRule,
        r#"SELECT id, company_id, entity_type, min_amount_sen, min_days,
               required_levels, escalate_role, is_active, created_by, created_at, updated_at
           FROM approval_rules
           WHERE company_id = $1 AND entity_type = $2 AND is_active = TRUE
           ORDER BY required_levels DESC, min_amount_sen DESC, min_days DESC"#,
        company_id,
        entity_type,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: &str,
    min_amount_sen: i64,
    min_days: Decimal,
    required_levels: i32,
    escalate_role: Option<&str>,
    is_active: bool,
    created_by: Uuid,
) -> AppResult<ApprovalRule> {
    let row = sqlx::query_as!(
        ApprovalRule,
        r#"INSERT INTO approval_rules
            (company_id, entity_type, min_amount_sen, min_days, required_levels, escalate_role, is_active, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id, company_id, entity_type, min_amount_sen, min_days,
            required_levels, escalate_role, is_active, created_by, created_at, updated_at"#,
        company_id,
        entity_type,
        min_amount_sen,
        min_days,
        required_levels,
        escalate_role,
        is_active,
        created_by,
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
    min_amount_sen: Option<i64>,
    min_days: Option<Decimal>,
    required_levels: Option<i32>,
    escalate_role: Option<&str>,
    is_active: Option<bool>,
) -> AppResult<Option<ApprovalRule>> {
    let row = sqlx::query_as!(
        ApprovalRule,
        r#"UPDATE approval_rules
           SET min_amount_sen = COALESCE($3, min_amount_sen),
               min_days = COALESCE($4, min_days),
               required_levels = COALESCE($5, required_levels),
               escalate_role = CASE WHEN COALESCE($5, required_levels) = 1 THEN NULL ELSE COALESCE($6, escalate_role) END,
               is_active = COALESCE($7, is_active),
               updated_at = NOW()
           WHERE id = $1 AND company_id = $2
           RETURNING id, company_id, entity_type, min_amount_sen, min_days,
               required_levels, escalate_role, is_active, created_by, created_at, updated_at"#,
        id,
        company_id,
        min_amount_sen,
        min_days,
        required_levels,
        escalate_role,
        is_active,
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
        "DELETE FROM approval_rules WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}
