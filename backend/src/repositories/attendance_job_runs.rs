//! Per-company run log for the attendance background jobs (auto-absent and
//! the stale check-in closer): when each ran, for which company and date, and
//! how many rows it changed.

use sqlx::{Executor, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::core::error::AppResult;

pub const JOB_AUTO_ABSENT: &str = "auto_absent";
pub const JOB_AUTO_ABSENT_LATE_SHIFT: &str = "auto_absent_late_shift";
pub const JOB_AUTO_CLOSE_STALE: &str = "auto_close_stale";

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    job: &str,
    company_id: Option<Uuid>,
    target_date: Option<Date>,
    started_at: OffsetDateTime,
    affected: i64,
    succeeded: bool,
    error: Option<&str>,
) -> AppResult<()> {
    let affected = i32::try_from(affected.max(0)).unwrap_or(i32::MAX);
    let error: Option<String> = error.map(|e| e.chars().take(500).collect());
    sqlx::query!(
        r#"INSERT INTO attendance_job_runs
           (job, company_id, target_date, started_at, finished_at, affected, succeeded, error)
           VALUES ($1, $2, $3, $4, GREATEST($4, NOW()), $5, $6, $7)"#,
        job,
        company_id,
        target_date,
        started_at,
        affected,
        succeeded,
        error,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Drop run-log rows older than `retain_days`.
pub async fn purge_older_than_days(
    executor: impl Executor<'_, Database = Postgres>,
    retain_days: i32,
) -> AppResult<u64> {
    let result = sqlx::query!(
        "DELETE FROM attendance_job_runs WHERE started_at < NOW() - make_interval(days => $1)",
        retain_days,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}
