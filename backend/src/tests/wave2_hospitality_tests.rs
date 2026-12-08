use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Date, Duration, Month, OffsetDateTime, UtcOffset, Weekday};
use totp_rs::{Algorithm, Builder, Secret};
use tower::ServiceExt;
use uuid::Uuid;

use crate::core::auth::create_token;
use crate::core::config::AppConfig;
use crate::core::error::AppError;
use crate::models::attendance::{
    AttendanceExportQuery, AttendanceListQuery, ManualAttendanceRequest,
    UpdateAttendanceSecuritySettingsRequest,
};
use crate::models::portal::{
    CreateLeaveRequest, CreateLeaveTypeRequest, LeaveTenureTier, LeaveType,
};
use crate::models::shift::{
    CopyWeekRequest, SaveEmployeeShiftsRequest, SetDatedShiftRequest, ShiftDayInput, ShiftDayMode,
    ShiftTemplateRequest,
};
use crate::models::upload::UploadAccess;
use crate::models::user::LoginRequest;
use crate::models::user_company::CreateUserRequest;
use crate::repositories::reads::payroll as payroll_reads;
use crate::repositories::{platform_settings, user_sessions, user_totp};
use crate::services::approval_service::{self, Reviewer};
use crate::services::{
    attendance_device_service, attendance_service, auth_service, leave_rules, leave_type_service,
    offboarding_service, portal_service, shift_schedule_service, totp_service, user_service,
};
use crate::tests::route_auth_tests::{JWT_SECRET, TOTP_ENCRYPTION_KEY, app_for};
use crate::tests::support::{seed_company, seed_company_and_employee, seed_user, skip_if_no_db};
use crate::tests::totp_route_tests::POLICY_SENSITIVE_LOGINS;

fn kl_dt(year: i32, month: Month, day: u8, hour: u8, minute: u8, second: u8) -> OffsetDateTime {
    Date::from_calendar_date(year, month, day)
        .unwrap()
        .with_hms(hour, minute, second)
        .unwrap()
        .assume_offset(UtcOffset::from_hms(8, 0, 0).unwrap())
}

fn test_config() -> AppConfig {
    AppConfig {
        database_url: String::new(),
        jwt_secret: JWT_SECRET.into(),
        totp_encryption_key: TOTP_ENCRYPTION_KEY.into(),
        jwt_expiry_hours: 1,
        server_host: "0.0.0.0".into(),
        server_port: 8080,
        frontend_url: "http://localhost:5173".into(),
        api_public_url: String::new(),
        google_client_id: None,
        google_client_secret: None,
        webauthn_rp_id: "localhost".into(),
        webauthn_rp_origin: "http://localhost:5173".into(),
        smtp_host: None,
        smtp_port: None,
        smtp_username: None,
        smtp_password: None,
        smtp_from_email: None,
        smtp_from_name: None,
        trust_proxy_headers: false,
        client_ip_header: None,
        turnstile_secret_key: None,
        allow_unconfigured_turnstile: false,
        turnstile_verify_url: "https://challenges.cloudflare.com/turnstile/v0/siteverify".into(),
        vapid_public_key: None,
        vapid_private_key: None,
        vapid_subject: None,
    }
}

fn access_for(company_id: Uuid, user_id: Uuid, employee_id: Option<Uuid>) -> UploadAccess {
    UploadAccess {
        company_id,
        user_id,
        employee_id,
        can_view_approvals: true,
        can_view_documents: true,
        can_view_confidential: false,
        can_view_attendance: true,
        hide_archived: true,
    }
}

async fn set_employee_email_and_joined(pool: &sqlx::PgPool, employee_id: Uuid, date_joined: Date) {
    sqlx::query("UPDATE employees SET email = $2, date_joined = $3 WHERE id = $1")
        .bind(employee_id)
        .bind(format!(
            "emp-{}@example.invalid",
            &employee_id.to_string()[..8]
        ))
        .bind(date_joined)
        .execute(pool)
        .await
        .expect("update employee metadata");
}

// ─── 1. Per-User 24h 2FA Grace Window ───

