use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use crate::services::{auth_service, dashboard_service};
use crate::tests::route_auth_tests::{app_for, token_and_user_for, token_for};
use crate::tests::support::{seed_company, seed_employee, skip_if_no_db};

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

async fn cleanup_synthetic_rule_set(pool: &PgPool, id: Uuid) {
    for sql in [
        "DELETE FROM epf_rates WHERE rule_set_id = $1",
        "DELETE FROM socso_rates WHERE rule_set_id = $1",
        "DELETE FROM eis_rates WHERE rule_set_id = $1",
        "DELETE FROM lindung_24h_rates WHERE rule_set_id = $1",
        "DELETE FROM pcb_brackets WHERE rule_set_id = $1",
        "DELETE FROM pcb_reliefs WHERE rule_set_id = $1",
        "DELETE FROM statutory_rule_sets WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(id)
            .execute(pool)
            .await
            .expect("cleanup synthetic rule set");
    }
}

#[tokio::test]
async fn full_hr_merit_payroll_statutory_offboarding_e2e_journey() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;

    sqlx::query(
        "UPDATE companies SET hrdf_enabled = TRUE, hrdf_number = 'HRDF-E2E-01' WHERE id = $1",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("enable hrdf");
    sqlx::query("INSERT INTO company_work_schedules (id, company_id) VALUES ($1, $2)")
        .bind(Uuid::new_v4())
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("seed default work schedule");

    let password = "E2EJourneyPassw0rd!";
    let (super_tok, super_uid) = token_and_user_for(&pool, company_id, "super_admin").await;
    let hash = auth_service::hash_password(password)
        .await
        .expect("hash password");
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(&hash)
        .bind(super_uid)
        .execute(&pool)
        .await
        .expect("set super_admin password");

    let (admin_tok, admin_uid) = token_and_user_for(&pool, company_id, "admin").await;
    let payroll_tok = token_for(&pool, company_id, "payroll_admin").await;
    let finance_tok = token_for(&pool, company_id, "finance").await;
    let hr_tok = token_for(&pool, company_id, "hr_manager").await;

    let app = app_for(pool.clone()).await;

    // 1. Leave Types & Payroll Groups CRUD
    let lt_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/leave-types",
            &admin_tok,
            r#"{"name":"Compassionate E2E","default_days":3,"is_paid":true}"#,
        ))
        .await
        .expect("create leave type");
    assert_eq!(lt_resp.status(), StatusCode::OK);
    let lt_id = body_json(lt_resp).await["id"].as_str().unwrap().to_string();

    let list_lt = app
        .clone()
        .oneshot(request("GET", "/api/leave-types", &admin_tok, ""))
        .await
        .expect("list leave types");
    assert_eq!(list_lt.status(), StatusCode::OK);
    assert!(
        body_json(list_lt)
            .await
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"].as_str() == Some(lt_id.as_str()))
    );

    let pg_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll-groups",
            &payroll_tok,
            r#"{"name":"Monthly Operations E2E","cutoff_day":25,"payment_day":28}"#,
        ))
        .await
        .expect("create payroll group");
    assert_eq!(pg_resp.status(), StatusCode::OK);
    let group_id = Uuid::parse_str(body_json(pg_resp).await["id"].as_str().unwrap()).unwrap();

    // 2. Statutory Rule-Set Governance (clone -> verify -> retire isolated 2099 EPF rule set)
    let rules_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/admin/platform/statutory-rules",
            &super_tok,
            "",
        ))
        .await
        .expect("list statutory rules");
    assert_eq!(rules_resp.status(), StatusCode::OK);
    let epf_source_id = body_json(rules_resp).await["rule_sets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rs| {
            rs["rule_code"] == "epf"
                && rs["dataset_key"] == "test-fixture-epf-2024"
                && rs["row_count"].as_i64().unwrap_or(0) > 0
        })
        .and_then(|rs| rs["id"].as_str())
        .expect("seeded epf rule set")
        .to_string();

    // Acquire advisory lock around synthetic rule-set test and use 2020 dates so
    // effective_from DESC never places this transient row ahead of 2024+ fixtures.
    let mut lock_conn = pool.acquire().await.expect("acquire conn");
    sqlx::query("SELECT pg_advisory_lock(7492026999)")
        .execute(&mut *lock_conn)
        .await
        .expect("acquire e2e rule set lock");

    let suffix = &Uuid::new_v4().to_string()[..8];
    let dataset_key = format!("test-e2e-epf-2020-{suffix}");
    let clone_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/admin/platform/statutory-rules/clone",
            &super_tok,
            &serde_json::json!({
                "source_rule_set_id": epf_source_id,
                "dataset_key": dataset_key,
                "effective_from": "2020-01-01",
                "effective_to": "2020-12-31",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("clone rule set");
    assert_eq!(clone_resp.status(), StatusCode::OK);
    let cloned_id = Uuid::parse_str(body_json(clone_resp).await["id"].as_str().unwrap()).unwrap();

    let verify_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/admin/platform/statutory-rules/{cloned_id}/verify"),
            &super_tok,
            &serde_json::json!({
                "effective_to": "2020-12-31",
                "source_url": "https://www.kwsp.gov.my/documents/third-schedule-2020.pdf",
                "source_version": "KWSP-2020-E2E",
                "source_sha256": "b".repeat(64),
                "verification_notes": "E2E governance smoke verify",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("verify rule set");
    assert_eq!(verify_resp.status(), StatusCode::OK);

    let retire_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/admin/platform/statutory-rules/{cloned_id}/retire"),
            &super_tok,
            &serde_json::json!({
                "reason": "E2E smoke cleanup",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("retire rule set");
    assert_eq!(retire_resp.status(), StatusCode::OK);
    cleanup_synthetic_rule_set(&pool, cloned_id).await;
    sqlx::query("SELECT pg_advisory_unlock(7492026999)")
        .execute(&mut *lock_conn)
        .await
        .expect("release e2e rule set lock");
    drop(lock_conn);

    // 3. Employee Onboarding & Form CP22 PDF
    let emp_no = format!("E2E-{suffix}");
    let emp_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/employees",
            &super_tok,
            &serde_json::json!({
                "employee_number": emp_no,
                "full_name": "Siti E2E Journey",
                "ic_number": "920202016666",
                "date_of_birth": "1992-02-02",
                "residency_status": "citizen",
                "department": "Housekeeping",
                "date_joined": "2024-01-01",
                "basic_salary": 260_000,
                "epf_category": "A",
                "payroll_group_id": group_id
            })
            .to_string(),
        ))
        .await
        .expect("create employee");
    assert_eq!(emp_resp.status(), StatusCode::OK);
    let emp_json = body_json(emp_resp).await;
    let emp_id = Uuid::parse_str(emp_json["employee"]["id"].as_str().unwrap()).unwrap();

    let cp22_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22/{emp_id}"),
            &finance_tok,
            "",
        ))
        .await
        .expect("download cp22");
    assert_eq!(cp22_resp.status(), StatusCode::OK);
    let cp22_pdf = body_bytes(cp22_resp).await;
    assert!(
        cp22_pdf.starts_with(b"%PDF-"),
        "expected Form CP22 PDF bytes"
    );

    // 4. Attendance -> Merit Late Assist & CSV Export
    sqlx::query(
        r#"INSERT INTO attendance_records (id, company_id, employee_id, check_in_at, check_out_at, method, status)
           VALUES
             ($1, $3, $4, '2026-11-10T01:30:00Z'::timestamptz, '2026-11-10T10:00:00Z'::timestamptz, 'qr_code', 'late'),
             ($2, $3, $4, '2026-11-12T04:00:00Z'::timestamptz, '2026-11-12T04:00:00Z'::timestamptz, 'manual', 'absent')"#,
    )
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(company_id)
    .bind(emp_id)
    .execute(&pool)
    .await
    .expect("seed attendance for merit & staging");

    let template_resp = app
        .clone()
        .oneshot(request("POST", "/api/merit/template", &admin_tok, ""))
        .await
        .expect("load merit template");
    assert_eq!(template_resp.status(), StatusCode::OK);

    let late_sugg = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/late-suggestions?month=2026-11",
            &admin_tok,
            "",
        ))
        .await
        .expect("late suggestions");
    assert_eq!(late_sugg.status(), StatusCode::OK);
    let sugg_rows = body_json(late_sugg).await;
    assert_eq!(sugg_rows[0]["late_minutes"], 30);
    let item_id = sugg_rows[0]["suggested_item_id"].as_str().unwrap();

    let rec_entry = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/merit/entries",
            &admin_tok,
            &serde_json::json!({
                "employee_id": emp_id,
                "item_id": item_id,
                "occurred_on": "2026-11-10",
                "quantity": 30,
                "note": "E2E late arrival"
            })
            .to_string(),
        ))
        .await
        .expect("record merit entry");
    assert_eq!(rec_entry.status(), StatusCode::OK);

    let late_sugg_after = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/late-suggestions?month=2026-11",
            &admin_tok,
            "",
        ))
        .await
        .expect("late suggestions after");
    assert_eq!(
        body_json(late_sugg_after).await[0]["already_recorded"],
        true
    );

    let merit_csv = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/merit/export?month=2026-11",
            &admin_tok,
            "",
        ))
        .await
        .expect("export merit csv");
    assert_eq!(merit_csv.status(), StatusCode::OK);
    assert!(
        String::from_utf8(body_bytes(merit_csv).await)
            .unwrap()
            .contains("Siti E2E Journey")
    );

    // 5. Attendance -> Payroll Unpaid-Absence Staging
    let staging_prev = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/payroll/attendance-staging?period_year=2026&period_month=11",
            &payroll_tok,
            "",
        ))
        .await
        .expect("attendance staging preview");
    assert_eq!(staging_prev.status(), StatusCode::OK);
    assert_eq!(body_json(staging_prev).await[0]["absent_days"], 1);

    let staging_apply = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll/attendance-staging/apply",
            &payroll_tok,
            &serde_json::json!({
                "period_year": 2026,
                "period_month": 11,
                "employee_ids": [emp_id]
            })
            .to_string(),
        ))
        .await
        .expect("apply attendance staging");
    assert_eq!(staging_apply.status(), StatusCode::OK);
    assert_eq!(body_json(staging_apply).await["staged_count"], 1);

    // 6. Approved Payroll Run, HRDF Levy Export & Balanced GL Journal (5035 / 2138)
    let run_id = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO payroll_runs (
            id, company_id, payroll_group_id, period_year, period_month,
            period_start, period_end, pay_date, tax_year, contribution_year, contribution_month,
            status, total_gross, total_net, total_employer_cost, employee_count
        )
        VALUES ($1, $2, $3, 2026, 11, '2026-11-01', '2026-11-30', '2026-11-28', 2026, 2026, 11,
                'approved', 260000, 250000, 260000, 1)"#,
    )
    .bind(run_id)
    .bind(company_id)
    .bind(group_id)
    .execute(&pool)
    .await
    .expect("seed approved run");

    // Liable wages = 260_000 - 10_000 = 250_000 -> 1% HRDF levy == 2_500 sen
    sqlx::query(
        r#"INSERT INTO payroll_items (
            id, payroll_run_id, employee_id, basic_salary, gross_salary, unpaid_leave_deduction, net_salary, employer_cost
        ) VALUES ($1, $2, $3, 260000, 260000, 10000, 250000, 260000)"#,
    )
    .bind(Uuid::new_v4())
    .bind(run_id)
    .bind(emp_id)
    .execute(&pool)
    .await
    .expect("seed payroll item");

    let hrdf_sum = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/reports/hrdf?year=2026&month=11",
            &finance_tok,
            "",
        ))
        .await
        .expect("hrdf summary");
    assert_eq!(hrdf_sum.status(), StatusCode::OK);
    let hrdf_json = body_json(hrdf_sum).await;
    assert_eq!(hrdf_json["total_liable_wages"], 250_000);
    assert_eq!(hrdf_json["total_levy"], 2_500);

    let hrdf_csv = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/reports/statutory/hrdf-export?year=2026&month=11",
            &finance_tok,
            "",
        ))
        .await
        .expect("hrdf export csv");
    assert_eq!(hrdf_csv.status(), StatusCode::OK);
    assert!(
        String::from_utf8(body_bytes(hrdf_csv).await)
            .unwrap()
            .contains("HRDF-E2E-01")
    );

    let journal = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/payroll/runs/{run_id}/journal-preview"),
            &finance_tok,
            "",
        ))
        .await
        .expect("journal preview");
    assert_eq!(journal.status(), StatusCode::OK);
    let journal_json = body_json(journal).await;
    assert_eq!(journal_json["balanced"], true);
    let jlines = journal_json["lines"].as_array().unwrap();
    assert!(
        jlines
            .iter()
            .any(|l| l["account_code"] == "5035" && l["amount"] == 2_500)
    );
    assert!(
        jlines
            .iter()
            .any(|l| l["account_code"] == "2138" && l["amount"] == 2_500)
    );

    // 7. Offboarding, Final Settlement, Encashment Staging & Form CP22A PDF
    let annual_lt = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO leave_types (id, company_id, name, default_days, is_paid) VALUES ($1, $2, 'Annual Leave', 14.0, TRUE)",
    )
    .bind(annual_lt)
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed annual leave");
    sqlx::query(
        "INSERT INTO leave_balances (id, employee_id, leave_type_id, year, entitled_days, carried_forward, taken_days, pending_days) VALUES ($1, $2, $3, 2026, 14.0, 0.0, 10.0, 0.0)",
    )
    .bind(Uuid::new_v4())
    .bind(emp_id)
    .bind(annual_lt)
    .execute(&pool)
    .await
    .expect("seed leave balance");

    // Resign in Dec 2026 (open period, since Nov 2026 was already approved above).
    let resign_resp = app
        .clone()
        .oneshot(request(
            "PUT",
            &format!("/api/employees/{emp_id}"),
            &hr_tok,
            r#"{"date_resigned":"2026-12-15","resignation_reason":"Relocation"}"#,
        ))
        .await
        .expect("set resignation date");
    assert_eq!(resign_resp.status(), StatusCode::OK);

    let settle_prev = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/employees/{emp_id}/final-settlement"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("preview settlement");
    assert_eq!(settle_prev.status(), StatusCode::OK);
    let before_gross = body_json(settle_prev).await["estimated_gross_settlement_sen"]
        .as_i64()
        .unwrap();

    let stage_enc = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/employees/{emp_id}/final-settlement/stage"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("stage encashment");
    assert_eq!(stage_enc.status(), StatusCode::OK);
    assert_eq!(body_json(stage_enc).await["amount_sen"], 30_000);

    let settle_after = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/employees/{emp_id}/final-settlement"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("preview settlement after");
    let after_json = body_json(settle_after).await;
    assert_eq!(after_json["checklist"]["encashment_already_staged"], true);
    assert_eq!(after_json["estimated_gross_settlement_sen"], before_gross);

    let cp22a_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22a/{emp_id}"),
            &finance_tok,
            "",
        ))
        .await
        .expect("download cp22a");
    assert_eq!(cp22a_resp.status(), StatusCode::OK);
    let cp22a_pdf = body_bytes(cp22a_resp).await;
    assert!(
        cp22a_pdf.starts_with(b"%PDF-"),
        "expected Form CP22A PDF bytes"
    );

    // 8. HR Compliance Alerts & Scheduled Worker Deduplication
    let prob_emp = seed_employee(&pool, company_id, Some(group_id), 300_000).await;
    let due_soon = OffsetDateTime::now_utc().date() + Duration::days(7);
    sqlx::query("UPDATE employees SET probation_end = $1, confirmation_date = NULL WHERE id = $2")
        .bind(due_soon)
        .bind(prob_emp)
        .execute(&pool)
        .await
        .expect("set probation due");

    let alerts_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/dashboard/hr-alerts?days=30",
            &hr_tok,
            "",
        ))
        .await
        .expect("hr alerts");
    assert_eq!(alerts_resp.status(), StatusCode::OK);
    assert!(
        body_json(alerts_resp).await["ending_probations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["employee_id"] == prob_emp.to_string())
    );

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

    dashboard_service::dispatch_scheduled_compliance_alerts(&pool)
        .await
        .expect("dispatch scheduled compliance alerts");
    let count_first: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM notifications WHERE company_id = $1 AND user_id = $2 AND entity_id = $3 AND notification_type LIKE 'compliance_probation_%'",
    )
    .bind(company_id)
    .bind(admin_uid)
    .bind(prob_emp)
    .fetch_one(&pool)
    .await
    .expect("count notifications");
    assert_eq!(count_first, 1);

    dashboard_service::dispatch_scheduled_compliance_alerts(&pool)
        .await
        .expect("deduplicated second dispatch");
    let count_second: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM notifications WHERE company_id = $1 AND user_id = $2 AND entity_id = $3 AND notification_type LIKE 'compliance_probation_%'",
    )
    .bind(company_id)
    .bind(admin_uid)
    .bind(prob_emp)
    .fetch_one(&pool)
    .await
    .expect("count after dedupe");
    assert_eq!(count_second, 1);
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(COMPLIANCE_ALERT_LOCK_KEY)
        .execute(&mut *compliance_lock)
        .await
        .expect("unlock compliance dispatch");
}
