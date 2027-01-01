use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rust_decimal::Decimal;
use time::{Date, Duration, OffsetDateTime, Time};
use uuid::Uuid;

use crate::core::error::AppError;
use crate::models::attendance::{
    AttendanceAnomaliesQuery, AttendanceExportQuery, AttendanceSummaryQuery,
    CreatePersonalQrRequest, DeviceProofRequest, EnrollDeviceRequest, KioskCheckInRequest,
    ManualAttendanceRequest, UpdateAttendanceRecordRequest,
    UpdateAttendanceSecuritySettingsRequest,
};
use crate::models::company_location::{CreateLocationRequest, UpdateLocationRequest};
use crate::models::work_schedule::{CreateWorkScheduleRequest, UpdateWorkScheduleRequest};
use crate::repositories::attendance_records;
use crate::repositories::reads::attendance as attendance_reads;
use crate::services::attendance_service::CheckInContext;
use crate::services::{
    attendance_device_service, attendance_service, geofence_service, work_schedule_service,
};
use crate::tests::support::{
    seed_company, seed_company_and_employee, seed_employee, seed_user, skip_if_no_db,
};

const KL: &str = "Asia/Kuala_Lumpur";

/// Regression test for the `::int16` day-of-week bug: an employee-specific work
/// schedule for *today's* weekday must be matched so a check-in after the start
/// time is flagged "late". The employee-schedule lookup filters on day_of_week,
/// so before the fix (dow always 0/Sunday) this row was missed on weekdays and
/// the status wrongly fell through to "present".
#[tokio::test]
async fn checkin_status_matches_employee_schedule_for_today() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    // Schedule for today's KL weekday starting at 00:00:01 with no grace, so any
    // real-time check-in is "late". day_of_week is computed in the same timezone
    // determine_checkin_status uses (no company default row => Asia/Kuala_Lumpur).
    sqlx::query(
        r#"INSERT INTO employee_work_schedules
           (employee_id, company_id, day_of_week, start_time, end_time, grace_minutes, is_active)
           VALUES ($1, $2, EXTRACT(DOW FROM (NOW() AT TIME ZONE 'Asia/Kuala_Lumpur'))::int2,
                   TIME '00:00:01', TIME '23:59:59', 0, TRUE)"#,
    )
    .bind(employee_id)
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("insert employee work schedule");

    let status = attendance_service::determine_checkin_status(
        &pool,
        employee_id,
        company_id,
        "Asia/Kuala_Lumpur",
    )
    .await
    .expect("status determination should succeed");

    assert_eq!(
        status, "late",
        "employee schedule for today's weekday should be matched (requires the ::int2 fix)"
    );
}

/// Helper: insert an open (no check_out_at) attendance record whose
/// `check_in_at` is `hours_ago` hours in the past. Returns the new row's id.
async fn insert_open_record(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
    hours_ago: i32,
) -> uuid::Uuid {
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO attendance_records
           (id, company_id, employee_id, check_in_at, method, status)
           VALUES ($1, $2, $3, NOW() - make_interval(hours => $4), 'manual', 'present')"#,
    )
    .bind(id)
    .bind(company_id)
    .bind(employee_id)
    .bind(hours_ago)
    .execute(pool)
    .await
    .expect("insert attendance record");
    id
}

#[tokio::test]
async fn check_out_matches_open_record_within_24h() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    // Overnight check-in: 20 hours ago, still open.
    let open_id = insert_open_record(&pool, company_id, employee_id, 20).await;

    let record = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("check_out should succeed for a record within 24h");

    assert_eq!(record.id, open_id, "should close the open record");
    assert!(record.check_out_at.is_some(), "check_out_at must be set");
}

#[tokio::test]
async fn check_out_ignores_stale_record_older_than_24h() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    // Only record is 30h old — outside the 24-hour window.
    insert_open_record(&pool, company_id, employee_id, 30).await;

    let err = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect_err("check_out must reject when no in-window open record exists");

    // The stale session is reported as such (with the admin-correction hint),
    // not as "no active check-in" — that advice bounced employees between
    // check-in and check-out errors with no way out.
    assert!(
        format!("{err:?}").contains("more than 24 hours old"),
        "expected stale-session error, got: {err:?}"
    );
}

#[tokio::test]
async fn check_out_is_scoped_to_company() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_a, employee_a) = seed_company_and_employee(&pool).await;
    let (company_b, _employee_b) = seed_company_and_employee(&pool).await;

    // Employee A has an open record at their real company, but the caller
    // asserts company_id = company_b. That mismatch must not close the record.
    insert_open_record(&pool, company_a, employee_a, 4).await;

    let err = attendance_service::check_out(&pool, employee_a, company_b, None, None, None)
        .await
        .expect_err("check_out must not cross company boundaries");
    assert!(format!("{err:?}").contains("No active check-in"));
}

// ─── Auto-absent marking ───

/// Make every day a working day for the company so mark_absent tests can pin
/// arbitrary dates without weekday sensitivity. Tests that expect auto-absence
/// must also call `seed_personal_shifts_all_week` for each employee who should
/// be marked — a 7-day calendar skips staff with no personal shift.
async fn seed_all_working_days(pool: &sqlx::PgPool, company_id: uuid::Uuid) {
    for dow in 0..7 {
        sqlx::query(
            "INSERT INTO working_day_config (company_id, day_of_week, is_working_day)
             VALUES ($1, $2, TRUE)",
        )
        .bind(company_id)
        .bind(dow as i16)
        .execute(pool)
        .await
        .expect("insert working_day_config");
    }
}

/// On a 7-day company calendar, auto-absence skips staff who have no
/// personal shift. Seed a daytime shift for every weekday so tests that
/// pin arbitrary dates still exercise the mark-absent path.
async fn seed_personal_shifts_all_week(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
) {
    let epoch = d(1970, 1, 1);
    for dow in 0..7 {
        insert_shift_row(
            pool,
            company_id,
            employee_id,
            dow as i16,
            epoch,
            true,
            false,
            "09:00",
            "18:00",
        )
        .await;
    }
}

#[tokio::test]
async fn mark_absent_skips_leave_existing_records_and_is_idempotent() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_absent) = seed_company_and_employee(&pool).await;
    let emp_on_leave = seed_employee(&pool, company_id, None, 500_000).await;
    let emp_with_record = seed_employee(&pool, company_id, None, 500_000).await;
    seed_all_working_days(&pool, company_id).await;
    for emp in [emp_absent, emp_on_leave, emp_with_record] {
        seed_personal_shifts_all_week(&pool, company_id, emp).await;
    }

    let target = crate::core::datetime::ymd(2026, 6, 3).unwrap();

    // Approved leave covering the target date.
    let leave_type_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO leave_types (company_id, name) VALUES ($1, 'Test Leave') RETURNING id",
    )
    .bind(company_id)
    .fetch_one(&pool)
    .await
    .expect("insert leave type");
    sqlx::query(
        r#"INSERT INTO leave_requests
           (employee_id, company_id, leave_type_id, start_date, end_date, days, status)
           VALUES ($1, $2, $3, $4, $4, 1, 'approved')"#,
    )
    .bind(emp_on_leave)
    .bind(company_id)
    .bind(leave_type_id)
    .bind(target)
    .execute(&pool)
    .await
    .expect("insert leave request");

    // An existing record on the target local date.
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, ($3::date + TIME '09:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   ($3::date + TIME '18:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   'manual', 'present')"#,
    )
    .bind(company_id)
    .bind(emp_with_record)
    .bind(target)
    .execute(&pool)
    .await
    .expect("insert existing record");

    let marked = attendance_service::mark_absent_for_date(&pool, KL, target, Some(company_id))
        .await
        .expect("mark_absent should succeed");
    assert_eq!(
        marked, 1,
        "only the employee without leave or a record is marked (got {marked})"
    );

    let absent_employee: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT employee_id FROM attendance_records
         WHERE company_id = $1 AND status = 'absent' AND created_by IS NULL
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(company_id)
    .bind(target)
    .fetch_optional(&pool)
    .await
    .expect("query absent rows");
    assert_eq!(absent_employee, Some(emp_absent));

    // Re-running the same date inserts nothing.
    let again = attendance_service::mark_absent_for_date(&pool, KL, target, Some(company_id))
        .await
        .expect("second run should succeed");
    assert_eq!(again, 0, "mark_absent must be idempotent per date");
}

#[tokio::test]
async fn mark_absent_respects_the_employment_window() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, _employed) = seed_company_and_employee(&pool).await;
    seed_all_working_days(&pool, company_id).await;

    // Backfilling a date before the employee joined must not invent an
    // absence. seed_employee sets date_joined = 2020-01-01, so pick earlier.
    let before_joining = crate::core::datetime::ymd(2019, 6, 5).unwrap();
    let marked =
        attendance_service::mark_absent_for_date(&pool, KL, before_joining, Some(company_id))
            .await
            .expect("mark_absent should succeed");
    assert_eq!(
        marked, 0,
        "an employee cannot be absent before they were hired"
    );

    // ...and not after they resigned.
    let resigned = seed_employee(&pool, company_id, None, 500_000).await;
    sqlx::query("UPDATE employees SET date_resigned = $2 WHERE id = $1")
        .bind(resigned)
        .bind(crate::core::datetime::ymd(2026, 5, 31).unwrap())
        .execute(&pool)
        .await
        .expect("set date_resigned");

    let after_leaving = crate::core::datetime::ymd(2026, 6, 10).unwrap();
    attendance_service::mark_absent_for_date(&pool, KL, after_leaving, Some(company_id))
        .await
        .expect("mark_absent should succeed");

    let leaver_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE employee_id = $1 AND status = 'absent'
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(resigned)
    .bind(after_leaving)
    .fetch_one(&pool)
    .await
    .expect("count leaver rows");
    assert_eq!(
        leaver_rows, 0,
        "a resigned employee must not accrue absences after leaving"
    );
}

#[tokio::test]
async fn mark_absent_skips_recurring_holidays_from_prior_years() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, _employee_id) = seed_company_and_employee(&pool).await;
    seed_all_working_days(&pool, company_id).await;

    // Recurring holiday saved in 2024; target is the same month/day in 2026.
    sqlx::query(
        "INSERT INTO holidays (company_id, name, date, is_recurring)
         VALUES ($1, 'Recurring Day', '2024-06-04', TRUE)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("insert holiday");

    let target = crate::core::datetime::ymd(2026, 6, 4).unwrap();
    let marked = attendance_service::mark_absent_for_date(&pool, KL, target, Some(company_id))
        .await
        .expect("mark_absent should succeed");
    assert_eq!(
        marked, 0,
        "a recurring holiday must suppress absent marking"
    );
}

#[tokio::test]
async fn checkin_supersedes_todays_auto_absent_row() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    // Simulate the cron having already marked the employee absent today.
    let today: Date = sqlx::query_scalar("SELECT (NOW() AT TIME ZONE 'Asia/Kuala_Lumpur')::date")
        .fetch_one(&pool)
        .await
        .expect("query today");
    let marked = attendance_service::mark_absent_for_date(&pool, KL, today, Some(company_id))
        .await
        .expect("mark absent today");
    // Weekend runs insert nothing (default Mon-Fri fallback would apply), so
    // force the placeholder row directly if the date wasn't a working day.
    if marked == 0 {
        sqlx::query(
            r#"INSERT INTO attendance_records
               (company_id, employee_id, check_in_at, check_out_at, method, status, notes)
               VALUES ($1, $2, ($3::date)::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                       ($3::date)::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                       'manual', 'absent', 'Auto-marked absent (no check-in recorded)')"#,
        )
        .bind(company_id)
        .bind(employee_id)
        .bind(today)
        .execute(&pool)
        .await
        .expect("insert absent placeholder");
    }

    // A real (service-level) check-in afterwards must remove the placeholder.
    let record =
        attendance_service::check_in_face_id(&pool, employee_id, company_id, None, None, None)
            .await
            .expect("check-in should succeed after auto-absent");
    assert_ne!(record.status, "absent");

    let absent_left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE employee_id = $1 AND status = 'absent' AND created_by IS NULL
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(employee_id)
    .bind(today)
    .fetch_one(&pool)
    .await
    .expect("count absent rows");
    assert_eq!(absent_left, 0, "auto-absent placeholder must be superseded");
}

// ─── Summary semantics ───

#[tokio::test]
async fn summary_counts_distinct_days_with_status_precedence() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    let day1 = crate::core::datetime::ymd(2026, 6, 8).unwrap();
    let day2 = crate::core::datetime::ymd(2026, 6, 9).unwrap();

    // Day 1: auto-absent placeholder AND a late check-in (the cron-then-arrive case).
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, notes)
           VALUES ($1, $2, ($3::date)::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   ($3::date)::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   'manual', 'absent', 'Auto-marked absent (no check-in recorded)')"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(day1)
    .execute(&pool)
    .await
    .expect("insert absent row");
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, ($3::date + TIME '14:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   ($3::date + TIME '18:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   'manual', 'late')"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(day1)
    .execute(&pool)
    .await
    .expect("insert late row");

    // Day 2: a split shift — two present sessions on one local date.
    for (start, end) in [("08:00", "12:00"), ("13:00", "17:00")] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"INSERT INTO attendance_records
               (company_id, employee_id, check_in_at, check_out_at, method, status)
               VALUES ($1, $2, ($3::date + TIME '{start}')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                       ($3::date + TIME '{end}')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                       'manual', 'present')"#,
        )))
        .bind(company_id)
        .bind(employee_id)
        .bind(day2)
        .execute(&pool)
        .await
        .expect("insert present row");
    }

    let q = AttendanceSummaryQuery {
        date_from: day1,
        date_to: day2,
        employee_id: Some(employee_id),
        department: None,
    };
    let items = attendance_service::get_attendance_summary(&pool, company_id, &q)
        .await
        .expect("summary should succeed");
    let item = items
        .iter()
        .find(|i| i.employee_id == employee_id)
        .expect("employee present in summary");

    assert_eq!(item.late_days, 1, "cron+late day counts once, as late");
    assert_eq!(item.absent_days, 0, "superseded absent must not be counted");
    assert_eq!(item.present_days, 1, "split shift is one present day");
    assert_eq!(item.half_days, 0);
}

// ─── Manual entry tenant scoping ───

#[tokio::test]
async fn manual_attendance_rejects_cross_company_employee() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_a, _employee_a) = seed_company_and_employee(&pool).await;
    let (_company_b, employee_b) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_a, "admin").await;

    let req = ManualAttendanceRequest {
        employee_id: employee_b,
        check_in_at: time::OffsetDateTime::now_utc(),
        check_out_at: None,
        status: Some("present".into()),
        notes: None,
    };

    let err = attendance_service::manual_attendance(&pool, company_a, req, admin, None)
        .await
        .expect_err("cross-company manual entry must be rejected");
    assert!(
        matches!(err, AppError::NotFound(_)),
        "expected NotFound, got: {err:?}"
    );
}

// ─── Correction workflow ───

#[tokio::test]
async fn correction_requires_reason_supports_clears_and_writes_scoped_audit() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    let record_id: uuid::Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, notes, hours_worked)
           VALUES ($1, $2, NOW() - INTERVAL '9 hours', NOW() - INTERVAL '1 hour',
                   'manual', 'present', 'wrong note', 8.0)
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_one(&pool)
    .await
    .expect("insert record");

    // Missing reason is rejected.
    let no_reason = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: None,
        status: None,
        notes: None,
        clear_check_out: None,
        clear_notes: None,
        reason: "   ".into(),
    };
    let err = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &no_reason, admin, None,
    )
    .await
    .expect_err("a blank reason must be rejected");
    assert!(matches!(err, AppError::BadRequest(_)));

    // Clearing check-out reopens the session and clears derived hours.
    let clear = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: None,
        status: None,
        notes: None,
        clear_check_out: Some(true),
        clear_notes: Some(true),
        reason: "Recorded against the wrong shift".into(),
    };
    let record = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &clear, admin, None,
    )
    .await
    .expect("correction should succeed");
    assert!(record.check_out_at.is_none(), "check-out must be cleared");
    assert!(record.notes.is_none(), "notes must be cleared");
    assert!(
        record.hours_worked.is_none(),
        "hours must be recomputed away"
    );
    assert!(record.overtime_hours.is_none());

    // The audit row is company-scoped (visible to the audit UI) and carries the reason.
    let (audit_company, description): (Option<uuid::Uuid>, Option<String>) = sqlx::query_as(
        r#"SELECT company_id, description FROM audit_logs
           WHERE entity_type = 'attendance_record' AND action = 'update' AND entity_id = $1
           ORDER BY created_at DESC LIMIT 1"#,
    )
    .bind(record_id)
    .fetch_one(&pool)
    .await
    .expect("audit row must exist");
    assert_eq!(audit_company, Some(company_id));
    assert!(
        description
            .unwrap_or_default()
            .contains("Recorded against the wrong shift"),
        "audit description must carry the reason"
    );
}

async fn link_user_to_employee(pool: &sqlx::PgPool, user_id: uuid::Uuid, employee_id: uuid::Uuid) {
    sqlx::query("UPDATE users SET employee_id = $1 WHERE id = $2")
        .bind(employee_id)
        .bind(user_id)
        .execute(pool)
        .await
        .expect("link user to employee");
}

async fn insert_closed_attendance_record(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
) -> uuid::Uuid {
    sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, hours_worked)
           VALUES ($1, $2, NOW() - INTERVAL '9 hours', NOW() - INTERVAL '1 hour',
                   'manual', 'present', 8.0)
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_one(pool)
    .await
    .expect("insert attendance record")
}

fn own_record_correction(reason: &str) -> UpdateAttendanceRecordRequest {
    UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: None,
        status: Some("late".into()),
        notes: Some("Corrected own clock times".into()),
        clear_check_out: None,
        clear_notes: None,
        reason: reason.into(),
    }
}

#[tokio::test]
async fn manager_admin_and_super_admin_can_correct_their_own_attendance_with_reason_and_audit() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    for role in ["manager", "admin", "super_admin"] {
        let (company_id, employee_id) = seed_company_and_employee(&pool).await;
        let actor = seed_user(&pool, company_id, role).await;
        link_user_to_employee(&pool, actor, employee_id).await;
        let record_id = insert_closed_attendance_record(&pool, company_id, employee_id).await;

        let blank = own_record_correction("   ");
        let blank_err = attendance_service::update_attendance_record(
            &pool, company_id, record_id, &blank, actor, None,
        )
        .await
        .expect_err("own-record correction still requires a reason");
        assert!(matches!(blank_err, AppError::BadRequest(_)));

        let req = own_record_correction("改正出勤時間");
        let record = attendance_service::update_attendance_record(
            &pool, company_id, record_id, &req, actor, None,
        )
        .await
        .unwrap_or_else(|err| panic!("{role} should correct own attendance, got {err:?}"));
        assert_eq!(record.status, "late");
        assert_eq!(record.notes.as_deref(), Some("Corrected own clock times"));

        let (audit_company, description): (Option<uuid::Uuid>, Option<String>) = sqlx::query_as(
            r#"SELECT company_id, description FROM audit_logs
               WHERE entity_type = 'attendance_record' AND action = 'update' AND entity_id = $1
               ORDER BY created_at DESC LIMIT 1"#,
        )
        .bind(record_id)
        .fetch_one(&pool)
        .await
        .expect("correction audit row must exist");
        assert_eq!(audit_company, Some(company_id));
        assert!(
            description.unwrap_or_default().contains("改正出勤時間"),
            "audit description must carry the correction reason"
        );

        let override_logged: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(
                SELECT 1 FROM audit_logs
                WHERE company_id = $1
                  AND entity_id = $2
                  AND entity_type = 'attendance_record'
                  AND action = 'self_attendance_override'
                  AND new_values @> '{"self_target": true, "action": "update_attendance_record"}'::jsonb
            )"#,
        )
        .bind(company_id)
        .bind(record_id)
        .fetch_one(&pool)
        .await
        .expect("query override audit");
        assert!(
            override_logged,
            "{role} own-record correction must write a self_attendance_override audit row"
        );
    }
}

#[tokio::test]
async fn hr_manager_cannot_correct_their_own_attendance_record() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let hr_user = seed_user(&pool, company_id, "hr_manager").await;
    link_user_to_employee(&pool, hr_user, employee_id).await;
    let record_id = insert_closed_attendance_record(&pool, company_id, employee_id).await;

    let err = attendance_service::update_attendance_record(
        &pool,
        company_id,
        record_id,
        &own_record_correction("Trying to correct my own punch"),
        hr_user,
        None,
    )
    .await
    .expect_err("hr_manager cannot modify their own attendance");
    assert!(
        matches!(err, AppError::Forbidden(ref message) if message.contains("cannot modify your own attendance")),
        "expected self-edit forbidden, got {err:?}"
    );
}

#[tokio::test]
async fn manager_and_admin_can_create_manual_attendance_for_their_own_employee_record() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    for role in ["manager", "admin"] {
        let (company_id, employee_id) = seed_company_and_employee(&pool).await;
        let actor = seed_user(&pool, company_id, role).await;
        link_user_to_employee(&pool, actor, employee_id).await;

        let record = attendance_service::manual_attendance(
            &pool,
            company_id,
            ManualAttendanceRequest {
                employee_id,
                check_in_at: time::OffsetDateTime::now_utc() - time::Duration::hours(2),
                check_out_at: None,
                status: Some("present".into()),
                notes: None,
            },
            actor,
            None,
        )
        .await
        .unwrap_or_else(|err| {
            panic!("{role} can create manual attendance for their own employee record, got {err:?}")
        });
        assert_eq!(record.employee_id, employee_id);

        let override_logged: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(
                SELECT 1 FROM audit_logs
                WHERE company_id = $1
                  AND entity_id = $2
                  AND entity_type = 'attendance_record'
                  AND action = 'self_attendance_override'
            )"#,
        )
        .bind(company_id)
        .bind(record.id)
        .fetch_one(&pool)
        .await
        .expect("query override audit");
        assert!(
            override_logged,
            "{role} self manual attendance must be audited"
        );
    }
}

#[tokio::test]
async fn correction_rejects_an_overlong_reason_instead_of_failing_the_transaction() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    let record_id: uuid::Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, NOW() - INTERVAL '8 hours', NOW(), 'manual', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_one(&pool)
    .await
    .expect("insert record");

    // The reason lands in audit_logs.description (varchar(500)). Without a
    // bound this overflowed and rolled back the correction as an opaque 500.
    let req = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: None,
        status: None,
        notes: None,
        clear_check_out: None,
        clear_notes: None,
        reason: "x".repeat(600),
    };

    let err = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &req, admin, None,
    )
    .await
    .expect_err("an over-long reason must be rejected");
    assert!(
        matches!(err, AppError::BadRequest(_)),
        "expected an actionable 400, got: {err:?}"
    );
}