#[tokio::test]
async fn wave2_per_user_24h_2fa_grace_lifecycle() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let _policy_guard = POLICY_SENSITIVE_LOGINS.lock().await;

    let company_id = seed_company(&pool).await;
    let super_admin_id = seed_user(&pool, company_id, "super_admin").await;

    platform_settings::set_value(&pool, auth_service::ENFORCE_2FA_KEY, "true", None)
        .await
        .expect("enable enforce_2fa");
    platform_settings::delete_key(&pool, auth_service::ENFORCE_2FA_GRACE_UNTIL_KEY)
        .await
        .expect("clear global grace");

    let email = format!("grace-{}@example.invalid", Uuid::new_v4());
    let password = "GraceUserP@ssw0rd123!";
    let created = user_service::create_user(
        &pool,
        CreateUserRequest {
            email: email.clone(),
            password: password.into(),
            full_name: "Grace Window Admin".into(),
            roles: vec!["admin".into()],
            company_ids: vec![company_id],
            actor_password: None,
            actor_totp_code: None,
        },
        super_admin_id,
        None,
    )
    .await
    .expect("create privileged user under hard 2FA");

    // 1. Newly provisioned user gets a 24h per-user grace window and can log in.
    let grace: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT two_factor_grace_until FROM users WHERE id = $1")
            .bind(created.id)
            .fetch_one(&pool)
            .await
            .expect("query grace");
    assert!(
        grace.is_some(),
        "new privileged user must receive 2FA grace window"
    );

    let login_ok = auth_service::login(
        &pool,
        LoginRequest {
            email: email.clone(),
            password: password.into(),
            turnstile_token: None,
        },
        None,
        JWT_SECRET,
        1,
        None,
    )
    .await;
    assert!(
        login_ok.is_ok(),
        "login during active 24h user grace must succeed: {:?}",
        login_ok
    );

    // 2. Enroll & confirm TOTP setup -> clears two_factor_grace_until.
    let user_row = crate::repositories::users::get_by_id(&pool, created.id)
        .await
        .unwrap()
        .unwrap();
    let setup = totp_service::begin_setup(&pool, &user_row, TOTP_ENCRYPTION_KEY)
        .await
        .expect("begin TOTP setup");
    let secret = Secret::try_from_base32(&setup.secret).expect("decode TOTP secret");
    let totp = Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_digits(6)
        .with_skew(1)
        .with_step_duration(30)
        .with_secret(secret)
        .with_account_name("test")
        .build()
        .expect("build TOTP");
    let code = totp.generate_current().to_string();
    totp_service::confirm_setup(&pool, created.id, &code, TOTP_ENCRYPTION_KEY, None)
        .await
        .expect("confirm TOTP setup");

    let cleared_grace: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT two_factor_grace_until FROM users WHERE id = $1")
            .bind(created.id)
            .fetch_one(&pool)
            .await
            .expect("query cleared grace");
    assert!(
        cleared_grace.is_none(),
        "confirming TOTP must clear two_factor_grace_until"
    );
    let enrolled = user_totp::find_by_user(&pool, created.id)
        .await
        .unwrap()
        .is_some_and(|r| r.enabled);
    assert!(enrolled);

    // 3. Admin break-glass reset grants a fresh 24h grace window and allows login again.
    totp_service::admin_reset_verified(&pool, created.id, super_admin_id, None)
        .await
        .expect("admin reset 2FA grants 24h grace");
    let refreshed_grace: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT two_factor_grace_until FROM users WHERE id = $1")
            .bind(created.id)
            .fetch_one(&pool)
            .await
            .expect("query refreshed grace");
    assert!(
        refreshed_grace.is_some_and(|dt| dt > OffsetDateTime::now_utc()),
        "admin_reset_verified must set future 24h grace window"
    );

    let login_during_reset_grace = auth_service::login(
        &pool,
        LoginRequest {
            email: email.clone(),
            password: password.into(),
            turnstile_token: None,
        },
        None,
        JWT_SECRET,
        1,
        None,
    )
    .await;
    assert!(
        login_during_reset_grace.is_ok(),
        "login during 24h reset grace must succeed: {:?}",
        login_during_reset_grace
    );

    // 4. Expiring two_factor_grace_until blocks login with Validation (422).
    sqlx::query(
        "UPDATE users SET two_factor_grace_until = NOW() - INTERVAL '1 hour' WHERE id = $1",
    )
    .bind(created.id)
    .execute(&pool)
    .await
    .expect("expire user grace");

    let login_expired = auth_service::login(
        &pool,
        LoginRequest {
            email: email.clone(),
            password: password.into(),
            turnstile_token: None,
        },
        None,
        JWT_SECRET,
        1,
        None,
    )
    .await;

    // Always restore global platform policy BEFORE asserting so a failure never leaks global state.
    platform_settings::set_value(&pool, auth_service::ENFORCE_2FA_KEY, "false", None)
        .await
        .expect("restore enforce_2fa");

    assert!(
        matches!(login_expired, Err(AppError::Validation(_))),
        "expired grace must fail with 422 Validation: {:?}",
        login_expired
    );
}

// ─── 2. Shift & Overtime Unification ───

