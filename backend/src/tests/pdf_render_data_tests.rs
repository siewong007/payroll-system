//! RBAC, PDPA masking, batch-cap, and shared-crate parity tests for `/render-data` PDF endpoints.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use tower::ServiceExt;
use uuid::Uuid;

use crate::core::auth::create_token;
use crate::services::{pdf_helpers, session_service};
use crate::tests::route_auth_tests::{JWT_SECRET, app_for, token_for};
use crate::tests::support::{seed_company, seed_payroll_group, seed_user, skip_if_no_db};

fn authed_get(uri: &str, token: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "203.0.113.10")
        .header(header::USER_AGENT, "PdfRenderDataTest/1.0")
        .body(Body::empty())
        .expect("build get request")
}

struct SeededRenderFixture {
    company_id: Uuid,
    run_id: Uuid,
    emp_a: Uuid,
    item_a: Uuid,
    emp_a_token: String,
    emp_b_token: String,
    payroll_admin_token: String,
    finance_token: String,
    other_company_token: String,
}

async fn seed_render_fixture(pool: &sqlx::PgPool) -> SeededRenderFixture {
    let company_id = seed_company(pool).await;
    let group_id = seed_payroll_group(pool, company_id).await;
    let reviewer_id = seed_user(pool, company_id, "admin").await;
    let other_company_id = seed_company(pool).await;

    sqlx::query(
        "UPDATE companies
         SET payslip_mask_sensitive = true,
             payslip_pdf_password_mode = 'ic_last6'
         WHERE id = $1",
    )
    .bind(company_id)
    .execute(pool)
    .await
    .expect("configure pdpa masking & password mode");

    let emp_a = Uuid::new_v4();
    let emp_b = Uuid::new_v4();
    let user_a = seed_user(pool, company_id, "employee").await;
    let user_b = seed_user(pool, company_id, "employee").await;

    sqlx::query(
        r#"INSERT INTO employees (
               id, company_id, payroll_group_id, employee_number, full_name,
               ic_number, bank_name, bank_account_number, date_joined, date_of_birth,
               basic_salary, epf_category, date_resigned
           ) VALUES
               ($1, $3, $4, 'EMP-RD-A', 'Aisyah Render',
                '900102-14-5678', 'Maybank', '112233445566', '2020-01-01', '1990-01-02',
                500000, 'A', '2026-10-31'),
               ($2, $3, $4, 'EMP-RD-B', 'Bala Render',
                '910202-10-6622', 'CIMB', '998877665544', '2021-03-01', '1991-02-02',
                400000, 'A', NULL)"#,
    )
    .bind(emp_a)
    .bind(emp_b)
    .bind(company_id)
    .bind(group_id)
    .execute(pool)
    .await
    .expect("insert two employees");

    sqlx::query("UPDATE users SET employee_id = $1 WHERE id = $2")
        .bind(emp_a)
        .bind(user_a)
        .execute(pool)
        .await
        .expect("link user_a");
    sqlx::query("UPDATE users SET employee_id = $1 WHERE id = $2")
        .bind(emp_b)
        .bind(user_b)
        .execute(pool)
        .await
        .expect("link user_b");

    let run_id = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO payroll_runs (
               id, company_id, payroll_group_id, period_year, period_month,
               period_start, period_end, pay_date, status, employee_count,
               total_gross, total_net,
               total_epf_employee, total_epf_employer,
               total_socso_employee, total_socso_employer,
               total_eis_employee, total_eis_employer,
               total_pcb, total_zakat, total_employer_cost,
               processed_by, approved_by
           ) VALUES (
               $1, $2, $3, 2026, 4,
               '2026-04-01', '2026-04-30', '2026-04-30', 'approved', 2,
               900000, 775000,
               99000, 108000,
               3500, 12000,
               1400, 1400,
               20100, 1000, 1021400,
               $4, $4
           )"#,
    )
    .bind(run_id)
    .bind(company_id)
    .bind(group_id)
    .bind(reviewer_id)
    .execute(pool)
    .await
    .expect("insert payroll run");

    let item_a = Uuid::new_v4();
    let item_b = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO payroll_items (
               id, payroll_run_id, employee_id,
               bank_name, bank_account_number,
               basic_salary, gross_salary, total_allowances, total_overtime,
               total_bonus, total_commission, total_claims,
               epf_employee, epf_employer, socso_employee, socso_employer,
               eis_employee, eis_employer, pcb_amount, cp38_amount, zakat_amount,
               total_deductions, net_salary, employer_cost,
               ytd_gross, ytd_epf_employee, ytd_pcb, ytd_cp38,
               ytd_socso_employee, ytd_eis_employee, ytd_zakat, ytd_net
           ) VALUES
               ($1, $3, $4,
                'Maybank', '112233445566',
                500000, 500000, 0, 0, 0, 0, 0,
                55000, 60000, 1975, 6800, 790, 790, 12000, 0, 500,
                70265, 429735, 567590,
                500000, 55000, 12000, 0, 1975, 790, 500, 429735),
               ($2, $3, $5,
                'CIMB', '998877665544',
                400000, 400000, 0, 0, 0, 0, 0,
                44000, 48000, 1525, 5200, 610, 610, 8100, 0, 500,
                54735, 345265, 453810,
                400000, 44000, 8100, 0, 1525, 610, 500, 345265)"#,
    )
    .bind(item_a)
    .bind(item_b)
    .bind(run_id)
    .bind(emp_a)
    .bind(emp_b)
    .execute(pool)
    .await
    .expect("insert payroll items");

    let (sess_a, _) = session_service::create_session(pool, user_a, None, None)
        .await
        .expect("session a");
    let emp_a_token = create_token(
        user_a,
        "emp-a@example.invalid",
        &["employee".into()],
        Some(company_id),
        Some(emp_a),
        sess_a,
        JWT_SECRET,
        1,
    )
    .expect("token a");

    let (sess_b, _) = session_service::create_session(pool, user_b, None, None)
        .await
        .expect("session b");
    let emp_b_token = create_token(
        user_b,
        "emp-b@example.invalid",
        &["employee".into()],
        Some(company_id),
        Some(emp_b),
        sess_b,
        JWT_SECRET,
        1,
    )
    .expect("token b");

    let payroll_admin_token = token_for(pool, company_id, "payroll_admin").await;
    let finance_token = token_for(pool, company_id, "finance").await;
    let other_company_token = token_for(pool, other_company_id, "super_admin").await;

    SeededRenderFixture {
        company_id,
        run_id,
        emp_a,
        item_a,
        emp_a_token,
        emp_b_token,
        payroll_admin_token,
        finance_token,
        other_company_token,
    }
}

