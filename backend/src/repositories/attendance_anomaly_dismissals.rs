//! Data access for `attendance_anomaly_dismissals` (carpool / benign pair allowlisting).

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::attendance::AttendanceAnomalyDismissal;

pub async fn list_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<Vec<AttendanceAnomalyDismissal>> {
    let rows = sqlx::query_as!(
        AttendanceAnomalyDismissal,
        r#"SELECT d.id, d.company_id, d.employee_a_id, d.employee_b_id,
               ea.full_name AS "employee_a_name?", ea.employee_number AS "employee_a_number?",
               eb.full_name AS "employee_b_name?", eb.employee_number AS "employee_b_number?",
               d.reason, d.dismissed_by, d.dismissed_at, d.expires_at
           FROM attendance_anomaly_dismissals d
           JOIN employees ea ON ea.id = d.employee_a_id
           JOIN employees eb ON eb.id = d.employee_b_id
           WHERE d.company_id = $1 AND d.expires_at > NOW()
           ORDER BY d.dismissed_at DESC"#,
        company_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn upsert(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_a_id: Uuid,
    employee_b_id: Uuid,
    reason: &str,
    dismissed_by: Uuid,
    valid_days: i32,
) -> AppResult<AttendanceAnomalyDismissal> {
    let row = sqlx::query_as!(
        AttendanceAnomalyDismissal,
        r#"WITH ins AS (
               INSERT INTO attendance_anomaly_dismissals
                   (company_id, employee_a_id, employee_b_id, reason, dismissed_by, dismissed_at, expires_at)
               VALUES (
                   $1, $2, $3, $4, $5, NOW(),
                   NOW() + make_interval(days => $6)
               )
               ON CONFLICT (company_id, employee_a_id, employee_b_id) DO UPDATE
               SET reason = EXCLUDED.reason,
                   dismissed_by = EXCLUDED.dismissed_by,
                   dismissed_at = NOW(),
                   expires_at = EXCLUDED.expires_at
               RETURNING id, company_id, employee_a_id, employee_b_id, reason, dismissed_by, dismissed_at, expires_at
           )
           SELECT ins.id AS "id!", ins.company_id AS "company_id!",
               ins.employee_a_id AS "employee_a_id!", ins.employee_b_id AS "employee_b_id!",
               ea.full_name AS "employee_a_name?", ea.employee_number AS "employee_a_number?",
               eb.full_name AS "employee_b_name?", eb.employee_number AS "employee_b_number?",
               ins.reason AS "reason!", ins.dismissed_by AS "dismissed_by!",
               ins.dismissed_at AS "dismissed_at!", ins.expires_at AS "expires_at!"
           FROM ins
           JOIN employees ea ON ea.id = ins.employee_a_id
           JOIN employees eb ON eb.id = ins.employee_b_id"#,
        company_id,
        employee_a_id,
        employee_b_id,
        reason,
        dismissed_by,
        valid_days,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn delete(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
) -> AppResult<u64> {
    let res = sqlx::query!(
        "DELETE FROM attendance_anomaly_dismissals WHERE id = $1 AND company_id = $2",
        id,
        company_id,
    )
    .execute(executor)
    .await?;
    Ok(res.rows_affected())
}
