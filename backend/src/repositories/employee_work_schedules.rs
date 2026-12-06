//! Data access for the `employee_work_schedules` table.
//!
//! Rows are versioned by `effective_from`: the row in force for a date is the
//! newest one for that weekday with `effective_from <= date` (migration 1046).

use sqlx::{Executor, Postgres};
use time::{Date, Time};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::EmployeeScheduleRow;

/// The weekday row in force on a date.
#[derive(Debug, Clone, Copy)]
pub struct EffectiveDayRow {
    pub date: Date,
    pub is_active: bool,
    pub is_day_off: bool,
    pub is_open: bool,
    pub start_time: Time,
    pub end_time: Time,
    pub grace_minutes: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct EffectiveSwapRow {
    pub is_active: bool,
    pub is_day_off: bool,
    pub is_open: bool,
    pub start_time: Time,
    pub end_time: Time,
    pub grace_minutes: i32,
    pub shift_template_id: Option<Uuid>,
}

pub async fn find_effective_for_swap(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    date: Date,
) -> AppResult<Option<EffectiveSwapRow>> {
    let row = sqlx::query!(
        r#"SELECT s.is_active AS "is_active!", s.is_day_off AS "is_day_off!",
                  s.is_open AS "is_open!", s.start_time AS "start_time!",
                  s.end_time AS "end_time!", s.grace_minutes AS "grace_minutes!",
                  s.shift_template_id
           FROM effective_employee_shift($1, $2) s"#,
        employee_id,
        date,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|r| EffectiveSwapRow {
        is_active: r.is_active,
        is_day_off: r.is_day_off,
        is_open: r.is_open,
        start_time: r.start_time,
        end_time: r.end_time,
        grace_minutes: r.grace_minutes,
        shift_template_id: r.shift_template_id,
    }))
}

/// Rows in force for each of `dates` (dates with no row are simply absent).
pub async fn find_effective_for_dates(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    dates: &[Date],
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

/// Batched version of [`find_effective_for_dates`] across many `(employee_id, date)` pairs.
pub async fn find_effective_for_employee_dates(
    executor: impl Executor<'_, Database = Postgres>,
    pairs: &[(Uuid, Date)],
) -> AppResult<Vec<(Uuid, EffectiveDayRow)>> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let employee_ids: Vec<Uuid> = pairs.iter().map(|(emp_id, _)| *emp_id).collect();
    let dates: Vec<Date> = pairs.iter().map(|(_, d)| *d).collect();
    let rows = sqlx::query!(
        r#"SELECT req.emp_id AS "employee_id!", req.day AS "date!",
                  s.is_active AS "is_active!", s.is_day_off AS "is_day_off!",
                  s.is_open AS "is_open!", s.start_time AS "start_time!",
                  s.end_time AS "end_time!", s.grace_minutes AS "grace_minutes!"
           FROM unnest($1::uuid[], $2::date[]) AS req(emp_id, day)
           CROSS JOIN LATERAL effective_employee_shift(req.emp_id, req.day) s"#,
        &employee_ids,
        &dates,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.employee_id,
                EffectiveDayRow {
                    date: r.date,
                    is_active: r.is_active,
                    is_day_off: r.is_day_off,
                    is_open: r.is_open,
                    start_time: r.start_time,
                    end_time: r.end_time,
                    grace_minutes: r.grace_minutes,
                },
            )
        })
        .collect())
}

pub async fn list_for_employees(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> AppResult<Vec<(Uuid, EmployeeScheduleRow)>> {
    if employee_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"SELECT ews.employee_id, ews.day_of_week, ews.effective_from, ews.is_active,
                  ews.is_day_off, ews.is_open, ews.start_time, ews.end_time,
                  ews.grace_minutes, ews.shift_template_id,
                  st.name AS "template_name?", ews.created_at
           FROM employee_work_schedules ews
           LEFT JOIN shift_templates st ON st.id = ews.shift_template_id
           WHERE ews.company_id = $1 AND ews.employee_id = ANY($2)
           ORDER BY ews.employee_id, ews.effective_from DESC, ews.day_of_week"#,
        company_id,
        employee_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.employee_id,
                EmployeeScheduleRow {
                    day_of_week: r.day_of_week,
                    effective_from: r.effective_from,
                    is_active: r.is_active,
                    is_day_off: r.is_day_off,
                    is_open: r.is_open,
                    start_time: r.start_time,
                    end_time: r.end_time,
                    grace_minutes: r.grace_minutes,
                    shift_template_id: r.shift_template_id,
                    template_name: r.template_name,
                    created_at: r.created_at,
                },
            )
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
    effective_from: Date,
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
    pub start_time: Time,
    pub end_time: Time,
    pub grace_minutes: i32,
    pub shift_template_id: Option<Uuid>,
}