#[tokio::test]
async fn reopening_a_session_conflicts_cleanly_when_another_is_open() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    // A closed record, plus a second session left open for the same employee.
    let closed_id: uuid::Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, NOW() - INTERVAL '5 hours', NOW() - INTERVAL '4 hours', 'manual', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_one(&pool)
    .await
    .expect("insert closed record");
    insert_open_record(&pool, company_id, employee_id, 1).await;

    let req = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: None,
        status: None,
        notes: None,
        clear_check_out: Some(true),
        clear_notes: None,
        reason: "Undo an accidental check-out".into(),
    };

    // The one-open-session index rejects this; the admin must get an
    // explanation, not a bare database error.
    let err = attendance_service::update_attendance_record(
        &pool, company_id, closed_id, &req, admin, None,
    )
    .await
    .expect_err("reopening must conflict with the existing open session");
    assert!(
        matches!(err, AppError::Conflict(_)),
        "expected Conflict, got: {err:?}"
    );
}

// ─── Derived overtime ceiling ───

/// A session left open overnight closes with truthful hours but no overtime.
///
/// Check-out matches any open record inside 24h (deliberately, for night
/// shifts), and the derived figure was written from wall-clock elapsed time with
/// no ceiling — so a Monday check-in closed on Tuesday produced ~14 h of paid
/// overtime. Above the ceiling the figure is left unrated rather than clamped:
/// clamping would still pay the ceiling and erase the evidence, while NULL means
/// "a human must decide" and is skipped by the payroll SUM.
#[tokio::test]
async fn forgotten_check_out_leaves_overtime_unrated() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    insert_open_record(&pool, company_id, employee_id, 23).await;

    let record = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("check_out must still close the session");

    let hours = record.hours_worked.expect("hours worked are recorded");
    assert!(
        hours >= Decimal::new(2295, 2) && hours <= Decimal::new(2305, 2),
        "hours_worked stays truthful — it is what the clock says: {hours}"
    );
    assert!(
        record.overtime_hours.is_none(),
        "14 h of derived overtime is an anomaly, not a payment: {:?}",
        record.overtime_hours
    );
}

/// The ceiling must not swallow legitimate overtime.
#[tokio::test]
async fn a_normal_overtime_check_out_is_still_rated() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    // 11 h against the 9 h default shift → 2 h, comfortably under the ceiling.
    insert_open_record(&pool, company_id, employee_id, 11).await;

    let record = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("check_out should succeed");

    assert_eq!(
        record.overtime_hours,
        Some(Decimal::new(200, 2)),
        "ordinary overtime must still be rated"
    );
}

/// The ceiling is a company setting, not a constant: a tenant that raises or
/// lowers it changes what check-out will rate.
#[tokio::test]
async fn the_overtime_ceiling_is_read_from_company_settings() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    sqlx::query(
        r#"INSERT INTO company_settings (company_id, category, key, value)
           VALUES ($1, 'payroll', 'max_overtime_hours_per_day', '"1"'::jsonb)
           ON CONFLICT (company_id, category, key) DO UPDATE SET value = EXCLUDED.value"#,
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("set the company ceiling");

    // The same 2 h that the previous test rates is now above the ceiling.
    insert_open_record(&pool, company_id, employee_id, 11).await;

    let record = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("check_out should succeed");

    assert!(
        record.overtime_hours.is_none(),
        "a 1 h ceiling must leave 2 h unrated: {:?}",
        record.overtime_hours
    );
}

/// The HR correction path is the designated remedy for an unrated record, so it
/// is not subject to the per-day overtime ceiling — capping it there would leave
/// an operator with no way to record a genuine long shift. The only bound is the
/// 24-hour session span (see `a_sixty_day_correction_is_refused_before_the_write`),
/// and this 23-hour shift is deliberately just inside it.
#[tokio::test]
async fn an_hr_correction_can_still_record_long_overtime() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    let record_id: uuid::Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, NOW() - INTERVAL '23 hours', NOW() - INTERVAL '22 hours',
                   'manual', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_one(&pool)
    .await
    .expect("insert record");

    let req = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: Some(time::OffsetDateTime::now_utc()),
        status: None,
        notes: None,
        clear_check_out: None,
        clear_notes: None,
        reason: "Genuine 23-hour incident shift, confirmed with the supervisor".into(),
    };

    let record = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &req, admin, None,
    )
    .await
    .expect("correction should succeed");

    let overtime = record
        .overtime_hours
        .expect("a correction must not be nulled by the check-out ceiling");
    assert!(
        overtime > Decimal::from(4),
        "the corrected figure is recorded as stated: {overtime}"
    );

    let audit_rows: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM audit_logs
           WHERE entity_type = 'attendance_record' AND action = 'update' AND entity_id = $1"#,
    )
    .bind(record_id)
    .fetch_one(&pool)
    .await
    .expect("count audit rows");
    assert_eq!(audit_rows, 1, "the correction must leave an audit trail");
}

// ─── Per-tenant timezones ───

/// Give the company a default work schedule on `tz` (times keep their defaults).
async fn seed_default_schedule(pool: &sqlx::PgPool, company_id: uuid::Uuid, tz: &str) {
    sqlx::query(
        "INSERT INTO company_work_schedules (company_id, name, timezone, is_default)
         VALUES ($1, 'Default', $2, TRUE)",
    )
    .bind(company_id)
    .bind(tz)
    .execute(pool)
    .await
    .expect("insert default work schedule");
}

/// `(local date, local time-of-day)` in `tz` per the database clock.
async fn local_now(pool: &sqlx::PgPool, tz: &str) -> (Date, Time) {
    sqlx::query_as("SELECT (NOW() AT TIME ZONE $1)::date, (NOW() AT TIME ZONE $1)::time")
        .bind(tz)
        .fetch_one(pool)
        .await
        .expect("read the database clock")
}

/// Mirrors the service's cutoff rule: today is only owed once 12:30 local has
/// passed, otherwise the last owed date is yesterday.
fn expected_last_due(today: Date, now_local: Time) -> Date {
    if now_local >= crate::core::datetime::hms(12, 30, 0).expect("valid cutoff") {
        today
    } else {
        today - Duration::days(1)
    }
}

async fn set_absent_bookmark(pool: &sqlx::PgPool, company_id: uuid::Uuid, date: Date) {
    sqlx::query("UPDATE companies SET auto_absent_last_run_date = $2 WHERE id = $1")
        .bind(company_id)
        .bind(date)
        .execute(pool)
        .await
        .expect("set the auto-absent bookmark");
}

async fn absent_bookmark(pool: &sqlx::PgPool, company_id: uuid::Uuid) -> Option<Date> {
    sqlx::query_scalar("SELECT auto_absent_last_run_date FROM companies WHERE id = $1")
        .bind(company_id)
        .fetch_one(pool)
        .await
        .expect("read the auto-absent bookmark")
}

static GLOBAL_ABSENT_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Reproduce a corrupt stored zone bypassing the `assert_valid_timezone` trigger.
/// The trigger is the database guard, so planting a value it rejects means stepping
/// around it deliberately — executed atomically inside a single transaction so
/// concurrent readers/writers never observe the trigger disabled and any error
/// rolls back the DDL cleanly.
async fn plant_corrupt_timezone(pool: &sqlx::PgPool, company_id: uuid::Uuid, bad: &str) {
    let mut tx = pool.begin().await.expect("begin plant_corrupt_timezone tx");

    sqlx::query(
        "ALTER TABLE company_work_schedules \
         DISABLE TRIGGER company_work_schedules_timezone_valid",
    )
    .execute(&mut *tx)
    .await
    .expect("disable the timezone trigger");

    sqlx::query(
        "UPDATE company_work_schedules SET timezone = $2
         WHERE company_id = $1 AND is_default = TRUE",
    )
    .bind(company_id)
    .bind(bad)
    .execute(&mut *tx)
    .await
    .expect("plant the corrupt timezone");

    sqlx::query(
        "ALTER TABLE company_work_schedules \
         ENABLE TRIGGER company_work_schedules_timezone_valid",
    )
    .execute(&mut *tx)
    .await
    .expect("re-enable the timezone trigger");

    tx.commit().await.expect("commit plant_corrupt_timezone tx");
}

/// The stored zone is interpolated into `AT TIME ZONE` by every attendance
/// read and write, so an unrecognised one is not a cosmetic setting error —
/// it is a 500 on every check-in for that tenant. Reject it at the service,
/// where the other schedule fields are already validated.
#[tokio::test]
async fn work_schedule_writes_reject_an_unrecognised_timezone() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    let create = |tz: &str| CreateWorkScheduleRequest {
        name: None,
        start_time: "09:00".into(),
        end_time: "18:00".into(),
        grace_minutes: None,
        half_day_hours: None,
        timezone: Some(tz.to_string()),
        unpaid_break_minutes: None,
    };

    let err = work_schedule_service::upsert_default_schedule(
        &pool,
        company_id,
        &create("Asia/Kuala_Lumpr"),
        admin,
        None,
    )
    .await
    .expect_err("a typo'd zone must not reach the column");
    assert!(
        matches!(err, AppError::BadRequest(_)),
        "expected an actionable 400, got: {err:?}"
    );
    assert!(
        work_schedule_service::get_default_schedule(&pool, company_id)
            .await
            .expect("read schedule")
            .is_none(),
        "a rejected request must leave the tenant unconfigured, not half-configured"
    );

    // A non-MYT zone is perfectly legitimate and round-trips.
    let created = work_schedule_service::upsert_default_schedule(
        &pool,
        company_id,
        &create("Asia/Jakarta"),
        admin,
        None,
    )
    .await
    .expect("a real IANA zone must be accepted");
    assert_eq!(created.timezone, "Asia/Jakarta");

    let bad_update = UpdateWorkScheduleRequest {
        name: None,
        start_time: None,
        end_time: None,
        grace_minutes: None,
        half_day_hours: None,
        timezone: Some("Asia/Kuala_Lumpr".into()),
        unpaid_break_minutes: None,
    };
    let err = work_schedule_service::update_schedule(
        &pool,
        company_id,
        created.id,
        &bad_update,
        admin,
        None,
    )
    .await
    .expect_err("the update path must be guarded too");
    assert!(matches!(err, AppError::BadRequest(_)), "got: {err:?}");

    let stored = work_schedule_service::get_default_schedule(&pool, company_id)
        .await
        .expect("read schedule")
        .expect("schedule still exists");
    assert_eq!(
        stored.timezone, "Asia/Jakarta",
        "a rejected update must not disturb the stored zone"
    );
}

/// The platform-wide wedge: one tenant with an unusable stored zone used to
/// abort the whole catch-up before the shared bookmark was written, so every
/// other tenant's absences stopped being marked until an operator fixed the
/// row by hand — and the owed dates aged out of the backfill window meanwhile.
#[tokio::test]
async fn a_wedged_tenant_no_longer_halts_the_absent_run_and_heals_itself() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let (wedged, wedged_employee) = seed_company_and_employee(&pool).await;
    let (healthy, healthy_employee) = seed_company_and_employee(&pool).await;
    for (company_id, employee_id) in [(wedged, wedged_employee), (healthy, healthy_employee)] {
        seed_all_working_days(&pool, company_id).await;
        seed_default_schedule(&pool, company_id, KL).await;
        seed_personal_shifts_all_week(&pool, company_id, employee_id).await;
    }

    // Defence in depth: any write path that skips the service validator is
    // still refused by the `assert_valid_timezone` trigger.
    let rejected = sqlx::query(
        "UPDATE company_work_schedules SET timezone = 'Asia/Kuala_Lumpr'
         WHERE company_id = $1 AND is_default = TRUE",
    )
    .bind(wedged)
    .execute(&pool)
    .await;
    assert!(
        rejected.is_err(),
        "the database guard must refuse an unknown zone"
    );

    plant_corrupt_timezone(&pool, wedged, "Asia/Kuala_Lumpr").await;

    let (today, now_local) = local_now(&pool, KL).await;
    let last_due = expected_last_due(today, now_local);
    let seeded_bookmark = last_due - Duration::days(3);
    set_absent_bookmark(&pool, wedged, seeded_bookmark).await;
    set_absent_bookmark(&pool, healthy, seeded_bookmark).await;

    attendance_service::run_auto_absent_catchup(&pool)
        .await
        .expect("one bad tenant must not fail the run");

    assert_eq!(
        absent_bookmark(&pool, healthy).await,
        Some(last_due),
        "the healthy tenant must be marked and bookmarked as usual"
    );
    assert_eq!(
        absent_bookmark(&pool, wedged).await,
        Some(seeded_bookmark),
        "the skipped tenant's bookmark must not advance over dates it never ran"
    );

    let healthy_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE company_id = $1 AND status = 'absent' AND created_by IS NULL",
    )
    .bind(healthy)
    .fetch_one(&pool)
    .await
    .expect("count absent rows");
    assert!(
        healthy_rows > 0,
        "the healthy tenant's owed dates must actually have been marked"
    );

    // Recovery needs no operator SQL: correcting the zone through the ordinary
    // settings endpoint is enough, and the next tick backfills what was owed.
    let schedule = work_schedule_service::get_default_schedule(&pool, wedged)
        .await
        .expect("read schedule")
        .expect("schedule exists");
    work_schedule_service::update_schedule(
        &pool,
        wedged,
        schedule.id,
        &UpdateWorkScheduleRequest {
            name: None,
            start_time: None,
            end_time: None,
            grace_minutes: None,
            half_day_hours: None,
            timezone: Some(KL.to_string()),
            unpaid_break_minutes: None,
        },
        seed_user(&pool, wedged, "hr_manager").await,
        None,
    )
    .await
    .expect("an admin can repair the zone");

    attendance_service::run_auto_absent_catchup(&pool)
        .await
        .expect("catch-up should succeed");

    assert_eq!(
        absent_bookmark(&pool, wedged).await,
        Some(last_due),
        "the repaired tenant must catch up on its own, from its own bookmark"
    );
}

/// R1-H13: the daily tick fires once, on one UTC instant. Deciding "today"
/// from a single shared zone marked a tenant west of MYT absent for a date
/// that had not started there yet — a row `mark_absent_for_company_date`
/// refuses to create, and one the dashboard, summary and export all show.
#[tokio::test]
async fn auto_absent_uses_each_tenant_own_calendar_and_bookmark() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    const HNL: &str = "Pacific/Honolulu"; // UTC-10: 18 hours behind MYT.

    let (west, _west_employee) = seed_company_and_employee(&pool).await;
    let (east, _east_employee) = seed_company_and_employee(&pool).await;
    seed_all_working_days(&pool, west).await;
    seed_all_working_days(&pool, east).await;
    seed_default_schedule(&pool, west, HNL).await;
    seed_default_schedule(&pool, east, KL).await;

    for (company_id, tz) in [(west, HNL), (east, KL)] {
        let (today, now_local) = local_now(&pool, tz).await;
        let bookmark = expected_last_due(today, now_local) - Duration::days(2);
        set_absent_bookmark(&pool, company_id, bookmark).await;
    }

    attendance_service::run_auto_absent_catchup(&pool)
        .await
        .expect("catch-up should succeed");

    // The defect itself: a placeholder dated after the tenant's own today.
    let future_dated: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE company_id = $1
           AND (check_in_at AT TIME ZONE $2)::date > (NOW() AT TIME ZONE $2)::date",
    )
    .bind(west)
    .bind(HNL)
    .fetch_one(&pool)
    .await
    .expect("count future-dated rows");
    assert_eq!(
        future_dated, 0,
        "no tenant may be marked absent for a date that has not started there"
    );

    // Each bookmark tracks its own calendar, so the two may legitimately sit a
    // day apart. (Read after the run: the two clock reads straddle the same
    // instant, so a local 12:30 or midnight crossing in between would show up
    // here as an off-by-one.)
    for (company_id, tz) in [(west, HNL), (east, KL)] {
        let (today, now_local) = local_now(&pool, tz).await;
        assert_eq!(
            absent_bookmark(&pool, company_id).await,
            Some(expected_last_due(today, now_local)),
            "{tz} must be bookmarked on its own local due date"
        );
    }

    // Re-running owes nothing: the bookmarks stay put and no rows are added.
    let before: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE company_id = ANY($1) AND status = 'absent'",
    )
    .bind(vec![west, east])
    .fetch_one(&pool)
    .await
    .expect("count absent rows");
    let west_bookmark = absent_bookmark(&pool, west).await;
    let east_bookmark = absent_bookmark(&pool, east).await;

    attendance_service::run_auto_absent_catchup(&pool)
        .await
        .expect("catch-up should succeed");

    let after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE company_id = ANY($1) AND status = 'absent'",
    )
    .bind(vec![west, east])
    .fetch_one(&pool)
    .await
    .expect("count absent rows");
    assert_eq!(after, before, "a second run must be a no-op");
    assert_eq!(absent_bookmark(&pool, west).await, west_bookmark);
    assert_eq!(absent_bookmark(&pool, east).await, east_bookmark);
}

/// Without an explicit order the tenant sequence varied run to run, so which
/// companies had been reached when a run aborted was nondeterministic — and
/// the log stream could not be compared between ticks.
#[tokio::test]
async fn auto_absent_targets_are_ordered_by_company_id() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let mut seeded = Vec::new();
    for _ in 0..3 {
        seeded.push(seed_company(&pool).await);
    }
    seeded.sort();

    // Twice: the order must be a property of the query, not of whatever the
    // planner happened to do. (Other tests seed companies concurrently, so the
    // two result sets need not be identical — only individually ordered.)
    for _ in 0..2 {
        let targets = attendance_reads::auto_absent_targets(&pool)
            .await
            .expect("read auto-absent targets");
        let ids: Vec<uuid::Uuid> = targets.iter().map(|t| t.company_id).collect();

        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted, "targets must come back ordered by company id");

        let mine: Vec<uuid::Uuid> = ids.into_iter().filter(|id| seeded.contains(id)).collect();
        assert_eq!(
            mine, seeded,
            "every seeded company must appear, in id order"
        );
    }
}

// ─── Auto-absent placeholder uniqueness ───

/// Insert one auto-absent-shaped row directly, bypassing `mark_absent`, so the
/// index predicate itself can be probed. `notes` is the discriminator: only the
/// exact marker string is covered by the partial unique index.
async fn insert_placeholder_row(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
    at: time::OffsetDateTime,
    notes: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, notes)
           VALUES ($1, $2, $3, $3, 'manual', 'absent', $4)"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(at)
    .bind(notes)
    .execute(pool)
    .await
    .map(|_| ())
}

/// The defect: two simultaneous runs both passed the `NOT EXISTS` under READ
/// COMMITTED and both inserted a full set of placeholders. The daily timer
/// racing the startup pass, or a double-clicked admin backfill, is enough.
#[tokio::test]
async fn concurrent_absent_runs_insert_one_placeholder_not_two() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    seed_all_working_days(&pool, company_id).await;
    seed_personal_shifts_all_week(&pool, company_id, employee_id).await;

    let target = crate::core::datetime::ymd(2026, 6, 17).unwrap();
    let (first, second) = tokio::join!(
        attendance_records::mark_absent(&pool, KL, target, Some(company_id)),
        attendance_records::mark_absent(&pool, KL, target, Some(company_id)),
    );
    let inserted = first.expect("first run") + second.expect("second run");

    let rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_records
         WHERE employee_id = $1 AND status = 'absent'
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(employee_id)
    .bind(target)
    .fetch_one(&pool)
    .await
    .expect("count placeholders");

    assert_eq!(rows, 1, "the day must carry exactly one placeholder");
    assert_eq!(
        inserted, 1,
        "the reported count must be genuine inserts, not double-counted"
    );
}

/// The placeholder `mark_absent` writes must carry the marker note the index
/// predicate (and `delete_auto_absent_today`) match on. If the Rust constant
/// and the SQL literal drift, nothing errors — the writes simply stop matching
/// and duplicates come back silently.
#[tokio::test]
async fn a_written_placeholder_carries_the_marker_note() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    seed_all_working_days(&pool, company_id).await;
    seed_personal_shifts_all_week(&pool, company_id, employee_id).await;

    let target = crate::core::datetime::ymd(2026, 6, 18).unwrap();
    attendance_records::mark_absent(&pool, KL, target, Some(company_id))
        .await
        .expect("mark absent");

    let notes: Option<String> = sqlx::query_scalar(
        "SELECT notes FROM attendance_records
         WHERE employee_id = $1 AND status = 'absent'
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(employee_id)
    .bind(target)
    .fetch_one(&pool)
    .await
    .expect("read the placeholder note");
    let marker = attendance_records::AUTO_ABSENT_NOTE;
    assert_eq!(notes.as_deref(), Some(marker));
}

/// The other half of the same coupling: the unique index predicate has to spell the
/// marker note out as a literal (index predicates cannot be parameterised), so
/// the only thing keeping it in step with the Rust constant is this reflection.
#[tokio::test]
async fn the_auto_absent_index_predicate_matches_the_marker_note() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let indexdef: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes
         WHERE schemaname = 'public'
           AND indexname = 'attendance_auto_absent_one_per_employee_day'",
    )
    .fetch_one(&pool)
    .await
    .expect("0001_schema.sql must define the auto-absent unique index");

    assert!(
        indexdef.contains(attendance_records::AUTO_ABSENT_NOTE),
        "the index predicate no longer matches AUTO_ABSENT_NOTE: {indexdef}"
    );
    assert!(
        indexdef.contains("UNIQUE"),
        "the index must be unique to stop the race: {indexdef}"
    );
}

/// The index is deliberately narrow: it constrains only cron-written rows. An
/// HR-edited placeholder falls outside the predicate, so it neither collides
/// with nor is deleted by anything the cron does. Pinning this makes the
/// narrowness a decision rather than an accident.
#[tokio::test]
async fn the_placeholder_index_constrains_only_cron_written_rows() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let at = time::OffsetDateTime::now_utc() - Duration::days(400);
    let marker = attendance_records::AUTO_ABSENT_NOTE;

    insert_placeholder_row(&pool, company_id, employee_id, at, marker)
        .await
        .expect("the first cron-shaped placeholder inserts");

    let duplicate = insert_placeholder_row(&pool, company_id, employee_id, at, marker)
        .await
        .expect_err("a second cron-shaped placeholder must violate the index");
    assert!(
        matches!(&duplicate, sqlx::Error::Database(e) if e.code().as_deref() == Some("23505")),
        "expected a unique violation, got: {duplicate:?}"
    );

    // Same (employee, instant), HR-edited note → outside the predicate, allowed.
    let hr_note = "Reviewed with the supervisor; absence confirmed";
    insert_placeholder_row(&pool, company_id, employee_id, at, hr_note)
        .await
        .expect("an HR-edited row must not be constrained by the cron index");
}

// ─── Correction span (24 h) ───

