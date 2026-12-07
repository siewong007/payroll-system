//! Wave 4 integration tests:
//! - 4A: Portal My Documents, document editing/clear flags, category CRUD & expiring alert,
//!   employee initial salary history + edit effective date/reason + account provisioning,
//!   bulk import payroll-group name lookup + one-time credentials CSV, code setup effective dates.
//! - 4B: Approval filters + bulk action, recurring holiday single-year exception + calendar leaves,
//!   `ViewMerit` read-only RBAC + bulk merit recording.
//! - 4C: Letters v2 (13 merge vars, CC/BCC/reply_to/attachment ownership, bulk send, log filters, retry)
//!   & Notifications/Push v2 (category/offset filter, delete, channel preferences, push device list/revoke).
//! - 4D: Backup v1.2 lossless roundtrip + async import job (`import-async` -> `GET /api/jobs/{id}`),
//!   and Platform Audit Trail (`super_admin` scope, search, CSV formula neutralization + JSON export).

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::core::auth::create_token;
use crate::core::datetime::ymd;
use crate::services::backup_service::{export_company, import_company};
use crate::services::{merit_catalog, merit_service, notification_service, session_service};
use crate::tests::route_auth_tests::{JWT_SECRET, app_for, token_and_user_for, token_for};
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

async fn send_req(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>, axum::http::HeaderMap) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "203.0.113.44")
        .header(header::USER_AGENT, "Wave4IntegrationTest/1.0");

    let req = match body {
        Some(v) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(v.to_string()))
            .expect("build json request"),
        None => builder.body(Body::empty()).expect("build empty request"),
    };

    let resp = app.clone().oneshot(req).await.expect("oneshot request");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("read response body")
        .to_vec();
    (status, bytes, headers)
}

async fn send_multipart(
    app: &axum::Router,
    uri: &str,
    token: &str,
    boundary: &str,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "203.0.113.44")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("build multipart request");

    let resp = app.clone().oneshot(req).await.expect("oneshot multipart");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("read multipart response")
        .to_vec();
    (status, bytes)
}

fn multipart_csv_body(boundary: &str, filename: &str, csv_text: &str) -> Vec<u8> {
    format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: text/csv\r\n\r\n{csv_text}\r\n--{boundary}--\r\n"
    )
    .into_bytes()
}

fn multipart_backup_body(
    boundary: &str,
    backup_json: &str,
    company_id: Option<Uuid>,
    actor_password: &str,
) -> Vec<u8> {
    let mut s = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"backup.json\"\r\nContent-Type: application/json\r\n\r\n{backup_json}\r\n"
    );
    if let Some(cid) = company_id {
        s.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"company_id\"\r\n\r\n{cid}\r\n"
        ));
    }
    s.push_str(&format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"actor_password\"\r\n\r\n{actor_password}\r\n--{boundary}--\r\n"
    ));
    s.into_bytes()
}

async fn token_for_linked_employee(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    role: &str,
) -> (String, Uuid) {
    let user_id = seed_user(pool, company_id, role).await;
    sqlx::query("UPDATE users SET employee_id = $2 WHERE id = $1")
        .bind(user_id)
        .bind(employee_id)
        .execute(pool)
        .await
        .expect("link employee_id to user");
    let (session_id, _) = session_service::create_session(pool, user_id, None, None)
        .await
        .expect("create session");
    let token = create_token(
        user_id,
        "portal-emp@example.invalid",
        &[role.to_string()],
        Some(company_id),
        Some(employee_id),
        session_id,
        JWT_SECRET,
        1,
    )
    .expect("create jwt");
    (token, user_id)
}

