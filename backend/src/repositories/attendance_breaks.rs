//! Data access for `attendance_breaks` (mid-shift break punch tracking).

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::attendance::AttendanceBreak;

pub async fn find_open_record_in_24h(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        r#"SELECT id FROM attendance_records
           WHERE employee_id = $1
             AND company_id = $2
             AND check_out_at IS NULL
             AND check_in_at > NOW() - INTERVAL '24 hours'
             AND check_in_at <= NOW()
           ORDER BY check_in_at DESC
           LIMIT 1"#,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(id)
}

pub async fn lock_open_record_in_24h(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        r#"SELECT id FROM attendance_records
           WHERE employee_id = $1
             AND company_id = $2
             AND check_out_at IS NULL
             AND check_in_at > NOW() - INTERVAL '24 hours'
             AND check_in_at <= NOW()
           ORDER BY check_in_at DESC
           LIMIT 1
           FOR UPDATE"#,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(id)
}

pub async fn find_open_break_for_record(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    attendance_record_id: Uuid,
) -> AppResult<Option<AttendanceBreak>> {
    let row = sqlx::query_as!(
        AttendanceBreak,
        r#"SELECT id, company_id, attendance_record_id, employee_id,
               started_at, ended_at, break_type, notes, created_at
           FROM attendance_breaks
           WHERE company_id = $1 AND attendance_record_id = $2 AND ended_at IS NULL
           LIMIT 1"#,
        company_id,
        attendance_record_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

pub async fn list_for_record(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    attendance_record_id: Uuid,
) -> AppResult<Vec<AttendanceBreak>> {
    let rows = sqlx::query_as!(
        AttendanceBreak,
        r#"SELECT id, company_id, attendance_record_id, employee_id,
               started_at, ended_at, break_type, notes, created_at
           FROM attendance_breaks
           WHERE company_id = $1 AND attendance_record_id = $2
           ORDER BY started_at ASC"#,
        company_id,
        attendance_record_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows)
}

pub async fn insert_open(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    attendance_record_id: Uuid,
    employee_id: Uuid,
    break_type: &str,
    notes: Option<&str>,
) -> AppResult<AttendanceBreak> {
    let row = sqlx::query_as!(
        AttendanceBreak,
        r#"INSERT INTO attendance_breaks
               (company_id, attendance_record_id, employee_id, break_type, notes)
           VALUES ($1, $2, $3, $4, $5)
           RETURNING id, company_id, attendance_record_id, employee_id,
               started_at, ended_at, break_type, notes, created_at"#,
        company_id,
        attendance_record_id,
        employee_id,
        break_type,
        notes,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

pub async fn lock_open_record_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        r#"SELECT id FROM attendance_records
           WHERE employee_id = $1
             AND company_id = $2
             AND check_out_at IS NULL
           ORDER BY check_in_at DESC
           LIMIT 1
           FOR UPDATE"#,
        employee_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(id)
}

pub async fn close_open_for_employee(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
) -> AppResult<Option<AttendanceBreak>> {
    let row = sqlx::query_as!(
        AttendanceBreak,
        r#"UPDATE attendance_breaks ab
           SET ended_at = NOW()
           WHERE ab.company_id = $1
             AND ab.employee_id = $2
             AND ab.ended_at IS NULL
             AND EXISTS (
                 SELECT 1 FROM attendance_records ar
                 WHERE ar.id = ab.attendance_record_id
                   AND ar.company_id = $1
                   AND ar.check_out_at IS NULL
             )
           RETURNING ab.id, ab.company_id, ab.attendance_record_id, ab.employee_id,
               ab.started_at, ab.ended_at, ab.break_type, ab.notes, ab.created_at"#,
        company_id,
        employee_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}
