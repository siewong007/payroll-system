use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::models::statutory::SetPcbGateRequest;
use crate::services::{auth_service, statutory_governance_service};
use crate::tests::route_auth_tests::{app_for, token_and_user_for, token_for};
use crate::tests::support::{seed_company, skip_if_no_db};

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

async fn body_json(resp: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("collect body");
    serde_json::from_slice(&bytes).expect("valid json body")
}

async fn seed_super_admin_with_password(
    pool: &PgPool,
    company_id: Uuid,
    password: &str,
) -> (Uuid, String) {
    let (token, user_id) = token_and_user_for(pool, company_id, "super_admin").await;
    let hash = auth_service::hash_password(password)
        .await
        .expect("hash password");
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(&hash)
        .bind(user_id)
        .execute(pool)
        .await
        .expect("set super_admin password");

    (user_id, token)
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
            .expect("delete synthetic statutory rows");
    }
}

#[tokio::test]
async fn statutory_governance_routes_forbid_non_super_admin_roles() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let admin_tok = token_for(&pool, company_id, "admin").await;
    let payroll_tok = token_for(&pool, company_id, "payroll_admin").await;
    let hr_tok = token_for(&pool, company_id, "hr_manager").await;
    let emp_tok = token_for(&pool, company_id, "employee").await;
    let app = app_for(pool).await;

    for (role, tok) in [
        ("admin", admin_tok),
        ("payroll_admin", payroll_tok),
        ("hr_manager", hr_tok),
        ("employee", emp_tok),
    ] {
        let resp = app
            .clone()
            .oneshot(request(
                "GET",
                "/api/admin/platform/statutory-rules",
                &tok,
                "",
            ))
            .await
            .expect("get response");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{role} GET");

        let resp = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/admin/platform/statutory-rules/clone",
                &tok,
                &serde_json::json!({
                    "source_rule_set_id": Uuid::new_v4(),
                    "dataset_key": "epf-unauth-test",
                    "effective_from": "2098-01-01",
                    "effective_to": "2098-12-31"
                })
                .to_string(),
            ))
            .await
            .expect("clone response");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{role} clone");

        let resp = app
            .clone()
            .oneshot(request(
                "PUT",
                "/api/admin/platform/pcb-gate",
                &tok,
                r#"{"enabled":true,"confirmation_note":"unauthorized attempt"}"#,
            ))
            .await
            .expect("pcb gate response");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{role} pcb-gate");
    }
}