#[tokio::test]
async fn wave4a_documents_employees_import_and_code_setup() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision defaults");

    let pg_id = seed_payroll_group(&pool, company_id).await;
    sqlx::query("UPDATE payroll_groups SET name = 'Monthly Ops Team' WHERE id = $1")
        .bind(pg_id)
        .execute(&pool)
        .await
        .expect("name payroll group");

    let emp_a = seed_employee(&pool, company_id, Some(pg_id), 450_000).await;
    let emp_b = seed_employee(&pool, company_id, Some(pg_id), 450_000).await;
    let (emp_a_token, _) = token_for_linked_employee(&pool, company_id, emp_a, "employee").await;
    let admin_token = token_for(&pool, company_id, "admin").await;
    let payroll_admin_token = token_for(&pool, company_id, "payroll_admin").await;
    let app = app_for(pool.clone()).await;

    // 1. Document category CRUD (referenced -> deactivated; unused -> deleted)
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/documents/categories",
        &admin_token,
        Some(json!({ "name": "Work Permits Test", "description": "Foreign pass" })),
    )
    .await;
    assert!(st.is_success(), "create category failed: {st}");
    let cat_used: Value = serde_json::from_slice(&bytes).unwrap();
    let cat_used_id = cat_used["id"].as_str().unwrap().to_string();

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/documents/categories",
        &admin_token,
        Some(json!({ "name": "Unused Cat Test" })),
    )
    .await;
    assert!(st.is_success(), "create unused category failed: {st}");
    let cat_unused_id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (st, _, _) = send_req(
        &app,
        "PUT",
        &format!("/api/documents/categories/{cat_used_id}"),
        &admin_token,
        Some(json!({ "name": "Work Permits Renamed" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 2. Create documents for portal scoping + expiry alert + editing with clear_* flags
    let today = time::OffsetDateTime::now_utc().date();
    let soon = (today + time::Duration::days(10)).to_string();
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/documents",
        &admin_token,
        Some(json!({
            "employee_id": emp_a,
            "category_id": cat_used_id,
            "title": "Emp A Passport",
            "file_name": "passport.pdf",
            "file_url": "https://example.invalid/passport-a.pdf",
            "expiry_date": soon
        })),
    )
    .await;
    assert!(st.is_success(), "create doc_a failed: {st}");
    let doc_a_id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/documents",
        &admin_token,
        Some(json!({
            "title": "Company Handbook",
            "file_name": "handbook.pdf",
            "file_url": "https://example.invalid/handbook.pdf"
        })),
    )
    .await;
    assert!(st.is_success(), "create company doc failed: {st}");
    let _doc_company_id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (st, _, _) = send_req(
        &app,
        "POST",
        "/api/documents",
        &admin_token,
        Some(json!({
            "employee_id": emp_b,
            "title": "Emp B Confidential",
            "file_name": "secret.pdf",
            "file_url": "https://example.invalid/secret-b.pdf"
        })),
    )
    .await;
    assert!(st.is_success(), "create doc_b failed: {st}");

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/documents",
        &admin_token,
        Some(json!({
            "employee_id": emp_a,
            "title": "Emp A Old Draft",
            "file_name": "old.pdf",
            "file_url": "https://example.invalid/old.pdf"
        })),
    )
    .await;
    assert!(st.is_success(), "create archived doc failed: {st}");
    let doc_archived_id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (st, _, _) = send_req(
        &app,
        "PUT",
        &format!("/api/documents/{doc_archived_id}"),
        &admin_token,
        Some(json!({ "status": "archived" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Expiring summary sees Emp A Passport
    let (st, bytes, _) = send_req(&app, "GET", "/api/documents/expiring", &admin_token, None).await;
    assert_eq!(st, StatusCode::OK);
    let expiring: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert!(expiring.iter().any(|d| d["id"] == doc_a_id));

    // Portal /portal/documents sees active personal + company-wide docs, excludes B & archived
    let (st, bytes, _) = send_req(&app, "GET", "/api/portal/documents", &emp_a_token, None).await;
    assert_eq!(st, StatusCode::OK);
    let portal_docs: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    let titles: Vec<&str> = portal_docs
        .iter()
        .filter_map(|d| d["title"].as_str())
        .collect();
    assert!(titles.contains(&"Emp A Passport"));
    assert!(titles.contains(&"Company Handbook"));
    assert!(!titles.contains(&"Emp B Confidential"));
    assert!(!titles.contains(&"Emp A Old Draft"));

    // Clear expiry_date via PUT with clear_expiry_date: true
    let (st, bytes, _) = send_req(
        &app,
        "PUT",
        &format!("/api/documents/{doc_a_id}"),
        &admin_token,
        Some(json!({ "title": "Emp A Passport Renewed", "clear_expiry_date": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let updated_doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(updated_doc["title"], "Emp A Passport Renewed");
    assert!(updated_doc["expiry_date"].is_null());

    // Delete referenced vs unused document category
    let (st, bytes, _) = send_req(
        &app,
        "DELETE",
        &format!("/api/documents/categories/{cat_used_id}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["deactivated"],
        true
    );

    let (st, bytes, _) = send_req(
        &app,
        "DELETE",
        &format!("/api/documents/categories/{cat_unused_id}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["deleted"],
        true
    );

    // 3. Employee initial salary_history + edit salary_effective_date / reason + provision-account
    let emp_email = format!("newbie-{}@example.invalid", Uuid::new_v4());
    let emp_num = format!("W4E{}", &Uuid::new_v4().to_string()[..6]);
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/employees",
        &payroll_admin_token,
        Some(json!({
            "employee_number": emp_num,
            "full_name": "Wave4 Employee",
            "date_joined": "2026-01-05",
            "basic_salary": 500_000
        })),
    )
    .await;
    assert!(st.is_success(), "create employee failed: {st}");
    let created_emp: Value = serde_json::from_slice(&bytes).unwrap();
    let created_emp_id = Uuid::parse_str(
        created_emp["employee"]["id"]
            .as_str()
            .or_else(|| created_emp["id"].as_str())
            .unwrap(),
    )
    .unwrap();

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        &format!("/api/employees/{created_emp_id}/salary-history"),
        &payroll_admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let history: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["change_type"], "new_hire");

    let (st, _, _) = send_req(
        &app,
        "PUT",
        &format!("/api/employees/{created_emp_id}"),
        &payroll_admin_token,
        Some(json!({
            "email": emp_email,
            "basic_salary": 550_000,
            "salary_effective_date": "2026-04-01",
            "salary_change_reason": "Annual confirmation increment"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        &format!("/api/employees/{created_emp_id}/salary-history"),
        &payroll_admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let history_after: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(history_after.len(), 2);
    assert!(history_after.iter().any(|h| {
        h["effective_date"] == "2026-04-01" && h["reason"] == "Annual confirmation increment"
    }));

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        &format!("/api/employees/{created_emp_id}/provision-account"),
        &payroll_admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let prov: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(prov["account"]["created"], true);
    assert!(
        prov["account"]["default_password"]
            .as_str()
            .is_some_and(|p| !p.is_empty())
    );

    // 4. Bulk import payroll group name resolution + one-time credentials CSV
    let imp_num = format!("IMP{}", &Uuid::new_v4().to_string()[..6]);
    let imp_email = format!("imp-{}@example.invalid", Uuid::new_v4());
    let csv_payload = format!(
        "employee_number,full_name,date_of_birth,date_joined,basic_salary,email,payroll_group\n{imp_num},Imported Staff,1992-03-14,2026-02-01,3200.00,{imp_email},Monthly Ops Team\n"
    );
    let boundary = "----Wave4CsvBoundary";
    let (st, bytes) = send_multipart(
        &app,
        "/api/employees/import/validate",
        &payroll_admin_token,
        boundary,
        multipart_csv_body(boundary, "staff.csv", &csv_payload),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let val_res: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(val_res["valid_rows"], 1, "val_res={val_res}");
    let session_id = val_res["session_id"].as_str().unwrap();

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/employees/import/confirm",
        &payroll_admin_token,
        Some(json!({
            "session_id": session_id,
            "skip_invalid": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let job_id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Poll background import job to completion (up to 10s under heavy parallel test load)
    let mut job_val = Value::Null;
    for _ in 0..200 {
        let (jst, jbytes, _) = send_req(
            &app,
            "GET",
            &format!("/api/jobs/{job_id}"),
            &payroll_admin_token,
            None,
        )
        .await;
        assert_eq!(jst, StatusCode::OK);
        job_val = serde_json::from_slice(&jbytes).unwrap();
        if job_val["status"] == "succeeded" || job_val["status"] == "failed" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(job_val["status"], "succeeded", "job={job_val}");
    assert_eq!(job_val["result"]["credentials_available"], true);

    let imported_pg_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT payroll_group_id FROM employees WHERE company_id = $1 AND employee_number = $2",
    )
    .bind(company_id)
    .bind(&imp_num)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(imported_pg_id, Some(pg_id));

    // One-time credentials CSV download succeeds once, 404 on second read
    let (st, csv_bytes, _) = send_req(
        &app,
        "GET",
        &format!("/api/employees/import/jobs/{job_id}/credentials"),
        &payroll_admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let csv_out = String::from_utf8(csv_bytes).unwrap();
    assert!(csv_out.contains(&imp_num));
    assert!(csv_out.contains(&imp_email));

    let (st2, _, _) = send_req(
        &app,
        "GET",
        &format!("/api/employees/import/jobs/{job_id}/credentials"),
        &payroll_admin_token,
        None,
    )
    .await;
    assert_eq!(st2, StatusCode::NOT_FOUND);

    // 5. Code setup effective_from / effective_to roundtrip
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/codes",
        &admin_token,
        Some(json!({
            "group_code": "TEAM_TAG",
            "code": "W4_PROJ",
            "label": "Wave4 Project",
            "effective_from": "2026-01-01",
            "effective_to": "2026-12-31"
        })),
    )
    .await;
    assert!(st.is_success(), "create code item failed: {st}");
    let item_val: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(item_val["effective_from"], "2026-01-01");
    assert_eq!(item_val["effective_to"], "2026-12-31");
}

#[tokio::test]
async fn wave4b_approvals_calendar_and_merit() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision defaults");

    let emp_a = seed_employee(&pool, company_id, None, 400_000).await;
    let emp_b = seed_employee(&pool, company_id, None, 400_000).await;
    sqlx::query("UPDATE employees SET full_name = 'Alpha Tester', department = 'Housekeeping' WHERE id = $1")
        .bind(emp_a)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE employees SET full_name = 'Beta Staff', department = 'Reception' WHERE id = $1",
    )
    .bind(emp_b)
    .execute(&pool)
    .await
    .unwrap();

    let (hr_token, hr_user_id) = token_and_user_for(&pool, company_id, "hr_manager").await;
    let (admin_token, admin_user_id) = token_and_user_for(&pool, company_id, "admin").await;
    let (self_approver_token, _) =
        token_for_linked_employee(&pool, company_id, emp_a, "hr_manager").await;
    let app = app_for(pool.clone()).await;

    let leave_type_id: Uuid =
        sqlx::query_scalar("SELECT id FROM leave_types WHERE company_id = $1 LIMIT 1")
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .expect("leave type");

    let lr_a = Uuid::new_v4();
    let lr_b = Uuid::new_v4();
    for (id, eid, start, end, reason) in [
        (
            lr_a,
            emp_a,
            ymd(2027, 8, 10).unwrap(),
            ymd(2027, 8, 11).unwrap(),
            "Family holiday",
        ),
        (
            lr_b,
            emp_b,
            ymd(2027, 8, 12).unwrap(),
            ymd(2027, 8, 12).unwrap(),
            "Clinic visit",
        ),
    ] {
        sqlx::query(
            "INSERT INTO leave_requests (id, employee_id, company_id, leave_type_id, start_date, end_date, days, reason, status) VALUES ($1, $2, $3, $4, $5, $6, 1.0, $7, 'pending')",
        )
        .bind(id)
        .bind(eid)
        .bind(company_id)
        .bind(leave_type_id)
        .bind(start)
        .bind(end)
        .bind(reason)
        .execute(&pool)
        .await
        .unwrap();
    }

    // 1. Approval search & department filters + bulk action + self-approval skip
    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/approvals/leave?search=Alpha&department=Housekeeping",
        &hr_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let filtered_page: Value = serde_json::from_slice(&bytes).unwrap();
    let filtered = filtered_page["data"].as_array().unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0]["id"], lr_a.to_string());

    // Self-approver tries bulk approving both -> lr_a fails maker-checker, lr_b succeeds!
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/approvals/leave/bulk-action",
        &self_approver_token,
        Some(json!({ "ids": [lr_a, lr_b], "action": "approve" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let bulk_res: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(bulk_res["succeeded"].as_array().unwrap().len(), 1);
    assert_eq!(bulk_res["failed"].as_array().unwrap().len(), 1);

    // Another approver approves lr_a
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/approvals/leave/bulk-action",
        &hr_token,
        Some(json!({ "ids": [lr_a], "action": "approve" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["succeeded"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // 2. Recurring holiday single-year exception & MonthCalendar.leaves
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/calendar/holidays",
        &hr_token,
        Some(json!({
            "name": "National Day",
            "date": "2026-08-31",
            "holiday_type": "public_holiday",
            "is_recurring": true
        })),
    )
    .await;
    assert!(st.is_success(), "create holiday failed: {st}");
    let holiday_id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (st, _, _) = send_req(
        &app,
        "DELETE",
        &format!("/api/calendar/holidays/{holiday_id}?scope=this_year&occurrence_year=2027"),
        &hr_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/calendar/holidays?year=2027",
        &hr_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let h2027: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert!(!h2027.iter().any(|h| h["name"] == "National Day"));

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/calendar/holidays?year=2028",
        &hr_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let h2028: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert!(h2028.iter().any(|h| h["name"] == "National Day"));

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/calendar/month?year=2027&month=8",
        &hr_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let month_cal: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        month_cal["leaves"]
            .as_array()
            .is_some_and(|ls| ls.len() >= 2),
        "month calendar should surface approved leaves: {month_cal}"
    );

    // 3. ViewMerit RBAC (`hr_manager` read-only) + bulk merit entries
    merit_service::apply_hotel_sheet(&pool, company_id, admin_user_id, None)
        .await
        .expect("seed merit sheet");
    let items = merit_service::list_items(&pool, company_id, None, true)
        .await
        .unwrap();
    let late_item = items
        .iter()
        .find(|i| i.template_key.as_deref() == Some("hk.d.late"))
        .unwrap();

    // hr_manager reads summary/items (200) but cannot record entries (403)
    let (st, _, _) = send_req(
        &app,
        "GET",
        "/api/merit/summary?month=2027-08",
        &hr_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, _) = send_req(&app, "GET", "/api/merit/items", &hr_token, None).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, _) = send_req(
        &app,
        "POST",
        "/api/merit/entries",
        &hr_token,
        Some(json!({
            "employee_id": emp_a,
            "item_id": late_item.id,
            "occurred_on": "2027-08-05",
            "quantity": 10
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let _ = hr_user_id;

    // Admin bulk records late merit entries (second identical call skips duplicates cleanly)
    let payload = json!({
        "entries": [
            { "employee_id": emp_a, "item_id": late_item.id, "occurred_on": "2027-08-05", "quantity": 12 },
            { "employee_id": emp_b, "item_id": late_item.id, "occurred_on": "2027-08-06", "quantity": 8 }
        ]
    });
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/merit/entries/bulk",
        &admin_token,
        Some(payload.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let res1: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(res1["created"].as_array().unwrap().len(), 2);
    assert_eq!(res1["skipped_duplicates"], 0);

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/merit/entries/bulk",
        &admin_token,
        Some(payload),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let res2: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(res2["created"].as_array().unwrap().len(), 0);
    assert_eq!(res2["skipped_duplicates"], 2);
    let _ = merit_catalog::HOTEL_SHEET.len();
}

#[tokio::test]
async fn wave4c_letters_v2_and_notifications_push_v2() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let other_company_id = seed_company(&pool).await;
    let company_name = format!("Wave4 Corp {}", &company_id.to_string()[..8]);
    sqlx::query("UPDATE companies SET name = $2, address_line1 = '10 Jalan Ampang' WHERE id = $1")
        .bind(company_id)
        .bind(&company_name)
        .execute(&pool)
        .await
        .unwrap();

    let emp_a = seed_employee(&pool, company_id, None, 550_000).await;
    let emp_no_email = seed_employee(&pool, company_id, None, 400_000).await;
    sqlx::query(
        "UPDATE employees SET full_name = 'Nina Hassan', email = 'nina@example.invalid', ic_number = '910101-14-1234', department = 'Finance', designation = 'Accountant', probation_end = '2026-06-30', date_resigned = '2026-12-31' WHERE id = $1",
    )
    .bind(emp_a)
    .execute(&pool)
    .await
    .unwrap();

    let (emp_token, emp_user_id) =
        token_for_linked_employee(&pool, company_id, emp_a, "employee").await;
    let (admin_token, admin_user_id) = token_and_user_for(&pool, company_id, "admin").await;
    let (payroll_token, _) = token_and_user_for(&pool, company_id, "payroll_admin").await;
    let app = app_for(pool.clone()).await;

    // 1. Letters v2: `admin` lacks payroll permission and cannot expand `{{basic_salary}}`
    let (st, _, _) = send_req(
        &app,
        "POST",
        "/api/email/preview",
        &admin_token,
        Some(json!({
            "employee_id": emp_a,
            "subject": "Salary {{employee_name}}",
            "body_html": "<p>{{basic_salary}}</p>"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // `payroll_admin` expands all 13 merge variables cleanly
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/email/preview",
        &payroll_token,
        Some(json!({
            "employee_id": emp_a,
            "subject": "Hello {{employee_name}} at {{company_name}}",
            "body_html": "<p>{{employee_number}}|{{employee_email}}|{{designation}}|{{department}}|{{date_joined}}|{{basic_salary}}|{{ic_number}}|{{date_resigned}}|{{today_date}}|{{company_address}}|{{probation_end_date}}</p>"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let preview: Value = serde_json::from_slice(&bytes).unwrap();
    let html = preview["body_html"].as_str().unwrap();
    assert!(html.contains("nina@example.invalid"));
    assert!(html.contains("5,500.00") || html.contains("5500.00"));
    assert!(html.contains("910101-14-1234"));
    assert!(html.contains("10 Jalan Ampang"));
    assert!(html.contains("2026-06-30"));
    assert!(html.contains("2026-12-31"));
    assert!(
        !html.contains("{{"),
        "all 13 placeholders must expand: {html}"
    );

    // Cross-company attachment upload rejection
    let other_name = format!("other-{}.pdf", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO uploaded_files (stored_name, company_id, uploaded_by, file_size_bytes) VALUES ($1, $2, $3, 128)",
    )
    .bind(&other_name)
    .bind(other_company_id)
    .bind(admin_user_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, _, _) = send_req(
        &app,
        "POST",
        "/api/email/send",
        &admin_token,
        Some(json!({
            "employee_id": emp_a,
            "letter_type": "general",
            "subject": "Test Attachment Isolation",
            "body_html": "<p>Body</p>",
            "attachment_url": format!("/api/uploads/{other_name}")
        })),
    )
    .await;
    assert!(
        st == StatusCode::BAD_REQUEST || st == StatusCode::NOT_FOUND || st == StatusCode::FORBIDDEN,
        "expected cross-company attachment rejection, got {st}"
    );

    // Bulk send + logs filter + retry failed log vs reject retry on sent log
    let (st, bytes, _) = send_req(
        &app,
        "POST",
        "/api/email/send-bulk",
        &admin_token,
        Some(json!({
            "employee_ids": [emp_a, emp_no_email],
            "letter_type": "general",
            "subject": "Bulk Notice",
            "body_html": "<p>Hi {{employee_name}}</p>",
            "cc_emails": "cc@example.invalid",
            "bcc_emails": "bcc@example.invalid",
            "reply_to": "hr-reply@example.invalid"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let bulk_send: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(bulk_send["skipped"], 1);
    // SMTP is unconfigured in test AppConfig, so the deliverable recipient records an error/failed log row
    assert_eq!(bulk_send["errors"].as_array().unwrap().len(), 1);

    // Seed one failed log and one sent log to verify filtering & retry behavior
    let failed_log_id = Uuid::new_v4();
    let sent_log_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO email_logs (id, company_id, employee_id, letter_type, recipient_email, recipient_name, subject, body_html, status, error_message) VALUES ($1, $2, $3, 'warning', 'nina@example.invalid', 'Nina Hassan', 'Failed Warning', '<p>Retry me</p>', 'failed', 'SMTP down'), ($4, $2, $3, 'offer', 'nina@example.invalid', 'Nina Hassan', 'Sent Offer', '<p>Already sent</p>', 'sent', NULL)",
    )
    .bind(failed_log_id)
    .bind(company_id)
    .bind(emp_a)
    .bind(sent_log_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/email/logs?status=failed&letter_type=warning&search=Failed",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let logs_page: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(logs_page["total"], 1);
    assert_eq!(logs_page["data"][0]["id"], failed_log_id.to_string());

    let (st, _, _) = send_req(
        &app,
        "POST",
        &format!("/api/email/logs/{sent_log_id}/retry"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, bytes, _) = send_req(
        &app,
        "POST",
        &format!("/api/email/logs/{failed_log_id}/retry"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let retried: Value = serde_json::from_slice(&bytes).unwrap();
    assert_ne!(retried["status"], "sent");
    assert!(retried["id"] == failed_log_id.to_string());

    // 2. Notifications v2: categories, offset, delete, preferences suppression, push devices
    let n1 = notification_service::create_notification(
        &pool,
        emp_user_id,
        company_id,
        "payroll_approved",
        "Payroll Ready",
        "Run approved",
        Some("payroll_run"),
        None,
    )
    .await
    .unwrap();
    assert_ne!(n1.id, Uuid::nil());
    notification_service::create_notification(
        &pool,
        emp_user_id,
        company_id,
        "shift_published",
        "Roster Published",
        "Week updated",
        Some("shift"),
        None,
    )
    .await
    .unwrap();

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/notifications?category=payroll&offset=0&limit=10",
        &emp_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let payroll_notifs: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(payroll_notifs.len(), 1);
    assert_eq!(payroll_notifs[0]["title"], "Payroll Ready");

    // Delete notification
    let nid = payroll_notifs[0]["id"].as_str().unwrap();
    let (st, _, _) = send_req(
        &app,
        "DELETE",
        &format!("/api/notifications/{nid}"),
        &emp_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Preferences: disable in_app for shifts -> creating shift notification suppresses in-app row
    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/notifications/preferences",
        &emp_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let prefs: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(prefs.len(), 6);

    let (st, _, _) = send_req(
        &app,
        "PUT",
        "/api/notifications/preferences",
        &emp_token,
        Some(json!({
            "preferences": [
                { "category": "shifts", "in_app_enabled": false, "push_enabled": false, "email_enabled": true }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let suppressed = notification_service::create_notification(
        &pool,
        emp_user_id,
        company_id,
        "shift_published",
        "Suppressed Shift",
        "Should be suppressed",
        Some("shift"),
        None,
    )
    .await
    .unwrap();
    assert_eq!(suppressed.id, Uuid::nil());

    // Push devices list & revoke
    let sub_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO push_subscriptions (id, user_id, company_id, endpoint, p256dh, auth, user_agent) VALUES ($1, $2, $3, $4, 'p256dh-test', 'auth-test', 'VitestBrowser/1.0')",
    )
    .bind(sub_id)
    .bind(emp_user_id)
    .bind(company_id)
    .bind(format!("https://push.example.invalid/{sub_id}"))
    .execute(&pool)
    .await
    .unwrap();

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        "/api/notifications/subscriptions",
        &emp_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let devices: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    assert!(devices.iter().any(|d| d["id"] == sub_id.to_string()));

    let (st, _, _) = send_req(
        &app,
        "DELETE",
        &format!("/api/notifications/subscriptions/{sub_id}"),
        &emp_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn wave4d_backup_v12_and_platform_audit() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let src_company = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(src_company)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE companies SET allow_split_shifts = true WHERE id = $1")
        .bind(src_company)
        .execute(&pool)
        .await
        .unwrap();

    let actor = seed_user(&pool, src_company, "super_admin").await;
    let emp_id = seed_employee(&pool, src_company, None, 400_000).await;

    // Seed v1.2 operational tables: shift_template, merit item+entry, network, holiday exception, user group, TP1/CP38
    let tpl_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO shift_templates (id, company_id, name, start_time, end_time, grace_minutes, is_open) VALUES ($1, $2, 'Split Morning', '08:00', '12:00', 10, false)",
    )
    .bind(tpl_id)
    .bind(src_company)
    .execute(&pool)
    .await
    .unwrap();

    merit_service::apply_hotel_sheet(&pool, src_company, actor, None)
        .await
        .unwrap();
    let item_id = merit_service::list_items(&pool, src_company, None, true)
        .await
        .unwrap()[0]
        .id;
    sqlx::query(
        "INSERT INTO merit_entries (id, company_id, employee_id, item_id, occurred_on, quantity, points_applied, recorded_by) VALUES ($1, $2, $3, $4, '2026-07-01', 1, 3, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(src_company)
    .bind(emp_id)
    .bind(item_id)
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO company_networks (id, company_id, label, network, prefix_len, approved_by) VALUES ($1, $2, 'HQ Fiber', '203.0.113.0/24', 24, $3)",
    )
    .bind(Uuid::new_v4())
    .bind(src_company)
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();

    let hol_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO holidays (id, company_id, name, date, holiday_type, is_recurring) VALUES ($1, $2, 'Founders Day', '2026-05-01', 'company_holiday', true)",
    )
    .bind(hol_id)
    .bind(src_company)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO holiday_exceptions (id, company_id, holiday_id, occurrence_year) VALUES ($1, $2, $3, 2027)",
    )
    .bind(Uuid::new_v4())
    .bind(src_company)
    .bind(hol_id)
    .execute(&pool)
    .await
    .unwrap();

    let grp_id = Uuid::new_v4();
    sqlx::query("INSERT INTO user_groups (id, company_id, name) VALUES ($1, $2, 'Ops Reviewers')")
        .bind(grp_id)
        .bind(src_company)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_group_permissions (group_id, permission) VALUES ($1, 'view_merit')",
    )
    .bind(grp_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO employee_tp1_claims (id, company_id, employee_id, tax_year, claim_month, relief_code, amount_sen, created_by) VALUES ($1, $2, $3, 2026, 5, 'MEDICAL_SELF', 100000, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(src_company)
    .bind(emp_id)
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO employee_cp38_directives (id, company_id, employee_id, directive_reference, tax_year, start_month, end_month, monthly_amount, created_by) VALUES ($1, $2, $3, 'CP38-2026-1', 2026, 6, 12, 25000, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(src_company)
    .bind(emp_id)
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();

    // 1. Export v1.2 & import lossless roundtrip
    let backup = export_company(&pool, src_company)
        .await
        .expect("export v1.2");
    assert_eq!(backup.metadata.format_version, "1.2");
    assert!(!backup.shift_templates.is_empty());
    assert!(!backup.merit_items.is_empty());
    assert!(!backup.merit_entries.is_empty());
    assert!(!backup.company_networks.is_empty());
    assert!(!backup.holiday_exceptions.is_empty());
    assert!(!backup.user_groups.is_empty());
    assert!(!backup.employee_tp1_claims.is_empty());
    assert!(!backup.employee_cp38_directives.is_empty());

    let raw_backup_json = serde_json::to_string(&backup).unwrap();
    let mut backup_copy: crate::models::backup::CompanyBackup =
        serde_json::from_str(&raw_backup_json).unwrap();
    backup_copy.company.name = format!("Restored-Wave4-{}", Uuid::new_v4());
    let backup_json = serde_json::to_string(&backup_copy).unwrap();

    let imp = import_company(&pool, backup_copy, None, actor, None)
        .await
        .expect("import v1.2 into new company");
    assert!(!imp.is_overwrite);
    let restored_split: bool =
        sqlx::query_scalar("SELECT allow_split_shifts FROM companies WHERE id = $1")
            .bind(imp.new_company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(restored_split);
    let restored_tp1: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM employee_tp1_claims WHERE company_id = $1")
            .bind(imp.new_company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(restored_tp1, 1);

    // 2. Async backup import endpoint (`POST /api/admin/backup/import-async` -> poll `GET /api/jobs/{id}`)
    let step_up_pw = "BackupPass123!";
    let pw_hash = bcrypt::hash(step_up_pw, 4).expect("hash pw");
    let target_company = seed_company(&pool).await;
    let (sa_token, sa_uid) = token_and_user_for(&pool, target_company, "super_admin").await;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(sa_uid)
        .bind(&pw_hash)
        .execute(&pool)
        .await
        .unwrap();
    let (admin_token, _) = token_and_user_for(&pool, target_company, "admin").await;
    let app = app_for(pool.clone()).await;

    let boundary = "----Wave4BackupAsync";
    let body = multipart_backup_body(boundary, &backup_json, Some(target_company), step_up_pw);
    let (st, bytes) = send_multipart(
        &app,
        "/api/admin/backup/import-async",
        &sa_token,
        boundary,
        body,
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let async_job: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(async_job["job_type"], "backup_import");
    let job_id = async_job["id"].as_str().unwrap();

    let mut final_job = Value::Null;
    for _ in 0..200 {
        let (jst, jbytes, _) =
            send_req(&app, "GET", &format!("/api/jobs/{job_id}"), &sa_token, None).await;
        assert_eq!(jst, StatusCode::OK);
        final_job = serde_json::from_slice(&jbytes).unwrap();
        if final_job["status"] == "succeeded" || final_job["status"] == "failed" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(final_job["status"], "succeeded", "backup job={final_job}");

    // 3. Platform Audit Trail (`super_admin`-only scope=platform|all, search, CSV formula neutralization + JSON export)
    let platform_marker = format!("PlatformAudit-{}", Uuid::new_v4());
    let formula_marker = format!("=CMD|' /C calc'!A0 {}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO audit_logs (id, company_id, user_id, entity_type, action, description) VALUES ($1, NULL, $2, 'platform_settings', 'update', $3), ($4, $5, $2, 'employee', 'update', $6)",
    )
    .bind(Uuid::new_v4())
    .bind(sa_uid)
    .bind(&platform_marker)
    .bind(Uuid::new_v4())
    .bind(target_company)
    .bind(&formula_marker)
    .execute(&pool)
    .await
    .unwrap();

    let (st, _, _) = send_req(
        &app,
        "GET",
        "/api/audit-logs?scope=platform",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _, _) = send_req(&app, "GET", "/api/audit-logs?scope=all", &admin_token, None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let (st, bytes, _) = send_req(
        &app,
        "GET",
        &format!("/api/audit-logs?scope=platform&search={platform_marker}"),
        &sa_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let plat_page: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(plat_page["total"], 1);
    assert!(plat_page["data"][0]["company_id"].is_null());

    // CSV export: neutralized formula + Cache-Control: no-store
    let (st, csv_bytes, hdrs) = send_req(
        &app,
        "GET",
        "/api/audit-logs/export?format=csv",
        &sa_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        hdrs.get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|c| c.contains("no-store"))
    );
    let csv_str = String::from_utf8(csv_bytes).unwrap();
    assert!(
        csv_str.contains(&format!("'{formula_marker}")),
        "formula must be apostrophe-neutralized in CSV: {csv_str}"
    );

    // JSON export: scope=all returns array with platform + company rows and no-store
    let (st, json_bytes, hdrs) = send_req(
        &app,
        "GET",
        &format!("/api/audit-logs/export?format=json&scope=all&search={platform_marker}"),
        &sa_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        hdrs.get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|c| c.contains("no-store"))
    );
    let json_arr: Vec<Value> = serde_json::from_slice(&json_bytes).unwrap();
    assert_eq!(json_arr.len(), 1);
    let _ = dec!(0);
}
