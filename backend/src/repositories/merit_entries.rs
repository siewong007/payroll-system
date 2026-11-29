//! Data access for the `merit_entries` table.

use chrono::NaiveDate;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::merit::{MeritEntry, MeritEntryView, MeritScoreTotals};

pub async fn list_for_month(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
    employee_id: Option<Uuid>,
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
           ORDER BY me.occurred_on DESC, me.created_at DESC"#,
        company_id,
        start,
        end,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn get_view(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    entry_id: Uuid,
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
             AND e.archived_at IS NULL"#,
        entry_id,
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
    employee_id: Uuid,
    item_id: Uuid,
    occurred_on: NaiveDate,
    quantity: i32,
    points_applied: i32,
    note: Option<&str>,
    recorded_by: Uuid,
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
           RETURNING *"#,
        company_id,
        employee_id,
        item_id,
        occurred_on,
        quantity,
        points_applied,
        note,
        recorded_by,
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
    start: NaiveDate,
    end: NaiveDate,
    department: Option<&str>,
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
             AND ($4::text IS NULL OR e.department = $4)
           GROUP BY e.id
           ORDER BY e.full_name, e.employee_number"#,
        company_id,
        start,
        end,
        department,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
