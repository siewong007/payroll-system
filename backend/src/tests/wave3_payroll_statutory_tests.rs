use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use crate::core::auth::create_token;
use crate::core::config::AppConfig;
use crate::core::error::AppError;
use crate::models::company::UpdateCompanyRequest;
use crate::models::employee::{CreateEmployeeAllowanceRequest, UpdateEmployeeAllowanceRequest};
use crate::models::opening_balance::CreateTp1ClaimRequest;
use crate::models::pay_component::CreatePayComponentRequest;
use crate::models::upload::UploadAccess;
use crate::repositories::user_sessions;
use crate::services::{
    company_service, cp22_service, ea_form_service, email_service, employee_allowance_service,
    opening_balance_service, pay_component_service, payroll_engine, payroll_lifecycle_service,
    payroll_service, payslip_pdf_service, statutory_export_service,
};
use crate::tests::route_auth_tests::{JWT_SECRET, TOTP_ENCRYPTION_KEY, app_for};
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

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

fn admin_upload_access(company_id: Uuid, user_id: Uuid) -> UploadAccess {
    UploadAccess {
        company_id,
        user_id,
        employee_id: None,
        can_view_approvals: true,
        can_view_documents: true,
        can_view_confidential: true,
        can_view_attendance: true,
        hide_archived: false,
    }
}

#[tokio::test]
async fn wave3_employee_allowances_crud_and_tax_exempt_cap_in_payroll() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let employee_id = seed_employee(&pool, company_id, Some(group_id), 450_000).await;
    let payroll_admin = seed_user(&pool, company_id, "payroll_admin").await;

    let comp = pay_component_service::create(
        &pool,
        company_id,
        CreatePayComponentRequest {
            code: "PETROL_CAP".into(),
            name: "Petrol Travelling Allowance".into(),
            description: Some("RM600/year exempt cap".into()),
            category: "earning".into(),
            item_type: "petrol_cap".into(),
            subject_to_epf: Some(false),
            subject_to_socso: Some(false),
            subject_to_eis: Some(false),
            subject_to_pcb: Some(true),
            subject_to_hrdf: Some(false),
            tax_exempt_cap_sen: Some(60_000),
            proration_mode: Some("none".into()),
            ea_form_box: Some("G".into()),
            gl_account_code: Some("5012".into()),
            sort_order: Some(25),
        },
        payroll_admin,
        None,
    )
    .await
    .expect("create petrol cap pay component");

    let created = employee_allowance_service::create(
        &pool,
        company_id,
        employee_id,
        payroll_admin,
        false,
        false,
        CreateEmployeeAllowanceRequest {
            pay_component_id: Some(comp.id),
            category: None,
            name: Some("Monthly Travel Allowance".into()),
            description: Some("Recurring travel".into()),
            amount: 80_000,
            is_taxable: Some(true),
            is_recurring: Some(true),
            effective_from: crate::core::datetime::ymd(2024, 1, 1).unwrap(),
            effective_to: None,
        },
        None,
    )
    .await
    .expect("create recurring allowance");
    assert_eq!(created.amount, 80_000);
    assert_eq!(created.pay_component_id, Some(comp.id));

    let listed = employee_allowance_service::list(&pool, company_id, employee_id, false)
        .await
        .expect("list allowances");
    assert_eq!(listed.len(), 1);

    let run = payroll_engine::process_payroll(
        &pool,
        company_id,
        group_id,
        2024,
        5,
        crate::core::datetime::ymd(2024, 5, 28).unwrap(),
        payroll_admin,
        None,
        None,
    )
    .await
    .expect("process payroll with recurring allowance");

    let item: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT basic_salary, total_allowances, gross_salary, taxable_gross
         FROM payroll_items WHERE payroll_run_id = $1 AND employee_id = $2",
    )
    .bind(run.id)
    .bind(employee_id)
    .fetch_one(&pool)
    .await
    .expect("fetch processed item");

    assert_eq!(item.0, 450_000);
    assert_eq!(item.1, 80_000);
    assert_eq!(item.2, 530_000);
    // RM600 (60_000 sen) of the RM800 allowance is tax-exempt under EA Box G cap -> RM200 taxable
    assert_eq!(item.3, 470_000);

    let updated = employee_allowance_service::update(
        &pool,
        company_id,
        employee_id,
        created.id,
        payroll_admin,
        false,
        false,
        UpdateEmployeeAllowanceRequest {
            pay_component_id: None,
            clear_pay_component_id: None,
            category: None,
            name: Some("Updated Travel Allowance".into()),
            description: None,
            clear_description: None,
            amount: Some(90_000),
            is_taxable: None,
            is_recurring: None,
            effective_from: None,
            effective_to: None,
            clear_effective_to: None,
            is_active: None,
        },
        None,
    )
    .await
    .expect("update allowance");
    assert_eq!(updated.amount, 90_000);
    assert_eq!(updated.name, "Updated Travel Allowance");

    employee_allowance_service::delete(
        &pool,
        company_id,
        employee_id,
        created.id,
        payroll_admin,
        false,
        false,
        None,
    )
    .await
    .expect("delete allowance");

    let after_delete = employee_allowance_service::list(&pool, company_id, employee_id, false)
        .await
        .expect("list after delete");
    assert!(after_delete.is_empty());
}