#[tokio::test]
async fn clone_verify_conflict_and_retire_statutory_rule_set_workflow() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let password = "GovTestPassw0rd!";
    let (actor_id, token) = seed_super_admin_with_password(&pool, company_id, password).await;
    let app = app_for(pool.clone()).await;

    // Overview check against baseline 2094 -> next year 2095-01-01
    let resp = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/admin/platform/statutory-rules?date=2094-06-01",
            &token,
            "",
        ))
        .await
        .expect("get overview");
    assert_eq!(resp.status(), StatusCode::OK);
    let overview = body_json(resp).await;
    assert_eq!(
        overview["coverage_next_year"]["effective_date"].as_str(),
        Some("2095-01-01")
    );
    let epf_source_id = overview["rule_sets"]
        .as_array()
        .expect("rule_sets array")
        .iter()
        .find(|rs| rs["rule_code"] == "epf" && rs["row_count"].as_i64().unwrap_or(0) > 0)
        .and_then(|rs| rs["id"].as_str())
        .expect("seeded epf rule set")
        .to_string();

    let suffix = &Uuid::new_v4().to_string()[..8];
    let dataset_key = format!("test-gov-epf-2095-{suffix}");
    let dup_key = format!("test-gov-epf-2095-dup-{suffix}");

    // Clone into staged prototype covering far-future year 2095 (never touches 2025/2027)
    let resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/admin/platform/statutory-rules/clone",
            &token,
            &serde_json::json!({
                "source_rule_set_id": epf_source_id,
                "dataset_key": dataset_key,
                "effective_from": "2095-01-01",
                "effective_to": "2095-12-31",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("clone rule set");
    assert_eq!(resp.status(), StatusCode::OK);
    let cloned = body_json(resp).await;
    let cloned_id = Uuid::parse_str(cloned["id"].as_str().expect("id")).expect("uuid");
    assert_eq!(cloned["status"].as_str(), Some("prototype"));
    assert!(cloned["row_count"].as_i64().unwrap_or(0) > 0);

    // Reject duplicate dataset_key with 409 Conflict
    let dup_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/admin/platform/statutory-rules/clone",
            &token,
            &serde_json::json!({
                "source_rule_set_id": epf_source_id,
                "dataset_key": dataset_key,
                "effective_from": "2095-01-01",
                "effective_to": "2095-12-31",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("duplicate clone");
    assert_eq!(dup_resp.status(), StatusCode::CONFLICT);

    // Reject legacy-prototype-* key
    let legacy_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/admin/platform/statutory-rules/clone",
            &token,
            &serde_json::json!({
                "source_rule_set_id": epf_source_id,
                "dataset_key": format!("legacy-prototype-epf-{suffix}"),
                "effective_from": "2095-01-01",
                "effective_to": "2095-12-31",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("legacy clone");
    assert_eq!(legacy_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Reject invalid verify metadata (non-HTTPS URL)
    let sha = "a".repeat(64);
    let bad_url_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/admin/platform/statutory-rules/{cloned_id}/verify"),
            &token,
            &serde_json::json!({
                "effective_to": "2095-12-31",
                "source_url": "http://example.invalid/kwsp.pdf",
                "source_version": "KWSP-2095-v1",
                "source_sha256": sha,
                "verification_notes": "Checked against official schedule.",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("bad url verify");
    assert_eq!(bad_url_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Verify prototype with valid HTTPS URL + 64-hex SHA-256
    let verify_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/admin/platform/statutory-rules/{cloned_id}/verify"),
            &token,
            &serde_json::json!({
                "effective_to": "2095-12-31",
                "source_url": "https://www.kwsp.gov.my/documents/third-schedule-2095.pdf",
                "source_version": "KWSP-2095-v1",
                "source_sha256": sha,
                "verification_notes": "Independently checked all salary brackets against 2095 schedule.",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("verify rule set");
    assert_eq!(verify_resp.status(), StatusCode::OK);
    let verified = body_json(verify_resp).await;
    assert_eq!(verified["status"].as_str(), Some("verified"));

    // Confirm coverage_next_year for 2094-06-01 now lists this verified 2095 EPF rule set
    let after_verify = app
        .clone()
        .oneshot(request(
            "GET",
            "/api/admin/platform/statutory-rules?date=2094-06-01",
            &token,
            "",
        ))
        .await
        .expect("overview after verify");
    assert_eq!(after_verify.status(), StatusCode::OK);
    let after_json = body_json(after_verify).await;
    let next_verified = after_json["coverage_next_year"]["verified_rule_sets"]
        .as_array()
        .expect("verified array");
    assert!(
        next_verified
            .iter()
            .any(|rs| rs["dataset_key"].as_str() == Some(dataset_key.as_str())),
        "2095 coverage should include newly verified rule set"
    );

    // Clone another prototype for 2095 and check verifying overlaps raises 409 Conflict
    let clone2_resp = app
        .clone()
        .oneshot(request(
            "POST",
            "/api/admin/platform/statutory-rules/clone",
            &token,
            &serde_json::json!({
                "source_rule_set_id": epf_source_id,
                "dataset_key": dup_key,
                "effective_from": "2095-06-01",
                "effective_to": "2095-12-31",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("clone overlap candidate");
    assert_eq!(clone2_resp.status(), StatusCode::OK);
    let clone2 = body_json(clone2_resp).await;
    let clone2_id = Uuid::parse_str(clone2["id"].as_str().expect("id")).expect("uuid");

    let overlap_verify_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/admin/platform/statutory-rules/{clone2_id}/verify"),
            &token,
            &serde_json::json!({
                "effective_to": "2095-12-31",
                "source_url": "https://www.kwsp.gov.my/documents/third-schedule-2095-b.pdf",
                "source_version": "KWSP-2095-v2",
                "source_sha256": sha,
                "verification_notes": "Overlap test",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("overlap verify");
    assert_eq!(overlap_verify_resp.status(), StatusCode::CONFLICT);

    // Retire verified rule set & verify audit trail
    let retire_resp = app
        .clone()
        .oneshot(request(
            "POST",
            &format!("/api/admin/platform/statutory-rules/{cloned_id}/retire"),
            &token,
            &serde_json::json!({
                "reason": "Superseded in governance test",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("retire rule set");
    assert_eq!(retire_resp.status(), StatusCode::OK);
    let retired = body_json(retire_resp).await;
    assert_eq!(retired["status"].as_str(), Some("retired"));

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE entity_type = 'statutory_rule_set' AND entity_id = $1 AND user_id = $2",
    )
    .bind(cloned_id)
    .bind(actor_id)
    .fetch_one(&pool)
    .await
    .expect("count audit rows");
    assert_eq!(
        audit_count, 3,
        "staged, verified, and retired audit entries must be written"
    );

    cleanup_synthetic_rule_set(&pool, clone2_id).await;
    cleanup_synthetic_rule_set(&pool, cloned_id).await;
}

#[tokio::test]
async fn pcb_calculator_gate_requires_step_up_note_and_verified_pcb() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;
    let password = "GateTestPassw0rd!";
    let (actor_id, token) = seed_super_admin_with_password(&pool, company_id, password).await;
    let app = app_for(pool.clone()).await;

    // Missing step-up password rejected with 401/403
    let missing_pw_resp = app
        .clone()
        .oneshot(request(
            "PUT",
            "/api/admin/platform/pcb-gate",
            &token,
            r#"{"enabled":true,"confirmation_note":"LHDN MTD 2026 conformance signed off"}"#,
        ))
        .await
        .expect("missing pw");
    assert!(
        missing_pw_resp.status() == StatusCode::UNAUTHORIZED
            || missing_pw_resp.status() == StatusCode::BAD_REQUEST,
        "step-up without password must fail: {}",
        missing_pw_resp.status()
    );

    // Enabling with too-short confirmation note fails with 422
    let short_note_resp = app
        .clone()
        .oneshot(request(
            "PUT",
            "/api/admin/platform/pcb-gate",
            &token,
            &serde_json::json!({
                "enabled": true,
                "confirmation_note": "ok",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("short note");
    assert_eq!(short_note_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Enabling with valid confirmation note & step-up password succeeds and audits
    // (keeps shared test DB setting as `'enabled'`, never disrupting parallel payroll tests)
    let ok_resp = app
        .clone()
        .oneshot(request(
            "PUT",
            "/api/admin/platform/pcb-gate",
            &token,
            &serde_json::json!({
                "enabled": true,
                "confirmation_note": "LHDN computerised-MTD test vectors signed off",
                "actor_password": password
            })
            .to_string(),
        ))
        .await
        .expect("enable pcb gate");
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let ok_json = body_json(ok_resp).await;
    assert_eq!(ok_json["pcb_calculator_status"].as_str(), Some("enabled"));

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'pcb_calculator_gate_updated' AND user_id = $1",
    )
    .bind(actor_id)
    .fetch_one(&pool)
    .await
    .expect("count gate audit");
    assert!(audit_count >= 1);

    // Exercise disabling + missing verified PCB rejection inside a ROLLED-BACK transaction
    let mut tx = pool.begin().await.expect("begin tx");
    let disabled = statutory_governance_service::set_pcb_calculator_gate_tx(
        &mut tx,
        &SetPcbGateRequest {
            enabled: false,
            confirmation_note: None,
            actor_password: None,
            actor_totp_code: None,
        },
        actor_id,
        None,
    )
    .await
    .expect("disable inside tx");
    assert_eq!(disabled, "disabled");

    // Demote any verified PCB rule sets inside tx so the precondition guard fires cleanly
    sqlx::query(
        "UPDATE statutory_rule_sets SET status = 'retired' WHERE rule_code = 'pcb' AND status = 'verified'",
    )
    .execute(&mut *tx)
    .await
    .expect("retire pcb rows inside tx");

    let err = statutory_governance_service::set_pcb_calculator_gate_tx(
        &mut tx,
        &SetPcbGateRequest {
            enabled: true,
            confirmation_note: Some("LHDN MTD vectors verified cleanly".into()),
            actor_password: None,
            actor_totp_code: None,
        },
        actor_id,
        None,
    )
    .await
    .expect_err("must reject enabling without verified PCB rule set");
    assert!(
        format!("{err}").contains("at least one PCB statutory rule set is verified"),
        "unexpected error: {err}"
    );
    tx.rollback().await.expect("rollback gate tx");
}
