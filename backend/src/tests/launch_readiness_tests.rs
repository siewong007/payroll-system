use rust_decimal::Decimal;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::core::auth::{AuthUser, Claims, JWT_AUDIENCE, JWT_ISSUER};
use crate::core::error::AppError;
use crate::models::opening_balance::{
    CreateCp38DirectiveRequest, CreateTp1ClaimRequest, ImportOpeningBalanceBatchRequest,
    ImportOpeningBalanceRowInput, OpeningControlTotals, OpeningLeaveBalanceInput, OpeningTp3Input,
    ReconcileOpeningBalanceRequest,
};
use crate::models::payroll::{ExternalPayrollItemInput, ImportExternalPayrollRequest};
use crate::repositories::payroll_items;
use crate::services::{
    ea_form_service, lindung_24h_service, opening_balance_service, payroll_engine,
    payroll_external_service, payroll_lifecycle_service, payroll_service, statutory_export_service,
    statutory_rules, statutory_tables::StatutoryTables,
};
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

fn auth_for(user_id: Uuid, company_id: Uuid, roles: &[&str]) -> AuthUser {
    AuthUser(
        Claims {
            sub: user_id,
            email: "person@example.test".into(),
            roles: roles.iter().map(|role| (*role).to_string()).collect(),
            company_id: Some(company_id),
            employee_id: None,
            sid: Uuid::new_v4(),
            exp: (OffsetDateTime::now_utc() + Duration::hours(1)).unix_timestamp(),
            iat: OffsetDateTime::now_utc().unix_timestamp(),
            iss: JWT_ISSUER.into(),
            aud: JWT_AUDIENCE.into(),
        },
        Vec::new(),
    )
}

fn constraint_name(error: &sqlx::Error) -> Option<&str> {
    error.as_database_error().and_then(|db| db.constraint())
}