/// The reported reproduction: correcting an open record with a check-out 60 days
/// later drove `hours_worked` past `numeric(5,2)`, which surfaced as a bare 500
/// and rolled the whole correction back. It must be a 400, before anything is
/// written.
#[tokio::test]
async fn a_sixty_day_correction_is_refused_before_the_write() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    let record_id = insert_open_record(&pool, company_id, employee_id, 61 * 24).await;

    let req = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: Some(time::OffsetDateTime::now_utc() - Duration::days(1)),
        status: None,
        notes: None,
        clear_check_out: None,
        clear_notes: None,
        reason: "Closing a very stale session".into(),
    };
    let err = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &req, admin, None,
    )
    .await
    .expect_err("a 60-day session must not be writable");

    match &err {
        AppError::BadRequest(msg) => assert!(
            msg.contains("24 hours"),
            "the message must name the bound: {msg}"
        ),
        other => panic!("expected BadRequest, got: {other:?}"),
    }

    // Nothing may have been written: the transaction must never have opened.
    let check_out: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT check_out_at FROM attendance_records WHERE id = $1")
            .bind(record_id)
            .fetch_one(&pool)
            .await
            .expect("read the record back");
    assert!(check_out.is_none(), "the record is untouched");

    let audit_rows: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM audit_logs
           WHERE entity_type = 'attendance_record' AND entity_id = $1"#,
    )
    .bind(record_id)
    .fetch_one(&pool)
    .await
    .expect("count audit rows");
    assert_eq!(audit_rows, 0, "no audit row for a refusal");
}

/// The intentional behaviour change, pinned so it stays deliberate: closing a
/// days-old open session now requires correcting the check-in too. Recording
/// ~72 payable hours for it was never right, and the error says what to do.
#[tokio::test]
async fn closing_a_stale_session_requires_correcting_both_timestamps() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin = seed_user(&pool, company_id, "hr_manager").await;

    let record_id = insert_open_record(&pool, company_id, employee_id, 72).await;
    let now = time::OffsetDateTime::now_utc();

    let stale = UpdateAttendanceRecordRequest {
        check_in_at: None,
        check_out_at: Some(now),
        status: None,
        notes: None,
        clear_check_out: None,
        clear_notes: None,
        reason: "Employee forgot to check out".into(),
    };
    let err = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &stale, admin, None,
    )
    .await
    .expect_err("a 3-day span is past the cap");
    assert!(
        matches!(&err, AppError::BadRequest(msg) if msg.contains("Correct the check-in time")),
        "the message must name the remedy: {err:?}"
    );

    // The workflow is still completable — correct both ends.
    let both = UpdateAttendanceRecordRequest {
        check_in_at: Some(now - Duration::hours(8)),
        check_out_at: Some(now),
        status: None,
        notes: None,
        clear_check_out: None,
        clear_notes: None,
        reason: "Employee forgot to check out; times confirmed with the supervisor".into(),
    };
    let record = attendance_service::update_attendance_record(
        &pool, company_id, record_id, &both, admin, None,
    )
    .await
    .expect("an 8-hour correction must succeed");

    assert_eq!(
        record.hours_worked,
        Some(Decimal::new(800, 2)),
        "hours are recomputed from the corrected pair"
    );

    let audit_rows: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM audit_logs
           WHERE entity_type = 'attendance_record' AND entity_id = $1"#,
    )
    .bind(record_id)
    .fetch_one(&pool)
    .await
    .expect("count audit rows");
    assert_eq!(audit_rows, 1, "the completed correction is audited");
}

// ─── Geofence ───

async fn set_geofence_mode_directly(pool: &sqlx::PgPool, company_id: uuid::Uuid, mode: &str) {
    // Straight to the column: `set_geofence_mode` now refuses to arm an empty
    // location list, and these tests need to *start* from the state a tenant
    // configured before that guard existed.
    sqlx::query("UPDATE companies SET geofence_mode = $2 WHERE id = $1")
        .bind(company_id)
        .bind(mode)
        .execute(pool)
        .await
        .expect("set geofence mode");
}

async fn add_location(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    actor: uuid::Uuid,
) -> uuid::Uuid {
    let req = CreateLocationRequest {
        name: "HQ".into(),
        latitude: 3.157_64,
        longitude: 101.711_86,
        radius_meters: Some(200),
    };
    geofence_service::create_location(pool, company_id, &req, actor, None)
        .await
        .expect("create location")
        .id
}

/// The fail-open half of the defect. With `enforce` and no active locations,
/// coordinates from anywhere on earth were accepted *and recorded as inside the
/// fence*, while an on-site employee whose browser denied GPS was rejected by
/// the same handler.
#[tokio::test]
async fn an_enforced_geofence_with_no_locations_refuses_and_names_the_configuration() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    set_geofence_mode_directly(&pool, company_id, "enforce").await;

    // Reykjavik: nowhere near any Malaysian office.
    let err = geofence_service::validate_geofence(&pool, company_id, Some(64.14), Some(-21.94))
        .await
        .expect_err("an unevaluable enforced fence must fail closed");

    match &err {
        AppError::BadRequest(msg) => {
            assert!(
                msg.contains("no approved office locations are configured"),
                "the message must name the missing configuration: {msg}"
            );
            assert!(
                !msg.contains("You are outside"),
                "it must not send the employee hunting for an office: {msg}"
            );
        }
        other => panic!("expected BadRequest, got: {other:?}"),
    }
}

#[tokio::test]
async fn a_warning_geofence_with_no_locations_flags_instead_of_recording_inside() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    set_geofence_mode_directly(&pool, company_id, "warn").await;

    let flagged = geofence_service::validate_geofence(&pool, company_id, Some(64.14), Some(-21.94))
        .await
        .expect("warn mode never rejects");
    assert!(
        flagged,
        "a fence that was never evaluated must not be recorded as 'inside'"
    );
}

/// Regression guard for the majority of tenants: a company that never turns
/// geofencing on must be completely unaffected by the fail-closed change.
#[tokio::test]
async fn a_geofence_set_to_none_is_untouched_by_the_fail_closed_change() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;

    let flagged = geofence_service::validate_geofence(&pool, company_id, Some(64.14), Some(-21.94))
        .await
        .expect("mode 'none' never rejects");
    assert!(!flagged, "mode 'none' must not flag anything");
}

/// The CLAUDE.md invariant: check-out never fails on geofence. Failing it here
/// would strand the employee in an open session only an admin could close —
/// which is exactly what fail-closed must not cause.
#[tokio::test]
async fn check_out_still_never_fails_on_an_unconfigured_geofence() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    set_geofence_mode_directly(&pool, company_id, "enforce").await;

    let flagged =
        geofence_service::flag_geofence_for_checkout(&pool, company_id, Some(64.14), Some(-21.94))
            .await
            .expect("check-out must never be refused on geofence");
    assert!(flagged, "it is flagged for admin review instead");
}

/// The write-side guards are what keep the fail-closed rejection unreachable in
/// normal operation. Note the asymmetry: getting back *out* (mode → 'none') is
/// never blocked.
#[tokio::test]
async fn the_last_active_location_cannot_be_removed_while_the_geofence_is_armed() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let location_id = add_location(&pool, company_id, actor).await;
    set_geofence_mode_directly(&pool, company_id, "enforce").await;

    let err = geofence_service::delete_location(&pool, company_id, location_id, actor, None)
        .await
        .expect_err("removing the last location while enforcing must conflict");
    assert!(
        matches!(&err, AppError::Conflict(msg) if msg.contains("geofence mode to 'none'")),
        "409 must name the fix: {err:?}"
    );

    geofence_service::set_geofence_mode(&pool, company_id, "none", actor, None)
        .await
        .expect("switching the geofence off is never blocked");
    geofence_service::delete_location(&pool, company_id, location_id, actor, None)
        .await
        .expect("with the geofence off the same delete succeeds");
}

#[tokio::test]
async fn deactivating_the_last_location_conflicts_but_renaming_an_inactive_one_does_not() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let location_id = add_location(&pool, company_id, actor).await;
    let spare = add_location(&pool, company_id, actor).await;
    set_geofence_mode_directly(&pool, company_id, "enforce").await;

    let off = UpdateLocationRequest {
        name: None,
        latitude: None,
        longitude: None,
        radius_meters: None,
        is_active: Some(false),
    };

    // Two active locations: deactivating one is fine.
    geofence_service::update_location(&pool, company_id, spare, &off, actor, None)
        .await
        .expect("one of two may be deactivated");

    // Now it is the last one.
    let err = geofence_service::update_location(&pool, company_id, location_id, &off, actor, None)
        .await
        .expect_err("deactivating the last active location must conflict");
    assert!(matches!(err, AppError::Conflict(_)), "got {err:?}");

    // Renaming the already-inactive row is not a deactivation and must pass.
    let rename = UpdateLocationRequest {
        name: Some("Old Warehouse".into()),
        latitude: None,
        longitude: None,
        radius_meters: None,
        is_active: Some(false),
    };
    let row = geofence_service::update_location(&pool, company_id, spare, &rename, actor, None)
        .await
        .expect("renaming an inactive location must not trip the guard");
    assert_eq!(row.name, "Old Warehouse");
}

/// This is the entry that used to let an admin arm enforcement against an empty
/// list in a single click.
#[tokio::test]
async fn the_geofence_cannot_be_armed_without_an_active_location() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;

    for mode in ["warn", "enforce"] {
        let err = geofence_service::set_geofence_mode(&pool, company_id, mode, actor, None)
            .await
            .expect_err("arming an empty fence must conflict");
        assert!(
            matches!(&err, AppError::Conflict(msg) if msg.contains(mode)),
            "409 must name the mode: {err:?}"
        );
    }

    add_location(&pool, company_id, actor).await;
    geofence_service::set_geofence_mode(&pool, company_id, "enforce", actor, None)
        .await
        .expect("with a location present, arming succeeds");
}

// ─── CSV export ───

/// Insert one attendance row at a wall-clock local time in `tz`.
async fn insert_record_at_local(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
    local: &str,
    tz: &str,
) {
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, ($3::text)::timestamp AT TIME ZONE $4,
                   (($3::text)::timestamp + INTERVAL '30 minutes') AT TIME ZONE $4,
                   'manual', 'present')"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(local)
    .bind(tz)
    .execute(pool)
    .await
    .expect("insert attendance record at a local time");
}

fn export_range(from: &str, to: &str) -> AttendanceExportQuery {
    AttendanceExportQuery {
        date_from: crate::core::datetime::parse_ymd(from),
        date_to: crate::core::datetime::parse_ymd(to),
        employee_id: None,
        status: None,
        method: None,
        open_only: None,
        outside_geofence_only: None,
        offsite_network_only: None,
        flagged_only: None,
        has_photo: None,
    }
}

/// R1-M16 end to end: the SQL bounds were already threaded with the tenant's
/// zone while the rendering used a hardcoded UTC+8, so a Jakarta tenant got rows
/// selected on their calendar but printed on Malaysia's — some of them dated
/// outside the range they asked for.
#[tokio::test]
async fn the_export_renders_dates_on_the_tenant_own_calendar() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    seed_default_schedule(&pool, company_id, "Asia/Jakarta").await;

    // 23:30 on the 31st in Jakarta is 00:30 on the 1st in Kuala Lumpur.
    let at = "2026-07-31 23:30";
    insert_record_at_local(&pool, company_id, employee_id, at, "Asia/Jakarta").await;

    let range = export_range("2026-07-31", "2026-07-31");
    let csv = attendance_service::export_attendance_csv(&pool, company_id, &range)
        .await
        .expect("export should succeed");

    assert!(
        csv.contains("2026-07-31,") && csv.contains("23:30:00"),
        "the row must print on the day the filter selected it for:\n{csv}"
    );
    assert!(
        !csv.contains("2026-08-01"),
        "no exported row may fall outside the requested range:\n{csv}"
    );
}

/// R1-M17(a): one supplied bound used to skip the month default entirely, and
/// the reads layer then emitted a single open-ended bound — the tenant's whole
/// history, scanned and buffered.
#[tokio::test]
async fn each_export_date_bound_defaults_independently() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    // Anchored on the database clock: the lone-`date_from` case runs to *today*,
    // so fixed calendar dates would drift out of the span cap over time.
    let (today, _) = local_now(&pool, KL).await;
    let recent = today - Duration::days(5);
    let mid = today - Duration::days(40);
    let old = today - Duration::days(200);
    for day in [recent, mid, old] {
        let at = format!("{day} 09:00");
        insert_record_at_local(&pool, company_id, employee_id, &at, KL).await;
    }

    let only_to = AttendanceExportQuery {
        date_from: None,
        date_to: Some(recent),
        employee_id: None,
        status: None,
        method: None,
        open_only: None,
        outside_geofence_only: None,
        offsite_network_only: None,
        flagged_only: None,
        has_photo: None,
    };
    let csv = attendance_service::export_attendance_csv(&pool, company_id, &only_to)
        .await
        .expect("a lone date_to must resolve to the month it names");
    assert!(
        csv.contains(&recent.to_string()),
        "the row on the requested day is in range:\n{csv}"
    );
    assert!(
        !csv.contains(&mid.to_string()),
        "40 days back is a previous month, before the resolved start:\n{csv}"
    );

    let only_from = AttendanceExportQuery {
        date_from: Some(mid),
        date_to: None,
        employee_id: None,
        status: None,
        method: None,
        open_only: None,
        outside_geofence_only: None,
        offsite_network_only: None,
        flagged_only: None,
        has_photo: None,
    };
    let csv = attendance_service::export_attendance_csv(&pool, company_id, &only_from)
        .await
        .expect("a lone date_from must run to today");
    assert!(
        csv.contains(&mid.to_string()),
        "the start day itself is included:\n{csv}"
    );
    assert!(
        csv.contains(&recent.to_string()),
        "the range runs forward to today:\n{csv}"
    );
    assert!(
        !csv.contains(&old.to_string()),
        "the supplied start bound is still honoured:\n{csv}"
    );
}

#[tokio::test]
async fn the_export_rejects_an_inverted_or_over_long_range() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;

    let inverted = export_range("2026-05-01", "2026-04-01");
    let err = attendance_service::export_attendance_csv(&pool, company_id, &inverted)
        .await
        .expect_err("an inverted range must be a 400, not an empty 200");
    assert!(matches!(err, AppError::BadRequest(_)), "got {err:?}");

    let cap = attendance_service::MAX_EXPORT_RANGE_DAYS;
    let start = crate::core::datetime::ymd(2025, 1, 1).unwrap();

    let at_cap = AttendanceExportQuery {
        date_from: Some(start),
        date_to: Some(start + Duration::days(cap)),
        employee_id: None,
        status: None,
        method: None,
        open_only: None,
        outside_geofence_only: None,
        offsite_network_only: None,
        flagged_only: None,
        has_photo: None,
    };
    attendance_service::export_attendance_csv(&pool, company_id, &at_cap)
        .await
        .expect("exactly the cap must be allowed — a statutory year is a real need");

    let past_cap = AttendanceExportQuery {
        date_to: Some(start + Duration::days(cap + 1)),
        ..at_cap
    };
    let err = attendance_service::export_attendance_csv(&pool, company_id, &past_cap)
        .await
        .expect_err("one day past the cap must be refused");
    assert!(
        matches!(&err, AppError::BadRequest(msg) if msg.contains(&cap.to_string())),
        "the message must name the cap: {err:?}"
    );
}

/// R1-M17(b): the row ceiling. Failing is deliberate — a silently truncated CSV
/// is indistinguishable from a complete one, and an admin cannot tell.
#[tokio::test]
async fn the_export_fails_loudly_rather_than_truncating() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;

    for local in ["2026-02-02 09:00", "2026-02-03 09:00", "2026-02-04 09:00"] {
        insert_record_at_local(&pool, company_id, employee_id, local, KL).await;
    }
    let range = export_range("2026-02-01", "2026-02-28");

    let err = attendance_service::export_attendance_csv_bounded(&pool, company_id, &range, 2)
        .await
        .expect_err("three rows against a ceiling of two must fail");
    assert!(
        matches!(&err, AppError::PayloadTooLarge(msg) if msg.contains("Narrow the date range")),
        "413 must tell the admin what to do: {err:?}"
    );

    let csv = attendance_service::export_attendance_csv_bounded(&pool, company_id, &range, 5)
        .await
        .expect("under the ceiling the export completes");
    assert_eq!(csv.lines().count(), 4, "header plus three rows:\n{csv}");
}

/// `check_in_at` alone is not unique, so without the `, ar.id` tiebreak two
/// identical exports could order (and, at the ceiling, drop) different rows.
#[tokio::test]
async fn identical_exports_are_byte_identical() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let second = seed_employee(&pool, company_id, None, 500_000).await;
    let third = seed_employee(&pool, company_id, None, 500_000).await;

    // Same instant for all three — the case an unstable sort reorders.
    for emp in [employee_id, second, third] {
        insert_record_at_local(&pool, company_id, emp, "2026-01-15 09:00", KL).await;
    }

    let range = export_range("2026-01-01", "2026-01-31");
    let first_run = attendance_service::export_attendance_csv(&pool, company_id, &range)
        .await
        .expect("export");
    let second_run = attendance_service::export_attendance_csv(&pool, company_id, &range)
        .await
        .expect("export");
    assert_eq!(first_run, second_run, "the row order must be deterministic");
}

#[tokio::test]
async fn mark_absent_for_past_date_anchors_overnight_open_session_check_to_target_date() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    seed_all_working_days(&pool, company_id).await;
    seed_personal_shifts_all_week(&pool, company_id, employee_id).await;

    // Make the employee eligible 10 days ago and today.
    sqlx::query("UPDATE employees SET date_joined = (NOW() AT TIME ZONE 'Asia/Kuala_Lumpur')::date - 30 WHERE id = $1")
        .bind(employee_id)
        .execute(&pool)
        .await
        .expect("set date_joined");

    // Employee has an open check-in RIGHT NOW (today), but NO attendance 5 days ago.
    sqlx::query(
        "INSERT INTO attendance_records (company_id, employee_id, check_in_at, method, status)
         VALUES ($1, $2, NOW(), 'face_id', 'present')",
    )
    .bind(company_id)
    .bind(employee_id)
    .execute(&pool)
    .await
    .expect("seed today open checkin");

    let past_target: Date =
        sqlx::query_scalar("SELECT ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur')::date - 5)")
            .fetch_one(&pool)
            .await
            .expect("past target date");

    let marked = crate::repositories::attendance_records::mark_absent_returning(
        &pool,
        KL,
        past_target,
        Some(company_id),
    )
    .await
    .expect("mark absent returning");

    assert!(
        marked.iter().any(|(_, emp)| *emp == employee_id),
        "today's open session must not excuse an absent day 5 days ago"
    );
}

// ─── Anti-Buddy-Punching Integration Tests ───

fn generate_test_device_keypair() -> (EcdsaKeyPair, String) {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
        .expect("generate test ECDSA P-256 pkcs8");
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref())
        .expect("load test ECDSA P-256 keypair");
    let pub_b64 = URL_SAFE_NO_PAD.encode(pair.public_key().as_ref());
    (pair, pub_b64)
}

async fn sign_device_challenge_for_test(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    user_id: Uuid,
    employee_id: Uuid,
    device_id: Uuid,
    pair: &EcdsaKeyPair,
    purpose: &str,
) -> DeviceProofRequest {
    let challenge =
        attendance_device_service::issue_challenge(pool, company_id, user_id, employee_id, purpose)
            .await
            .expect("issue device challenge");
    let payload = format!("payroll-att-device:v1:{purpose}:{}", challenge.nonce);
    let rng = SystemRandom::new();
    let sig = pair
        .sign(&rng, payload.as_bytes())
        .expect("sign device payload");
    DeviceProofRequest {
        device_id,
        challenge_id: challenge.challenge_id,
        signature: URL_SAFE_NO_PAD.encode(sig.as_ref()),
    }
}

async fn seed_employee_with_user(pool: &sqlx::PgPool, company_id: Uuid) -> (Uuid, Uuid) {
    let emp_id = seed_employee(pool, company_id, None, 350_000).await;
    let user_id = seed_user(pool, company_id, "employee").await;
    sqlx::query("UPDATE users SET employee_id = $1 WHERE id = $2")
        .bind(emp_id)
        .bind(user_id)
        .execute(pool)
        .await
        .expect("link user to employee");
    (emp_id, user_id)
}

#[tokio::test]
async fn kiosk_qr_uses_30s_ttl_with_10s_rotation_grace_while_console_revokes_immediately() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;

    let (_cred, secret) = attendance_service::create_kiosk_credential(
        &pool,
        company_id,
        "Lobby Kiosk",
        admin_id,
        None,
    )
    .await
    .expect("create kiosk credential");

    let (qr1, _) =
        attendance_service::generate_qr_via_kiosk(&pool, &secret, "https://app.example", None)
            .await
            .expect("first kiosk QR");
    assert_eq!(qr1.ttl_seconds, 30);
    // An 'inherit' company must resolve to a concrete theme (never literal 'inherit').
    assert_ne!(qr1.festive_theme.as_deref(), Some("inherit"));
    assert!(qr1.festive_theme.is_some());

    let (qr2, _) =
        attendance_service::generate_qr_via_kiosk(&pool, &secret, "https://app.example", None)
            .await
            .expect("second kiosk QR");
    assert_eq!(qr2.ttl_seconds, 30);

    attendance_service::validate_qr_token(&pool, &qr1.token, company_id)
        .await
        .expect("previous kiosk QR must remain valid during the 10s grace window");
    attendance_service::validate_qr_token(&pool, &qr2.token, company_id)
        .await
        .expect("fresh kiosk QR must be valid");

    // Console QR tokens still immediately revoke the previous console token.
    let c1 = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("console qr 1");
    let c2 = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("console qr 2");
    assert!(
        attendance_service::validate_qr_token(&pool, &c1.token, company_id)
            .await
            .is_err(),
        "console token must be immediately invalidated on regeneration"
    );
    attendance_service::validate_qr_token(&pool, &c2.token, company_id)
        .await
        .expect("latest console token must be valid");
}

fn assert_qr_bad_request(err: AppError, expected: &str) {
    match err {
        AppError::BadRequest(msg) => assert_eq!(msg, expected),
        other => panic!("expected BadRequest({expected:?}), got {other:?}"),
    }
}

async fn backdate_qr_token(
    pool: &sqlx::PgPool,
    raw_token: &str,
    created_at: time::OffsetDateTime,
    expires_at: time::OffsetDateTime,
) {
    let hash = crate::core::crypto::sha256_hex(raw_token.as_bytes());
    let updated = sqlx::query(
        "UPDATE attendance_qr_tokens SET created_at = $1, expires_at = $2 WHERE token = $3",
    )
    .bind(created_at)
    .bind(expires_at)
    .bind(&hash)
    .execute(pool)
    .await
    .expect("backdate token")
    .rows_affected();
    assert_eq!(updated, 1, "expected to backdate exactly one token");
}

