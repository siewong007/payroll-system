//! Wave 5 integration tests (5A–5E):
//! - 5A: Off-cycle / bonus payroll runs with cumulative monthly SOCSO/EIS RM6,000 ceiling & LHDN Schedule 2 marginal PCB
//! - 5B: Manager hierarchy cycle check, 2-level escalation rules, OOO delegations (`scope=team`), four-eyes salary approval, ESS profile change requests
//! - 5C: Shift swap peer+manager atomic swap, break punch + auto-close + half-day classification, carpool anomaly dismissals
//! - 5D: Structured multilingual notifications + real-time `/api/notifications/stream` SSE delivery
//! - 5E: `ManageCompanyGroups` scoped RBAC + privilege-escalation prevention, lease-based `background_jobs` durability

use std::pin::Pin;
use std::task::Poll;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body::Body as _;
use rust_decimal_macros::dec;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use crate::core::auth::{AuthUser, Claims, Permission, create_token};
use crate::core::datetime::ymd;
use crate::core::error::AppError;
use crate::core::notification_hub::NotificationHub;
use crate::models::approval::{
    ApprovalFilter, CreateApprovalDelegationRequest, CreateApprovalRuleRequest,
    CreateEmployeeChangeRequest,
};
use crate::models::attendance::{CreateAnomalyDismissalRequest, StartBreakRequest};
use crate::models::employee::UpdateEmployeeRequest;
use crate::models::portal::CreateClaimRequest;
use crate::models::shift::{CreateShiftSwapRequest, PeerRespondShiftSwapRequest};
use crate::repositories::employee_work_schedules::{self, NewScheduleRow};
use crate::repositories::reads::attendance as attendance_reads;
use crate::repositories::{background_jobs, salary_history, user_companies};
use crate::services::approval_service::{self, Reviewer};
use crate::services::attendance_service::CheckInContext;
use crate::services::{
    approval_routing_service, attendance_break_service, attendance_service, change_request_service,
    employee_service, job_service, notification_service, payroll_engine, portal_service,
    session_service, settings_service, shift_schedule_service, shift_swap_service, upload_service,
    user_group_service,
};
use crate::tests::route_auth_tests::{JWT_SECRET, app_for};
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

