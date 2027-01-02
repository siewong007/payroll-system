use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use crate::services::dashboard_service;
use crate::tests::route_auth_tests::{app_for, token_and_user_for, token_for};
use crate::tests::support::{seed_company, seed_employee, seed_payroll_group, skip_if_no_db};

fn request(method: &str, path: &str, token: &str, body: &str) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "127.0.0.1");
    if !body.is_empty() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let mut req = builder.body(Body::from(body.to_string())).expect("request");
    req.extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 12345))));
    req
}

async fn body_bytes(resp: axum::response::Response) -> Vec<u8> {
    to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("collect body")
        .to_vec()
}

async fn body_json(resp: axum::response::Response) -> serde_json::Value {
    let bytes = body_bytes(resp).await;
    serde_json::from_slice(&bytes).expect("valid json body")
}

#[tokio::test]
async fn merit_csv_export_and_late_suggestions_work_and_respect_permissions() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let emp_tok = token_for(&pool, company_id, "employee").await;
    let (mgr_tok, _) = token_and_user_for(&pool, company_id, "manager").await;
    let emp_id = seed_employee(&pool, company_id, None, 400_000).await;

    // Give the company a standard 09:00-18:00 schedule in Asia/Kuala_Lumpur and
    // give the employee a formula-like name to test CSV injection protection.
    sqlx::query("INSERT INTO company_work_schedules (id, company_id) VALUES ($1, $2)")
        .bind(Uuid::new_v4())
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("seed company work schedule");

    sqlx::query(
        "UPDATE employees SET full_name = '=SUM(A1)', department = 'Housekeeping' WHERE id = $1",
    )
    .bind(emp_id)
    .execute(&pool)
    .await
    .expect("update employee dept and name");

    // 2026-11-10 09:30 MYT == 2026-11-10 01:30 UTC -> 30 minutes after 09:00
    sqlx::query(
        r#"INSERT INTO attendance_records (id, company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES ($1, $2, $3, '2026-11-10T01:30:00Z'::timestamptz, '2026-11-10T10:00:00Z'::timestamptz, 'qr_code', 'late')"#,
    )
    .bind(Uuid::new_v4())
    .bind(company_id)
    .bind(emp_id)
    .execute(&pool)
    .await
    .expect("insert late attendance");

    let app = app_for(pool.clone()).await;

    // Load hotel merit catalog so per_minute item hk.d.late is suggested
    let load_sheet = app
        .clone()
        .oneshot(request("POST", "/api/merit/template", &mgr_tok, ""))
        .await
        .expect("load hotel sheet");
    assert_eq!(load_sheet.status(), StatusCode::OK);

    // Employee role cannot export merit CSV or read late suggestions
    let denied_export = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/export?month=2026-11",
            &emp_tok,
            "",
        ))
        .await
        .expect("denied merit export");
    assert_eq!(denied_export.status(), StatusCode::FORBIDDEN);

    let denied_late = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/late-suggestions?month=2026-11",
            &emp_tok,
            "",
        ))
        .await
        .expect("denied late suggestions");
    assert_eq!(denied_late.status(), StatusCode::FORBIDDEN);

    // Manager exports CSV and verifies formula neutralization
    let export_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/export?month=2026-11",
            &mgr_tok,
            "",
        ))
        .await
        .expect("export merit csv");
    assert_eq!(export_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(body_bytes(export_resp).await).expect("utf8 csv");
    assert!(csv_text.contains("Month,Employee No,Employee Name,Department,Base Score"));
    assert!(
        csv_text.contains("'=SUM(A1)"),
        "expected formula prefix neutralization: {csv_text}"
    );

    // Late suggestions finds our late check-in (30 minutes late, not yet recorded)
    let sugg_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/late-suggestions?month=2026-11",
            &mgr_tok,
            "",
        ))
        .await
        .expect("late suggestions");
    assert_eq!(sugg_resp.status(), StatusCode::OK);
    let suggestions = body_json(sugg_resp).await;
    let list = suggestions.as_array().expect("suggestions array");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["employee_id"], emp_id.to_string());
    assert_eq!(list[0]["late_minutes"], 30);
    assert_eq!(list[0]["already_recorded"], false);
    let item_id = list[0]["suggested_item_id"]
        .as_str()
        .expect("suggested_item_id");

    // Record the per_minute demerit via /api/merit/entries
    let rec_body = serde_json::json!({
        "employee_id": emp_id,
        "item_id": item_id,
        "occurred_on": "2026-11-10",
        "quantity": 30,
        "note": "Late check-in assist"
    })
    .to_string();
    let rec_resp = app
        .clone()
        .oneshot(request("POST", "/api/merit/entries", &mgr_tok, &rec_body))
        .await
        .expect("record late merit entry");
    assert_eq!(rec_resp.status(), StatusCode::OK);

    // Subsequent fetch marks already_recorded = true
    let sugg_after = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/late-suggestions?month=2026-11",
            &mgr_tok,
            "",
        ))
        .await
        .expect("late suggestions after");
    assert_eq!(sugg_after.status(), StatusCode::OK);
    let list_after = body_json(sugg_after).await;
    assert_eq!(list_after[0]["already_recorded"], true);
}

