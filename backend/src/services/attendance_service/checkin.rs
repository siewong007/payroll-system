use std::future::Future;
use std::net::IpAddr;

use sqlx::PgPool;
use uuid::Uuid;
use webauthn_rs::Webauthn;
use webauthn_rs::prelude::{PasskeyAuthentication, PublicKeyCredential};

use super::CheckInContext;
use super::FaceIdVerification;
use super::MAX_ATTENDANCE_PHOTOS_PER_EMPLOYEE_PER_DAY;
use super::auto_close;
use super::photo::{cleanup_stored_photo, store_attendance_photo};
use super::qr_kiosk::{
    classify_qr_checkin_reject_reason, log_qr_rejection, mark_qr_token_consumed, qr_token_prefix,
    validate_qr_token_details,
};
use super::settings::get_company_timezone;
use crate::core::error::{AppError, AppResult};
use crate::models::attendance::{AttendanceRecord, FaceIdBeginResponse};
use crate::repositories::attendance_records::{CheckInInsertParams, CheckOutUpdateParams};
use crate::repositories::{
    attendance_records, clock, employees, passkey_challenges, user_sessions,
};
use crate::services::attendance_device_service::DeviceVerificationOutcome;
use crate::services::{
    attendance_device_service, attendance_network_service, audit_service, geofence_service,
    passkey_service, settings_service, shift_rules, shift_schedule_service,
};

// ─── Face-ID Check-in Ceremony ───

/// Challenge type for face-id check-in ceremonies. Distinct from the login
/// ceremony types so a check-in challenge cannot complete a login or vice
/// versa; the stored row is additionally bound to the requesting user.
const FACE_ID_CHALLENGE_TYPE: &str = "attendance_face_id";

/// Start a WebAuthn assertion ceremony for a face-id check-in, scoped to the
/// authenticated user's registered passkeys.
pub async fn face_id_begin(
    pool: &PgPool,
    webauthn: &Webauthn,
    user_id: Uuid,
) -> AppResult<FaceIdBeginResponse> {
    let passkeys = passkey_service::get_passkeys_for_user(pool, user_id).await?;
    if passkeys.is_empty() {
        return Err(AppError::BadRequest(
            "No passkeys registered. Add a passkey in your profile to use Face ID check-in.".into(),
        ));
    }

    let (rcr, auth_state) = webauthn
        .start_passkey_authentication(&passkeys)
        .map_err(|e| AppError::Internal(format!("WebAuthn auth start failed: {}", e)))?;

    let state_json = serde_json::to_value(&auth_state)
        .map_err(|e| AppError::Internal(format!("Failed to serialize auth state: {}", e)))?;

    let challenge_id = passkey_service::store_challenge(
        pool,
        Some(user_id),
        None,
        FACE_ID_CHALLENGE_TYPE,
        &state_json,
    )
    .await?;

    Ok(FaceIdBeginResponse {
        challenge_id,
        options: rcr,
    })
}

/// Verify a face-id check-in assertion server-side. Consumes the challenge
/// (which must belong to this user) and verifies the assertion against the
/// user's registered passkeys — a face-id check-in without a live biometric
/// ceremony is rejected rather than trusted.
pub async fn face_id_verify(
    pool: &PgPool,
    webauthn: &Webauthn,
    user_id: Uuid,
    challenge_id: Uuid,
    credential: &PublicKeyCredential,
) -> AppResult<FaceIdVerification> {
    let state_json =
        passkey_challenges::consume_for_user(pool, challenge_id, FACE_ID_CHALLENGE_TYPE, user_id)
            .await?
            .ok_or_else(|| AppError::BadRequest("Face ID challenge expired or not found".into()))?;

    let auth_state: PasskeyAuthentication = serde_json::from_value(state_json)
        .map_err(|e| AppError::Internal(format!("Invalid stored auth state: {}", e)))?;

    let auth_result = webauthn
        .finish_passkey_authentication(credential, &auth_state)
        .map_err(|e| AppError::Unauthorized(format!("Face ID verification failed: {}", e)))?;

    // Persist the updated signature counter, mirroring the login flow (fail closed if removed).
    let passkeys = passkey_service::get_passkey_records_for_user(pool, user_id).await?;
    let (pk_id, _) = passkeys
        .iter()
        .find(|(_, pk)| pk.cred_id() == auth_result.cred_id())
        .ok_or_else(|| AppError::Unauthorized("Passkey credential was removed".into()))?;
    let passkey_id = *pk_id;
    let is_synced = auth_result.backup_eligible();
    passkey_service::update_passkey_after_auth(pool, passkey_id, user_id, &auth_result).await?;

    Ok(FaceIdVerification {
        passkey_id,
        is_synced,
    })
}

