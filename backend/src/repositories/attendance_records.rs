//! Data access for the `attendance_records` table.
//!
//! NOTE: several query strings carry indentation matched to the byte-exact SQL in the
//! offline `.sqlx` cache (hashing is whitespace-sensitive). Do not reflow them.

use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::core::error::AppResult;
use crate::models::attendance::AttendanceRecord;

pub struct CheckInInsertParams<'a> {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub method: &'a str,
    pub status: &'a str,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub qr_token_id: Option<Uuid>,
    pub is_outside_geofence: bool,
    pub is_offsite_network: Option<bool>,
    pub session_id: Option<Uuid>,
    pub device_id: Option<Uuid>,
    pub cookie_id: Option<Uuid>,
    pub passkey_id: Option<Uuid>,
    pub user_agent: Option<&'a str>,
    pub is_untrusted_device: Option<bool>,
    pub anomaly_flags: &'a [String],
    pub photo_url: Option<&'a str>,
}

pub async fn insert_checked_in(
    executor: impl Executor<'_, Database = Postgres>,
    params: &CheckInInsertParams<'_>,
) -> AppResult<AttendanceRecord> {
    let record = sqlx::query_as!(
        AttendanceRecord,
        r#"INSERT INTO attendance_records
           (company_id, employee_id, method, status, latitude, longitude, qr_token_id,
            is_outside_geofence, is_offsite_network,
            check_in_session_id, check_in_device_id, check_in_cookie_id, check_in_passkey_id,
            check_in_user_agent, is_untrusted_device, anomaly_flags, check_in_photo_url)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
           RETURNING id, company_id, employee_id, check_in_at, check_out_at, method, status,
                     latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                     created_by, hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
                     check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                     check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                     check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                     check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                     created_at, updated_at"#,
        params.company_id,
        params.employee_id,
        params.method,
        params.status,
        params.latitude,
        params.longitude,
        params.qr_token_id,
        params.is_outside_geofence,
        params.is_offsite_network,
        params.session_id,
        params.device_id,
        params.cookie_id,
        params.passkey_id,
        params.user_agent,
        params.is_untrusted_device,
        params.anomaly_flags,
        params.photo_url,
    )
    .fetch_one(executor)
    .await?;
    Ok(record)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_qr(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    status: &str,
    latitude: Option<f64>,
    longitude: Option<f64>,
    qr_token_id: Uuid,
    is_outside_geofence: bool,
    is_offsite_network: Option<bool>,
) -> AppResult<AttendanceRecord> {
    insert_checked_in(
        executor,
        &CheckInInsertParams {
            company_id,
            employee_id,
            method: "qr_code",
            status,
            latitude,
            longitude,
            qr_token_id: Some(qr_token_id),
            is_outside_geofence,
            is_offsite_network,
            session_id: None,
            device_id: None,
            cookie_id: None,
            passkey_id: None,
            user_agent: None,
            is_untrusted_device: None,
            anomaly_flags: &[],
            photo_url: None,
        },
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_face(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    status: &str,
    latitude: Option<f64>,
    longitude: Option<f64>,
    is_outside_geofence: bool,
    is_offsite_network: Option<bool>,
) -> AppResult<AttendanceRecord> {
    insert_checked_in(
        executor,
        &CheckInInsertParams {
            company_id,
            employee_id,
            method: "face_id",
            status,
            latitude,
            longitude,
            qr_token_id: None,
            is_outside_geofence,
            is_offsite_network,
            session_id: None,
            device_id: None,
            cookie_id: None,
            passkey_id: None,
            user_agent: None,
            is_untrusted_device: None,
            anomaly_flags: &[],
            photo_url: None,
        },
    )
    .await
}

pub struct CheckOutUpdateParams<'a> {
    pub employee_id: Uuid,
    pub expected_record_id: Option<Uuid>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub company_id: Uuid,
    pub tz: &'a str,
    pub outside_geofence: bool,
    pub offsite_network: bool,
    pub max_overtime_hours: rust_decimal::Decimal,
    pub session_id: Option<Uuid>,
    pub device_id: Option<Uuid>,
    pub cookie_id: Option<Uuid>,
    pub user_agent: Option<&'a str>,
    pub untrusted_device: bool,
    pub anomaly_flags: &'a [String],
    pub photo_url: Option<&'a str>,
}

pub async fn count_photos_for_employee_today(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<i64> {
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) FILTER (WHERE check_in_photo_url IS NOT NULL)::bigint
                + COUNT(*) FILTER (WHERE check_out_photo_url IS NOT NULL)::bigint AS "count!"
           FROM attendance_records
           WHERE company_id = $1
             AND employee_id = $2
             AND check_in_at >= ((NOW() AT TIME ZONE $3)::date::timestamp AT TIME ZONE $3)
             AND check_in_at < (((NOW() AT TIME ZONE $3)::date + 1)::timestamp AT TIME ZONE $3)"#,
        company_id,
        employee_id,
        tz,
    )
    .fetch_one(executor)
    .await?;
    Ok(count)
}

/// Close the most recent open check-in within 24h (handles overnight shifts), computing
/// hours worked and overtime against the company's default schedule.
/// Must be called inside a transaction (`&mut PgConnection`) so `FOR UPDATE` serializes
/// against concurrent `start_break` calls before closing open breaks.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub async fn check_out(
    conn: &mut sqlx::PgConnection,
    employee_id: Uuid,
    latitude: Option<f64>,
    longitude: Option<f64>,
    company_id: Uuid,
    tz: &str,
    outside_geofence: bool,
    offsite_network: bool,
    max_overtime_hours: rust_decimal::Decimal,
) -> AppResult<Option<AttendanceRecord>> {
    check_out_with_context(
        conn,
        &CheckOutUpdateParams {
            employee_id,
            expected_record_id: None,
            latitude,
            longitude,
            company_id,
            tz,
            outside_geofence,
            offsite_network,
            max_overtime_hours,
            session_id: None,
            device_id: None,
            cookie_id: None,
            user_agent: None,
            untrusted_device: false,
            anomaly_flags: &[],
            photo_url: None,
        },
    )
    .await
}