#[tokio::test]
async fn kiosk_qr_rotation_is_valid_at_0s_30s_35s_39s_and_expires_at_41s_46s() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (_cred, secret) = attendance_service::create_kiosk_credential(
        &pool,
        company_id,
        "Lobby Kiosk",
        admin_id,
        None,
    )
    .await
    .expect("create kiosk credential");

    let (qr1, _) =
        attendance_service::generate_qr_via_kiosk(&pool, &secret, "https://app.example", None)
            .await
            .expect("first kiosk QR");

    // t = 0s: freshly minted token is valid.
    attendance_service::validate_qr_token_at(
        &pool,
        &qr1.token,
        company_id,
        OffsetDateTime::now_utc(),
    )
    .await
    .expect("valid at 0s");

    // Rewind the first token so a remint now is a rotation at t = 30s.
    // Keep expires_at slightly in the future so retire still sees it as live.
    backdate_qr_token(
        &pool,
        &qr1.token,
        OffsetDateTime::now_utc() - Duration::seconds(30),
        OffsetDateTime::now_utc() + Duration::seconds(5),
    )
    .await;

    let (qr2, _) =
        attendance_service::generate_qr_via_kiosk(&pool, &secret, "https://app.example", None)
            .await
            .expect("rotation remint");
    let rotated_at = OffsetDateTime::now_utc();
    attendance_service::validate_qr_token(&pool, &qr2.token, company_id)
        .await
        .expect("fresh token after rotation is valid");

    attendance_service::validate_qr_token_at(&pool, &qr1.token, company_id, rotated_at)
        .await
        .expect("valid at 30s (rotation instant)");
    attendance_service::validate_qr_token_at(
        &pool,
        &qr1.token,
        company_id,
        rotated_at + Duration::seconds(5),
    )
    .await
    .expect("valid at 35s (in 10s grace)");
    attendance_service::validate_qr_token_at(
        &pool,
        &qr1.token,
        company_id,
        rotated_at + Duration::seconds(9),
    )
    .await
    .expect("valid at 39s (still inside grace)");

    let err_41 = attendance_service::validate_qr_token_at(
        &pool,
        &qr1.token,
        company_id,
        rotated_at + Duration::seconds(11),
    )
    .await
    .expect_err("expired at 41s");
    assert_qr_bad_request(err_41, attendance_service::QR_EXPIRED_MSG);

    let err_46 = attendance_service::validate_qr_token_at(
        &pool,
        &qr1.token,
        company_id,
        rotated_at + Duration::seconds(16),
    )
    .await
    .expect_err("expired at 46s");
    assert_qr_bad_request(err_46, attendance_service::QR_EXPIRED_MSG);
}

#[tokio::test]
async fn kiosk_qr_claim_survives_expiry_and_errors_are_split() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let other_company = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (emp_a, _) = seed_employee_with_user(&pool, company_id).await;
    let (emp_b, _) = seed_employee_with_user(&pool, company_id).await;

    let (_cred, secret) = attendance_service::create_kiosk_credential(
        &pool,
        company_id,
        "Hotel Kiosk",
        admin_id,
        None,
    )
    .await
    .expect("create kiosk credential");
    let (qr, _) =
        attendance_service::generate_qr_via_kiosk(&pool, &secret, "https://app.example", None)
            .await
            .expect("mint kiosk QR");

    let unknown = attendance_service::validate_qr_token(
        &pool,
        "ffffffffffffffffffffffffffffffff",
        company_id,
    )
    .await
    .expect_err("unknown token");
    assert_qr_bad_request(unknown, attendance_service::QR_INVALID_OR_USED_MSG);

    let other_name: String = sqlx::query_scalar("SELECT name FROM companies WHERE id = $1")
        .bind(other_company)
        .fetch_one(&pool)
        .await
        .expect("other company name");
    let (emp_other, _) = seed_employee_with_user(&pool, other_company).await;
    let wrong = attendance_service::validate_qr_token(&pool, &qr.token, other_company)
        .await
        .expect_err("wrong company");
    assert_qr_bad_request(
        wrong,
        &attendance_service::qr_wrong_company_msg(&other_name),
    );

    let wrong_claim =
        attendance_service::claim_qr_token(&pool, &qr.token, other_company, emp_other, None)
            .await
            .expect_err("claim by an employee of another company");
    assert_qr_bad_request(
        wrong_claim,
        &attendance_service::qr_wrong_company_msg(&other_name),
    );

    attendance_service::claim_qr_token(&pool, &qr.token, company_id, emp_a, None)
        .await
        .expect("employee A claims while the code is live");
    attendance_service::claim_qr_token(&pool, &qr.token, company_id, emp_b, None)
        .await
        .expect("employee B can claim the same kiosk token");

    // Token expires, but A's claim must still authorize check-in.
    backdate_qr_token(
        &pool,
        &qr.token,
        OffsetDateTime::now_utc() - Duration::seconds(40),
        OffsetDateTime::now_utc() - Duration::seconds(2),
    )
    .await;

    let live_err = attendance_service::validate_qr_token(&pool, &qr.token, company_id)
        .await
        .expect_err("live validation fails after expiry");
    assert_qr_bad_request(live_err, attendance_service::QR_EXPIRED_MSG);

    let claim_too_late =
        attendance_service::claim_qr_token(&pool, &qr.token, company_id, emp_a, None)
            .await
            .expect_err("cannot start a new claim after the code expires");
    // A already has an unexpired claim, but claim_qr_token requires the token
    // to still be live. Completing check-in is the path that honors the claim.
    assert_qr_bad_request(claim_too_late, attendance_service::QR_EXPIRED_MSG);

    attendance_service::validate_qr_token_for_employee(&pool, &qr.token, company_id, emp_a, None)
        .await
        .expect("existing claim lets employee A proceed after expiry");

    attendance_service::check_in_qr(&pool, emp_a, company_id, &qr.token, None, None, None)
        .await
        .expect("check-in with a prior claim after the displayed code expired");

    let reused =
        attendance_service::check_in_qr(&pool, emp_a, company_id, &qr.token, None, None, None)
            .await
            .expect_err("one use per token per employee");
    assert_qr_bad_request(reused, attendance_service::QR_INVALID_OR_USED_MSG);

    attendance_service::check_in_qr(&pool, emp_b, company_id, &qr.token, None, None, None)
        .await
        .expect("employee B's claim still works after A has checked in");
}

#[tokio::test]
async fn bound_device_lifecycle_auto_approve_exclusive_approval_and_cross_employee_conflict() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "hr_manager").await;
    let (emp_a, user_a) = seed_employee_with_user(&pool, company_id).await;
    let (emp_b, user_b) = seed_employee_with_user(&pool, company_id).await;

    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("enforce".into()),
            device_auto_approve_first: Some(true),
            photo_mode: None,
            photo_retention_days: None,
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("enable auto approve first device");

    let (pair_1, pub_1) = generate_test_device_keypair();
    let dev_1 = attendance_device_service::enroll_device(
        &pool,
        company_id,
        emp_a,
        user_a,
        &EnrollDeviceRequest {
            key_algorithm: None,
            public_key_raw: pub_1.clone(),
            device_label: Some("iPhone A".into()),
        },
        None,
        None,
        None,
    )
    .await
    .expect("first device auto-approved");
    assert_eq!(dev_1.status, "approved");

    // Cross-employee enrollment with same approved device key fails with 409 Conflict.
    let err = attendance_device_service::enroll_device(
        &pool,
        company_id,
        emp_b,
        user_b,
        &EnrollDeviceRequest {
            key_algorithm: Some("ES256".into()),
            public_key_raw: pub_1,
            device_label: Some("Borrowed Phone".into()),
        },
        None,
        None,
        None,
    )
    .await
    .expect_err("reusing another employee's bound device must fail with Conflict");
    assert!(matches!(err, AppError::Conflict(_)), "got {err:?}");

    // Second device for emp_a starts as pending.
    let (pair_2, pub_2) = generate_test_device_keypair();
    let dev_2 = attendance_device_service::enroll_device(
        &pool,
        company_id,
        emp_a,
        user_a,
        &EnrollDeviceRequest {
            key_algorithm: Some("ES256".into()),
            public_key_raw: pub_2,
            device_label: Some("New Phone".into()),
        },
        None,
        None,
        None,
    )
    .await
    .expect("second device pending");
    assert_eq!(dev_2.status, "pending");

    assert_eq!(dev_1.key_algorithm, "ES256");
    assert_eq!(dev_2.key_algorithm, "ES256");

    let verify = async |id, pair: &EcdsaKeyPair| {
        let proof =
            sign_device_challenge_for_test(&pool, company_id, user_a, emp_a, id, pair, "check_in")
                .await;
        attendance_device_service::verify_device_for_action(
            &pool,
            company_id,
            emp_a,
            user_a,
            "check_in",
            Some(&proof),
            None,
            true,
        )
        .await
    };
    assert_eq!(
        verify(dev_1.id, &pair_1).await.unwrap().verified_device_id,
        Some(dev_1.id)
    );
    assert!(verify(dev_2.id, &pair_2).await.is_err());

    // HR approval of dev_2 revokes dev_1 exclusively.
    let approved_2 = attendance_device_service::approve_device(
        &pool, company_id, dev_2.id, admin_id, false, None,
    )
    .await
    .expect("approve replacement device");
    assert_eq!(approved_2.status, "approved");
    assert_eq!(
        verify(dev_2.id, &pair_2).await.unwrap().verified_device_id,
        Some(dev_2.id)
    );
    assert!(verify(dev_1.id, &pair_1).await.is_err());

    let devices_a = attendance_device_service::list_my_devices(&pool, company_id, emp_a)
        .await
        .expect("list emp_a devices");
    let old_state = devices_a.iter().find(|d| d.id == dev_1.id).unwrap();
    assert_eq!(old_state.status, "revoked");

    let reapprove_err = attendance_device_service::approve_device(
        &pool, company_id, dev_1.id, admin_id, false, None,
    )
    .await
    .expect_err("revoked device cannot be re-approved");
    assert!(matches!(reapprove_err, AppError::BadRequest(_)));
}

#[tokio::test]
async fn device_enforce_blocks_unproven_checkin_and_checkout_records_mismatch_flag() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (emp_id, user_id) = seed_employee_with_user(&pool, company_id).await;

    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("enforce".into()),
            device_auto_approve_first: Some(true),
            photo_mode: None,
            photo_retention_days: None,
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("enable device enforce");

    let qr = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("generate console QR");

    // Check-in without proof fails in enforce mode.
    let ctx_no_proof = CheckInContext {
        user_id: Some(user_id),
        ..Default::default()
    };
    let err = attendance_service::check_in_qr_with_context(
        &pool,
        emp_id,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &ctx_no_proof,
    )
    .await
    .expect_err("enforce mode must block check-in without bound device proof");
    assert!(matches!(
        err,
        AppError::Forbidden(_) | AppError::BadRequest(_)
    ));

    // Enroll device and sign valid proof.
    let (pair, pub_raw) = generate_test_device_keypair();
    let dev = attendance_device_service::enroll_device(
        &pool,
        company_id,
        emp_id,
        user_id,
        &EnrollDeviceRequest {
            key_algorithm: Some("ES256".into()),
            public_key_raw: pub_raw,
            device_label: Some("Pixel 9".into()),
        },
        None,
        None,
        None,
    )
    .await
    .expect("enroll first device");
    let proof = sign_device_challenge_for_test(
        &pool, company_id, user_id, emp_id, dev.id, &pair, "check_in",
    )
    .await;

    let checked_in = attendance_service::check_in_qr_with_context(
        &pool,
        emp_id,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_id),
            device_proof: Some(proof),
            ..Default::default()
        },
    )
    .await
    .expect("proven bound device check-in succeeds");
    assert_eq!(checked_in.check_in_device_id, Some(dev.id));
    assert_eq!(checked_in.is_untrusted_device, Some(false));

    // Check-out without proof never locks the employee out, but flags mismatch + untrusted.
    let checked_out = attendance_service::check_out_with_context(
        &pool,
        emp_id,
        company_id,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
    .expect("check-out without proof must still succeed");
    assert!(
        checked_out
            .anomaly_flags
            .contains(&"untrusted_device".to_string())
    );
    assert!(
        checked_out
            .anomaly_flags
            .contains(&"device_mismatch".to_string())
    );
}

#[tokio::test]
async fn shared_device_cookie_flags_both_employees_and_surfaces_in_anomaly_report() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (emp_a, user_a) = seed_employee_with_user(&pool, company_id).await;
    let (emp_b, user_b) = seed_employee_with_user(&pool, company_id).await;
    let shared_cookie = Uuid::new_v4();

    let qr = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("generate QR");

    let rec_a = attendance_service::check_in_qr_with_context(
        &pool,
        emp_a,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_a),
            cookie_device_id: Some(shared_cookie),
            ..Default::default()
        },
    )
    .await
    .expect("emp_a check-in");
    assert!(!rec_a.anomaly_flags.contains(&"shared_device".to_string()));

    let rec_b = attendance_service::check_in_qr_with_context(
        &pool,
        emp_b,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_b),
            cookie_device_id: Some(shared_cookie),
            ..Default::default()
        },
    )
    .await
    .expect("emp_b shared-cookie check-in");
    assert!(rec_b.anomaly_flags.contains(&"shared_device".to_string()));

    // First employee's record was retroactively flagged as well.
    let updated_a = attendance_records::find_latest_open_24h(&pool, emp_a, company_id)
        .await
        .expect("load emp_a open record")
        .expect("emp_a open record exists");
    assert!(
        updated_a
            .anomaly_flags
            .contains(&"shared_device".to_string())
    );

    let report = attendance_service::get_attendance_anomalies(
        &pool,
        company_id,
        &AttendanceAnomaliesQuery {
            date_from: None,
            date_to: None,
        },
    )
    .await
    .expect("anomalies report");
    assert!(report.summary.shared_device_incidents >= 1);
    assert!(
        report
            .shared_device_events
            .iter()
            .any(|ev| ev.employees.len() >= 2)
    );
}

#[tokio::test]
async fn personal_qr_kiosk_camera_checkin_stores_photo_and_purges_after_retention() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (emp_id, user_id) = seed_employee_with_user(&pool, company_id).await;

    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("none".into()),
            device_auto_approve_first: None,
            photo_mode: Some("required".into()),
            photo_retention_days: Some(7),
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("require live photo with 7-day retention");

    let (_cred, kiosk_secret) = attendance_service::create_kiosk_credential(
        &pool,
        company_id,
        "Front Camera",
        admin_id,
        None,
    )
    .await
    .expect("create kiosk credential");

    let pass = attendance_service::create_personal_qr_token(
        &pool,
        company_id,
        emp_id,
        user_id,
        &CreatePersonalQrRequest {
            action: None,
            device_proof: None,
        },
        &CheckInContext {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
    .expect("create personal QR pass");
    assert!(pass.qr_payload.starts_with("payroll-kiosk:"));

    // Missing photo rejected when photo_mode == required.
    let err = attendance_service::kiosk_camera_check_in(
        &pool,
        &kiosk_secret,
        &KioskCheckInRequest {
            personal_token: pass.qr_payload.clone(),
            photo_base64: None,
        },
        None,
        None,
    )
    .await
    .expect_err("kiosk check-in without photo must fail when required");
    assert!(matches!(err, AppError::BadRequest(_)));

    // Minimal valid 1x1 PNG.
    let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let resp = attendance_service::kiosk_camera_check_in(
        &pool,
        &kiosk_secret,
        &KioskCheckInRequest {
            personal_token: pass.qr_payload,
            photo_base64: Some(tiny_png.into()),
        },
        None,
        None,
    )
    .await
    .expect("kiosk camera check-in with valid photo succeeds");
    assert_eq!(resp.action, "check_in");
    assert!(resp.photo_captured);

    let open = attendance_records::find_latest_open_24h(&pool, emp_id, company_id)
        .await
        .expect("find record")
        .expect("record exists");
    assert_eq!(open.method, "kiosk_photo");
    let photo_url = open.check_in_photo_url.clone().expect("photo url stored");
    let stored_name = photo_url
        .strip_prefix(crate::core::upload_path::UPLOAD_URL_PREFIX)
        .expect("upload prefix");
    let disk_path = crate::core::upload_path::stored_path(stored_name).expect("stored path");
    assert!(
        disk_path.exists(),
        "photo file must exist on disk before purge"
    );

    // Backdate check_in_at past the 7-day retention window and run purge.
    sqlx::query(
        "UPDATE attendance_records SET check_in_at = NOW() - INTERVAL '8 days' WHERE id = $1",
    )
    .bind(open.id)
    .execute(&pool)
    .await
    .expect("age record past retention");

    let purged = attendance_service::purge_expired_attendance_photos(&pool)
        .await
        .expect("purge expired photos");
    assert!(purged >= 1);

    let after: (Option<String>, Option<time::OffsetDateTime>) = sqlx::query_as(
        "SELECT check_in_photo_url, check_in_photo_purged_at FROM attendance_records WHERE id = $1",
    )
    .bind(open.id)
    .fetch_one(&pool)
    .await
    .expect("reload record after purge");
    assert!(after.0.is_none());
    assert!(after.1.is_some());
    assert!(
        !disk_path.exists(),
        "purged photo must be removed from disk"
    );
}

#[tokio::test]
async fn attendance_photo_survives_24h_unreferenced_purge_and_cannot_be_cross_attached() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (emp_id, user_id) = seed_employee_with_user(&pool, company_id).await;

    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("none".into()),
            device_auto_approve_first: Some(true),
            photo_mode: Some("required".into()),
            photo_retention_days: Some(30),
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("enable photo_mode=required");

    let qr = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("generate qr");

    let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let rec = attendance_service::check_in_qr_with_context(
        &pool,
        emp_id,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_id),
            photo_base64: Some(tiny_png.into()),
            ..Default::default()
        },
    )
    .await
    .expect("check-in with photo succeeds");

    let photo_url = rec.check_in_photo_url.expect("photo_url persisted");
    let stored_name = photo_url
        .strip_prefix(crate::core::upload_path::UPLOAD_URL_PREFIX)
        .expect("upload prefix");
    let disk_path = crate::core::upload_path::stored_path(stored_name).expect("stored path");

    // Backdate uploaded_files row beyond 24h; unreferenced-upload GC must skip attendance photos.
    sqlx::query(
        "UPDATE uploaded_files SET created_at = NOW() - INTERVAL '48 hours' WHERE stored_name = $1",
    )
    .bind(stored_name)
    .execute(&pool)
    .await
    .expect("age uploaded_files row");

    let _purged = crate::services::upload_service::purge_unreferenced_uploads(&pool, 24)
        .await
        .expect("run 24h unreferenced upload purge");
    assert!(
        disk_path.exists(),
        "attendance photo must survive 24h unreferenced-upload purge"
    );

    // Attendance photos must not be attachable to non-attendance records via UploadAccess.
    let access = crate::models::upload::UploadAccess {
        company_id,
        user_id,
        employee_id: Some(emp_id),
        can_view_approvals: true,
        can_view_documents: true,
        can_view_confidential: true,
        can_view_attendance: true,
        hide_archived: false,
    };
    let err = crate::services::upload_service::ensure_upload_attach_authorized(
        &pool,
        &access,
        Some(&photo_url),
        true,
    )
    .await
    .expect_err("attaching attendance photo to other record must be forbidden");
    assert!(matches!(err, AppError::Forbidden(_)));

    let _ = tokio::fs::remove_file(&disk_path).await;
}

#[tokio::test]
async fn non_super_admin_cannot_self_approve_device_while_super_admin_audits_override() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (emp_id, emp_user_id) = seed_employee_with_user(&pool, company_id).await;

    // Disable auto-approve-first so the enrolled device lands in pending state.
    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("enforce".into()),
            device_auto_approve_first: Some(false),
            photo_mode: Some("none".into()),
            photo_retention_days: Some(30),
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("configure device_auto_approve_first=false");

    let (_pair, pub_raw) = generate_test_device_keypair();
    let pending = attendance_device_service::enroll_device(
        &pool,
        company_id,
        emp_id,
        emp_user_id,
        &EnrollDeviceRequest {
            key_algorithm: Some("ES256".into()),
            public_key_raw: pub_raw,
            device_label: Some("Self Approval Device".into()),
        },
        None,
        None,
        None,
    )
    .await
    .expect("enroll pending device");
    assert_eq!(pending.status, "pending");

    let err = attendance_device_service::approve_device(
        &pool,
        company_id,
        pending.id,
        emp_user_id,
        false,
        None,
    )
    .await
    .expect_err("non-super_admin cannot approve their own attendance device");
    assert!(matches!(err, AppError::Forbidden(_)));

    let approved = attendance_device_service::approve_device(
        &pool,
        company_id,
        pending.id,
        emp_user_id,
        true,
        None,
    )
    .await
    .expect("super_admin self-approval override succeeds");
    assert_eq!(approved.status, "approved");

    let override_logged: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM audit_logs WHERE company_id = $1 AND entity_id = $2 AND entity_type = 'attendance_device' AND action = 'approve' AND new_values @> '{\"self_attendance_override\": true}'::jsonb)",
    )
    .bind(company_id)
    .bind(pending.id)
    .fetch_one(&pool)
    .await
    .expect("query audit_logs");
    assert!(
        override_logged,
        "expected self_attendance_override audit flag on device approval row"
    );
}

