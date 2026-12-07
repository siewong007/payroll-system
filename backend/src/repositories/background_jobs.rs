//! Data access for the `background_jobs` table — the durable record behind
//! work that runs detached from its submitting request.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::background_job::BackgroundJob;

/// Enqueue a job. The `background_jobs_one_active_payroll_run` partial unique
/// index makes a duplicate payroll-run submission fail here as a constraint —
/// the service maps it to Conflict.
pub async fn insert(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    job_type: &str,
    payload: serde_json::Value,
    created_by: Uuid,
) -> AppResult<BackgroundJob> {
    insert_with_target(
        executor, id, company_id, None, job_type, payload, created_by,
    )
    .await
}

/// Enqueue a job with an explicit `target_company_id` (used for cross-tenant
/// backup imports so INV-29 serializes by the target company).
pub async fn insert_with_target(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    company_id: Uuid,
    target_company_id: Option<Uuid>,
    job_type: &str,
    payload: serde_json::Value,
    created_by: Uuid,
) -> AppResult<BackgroundJob> {
    let row = sqlx::query_as!(
        BackgroundJob,
        r#"INSERT INTO background_jobs (id, company_id, target_company_id, job_type, payload, created_by)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, company_id, job_type, status, payload, progress_done,
                  progress_total, result, error, created_by, created_at,
                  started_at, finished_at"#,
        id,
        company_id,
        target_company_id,
        job_type,
        payload,
        created_by,
    )
    .fetch_one(executor)
    .await?;
    Ok(row)
}

/// Read one job, scoped to the caller's company. Absence maps to NotFound in
/// the service — never a bare row leak across tenants.
pub async fn get(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    id: Uuid,
) -> AppResult<Option<BackgroundJob>> {
    let row = sqlx::query_as!(
        BackgroundJob,
        r#"SELECT id, company_id, job_type, status, payload, progress_done,
                  progress_total, result, error, created_by, created_at,
                  started_at, finished_at
        FROM background_jobs
        WHERE id = $1 AND company_id = $2"#,
        id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row)
}

/// Flip `pending` → `running`, increment the monotonic `lease_epoch`, and acquire a timed lease.
/// Returns `Some(lease_epoch)` on claim, or `None` if another executor already claimed the row.
pub async fn mark_running_fenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_seconds: i32,
) -> AppResult<Option<i64>> {
    let epoch = sqlx::query_scalar!(
        r#"UPDATE background_jobs
        SET status = 'running',
            started_at = now(),
            worker_id = $2,
            lease_epoch = lease_epoch + 1,
            lease_expires_at = now() + make_interval(secs => $3)
        WHERE id = $1 AND status = 'pending'
        RETURNING lease_epoch"#,
        id,
        worker_id,
        lease_seconds as f64,
    )
    .fetch_optional(executor)
    .await?;
    Ok(epoch)
}

/// Flip `pending` → `running` and acquire a timed lease. Returns false when
/// another executor already claimed the row.
pub async fn mark_running(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_seconds: i32,
) -> AppResult<bool> {
    Ok(mark_running_fenced(executor, id, worker_id, lease_seconds)
        .await?
        .is_some())
}

/// Extend an active worker lease while `execute()` is still running, fenced by `lease_epoch`.
pub async fn renew_lease_fenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_epoch: i64,
    lease_seconds: i32,
) -> AppResult<bool> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET lease_expires_at = now() + make_interval(secs => $4)
        WHERE id = $1 AND status = 'running' AND worker_id = $2 AND lease_epoch = $3"#,
        id,
        worker_id,
        lease_epoch,
        lease_seconds as f64,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Extend an active worker lease while `execute()` is still running.
#[allow(dead_code)]
pub async fn renew_lease(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_seconds: i32,
) -> AppResult<bool> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET lease_expires_at = now() + make_interval(secs => $3)
        WHERE id = $1 AND status = 'running' AND worker_id = $2"#,
        id,
        worker_id,
        lease_seconds as f64,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Lock and verify inside a domain write transaction that this worker still owns