pub async fn check_out_with_context(
    conn: &mut sqlx::PgConnection,
    params: &CheckOutUpdateParams<'_>,
) -> AppResult<Option<AttendanceRecord>> {
    let locked = sqlx::query!(
        r#"SELECT id,
                  DATE(check_in_at AT TIME ZONE $3) AS "local_date!",
                  ROUND(EXTRACT(EPOCH FROM (NOW() - check_in_at)) / 3600.0, 2) AS "elapsed_hours!"
           FROM attendance_records
           WHERE employee_id = $1
             AND company_id = $2
             AND ($4::uuid IS NULL OR id = $4)
             AND check_out_at IS NULL
             AND check_in_at > NOW() - INTERVAL '24 hours'
             AND check_in_at <= NOW()
           ORDER BY check_in_at DESC
           LIMIT 1
           FOR UPDATE"#,
        params.employee_id,
        params.company_id,
        params.tz,
        params.expected_record_id,
    )
    .fetch_optional(&mut *conn)
    .await?;

    let Some(open) = locked else {
        return Ok(None);
    };

    sqlx::query!(
        r#"UPDATE attendance_breaks
           SET ended_at = NOW()
           WHERE attendance_record_id = $1
             AND company_id = $2
             AND ended_at IS NULL"#,
        open.id,
        params.company_id,
    )
    .execute(&mut *conn)
    .await?;

    let record = sqlx::query_as!(
        AttendanceRecord,
        r#"WITH open_record AS (
               SELECT $1::uuid AS id,
                      $4::uuid AS company_id,
                      $16::uuid AS employee_id,
                      $17::date AS local_date,
                      $18::numeric AS elapsed_hours
           ),
           logged_breaks AS (
               SELECT open_record.id AS record_id,
                      COALESCE(
                          SUM(
                              EXTRACT(EPOCH FROM (ab.ended_at - ab.started_at)) / 3600.0
                          ) FILTER (WHERE ab.ended_at IS NOT NULL),
                          0::numeric
                      ) AS logged_break_hours
               FROM open_record
               LEFT JOIN attendance_breaks ab
                 ON ab.attendance_record_id = open_record.id
                AND ab.company_id = open_record.company_id
               GROUP BY open_record.id
           ),
           prior_day AS (
               SELECT COALESCE(c.allow_split_shifts, FALSE) AS allow_split_shifts,
                      COALESCE(SUM(ar_prev.hours_worked), 0::numeric) AS prior_net_hours,
                      COALESCE(SUM(ar_prev.overtime_hours), 0::numeric) AS prior_ot_hours
               FROM open_record
               JOIN companies c ON c.id = open_record.company_id
               LEFT JOIN attendance_records ar_prev
                 ON ar_prev.company_id = open_record.company_id
                AND ar_prev.employee_id = open_record.employee_id
                AND ar_prev.id <> open_record.id
                AND ar_prev.check_out_at IS NOT NULL
                AND ar_prev.status <> 'absent'
                AND ar_prev.check_in_at >= (open_record.local_date::timestamp AT TIME ZONE $15)
                AND ar_prev.check_in_at < ((open_record.local_date + 1)::timestamp AT TIME ZONE $15)
               GROUP BY c.allow_split_shifts
           ),
           src AS (
               SELECT open_record.id,
                      GREATEST(
                          0::numeric,
                          ROUND(open_record.elapsed_hours - COALESCE(lb.logged_break_hours, 0::numeric), 2)
                      ) AS net_worked_hours,
                      COALESCE(pd.allow_split_shifts, FALSE) AS allow_split_shifts,
                      COALESCE(pd.prior_net_hours, 0::numeric) AS prior_net_hours,
                      COALESCE(ews.is_active, FALSE) AND COALESCE(ews.is_day_off, FALSE) AS is_day_off,
                      COALESCE(ews.is_open, FALSE) AS is_open,
                      ws.half_day_hours,
                      LEAST(
                          GREATEST(
                              0::numeric,
                              ROUND(open_record.elapsed_hours - COALESCE(lb.logged_break_hours, 0::numeric), 2)
                          ),
                          GREATEST(
                              0::numeric,
                              CASE
                                  WHEN COALESCE(ews.is_active, FALSE) AND COALESCE(ews.is_day_off, FALSE) THEN
                                      CASE
                                          WHEN COALESCE(pd.allow_split_shifts, FALSE) AND COALESCE(pd.prior_net_hours, 0::numeric) > 0::numeric THEN
                                              ROUND(
                                                  COALESCE(pd.prior_net_hours, 0::numeric)
                                                  + GREATEST(0::numeric, open_record.elapsed_hours - COALESCE(lb.logged_break_hours, 0::numeric))
                                                  - COALESCE(pd.prior_ot_hours, 0::numeric),
                                                  2
                                              )
                                          ELSE
                                              ROUND(GREATEST(0::numeric, open_record.elapsed_hours - COALESCE(lb.logged_break_hours, 0::numeric)), 2)
                                      END
                                  WHEN COALESCE(pd.allow_split_shifts, FALSE) AND COALESCE(pd.prior_net_hours, 0::numeric) > 0::numeric THEN
                                      ROUND(
                                          GREATEST(
                                              0::numeric,
                                              (
                                                  COALESCE(pd.prior_net_hours, 0::numeric)
                                                  + GREATEST(0::numeric, open_record.elapsed_hours - COALESCE(lb.logged_break_hours, 0::numeric))
                                              )
                                              - GREATEST(0::numeric, sched.shift_span_hours - sched.break_hours)
                                          ) - COALESCE(pd.prior_ot_hours, 0::numeric),
                                          2
                                      )
                                  ELSE
                                      ROUND(
                                          GREATEST(
                                              0::numeric,
                                              open_record.elapsed_hours - GREATEST(sched.break_hours, COALESCE(lb.logged_break_hours, 0::numeric))
                                          )
                                          - GREATEST(0::numeric, sched.shift_span_hours - sched.break_hours),
                                          2
                                      )
                              END
                          )
                      ) AS overtime_hours
               FROM open_record
               CROSS JOIN prior_day pd
               LEFT JOIN logged_breaks lb ON lb.record_id = open_record.id
               LEFT JOIN LATERAL effective_employee_shift(open_record.employee_id, open_record.local_date) ews ON TRUE
               LEFT JOIN shift_templates st ON st.id = ews.shift_template_id
               LEFT JOIN LATERAL (
                   SELECT ws.unpaid_break_minutes, ws.start_time, ws.end_time, ws.half_day_hours
                   FROM company_work_schedules ws
                   WHERE ws.company_id = open_record.company_id AND ws.is_default = TRUE
                   LIMIT 1
               ) ws ON TRUE
               LEFT JOIN LATERAL (
                   SELECT
                       COALESCE(st.unpaid_break_minutes, ws.unpaid_break_minutes, 0)::numeric / 60.0 AS break_hours,
                       CASE
                           WHEN COALESCE(ews.is_active, FALSE) AND COALESCE(ews.is_day_off, FALSE) THEN 0::numeric
                           WHEN COALESCE(ews.is_active, FALSE) AND NOT COALESCE(ews.is_open, FALSE) THEN
                               MOD(EXTRACT(EPOCH FROM (ews.end_time - ews.start_time))::numeric + 86400, 86400) / 3600.0
                           ELSE
                               COALESCE(MOD(EXTRACT(EPOCH FROM (ws.end_time - ws.start_time))::numeric + 86400, 86400) / 3600.0, 9::numeric)
                       END AS shift_span_hours
               ) sched ON TRUE
           )
           UPDATE attendance_records ar
           SET check_out_at = NOW(),
               checkout_latitude = $2,
               checkout_longitude = $3,
               is_outside_geofence = (COALESCE(ar.is_outside_geofence, FALSE) OR $5),
               is_offsite_network = CASE
                   WHEN $6 THEN TRUE
                   ELSE ar.is_offsite_network
               END,
               check_out_session_id = $8,
               check_out_device_id = $9,
               check_out_cookie_id = $10,
               check_out_user_agent = $11,
               is_untrusted_device = CASE
                   WHEN $12 THEN TRUE
                   ELSE ar.is_untrusted_device
               END,
               anomaly_flags = ARRAY(
                   SELECT DISTINCT f
                   FROM unnest(
                       ar.anomaly_flags
                       || $13::text[]
                       || CASE
                           WHEN src.overtime_hours > $7 THEN ARRAY['overtime_exceeded_daily_cap']::text[]
                           ELSE ARRAY[]::text[]
                       END
                   ) AS f
                   ORDER BY f
               ),
               check_out_photo_url = COALESCE($14, ar.check_out_photo_url),
               hours_worked = src.net_worked_hours,
               status = CASE
                   WHEN ar.status = 'present'
                     AND NOT COALESCE(src.is_day_off, FALSE)
                     AND NOT COALESCE(src.is_open, FALSE)
                     AND COALESCE(src.half_day_hours, 0::numeric) > 0::numeric
                     AND (
                         CASE
                             WHEN src.allow_split_shifts THEN src.prior_net_hours + src.net_worked_hours
                             ELSE src.net_worked_hours
                         END
                     ) < src.half_day_hours
                   THEN 'half_day'
                   ELSE ar.status
               END,
               overtime_hours = CASE
                   WHEN (COALESCE(ar.is_outside_geofence, FALSE) OR $5)
                     OR (COALESCE(ar.is_offsite_network, FALSE) OR $6)
                     OR src.overtime_hours > $7 THEN NULL
                   ELSE src.overtime_hours
               END,
               updated_at = NOW()
           FROM src
           WHERE ar.id = src.id AND ar.check_out_at IS NULL
           RETURNING ar.id, ar.company_id, ar.employee_id, ar.check_in_at, ar.check_out_at,
                     ar.method, ar.status, ar.latitude, ar.longitude, ar.checkout_latitude,
                     ar.checkout_longitude, ar.notes, ar.qr_token_id, ar.created_by,
                     ar.hours_worked, ar.overtime_hours, ar.is_outside_geofence,
                     ar.is_offsite_network,
                     ar.check_in_session_id, ar.check_out_session_id, ar.check_in_device_id, ar.check_out_device_id,
                     ar.check_in_cookie_id, ar.check_out_cookie_id, ar.check_in_passkey_id,
                     ar.check_in_user_agent, ar.check_out_user_agent, ar.is_untrusted_device, ar.anomaly_flags,
                     ar.check_in_photo_url, ar.check_out_photo_url, ar.check_in_photo_purged_at, ar.check_out_photo_purged_at,
                     ar.auto_closed_at, ar.early_leave_minutes,
                     ar.created_at, ar.updated_at"#,
        open.id,
        params.latitude,
        params.longitude,
        params.company_id,
        params.outside_geofence,
        params.offsite_network,
        params.max_overtime_hours,
        params.session_id,
        params.device_id,
        params.cookie_id,
        params.user_agent,
        params.untrusted_device,
        params.anomaly_flags,
        params.photo_url,
        params.tz,
        params.employee_id,
        open.local_date,
        open.elapsed_hours,
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(record)
}

