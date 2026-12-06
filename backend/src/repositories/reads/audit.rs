//! Read model for the audit trail: `audit_logs` left-joined to `users` so each
//! row carries the actor's email/name. Backs both the filtered admin log viewer
//! and the per-payroll-run history.

use sqlx::{Executor, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::audit::AuditLogWithUser;

/// One page of audit rows for a company, with the same optional filters as
/// [`crate::repositories::audit_logs::count_filtered`].
#[allow(clippy::too_many_arguments)]
pub async fn list_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    action: Option<&str>,
    user_id: Option<Uuid>,
    start_date: Option<Date>,
    end_date: Option<Date>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<AuditLogWithUser>> {
    list_filtered_scoped(
        executor,
        company_id,
        entity_type,
        entity_id,
        action,
        user_id,
        start_date,
        end_date,
        false,
        limit,
        offset,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn list_filtered_scoped(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    action: Option<&str>,
    user_id: Option<Uuid>,
    start_date: Option<Date>,
    end_date: Option<Date>,
    hide_privileged: bool,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<AuditLogWithUser>> {
    let logs = sqlx::query_as!(
        AuditLogWithUser,
        r#"SELECT al.id, al.company_id, al.user_id, al.action, al.entity_type, al.entity_id,
            al.old_values, al.new_values, al.ip_address, al.user_agent,
            al.description, al.created_at,
            u.email AS "user_email?", u.full_name AS "user_full_name?"
        FROM audit_logs al
        LEFT JOIN users u ON al.user_id = u.id
        WHERE al.company_id = $1
        AND ($2::text IS NULL OR al.entity_type = $2)
        AND ($3::uuid IS NULL OR al.entity_id = $3)
        AND ($4::text IS NULL OR al.action = $4)
        AND ($5::uuid IS NULL OR al.user_id = $5)
        AND ($6::date IS NULL OR al.created_at >= $6::date)
        AND ($7::date IS NULL OR al.created_at < ($7::date + INTERVAL '1 day'))
        AND NOT (
            $10::bool AND (
                (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                OR u.archived_at IS NOT NULL
                OR EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                )
                OR (
                    (al.old_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                    AND EXISTS (
                        SELECT 1 FROM employees ae
                        WHERE ae.id = (al.old_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                    )
                )
                OR (
                    (al.new_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                    AND EXISTS (
                        SELECT 1 FROM employees ae
                        WHERE ae.id = (al.new_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                    )
                )
                OR EXISTS (
                    SELECT 1 FROM users au
                    WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                )
                OR (
                    al.entity_type = 'user' AND (
                        (al.old_values->'roles') ?| ARRAY['admin', 'super_admin']
                        OR (al.new_values->'roles') ?| ARRAY['admin', 'super_admin']
                    )
                )
            )
        )
        ORDER BY al.created_at DESC
        LIMIT $8 OFFSET $9"#,
        company_id,
        entity_type,
        entity_id,
        action,
        user_id,
        start_date,
        end_date,
        limit,
        offset,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(logs)
}

#[allow(clippy::too_many_arguments)]
pub async fn list_filtered_with_scope(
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
    limit: i64,
    offset: i64,
) -> AppResult<Vec<AuditLogWithUser>> {
    let logs = sqlx::query_as!(
        AuditLogWithUser,
        r#"SELECT al.id, al.company_id, al.user_id, al.action, al.entity_type, al.entity_id,
            al.old_values, al.new_values, al.ip_address, al.user_agent,
            al.description, al.created_at,
            u.email AS "user_email?", u.full_name AS "user_full_name?"
        FROM audit_logs al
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
            COALESCE(al.description, '') ILIKE $9 ESCAPE '\'
            OR al.action ILIKE $9 ESCAPE '\'
            OR al.entity_type ILIKE $9 ESCAPE '\'
            OR COALESCE(u.email, '') ILIKE $9 ESCAPE '\'
            OR COALESCE(u.full_name, '') ILIKE $9 ESCAPE '\'
            OR COALESCE(al.ip_address, '') ILIKE $9 ESCAPE '\'
        ))
        AND NOT (
            $12::bool AND (
                (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                OR u.archived_at IS NOT NULL
                OR EXISTS (
                    SELECT 1 FROM employees ae
                    WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                )
                OR (
                    (al.old_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                    AND EXISTS (
                        SELECT 1 FROM employees ae
                        WHERE ae.id = (al.old_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                    )
                )
                OR (
                    (al.new_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                    AND EXISTS (
                        SELECT 1 FROM employees ae
                        WHERE ae.id = (al.new_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                    )
                )
                OR EXISTS (
                    SELECT 1 FROM users au
                    WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                )
                OR (
                    al.entity_type = 'user' AND (
                        (al.old_values->'roles') ?| ARRAY['admin', 'super_admin']
                        OR (al.new_values->'roles') ?| ARRAY['admin', 'super_admin']
                    )
                )
            )
        )
        ORDER BY al.created_at DESC
        LIMIT $10 OFFSET $11"#,
        company_id,
        scope,
        entity_type,
        entity_id,
        action,
        user_id,
        from_utc,
        to_utc,
        search_pattern,
        limit,
        offset,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(logs)
}

#[allow(clippy::too_many_arguments)]
pub async fn list_for_export_with_scope(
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
    limit: i64,
) -> AppResult<Vec<AuditLogWithUser>> {
    list_filtered_with_scope(
        executor,
        company_id,
        scope,
        search_pattern,
        entity_type,
        entity_id,
        action,
        user_id,
        from_utc,
        to_utc,
        hide_privileged,
        limit,
        0,
    )
    .await
}
///
/// Written as a recursive loose index scan ("skip scan") rather than
/// `SELECT DISTINCT`, because the two have different growth curves and this
/// runs on every load of the audit screen. `audit_logs` is append-only with no
/// retention path, so a plain `DISTINCT` reads every row the company has
/// accumulated — it is O(rows) forever, for an answer that is two dozen values.
/// Skipping from one distinct value to the next is O(distinct × log n): the
/// walk below does one index seek per value returned, regardless of how many
/// rows sit behind each.
///
/// Requires `idx_audit_logs_company_entity_created` (migration 1008); without a
/// `(company_id, entity_type, …)` index this degenerates into a seek per value
/// against no usable index and is *worse* than the DISTINCT it replaces.
pub async fn distinct_entity_types(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    hide_privileged: bool,
) -> AppResult<Vec<String>> {
    let values = sqlx::query_scalar!(
        r#"WITH RECURSIVE walk AS (
            (SELECT al.entity_type FROM audit_logs al
             LEFT JOIN users u ON al.user_id = u.id
             WHERE al.company_id = $1
               AND NOT (
                   $2::bool AND (
                       (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                       OR u.archived_at IS NOT NULL
                       OR EXISTS (
                           SELECT 1 FROM employees ae
                           WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                       )
                       OR (
                           (al.old_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                           AND EXISTS (
                               SELECT 1 FROM employees ae
                               WHERE ae.id = (al.old_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                           )
                       )
                       OR (
                           (al.new_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                           AND EXISTS (
                               SELECT 1 FROM employees ae
                               WHERE ae.id = (al.new_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                           )
                       )
                       OR EXISTS (
                           SELECT 1 FROM users au
                           WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                       )
                       OR (
                           al.entity_type = 'user' AND (
                               (al.old_values->'roles') ?| ARRAY['admin', 'super_admin']
                               OR (al.new_values->'roles') ?| ARRAY['admin', 'super_admin']
                           )
                       )
                   )
               )
             ORDER BY al.entity_type
             LIMIT 1)
            UNION ALL
            SELECT (SELECT al.entity_type FROM audit_logs al
                    LEFT JOIN users u ON al.user_id = u.id
                    WHERE al.company_id = $1 AND al.entity_type > walk.entity_type
                      AND NOT (
                          $2::bool AND (
                              (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                              OR u.archived_at IS NOT NULL
                              OR EXISTS (
                                  SELECT 1 FROM employees ae
                                  WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                              )
                              OR (
                                  (al.old_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                                  AND EXISTS (
                                      SELECT 1 FROM employees ae
                                      WHERE ae.id = (al.old_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                                  )
                              )
                              OR (
                                  (al.new_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                                  AND EXISTS (
                                      SELECT 1 FROM employees ae
                                      WHERE ae.id = (al.new_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                                  )
                              )
                              OR EXISTS (
                                  SELECT 1 FROM users au
                                  WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                              )
                              OR (
                                  al.entity_type = 'user' AND (
                                      (al.old_values->'roles') ?| ARRAY['admin', 'super_admin']
                                      OR (al.new_values->'roles') ?| ARRAY['admin', 'super_admin']
                                  )
                              )
                          )
                      )
                    ORDER BY al.entity_type
                    LIMIT 1)
            FROM walk
            WHERE walk.entity_type IS NOT NULL
        )
        SELECT entity_type AS "entity_type!" FROM walk
        WHERE entity_type IS NOT NULL
        ORDER BY entity_type"#,
        company_id,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(values)
}

pub async fn distinct_entity_types_platform_or_all(
    executor: impl Executor<'_, Database = Postgres>,
    scope: &str,
) -> AppResult<Vec<String>> {
    let values = sqlx::query_scalar!(
        r#"SELECT DISTINCT al.entity_type
           FROM audit_logs al
           WHERE ($1::text = 'platform' AND al.company_id IS NULL)
              OR ($1::text = 'all')
           ORDER BY al.entity_type"#,
        scope,
    )
    .fetch_all(executor)
    .await?;
    Ok(values)
}

pub async fn distinct_actions_platform_or_all(
    executor: impl Executor<'_, Database = Postgres>,
    scope: &str,
) -> AppResult<Vec<String>> {
    let values = sqlx::query_scalar!(
        r#"SELECT DISTINCT al.action
           FROM audit_logs al
           WHERE ($1::text = 'platform' AND al.company_id IS NULL)
              OR ($1::text = 'all')
           ORDER BY al.action"#,
        scope,
    )
    .fetch_all(executor)
    .await?;
    Ok(values)
}

/// The distinct `action` values a company has ever written. Same shape and same
/// reasoning as [`distinct_entity_types`]; requires
/// `idx_audit_logs_company_action_created`.
pub async fn distinct_actions(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    hide_privileged: bool,
) -> AppResult<Vec<String>> {
    let values = sqlx::query_scalar!(
        r#"WITH RECURSIVE walk AS (
            (SELECT al.action FROM audit_logs al
             LEFT JOIN users u ON al.user_id = u.id
             WHERE al.company_id = $1
               AND NOT (
                   $2::bool AND (
                       (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                       OR u.archived_at IS NOT NULL
                       OR EXISTS (
                           SELECT 1 FROM employees ae
                           WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                       )
                       OR (
                           (al.old_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                           AND EXISTS (
                               SELECT 1 FROM employees ae
                               WHERE ae.id = (al.old_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                           )
                       )
                       OR (
                           (al.new_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                           AND EXISTS (
                               SELECT 1 FROM employees ae
                               WHERE ae.id = (al.new_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                           )
                       )
                       OR EXISTS (
                           SELECT 1 FROM users au
                           WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                       )
                       OR (
                           al.entity_type = 'user' AND (
                               (al.old_values->'roles') ?| ARRAY['admin', 'super_admin']
                               OR (al.new_values->'roles') ?| ARRAY['admin', 'super_admin']
                           )
                       )
                   )
               )
             ORDER BY al.action
             LIMIT 1)
            UNION ALL
            SELECT (SELECT al.action FROM audit_logs al
                    LEFT JOIN users u ON al.user_id = u.id
                    WHERE al.company_id = $1 AND al.action > walk.action
                      AND NOT (
                          $2::bool AND (
                              (u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[])
                              OR u.archived_at IS NOT NULL
                              OR EXISTS (
                                  SELECT 1 FROM employees ae
                                  WHERE ae.id = al.entity_id AND ae.archived_at IS NOT NULL
                              )
                              OR (
                                  (al.old_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                                  AND EXISTS (
                                      SELECT 1 FROM employees ae
                                      WHERE ae.id = (al.old_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                                  )
                              )
                              OR (
                                  (al.new_values->>'employee_id') ~ '^[0-9a-fA-F-]{36}$'
                                  AND EXISTS (
                                      SELECT 1 FROM employees ae
                                      WHERE ae.id = (al.new_values->>'employee_id')::uuid AND ae.archived_at IS NOT NULL
                                  )
                              )
                              OR EXISTS (
                                  SELECT 1 FROM users au
                                  WHERE au.id = al.entity_id AND au.archived_at IS NOT NULL
                              )
                              OR (
                                  al.entity_type = 'user' AND (
                                      (al.old_values->'roles') ?| ARRAY['admin', 'super_admin']
                                      OR (al.new_values->'roles') ?| ARRAY['admin', 'super_admin']
                                  )
                              )
                          )
                      )
                    ORDER BY al.action
                    LIMIT 1)
            FROM walk
            WHERE walk.action IS NOT NULL
        )
        SELECT action AS "action!" FROM walk
        WHERE action IS NOT NULL
        ORDER BY action"#,
        company_id,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(values)
}

/// All audit rows (up to 100) attributable to one payroll run — the run itself
/// plus item-level edits that reference it in their old/new values.
pub async fn list_for_run(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    run_id: Uuid,
    hide_privileged: bool,
) -> AppResult<Vec<AuditLogWithUser>> {
    let logs = sqlx::query_as!(
        AuditLogWithUser,
        r#"SELECT al.id, al.company_id,
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                THEN NULL::uuid
                ELSE al.user_id
            END AS "user_id?",
            al.action, al.entity_type, al.entity_id,
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                     AND jsonb_typeof(al.old_values) = 'object'
                THEN al.old_values - ARRAY[
                    'processed_by', 'submitted_by', 'approved_by',
                    'locked_by', 'cancelled_by', 'created_by', 'updated_by'
                ]::text[]
                ELSE al.old_values
            END AS "old_values?",
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                     AND jsonb_typeof(al.new_values) = 'object'
                THEN al.new_values - ARRAY[
                    'processed_by', 'submitted_by', 'approved_by',
                    'locked_by', 'cancelled_by', 'created_by', 'updated_by'
                ]::text[]
                ELSE al.new_values
            END AS "new_values?",
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                THEN NULL::text
                ELSE al.ip_address
            END AS "ip_address?",
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                THEN NULL::text
                ELSE al.user_agent
            END AS "user_agent?",
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                THEN NULL::text
                ELSE al.description
            END AS "description?",
            al.created_at,
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                THEN NULL::text
                ELSE u.email
            END AS "user_email?",
            CASE
                WHEN $3::bool AND u.id IS NOT NULL AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                THEN NULL::text
                ELSE u.full_name
            END AS "user_full_name?"
        FROM audit_logs al
        LEFT JOIN users u ON al.user_id = u.id
        WHERE al.company_id = $1
          AND (
            (al.entity_type = 'payroll_run' AND al.entity_id = $2)
            OR (
                al.entity_type = 'payroll_item'
                AND (
                    al.old_values->>'payroll_run_id' = $2::text
                    OR al.new_values->>'payroll_run_id' = $2::text
                )
            )
          )
        ORDER BY al.created_at DESC
        LIMIT 100"#,
        company_id,
        run_id,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(logs)
}

/// Whether `actor_user_id` edited any item in `run_id` (e.g. a PCB override),
/// preserved independently of `payroll_runs.updated_by` which is overwritten on
/// submission.
pub async fn actor_edited_payroll_run_items(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    run_id: Uuid,
    actor_user_id: Uuid,
) -> AppResult<bool> {
    let run_id_str = run_id.to_string();
    let edited = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM audit_logs
            WHERE company_id = $1
              AND entity_type = 'payroll_item'
              AND action = 'update'
              AND user_id = $2
              AND (old_values->>'payroll_run_id' = $3 OR new_values->>'payroll_run_id' = $3)
        ) AS "edited!""#,
        company_id,
        actor_user_id,
        run_id_str,
    )
    .fetch_one(executor)
    .await?;
    Ok(edited)
}
