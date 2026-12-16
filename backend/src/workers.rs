//! Background workers spawned by the API binary:
//! - Daily PDPA-aligned retention cleanup (24h, advisory-locked)
//! - Daily catch-up auto-absent worker (04:30 UTC / 12:30 MYT + startup pass)
//! - Transactional email outbox poller (15s tick)
//! - Web Push outbox poller (5s tick)
//! - Periodic unreferenced-upload sweep (4h tick)

use sqlx::{Connection, PgPool};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::repositories::{
    attendance_device_challenges, attendance_job_runs, attendance_network_observations,
    attendance_personal_qr_tokens, attendance_qr_tokens, audit_logs, background_jobs,
    bulk_import_sessions, email_logs, employee_attendance_devices, mfa_challenges, notifications,
    oauth2_states, passkey_challenges, password_reset_requests, push_outbox, push_subscriptions,
    refresh_tokens, user_sessions,
};
use crate::services::job_health_service::{
    self, JOB_AUTO_ABSENT, JOB_COMPLIANCE_ALERTS, JOB_EMAIL_OUTBOX, JOB_ORPHAN_UPLOAD_SWEEP,
    JOB_PUSH_OUTBOX, JOB_RETENTION_CLEANUP, JOB_STALE_CHECKIN_CLOSER,
};
use crate::services::{
    attendance_network_service, attendance_service, dashboard_service, email_service, job_service,
    push_service, upload_service,
};

// Retention windows for the daily cleanup task. Audit rows default to the
// seven-year statutory horizon (ITA 1967 s.82); the others are operational.
const REFRESH_TOKEN_RETENTION_DAYS: i32 = 30;
const QR_TOKEN_RETENTION_DAYS: i32 = 7;
const AUDIT_LOG_RETENTION_DAYS: i64 = 2_555;
const NOTIFICATION_READ_RETENTION_DAYS: i32 = 90;
const NOTIFICATION_UNREAD_RETENTION_DAYS: i32 = 365;
const EMAIL_LOG_RETENTION_DAYS: i32 = 180;
const SESSION_REVOKED_RETENTION_DAYS: i32 = 30;
const SESSION_INACTIVE_RETENTION_DAYS: i32 = 90;
const PASSWORD_RESET_RETENTION_DAYS: i32 = 30;
const BACKGROUND_JOB_RETENTION_DAYS: i32 = 30;
const PUSH_SUBSCRIPTION_REVOKED_RETENTION_DAYS: i32 = 30;
const PUSH_SUBSCRIPTION_INACTIVE_RETENTION_DAYS: i32 = 180;
const PUSH_OUTBOX_RETENTION_DAYS: i32 = 30;
const REVOKED_DEVICE_RETENTION_DAYS: i32 = 90;
const PENDING_DEVICE_RETENTION_DAYS: i32 = 30;
const ATTENDANCE_JOB_RUN_RETENTION_DAYS: i32 = 400;

pub struct BackgroundWorkers {
    cleanup: JoinHandle<()>,
    orphan_upload: JoinHandle<()>,
    absent: JoinHandle<()>,
    stale_checkin_closer: JoinHandle<()>,
    compliance_alerts: JoinHandle<()>,
    outbox: JoinHandle<()>,
    push: JoinHandle<()>,
    job_lease_reaper: JoinHandle<()>,
}

impl BackgroundWorkers {
    pub async fn shutdown(self) {
        if tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let _ = tokio::join!(
                self.cleanup,
                self.orphan_upload,
                self.absent,
                self.stale_checkin_closer,
                self.compliance_alerts,
                self.outbox,
                self.push,
                self.job_lease_reaper,
            );
        })
        .await
        .is_err()
        {
            tracing::warn!("Background workers did not drain within 20s shutdown timeout");
        }
    }
}