/// Seed finite-end verified 2026 test rule sets (copied from the 2024 test
/// fixtures, plus a LINDUNG 24 JAM schedule effective `2026-06-01..=2026-12-31`).
/// Deliberately leaves 2025 and 2027 unseeded so fail-closed tests for 2025
/// and 2027 run concurrently without mutating global `platform_settings`.
async fn ensure_2026_verified_fixtures(pool: &PgPool) {
    static FIXTURES_2026: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

    FIXTURES_2026
        .get_or_init(|| async {
            let mut tx = pool.begin().await.expect("begin 2026 fixture setup tx");
            sqlx::query("SELECT pg_advisory_xact_lock(7492026042)")
                .execute(&mut *tx)
                .await
                .expect("acquire 2026 fixture advisory lock");

            for (dataset_key, rule_code, eff_from, eff_to, sha_fill) in [
                ("test-fixture-epf-2026", "epf", crate::core::datetime::ymd(2026, 1, 1).unwrap(), crate::core::datetime::ymd(2026, 12, 31).unwrap(), "1".repeat(64)),
                ("test-fixture-socso-2026", "socso", crate::core::datetime::ymd(2026, 1, 1).unwrap(), crate::core::datetime::ymd(2026, 12, 31).unwrap(), "2".repeat(64)),
                ("test-fixture-eis-2026", "eis", crate::core::datetime::ymd(2026, 1, 1).unwrap(), crate::core::datetime::ymd(2026, 12, 31).unwrap(), "3".repeat(64)),
                ("test-fixture-pcb-2026", "pcb", crate::core::datetime::ymd(2026, 1, 1).unwrap(), crate::core::datetime::ymd(2026, 12, 31).unwrap(), "4".repeat(64)),
                ("test-fixture-lindung-24h-2026", "lindung_24h", crate::core::datetime::ymd(2026, 6, 1).unwrap(), crate::core::datetime::ymd(2026, 12, 31).unwrap(), "5".repeat(64)),
            ] {
                sqlx::query(
                    r#"
                    INSERT INTO statutory_rule_sets (
                        dataset_key, rule_code, effective_from, effective_to, status,
                        source_url, source_version, source_sha256,
                        verification_notes, verified_at
                    )
                    SELECT $1, $2, $3, $4, 'verified',
                           'https://example.invalid/test-2026-fixture', 'test-2026', $5,
                           'Test-only finite-end 2026 fixture', NOW()
                    WHERE NOT EXISTS (
                        SELECT 1 FROM statutory_rule_sets existing
                        WHERE existing.rule_code = $2
                          AND existing.status = 'verified'
                          AND daterange(existing.effective_from, COALESCE(existing.effective_to, 'infinity'::date), '[]')
                              && daterange($3, $4, '[]')
                    )
                    "#,
                )
                .bind(dataset_key)
                .bind(rule_code)
                .bind(eff_from)
                .bind(eff_to)
                .bind(sha_fill)
                .execute(&mut *tx)
                .await
                .expect("ensure 2026 statutory rule set");
            }

            sqlx::query(
                r#"
                INSERT INTO epf_rates (
                    rule_set_id, wage_from, wage_to, employee_contribution, employer_contribution,
                    category, effective_from, effective_to
                )
                SELECT dst.id, src.wage_from, src.wage_to, src.employee_contribution,
                       src.employer_contribution, src.category,
                       DATE '2026-01-01', DATE '2026-12-31'
                FROM epf_rates src
                JOIN statutory_rule_sets src_rs ON src_rs.id = src.rule_set_id
                JOIN statutory_rule_sets dst ON dst.dataset_key = 'test-fixture-epf-2026'
                WHERE src_rs.dataset_key = 'test-fixture-epf-2024'
                  AND NOT EXISTS (SELECT 1 FROM epf_rates cur WHERE cur.rule_set_id = dst.id)
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("copy 2026 EPF test bands");

            sqlx::query(
                r#"
                INSERT INTO socso_rates (
                    rule_set_id, wage_from, wage_to, first_cat_employee,
                    first_cat_employer, second_cat_employer, effective_from, effective_to
                )
                SELECT dst.id, src.wage_from, src.wage_to, src.first_cat_employee,
                       src.first_cat_employer, src.second_cat_employer,
                       DATE '2026-01-01', DATE '2026-12-31'
                FROM socso_rates src
                JOIN statutory_rule_sets src_rs ON src_rs.id = src.rule_set_id
                JOIN statutory_rule_sets dst ON dst.dataset_key = 'test-fixture-socso-2026'
                WHERE src_rs.dataset_key = 'test-fixture-socso-2024'
                  AND NOT EXISTS (SELECT 1 FROM socso_rates cur WHERE cur.rule_set_id = dst.id)
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("copy 2026 SOCSO test bands");

            sqlx::query(
                r#"
                INSERT INTO eis_rates (
                    rule_set_id, wage_from, wage_to, employee_contribution,
                    employer_contribution, effective_from, effective_to
                )
                SELECT dst.id, src.wage_from, src.wage_to, src.employee_contribution,
                       src.employer_contribution, DATE '2026-01-01', DATE '2026-12-31'
                FROM eis_rates src
                JOIN statutory_rule_sets src_rs ON src_rs.id = src.rule_set_id
                JOIN statutory_rule_sets dst ON dst.dataset_key = 'test-fixture-eis-2026'
                WHERE src_rs.dataset_key = 'test-fixture-eis-2024'
                  AND NOT EXISTS (SELECT 1 FROM eis_rates cur WHERE cur.rule_set_id = dst.id)
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("copy 2026 EIS test bands");

            sqlx::query(
                r#"
                INSERT INTO pcb_brackets (
                    rule_set_id, chargeable_income_from, chargeable_income_to,
                    tax_rate_percent, cumulative_tax, effective_year
                )
                SELECT dst.id, src.chargeable_income_from, src.chargeable_income_to,
                       src.tax_rate_percent, src.cumulative_tax, 2026
                FROM pcb_brackets src
                JOIN statutory_rule_sets src_rs ON src_rs.id = src.rule_set_id
                JOIN statutory_rule_sets dst ON dst.dataset_key = 'test-fixture-pcb-2026'
                WHERE src_rs.dataset_key = 'test-fixture-pcb-2024'
                  AND NOT EXISTS (SELECT 1 FROM pcb_brackets cur WHERE cur.rule_set_id = dst.id)
                ON CONFLICT DO NOTHING
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("copy 2026 PCB test brackets");

            sqlx::query(
                r#"
                INSERT INTO pcb_reliefs (
                    rule_set_id, relief_type, amount, effective_year, description
                )
                SELECT dst.id, src.relief_type, src.amount, 2026, src.description
                FROM pcb_reliefs src
                JOIN statutory_rule_sets src_rs ON src_rs.id = src.rule_set_id
                JOIN statutory_rule_sets dst ON dst.dataset_key = 'test-fixture-pcb-2026'
                WHERE src_rs.dataset_key = 'test-fixture-pcb-2024'
                  AND NOT EXISTS (SELECT 1 FROM pcb_reliefs cur WHERE cur.rule_set_id = dst.id)
                ON CONFLICT DO NOTHING
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("copy 2026 PCB test reliefs");

            sqlx::query(
                r#"
                INSERT INTO lindung_24h_rates (
                    rule_set_id, wage_from, wage_to, employee_contribution,
                    effective_from, effective_to
                )
                SELECT rs.id, v.wage_from, v.wage_to, v.contrib,
                       DATE '2026-06-01', DATE '2026-12-31'
                FROM statutory_rule_sets rs
                CROSS JOIN (VALUES
                    (0::bigint, 200000::bigint, 150::bigint),
                    (200001::bigint, 600000::bigint, 250::bigint)
                ) AS v(wage_from, wage_to, contrib)
                WHERE rs.rule_code = 'lindung_24h'
                  AND rs.status = 'verified'
                  AND rs.effective_from <= DATE '2026-12-31'
                  AND rs.effective_to >= DATE '2026-06-01'
                  AND NOT EXISTS (
                      SELECT 1 FROM lindung_24h_rates cur WHERE cur.rule_set_id = rs.id
                  )
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("seed 2026 LINDUNG 24h test bands");

            tx.commit().await.expect("commit 2026 test fixture setup");
        })
        .await;
}

#[tokio::test]
async fn statutory_finite_end_2026_and_fail_closed_2027() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    ensure_2026_verified_fixtures(&pool).await;

    // Verified rule sets must carry a finite effective_to date so 2026 schedules
    // cannot bleed open-endedly into 2027.
    let err = sqlx::query(
        r#"
        INSERT INTO statutory_rule_sets (
            dataset_key, rule_code, effective_from, effective_to, status,
            source_url, source_version, source_sha256,
            verification_notes, verified_at
        ) VALUES (
            $1, 'epf', '2028-01-01', NULL, 'verified',
            'https://example.invalid/open-ended', 'v1', repeat('a', 64),
            'Should fail check constraint', NOW()
        )
        "#,
    )
    .bind(format!("open-ended-epf-{}", Uuid::new_v4()))
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        constraint_name(&err),
        Some("statutory_rule_sets_verified_finite_end_check")
    );

    // 2026-12-31 passes with verified finite 2026 fixtures.
    statutory_rules::require_all_verified(&pool, crate::core::datetime::ymd(2026, 12, 31).unwrap())
        .await
        .expect("verified 2026 rule sets cover 2026-12-31");

    // 2027-01-31 fails closed because verified 2027 rules do not exist.
    let err_2027 = statutory_rules::require_all_verified(
        &pool,
        crate::core::datetime::ymd(2027, 1, 31).unwrap(),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&err_2027, AppError::Validation(msg) if msg.contains("2027-01-31")),
        "expected fail-closed Validation error for 2027-01-31, got {err_2027:?}"
    );

    // Inside a rolled-back transaction, closing pcb_calculator_status keeps
    // 2026 automatic PCB closed without racing other concurrent tests.
    let mut tx = pool.begin().await.expect("begin tx");
    sqlx::query(
        "UPDATE platform_settings SET value = 'disabled' WHERE key = 'pcb_calculator_status'",
    )
    .execute(&mut *tx)
    .await
    .expect("disable pcb gate in rolled-back tx");

    let pcb_err = statutory_rules::require_verified(
        &mut *tx,
        statutory_rules::PCB,
        crate::core::datetime::ymd(2026, 12, 31).unwrap(),
    )
    .await
    .unwrap_err();
    assert!(matches!(pcb_err, AppError::Validation(_)));
    tx.rollback().await.expect("rollback tx");
}

#[tokio::test]
async fn lindung_24h_effective_date_age_and_foreigner_opt_out_guards() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    ensure_2026_verified_fixtures(&pool).await;

    // Before 2026-06-01, LINDUNG 24 JAM returns 0 sen even without verified rows.
    let may_tables = StatutoryTables::load(&pool, crate::core::datetime::ymd(2026, 5, 31).unwrap())
        .await
        .expect("load 2026-05-31 tables");
    let before_commencement =
        lindung_24h_service::calculate_lindung_24h_with(&may_tables, 500_000, false, false)
            .expect("pre-commencement calculation");
    assert_eq!(before_commencement.employee, 0);

    let dec_tables =
        StatutoryTables::load(&pool, crate::core::datetime::ymd(2026, 12, 31).unwrap())
            .await
            .expect("load 2026-12-31 tables");

    // Citizen active -> 250 sen; citizen opted out -> 0 sen; foreigner opted out -> Validation error.
    let citizen =
        lindung_24h_service::calculate_lindung_24h_with(&dec_tables, 500_000, false, false)
            .expect("citizen lindung 24h");
    assert_eq!(citizen.employee, 250);

    let citizen_opted_out =
        lindung_24h_service::calculate_lindung_24h_with(&dec_tables, 500_000, false, true)
            .expect("citizen opt-out lindung 24h");
    assert_eq!(citizen_opted_out.employee, 0);

    let foreigner_opt_out_err =
        lindung_24h_service::calculate_lindung_24h_with(&dec_tables, 500_000, true, true)
            .unwrap_err();
    assert!(matches!(foreigner_opt_out_err, AppError::Validation(_)));

    // DB constraint rejects setting lindung_24h_opted_out = TRUE on a foreign worker.
    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let emp_foreigner = seed_employee(&pool, company_id, Some(group_id), 400_000).await;
    let db_err = sqlx::query(
        "UPDATE employees SET residency_status = 'foreigner', lindung_24h_opted_out = TRUE WHERE id = $1",
    )
    .bind(emp_foreigner)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        constraint_name(&db_err),
        Some("employees_lindung_24h_foreigner_check")
    );

    // No upper age cap in engine: an employee aged 77 (past EPF 75 & EIS 60 limits)
    // still pays LINDUNG 24 JAM when actively employed in Dec 2026.
    let senior_id = seed_employee(&pool, company_id, Some(group_id), 500_000).await;
    sqlx::query(
        "UPDATE employees SET date_of_birth = '1949-01-01', epf_category = NULL WHERE id = $1",
    )
    .bind(senior_id)
    .execute(&pool)
    .await
    .expect("set senior DOB and clear epf_category override");
    let processor = seed_user(&pool, company_id, "payroll_admin").await;

    let run = payroll_engine::process_payroll_inner_with_dimensions(
        &pool,
        company_id,
        group_id,
        2026,
        12,
        crate::core::datetime::ymd(2026, 12, 28).unwrap(),
        None,
        None,
        None,
        processor,
        None,
        None,
        None,
    )
    .await
    .expect("process senior Dec 2026 payroll");

    let senior_item = payroll_items::get_for_employee(&pool, run.id, senior_id)
        .await
        .expect("load senior item")
        .expect("senior payroll item exists");
    assert_eq!(senior_item.epf_employee, 0);
    assert_eq!(senior_item.eis_employee, 0);
    assert_eq!(senior_item.lindung_24h_employee, 250);
}

#[tokio::test]
async fn opening_balances_dec2026_payroll_annual_reporting_and_cross_year_reset() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    ensure_2026_verified_fixtures(&pool).await;

    let company_a = seed_company(&pool).await;
    let group_a = seed_payroll_group(&pool, company_a).await;
    let payroll_admin = seed_user(&pool, company_a, "payroll_admin").await;
    let finance = seed_user(&pool, company_a, "finance").await;
    let finance_auth = auth_for(finance, company_a, &["finance"]);

    sqlx::query(
        r#"UPDATE companies
           SET registration_number = '202001000888',
               tax_number = 'E9988776655',
               epf_number = 'EPF-LAUNCH-01',
               socso_code = 'SOCSO-LAUNCH-01',
               eis_code = 'EIS-LAUNCH-01'
           WHERE id = $1"#,
    )
    .bind(company_a)
    .execute(&pool)
    .await
    .expect("set company A statutory numbers");

    // Ensure 'Annual Leave' type exists for leave opening-balance import.
    let annual_leave_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE company_id = $1 AND lower(name) = 'annual leave' LIMIT 1",
    )
    .bind(company_a)
    .fetch_optional(&pool)
    .await
    .expect("lookup annual leave")
    .unwrap_or(Uuid::nil());
    let annual_leave_id = if annual_leave_id.is_nil() {
        sqlx::query_scalar(
            "INSERT INTO leave_types (company_id, name, default_days) VALUES ($1, 'Annual Leave', 14) RETURNING id",
        )
        .bind(company_a)
        .fetch_one(&pool)
        .await
        .expect("insert annual leave type")
    } else {
        annual_leave_id
    };

    let emp_active = seed_employee(&pool, company_a, Some(group_a), 500_000).await;
    let emp_leaver = seed_employee(&pool, company_a, Some(group_a), 400_000).await;

    sqlx::query(
        r#"UPDATE employees
           SET ic_number = '900101105511',
               tax_identification_number = 'SG10001',
               epf_number = 'EPF-ACT-01',
               socso_number = 'SOC-ACT-01',
               eis_number = 'EIS-ACT-01'
           WHERE id = $1"#,
    )
    .bind(emp_active)
    .execute(&pool)
    .await
    .expect("set active employee statutory numbers");

    sqlx::query(
        r#"UPDATE employees
           SET ic_number = '910505105522',
               tax_identification_number = 'SG10002',
               date_resigned = '2026-09-30',
               is_active = FALSE
           WHERE id = $1"#,
    )
    .bind(emp_leaver)
    .execute(&pool)
    .await
    .expect("set leaver resignation date");

    let active_row = ImportOpeningBalanceRowInput {
        employee_id: Some(emp_active),
        employee_number: None,
        months_worked: 11,
        basic_ytd: 5_500_000,
        allowances_ytd: 0,
        bonus_ytd: 500_000,
        commission_ytd: 100_000,
        overtime_ytd: 200_000,
        unpaid_leave_ytd: 0,
        non_taxable_ytd: 50_000,
        gross_ytd: 6_350_000,
        taxable_gross_ytd: 6_300_000,
        epf_employee_ytd: 605_000,
        epf_employer_ytd: 660_000,
        socso_employee_ytd: 21_450,
        socso_employer_ytd: 75_350,
        eis_employee_ytd: 8_800,
        eis_employer_ytd: 8_800,
        lindung_24h_employee_ytd: 1_500,
        pcb_ytd: 220_000,
        cp38_ytd: 0,
        zakat_ytd: 11_000,
        net_ytd: 5_482_250,
        tp1_relief_ytd: 50_000,
        source_reference: Some("LEGACY-2026-11-001".into()),
        raw_source_json: Some(serde_json::json!({"source_row": 1, "legacy_emp": "A001"})),
        tp3: Some(OpeningTp3Input {
            previous_employer_name: Some("Prior Sdn Bhd".into()),
            previous_income_ytd: 1_000_000,
            previous_epf_ytd: 110_000,
            previous_pcb_ytd: 30_000,
            previous_socso_ytd: 4_000,
            previous_zakat_ytd: Some(0),
        }),
        cp38_directives: None,
        leave_balances: Some(vec![OpeningLeaveBalanceInput {
            leave_type_code: "AL".into(),
            entitled_days: Decimal::new(14, 0),
            taken_days: Decimal::new(6, 0),
            carried_forward: Decimal::new(2, 0),
        }]),
    };
    let leaver_row = ImportOpeningBalanceRowInput {
        employee_id: Some(emp_leaver),
        employee_number: None,
        months_worked: 9,
        basic_ytd: 3_600_000,
        allowances_ytd: 0,
        bonus_ytd: 0,
        commission_ytd: 0,
        overtime_ytd: 0,
        unpaid_leave_ytd: 0,
        non_taxable_ytd: 0,
        gross_ytd: 3_600_000,
        taxable_gross_ytd: 3_600_000,
        epf_employee_ytd: 396_000,
        epf_employer_ytd: 432_000,
        socso_employee_ytd: 17_550,
        socso_employer_ytd: 61_650,
        eis_employee_ytd: 7_200,
        eis_employer_ytd: 7_200,
        lindung_24h_employee_ytd: 1_000,
        pcb_ytd: 90_000,
        cp38_ytd: 10_000,
        zakat_ytd: 0,
        net_ytd: 3_078_250,
        tp1_relief_ytd: 0,
        source_reference: Some("LEGACY-2026-11-002".into()),
        raw_source_json: Some(serde_json::json!({"source_row": 2, "resigned": "2026-09-30"})),
        tp3: None,
        cp38_directives: None,
        leave_balances: None,
    };

    let valid_controls = OpeningControlTotals {
        gross: active_row.gross_ytd + leaver_row.gross_ytd,
        taxable_gross: active_row.taxable_gross_ytd + leaver_row.taxable_gross_ytd,
        pcb: active_row.pcb_ytd + leaver_row.pcb_ytd,
        epf_employee: active_row.epf_employee_ytd + leaver_row.epf_employee_ytd,
        epf_employer: active_row.epf_employer_ytd + leaver_row.epf_employer_ytd,
        socso_employee: active_row.socso_employee_ytd + leaver_row.socso_employee_ytd,
        socso_employer: active_row.socso_employer_ytd + leaver_row.socso_employer_ytd,
        eis_employee: active_row.eis_employee_ytd + leaver_row.eis_employee_ytd,
        eis_employer: active_row.eis_employer_ytd + leaver_row.eis_employer_ytd,
        lindung_24h_employee: active_row.lindung_24h_employee_ytd
            + leaver_row.lindung_24h_employee_ytd,
        cp38: active_row.cp38_ytd + leaver_row.cp38_ytd,
        zakat: active_row.zakat_ytd + leaver_row.zakat_ytd,
    };

    // 1. Mismatched control totals and duplicate rows must fail closed.
    let mut bad_controls = valid_controls.clone();
    bad_controls.gross += 100;
    let ctrl_err = opening_balance_service::import_batch(
        &pool,
        company_a,
        payroll_admin,
        ImportOpeningBalanceBatchRequest {
            tax_year: 2026,
            as_of_month: 11,
            source_system: "LegacyPayroll".into(),
            source_filename: Some("jan_nov_2026.csv".into()),
            source_sha256: None,
            control_totals: bad_controls,
            notes: None,
            rows: vec![active_row.clone(), leaver_row.clone()],
        },
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(ctrl_err, AppError::BadRequest(_)));

    let dup_err = opening_balance_service::import_batch(
        &pool,
        company_a,
        payroll_admin,
        ImportOpeningBalanceBatchRequest {
            tax_year: 2026,
            as_of_month: 11,
            source_system: "LegacyPayroll".into(),
            source_filename: None,
            source_sha256: None,
            control_totals: OpeningControlTotals {
                gross: active_row.gross_ytd * 2,
                ..valid_controls.clone()
            },
            notes: None,
            rows: vec![active_row.clone(), active_row.clone()],
        },
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(dup_err, AppError::BadRequest(_)));

    // 2. Import valid Jan-Nov draft batch.
    let detail = opening_balance_service::import_batch(
        &pool,
        company_a,
        payroll_admin,
        ImportOpeningBalanceBatchRequest {
            tax_year: 2026,
            as_of_month: 11,
            source_system: "LegacyPayroll".into(),
            source_filename: Some("jan_nov_2026.csv".into()),
            source_sha256: None,
            control_totals: valid_controls.clone(),
            notes: Some("Jan-Nov 2026 cutover".into()),
            rows: vec![active_row.clone(), leaver_row.clone()],
        },
        None,
    )
    .await
    .expect("import valid opening balance batch");
    assert_eq!(detail.batch.status, "draft");
    assert_eq!(detail.rows.len(), 2);

    // Leave balance migration is staged on the draft row and NOT yet applied before reconciliation.
    let pre_rec_lb: Option<(Decimal, Decimal, Decimal)> = sqlx::query_as(
        "SELECT entitled_days, taken_days, carried_forward FROM leave_balances WHERE employee_id = $1 AND leave_type_id = $2 AND year = 2026",
    )
    .bind(emp_active)
    .bind(annual_leave_id)
    .fetch_optional(&pool)
    .await
    .expect("query leave balance before reconciliation");
    assert!(
        pre_rec_lb.is_none(),
        "leave balance must not be mutated before draft batch reconciliation"
    );

    // 3. Unreconciled draft blocks Dec 2026 preview and process.
    let dec_pay_date = crate::core::datetime::ymd(2026, 12, 28).unwrap();
    let blocked_preview = payroll_engine::preview_payroll_with_dimensions(
        &pool,
        company_a,
        group_a,
        2026,
        12,
        dec_pay_date,
        None,
        None,
        None,
    )
    .await
    .expect("preview with unreconciled opening balance");
    assert!(!blocked_preview.can_process);
    assert!(
        blocked_preview
            .blocking
            .iter()
            .any(|d| d.code == "unreconciled_opening_balances"),
        "expected unreconciled_opening_balances blocker: {:?}",
        blocked_preview.blocking
    );

    let blocked_process = payroll_engine::process_payroll_inner_with_dimensions(
        &pool,
        company_a,
        group_a,
        2026,
        12,
        dec_pay_date,
        None,
        None,
        None,
        payroll_admin,
        None,
        None,
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(blocked_process, AppError::Validation(_)));

    // 4. Four-eyes reconciliation rejects self-reconcile, succeeds for second reviewer.
    let self_rec_err = opening_balance_service::reconcile_batch(
        &pool,
        company_a,
        detail.batch.id,
        payroll_admin,
        ReconcileOpeningBalanceRequest {
            reconciliation_notes: Some("Self review".into()),
        },
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(self_rec_err, AppError::Forbidden(_)));

    let reconciled = opening_balance_service::reconcile_batch(
        &pool,
        company_a,
        detail.batch.id,
        finance,
        ReconcileOpeningBalanceRequest {
            reconciliation_notes: Some("Verified against legacy GL".into()),
        },
        None,
    )
    .await
    .expect("second-reviewer reconcile batch");
    assert_eq!(reconciled.status, "reconciled");

    // Staged leave balance migration is now persisted upon four-eyes reconciliation.
    let lb_days: (Decimal, Decimal, Decimal) = sqlx::query_as(
        "SELECT entitled_days, taken_days, carried_forward FROM leave_balances WHERE employee_id = $1 AND leave_type_id = $2 AND year = 2026",
    )
    .bind(emp_active)
    .bind(annual_leave_id)
    .fetch_one(&pool)
    .await
    .expect("leave balance created upon opening reconciliation");
    assert_eq!(
        lb_days,
        (Decimal::new(14, 0), Decimal::new(6, 0), Decimal::new(2, 0))
    );

    // 5. Add Dec TP1 claim and active Dec CP38 directive.
    opening_balance_service::create_tp1_claim(
        &pool,
        company_a,
        emp_active,
        payroll_admin,
        false,
        CreateTp1ClaimRequest {
            tax_year: 2026,
            claim_month: 12,
            relief_code: "LIFESTYLE".into(),
            amount_sen: 25_000,
            description: Some("Dec laptop claim".into()),
            source_reference: Some("TP1-2026-12".into()),
        },
        None,
    )
    .await
    .expect("create TP1 claim");

    opening_balance_service::create_cp38_directive(
        &pool,
        company_a,
        emp_active,
        payroll_admin,
        false,
        CreateCp38DirectiveRequest {
            tax_year: 2026,
            directive_reference: "CP38-2026-12-001".into(),
            monthly_amount: 15_000,
            start_month: 12,
            end_month: 12,
            notes: Some("LHDN arrears".into()),
        },
        None,
    )
    .await
    .expect("create CP38 directive");

    // 6. Process Dec 2026 payroll, submit, approve, and verify GL + annual continuity.
    let dec_run = payroll_engine::process_payroll_inner_with_dimensions(
        &pool,
        company_a,
        group_a,
        2026,
        12,
        dec_pay_date,
        None,
        None,
        None,
        payroll_admin,
        None,
        None,
        None,
    )
    .await
    .expect("process Dec 2026 payroll");
    assert_eq!(dec_run.tax_year, 2026);
    assert_eq!(dec_run.contribution_year, 2026);
    assert_eq!(dec_run.contribution_month, 12);
    assert_eq!(dec_run.total_lindung_24h_employee, 250);
    assert_eq!(dec_run.total_cp38, 15_000);

    let dec_item = payroll_items::get_for_employee(&pool, dec_run.id, emp_active)
        .await
        .expect("get active Dec item")
        .expect("active employee item exists");
    assert_eq!(dec_item.cp38_amount, 15_000);
    assert_eq!(dec_item.lindung_24h_employee, 250);
    assert_eq!(
        dec_item.ytd_gross,
        active_row.gross_ytd + dec_item.gross_salary
    );
    assert_eq!(
        dec_item.ytd_lindung_24h_employee,
        active_row.lindung_24h_employee_ytd + dec_item.lindung_24h_employee
    );
    assert_eq!(dec_item.ytd_cp38, 15_000);

    payroll_lifecycle_service::submit_for_approval(
        &pool,
        company_a,
        dec_run.id,
        payroll_admin,
        None,
    )
    .await
    .expect("submit Dec run");
    payroll_lifecycle_service::approve(&pool, company_a, dec_run.id, &finance_auth, None)
        .await
        .expect("approve Dec run");

    let journal = payroll_service::journal_preview(&pool, company_a, dec_run.id)
        .await
        .expect("journal preview");
    assert!(journal.balanced, "GL journal must balance");
    assert_eq!(journal.total_debits, journal.total_credits);
    assert!(
        journal
            .lines
            .iter()
            .any(|l| l.account_code == "2115" && l.side == "credit" && l.amount == 250)
    );
    assert!(
        journal
            .lines
            .iter()
            .any(|l| l.account_code == "2135" && l.side == "credit" && l.amount == 15_000)
    );

    let ea_list = ea_form_service::list_employees_for_ea(&pool, company_a, 2026)
        .await
        .expect("list EA 2026 employees");
    let ea_active = ea_list
        .iter()
        .find(|e| e.employee_id == emp_active)
        .expect("active employee in EA list");
    let ea_leaver = ea_list
        .iter()
        .find(|e| e.employee_id == emp_leaver)
        .expect("pre-Dec leaver preserved in EA list");
    assert_eq!(ea_active.months_worked, 12);
    let dec_taxable = dec_item.taxable_gross.unwrap_or(dec_item.gross_salary);
    assert_eq!(
        ea_active.ytd_gross,
        active_row.taxable_gross_ytd + dec_taxable
    );
    assert_eq!(ea_leaver.months_worked, 9);
    assert_eq!(ea_leaver.ytd_gross, leaver_row.taxable_gross_ytd);

    let ea_active_data = ea_form_service::get_ea_form_data(&pool, company_a, emp_active, 2026)
        .await
        .expect("EA form data active");
    assert_eq!(ea_active_data.ytd_non_taxable, active_row.non_taxable_ytd);
    assert_eq!(
        ea_active_data.ytd_lindung_24h_employee,
        active_row.lindung_24h_employee_ytd + 250
    );
    assert_eq!(ea_active_data.ytd_cp38, 15_000);

    let form_e = statutory_export_service::get_form_e_summary(&pool, company_a, 2026)
        .await
        .expect("Form E 2026 summary");
    assert_eq!(form_e.total_employees, 2);
    assert_eq!(
        form_e.total_gross_remuneration,
        active_row.taxable_gross_ytd + dec_taxable + leaver_row.taxable_gross_ytd
    );
    assert_eq!(form_e.total_cp38, 15_000 + leaver_row.cp38_ytd);

    let cp8d_csv = String::from_utf8(
        statutory_export_service::export_cp8d(&pool, company_a, 2026)
            .await
            .expect("CP8D CSV"),
    )
    .expect("UTF-8 CP8D");
    assert!(cp8d_csv.contains("900101105511"));
    assert!(cp8d_csv.contains("910505105522"));

    let cp39 = String::from_utf8(
        statutory_export_service::export_pcb_cp39(&pool, company_a, 2026, 12)
            .await
            .expect("CP39 export"),
    )
    .expect("UTF-8 CP39");
    assert!(
        cp39.contains("|150.00\n"),
        "CP39 col 6 must carry 150.00 CP38: {cp39}"
    );

    let lindung_csv = String::from_utf8(
        statutory_export_service::export_lindung_24h(&pool, company_a, 2026, 12)
            .await
            .expect("LINDUNG 24h CSV"),
    )
    .expect("UTF-8 LINDUNG 24h");
    assert!(
        lindung_csv.contains("2.50"),
        "LINDUNG CSV must carry 2.50: {lindung_csv}"
    );

    // 7. Cross-year payment & clean 2027 tax-year reset (separate Company B).
    let company_b = seed_company(&pool).await;
    let group_b = seed_payroll_group(&pool, company_b).await;
    let emp_b = seed_employee(&pool, company_b, Some(group_b), 500_000).await;
    let admin_b = seed_user(&pool, company_b, "payroll_admin").await;
    let finance_b = seed_user(&pool, company_b, "finance").await;
    let finance_b_auth = auth_for(finance_b, company_b, &["finance"]);

    let ob_b = opening_balance_service::import_batch(
        &pool,
        company_b,
        admin_b,
        ImportOpeningBalanceBatchRequest {
            tax_year: 2026,
            as_of_month: 11,
            source_system: "LegacyPayroll".into(),
            source_filename: None,
            source_sha256: None,
            control_totals: OpeningControlTotals {
                gross: 5_500_000,
                taxable_gross: 5_500_000,
                pcb: 110_000,
                epf_employee: 605_000,
                epf_employer: 660_000,
                socso_employee: 21_450,
                socso_employer: 75_350,
                eis_employee: 8_800,
                eis_employer: 8_800,
                lindung_24h_employee: 1_500,
                cp38: 0,
                zakat: 0,
            },
            notes: None,
            rows: vec![ImportOpeningBalanceRowInput {
                employee_id: Some(emp_b),
                employee_number: None,
                months_worked: 11,
                basic_ytd: 5_500_000,
                allowances_ytd: 0,
                bonus_ytd: 0,
                commission_ytd: 0,
                overtime_ytd: 0,
                unpaid_leave_ytd: 0,
                non_taxable_ytd: 0,
                gross_ytd: 5_500_000,
                taxable_gross_ytd: 5_500_000,
                epf_employee_ytd: 605_000,
                epf_employer_ytd: 660_000,
                socso_employee_ytd: 21_450,
                socso_employer_ytd: 75_350,
                eis_employee_ytd: 8_800,
                eis_employer_ytd: 8_800,
                lindung_24h_employee_ytd: 1_500,
                pcb_ytd: 110_000,
                cp38_ytd: 0,
                zakat_ytd: 0,
                net_ytd: 4_753_250,
                tp1_relief_ytd: 0,
                source_reference: None,
                raw_source_json: None,
                tp3: None,
                cp38_directives: None,
                leave_balances: None,
            }],
        },
        None,
    )
    .await
    .expect("import company B opening balance");

    opening_balance_service::reconcile_batch(
        &pool,
        company_b,
        ob_b.batch.id,
        finance_b,
        ReconcileOpeningBalanceRequest {
            reconciliation_notes: None,
        },
        None,
    )
    .await
    .expect("reconcile company B batch");

    let jan5_pay_date = crate::core::datetime::ymd(2027, 1, 5).unwrap();
    let cross_preview = payroll_engine::preview_payroll_with_dimensions(
        &pool,
        company_b,
        group_b,
        2026,
        12,
        jan5_pay_date,
        None,
        None,
        None,
    )
    .await
    .expect("cross-year preview");
    assert!(cross_preview.can_process);
    assert_eq!(cross_preview.tax_year, 2027);
    assert_eq!(cross_preview.contribution_year, 2026);
    assert_eq!(cross_preview.contribution_month, 12);
    assert!(
        cross_preview
            .warnings
            .iter()
            .any(|w| w.code == "cross_year_payment")
    );

    let cross_run = payroll_engine::process_payroll_inner_with_dimensions(
        &pool,
        company_b,
        group_b,
        2026,
        12,
        jan5_pay_date,
        None,
        None,
        None,
        admin_b,
        None,
        None,
        None,
    )
    .await
    .expect("process cross-year run");
    assert_eq!(cross_run.tax_year, 2027);
    assert_eq!(cross_run.contribution_year, 2026);
    assert_eq!(cross_run.contribution_month, 12);

    // YTD resets cleanly in tax_year = 2027 (must NOT pull 2026 opening balances).
    let cross_item = payroll_items::get_for_employee(&pool, cross_run.id, emp_b)
        .await
        .expect("get cross-year item")
        .expect("cross-year item exists");
    assert_eq!(cross_item.ytd_gross, cross_item.gross_salary);

    payroll_lifecycle_service::submit_for_approval(&pool, company_b, cross_run.id, admin_b, None)
        .await
        .expect("submit cross-year run");
    payroll_lifecycle_service::approve(&pool, company_b, cross_run.id, &finance_b_auth, None)
        .await
        .expect("approve cross-year run");

    // Remittance exports use contribution_year=2026, contribution_month=12.
    let epf_2026_12 = statutory_export_service::export_epf(&pool, company_b, 2026, 12)
        .await
        .expect("Dec 2026 EPF remittance export includes cross-year run");
    assert!(!epf_2026_12.is_empty());
    let lindung_2026_12 = statutory_export_service::export_lindung_24h(&pool, company_b, 2026, 12)
        .await
        .expect("Dec 2026 LINDUNG remittance export");
    assert!(!lindung_2026_12.is_empty());

    // Form E 2026 carries only the 2026 opening balance; Form E 2027 carries the Jan 2027 pay_date run.
    let form_e_2026 = statutory_export_service::get_form_e_summary(&pool, company_b, 2026)
        .await
        .expect("Form E 2026");
    let form_e_2027 = statutory_export_service::get_form_e_summary(&pool, company_b, 2027)
        .await
        .expect("Form E 2027");
    assert_eq!(form_e_2026.total_gross_remuneration, 5_500_000);
    assert_eq!(
        form_e_2027.total_gross_remuneration,
        cross_item.gross_salary
    );
}