#[tokio::test]
async fn wave2_shift_break_rest_day_ot_and_cap_flag() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;

    sqlx::query(
        "INSERT INTO company_work_schedules (company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_default)
         VALUES ($1, 'Standard 9-6', TIME '09:00:00', TIME '18:00:00', 15, 60, TRUE)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed default company schedule with 60m break");

    // Template with 30-min unpaid break (distinct from company default 60-min break).
    let tpl = shift_schedule_service::create_template(
        &pool,
        company_id,
        &ShiftTemplateRequest {
            is_open: false,
            name: "Kitchen Split-Break".into(),
            start_time: "09:00".into(),
            end_time: "18:00".into(),
            grace_minutes: Some(10),
            unpaid_break_minutes: Some(30),
        },
        admin_id,
        None,
    )
    .await
    .expect("create shift template");
    assert_eq!(tpl.unpaid_break_minutes, Some(30));

    // Seed historical 2024-06-01 schedule rows (save_employee_shifts only allows today/future):
    // Wednesday (3) = Off (personal rest day); Tuesday (2) = template with 30m unpaid break.
    let eff = Date::from_calendar_date(2024, Month::June, 1).unwrap();
    for d in 0..7i16 {
        let midnight = time::Time::from_hms(0, 0, 0).unwrap();
        let (is_day_off, start_time, end_time, grace, tpl_id) = match d {
            3 => (true, midnight, midnight, 0, None),
            2 => (
                false,
                time::Time::from_hms(9, 0, 0).unwrap(),
                time::Time::from_hms(18, 0, 0).unwrap(),
                10,
                Some(tpl.id),
            ),
            _ => (false, midnight, midnight, 0, None),
        };
        if d == 2 || d == 3 {
            sqlx::query(
                "INSERT INTO employee_work_schedules
                 (employee_id, company_id, effective_from, day_of_week, is_active, is_day_off, is_open, start_time, end_time, grace_minutes, shift_template_id)
                 VALUES ($1, $2, $3, $4, TRUE, $5, FALSE, $6, $7, $8, $9)",
            )
            .bind(employee_id)
            .bind(company_id)
            .bind(eff)
            .bind(d)
            .bind(is_day_off)
            .bind(start_time)
            .bind(end_time)
            .bind(grace)
            .bind(tpl_id)
            .execute(&pool)
            .await
            .expect("insert historical work schedule row");
        }
    }

    // A) Tuesday 2024-06-04: 09:00 -> 20:00 (11h gross - 0.5h break = 10.5h worked; shift net 8.5h => 2.0h OT).
    let tue_in = kl_dt(2024, Month::June, 4, 9, 0, 0);
    let tue_out = kl_dt(2024, Month::June, 4, 20, 0, 0);
    let tue_rec = attendance_service::manual_attendance(
        &pool,
        company_id,
        ManualAttendanceRequest {
            employee_id,
            check_in_at: tue_in,
            check_out_at: Some(tue_out),
            status: Some("present".into()),
            notes: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("record Tuesday attendance");
    assert_eq!(tue_rec.hours_worked, Some(dec!(11.00)));
    assert_eq!(tue_rec.overtime_hours, Some(dec!(2.00)));

    // B) Wednesday 2024-06-05 (personal rest day): 09:00 -> 15:00 (6h - 1h default break = 5.0h, 0h baseline => 5.0h OT -> >4h daily cap flagged).
    let wed_in = kl_dt(2024, Month::June, 5, 9, 0, 0);
    let wed_out = kl_dt(2024, Month::June, 5, 15, 0, 0);
    let wed_rec = attendance_service::manual_attendance(
        &pool,
        company_id,
        ManualAttendanceRequest {
            employee_id,
            check_in_at: wed_in,
            check_out_at: Some(wed_out),
            status: Some("present".into()),
            notes: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("record Wednesday personal-rest-day attendance");
    assert_eq!(wed_rec.overtime_hours, Some(dec!(5.00)));

    // C) Real employee check-out when daily OT exceeds max_overtime_hours_per_day (4h)
    // must set `overtime_exceeded_daily_cap` in anomaly_flags.
    let (_comp2, emp2) = seed_company_and_employee(&pool).await;
    let admin2 = seed_user(&pool, _comp2, "admin").await;
    let six_hours_ago = OffsetDateTime::now_utc() - Duration::hours(6);
    attendance_service::manual_attendance(
        &pool,
        _comp2,
        ManualAttendanceRequest {
            employee_id: emp2,
            check_in_at: six_hours_ago,
            check_out_at: None,
            status: Some("present".into()),
            notes: None,
        },
        admin2,
        None,
    )
    .await
    .expect("open 6h session");
    // Ensure today is a rest day or standard 1h work so OT > 4h on check-out.
    sqlx::query(
        "INSERT INTO company_work_schedules (company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_default)
         VALUES ($1, 'Short Base', TIME '09:00:00', TIME '10:00:00', 0, 0, TRUE)",
    )
    .bind(_comp2)
    .execute(&pool)
    .await
    .expect("seed 1h base schedule");
    let checked_out_cap = attendance_service::check_out(&pool, emp2, _comp2, None, None, None)
        .await
        .expect("check out session exceeding daily OT cap");
    assert!(
        checked_out_cap
            .anomaly_flags
            .iter()
            .any(|f| f == "overtime_exceeded_daily_cap"),
        "daily OT > 4h on checkout must flag overtime_exceeded_daily_cap (ot={:?}): {:?}",
        checked_out_cap.overtime_hours,
        checked_out_cap.anomaly_flags
    );

    // Payroll OT query must classify Wednesday's 5.00h under "rest_day" and Tuesday's 2.00h under "normal".
    let ot_rows = payroll_reads::attendance_ot_hours(
        &pool,
        company_id,
        &[employee_id],
        Date::from_calendar_date(2024, Month::June, 1).unwrap(),
        Date::from_calendar_date(2024, Month::June, 30).unwrap(),
        "Asia/Kuala_Lumpur",
        dec!(10),
    )
    .await
    .expect("read attendance_ot_hours");
    let normal_ot: Decimal = ot_rows
        .iter()
        .filter(|r| r.employee_id == employee_id && r.day_type == "normal")
        .map(|r| r.hours)
        .sum();
    let rest_ot: Decimal = ot_rows
        .iter()
        .filter(|r| r.employee_id == employee_id && r.day_type == "rest_day")
        .map(|r| r.hours)
        .sum();
    assert_eq!(normal_ot, dec!(2.00));
    assert_eq!(rest_ot, dec!(5.00));

    // Overtime application validation honors personal rest day on Wednesday, rejects on Tuesday.
    approval_service::validate_overtime_type_for_date(
        &pool,
        company_id,
        employee_id,
        Date::from_calendar_date(2024, Month::June, 5).unwrap(),
        "rest_day",
    )
    .await
    .expect("rest_day OT must be allowed on personal Wednesday Day Off");

    let tue_rest_err = approval_service::validate_overtime_type_for_date(
        &pool,
        company_id,
        employee_id,
        Date::from_calendar_date(2024, Month::June, 4).unwrap(),
        "rest_day",
    )
    .await;
    assert!(
        matches!(tue_rest_err, Err(AppError::BadRequest(_))),
        "rest_day OT on scheduled working day must be rejected"
    );
}

// ─── 3. EA 1955 Leave Engine & Offboarding s.60E(3A) ───

#[tokio::test]
async fn wave2_ea1955_leave_tiers_calendar_days_attachment_cross_year_and_offboarding() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;

    sqlx::query(
        "INSERT INTO company_work_schedules (company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_default)
         VALUES ($1, 'Standard 9-6', TIME '09:00:00', TIME '18:00:00', 15, 60, TRUE)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed default company schedule with 60m break");
    let emp_user_id = seed_user(&pool, company_id, "employee").await;
    set_employee_email_and_joined(
        &pool,
        employee_id,
        Date::from_calendar_date(2023, Month::July, 1).unwrap(),
    )
    .await;
    sqlx::query("UPDATE users SET employee_id = $2 WHERE id = $1")
        .bind(emp_user_id)
        .bind(employee_id)
        .execute(&pool)
        .await
        .expect("link employee user");

    // Tier resolution check (pure EA 1955 tiers).
    let tiered_lt = LeaveType {
        id: Uuid::now_v7(),
        company_id,
        name: "Annual Tiered Test".into(),
        description: None,
        default_days: dec!(8),
        is_paid: true,
        is_active: true,
        max_carry_forward: dec!(5),
        carry_forward_expiry_months: 3,
        is_system: false,
        count_mode: "working_days".into(),
        prorate_mid_year: true,
        requires_attachment: false,
        tenure_tiers: Some(
            serde_json::to_value(vec![
                LeaveTenureTier {
                    min_years: 0,
                    max_years: Some(2),
                    days: dec!(8),
                },
                LeaveTenureTier {
                    min_years: 2,
                    max_years: Some(5),
                    days: dec!(12),
                },
                LeaveTenureTier {
                    min_years: 5,
                    max_years: None,
                    days: dec!(16),
                },
            ])
            .unwrap(),
        ),
        created_at: OffsetDateTime::now_utc(),
        updated_at: OffsetDateTime::now_utc(),
    };
    assert_eq!(
        leave_rules::resolve_entitled_days(
            &tiered_lt,
            Date::from_calendar_date(2023, Month::July, 1).unwrap(),
            2023
        ),
        dec!(4)
    );
    assert_eq!(
        leave_rules::resolve_entitled_days(
            &tiered_lt,
            Date::from_calendar_date(2023, Month::July, 1).unwrap(),
            2026
        ),
        dec!(12)
    );

    // Create custom leave type with calendar_days + requires_attachment.
    let hosp_lt = leave_type_service::create(
        &pool,
        company_id,
        CreateLeaveTypeRequest {
            name: format!("Confinement Test {}", &Uuid::new_v4().to_string()[..6]),
            description: None,
            default_days: dec!(60),
            is_paid: true,
            max_carry_forward: Some(dec!(0)),
            carry_forward_expiry_months: Some(0),
            count_mode: Some("calendar_days".into()),
            prorate_mid_year: Some(false),
            requires_attachment: Some(true),
            tenure_tiers: Some(vec![
                LeaveTenureTier {
                    min_years: 0,
                    max_years: Some(2),
                    days: dec!(14),
                },
                LeaveTenureTier {
                    min_years: 2,
                    max_years: None,
                    days: dec!(22),
                },
            ]),
        },
        admin_id,
        None,
    )
    .await
    .expect("create calendar_days leave type");
    assert_eq!(hosp_lt.count_mode, "calendar_days");
    assert!(hosp_lt.requires_attachment);

    // Missing attachment rejected.
    let access = access_for(company_id, emp_user_id, Some(employee_id));
    let missing_att = portal_service::create_leave_request(
        &pool,
        employee_id,
        company_id,
        emp_user_id,
        CreateLeaveRequest {
            leave_type_id: hosp_lt.id,
            start_date: Date::from_calendar_date(2026, Month::December, 30).unwrap(),
            end_date: Date::from_calendar_date(2027, Month::January, 2).unwrap(),
            days: dec!(4),
            half_day_session: None,
            reason: None,
            attachment_url: None,
            attachment_name: None,
        },
        &access,
    )
    .await;
    assert!(
        matches!(missing_att, Err(AppError::BadRequest(_))),
        "requires_attachment must reject missing attachment"
    );

    let fname = format!("mc-{}.pdf", Uuid::new_v4());
    let att_url = format!("/api/uploads/{fname}");
    sqlx::query(
        "INSERT INTO uploaded_files (stored_name, company_id, uploaded_by, file_size_bytes)
         VALUES ($1, $2, $3, 128)",
    )
    .bind(&fname)
    .bind(company_id)
    .bind(emp_user_id)
    .execute(&pool)
    .await
    .expect("insert uploaded file metadata");

    // Seed balances for 2026 and 2027, including expired carry_forward in 2026.
    sqlx::query(
        "INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days, carried_forward, carry_forward_expires_at)
         VALUES ($1, $2, 2026, 10, 5, DATE '2026-03-31'), ($1, $2, 2027, 10, 0, NULL)
         ON CONFLICT (employee_id, leave_type_id, year) DO UPDATE
         SET entitled_days = EXCLUDED.entitled_days, carried_forward = EXCLUDED.carried_forward,
             carry_forward_expires_at = EXCLUDED.carry_forward_expires_at",
    )
    .bind(employee_id)
    .bind(hosp_lt.id)
    .execute(&pool)
    .await
    .expect("seed leave balances");

    // Cross-year calendar-days request: 2026-12-30 .. 2027-01-02 = 4 calendar days (2 in 2026, 2 in 2027).
    let req_cross = portal_service::create_leave_request(
        &pool,
        employee_id,
        company_id,
        emp_user_id,
        CreateLeaveRequest {
            leave_type_id: hosp_lt.id,
            start_date: Date::from_calendar_date(2026, Month::December, 30).unwrap(),
            end_date: Date::from_calendar_date(2027, Month::January, 2).unwrap(),
            days: dec!(4),
            half_day_session: None,
            reason: Some("Year-end hospitalisation".into()),
            attachment_url: Some(att_url.clone()),
            attachment_name: Some("mc.pdf".into()),
        },
        &access,
    )
    .await
    .expect("cross-year calendar_days leave request must succeed");

    let allocs = leave_rules::effective_year_allocations(&req_cross);
    assert_eq!(allocs.len(), 2, "expected 2026 + 2027 year split");
    assert_eq!(allocs[0].year, 2026);
    assert_eq!(allocs[0].days, dec!(2));
    assert_eq!(allocs[1].year, 2027);
    assert_eq!(allocs[1].days, dec!(2));

    portal_service::cancel_leave_request(&pool, employee_id, emp_user_id, req_cross.id)
        .await
        .expect("cancel cross-year leave request");
    let pend_2026: Decimal = sqlx::query_scalar(
        "SELECT pending_days FROM leave_balances WHERE employee_id = $1 AND leave_type_id = $2 AND year = 2026",
    )
    .bind(employee_id)
    .bind(hosp_lt.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let pend_2027: Decimal = sqlx::query_scalar(
        "SELECT pending_days FROM leave_balances WHERE employee_id = $1 AND leave_type_id = $2 AND year = 2027",
    )
    .bind(employee_id)
    .bind(hosp_lt.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pend_2026, dec!(0));
    assert_eq!(pend_2027, dec!(0));

    // Half-day AM/PM validation + expired carry-forward FIFO check.
    let bad_half = portal_service::create_leave_request(
        &pool,
        employee_id,
        company_id,
        emp_user_id,
        CreateLeaveRequest {
            leave_type_id: hosp_lt.id,
            start_date: Date::from_calendar_date(2026, Month::November, 10).unwrap(),
            end_date: Date::from_calendar_date(2026, Month::November, 10).unwrap(),
            days: dec!(1),
            half_day_session: Some("am".into()),
            reason: None,
            attachment_url: Some(att_url.clone()),
            attachment_name: Some("mc.pdf".into()),
        },
        &access,
    )
    .await;
    assert!(matches!(bad_half, Err(AppError::BadRequest(_))));

    let half_pm = portal_service::create_leave_request(
        &pool,
        employee_id,
        company_id,
        emp_user_id,
        CreateLeaveRequest {
            leave_type_id: hosp_lt.id,
            start_date: Date::from_calendar_date(2026, Month::November, 10).unwrap(),
            end_date: Date::from_calendar_date(2026, Month::November, 10).unwrap(),
            days: dec!(0.5),
            half_day_session: Some("PM".into()),
            reason: None,
            attachment_url: Some(att_url),
            attachment_name: Some("mc.pdf".into()),
        },
        &access,
    )
    .await
    .expect("half-day PM request succeeds");
    assert_eq!(half_pm.half_day_session.as_deref(), Some("pm"));

    let approved = approval_service::approve_leave(
        &pool,
        &test_config(),
        company_id,
        half_pm.id,
        Reviewer {
            user_id: admin_id,
            may_self_approve: false,
        },
        None,
        None,
    )
    .await
    .expect("approve half-day PM leave");
    assert_eq!(approved.status, "approved");

    let (cf_after, taken_after): (Decimal, Decimal) = sqlx::query_as(
        "SELECT carried_forward, taken_days FROM leave_balances WHERE employee_id = $1 AND leave_type_id = $2 AND year = 2026",
    )
    .bind(employee_id)
    .bind(hosp_lt.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        cf_after,
        dec!(5),
        "expired carry_forward should remain untouched"
    );
    assert_eq!(
        taken_after,
        dec!(0.5),
        "deduction must come from current year entitled balance"
    );

    // Offboarding EA 1955 s.60E(3A) pro-ration: resigning 2026-06-30 => 6 completed months => half of 12 = 6.
    let al_id: Uuid = match sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE company_id = $1 AND LOWER(name) = 'annual leave' LIMIT 1",
    )
    .bind(company_id)
    .fetch_optional(&pool)
    .await
    .expect("query Annual Leave type")
    {
        Some(id) => id,
        None => {
            leave_type_service::create(
                &pool,
                company_id,
                CreateLeaveTypeRequest {
                    name: "Annual Leave".into(),
                    description: None,
                    default_days: dec!(12),
                    is_paid: true,
                    max_carry_forward: Some(dec!(5)),
                    carry_forward_expiry_months: Some(3),
                    count_mode: Some("working_days".into()),
                    prorate_mid_year: Some(true),
                    requires_attachment: Some(false),
                    tenure_tiers: None,
                },
                admin_id,
                None,
            )
            .await
            .expect("create Annual Leave type")
            .id
        }
    };
    sqlx::query(
        "INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days, carried_forward, taken_days, pending_days)
         VALUES ($1, $2, 2026, 12, 0, 2, 0)
         ON CONFLICT (employee_id, leave_type_id, year) DO UPDATE
         SET entitled_days = 12, carried_forward = 0, taken_days = 2, pending_days = 0",
    )
    .bind(employee_id)
    .bind(al_id)
    .execute(&pool)
    .await
    .expect("seed AL balance");

    let preview = offboarding_service::preview_final_settlement(
        &pool,
        company_id,
        employee_id,
        Some(Date::from_calendar_date(2026, Month::June, 30).unwrap()),
        true,
    )
    .await
    .expect("preview offboarding settlement");
    assert_eq!(preview.earned_annual_leave_days, dec!(6));
    assert_eq!(preview.unused_annual_leave_days, dec!(4));
}

// ─── 4. Week Roster, Portal Shifts + ICS, Kiosk PIN, Split Shifts & Photo Filter ───

#[tokio::test]
async fn wave2_week_roster_ics_kiosk_pin_split_shifts_and_photo_filter() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let (company_id, employee_id) = seed_company_and_employee(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;

    sqlx::query(
        "INSERT INTO company_work_schedules (company_id, name, start_time, end_time, grace_minutes, unpaid_break_minutes, is_default)
         VALUES ($1, 'Standard 9-6', TIME '09:00:00', TIME '18:00:00', 15, 60, TRUE)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed default company schedule with 60m break");
    let emp_user_id = seed_user(&pool, company_id, "employee").await;
    set_employee_email_and_joined(
        &pool,
        employee_id,
        Date::from_calendar_date(2024, Month::January, 1).unwrap(),
    )
    .await;
    sqlx::query("UPDATE users SET employee_id = $2 WHERE id = $1")
        .bind(emp_user_id)
        .bind(employee_id)
        .execute(&pool)
        .await
        .expect("link emp user");

    let mon = Date::from_calendar_date(2027, Month::March, 1).unwrap();
    assert_eq!(mon.weekday(), Weekday::Monday);
    let prev_mon = mon - Duration::days(7);

    let tpl = shift_schedule_service::create_template(
        &pool,
        company_id,
        &ShiftTemplateRequest {
            is_open: false,
            name: "12h Banquet".into(),
            start_time: "08:00".into(),
            end_time: "20:00".into(),
            grace_minutes: Some(15),
            unpaid_break_minutes: Some(60),
        },
        admin_id,
        None,
    )
    .await
    .expect("create 12h template");

    let all_work: Vec<ShiftDayInput> = (0..7)
        .map(|d| ShiftDayInput {
            day_of_week: d,
            mode: ShiftDayMode::Work,
            start_time: Some("08:00".into()),
            end_time: Some("20:00".into()),
            grace_minutes: Some(15),
            shift_template_id: Some(tpl.id),
        })
        .collect();
    shift_schedule_service::save_employee_shifts(
        &pool,
        company_id,
        employee_id,
        &SaveEmployeeShiftsRequest {
            effective_from: prev_mon,
            days: all_work,
        },
        admin_id,
        None,
    )
    .await
    .expect("save 7-day 12h shift");

    // Dated override to overnight shift 22:00-06:00 on Monday triggers short turnaround & overnight ICS VEVENT.
    let dated_res = shift_schedule_service::set_dated_shifts(
        &pool,
        company_id,
        &SetDatedShiftRequest {
            date: mon,
            employee_ids: vec![employee_id],
            mode: ShiftDayMode::Work,
            start_time: Some("22:00".into()),
            end_time: Some("06:00".into()),
            grace_minutes: Some(10),
            shift_template_id: None,
        },
        admin_id,
        None,
    )
    .await
    .expect("set dated override");
    assert_eq!(dated_res.updated, 1);

    let notif_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notifications WHERE user_id = $1 AND notification_type = 'shift_published'",
    )
    .bind(emp_user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        notif_count >= 1,
        "shift_published notification must be created"
    );

    let roster = shift_schedule_service::week_roster(&pool, company_id, Some(mon), true)
        .await
        .expect("load week_roster");
    assert_eq!(roster.daily_coverage.len(), 7);
    let emp_row = roster
        .employees
        .iter()
        .find(|e| e.employee_id == employee_id)
        .expect("employee in week roster");
    assert!(emp_row.days[0].has_date_override);
    let warning_codes: Vec<&str> = emp_row.warnings.iter().map(|w| w.code.as_str()).collect();
    assert!(
        warning_codes.contains(&"weekly_hours_exceeded"),
        "expected weekly_hours_exceeded warning, got {:?}",
        warning_codes
    );
    assert!(
        warning_codes.contains(&"no_weekly_rest_day"),
        "expected no_weekly_rest_day warning, got {:?}",
        warning_codes
    );
    assert!(
        warning_codes.contains(&"short_turnaround"),
        "expected short_turnaround warning, got {:?}",
        warning_codes
    );

    let same_week_err = shift_schedule_service::copy_previous_week(
        &pool,
        company_id,
        &CopyWeekRequest {
            source_start_date: prev_mon,
            target_start_date: prev_mon,
            employee_ids: None,
        },
        admin_id,
        None,
    )
    .await;
    assert!(matches!(same_week_err, Err(AppError::BadRequest(_))));

    let target_week = mon + Duration::days(7);
    let copied = shift_schedule_service::copy_previous_week(
        &pool,
        company_id,
        &CopyWeekRequest {
            source_start_date: mon,
            target_start_date: target_week,
            employee_ids: Some(vec![employee_id]),
        },
        admin_id,
        None,
    )
    .await
    .expect("copy week");
    assert_eq!(copied.updated_employees, 1);

    let portal_shifts =
        shift_schedule_service::get_my_shifts(&pool, company_id, employee_id, Some(mon), Some(7))
            .await
            .expect("get_my_shifts");
    assert_eq!(portal_shifts.days.len(), 7);

    let session_id = Uuid::now_v7();
    user_sessions::insert(
        &pool,
        session_id,
        emp_user_id,
        None,
        None,
        OffsetDateTime::now_utc() + Duration::hours(1),
    )
    .await
    .expect("insert session");
    let emp_token = create_token(
        emp_user_id,
        "emp-ics@example.invalid",
        &["employee".into()],
        Some(company_id),
        Some(employee_id),
        session_id,
        JWT_SECRET,
        1,
    )
    .unwrap();
    let app = app_for(pool.clone()).await;
    let mut ics_req = Request::builder()
        .method("GET")
        .uri(format!("/api/portal/shifts/ics?start_date={mon}&days=7"))
        .header(header::AUTHORIZATION, format!("Bearer {emp_token}"))
        .body(Body::empty())
        .unwrap();
    ics_req
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([203, 0, 113, 44], 12345))));
    let ics_resp = app
        .clone()
        .oneshot(ics_req)
        .await
        .expect("call /api/portal/shifts/ics");
    assert_eq!(ics_resp.status(), StatusCode::OK);
    let content_type = ics_resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(content_type.starts_with("text/calendar"));
    let ics_body = String::from_utf8(
        to_bytes(ics_resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(ics_body.contains("BEGIN:VCALENDAR"));
    assert!(ics_body.contains("BEGIN:VEVENT"));
    assert!(ics_body.contains("20270301T220000"));
    assert!(ics_body.contains("20270302T060000"));

    // Kiosk PIN set & verify.
    let (cred, raw_secret) = attendance_service::create_kiosk_credential_with_pin(
        &pool,
        company_id,
        "Front Desk Tablet",
        Some("1357"),
        admin_id,
        None,
    )
    .await
    .expect("create PIN-protected kiosk credential");
    assert!(cred.has_pin);

    let (qr_resp, _) = attendance_service::generate_qr_via_kiosk(
        &pool,
        &raw_secret,
        "http://localhost:5173",
        None,
    )
    .await
    .expect("generate QR via kiosk");
    assert_eq!(qr_resp.pin_locked, Some(true));
    assert!(qr_resp.company_name.is_some());
    assert!(qr_resp.timezone.is_some());

    let pin_ok = attendance_service::verify_kiosk_pin(&pool, &raw_secret, "1357")
        .await
        .expect("verify correct kiosk PIN");
    assert!(pin_ok.valid);
    let pin_bad = attendance_service::verify_kiosk_pin(&pool, &raw_secret, "9999")
        .await
        .expect("wrong PIN returns valid=false");
    assert!(!pin_bad.valid);

    // Split shifts: allow_split_shifts = false blocks second check-in today; true allows it.
    let ctx = attendance_service::CheckInContext::default();
    attendance_service::check_in_qr_with_context(
        &pool,
        employee_id,
        company_id,
        &qr_resp.token,
        None,
        None,
        None,
        &ctx,
    )
    .await
    .expect("first check-in");
    attendance_service::check_out(&pool, employee_id, company_id, None, None, None)
        .await
        .expect("check out first shift");

    let (qr_resp_2, _) = attendance_service::generate_qr_via_kiosk(
        &pool,
        &raw_secret,
        "http://localhost:5173",
        None,
    )
    .await
    .expect("generate second QR via kiosk");

    let second_blocked = attendance_service::check_in_qr_with_context(
        &pool,
        employee_id,
        company_id,
        &qr_resp_2.token,
        None,
        None,
        None,
        &ctx,
    )
    .await;
    assert!(
        matches!(
            &second_blocked,
            Err(AppError::BadRequest(msg)) if msg.contains("Split shifts are disabled")
        ),
        "second check-in must fail when allow_split_shifts = false, got {:?}",
        second_blocked
    );

    attendance_device_service::update_security_settings(
        &pool,
        company_id,
        &UpdateAttendanceSecuritySettingsRequest {
            device_mode: None,
            device_auto_approve_first: None,
            photo_mode: None,
            photo_retention_days: None,
            allow_split_shifts: Some(true),
        },
        admin_id,
        None,
    )
    .await
    .expect("enable allow_split_shifts");

    attendance_service::check_in_qr_with_context(
        &pool,
        employee_id,
        company_id,
        &qr_resp_2.token,
        None,
        None,
        None,
        &ctx,
    )
    .await
    .expect("second check-in must succeed when allow_split_shifts = true");

    sqlx::query(
        "UPDATE attendance_records
         SET check_in_photo_url = '/api/uploads/test-photo.jpg'
         WHERE id = (SELECT id FROM attendance_records WHERE company_id = $1 AND check_out_at IS NOT NULL LIMIT 1)",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("attach check_in_photo_url to one record");

    let with_photos = attendance_service::list_attendance(
        &pool,
        company_id,
        &AttendanceListQuery {
            employee_id: Some(employee_id),
            date_from: None,
            date_to: None,
            status: None,
            method: None,
            open_only: None,
            outside_geofence_only: None,
            offsite_network_only: None,
            flagged_only: None,
            has_photo: Some(true),
            auto_closed_only: None,
            early_leave_only: None,
            page: Some(1),
            per_page: Some(50),
        },
    )
    .await
    .expect("list attendance has_photo=true");
    assert_eq!(with_photos.total, 1);
    assert!(with_photos.data[0].check_in_photo_url.is_some());

    let csv_with_photos = attendance_service::export_attendance_csv(
        &pool,
        company_id,
        &AttendanceExportQuery {
            date_from: None,
            date_to: None,
            employee_id: Some(employee_id),
            status: None,
            method: None,
            open_only: None,
            outside_geofence_only: None,
            offsite_network_only: None,
            flagged_only: None,
            has_photo: Some(true),
        },
    )
    .await
    .expect("export CSV has_photo=true");
    assert_eq!(csv_with_photos.lines().count(), 2, "header + 1 photo row");
}