fn test_config() -> crate::core::config::AppConfig {
    crate::core::config::AppConfig {
        database_url: String::new(),
        jwt_secret: JWT_SECRET.into(),
        totp_encryption_key: "wave5-test-totp-key-32-bytes-ok".into(),
        jwt_expiry_hours: 1,
        server_host: "127.0.0.1".into(),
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

fn make_auth(user_id: Uuid, company_id: Uuid, role: &str) -> AuthUser {
    AuthUser(
        Claims {
            sub: user_id,
            email: format!("{role}@wave5.test"),
            roles: vec![role.to_string()],
            company_id: Some(company_id),
            employee_id: None,
            sid: Uuid::new_v4(),
            exp: (OffsetDateTime::now_utc() + Duration::hours(1)).unix_timestamp(),
            iat: OffsetDateTime::now_utc().unix_timestamp(),
            iss: "payroll-api".into(),
            aud: "payroll-client".into(),
        },
        Vec::new(),
    )
}

async fn seed_employee_with_email(
    pool: &sqlx::PgPool,
    company_id: Uuid,
    group_id: Option<Uuid>,
    salary_sen: i64,
    email: &str,
) -> Uuid {
    let emp_id = seed_employee(pool, company_id, group_id, salary_sen).await;
    sqlx::query("UPDATE employees SET email = $2 WHERE id = $1")
        .bind(emp_id)
        .bind(email)
        .execute(pool)
        .await
        .expect("set employee email");
    emp_id
}

#[tokio::test]
async fn wave5a_off_cycle_bonus_run_enforces_cumulative_ceilings_and_marginal_pcb() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let emp_targeted = seed_employee(&pool, company_id, Some(group_id), 500_000).await; // RM 5,000
    let emp_skipped = seed_employee(&pool, company_id, Some(group_id), 400_000).await;
    let processor = seed_user(&pool, company_id, "payroll_admin").await;

    // 1. Process regular payroll for 2024-02 across both employees.
    let regular = payroll_engine::process_payroll_inner_with_options(
        &pool,
        company_id,
        group_id,
        2024,
        2,
        "regular",
        None,
        ymd(2024, 2, 28).unwrap(),
        None,
        None,
        None,
        processor,
        None,
        None,
        None,
    )
    .await
    .expect("process regular run");
    assert_eq!(regular.run_type, "regular");
    assert_eq!(regular.run_sequence, 1);
    assert_eq!(regular.employee_count, 2);

    let reg_items = crate::repositories::payroll_items::list_for_run(&pool, regular.id)
        .await
        .expect("list regular items");
    let reg_targeted = reg_items
        .iter()
        .find(|i| i.employee_id == emp_targeted)
        .expect("targeted item in regular run");

    // 2. Stage a RM 3,000 bonus for emp_targeted only in 2024-02.
    sqlx::query(
        r#"INSERT INTO payroll_entries
           (id, company_id, employee_id, period_year, period_month, category, item_type,
            description, amount, is_taxable, created_by)
           VALUES ($1, $2, $3, 2024, 2, 'earning', 'bonus', 'Performance Bonus', 300000, TRUE, $4)"#,
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(emp_targeted)
    .bind(processor)
    .execute(&pool)
    .await
    .expect("stage bonus entry");

    // 3. Process off-cycle bonus run targeting only emp_targeted.
    let bonus_run = payroll_engine::process_payroll_inner_with_options(
        &pool,
        company_id,
        group_id,
        2024,
        2,
        "bonus",
        Some(&[emp_targeted]),
        ymd(2024, 2, 29).unwrap(),
        None,
        None,
        None,
        processor,
        Some("Targeted mid-year bonus".into()),
        None,
        None,
    )
    .await
    .expect("process bonus off-cycle run");
    assert_eq!(bonus_run.run_type, "bonus");
    assert_eq!(bonus_run.run_sequence, 1);
    assert_eq!(bonus_run.version, 2);
    // emp_skipped had zero off-cycle earnings and was not selected.
    assert_eq!(bonus_run.employee_count, 1);

    let bonus_items = crate::repositories::payroll_items::list_for_run(&pool, bonus_run.id)
        .await
        .expect("list bonus items");
    assert_eq!(bonus_items.len(), 1);
    let b = &bonus_items[0];
    assert_eq!(b.employee_id, emp_targeted);
    assert_ne!(b.employee_id, emp_skipped);
    assert_eq!(b.basic_salary, 0);
    assert_eq!(b.total_bonus, 300_000);
    assert_eq!(b.gross_salary, 300_000);
    assert!(
        b.pcb_amount > 0,
        "off-cycle RM3k bonus on top of RM5k salary should accrue marginal Schedule 2 PCB"
    );

    // Combined SOCSO & EIS wages in the same month must stay capped at the RM6,000 monthly ceiling.
    let mut conn = pool.acquire().await.expect("acquire conn for tables");
    let statutory_tables =
        crate::services::statutory_tables::StatutoryTables::load_on_for_tax_year(
            &mut conn,
            ymd(2024, 2, 1).unwrap(),
            ymd(2024, 2, 29).unwrap(),
            2024,
        )
        .await
        .expect("load 2024 statutory tables");
    let max_socso = crate::services::socso_service::calculate_socso_with(
        &statutory_tables,
        800_000,
        34,
        false,
        true,
    )
    .expect("socso at RM8k");
    let max_eis = crate::services::eis_service::calculate_eis_with(
        &statutory_tables,
        800_000,
        34,
        false,
        true,
    )
    .expect("eis at RM8k");

    assert_eq!(
        reg_targeted.socso_employee + b.socso_employee,
        max_socso.employee
    );
    assert_eq!(reg_targeted.eis_employee + b.eis_employee, max_eis.employee);
}

#[tokio::test]
async fn wave5b_hierarchy_routing_delegations_salary_approval_and_change_requests() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision company defaults");
    let mgr_emp =
        seed_employee_with_email(&pool, company_id, None, 700_000, "mgr@wave5.test").await;
    let report_emp =
        seed_employee_with_email(&pool, company_id, None, 400_000, "report@wave5.test").await;

    let admin_a = seed_user(&pool, company_id, "admin").await;
    let admin_b = seed_user(&pool, company_id, "admin").await;
    let mgr_user = seed_user(&pool, company_id, "manager").await;
    let hr_user = seed_user(&pool, company_id, "hr_manager").await;
    let report_user = seed_user(&pool, company_id, "employee").await;

    // Bind manager & report users to their employee records.
    sqlx::query("UPDATE users SET employee_id = $2 WHERE id = $1")
        .bind(mgr_user)
        .bind(mgr_emp)
        .execute(&pool)
        .await
        .expect("bind mgr_user");
    sqlx::query("UPDATE users SET employee_id = $2 WHERE id = $1")
        .bind(report_user)
        .bind(report_emp)
        .execute(&pool)
        .await
        .expect("bind report_user");

    // 1. Manager hierarchy assignment + cycle check rejection.
    employee_service::update_employee(
        &pool,
        report_emp,
        company_id,
        UpdateEmployeeRequest {
            manager_id: Some(mgr_emp),
            ..Default::default()
        },
        admin_a,
        None,
    )
    .await
    .expect("assign mgr_emp -> report_emp");

    let cycle_err = employee_service::update_employee(
        &pool,
        mgr_emp,
        company_id,
        UpdateEmployeeRequest {
            manager_id: Some(report_emp),
            ..Default::default()
        },
        admin_a,
        None,
    )
    .await
    .expect_err("A -> B -> A manager cycle must be rejected");
    assert!(matches!(cycle_err, AppError::BadRequest(_)));

    // 2. OOO Delegation (`mgr_user` delegates to `admin_b`) expands team scope for `admin_b`.
    let today = ymd(2026, 6, 15).unwrap();
    let _delegation = approval_routing_service::create_delegation(
        &pool,
        company_id,
        CreateApprovalDelegationRequest {
            delegator_user_id: Some(mgr_user),
            delegate_user_id: admin_b,
            scope: Some("all".into()),
            starts_at: today - Duration::days(2),
            ends_at: today + Duration::days(365),
            reason: Some("Annual leave handover".into()),
        },
        mgr_user,
        false,
        false,
        None,
    )
    .await
    .expect("create delegation");

    let team_ids = approval_routing_service::resolve_team_manager_employee_ids(
        &pool, company_id, admin_b, "claim",
    )
    .await
    .expect("resolve delegated team");
    assert!(
        team_ids.contains(&mgr_emp),
        "delegate must see delegator's employee_id in scope=team filter"
    );

    // 3. 2-level escalation rule on claims >= RM500 -> escalate_role = 'hr_manager'.
    let _rule = approval_routing_service::create_rule(
        &pool,
        company_id,
        CreateApprovalRuleRequest {
            entity_type: "claim".into(),
            min_amount_sen: 50_000,
            min_days: dec!(0),
            required_levels: 2,
            escalate_role: Some("hr_manager".into()),
            is_active: Some(true),
        },
        admin_a,
        None,
    )
    .await
    .expect("create 2-level claim rule");

    let emp_access = upload_service::access_from_auth(
        &make_auth(report_user, company_id, "employee"),
        company_id,
    );
    let claim = portal_service::create_claim(
        &pool,
        report_emp,
        company_id,
        report_user,
        CreateClaimRequest {
            title: "Conference Travel".into(),
            description: Some("Flight + hotel".into()),
            amount: 80_000,
            category: Some("travel".into()),
            receipt_url: None,
            receipt_file_name: None,
            expense_date: today,
        },
        &emp_access,
    )
    .await
    .expect("create draft claim");
    let submitted = portal_service::submit_claim(&pool, report_emp, claim.id)
        .await
        .expect("submit high-value claim");
    assert_eq!(submitted.required_approval_levels, 2);

    // Team scope listing sees report_emp's claim when resolved for admin_b via delegation.
    let (team_items, total) = approval_service::list_claims_filtered(
        &pool,
        company_id,
        &ApprovalFilter {
            status: Some("pending".into()),
            manager_employee_ids: Some(team_ids.clone()),
            ..Default::default()
        },
        10,
        0,
    )
    .await
    .expect("list team claims");
    assert_eq!(total, 1);
    assert_eq!(team_items[0].id, submitted.id);

    let cfg = test_config();
    // Level 1 approval advances level to 2 while keeping status pending.
    let after_l1 = approval_service::approve_claim(
        &pool,
        &cfg,
        company_id,
        submitted.id,
        Reviewer {
            user_id: admin_b,
            may_self_approve: false,
        },
        Some("L1 verified"),
        None,
    )
    .await
    .expect("L1 approval");
    assert_eq!(after_l1.status, "pending");
    assert_eq!(after_l1.current_approval_level, 2);
    assert_eq!(after_l1.level1_reviewed_by, Some(admin_b));

    // Same approver cannot execute Level 2.
    let same_l2 = approval_service::approve_claim(
        &pool,
        &cfg,
        company_id,
        submitted.id,
        Reviewer {
            user_id: admin_b,
            may_self_approve: false,
        },
        None,
        None,
    )
    .await
    .expect_err("L2 must require distinct approver");
    assert!(matches!(
        same_l2,
        AppError::BadRequest(_) | AppError::Forbidden(_)
    ));

    // Unauthorized role (`mgr_user` lacking `hr_manager`/`admin`) cannot approve L2.
    let unauth_l2 = approval_service::approve_claim(
        &pool,
        &cfg,
        company_id,
        submitted.id,
        Reviewer {
            user_id: mgr_user,
            may_self_approve: false,
        },
        None,
        None,
    )
    .await
    .expect_err("L2 must require matching escalate_role");
    assert!(matches!(unauth_l2, AppError::Forbidden(_)));

    // Authorized `hr_manager` completes Level 2 approval.
    let after_l2 = approval_service::approve_claim(
        &pool,
        &cfg,
        company_id,
        submitted.id,
        Reviewer {
            user_id: hr_user,
            may_self_approve: false,
        },
        Some("L2 HR sign-off"),
        None,
    )
    .await
    .expect("L2 approval");
    assert_eq!(after_l2.status, "approved");

    // 4. Four-eyes salary change approval.
    settings_service::update_setting(
        &pool,
        company_id,
        "payroll",
        "require_salary_change_approval",
        json!(true),
        admin_a,
        None,
    )
    .await
    .expect("enable require_salary_change_approval");

    let held_emp = employee_service::update_employee(
        &pool,
        report_emp,
        company_id,
        UpdateEmployeeRequest {
            basic_salary: Some(450_000),
            salary_change_reason: Some("Annual merit increment".into()),
            ..Default::default()
        },
        admin_a,
        None,
    )
    .await
    .expect("queue salary change");
    assert_eq!(
        held_emp.basic_salary, 400_000,
        "basic_salary must remain unchanged until second-pair approval"
    );

    let pending_salaries = approval_routing_service::list_pending_salary_changes(&pool, company_id)
        .await
        .expect("list pending salaries");
    assert_eq!(pending_salaries.len(), 1);
    let pending_sh_id = pending_salaries[0].id;

    let self_salary_err = approval_routing_service::approve_salary_change(
        &pool,
        company_id,
        pending_sh_id,
        admin_a,
        false,
        None,
        None,
    )
    .await
    .expect_err("requester cannot approve their own salary change");
    assert!(matches!(self_salary_err, AppError::Forbidden(_)));

    let approved_sh = approval_routing_service::approve_salary_change(
        &pool,
        company_id,
        pending_sh_id,
        admin_b,
        false,
        Some("Confirmed"),
        None,
    )
    .await
    .expect("second approver approves salary change");
    assert_eq!(approved_sh.approval_status, "approved");
    let updated_emp = employee_service::get_employee(&pool, report_emp, company_id)
        .await
        .expect("reload employee");
    assert_eq!(updated_emp.basic_salary, 450_000);
    let hist = salary_history::list_by_employee(&pool, report_emp, company_id)
        .await
        .expect("list salary history");
    assert!(
        hist.iter()
            .any(|h| h.id == pending_sh_id && h.approval_status == "approved")
    );

    // 5. ESS profile / bank change request workflow.
    let ess_req = change_request_service::submit_request(
        &pool,
        company_id,
        report_emp,
        report_user,
        CreateEmployeeChangeRequest {
            request_type: "bank_account".into(),
            payload: json!({
                "bank_name": "Maybank",
                "bank_account_number": "112233445566"
            }),
            reason: Some("Switched primary account".into()),
        },
        None,
    )
    .await
    .expect("submit ESS bank change request");
    assert_eq!(ess_req.status, "pending");

    let approved_ess = change_request_service::approve_request(
        &pool,
        company_id,
        ess_req.id,
        hr_user,
        false,
        false,
        true,
        Some("Verified bank letter"),
        None,
    )
    .await
    .expect("HR approves ESS request");
    assert_eq!(approved_ess.status, "approved");
    let after_ess = employee_service::get_employee(&pool, report_emp, company_id)
        .await
        .expect("reload after ESS approval");
    assert_eq!(after_ess.bank_name.as_deref(), Some("Maybank"));
    assert_eq!(
        after_ess.bank_account_number.as_deref(),
        Some("112233445566")
    );
}

#[tokio::test]
async fn wave5c_shift_swaps_break_punches_half_day_and_carpool_dismissals() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let emp_a = seed_employee(&pool, company_id, None, 350_000).await;
    let emp_b = seed_employee(&pool, company_id, None, 350_000).await;
    let user_a = seed_user(&pool, company_id, "employee").await;
    let user_b = seed_user(&pool, company_id, "employee").await;
    let manager_id = seed_user(&pool, company_id, "manager").await;

    let colleagues = portal_service::list_colleagues(&pool, company_id, emp_a)
        .await
        .expect("list portal colleagues");
    assert!(
        colleagues.iter().any(|c| c.id == emp_b) && colleagues.iter().all(|c| c.id != emp_a),
        "portal colleague directory must include active peers and exclude self"
    );

    // 1. Shift swap: give emp_a morning shift (08:00..16:00) on d1 and emp_b afternoon shift (14:00..22:00) on d2.
    let today = shift_schedule_service::company_today(&pool, company_id)
        .await
        .expect("company today");
    let d1 = today + Duration::days(3);
    let d2 = today + Duration::days(5);
    {
        let mut conn = pool.acquire().await.expect("acquire conn");
        employee_work_schedules::upsert_date(
            &mut conn,
            company_id,
            emp_a,
            d1,
            manager_id,
            &NewScheduleRow {
                day_of_week: d1.weekday().number_days_from_sunday() as i16,
                is_active: true,
                is_day_off: false,
                is_open: false,
                start_time: time::Time::from_hms(8, 0, 0).unwrap(),
                end_time: time::Time::from_hms(16, 0, 0).unwrap(),
                grace_minutes: 15,
                shift_template_id: None,
            },
        )
        .await
        .expect("seed emp_a d1");
        employee_work_schedules::upsert_date(
            &mut conn,
            company_id,
            emp_b,
            d2,
            manager_id,
            &NewScheduleRow {
                day_of_week: d2.weekday().number_days_from_sunday() as i16,
                is_active: true,
                is_day_off: false,
                is_open: false,
                start_time: time::Time::from_hms(14, 0, 0).unwrap(),
                end_time: time::Time::from_hms(22, 0, 0).unwrap(),
                grace_minutes: 15,
                shift_template_id: None,
            },
        )
        .await
        .expect("seed emp_b d2");
    }

    let swap = shift_swap_service::create_swap(
        &pool,
        company_id,
        emp_a,
        user_a,
        CreateShiftSwapRequest {
            target_employee_id: emp_b,
            requester_work_date: d1,
            target_work_date: d2,
            reason: Some("Medical appointment".into()),
        },
        None,
    )
    .await
    .expect("create swap");
    assert_eq!(swap.status, "pending_peer");

    let after_peer = shift_swap_service::peer_respond(
        &pool,
        company_id,
        swap.id,
        emp_b,
        user_b,
        PeerRespondShiftSwapRequest {
            accept: true,
            notes: Some("Works for me".into()),
        },
        None,
    )
    .await
    .expect("peer accept swap");
    assert_eq!(after_peer.status, "pending_manager");

    let approved_swap = shift_swap_service::approve_swap(
        &pool,
        company_id,
        swap.id,
        manager_id,
        Some("Approved roster swap"),
        None,
    )
    .await
    .expect("manager approve swap");
    assert_eq!(approved_swap.status, "approved");

    let eff_a = employee_work_schedules::find_effective_for_swap(&pool, emp_a, d1)
        .await
        .expect("load eff_a")
        .expect("eff_a present");
    let eff_b = employee_work_schedules::find_effective_for_swap(&pool, emp_b, d2)
        .await
        .expect("load eff_b")
        .expect("eff_b present");
    assert_eq!(eff_a.start_time, time::Time::from_hms(14, 0, 0).unwrap());
    assert_eq!(eff_b.start_time, time::Time::from_hms(8, 0, 0).unwrap());

    // 2. Break punch + auto-close on check-out + half-day classification (< 4h default threshold).
    // Seed a company default schedule (half_day_hours = 4.0) and an active non-off schedule on `today`.
    crate::repositories::company_work_schedules::upsert_default(
        &pool,
        company_id,
        "Standard",
        time::Time::from_hms(9, 0, 0).unwrap(),
        time::Time::from_hms(18, 0, 0).unwrap(),
        15,
        4.0,
        "Asia/Kuala_Lumpur",
        60,
    )
    .await
    .expect("seed default work schedule with 4h half-day threshold");
    for dow in 0..=6i16 {
        employee_work_schedules::insert_row(
            &pool,
            company_id,
            emp_a,
            today - Duration::days(30),
            Some(manager_id),
            &NewScheduleRow {
                day_of_week: dow,
                is_active: true,
                is_day_off: false,
                is_open: false,
                start_time: time::Time::from_hms(9, 0, 0).unwrap(),
                end_time: time::Time::from_hms(18, 0, 0).unwrap(),
                grace_minutes: 15,
                shift_template_id: None,
            },
        )
        .await
        .expect("insert deterministic weekday schedule");
    }

    let open_rec_id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO attendance_records
           (id, company_id, employee_id, check_in_at, method, status)
           VALUES ($1, $2, $3, NOW() - INTERVAL '2 hours', 'manual', 'present')"#,
    )
    .bind(open_rec_id)
    .bind(company_id)
    .bind(emp_a)
    .execute(&pool)
    .await
    .expect("insert 2h open check-in");

    let brk = attendance_break_service::start_break(
        &pool,
        company_id,
        emp_a,
        StartBreakRequest {
            break_type: Some("lunch".into()),
            notes: Some("Quick meal".into()),
        },
    )
    .await
    .expect("start break");
    assert!(brk.ended_at.is_none());

    // Duplicate active break must be rejected as Conflict (409).
    let dup_brk = attendance_break_service::start_break(
        &pool,
        company_id,
        emp_a,
        StartBreakRequest::default(),
    )
    .await
    .expect_err("duplicate open break must return 409 Conflict");
    assert!(matches!(dup_brk, AppError::Conflict(_)));

    // Backdate break started_at to 30 minutes ago so 0.50h is deducted cleanly on check-out.
    sqlx::query(
        "UPDATE attendance_breaks SET started_at = NOW() - INTERVAL '30 minutes' WHERE id = $1",
    )
    .bind(brk.id)
    .execute(&pool)
    .await
    .expect("backdate break start");

    let checked_out = attendance_service::check_out_with_context(
        &pool,
        emp_a,
        company_id,
        None,
        None,
        None,
        &CheckInContext {
            user_id: Some(user_a),
            ..Default::default()
        },
    )
    .await
    .expect("check-out auto-closes open break");
    assert_eq!(checked_out.status, "half_day");
    let net_hours = checked_out.hours_worked.expect("hours_worked set");
    assert!(
        net_hours >= dec!(1.45) && net_hours <= dec!(1.55),
        "expected ~1.50 net worked hours (2.0h - 0.5h break), got {net_hours}"
    );
    let closed_breaks =
        crate::repositories::attendance_breaks::list_for_record(&pool, company_id, open_rec_id)
            .await
            .expect("list breaks after check-out");
    assert!(
        closed_breaks.iter().all(|b| b.ended_at.is_some()),
        "check-out must auto-close any open break"
    );

    // 3. Carpool paired check-in anomaly dismissal.
    for day_offset in [10i64, 11, 12] {
        let base_ts = OffsetDateTime::new_utc(
            today - Duration::days(day_offset),
            time::Time::from_hms(8, 55, 0).unwrap(),
        );
        for emp in [emp_a, emp_b] {
            sqlx::query(
                r#"INSERT INTO attendance_records
                   (id, company_id, employee_id, check_in_at, check_out_at, method, status, latitude, longitude)
                   VALUES ($1, $2, $3, $4, $5, 'qr_code', 'present', 3.1390, 101.6869)"#,
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(emp)
            .bind(base_ts)
            .bind(base_ts + Duration::hours(9))
            .execute(&pool)
            .await
            .expect("seed paired qr record");
        }
    }

    let before_dismiss = attendance_reads::paired_checkins(
        &pool,
        company_id,
        "Asia/Kuala_Lumpur",
        today - Duration::days(20),
        today,
    )
    .await
    .expect("paired_checkins before dismissal");
    assert_eq!(before_dismiss.len(), 1);

    let (larger, smaller) = if emp_a > emp_b {
        (emp_a, emp_b)
    } else {
        (emp_b, emp_a)
    };
    let dismissal = attendance_break_service::create_anomaly_dismissal(
        &pool,
        company_id,
        manager_id,
        CreateAnomalyDismissalRequest {
            employee_a_id: larger,
            employee_b_id: smaller,
            reason: "Spouses commuting in same car".into(),
            valid_days: Some(30),
        },
        None,
    )
    .await
    .expect("create carpool dismissal");
    assert!(dismissal.employee_a_id < dismissal.employee_b_id);

    let after_dismiss = attendance_reads::paired_checkins(
        &pool,
        company_id,
        "Asia/Kuala_Lumpur",
        today - Duration::days(20),
        today,
    )
    .await
    .expect("paired_checkins after dismissal");
    assert!(after_dismiss.is_empty());

    attendance_break_service::delete_anomaly_dismissal(
        &pool,
        company_id,
        dismissal.id,
        manager_id,
        None,
    )
    .await
    .expect("delete dismissal");
    let after_delete = attendance_reads::paired_checkins(
        &pool,
        company_id,
        "Asia/Kuala_Lumpur",
        today - Duration::days(20),
        today,
    )
    .await
    .expect("paired_checkins after dismissal removal");
    assert_eq!(after_delete.len(), 1);
}

