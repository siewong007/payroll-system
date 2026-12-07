//! Detached execution for work too long for a request.
//!
//! A submission writes a `background_jobs` row and returns it at once (202);
//! a spawned task then does the work and records status, progress and result
//! back on the row for the client to poll. The row — not the task — is the
//! source of truth, so a restart can fail every stale `pending`/`running` job
//! at boot instead of leaving it indeterminate.
//!
//! The executor being in-process is deliberate: the heavy units (payroll run,
//! employee import) are already one transaction each, so there is no queue
//! semantics to preserve across a crash. If execution ever moves out of this
//! binary, this module is the seam — `submit_*` becomes a gRPC call and the
//! progress writer below becomes the stream event.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

use sqlx::PgPool;
use time::Date;
use tracing::{error, warn};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::models::background_job::{BackgroundJob, job_type};
use crate::models::backup::CompanyBackup;
use crate::models::employee_import::ImportConfirmRequest;
use crate::models::payroll::ProcessPayrollRequest;
use crate::repositories::{background_jobs, companies};
use crate::services::audit_service::AuditRequestMeta;
use crate::services::{backup_service, employee_import_service, payroll_engine};

/// In-flight jobs one company may stack. The route rate limiter caps
/// submissions per session; this caps them per tenant, because each running
/// job holds a pool connection (and during a payroll run, an open write
/// transaction) for its whole duration.
const MAX_ACTIVE_PER_COMPANY: i64 = 4;
const MAX_CONCURRENT_JOBS: usize = 3;
const LEASE_TTL_SECS: i32 = 90;
const LEASE_RENEW_INTERVAL_SECS: u64 = 30;

static WORKER_ID: OnceLock<String> = OnceLock::new();

pub fn worker_id() -> &'static str {
    WORKER_ID
        .get_or_init(|| format!("pid-{}-{}", std::process::id(), Uuid::now_v7()))
        .as_str()
}

static JOB_SEMAPHORE: tokio::sync::Semaphore =
    tokio::sync::Semaphore::const_new(MAX_CONCURRENT_JOBS);

static IN_FLIGHT_JOBS: AtomicUsize = AtomicUsize::new(0);

struct InFlightJobGuard;

