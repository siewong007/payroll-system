//! Nightly closer for stale open check-ins.
//!
//! A session left open blocks the employee's next check-in (one open session
//! per employee) and, after 24 hours, can no longer be checked out by the
//! employee. The closer ends such sessions without inventing hours: the row is
//! closed at its last known activity with zero hours worked and zero overtime,
//! flagged `auto_closed_at`, and left for HR to correct with the real check-out.

use sqlx::PgPool;
use uuid::Uuid;

use super::auto_absent::log_run;
use crate::core::error::AppResult;
use crate::core::timezone;
use crate::repositories::reads::attendance as attendance_reads;
use crate::repositories::{attendance_job_runs, attendance_records};

/// A session open longer than this is closed whatever its shift says.
pub const STALE_OPEN_HOURS: i32 = 16;
/// A session is also closed once its shift ended this long ago.
pub const SHIFT_END_BUFFER_HOURS: i32 = 4;
/// Minimum open duration before a session whose shift comes only from the
/// company default schedule (the employee has no personal shift that day) may
/// be closed by the shift-end buffer rule. Without a personal shift the
/// default end (e.g. 18:00) says nothing about when the employee actually
/// finishes, so an afternoon shift clocked in around 14:30 must not be closed
/// at 22:15 after roughly 7.5 hours.
pub const UNSCHEDULED_MIN_OPEN_HOURS: i32 = 12;

/// Close stale open sessions in every active company. Returns the number of
/// sessions closed and the number of companies whose run failed. One failing
/// company never stops the others; every company gets a run-log row when
/// `log_zero_runs` is true or when rows were affected / an error occurred.
pub async fn run_stale_checkin_closer(pool: &PgPool) -> AppResult<(i64, usize)> {
    run_stale_checkin_closer_with_options(pool, true).await
}

pub async fn run_stale_checkin_closer_with_options(
    pool: &PgPool,
    log_zero_runs: bool,
) -> AppResult<(i64, usize)> {
    let targets = attendance_reads::auto_absent_targets(pool).await?;
    let mut total = 0i64;
    let mut failures = 0usize;
    for target in &targets {
        let zone_name = timezone::parse(&target.timezone)
            .and_then(|z| z.iana_name().map(str::to_owned))
            .unwrap_or_else(|| timezone::DEFAULT_TIMEZONE.to_owned());
        let started = time::OffsetDateTime::now_utc();
        let local_today = timezone::local_date(
            started,
            &timezone::parse(&zone_name).unwrap_or_else(timezone::default_zone),
        );
        match close_for_company(pool, target.company_id, &zone_name).await {
            Ok(closed) => {
                total += closed.len() as i64;
                if !closed.is_empty() {
                    tracing::info!(
                        company_id = %target.company_id,
                        closed = closed.len(),
                        "stale check-in closer: auto-closed open sessions"
                    );
                }
                if log_zero_runs || !closed.is_empty() {
                    log_run(
                        pool,
                        attendance_job_runs::JOB_AUTO_CLOSE_STALE,
                        target.company_id,
                        local_today,
                        started,
                        closed.len() as i64,
                        None,
                    )
                    .await;
                }
            }
            Err(e) => {
                failures += 1;
                tracing::error!(
                    company_id = %target.company_id,
                    error = %e,
                    "stale check-in closer: company run failed"
                );
                log_run(
                    pool,
                    attendance_job_runs::JOB_AUTO_CLOSE_STALE,
                    target.company_id,
                    local_today,
                    started,
                    0,
                    Some("stale check-in close failed"),
                )
                .await;
            }
        }
    }
    Ok((total, failures))
}

/// Close an employee's eligible stale prior-day open session inside an active
/// check-in transaction (after locking the employee row). Returns the closed
/// record id if one was closed.
pub(super) async fn close_stale_for_employee_in_tx(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<Option<Uuid>> {
    let Some(stale_id) = attendance_records::find_stale_open_for_employee_checkin(
        &mut *conn,
        company_id,
        employee_id,
        tz,
        STALE_OPEN_HOURS,
        SHIFT_END_BUFFER_HOURS,
        UNSCHEDULED_MIN_OPEN_HOURS,
    )
    .await?
    else {
        return Ok(None);
    };

    let closed =
        attendance_records::auto_close_sessions(&mut *conn, company_id, &[stale_id], tz).await?;
    Ok(closed.into_iter().next())
}

/// Close one company's stale sessions in a single transaction.
pub async fn close_for_company(pool: &PgPool, company_id: Uuid, tz: &str) -> AppResult<Vec<Uuid>> {
    let mut tx = pool.begin().await?;
    let candidates = attendance_records::find_stale_open_for_close(
        &mut tx,
        company_id,
        tz,
        STALE_OPEN_HOURS,
        SHIFT_END_BUFFER_HOURS,
        UNSCHEDULED_MIN_OPEN_HOURS,
    )
    .await?;
    let ids: Vec<Uuid> = candidates.into_iter().map(|(id, _)| id).collect();
    let closed = attendance_records::auto_close_sessions(&mut tx, company_id, &ids, tz).await?;
    tx.commit().await?;
    Ok(closed)
}
