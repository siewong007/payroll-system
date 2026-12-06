use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;

use crate::models::code_setup::{CodeGroup, CodeItem};
use crate::models::pay_component::PayComponent;
use crate::models::payroll::CreatePayrollEntryRequest;
use crate::services::backup_service::{export_company, import_company};
use crate::services::{payroll_engine, payroll_entry_service, payroll_service};
use crate::tests::route_auth_tests::{app_for, token_for};
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, Vec<u8>) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "203.0.113.10")
        .header(header::USER_AGENT, "CodeSetupIntegrationTest/1.0");

    let req = match body {
        Some(v) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(v.to_string()))
            .expect("build json request"),
        None => builder.body(Body::empty()).expect("build empty request"),
    };

    let resp = app.clone().oneshot(req).await.expect("oneshot request");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("read response body")
        .to_vec();
    (status, bytes)
}

#[tokio::test]
async fn code_setup_http_permissions_system_locks_and_hybrid_override() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision defaults");

    let emp_token = token_for(&pool, company_id, "employee").await;
    let admin_token = token_for(&pool, company_id, "admin").await;
    let app = app_for(pool).await;

    // 1. Any authenticated company member can read groups and active code items.
    let (status, groups_bytes) = send(&app, "GET", "/api/codes/groups", &emp_token, None).await;
    assert_eq!(status, StatusCode::OK);
    let groups: Vec<CodeGroup> =
        serde_json::from_slice(&groups_bytes).expect("deserialize code groups");
    assert!(
        groups
            .iter()
            .any(|g| g.code == "MY_BANK" && g.scope == "system" && !g.is_user_editable)
    );
    assert!(
        groups
            .iter()
            .any(|g| g.code == "TEAM_TAG" && g.scope == "hybrid" && g.is_user_editable)
    );
    assert!(
        groups
            .iter()
            .any(|g| g.code == "MY_STATE" && !g.is_user_editable)
    );

    let (status, items_bytes) = send(
        &app,
        "GET",
        "/api/codes?groups=MY_BANK,MY_STATE",
        &emp_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let initial_items: Vec<CodeItem> =
        serde_json::from_slice(&items_bytes).expect("deserialize code items");
    assert!(
        initial_items
            .iter()
            .any(|i| i.group_code == "MY_BANK" && i.code == "MBB")
    );
    assert!(
        initial_items
            .iter()
            .any(|i| i.group_code == "MY_STATE" && i.label == "Selangor")
    );

    // 2. Employee without ManageCompanySettings cannot create code items.
    let (status, _) = send(
        &app,
        "POST",
        "/api/codes",
        &emp_token,
        Some(json!({
            "group_code": "DEPARTMENT",
            "code": "SEC",
            "label": "Security"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 3. Even admin cannot create items in a system-locked group (MY_STATE).
    let (status, _) = send(
        &app,
        "POST",
        "/api/codes",
        &admin_token,
        Some(json!({
            "group_code": "MY_STATE",
            "code": "CUSTOM",
            "label": "Custom State"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 4. Admin CRUD in a company-editable group (`DEPARTMENT`).
    let (status, created_bytes) = send(
        &app,
        "POST",
        "/api/codes",
        &admin_token,
        Some(json!({
            "group_code": "DEPARTMENT",
            "code": "LEGAL",
            "label": "Legal & Compliance",
            "sort_order": 50
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let created: CodeItem = serde_json::from_slice(&created_bytes).expect("parse created item");
    assert_eq!(created.code, "LEGAL");
    assert_eq!(created.company_id, Some(company_id));

    let (status, updated_bytes) = send(
        &app,
        "PUT",
        &format!("/api/codes/{}", created.id),
        &admin_token,
        Some(json!({
            "label": "Legal Affairs",
            "sort_order": 40
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let updated: CodeItem = serde_json::from_slice(&updated_bytes).expect("parse updated item");
    assert_eq!(updated.label, "Legal Affairs");
    assert_eq!(updated.sort_order, 40);

    let (status, deleted_bytes) = send(
        &app,
        "DELETE",
        &format!("/api/codes/{}", created.id),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let outcome: serde_json::Value =
        serde_json::from_slice(&deleted_bytes).expect("parse delete outcome");
    assert_eq!(outcome["deleted"], json!(true));
    assert_eq!(outcome["deactivated"], json!(false));

    // 5. Hybrid override: adding company-owned engineering tag in TEAM_TAG shadows global default in active listing.
    let (status, override_bytes) = send(
        &app,
        "POST",
        "/api/codes",
        &admin_token,
        Some(json!({
            "group_code": "TEAM_TAG",
            "code": "engineering",
            "label": "Platform Engineering",
            "metadata": { "color": "indigo" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let tag_override: CodeItem =
        serde_json::from_slice(&override_bytes).expect("parse team tag override");
    assert_eq!(tag_override.company_id, Some(company_id));

    let (status, active_tags_bytes) =
        send(&app, "GET", "/api/codes?groups=TEAM_TAG", &emp_token, None).await;
    assert_eq!(status, StatusCode::OK);
    let active_tags: Vec<CodeItem> =
        serde_json::from_slice(&active_tags_bytes).expect("parse active team tags");
    let eng_matches: Vec<&CodeItem> = active_tags
        .iter()
        .filter(|t| t.code == "engineering")
        .collect();
    assert_eq!(eng_matches.len(), 1);
    assert_eq!(eng_matches[0].label, "Platform Engineering");
}

#[tokio::test]
async fn pay_components_seeding_permissions_and_soft_deactivation() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision defaults first pass");
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision defaults must be idempotent");

    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pay_components WHERE company_id = $1")
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .expect("count seeded pay_components");
    assert_eq!(
        count, 11,
        "provision_company_defaults should seed 11 pay components"
    );

    let emp_token = token_for(&pool, company_id, "employee").await;
    let finance_token = token_for(&pool, company_id, "finance").await;
    let payroll_token = token_for(&pool, company_id, "payroll_admin").await;
    let employee_id = seed_employee(&pool, company_id, None, 350_000).await;
    let app = app_for(pool.clone()).await;

    // 1. Permission gates
    let (status, _) = send(&app, "GET", "/api/pay-components", &emp_token, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, list_bytes) = send(&app, "GET", "/api/pay-components", &finance_token, None).await;
    assert_eq!(status, StatusCode::OK);
    let listed: Vec<PayComponent> = serde_json::from_slice(&list_bytes).expect("parse components");
    assert_eq!(listed.len(), 11);

    let (status, _) = send(
        &app,
        "POST",
        "/api/pay-components",
        &finance_token,
        Some(json!({
            "code": "FIN_TRY",
            "name": "Finance Try",
            "category": "earning",
            "item_type": "monthly_allowance"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 2. Unused component is hard deleted; referenced component is deactivated.
    let (status, unused_bytes) = send(
        &app,
        "POST",
        "/api/pay-components",
        &payroll_token,
        Some(json!({
            "code": "TEMP_BONUS",
            "name": "Temporary Bonus",
            "category": "earning",
            "item_type": "bonus",
            "subject_to_epf": true,
            "subject_to_socso": false,
            "subject_to_eis": false,
            "subject_to_pcb": true,
            "subject_to_hrdf": false,
            "proration_mode": "none"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let unused: PayComponent = serde_json::from_slice(&unused_bytes).expect("parse unused comp");

    let (status, del_unused) = send(
        &app,
        "DELETE",
        &format!("/api/pay-components/{}", unused.id),
        &payroll_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let del_outcome: serde_json::Value =
        serde_json::from_slice(&del_unused).expect("parse delete outcome");
    assert_eq!(del_outcome["deleted"], json!(true));
    assert_eq!(del_outcome["deactivated"], json!(false));

    let (status, used_bytes) = send(
        &app,
        "POST",
        "/api/pay-components",
        &payroll_token,
        Some(json!({
            "code": "REFERENCED_ALW",
            "name": "Referenced Allowance",
            "category": "earning",
            "item_type": "monthly_allowance",
            "subject_to_epf": false,
            "subject_to_socso": false,
            "subject_to_eis": false,
            "subject_to_pcb": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let used: PayComponent = serde_json::from_slice(&used_bytes).expect("parse used comp");

    sqlx::query(
        r#"INSERT INTO payroll_entries
           (employee_id, company_id, period_year, period_month, category, item_type, description, amount, pay_component_id)
           VALUES ($1, $2, 2026, 8, 'earning', 'monthly_allowance', 'Linked allowance', 15000, $3)"#,
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(used.id)
    .execute(&pool)
    .await
    .expect("reference component in staged entry");

    let (status, deact_bytes) = send(
        &app,
        "DELETE",
        &format!("/api/pay-components/{}", used.id),
        &payroll_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let deact_outcome: serde_json::Value =
        serde_json::from_slice(&deact_bytes).expect("parse deactivate outcome");
    assert_eq!(deact_outcome["deleted"], json!(false));
    assert_eq!(deact_outcome["deactivated"], json!(true));

    let still_active: bool =
        sqlx::query_scalar("SELECT is_active FROM pay_components WHERE id = $1")
            .bind(used.id)
            .fetch_one(&pool)
            .await
            .expect("read component active state");
    assert!(!still_active);
}

#[tokio::test]
async fn end_to_end_pay_component_engine_bank_bic_payment_file_and_backup_round_trip() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    sqlx::query("SELECT provision_company_defaults($1)")
        .bind(company_id)
        .execute(&pool)
        .await
        .expect("provision defaults");

    let group_id = seed_payroll_group(&pool, company_id).await;
    let employee_id = seed_employee(&pool, company_id, Some(group_id), 500_000).await;
    let actor_id = seed_user(&pool, company_id, "payroll_admin").await;

    sqlx::query(
        "UPDATE employees SET bank_name = 'Maybank', bank_account_number = '123456789012' WHERE id = $1",
    )
    .bind(employee_id)
    .execute(&pool)
    .await
    .expect("set employee Maybank details");

    let travel_comp_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM pay_components WHERE company_id = $1 AND code = 'TRAVEL_ALLOWANCE'",
    )
    .bind(company_id)
    .fetch_one(&pool)
    .await
    .expect("find seeded TRAVEL_ALLOWANCE component");

    payroll_entry_service::create_entry(
        &pool,
        company_id,
        CreatePayrollEntryRequest {
            employee_id,
            period_year: 2024,
            period_month: 6,
            category: "earning".into(),
            item_type: "monthly_allowance".into(),
            description: "Field travel reimbursement allowance".into(),
            amount: 40_000,
            quantity: None,
            rate: None,
            is_taxable: Some(false),
            pay_component_id: Some(travel_comp_id),
        },
        actor_id,
        None,
    )
    .await
    .expect("create pay-component staged entry");

    let pay_date = crate::core::datetime::ymd(2024, 6, 28).unwrap();
    let preview = payroll_engine::preview_payroll(&pool, company_id, group_id, 2024, 6, pay_date)
        .await
        .expect("preview payroll");
    assert!(
        preview.blocking.is_empty(),
        "unexpected blocking: {:?}",
        preview.blocking
    );
    // Basic 500_000 + exempt travel allowance 40_000 = 540_000 gross,
    // while EPF remains computed solely on 500_000 (53_000 employee EPF).
    assert_eq!(preview.total_gross, 540_000);
    assert_eq!(preview.total_epf_employee, 53_000);

    let run = payroll_engine::process_payroll(
        &pool, company_id, group_id, 2024, 6, pay_date, actor_id, None, None,
    )
    .await
    .expect("process payroll run");

    let persisted_component_id: Option<Uuid> = sqlx::query_scalar(
        r#"SELECT d.pay_component_id
           FROM payroll_item_details d
           JOIN payroll_items i ON i.id = d.payroll_item_id
           WHERE i.payroll_run_id = $1 AND d.amount = 40000"#,
    )
    .bind(run.id)
    .fetch_one(&pool)
    .await
    .expect("read persisted detail line");
    assert_eq!(persisted_component_id, Some(travel_comp_id));

    // Payment file CSV enriches Bank Name with Bank BIC & IBG Code from MY_BANK code_items.
    sqlx::query("UPDATE payroll_runs SET status = 'approved' WHERE id = $1")
        .bind(run.id)
        .execute(&pool)
        .await
        .expect("approve run for payment file export");

    let csv_bytes = payroll_service::export_payment_file(&pool, company_id, run.id, actor_id, None)
        .await
        .expect("export payment CSV");
    let csv_text = String::from_utf8(csv_bytes).expect("valid utf8 csv");
    let first_line = csv_text.lines().next().unwrap_or("");
    assert!(
        first_line.contains("Bank BIC,IBG Code"),
        "expected Bank BIC & IBG Code columns, got header: {first_line}"
    );
    assert!(
        csv_text.contains("Maybank,MBBEMYKL,27"),
        "expected Maybank BIC MBBEMYKL & IBG 27 in CSV:\n{csv_text}"
    );

    // Backup export + import preserves code_items, pay_components, and pay_component_id links.
    let mut backup = export_company(&pool, company_id)
        .await
        .expect("export company backup");
    assert_eq!(backup.metadata.format_version, "1.2");
    assert!(
        !backup.code_items.is_empty(),
        "backup should include code_items"
    );
    assert_eq!(backup.pay_components.len(), 11);

    backup.company.name = format!("Restored-{}", Uuid::new_v4());
    let imported = import_company(&pool, backup, None, actor_id, None)
        .await
        .expect("import backup as new company");
    let restored_id = imported.new_company_id;

    let restored_comp_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pay_components WHERE company_id = $1")
            .bind(restored_id)
            .fetch_one(&pool)
            .await
            .expect("count restored pay_components");
    assert_eq!(restored_comp_count, 11);

    let restored_linked_details: i64 = sqlx::query_scalar(
        r#"SELECT count(*)
           FROM payroll_item_details d
           JOIN payroll_items i ON i.id = d.payroll_item_id
           JOIN payroll_runs r ON r.id = i.payroll_run_id
           WHERE r.company_id = $1 AND d.pay_component_id IS NOT NULL"#,
    )
    .bind(restored_id)
    .fetch_one(&pool)
    .await
    .expect("count restored pay_component_id links");
    assert!(
        restored_linked_details >= 1,
        "restored payroll_item_details should preserve pay_component_id link"
    );
}