/// Find the employee's most recent open check-in within the last 24 hours (used
/// before check-out to evaluate device mismatch).
pub async fn find_latest_open_24h(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<AttendanceRecord>> {
    let record = sqlx::query_as!(
        AttendanceRecord,
        r#"SELECT id, company_id, employee_id, check_in_at, check_out_at, method, status,
                  latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                  created_by, hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
                  check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                  check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                  check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                  check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                  created_at, updated_at
           FROM attendance_records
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
    Ok(record)
}

/// Find records belonging to other employees in the same company that used
/// `cookie_id` within the last 24 hours (shared-device detection).
pub async fn find_other_employee_records_by_cookie_24h(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    exclude_employee_id: Uuid,
    cookie_id: Uuid,
) -> AppResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"SELECT id
           FROM attendance_records
           WHERE company_id = $1
             AND employee_id <> $2
             AND (
                 (check_in_cookie_id = $3 AND check_in_at > NOW() - INTERVAL '24 hours')
                 OR (check_out_cookie_id = $3 AND check_out_at > NOW() - INTERVAL '24 hours')
             )"#,
        company_id,
        exclude_employee_id,
        cookie_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(ids)
}

/// Append a single anomaly flag onto existing record(s) without duplicating.
pub async fn append_anomaly_flag(
    executor: impl Executor<'_, Database = Postgres>,
    record_ids: &[Uuid],
    flag: &str,
) -> AppResult<()> {
    if record_ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"UPDATE attendance_records
           SET anomaly_flags = CASE
                   WHEN $2 = ANY(anomaly_flags) THEN anomaly_flags
                   ELSE array_append(anomaly_flags, $2)
               END,
               updated_at = NOW()
           WHERE id = ANY($1)"#,
        record_ids,
        flag,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Clear expired check-in / check-out attendance photos per each company's
/// `attendance_photo_retention_days` policy, remove matching `uploaded_files`
/// ownership rows, and return stored file names to unlink from disk.
pub async fn purge_expired_photos(
    executor: impl Executor<'_, Database = Postgres>,
) -> AppResult<Vec<String>> {
    let names = sqlx::query_scalar!(
        r#"WITH expired_in AS (
               SELECT ar.id, ar.company_id, substring(ar.check_in_photo_url FROM 14) AS stored_name
               FROM attendance_records ar
               JOIN companies c ON c.id = ar.company_id
               WHERE ar.check_in_photo_url IS NOT NULL
                 AND ar.check_in_at < NOW() - make_interval(days => c.attendance_photo_retention_days)
           ),
           expired_out AS (
               SELECT ar.id, ar.company_id, substring(ar.check_out_photo_url FROM 14) AS stored_name
               FROM attendance_records ar
               JOIN companies c ON c.id = ar.company_id
               WHERE ar.check_out_photo_url IS NOT NULL
                 AND COALESCE(ar.check_out_at, ar.check_in_at) < NOW() - make_interval(days => c.attendance_photo_retention_days)
           ),
           updated AS (
               UPDATE attendance_records ar
               SET check_in_photo_url = CASE
                       WHEN ar.id IN (SELECT id FROM expired_in) THEN NULL
                       ELSE ar.check_in_photo_url
                   END,
                   check_in_photo_purged_at = CASE
                       WHEN ar.id IN (SELECT id FROM expired_in) THEN NOW()
                       ELSE ar.check_in_photo_purged_at
                   END,
                   check_out_photo_url = CASE
                       WHEN ar.id IN (SELECT id FROM expired_out) THEN NULL
                       ELSE ar.check_out_photo_url
                   END,
                   check_out_photo_purged_at = CASE
                       WHEN ar.id IN (SELECT id FROM expired_out) THEN NOW()
                       ELSE ar.check_out_photo_purged_at
                   END,
                   updated_at = NOW()
               WHERE ar.id IN (SELECT id FROM expired_in UNION SELECT id FROM expired_out)
               RETURNING ar.id
           ),
           to_remove AS (
               SELECT company_id, stored_name FROM expired_in WHERE stored_name IS NOT NULL
               UNION
               SELECT company_id, stored_name FROM expired_out WHERE stored_name IS NOT NULL
           ),
           deleted_uploads AS (
               DELETE FROM uploaded_files uf
               USING to_remove tr
               WHERE uf.company_id = tr.company_id
                 AND uf.stored_name = tr.stored_name
                 AND NOT EXISTS (
                     SELECT 1 FROM claims c
                     WHERE c.company_id = uf.company_id
                       AND c.receipt_url = '/api/uploads/' || uf.stored_name
                 )
                 AND NOT EXISTS (
                     SELECT 1 FROM leave_requests lr
                     WHERE lr.company_id = uf.company_id
                       AND lr.attachment_url = '/api/uploads/' || uf.stored_name
                 )
                 AND NOT EXISTS (
                     SELECT 1 FROM documents d
                     WHERE d.company_id = uf.company_id
                       AND d.file_url = '/api/uploads/' || uf.stored_name
                       AND d.deleted_at IS NULL
                 )
                 AND NOT EXISTS (
                     SELECT 1 FROM companies co
                     WHERE co.id = uf.company_id
                       AND co.logo_url = '/api/uploads/' || uf.stored_name
                 )
               RETURNING uf.stored_name
           )
           SELECT tr.stored_name AS "stored_name!"
           FROM to_remove tr
           WHERE (EXISTS (SELECT 1 FROM updated LIMIT 1) OR EXISTS (SELECT 1 FROM deleted_uploads LIMIT 1))
             AND NOT EXISTS (
                 SELECT 1 FROM claims c
                 WHERE c.company_id = tr.company_id
                   AND c.receipt_url = '/api/uploads/' || tr.stored_name
             )
             AND NOT EXISTS (
                 SELECT 1 FROM leave_requests lr
                 WHERE lr.company_id = tr.company_id
                   AND lr.attachment_url = '/api/uploads/' || tr.stored_name
             )
             AND NOT EXISTS (
                 SELECT 1 FROM documents d
                 WHERE d.company_id = tr.company_id
                   AND d.file_url = '/api/uploads/' || tr.stored_name
                   AND d.deleted_at IS NULL
             )
             AND NOT EXISTS (
                 SELECT 1 FROM companies co
                 WHERE co.id = tr.company_id
                   AND co.logo_url = '/api/uploads/' || tr.stored_name
             )"#,
    )
    .fetch_all(executor)
    .await?;
    Ok(names)
}

pub struct OpenAttendanceInfo {
    pub record: AttendanceRecord,
    pub local_date: time::Date,
    pub is_today: bool,
    pub is_older_than_24h: bool,
}

/// The employee's open record together with its local calendar date and DB-clock
/// age flags, so callers can tell a same-day double-tap from a prior-day session
/// still inside vs outside the 24-hour checkout window.
pub async fn find_open_with_local_date(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<Option<OpenAttendanceInfo>> {
    let row = sqlx::query!(
        r#"SELECT id, company_id, employee_id, check_in_at, check_out_at, method, status,
                  latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                  created_by, hours_worked, overtime_hours, is_outside_geofence,
                  is_offsite_network,
                  check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                  check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                  check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                  check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                  created_at, updated_at,
                  DATE(check_in_at AT TIME ZONE $2) AS "local_date!",
                  (DATE(check_in_at AT TIME ZONE $2) = DATE(NOW() AT TIME ZONE $2)) AS "is_today!",
                  (check_in_at <= NOW() - INTERVAL '24 hours') AS "is_older_than_24h!"
           FROM attendance_records
           WHERE employee_id = $1 AND check_out_at IS NULL
           LIMIT 1"#,
        employee_id,
        tz,
    )
    .fetch_optional(executor)
    .await?;

    Ok(row.map(|r| OpenAttendanceInfo {
        record: AttendanceRecord {
            id: r.id,
            company_id: r.company_id,
            employee_id: r.employee_id,
            check_in_at: r.check_in_at,
            check_out_at: r.check_out_at,
            method: r.method,
            status: r.status,
            latitude: r.latitude,
            longitude: r.longitude,
            checkout_latitude: r.checkout_latitude,
            checkout_longitude: r.checkout_longitude,
            notes: r.notes,
            qr_token_id: r.qr_token_id,
            created_by: r.created_by,
            hours_worked: r.hours_worked,
            overtime_hours: r.overtime_hours,
            is_outside_geofence: r.is_outside_geofence,
            is_offsite_network: r.is_offsite_network,
            check_in_session_id: r.check_in_session_id,
            check_out_session_id: r.check_out_session_id,
            check_in_device_id: r.check_in_device_id,
            check_out_device_id: r.check_out_device_id,
            check_in_cookie_id: r.check_in_cookie_id,
            check_out_cookie_id: r.check_out_cookie_id,
            check_in_passkey_id: r.check_in_passkey_id,
            check_in_user_agent: r.check_in_user_agent,
            check_out_user_agent: r.check_out_user_agent,
            is_untrusted_device: r.is_untrusted_device,
            anomaly_flags: r.anomaly_flags,
            check_in_photo_url: r.check_in_photo_url,
            check_out_photo_url: r.check_out_photo_url,
            check_in_photo_purged_at: r.check_in_photo_purged_at,
            check_out_photo_purged_at: r.check_out_photo_purged_at,
            auto_closed_at: r.auto_closed_at,
            early_leave_minutes: r.early_leave_minutes,
            created_at: r.created_at,
            updated_at: r.updated_at,
        },
        local_date: r.local_date,
        is_today: r.is_today,
        is_older_than_24h: r.is_older_than_24h,
    }))
}

pub async fn exists_active_checkin_today(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(
            SELECT 1 FROM attendance_records
            WHERE employee_id = $1
              AND check_in_at >= date_trunc('day', NOW() AT TIME ZONE $2) AT TIME ZONE $2
              AND check_in_at < (date_trunc('day', NOW() AT TIME ZONE $2) + INTERVAL '1 day') AT TIME ZONE $2
              AND check_out_at IS NULL
        ) AS "exists!""#,
        employee_id,
        tz,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn exists_completed_checkin_today(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"WITH today_ctx AS (
               SELECT (NOW() AT TIME ZONE $2)::date AS today_date,
                      (NOW() AT TIME ZONE $2)::time AS now_local,
                      date_trunc('day', NOW() AT TIME ZONE $2) AT TIME ZONE $2 AS today_start,
                      (date_trunc('day', NOW() AT TIME ZONE $2) + INTERVAL '1 day') AT TIME ZONE $2 AS today_end
           ),
           shifts AS (
               SELECT tc.*,
                      y.is_active AS y_active,
                      y.is_day_off AS y_off,
                      y.start_time AS y_start,
                      y.end_time AS y_end,
                      t.is_active AS t_active,
                      t.is_day_off AS t_off,
                      t.start_time AS t_start
               FROM today_ctx tc
               LEFT JOIN LATERAL effective_employee_shift($1, tc.today_date - 1) y ON TRUE
               LEFT JOIN LATERAL effective_employee_shift($1, tc.today_date) t ON TRUE
           )
           SELECT EXISTS(
               SELECT 1
               FROM attendance_records ar
               CROSS JOIN shifts s
               WHERE ar.employee_id = $1
                 AND ar.check_in_at >= s.today_start
                 AND ar.check_in_at < s.today_end
                 AND ar.check_out_at IS NOT NULL
                 AND ar.status <> 'absent'
                 AND NOT (
                     COALESCE(s.y_active, FALSE)
                     AND NOT COALESCE(s.y_off, FALSE)
                     AND s.y_end <= s.y_start
                     AND COALESCE(s.t_active, FALSE)
                     AND NOT COALESCE(s.t_off, FALSE)
                     AND s.t_start > s.y_end
                     AND ar.check_in_at < (s.today_date::timestamp + s.y_end) AT TIME ZONE $2
                     AND s.now_local >= (s.t_start - INTERVAL '6 hours')
                 )
           ) AS "exists!""#,
        employee_id,
        tz,
    )
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

pub async fn get_today(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<Option<AttendanceRecord>> {
    let record = sqlx::query_as!(
        AttendanceRecord,
        "SELECT id, company_id, employee_id, check_in_at, check_out_at, method, status,
                latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                created_by, hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
                check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                created_at, updated_at
         FROM attendance_records
         WHERE employee_id = $1
           AND check_in_at >= date_trunc('day', NOW() AT TIME ZONE $2) AT TIME ZONE $2
           AND check_in_at < (date_trunc('day', NOW() AT TIME ZONE $2) + INTERVAL '1 day') AT TIME ZONE $2
         ORDER BY check_in_at DESC
         LIMIT 1",
        employee_id,
        tz,
    )
    .fetch_optional(executor)
    .await?;
    Ok(record)
}

pub async fn get_by_id(
    executor: impl Executor<'_, Database = Postgres>,
    record_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<AttendanceRecord>> {
    let record = sqlx::query_as!(
        AttendanceRecord,
        "SELECT id, company_id, employee_id, check_in_at, check_out_at, method, status,
                latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                created_by, hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
                check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                created_at, updated_at
         FROM attendance_records WHERE id = $1 AND company_id = $2",
        record_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(record)
}

pub async fn get_by_id_locked(
    executor: impl Executor<'_, Database = Postgres>,
    record_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<AttendanceRecord>> {
    let record = sqlx::query_as!(
        AttendanceRecord,
        "SELECT id, company_id, employee_id, check_in_at, check_out_at, method, status,
                latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                created_by, hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
                check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                created_at, updated_at
         FROM attendance_records WHERE id = $1 AND company_id = $2
         FOR UPDATE",
        record_id,
        company_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(record)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_manual(
    executor: impl Executor<'_, Database = Postgres>,
    company_id: Uuid,
    employee_id: Uuid,
    check_in_at: OffsetDateTime,
    check_out_at: Option<OffsetDateTime>,
    status: &str,
    notes: Option<&str>,
    created_by: Uuid,
    tz: &str,
) -> AppResult<AttendanceRecord> {
    let record = sqlx::query_as!(
        AttendanceRecord,
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, notes, created_by,
            hours_worked, overtime_hours)
           SELECT
               $1, $2, $3, $4, 'manual', $5::varchar, $6, $7,
               CASE
                   WHEN $4::timestamptz IS NULL OR $5::varchar = 'absent' THEN NULL
                   ELSE ROUND(EXTRACT(EPOCH FROM ($4::timestamptz - $3::timestamptz)) / 3600.0, 2)
               END,
               CASE
                   WHEN $4::timestamptz IS NULL THEN NULL
                   WHEN $5::varchar = 'absent' THEN 0
                   ELSE GREATEST(0,
                       GREATEST(0,
                           ROUND(EXTRACT(EPOCH FROM ($4::timestamptz - $3::timestamptz)) / 3600.0, 2)
                           - COALESCE(st.unpaid_break_minutes, ws.unpaid_break_minutes, 0)::numeric / 60.0
                       )
                       - CASE
                           WHEN COALESCE(ews.is_active, FALSE) AND COALESCE(ews.is_day_off, FALSE) THEN 0::numeric
                           WHEN COALESCE(ews.is_active, FALSE) AND NOT COALESCE(ews.is_open, FALSE) THEN
                               GREATEST(0,
                                   MOD(EXTRACT(EPOCH FROM (ews.end_time - ews.start_time))::numeric + 86400, 86400) / 3600.0
                                   - COALESCE(st.unpaid_break_minutes, ws.unpaid_break_minutes, 0)::numeric / 60.0
                               )
                           ELSE
                               GREATEST(0,
                                   COALESCE(MOD(EXTRACT(EPOCH FROM (ws.end_time - ws.start_time))::numeric + 86400, 86400) / 3600.0, 9::numeric)
                                   - COALESCE(st.unpaid_break_minutes, ws.unpaid_break_minutes, 0)::numeric / 60.0
                               )
                         END
                   )
               END
           FROM (SELECT $1::uuid AS cid, $2::uuid AS eid, DATE($3::timestamptz AT TIME ZONE $8) AS local_date) AS _scope
           LEFT JOIN LATERAL effective_employee_shift(_scope.eid, _scope.local_date) ews ON TRUE
           LEFT JOIN shift_templates st ON st.id = ews.shift_template_id
           LEFT JOIN company_work_schedules ws
             ON ws.company_id = _scope.cid AND ws.is_default = TRUE
           RETURNING id, company_id, employee_id, check_in_at, check_out_at, method, status,
                     latitude, longitude, checkout_latitude, checkout_longitude, notes, qr_token_id,
                     created_by, hours_worked, overtime_hours, is_outside_geofence, is_offsite_network,
                     check_in_session_id, check_out_session_id, check_in_device_id, check_out_device_id,
                     check_in_cookie_id, check_out_cookie_id, check_in_passkey_id,
                     check_in_user_agent, check_out_user_agent, is_untrusted_device, anomaly_flags,
                     check_in_photo_url, check_out_photo_url, check_in_photo_purged_at, check_out_photo_purged_at,
                  auto_closed_at, early_leave_minutes,
                created_at, updated_at"#,
        company_id,
        employee_id,
        check_in_at,
        check_out_at,
        status,
        notes,
        created_by,
        tz,
    )
    .fetch_one(executor)
    .await?;
    Ok(record)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    conn: &mut sqlx::PgConnection,
    record_id: Uuid,
    company_id: Uuid,
    check_in_at: OffsetDateTime,
    check_out_at: Option<OffsetDateTime>,
    status: &str,
    notes: Option<&str>,
    tz: &str,
) -> AppResult<AttendanceRecord> {
    let locked = sqlx::query!(
        r#"SELECT id, employee_id
           FROM attendance_records
           WHERE id = $1 AND company_id = $2
           FOR UPDATE"#,
        record_id,
        company_id,
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| crate::core::error::AppError::NotFound("Attendance record not found".into()))?;

    if let Some(co) = check_out_at {
        let out_of_bounds = sqlx::query_scalar!(
            r#"SELECT EXISTS(
                SELECT 1
                FROM attendance_breaks
                WHERE attendance_record_id = $1
                  AND company_id = $2
                  AND (started_at > $3 OR (ended_at IS NOT NULL AND ended_at > $3))
            ) AS "exists!""#,
            locked.id,
            company_id,
            co,
        )
        .fetch_one(&mut *conn)
        .await?;
        if out_of_bounds {
            return Err(crate::core::error::AppError::BadRequest(
                "Check-out time cannot be earlier than a logged break for this shift.".into(),
            ));
        }

        sqlx::query!(
            r#"UPDATE attendance_breaks
               SET ended_at = $3
               WHERE attendance_record_id = $1
                 AND company_id = $2
                 AND ended_at IS NULL"#,
            locked.id,
            company_id,
            co,
        )
        .execute(&mut *conn)
        .await?;
    }

    let record = sqlx::query_as!(
        AttendanceRecord,
        r#"WITH target AS (
               SELECT $2::uuid AS cid,
                      $1::uuid AS id,
                      $8::uuid AS eid,
                      DATE($3::timestamptz AT TIME ZONE $7) AS local_date
           ),
           logged_breaks AS (
               SELECT t.id AS record_id,
                      COALESCE(
                          SUM(
                              EXTRACT(EPOCH FROM GREATEST(INTERVAL '0 seconds', ab.ended_at - ab.started_at)) / 3600.0
                          ) FILTER (WHERE ab.ended_at IS NOT NULL),
                          0::numeric
                      ) AS logged_break_hours
               FROM target t
               LEFT JOIN attendance_breaks ab
                 ON ab.attendance_record_id = t.id
                AND ab.company_id = t.cid
               GROUP BY t.id
           ),
           sched AS (
               SELECT
                   COALESCE(st.unpaid_break_minutes, ws.unpaid_break_minutes, 0)::numeric / 60.0 AS break_hours,
                   COALESCE(ews.is_active, FALSE) AND COALESCE(ews.is_day_off, FALSE) AS is_day_off,
                   COALESCE(ews.is_active, FALSE) AND NOT COALESCE(ews.is_open, FALSE) AS is_fixed_shift,
                   CASE
                       WHEN COALESCE(ews.is_active, FALSE) AND COALESCE(ews.is_day_off, FALSE) THEN 0::numeric
                       WHEN COALESCE(ews.is_active, FALSE) AND NOT COALESCE(ews.is_open, FALSE) THEN
                           MOD(EXTRACT(EPOCH FROM (ews.end_time - ews.start_time))::numeric + 86400, 86400) / 3600.0
                       ELSE
                           COALESCE(MOD(EXTRACT(EPOCH FROM (ws.end_time - ws.start_time))::numeric + 86400, 86400) / 3600.0, 9::numeric)
                   END AS shift_span_hours
               FROM target t
               LEFT JOIN LATERAL effective_employee_shift(t.eid, t.local_date) ews ON TRUE
               LEFT JOIN shift_templates st ON st.id = ews.shift_template_id
               LEFT JOIN LATERAL (
                   SELECT ws.unpaid_break_minutes, ws.start_time, ws.end_time
                   FROM company_work_schedules ws
                   WHERE ws.company_id = t.cid AND ws.is_default = TRUE
                   LIMIT 1
               ) ws ON TRUE
           )
           UPDATE attendance_records ar
           SET check_in_at = $3, check_out_at = $4, status = $5::varchar, notes = $6,
               hours_worked = CASE
                   WHEN $4::timestamptz IS NULL OR $5::varchar = 'absent' THEN NULL
                   WHEN ar.auto_closed_at IS NOT NULL AND NOT ($4::timestamptz IS DISTINCT FROM ar.check_out_at) THEN 0::numeric
                   ELSE GREATEST(
                       0::numeric,
                       ROUND(
                           EXTRACT(EPOCH FROM ($4::timestamptz - $3::timestamptz)) / 3600.0
                           - COALESCE(lb.logged_break_hours, 0::numeric),
                           2
                       )
                   )
               END,
               overtime_hours = CASE
                   WHEN $4::timestamptz IS NULL THEN NULL
                   WHEN $5::varchar = 'absent' THEN 0
                   WHEN ar.auto_closed_at IS NOT NULL AND NOT ($4::timestamptz IS DISTINCT FROM ar.check_out_at) THEN 0::numeric
                   ELSE LEAST(
                       GREATEST(
                           0::numeric,
                           ROUND(
                               EXTRACT(EPOCH FROM ($4::timestamptz - $3::timestamptz)) / 3600.0
                               - COALESCE(lb.logged_break_hours, 0::numeric),
                               2
                           )
                       ),
                       GREATEST(
                           0::numeric,
                           CASE
                               WHEN sched.is_day_off THEN
                                   ROUND(
                                       GREATEST(
                                           0::numeric,
                                           EXTRACT(EPOCH FROM ($4::timestamptz - $3::timestamptz)) / 3600.0
                                           - COALESCE(lb.logged_break_hours, 0::numeric)
                                       ),
                                       2
                                   )
                               ELSE
                                   ROUND(
                                       GREATEST(
                                           0::numeric,
                                           ROUND(EXTRACT(EPOCH FROM ($4::timestamptz - $3::timestamptz)) / 3600.0, 2)
                                           - GREATEST(sched.break_hours, COALESCE(lb.logged_break_hours, 0::numeric))
                                       )
                                       - GREATEST(0::numeric, sched.shift_span_hours - sched.break_hours),
                                       2
                                   )
                           END
                       )
                   )
               END,
               -- A correction that supplies (or clears) the check-out resolves an
               -- auto-closed session; editing anything else keeps the flag and zero hours.
               auto_closed_at = CASE
                   WHEN $4::timestamptz IS DISTINCT FROM ar.check_out_at THEN NULL
                   ELSE ar.auto_closed_at
               END,
               updated_at = NOW()
           FROM target t
           LEFT JOIN logged_breaks lb ON lb.record_id = t.id
           CROSS JOIN sched
           WHERE ar.id = $1 AND ar.company_id = $2
           RETURNING ar.id, ar.company_id, ar.employee_id, ar.check_in_at, ar.check_out_at, ar.method, ar.status,
                     ar.latitude, ar.longitude, ar.checkout_latitude, ar.checkout_longitude, ar.notes, ar.qr_token_id,
                     ar.created_by, ar.hours_worked, ar.overtime_hours, ar.is_outside_geofence, ar.is_offsite_network,
                     ar.check_in_session_id, ar.check_out_session_id, ar.check_in_device_id, ar.check_out_device_id,
                     ar.check_in_cookie_id, ar.check_out_cookie_id, ar.check_in_passkey_id,
                     ar.check_in_user_agent, ar.check_out_user_agent, ar.is_untrusted_device, ar.anomaly_flags,
                     ar.check_in_photo_url, ar.check_out_photo_url, ar.check_in_photo_purged_at, ar.check_out_photo_purged_at,
                     ar.auto_closed_at, ar.early_leave_minutes,
                     ar.created_at, ar.updated_at"#,
        record_id,
        company_id,
        check_in_at,
        check_out_at,
        status,
        notes,
        tz,
        locked.employee_id,
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(record)
}

/// The note the auto-absent cron stamps on every placeholder it writes. It is
/// the marker that separates a cron row from an HR-edited one, so it appears in
/// three places: the INSERT below, the DELETE that a check-in uses to supersede
/// it, and — necessarily as a literal, since an index predicate cannot be
/// parameterised — migration 1019's partial unique index and the matching
/// `ON CONFLICT` clause. Changing it requires changing 1019 too; the guard
/// against forgetting is the reflection test over `pg_indexes` in
/// `attendance_tests.rs`.
pub const AUTO_ABSENT_NOTE: &str = "Auto-marked absent (no check-in recorded)";

/// Daily auto-absent cutoff, in each company's own local time. It is also the
/// line between "regular" and "late" shifts: an employee whose own shift for a
/// day starts at or after it has not had a chance to arrive when that day is
/// processed, so they are judged the next day, after the shift has ended
/// ([`mark_absent_late_shift_returning`]).
pub const AUTO_ABSENT_CUTOFF_HM: (u32, u32) = (12, 30);

pub fn auto_absent_cutoff() -> time::Time {
    crate::core::datetime::hms(AUTO_ABSENT_CUTOFF_HM.0, AUTO_ABSENT_CUTOFF_HM.1, 0)
        .expect("valid cutoff time")
}

/// Remove today's auto-absent placeholder so a real (late) check-in
/// supersedes it. Matches only rows the cron itself wrote: system-created
/// (`created_by IS NULL`), method 'manual', status 'absent', with the cron's
/// marker note — an HR-touched row no longer matches and is preserved.
/// Returns the number of rows removed (0 or 1 in practice).
pub async fn delete_auto_absent_today(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    tz: &str,
) -> AppResult<u64> {
    let result = sqlx::query!(
        r#"DELETE FROM attendance_records
           WHERE employee_id = $1
             AND status = 'absent'
             AND method = 'manual'
             AND created_by IS NULL
             AND notes = $3
             AND check_in_at >= date_trunc('day', NOW() AT TIME ZONE $2) AT TIME ZONE $2
             AND check_in_at < (date_trunc('day', NOW() AT TIME ZONE $2) + INTERVAL '1 day') AT TIME ZONE $2"#,
        employee_id,
        tz,
        AUTO_ABSENT_NOTE,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

pub async fn delete_auto_absent_today_many(
    executor: impl Executor<'_, Database = Postgres>,
    employee_ids: &[Uuid],
    tz: &str,
) -> AppResult<u64> {
    if employee_ids.is_empty() {
        return Ok(0);
    }
    let result = sqlx::query!(
        r#"DELETE FROM attendance_records
           WHERE employee_id = ANY($1)
             AND status = 'absent'
             AND method = 'manual'
             AND created_by IS NULL
             AND notes = $3
             AND check_in_at >= date_trunc('day', NOW() AT TIME ZONE $2) AT TIME ZONE $2
             AND check_in_at < (date_trunc('day', NOW() AT TIME ZONE $2) + INTERVAL '1 day') AT TIME ZONE $2"#,
        employee_ids,
        tz,
        AUTO_ABSENT_NOTE,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

/// Auto-mark absent for the given local calendar date in `tz`, skipping
/// holidays, approved leave, and employees who already have a record on that
/// date. Idempotent *and* concurrency-safe: the `NOT EXISTS` handles the serial
/// case, and `attendance_auto_absent_one_per_employee_day` (migration 1019) is
/// what makes two simultaneous runs — the daily timer racing the startup pass,
/// or a double-clicked admin backfill — insert one placeholder rather than two.
/// The target date is a parameter (not NOW()) so missed runs can be backfilled
/// and tests can pin a date. `company_id` limits the run to one tenant (admin
/// backfill); `None` covers all companies (the daily job). Returns rows
/// genuinely inserted, so a re-run reports 0 instead of double-counting.
pub async fn mark_absent(
    executor: impl Executor<'_, Database = Postgres>,
    tz: &str,
    target_date: time::Date,
    company_id: Option<Uuid>,
) -> AppResult<u64> {
    let rows = mark_absent_returning(executor, tz, target_date, company_id).await?;
    Ok(rows.len() as u64)
}

pub async fn mark_absent_returning(
    executor: impl Executor<'_, Database = Postgres>,
    tz: &str,
    target_date: time::Date,
    company_id: Option<Uuid>,
) -> AppResult<Vec<(Uuid, Uuid)>> {
    let late_shift_from = auto_absent_cutoff();
    match company_id {
        Some(cid) => {
            let rows = sqlx::query!(
                r#"INSERT INTO attendance_records
                   (company_id, employee_id, check_in_at, check_out_at, method, status, notes)
                   SELECT
                       e.company_id,
                       e.id,
                       ($2::date)::timestamp AT TIME ZONE $1,
                       ($2::date)::timestamp AT TIME ZONE $1,
                       'manual',
                       'absent',
                       $4::text
                   FROM employees e
                   LEFT JOIN working_day_config wdc
                       ON wdc.company_id = e.company_id
                       AND wdc.day_of_week = EXTRACT(DOW FROM $2::date)::int
                   LEFT JOIN company_work_schedules ws
                       ON ws.company_id = e.company_id
                       AND ws.is_default = TRUE
                   LEFT JOIN LATERAL effective_employee_shift(e.id, $2::date) ews ON TRUE
                   WHERE e.company_id = $3
                     AND e.is_active = TRUE
                     AND e.deleted_at IS NULL
                     AND e.date_joined <= $2::date
                     AND (e.date_resigned IS NULL OR e.date_resigned >= $2::date)
                     -- Only staff enrolled in attendance (a personal shift or a real punch).
                     AND public.attendance_enrolled(e.id)
                     -- Never write into a period a payroll run has already used.
                     AND NOT public.attendance_period_locked(e.id, $2::date)
                     AND CASE
                           -- Own shift in force: rest day never absent; a shift
                           -- starting at/after the daily cutoff is judged by
                           -- mark_absent_late_shift_returning once it has ended.
                           WHEN ews.is_active IS TRUE
                               THEN NOT ews.is_day_off AND NOT ews.is_open AND ews.start_time < $5::time
                           -- 7-day (hotel) calendar, no personal shift: skip.
                           -- Auto-absence resumes once a shift (including Day off) is saved.
                           WHEN (
                               SELECT COUNT(*) = 7 AND bool_and(is_working_day)
                               FROM working_day_config w
                               WHERE w.company_id = e.company_id
                           ) THEN FALSE
                           WHEN EXISTS (
                               SELECT 1 FROM working_day_config w
                               WHERE w.company_id = e.company_id
                           ) THEN COALESCE(wdc.is_working_day, FALSE) AND COALESCE(ws.start_time, TIME '09:00') < $5::time
                           ELSE EXTRACT(DOW FROM $2::date)::int BETWEEN 1 AND 5 AND COALESCE(ws.start_time, TIME '09:00') < $5::time
                         END
                     AND (
                         COALESCE(ews.has_date_override, FALSE) = TRUE
                         OR NOT EXISTS (
                             SELECT 1 FROM holidays h
                             WHERE h.company_id = e.company_id
                               AND (
                                   EXISTS (
                                       SELECT 1 FROM holiday_exceptions he
                                       WHERE he.holiday_id = h.id
                                         AND he.company_id = h.company_id
                                         AND he.override_date = $2::date
                                   )
                                   OR (
                                       NOT EXISTS (
                                           SELECT 1 FROM holiday_exceptions he
                                           WHERE he.holiday_id = h.id
                                             AND he.company_id = h.company_id
                                             AND he.occurrence_year = EXTRACT(YEAR FROM $2::date)::int
                                             AND (he.override_date IS NULL OR he.override_date <> $2::date)
                                       )
                                       AND (
                                           h.date = $2::date
                                           OR (
                                               h.is_recurring
                                               AND h.date <= $2::date
                                               AND EXTRACT(MONTH FROM h.date)::int = EXTRACT(MONTH FROM $2::date)::int
                                               AND EXTRACT(DAY FROM h.date)::int = EXTRACT(DAY FROM $2::date)::int
                                           )
                                       )
                                   )
                               )
                         )
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM leave_requests lr
                         WHERE lr.employee_id = e.id
                           AND lr.status = 'approved'
                           AND $2::date BETWEEN lr.start_date AND lr.end_date
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records open_ar
                         WHERE open_ar.employee_id = e.id
                           AND open_ar.check_out_at IS NULL
                           AND open_ar.check_in_at > (($2::date)::timestamp AT TIME ZONE $1) - INTERVAL '24 hours'
                           AND open_ar.check_in_at < ($2::date + 1)::timestamp AT TIME ZONE $1
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records ar
                         WHERE ar.employee_id = e.id
                           AND ar.check_in_at >= ($2::date)::timestamp AT TIME ZONE $1
                           AND ar.check_in_at < ($2::date + 1)::timestamp AT TIME ZONE $1
                     )
                   ORDER BY e.id
                   FOR UPDATE OF e
                   ON CONFLICT (employee_id, check_in_at)
                       WHERE created_by IS NULL
                         AND status = 'absent'
                         AND method = 'manual'
                         AND notes = 'Auto-marked absent (no check-in recorded)'
                   DO NOTHING
                   RETURNING company_id, employee_id"#,
                tz,
                target_date,
                cid,
                AUTO_ABSENT_NOTE,
                late_shift_from,
            )
            .fetch_all(executor)
            .await?;

            Ok(rows
                .into_iter()
                .map(|row| (row.company_id, row.employee_id))
                .collect())
        }
        None => {
            let rows = sqlx::query!(
                r#"INSERT INTO attendance_records
                   (company_id, employee_id, check_in_at, check_out_at, method, status, notes)
                   SELECT
                       e.company_id,
                       e.id,
                       ($2::date)::timestamp AT TIME ZONE $1,
                       ($2::date)::timestamp AT TIME ZONE $1,
                       'manual',
                       'absent',
                       $3::text
                   FROM employees e
                   LEFT JOIN working_day_config wdc
                       ON wdc.company_id = e.company_id
                       AND wdc.day_of_week = EXTRACT(DOW FROM $2::date)::int
                   LEFT JOIN company_work_schedules ws
                       ON ws.company_id = e.company_id
                       AND ws.is_default = TRUE
                   LEFT JOIN LATERAL effective_employee_shift(e.id, $2::date) ews ON TRUE
                   WHERE e.is_active = TRUE
                     AND e.deleted_at IS NULL
                     AND e.date_joined <= $2::date
                     AND (e.date_resigned IS NULL OR e.date_resigned >= $2::date)
                     -- Only staff enrolled in attendance (a personal shift or a real punch).
                     AND public.attendance_enrolled(e.id)
                     -- Never write into a period a payroll run has already used.
                     AND NOT public.attendance_period_locked(e.id, $2::date)
                     AND CASE
                           -- Own shift in force: rest day never absent; a shift
                           -- starting at/after the daily cutoff is judged by
                           -- mark_absent_late_shift_returning once it has ended.
                           WHEN ews.is_active IS TRUE
                               THEN NOT ews.is_day_off AND NOT ews.is_open AND ews.start_time < $4::time
                           -- 7-day (hotel) calendar, no personal shift: skip.
                           -- Auto-absence resumes once a shift (including Day off) is saved.
                           WHEN (
                               SELECT COUNT(*) = 7 AND bool_and(is_working_day)
                               FROM working_day_config w
                               WHERE w.company_id = e.company_id
                           ) THEN FALSE
                           WHEN EXISTS (
                               SELECT 1 FROM working_day_config w
                               WHERE w.company_id = e.company_id
                           ) THEN COALESCE(wdc.is_working_day, FALSE) AND COALESCE(ws.start_time, TIME '09:00') < $4::time
                           ELSE EXTRACT(DOW FROM $2::date)::int BETWEEN 1 AND 5 AND COALESCE(ws.start_time, TIME '09:00') < $4::time
                         END
                     AND (
                         COALESCE(ews.has_date_override, FALSE) = TRUE
                         OR NOT EXISTS (
                             SELECT 1 FROM holidays h
                             WHERE h.company_id = e.company_id
                               AND (
                                   EXISTS (
                                       SELECT 1 FROM holiday_exceptions he
                                       WHERE he.holiday_id = h.id
                                         AND he.company_id = h.company_id
                                         AND he.override_date = $2::date
                                   )
                                   OR (
                                       NOT EXISTS (
                                           SELECT 1 FROM holiday_exceptions he
                                           WHERE he.holiday_id = h.id
                                             AND he.company_id = h.company_id
                                             AND he.occurrence_year = EXTRACT(YEAR FROM $2::date)::int
                                             AND (he.override_date IS NULL OR he.override_date <> $2::date)
                                       )
                                       AND (
                                           h.date = $2::date
                                           OR (
                                               h.is_recurring
                                               AND h.date <= $2::date
                                               AND EXTRACT(MONTH FROM h.date)::int = EXTRACT(MONTH FROM $2::date)::int
                                               AND EXTRACT(DAY FROM h.date)::int = EXTRACT(DAY FROM $2::date)::int
                                           )
                                       )
                                   )
                               )
                         )
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM leave_requests lr
                         WHERE lr.employee_id = e.id
                           AND lr.status = 'approved'
                           AND $2::date BETWEEN lr.start_date AND lr.end_date
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records open_ar
                         WHERE open_ar.employee_id = e.id
                           AND open_ar.check_out_at IS NULL
                           AND open_ar.check_in_at > (($2::date)::timestamp AT TIME ZONE $1) - INTERVAL '24 hours'
                           AND open_ar.check_in_at < ($2::date + 1)::timestamp AT TIME ZONE $1
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records ar
                         WHERE ar.employee_id = e.id
                           AND ar.check_in_at >= ($2::date)::timestamp AT TIME ZONE $1
                           AND ar.check_in_at < ($2::date + 1)::timestamp AT TIME ZONE $1
                     )
                   ORDER BY e.id
                   FOR UPDATE OF e
                   ON CONFLICT (employee_id, check_in_at)
                       WHERE created_by IS NULL
                         AND status = 'absent'
                         AND method = 'manual'
                         AND notes = 'Auto-marked absent (no check-in recorded)'
                   DO NOTHING
                   RETURNING company_id, employee_id"#,
                tz,
                target_date,
                AUTO_ABSENT_NOTE,
                late_shift_from,
            )
            .fetch_all(executor)
            .await?;

            Ok(rows
                .into_iter()
                .map(|row| (row.company_id, row.employee_id))
                .collect())
        }
    }
}

/// Auto-absent for employees whose *own* shift on `target_date` starts at or
/// after the daily cutoff (evening / overnight shifts), run once that shift is
/// over — the daily job calls it for yesterday. A check-in any time from
/// `target_date` 00:00 until the shift's end (which may be the next morning)
/// counts as attendance for it. Same skips as [`mark_absent_returning`]
/// (holidays, approved leave, employment window, existing rows) and the same
/// idempotent `ON CONFLICT`.
pub async fn mark_absent_late_shift_returning(
    executor: impl Executor<'_, Database = Postgres>,
    tz: &str,
    target_date: time::Date,
    company_id: Option<Uuid>,
) -> AppResult<Vec<(Uuid, Uuid)>> {
    let late_shift_from = auto_absent_cutoff();
    let rows = sqlx::query!(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, notes)
           SELECT
               e.company_id,
               e.id,
               ($2::date)::timestamp AT TIME ZONE $1,
               ($2::date)::timestamp AT TIME ZONE $1,
               'manual',
               'absent',
               $4::text
           FROM employees e
           LEFT JOIN working_day_config wdc
               ON wdc.company_id = e.company_id
               AND wdc.day_of_week = EXTRACT(DOW FROM $2::date)::int
           LEFT JOIN company_work_schedules ws
               ON ws.company_id = e.company_id
               AND ws.is_default = TRUE
           LEFT JOIN LATERAL effective_employee_shift(e.id, $2::date) ews ON TRUE
           CROSS JOIN LATERAL (
               SELECT
                   CASE
                       WHEN ews.is_active IS TRUE THEN ews.start_time
                       ELSE COALESCE(ws.start_time, TIME '09:00')
                   END AS eff_start,
                   CASE
                       WHEN ews.is_active IS TRUE THEN ews.end_time
                       ELSE COALESCE(ws.end_time, TIME '18:00')
                   END AS eff_end
           ) sched
           WHERE ($3::uuid IS NULL OR e.company_id = $3)
             AND CASE
                   WHEN ews.is_active IS TRUE THEN
                       NOT ews.is_day_off AND NOT ews.is_open AND ews.start_time >= $5::time
                   WHEN (
                       SELECT COUNT(*) = 7 AND bool_and(is_working_day)
                       FROM working_day_config w
                       WHERE w.company_id = e.company_id
                   ) THEN FALSE
                   WHEN EXISTS (
                       SELECT 1 FROM working_day_config w
                       WHERE w.company_id = e.company_id
                   ) THEN COALESCE(wdc.is_working_day, FALSE) AND COALESCE(ws.start_time, TIME '09:00') >= $5::time
                   ELSE EXTRACT(DOW FROM $2::date)::int BETWEEN 1 AND 5 AND COALESCE(ws.start_time, TIME '09:00') >= $5::time
                 END
             AND e.is_active = TRUE
             AND e.deleted_at IS NULL
             AND e.date_joined <= $2::date
             AND (e.date_resigned IS NULL OR e.date_resigned >= $2::date)
             -- Only staff enrolled in attendance (a personal shift or a real punch).
             AND public.attendance_enrolled(e.id)
             -- Never write into a period a payroll run has already used.
             AND NOT public.attendance_period_locked(e.id, $2::date)
             AND (
                 COALESCE(ews.has_date_override, FALSE) = TRUE
                 OR NOT EXISTS (
                     SELECT 1 FROM holidays h
                     WHERE h.company_id = e.company_id
                       AND (
                           EXISTS (
                               SELECT 1 FROM holiday_exceptions he
                               WHERE he.holiday_id = h.id
                                 AND he.company_id = h.company_id
                                 AND he.override_date = $2::date
                           )
                           OR (
                               NOT EXISTS (
                                   SELECT 1 FROM holiday_exceptions he
                                   WHERE he.holiday_id = h.id
                                     AND he.company_id = h.company_id
                                     AND he.occurrence_year = EXTRACT(YEAR FROM $2::date)::int
                                     AND (he.override_date IS NULL OR he.override_date <> $2::date)
                               )
                               AND (
                                   h.date = $2::date
                                   OR (
                                       h.is_recurring
                                       AND h.date <= $2::date
                                       AND EXTRACT(MONTH FROM h.date)::int = EXTRACT(MONTH FROM $2::date)::int
                                       AND EXTRACT(DAY FROM h.date)::int = EXTRACT(DAY FROM $2::date)::int
                                   )
                               )
                           )
                       )
                 )
             )
             AND NOT EXISTS (
                 SELECT 1 FROM leave_requests lr
                 WHERE lr.employee_id = e.id
                   AND lr.status = 'approved'
                   AND $2::date BETWEEN lr.start_date AND lr.end_date
             )
             AND NOT EXISTS (
                 SELECT 1 FROM attendance_records open_ar
                 WHERE open_ar.employee_id = e.id
                   AND open_ar.check_out_at IS NULL
                   AND open_ar.check_in_at > (($2::date)::timestamp AT TIME ZONE $1) - INTERVAL '24 hours'
                   AND open_ar.check_in_at < ($2::date + 1)::timestamp AT TIME ZONE $1
             )
             AND NOT EXISTS (
                 SELECT 1 FROM attendance_records ar
                 WHERE ar.employee_id = e.id
                   AND ar.check_in_at >= LEAST(($2::date)::timestamp, ($2::date + sched.eff_start) - INTERVAL '4 hours') AT TIME ZONE $1
                   AND ar.check_in_at < (
                       ($2::date + sched.eff_start)
                       + CASE WHEN sched.eff_end > sched.eff_start
                              THEN sched.eff_end - sched.eff_start
                              ELSE sched.eff_end - sched.eff_start + INTERVAL '1 day'
                         END
                   ) AT TIME ZONE $1
             )
           ORDER BY e.id
           FOR UPDATE OF e
           ON CONFLICT (employee_id, check_in_at)
               WHERE created_by IS NULL
                 AND status = 'absent'
                 AND method = 'manual'
                 AND notes = 'Auto-marked absent (no check-in recorded)'
           DO NOTHING
           RETURNING company_id, employee_id"#,
        tz,
        target_date,
        company_id,
        AUTO_ABSENT_NOTE,
        late_shift_from,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.company_id, row.employee_id))
        .collect())
}

/// Whether the employee already has a real check-in on the same shift day.
/// Absent placeholders are not check-ins.
pub async fn has_prior_checkin_same_work_day(
    executor: impl Executor<'_, Database = Postgres>,
    employee_id: Uuid,
    company_id: Uuid,
    tz: &str,
) -> AppResult<bool> {
    let exists: bool = sqlx::query_scalar(
        r#"SELECT EXISTS (
               SELECT 1
               FROM attendance_records ar
               WHERE ar.company_id = $2
                 AND ar.employee_id = $1
                 AND ar.status <> 'absent'
                 AND ar.check_in_at <= NOW()
                 AND ar.check_in_at >= (((NOW() AT TIME ZONE $3)::date - 2)::timestamp AT TIME ZONE $3)
                 AND public.attendance_work_date(ar.employee_id, ar.company_id, ar.check_in_at, $3)
                   = public.attendance_work_date($1, $2, NOW(), $3)
           )"#,
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(tz)
    .fetch_one(executor)
    .await?;
    Ok(exists)
}

/// Recompute early leave for one record from its effective shift (personal
/// shift, else the company default schedule on a working day). Auto-closed
/// sessions carry no early-leave value: their check-out is not real.
/// Only the last real session of a shift day can be an early leave; earlier
/// clock-outs were breaks because the employee came back.
pub async fn refresh_early_leave(
    executor: impl Executor<'_, Database = Postgres>,
    record_id: Uuid,
    tz: &str,
) -> AppResult<Option<i32>> {
    sync_split_session_early_leave(executor, record_id, tz, true).await
}

/// Synchronise early-leave flags across the sessions of this record's shift day.
/// When recompute is false (a new live check-in), only earlier sessions are cleared.
pub async fn sync_split_session_early_leave(
    executor: impl Executor<'_, Database = Postgres>,
    record_id: Uuid,
    tz: &str,
    recompute: bool,
) -> AppResult<Option<i32>> {
    let row: Option<(Option<i32>,)> = sqlx::query_as(
        r#"WITH cur AS (
               SELECT id, company_id, employee_id, check_in_at,
                      public.attendance_work_date(employee_id, company_id, check_in_at, $2) AS work_date
               FROM attendance_records
               WHERE id = $1
           ),
           day_sessions AS (
               SELECT ar.*
               FROM attendance_records ar
               JOIN cur ON ar.company_id = cur.company_id AND ar.employee_id = cur.employee_id
               WHERE ar.check_in_at BETWEEN cur.check_in_at - INTERVAL '3 days'
                                        AND cur.check_in_at + INTERVAL '3 days'
                 AND public.attendance_work_date(ar.employee_id, ar.company_id, ar.check_in_at, $2)
                     = cur.work_date
           ),
           last_real AS (
               SELECT id
               FROM day_sessions
               WHERE status <> 'absent'
               ORDER BY check_in_at DESC, id DESC
               LIMIT 1
           ),
           cleared AS (
               UPDATE attendance_records ar
                  SET early_leave_minutes = NULL, updated_at = NOW()
                 FROM day_sessions d
                WHERE ar.id = d.id
                  AND ar.id <> $1
                  AND ar.early_leave_minutes IS NOT NULL
                  AND ar.id NOT IN (SELECT id FROM last_real)
                  AND NOT public.attendance_period_locked(
                        ar.employee_id, (ar.check_in_at AT TIME ZONE $2)::date)
               RETURNING ar.id
           ),
           restored AS (
               UPDATE attendance_records ar
                  SET early_leave_minutes = public.attendance_early_leave_minutes(
                        ar.employee_id, ar.company_id, ar.check_in_at, ar.check_out_at, ar.status, $2),
                      updated_at = NOW()
                 FROM last_real l
                WHERE ar.id = l.id
                  AND ar.id <> $1
                  AND $3
                  AND (SELECT status FROM attendance_records WHERE id = $1) = 'absent'
                  AND ar.auto_closed_at IS NULL
                  AND ar.early_leave_minutes IS NULL
                  AND public.attendance_early_leave_minutes(
                        ar.employee_id, ar.company_id, ar.check_in_at, ar.check_out_at, ar.status, $2) IS NOT NULL
                  AND NOT public.attendance_period_locked(
                        ar.employee_id, (ar.check_in_at AT TIME ZONE $2)::date)
               RETURNING ar.id
           ),
           updated AS (
               UPDATE attendance_records ar
                  SET early_leave_minutes = CASE
                        WHEN ar.auto_closed_at IS NULL
                         AND ar.id IN (SELECT id FROM last_real)
                        THEN public.attendance_early_leave_minutes(
                              ar.employee_id, ar.company_id, ar.check_in_at, ar.check_out_at, ar.status, $2)
                        ELSE NULL
                      END
                WHERE ar.id = $1 AND $3
               RETURNING ar.early_leave_minutes
           )
           SELECT early_leave_minutes FROM updated
           UNION ALL
           SELECT ar.early_leave_minutes
             FROM attendance_records ar
            WHERE ar.id = $1 AND NOT $3"#,
    )
    .bind(record_id)
    .bind(tz)
    .bind(recompute)
    .fetch_optional(executor)
    .await?;
    Ok(row.and_then(|r| r.0))
}

/// Open sessions the closer should end for one company:
/// - Resolves the effective shift using the same arrival-window precedence as
///   `shift_rules::arrival_status` (`early_from` up to 6h before start beats an
///   overlapping prior overnight shift; `open` attendance has no shift bound).
/// - When the check-in started before that shift's end, protect the active
///   shift until `s.ends_at + buffer_hours` (or once past 24 hours).
/// - When there is no fixed shift bound, close once older than `stale_hours`.
///
/// Sessions whose check-in or synthetic check-out range overlaps a locked payroll
/// period are skipped.
pub async fn find_stale_open_for_close(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    tz: &str,
    stale_hours: i32,
    buffer_hours: i32,
    unscheduled_min_open_hours: i32,
) -> AppResult<Vec<(Uuid, Uuid)>> {
    let rows = sqlx::query!(
        r#"SELECT ar.id, ar.employee_id
           FROM attendance_records ar
           LEFT JOIN LATERAL (
               WITH today_plan AS (
                   SELECT COALESCE(ews0.is_active, FALSE) AND COALESCE(ews0.is_open, FALSE) AS is_open_today
                   FROM (SELECT 1) AS _
                   LEFT JOIN LATERAL public.effective_employee_shift(
                       ar.employee_id, (ar.check_in_at AT TIME ZONE $2)::date
                   ) ews0 ON TRUE
               ),
               d AS (
                   SELECT (ar.check_in_at AT TIME ZONE $2)::date - v.k AS day, v.k
                   FROM (VALUES (-1), (0), (1)) v(k)
               ),
               plan AS (
                   SELECT d.day, d.k,
                          CASE
                              WHEN ews.is_active IS TRUE THEN NOT ews.is_day_off AND NOT ews.is_open
                              ELSE ws.start_time IS NOT NULL
                                   AND COALESCE(
                                       wdc.is_working_day,
                                       NOT EXISTS (SELECT 1 FROM public.working_day_config w WHERE w.company_id = ar.company_id)
                                           AND EXTRACT(DOW FROM d.day)::int BETWEEN 1 AND 5
                                   )
                          END AS has_plan,
                          CASE WHEN ews.is_active IS TRUE THEN ews.start_time ELSE ws.start_time END AS st,
                          CASE WHEN ews.is_active IS TRUE THEN ews.end_time ELSE ws.end_time END AS en,
                          COALESCE(CASE WHEN ews.is_active IS TRUE THEN ews.grace_minutes ELSE ws.grace_minutes END, 0) AS gr,
                          COALESCE(ews.is_active, FALSE) AS personal
                   FROM d
                   CROSS JOIN today_plan tp
                   LEFT JOIN LATERAL public.effective_employee_shift(ar.employee_id, d.day) ews ON TRUE
                   LEFT JOIN public.company_work_schedules ws
                          ON ws.company_id = ar.company_id AND ws.is_default = TRUE
                   LEFT JOIN public.working_day_config wdc
                          ON wdc.company_id = ar.company_id AND wdc.day_of_week = EXTRACT(DOW FROM d.day)::int
                   WHERE NOT tp.is_open_today
               ),
               windows AS (
                   SELECT p.k, p.personal,
                          (p.day + p.st) AT TIME ZONE $2 AS starts_at,
                          ((p.day + p.st) AT TIME ZONE $2) + make_interval(mins => GREATEST(p.gr, 0)) AS late_after,
                          ((p.day + p.st)
                           + CASE WHEN p.en > p.st THEN p.en - p.st ELSE p.en - p.st + INTERVAL '1 day' END
                          ) AT TIME ZONE $2 AS ends_at
                   FROM plan p
                   WHERE p.has_plan AND p.st IS NOT NULL AND p.en IS NOT NULL
               ),
               ranked AS (
                   SELECT w.k, w.ends_at, w.personal,
                          CASE
                              WHEN ar.check_in_at >= w.starts_at - INTERVAL '6 hours'
                               AND ar.check_in_at <= w.late_after THEN 1
                              WHEN ar.check_in_at > w.late_after
                               AND ar.check_in_at < w.ends_at THEN 2
                              WHEN w.k = 0 THEN 3
                              ELSE 9
                          END AS tier
                   FROM windows w
               )
               SELECT ranked.ends_at, ranked.personal
               FROM ranked
               WHERE ranked.tier <= 3
               ORDER BY ranked.tier ASC, ranked.k ASC, ranked.ends_at DESC
               LIMIT 1
           ) s ON TRUE
           CROSS JOIN LATERAL (
               SELECT GREATEST(
                   ar.check_in_at,
                   COALESCE((
                       SELECT MAX(GREATEST(ab.started_at, COALESCE(ab.ended_at, ab.started_at)))
                       FROM attendance_breaks ab
                       WHERE ab.attendance_record_id = ar.id AND ab.company_id = ar.company_id
                   ), ar.check_in_at)
               ) AS synthetic_check_out_at
           ) b
           WHERE ar.company_id = $1
             AND ar.check_out_at IS NULL
             AND ar.status <> 'absent'
             AND ar.check_in_at <= NOW()
             AND (
                 (
                     s.ends_at IS NOT NULL
                     AND ar.check_in_at < s.ends_at
                     AND (
                         NOW() > s.ends_at + make_interval(hours => $4)
                         OR ar.check_in_at < NOW() - INTERVAL '24 hours'
                     )
                     -- Company-default fallback only (no personal shift): also require the
                     -- session to have been open for the unscheduled minimum.
                     AND (
                         COALESCE(s.personal, FALSE)
                         OR ar.check_in_at <= NOW() - make_interval(hours => $5)
                     )
                 )
                 OR (
                     (s.ends_at IS NULL OR ar.check_in_at >= s.ends_at)
                     AND ar.check_in_at < NOW() - make_interval(hours => $3)
                 )
             )
             AND NOT EXISTS (
                 SELECT 1
                 FROM public.payroll_runs pr
                 JOIN public.payroll_items pi ON pi.payroll_run_id = pr.id
                 WHERE pr.company_id = ar.company_id
                   AND pi.employee_id = ar.employee_id
                   AND pr.status IN ('processing', 'processed', 'pending_approval', 'approved', 'paid')
                   AND pr.period_start <= (b.synthetic_check_out_at AT TIME ZONE $2)::date
                   AND pr.period_end >= (ar.check_in_at AT TIME ZONE $2)::date
             )
           ORDER BY ar.check_in_at
           FOR UPDATE OF ar SKIP LOCKED"#,
        company_id,
        tz,
        stale_hours,
        buffer_hours,
        unscheduled_min_open_hours,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.employee_id)).collect())
}

/// Find and lock a single employee's stale prior-local-day open session during
/// a live check-in transaction. Uses `FOR UPDATE OF ar` (no `SKIP LOCKED`) so
/// concurrent writers serialize deterministically.
pub async fn find_stale_open_for_employee_checkin(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
    tz: &str,
    stale_hours: i32,
    buffer_hours: i32,
    unscheduled_min_open_hours: i32,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        r#"SELECT ar.id
           FROM attendance_records ar
           LEFT JOIN LATERAL (
               WITH today_plan AS (
                   SELECT COALESCE(ews0.is_active, FALSE) AND COALESCE(ews0.is_open, FALSE) AS is_open_today
                   FROM (SELECT 1) AS _
                   LEFT JOIN LATERAL public.effective_employee_shift(
                       ar.employee_id, (ar.check_in_at AT TIME ZONE $3)::date
                   ) ews0 ON TRUE
               ),
               d AS (
                   SELECT (ar.check_in_at AT TIME ZONE $3)::date - v.k AS day, v.k
                   FROM (VALUES (-1), (0), (1)) v(k)
               ),
               plan AS (
                   SELECT d.day, d.k,
                          CASE
                              WHEN ews.is_active IS TRUE THEN NOT ews.is_day_off AND NOT ews.is_open
                              ELSE ws.start_time IS NOT NULL
                                   AND COALESCE(
                                       wdc.is_working_day,
                                       NOT EXISTS (SELECT 1 FROM public.working_day_config w WHERE w.company_id = ar.company_id)
                                           AND EXTRACT(DOW FROM d.day)::int BETWEEN 1 AND 5
                                   )
                          END AS has_plan,
                          CASE WHEN ews.is_active IS TRUE THEN ews.start_time ELSE ws.start_time END AS st,
                          CASE WHEN ews.is_active IS TRUE THEN ews.end_time ELSE ws.end_time END AS en,
                          COALESCE(CASE WHEN ews.is_active IS TRUE THEN ews.grace_minutes ELSE ws.grace_minutes END, 0) AS gr,
                          COALESCE(ews.is_active, FALSE) AS personal
                   FROM d
                   CROSS JOIN today_plan tp
                   LEFT JOIN LATERAL public.effective_employee_shift(ar.employee_id, d.day) ews ON TRUE
                   LEFT JOIN public.company_work_schedules ws
                          ON ws.company_id = ar.company_id AND ws.is_default = TRUE
                   LEFT JOIN public.working_day_config wdc
                          ON wdc.company_id = ar.company_id AND wdc.day_of_week = EXTRACT(DOW FROM d.day)::int
                   WHERE NOT tp.is_open_today
               ),
               windows AS (
                   SELECT p.k, p.personal,
                          (p.day + p.st) AT TIME ZONE $3 AS starts_at,
                          ((p.day + p.st) AT TIME ZONE $3) + make_interval(mins => GREATEST(p.gr, 0)) AS late_after,
                          ((p.day + p.st)
                           + CASE WHEN p.en > p.st THEN p.en - p.st ELSE p.en - p.st + INTERVAL '1 day' END
                          ) AT TIME ZONE $3 AS ends_at
                   FROM plan p
                   WHERE p.has_plan AND p.st IS NOT NULL AND p.en IS NOT NULL
               ),
               ranked AS (
                   SELECT w.k, w.ends_at, w.personal,
                          CASE
                              WHEN ar.check_in_at >= w.starts_at - INTERVAL '6 hours'
                               AND ar.check_in_at <= w.late_after THEN 1
                              WHEN ar.check_in_at > w.late_after
                               AND ar.check_in_at < w.ends_at THEN 2
                              WHEN w.k = 0 THEN 3
                              ELSE 9
                          END AS tier
                   FROM windows w
               )
               SELECT ranked.ends_at, ranked.personal
               FROM ranked
               WHERE ranked.tier <= 3
               ORDER BY ranked.tier ASC, ranked.k ASC, ranked.ends_at DESC
               LIMIT 1
           ) s ON TRUE
           CROSS JOIN LATERAL (
               SELECT GREATEST(
                   ar.check_in_at,
                   COALESCE((
                       SELECT MAX(GREATEST(ab.started_at, COALESCE(ab.ended_at, ab.started_at)))
                       FROM attendance_breaks ab
                       WHERE ab.attendance_record_id = ar.id AND ab.company_id = ar.company_id
                   ), ar.check_in_at)
               ) AS synthetic_check_out_at
           ) b
           WHERE ar.company_id = $1
             AND ar.employee_id = $2
             AND ar.check_out_at IS NULL
             AND ar.status <> 'absent'
             AND ar.check_in_at <= NOW()
             AND (ar.check_in_at AT TIME ZONE $3)::date < (NOW() AT TIME ZONE $3)::date
             AND (
                 (
                     s.ends_at IS NOT NULL
                     AND ar.check_in_at < s.ends_at
                     AND (
                         NOW() > s.ends_at + make_interval(hours => $5)
                         OR ar.check_in_at < NOW() - INTERVAL '24 hours'
                     )
                     -- Company-default fallback only (no personal shift): also require the
                     -- session to have been open for the unscheduled minimum.
                     AND (
                         COALESCE(s.personal, FALSE)
                         OR ar.check_in_at <= NOW() - make_interval(hours => $6)
                     )
                 )
                 OR (
                     (s.ends_at IS NULL OR ar.check_in_at >= s.ends_at)
                     AND ar.check_in_at < NOW() - make_interval(hours => $4)
                 )
             )
             AND NOT EXISTS (
                 SELECT 1
                 FROM public.payroll_runs pr
                 JOIN public.payroll_items pi ON pi.payroll_run_id = pr.id
                 WHERE pr.company_id = ar.company_id
                   AND pi.employee_id = ar.employee_id
                   AND pr.status IN ('processing', 'processed', 'pending_approval', 'approved', 'paid')
                   AND pr.period_start <= (b.synthetic_check_out_at AT TIME ZONE $3)::date
                   AND pr.period_end >= (ar.check_in_at AT TIME ZONE $3)::date
             )
           ORDER BY ar.check_in_at
           LIMIT 1
           FOR UPDATE OF ar"#,
        company_id,
        employee_id,
        tz,
        stale_hours,
        buffer_hours,
        unscheduled_min_open_hours,
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(id)
}

/// End the given open sessions without inventing hours: re-locks candidate rows
/// and revalidates the finalized `[check_in_at, synthetic_check_out_at]` range
/// against processed payroll periods before closing any open break at its own
/// start, setting hours/overtime to zero, and flagging `auto_closed_at`.
pub async fn auto_close_sessions(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    record_ids: &[Uuid],
    tz: &str,
) -> AppResult<Vec<Uuid>> {
    if record_ids.is_empty() {
        return Ok(Vec::new());
    }
    let eligible_ids = sqlx::query_scalar!(
        r#"WITH locked_rows AS (
               SELECT ar.id, ar.company_id, ar.employee_id, ar.check_in_at
               FROM attendance_records ar
               WHERE ar.company_id = $1
                 AND ar.id = ANY($2)
                 AND ar.check_out_at IS NULL
               ORDER BY ar.id
               FOR UPDATE
           ),
           bounds AS (
               SELECT lr.id, lr.company_id, lr.employee_id, lr.check_in_at,
                      GREATEST(
                          lr.check_in_at,
                          COALESCE((
                              SELECT MAX(GREATEST(ab.started_at, COALESCE(ab.ended_at, ab.started_at)))
                              FROM attendance_breaks ab
                              WHERE ab.attendance_record_id = lr.id
                                AND ab.company_id = lr.company_id
                          ), lr.check_in_at)
                      ) AS synthetic_check_out_at
               FROM locked_rows lr
           )
           SELECT b.id
           FROM bounds b
           WHERE NOT EXISTS (
               SELECT 1
               FROM public.payroll_runs pr
               JOIN public.payroll_items pi ON pi.payroll_run_id = pr.id
               WHERE pr.company_id = b.company_id
                 AND pi.employee_id = b.employee_id
                 AND pr.status IN ('processing', 'processed', 'pending_approval', 'approved', 'paid')
                 AND pr.period_start <= (b.synthetic_check_out_at AT TIME ZONE $3)::date
                 AND pr.period_end >= (b.check_in_at AT TIME ZONE $3)::date
           )
           ORDER BY b.id"#,
        company_id,
        record_ids,
        tz,
    )
    .fetch_all(&mut *conn)
    .await?;

    if eligible_ids.is_empty() {
        return Ok(Vec::new());
    }

    sqlx::query!(
        r#"UPDATE attendance_breaks
           SET ended_at = started_at
           WHERE company_id = $1
             AND attendance_record_id = ANY($2)
             AND ended_at IS NULL"#,
        company_id,
        &eligible_ids,
    )
    .execute(&mut *conn)
    .await?;

    let closed = sqlx::query_scalar!(
        r#"UPDATE attendance_records ar
           SET check_out_at = GREATEST(
                   ar.check_in_at,
                   COALESCE((
                       SELECT MAX(GREATEST(ab.started_at, COALESCE(ab.ended_at, ab.started_at)))
                       FROM attendance_breaks ab
                       WHERE ab.attendance_record_id = ar.id AND ab.company_id = ar.company_id
                   ), ar.check_in_at)
               ),
               hours_worked = 0,
               overtime_hours = 0,
               early_leave_minutes = NULL,
               auto_closed_at = NOW(),
               anomaly_flags = ARRAY(
                   SELECT DISTINCT f FROM unnest(ar.anomaly_flags || ARRAY['auto_closed']::text[]) AS f
                   ORDER BY f
               ),
               updated_at = NOW()
           WHERE ar.company_id = $1
             AND ar.id = ANY($2)
             AND ar.check_out_at IS NULL
           RETURNING ar.id"#,
        company_id,
        &eligible_ids,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(closed)
}
