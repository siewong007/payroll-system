//! Staff shift overview: each active employee's weekday row in force on a date.

use sqlx::{Executor, Postgres};
use time::Date;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::{EmployeeMonthlyOtRow, EmployeeShiftOverviewRow, EmployeeShiftRangeRow};

pub async fn overview_for_date(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    date: Date,
    hide_archived: bool,
) -> AppResult<Vec<EmployeeShiftOverviewRow>> {
    let rows = sqlx::query_as!(
        EmployeeShiftOverviewRow,
        r#"SELECT e.id AS employee_id, e.full_name, e.employee_number, e.department,
                  cur.is_active AS "row_is_active?", cur.is_day_off AS "row_is_day_off?",
                  cur.is_open AS "row_is_open?", cur.start_time AS "row_start_time?", cur.end_time AS "row_end_time?",
                  cur.grace_minutes AS "row_grace_minutes?", st.name AS "row_template_name?",
                  cur.shift_template_id AS "row_template_id?",
                  COALESCE(cur.off_once, FALSE) AS "off_once!",
                  COALESCE(cur.has_date_override, FALSE) AS "has_date_override!",
                  (SELECT MAX(v.effective_from) FROM employee_work_schedules v
                    WHERE v.employee_id = e.id AND v.effective_from <= $2) AS current_effective_from,
                  (SELECT MIN(v.effective_from) FROM employee_work_schedules v
                    WHERE v.employee_id = e.id AND v.effective_from > $2) AS next_effective_from
           FROM employees e
           LEFT JOIN LATERAL effective_employee_shift(e.id, $2) cur ON TRUE
           LEFT JOIN shift_templates st ON st.id = cur.shift_template_id
           WHERE e.company_id = $1
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND ($3::bool IS NOT TRUE OR e.archived_at IS NULL)
             AND (e.date_resigned IS NULL OR e.date_resigned >= $2)
           ORDER BY e.full_name, e.employee_number"#,
        company_id,
        date,
        hide_archived,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn overview_for_date_range(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    start_date: Date,
    end_date: Date,
    employee_id: Option<Uuid>,
    hide_archived: bool,
) -> AppResult<Vec<EmployeeShiftRangeRow>> {
    let rows = sqlx::query_as!(
        EmployeeShiftRangeRow,
        r#"SELECT e.id AS employee_id, e.full_name, e.employee_number, e.department,
                  d.dt::date AS "work_date!",
                  cur.is_active AS "row_is_active?", cur.is_day_off AS "row_is_day_off?",
                  cur.is_open AS "row_is_open?", cur.start_time AS "row_start_time?", cur.end_time AS "row_end_time?",
                  cur.grace_minutes AS "row_grace_minutes?", st.name AS "row_template_name?",
                  st.unpaid_break_minutes AS "row_template_unpaid_break_minutes?",
                  cur.shift_template_id AS "row_template_id?",
                  COALESCE(cur.off_once, FALSE) AS "off_once!",
                  COALESCE(cur.has_date_override, FALSE) AS "has_date_override!",
                  (SELECT MAX(v.effective_from) FROM employee_work_schedules v
                    WHERE v.employee_id = e.id AND v.effective_from <= d.dt::date) AS "current_effective_from?",
                  (SELECT MIN(v.effective_from) FROM employee_work_schedules v
                    WHERE v.employee_id = e.id AND v.effective_from > d.dt::date) AS "next_effective_from?",
                  lt.name AS "leave_type_name?",
                  lr.status AS "leave_status?"
           FROM employees e
           CROSS JOIN generate_series($2::date::timestamp, $3::date::timestamp, INTERVAL '1 day') AS d(dt)
           LEFT JOIN LATERAL effective_employee_shift(e.id, d.dt::date) cur ON TRUE
           LEFT JOIN shift_templates st ON st.id = cur.shift_template_id
           LEFT JOIN LATERAL (
               SELECT req.status, req.leave_type_id
               FROM leave_requests req
               WHERE req.employee_id = e.id
                 AND req.company_id = e.company_id
                 AND req.status IN ('approved', 'pending')
                 AND d.dt::date BETWEEN req.start_date AND req.end_date
               ORDER BY CASE WHEN req.status = 'approved' THEN 0 ELSE 1 END, req.created_at DESC
               LIMIT 1
           ) lr ON TRUE
           LEFT JOIN leave_types lt ON lt.id = lr.leave_type_id
           WHERE e.company_id = $1
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND ($4::uuid IS NULL OR e.id = $4)
             AND ($5::bool IS NOT TRUE OR e.archived_at IS NULL)
             AND (e.date_resigned IS NULL OR e.date_resigned >= $2::date)
           ORDER BY e.full_name, e.employee_number, d.dt"#,
        company_id,
        start_date,
        end_date,
        employee_id,
        hide_archived,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn monthly_ot_minutes_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    tz: &str,
    month_start: Date,
    next_month_start: Date,
) -> AppResult<Vec<EmployeeMonthlyOtRow>> {
    let rows = sqlx::query_as!(
        EmployeeMonthlyOtRow,
        r#"SELECT ar.employee_id AS "employee_id!",
                  COALESCE(SUM(ROUND(ar.overtime_hours * 60)), 0)::bigint AS "ot_minutes!"
           FROM attendance_records ar
           WHERE ar.company_id = $1
             AND ar.overtime_hours > 0
             AND ar.check_in_at >= ($2::date::timestamp AT TIME ZONE $4)
             AND ar.check_in_at < ($3::date::timestamp AT TIME ZONE $4)
           GROUP BY ar.employee_id"#,
        company_id,
        month_start,
        next_month_start,
        tz,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
