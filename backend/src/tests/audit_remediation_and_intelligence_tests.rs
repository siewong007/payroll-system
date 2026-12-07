use uuid::Uuid;

use crate::core::datetime::ymd;
use crate::models::payroll_intelligence::CompensationSimulateRequest;
use crate::services::{backup_service, payroll_engine, payroll_intelligence_service};
use crate::tests::support::{
    seed_company, seed_employee, seed_payroll_group, seed_user, skip_if_no_db,
};

#[tokio::test]
async fn backup_wave4_manager_hierarchy_wave5_tables_and_tenant_id_guards() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let other_company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let super_admin_id = seed_user(&pool, company_id, "super_admin").await;
    let delegate_id = seed_user(&pool, company_id, "hr_manager").await;
    let foreign_user_id = seed_user(&pool, other_company_id, "admin").await;

    let mgr_id = seed_employee(&pool, company_id, Some(group_id), 800_000).await;
    let sub_id = seed_employee(&pool, company_id, Some(group_id), 450_000).await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(mgr_id)
        .bind(sub_id)
        .execute(&pool)
        .await
        .expect("set manager_id");

    // Seed all 5 Wave 5 tables
    sqlx::query(
        r#"INSERT INTO approval_rules (company_id, entity_type, min_amount_sen, min_days, required_levels, escalate_role, created_by)
           VALUES ($1, 'claim', 100000, 0, 2, 'finance', $2)"#,
    )
    .bind(company_id)
    .bind(super_admin_id)
    .execute(&pool)
    .await
    .expect("seed approval_rule");

    sqlx::query(
        r#"INSERT INTO approval_delegations (company_id, delegator_user_id, delegate_user_id, scope, starts_at, ends_at, created_by)
           VALUES ($1, $2, $3, 'all', '2024-06-01', '2024-06-15', $2)"#,
    )
    .bind(company_id)
    .bind(super_admin_id)
    .bind(delegate_id)
    .execute(&pool)
    .await
    .expect("seed approval_delegation");

    sqlx::query(
        r#"INSERT INTO employee_change_requests (company_id, employee_id, requested_by, request_type, payload, status)
           VALUES ($1, $2, $3, 'contact_details', '{"phone": "+60123456789"}'::jsonb, 'pending')"#,
    )
    .bind(company_id)
    .bind(sub_id)
    .bind(super_admin_id)
    .execute(&pool)
    .await
    .expect("seed change_request");

    sqlx::query(
        r#"INSERT INTO shift_swaps (company_id, requester_employee_id, target_employee_id, requester_work_date, target_work_date, status, created_by)
           VALUES ($1, $2, $3, '2024-06-10', '2024-06-11', 'pending_manager', $4)"#,
    )
    .bind(company_id)
    .bind(sub_id)
    .bind(mgr_id)
    .bind(super_admin_id)
    .execute(&pool)
    .await
    .expect("seed shift_swap");

    let (pair_a, pair_b) = if mgr_id < sub_id {
        (mgr_id, sub_id)
    } else {
        (sub_id, mgr_id)
    };
    sqlx::query(
        r#"INSERT INTO attendance_anomaly_dismissals (company_id, employee_a_id, employee_b_id, reason, dismissed_by)
           VALUES ($1, $2, $3, 'Carpool commuting pair verified', $4)"#,
    )
    .bind(company_id)
    .bind(pair_a)
    .bind(pair_b)
    .bind(super_admin_id)
    .execute(&pool)
    .await
    .expect("seed anomaly dismissal");

    let mut backup = backup_service::export_company(&pool, company_id)
        .await
        .expect("export company backup");
    assert_eq!(backup.metadata.format_version, "1.2");
    assert_eq!(backup.approval_rules.len(), 1);
    assert_eq!(backup.approval_delegations.len(), 1);
    assert_eq!(backup.employee_change_requests.len(), 1);
    assert_eq!(backup.shift_swaps.len(), 1);
    assert_eq!(backup.attendance_anomaly_dismissals.len(), 1);

    // Rename for a create-new restore
    backup.company.name = format!("{}-Restored", backup.company.name);

    // Inject an invalid foreign delegation + bogus company config to test defensive sanitization
    let mut bad_delegation_backup: crate::models::backup::CompanyBackup =
        serde_json::from_value(serde_json::to_value(&backup).expect("to_value"))
            .expect("from_value");
    bad_delegation_backup.company.logo_url = Some("javascript:alert(1)".into());
    bad_delegation_backup.company.festive_theme = Some("invalid_theme".into());
    bad_delegation_backup.company.payslip_pdf_password_mode = Some("bad_mode".into());
    bad_delegation_backup.approval_delegations[0].delegate_user_id = foreign_user_id;

    let res =
        backup_service::import_company(&pool, bad_delegation_backup, None, super_admin_id, None)
            .await
            .expect("import restored company");

    let restored_id = res.new_company_id;
    assert!(
        res.warnings
            .iter()
            .any(|w| w.contains("approval delegation(s)")),
        "foreign delegation must be skipped with warning: {:?}",
        res.warnings
    );

    // Verify 2-pass manager_id restoration on subordinate employee
    let mgr_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM employees e JOIN employees m ON e.manager_id = m.id WHERE e.company_id = $1 AND m.company_id = $1",
    )
    .bind(restored_id)
    .fetch_one(&pool)
    .await
    .expect("count manager hierarchy");
    assert_eq!(mgr_count, 1);

    // Verify canonical anomaly pair constraint held after UUIDv7 remapping
    let pair_ok: bool = sqlx::query_scalar(
        "SELECT employee_a_id < employee_b_id FROM attendance_anomaly_dismissals WHERE company_id = $1",
    )
    .bind(restored_id)
    .fetch_one(&pool)
    .await
    .expect("verify canonical pair");
    assert!(pair_ok);

    // Verify clean Wave 5 tables count
    let swap_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM shift_swaps WHERE company_id = $1")
            .bind(restored_id)
            .fetch_one(&pool)
            .await
            .expect("count shift swaps");
    assert_eq!(swap_count, 1);

    // Reject unmapped foreign UUID in payroll_runs.employee_ids
    let mut bad_run_emp_backup: crate::models::backup::CompanyBackup =
        serde_json::from_value(serde_json::to_value(&backup).expect("to_value"))
            .expect("from_value");
    bad_run_emp_backup.company.name = format!("{}-BadRunEmp", backup.company.name);
    if bad_run_emp_backup.payroll_runs.is_empty() {
        let now = time::OffsetDateTime::now_utc();
        bad_run_emp_backup
            .payroll_runs
            .push(crate::models::backup::PayrollRunExport {
                id: Uuid::new_v4(),
                company_id,
                payroll_group_id: group_id,
                period_year: 2024,
                period_month: 6,
                period_start: ymd(2024, 6, 1).unwrap(),
                period_end: ymd(2024, 6, 30).unwrap(),
                pay_date: ymd(2024, 6, 28).unwrap(),
                status: "processed".into(),
                total_gross: 0,
                total_net: 0,
                total_employer_cost: 0,
                total_epf_employee: 0,
                total_epf_employer: 0,
                total_socso_employee: 0,
                total_socso_employer: 0,
                total_eis_employee: 0,
                total_eis_employer: 0,
                total_pcb: 0,
                total_zakat: 0,
                employee_count: 0,
                version: 1,
                notes: None,
                cancelled_at: None,
                cancel_reason: None,
                calculation_snapshot: None,
                tax_year: Some(2024),
                contribution_year: Some(2024),
                contribution_month: Some(6),
                total_lindung_24h_employee: 0,
                total_cp38: 0,
                run_type: Some("off_cycle".into()),
                run_sequence: Some(1),
                employee_ids: Some(vec![Uuid::new_v4()]),
                calculation_mode: Some("engine".into()),
                external_source_system: None,
                external_source_sha256: None,
                external_review_notes: None,
                created_at: now,
                updated_at: now,
            });
    } else {
        bad_run_emp_backup.payroll_runs[0].employee_ids = Some(vec![Uuid::new_v4()]);
    }
    let err = backup_service::import_company(&pool, bad_run_emp_backup, None, super_admin_id, None)
        .await
        .expect_err("foreign employee_ids must fail");
    assert!(
        format!("{err:?}").contains("payroll_runs.employee_ids"),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn pay_intelligence_variance_forensics_reconciles_bridge_drivers_and_anomalies() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };

    let company_id = seed_company(&pool).await;
    let group_id = seed_payroll_group(&pool, company_id).await;
    let actor_id = seed_user(&pool, company_id, "payroll_admin").await;

    let emp1 = seed_employee(&pool, company_id, Some(group_id), 500_000).await;
    let emp2 = seed_employee(&pool, company_id, Some(group_id), 400_000).await;

    let may_run = payroll_engine::process_payroll(
        &pool,
        company_id,
        group_id,
        2024,
        5,
        ymd(2024, 5, 28).unwrap(),
        actor_id,
        None,
        None,
    )
    .await
    .expect("process May payroll");

    // Promote emp1 (+RM 2,000), retire emp2, onboard emp3 (+RM 6,000)
    sqlx::query("UPDATE employees SET basic_salary = 700000 WHERE id = $1")
        .bind(emp1)
        .execute(&pool)
        .await
        .expect("raise emp1");
    sqlx::query(
        "UPDATE employees SET is_active = FALSE, date_resigned = '2024-05-31' WHERE id = $1",
    )
    .bind(emp2)
    .execute(&pool)
    .await
    .expect("retire emp2");
    let _emp3 = seed_employee(&pool, company_id, Some(group_id), 600_000).await;

    let june_run = payroll_engine::process_payroll(
        &pool,
        company_id,
        group_id,
        2024,
        6,
        ymd(2024, 6, 28).unwrap(),
        actor_id,
        None,
        None,
    )
    .await
    .expect("process June payroll");

    let variance =
        payroll_intelligence_service::compute_run_variance(&pool, company_id, june_run.id, None)
            .await
            .expect("compute variance");

    let base = variance.baseline_run.as_ref().expect("baseline detected");
    assert_eq!(base.id, may_run.id);
    assert_eq!(variance.headcount_bridge.retained_count, 1);
    assert_eq!(variance.headcount_bridge.joiner_count, 1);
    assert_eq!(variance.headcount_bridge.leaver_count, 1);
    assert!(variance.headcount_bridge.reconciles_gross);
    assert!(variance.headcount_bridge.reconciles_net);
    assert_eq!(
        variance.headcount_bridge.joiner_gross_impact_sen
            - variance.headcount_bridge.leaver_gross_impact_sen
            + variance.headcount_bridge.retained_gross_delta_sen,
        variance.totals_delta.gross_delta_sen
    );

    assert!(variance.anomalies.iter().any(|a| a.kind == "net_pay_spike"));
    assert!(variance.anomalies.iter().any(|a| a.kind == "new_joiner"));
    assert!(variance.anomalies.iter().any(|a| a.kind == "leaver"));

    let driver_gross_delta: i64 = variance
        .drivers
        .iter()
        .filter(|d| d.category == "earning")
        .map(|d| d.delta_sen)
        .sum::<i64>()
        - variance
            .drivers
            .iter()
            .find(|d| d.key == "unpaid_leave")
            .map_or(0, |d| d.delta_sen);
    assert_eq!(driver_gross_delta, variance.totals_delta.gross_delta_sen);
}