#[tokio::test]
async fn attendance_payroll_staging_preview_excludes_approved_leave_and_stages_idempotently() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let payroll_tok = token_for(&pool, company_id, "payroll_admin").await;
    let mgr_tok = token_for(&pool, company_id, "manager").await;
    let emp_tok = token_for(&pool, company_id, "employee").await;
    let emp_id = seed_employee(&pool, company_id, None, 260_000).await;

    let leave_type_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO leave_types (id, company_id, name, default_days, is_paid) VALUES ($1, $2, 'Unexcused Test Leave', 5.0, TRUE)",
    )
    .bind(leave_type_id)
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed leave type");

    // Two absent days in Nov 2026: 2026-11-05 (covered by approved leave) and 2026-11-12 (unexcused)
    sqlx::query(
        r#"INSERT INTO attendance_records (id, company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES
             ($1, $3, $4, '2026-11-05T04:00:00Z'::timestamptz, '2026-11-05T04:00:00Z'::timestamptz, 'manual', 'absent'),
             ($2, $3, $4, '2026-11-12T04:00:00Z'::timestamptz, '2026-11-12T04:00:00Z'::timestamptz, 'manual', 'absent')"#,
    )
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(company_id)
    .bind(emp_id)
    .execute(&pool)
    .await
    .expect("seed absent records");

    sqlx::query(
        r#"INSERT INTO leave_requests (id, employee_id, company_id, leave_type_id, start_date, end_date, days, status)
           VALUES ($1, $2, $3, $4, '2026-11-05', '2026-11-05', 1.0, 'approved')"#,
    )
    .bind(Uuid::new_v4())
    .bind(emp_id)
    .bind(company_id)
    .bind(leave_type_id)
    .execute(&pool)
    .await
    .expect("seed approved leave");

    let app = app_for(pool.clone()).await;

    // Permissions check: manager & employee lack ManagePayrollDraft
    for tok in [&mgr_tok, &emp_tok] {
        let denied = app
            .clone()
            .oneshot(request(
                "GET",
                "/api/payroll/attendance-staging?period_year=2026&period_month=11",
                tok,
                "",
            ))
            .await
            .expect("denied staging");
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    }

    // Preview finds only 2026-11-12 (1 absent day)
    let preview_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/payroll/attendance-staging?period_year=2026&period_month=11",
            &payroll_tok,
            "",
        ))
        .await
        .expect("staging preview");
    assert_eq!(preview_resp.status(), StatusCode::OK);
    let preview = body_json(preview_resp).await;
    let rows = preview.as_array().expect("staging array");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["employee_id"], emp_id.to_string());
    assert_eq!(rows[0]["absent_days"], 1);
    assert_eq!(rows[0]["already_staged"], false);
    assert_eq!(rows[0]["absent_dates"][0], "2026-11-12");

    // Apply staging once
    let apply_body = serde_json::json!({
        "period_year": 2026,
        "period_month": 11,
        "employee_ids": [emp_id]
    })
    .to_string();
    let apply_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll/attendance-staging/apply",
            &payroll_tok,
            &apply_body,
        ))
        .await
        .expect("apply staging");
    assert_eq!(apply_resp.status(), StatusCode::OK);
    let apply_json = body_json(apply_resp).await;
    assert_eq!(apply_json["staged_count"], 1);
    assert_eq!(apply_json["skipped_count"], 0);
    assert!(apply_json["total_deduction_sen"].as_i64().unwrap() > 0);

    // Second apply is idempotent (skips already staged employee)
    let apply_again = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll/attendance-staging/apply",
            &payroll_tok,
            &apply_body,
        ))
        .await
        .expect("re-apply staging");
    assert_eq!(apply_again.status(), StatusCode::OK);
    let again_json = body_json(apply_again).await;
    assert_eq!(again_json["staged_count"], 0);
    assert_eq!(again_json["skipped_count"], 1);

    // Preview now reports already_staged == true
    let preview_after = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/payroll/attendance-staging?period_year=2026&period_month=11",
            &payroll_tok,
            "",
        ))
        .await
        .expect("staging preview after");
    assert_eq!(preview_after.status(), StatusCode::OK);
    assert_eq!(body_json(preview_after).await[0]["already_staged"], true);
}