pub fn spawn_all(
    pool: &PgPool,
    mailer: &email_service::SharedMailer,
    push: &push_service::SharedPushClient,
    shutdown_rx: &watch::Receiver<bool>,
) -> BackgroundWorkers {
    BackgroundWorkers {
        cleanup: spawn_retention_cleanup(pool.clone(), shutdown_rx.clone()),
        absent: spawn_auto_absent(pool.clone(), shutdown_rx.clone()),
        stale_checkin_closer: spawn_stale_checkin_closer(pool.clone(), shutdown_rx.clone()),
        compliance_alerts: spawn_compliance_alerts(pool.clone(), shutdown_rx.clone()),
        outbox: spawn_email_outbox(pool.clone(), mailer.clone(), shutdown_rx.clone()),
        push: spawn_push_outbox(pool.clone(), push.clone(), shutdown_rx.clone()),
        orphan_upload: spawn_orphan_upload_sweep(pool.clone(), shutdown_rx.clone()),
        job_lease_reaper: spawn_job_lease_reaper(pool.clone(), shutdown_rx.clone()),
    }
}

fn spawn_retention_cleanup(
    cleanup_pool: PgPool,
    mut cleanup_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        const CLEANUP_LOCK_KEY: i64 = 7_492_026_101;
        if !stagger_wait(&mut cleanup_shutdown, 15).await {
            return;
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(24 * 60 * 60));
        // After an OS sleep/wake gap, fire one delayed tick instead of a
        // catch-up burst of every tick missed while suspended.
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = cleanup_shutdown.changed() => break,
                _ = interval.tick() => {}
            }
            let Some(lock_guard) = try_advisory_lock_guard(&cleanup_pool, CLEANUP_LOCK_KEY).await
            else {
                tracing::info!("retention cleanup: another instance holds lock; skipping tick");
                continue;
            };
            let mut cleanup_processed: u64 = 0;
            let mut cleanup_errors: Vec<String> = Vec::new();
            tracing::info!("refresh-token cleanup: tick");
            match refresh_tokens::purge_stale(&cleanup_pool, REFRESH_TOKEN_RETENTION_DAYS).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "refresh-token cleanup: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to clean up refresh tokens: {}", e);
                    cleanup_errors.push(format!("refresh_tokens: {e}"));
                }
            }

            // A kiosk mints ~1,440–2,880 QR tokens/day; unreferenced expired ones are
            // dead weight. Tokens referenced by a check-in are kept as history.
            match attendance_qr_tokens::purge_expired(&cleanup_pool, QR_TOKEN_RETENTION_DAYS).await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "qr-token cleanup: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to clean up attendance QR tokens: {}", e);
                    cleanup_errors.push(format!("qr_tokens: {e}"));
                }
            }

            // Attendance network observations are employees' home and mobile
            // addresses. They exist to inform a proposal, and stop being able
            // to do that once they age out of the learning window — so this is
            // a PDPA retention obligation, not a housekeeping nicety.
            match attendance_network_observations::purge_older_than(
                &cleanup_pool,
                attendance_network_service::OBSERVATION_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "network-observation cleanup: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to clean up network observations: {}", e);
                    cleanup_errors.push(format!("network_observations: {e}"));
                }
            }

            match attendance_network_observations::purge_expired_dismissals(&cleanup_pool).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "network-dismissal cleanup: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to clean up network dismissals: {}", e);
                    cleanup_errors.push(format!("network_dismissals: {e}"));
                }
            }

            match audit_logs::purge_older_than(&cleanup_pool, AUDIT_LOG_RETENTION_DAYS).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "audit-log retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge old audit logs: {}", e);
                    cleanup_errors.push(format!("audit_logs: {e}"));
                }
            }

            match notifications::purge_stale(
                &cleanup_pool,
                NOTIFICATION_READ_RETENTION_DAYS,
                NOTIFICATION_UNREAD_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "notification retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge stale notifications: {}", e);
                    cleanup_errors.push(format!("notifications: {e}"));
                }
            }

            match email_logs::purge_older_than(&cleanup_pool, EMAIL_LOG_RETENTION_DAYS).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "email-log retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge old email logs: {}", e);
                    cleanup_errors.push(format!("email_logs: {e}"));
                }
            }

            match user_sessions::purge_stale(
                &cleanup_pool,
                SESSION_REVOKED_RETENTION_DAYS,
                SESSION_INACTIVE_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "session retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge stale sessions: {}", e);
                    cleanup_errors.push(format!("user_sessions: {e}"));
                }
            }

            match bulk_import_sessions::purge_expired(&cleanup_pool).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "import-session retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge expired import sessions: {}", e);
                    cleanup_errors.push(format!("bulk_import_sessions: {e}"));
                }
            }

            match password_reset_requests::delete_expired_older_than_days(
                &cleanup_pool,
                PASSWORD_RESET_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "password-reset cleanup: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge old password reset requests: {}", e);
                    cleanup_errors.push(format!("password_reset_requests: {e}"));
                }
            }

            match passkey_challenges::delete_expired(&cleanup_pool).await {
                Ok(()) => tracing::info!("passkey-challenge cleanup: completed"),
                Err(e) => {
                    tracing::error!("Failed to clean up passkey challenges: {}", e);
                    cleanup_errors.push(format!("passkey_challenges: {e}"));
                }
            }

            match oauth2_states::delete_expired(&cleanup_pool).await {
                Ok(()) => tracing::info!("oauth2-state cleanup: completed"),
                Err(e) => {
                    tracing::error!("Failed to clean up oauth2 states: {}", e);
                    cleanup_errors.push(format!("oauth2_states: {e}"));
                }
            }

            match mfa_challenges::purge_expired(&cleanup_pool).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "mfa-challenges retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to clean up expired MFA challenges: {}", e);
                    cleanup_errors.push(format!("mfa_challenges: {e}"));
                }
            }

            match attendance_job_runs::purge_older_than_days(
                &cleanup_pool,
                ATTENDANCE_JOB_RUN_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "attendance job run log retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge old attendance job runs: {}", e);
                    cleanup_errors.push(format!("attendance_job_runs: {e}"));
                }
            }

            match background_jobs::delete_finished_older_than_days(
                &cleanup_pool,
                BACKGROUND_JOB_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "background-job retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge old background jobs: {}", e);
                    cleanup_errors.push(format!("background_jobs: {e}"));
                }
            }

            match upload_service::purge_unreferenced_uploads(&cleanup_pool, 24).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "unreferenced-uploads retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge unreferenced uploads: {}", e);
                    cleanup_errors.push(format!("uploaded_files: {e}"));
                }
            }

            match push_subscriptions::purge_stale(
                &cleanup_pool,
                PUSH_SUBSCRIPTION_REVOKED_RETENTION_DAYS,
                PUSH_SUBSCRIPTION_INACTIVE_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "push-subscription retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge stale push subscriptions: {}", e);
                    cleanup_errors.push(format!("push_subscriptions: {e}"));
                }
            }

            match push_outbox::purge_old(&cleanup_pool, PUSH_OUTBOX_RETENTION_DAYS).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "push-outbox retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge old push outbox rows: {}", e);
                    cleanup_errors.push(format!("push_outbox: {e}"));
                }
            }

            match attendance_service::purge_expired_attendance_photos(&cleanup_pool).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "attendance-photo retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge expired attendance photos: {}", e);
                    cleanup_errors.push(format!("attendance_photos: {e}"));
                }
            }

            match attendance_device_challenges::purge_expired(&cleanup_pool).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "attendance-device-challenges cleanup: completed");
                }
                Err(e) => {
                    tracing::error!(
                        "Failed to purge expired attendance device challenges: {}",
                        e
                    );
                    cleanup_errors.push(format!("attendance_device_challenges: {e}"));
                }
            }

            match attendance_personal_qr_tokens::purge_expired(&cleanup_pool).await {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "attendance-personal-qr cleanup: completed");
                }
                Err(e) => {
                    tracing::error!(
                        "Failed to purge expired attendance personal QR tokens: {}",
                        e
                    );
                    cleanup_errors.push(format!("attendance_personal_qr_tokens: {e}"));
                }
            }

            match employee_attendance_devices::purge_stale(
                &cleanup_pool,
                REVOKED_DEVICE_RETENTION_DAYS,
                PENDING_DEVICE_RETENTION_DAYS,
            )
            .await
            {
                Ok(rows) => {
                    cleanup_processed += rows;
                    tracing::info!(rows, "employee-attendance-devices retention: completed");
                }
                Err(e) => {
                    tracing::error!("Failed to purge stale attendance devices: {}", e);
                    cleanup_errors.push(format!("employee_attendance_devices: {e}"));
                }
            }

            let err_summary = if cleanup_errors.is_empty() {
                None
            } else {
                Some(cleanup_errors.join("; "))
            };
            job_health_service::record_job_run(
                &cleanup_pool,
                JOB_RETENTION_CLEANUP,
                err_summary.is_none(),
                cleanup_processed,
                err_summary.as_deref(),
            )
            .await;

            lock_guard.release().await;
        }
    })
}

