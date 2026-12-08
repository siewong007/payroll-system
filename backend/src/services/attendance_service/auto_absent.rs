use sqlx::PgPool;
use uuid::Uuid;

use super::settings::get_company_timezone;
use crate::core::error::{AppError, AppResult};
use crate::core::timezone;
use crate::repositories::reads::attendance as attendance_reads;
use crate::repositories::{attendance_job_runs, attendance_records, clock, companies};

// ─── Auto-Absent Marking ───

/// Never backfill further than this; on a first run (no bookmark) only the
/// current day is considered. Per company, so one wedged tenant can no longer
/// burn the window for everybody else.
pub(super) const AUTO_ABSENT_MAX_BACKFILL_DAYS: i64 = 14;

/// How far back an admin may run the absence backfill. Bounds an accidental
/// (or hostile) request for an arbitrary historical date.
const MAX_ABSENT_BACKFILL_DAYS: i64 = 90;

/// Mark active employees as absent for one local calendar date if they have
/// no attendance record on it. Respects working day config, holidays, and
/// approved leave. Idempotent per date. `company_id` scopes an admin-run
/// backfill to that tenant; `None` (the daily job) covers all companies.
pub async fn mark_absent_for_date(
    pool: &PgPool,
    tz: &str,
    date: time::Date,
    company_id: Option<Uuid>,
) -> AppResult<i64> {
    Ok(attendance_records::mark_absent(pool, tz, date, company_id).await? as i64)
}

/// Admin backfill for one company and one past local date. Resolves the
/// company's own timezone so the placeholder lands on the same calendar the
/// reads (and `delete_auto_absent_today`) bucket by — hardcoding MYT here
/// would write the row on a different day than the one being corrected.
pub async fn mark_absent_for_company_date(
    pool: &PgPool,
    company_id: Uuid,
    date: time::Date,
) -> AppResult<i64> {
    let tz = get_company_timezone(pool, company_id).await;
    let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
    if date > today {
        return Err(AppError::BadRequest(
            "Cannot mark absences for a future date".into(),
        ));
    }
    if (today - date).whole_days() > MAX_ABSENT_BACKFILL_DAYS {
        return Err(AppError::BadRequest(format!(
            "Absences can only be backfilled up to {MAX_ABSENT_BACKFILL_DAYS} days in the past"
        )));
    }
    let inserted =
        attendance_records::mark_absent_returning(pool, &tz, date, Some(company_id)).await?;
    let mut marked = inserted.len() as i64;
    if !inserted.is_empty() {
        let emp_ids: Vec<Uuid> = inserted.into_iter().map(|(_, emp_id)| emp_id).collect();
        let _ = crate::services::notification_service::notify_auto_absent(
            pool, company_id, &emp_ids, date,
        )
        .await;
    }
    // Evening / overnight shifts on a past date have ended; judge them too.
    if date < today {
        let late_inserted =
            attendance_records::mark_absent_late_shift_returning(pool, &tz, date, Some(company_id))
                .await?;
        marked += late_inserted.len() as i64;
        if !late_inserted.is_empty() {
            let emp_ids: Vec<Uuid> = late_inserted
                .into_iter()
                .map(|(_, emp_id)| emp_id)
                .collect();
            let _ = crate::services::notification_service::notify_auto_absent(
                pool, company_id, &emp_ids, date,
            )
            .await;
        }
    }
    Ok(marked)
}