#[tokio::test]
async fn wave5d_structured_notifications_and_sse_stream() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let user_id = seed_user(&pool, company_id, "employee").await;
    let (session_id, _) = session_service::create_session(&pool, user_id, None, None)
        .await
        .expect("create session");
    let token = create_token(
        user_id,
        "sse@wave5.test",
        &["employee".into()],
        Some(company_id),
        None,
        session_id,
        JWT_SECRET,
        1,
    )
    .expect("create jwt");

    let created = notification_service::create_structured_notification(
        &pool,
        user_id,
        company_id,
        "payroll_processed",
        "Payslip Ready",
        "Your payslip for 06/2026 is ready.",
        Some("payroll_run"),
        None,
        Some("payroll.payslip_ready"),
        Some(json!({ "month": "06", "year": 2026 })),
    )
    .await
    .expect("create structured notification");
    assert_eq!(
        created.template_key.as_deref(),
        Some("payroll.payslip_ready")
    );

    let app = app_for(pool.clone()).await;
    let req = Request::builder()
        .method("GET")
        .uri("/api/notifications/stream")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "203.0.113.55")
        .header(header::USER_AGENT, "Wave5SseTest/1.0")
        .body(Body::empty())
        .expect("build sse request");

    let resp = app.oneshot(req).await.expect("open sse response");
    assert_eq!(resp.status(), StatusCode::OK);
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        content_type.contains("text/event-stream"),
        "expected text/event-stream content-type, got {content_type}"
    );
    assert_eq!(
        resp.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store, no-cache")
    );
    assert_eq!(
        resp.headers()
            .get("x-accel-buffering")
            .and_then(|v| v.to_str().ok()),
        Some("no")
    );

    let mut body = resp.into_body();
    let first_frame = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        std::future::poll_fn(|cx| match Pin::new(&mut body).poll_frame(cx) {
            Poll::Ready(res) => Poll::Ready(res),
            Poll::Pending => Poll::Pending,
        })
        .await
    })
    .await
    .expect("initial SSE frame timeout")
    .expect("initial SSE frame present")
    .expect("initial SSE frame ok");
    let first_bytes = first_frame.into_data().expect("SSE data frame");
    let first_text = String::from_utf8_lossy(&first_bytes);
    assert!(
        first_text.contains("event: connected") && first_text.contains("\"unread\":1"),
        "expected connected event with unread=1, got: {first_text}"
    );

    // Publish a second notification on the global hub and confirm live SSE frame delivery.
    let live_notif = notification_service::create_structured_notification(
        &pool,
        user_id,
        company_id,
        "shift_published",
        "Shift Updated",
        "Your roster changed.",
        Some("shift"),
        None,
        Some("shifts.schedule_updated"),
        Some(json!({ "summary": "Roster changed" })),
    )
    .await
    .expect("create second notification");
    NotificationHub::global().publish_created(live_notif);

    let live_frame = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        std::future::poll_fn(|cx| match Pin::new(&mut body).poll_frame(cx) {
            Poll::Ready(res) => Poll::Ready(res),
            Poll::Pending => Poll::Pending,
        })
        .await
    })
    .await
    .expect("live SSE frame timeout")
    .expect("live SSE frame present")
    .expect("live SSE frame ok");
    let live_bytes = live_frame.into_data().expect("live SSE data");
    let live_text = String::from_utf8_lossy(&live_bytes);
    assert!(
        live_text.contains("event: notification") && live_text.contains("shifts.schedule_updated"),
        "expected live notification SSE frame, got: {live_text}"
    );
}