fn spawn_auto_absent(
    absent_pool: PgPool,
    mut absent_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        const AUTO_ABSENT_LOCK_KEY: i64 = 7_492_026_102;

        if let Some(lock_guard) = try_advisory_lock_guard(&absent_pool, AUTO_ABSENT_LOCK_KEY).await
        {
            match attendance_service::run_auto_absent_catchup_with_health(&absent_pool).await {
                Ok((count, 0)) => {
                    tracing::info!(marked = count, "auto-absent: startup catch-up completed");
                    job_health_service::record_job_run(
                        &absent_pool,
                        JOB_AUTO_ABSENT,
                        true,
                        count as u64,
                        None,
                    )
                    .await;
                }
                Ok((count, failures)) => {
                    let msg = format!("{failures} company catch-up run(s) failed");
                    tracing::warn!(
                        marked = count,
                        failures,
                        "auto-absent: startup catch-up completed with errors"
                    );
                    job_health_service::record_job_run(
                        &absent_pool,
                        JOB_AUTO_ABSENT,
                        false,
                        count as u64,
                        Some(&msg),
                    )
                    .await;
                }
                Err(e) => {
                    tracing::error!("Auto-absent startup catch-up failed: {}", e);
                    let msg = e.to_string();
                    job_health_service::record_job_run(
                        &absent_pool,
                        JOB_AUTO_ABSENT,
                        false,
                        0,
                        Some(&msg),
                    )
                    .await;
                }
            }
            lock_guard.release().await;
        } else {
            tracing::info!("auto-absent: another instance holds lock; skipping startup catch-up");
        }

        loop {
            use crate::core::schedule::next_hourly_run_utc;

            const HOURLY_MINUTE_UTC: u32 = 35;
            let now = time::OffsetDateTime::now_utc();
            let next = next_hourly_run_utc(now, HOURLY_MINUTE_UTC);
            let delay = std::time::Duration::try_from(next - now)
                .unwrap_or(std::time::Duration::from_secs(60))
                .max(std::time::Duration::from_secs(60));
            tracing::info!(
                next_run_utc = %next,
                sleep_secs = delay.as_secs(),
                "auto-absent: scheduled next hourly pass"
            );
            tokio::select! {
                _ = absent_shutdown.changed() => break,
                _ = tokio::time::sleep(delay) => {}
            }

            if let Some(lock_guard) =
                try_advisory_lock_guard(&absent_pool, AUTO_ABSENT_LOCK_KEY).await
            {
                tracing::info!("auto-absent: tick fired; marking absentees");
                match attendance_service::run_auto_absent_catchup_with_health(&absent_pool).await {
                    Ok((count, 0)) => {
                        tracing::info!(marked = count, "auto-absent: completed");
                        job_health_service::record_job_run(
                            &absent_pool,
                            JOB_AUTO_ABSENT,
                            true,
                            count as u64,
                            None,
                        )
                        .await;
                    }
                    Ok((count, failures)) => {
                        let msg = format!("{failures} company catch-up run(s) failed");
                        tracing::warn!(
                            marked = count,
                            failures,
                            "auto-absent: completed with errors"
                        );
                        job_health_service::record_job_run(
                            &absent_pool,
                            JOB_AUTO_ABSENT,
                            false,
                            count as u64,
                            Some(&msg),
                        )
                        .await;
                    }
                    Err(e) => {
                        tracing::error!("Auto-absent marking failed: {}", e);
                        let msg = e.to_string();
                        job_health_service::record_job_run(
                            &absent_pool,
                            JOB_AUTO_ABSENT,
                            false,
                            0,
                            Some(&msg),
                        )
                        .await;
                    }
                }
                lock_guard.release().await;
            } else {
                tracing::info!("auto-absent: another instance holds lock; skipping tick");
            }
        }
    })
}