// ─── Auto Late Detection ───

/// Determine attendance status from the employee's shift (or the company
/// default schedule). Returns "present" or "late".
///
/// Yesterday's and tomorrow's plans are resolved too, so an overnight shift
/// (e.g. 22:00–07:00) judges a 00:10 arrival against the shift that started
/// yesterday, and an early arrival before a shift starting just after
/// midnight counts as on time. See `shift_rules::arrival_status`.
///
/// Errors propagate: a transient DB failure used to silently degrade every
/// lookup (wrong day-of-week, UTC wall clock, schedule treated as absent),
/// recording a wrong status with no trace. Check-in fails visibly instead —
/// the employee retries with the still-valid QR.
pub(crate) async fn determine_checkin_status(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    tz: &str,
) -> AppResult<String> {
    // Local date and time per the DB clock, in one round trip.
    let (today, now_local) = clock::date_and_time_in_tz(pool, tz).await?;
    let dates = [
        today - time::Duration::days(1),
        today,
        today + time::Duration::days(1),
    ];
    let plans =
        shift_schedule_service::resolve_day_plans(pool, employee_id, company_id, &dates).await?;
    let status =
        shift_rules::arrival_status(today.with_time(now_local), plans[0], plans[1], plans[2]);
    if status == shift_rules::ArrivalStatus::Late
        && attendance_records::has_prior_checkin_same_work_day(pool, employee_id, company_id, tz)
            .await?
    {
        // Only the first real check-in of a shift day counts as late.
        return Ok("present".to_string());
    }
    Ok(status.as_str().to_string())
}

/// Re-check under the employee lock inside the check-in transaction.
pub(super) async fn status_for_locked_checkin(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    company_id: Uuid,
    tz: &str,
    status: &str,
) -> AppResult<String> {
    if status == "late"
        && attendance_records::has_prior_checkin_same_work_day(conn, employee_id, company_id, tz)
            .await?
    {
        Ok("present".to_string())
    } else {
        Ok(status.to_string())
    }
}

// ─── Check In / Check Out ───

pub(crate) fn redact_attendance_for_audit(record: &AttendanceRecord) -> serde_json::Value {
    let mut val = serde_json::to_value(record).unwrap_or_default();
    if let Some(obj) = val.as_object_mut() {
        obj.remove("check_in_session_id");
        obj.remove("check_out_session_id");
        obj.remove("check_in_cookie_id");
        obj.remove("check_out_cookie_id");
    }
    val
}