pub async fn insert_row(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    effective_from: Date,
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
    work_date: Date,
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

pub async fn delete_versions_many(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_ids: &[Uuid],
    effective_from: Date,
) -> AppResult<u64> {
    if employee_ids.is_empty() {
        return Ok(0);
    }
    let result = sqlx::query!(
        "DELETE FROM employee_work_schedules
         WHERE company_id = $1 AND employee_id = ANY($2) AND effective_from = $3",
        company_id,
        employee_ids,
        effective_from,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn insert_rows_batch(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    effective_from: Date,
    created_by: Option<Uuid>,
    rows: &[(Uuid, NewScheduleRow)],
) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut employee_ids = Vec::with_capacity(rows.len());
    let mut days_of_week = Vec::with_capacity(rows.len());
    let mut start_times = Vec::with_capacity(rows.len());
    let mut end_times = Vec::with_capacity(rows.len());
    let mut grace_minutes = Vec::with_capacity(rows.len());
    let mut is_actives = Vec::with_capacity(rows.len());
    let mut is_day_offs = Vec::with_capacity(rows.len());
    let mut shift_template_ids = Vec::with_capacity(rows.len());
    let mut is_opens = Vec::with_capacity(rows.len());
    for (emp_id, row) in rows {
        employee_ids.push(*emp_id);
        days_of_week.push(row.day_of_week);
        start_times.push(row.start_time);
        end_times.push(row.end_time);
        grace_minutes.push(row.grace_minutes);
        is_actives.push(row.is_active);
        is_day_offs.push(row.is_day_off);
        shift_template_ids.push(row.shift_template_id);
        is_opens.push(row.is_open);
    }
    sqlx::query!(
        "INSERT INTO employee_work_schedules
             (employee_id, company_id, day_of_week, start_time, end_time, grace_minutes,
              is_active, is_day_off, shift_template_id, effective_from, created_by, is_open)
         SELECT t.employee_id, $1, t.day_of_week, t.start_time, t.end_time, t.grace_minutes,
                t.is_active, t.is_day_off, t.shift_template_id, $2, $3, t.is_open
         FROM UNNEST(
             $4::uuid[], $5::int2[], $6::time[], $7::time[], $8::int4[],
             $9::bool[], $10::bool[], $11::uuid[], $12::bool[]
         ) AS t(employee_id, day_of_week, start_time, end_time, grace_minutes,
                is_active, is_day_off, shift_template_id, is_open)",
        company_id,
        effective_from,
        created_by,
        &employee_ids,
        &days_of_week,
        &start_times,
        &end_times,
        &grace_minutes,
        &is_actives,
        &is_day_offs,
        &shift_template_ids as &[Option<Uuid>],
        &is_opens,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn upsert_dates_batch(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    actor: Uuid,
    rows: &[(Uuid, Date, NewScheduleRow)],
) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut off_emp_ids = Vec::new();
    let mut off_dates = Vec::new();

    let mut shift_emp_ids = Vec::new();
    let mut shift_dates = Vec::new();
    let mut is_actives = Vec::new();
    let mut is_opens = Vec::new();
    let mut start_times = Vec::new();
    let mut end_times = Vec::new();
    let mut grace_minutes = Vec::new();
    let mut shift_template_ids = Vec::new();

    for (emp_id, work_date, row) in rows {
        if row.is_day_off {
            off_emp_ids.push(*emp_id);
            off_dates.push(*work_date);
        } else {
            shift_emp_ids.push(*emp_id);
            shift_dates.push(*work_date);
            is_actives.push(row.is_active);
            is_opens.push(row.is_open);
            start_times.push(row.start_time);
            end_times.push(row.end_time);
            grace_minutes.push(row.grace_minutes);
            shift_template_ids.push(row.shift_template_id);
        }
    }

    if !off_emp_ids.is_empty() {
        super::shift_off_days::insert_pairs_batch(
            &mut *conn,
            company_id,
            &off_emp_ids,
            &off_dates,
            actor,
        )
        .await?;
    }
    if !shift_emp_ids.is_empty() {
        super::shift_off_days::delete_pairs_batch(
            &mut *conn,
            company_id,
            &shift_emp_ids,
            &shift_dates,
        )
        .await?;
        sqlx::query!(
            "INSERT INTO employee_dated_shifts
                 (company_id, employee_id, work_date, is_active, is_open, start_time, end_time,
                  grace_minutes, shift_template_id, created_by)
             SELECT $1, t.employee_id, t.work_date, t.is_active, t.is_open, t.start_time,
                    t.end_time, t.grace_minutes, t.shift_template_id, $2
             FROM UNNEST(
                 $3::uuid[], $4::date[], $5::bool[], $6::bool[],
                 $7::time[], $8::time[], $9::int4[], $10::uuid[]
             ) AS t(employee_id, work_date, is_active, is_open, start_time,
                    end_time, grace_minutes, shift_template_id)
             ON CONFLICT (employee_id, work_date) DO UPDATE
             SET is_active = EXCLUDED.is_active, is_open = EXCLUDED.is_open,
                 start_time = EXCLUDED.start_time, end_time = EXCLUDED.end_time,
                 grace_minutes = EXCLUDED.grace_minutes, shift_template_id = EXCLUDED.shift_template_id,
                 created_by = EXCLUDED.created_by",
            company_id,
            actor,
            &shift_emp_ids,
            &shift_dates,
            &is_actives,
            &is_opens,
            &start_times,
            &end_times,
            &grace_minutes,
            &shift_template_ids as &[Option<Uuid>],
        )
        .execute(conn)
        .await?;
    }
    Ok(())
}
