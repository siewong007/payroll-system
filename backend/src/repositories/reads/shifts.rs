//! Staff shift overview: each active employee's weekday row in force on a date.

use chrono::NaiveDate;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::shift::EmployeeShiftOverviewRow;

pub async fn overview_for_date(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    date: NaiveDate,
) -> AppResult<Vec<EmployeeShiftOverviewRow>> {
    let rows = sqlx::query_as!(
        EmployeeShiftOverviewRow,
        r#"SELECT e.id AS employee_id, e.full_name, e.employee_number, e.department,
                  cur.is_active AS "row_is_active?", cur.is_day_off AS "row_is_day_off?",
                  cur.is_open AS "row_is_open?", cur.start_time AS "row_start_time?", cur.end_time AS "row_end_time?",
                  cur.grace_minutes AS "row_grace_minutes?", cur.template_name AS "row_template_name?",
                  EXISTS (
                      SELECT 1 FROM employee_shift_off_days offday
                      WHERE offday.employee_id = e.id AND offday.work_date = $2
                  ) AS "off_once!",
                  (SELECT MAX(v.effective_from) FROM employee_work_schedules v
                    WHERE v.employee_id = e.id AND v.effective_from <= $2) AS current_effective_from,
                  (SELECT MIN(v.effective_from) FROM employee_work_schedules v
                    WHERE v.employee_id = e.id AND v.effective_from > $2) AS next_effective_from
           FROM employees e
           LEFT JOIN LATERAL (
               SELECT ews.is_active, ews.is_day_off, ews.is_open, ews.start_time, ews.end_time,
                      ews.grace_minutes, st.name AS template_name
               FROM employee_work_schedules ews
               LEFT JOIN shift_templates st ON st.id = ews.shift_template_id
               WHERE ews.employee_id = e.id
                 AND ews.day_of_week = EXTRACT(DOW FROM $2::date)::int2
                 AND ews.effective_from <= $2
               ORDER BY ews.effective_from DESC
               LIMIT 1
           ) cur ON TRUE
           WHERE e.company_id = $1
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND (e.date_resigned IS NULL OR e.date_resigned >= $2)
           ORDER BY e.full_name, e.employee_number"#,
        company_id,
        date,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}
