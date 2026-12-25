use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::MAX_ANOMALY_RANGE_DAYS;
use super::normalize_absent_check_out;
use super::settings::get_company_timezone;
use crate::core::error::{AppError, AppResult};
use crate::core::timezone::{self, Tz};
use crate::models::attendance::{
    AnomalyReportSummary, AttendanceAnomaliesQuery, AttendanceAnomaliesReport,
    AttendanceExportQuery, AttendanceListQuery, AttendanceRecord, AttendanceRecordWithEmployee,
    AttendanceSummaryItem, AttendanceSummaryQuery, ManualAttendanceRequest, PaginatedAttendance,
    UpdateAttendanceRecordRequest,
};
use crate::repositories::reads::attendance as attendance_reads;
use crate::repositories::{
    attendance_records, audit_logs, clock, employee_attendance_devices, employees, payroll_runs,
    users,
};
use crate::services::audit_service::{self, AuditRequestMeta};
use crate::services::csv_helpers;

/// Bound on the correction reason. It is prefixed and stored in
/// `audit_logs.description` (varchar(500)); leaving room for the prefix keeps
/// a long reason a 400, not a failed transaction.
const MAX_CORRECTION_REASON_CHARS: usize = 400;

/// Company administrators and platform owners may correct or create their own
/// attendance. Other roles with `manage_attendance` (HR, manager, or a group
/// grant) still need a different administrator, so a lone operator cannot
/// quietly rewrite their own hours.
pub(super) fn actor_can_override_own_attendance(roles: &[String]) -> bool {
    roles
        .iter()
        .any(|role| role == "super_admin" || role == "admin")
}

/// Longest span a single corrected session may cover.
///
/// Not an arbitrary number: it is the invariant the rest of the system already
/// enforces. Check-out only matches an open record inside 24 hours, and an
/// employee with an older open session is told to ask an administrator — "a
/// session is at most one day" is the documented model, and the correction path
/// was the one place that had escaped it. Unbounded, it wrote `hours_worked`
/// straight past `numeric(5,2)` (a 500 that also rolled the correction back),
/// and — worse, because it is silent — a 40-day "session" just under that
/// ceiling committed cleanly with ~951 payable hours in `overtime_hours`, which
/// feeds payroll.
pub(super) const MAX_CORRECTION_SPAN_HOURS: i64 = 24;

pub async fn get_attendance_anomalies(
    pool: &PgPool,
    company_id: Uuid,
    q: &AttendanceAnomaliesQuery,
) -> AppResult<AttendanceAnomaliesReport> {
    let tz = get_company_timezone(pool, company_id).await;
    let (date_from, date_to) = match (q.date_from, q.date_to) {
        (Some(from), Some(to)) => (from, to),
        _ => {
            let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
            let to = q.date_to.unwrap_or(today);
            let from = q.date_from.unwrap_or_else(|| to - time::Duration::days(29));
            (from, to)
        }
    };

    if date_from > date_to {
        return Err(AppError::BadRequest(format!(
            "The start date ({date_from}) must not be after the end date ({date_to})"
        )));
    }
    if (date_to - date_from).whole_days() > MAX_ANOMALY_RANGE_DAYS {
        return Err(AppError::BadRequest(format!(
            "Anomaly range may cover at most {MAX_ANOMALY_RANGE_DAYS} days"
        )));
    }

    let flagged_records =
        attendance_reads::count_flagged_records_in_range(pool, company_id, &tz, date_from, date_to)
            .await?;
    let pending_devices =
        employee_attendance_devices::count_pending_for_company(pool, company_id).await?;
    let shared_device_events =
        attendance_reads::shared_device_events(pool, company_id, &tz, date_from, date_to).await?;
    let paired_checkins =
        attendance_reads::paired_checkins(pool, company_id, &tz, date_from, date_to).await?;

    Ok(AttendanceAnomaliesReport {
        date_from,
        date_to,
        summary: AnomalyReportSummary {
            flagged_records,
            shared_device_incidents: shared_device_events.len() as i64,
            paired_clusters: paired_checkins.len() as i64,
            pending_devices,
        },
        shared_device_events,
        paired_checkins,
    })
}

