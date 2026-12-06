use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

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
async fn leave_types_crud_enforces_permissions_system_protection_and_safe_delete() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let emp_tok = token_for(&pool, company_id, "employee").await;
    let (admin_tok, _) = token_and_user_for(&pool, company_id, "admin").await;
    let emp_id = seed_employee(&pool, company_id, None, 400_000).await;
    let app = app_for(pool.clone()).await;

    // Non-manager cannot create leave type
    let denied = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/leave-types",
            &emp_tok,
            r#"{"name":"Study Leave","default_days":5,"is_paid":true}"#,
        ))
        .await
        .expect("denied create");
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    // Seed a system leave type inside company to verify rename/delete guard
    let sys_id = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO leave_types (id, company_id, name, default_days, is_paid, is_active, is_system)
           VALUES ($1, $2, 'Annual Leave', 14.0, TRUE, TRUE, TRUE)"#,
    )
    .bind(sys_id)
    .bind(company_id)
    .execute(&pool)
    .await
    .expect("seed system leave type");

    let rename_sys = app
        .clone()
        .oneshot(request(
            "PUT",
            &format!("/api/leave-types/{sys_id}"),
            &admin_tok,
            r#"{"name":"Renamed Annual"}"#,
        ))
        .await
        .expect("rename sys");
    assert_eq!(rename_sys.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let delete_sys = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/api/leave-types/{sys_id}"),
            &admin_tok,
            "",
        ))
        .await
        .expect("delete sys");
    assert_eq!(delete_sys.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Create two custom leave types
    let create_unused = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/leave-types",
            &admin_tok,
            r#"{"name":"Sabbatical","description":"Extended study","default_days":"10.5","is_paid":false,"max_carry_forward":"2.0","carry_forward_expiry_months":6}"#,
        ))
        .await
        .expect("create unused");
    assert_eq!(create_unused.status(), StatusCode::OK);
    let unused_json = body_json(create_unused).await;
    let unused_id = unused_json["id"].as_str().expect("unused id").to_string();

    // Duplicate name rejected with 409
    let dup = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/leave-types",
            &admin_tok,
            r#"{"name":"Sabbatical","default_days":"5","is_paid":true}"#,
        ))
        .await
        .expect("dup");
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // Unused type hard-deletes
    let del_unused = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/api/leave-types/{unused_id}"),
            &admin_tok,
            "",
        ))
        .await
        .expect("delete unused");
    assert_eq!(del_unused.status(), StatusCode::OK);
    assert_eq!(body_json(del_unused).await["deleted"], true);

    // Referenced type deactivates instead of deleting
    let create_ref = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/leave-types",
            &admin_tok,
            r#"{"name":"Marriage Leave","default_days":3,"is_paid":true}"#,
        ))
        .await
        .expect("create ref");
    assert_eq!(create_ref.status(), StatusCode::OK);
    let ref_id =
        Uuid::parse_str(body_json(create_ref).await["id"].as_str().expect("ref id")).expect("uuid");

    sqlx::query(
        r#"INSERT INTO leave_balances (employee_id, leave_type_id, year, entitled_days)
           VALUES ($1, $2, 2026, 3.0)"#,
    )
    .bind(emp_id)
    .bind(ref_id)
    .execute(&pool)
    .await
    .expect("seed leave balance ref");

    let del_ref = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/api/leave-types/{ref_id}"),
            &admin_tok,
            "",
        ))
        .await
        .expect("deactivate ref");
    assert_eq!(del_ref.status(), StatusCode::OK);
    assert_eq!(body_json(del_ref).await["deactivated"], true);

    // include_inactive=true surfaces deactivated type
    let list_all = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/leave-types?include_inactive=true",
            &admin_tok,
            "",
        ))
        .await
        .expect("list all");
    assert_eq!(list_all.status(), StatusCode::OK);
    assert!(
        body_json(list_all)
            .await
            .as_array()
            .expect("array")
            .iter()
            .any(|lt| lt["id"].as_str() == Some(&ref_id.to_string()) && lt["is_active"] == false)
    );
}