/// Hourly (`:15` UTC) closer for stale open check-ins, plus one pass shortly
/// after startup so a deploy clears any backlog without waiting until 03:00 MYT.
fn spawn_stale_checkin_closer(
    closer_pool: PgPool,
    mut closer_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        const STALE_CLOSER_LOCK_KEY: i64 = 7_492_026_110;
        const HOURLY_MINUTE_UTC: u32 = 15;

        if !stagger_wait(&mut closer_shutdown, 30).await {
            return;
        }
        let mut first = true;
        loop {
            if !first {
                use crate::core::schedule::next_hourly_run_utc;
                let now = time::OffsetDateTime::now_utc();
                let next = next_hourly_run_utc(now, HOURLY_MINUTE_UTC);
                let delay = std::time::Duration::try_from(next - now)
                    .unwrap_or(std::time::Duration::from_secs(60))
                    .max(std::time::Duration::from_secs(60));
                tokio::select! {
                    _ = closer_shutdown.changed() => break,
                    _ = tokio::time::sleep(delay) => {}
                }
            }
            let is_startup = first;
            first = false;

            let Some(lock_guard) =
                try_advisory_lock_guard(&closer_pool, STALE_CLOSER_LOCK_KEY).await
            else {
                tracing::info!("stale check-in closer: another instance holds lock; skipping");
                continue;
            };
            let utc_hour = time::OffsetDateTime::now_utc()
                .to_offset(time::UtcOffset::UTC)
                .hour();
            let log_zero_runs = is_startup || utc_hour == 19;
            match attendance_service::run_stale_checkin_closer_with_options(
                &closer_pool,
                log_zero_runs,
            )
            .await
            {
                Ok((closed, 0)) => {
                    tracing::info!(closed, "stale check-in closer: pass complete");
                    job_health_service::record_job_run(
                        &closer_pool,
                        JOB_STALE_CHECKIN_CLOSER,
                        true,
                        closed.max(0) as u64,
                        None,
                    )
                    .await;
                }
                Ok((closed, failures)) => {
                    let msg = format!("{failures} company stale-closer run(s) failed");
                    tracing::warn!(
                        closed,
                        failures,
                        "stale check-in closer: completed with errors"
                    );
                    job_health_service::record_job_run(
                        &closer_pool,
                        JOB_STALE_CHECKIN_CLOSER,
                        false,
                        closed.max(0) as u64,
                        Some(&msg),
                    )
                    .await;
                }
                Err(e) => {
                    let msg = e.to_string();
                    tracing::error!("stale check-in closer failed: {}", msg);
                    job_health_service::record_job_run(
                        &closer_pool,
                        JOB_STALE_CHECKIN_CLOSER,
                        false,
                        0,
                        Some(&msg),
                    )
                    .await;
                }
            }
            lock_guard.release().await;
        }
    })
}