// ─── List / Query ───

pub async fn list_attendance(
    pool: &PgPool,
    company_id: Uuid,
    q: &AttendanceListQuery,
) -> AppResult<PaginatedAttendance<AttendanceRecordWithEmployee>> {
    let tz = get_company_timezone(pool, company_id).await;
    attendance_reads::list_with_employee(pool, company_id, &tz, q).await
}

pub async fn get_my_attendance(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
    q: &AttendanceListQuery,
) -> AppResult<PaginatedAttendance<AttendanceRecord>> {
    let tz = get_company_timezone(pool, company_id).await;
    attendance_reads::list_for_employee(pool, employee_id, &tz, q).await
}

/// Get today's check-in for the current employee (if any), falling back to an
/// open check-in started strictly within the last 24 hours (matching checkout
/// eligibility) for overnight/night-shift workers.
pub async fn get_today_checkin(
    pool: &PgPool,
    employee_id: Uuid,
    company_id: Uuid,
) -> AppResult<Option<AttendanceRecord>> {
    if let Some(open) =
        attendance_records::find_latest_open_24h(pool, employee_id, company_id).await?
    {
        return Ok(Some(open));
    }
    let tz = get_company_timezone(pool, company_id).await;
    attendance_records::get_today(pool, employee_id, &tz).await
}

