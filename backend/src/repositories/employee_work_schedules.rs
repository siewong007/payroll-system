//! Data access for the `employee_work_schedules` table.
//!
//! Rows are versioned by `effective_from`: the row in force for a date is the
//! newest one for that weekday with `effective_from <= date` (migration 1046).

use chrono::{NaiveDate, NaiveTime};
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::EmployeeScheduleRow;

/// The weekday row in force on a date.
#[derive(Debug, Clone, Copy)]
pub struct EffectiveDayRow {
    pub date: NaiveDate,
    pub is_active: bool,
    pub is_day_off: bool,
    pub is_open: bool,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub grace_minutes: i32,
}

/// Rows in force for each of `dates` (dates with no row are simply absent).
pub async fn find_effective_for_dates(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    dates: &[NaiveDate],
) -> AppResult<Vec<EffectiveDayRow>> {
    let rows = sqlx::query!(
        r#"SELECT d.day AS "date!", s.is_active AS "is_active!", s.is_day_off AS "is_day_off!",
                  s.is_open AS "is_open!", s.start_time AS "start_time!", s.end_time AS "end_time!",
                  s.grace_minutes AS "grace_minutes!"
           FROM unnest($2::date[]) AS d(day)
           CROSS JOIN LATERAL effective_employee_shift($1, d.day) s"#,
        employee_id,
        dates,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| EffectiveDayRow {
            date: r.date,
            is_active: r.is_active,
            is_day_off: r.is_day_off,
            is_open: r.is_open,
            start_time: r.start_time,
            end_time: r.end_time,
            grace_minutes: r.grace_minutes,
        })
        .collect())
}

/// Every stored row for one employee, newest version first.
pub async fn list_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Vec<EmployeeScheduleRow>> {
    let rows = sqlx::query_as!(
        EmployeeScheduleRow,
        r#"SELECT ews.day_of_week, ews.effective_from, ews.is_active, ews.is_day_off, ews.is_open,
                  ews.start_time, ews.end_time, ews.grace_minutes, ews.shift_template_id,
                  st.name AS "template_name?", ews.created_at
           FROM employee_work_schedules ews
           LEFT JOIN shift_templates st ON st.id = ews.shift_template_id
           WHERE ews.company_id = $1 AND ews.employee_id = $2
           ORDER BY ews.effective_from DESC, ews.day_of_week"#,
        company_id,
        employee_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

/// Remove every weekday row of one version.
pub async fn delete_version(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    effective_from: NaiveDate,
) -> AppResult<u64> {
    let result = sqlx::query!(
        "DELETE FROM employee_work_schedules
         WHERE company_id = $1 AND employee_id = $2 AND effective_from = $3",
        company_id,
        employee_id,
        effective_from,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub struct NewScheduleRow {
    pub day_of_week: i16,
    pub is_active: bool,
    pub is_day_off: bool,
    pub is_open: bool,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub grace_minutes: i32,
    pub shift_template_id: Option<Uuid>,
}

pub async fn insert_row(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    effective_from: NaiveDate,
    created_by: Option<Uuid>,
    row: &NewScheduleRow,
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO employee_work_schedules
             (employee_id, company_id, day_of_week, start_time, end_time, grace_minutes,
              is_active, is_day_off, shift_template_id, effective_from, created_by, is_open)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        employee_id,
        company_id,
        row.day_of_week,
        row.start_time,
        row.end_time,
        row.grace_minutes,
        row.is_active,
        row.is_day_off,
        row.shift_template_id,
        effective_from,
        created_by,
        row.is_open,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The caller holds the employee lock and transaction covering the roster publication.
pub async fn upsert_date(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
    work_date: NaiveDate,
    actor: Uuid,
    row: &NewScheduleRow,
) -> AppResult<()> {
    if row.is_day_off {
        super::shift_off_days::insert_many(conn, company_id, &[employee_id], work_date, actor)
            .await?;
        return Ok(());
    }
    super::shift_off_days::delete_many(&mut *conn, company_id, &[employee_id], work_date).await?;
    sqlx::query!(
        "INSERT INTO employee_dated_shifts
             (company_id, employee_id, work_date, is_active, is_open, start_time, end_time,
              grace_minutes, shift_template_id, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT (employee_id, work_date) DO UPDATE
         SET is_active = EXCLUDED.is_active, is_open = EXCLUDED.is_open,
             start_time = EXCLUDED.start_time, end_time = EXCLUDED.end_time,
             grace_minutes = EXCLUDED.grace_minutes, shift_template_id = EXCLUDED.shift_template_id,
             created_by = EXCLUDED.created_by",
        company_id,
        employee_id,
        work_date,
        row.is_active,
        row.is_open,
        row.start_time,
        row.end_time,
        row.grace_minutes,
        row.shift_template_id,
        actor,
    )
    .execute(conn)
    .await?;
    Ok(())
}
