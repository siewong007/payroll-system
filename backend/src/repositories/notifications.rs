//! Data access for the `notifications` table.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::notification::Notification;

/// Category filter / mapping matching `notification_service::category_for_type`.
pub async fn list(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
    unread_only: bool,
    limit: i64,
) -> AppResult<Vec<Notification>> {
    list_filtered(executor, user_id, company_id, unread_only, None, limit, 0).await
}

pub async fn list_filtered(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
    unread_only: bool,
    category: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<Notification>> {
    let notifications = sqlx::query_as!(
        Notification,
        r#"SELECT * FROM notifications
        WHERE user_id = $1 AND company_id = $2
          AND ($3 = FALSE OR is_read = FALSE)
          AND ($4::text IS NULL OR (
              CASE
                  WHEN LOWER(notification_type) LIKE 'payroll_%' OR LOWER(notification_type) LIKE 'payslip_%' THEN 'payroll'
                  WHEN LOWER(notification_type) LIKE 'leave_%' OR LOWER(notification_type) LIKE 'claim_%' OR LOWER(notification_type) LIKE 'overtime_%' OR LOWER(notification_type) LIKE 'salary_change_%' OR LOWER(notification_type) LIKE 'profile_change_%' THEN 'approvals'
                  WHEN LOWER(notification_type) LIKE 'shift_%' THEN 'shifts'
                  WHEN LOWER(notification_type) LIKE 'attendance_%' OR LOWER(notification_type) LIKE 'device_%' OR LOWER(notification_type) = 'auto_absent' THEN 'attendance'
                  WHEN LOWER(notification_type) LIKE 'compliance_%' THEN 'compliance'
                  ELSE 'system'
              END
          ) = $4)
        ORDER BY created_at DESC, id DESC
        LIMIT $5 OFFSET $6"#,
        user_id,
        company_id,
        unread_only,
        category,
        limit,
        offset,
    )
    .fetch_all(executor)
    .await?;
    Ok(notifications)
}

pub async fn delete_own(
    executor: impl Executor<'_, Database = Postgres>,
    notification_id: Uuid,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM notifications WHERE id = $1 AND user_id = $2 AND company_id = $3",
        notification_id,
        user_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}

pub async fn count_summary(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<(i64, i64)> {
    let row = sqlx::query!(
        r#"SELECT
               COUNT(*) FILTER (WHERE is_read = FALSE) AS "unread!",
               COUNT(*) AS "total!"
           FROM notifications
           WHERE user_id = $1 AND company_id = $2"#,
        user_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok((row.unread, row.total))
}

pub async fn count_unread(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<i64> {
    let unread = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM notifications WHERE user_id = $1 AND company_id = $2 AND is_read = FALSE"#,
        user_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(unread)
}

pub async fn count_total(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<i64> {
    let total = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM notifications WHERE user_id = $1 AND company_id = $2"#,
        user_id,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(total)
}

pub async fn mark_read(
    executor: impl Executor<'_, Database = Postgres>,
    notification_id: Uuid,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE notifications SET is_read = TRUE, read_at = NOW() WHERE id = $1 AND user_id = $2 AND company_id = $3",
        notification_id,
        user_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn mark_all_read(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE notifications SET is_read = TRUE, read_at = NOW() WHERE user_id = $1 AND company_id = $2 AND is_read = FALSE",
        user_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<Notification> {
    insert_structured(
        executor,
        user_id,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_structured(
    executor: impl Executor<'_, Database = Postgres>,
    user_id: Uuid,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    template_key: Option<&str>,
    params_json: Option<&serde_json::Value>,
) -> AppResult<Notification> {
    let notification = sqlx::query_as!(
        Notification,
        r#"INSERT INTO notifications (user_id, company_id, notification_type, title, message, entity_type, entity_id, template_key, params_json)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING *"#,
        user_id,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        template_key,
        params_json,
    )
    .fetch_one(executor)
    .await?;
    Ok(notification)
}

/// Fan out one notification to every active approver/HR user in the company.
pub async fn insert_for_admins(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<()> {
    let _ = insert_for_admins_returning_ids(
        executor,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
    )
    .await?;
    Ok(())
}

/// Fan out one notification to every active approver/HR user in the company and return inserted IDs.
pub async fn insert_for_admins_returning_ids(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<Vec<Uuid>> {
    let pairs = insert_for_admins_structured(
        executor,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        None,
        None,
    )
    .await?;
    Ok(pairs.into_iter().map(|(id, _)| id).collect())
}

/// Fan out one structured notification to every active approver/HR user and return `(id, user_id)` pairs.
#[allow(clippy::too_many_arguments)]
pub async fn insert_for_admins_structured(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    template_key: Option<&str>,
    params_json: Option<&serde_json::Value>,
) -> AppResult<Vec<(Uuid, Uuid)>> {
    let rows = sqlx::query!(
        r#"INSERT INTO notifications (user_id, company_id, notification_type, title, message, entity_type, entity_id, template_key, params_json)
        SELECT DISTINCT u.id, $1::uuid, $2::varchar, $3::varchar, $4::text, $5::varchar, $6::uuid, $7::varchar, $8::jsonb
        FROM users u
        LEFT JOIN user_companies uc ON uc.user_id = u.id AND uc.company_id = $1
        WHERE u.is_active = TRUE
            AND u.deleted_at IS NULL
            AND u.archived_at IS NULL
            AND (uc.user_id IS NOT NULL OR 'super_admin' = ANY(u.roles))
            AND (
                u.roles && ARRAY['super_admin', 'admin', 'payroll_admin', 'hr_manager', 'manager']::VARCHAR(50)[]
                OR EXISTS (
                    SELECT 1
                    FROM user_group_members ugm
                    JOIN user_groups ug ON ug.id = ugm.group_id
                    JOIN user_group_permissions ugp ON ugp.group_id = ug.id
                    WHERE ugm.user_id = u.id
                      AND ug.company_id = $1
                      AND ug.is_active = TRUE
                      AND ugp.permission = 'manage_approvals'
                      AND NOT (
                          'exec' = ANY(u.roles)
                          AND u.roles <@ ARRAY['exec', 'employee']::VARCHAR(50)[]
                      )
                )
            )
            AND COALESCE(
                (SELECT unp.in_app_enabled
                 FROM user_notification_preferences unp
                 WHERE unp.user_id = u.id
                   AND unp.company_id = $1
                   AND unp.category = (
                       CASE
                           WHEN LOWER($2::varchar) LIKE 'payroll_%' OR LOWER($2::varchar) LIKE 'payslip_%' THEN 'payroll'
                           WHEN LOWER($2::varchar) LIKE 'leave_%' OR LOWER($2::varchar) LIKE 'claim_%' OR LOWER($2::varchar) LIKE 'overtime_%' OR LOWER($2::varchar) LIKE 'salary_change_%' OR LOWER($2::varchar) LIKE 'profile_change_%' THEN 'approvals'
                           WHEN LOWER($2::varchar) LIKE 'shift_%' THEN 'shifts'
                           WHEN LOWER($2::varchar) LIKE 'attendance_%' OR LOWER($2::varchar) LIKE 'device_%' OR LOWER($2::varchar) = 'auto_absent' THEN 'attendance'
                           WHEN LOWER($2::varchar) LIKE 'compliance_%' THEN 'compliance'
                           ELSE 'system'
                       END
                   )),
                TRUE
            ) = TRUE
        RETURNING id, user_id"#,
        company_id,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        template_key,
        params_json,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.user_id)).collect())
}

/// Fan out one payslip-availability notification to every active user linked to an employee in a payroll run.
pub async fn insert_for_payroll_run(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    payroll_run_id: Uuid,
    title: &str,
    message: &str,
) -> AppResult<Vec<Uuid>> {
    let pairs = insert_for_payroll_run_structured(
        executor,
        company_id,
        payroll_run_id,
        title,
        message,
        None,
        None,
    )
    .await?;
    Ok(pairs.into_iter().map(|(id, _)| id).collect())
}

/// Fan out one structured payslip-availability notification and return `(id, user_id)` pairs.
pub async fn insert_for_payroll_run_structured(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    payroll_run_id: Uuid,
    title: &str,
    message: &str,
    template_key: Option<&str>,
    params_json: Option<&serde_json::Value>,
) -> AppResult<Vec<(Uuid, Uuid)>> {
    let rows = sqlx::query!(
        r#"INSERT INTO notifications (user_id, company_id, notification_type, title, message, entity_type, entity_id, template_key, params_json)
        SELECT DISTINCT u.id, $1::uuid, 'payroll_processed'::varchar, $3::varchar, $4::text, 'payroll_run'::varchar, $2::uuid, $5::varchar, $6::jsonb
        FROM payroll_items pi
        JOIN users u ON u.employee_id = pi.employee_id
        JOIN user_companies uc ON uc.user_id = u.id AND uc.company_id = $1
        WHERE pi.payroll_run_id = $2
          AND u.is_active = TRUE
          AND u.deleted_at IS NULL
          AND u.archived_at IS NULL
          AND COALESCE(
              (SELECT unp.in_app_enabled
               FROM user_notification_preferences unp
               WHERE unp.user_id = u.id
                 AND unp.company_id = $1
                 AND unp.category = 'payroll'),
              TRUE
          ) = TRUE
        RETURNING id, user_id"#,
        company_id,
        payroll_run_id,
        title,
        message,
        template_key,
        params_json,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.user_id)).collect())
}

/// Fan out one notification to active users linked to the given employees in a company.
#[allow(clippy::too_many_arguments)]
pub async fn insert_for_employees(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> AppResult<Vec<Uuid>> {
    let pairs = insert_for_employees_structured(
        executor,
        company_id,
        employee_ids,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        None,
        None,
    )
    .await?;
    Ok(pairs.into_iter().map(|(id, _)| id).collect())
}

/// Fan out one structured notification to active users linked to employees and return `(id, user_id)` pairs.
#[allow(clippy::too_many_arguments)]
pub async fn insert_for_employees_structured(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    notification_type: &str,
    title: &str,
    message: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    template_key: Option<&str>,
    params_json: Option<&serde_json::Value>,
) -> AppResult<Vec<(Uuid, Uuid)>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"INSERT INTO notifications (user_id, company_id, notification_type, title, message, entity_type, entity_id, template_key, params_json)
        SELECT DISTINCT u.id, $1::uuid, $3::varchar, $4::varchar, $5::text, $6::varchar, $7::uuid, $8::varchar, $9::jsonb
        FROM users u
        JOIN user_companies uc ON uc.user_id = u.id AND uc.company_id = $1
        WHERE u.employee_id = ANY($2)
          AND u.is_active = TRUE
          AND u.deleted_at IS NULL
          AND u.archived_at IS NULL
          AND COALESCE(
              (SELECT unp.in_app_enabled
               FROM user_notification_preferences unp
               WHERE unp.user_id = u.id
                 AND unp.company_id = $1
                 AND unp.category = (
                     CASE
                         WHEN LOWER($3::varchar) LIKE 'payroll_%' OR LOWER($3::varchar) LIKE 'payslip_%' THEN 'payroll'
                         WHEN LOWER($3::varchar) LIKE 'leave_%' OR LOWER($3::varchar) LIKE 'claim_%' OR LOWER($3::varchar) LIKE 'overtime_%' OR LOWER($3::varchar) LIKE 'salary_change_%' OR LOWER($3::varchar) LIKE 'profile_change_%' THEN 'approvals'
                         WHEN LOWER($3::varchar) LIKE 'shift_%' THEN 'shifts'
                         WHEN LOWER($3::varchar) LIKE 'attendance_%' OR LOWER($3::varchar) LIKE 'device_%' OR LOWER($3::varchar) = 'auto_absent' THEN 'attendance'
                         WHEN LOWER($3::varchar) LIKE 'compliance_%' THEN 'compliance'
                         ELSE 'system'
                     END
                 )),
              TRUE
          ) = TRUE
        RETURNING id, user_id"#,
        company_id,
        employee_ids,
        notification_type,
        title,
        message,
        entity_type,
        entity_id,
        template_key,
        params_json,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.user_id)).collect())
}

/// Delete handled notifications past the retention window and stale unread
/// ones past a longer one (plan item 26). A notification nobody acted on for
/// a year is not actionable any more either.
pub async fn purge_stale(
    pool: &sqlx::PgPool,
    read_retention_days: i32,
    unread_retention_days: i32,
) -> AppResult<u64> {
    let mut total = 0u64;
    let read_str = read_retention_days.to_string();
    let unread_str = unread_retention_days.to_string();
    loop {
        let result = sqlx::query(
            r#"DELETE FROM notifications
               WHERE ctid IN (
                   SELECT ctid FROM notifications
                   WHERE (read_at IS NOT NULL AND created_at < NOW() - ($1 || ' days')::interval)
                      OR created_at < NOW() - ($2 || ' days')::interval
                   LIMIT 1000
               )"#,
        )
        .bind(&read_str)
        .bind(&unread_str)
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

pub async fn exists_recent_by_type_and_entity(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    notification_type: &str,
    entity_id: Uuid,
    days: i32,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1
               FROM notifications
               WHERE company_id = $1
                 AND notification_type = $2
                 AND entity_id = $3
                 AND created_at >= NOW() - make_interval(days => $4)
           ) AS "exists!""#,
        company_id,
        notification_type,
        entity_id,
        days,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}
