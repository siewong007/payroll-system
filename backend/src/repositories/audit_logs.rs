//! Data access for the `audit_logs` table. Single-table writes/counts live here;
//! the user-joined read model is in `reads::audit`.

use sqlx::{Executor, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::AppResult;

/// Count audit rows for a company matching the optional filters (entity type,
/// entity id, action, actor, and an inclusive created-at date range).
#[allow(clippy::too_many_arguments)]
pub async fn count_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    action: Option<&str>,
    user_id: Option<Uuid>,
    start_date: Option<Date>,
    end_date: Option<Date>,
) -> AppResult<i64> {
    count_filtered_scoped(
        executor,
        company_id,
        entity_type,
        entity_id,
        action,
        user_id,
        start_date,
        end_date,
        false,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn count_filtered_scoped(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    action: Option<&str>,
    user_id: Option<Uuid>,
    start_date: Option<Date>,
    end_date: Option<Date>,
    hide_privileged: bool,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM audit_logs al
        LEFT JOIN users u ON al.user_id = u.id
        WHERE al.company_id = $1
        AND ($2::text IS NULL OR al.entity_type = $2)
        AND ($3::uuid IS NULL OR al.entity_id = $3)
        AND ($4::text IS NULL OR al.action = $4)
        AND ($5::uuid IS NULL OR al.user_id = $5)
        AND ($6::date IS NULL OR al.created_at >= $6::date)
        AND ($7::date IS NULL OR al.created_at < ($7::date + INTERVAL '1 day'))
        AND NOT (
            $8::bool AND (
                (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                OR u.archived_at IS NOT NULL
                OR al.involves_privileged_roles
                OR (al.target_employee_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.target_employee_id AND ae.archived_at IS NOT NULL
                ))
                OR (al.old_target_employee_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.old_target_employee_id AND ae.archived_at IS NOT NULL
                ))
                OR (al.entity_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                ))
                OR (al.entity_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM users au
                    WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                ))
            )
        )"#,
        company_id,
        entity_type,
        entity_id,
        action,
        user_id,
        start_date,
        end_date,
        hide_privileged,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

#[allow(clippy::too_many_arguments)]
pub async fn count_filtered_with_scope(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    scope: &str,
    search_pattern: Option<&str>,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    action: Option<&str>,
    user_id: Option<Uuid>,
    from_utc: Option<OffsetDateTime>,
    to_utc: Option<OffsetDateTime>,
    hide_privileged: bool,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM audit_logs al
        LEFT JOIN users u ON al.user_id = u.id
        WHERE (
            ($2::text = 'company' AND al.company_id = $1)
            OR ($2::text = 'platform' AND al.company_id IS NULL)
            OR ($2::text = 'all')
        )
        AND ($3::text IS NULL OR al.entity_type = $3)
        AND ($4::uuid IS NULL OR al.entity_id = $4)
        AND ($5::text IS NULL OR al.action = $5)
        AND ($6::uuid IS NULL OR al.user_id = $6)
        AND ($7::timestamptz IS NULL OR al.created_at >= $7)
        AND ($8::timestamptz IS NULL OR al.created_at < $8)
        AND ($9::text IS NULL OR (
            al.description ILIKE $9 ESCAPE '\'
            OR al.action ILIKE $9 ESCAPE '\'
            OR al.entity_type ILIKE $9 ESCAPE '\'
            OR u.email ILIKE $9 ESCAPE '\'
            OR u.full_name ILIKE $9 ESCAPE '\'
            OR al.ip_address ILIKE $9 ESCAPE '\'
        ))
        AND NOT (
            $10::bool AND (
                (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                OR u.archived_at IS NOT NULL
                OR al.involves_privileged_roles
                OR (al.target_employee_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.target_employee_id AND ae.archived_at IS NOT NULL
                ))
                OR (al.old_target_employee_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.old_target_employee_id AND ae.archived_at IS NOT NULL
                ))
                OR (al.entity_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                ))
                OR (al.entity_id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM users au
                    WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                ))
            )
        )"#,
        company_id,
        scope,
        entity_type,
        entity_id,
        action,
        user_id,
        from_utc,
        to_utc,
        search_pattern,
        hide_privileged,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Insert one audit row. Returns the raw result so callers can log-and-swallow
/// (audit writes must never fail the request they describe).
#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Option<Uuid>,
    user_id: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Option<Uuid>,
    old_values: Option<serde_json::Value>,
    new_values: Option<serde_json::Value>,
    description: Option<&str>,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO audit_logs
        (company_id, user_id, action, entity_type, entity_id, old_values, new_values, description, ip_address, user_agent)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#,
        company_id,
        user_id,
        action,
        entity_type,
        entity_id,
        old_values,
        new_values,
        description,
        ip_address,
        user_agent,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Bulk-insert audit rows in one UNNEST statement. Materialized columns
/// (`target_employee_id`, `involves_privileged_roles`) are populated by trigger.
#[allow(clippy::too_many_arguments)]
pub async fn insert_batch(
    executor: impl Executor<'_, Database = Postgres>,
    company_ids: &[Option<Uuid>],
    user_ids: &[Option<Uuid>],
    actions: &[String],
    entity_types: &[String],
    entity_ids: &[Option<Uuid>],
    old_values: &[Option<serde_json::Value>],
    new_values: &[Option<serde_json::Value>],
    descriptions: &[Option<String>],
    ip_addresses: &[Option<String>],
    user_agents: &[Option<String>],
) -> AppResult<()> {
    if actions.is_empty() {
        return Ok(());
    }
    sqlx::query(
        r#"INSERT INTO audit_logs
        (company_id, user_id, action, entity_type, entity_id, old_values, new_values, description, ip_address, user_agent)
        SELECT * FROM UNNEST(
            $1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::uuid[],
            $6::jsonb[], $7::jsonb[], $8::text[], $9::text[], $10::text[]
        )"#,
    )
    .bind(company_ids)
    .bind(user_ids)
    .bind(actions)
    .bind(entity_types)
    .bind(entity_ids)
    .bind(old_values)
    .bind(new_values)
    .bind(descriptions)
    .bind(ip_addresses)
    .bind(user_agents)
    .execute(executor)
    .await?;
    Ok(())
}

// `insert_bulk_import` used to live here. It was the only writer whose INSERT
// omitted `company_id`, and every read path filters `WHERE al.company_id = $1`
// (`count_filtered` above, `reads::audit::list_filtered`) — so the highest-value
// employee-creating operation in the product wrote a row no API could ever
// return. The import now goes through `audit_service::log_action_with_metadata`
// like every other mutation, which makes that class of drift impossible rather
// than merely fixed once.

/// Delete audit rows older than the retention window (plan item 26). Payroll
/// records are subject to seven-year statutory retention in Malaysia, so the
/// default is conservative; the operator can shorten it via configuration.
pub async fn purge_older_than(pool: &sqlx::PgPool, days: i64) -> AppResult<u64> {
    let mut total = 0u64;
    let days_str = days.to_string();
    loop {
        let result = sqlx::query(
            r#"DELETE FROM audit_logs
               WHERE ctid IN (
                   SELECT ctid FROM audit_logs
                   WHERE created_at < NOW() - ($1 || ' days')::interval
                   LIMIT 1000
               )"#,
        )
        .bind(&days_str)
        .execute(pool)
        .await?;
        let deleted = result.rows_affected();
        total += deleted;
        if deleted < 1000 {
            break;
        }
    }
    Ok(total)
}