#[tokio::test]
async fn personal_qr_check_in_blocked_under_biometric_mode_when_photo_mode_none() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let (emp_id, user_id) = seed_employee_with_user(&pool, company_id).await;

    attendance_service::set_company_attendance_method(
        &pool,
        company_id,
        Some("face_id"),
        admin_id,
        None,
    )
    .await
    .expect("set face_id");
    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("none".into()),
            device_auto_approve_first: Some(true),
            photo_mode: Some("none".into()),
            photo_retention_days: Some(30),
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("set photo_mode=none");

    let err = attendance_service::create_personal_qr_token(
        &pool,
        company_id,
        emp_id,
        user_id,
        &CreatePersonalQrRequest {
            action: Some("check_in".into()),
            device_proof: None,
        },
        &CheckInContext {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
    .expect_err("personal QR check-in must be forbidden under face_id when photo_mode=none");
    assert!(matches!(err, AppError::Forbidden(_)));

    // Check-out personal QR remains allowed so employees can finish shifts on kiosk camera.
    let pass_out = attendance_service::create_personal_qr_token(
        &pool,
        company_id,
        emp_id,
        user_id,
        &CreatePersonalQrRequest {
            action: Some("check_out".into()),
            device_proof: None,
        },
        &CheckInContext {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
    .expect("personal QR check-out remains permitted");
    assert_eq!(pass_out.action, "check_out");
}

// ─── Per-employee shifts (migration 1046) ───

#[allow(clippy::too_many_arguments)]
async fn insert_shift_row(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
    dow: i16,
    effective_from: Date,
    is_active: bool,
    is_day_off: bool,
    start: &str,
    end: &str,
) {
    sqlx::query(
        r#"INSERT INTO employee_work_schedules
           (employee_id, company_id, day_of_week, effective_from, is_active, is_day_off,
            start_time, end_time, grace_minutes)
           VALUES ($1, $2, $3, $4, $5, $6, $7::time, $8::time, 15)"#,
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(dow)
    .bind(effective_from)
    .bind(is_active)
    .bind(is_day_off)
    .bind(start)
    .bind(end)
    .execute(pool)
    .await
    .expect("insert employee shift row");
}

fn d(y: i32, m: u32, day: u32) -> Date {
    crate::core::datetime::ymd(y, m, day).unwrap()
}

#[tokio::test]
async fn shift_resolution_follows_effective_dates_day_offs_and_the_default() {
    use crate::services::shift_rules::{DayPlan, ShiftTiming};
    use crate::services::shift_schedule_service;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp) = seed_company_and_employee(&pool).await;
    seed_default_schedule(&pool, company_id, KL).await;
    let epoch = d(1970, 1, 1);
    let change = d(2026, 12, 14); // a Monday
    for dow in 0..7 {
        insert_shift_row(
            &pool, company_id, emp, dow, epoch, true, false, "22:00", "07:00",
        )
        .await;
        // From the change: Monday off, every other day back on the company default.
        insert_shift_row(
            &pool,
            company_id,
            emp,
            dow,
            change,
            dow == 1,
            dow == 1,
            "00:00",
            "00:00",
        )
        .await;
    }

    let plans = shift_schedule_service::resolve_day_plans(
        &pool,
        emp,
        company_id,
        &[d(2026, 12, 7), change, d(2026, 12, 15)],
    )
    .await
    .expect("resolve plans");
    let t = |h| crate::core::datetime::hms(h, 0, 0).unwrap();
    assert_eq!(plans[0], DayPlan::Work(ShiftTiming::new(t(22), t(7), 15)));
    assert_eq!(plans[1], DayPlan::Off);
    assert_eq!(plans[2], DayPlan::Work(ShiftTiming::new(t(9), t(18), 15)));

    // Someone with no rows at all keeps the company default every day.
    let other = seed_employee(&pool, company_id, None, 300_000).await;
    let plans = shift_schedule_service::resolve_day_plans(&pool, other, company_id, &[change])
        .await
        .expect("resolve plans");
    assert_eq!(plans[0], DayPlan::Work(ShiftTiming::new(t(9), t(18), 15)));

    // A one-date off overrides the company default for that date only.
    sqlx::query(
        "INSERT INTO employee_shift_off_days (company_id, employee_id, work_date) VALUES ($1, $2, $3)",
    )
    .bind(company_id)
    .bind(other)
    .bind(d(2026, 12, 15))
    .execute(&pool)
    .await
    .expect("one-date off");
    let plans = shift_schedule_service::resolve_day_plans(
        &pool,
        other,
        company_id,
        &[change, d(2026, 12, 15)],
    )
    .await
    .expect("resolve one-date off");
    assert_eq!(plans[0], DayPlan::Work(ShiftTiming::new(t(9), t(18), 15)));
    assert_eq!(plans[1], DayPlan::Off);
}

#[tokio::test]
async fn auto_absent_respects_day_offs_weekend_shifts_and_defers_night_shifts() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    // No working_day_config: the company works Monday–Friday.
    let (company_id, emp_default) = seed_company_and_employee(&pool).await;
    let emp_off = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_night = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_night_came = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_weekend = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_date_off = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_night_off = seed_employee(&pool, company_id, None, 300_000).await;
    // No personal shift and no attendance history: not enrolled, never marked.
    let emp_unenrolled = seed_employee(&pool, company_id, None, 300_000).await;
    let epoch = d(1970, 1, 1);
    let wed = d(2026, 6, 3);
    let sat = d(2026, 6, 6);
    // emp_default has no personal shift but has punched before, which enrols
    // them; they are judged against the company default.
    insert_real_punch(&pool, company_id, emp_default, d(2026, 5, 4)).await;

    insert_shift_row(
        &pool, company_id, emp_off, 3, epoch, true, true, "00:00", "00:00",
    )
    .await;
    for emp in [emp_night, emp_night_came, emp_night_off] {
        insert_shift_row(
            &pool, company_id, emp, 3, epoch, true, false, "22:00", "07:00",
        )
        .await;
    }
    for emp in [emp_date_off, emp_night_off] {
        sqlx::query(
            "INSERT INTO employee_shift_off_days (company_id, employee_id, work_date) VALUES ($1, $2, $3)",
        )
        .bind(company_id)
        .bind(emp)
        .bind(wed)
        .execute(&pool)
        .await
        .expect("one-date off");
    }
    insert_shift_row(
        &pool,
        company_id,
        emp_weekend,
        6,
        epoch,
        true,
        false,
        "09:00",
        "18:00",
    )
    .await;

    // emp_night_came arrives late, after midnight, for Wednesday's night shift.
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, ($3::date + TIME '00:30')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   ($3::date + TIME '07:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   'manual', 'late')"#,
    )
    .bind(company_id)
    .bind(emp_night_came)
    .bind(wed + Duration::days(1))
    .execute(&pool)
    .await
    .expect("insert after-midnight check-in");

    let absent_on = |date: Date| {
        let pool = pool.clone();
        async move {
            let mut ids: Vec<uuid::Uuid> = sqlx::query_scalar(
                "SELECT employee_id FROM attendance_records
                 WHERE company_id = $1 AND status = 'absent' AND created_by IS NULL
                   AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
            )
            .bind(company_id)
            .bind(date)
            .fetch_all(&pool)
            .await
            .expect("query absent rows");
            ids.sort();
            ids
        }
    };

    // Regular pass, Wednesday: the two on the company default that day. The
    // rest day is skipped and the night shifts have not happened yet.
    attendance_service::mark_absent_for_date(&pool, KL, wed, Some(company_id))
        .await
        .expect("regular pass");
    let mut expected = vec![emp_default, emp_weekend];
    expected.sort();
    assert_eq!(absent_on(wed).await, expected);
    assert!(!absent_on(wed).await.contains(&emp_unenrolled));

    // Late-shift pass for Wednesday (run the next day): the no-show night
    // worker is absent; the one who checked in at 00:30 Thursday is not.
    let late =
        attendance_records::mark_absent_late_shift_returning(&pool, KL, wed, Some(company_id))
            .await
            .expect("late-shift pass");
    assert_eq!(late.len(), 1);
    let mut expected = vec![emp_default, emp_weekend, emp_night];
    expected.sort();
    assert_eq!(absent_on(wed).await, expected);
    // Idempotent.
    let again =
        attendance_records::mark_absent_late_shift_returning(&pool, KL, wed, Some(company_id))
            .await
            .expect("late-shift pass again");
    assert!(again.is_empty());

    // Saturday is not a company working day, but emp_weekend has their own
    // Saturday shift and is owed.
    attendance_service::mark_absent_for_date(&pool, KL, sat, Some(company_id))
        .await
        .expect("saturday pass");
    assert_eq!(absent_on(sat).await, vec![emp_weekend]);
}

/// A 7-day (hotel) company calendar marks weekend no-shows absent, except
/// staff whose own shift that day is a rest day. Does not change payroll.
#[tokio::test]
async fn auto_absent_on_a_seven_day_calendar_still_honours_staff_day_off() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_default) = seed_company_and_employee(&pool).await;
    let emp_off = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_shift = seed_employee(&pool, company_id, None, 300_000).await;
    seed_all_working_days(&pool, company_id).await;

    let sat = d(2026, 6, 6);
    let epoch = d(1970, 1, 1);
    insert_shift_row(
        &pool, company_id, emp_off, 6, epoch, true, true, "00:00", "00:00",
    )
    .await;
    insert_shift_row(
        &pool, company_id, emp_shift, 6, epoch, true, false, "09:00", "18:00",
    )
    .await;

    attendance_service::mark_absent_for_date(&pool, KL, sat, Some(company_id))
        .await
        .expect("saturday pass on a 7-day calendar");

    let mut ids: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT employee_id FROM attendance_records
         WHERE company_id = $1 AND status = 'absent' AND created_by IS NULL
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(company_id)
    .bind(sat)
    .fetch_all(&pool)
    .await
    .expect("query absent rows");
    ids.sort();
    assert_eq!(
        ids,
        vec![emp_shift],
        "unscheduled staff on a 7-day calendar are skipped; scheduled weekend staff are absent; Day off is not"
    );
    assert!(
        !ids.contains(&emp_default) && !ids.contains(&emp_off),
        "no personal shift and Day off must not be auto-absent on a 7-day calendar"
    );
}

/// A Mon–Fri company (Ekoway-shaped) only auto-marks staff enrolled in
/// attendance. Unscheduled staff who have never punched are skipped; an
/// unscheduled employee with a real punch is judged on the company calendar
/// (absent mid-week, not at the weekend).
#[tokio::test]
async fn weekday_company_auto_absents_only_enrolled_staff() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, never_punched) = seed_company_and_employee(&pool).await;
    let has_punched = seed_employee(&pool, company_id, None, 300_000).await;
    // Explicit Mon–Fri, matching a stored weekdays_mon_fri company calendar.
    sqlx::query(
        "INSERT INTO working_day_config (company_id, day_of_week, is_working_day)
         SELECT $1, d, d BETWEEN 1 AND 5 FROM generate_series(0, 6) AS d",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("insert mon-fri working_day_config");
    insert_real_punch(&pool, company_id, has_punched, d(2026, 6, 1)).await;

    let wed = d(2026, 6, 3);
    let sat = d(2026, 6, 6);
    attendance_service::mark_absent_for_date(&pool, KL, wed, Some(company_id))
        .await
        .expect("wednesday pass");
    attendance_service::mark_absent_for_date(&pool, KL, sat, Some(company_id))
        .await
        .expect("saturday pass");

    let weekday = auto_absent_ids_on(&pool, company_id, wed).await;
    let weekend = auto_absent_ids_on(&pool, company_id, sat).await;
    assert_eq!(
        weekday,
        vec![has_punched],
        "only the enrolled (has punched) employee is absent mid-week"
    );
    assert!(
        !weekday.contains(&never_punched),
        "never-scheduled, never-punched staff are not auto-absent"
    );
    assert!(
        weekend.is_empty(),
        "Mon–Fri unscheduled staff are not absent at the weekend"
    );
}

async fn insert_real_punch(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
    date: Date,
) {
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, ($3::date + TIME '09:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   ($3::date + TIME '18:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   'manual', 'present')"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(date)
    .execute(pool)
    .await
    .expect("insert real punch");
}

async fn auto_absent_ids_on(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    date: Date,
) -> Vec<uuid::Uuid> {
    let mut ids: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT employee_id FROM attendance_records
         WHERE company_id = $1 AND status = 'absent' AND created_by IS NULL
           AND (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date = $2",
    )
    .bind(company_id)
    .bind(date)
    .fetch_all(pool)
    .await
    .expect("query absent rows");
    ids.sort();
    ids
}

/// Seed a payroll run in `status` covering `start..=end` that paid `employee_id`.
async fn seed_payroll_run_covering(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    employee_id: uuid::Uuid,
    start: Date,
    end: Date,
    status: &str,
) -> uuid::Uuid {
    let group_id = crate::tests::support::seed_payroll_group(pool, company_id).await;
    let admin = seed_user(pool, company_id, "payroll_admin").await;
    let run_id = uuid::Uuid::new_v4();
    let cancelled = status == "cancelled";
    sqlx::query(
        r#"INSERT INTO payroll_runs (
               id, company_id, payroll_group_id, period_year, period_month,
               period_start, period_end, pay_date, status, processed_by, employee_count,
               cancelled_at
           ) VALUES (
               $1, $2, $3, EXTRACT(YEAR FROM $4::date)::int, EXTRACT(MONTH FROM $4::date)::int,
               $4, $5, $5, $6::payroll_status, $7, 1,
               CASE WHEN $8 THEN NOW() END
           )"#,
    )
    .bind(run_id)
    .bind(company_id)
    .bind(group_id)
    .bind(start)
    .bind(end)
    .bind(status)
    .bind(admin)
    .bind(cancelled)
    .execute(pool)
    .await
    .expect("insert payroll run");
    sqlx::query(
        "INSERT INTO payroll_items (id, payroll_run_id, employee_id, basic_salary, gross_salary, net_salary)
         VALUES ($1, $2, $3, 300000, 300000, 280000)",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(run_id)
    .bind(employee_id)
    .execute(pool)
    .await
    .expect("insert payroll item");
    run_id
}

/// Once a payroll run that paid an employee is processed, neither the absence
/// job nor the HR API may write attendance for that employee in its period.
/// A cancelled run does not lock.
#[tokio::test]
async fn processed_payroll_locks_attendance_for_jobs_and_api() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, locked_emp) = seed_company_and_employee(&pool).await;
    let open_emp = seed_employee(&pool, company_id, None, 300_000).await;
    seed_default_schedule(&pool, company_id, KL).await;
    for emp in [locked_emp, open_emp] {
        insert_real_punch(&pool, company_id, emp, d(2026, 5, 4)).await;
    }
    let june_start = d(2026, 6, 1);
    let june_end = d(2026, 6, 30);
    seed_payroll_run_covering(
        &pool,
        company_id,
        locked_emp,
        june_start,
        june_end,
        "processed",
    )
    .await;
    seed_payroll_run_covering(
        &pool,
        company_id,
        open_emp,
        june_start,
        june_end,
        "cancelled",
    )
    .await;

    let wed = d(2026, 6, 3);
    attendance_service::mark_absent_for_date(&pool, KL, wed, Some(company_id))
        .await
        .expect("absence pass");
    assert_eq!(
        auto_absent_ids_on(&pool, company_id, wed).await,
        vec![open_emp],
        "the job never writes into a locked period; a cancelled run does not lock"
    );

    let hr = seed_user(&pool, company_id, "hr_manager").await;
    let check_in = crate::core::datetime::ymd(2026, 6, 4)
        .unwrap()
        .with_time(Time::from_hms(1, 0, 0).unwrap())
        .assume_utc();
    let err = attendance_service::manual_attendance(
        &pool,
        company_id,
        ManualAttendanceRequest {
            employee_id: locked_emp,
            check_in_at: check_in,
            check_out_at: Some(check_in + Duration::hours(8)),
            status: Some("present".into()),
            notes: None,
        },
        hr,
        None,
    )
    .await
    .expect_err("manual attendance in a locked period is refused");
    assert!(
        err.to_string()
            .contains("Attendance is locked for this date"),
        "clear lock message, got: {err}"
    );
}

type ClosedRow = (
    OffsetDateTime,
    Option<OffsetDateTime>,
    Option<Decimal>,
    Option<Decimal>,
    Option<OffsetDateTime>,
    Vec<String>,
);

/// The closer ends stale open sessions without inventing hours, flags them,
/// frees the one-open-session slot, and leaves recent sessions alone. An HR
/// correction with the real check-out clears the flag and recomputes hours.
#[tokio::test]
async fn stale_open_checkins_are_auto_closed_flagged_and_unblock_the_next_checkin() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, stale_emp) = seed_company_and_employee(&pool).await;
    let fresh_emp = seed_employee(&pool, company_id, None, 300_000).await;
    seed_default_schedule(&pool, company_id, KL).await;

    let insert_open = |emp: uuid::Uuid, hours_ago: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>(
                r#"INSERT INTO attendance_records
                   (company_id, employee_id, check_in_at, method, status)
                   VALUES ($1, $2, NOW() - make_interval(hours => $3), 'qr_code', 'present')
                   RETURNING id"#,
            )
            .bind(company_id)
            .bind(emp)
            .bind(hours_ago as i32)
            .fetch_one(&pool)
            .await
            .expect("insert open session")
        }
    };
    let stale_id = insert_open(stale_emp, 25).await;
    let fresh_id = insert_open(fresh_emp, 1).await;

    let closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("closer runs");
    assert_eq!(closed, vec![stale_id], "only the stale session is closed");

    let (check_in, check_out, hours, ot, auto_closed, flags): ClosedRow = sqlx::query_as(
        "SELECT check_in_at, check_out_at, hours_worked, overtime_hours, auto_closed_at, anomaly_flags
         FROM attendance_records WHERE id = $1",
    )
    .bind(stale_id)
    .fetch_one(&pool)
    .await
    .expect("read closed row");
    assert_eq!(check_out, Some(check_in), "no hours invented");
    assert_eq!(hours, Some(Decimal::ZERO));
    assert_eq!(ot, Some(Decimal::ZERO));
    assert!(auto_closed.is_some(), "flagged for review");
    assert!(flags.iter().any(|f| f == "auto_closed"));

    let fresh_open: bool =
        sqlx::query_scalar("SELECT check_out_at IS NULL FROM attendance_records WHERE id = $1")
            .bind(fresh_id)
            .fetch_one(&pool)
            .await
            .expect("read fresh row");
    assert!(fresh_open, "a session open for an hour is left alone");

    // The one-open-session slot is free again.
    insert_open(stale_emp, 0).await;

    // A run-log row was not required for close_for_company (the job writes it),
    // but the whole-company runner must log one per company.
    attendance_service::run_stale_checkin_closer(&pool)
        .await
        .expect("full closer run");
    let logged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM attendance_job_runs WHERE company_id = $1 AND job = 'auto_close_stale'",
    )
    .bind(company_id)
    .fetch_one(&pool)
    .await
    .expect("count run log");
    assert!(logged >= 1, "the closer logs a run per company");

    // HR supplies the real check-out: flag cleared, hours recomputed.
    let hr = seed_user(&pool, company_id, "hr_manager").await;
    let fixed = attendance_service::update_attendance_record(
        &pool,
        company_id,
        stale_id,
        &UpdateAttendanceRecordRequest {
            check_in_at: None,
            check_out_at: Some(check_in + Duration::hours(8)),
            clear_check_out: None,
            status: None,
            notes: None,
            clear_notes: None,
            reason: "Forgot to check out; confirmed with supervisor".into(),
        },
        hr,
        None,
    )
    .await
    .expect("HR correction");
    assert!(fixed.auto_closed_at.is_none(), "correction clears the flag");
    assert!(fixed.hours_worked.unwrap_or_default() > Decimal::ZERO);
}

/// Early leave is flagged when a present/late session ends before the
/// effective schedule end minus grace, and not within the grace period.
#[tokio::test]
async fn early_leave_is_flagged_beyond_grace_from_the_effective_schedule() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp) = seed_company_and_employee(&pool).await;
    // Default 09:00–18:00, 15 minutes grace, Monday–Friday (no calendar rows).
    seed_default_schedule(&pool, company_id, KL).await;
    let hr = seed_user(&pool, company_id, "hr_manager").await;
    let at = |date: Date, h: u8, m: u8| {
        let local = date.with_time(Time::from_hms(h, m, 0).unwrap());
        local.assume_offset(time::UtcOffset::from_hms(8, 0, 0).unwrap())
    };
    let manual = |check_in: OffsetDateTime, check_out: OffsetDateTime| {
        let pool = pool.clone();
        async move {
            attendance_service::manual_attendance(
                &pool,
                company_id,
                ManualAttendanceRequest {
                    employee_id: emp,
                    check_in_at: check_in,
                    check_out_at: Some(check_out),
                    status: Some("present".into()),
                    notes: None,
                },
                hr,
                None,
            )
            .await
            .expect("manual attendance")
        }
    };
    let mon = d(2026, 6, 1);
    let tue = d(2026, 6, 2);
    let early = manual(at(mon, 9, 0), at(mon, 16, 0)).await;
    assert_eq!(early.early_leave_minutes, Some(120));
    let within_grace = manual(at(tue, 9, 0), at(tue, 17, 50)).await;
    assert_eq!(within_grace.early_leave_minutes, None);

    let summary = attendance_service::get_attendance_summary(
        &pool,
        company_id,
        &AttendanceSummaryQuery {
            date_from: mon,
            date_to: tue,
            employee_id: Some(emp),
            department: None,
        },
    )
    .await
    .expect("summary");
    assert_eq!(summary[0].early_leave_days, 1);
}

/// Auto-generated placeholders are never staged as unpaid-absence deductions;
/// absences HR recorded still are.
#[tokio::test]
async fn deduction_staging_ignores_auto_absent_placeholders() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp) = seed_company_and_employee(&pool).await;
    insert_real_punch(&pool, company_id, emp, d(2026, 6, 1)).await;
    attendance_service::mark_absent_for_date(&pool, KL, d(2026, 6, 3), Some(company_id))
        .await
        .expect("absence pass");
    assert_eq!(
        auto_absent_ids_on(&pool, company_id, d(2026, 6, 3)).await,
        vec![emp]
    );
    let hr = seed_user(&pool, company_id, "hr_manager").await;
    sqlx::query(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, created_by, notes)
           VALUES ($1, $2, (DATE '2026-06-04' + TIME '00:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   (DATE '2026-06-04' + TIME '00:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                   'manual', 'absent', $3, 'No-show confirmed by HR')"#,
    )
    .bind(company_id)
    .bind(emp)
    .bind(hr)
    .execute(&pool)
    .await
    .expect("insert HR absence");

    let tz_start = d(2026, 6, 1)
        .with_time(Time::MIDNIGHT)
        .assume_offset(time::UtcOffset::from_hms(8, 0, 0).unwrap());
    let rows = attendance_reads::absent_records_without_leave(
        &pool,
        company_id,
        tz_start,
        tz_start + Duration::days(30),
        KL,
    )
    .await
    .expect("staging rows");
    let dates: Vec<Date> = rows.iter().map(|r| r.absent_date).collect();
    assert_eq!(
        dates,
        vec![d(2026, 6, 4)],
        "only the HR-recorded absence is staged"
    );
}