fn spawn_email_outbox(
    outbox_pool: PgPool,
    outbox_mailer: email_service::SharedMailer,
    mut outbox_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        if !stagger_wait(&mut outbox_shutdown, 3).await {
            return;
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_heartbeat: Option<std::time::Instant> = None;

        loop {
            tokio::select! {
                _ = outbox_shutdown.changed() => break,
                _ = interval.tick() => {}
            }

            match email_service::process_outbox_batch(&outbox_pool, &outbox_mailer, 25).await {
                Ok((sent, failed)) => {
                    if sent > 0
                        || failed > 0
                        || last_heartbeat.is_none_or(|t| t.elapsed().as_secs() >= 60)
                    {
                        let ok = failed == 0;
                        let err = if failed > 0 {
                            Some(format!("{failed} outbox email(s) failed delivery"))
                        } else {
                            None
                        };
                        job_health_service::record_job_run(
                            &outbox_pool,
                            JOB_EMAIL_OUTBOX,
                            ok,
                            sent as u64,
                            err.as_deref(),
                        )
                        .await;
                        last_heartbeat = Some(std::time::Instant::now());
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    tracing::error!(error = %msg, "Email outbox batch failed");
                    job_health_service::record_job_run(
                        &outbox_pool,
                        JOB_EMAIL_OUTBOX,
                        false,
                        0,
                        Some(&msg),
                    )
                    .await;
                    last_heartbeat = Some(std::time::Instant::now());
                }
            }
        }
    })
}