#[tokio::test]
async fn pay_intelligence_forward_and_reverse_gross_up_sweep() {
    let Some(pool) = skip_if_no_db().await else {
        return;
    };
    let company_id = seed_company(&pool).await;

    let forward_req = CompensationSimulateRequest {
        mode: "forward".into(),
        amount_sen: 500_000,
        employee_id: None,
        monthly_taxable_allowances_sen: 0,
        monthly_non_taxable_allowances_sen: 0,
        bonus_sen: 0,
        commission_sen: 0,
        overtime_sen: 0,
        bik_monthly_sen: 0,
        vola_monthly_sen: 0,
        month: Some(6),
        tax_year: Some(2024),
        age: Some(30),
        residency_status: Some("citizen".into()),
        epf_category: None,
        is_tax_resident: Some(true),
        marital_status: Some("single".into()),
        working_spouse: Some(false),
        num_children: Some(0),
        num_children_18_plus_edu: Some(0),
        num_disabled_children: Some(0),
        is_disabled: Some(false),
        spouse_disabled: Some(false),
        zakat_monthly_sen: Some(0),
        hrdf_applicable: Some(true),
        lindung_24h_opted_out: Some(false),
        socso_prior_contributor: Some(false),
        eis_prior_contributor: Some(false),
    };
    let fwd = payroll_intelligence_service::simulate_compensation(&pool, company_id, forward_req)
        .await
        .expect("forward sim");
    assert_eq!(fwd.epf_category, "A");
    assert!(fwd.net_salary_sen < 500_000);
    assert!(fwd.total_employer_cost_sen > 500_000);

    // Reverse gross-up sweep across statutory brackets and table steps
    for target_net in [
        280_000_i64,
        350_000,
        440_000,
        485_000,
        520_000,
        650_000,
        950_000,
        1_450_000,
        2_150_000,
        fwd.net_salary_sen,
    ] {
        let rev = payroll_intelligence_service::simulate_compensation(
            &pool,
            company_id,
            CompensationSimulateRequest {
                mode: "gross_up".into(),
                amount_sen: target_net,
                employee_id: None,
                monthly_taxable_allowances_sen: 0,
                monthly_non_taxable_allowances_sen: 0,
                bonus_sen: 0,
                commission_sen: 0,
                overtime_sen: 0,
                bik_monthly_sen: 0,
                vola_monthly_sen: 0,
                month: Some(6),
                tax_year: Some(2024),
                age: Some(30),
                residency_status: Some("citizen".into()),
                epf_category: None,
                is_tax_resident: Some(true),
                marital_status: Some("single".into()),
                working_spouse: Some(false),
                num_children: Some(0),
                num_children_18_plus_edu: Some(0),
                num_disabled_children: Some(0),
                is_disabled: Some(false),
                spouse_disabled: Some(false),
                zakat_monthly_sen: Some(0),
                hrdf_applicable: Some(true),
                lindung_24h_opted_out: Some(false),
                socso_prior_contributor: Some(false),
                eis_prior_contributor: Some(false),
            },
        )
        .await
        .expect("reverse gross-up sim");

        assert!(
            rev.net_salary_sen >= target_net,
            "target {target_net} got net {}",
            rev.net_salary_sen
        );
        assert!(rev.total_employer_cost_sen >= rev.gross_salary_sen);
    }

    // Verify KWSP Part A 13% bonus proviso detection in simulator
    let proviso = payroll_intelligence_service::simulate_compensation(
        &pool,
        company_id,
        CompensationSimulateRequest {
            mode: "forward".into(),
            amount_sen: 450_000,
            employee_id: None,
            monthly_taxable_allowances_sen: 0,
            monthly_non_taxable_allowances_sen: 0,
            bonus_sen: 200_000,
            commission_sen: 0,
            overtime_sen: 0,
            bik_monthly_sen: 0,
            vola_monthly_sen: 0,
            month: Some(6),
            tax_year: Some(2024),
            age: Some(30),
            residency_status: Some("citizen".into()),
            epf_category: None,
            is_tax_resident: Some(true),
            marital_status: Some("single".into()),
            working_spouse: Some(false),
            num_children: Some(0),
            num_children_18_plus_edu: Some(0),
            num_disabled_children: Some(0),
            is_disabled: Some(false),
            spouse_disabled: Some(false),
            zakat_monthly_sen: Some(0),
            hrdf_applicable: Some(true),
            lindung_24h_opted_out: Some(false),
            socso_prior_contributor: Some(false),
            eis_prior_contributor: Some(false),
        },
    )
    .await
    .expect("bonus proviso sim");
    assert!(proviso.marginal.epf_bonus_proviso_triggered);
    // 650,000 * 13% = 84,500 (exact whole Ringgit)
    assert_eq!(proviso.epf_employer_sen, 84_500);
}