pub async fn manual_attendance(
    pool: &PgPool,
    company_id: Uuid,
    req: ManualAttendanceRequest,
    created_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<AttendanceRecord> {
    // The employee must belong to the caller's company. The composite tenant
    // FK also blocks a cross-tenant insert, but as an opaque 500 — and a
    // cross-tenant *open* record would occupy the victim's one-open-session
    // slot. Reject explicitly with an actionable error instead.
    if !employees::exists_in_company(pool, req.employee_id, company_id).await? {
        return Err(AppError::NotFound(
            "Employee not found in your company".into(),
        ));
    }

    let is_self_target =
        users::is_employee_owned_by_user(pool, created_by, req.employee_id, company_id).await?;
    let actor_can_override_own = users::get_by_id(pool, created_by)
        .await?
        .is_some_and(|u| actor_can_override_own_attendance(&u.roles));
    if is_self_target && !actor_can_override_own {
        return Err(AppError::Forbidden(
            "You cannot create manual attendance records for yourself. Ask another administrator, or a super admin, to record it."
                .into(),
        ));
    }

    let status = req.status.as_deref().unwrap_or("present");
    if !matches!(status, "present" | "late" | "absent" | "half_day") {
        return Err(AppError::BadRequest(
            "Status must be 'present', 'late', 'absent', or 'half_day'".into(),
        ));
    }
    let check_out_at = normalize_absent_check_out(status, req.check_in_at, req.check_out_at);
    let now = OffsetDateTime::now_utc();
    if check_out_at.is_none() && req.check_in_at > now {
        return Err(AppError::BadRequest(
            "An open attendance record cannot have a future check-in time".into(),
        ));
    }
    if req.check_in_at > now || check_out_at.is_some_and(|check_out| check_out > now) {
        return Err(AppError::BadRequest(
            "Attendance check-in and check-out times cannot be in the future".into(),
        ));
    }
    if check_out_at.is_some_and(|check_out| check_out < req.check_in_at) {
        return Err(AppError::BadRequest(
            "Check-out time must not be before check-in time".into(),
        ));
    }
    validate_correction_span(req.check_in_at, check_out_at)?;

    let tz_str = get_company_timezone(pool, company_id).await;
    let zone = timezone::parse(&tz_str).unwrap_or_else(timezone::default_zone);
    let start_date = timezone::local_date(req.check_in_at, &zone);
    let end_date = check_out_at
        .map(|co| timezone::local_date(co, &zone))
        .unwrap_or(start_date);
    if payroll_runs::has_non_draft_covering_dates(
        pool,
        company_id,
        req.employee_id,
        start_date.min(end_date),
        start_date.max(end_date),
    )
    .await?
    {
        return Err(AppError::BadRequest(
            "Attendance is locked for this date because a payroll run covering it has been processed. Cancel or reverse that payroll run before adding attendance."
                .into(),
        ));
    }

    let record = match attendance_records::insert_manual(
        pool,
        company_id,
        req.employee_id,
        req.check_in_at,
        check_out_at,
        status,
        req.notes.as_deref(),
        created_by,
        &tz_str,
    )
    .await
    {
        Ok(r) => r,
        Err(AppError::Database(sqlx::Error::Database(db_err)))
            if db_err.code().as_deref() == Some("23505") =>
        {
            return Err(AppError::Conflict(
                "This employee already has an open attendance session".into(),
            ));
        }
        Err(e) => return Err(e),
    };
    let mut record = record;
    record.early_leave_minutes =
        attendance_records::refresh_early_leave(pool, record.id, &tz_str).await?;

    let _ = audit_service::log_action_with_metadata(
        pool,
        Some(company_id),
        Some(created_by),
        "create",
        "attendance_record",
        Some(record.id),
        None,
        Some(serde_json::to_value(&record).unwrap_or_default()),
        Some("Manual attendance record created"),
        audit_meta,
    )
    .await;

    if is_self_target && actor_can_override_own {
        let _ = audit_service::log_action_with_metadata(
            pool,
            Some(company_id),
            Some(created_by),
            "self_attendance_override",
            "attendance_record",
            Some(record.id),
            None,
            Some(serde_json::json!({
                "employee_id": record.employee_id,
                "action": "manual_attendance",
                "self_target": true,
            })),
            Some(
                "Administrator created manual attendance for own employee record (override logged)",
            ),
            audit_meta,
        )
        .await;
    }

    Ok(record)
}

// ─── Attendance Correction ───

/// Reject a correction whose two timestamps describe a session longer than one
/// day. Pure, so the boundary is testable without a database.
///
/// This does change one workflow: HR closing a three-week-old open session must
/// now correct the check-in as well, rather than only supplying a check-out.
/// That is the right outcome — recording 500 hours worked was never correct —
/// so the message names both remedies.
pub(super) fn validate_correction_span(
    check_in: time::OffsetDateTime,
    check_out: Option<time::OffsetDateTime>,
) -> AppResult<()> {
    let Some(check_out) = check_out else {
        return Ok(());
    };
    if check_out - check_in > time::Duration::hours(MAX_CORRECTION_SPAN_HOURS) {
        return Err(AppError::BadRequest(format!(
            "A single attendance session cannot span more than {MAX_CORRECTION_SPAN_HOURS} hours. \
             Correct the check-in time as well, or clear the check-out to leave the session open."
        )));
    }
    Ok(())
}

pub async fn update_attendance_record(
    pool: &PgPool,
    company_id: Uuid,
    record_id: Uuid,
    req: &UpdateAttendanceRecordRequest,
    updated_by: Uuid,
    audit_meta: Option<&AuditRequestMeta>,
) -> AppResult<AttendanceRecord> {
    let reason = req.reason.trim();
    if reason.is_empty() {
        return Err(AppError::BadRequest(
            "A reason for the correction is required".into(),
        ));
    }
    // The reason is concatenated into audit_logs.description, which is
    // varchar(500). Reject over-long input with an actionable 400 rather than
    // letting the INSERT raise 22001 and roll back the correction as a 500.
    if reason.chars().count() > MAX_CORRECTION_REASON_CHARS {
        return Err(AppError::BadRequest(format!(
            "Reason must be {MAX_CORRECTION_REASON_CHARS} characters or fewer"
        )));
    }

    let tz_str = get_company_timezone(pool, company_id).await;
    let zone = timezone::parse(&tz_str).unwrap_or_else(timezone::default_zone);

    // Lock, read, update, and audit atomically inside a transaction so concurrent
    // corrections to the same record cannot lose an update or compute stale hours.
    let mut tx = pool.begin().await?;

    let existing = attendance_records::get_by_id_locked(&mut *tx, record_id, company_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Attendance record not found".into()))?;
    if !employees::exists_in_company(&mut *tx, existing.employee_id, company_id).await? {
        return Err(AppError::NotFound("Employee not found".into()));
    }

    let is_self_target =
        users::is_employee_owned_by_user(&mut *tx, updated_by, existing.employee_id, company_id)
            .await?;
    let actor_can_override_own = users::get_by_id(&mut *tx, updated_by)
        .await?
        .is_some_and(|u| actor_can_override_own_attendance(&u.roles));
    if is_self_target && !actor_can_override_own {
        return Err(AppError::Forbidden(
            "You cannot modify your own attendance record. Ask another administrator, or a super admin, to correct it."
                .into(),
        ));
    }

    let check_in = req.check_in_at.unwrap_or(existing.check_in_at);
    let status = req.status.as_deref().unwrap_or(&existing.status);

    // Tri-state per field: value = set, clear flag = clear, neither = keep.
    let notes = if req.clear_notes.unwrap_or(false) {
        None
    } else {
        req.notes.as_deref().or(existing.notes.as_deref())
    };
    let check_out = if req.clear_check_out.unwrap_or(false) {
        // Reopening the session; normalize_absent_check_out below re-closes
        // absent rows, which must never be open.
        None
    } else {
        req.check_out_at.or(existing.check_out_at)
    };
    let check_out = normalize_absent_check_out(status, check_in, check_out);

    // Validate status
    if !matches!(status, "present" | "late" | "absent" | "half_day") {
        return Err(AppError::BadRequest(
            "Status must be 'present', 'late', 'absent', or 'half_day'".into(),
        ));
    }

    let now = OffsetDateTime::now_utc();
    if check_in > now || check_out.is_some_and(|value| value > now) {
        return Err(AppError::BadRequest(
            "Attendance check-in and check-out times cannot be in the future".into(),
        ));
    }

    if check_out.is_some_and(|value| value < check_in) {
        return Err(AppError::BadRequest(
            "Check-out time must not be before check-in time".into(),
        ));
    }

    validate_correction_span(check_in, check_out)?;

    let old_start = timezone::local_date(existing.check_in_at, &zone);
    let old_end = existing
        .check_out_at
        .map(|co| timezone::local_date(co, &zone))
        .unwrap_or(old_start);
    let new_start = timezone::local_date(check_in, &zone);
    let new_end = check_out
        .map(|co| timezone::local_date(co, &zone))
        .unwrap_or(new_start);
    if payroll_runs::has_non_draft_covering_dates(
        &mut *tx,
        company_id,
        existing.employee_id,
        old_start.min(old_end),
        old_start.max(old_end),
    )
    .await?
        || payroll_runs::has_non_draft_covering_dates(
            &mut *tx,
            company_id,
            existing.employee_id,
            new_start.min(new_end),
            new_start.max(new_end),
        )
        .await?
    {
        return Err(AppError::BadRequest(
            "Attendance is locked for this date because a payroll run covering it has been processed. Cancel or reverse that payroll run before changing this record."
                .into(),
        ));
    }

    let record = match attendance_records::update(
        &mut tx, record_id, company_id, check_in, check_out, status, notes, &tz_str,
    )
    .await
    {
        Ok(record) => record,
        Err(AppError::Database(sqlx::Error::Database(db_err))) => {
            // Owned, so the fall-through arm can still hand the original error
            // back rather than borrowing it for the length of the match.
            let code = db_err.code().map(|code| code.into_owned());
            // The derived-hours expressions can only fail in ways an operator
            // can act on, so none of them may surface as a bare 500 that also
            // rolls the correction back with no explanation.
            return Err(match code.as_deref() {
                // Reopening a session (clearing its check-out) collides with
                // the one-open-session-per-employee index when the employee
                // already has another open record.
                Some("23505") => AppError::Conflict(
                    "This employee already has another open session. Close that one before reopening this record.".into(),
                ),
                // numeric_value_out_of_range: hours_worked/overtime_hours are
                // numeric(5,2), so a span past ~41.7 days overflows. Unreachable
                // behind the 24 h guard above; kept so no future arithmetic can
                // reintroduce the 500.
                Some("22003") => AppError::BadRequest(
                    "The corrected times produce an implausible number of hours worked. Check the check-in and check-out dates.".into(),
                ),
                // check_violation: attendance_records_hours_check and the
                // overtime-within-hours constraint added by 1012.
                Some("23514") => AppError::BadRequest(
                    "The corrected times fail an attendance consistency rule (hours worked and overtime must both be plausible). Check the check-in and check-out dates.".into(),
                ),
                _ => AppError::Database(sqlx::Error::Database(db_err)),
            });
        }
        Err(e) => return Err(e),
    };
    let mut record = record;
    record.early_leave_minutes =
        attendance_records::refresh_early_leave(&mut *tx, record.id, &tz_str).await?;

    let old_vals = serde_json::json!({
        "check_in_at": crate::core::datetime::format_rfc3339(existing.check_in_at),
        "check_out_at": existing.check_out_at.map(crate::core::datetime::format_rfc3339),
        "status": existing.status,
        "notes": existing.notes,
    });
    let new_vals = serde_json::json!({
        "check_in_at": crate::core::datetime::format_rfc3339(record.check_in_at),
        "check_out_at": record.check_out_at.map(crate::core::datetime::format_rfc3339),
        "status": record.status,
        "notes": record.notes,
        "reason": reason,
    });

    audit_logs::insert(
        &mut *tx,
        Some(company_id),
        Some(updated_by),
        "update",
        "attendance_record",
        Some(record_id),
        Some(old_vals),
        Some(new_vals),
        Some(&format!("Attendance record corrected: {reason}")),
        audit_meta.and_then(|meta| meta.ip_address.as_deref()),
        audit_meta.and_then(|meta| meta.user_agent.as_deref()),
    )
    .await?;

    if is_self_target && actor_can_override_own {
        let override_vals = serde_json::json!({
            "employee_id": record.employee_id,
            "action": "update_attendance_record",
            "self_target": true,
        });
        audit_logs::insert(
            &mut *tx,
            Some(company_id),
            Some(updated_by),
            "self_attendance_override",
            "attendance_record",
            Some(record_id),
            None,
            Some(override_vals),
            Some("Administrator modified own attendance record (override logged)"),
            audit_meta.and_then(|meta| meta.ip_address.as_deref()),
            audit_meta.and_then(|meta| meta.user_agent.as_deref()),
        )
        .await?;
    }

    tx.commit().await?;

    Ok(record)
}

// ─── Attendance Summary ───

/// Per-employee aggregate for a date range. Employees with no records still appear (zero counts).
pub async fn get_attendance_summary(
    pool: &PgPool,
    company_id: Uuid,
    q: &AttendanceSummaryQuery,
) -> AppResult<Vec<AttendanceSummaryItem>> {
    if q.date_from > q.date_to {
        return Err(AppError::BadRequest(format!(
            "The start date ({}) must not be after the end date ({})",
            q.date_from, q.date_to
        )));
    }
    if (q.date_to - q.date_from).whole_days() > MAX_EXPORT_RANGE_DAYS {
        return Err(AppError::BadRequest(format!(
            "Attendance summary may cover at most {MAX_EXPORT_RANGE_DAYS} days. Narrow the date range."
        )));
    }
    let tz = get_company_timezone(pool, company_id).await;
    attendance_reads::summary(pool, company_id, &tz, q).await
}

// ─── CSV Export ───

pub(super) fn write_attendance_csv_rows(
    records: &[AttendanceRecordWithEmployee],
    zone: Tz,
) -> AppResult<String> {
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Date",
        "Employee Number",
        "Name",
        "Department",
        "Check In",
        "Check Out",
        "Hours Worked",
        "Overtime Hours",
        "Method",
        "Status",
        "Outside Geofence",
        "Offsite Network",
        "Anomaly Flags",
        "Notes",
        "Early Leave Minutes",
        "Auto Closed",
    ])
    .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;

    for r in records {
        let (date, check_in, check_out) = render_local(r.check_in_at, r.check_out_at, &zone);
        let hours = r.hours_worked.map(|h| h.to_string()).unwrap_or_default();
        let ot = r.overtime_hours.map(|h| h.to_string()).unwrap_or_default();
        let outside = r
            .is_outside_geofence
            .map(|b| if b { "Yes" } else { "No" })
            .unwrap_or("No");
        let offsite_net = r
            .is_offsite_network
            .map(|b| if b { "Yes" } else { "No" })
            .unwrap_or("No");
        let anomaly_flags = csv_helpers::neutralize_formula(&r.anomaly_flags.join("; "));
        let notes = csv_helpers::neutralize_formula(r.notes.as_deref().unwrap_or(""));
        let dept = csv_helpers::neutralize_formula(r.department.as_deref().unwrap_or(""));
        let name = csv_helpers::neutralize_formula(&r.full_name);
        let employee_number = csv_helpers::neutralize_formula(&r.employee_number);
        let method = csv_helpers::neutralize_formula(&r.method);
        let status = csv_helpers::neutralize_formula(&r.status);
        let early_leave = r
            .early_leave_minutes
            .map(|m| m.to_string())
            .unwrap_or_default();
        let auto_closed = if r.auto_closed_at.is_some() {
            "Yes"
        } else {
            "No"
        };

        wtr.write_record([
            date.as_str(),
            employee_number.as_str(),
            name.as_str(),
            dept.as_str(),
            check_in.as_str(),
            check_out.as_str(),
            hours.as_str(),
            ot.as_str(),
            method.as_str(),
            status.as_str(),
            outside,
            offsite_net,
            anomaly_flags.as_str(),
            notes.as_str(),
            early_leave.as_str(),
            auto_closed,
        ])
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV error: {e}")))?;
    String::from_utf8(bytes).map_err(|e| AppError::Internal(format!("CSV UTF-8 error: {e}")))
}

/// The zone the CSV renders in. `get_company_timezone` already sanitizes, so
/// the fallback arm is unreachable in practice; it is here so the export cannot
/// take a panic path on a value that somehow slipped past the sanitizer.
/// `zone_default_matches_the_platform_fallback` pins the two to each other.
pub(super) fn render_zone(tz: &str) -> Tz {
    timezone::parse(tz).unwrap_or_else(timezone::default_zone)
}

/// One record's local calendar date and wall-clock times, as `(date, check-in,
/// check-out)`; the check-out is empty for an open session.
///
/// The invariant: the printed date must be the *same* local calendar day the
/// SQL range filtered on. That holds only when both sides consult the tz
/// database. A hardcoded UTC+8 offset put a Jakarta tenant's 23:30 check-in on
/// the following day — a row dated outside the range they asked for. Resolving
/// a `FixedOffset` once per export would fail the same way across a DST
/// transition inside the range, and both Europe/London and Australia/Sydney
/// ship in the settings picker; `timezone::local_date_and_time` resolves per instant.
///
/// Pure and zone-parameterised so the boundary cases are unit-testable without
/// a database.
pub(super) fn render_local(
    check_in: time::OffsetDateTime,
    check_out: Option<time::OffsetDateTime>,
    zone: &Tz,
) -> (String, String, String) {
    let (local_date, local_in) = timezone::local_date_and_time(check_in, zone);
    (
        local_date,
        local_in,
        check_out
            .map(|t| timezone::local_date_and_time(t, zone).1)
            .unwrap_or_default(),
    )
}

/// Longest span one export may cover. A full statutory year plus a leap day is
/// a real year-end need; anything past that is a mistake or an attack.
pub(crate) const MAX_EXPORT_RANGE_DAYS: i64 = 366;

/// Hard row ceiling, as the backstop the span cap cannot provide: a
/// 2,000-employee tenant exporting a legitimate year is ~700k rows, and the
/// whole file is buffered before any of it ships. Failing is deliberate —
/// silently truncating hands an admin a short CSV they cannot distinguish from
/// a complete one.
const MAX_EXPORT_ROWS: usize = 100_000;

pub async fn export_attendance_csv(
    pool: &PgPool,
    company_id: Uuid,
    q: &AttendanceExportQuery,
) -> AppResult<String> {
    export_attendance_csv_bounded(pool, company_id, q, MAX_EXPORT_ROWS).await
}

/// `export_attendance_csv` with the row ceiling as a parameter, so the
/// truncation behaviour can be tested against three seeded rows instead of a
/// hundred thousand.
pub(crate) async fn export_attendance_csv_bounded(
    pool: &PgPool,
    company_id: Uuid,
    q: &AttendanceExportQuery,
    max_rows: usize,
) -> AppResult<String> {
    let tz = get_company_timezone(pool, company_id).await;

    // Default each bound *independently*. Requiring both to be absent meant a
    // lone `date_from` skipped the month default entirely and the reads layer
    // emitted only the one bound it was given — an open-ended scan of the
    // tenant's whole history.
    let (date_from, date_to) = match (q.date_from, q.date_to) {
        (Some(from), Some(to)) => (from, to),
        _ => {
            let (today, _) = clock::date_and_time_in_tz(pool, &tz).await?;
            let to = q.date_to.unwrap_or(today);
            // Anchored on the resolved `to`, not on today: a lone
            // `date_to=2024-01-15` then means 2024-01-01..2024-01-15 — the
            // month the admin actually asked about — rather than a range that
            // ends before it starts.
            let from = q
                .date_from
                .unwrap_or_else(|| to.replace_day(1).unwrap_or(to));
            (from, to)
        }
    };

    // Both of these silently returned an empty (or enormous) 200 before.
    if date_from > date_to {
        return Err(AppError::BadRequest(format!(
            "The start date ({date_from}) must not be after the end date ({date_to})"
        )));
    }
    if (date_to - date_from).whole_days() > MAX_EXPORT_RANGE_DAYS {
        return Err(AppError::BadRequest(format!(
            "An export may cover at most {MAX_EXPORT_RANGE_DAYS} days. Narrow the date range."
        )));
    }

    let q = AttendanceExportQuery {
        date_from: Some(date_from),
        date_to: Some(date_to),
        employee_id: q.employee_id,
        status: q.status.clone(),
        method: q.method.clone(),
        open_only: q.open_only,
        outside_geofence_only: q.outside_geofence_only,
        offsite_network_only: q.offsite_network_only,
        flagged_only: q.flagged_only,
        has_photo: q.has_photo,
    };

    // The read asks for one row more than the ceiling; its presence is the
    // "truncated" signal, with no second COUNT round trip.
    let limit = i64::try_from(max_rows).unwrap_or(i64::MAX);
    let records = attendance_reads::export_rows(pool, company_id, &tz, &q, limit).await?;
    if records.len() > max_rows {
        return Err(AppError::PayloadTooLarge(format!(
            "This export covers more than {max_rows} records. Narrow the date range or filter by employee."
        )));
    }

    let zone = render_zone(&tz);
    tokio::task::spawn_blocking(move || write_attendance_csv_rows(&records, zone))
        .await
        .map_err(|e| AppError::Internal(format!("Attendance CSV task failed: {e}")))?
}