fn spawn_push_outbox(
    push_pool: PgPool,
    push_client: push_service::SharedPushClient,
    mut push_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        if !stagger_wait(&mut push_shutdown, 5).await {
            return;
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_heartbeat: Option<std::time::Instant> = None;

        loop {
            tokio::select! {
                _ = push_shutdown.changed() => break,
                _ = interval.tick() => {}
            }

            match push_service::process_outbox_batch(&push_pool, &push_client, 50).await {
                Ok((sent, failed)) => {
                    if sent > 0
                        || failed > 0
                        || last_heartbeat.is_none_or(|t| t.elapsed().as_secs() >= 60)
                    {
                        let ok = failed == 0;
                        let err = if failed > 0 {
                            Some(format!("{failed} outbox push notification(s) failed"))
                        } else {
                            None
                        };
                        job_health_service::record_job_run(
                            &push_pool,
                            JOB_PUSH_OUTBOX,
                            ok,
                            sent as u64,
                            err.as_deref(),
                        )
                        .await;
                        last_heartbeat = Some(std::time::Instant::now());
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    tracing::error!(error = %msg, "Push outbox batch failed");
                    job_health_service::record_job_run(
                        &push_pool,
                        JOB_PUSH_OUTBOX,
                        false,
                        0,
                        Some(&msg),
                    )
                    .await;
                    last_heartbeat = Some(std::time::Instant::now());
                }
            }
        }
    })
}

fn spawn_orphan_upload_sweep(
    orphan_upload_pool: PgPool,
    mut orphan_upload_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        const ORPHAN_UPLOAD_LOCK_KEY: i64 = 7_492_026_103;
        if !stagger_wait(&mut orphan_upload_shutdown, 45).await {
            return;
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(4 * 60 * 60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // Consume the initial immediate tick so the 4-hour sweep runs periodically
        // after startup rather than duplicating the daily retention tick.
        interval.tick().await;
        loop {
            tokio::select! {
                _ = orphan_upload_shutdown.changed() => break,
                _ = interval.tick() => {}
            }
            let Some(lock_guard) =
                try_advisory_lock_guard(&orphan_upload_pool, ORPHAN_UPLOAD_LOCK_KEY).await
            else {
                continue;
            };
            match upload_service::purge_unreferenced_uploads(&orphan_upload_pool, 24).await {
                Ok(rows) => {
                    if rows > 0 {
                        tracing::info!(rows, "periodic unreferenced-uploads purge: completed");
                    }
                    job_health_service::record_job_run(
                        &orphan_upload_pool,
                        JOB_ORPHAN_UPLOAD_SWEEP,
                        true,
                        rows,
                        None,
                    )
                    .await;
                }
                Err(e) => {
                    let msg = e.to_string();
                    tracing::error!("Periodic unreferenced upload purge failed: {}", msg);
                    job_health_service::record_job_run(
                        &orphan_upload_pool,
                        JOB_ORPHAN_UPLOAD_SWEEP,
                        false,
                        0,
                        Some(&msg),
                    )
                    .await;
                }
            }
            lock_guard.release().await;
        }
    })
}