#[tokio::test]
async fn wave3_tp1_catalog_annual_cap_and_delete() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let employee_id = seed_employee(&pool, company_id, Some(group_id), 500_000).await;
    let payroll_admin = seed_user(&pool, company_id, "payroll_admin").await;

    let catalog = opening_balance_service::get_tp1_catalog();
    let lifestyle = catalog
        .iter()
        .find(|item| item.code == "LIFESTYLE")
        .expect("LIFESTYLE in TP1 catalog");
    assert_eq!(lifestyle.annual_cap_sen, Some(250_000));
    assert!(catalog.iter().any(|item| item.code == "OTHER_TP1"));

    let first = opening_balance_service::create_tp1_claim(
        &pool,
        company_id,
        employee_id,
        payroll_admin,
        false,
        CreateTp1ClaimRequest {
            tax_year: 2024,
            claim_month: 3,
            relief_code: "LIFESTYLE".into(),
            amount_sen: 200_000,
            description: Some("Laptop accessory".into()),
            source_reference: Some("INV-001".into()),
        },
        None,
    )
    .await
    .expect("create first TP1 claim within annual cap");

    let over_cap = opening_balance_service::create_tp1_claim(
        &pool,
        company_id,
        employee_id,
        payroll_admin,
        false,
        CreateTp1ClaimRequest {
            tax_year: 2024,
            claim_month: 4,
            relief_code: "LIFESTYLE".into(),
            amount_sen: 100_000,
            description: Some("Exceeds RM2,500 cap".into()),
            source_reference: Some("INV-002".into()),
        },
        None,
    )
    .await;
    assert!(
        matches!(
            over_cap,
            Err(AppError::Validation(_)) | Err(AppError::BadRequest(_))
        ),
        "exceeding TP1 annual cap must fail validation: {over_cap:?}"
    );

    opening_balance_service::delete_tp1_claim(
        &pool,
        company_id,
        employee_id,
        first.id,
        payroll_admin,
        false,
        None,
    )
    .await
    .expect("delete uncommitted TP1 claim");

    let remaining =
        opening_balance_service::list_tp1_claims(&pool, company_id, employee_id, false, Some(2024))
            .await
            .expect("list TP1 claims after delete");
    assert!(remaining.is_empty());
}