#[tokio::test]
async fn saving_open_attendance_today_clears_only_the_current_automatic_absence() {
    use crate::models::shift::{SaveEmployeeShiftsRequest, ShiftDayInput, ShiftDayMode};
    use crate::services::shift_schedule_service;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let (today, _) = local_now(&pool, KL).await;
    let yesterday = today - Duration::days(1);
    sqlx::query(
        r#"INSERT INTO attendance_records
            (company_id, employee_id, check_in_at, check_out_at, method, status, notes, created_by)
           SELECT $1, $2, punch, punch, 'manual', 'absent', $5, editor
           FROM (VALUES
             ($3::date::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur', NULL::uuid),
             ($4::date::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur', NULL::uuid),
             (($3::date + TIME '01:00') AT TIME ZONE 'Asia/Kuala_Lumpur', $6::uuid)
           ) AS fixtures(punch, editor)"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(today)
    .bind(yesterday)
    .bind(attendance_records::AUTO_ABSENT_NOTE)
    .bind(actor)
    .execute(&pool)
    .await
    .expect("seed two system placeholders and a manual absence");

    let mut request = SaveEmployeeShiftsRequest {
        effective_from: today + Duration::days(7),
        days: (0..7)
            .map(|day_of_week| ShiftDayInput {
                day_of_week,
                mode: ShiftDayMode::Open,
                start_time: None,
                end_time: None,
                grace_minutes: None,
                shift_template_id: None,
            })
            .collect(),
    };
    let absences = || {
        sqlx::query_as::<_, (Date, Option<Uuid>)>(
            "SELECT (check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur')::date, created_by
         FROM attendance_records WHERE employee_id = $1 ORDER BY check_in_at",
        )
        .bind(employee_id)
        .fetch_all(&pool)
    };

    shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        employee_id,
        &request,
        actor,
        None,
    )
    .await
    .expect("save future open attendance");
    assert_eq!(
        absences().await.unwrap(),
        [(yesterday, None), (today, None), (today, Some(actor))]
    );

    request.effective_from = today;
    shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        employee_id,
        &request,
        actor,
        None,
    )
    .await
    .expect("save open attendance starting today");
    assert_eq!(
        absences().await.unwrap(),
        [(yesterday, None), (today, Some(actor))]
    );
}

#[tokio::test]
async fn shift_versions_cannot_be_backdated_and_only_upcoming_ones_can_be_removed() {
    use crate::models::shift::{SaveEmployeeShiftsRequest, ShiftDayInput, ShiftDayMode};
    use crate::services::shift_schedule_service;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp) = seed_company_and_employee(&pool).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let (today, _) = local_now(&pool, KL).await;
    let week = |from: Date| SaveEmployeeShiftsRequest {
        effective_from: from,
        days: (0..7)
            .map(|dow| ShiftDayInput {
                day_of_week: dow,
                mode: if dow == 0 {
                    ShiftDayMode::Off
                } else {
                    ShiftDayMode::Work
                },
                start_time: Some("22:00".into()),
                end_time: Some("07:00".into()),
                grace_minutes: Some(10),
                shift_template_id: None,
            })
            .collect(),
    };

    let err = shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        emp,
        &week(today - Duration::days(1)),
        actor,
        None,
    )
    .await
    .expect_err("backdated change must be rejected");
    assert!(matches!(err, AppError::BadRequest(_)));

    let detail = shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        emp,
        &week(today),
        actor,
        None,
    )
    .await
    .expect("save from today");
    assert_eq!(detail.current_effective_from, Some(today));
    assert_eq!(detail.versions[0].days.len(), 7);

    let upcoming = today + Duration::days(7);
    let detail = shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        emp,
        &week(upcoming),
        actor,
        None,
    )
    .await
    .expect("save upcoming change");
    assert_eq!(detail.versions.len(), 2);
    assert_eq!(detail.current_effective_from, Some(today));

    // Re-saving the same date replaces that version instead of duplicating it.
    shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        emp,
        &week(upcoming),
        actor,
        None,
    )
    .await
    .expect("re-save upcoming change");

    let err = shift_schedule_service::delete_employee_shift_version(
        &pool, company_id, emp, today, actor, None,
    )
    .await
    .expect_err("a version already in force stays");
    assert!(matches!(err, AppError::BadRequest(_)));

    let detail = shift_schedule_service::delete_employee_shift_version(
        &pool, company_id, emp, upcoming, actor, None,
    )
    .await
    .expect("remove upcoming change");
    assert_eq!(detail.versions.len(), 1);

    // Another company's employee is invisible.
    let (other_company, _) = seed_company_and_employee(&pool).await;
    let err = shift_schedule_service::save_employee_shifts(
        &pool,
        other_company,
        emp,
        &week(today),
        actor,
        None,
    )
    .await
    .expect_err("cross-company save must fail");
    assert!(matches!(err, AppError::NotFound(_)));
}

#[tokio::test]
async fn bulk_shift_publish_rejects_stale_conflicts_and_rolls_back_failed_writes() {
    use crate::models::shift::{BulkShiftRequest, PublishBulkShiftRequest, ShiftTemplateRequest};
    use crate::services::shift_schedule_service as shifts;

    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, first) = seed_company_and_employee(&pool).await;
    let second = seed_employee(&pool, company_id, None, 250_000).await;
    let actor = seed_user(&pool, company_id, "admin").await;
    let (today, _) = local_now(&pool, KL).await;
    let template = shifts::create_template(
        &pool,
        company_id,
        &ShiftTemplateRequest {
            is_open: false,
            name: "Night".into(),
            start_time: "22:00".into(),
            end_time: "07:00".into(),
            grace_minutes: Some(10),
            unpaid_break_minutes: None,
        },
        actor,
        None,
    )
    .await
    .unwrap();
    let batch = BulkShiftRequest {
        employee_ids: vec![first, second],
        template_id: template.id,
        effective_from: today + time::Duration::days(7),
        weekdays: vec![1, 2],
    };
    let preview = shifts::preview_bulk(&pool, company_id, &batch)
        .await
        .unwrap();
    let publish =
        |token: String, replace_ids: Vec<Uuid>, exclude_ids: Vec<Uuid>| PublishBulkShiftRequest {
            batch: batch.clone(),
            token,
            replace_ids,
            exclude_ids,
        };
    let invalid_actor = shifts::publish_bulk(
        &pool,
        company_id,
        &publish(preview.token.clone(), vec![], vec![]),
        Uuid::new_v4(),
        None,
    )
    .await;
    assert!(invalid_actor.is_err());
    for id in [first, second] {
        assert!(
            shifts::get_employee_shifts(&pool, company_id, id)
                .await
                .unwrap()
                .versions
                .is_empty()
        );
    }

    let single = BulkShiftRequest {
        employee_ids: vec![second],
        ..batch.clone()
    };
    let single_preview = shifts::preview_bulk(&pool, company_id, &single)
        .await
        .unwrap();
    shifts::publish_bulk(
        &pool,
        company_id,
        &PublishBulkShiftRequest {
            batch: single,
            token: single_preview.token,
            replace_ids: vec![],
            exclude_ids: vec![],
        },
        actor,
        None,
    )
    .await
    .unwrap();
    let different = shifts::create_template(
        &pool,
        company_id,
        &ShiftTemplateRequest {
            is_open: false,
            name: "Early".into(),
            start_time: "07:00".into(),
            end_time: "15:00".into(),
            grace_minutes: Some(10),
            unpaid_break_minutes: None,
        },
        actor,
        None,
    )
    .await
    .unwrap();
    assert!(matches!(
        shifts::publish_bulk(
            &pool,
            company_id,
            &publish(preview.token, vec![], vec![]),
            actor,
            None,
        )
        .await,
        Err(AppError::Conflict(_))
    ));
    let batch = BulkShiftRequest {
        template_id: different.id,
        ..batch
    };
    let preview = shifts::preview_bulk(&pool, company_id, &batch)
        .await
        .unwrap();
    let publish = |replace_ids, exclude_ids| PublishBulkShiftRequest {
        batch: batch.clone(),
        token: preview.token.clone(),
        replace_ids,
        exclude_ids,
    };
    assert!(
        preview
            .employees
            .iter()
            .any(|row| row.employee_id == second && row.replaces_existing)
    );
    assert!(matches!(
        shifts::publish_bulk(&pool, company_id, &publish(vec![], vec![]), actor, None,).await,
        Err(AppError::Conflict(_))
    ));
    assert!(
        shifts::get_employee_shifts(&pool, company_id, first)
            .await
            .unwrap()
            .versions
            .is_empty()
    );
    assert_eq!(
        shifts::publish_bulk(
            &pool,
            company_id,
            &publish(vec![], vec![second]),
            actor,
            None,
        )
        .await
        .unwrap()
        .published,
        1
    );
    let detail = shifts::get_employee_shifts(&pool, company_id, first)
        .await
        .unwrap();
    assert_eq!(
        detail.versions[0].days[1].shift_template_id,
        Some(different.id)
    );
    assert_eq!(
        detail.versions[0].days[6].mode,
        crate::models::shift::ShiftDayMode::Default
    );
}

#[tokio::test]
async fn date_assignment_overrides_a_day_off_and_leaves_the_following_week_intact() {
    use crate::repositories::{employee_work_schedules, reads::shifts, shift_off_days};
    use crate::services::{
        shift_rules::{DayPlan, ShiftTiming},
        shift_schedule_service,
    };
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company, employee) = seed_company_and_employee(&pool).await;
    let actor = seed_user(&pool, company, "admin").await;
    let wed = d(2026, 6, 3);
    insert_shift_row(
        &pool, company, employee, 3, wed, true, true, "00:00", "00:00",
    )
    .await;
    shift_off_days::insert_many(&pool, company, &[employee], wed, actor)
        .await
        .unwrap();
    let night = employee_work_schedules::NewScheduleRow {
        day_of_week: 3,
        is_active: true,
        is_day_off: false,
        is_open: false,
        start_time: crate::core::datetime::hms(22, 0, 0).unwrap(),
        end_time: crate::core::datetime::hms(6, 0, 0).unwrap(),
        grace_minutes: 5,
        shift_template_id: None,
    };
    let mut tx = pool.begin().await.unwrap();
    employee_work_schedules::upsert_date(&mut tx, company, employee, wed, actor, &night)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let plans = shift_schedule_service::resolve_day_plans(
        &pool,
        employee,
        company,
        &[wed, wed + Duration::weeks(1)],
    )
    .await
    .unwrap();
    assert_eq!(
        plans,
        vec![
            DayPlan::Work(ShiftTiming::new(night.start_time, night.end_time, 5)),
            DayPlan::Off
        ]
    );
    let rows = shifts::overview_for_date(&pool, company, wed, true)
        .await
        .unwrap();
    let row = rows.iter().find(|e| e.employee_id == employee).unwrap();
    assert!(row.has_date_override && !row.off_once);
    assert_eq!(row.row_start_time, Some(night.start_time));
    let tz = "Asia/Kuala_Lumpur";
    assert!(
        crate::repositories::attendance_records::mark_absent_returning(
            &pool,
            tz,
            wed,
            Some(company)
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        crate::repositories::attendance_records::mark_absent_late_shift_returning(
            &pool,
            tz,
            wed,
            Some(company)
        )
        .await
        .unwrap(),
        vec![(company, employee)]
    );
}

#[tokio::test]
async fn roster_import_publishes_settings_and_applies_only_the_selected_scope() {
    use crate::models::shift::{
        PublishRosterImport, RosterImportBatch, RosterImportRow, RosterScope, RosterSetting,
        ShiftDayMode,
    };
    use crate::services::shift_schedule_service::{self as shifts, import};
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company, employee) = seed_company_and_employee(&pool).await;
    let actor = seed_user(&pool, company, "admin").await;
    let (today, _) = local_now(&pool, KL).await;
    let monday = today + Duration::days(7 - i64::from(today.weekday().number_days_from_monday()));
    let number: String = sqlx::query_scalar("SELECT employee_number FROM employees WHERE id=$1")
        .bind(employee)
        .fetch_one(&pool)
        .await
        .unwrap();
    let settings = vec![
        RosterSetting {
            row: 5,
            template_id: None,
            name: "Night".into(),
            mode: "work".into(),
            start_time: Some("22:00".into()),
            end_time: Some("07:00".into()),
            grace_minutes: Some(10),
        },
        RosterSetting {
            row: 6,
            template_id: None,
            name: "Flexible hours".into(),
            mode: "open".into(),
            start_time: None,
            end_time: None,
            grace_minutes: None,
        },
    ];
    let row = || RosterImportRow {
        row: 2,
        employee_number: number.clone(),
        weekdays: ["Night", "Flexible hours", "Off", "", "", "", ""].map(str::to_owned),
    };
    let batch = RosterImportBatch {
        effective_from: monday,
        scope: RosterScope::WeekOnly,
        rows: vec![row()],
        settings,
        duty_roster: None,
    };
    let preview = import::preview_import(
        &pool,
        company,
        batch,
        crate::services::shift_schedule_service::company_today(&pool, company)
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(preview.setting_changes.len(), 2);
    assert!(
        shifts::list_templates(&pool, company)
            .await
            .unwrap()
            .is_empty()
    );
    let request = PublishRosterImport {
        batch: preview.batch,
        token: preview.preview.token,
        replace_ids: vec![],
        exclude_ids: vec![],
    };
    assert!(
        import::publish_import(&pool, company, &request, Uuid::nil(), None)
            .await
            .is_err()
    );
    assert!(
        shifts::list_templates(&pool, company)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        import::publish_import(&pool, company, &request, actor, None)
            .await
            .unwrap()
            .published,
        1
    );
    for (days, mode) in [
        (0, ShiftDayMode::Work),
        (1, ShiftDayMode::Open),
        (2, ShiftDayMode::Off),
        (7, ShiftDayMode::Default),
    ] {
        let overview = shifts::overview(&pool, company, Some(monday + Duration::days(days)), true)
            .await
            .unwrap();
        let person = &overview.employees[0];
        assert_eq!(person.mode, mode);
        if days == 0 {
            assert_eq!(person.grace_minutes, Some(10));
        }
        if days == 1 {
            assert_eq!(person.template_name.as_deref(), Some("Flexible hours"));
        }
    }
    let batch = RosterImportBatch {
        scope: RosterScope::RepeatWeekly,
        effective_from: monday + Duration::days(3),
        settings: vec![],
        rows: vec![row()],
        duty_roster: None,
    };
    let preview = import::preview_import(
        &pool,
        company,
        batch,
        crate::services::shift_schedule_service::company_today(&pool, company)
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let request = PublishRosterImport {
        batch: preview.batch,
        token: preview.preview.token,
        replace_ids: vec![],
        exclude_ids: vec![],
    };
    import::publish_import(&pool, company, &request, actor, None)
        .await
        .unwrap();
    let following = shifts::overview(&pool, company, Some(monday + Duration::weeks(1)), true)
        .await
        .unwrap();
    assert_eq!(
        following.employees[0].template_name.as_deref(),
        Some("Night")
    );
}

#[tokio::test]
async fn close_for_company_respects_shift_end_buffer_and_protects_long_active_shifts() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_elapsed) = seed_company_and_employee(&pool).await;
    let emp_in_buffer = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_long_active = seed_employee(&pool, company_id, None, 300_000).await;
    let emp_unscheduled = seed_employee(&pool, company_id, None, 300_000).await;

    let seed_rel_shift = |emp: Uuid, start_offset_hours: i32, end_offset_hours: i32| {
        let pool = pool.clone();
        async move {
            let epoch = d(1970, 1, 1);
            for dow in 0..7i16 {
                sqlx::query(
                    r#"INSERT INTO employee_work_schedules
                       (employee_id, company_id, day_of_week, effective_from, is_active, is_day_off,
                        start_time, end_time, grace_minutes)
                       VALUES (
                           $1, $2, $3, $4, TRUE, FALSE,
                           ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') + make_interval(hours => $5))::time,
                           ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') + make_interval(hours => $6))::time,
                           15
                       )"#,
                )
                .bind(emp)
                .bind(company_id)
                .bind(dow)
                .bind(epoch)
                .bind(start_offset_hours)
                .bind(end_offset_hours)
                .execute(&pool)
                .await
                .expect("insert relative personal shift");
            }
        }
    };

    // Ended 5h ago (> 4h buffer), checked in 14h ago (< 16h) -> closes promptly.
    seed_rel_shift(emp_elapsed, -14, -5).await;
    let id_elapsed = insert_open_record(&pool, company_id, emp_elapsed, 14).await;

    // Ended 2h ago (< 4h buffer), checked in 12h ago -> stays open.
    seed_rel_shift(emp_in_buffer, -12, -2).await;
    let id_in_buffer = insert_open_record(&pool, company_id, emp_in_buffer, 12).await;

    // 19h scheduled shift still active (ends in 2h), checked in 17h ago (> 16h) -> stays open.
    seed_rel_shift(emp_long_active, -17, 2).await;
    let id_long_active = insert_open_record(&pool, company_id, emp_long_active, 17).await;

    // Unscheduled session open for 17h (> 16h) -> closes.
    let id_unscheduled = insert_open_record(&pool, company_id, emp_unscheduled, 17).await;

    let mut closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("closer succeeds");
    closed.sort();
    let mut expected = vec![id_elapsed, id_unscheduled];
    expected.sort();
    assert_eq!(closed, expected);

    let still_open = |id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, bool>(
                "SELECT check_out_at IS NULL FROM attendance_records WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .expect("query open state")
        }
    };
    assert!(!still_open(id_elapsed).await);
    assert!(!still_open(id_unscheduled).await);
    assert!(
        still_open(id_in_buffer).await,
        "shift within 4h end buffer stays open"
    );
    assert!(
        still_open(id_long_active).await,
        "active >16h shift stays open before end+buffer"
    );
}

#[tokio::test]
async fn checkin_qr_and_kiosk_auto_close_prior_day_stale_session_with_audit() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_qr, user_qr) = {
        let company_id = seed_company(&pool).await;
        let (emp, user) = seed_employee_with_user(&pool, company_id).await;
        (company_id, emp, user)
    };
    let (emp_kiosk, user_kiosk) = seed_employee_with_user(&pool, company_id).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;

    let insert_prior_day_stale = |emp: Uuid| {
        let pool = pool.clone();
        async move {
            let stale_id: Uuid = sqlx::query_scalar(
                r#"INSERT INTO attendance_records
                   (company_id, employee_id, check_in_at, method, status)
                   VALUES (
                       $1, $2,
                       LEAST(
                           NOW() - INTERVAL '17 hours',
                           (date_trunc('day', NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') AT TIME ZONE 'Asia/Kuala_Lumpur') - INTERVAL '1 hour'
                       ),
                       'qr_code', 'present'
                   )
                   RETURNING id"#,
            )
            .bind(company_id)
            .bind(emp)
            .fetch_one(&pool)
            .await
            .expect("insert prior day stale check-in");

            // Open break whose started_at is after check_in_at -> becomes synthetic check-out.
            sqlx::query(
                r#"INSERT INTO attendance_breaks
                   (company_id, attendance_record_id, employee_id, break_type, started_at)
                   VALUES (
                       $1, $2, $3, 'lunch',
                       (SELECT check_in_at + INTERVAL '30 minutes' FROM attendance_records WHERE id = $2)
                   )"#,
            )
            .bind(company_id)
            .bind(stale_id)
            .bind(emp)
            .execute(&pool)
            .await
            .expect("insert open break");
            stale_id
        }
    };

    // 1. Live QR check-in closes prior-day stale session atomically and creates today's session.
    let stale_qr_id = insert_prior_day_stale(emp_qr).await;
    let qr = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("generate qr");
    let new_qr_rec = attendance_service::check_in_qr_with_context(
        &pool,
        emp_qr,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_qr),
            ..Default::default()
        },
    )
    .await
    .expect("today QR check-in unblocked after auto-closing prior-day session");
    assert!(new_qr_rec.check_out_at.is_none());

    let (_, _, hours, ot, auto_closed, flags): ClosedRow = sqlx::query_as(
        "SELECT check_in_at, check_out_at, hours_worked, overtime_hours, auto_closed_at, anomaly_flags
         FROM attendance_records WHERE id = $1",
    )
    .bind(stale_qr_id)
    .fetch_one(&pool)
    .await
    .expect("load closed row");
    assert_eq!(hours, Some(Decimal::ZERO));
    assert_eq!(ot, Some(Decimal::ZERO));
    assert!(auto_closed.is_some());
    assert!(flags.iter().any(|f| f == "auto_closed"));

    let closed_break: bool = sqlx::query_scalar(
        "SELECT ended_at = started_at FROM attendance_breaks WHERE attendance_record_id = $1",
    )
    .bind(stale_qr_id)
    .fetch_one(&pool)
    .await
    .expect("open break closed at start");
    assert!(closed_break);

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE entity_id = $1 AND action = 'auto_close'",
    )
    .bind(stale_qr_id)
    .fetch_one(&pool)
    .await
    .expect("auto_close audit row");
    assert_eq!(audit_count, 1);

    // 2. Kiosk camera check-in also auto-closes prior-day stale session atomically.
    let stale_kiosk_id = insert_prior_day_stale(emp_kiosk).await;
    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: Some("none".into()),
            device_auto_approve_first: None,
            photo_mode: Some("required".into()),
            photo_retention_days: Some(7),
            allow_split_shifts: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("enable kiosk photo check-in");
    let (_cred, kiosk_secret) = attendance_service::create_kiosk_credential(
        &pool,
        company_id,
        "Front Kiosk",
        admin_id,
        None,
    )
    .await
    .expect("create kiosk credential");
    let pass = attendance_service::create_personal_qr_token(
        &pool,
        company_id,
        emp_kiosk,
        user_kiosk,
        &CreatePersonalQrRequest {
            action: Some("check_in".into()),
            device_proof: None,
        },
        &CheckInContext {
            user_id: Some(user_kiosk),
            ..Default::default()
        },
    )
    .await
    .expect("personal check-in QR");
    let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let kiosk_resp = attendance_service::kiosk_camera_check_in(
        &pool,
        &kiosk_secret,
        &KioskCheckInRequest {
            personal_token: pass.qr_payload,
            photo_base64: Some(tiny_png.into()),
        },
        None,
        None,
    )
    .await
    .expect("kiosk camera check-in auto-closes prior-day session");
    assert_eq!(kiosk_resp.action, "check_in");

    let kiosk_stale_closed: bool = sqlx::query_scalar(
        "SELECT auto_closed_at IS NOT NULL AND check_out_at IS NOT NULL FROM attendance_records WHERE id = $1",
    )
    .bind(stale_kiosk_id)
    .fetch_one(&pool)
    .await
    .expect("kiosk stale session auto-closed");
    assert!(kiosk_stale_closed);
}