/// The inclusive range of local dates the auto-absent job still owes, given
/// the current local date/time and the last date it completed.
///
/// Pure so the arithmetic is testable without a database or a fake clock —
/// this is where an off-by-one silently marks a whole workforce absent (or
/// skips a day forever), and neither outcome is visible in a log line.
/// Returns `None` when nothing is due.
pub(super) fn auto_absent_due_range(
    today: time::Date,
    now_local: time::Time,
    last_run: Option<time::Date>,
) -> Option<(time::Date, time::Date)> {
    // Daily cutoff, in each company's *own* local time. Today is only due
    // after it — marking absences at 09:00 would flag everyone who simply
    // hasn't arrived yet.
    let cutoff = attendance_records::auto_absent_cutoff();
    // Today only becomes due once the daily cutoff has passed — marking at
    // 09:00 would flag everyone who simply has not arrived yet.
    let last_due = if now_local >= cutoff {
        today
    } else {
        today - time::Duration::days(1)
    };

    let backfill_floor = last_due - time::Duration::days(AUTO_ABSENT_MAX_BACKFILL_DAYS);
    let start = match last_run {
        // Never let a long outage (or a hand-edited bookmark) turn into an
        // unbounded backfill.
        Some(done) => (done + time::Duration::days(1)).max(backfill_floor),
        // First run ever: no history to reconstruct, start with the current due day.
        None => last_due,
    };

    (start <= last_due).then_some((start, last_due))
}

/// Run auto-absent marking for every local date that is due but not yet done:
/// each date after that company's last successful run (bounded by the backfill
/// cap) up to yesterday, plus today once past the daily cutoff. Called at
/// startup and by the daily scheduler; safe to call repeatedly.
///
/// Every tenant is evaluated on *its own* calendar and against *its own*
/// bookmark. The scheduler's daily tick only paces the job: deciding "today"
/// once, on one zone, marked a `Pacific/Honolulu` workforce absent for a date
/// that had not started there yet — a future-dated placeholder the admin
/// backfill endpoint explicitly refuses to create.
///
/// One tenant also can no longer stop the rest. A stored zone that does not
/// parse, or a failed write, is logged against its company id and that company
/// alone is left behind; previously the `?` aborted the whole catch-up before
/// the shared bookmark was written, so the next tick re-failed on the same date
/// for every tenant until the owed days aged past the backfill cap.
pub async fn run_auto_absent_catchup(pool: &PgPool) -> AppResult<i64> {
    let (total, _failures) = run_auto_absent_catchup_with_health(pool).await?;
    Ok(total)
}