#[tokio::test]
async fn wave3_statutory_preflight_portal_exports_bank_files_gl_and_pdfs() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let employee_id = seed_employee(&pool, company_id, Some(group_id), 450_000).await;
    let second_employee_id = seed_employee(&pool, company_id, Some(group_id), 380_000).await;
    let payroll_admin = seed_user(&pool, company_id, "payroll_admin").await;
    let finance = seed_user(&pool, company_id, "finance").await;

    // Set Unicode name + IC + bank account on primary employee, and leave statutory numbers empty initially for preflight check.
    sqlx::query(
        r#"UPDATE employees
           SET full_name = 'Nurul Aisyah / 陈明华',
               ic_number = '900101-14-5678',
               bank_name = 'Maybank',
               bank_account_number = '112233445566',
               tax_identification_number = NULL,
               epf_number = NULL,
               email = 'nurul.aisyah@example.test'
           WHERE id = $1"#,
    )
    .bind(employee_id)
    .execute(&pool)
    .await
    .unwrap();

    // Mark second employee resigned in 2024 for CP22/CP22A queue testing.
    sqlx::query(
        "UPDATE employees SET date_joined = '2024-01-10', date_resigned = '2024-06-20' WHERE id = $1",
    )
    .bind(second_employee_id)
    .execute(&pool)
    .await
    .unwrap();

    // Create custom GL-mapped earning component & recurring allowance so GL export exercises per-component accounts.
    let meal_comp = pay_component_service::create(
        &pool,
        company_id,
        CreatePayComponentRequest {
            code: "MEAL_GL".into(),
            name: "Meal Allowance".into(),
            description: None,
            category: "earning".into(),
            item_type: "meal_gl".into(),
            subject_to_epf: Some(true),
            subject_to_socso: Some(true),
            subject_to_eis: Some(true),
            subject_to_pcb: Some(true),
            subject_to_hrdf: Some(true),
            tax_exempt_cap_sen: None,
            proration_mode: Some("none".into()),
            ea_form_box: Some("B1b".into()),
            gl_account_code: Some("5099".into()),
            sort_order: Some(30),
        },
        payroll_admin,
        None,
    )
    .await
    .expect("create meal component");

    employee_allowance_service::create(
        &pool,
        company_id,
        employee_id,
        payroll_admin,
        false,
        false,
        CreateEmployeeAllowanceRequest {
            pay_component_id: Some(meal_comp.id),
            category: None,
            name: Some("Meal Allowance".into()),
            description: None,
            amount: 25_000,
            is_taxable: Some(true),
            is_recurring: Some(true),
            effective_from: crate::core::datetime::ymd(2024, 1, 1).unwrap(),
            effective_to: None,
        },
        None,
    )
    .await
    .expect("attach recurring meal allowance");

    let run = payroll_engine::process_payroll(
        &pool,
        company_id,
        group_id,
        2024,
        6,
        crate::core::datetime::ymd(2024, 6, 28).unwrap(),
        payroll_admin,
        None,
        None,
    )
    .await
    .expect("process payroll run");

    payroll_lifecycle_service::submit_for_approval(&pool, company_id, run.id, payroll_admin, None)
        .await
        .expect("submit run");
    let approved_auth = crate::core::auth::AuthUser(
        crate::core::auth::Claims {
            sub: finance,
            email: "finance@example.test".into(),
            roles: vec!["finance".into()],
            company_id: Some(company_id),
            employee_id: None,
            sid: Uuid::new_v4(),
            exp: (time::OffsetDateTime::now_utc() + time::Duration::hours(1)).unix_timestamp(),
            iat: time::OffsetDateTime::now_utc().unix_timestamp(),
            iss: crate::core::auth::JWT_ISSUER.into(),
            aud: crate::core::auth::JWT_ISSUER.into(),
        },
        vec![],
    );
    payroll_lifecycle_service::approve(&pool, company_id, run.id, &approved_auth, None)
        .await
        .expect("approve run");

    // 1) Preflight flags missing TIN / EPF numbers before employer/employee numbers are filled.
    let preflight_before =
        statutory_export_service::statutory_preflight(&pool, company_id, 2024, 6)
            .await
            .expect("preflight before");
    assert!(!preflight_before.ready);
    assert!(preflight_before.error_count > 0);

    // Populate employer statutory + bank originator + payslip masking/encryption + HRDF enabled.
    company_service::update_company(
        &pool,
        company_id,
        UpdateCompanyRequest {
            tax_number: Some("E9012345670".into()),
            epf_number: Some("123456789".into()),
            socso_code: Some("SOC90123".into()),
            eis_code: Some("EIS90123".into()),
            hrdf_number: Some("HRDF90123".into()),
            hrdf_enabled: Some(true),
            bank_originator_code: Some("ORG12345".into()),
            payslip_mask_sensitive: Some(true),
            payslip_pdf_password_mode: Some("ic_last6".into()),
            ..Default::default()
        },
        payroll_admin,
        &admin_upload_access(company_id, payroll_admin),
        None,
    )
    .await
    .expect("update company statutory & payslip security settings");

    sqlx::query(
        "UPDATE employees
         SET epf_number = 'EPF10020030',
             tax_identification_number = 'IG1234567800',
             bank_name = COALESCE(bank_name, 'CIMB'),
             bank_account_number = COALESCE(bank_account_number, '998877665544'),
             ic_number = COALESCE(ic_number, '920202-10-1234')
         WHERE company_id = $1",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();

    let preflight_after = statutory_export_service::statutory_preflight(&pool, company_id, 2024, 6)
        .await
        .expect("preflight after");
    assert!(
        preflight_after.ready,
        "preflight should be ready after populating statutory numbers: {:?}",
        preflight_after.issues
    );

    // 2) Official Malaysian statutory portal exports + invalid format error check.
    let epf_iakaun = statutory_export_service::export_epf_with_format(
        &pool,
        company_id,
        2024,
        6,
        Some("iakaun"),
    )
    .await
    .expect("export iakaun");
    assert!(!epf_iakaun.bytes.is_empty());

    let socso_assist = statutory_export_service::export_socso_with_format(
        &pool,
        company_id,
        2024,
        6,
        Some("assist"),
    )
    .await
    .expect("export socso assist");
    assert!(!socso_assist.bytes.is_empty());

    let eis_assist = statutory_export_service::export_eis_with_format(
        &pool,
        company_id,
        2024,
        6,
        Some("assist"),
    )
    .await
    .expect("export eis assist");
    assert!(!eis_assist.bytes.is_empty());

    let pcb_ecp39 =
        statutory_export_service::export_pcb_with_format(&pool, company_id, 2024, 6, Some("ecp39"))
            .await
            .expect("export ecp39");
    assert!(!pcb_ecp39.bytes.is_empty());

    let cp8d_epraisi =
        statutory_export_service::export_cp8d_with_format(&pool, company_id, 2024, Some("epraisi"))
            .await
            .expect("export epraisi");
    assert!(!cp8d_epraisi.bytes.is_empty());

    let hrdf_etris = statutory_export_service::export_hrdf_with_format(
        &pool,
        company_id,
        2024,
        6,
        Some("etris"),
    )
    .await
    .expect("export etris");
    assert!(!hrdf_etris.bytes.is_empty());

    let bad_stat_fmt =
        statutory_export_service::export_epf_with_format(&pool, company_id, 2024, 6, Some("bogus"))
            .await;
    assert!(bad_stat_fmt.is_err());

    // 3) All 6 bank payment file formats + invalid rejection.
    let vdate = crate::core::datetime::ymd(2024, 6, 30);
    for fmt in [
        "csv",
        "maybank_m2e",
        "cimb_bizchannel",
        "public_bank",
        "rhb_reflex",
        "duitnow_bulk",
    ] {
        let (bytes, _, fname) = payroll_service::export_payment_file_with_format(
            &pool,
            company_id,
            run.id,
            finance,
            Some(fmt),
            vdate,
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("payment format {fmt} failed: {e}"));
        assert!(!bytes.is_empty(), "payment format {fmt} empty");
        assert!(!fname.is_empty());
    }
    assert!(
        payroll_service::export_payment_file_with_format(
            &pool,
            company_id,
            run.id,
            finance,
            Some("unknown_bank"),
            None,
            None,
        )
        .await
        .is_err()
    );

    // 4) Journal preview + 4 GL accounting formats.
    let preview = payroll_service::journal_preview(&pool, company_id, run.id)
        .await
        .expect("journal preview");
    assert!(preview.balanced);
    assert!(
        preview.lines.iter().any(|l| l.account_code == "5099"),
        "journal should carry pay component gl_account_code 5099"
    );

    for fmt in ["csv", "autocount", "sql_accounting", "xero"] {
        let (bytes, _, _) =
            payroll_service::export_gl(&pool, company_id, run.id, finance, Some(fmt), None)
                .await
                .unwrap_or_else(|e| panic!("GL format {fmt} failed: {e}"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("5099"), "GL format {fmt} should contain 5099");
    }
    assert!(
        payroll_service::export_gl(&pool, company_id, run.id, finance, Some("sage"), None)
            .await
            .is_err()
    );

    // 5) Unicode TTF + masked + AES-256 encrypted payslip PDF decrypt round-trip!
    let (pdf_bytes, pdf_name) = payslip_pdf_service::generate_payslip_pdf_for_run_employee(
        &pool,
        company_id,
        run.id,
        employee_id,
    )
    .await
    .expect("generate single encrypted payslip PDF");
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert!(pdf_name.ends_with(".pdf"));

    let mut doc = lopdf::Document::load_mem(&pdf_bytes).expect("parse generated PDF with lopdf");
    assert!(
        doc.is_encrypted(),
        "ic_last6 mode must produce an encrypted PDF"
    );
    assert!(
        doc.decrypt("wrong0").is_err(),
        "wrong IC last-6 must fail decryption"
    );
    doc.decrypt("145678")
        .expect("correct IC last-6 '145678' must decrypt AES-256 PDF");

    // 6) Official Borang EA Sections A-F + Form E PDF + CP22/CP22A queue + bulk payslip email dispatch.
    let ea_data = ea_form_service::get_ea_form_data(&pool, company_id, employee_id, 2024)
        .await
        .expect("get EA form data");
    let ea_pdf = ea_form_service::generate_ea_form_pdf(&ea_data).expect("render Borang EA PDF");
    assert!(ea_pdf.starts_with(b"%PDF-"));

    let (form_e_pdf, form_e_name) = ea_form_service::generate_form_e_pdf(&pool, company_id, 2024)
        .await
        .expect("generate Form E cover PDF");
    assert!(form_e_pdf.starts_with(b"%PDF-"));
    assert_eq!(form_e_name, "Borang_FormE_2024.pdf");

    let queue = cp22_service::list_cp22_queue(&pool, company_id, 2024, false)
        .await
        .expect("list CP22/CP22A queue");
    assert!(queue.iter().any(|q| q.form_type == "CP22"));
    assert!(queue.iter().any(|q| q.form_type == "CP22A"));

    let disabled_mailer = email_service::SharedMailer::from_config(&test_config());
    let dispatch = email_service::dispatch_run_payslip_emails(
        &pool,
        &disabled_mailer,
        company_id,
        run.id,
        finance,
    )
    .await
    .expect("dispatch payslip emails when SMTP disabled");
    assert!(dispatch.smtp_disabled);
    assert_eq!(dispatch.queued, 0);
}

#[tokio::test]
async fn wave3_company_payroll_settings_rbac_for_hr_manager() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let payroll_admin = seed_user(&pool, company_id, "payroll_admin").await;
    let hr_manager = seed_user(&pool, company_id, "hr_manager").await;

    company_service::update_company(
        &pool,
        company_id,
        UpdateCompanyRequest {
            bank_originator_code: Some("SECRET-ORG".into()),
            payslip_mask_sensitive: Some(true),
            payslip_pdf_password_mode: Some("ic_last6".into()),
            ..Default::default()
        },
        payroll_admin,
        &admin_upload_access(company_id, payroll_admin),
        None,
    )
    .await
    .expect("seed Wave 3 company payroll security settings");

    let session_id = Uuid::now_v7();
    user_sessions::insert(
        &pool,
        session_id,
        hr_manager,
        None,
        None,
        OffsetDateTime::now_utc() + Duration::hours(1),
    )
    .await
    .expect("insert hr session");

    let app = app_for(pool.clone()).await;
    let hr_token = create_token(
        hr_manager,
        "hr@example.test",
        &["hr_manager".into()],
        Some(company_id),
        None,
        session_id,
        JWT_SECRET,
        1,
    )
    .unwrap();

    // GET /api/company must redact bank_originator_code, payslip_mask_sensitive, and payslip_pdf_password_mode for hr_manager.
    let get_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/company")
                .header(header::AUTHORIZATION, format!("Bearer {hr_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let get_bytes = to_bytes(get_res.into_body(), 1024 * 1024).await.unwrap();
    let company_json: serde_json::Value = serde_json::from_slice(&get_bytes).unwrap();
    assert!(company_json["bank_originator_code"].is_null());
    assert_eq!(company_json["payslip_mask_sensitive"], false);
    assert_eq!(company_json["payslip_pdf_password_mode"], "none");

    // PUT /api/company attempting to alter payslip_pdf_password_mode or bank_originator_code must return 403 Forbidden.
    for body in [
        serde_json::json!({ "bank_originator_code": "HACKED" }),
        serde_json::json!({ "payslip_mask_sensitive": false }),
        serde_json::json!({ "payslip_pdf_password_mode": "none" }),
    ] {
        let put_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/company")
                    .header(header::AUTHORIZATION, format!("Bearer {hr_token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            put_res.status(),
            StatusCode::FORBIDDEN,
            "hr_manager must not modify payroll company settings: {body}"
        );
    }
}