#[tokio::test]
async fn same_day_open_session_is_not_auto_closed_on_checkin() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (emp_id, user_id) = seed_employee_with_user(&pool, company_id).await;

    let same_day_id: Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, method, status)
           VALUES (
               $1, $2,
               GREATEST(
                   NOW() - INTERVAL '30 minutes',
                   date_trunc('day', NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') AT TIME ZONE 'Asia/Kuala_Lumpur'
               ),
               'qr_code', 'present'
           )
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(emp_id)
    .fetch_one(&pool)
    .await
    .expect("insert same-day open record");

    let mut conn = pool.acquire().await.expect("acquire");
    let candidate = attendance_records::find_stale_open_for_employee_checkin(
        &mut conn, company_id, emp_id, KL, 16, 4, 12,
    )
    .await
    .expect("query candidate");
    assert_eq!(
        candidate, None,
        "same-day session must never auto-close on check-in"
    );

    let qr = attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
        .await
        .expect("generate qr");
    let err = attendance_service::check_in_qr_with_context(
        &pool,
        emp_id,
        company_id,
        &qr.token,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
    .expect_err("duplicate same-day check-in rejected");
    assert!(matches!(err, AppError::BadRequest(_)));

    let still_open: bool = sqlx::query_scalar(
        "SELECT check_out_at IS NULL AND auto_closed_at IS NULL FROM attendance_records WHERE id = $1",
    )
    .bind(same_day_id)
    .fetch_one(&pool)
    .await
    .expect("read same-day record");
    assert!(still_open);
}

#[tokio::test]
async fn payroll_locked_stale_sessions_skip_auto_close_and_return_24h_admin_message() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (emp_checkin_locked, user_a) = seed_employee_with_user(&pool, company_id).await;
    let (emp_break_locked, user_b) = seed_employee_with_user(&pool, company_id).await;

    let (today_kl, _) = local_now(&pool, KL).await;
    let day_minus_2 = today_kl - Duration::days(2);
    let day_minus_1 = today_kl - Duration::days(1);

    // 1. Payroll run covers check-in day (day_minus_2).
    let id_a = insert_open_record(&pool, company_id, emp_checkin_locked, 30).await;
    seed_payroll_run_covering(
        &pool,
        company_id,
        emp_checkin_locked,
        today_kl - Duration::days(5),
        today_kl - Duration::days(1),
        "processed",
    )
    .await;

    // 2. Check-in is on day_minus_2 (23:00 MYT, ~38h ago), but completed break ended on day_minus_1 (02:00 MYT)
    // and payroll lock starts on day_minus_1 (leaving day_minus_2 outside period_start).
    let id_b: Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, method, status)
           VALUES ($1, $2, ($3::date + TIME '23:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur', 'qr_code', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(emp_break_locked)
    .bind(day_minus_2)
    .fetch_one(&pool)
    .await
    .expect("insert day_minus_2 check-in");
    sqlx::query(
        r#"INSERT INTO attendance_breaks
           (company_id, attendance_record_id, employee_id, break_type, started_at, ended_at)
           VALUES (
               $1, $2, $3, 'rest',
               ($4::date + TIME '01:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
               ($4::date + TIME '02:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur'
           )"#,
    )
    .bind(company_id)
    .bind(id_b)
    .bind(emp_break_locked)
    .bind(day_minus_1)
    .execute(&pool)
    .await
    .expect("insert next-day break");
    seed_payroll_run_covering(
        &pool,
        company_id,
        emp_break_locked,
        day_minus_1,
        today_kl,
        "processed",
    )
    .await;

    let closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("closer succeeds");
    assert!(
        closed.is_empty(),
        "neither payroll-locked session may be auto-closed"
    );

    for (emp_id, user_id, rec_id) in [
        (emp_checkin_locked, user_a, id_a),
        (emp_break_locked, user_b, id_b),
    ] {
        let qr =
            attendance_service::generate_qr_token(&pool, company_id, "https://app.example", None)
                .await
                .expect("generate qr");
        let err = attendance_service::check_in_qr_with_context(
            &pool,
            emp_id,
            company_id,
            &qr.token,
            None,
            None,
            None,
            &CheckInContext {
                user_id: Some(user_id),
                ..Default::default()
            },
        )
        .await
        .expect_err("locked >24h session blocks check-in");
        let msg = format!("{err:?}");
        assert!(
            msg.contains("more than 24 hours old"),
            "expected >24h admin message, got: {msg}"
        );
        assert!(
            !msg.contains("Check out from that session"),
            "must not give impossible checkout guidance: {msg}"
        );

        let still_open: bool = sqlx::query_scalar(
            "SELECT check_out_at IS NULL AND auto_closed_at IS NULL FROM attendance_records WHERE id = $1",
        )
        .bind(rec_id)
        .fetch_one(&pool)
        .await
        .expect("record remains untouched");
        assert!(still_open);
    }
}

#[tokio::test]
async fn notes_only_update_on_auto_closed_record_preserves_zero_hours_while_real_checkout_recomputes()
 {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_id) = seed_company_and_employee(&pool).await;
    seed_default_schedule(&pool, company_id, KL).await;
    let hr = seed_user(&pool, company_id, "hr_manager").await;

    let rec_id = insert_open_record(&pool, company_id, emp_id, 25).await;
    sqlx::query(
        r#"INSERT INTO attendance_breaks
           (company_id, attendance_record_id, employee_id, break_type, started_at, ended_at)
           SELECT company_id, id, employee_id, 'lunch', check_in_at + INTERVAL '4 hours', check_in_at + INTERVAL '5 hours'
           FROM attendance_records WHERE id = $1"#,
    )
    .bind(rec_id)
    .execute(&pool)
    .await
    .expect("insert completed break");

    attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("auto-close record");

    let notes_edited = attendance_service::update_attendance_record(
        &pool,
        company_id,
        rec_id,
        &UpdateAttendanceRecordRequest {
            check_in_at: None,
            check_out_at: None,
            clear_check_out: None,
            status: None,
            notes: Some("Staff forgot to punch out".into()),
            clear_notes: None,
            reason: "Added supervisor note while awaiting check-out confirmation".into(),
        },
        hr,
        None,
    )
    .await
    .expect("notes-only update succeeds");
    assert!(notes_edited.auto_closed_at.is_some());
    assert_eq!(notes_edited.hours_worked, Some(Decimal::ZERO));
    assert_eq!(notes_edited.overtime_hours, Some(Decimal::ZERO));

    let fixed = attendance_service::update_attendance_record(
        &pool,
        company_id,
        rec_id,
        &UpdateAttendanceRecordRequest {
            check_in_at: None,
            check_out_at: Some(notes_edited.check_in_at + Duration::hours(9)),
            clear_check_out: None,
            status: None,
            notes: None,
            clear_notes: None,
            reason: "Confirmed actual departure time".into(),
        },
        hr,
        None,
    )
    .await
    .expect("real check_out_at resolves auto_closed");
    assert!(fixed.auto_closed_at.is_none());
    assert_eq!(fixed.hours_worked, Some(Decimal::new(800, 2)));
}

#[tokio::test]
async fn delayed_checkout_bound_to_old_record_does_not_close_new_session_and_today_matches_24h() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_id) = seed_company_and_employee(&pool).await;

    // 1. Open session at >24h: `get_today_checkin` excludes it, matching `check_out`.
    let old_stale_id = insert_open_record(&pool, company_id, emp_id, 25).await;
    let today_rec = attendance_service::get_today_checkin(&pool, emp_id, company_id)
        .await
        .expect("get_today_checkin succeeds");
    assert_eq!(
        today_rec.map(|r| r.id),
        None,
        "sessions >= 24h must not appear as active for checkout"
    );

    // Auto-close old_stale_id and open a new session Y today.
    let closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("auto close stale");
    assert_eq!(closed, vec![old_stale_id]);
    let new_open_id = insert_open_record(&pool, company_id, emp_id, 0).await;

    // Delayed repo check_out bound to expected_record_id = Some(old_stale_id) must match 0 rows
    // and leave Y completely open.
    let mut tx = pool.begin().await.expect("begin");
    let matched = attendance_records::check_out_with_context(
        &mut tx,
        &attendance_records::CheckOutUpdateParams {
            employee_id: emp_id,
            expected_record_id: Some(old_stale_id),
            latitude: None,
            longitude: None,
            company_id,
            tz: KL,
            outside_geofence: false,
            offsite_network: false,
            max_overtime_hours: Decimal::new(400, 2),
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
    .expect("conditional checkout query");
    assert!(
        matched.is_none(),
        "expected_record_id must reject closed old session"
    );
    tx.commit().await.expect("commit");

    let new_still_open: bool =
        sqlx::query_scalar("SELECT check_out_at IS NULL FROM attendance_records WHERE id = $1")
            .bind(new_open_id)
            .fetch_one(&pool)
            .await
            .expect("new session stays open");
    assert!(new_still_open);
}

#[tokio::test]
async fn close_for_company_prefers_early_arrival_next_shift_over_ended_prior_overnight_shift() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, emp_id) = seed_company_and_employee(&pool).await;

    // Anchor prev_end >4h ago and check_in = prev_end - 10m on the same local date
    // (guaranteed at every time of day), with yesterday's overnight shift ending at
    // prev_end and the next fixed shift starting 2h after check_in (within the 6h
    // early arrival window) and ending 10h after check_in (still active NOW).
    let (prev_date, prev_end_time, next_date, next_start_time, next_end_time, check_in_at): (
        Date,
        Time,
        Date,
        Time,
        Time,
        OffsetDateTime,
    ) = sqlx::query_as(
        r#"WITH anchor AS (
               SELECT CASE
                   WHEN ((NOW() - INTERVAL '5 hours') AT TIME ZONE 'Asia/Kuala_Lumpur')::time >= TIME '00:15'
                    AND ((NOW() - INTERVAL '5 hours') AT TIME ZONE 'Asia/Kuala_Lumpur')::time < TIME '23:55'
                       THEN NOW() - INTERVAL '5 hours'
                   ELSE NOW() - INTERVAL '4 hours 30 minutes'
               END AS prev_end
           ),
           pts AS (
               SELECT prev_end,
                      prev_end - INTERVAL '10 minutes' AS ci,
                      prev_end - INTERVAL '10 minutes' + INTERVAL '2 hours' AS ns,
                      prev_end - INTERVAL '10 minutes' + INTERVAL '10 hours' AS ne
               FROM anchor
           )
           SELECT
               ((ci AT TIME ZONE 'Asia/Kuala_Lumpur')::date - 1),
               (prev_end AT TIME ZONE 'Asia/Kuala_Lumpur')::time,
               (ns AT TIME ZONE 'Asia/Kuala_Lumpur')::date,
               (ns AT TIME ZONE 'Asia/Kuala_Lumpur')::time,
               (ne AT TIME ZONE 'Asia/Kuala_Lumpur')::time,
               ci
           FROM pts"#,
    )
    .fetch_one(&pool)
    .await
    .expect("compute anchored shift times");

    sqlx::query(
        r#"INSERT INTO employee_dated_shifts
           (company_id, employee_id, work_date, is_active, is_open, start_time, end_time, grace_minutes)
           VALUES
               ($1, $2, $3, TRUE, FALSE, TIME '23:59', $4, 15),
               ($1, $2, $5, TRUE, FALSE, $6, $7, 15)"#,
    )
    .bind(company_id)
    .bind(emp_id)
    .bind(prev_date)
    .bind(prev_end_time)
    .bind(next_date)
    .bind(next_start_time)
    .bind(next_end_time)
    .execute(&pool)
    .await
    .expect("insert back-to-back shifts");

    let rec_id: Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, method, status)
           VALUES ($1, $2, $3, 'qr_code', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(emp_id)
    .bind(check_in_at)
    .fetch_one(&pool)
    .await
    .expect("insert early-arrival check-in");

    let closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("closer succeeds");
    assert!(
        closed.is_empty(),
        "early arrival inside 6h window of active next shift must not be closed via yesterday's overnight shift"
    );

    let still_open: bool =
        sqlx::query_scalar("SELECT check_out_at IS NULL FROM attendance_records WHERE id = $1")
            .bind(rec_id)
            .fetch_one(&pool)
            .await
            .expect("read record");
    assert!(still_open);
}

#[tokio::test]
async fn auto_close_revalidates_payroll_lock_and_end_break_serializes() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (emp_id, _user_id) = seed_employee_with_user(&pool, company_id).await;
    let (today_kl, _) = local_now(&pool, KL).await;
    let day_minus_2 = today_kl - Duration::days(2);
    let day_minus_1 = today_kl - Duration::days(1);

    let rec_id: Uuid = sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, method, status)
           VALUES ($1, $2, ($3::date + TIME '23:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur', 'qr_code', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(emp_id)
    .bind(day_minus_2)
    .fetch_one(&pool)
    .await
    .expect("insert open record");

    // Start break safely using an explicit ended break on day_minus_1 + payroll lock on day_minus_1..=today_kl,
    // plus test live end_break serialization on a fresh in-window record.
    sqlx::query(
        r#"INSERT INTO attendance_breaks
           (company_id, attendance_record_id, employee_id, break_type, started_at, ended_at)
           VALUES (
               $1, $2, $3, 'lunch',
               ($4::date + TIME '01:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
               ($4::date + TIME '02:00')::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur'
           )"#,
    )
    .bind(company_id)
    .bind(rec_id)
    .bind(emp_id)
    .bind(day_minus_1)
    .execute(&pool)
    .await
    .expect("insert completed break");
    seed_payroll_run_covering(
        &pool,
        company_id,
        emp_id,
        day_minus_1,
        today_kl,
        "processed",
    )
    .await;

    // Even if auto_close_sessions is handed a candidate ID directly, its internal payroll-lock
    // revalidation must refuse to close the locked row.
    let mut tx = pool.begin().await.expect("begin");
    let closed = attendance_records::auto_close_sessions(&mut tx, company_id, &[rec_id], KL)
        .await
        .expect("revalidation runs");
    assert!(closed.is_empty());
    tx.commit().await.expect("commit");

    // Verify end_break canonical locking works cleanly on an in-window active break.
    let emp_live = seed_employee(&pool, company_id, None, 300_000).await;
    insert_open_record(&pool, company_id, emp_live, 2).await;
    crate::services::attendance_break_service::start_break(
        &pool,
        company_id,
        emp_live,
        crate::models::attendance::StartBreakRequest {
            break_type: Some("rest".into()),
            notes: None,
        },
    )
    .await
    .expect("start break");
    let ended = crate::services::attendance_break_service::end_break(&pool, company_id, emp_live)
        .await
        .expect("end break succeeds under canonical locks");
    assert!(ended.ended_at.is_some());
}

#[tokio::test]
async fn delayed_checkout_intent_and_old_kiosk_checkout_qr_reject_replacement_session() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (emp_id, user_id) = seed_employee_with_user(&pool, company_id).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;

    // Enable optional split shifts or leave off? With two different days or closing prior session X
    // and checking into session Y:
    let old_id = insert_open_record(&pool, company_id, emp_id, 2).await;
    let (_cred, kiosk_secret) = attendance_service::create_kiosk_credential(
        &pool,
        company_id,
        "Checkout Scanner",
        admin_id,
        None,
    )
    .await
    .expect("kiosk credential");
    let old_pass = attendance_service::create_personal_qr_token(
        &pool,
        company_id,
        emp_id,
        user_id,
        &CreatePersonalQrRequest {
            action: Some("check_out".into()),
            device_proof: None,
        },
        &CheckInContext {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
    .expect("personal checkout QR issued for old_id");

    // End old_id so a replacement session new_id can start strictly after old_pass.created_at.
    attendance_service::check_out(&pool, emp_id, company_id, None, None, None)
        .await
        .expect("close old_id");
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    let new_id = insert_open_record(&pool, company_id, emp_id, 0).await;

    // 1. Web/API check-out carrying expected_record_id = Some(old_id) gets 409 Conflict
    // and leaves new_id untouched.
    let err = attendance_service::check_out_with_context(
        &pool,
        emp_id,
        company_id,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_id),
            expected_record_id: Some(old_id),
            ..Default::default()
        },
    )
    .await
    .expect_err("stale expected_record_id must conflict instead of closing replacement session");
    assert!(matches!(err, AppError::Conflict(_)), "got {err:?}");

    // 2. Old personal checkout QR pass minted before new_id checked in also returns 409 Conflict
    // and leaves new_id open.
    let kiosk_err = attendance_service::kiosk_camera_check_in(
        &pool,
        &kiosk_secret,
        &KioskCheckInRequest {
            personal_token: old_pass.qr_payload,
            photo_base64: None,
        },
        None,
        None,
    )
    .await
    .expect_err("old personal checkout QR must not close replacement session");
    assert!(
        matches!(kiosk_err, AppError::Conflict(_)),
        "got {kiosk_err:?}"
    );

    let new_still_open: bool =
        sqlx::query_scalar("SELECT check_out_at IS NULL FROM attendance_records WHERE id = $1")
            .bind(new_id)
            .fetch_one(&pool)
            .await
            .expect("replacement session remains open");
    assert!(new_still_open);
}

// ─── Unscheduled (company-default fallback) auto-close safeguard ───

/// Company default schedule whose start/end are the given number of hours
/// before the current local time, with every weekday configured as a working
/// day so the default applies on weekends too.
async fn seed_relative_default_schedule(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    start_mins_ago: i32,
    end_mins_ago: i32,
) {
    sqlx::query(
        r#"INSERT INTO company_work_schedules
           (company_id, name, timezone, is_default, start_time, end_time, grace_minutes)
           VALUES (
               $1, 'Default', 'Asia/Kuala_Lumpur', TRUE,
               ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') - make_interval(mins => $2))::time,
               ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') - make_interval(mins => $3))::time,
               0
           )"#,
    )
    .bind(company_id)
    .bind(start_mins_ago)
    .bind(end_mins_ago)
    .execute(pool)
    .await
    .expect("insert relative default schedule");
    for dow in 0..7i16 {
        sqlx::query(
            "INSERT INTO working_day_config (company_id, day_of_week, is_working_day)
             VALUES ($1, $2, TRUE)",
        )
        .bind(company_id)
        .bind(dow)
        .execute(pool)
        .await
        .expect("insert working day config");
    }
}

/// Give emp the same shift times as the relative company default, either
/// as a recurring weekly schedule or as dated roster entries around today.
async fn seed_relative_personal_shift(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    emp: Uuid,
    start_mins_ago: i32,
    end_mins_ago: i32,
    dated: bool,
) {
    if dated {
        sqlx::query(
            r#"INSERT INTO employee_dated_shifts
               (company_id, employee_id, work_date, is_active, is_open, start_time, end_time, grace_minutes)
               SELECT $1, $2, (NOW() AT TIME ZONE 'Asia/Kuala_Lumpur')::date + v.k, TRUE, FALSE,
                      ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') - make_interval(mins => $3))::time,
                      ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') - make_interval(mins => $4))::time,
                      0
               FROM (VALUES (-2), (-1), (0), (1)) v(k)"#,
        )
        .bind(company_id)
        .bind(emp)
        .bind(start_mins_ago)
        .bind(end_mins_ago)
        .execute(pool)
        .await
        .expect("insert dated personal shifts");
    } else {
        sqlx::query(
            r#"INSERT INTO employee_work_schedules
               (employee_id, company_id, day_of_week, effective_from, is_active, is_day_off,
                start_time, end_time, grace_minutes)
               SELECT $1, $2, v.dow, DATE '1970-01-01', TRUE, FALSE,
                      ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') - make_interval(mins => $3))::time,
                      ((NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') - make_interval(mins => $4))::time,
                      0
               FROM generate_series(0, 6) AS v(dow)"#,
        )
        .bind(emp)
        .bind(company_id)
        .bind(start_mins_ago)
        .bind(end_mins_ago)
        .execute(pool)
        .await
        .expect("insert recurring personal shift");
    }
}

async fn insert_open_minutes_ago(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    emp: Uuid,
    minutes_ago: i32,
) -> Uuid {
    sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, method, status)
           VALUES ($1, $2, NOW() - make_interval(mins => $3), 'qr_code', 'present')
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(emp)
    .bind(minutes_ago)
    .fetch_one(pool)
    .await
    .expect("insert open session")
}

async fn record_is_open(pool: &sqlx::PgPool, id: Uuid) -> bool {
    sqlx::query_scalar("SELECT check_out_at IS NULL FROM attendance_records WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("read open state")
}

/// Salim Inn case: no personal shifts, company default 09:00-18:00 seen from
/// the 22:15 run (default ended 4h15m ago). An afternoon-shift employee who
/// clocked in at 14:30 (~7h45m ago) must stay open; the same employee is
/// closed once the session has been open >= 12h (03:15 next day). An
/// unscheduled employee who clocked in at 09:00 (~13h15m ago) is still closed.
#[tokio::test]
async fn auto_close_keeps_unscheduled_afternoon_session_until_minimum_open_duration() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, afternoon_emp) = seed_company_and_employee(&pool).await;
    let morning_emp = seed_employee(&pool, company_id, None, 300_000).await;
    let long_emp = seed_employee(&pool, company_id, None, 300_000).await;
    // Default shift: started 13h15m ago, ended 4h15m ago (end + 4h buffer = 15m ago).
    seed_relative_default_schedule(&pool, company_id, 13 * 60 + 15, 4 * 60 + 15).await;

    let afternoon = insert_open_minutes_ago(&pool, company_id, afternoon_emp, 7 * 60 + 45).await;
    let morning = insert_open_minutes_ago(&pool, company_id, morning_emp, 13 * 60 + 15).await;
    let long_open = insert_open_minutes_ago(&pool, company_id, long_emp, 12 * 60 + 45).await;

    let mut closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("closer succeeds");
    closed.sort();
    let mut expected = vec![morning, long_open];
    expected.sort();
    assert_eq!(
        closed, expected,
        "only unscheduled sessions open >= 12h close after default end + 4h"
    );
    assert!(
        record_is_open(&pool, afternoon).await,
        "unscheduled afternoon session (~7h45m open) must not be auto-closed"
    );
    assert!(!record_is_open(&pool, morning).await);
    assert!(!record_is_open(&pool, long_open).await);
}

/// Employees with an assigned personal shift (recurring weekly schedule or
/// dated roster) keep the existing rule: closed once shift end + 4h passed,
/// even when the session has been open less than 12h.
#[tokio::test]
async fn auto_close_still_closes_assigned_shift_four_hours_after_shift_end() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, recurring_emp) = seed_company_and_employee(&pool).await;
    let dated_emp = seed_employee(&pool, company_id, None, 300_000).await;
    let unscheduled_emp = seed_employee(&pool, company_id, None, 300_000).await;
    seed_relative_default_schedule(&pool, company_id, 13 * 60 + 15, 4 * 60 + 15).await;
    seed_relative_personal_shift(
        &pool,
        company_id,
        recurring_emp,
        13 * 60 + 15,
        4 * 60 + 15,
        false,
    )
    .await;
    seed_relative_personal_shift(
        &pool,
        company_id,
        dated_emp,
        13 * 60 + 15,
        4 * 60 + 15,
        true,
    )
    .await;

    let recurring = insert_open_minutes_ago(&pool, company_id, recurring_emp, 7 * 60 + 45).await;
    let dated = insert_open_minutes_ago(&pool, company_id, dated_emp, 7 * 60 + 45).await;
    let unscheduled =
        insert_open_minutes_ago(&pool, company_id, unscheduled_emp, 7 * 60 + 45).await;

    let mut closed = attendance_service::close_for_company(&pool, company_id, KL)
        .await
        .expect("closer succeeds");
    closed.sort();
    let mut expected = vec![recurring, dated];
    expected.sort();
    assert_eq!(closed, expected);
    assert!(record_is_open(&pool, unscheduled).await);
}