pub(super) fn push_unique_flag(flags: &mut Vec<String>, flag: &str) {
    if !flags.iter().any(|f| f == flag) {
        flags.push(flag.to_string());
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn record_checkin_with_security(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    method: &str,
    qr_token_id: Option<Uuid>,
    kiosk_minted: bool,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
    ctx: &CheckInContext,
    check_geofence_and_network: bool,
) -> AppResult<AttendanceRecord> {
    let tz = get_company_timezone(pool, company_id).await;
    ensure_no_active_checkin(pool, employee_id, &tz).await?;

    let security = attendance_device_service::get_security_settings(pool, company_id).await?;
    if !security.allow_split_shifts
        && attendance_records::exists_completed_checkin_today(pool, employee_id, &tz).await?
    {
        return Err(AppError::BadRequest(
            "You have already completed a shift today. Split shifts are disabled for this company."
                .into(),
        ));
    }
    let raw_photo = if security.photo_mode == "none" {
        None
    } else {
        ctx.photo_base64
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    if security.photo_mode == "required" && raw_photo.is_none() {
        return Err(AppError::BadRequest(
            "A live check-in photo is required for this company".into(),
        ));
    }

    let (outside_geofence, offsite_network) = if check_geofence_and_network {
        let outside_geofence =
            geofence_service::validate_geofence(pool, company_id, latitude, longitude).await?;
        let offsite_network = attendance_network_service::validate_for_checkin(
            pool,
            company_id,
            employee_id,
            client_ip,
        )
        .await?;
        (outside_geofence, offsite_network)
    } else {
        (false, None)
    };

    let device_outcome = if let Some(user_id) = ctx.user_id {
        attendance_device_service::verify_device_for_action_with_session(
            pool,
            company_id,
            employee_id,
            user_id,
            "check_in",
            ctx.device_proof.as_ref(),
            ctx.session_id,
            ctx.cookie_device_id,
            true,
        )
        .await?
    } else {
        DeviceVerificationOutcome {
            verified_device_id: None,
            is_untrusted: if security.device_mode == "none" {
                None
            } else {
                Some(true)
            },
            cookie_changed: false,
        }
    };

    let status = determine_checkin_status(pool, employee_id, company_id, &tz).await?;

    let mut anomaly_flags = Vec::new();
    if device_outcome.is_untrusted == Some(true) {
        push_unique_flag(&mut anomaly_flags, "untrusted_device");
    }
    if device_outcome.cookie_changed {
        push_unique_flag(&mut anomaly_flags, "device_cookie_changed");
    }
    if ctx.passkey_is_synced {
        push_unique_flag(&mut anomaly_flags, "synced_passkey");
    }
    if let (Some(user_id), Some(session_id)) = (ctx.user_id, ctx.session_id)
        && user_sessions::is_fresh_with_prior_session(pool, user_id, session_id)
            .await
            .unwrap_or(false)
    {
        push_unique_flag(&mut anomaly_flags, "fresh_session");
    }

    let saved_photo = match raw_photo {
        Some(raw) => {
            if attendance_records::count_photos_for_employee_today(
                pool,
                company_id,
                employee_id,
                &tz,
            )
            .await?
                >= MAX_ATTENDANCE_PHOTOS_PER_EMPLOYEE_PER_DAY
            {
                return Err(AppError::BadRequest(
                    "Daily attendance photo limit reached.".into(),
                ));
            }
            Some(store_attendance_photo(pool, company_id, ctx.user_id, raw).await?)
        }
        None => None,
    };
    let photo_url = saved_photo.as_ref().map(|(_, url)| url.as_str());

    let insert_res = insert_checkin(pool, employee_id, &tz, || async {
        let mut tx = pool.begin().await?;
        employees::lock_for_update(&mut *tx, employee_id, company_id).await?;
        let closed_prior_id = auto_close::close_stale_for_employee_in_tx(
            &mut tx,
            company_id,
            employee_id,
            &tz,
        )
        .await?;
        if !security.allow_split_shifts
            && attendance_records::exists_completed_checkin_today(&mut *tx, employee_id, &tz).await?
        {
            return Err(AppError::BadRequest(
                "You have already completed a shift today. Split shifts are disabled for this company."
                    .into(),
            ));
        }

        let mut tx_flags = anomaly_flags.clone();
        let mut shared_other_ids = Vec::new();
        if let Some(cookie_id) = ctx.cookie_device_id {
            shared_other_ids = attendance_records::find_other_employee_records_by_cookie_24h(
                &mut *tx,
                company_id,
                employee_id,
                cookie_id,
            )
            .await?;
            if !shared_other_ids.is_empty() {
                push_unique_flag(&mut tx_flags, "shared_device");
            }
        }

let locked_status = status_for_locked_checkin(
    &mut tx, employee_id, company_id, &tz, &status,
)
.await?;
        let record = attendance_records::insert_checked_in(
            &mut *tx,
            &CheckInInsertParams {
                company_id,
                employee_id,
                method,
                status: &locked_status,
                latitude,
                longitude,
                qr_token_id,
                is_outside_geofence: outside_geofence,
                is_offsite_network: offsite_network,
                session_id: ctx.session_id,
                device_id: device_outcome.verified_device_id,
                cookie_id: ctx.cookie_device_id,
                passkey_id: ctx.passkey_id,
                user_agent: ctx.user_agent.as_deref(),
                is_untrusted_device: device_outcome.is_untrusted,
                anomaly_flags: &tx_flags,
                photo_url,
            },
        )
        .await?;

        if !shared_other_ids.is_empty() {
            attendance_records::append_anomaly_flag(&mut *tx, &shared_other_ids, "shared_device")
                .await?;
        }

        attendance_records::sync_split_session_early_leave(&mut *tx, record.id, &tz, false).await?;

attendance_records::delete_auto_absent_today(&mut *tx, employee_id, &tz).await?;
        if let Some(token_id) = qr_token_id {
            mark_qr_token_consumed(&mut *tx, company_id, token_id, employee_id).await?;
        }
        tx.commit().await?;
        Ok((record, closed_prior_id))
    })
    .await;

    let record = match insert_res {
        Ok((record, closed_prior_id)) => {
            if let Some(closed_id) = closed_prior_id {
                tracing::info!(
                    company_id = %company_id,
                    employee_id = %employee_id,
                    closed_record_id = %closed_id,
                    new_record_id = %record.id,
                    "auto-closed stale prior-day session on new check-in"
                );
                let _ = audit_service::log_action_with_metadata(
                    pool,
                    Some(company_id),
                    ctx.user_id,
                    "auto_close",
                    "attendance_record",
                    Some(closed_id),
                    None,
                    Some(serde_json::json!({
                        "employee_id": employee_id,
                        "auto_closed": true,
                        "replaced_by_record_id": record.id,
                    })),
                    Some("Auto-closed stale prior-day attendance session on new check-in"),
                    None,
                )
                .await;
            }
            if let Some((ref stored_name, ref expected_url)) = saved_photo
                && record.check_in_photo_url.as_deref() != Some(expected_url.as_str())
            {
                cleanup_stored_photo(pool, stored_name).await;
            }
            record
        }
        Err(e) => {
            if let Some((ref stored_name, _)) = saved_photo {
                cleanup_stored_photo(pool, stored_name).await;
            }
            return Err(e);
        }
    };

    let geofence_anchored =
        crate::services::geofence_service::geofence_anchor(pool, company_id, latitude, longitude)
            .await
            .unwrap_or(false);
    observe_network(
        pool,
        company_id,
        employee_id,
        client_ip,
        kiosk_minted || geofence_anchored,
    )
    .await;
    Ok(record)
}

pub async fn check_in_qr(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    token: &str,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
) -> AppResult<AttendanceRecord> {
    check_in_qr_with_context(
        pool,
        employee_id,
        company_id,
        token,
        latitude,
        longitude,
        client_ip,
        &CheckInContext::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn check_in_qr_with_context(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    token: &str,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
    ctx: &CheckInContext,
) -> AppResult<AttendanceRecord> {
    // Validate the QR token first so expired/revoked tokens fail fast without
    // running geofence or network checks or counting against denied_count.
    let (token_id, kiosk_id) =
        validate_qr_token_details(pool, token, company_id, employee_id, ctx.user_id).await?;
    match record_checkin_with_security(
        pool,
        employee_id,
        company_id,
        "qr_code",
        Some(token_id),
        kiosk_id.is_some(),
        latitude,
        longitude,
        client_ip,
        ctx,
        true,
    )
    .await
    {
        Ok(record) => Ok(record),
        Err(err) => {
            if let Some(reason) = classify_qr_checkin_reject_reason(&err) {
                log_qr_rejection(
                    reason,
                    ctx.user_id,
                    Some(company_id),
                    kiosk_id,
                    Some(&qr_token_prefix(token)),
                );
            }
            Err(err)
        }
    }
}

/// Record the observation, swallowing failures — learning is evidence
/// gathering, and losing a data point must never fail a real check-in.
pub(super) async fn observe_network(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    client_ip: Option<IpAddr>,
    anchored: bool,
) {
    if let Err(e) =
        attendance_network_service::observe(pool, company_id, employee_id, client_ip, anchored)
            .await
    {
        tracing::warn!("Failed to record attendance network observation: {}", e);
    }
}

pub async fn check_in_face_id(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
) -> AppResult<AttendanceRecord> {
    check_in_face_id_with_context(
        pool,
        employee_id,
        company_id,
        latitude,
        longitude,
        client_ip,
        &CheckInContext::default(),
    )
    .await
}

pub async fn check_in_face_id_with_context(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
    ctx: &CheckInContext,
) -> AppResult<AttendanceRecord> {
    record_checkin_with_security(
        pool,
        employee_id,
        company_id,
        "face_id",
        None,
        false,
        latitude,
        longitude,
        client_ip,
        ctx,
        true,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn check_in_qr_face_id(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    token: &str,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
    ctx: &CheckInContext,
) -> AppResult<AttendanceRecord> {
    let (token_id, kiosk_id) =
        validate_qr_token_details(pool, token, company_id, employee_id, ctx.user_id).await?;
    match record_checkin_with_security(
        pool,
        employee_id,
        company_id,
        "qr_and_face_id",
        Some(token_id),
        kiosk_id.is_some(),
        latitude,
        longitude,
        client_ip,
        ctx,
        true,
    )
    .await
    {
        Ok(record) => Ok(record),
        Err(err) => {
            if let Some(reason) = classify_qr_checkin_reject_reason(&err) {
                log_qr_rejection(
                    reason,
                    ctx.user_id,
                    Some(company_id),
                    kiosk_id,
                    Some(&qr_token_prefix(token)),
                );
            }
            Err(err)
        }
    }
}

/// Run a check-in insert closure, translating the one-open-session and QR replay
/// unique violations into domain-specific errors.
pub(super) async fn insert_checkin<F, Fut>(
    pool: &PgPool,
    employee_id: Uuid,
    tz: &str,
    insert: F,
) -> AppResult<(AttendanceRecord, Option<Uuid>)>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = AppResult<(AttendanceRecord, Option<Uuid>)>>,
{
    match insert().await {
        Ok(res) => Ok(res),
        Err(AppError::Database(sqlx::Error::Database(db_err)))
            if db_err.code().as_deref() == Some("23505") =>
        {
            if db_err.constraint() == Some("attendance_records_employee_qr_token_uidx") {
                return Err(AppError::Conflict(
                    "This QR code has already been used for check-in.".into(),
                ));
            }
            if db_err.constraint() == Some("attendance_one_open_per_employee") {
                return Ok((
                    resolve_open_checkin_conflict(pool, employee_id, tz).await?,
                    None,
                ));
            }
            Err(AppError::Database(sqlx::Error::Database(db_err)))
        }
        Err(e) => Err(e),
    }
}

pub async fn check_out(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
) -> AppResult<AttendanceRecord> {
    check_out_with_context(
        pool,
        employee_id,
        company_id,
        latitude,
        longitude,
        client_ip,
        &CheckInContext::default(),
    )
    .await
}

pub async fn check_out_with_context(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    latitude: Option<f64>,
    longitude: Option<f64>,
    client_ip: Option<IpAddr>,
    ctx: &CheckInContext,
) -> AppResult<AttendanceRecord> {
    // Never blocks: an off-site (or GPS-less) check-out is flagged for admin
    // review instead of refused, so employees cannot be trapped in an open
    // session that only an admin correction can close.
    let outside_geofence =
        geofence_service::flag_geofence_for_checkout(pool, company_id, latitude, longitude).await?;

    let offsite_network =
        attendance_network_service::flag_for_checkout(pool, company_id, client_ip).await?;

    let max_overtime_hours = settings_service::overtime_settings(pool, company_id)
        .await
        .max_overtime_hours_per_day;
    let tz = get_company_timezone(pool, company_id).await;

    let open_row = attendance_records::find_latest_open_24h(pool, employee_id, company_id).await?;
    let Some(open) = open_row else {
        return match attendance_records::find_open_with_local_date(pool, employee_id, &tz).await? {
            Some(info)
                if info.record.company_id == company_id
                    && ctx
                        .expected_record_id
                        .is_none_or(|expected| expected == info.record.id) =>
            {
                Err(AppError::BadRequest(format!(
                    "Your session from {} is more than 24 hours old and can no longer be closed here. Ask an administrator to correct it.",
                    info.local_date
                )))
            }
            Some(_) if ctx.expected_record_id.is_some() => Err(AppError::Conflict(
                "Your previous check-in session was already closed. Refresh attendance to see your current status."
                    .into(),
            )),
            _ => Err(AppError::BadRequest(
                "No active check-in found. Please check in before checking out.".into(),
            )),
        };
    };
    if let Some(expected_id) = ctx.expected_record_id
        && open.id != expected_id
    {
        return Err(AppError::Conflict(
            "Your previous check-in session was already closed. Refresh attendance to see your current status."
                .into(),
        ));
    }
    let target_record_id = ctx.expected_record_id.unwrap_or(open.id);

    let device_outcome = if let Some(user_id) = ctx.user_id {
        attendance_device_service::verify_device_for_action_with_session(
            pool,
            company_id,
            employee_id,
            user_id,
            "check_out",
            ctx.device_proof.as_ref(),
            ctx.session_id,
            ctx.cookie_device_id,
            false,
        )
        .await?
    } else {
        DeviceVerificationOutcome {
            verified_device_id: None,
            is_untrusted: None,
            cookie_changed: false,
        }
    };

    let mut checkout_flags = Vec::new();
    if device_outcome.is_untrusted == Some(true) {
        push_unique_flag(&mut checkout_flags, "untrusted_device");
    }
    if device_outcome.cookie_changed {
        push_unique_flag(&mut checkout_flags, "device_cookie_changed");
    }
    if let Some(in_dev) = open.check_in_device_id {
        if device_outcome.verified_device_id != Some(in_dev) {
            push_unique_flag(&mut checkout_flags, "device_mismatch");
        }
    } else if let (Some(in_cookie), Some(out_cookie)) =
        (open.check_in_cookie_id, ctx.cookie_device_id)
        && in_cookie != out_cookie
    {
        push_unique_flag(&mut checkout_flags, "device_mismatch");
    }

    let security = attendance_device_service::get_security_settings(pool, company_id).await?;
    let raw_photo = if security.photo_mode == "none" {
        None
    } else {
        ctx.photo_base64
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let saved_photo = match raw_photo {
        Some(raw) => {
            if attendance_records::count_photos_for_employee_today(
                pool,
                company_id,
                employee_id,
                &tz,
            )
            .await?
                >= MAX_ATTENDANCE_PHOTOS_PER_EMPLOYEE_PER_DAY
            {
                return Err(AppError::BadRequest(
                    "Daily attendance photo limit reached.".into(),
                ));
            }
            Some(store_attendance_photo(pool, company_id, ctx.user_id, raw).await?)
        }
        None => None,
    };
    let photo_url = saved_photo.as_ref().map(|(_, url)| url.as_str());

    let tx_outcome: AppResult<Option<AttendanceRecord>> = async {
        let mut tx = pool.begin().await?;
        let mut shared_other_ids = Vec::new();
        if let Some(cookie_id) = ctx.cookie_device_id {
            shared_other_ids = attendance_records::find_other_employee_records_by_cookie_24h(
                &mut *tx,
                company_id,
                employee_id,
                cookie_id,
            )
            .await?;
            if !shared_other_ids.is_empty() {
                push_unique_flag(&mut checkout_flags, "shared_device");
            }
        }

        let updated = attendance_records::check_out_with_context(
            &mut tx,
            &CheckOutUpdateParams {
                employee_id,
                expected_record_id: Some(target_record_id),
                latitude,
                longitude,
                company_id,
                tz: &tz,
                outside_geofence,
                offsite_network,
                max_overtime_hours,
                session_id: ctx.session_id,
                device_id: device_outcome.verified_device_id,
                cookie_id: ctx.cookie_device_id,
                user_agent: ctx.user_agent.as_deref(),
                untrusted_device: device_outcome.is_untrusted == Some(true),
                anomaly_flags: &checkout_flags,
                photo_url,
            },
        )
        .await?;

        if let Some(mut record) = updated {
            record.early_leave_minutes =
                attendance_records::refresh_early_leave(&mut *tx, record.id, &tz).await?;
            if !shared_other_ids.is_empty() {
                attendance_records::append_anomaly_flag(
                    &mut *tx,
                    &shared_other_ids,
                    "shared_device",
                )
                .await?;
            }
            tx.commit().await?;
            return Ok(Some(record));
        }

        Ok(None)
    }
    .await;

    match tx_outcome {
        Ok(Some(record)) => {
            if let Some((ref stored_name, ref expected_url)) = saved_photo
                && record.check_out_photo_url.as_deref() != Some(expected_url.as_str())
            {
                cleanup_stored_photo(pool, stored_name).await;
            }
            return Ok(record);
        }
        Ok(None) => {
            if let Some((ref stored_name, _)) = saved_photo {
                cleanup_stored_photo(pool, stored_name).await;
            }
        }
        Err(err) => {
            if let Some((ref stored_name, _)) = saved_photo {
                cleanup_stored_photo(pool, stored_name).await;
            }
            return Err(err);
        }
    }

    let tz = get_company_timezone(pool, company_id).await;
    match attendance_records::find_open_with_local_date(pool, employee_id, &tz).await? {
        Some(info) if info.record.id == target_record_id && info.record.company_id == company_id => {
            Err(AppError::BadRequest(format!(
                "Your session from {} is more than 24 hours old and can no longer be closed here. Ask an administrator to correct it.",
                info.local_date
            )))
        }
        _ => Err(AppError::Conflict(
            "Your previous check-in session was already closed. Refresh attendance to see your current status."
                .into(),
        )),
    }
}

/// Prevent double check-in on the same calendar day (using company timezone)
/// Resolves a unique-index violation on `attendance_one_open_per_employee`.
///
/// A same-day double-tap is a genuine race, so returning the existing record is
/// right. An open record left over from an earlier day is not: the pre-check
/// `ensure_no_active_checkin` only looks at *today*, so that stale row silently
/// blocks today's INSERT. Distinguish a session still inside the 24-hour
/// employee checkout window from one that is already `>= 24 hours` old so the
/// employee never receives an impossible checkout instruction.
pub(super) async fn resolve_open_checkin_conflict(
    pool: &PgPool,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<AttendanceRecord> {
    let info = attendance_records::find_open_with_local_date(pool, employee_id, tz)
        .await?
        .ok_or_else(|| AppError::BadRequest("You already have an active check-in.".into()))?;

    if info.is_today {
        return Ok(info.record);
    }

    if info.is_older_than_24h {
        return Err(AppError::BadRequest(format!(
            "Your session from {} is more than 24 hours old and can no longer be closed here. Ask an administrator to correct it.",
            info.local_date
        )));
    }

    Err(AppError::BadRequest(format!(
        "You have a check-in from {} that was never checked out. Check out from that session, or ask an administrator to correct it, before checking in today.",
        info.local_date
    )))
}

pub(super) async fn ensure_no_active_checkin(
    pool: &PgPool,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<()> {
    if attendance_records::exists_active_checkin_today(pool, employee_id, tz).await? {
        return Err(AppError::BadRequest(
            "You have already checked in today. Please check out first.".into(),
        ));
    }
    Ok(())
}