#[tokio::test]
async fn hrdf_summary_export_and_journal_preview_include_malaysian_levy_and_exclude_foreigners() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let finance_tok = token_for(&pool, company_id, "finance").await;
    let exec_tok = token_for(&pool, company_id, "exec").await;
    let mgr_tok = token_for(&pool, company_id, "manager").await;

    sqlx::query(
        "UPDATE companies SET hrdf_enabled = TRUE, hrdf_number = 'HRDF-12345' WHERE id = $1",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("enable hrdf");

    let citizen_id = seed_employee(&pool, company_id, Some(group_id), 500_000).await;
    let foreigner_id = seed_employee(&pool, company_id, Some(group_id), 400_000).await;

    sqlx::query(
        "UPDATE employees SET ic_number = '900101015555', hrdf_contribution = TRUE WHERE id = $1",
    )
    .bind(citizen_id)
    .execute(&pool)
    .await
    .expect("update citizen ic");
    sqlx::query("UPDATE employees SET residency_status = 'foreigner' WHERE id = $1")
        .bind(foreigner_id)
        .execute(&pool)
        .await
        .expect("set foreigner");

    // Seed an approved payroll run for 2026-11
    let run_id = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO payroll_runs (
            id, company_id, payroll_group_id, period_year, period_month,
            period_start, period_end, pay_date, tax_year, contribution_year, contribution_month,
            status, total_gross, total_net, total_employer_cost, employee_count
        )
        VALUES ($1, $2, $3, 2026, 11, '2026-11-01', '2026-11-30', '2026-11-28', 2026, 2026, 11,
                'approved', 900000, 900000, 900000, 2)"#,
    )
    .bind(run_id)
    .bind(company_id)
    .bind(group_id)
    .execute(&pool)
    .await
    .expect("seed payroll run");

    // Citizen: gross 500_000, unpaid_leave 50_000 -> liable 450_000 -> 1% levy == 4_500 sen
    sqlx::query(
        r#"INSERT INTO payroll_items (
            id, payroll_run_id, employee_id, basic_salary, gross_salary, unpaid_leave_deduction, net_salary, employer_cost
        ) VALUES
          ($1, $3, $4, 500000, 500000, 50000, 450000, 500000),
          ($2, $3, $5, 400000, 400000, 0, 400000, 400000)"#,
    )
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(run_id)
    .bind(citizen_id)
    .bind(foreigner_id)
    .execute(&pool)
    .await
    .expect("seed payroll items");

    let app = app_for(pool.clone()).await;

    // Permission check: exec & manager lack ViewStatutoryExports
    for tok in [&exec_tok, &mgr_tok] {
        let denied = app
            .clone()
            .oneshot(request(
                "GET",
                "/api/reports/hrdf?year=2026&month=11",
                tok,
                "",
            ))
            .await
            .expect("denied hrdf");
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    }

    // Finance reads HRDF summary
    let summary_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/reports/hrdf?year=2026&month=11",
            &finance_tok,
            "",
        ))
        .await
        .expect("hrdf summary");
    assert_eq!(summary_resp.status(), StatusCode::OK);
    let summary = body_json(summary_resp).await;
    assert_eq!(summary["hrdf_enabled"], true);
    assert_eq!(summary["hrdf_number"], "HRDF-12345");
    assert_eq!(summary["eligible_employee_count"], 1);
    assert_eq!(summary["total_liable_wages"], 450_000);
    assert_eq!(summary["total_levy"], 4_500);
    assert_eq!(summary["employees"].as_array().unwrap().len(), 1);
    assert_eq!(
        summary["employees"][0]["employee_id"],
        citizen_id.to_string()
    );

    // e-TRiS CSV export contains citizen and excludes foreigner
    let csv_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/reports/statutory/hrdf-export?year=2026&month=11",
            &finance_tok,
            "",
        ))
        .await
        .expect("hrdf csv");
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(body_bytes(csv_resp).await).expect("csv text");
    assert!(csv_text.contains("HRDF-12345"));
    assert!(csv_text.contains("900101015555"));
    assert!(csv_text.contains("4500.00"));
    assert!(csv_text.contains("45.00"));

    // Journal preview includes balanced 5035 debit & 2138 credit for 4_500 sen
    let journal_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/payroll/runs/{run_id}/journal-preview"),
            &finance_tok,
            "",
        ))
        .await
        .expect("journal preview");
    assert_eq!(journal_resp.status(), StatusCode::OK);
    let journal = body_json(journal_resp).await;
    let lines = journal["lines"].as_array().expect("journal lines");
    assert!(
        lines.iter().any(|l| {
            l["account_code"] == "5035" && l["side"] == "debit" && l["amount"] == 4_500
        })
    );
    assert!(
        lines.iter().any(|l| {
            l["account_code"] == "2138" && l["side"] == "credit" && l["amount"] == 4_500
        })
    );
}