/// The live check-in path (find_stale_open_for_employee_checkin) applies the
/// same unscheduled safeguard as the hourly closer. The prior-day session is
/// checked in at 7h45m ago when that is already a prior local day, otherwise at
/// 23:30 yesterday; the expectation follows from its actual open duration.
#[tokio::test]
async fn checkin_stale_lookup_applies_unscheduled_minimum_open_duration() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, unscheduled_emp) = seed_company_and_employee(&pool).await;
    let assigned_emp = seed_employee(&pool, company_id, None, 300_000).await;
    seed_relative_default_schedule(&pool, company_id, 13 * 60 + 15, 4 * 60 + 15).await;
    seed_relative_personal_shift(
        &pool,
        company_id,
        assigned_emp,
        13 * 60 + 15,
        4 * 60 + 15,
        false,
    )
    .await;

    let insert_prior_day = |emp: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (Uuid, bool)>(
                r#"INSERT INTO attendance_records
                   (company_id, employee_id, check_in_at, method, status)
                   VALUES (
                       $1, $2,
                       LEAST(
                           NOW() - INTERVAL '7 hours 45 minutes',
                           (date_trunc('day', NOW() AT TIME ZONE 'Asia/Kuala_Lumpur') AT TIME ZONE 'Asia/Kuala_Lumpur') - INTERVAL '30 minutes'
                       ),
                       'qr_code', 'present'
                   )
                   RETURNING id, check_in_at <= NOW() - INTERVAL '12 hours'"#,
            )
            .bind(company_id)
            .bind(emp)
            .fetch_one(&pool)
            .await
            .expect("insert prior-day open session")
        }
    };
    let (unscheduled, unscheduled_over_min) = insert_prior_day(unscheduled_emp).await;
    let (assigned, _) = insert_prior_day(assigned_emp).await;

    let mut conn = pool.acquire().await.expect("acquire");
    let candidate = attendance_records::find_stale_open_for_employee_checkin(
        &mut conn,
        company_id,
        unscheduled_emp,
        KL,
        16,
        4,
        12,
    )
    .await
    .expect("query unscheduled candidate");
    assert_eq!(
        candidate,
        unscheduled_over_min.then_some(unscheduled),
        "unscheduled prior-day session closes on check-in only once open >= 12h"
    );

    let candidate = attendance_records::find_stale_open_for_employee_checkin(
        &mut conn,
        company_id,
        assigned_emp,
        KL,
        16,
        4,
        12,
    )
    .await
    .expect("query assigned candidate");
    assert_eq!(
        candidate,
        Some(assigned),
        "assigned prior-day session still closes 4h after its shift end"
    );
}

#[tokio::test]
async fn duty_roster_import_matches_names_lists_skipped_and_remembers_choices() {
    use crate::models::shift::{DutyNameChoice, PublishRosterImport, RosterScope};
    use crate::services::shift_schedule_service::{self as shifts, import};
    use rust_xlsxwriter::Workbook;

    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company, first) = seed_company_and_employee(&pool).await;
    let actor = seed_user(&pool, company, "admin").await;
    let second = seed_employee(&pool, company, None, 500_000).await;
    let third = seed_employee(&pool, company, None, 500_000).await;
    for (id, number, name) in [
        (first, "EMP01", "Siow Sing Mee"),
        (second, "EMP08", "Marshal Morgan Anak Majang"),
        (third, "EMP03", "Roweslee Anak Ganja"),
    ] {
        sqlx::query("UPDATE employees SET employee_number = $2, full_name = $3 WHERE id = $1")
            .bind(id)
            .bind(number)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }
    let today = shifts::company_today(&pool, company).await.unwrap();
    let monday = today + Duration::days(7 - i64::from(today.weekday().number_days_from_monday()));
    let sunday = monday + Duration::days(6);
    let dmy = |d: Date| format!("{:02}.{:02}.{}", d.day(), u8::from(d.month()), d.year());
    let dm = |d: Date| format!("{:02}/{:02}", d.day(), u8::from(d.month()));
    let days = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name("Duty Roster").unwrap();
    sheet
        .write_string(
            0,
            0,
            format!("Duty Roster : {} - {}", dmy(monday), dmy(sunday)),
        )
        .unwrap();
    for (index, day) in days.iter().enumerate() {
        let date = monday + Duration::days(index as i64);
        let row = 1 + (index as u32 / 3) * 6;
        let col = (index as u16 % 3) * 3;
        sheet
            .write_string(row, col, format!("{} ( {} )", dm(date), day))
            .unwrap();
        for (offset, (name, shift)) in [
            ("Siow", "7am - 2.30pm (2.30-3)"),
            ("Morgn", "10.30pm- 6am"),
            ("Rowes", "OFF"),
            ("Nobody", "3pm - 10.30pm"),
        ]
        .iter()
        .enumerate()
        {
            sheet
                .write_string(row + 1 + offset as u32, col, *name)
                .unwrap();
            sheet
                .write_string(row + 1 + offset as u32, col + 1, *shift)
                .unwrap();
        }
    }
    let bytes = workbook.save_to_buffer().unwrap();
    let parse = |bytes: Vec<u8>| {
        import::parse_roster_workbook(&bytes, today, today, RosterScope::RepeatWeekly).unwrap()
    };

    let preview = import::preview_import(&pool, company, parse(bytes.clone()), today)
        .await
        .unwrap();
    assert_eq!(preview.batch.scope, RosterScope::WeekOnly);
    let review = preview.duty_roster.as_ref().expect("duty review");
    let status = |name: &str| {
        review
            .names
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.status.clone())
            .unwrap()
    };
    assert_eq!(status("Siow"), "matched");
    assert_eq!(status("Rowes"), "matched");
    assert_eq!(status("Morgn"), "unmatched");
    assert_eq!(status("Nobody"), "unmatched");
    assert_eq!(review.skipped.len(), 2, "unmatched names are listed");
    // Siow and Rowes each change all seven days.
    assert_eq!(preview.preview.employees.len(), 2);
    assert!(
        preview
            .preview
            .employees
            .iter()
            .all(|e| e.changes.len() == 7)
    );

    // The admin picks Morgan for "Morgn".
    let mut batch = parse(bytes.clone());
    batch.duty_roster.as_mut().unwrap().name_choices = vec![DutyNameChoice {
        name: "Morgn".into(),
        employee_id: second,
    }];
    let preview = import::preview_import(&pool, company, batch, today)
        .await
        .unwrap();
    let review = preview.duty_roster.as_ref().unwrap();
    assert_eq!(review.skipped.len(), 1);
    assert_eq!(review.skipped[0].name, "Nobody");
    assert_eq!(preview.preview.employees.len(), 3);
    let request = PublishRosterImport {
        batch: preview.batch,
        token: preview.preview.token,
        replace_ids: vec![],
        exclude_ids: vec![],
    };
    assert_eq!(
        import::publish_import(&pool, company, &request, actor, None)
            .await
            .unwrap()
            .published,
        3
    );
    let overview = shifts::overview(&pool, company, Some(monday + Duration::days(2)), true)
        .await
        .unwrap();
    let morgan = overview
        .employees
        .iter()
        .find(|e| e.employee_id == second)
        .unwrap();
    assert_eq!(
        morgan.start_time,
        Some(crate::core::datetime::hms(22, 30, 0).unwrap())
    );
    let rowes = overview
        .employees
        .iter()
        .find(|e| e.employee_id == third)
        .unwrap();
    assert_eq!(rowes.mode, crate::models::shift::ShiftDayMode::Off);

    // The choice is remembered as an alias for the next import.
    let preview = import::preview_import(&pool, company, parse(bytes), today)
        .await
        .unwrap();
    let review = preview.duty_roster.as_ref().unwrap();
    assert_eq!(
        review
            .names
            .iter()
            .find(|n| n.name == "Morgn")
            .unwrap()
            .status,
        "matched"
    );
    // The downloaded template marks company public holidays and uses short names.
    sqlx::query("INSERT INTO holidays (company_id, name, date, holiday_type) VALUES ($1, 'Test holiday', $2, 'public_holiday')")
        .bind(company)
        .bind(monday + Duration::days(4))
        .execute(&pool)
        .await
        .unwrap();
    let template = import::download_duty_roster_template(&pool, company, Some(monday))
        .await
        .unwrap();
    let mut workbook: calamine::Xlsx<_> =
        calamine::open_workbook_from_rs(std::io::Cursor::new(template)).unwrap();
    let range = calamine::Reader::worksheet_range(&mut workbook, "Duty Roster").unwrap();
    let values: Vec<String> = range
        .cells()
        .map(|(_, _, value)| value.to_string())
        .filter(|value| !value.is_empty())
        .collect();
    assert_eq!(values.iter().filter(|v| v.ends_with(") PH")).count(), 1);
    assert!(values.iter().any(|v| v == "Morgn"), "{values:?}");
    assert!(values.iter().any(|v| v == "Siow"), "{values:?}");
    assert!(values.iter().any(|v| v == "Roweslee"), "{values:?}");
}

// ─── Per-employee monthly attendance ───

#[tokio::test]
async fn monthly_view_lists_every_day_and_matches_summary_totals() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let d = |day: u8| crate::core::datetime::ymd(2026, 6, day.into()).unwrap();

    // 1 Jun: late, left early. 2 Jun: auto-closed. 3 Jun: auto-absent.
    for (day, start, end, status, hours, early, auto) in [
        (1u8, "09:30", "17:00", "late", "6.5", true, false),
        (2, "09:00", "09:00", "present", "0", false, true),
        (3, "00:00", "00:00", "absent", "0", false, false),
    ] {
        sqlx::query(
            r#"INSERT INTO attendance_records
               (company_id, employee_id, check_in_at, check_out_at, method, status,
                hours_worked, early_leave_minutes, auto_closed_at)
               VALUES ($1, $2, ($3::date + $4::time)::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                       ($3::date + $5::time)::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                       'manual', $6, $7::numeric, CASE WHEN $8 THEN 60 END,
                       CASE WHEN $9 THEN NOW() END)"#,
        )
        .bind(company_id)
        .bind(employee_id)
        .bind(d(day))
        .bind(start)
        .bind(end)
        .bind(status)
        .bind(hours)
        .bind(early)
        .bind(auto)
        .execute(&pool)
        .await
        .expect("insert attendance row");
    }
    // 4 Jun is a personal rest day.
    sqlx::query(
        "INSERT INTO employee_shift_off_days (company_id, employee_id, work_date) VALUES ($1, $2, $3)",
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(d(4))
    .execute(&pool)
    .await
    .expect("insert off day");

    let m = attendance_service::monthly_attendance(&pool, company_id, employee_id, Some("2026-06"))
        .await
        .expect("monthly view");
    assert_eq!(m.month, "2026-06");
    assert_eq!(
        m.days.len(),
        30,
        "one row per calendar day, including empty days"
    );
    assert_eq!(m.days[0].date, d(1));

    let day = |n: usize| &m.days[n - 1];
    assert!(day(1).statuses.iter().any(|s| s == "late"));
    assert!(day(1).statuses.iter().any(|s| s == "early_leave"));
    assert_eq!(day(1).check_in.as_deref(), Some("09:30"));
    assert_eq!(day(1).check_out.as_deref(), Some("17:00"));
    assert!(day(2).statuses.iter().any(|s| s == "auto_closed"));
    assert_eq!(day(3).statuses, vec!["absent".to_string()]);
    assert!(
        day(3).check_in.is_none(),
        "absent placeholders show no times"
    );
    assert!(day(4).statuses.iter().any(|s| s == "rest"));
    assert_eq!(day(4).shift_source, "rest");
    assert!(day(10).check_in.is_none());

    let summary = attendance_service::get_attendance_summary(
        &pool,
        company_id,
        &AttendanceSummaryQuery {
            date_from: d(1),
            date_to: d(30),
            employee_id: Some(employee_id),
            department: None,
        },
    )
    .await
    .expect("summary");
    let s = summary
        .iter()
        .find(|i| i.employee_id == employee_id)
        .expect("summary row");
    assert_eq!(m.totals.late_days, s.late_days);
    assert_eq!(m.totals.absent_days, s.absent_days);
    assert_eq!(m.totals.early_leave_days, s.early_leave_days);
    assert_eq!(m.totals.auto_closed_days, s.auto_closed_days);
    assert_eq!(m.totals.total_hours, s.total_hours);
    assert_eq!(m.totals.overtime_hours, s.overtime_hours);
    assert_eq!(
        m.totals.days_worked,
        s.present_days + s.late_days + s.half_days
    );
    assert_eq!(m.totals.late_days, 1);
    assert_eq!(m.totals.absent_days, 1);

    let (name, bytes) = attendance_service::monthly_attendance_xlsx(
        &pool,
        company_id,
        employee_id,
        Some("2026-06"),
    )
    .await
    .expect("xlsx");
    assert!(name.ends_with("-2026-06.xlsx"), "{name}");
    assert_eq!(&bytes[..2], b"PK");

    assert!(
        attendance_service::monthly_attendance(&pool, company_id, employee_id, Some("2026-13"))
            .await
            .is_err()
    );
    let other_company = seed_company(&pool).await;
    assert!(
        attendance_service::monthly_attendance(&pool, other_company, employee_id, Some("2026-06"))
            .await
            .is_err(),
        "another company cannot read this employee"
    );
}

// ─── Split shifts: first check-in of the shift day only ───

async fn split_test_tz(pool: &sqlx::PgPool) -> String {
    // Choose a canonical timezone in which it is currently midday, so the
    // earlier sessions below fall on the same local date whenever the test runs.
    let zones: Vec<String> = sqlx::query_scalar(
        r#"SELECT name FROM pg_timezone_names
           WHERE EXTRACT(HOUR FROM NOW() AT TIME ZONE name) BETWEEN 11 AND 14
           ORDER BY name"#,
    )
    .fetch_all(pool)
    .await
    .expect("timezones");
    zones
        .into_iter()
        .find(|z| crate::core::timezone::parse(z).is_some())
        .expect("a canonical midday timezone")
}

async fn split_test_setup(pool: &sqlx::PgPool, start: &str, end: &str, tz: &str) -> (Uuid, Uuid) {
    let (company_id, employee_id) = seed_company_and_employee(pool).await;
    sqlx::query(
        r#"INSERT INTO company_work_schedules
           (company_id, start_time, end_time, grace_minutes, timezone, is_default)
           VALUES ($1, $2::time, $3::time, 0, $4, TRUE)"#,
    )
    .bind(company_id)
    .bind(start)
    .bind(end)
    .bind(tz)
    .execute(pool)
    .await
    .expect("company schedule");
    seed_all_working_days(pool, company_id).await;
    sqlx::query("UPDATE companies SET allow_split_shifts = TRUE WHERE id = $1")
        .bind(company_id)
        .execute(pool)
        .await
        .expect("enable split shifts");
    (company_id, employee_id)
}

async fn split_insert(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    check_in: OffsetDateTime,
    check_out: Option<OffsetDateTime>,
    status: &str,
    hours: Option<&str>,
) -> Uuid {
    sqlx::query_scalar(
        r#"INSERT INTO attendance_records
           (company_id, employee_id, check_in_at, check_out_at, method, status, hours_worked)
           VALUES ($1, $2, $3, $4, 'manual', $5, $6::numeric)
           RETURNING id"#,
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(check_in)
    .bind(check_out)
    .bind(status)
    .bind(hours)
    .fetch_one(pool)
    .await
    .expect("insert split test record")
}

async fn split_early(pool: &sqlx::PgPool, id: Uuid) -> Option<i32> {
    sqlx::query_scalar("SELECT early_leave_minutes FROM attendance_records WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("early leave")
}

#[tokio::test]
async fn split_shift_return_is_present_and_clears_break_early_leave() {
    let _absent_guard = GLOBAL_ABSENT_TEST_LOCK.lock().await;
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let tz = split_test_tz(&pool).await;
    let (company_id, employee_id) = split_test_setup(&pool, "07:00", "22:00", &tz).await;
    let now: OffsetDateTime = sqlx::query_scalar("SELECT NOW()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let h = |hours: i64| now + Duration::hours(hours);

    // Yesterday's session and today's absence placeholder do not count.
    split_insert(
        &pool,
        company_id,
        employee_id,
        h(-24),
        Some(h(-23)),
        "present",
        Some("1"),
    )
    .await;
    let absent = split_insert(
        &pool,
        company_id,
        employee_id,
        h(-5),
        Some(h(-5)),
        "absent",
        None,
    )
    .await;
    assert_eq!(
        attendance_service::determine_checkin_status(&pool, employee_id, company_id, &tz)
            .await
            .unwrap(),
        "late",
        "first real check-in of the day is still late"
    );
    sqlx::query("DELETE FROM attendance_records WHERE id = $1")
        .bind(absent)
        .execute(&pool)
        .await
        .unwrap();

    // First session, followed by a clock-out for a break.
    let first = split_insert(&pool, company_id, employee_id, h(-4), None, "present", None).await;
    let out = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("clock out for break");
    assert_eq!(out.id, first);
    assert!(
        out.early_leave_minutes.is_some(),
        "without a return this is an early leave"
    );

    // Move the first session back to leave a gap before the return.
    sqlx::query("UPDATE attendance_records SET check_out_at = $2, hours_worked = 4 WHERE id = $1")
        .bind(first)
        .bind(h(-1))
        .execute(&pool)
        .await
        .unwrap();

    let second =
        attendance_service::check_in_face_id(&pool, employee_id, company_id, None, None, None)
            .await
            .expect("return from break");
    assert_eq!(second.status, "present");
    assert!(!second.anomaly_flags.iter().any(|f| f.contains("late")));
    assert_eq!(
        split_early(&pool, first).await,
        None,
        "break clock-out is not early leave"
    );

    // Correcting/refreshing the earlier session must not restore the flag.
    assert_eq!(
        attendance_records::refresh_early_leave(&pool, first, &tz)
            .await
            .unwrap(),
        None
    );

    // The last session still determines early leave.
    let final_out = attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("final clock out");
    assert!(final_out.early_leave_minutes.is_some());
    assert_eq!(split_early(&pool, first).await, None);

    sqlx::query("UPDATE attendance_records SET hours_worked = 2 WHERE id = $1")
        .bind(second.id)
        .execute(&pool)
        .await
        .unwrap();
    let tz_day: Date = sqlx::query_scalar("SELECT (NOW() AT TIME ZONE $1)::date")
        .bind(&tz)
        .fetch_one(&pool)
        .await
        .unwrap();
    let summary = crate::repositories::reads::attendance::summary(
        &pool,
        company_id,
        &tz,
        &AttendanceSummaryQuery {
            date_from: tz_day,
            date_to: tz_day,
            employee_id: Some(employee_id),
            department: None,
        },
    )
    .await
    .expect("summary");
    assert_eq!(summary[0].total_hours, Decimal::from(6));
    assert_eq!(summary[0].late_days, 0);
}

#[tokio::test]
async fn split_shift_keeps_first_session_late_and_other_employee_unaffected() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let tz = split_test_tz(&pool).await;
    let (company_id, employee_id) = split_test_setup(&pool, "07:00", "22:00", &tz).await;
    let other = seed_employee(&pool, company_id, None, 500_000).await;
    let now = OffsetDateTime::now_utc();
    let first = split_insert(
        &pool,
        company_id,
        employee_id,
        now - Duration::hours(3),
        Some(now - Duration::hours(1)),
        "late",
        Some("2"),
    )
    .await;

    let ret =
        attendance_service::check_in_face_id(&pool, employee_id, company_id, None, None, None)
            .await
            .unwrap();
    assert_eq!(ret.status, "present");
    let first_status: String =
        sqlx::query_scalar("SELECT status FROM attendance_records WHERE id = $1")
            .bind(first)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(first_status, "late");

    let other_in = attendance_service::check_in_face_id(&pool, other, company_id, None, None, None)
        .await
        .unwrap();
    assert_eq!(other_in.status, "late");
}

async fn split_at(pool: &sqlx::PgPool, local: &str) -> OffsetDateTime {
    sqlx::query_scalar("SELECT $1::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur'")
        .bind(local)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn split_shift_manual_sessions_and_overnight_work_date() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) =
        split_test_setup(&pool, "07:00", "15:00", "Asia/Kuala_Lumpur").await;
    let admin = seed_user(&pool, company_id, "admin").await;

    let add = |check_in: OffsetDateTime, check_out: OffsetDateTime| {
        let pool = pool.clone();
        async move {
            attendance_service::manual_attendance(
                &pool,
                company_id,
                ManualAttendanceRequest {
                    employee_id,
                    check_in_at: check_in,
                    check_out_at: Some(check_out),
                    status: None,
                    notes: None,
                },
                admin,
                None,
            )
            .await
            .expect("manual attendance")
        }
    };

    let first = add(
        split_at(&pool, "2026-06-08 07:00").await,
        split_at(&pool, "2026-06-08 12:00").await,
    )
    .await;
    assert_eq!(first.early_leave_minutes, Some(180));
    let second = add(
        split_at(&pool, "2026-06-08 13:00").await,
        split_at(&pool, "2026-06-08 15:00").await,
    )
    .await;
    assert_eq!(second.status, "present");
    assert_eq!(second.early_leave_minutes, None);
    assert_eq!(split_early(&pool, first.id).await, None);

    // A session on the next day does not clear the previous day's early leave.
    let alone = add(
        split_at(&pool, "2026-06-09 07:00").await,
        split_at(&pool, "2026-06-09 12:00").await,
    )
    .await;
    add(
        split_at(&pool, "2026-06-10 07:00").await,
        split_at(&pool, "2026-06-10 15:00").await,
    )
    .await;
    assert_eq!(split_early(&pool, alone.id).await, Some(180));

    // Overnight shift belongs to the day it starts.
    sqlx::query(
        "UPDATE company_work_schedules SET start_time = '22:00', end_time = '07:00' WHERE company_id = $1",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    let night_start = add(
        split_at(&pool, "2026-06-11 22:00").await,
        split_at(&pool, "2026-06-12 01:00").await,
    )
    .await;
    assert_eq!(night_start.early_leave_minutes, Some(360));
    let night_return = add(
        split_at(&pool, "2026-06-12 02:00").await,
        split_at(&pool, "2026-06-12 07:00").await,
    )
    .await;
    assert_eq!(night_return.early_leave_minutes, None);
    assert_eq!(split_early(&pool, night_start.id).await, None);

    let dates: Vec<String> = sqlx::query_scalar(
        r#"SELECT public.attendance_work_date($1, $2, v.ts::timestamp AT TIME ZONE 'Asia/Kuala_Lumpur',
                                              'Asia/Kuala_Lumpur')::text
           FROM (VALUES (1, '2026-06-11 22:00'),
                        (2, '2026-06-12 02:00'),
                        (3, '2026-06-12 07:00'),
                        (4, '2026-06-12 22:30')) AS v(n, ts)
           ORDER BY n"#,
    )
    .bind(employee_id)
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        dates,
        ["2026-06-11", "2026-06-11", "2026-06-12", "2026-06-12"]
    );
}