impl InFlightJobGuard {
    fn acquire() -> Self {
        IN_FLIGHT_JOBS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for InFlightJobGuard {
    fn drop(&mut self) {
        IN_FLIGHT_JOBS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Wait up to `timeout` for any in-flight detached background job tasks to
/// finish committing/failing before closing the DB pool on shutdown.
pub async fn wait_for_in_flight(timeout: std::time::Duration) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if IN_FLIGHT_JOBS.load(Ordering::SeqCst) == 0 {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            let remaining = IN_FLIGHT_JOBS.load(Ordering::SeqCst);
            warn!(
                remaining,
                "timed out waiting for in-flight background jobs before pool shutdown"
            );
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// Throttled `progress_done`/`progress_total` writer that a long-running
/// executor ticks through.
///
/// Writes go through the pool, deliberately NOT through the job's own
/// transaction: a rolled-back payroll run must not take its progress record
/// down with it, and a polled read has to see movement before commit.
/// Progress is best-effort — a missed update only means a stale poll.
#[derive(Debug, Clone, Copy)]
pub struct LeaseFence {
    pub job_id: Uuid,
    pub worker_id: &'static str,
    pub lease_epoch: i64,
}

impl LeaseFence {
    pub async fn verify_in_tx(self, conn: &mut sqlx::PgConnection) -> AppResult<()> {
        if !background_jobs::verify_lease_locked(
            &mut *conn,
            self.job_id,
            self.worker_id,
            self.lease_epoch,
        )
        .await?
        {
            return Err(AppError::Conflict(
                "Background job lease expired or was reclaimed before commit".into(),
            ));
        }
        Ok(())
    }
}

pub struct JobProgress {
    pool: PgPool,
    job_id: Uuid,
    worker_id: &'static str,
    lease_epoch: i64,
    /// Update granularity: ~5% of the total once it is known.
    step: AtomicI32,
    total: AtomicI32,
    last_written: AtomicI32,
}

impl JobProgress {
    pub fn new(pool: PgPool, fence: LeaseFence) -> Self {
        Self {
            pool,
            job_id: fence.job_id,
            worker_id: fence.worker_id,
            lease_epoch: fence.lease_epoch,
            step: AtomicI32::new(1),
            total: AtomicI32::new(0),
            last_written: AtomicI32::new(0),
        }
    }

    /// Declare the denominator — or extend it, for multi-phase jobs like the
    /// import (insert phase, then provisioning phase). Bounds connection
    /// acquisition to 250ms so a saturated pool never stalls an open write
    /// transaction waiting on progress.
    pub async fn set_total(&self, total: i32) {
        self.total.store(total, Ordering::Relaxed);
        self.step.store((total / 20).max(1), Ordering::Relaxed);
        if let Ok(Ok(mut conn)) =
            tokio::time::timeout(std::time::Duration::from_millis(250), self.pool.acquire()).await
        {
            let _ = background_jobs::set_progress_fenced(
                &mut *conn,
                self.job_id,
                self.worker_id,
                self.lease_epoch,
                self.last_written.load(Ordering::Relaxed),
                total,
            )
            .await;
        }
    }

    /// Record `done` units. Writes at most once per `step` (and always at the
    /// total), so progress costs ~20 UPDATEs over a whole job, not one per
    /// unit of work. Bounds connection acquisition to 250ms so best-effort
    /// progress never stalls a write transaction behind pool saturation, and only
    /// advances `last_written` after the write succeeds.
    pub async fn tick(&self, done: i32) {
        let total = self.total.load(Ordering::Relaxed);
        let step = self.step.load(Ordering::Relaxed).max(1);
        let prev = self.last_written.load(Ordering::Relaxed);
        if (done >= total || done - prev >= step)
            && let Ok(Ok(mut conn)) =
                tokio::time::timeout(std::time::Duration::from_millis(250), self.pool.acquire())
                    .await
            && background_jobs::set_progress_fenced(
                &mut *conn,
                self.job_id,
                self.worker_id,
                self.lease_epoch,
                done,
                total,
            )
            .await
            .is_ok()
        {
            self.last_written.store(done, Ordering::Relaxed);
        }
    }
}

/// Enqueue + spawn. Shared by every submit path: insert is the dedup point
/// (the payroll partial unique index lands here), spawn is the executor.
async fn enqueue(
    pool: &PgPool,
    company_id: Uuid,
    target_company_id: Option<Uuid>,
    job_type_str: &str,
    payload: serde_json::Value,
    created_by: Uuid,
) -> AppResult<BackgroundJob> {
    let mut tx = pool.begin().await?;
    if companies::lock_for_update(&mut *tx, company_id)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("Company not found".into()));
    }
    if background_jobs::count_active_for_company(&mut *tx, company_id).await?
        >= MAX_ACTIVE_PER_COMPANY
    {
        return Err(AppError::Conflict(
            "Too many background jobs are already running for this company. Wait for one to finish."
                .into(),
        ));
    }
    let job = match background_jobs::insert_with_target(
        &mut *tx,
        Uuid::now_v7(),
        company_id,
        target_company_id,
        job_type_str,
        payload,
        created_by,
    )
    .await
    {
        Ok(job) => job,
        Err(AppError::Database(sqlx::Error::Database(ref db_err)))
            if db_err.code().as_deref() == Some("23505") =>
        {
            return Err(AppError::Conflict(
                "An identical background job is already queued or running for this company.".into(),
            ));
        }
        Err(err) => return Err(err),
    };
    tx.commit().await?;
    Ok(job)
}

/// The executor lifecycle every job shares: claim (`pending` → `running`),
/// run, then one terminal write. A `mark_running_fenced` miss means another executor
/// took the row — the duplicate task drops its work rather than double-run.
///
/// The work future runs in its own `tokio::spawn` so any panic is caught at
/// the `JoinHandle` boundary and transitions the row to `failed` instead of
/// leaving it wedged in `running` until restart.
async fn execute<MakeWork, Fut>(pool: PgPool, job_id: Uuid, make_work: MakeWork)
where
    MakeWork: FnOnce(LeaseFence) -> Fut,
    Fut: std::future::Future<Output = AppResult<serde_json::Value>> + Send + 'static,
{
    let Ok(_permit) = JOB_SEMAPHORE.acquire().await else {
        let _ = background_jobs::fail_unclaimed(&pool, job_id, "Internal server error").await;
        return;
    };

    let wid = worker_id();
    let mut marked = None;
    for attempt in 0..3 {
        match background_jobs::mark_running_fenced(&pool, job_id, wid, LEASE_TTL_SECS).await {
            Ok(v) => {
                marked = Some(Ok(v));
                break;
            }
            Err(e) => {
                marked = Some(Err(e));
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * (attempt + 1))).await;
                }
            }
        }
    }