#[tokio::test]
async fn payroll_groups_crud_protects_last_active_and_references() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let first_group_id = seed_payroll_group(&pool, company_id).await;
    let hr_tok = token_for(&pool, company_id, "hr_manager").await;
    let (payroll_tok, _) = token_and_user_for(&pool, company_id, "payroll_admin").await;
    let app = app_for(pool.clone()).await;

    // hr_manager without ManagePayrollDraft gets 403 on write
    let denied = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll-groups",
            &hr_tok,
            r#"{"name":"Exec Monthly","cutoff_day":25,"payment_day":28}"#,
        ))
        .await
        .expect("denied group create");
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    // Cannot deactivate or delete the last remaining active payroll group
    let deactivate_last = app
        .clone()
        .oneshot(request(
            "PUT",
            &format!("/api/payroll-groups/{first_group_id}"),
            &payroll_tok,
            r#"{"is_active":false}"#,
        ))
        .await
        .expect("deactivate last");
    assert_eq!(deactivate_last.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let delete_last = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/api/payroll-groups/{first_group_id}"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("delete last");
    assert_eq!(delete_last.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Create second group
    let created_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll-groups",
            &payroll_tok,
            r#"{"name":"Executive Bi-Weekly","description":"Senior team","cutoff_day":20,"payment_day":25}"#,
        ))
        .await
        .expect("create group");
    assert_eq!(created_resp.status(), StatusCode::OK);
    let created_id = body_json(created_resp).await["id"]
        .as_str()
        .expect("group id")
        .to_string();

    // Case-insensitive duplicate rejected with 409
    let dup = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/payroll-groups",
            &payroll_tok,
            r#"{"name":"executive bi-weekly","cutoff_day":20,"payment_day":25}"#,
        ))
        .await
        .expect("dup group");
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // Update second group
    let updated_resp = app
        .clone()
        .oneshot(request(
            "PUT",
            &format!("/api/payroll-groups/{created_id}"),
            &payroll_tok,
            r#"{"cutoff_day":22,"payment_day":27}"#,
        ))
        .await
        .expect("update group");
    assert_eq!(updated_resp.status(), StatusCode::OK);
    assert_eq!(body_json(updated_resp).await["cutoff_day"], 22);

    // Unused second group hard-deletes while first remains active
    let del_unused = app
        .clone()
        .oneshot(request(
            "DELETE",
            &format!("/api/payroll-groups/{created_id}"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("delete unused group");
    assert_eq!(del_unused.status(), StatusCode::OK);
    assert_eq!(body_json(del_unused).await["deleted"], true);
}

#[tokio::test]
async fn cp22_and_cp22a_export_valid_pdfs_with_resignation_and_permission_guards() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let emp_tok = token_for(&pool, company_id, "employee").await;
    let hr_tok = token_for(&pool, company_id, "hr_manager").await;
    let payroll_tok = token_for(&pool, company_id, "payroll_admin").await;

    let active_emp = seed_employee(&pool, company_id, None, 450_000).await;
    let resigned_emp = seed_employee(&pool, company_id, None, 520_000).await;
    let archived_emp = seed_employee(&pool, company_id, None, 380_000).await;

    sqlx::query(
        "UPDATE employees SET date_resigned = DATE '2026-11-30', resignation_reason = 'Career progression' WHERE id = $1",
    )
    .bind(resigned_emp)
    .execute(&pool)
    .await
    .expect("set resignation date");

    sqlx::query("UPDATE employees SET archived_at = NOW(), is_active = FALSE WHERE id = $1")
        .bind(archived_emp)
        .execute(&pool)
        .await
        .expect("archive employee");

    let app = app_for(pool).await;

    // Permission check
    let denied = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22/{active_emp}"),
            &emp_tok,
            "",
        ))
        .await
        .expect("denied cp22");
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    // CP22 PDF download succeeds for active employee
    let cp22_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22/{active_emp}"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("cp22 resp");
    assert_eq!(cp22_resp.status(), StatusCode::OK);
    assert_eq!(
        cp22_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/pdf")
    );
    let pdf = body_bytes(cp22_resp).await;
    assert!(pdf.starts_with(b"%PDF-"));

    // CP22A requires resignation date
    let missing_resign = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22a/{active_emp}"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("missing resign");
    assert_eq!(missing_resign.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // CP22A succeeds for resigned employee even with zero runs in that year
    let cp22a_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22a/{resigned_emp}?year=2026"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("cp22a resp");
    assert_eq!(cp22a_resp.status(), StatusCode::OK);
    let pdf_a = body_bytes(cp22a_resp).await;
    assert!(pdf_a.starts_with(b"%PDF-"));

    // Non-admin receives 404 on archived employee
    let archived_resp = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22/{archived_emp}"),
            &hr_tok,
            "",
        ))
        .await
        .expect("archived hr cp22");
    assert_eq!(archived_resp.status(), StatusCode::FORBIDDEN); // hr_manager lacks ViewStatutoryExports
    let archived_payroll = app
        .clone()
        .oneshot(request(
            "GET",
            &format!("/api/reports/cp22/{archived_emp}"),
            &payroll_tok,
            "",
        ))
        .await
        .expect("archived payroll cp22");
    assert_eq!(archived_payroll.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn dashboard_hr_alerts_returns_probations_and_scopes_documents_by_permission() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let exec_tok = token_for(&pool, company_id, "exec").await; // has ViewEmployees, lacks ViewDocuments
    let hr_tok = token_for(&pool, company_id, "hr_manager").await; // has ViewEmployees + ViewDocuments + ManageEmployees

    let prob_emp = seed_employee(&pool, company_id, None, 350_000).await;
    let confirmed_emp = seed_employee(&pool, company_id, None, 350_000).await;

    let today = OffsetDateTime::now_utc().date();
    let due_soon = today + Duration::days(10);
    sqlx::query("UPDATE employees SET probation_end = $1, confirmation_date = NULL WHERE id = $2")
        .bind(due_soon)
        .bind(prob_emp)
        .execute(&pool)
        .await
        .expect("set probation due");
    sqlx::query("UPDATE employees SET probation_end = $1, confirmation_date = $2 WHERE id = $3")
        .bind(due_soon)
        .bind(today)
        .bind(confirmed_emp)
        .execute(&pool)
        .await
        .expect("set confirmed emp");

    let doc_id = Uuid::new_v4();
    let conf_doc_id = Uuid::new_v4();
    sqlx::query(
        r#"INSERT INTO documents (
            id, company_id, employee_id, title, file_name, file_url, mime_type,
            status, expiry_date, is_confidential
        )
        VALUES
          ($1, $3, $4, 'Work Permit', 'permit.pdf', '/api/uploads/permit.pdf', 'application/pdf', 'active', $5, FALSE),
          ($2, $3, $4, 'Confidential Medical', 'med.pdf', '/api/uploads/med.pdf', 'application/pdf', 'active', $5, TRUE)"#,
    )
    .bind(doc_id)
    .bind(conf_doc_id)
    .bind(company_id)
    .bind(prob_emp)
    .bind(due_soon)
    .execute(&pool)
    .await
    .expect("insert expiring documents");

    let app = app_for(pool).await;

    // exec sees probation alert and public doc, but NOT confidential document (lacks ManageEmployees)
    let exec_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/dashboard/hr-alerts?days=30",
            &exec_tok,
            "",
        ))
        .await
        .expect("exec alerts");
    assert_eq!(exec_resp.status(), StatusCode::OK);
    let exec_json = body_json(exec_resp).await;
    let exec_docs = exec_json["expiring_documents"].as_array().expect("docs");
    assert!(
        exec_docs
            .iter()
            .any(|d| d["id"].as_str() == Some(&doc_id.to_string()))
    );
    assert!(
        !exec_docs
            .iter()
            .any(|d| d["id"].as_str() == Some(&conf_doc_id.to_string())),
        "confidential document must stay hidden from exec"
    );
    let prob_list = exec_json["ending_probations"].as_array().expect("probs");
    assert!(
        prob_list
            .iter()
            .any(|p| p["employee_id"].as_str() == Some(&prob_emp.to_string()))
    );
    assert!(
        !prob_list
            .iter()
            .any(|p| p["employee_id"].as_str() == Some(&confirmed_emp.to_string())),
        "confirmed employee must not appear"
    );

    // hr_manager sees probation alert AND both expiring documents (including confidential)
    let hr_resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/dashboard/hr-alerts?days=30",
            &hr_tok,
            "",
        ))
        .await
        .expect("hr alerts");
    assert_eq!(hr_resp.status(), StatusCode::OK);
    let hr_json = body_json(hr_resp).await;
    let hr_docs = hr_json["expiring_documents"].as_array().expect("docs");
    assert!(
        hr_docs
            .iter()
            .any(|d| d["id"].as_str() == Some(&doc_id.to_string()))
    );
    assert!(
        hr_docs
            .iter()
            .any(|d| d["id"].as_str() == Some(&conf_doc_id.to_string()))
    );
}