fn spawn_compliance_alerts(
    compliance_pool: PgPool,
    mut compliance_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        use crate::core::schedule::next_daily_run_utc;

        // 01:00 UTC == 09:00 MYT business morning digest.
        const RUN_HOUR_UTC: u32 = 1;
        const RUN_MINUTE_UTC: u32 = 0;
        const COMPLIANCE_ALERT_LOCK_KEY: i64 = 7_492_026_104;

        loop {
            let now = time::OffsetDateTime::now_utc();
            let next = next_daily_run_utc(now, RUN_HOUR_UTC, RUN_MINUTE_UTC);
            let delay = std::time::Duration::try_from(next - now)
                .unwrap_or(std::time::Duration::from_secs(60))
                .max(std::time::Duration::from_secs(60));
            tokio::select! {
                _ = compliance_shutdown.changed() => break,
                _ = tokio::time::sleep(delay) => {}
            }
            if *compliance_shutdown.borrow() {
                break;
            }
            let Some(lock_guard) =
                try_advisory_lock_guard(&compliance_pool, COMPLIANCE_ALERT_LOCK_KEY).await
            else {
                tracing::info!("compliance alerts: another instance holds lock; skipping");
                continue;
            };
            match dashboard_service::dispatch_scheduled_compliance_alerts(&compliance_pool).await {
                Ok(count) => {
                    if count > 0 {
                        tracing::info!(dispatched = count, "compliance alerts: dispatched");
                    }
                    job_health_service::record_job_run(
                        &compliance_pool,
                        JOB_COMPLIANCE_ALERTS,
                        true,
                        count,
                        None,
                    )
                    .await;
                }
                Err(e) => {
                    let msg = e.to_string();
                    tracing::error!("Compliance alert dispatch failed: {}", msg);
                    job_health_service::record_job_run(
                        &compliance_pool,
                        JOB_COMPLIANCE_ALERTS,
                        false,
                        0,
                        Some(&msg),
                    )
                    .await;
                }
            }
            lock_guard.release().await;
        }
    })
}

fn spawn_job_lease_reaper(
    reaper_pool: PgPool,
    mut reaper_shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        const REAPER_LOCK_KEY: i64 = 7_492_026_105;
        if !stagger_wait(&mut reaper_shutdown, 10).await {
            return;
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = reaper_shutdown.changed() => break,
                _ = interval.tick() => {}
            }
            if *reaper_shutdown.borrow() {
                break;
            }
            let Some(lock_guard) = try_advisory_lock_guard(&reaper_pool, REAPER_LOCK_KEY).await
            else {
                continue;
            };
            match job_service::reap_expired_leases(&reaper_pool).await {
                Ok(0) => {}
                Ok(reaped) => {
                    tracing::warn!(reaped, "reaped background jobs with expired worker leases");
                }
                Err(e) => {
                    tracing::error!(error = %e, "background job lease reaper failed");
                }
            }
            lock_guard.release().await;
        }
    })
}

struct AdvisoryLockGuard {
    conn: Option<sqlx::pool::PoolConnection<sqlx::Postgres>>,
    lock_key: i64,
}

impl AdvisoryLockGuard {
    async fn release(mut self) {
        let Some(mut conn) = self.conn.take() else {
            return;
        };
        if let Err(e) = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(self.lock_key)
            .execute(&mut *conn)
            .await
        {
            tracing::warn!(
                lock_key = self.lock_key,
                "Failed to release advisory lock cleanly; closing connection: {}",
                e
            );
            // Never return a connection still holding a session-level advisory lock to the pool.
            let _ = conn.detach().close().await;
        }
    }
}

impl Drop for AdvisoryLockGuard {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let _ = conn.detach().close().await;
                });
            } else {
                std::mem::drop(conn.detach());
            }
        }
    }
}

async fn stagger_wait(shutdown: &mut watch::Receiver<bool>, secs: u64) -> bool {
    if *shutdown.borrow() {
        return false;
    }
    tokio::select! {
        _ = shutdown.changed() => false,
        _ = tokio::time::sleep(std::time::Duration::from_secs(secs)) => !*shutdown.borrow(),
    }
}

async fn try_advisory_lock_guard(pool: &PgPool, lock_key: i64) -> Option<AdvisoryLockGuard> {
    let mut conn = match pool.acquire().await {
        Ok(conn) => conn,
        Err(e) => {
            tracing::error!(
                lock_key,
                "Failed to acquire DB connection for advisory lock: {}",
                e
            );
            return None;
        }
    };
    match sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_lock($1)")
        .bind(lock_key)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(true) => Some(AdvisoryLockGuard {
            conn: Some(conn),
            lock_key,
        }),
        Ok(false) => None,
        Err(e) => {
            tracing::error!(lock_key, "Failed to acquire advisory lock: {}", e);
            None
        }
    }
}
