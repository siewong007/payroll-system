//! Data access for the `merit_entries` table.

use sqlx::{Executor, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::merit::{LateAttendanceRow, MeritEntry, MeritEntryView, MeritScoreTotals};

pub async fn list_for_month(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: Date,
    end: Date,
    employee_id: Option<Uuid>,
    hide_privileged: bool,
) -> AppResult<Vec<MeritEntryView>> {
    let rows = sqlx::query_as!(
        MeritEntryView,
        r#"SELECT me.id,
                  me.company_id,
                  me.employee_id,
                  me.item_id,
                  me.occurred_on,
                  me.quantity,
                  me.points_applied,
                  me.note,
                  me.recorded_by,
                  me.created_at,
                  i.name AS item_name,
                  i.polarity,
                  i.score_mode,
                  i.department,
                  e.full_name AS employee_name,
                  e.employee_number
           FROM merit_entries me
           JOIN merit_items i ON i.id = me.item_id AND i.company_id = me.company_id
           JOIN employees e ON e.id = me.employee_id AND e.company_id = me.company_id
           WHERE me.company_id = $1
             AND me.occurred_on >= $2
             AND me.occurred_on < $3
             AND ($4::uuid IS NULL OR me.employee_id = $4)
             AND e.archived_at IS NULL
             AND (
                 NOT $5::bool
                 OR NOT EXISTS (
                     SELECT 1
                     FROM users u
                     WHERE u.employee_id = e.id
                       AND u.deleted_at IS NULL
                       AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                 )
             )
           ORDER BY me.occurred_on DESC, me.created_at DESC"#,
        company_id,
        start,
        end,
        employee_id,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn late_attendance_in_bounds(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start_utc: OffsetDateTime,
    end_utc: OffsetDateTime,
    hide_privileged: bool,
) -> AppResult<Vec<LateAttendanceRow>> {
    let rows = sqlx::query_as!(
        LateAttendanceRow,
        r#"SELECT ar.employee_id,
                  e.employee_number,
                  e.full_name,
                  e.department,
                  ar.check_in_at
           FROM attendance_records ar
           JOIN employees e ON e.id = ar.employee_id
           WHERE ar.company_id = $1
             AND ar.status::text = 'late'
             AND ar.check_in_at >= $2
             AND ar.check_in_at < $3
             AND e.company_id = $1
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
             AND e.is_active = TRUE
             AND (
                 NOT $4::bool
                 OR NOT EXISTS (
                     SELECT 1
                     FROM users u
                     WHERE u.employee_id = e.id
                       AND u.deleted_at IS NULL
                       AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                 )
             )
           ORDER BY ar.check_in_at DESC"#,
        company_id,
        start_utc,
        end_utc,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn recorded_per_minute_keys(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: Date,
    end: Date,
) -> AppResult<Vec<(Uuid, Date)>> {
    let rows = sqlx::query!(
        r#"SELECT me.employee_id, me.occurred_on
           FROM merit_entries me
           JOIN merit_items mi ON mi.id = me.item_id
           WHERE me.company_id = $1
             AND mi.score_mode = 'per_minute'
             AND me.occurred_on >= $2
             AND me.occurred_on < $3"#,
        company_id,
        start,
        end,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.employee_id, r.occurred_on))
        .collect())
}

pub async fn get_view(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entry_id: Uuid,
    hide_privileged: bool,
) -> AppResult<Option<MeritEntryView>> {
    let row = sqlx::query_as!(
        MeritEntryView,
        r#"SELECT me.id,
                  me.company_id,
                  me.employee_id,
                  me.item_id,
                  me.occurred_on,
                  me.quantity,
                  me.points_applied,
                  me.note,
                  me.recorded_by,
                  me.created_at,
                  i.name AS item_name,
                  i.polarity,
                  i.score_mode,
                  i.department,
                  e.full_name AS employee_name,
                  e.employee_number
           FROM merit_entries me
           JOIN merit_items i ON i.id = me.item_id AND i.company_id = me.company_id
           JOIN employees e ON e.id = me.employee_id AND e.company_id = me.company_id
           WHERE me.id = $1 AND me.company_id = $2
             AND e.archived_at IS NULL
             AND (
                 NOT $3::bool
                 OR NOT EXISTS (
                     SELECT 1
                     FROM users u
                     WHERE u.employee_id = e.id
                       AND u.deleted_at IS NULL
                       AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                 )
             )"#,
        entry_id,
        company_id,
        hide_privileged,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    item_id: Uuid,
    occurred_on: Date,
    quantity: i32,
    points_applied: i32,
    note: Option<&str>,
    recorded_by: Uuid,
    hide_privileged: bool,
) -> AppResult<Option<MeritEntry>> {
    let row = sqlx::query_as!(
        MeritEntry,
        r#"INSERT INTO merit_entries
            (company_id, employee_id, item_id, occurred_on, quantity, points_applied, note, recorded_by)
           SELECT $1, e.id, i.id, $4, $5, $6, $7, $8
           FROM employees e
           JOIN merit_items i ON i.company_id = e.company_id
           WHERE e.company_id = $1
             AND e.id = $2
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
             AND i.id = $3
             AND i.is_active
             AND (
                 NOT $9::bool
                 OR NOT EXISTS (
                     SELECT 1
                     FROM users u
                     WHERE u.employee_id = e.id
                       AND u.deleted_at IS NULL
                       AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                 )
             )
           RETURNING *"#,
        company_id,
        employee_id,
        item_id,
        occurred_on,
        quantity,
        points_applied,
        note,
        recorded_by,
        hide_privileged,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entry_id: Uuid,
) -> AppResult<u64> {
    let result = sqlx::query!(
        "DELETE FROM merit_entries WHERE id = $1 AND company_id = $2",
        entry_id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn item_has_entries(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    item_id: Uuid,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1 FROM merit_entries
               WHERE company_id = $1 AND item_id = $2
           ) AS "exists!""#,
        company_id,
        item_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn month_totals(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: Date,
    end: Date,
    department: Option<&str>,
    hide_privileged: bool,
) -> AppResult<Vec<MeritScoreTotals>> {
    let rows = sqlx::query_as!(
        MeritScoreTotals,
        r#"SELECT e.id AS employee_id,
                  e.employee_number,
                  e.full_name,
                  e.department,
                  COALESCE(SUM(me.points_applied) FILTER (WHERE me.points_applied > 0), 0)::bigint
                      AS "merit_points!",
                  COALESCE(SUM(me.points_applied) FILTER (WHERE me.points_applied < 0), 0)::bigint
                      AS "demerit_points!"
           FROM employees e
           LEFT JOIN merit_entries me
             ON me.employee_id = e.id
            AND me.company_id = e.company_id
            AND me.occurred_on >= $2
            AND me.occurred_on < $3
           WHERE e.company_id = $1
             AND e.deleted_at IS NULL
             AND e.archived_at IS NULL
             AND e.is_active = TRUE
             AND ($4::text IS NULL OR e.department = $4)
             AND (
                 NOT $5::bool
                 OR NOT EXISTS (
                     SELECT 1
                     FROM users u
                     WHERE u.employee_id = e.id
                       AND u.deleted_at IS NULL
                       AND u.roles && ARRAY['admin', 'super_admin']::varchar[]
                 )
             )
           GROUP BY e.id
           ORDER BY e.full_name, e.employee_number"#,
        company_id,
        start,
        end,
        department,
        hide_privileged,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