#[tokio::test]
async fn offboarding_final_settlement_calculates_ea_encashment_and_stages_once() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let payroll_tok = token_for(&pool, company_id, "payroll_admin").await;
    let mgr_tok = token_for(&pool, company_id, "manager").await;
    // Basic salary RM2,600.00 -> daily ORP = 260_000 / 26 = 10_000 sen (RM100/day)
    let emp_id = seed_employee(&pool, company_id, None, 260_000).await;

    sqlx::query("UPDATE employees SET date_resigned = '2026-11-15' WHERE id = $1")
        .bind(emp_id)
        .execute(&pool)
        .await
        .expect("set resignation date");

    let annual_lt = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO leave_types (id, company_id, name, default_days, is_paid) VALUES ($1, $2, 'Annual Leave', 14.0, TRUE)",
    )
    .bind(annual_lt)
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed annual leave type");

    sqlx::query(
        "INSERT INTO leave_balances (id, employee_id, leave_type_id, year, entitled_days, carried_forward, taken_days, pending_days) VALUES ($1, $2, $3, 2026, 14.0, 0.0, 10.0, 0.0)",
    )
    .bind(Uuid::new_v4())
    .bind(emp_id)
    .bind(annual_lt)
    .execute(&pool)
    .await
    .expect("seed leave balance");

    let app = app_for(pool.clone()).await;

    // Manager lacks ViewPayroll -> 403
    let denied = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/employees/{emp_id}/final-settlement"),
            &mgr_tok,
            "",
        ))
        .await
        .expect("denied settlement");
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    // Preview final settlement: 15/30 days = 130_000 sen + s.60E(3A) 10 completed months (14 * 10 / 12 = 12 earned - 10 taken = 2 days) * 10_000 = 20_000 sen -> 150_000 sen
    let preview_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/employees/{emp_id}/final-settlement"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("preview settlement");
    assert_eq!(preview_resp.status(), StatusCode::OK);
    let preview_before = body_json(preview_resp).await;
    assert_eq!(preview_before["worked_days_in_final_month"], 15);
    assert_eq!(preview_before["days_in_final_month"], 30);
    assert_eq!(preview_before["prorated_salary_sen"], 130_000);
    assert_eq!(preview_before["daily_orp_sen"], 10_000);
    assert_eq!(preview_before["earned_annual_leave_days"], "12");
    assert_eq!(preview_before["leave_encashment_sen"], 20_000);
    assert_eq!(preview_before["estimated_gross_settlement_sen"], 150_000);
    assert_eq!(preview_before["checklist"]["cp22a_ready"], true);
    assert_eq!(
        preview_before["checklist"]["encashment_already_staged"],
        false
    );

    // Stage leave encashment once
    let stage_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/employees/{emp_id}/final-settlement/stage"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("stage leave encashment");
    assert_eq!(stage_resp.status(), StatusCode::OK);
    let stage_json = body_json(stage_resp).await;
    assert_eq!(stage_json["amount_sen"], 20_000);
    assert_eq!(stage_json["period_year"], 2026);
    assert_eq!(stage_json["period_month"], 11);

    // Subsequent preview shows encashment_already_staged == true WITHOUT double-counting gross!
    let preview_after = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/employees/{emp_id}/final-settlement"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("preview settlement after stage");
    assert_eq!(preview_after.status(), StatusCode::OK);
    let after_json = body_json(preview_after).await;
    assert_eq!(after_json["checklist"]["encashment_already_staged"], true);
    assert_eq!(
        after_json["estimated_gross_settlement_sen"],
        preview_before["estimated_gross_settlement_sen"],
        "estimated_gross_settlement_sen must not double-count staged leave_encashment"
    );

    // Second stage returns 409 Conflict
    let stage_twice = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/employees/{emp_id}/final-settlement/stage"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("stage twice");
    assert_eq!(stage_twice.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn scheduled_compliance_alerts_dispatches_and_deduplicates_within_14_days() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let (_, admin_id) = token_and_user_for(&pool, company_id, "admin").await;
    let emp_id = seed_employee(&pool, company_id, None, 350_000).await;

    // Limit company scan in dispatch check? Wait: dispatch_scheduled_compliance_alerts
    // iterates all active companies and returns total count across DB; so count per-company
    // notifications for `admin_id` in SQL before/after!
    let today = OffsetDateTime::now_utc().date();
    let due_soon = today + Duration::days(10);
    sqlx::query("UPDATE employees SET probation_end = $1, confirmation_date = NULL WHERE id = $2")
        .bind(due_soon)
        .bind(emp_id)
        .execute(&pool)
        .await
        .expect("set probation due");

    let public_doc = Uuid::new_v4();
    let conf_doc = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO documents (
            id, company_id, employee_id, title, file_name, file_url, mime_type,
            status, expiry_date, is_confidential
        )
        VALUES
          ($1, $3, $4, 'Public Passport Scan', 'passport.pdf', '/api/uploads/passport.pdf', 'application/pdf', 'active', $5, FALSE),
          ($2, $3, $4, 'Confidential Medical Report', 'medical.pdf', '/api/uploads/medical.pdf', 'application/pdf', 'active', $5, TRUE)"#,
    )
    .bind(public_doc)
    .bind(conf_doc)
    .bind(company_id)
    .bind(emp_id)
    .bind(due_soon)
    .execute(&pool)
    .await
    .expect("seed documents");

    // dispatch_scheduled_compliance_alerts scans every company and dedupes with a
    // check-then-insert. The background worker serializes that with advisory lock
    // 7492026104; these tests call it directly, so they take the same lock to
    // avoid racing each other and inserting duplicate alerts.
    const COMPLIANCE_ALERT_LOCK_KEY: i64 = 7_492_026_104;
    let mut compliance_lock = pool.acquire().await.expect("acquire compliance lock conn");
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(COMPLIANCE_ALERT_LOCK_KEY)
        .execute(&mut *compliance_lock)
        .await
        .expect("lock compliance dispatch");

    // First run dispatches probation + non-confidential doc alerts (2 total for our company),
    // never the confidential document.
    dashboard_service::dispatch_scheduled_compliance_alerts(&pool)
        .await
        .expect("first compliance dispatch");

    let company_alerts: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        r#"SELECT notification_type, entity_id
           FROM notifications
           WHERE company_id = $1 AND user_id = $2 AND notification_type LIKE 'compliance_%'"#,
    )
    .bind(company_id)
    .bind(admin_id)
    .fetch_all(&pool)
    .await
    .expect("fetch dispatched notifications");

    assert_eq!(company_alerts.len(), 2, "alerts={company_alerts:?}");
    assert!(company_alerts.iter().any(|(_, eid)| *eid == Some(emp_id)));
    assert!(
        company_alerts
            .iter()
            .any(|(_, eid)| *eid == Some(public_doc))
    );
    assert!(
        !company_alerts.iter().any(|(_, eid)| *eid == Some(conf_doc)),
        "confidential document must never trigger scheduled admin alerts"
    );

    // Second run within 14 days creates 0 additional compliance notifications for this company.
    dashboard_service::dispatch_scheduled_compliance_alerts(&pool)
        .await
        .expect("second compliance dispatch");

    let count_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM notifications WHERE company_id = $1 AND user_id = $2 AND notification_type LIKE 'compliance_%'",
    )
    .bind(company_id)
    .bind(admin_id)
    .fetch_one(&pool)
    .await
    .expect("count after dedupe");
    assert_eq!(count_after, 2);
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(COMPLIANCE_ALERT_LOCK_KEY)
        .execute(&mut *compliance_lock)
        .await
        .expect("unlock compliance dispatch");
}