/// an unexpired lease at `lease_epoch` before committing domain mutations.
pub async fn verify_lease_locked(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_epoch: i64,
) -> AppResult<bool> {
    let found = sqlx::query_scalar!(
        r#"SELECT id FROM background_jobs
        WHERE id = $1
          AND status = 'running'
          AND worker_id = $2
          AND lease_epoch = $3
          AND lease_expires_at > NOW()
        FOR UPDATE"#,
        id,
        worker_id,
        lease_epoch,
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// Progress heartbeat from the executor, fenced by `status = 'running' AND worker_id AND lease_epoch`.
pub async fn set_progress_fenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_epoch: i64,
    done: i32,
    total: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE background_jobs
        SET progress_done = $2, progress_total = $3
        WHERE id = $1 AND status = 'running' AND worker_id = $4 AND lease_epoch = $5"#,
        id,
        done,
        total,
        worker_id,
        lease_epoch,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Progress heartbeat from the executor.
#[allow(dead_code)]
pub async fn set_progress(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    done: i32,
    total: i32,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE background_jobs
        SET progress_done = $2, progress_total = $3
        WHERE id = $1 AND status = 'running'"#,
        id,
        done,
        total,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Terminal success write fenced by `status = 'running' AND worker_id = $3 AND lease_epoch = $4`
/// so a stale executor whose lease was reaped can never overwrite a recovered/failed row.
pub async fn succeed_fenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_epoch: i64,
    result: serde_json::Value,
) -> AppResult<bool> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'succeeded', result = $2, finished_at = now(), lease_expires_at = NULL
        WHERE id = $1 AND status = 'running' AND worker_id = $3 AND lease_epoch = $4"#,
        id,
        result,
        worker_id,
        lease_epoch,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Terminal success write fenced by `status = 'running' AND worker_id = $3`.
#[allow(dead_code)]
pub async fn succeed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    result: serde_json::Value,
) -> AppResult<bool> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'succeeded', result = $2, finished_at = now(), lease_expires_at = NULL
        WHERE id = $1 AND status = 'running' AND worker_id = $3"#,
        id,
        result,
        worker_id,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Terminal failure write fenced by `status = 'running' AND worker_id = $3 AND lease_epoch = $4`.
pub async fn fail_fenced(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    lease_epoch: i64,
    error: &str,
) -> AppResult<bool> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'failed', error = $2, finished_at = now(), lease_expires_at = NULL
        WHERE id = $1 AND status = 'running' AND worker_id = $3 AND lease_epoch = $4"#,
        id,
        error,
        worker_id,
        lease_epoch,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Terminal failure write fenced by `status = 'running' AND worker_id = $3`.
#[allow(dead_code)]
pub async fn fail(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    worker_id: &str,
    error: &str,
) -> AppResult<bool> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'failed', error = $2, finished_at = now(), lease_expires_at = NULL
        WHERE id = $1 AND status = 'running' AND worker_id = $3"#,
        id,
        error,
        worker_id,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Pre-claim failure write when semaphore/claim fails before `mark_running`.
pub async fn fail_unclaimed(
    executor: impl Executor<'_, Database = Postgres>,
    id: Uuid,
    error: &str,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'failed', error = $2, finished_at = now(), lease_expires_at = NULL
        WHERE id = $1 AND status = 'pending'"#,
        id,
        error,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Active job count for a company — the submit-time throttle that stops a
/// rate-limit burst from stacking unbounded detached tasks on one tenant.
pub async fn count_active_for_company(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM background_jobs
        WHERE company_id = $1 AND status IN ('pending', 'running')"#,
        company_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Startup recovery: fail legacy/expired jobs without disrupting live leased
/// workers running during a rolling deploy.
pub async fn fail_stale(executor: impl Executor<'_, Database = Postgres>) -> AppResult<u64> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'failed',
            error = 'The server restarted before this job finished.',
            finished_at = now(),
            lease_expires_at = NULL
        WHERE (status = 'running' AND (lease_expires_at IS NULL OR lease_expires_at < NOW()))
           OR (status = 'pending' AND created_at < NOW() - INTERVAL '15 minutes')"#,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Periodic lease reaper: fail running jobs whose worker lease expired or
/// pending jobs stuck longer than 15 minutes.
pub async fn fail_expired_leases(
    executor: impl Executor<'_, Database = Postgres>,
) -> AppResult<u64> {
    let done = sqlx::query!(
        r#"UPDATE background_jobs
        SET status = 'failed',
            error = 'The background job lease expired before it finished.',
            finished_at = now(),
            lease_expires_at = NULL
        WHERE (status = 'running' AND lease_expires_at IS NOT NULL AND lease_expires_at < NOW())
           OR (status = 'pending' AND created_at < NOW() - INTERVAL '15 minutes')"#,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Purge terminal (`succeeded` or `failed`) background jobs older than `retain_days`.
pub async fn delete_finished_older_than_days(
    executor: impl Executor<'_, Database = Postgres>,
    retain_days: i32,
) -> AppResult<u64> {
    let done = sqlx::query!(
        r#"DELETE FROM background_jobs
           WHERE status IN ('succeeded', 'failed')
             AND COALESCE(finished_at, created_at) < NOW() - ($1::int * INTERVAL '1 day')"#,
        retain_days,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}