    let lease_epoch = match marked.expect("at least one attempt") {
        Ok(Some(epoch)) => epoch,
        Ok(None) => {
            warn!(%job_id, "job already claimed; dropping duplicate executor");
            return;
        }
        Err(e) => {
            error!(%job_id, error = %e, "could not mark background job running");
            let _ = background_jobs::fail_unclaimed(&pool, job_id, "Internal server error").await;
            return;
        }
    };

    let fence = LeaseFence {
        job_id,
        worker_id: wid,
        lease_epoch,
    };

    let (lease_lost_tx, mut lease_lost_rx) = tokio::sync::watch::channel(false);
    let renew_pool = pool.clone();
    let renew_handle = tokio::spawn(async move {
        let mut interval =
            tokio::time::interval(std::time::Duration::from_secs(LEASE_RENEW_INTERVAL_SECS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval.tick().await;
        let mut last_ok = tokio::time::Instant::now();
        loop {
            interval.tick().await;
            match background_jobs::renew_lease_fenced(
                &renew_pool,
                job_id,
                wid,
                lease_epoch,
                LEASE_TTL_SECS,
            )
            .await
            {
                Ok(true) => {
                    last_ok = tokio::time::Instant::now();
                }
                Ok(false) => {
                    warn!(%job_id, lease_epoch, "background job lease lost; cancelling execution");
                    let _ = lease_lost_tx.send(true);
                    break;
                }
                Err(err) => {
                    warn!(%job_id, lease_epoch, error = %err, "background job lease renewal error");
                    if last_ok.elapsed() >= std::time::Duration::from_secs(LEASE_TTL_SECS as u64) {
                        warn!(%job_id, lease_epoch, "background job lease TTL elapsed without renewal; cancelling execution");
                        let _ = lease_lost_tx.send(true);
                        break;
                    }
                }
            }
        }
    });

    let mut work_handle = tokio::spawn(make_work(fence));
    let work_outcome = tokio::select! {
        res = &mut work_handle => Some(res),
        _ = lease_lost_rx.wait_for(|&lost| lost) => {
            work_handle.abort();
            None
        }
    };
    renew_handle.abort();

    let Some(work_outcome) = work_outcome else {
        warn!(%job_id, lease_epoch, "dropped background job completion after lease loss");
        return;
    };

    match work_outcome {
        Ok(Ok(result)) => {
            let mut last_err = None;
            for attempt in 0..3 {
                match background_jobs::succeed_fenced(
                    &pool,
                    job_id,
                    wid,
                    lease_epoch,
                    result.clone(),
                )
                .await
                {
                    Ok(true) => {
                        last_err = None;
                        break;
                    }
                    Ok(false) => {
                        warn!(%job_id, lease_epoch, "background job succeed skipped: lease no longer owned");
                        last_err = None;
                        break;
                    }
                    Err(e) => {
                        last_err = Some(e);
                        if attempt < 2 {
                            tokio::time::sleep(std::time::Duration::from_millis(
                                50 * (attempt + 1),
                            ))
                            .await;
                        }
                    }
                }
            }
            if let Some(e) = last_err {
                error!(%job_id, error = %e, "job finished but its result was not recorded");
            }
        }
        Ok(Err(e)) => {
            // `client_response` is the sanitized text — the same string the
            // synchronous endpoint would have returned, so the polled error
            // carries no internals a raw `to_string` might.
            let (_, message) = e.client_response();
            warn!(%job_id, error = %e, "background job failed");
            for attempt in 0..3 {
                match background_jobs::fail_fenced(&pool, job_id, wid, lease_epoch, &message).await
                {
                    Ok(_) => break,
                    Err(write_err) => {
                        if attempt == 2 {
                            error!(%job_id, error = %write_err, "job failure was not recorded");
                        } else {
                            tokio::time::sleep(std::time::Duration::from_millis(
                                50 * (attempt + 1),
                            ))
                            .await;
                        }
                    }
                }
            }
        }
        Err(join_err) => {
            error!(%job_id, error = %join_err, "background job task panicked or was aborted");
            for attempt in 0..3 {
                match background_jobs::fail_fenced(
                    &pool,
                    job_id,
                    wid,
                    lease_epoch,
                    "Internal server error",
                )
                .await
                {
                    Ok(_) => break,
                    Err(write_err) => {
                        if attempt == 2 {
                            error!(%job_id, error = %write_err, "job panic failure was not recorded");
                        } else {
                            tokio::time::sleep(std::time::Duration::from_millis(
                                50 * (attempt + 1),
                            ))
                            .await;
                        }
                    }
                }
            }
        }
    }
}

/// Submit a payroll run for detached processing.
///
/// The engine call itself is unchanged — still one transaction, still
/// all-or-nothing. What changed is only *when* the answer arrives: the job
/// row ends with `{run_id}` rather than the run riding back on the request.
pub async fn submit_payroll_run(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
    req: ProcessPayrollRequest,
    pay_date: Date,
    audit_meta: AuditRequestMeta,
) -> AppResult<BackgroundJob> {
    let ProcessPayrollRequest {
        payroll_group_id,
        period_year,
        period_month,
        run_type,
        employee_ids,
        tax_year,
        contribution_year,
        contribution_month,
        notes,
        ..
    } = req;
    let normalized_run_type =
        crate::services::payroll_engine::normalize_run_type(&run_type)?.to_string();

    let payload = serde_json::json!({
        "payroll_group_id": payroll_group_id,
        "period_year": period_year,
        "period_month": period_month,
        "run_type": normalized_run_type,
        "employee_ids": employee_ids,
        "tax_year": tax_year,
        "contribution_year": contribution_year,
        "contribution_month": contribution_month,
        "pay_date": pay_date,
        "notes": notes,
    });
    let job = enqueue(
        pool,
        company_id,
        None,
        job_type::PAYROLL_RUN,
        payload,
        user_id,
    )
    .await?;

    let job_id = job.id;
    let task_pool = pool.clone();
    let guard = InFlightJobGuard::acquire();
    tokio::spawn(async move {
        let _guard = guard;
        execute(task_pool.clone(), job_id, move |fence| async move {
            let progress = JobProgress::new(task_pool.clone(), fence);
            let run = payroll_engine::process_payroll_inner_with_options_fenced(
                &task_pool,
                company_id,
                payroll_group_id,
                period_year,
                period_month,
                &normalized_run_type,
                employee_ids.as_deref(),
                pay_date,
                tax_year,
                contribution_year,
                contribution_month,
                user_id,
                notes,
                Some(&audit_meta),
                Some(&progress),
                Some(fence),
            )
            .await?;
            Ok(serde_json::json!({ "run_id": run.id }))
        })
        .await;
    });

    Ok(job)
}

/// Submit a confirmed employee-import session for detached processing.
///
/// The confirm writes its row errors and provisioning counts into the job's
/// `result` — the same body the synchronous endpoint used to return.
pub async fn submit_employee_import(
    pool: &PgPool,
    mailer: &crate::services::email_service::SharedMailer,
    config: &crate::core::config::AppConfig,
    company_id: Uuid,
    user_id: Uuid,
    req: ImportConfirmRequest,
    audit_meta: AuditRequestMeta,
) -> AppResult<BackgroundJob> {
    let payload = serde_json::json!({
        "session_id": req.session_id,
        "skip_invalid": req.skip_invalid,
    });
    let job = enqueue(
        pool,
        company_id,
        None,
        job_type::EMPLOYEE_IMPORT,
        payload,
        user_id,
    )
    .await?;

    let job_id = job.id;
    let task_pool = pool.clone();
    let task_mailer = mailer.clone();
    let task_config = config.clone();
    let guard = InFlightJobGuard::acquire();
    tokio::spawn(async move {
        let _guard = guard;
        execute(task_pool.clone(), job_id, move |fence| async move {
            let progress = JobProgress::new(task_pool.clone(), fence);
            let response = employee_import_service::confirm_import_inner_fenced(
                &task_pool,
                company_id,
                user_id,
                req,
                Some(&audit_meta),
                Some(&progress),
                Some((&task_mailer, &task_config)),
                Some(job_id),
                Some(fence),
            )
            .await?;
            serde_json::to_value(&response)
                .map_err(|e| AppError::Internal(format!("Failed to encode job result: {}", e)))
        })
        .await;
    });

    Ok(job)
}

/// Submit a whole-company backup import for detached processing.
pub async fn submit_backup_import(
    pool: &PgPool,
    cache: crate::core::cache::ResponseCache,
    company_id: Uuid,
    user_id: Uuid,
    backup: CompanyBackup,
    target_company_id: Option<Uuid>,
    audit_meta: AuditRequestMeta,
) -> AppResult<BackgroundJob> {
    let payload = serde_json::json!({
        "target_company_id": target_company_id,
        "source_company_name": backup.company.name,
        "format_version": backup.metadata.format_version,
    });
    let job = enqueue(
        pool,
        company_id,
        target_company_id,
        job_type::BACKUP_IMPORT,
        payload,
        user_id,
    )
    .await?;

    let job_id = job.id;
    let task_pool = pool.clone();
    let guard = InFlightJobGuard::acquire();
    tokio::spawn(async move {
        let _guard = guard;
        execute(task_pool.clone(), job_id, move |fence| async move {
            let result = backup_service::import_company_with_job_fenced(
                &task_pool,
                backup,
                target_company_id,
                user_id,
                Some(&audit_meta),
                Some(job_id),
                Some(fence),
            )
            .await?;
            cache.invalidate_company(result.new_company_id);
            serde_json::to_value(&result)
                .map_err(|e| AppError::Internal(format!("Failed to encode job result: {}", e)))
        })
        .await;
    });

    Ok(job)
}

/// Read a job for the status endpoint, scoped to the caller's company.
pub async fn get(pool: &PgPool, company_id: Uuid, job_id: Uuid) -> AppResult<BackgroundJob> {
    background_jobs::get(pool, company_id, job_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Job not found".into()))
}

/// Boot-time recovery: fail every job the last process left in-flight. Not
/// re-queued — a mid-transaction payroll run already rolled back, and a
/// re-run is a deliberate operator act, not an automatic retry.
pub async fn recover_stale(pool: &PgPool) {
    match background_jobs::fail_stale(pool).await {
        Ok(0) => {}
        Ok(n) => warn!(
            stale = n,
            "marked stale background jobs failed after restart"
        ),
        Err(e) => error!(error = %e, "stale background job recovery failed"),
    }
}

pub async fn reap_expired_leases(pool: &PgPool) -> AppResult<u64> {
    background_jobs::fail_expired_leases(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::support::{seed_company, seed_user, skip_if_no_db};

    #[tokio::test]
    async fn panicking_background_job_marks_row_failed() {
        let Some(pool) = skip_if_no_db().await else {
            return;
        };
        let company_id = seed_company(&pool).await;
        let user_id = seed_user(&pool, company_id, "payroll_admin").await;
        let job = enqueue(
            &pool,
            company_id,
            None,
            job_type::EMPLOYEE_IMPORT,
            serde_json::json!({"test": true}),
            user_id,
        )
        .await
        .expect("enqueue job");

        execute(pool.clone(), job.id, |_| async move {
            panic!("simulated unexpected job panic");
        })
        .await;

        let stored = get(&pool, company_id, job.id)
            .await
            .expect("load job after panic");
        assert_eq!(stored.status, "failed");
        assert_eq!(stored.error.as_deref(), Some("Internal server error"));
        assert!(stored.finished_at.is_some());
    }
}