pub async fn run_auto_absent_catchup_with_health(pool: &PgPool) -> AppResult<(i64, usize)> {
    // One clock read for the whole run; each company's local date is derived
    // from this instant in Rust. Converting per company in SQL would put every
    // tenant back in one failure domain — a single unparseable stored zone
    // aborts the query for all of them.
    let (utc_date, utc_time) = clock::date_and_time_in_tz(pool, "UTC").await?;
    let now_utc = utc_date.with_time(utc_time).assume_utc();

    let targets = attendance_reads::auto_absent_targets(pool).await?;
    let mut total = 0i64;
    let mut failures = 0usize;

    for target in &targets {
        let Some(tz) = timezone::parse(&target.timezone) else {
            tracing::error!(
                company_id = %target.company_id,
                timezone = %target.timezone,
                "auto-absent: skipping company with an unrecognised IANA timezone"
            );
            failures += 1;
            continue;
        };

        let (local_date, local_time) = timezone::local_naive_date_time(now_utc, &tz);
        let Some((start, last_due)) =
            auto_absent_due_range(local_date, local_time, target.last_run_date)
        else {
            continue;
        };

        let zone_name = tz.iana_name().unwrap_or(timezone::DEFAULT_TIMEZONE);
        let mut date = start;
        while date <= last_due {
            // Evening / overnight shifts that started the day before have now
            // ended (see `mark_absent_late_shift_returning`). Idempotent, so
            // re-running a date after a failure is harmless.
            let late_date = date - time::Duration::days(1);
            let late_started = time::OffsetDateTime::now_utc();
            match attendance_records::mark_absent_late_shift_returning(
                pool,
                zone_name,
                late_date,
                Some(target.company_id),
            )
            .await
            {
                Ok(rows) if !rows.is_empty() => {
                    let emp_ids: Vec<Uuid> = rows.into_iter().map(|(_, emp_id)| emp_id).collect();
                    total += emp_ids.len() as i64;
                    log_run(
                        pool,
                        attendance_job_runs::JOB_AUTO_ABSENT_LATE_SHIFT,
                        target.company_id,
                        late_date,
                        late_started,
                        emp_ids.len() as i64,
                        None,
                    )
                    .await;
                    let _ = crate::services::notification_service::notify_auto_absent(
                        pool,
                        target.company_id,
                        &emp_ids,
                        late_date,
                    )
                    .await;
                    tracing::info!(
                        company_id = %target.company_id,
                        date = %late_date,
                        marked = emp_ids.len(),
                        "auto-absent: marked late-shift absentees"
                    );
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::error!(
                        company_id = %target.company_id,
                        date = %late_date,
                        error = %e,
                        "auto-absent: late-shift run failed; bookmark not advanced"
                    );
                    log_run(
                        pool,
                        attendance_job_runs::JOB_AUTO_ABSENT_LATE_SHIFT,
                        target.company_id,
                        late_date,
                        late_started,
                        0,
                        Some("late-shift absence run failed"),
                    )
                    .await;
                    failures += 1;
                    break;
                }
            }

            // Pass the canonical zone name, not the raw column value.
            let started = time::OffsetDateTime::now_utc();
            let outcome = attendance_records::mark_absent_returning(
                pool,
                zone_name,
                date,
                Some(target.company_id),
            )
            .await;
            let inserted = match outcome {
                Ok(rows) => rows,
                Err(e) => {
                    tracing::error!(
                        company_id = %target.company_id,
                        timezone = %target.timezone,
                        date = %date,
                        error = %e,
                        "auto-absent: company run failed; bookmark not advanced"
                    );
                    log_run(
                        pool,
                        attendance_job_runs::JOB_AUTO_ABSENT,
                        target.company_id,
                        date,
                        started,
                        0,
                        Some("absence run failed"),
                    )
                    .await;
                    failures += 1;
                    break;
                }
            };
            let marked = inserted.len() as i64;
            log_run(
                pool,
                attendance_job_runs::JOB_AUTO_ABSENT,
                target.company_id,
                date,
                started,
                marked,
                None,
            )
            .await;

            // Advance the bookmark per date, so a failure part-way through does
            // not re-run the dates already completed on the next attempt.
            if let Err(e) =
                companies::set_auto_absent_last_run_date(pool, target.company_id, date).await
            {
                tracing::error!(
                    company_id = %target.company_id,
                    date = %date,
                    error = %e,
                    "auto-absent: bookmark write failed; this date will be re-run"
                );
                failures += 1;
                break;
            }

            if marked > 0 {
                let emp_ids: Vec<Uuid> = inserted.into_iter().map(|(_, emp_id)| emp_id).collect();
                let _ = crate::services::notification_service::notify_auto_absent(
                    pool,
                    target.company_id,
                    &emp_ids,
                    date,
                )
                .await;
                tracing::info!(
                    company_id = %target.company_id,
                    date = %date,
                    marked,
                    "auto-absent: marked absentees"
                );
            }
            total += marked;
            date += time::Duration::days(1);
        }
    }

    tracing::info!(
        companies = targets.len(),
        marked = total,
        failures,
        "auto-absent: catch-up complete"
    );
    Ok((total, failures))
}

/// Best-effort write to the attendance job run log. A failed log write is
/// reported but never fails the job itself.
pub(super) async fn log_run(
    pool: &PgPool,
    job: &str,
    company_id: Uuid,
    date: time::Date,
    started: time::OffsetDateTime,
    affected: i64,
    error: Option<&str>,
) {
    if let Err(e) = attendance_job_runs::insert(
        pool,
        job,
        Some(company_id),
        Some(date),
        started,
        affected,
        error.is_none(),
        error,
    )
    .await
    {
        tracing::warn!(company_id = %company_id, job, error = %e, "attendance job run log write failed");
    }
}