#[tokio::test]
async fn wave5e_company_groups_rbac_and_background_job_leases() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let _policy_guard = crate::tests::totp_route_tests::POLICY_SENSITIVE_LOGINS
        .lock()
        .await;
    let company_id = seed_company(&pool).await;
    let admin_id = seed_user(&pool, company_id, "admin").await;
    let manager_id = seed_user(&pool, company_id, "manager").await;
    let hr_id = seed_user(&pool, company_id, "hr_manager").await;
    user_companies::insert(&pool, admin_id, company_id)
        .await
        .ok();
    user_companies::insert(&pool, hr_id, company_id).await.ok();

    let admin_auth = make_auth(admin_id, company_id, "admin");
    let manager_auth = make_auth(manager_id, company_id, "manager");
    assert!(admin_auth.can(Permission::ManageCompanyGroups));
    assert!(manager_auth.can(Permission::ManageCompanyGroups));

    // Admin can create a group granting permissions they hold (`view_attendance`).
    let grp = user_group_service::create_group(
        &pool,
        company_id,
        "Shift Supervisors",
        Some("Can review attendance"),
        &["view_attendance".into()],
        &admin_auth,
        None,
    )
    .await
    .expect("admin can create group within held permissions");

    // Admin is blocked (403) from creating a group with unheld payroll permissions (`view_payroll`).
    let esc_err = user_group_service::create_group(
        &pool,
        company_id,
        "Payroll Escalation",
        None,
        &["view_payroll".into()],
        &admin_auth,
        None,
    )
    .await
    .expect_err("admin must not grant unheld payroll permissions");
    assert!(matches!(esc_err, AppError::Forbidden(_)));

    // Nobody may grant `manage_company_groups` inside a user group (`400 BadRequest`).
    let self_grant_err = user_group_service::create_group(
        &pool,
        company_id,
        "Meta Group",
        None,
        &["manage_company_groups".into()],
        &admin_auth,
        None,
    )
    .await
    .expect_err("manage_company_groups must not be grantable via groups");
    assert!(matches!(self_grant_err, AppError::BadRequest(_)));

    // Manager (`hides_privileged_users`) cannot add or remove an `admin` account (`404 NotFound`).
    let hide_err =
        user_group_service::add_member(&pool, company_id, grp.id, admin_id, &manager_auth, None)
            .await
            .expect_err("manager cannot see/add admin to group");
    assert!(matches!(hide_err, AppError::NotFound(_)));

    // Manager can add `hr_manager` (`hr_id`) cleanly and admin can delete the group.
    user_group_service::add_member(&pool, company_id, grp.id, hr_id, &manager_auth, None)
        .await
        .expect("manager adds hr user");
    user_group_service::remove_member(&pool, company_id, grp.id, hr_id, &manager_auth, None)
        .await
        .expect("manager removes hr user");
    user_group_service::delete_group(&pool, company_id, grp.id, &admin_auth, None)
        .await
        .expect("admin deletes group");

    // Lease-based background jobs: future lease survives both `fail_stale` and `reap_expired_leases`;
    // expired lease is marked `failed` by `reap_expired_leases`.
    let live_job_id = Uuid::now_v7();
    let expired_job_id = Uuid::now_v7();
    background_jobs::insert(
        &pool,
        live_job_id,
        company_id,
        crate::models::background_job::job_type::EMPLOYEE_IMPORT,
        json!({ "case": "live" }),
        admin_id,
    )
    .await
    .expect("insert live job");
    assert!(
        background_jobs::mark_running(&pool, live_job_id, "worker-live", 120)
            .await
            .expect("claim live job")
    );

    background_jobs::insert(
        &pool,
        expired_job_id,
        company_id,
        crate::models::background_job::job_type::EMPLOYEE_IMPORT,
        json!({ "case": "expired" }),
        admin_id,
    )
    .await
    .expect("insert expired job");
    assert!(
        background_jobs::mark_running(&pool, expired_job_id, "worker-dead", 60)
            .await
            .expect("claim expired job")
    );
    sqlx::query(
        "UPDATE background_jobs SET lease_expires_at = NOW() - INTERVAL '5 minutes' WHERE id = $1",
    )
    .bind(expired_job_id)
    .execute(&pool)
    .await
    .expect("backdate expired job lease");

    // Active job with valid lease must survive rolling-deploy startup `fail_stale`!
    // Wait: backdate first vs test `fail_stale`: if we run `reap_expired_leases` first:
    let reaped = job_service::reap_expired_leases(&pool)
        .await
        .expect("reap expired leases");
    assert!(reaped >= 1);

    let live_row = job_service::get(&pool, company_id, live_job_id)
        .await
        .expect("reload live job");
    assert_eq!(live_row.status, "running");

    let expired_row = job_service::get(&pool, company_id, expired_job_id)
        .await
        .expect("reload expired job");
    assert_eq!(expired_row.status, "failed");

    // Verify `fail_stale` also spares the live leased job and finish it cleanly so it doesn't linger.
    let _ = background_jobs::fail_stale(&pool)
        .await
        .expect("fail_stale");
    let still_live = job_service::get(&pool, company_id, live_job_id)
        .await
        .expect("live job survives fail_stale");
    assert_eq!(still_live.status, "running");
    assert!(
        background_jobs::succeed(&pool, live_job_id, "worker-live", json!({ "ok": true }))
            .await
            .expect("cleanup live job")
    );
}