#[tokio::test]
async fn render_data_enforces_pdpa_masking_password_derivation_and_parity() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let fx = seed_render_fixture(&pool).await;
    let app = app_for(pool.clone()).await;

    // 1. Portal caller receives PDPA-masked IC & bank account plus pre-derived PDF password + no-store
    let res = app
        .clone()
        .oneshot(authed_get(
            &format!("/api/portal/payslips/{}/render-data", fx.item_a),
            &fx.emp_a_token,
        ))
        .await
        .expect("portal payslip render-data");
    assert_eq!(res.status(), StatusCode::OK);
    let cache_ctrl = res
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(cache_ctrl.contains("no-store"));

    let body = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .expect("body bytes");
    let payload: payroll_pdf::PayslipRenderPayload =
        serde_json::from_slice(&body).expect("deserialize payslip render payload");

    assert_eq!(payload.data.ic_number.as_deref(), Some("******-**-5678"));
    assert_eq!(
        payload.data.bank_account_number.as_deref(),
        Some("********5566")
    );
    assert_eq!(payload.pdf_user_password.as_deref(), Some("145678"));
    assert!(!String::from_utf8_lossy(&body).contains("900102-14-5678"));
    assert!(!String::from_utf8_lossy(&body).contains("112233445566"));

    // Rendering through shared payroll_pdf produces AES-256 PDF encrypted with "145678"
    let pdf_bytes = payroll_pdf::render_payslip_pdf(&payload, pdf_helpers::host_font_set(), None)
        .expect("render portal payslip via shared crate");
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    let mut locked = lopdf::Document::load_mem(&pdf_bytes).expect("load encrypted pdf");
    assert!(locked.decrypt("000000").is_err());
    locked
        .decrypt("145678")
        .expect("decrypt with derived password");

    // 2. Wrong employee on portal gets 404; cross-tenant admin gets 404
    let wrong_emp = app
        .clone()
        .oneshot(authed_get(
            &format!("/api/portal/payslips/{}/render-data", fx.item_a),
            &fx.emp_b_token,
        ))
        .await
        .expect("wrong portal employee");
    assert_eq!(wrong_emp.status(), StatusCode::NOT_FOUND);

    let cross_tenant = app
        .clone()
        .oneshot(authed_get(
            &format!(
                "/api/payroll/runs/{}/items/{}/payslip-render-data",
                fx.run_id, fx.emp_a
            ),
            &fx.other_company_token,
        ))
        .await
        .expect("cross tenant");
    assert_eq!(cross_tenant.status(), StatusCode::NOT_FOUND);

    // 3. Employee cannot hit admin statutory/payroll render-data endpoints
    let forbidden = app
        .clone()
        .oneshot(authed_get(
            &format!("/api/payroll/runs/{}/payslips/render-data", fx.run_id),
            &fx.emp_a_token,
        ))
        .await
        .expect("employee blocked from payroll render-data");
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    // 4. Bulk payslips render-data respects max_items cap before returning items
    let capped = app
        .clone()
        .oneshot(authed_get(
            &format!(
                "/api/payroll/runs/{}/payslips/render-data?max_items=1",
                fx.run_id
            ),
            &fx.payroll_admin_token,
        ))
        .await
        .expect("capped bulk payslips render-data");
    assert_eq!(capped.status(), StatusCode::OK);
    let capped_json: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(capped.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(capped_json["exceeds_cap"], true);
    assert_eq!(capped_json["total_count"], 2);
    assert!(capped_json["payload"].is_null());

    // 5. Batch EA render-data respects max_items cap and returns all items when within cap
    let ea_capped = app
        .clone()
        .oneshot(authed_get(
            "/api/reports/ea-form/batch-render-data?year=2026&max_items=1",
            &fx.finance_token,
        ))
        .await
        .expect("capped batch ea render-data");
    assert_eq!(ea_capped.status(), StatusCode::OK);
    let ea_capped_json: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(ea_capped.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ea_capped_json["exceeds_cap"], true);
    assert_eq!(ea_capped_json["total_count"], 2);
    assert_eq!(ea_capped_json["items"].as_array().unwrap().len(), 0);

    // 6. Form E, CP22, CP22A, and portal EA render-data endpoints succeed for authorized callers
    for (uri, tok) in [
        (
            "/api/reports/form-e/render-data?year=2026",
            &fx.finance_token,
        ),
        (
            &format!("/api/reports/cp22/{}/render-data", fx.emp_a),
            &fx.finance_token,
        ),
        (
            &format!("/api/reports/cp22a/{}/render-data?year=2026", fx.emp_a),
            &fx.finance_token,
        ),
        (
            &format!(
                "/api/reports/ea-form/render-data?year=2026&employee_id={}",
                fx.emp_a
            ),
            &fx.finance_token,
        ),
        ("/api/portal/ea-form/render-data?year=2026", &fx.emp_a_token),
    ] {
        let resp = app
            .clone()
            .oneshot(authed_get(uri, tok))
            .await
            .expect("render-data call");
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "expected 200 for {uri} (company {})",
            fx.company_id
        );
    }
}