#[tokio::test]
async fn external_verified_payroll_import_and_parallel_run_validation() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    ensure_2026_verified_fixtures(&pool).await;

    // 1. Confirm 2025-02 is fail-closed under automatic statutory rules, yet
    // external-verified import still succeeds with four-eyes approval.
    let unsupported_2025 = statutory_rules::require_all_verified(
        &pool,
        crate::core::datetime::ymd(2025, 2, 28).unwrap(),
    )
    .await
    .unwrap_err();
    assert!(matches!(unsupported_2025, AppError::Validation(_)));

    let company_ext = seed_company(&pool).await;
    let group_ext = seed_payroll_group(&pool, company_ext).await;
    let emp_ext = seed_employee(&pool, company_ext, Some(group_ext), 500_000).await;
    let admin_ext = seed_user(&pool, company_ext, "payroll_admin").await;
    let finance_ext = seed_user(&pool, company_ext, "finance").await;
    let finance_ext_auth = auth_for(finance_ext, company_ext, &["finance"]);

    // Arithmetic mismatch must fail closed.
    let bad_ext = payroll_external_service::import_external_verified_run(
        &pool,
        company_ext,
        admin_ext,
        ImportExternalPayrollRequest {
            payroll_group_id: group_ext,
            period_year: 2025,
            period_month: 2,
            pay_date: Some(crate::core::datetime::ymd(2025, 2, 28).unwrap()),
            tax_year: None,
            contribution_year: None,
            contribution_month: None,
            external_source_system: "SQLPayroll-Verified".into(),
            external_source_sha256: None,
            external_review_notes: None,
            notes: None,
            consume_staged_inputs: true,
            items: vec![ExternalPayrollItemInput {
                employee_id: emp_ext,
                basic_salary: 500_000,
                gross_salary: 500_000,
                taxable_gross: None,
                total_allowances: 0,
                total_overtime: 0,
                total_bonus: 0,
                total_commission: 0,
                total_claims: 0,
                epf_employee: 55_000,
                epf_employer: 65_000,
                socso_employee: 2_000,
                socso_employer: 7_000,
                eis_employee: 800,
                eis_employer: 800,
                lindung_24h_employee: 0,
                pcb_amount: 12_000,
                cp38_amount: 0,
                zakat_amount: 0,
                ptptn_amount: 0,
                tabung_haji_amount: 0,
                total_other_deductions: 0,
                total_deductions: 69_800,
                net_salary: 999_999, // Wrong net!
                employer_cost: None,
            }],
        },
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(bad_ext, AppError::BadRequest(_)));

    let valid_ext = payroll_external_service::import_external_verified_run(
        &pool,
        company_ext,
        admin_ext,
        ImportExternalPayrollRequest {
            payroll_group_id: group_ext,
            period_year: 2025,
            period_month: 2,
            pay_date: Some(crate::core::datetime::ymd(2025, 2, 28).unwrap()),
            tax_year: None,
            contribution_year: None,
            contribution_month: None,
            external_source_system: "SQLPayroll-Verified".into(),
            external_source_sha256: Some("a".repeat(64)),
            external_review_notes: Some("Checked against official e-PCB Plus".into()),
            notes: Some("Contingency external run".into()),
            consume_staged_inputs: true,
            items: vec![ExternalPayrollItemInput {
                employee_id: emp_ext,
                basic_salary: 500_000,
                gross_salary: 500_000,
                taxable_gross: Some(500_000),
                total_allowances: 0,
                total_overtime: 0,
                total_bonus: 0,
                total_commission: 0,
                total_claims: 0,
                epf_employee: 55_000,
                epf_employer: 65_000,
                socso_employee: 2_000,
                socso_employer: 7_000,
                eis_employee: 800,
                eis_employer: 800,
                lindung_24h_employee: 0,
                pcb_amount: 12_000,
                cp38_amount: 0,
                zakat_amount: 0,
                ptptn_amount: 0,
                tabung_haji_amount: 0,
                total_other_deductions: 0,
                total_deductions: 69_800,
                net_salary: 430_200,
                employer_cost: Some(572_800),
            }],
        },
        None,
    )
    .await
    .expect("import external verified 2025-02 run");
    assert_eq!(valid_ext.payroll_run.calculation_mode, "external_verified");
    assert_eq!(
        valid_ext.payroll_run.external_source_sha256.as_deref(),
        Some("a".repeat(64).as_str())
    );
    assert_eq!(valid_ext.payroll_run.status, "processed");

    payroll_lifecycle_service::submit_for_approval(
        &pool,
        company_ext,
        valid_ext.payroll_run.id,
        admin_ext,
        None,
    )
    .await
    .expect("submit external run");
    let admin_auth = auth_for(
        admin_ext,
        company_ext,
        &["payroll_admin", "approve_payroll"],
    );
    let self_approve = payroll_lifecycle_service::approve(
        &pool,
        company_ext,
        valid_ext.payroll_run.id,
        &admin_auth,
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(self_approve, AppError::Forbidden(_)));

    let approved = payroll_lifecycle_service::approve(
        &pool,
        company_ext,
        valid_ext.payroll_run.id,
        &finance_ext_auth,
        None,
    )
    .await
    .expect("second reviewer approve external run");
    assert_eq!(approved.status, "approved");

    // 2. Parallel-run validation against 2026-12 verified engine rules:
    // import an external Dec 2026 run with a deliberate +RM10.00 PCB diff and
    // verify parallel_validate_run surfaces the exact diff without mutating anything.
    let company_par = seed_company(&pool).await;
    let group_par = seed_payroll_group(&pool, company_par).await;
    let emp_par = seed_employee(&pool, company_par, Some(group_par), 500_000).await;
    let admin_par = seed_user(&pool, company_par, "payroll_admin").await;

    let dec_pay_date = crate::core::datetime::ymd(2026, 12, 28).unwrap();
    let baseline = payroll_engine::preview_payroll_with_dimensions(
        &pool,
        company_par,
        group_par,
        2026,
        12,
        dec_pay_date,
        None,
        None,
        None,
    )
    .await
    .expect("engine baseline preview");
    let base_emp = &baseline.employees[0];
    let ext_pcb = base_emp.pcb_amount + 1_000;
    let ext_ded = base_emp.total_deductions + 1_000;
    let ext_net = base_emp.net_salary - 1_000;

    let ext_dec = payroll_external_service::import_external_verified_run(
        &pool,
        company_par,
        admin_par,
        ImportExternalPayrollRequest {
            payroll_group_id: group_par,
            period_year: 2026,
            period_month: 12,
            pay_date: Some(dec_pay_date),
            tax_year: None,
            contribution_year: None,
            contribution_month: None,
            external_source_system: "e-PCB Plus".into(),
            external_source_sha256: None,
            external_review_notes: Some("Parallel validation fixture".into()),
            notes: None,
            consume_staged_inputs: true,
            items: vec![ExternalPayrollItemInput {
                employee_id: emp_par,
                basic_salary: base_emp.basic_salary,
                gross_salary: base_emp.gross_salary,
                taxable_gross: Some(base_emp.gross_salary),
                total_allowances: base_emp.total_allowances,
                total_overtime: base_emp.total_overtime,
                total_bonus: 0,
                total_commission: 0,
                total_claims: base_emp.total_claims,
                epf_employee: base_emp.epf_employee,
                epf_employer: baseline.total_epf_employer,
                socso_employee: base_emp.socso_employee,
                socso_employer: baseline.total_socso_employer,
                eis_employee: base_emp.eis_employee,
                eis_employer: baseline.total_eis_employer,
                lindung_24h_employee: base_emp.lindung_24h_employee,
                pcb_amount: ext_pcb,
                cp38_amount: base_emp.cp38_amount,
                zakat_amount: baseline.total_zakat,
                ptptn_amount: 0,
                tabung_haji_amount: 0,
                total_other_deductions: ext_ded
                    - (base_emp.epf_employee
                        + base_emp.socso_employee
                        + base_emp.eis_employee
                        + base_emp.lindung_24h_employee
                        + ext_pcb
                        + base_emp.cp38_amount
                        + baseline.total_zakat),
                total_deductions: ext_ded,
                net_salary: ext_net,
                employer_cost: Some(base_emp.employer_cost),
            }],
        },
        None,
    )
    .await
    .expect("import external Dec 2026 run for parallel validation");

    let report =
        payroll_external_service::parallel_validate_run(&pool, company_par, ext_dec.payroll_run.id)
            .await
            .expect("parallel validate run");
    assert!(
        report.can_compare,
        "expected can_compare == true: {:?}",
        report.blocking
    );
    assert_eq!(report.matched_employees, 0);
    assert_eq!(report.mismatched_employees, 1);
    assert_eq!(report.total_pcb_diff_sen, 1_000);
    assert_eq!(report.total_net_diff_sen, -1_000);
    assert_eq!(report.diffs[0].max_abs_diff_sen, 1_000);
}
