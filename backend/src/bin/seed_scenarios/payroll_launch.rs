use payroll_system::core::crypto::sha256_hex;
use payroll_system::core::datetime::ymd;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::builders::insert_employee;
use super::helpers::det_id;
use super::shifts_attendance::HotelScenarioIds;

#[allow(clippy::too_many_arguments)]
pub(super) async fn seed_payroll_launch_and_sod(
    pool: &PgPool,
    c_kl: Uuid,
    c_jb: Uuid,
    pg_kl: Uuid,
    kl_admin_id: Uuid,
    kl_payroll_admin_id: Uuid,
    kl_hr_manager_id: Uuid,
    kl_finance_id: Uuid,
    emp_kl_std: Uuid,
    emp_kl_married_zakat: Uuid,
    emp_kl_high: Uuid,
    emp_jb_shift1: Uuid,
    hotel: &HotelScenarioIds,
) -> Result<(), Box<dyn std::error::Error>> {
    // 1. Additional statutory archetypes: Age-75+ citizen (EPF s.43(1)) & below-minimum-wage part-time
    let emp_age75 = insert_employee(
        pool,
        "kl-age75",
        c_kl,
        Some(pg_kl),
        "KL-75-01",
        "Hj Osman Aged 76 Advisor",
        Some(ymd(1950, 3, 10).unwrap()),
        "male",
        "malay",
        "Malaysian",
        "citizen",
        "married",
        false,
        0,
        Some("E"),
        true,
        5_000,
        0,
        0,
        "Executive",
        "Senior Advisor",
        "contract",
        ymd(2024, 1, 1).unwrap(),
        None,
        None,
        None,
        None,
        400_000,
        None,
        None,
        "5140-8800-7501",
        true,
        "osman76@aureliatech.test",
    )
    .await?;

    let _emp_part_min = insert_employee(
        pool,
        "kl-parttime-below-mw",
        c_kl,
        Some(pg_kl),
        "KL-PT-01",
        "Nurul Part-Time Assistant",
        Some(ymd(2002, 8, 21).unwrap()),
        "female",
        "malay",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        true,
        0,
        0,
        0,
        "Operations",
        "Part-Time Coordinator",
        "part_time",
        ymd(2026, 2, 1).unwrap(),
        None,
        None,
        None,
        None,
        120_000, // RM1,200 (< RM1,700 -> exercises below_minimum_wage diagnostic)
        Some(1_200),
        None,
        "5140-8800-7502",
        true,
        "parttime@aureliatech.test",
    )
    .await?;

    // 2. Payroll opening balance batches:
    //    Batch A (reconciled, Jan-Nov 2026) on Salim Inn Hospitality
    let ob_batch_reconciled = det_id("ob-batch:hotel-2026-11");
    let src_sha_rec = sha256_hex(b"dev-seed-hotel-opening-balance-nov-2026");
    sqlx::query(
        r#"
        INSERT INTO payroll_opening_balance_batches (
            id, company_id, tax_year, as_of_month, source_system, source_filename, source_sha256,
            status, employee_count,
            control_total_gross, control_total_taxable_gross, control_total_pcb,
            control_total_epf_employee, control_total_epf_employer,
            control_total_socso_employee, control_total_socso_employer,
            control_total_eis_employee, control_total_eis_employer,
            control_total_lindung_24h_employee, control_total_cp38, control_total_zakat,
            notes, imported_by, reconciled_by, reconciled_at, reconciliation_notes
        ) VALUES (
            $1, $2, 2026, 11, 'SQL Payroll 2026', 'saliminn_ytd_nov2026.csv', $3,
            'reconciled', 2,
            6270000, 6270000, 145000,
            689700, 560000,
            32450, 113850,
            12540, 12540,
            2400, 50000, 0,
            'Mid-year migration verified against SQL Payroll YTD summary',
            $4, $5, NOW() - INTERVAL '12 days', 'Four-eyes reconciliation completed'
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(ob_batch_reconciled)
    .bind(hotel.company_id)
    .bind(&src_sha_rec)
    .bind(kl_payroll_admin_id)
    .bind(kl_finance_id)
    .execute(pool)
    .await?;

    for (
        okey,
        eid,
        basic,
        gross,
        pcb,
        epf_ee,
        epf_er,
        soc_ee,
        soc_er,
        eis_ee,
        eis_er,
        l24,
        cp38,
        net,
    ) in [
        (
            "hotel-hana",
            hotel.employees[0],
            2_860_000_i64,
            2_860_000_i64,
            0_i64,
            314_600_i64,
            371_800_i64,
            14_850_i64,
            52_250_i64,
            5_720_i64,
            5_720_i64,
            0_i64,
            0_i64,
            2_524_830_i64,
        ),
        (
            "hotel-razak",
            hotel.employees[1],
            3_410_000_i64,
            3_410_000_i64,
            145_000_i64,
            375_100_i64,
            188_200_i64,
            17_600_i64,
            61_600_i64,
            6_820_i64,
            6_820_i64,
            2_400_i64,
            50_000_i64,
            2_810_080_i64,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO employee_opening_balances (
                id, batch_id, company_id, employee_id, tax_year, as_of_month, months_worked,
                basic_ytd, allowances_ytd, bonus_ytd, commission_ytd, overtime_ytd,
                unpaid_leave_ytd, non_taxable_ytd, gross_ytd, taxable_gross_ytd,
                epf_employee_ytd, epf_employer_ytd, socso_employee_ytd, socso_employer_ytd,
                eis_employee_ytd, eis_employer_ytd, lindung_24h_employee_ytd,
                pcb_ytd, cp38_ytd, zakat_ytd, net_ytd, tp1_relief_ytd,
                source_reference, raw_source_json, staged_side_effects
            ) VALUES (
                $1, $2, $3, $4, 2026, 11, 11,
                $5, 0, 0, 0, 0, 0, 0, $6, $6,
                $7, $8, $9, $10, $11, $12, $13,
                $14, $15, 0, $16, 150000,
                $17, $18, NULL
            )
            ON CONFLICT (batch_id, employee_id) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("ob-row:{okey}")))
        .bind(ob_batch_reconciled)
        .bind(hotel.company_id)
        .bind(eid)
        .bind(basic)
        .bind(gross)
        .bind(epf_ee)
        .bind(epf_er)
        .bind(soc_ee)
        .bind(soc_er)
        .bind(eis_ee)
        .bind(eis_er)
        .bind(l24)
        .bind(pcb)
        .bind(cp38)
        .bind(net)
        .bind(format!("SQLPAY-{}", okey))
        .bind(json!({"source": "SQL Payroll 2026", "as_of_month": 11, "reconciled": true}))
        .execute(pool)
        .await?;
    }

    // Batch B (draft, awaiting four-eyes reconciliation with staged_side_effects) on Selatan Mfg
    let ob_batch_draft = det_id("ob-batch:jb-2026-11-draft");
    let src_sha_draft = sha256_hex(b"dev-seed-jb-opening-balance-nov-2026-draft");
    sqlx::query(
        r#"
        INSERT INTO payroll_opening_balance_batches (
            id, company_id, tax_year, as_of_month, source_system, source_filename, source_sha256,
            status, employee_count,
            control_total_gross, control_total_taxable_gross, control_total_pcb,
            control_total_epf_employee, control_total_epf_employer,
            control_total_socso_employee, control_total_socso_employer,
            control_total_eis_employee, control_total_eis_employer,
            control_total_lindung_24h_employee, control_total_cp38, control_total_zakat,
            notes, imported_by
        ) VALUES (
            $1, $2, 2026, 11, 'AutoCount Payroll', 'selatan_ytd_nov2026.csv', $3,
            'draft', 1,
            3520000, 3520000, 62000,
            387200, 457600,
            18150, 63800,
            7040, 7040,
            0, 0, 11000,
            'Draft batch with staged_side_effects ready for four-eyes approval',
            $4
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(ob_batch_draft)
    .bind(c_jb)
    .bind(&src_sha_draft)
    .bind(kl_payroll_admin_id)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO employee_opening_balances (
            id, batch_id, company_id, employee_id, tax_year, as_of_month, months_worked,
            basic_ytd, allowances_ytd, gross_ytd, taxable_gross_ytd,
            epf_employee_ytd, epf_employer_ytd, socso_employee_ytd, socso_employer_ytd,
            eis_employee_ytd, eis_employer_ytd, pcb_ytd, zakat_ytd, net_ytd, tp1_relief_ytd,
            source_reference, raw_source_json, staged_side_effects
        ) VALUES (
            $1, $2, $3, $4, 2026, 11, 11,
            3520000, 0, 3520000, 3520000,
            387200, 457600, 18150, 63800,
            7040, 7040, 62000, 11000, 2997810, 120000,
            'AUTOCOUNT-JB-001',
            '{"source":"AutoCount Payroll","sheet":"YTD_Nov"}'::jsonb,
            '{"cp38":{"monthly_amount":15000,"start_month":12,"end_month":12},"leave_balance":{"carried_forward":3.0}}'::jsonb
        )
        ON CONFLICT (batch_id, employee_id) DO NOTHING
        "#,
    )
    .bind(det_id("ob-row:jb-shift1"))
    .bind(ob_batch_draft)
    .bind(c_jb)
    .bind(emp_jb_shift1)
    .execute(pool)
    .await?;

    // 3. TP1 monthly tax relief claims (`employee_tp1_claims`)
    for (tkey, eid, month, code, amt, desc) in [
        (
            "std-lifestyle",
            emp_kl_std,
            11,
            "lifestyle_relief",
            120_000_i64,
            "Laptop & books receipt (TP1)",
        ),
        (
            "high-medical",
            emp_kl_high,
            11,
            "medical_insurance",
            240_000_i64,
            "Annual family medical policy (TP1)",
        ),
        (
            "high-life",
            emp_kl_high,
            12,
            "life_insurance",
            180_000_i64,
            "Life insurance premium (TP1)",
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO employee_tp1_claims (
                id, company_id, employee_id, tax_year, claim_month, relief_code,
                amount_sen, description, source_reference, created_by
            ) VALUES ($1, $2, $3, 2026, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("tp1:{tkey}")))
        .bind(c_kl)
        .bind(eid)
        .bind(month)
        .bind(code)
        .bind(amt)
        .bind(desc)
        .bind(format!("TP1-REF-{tkey}"))
        .bind(kl_hr_manager_id)
        .execute(pool)
        .await?;
    }

    // 4. CP38 LHDN salary deduction directives (`employee_cp38_directives`)
    for (ckey, eid, ref_no, amt, sm, em, active, notes) in [
        (
            "high-active",
            emp_kl_high,
            "CP38/2026/88412",
            25_000_i64,
            6,
            12,
            true,
            "Active LHDN CP38 instalment Jun-Dec 2026",
        ),
        (
            "zakat-ended",
            emp_kl_married_zakat,
            "CP38/2026/44109",
            15_000_i64,
            1,
            5,
            false,
            "Completed Jan-May 2026 CP38 instalment",
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO employee_cp38_directives (
                id, company_id, employee_id, tax_year, directive_reference,
                monthly_amount, start_month, end_month, is_active, notes, created_by
            ) VALUES ($1, $2, $3, 2026, $4, $5, $6, $7, $8, $9, $10)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("cp38:{ckey}")))
        .bind(c_kl)
        .bind(eid)
        .bind(ref_no)
        .bind(amt)
        .bind(sm)
        .bind(em)
        .bind(active)
        .bind(notes)
        .bind(kl_payroll_admin_id)
        .execute(pool)
        .await?;
    }

    // 5. External-verified + cross-year pay_date payroll run (`payroll_runs`, `payroll_items`, `payroll_item_details`)
    let ext_run_id = det_id("pr:hotel-2026-12-external");
    let ext_sha = sha256_hex(b"dev-seed-hotel-external-verified-2026-12");
    sqlx::query(
        r#"
        INSERT INTO payroll_runs (
            id, company_id, payroll_group_id, period_year, period_month,
            period_start, period_end, pay_date, status,
            total_gross, total_net, total_employer_cost,
            total_epf_employee, total_epf_employer,
            total_socso_employee, total_socso_employer,
            total_eis_employee, total_eis_employer,
            total_pcb, total_zakat, employee_count, version,
            processed_by, processed_at, created_by, notes,
            tax_year, contribution_year, contribution_month,
            total_lindung_24h_employee, total_cp38,
            calculation_mode, external_source_system, external_source_sha256, external_review_notes
        ) VALUES (
            $1, $2, $3, 2026, 12,
            DATE '2026-12-01', DATE '2026-12-31', DATE '2027-01-04', 'processed',
            570000, 488200, 650650,
            62700, 67200,
            2900, 10200,
            1100, 1100,
            0, 0, 2, 1,
            $4, NOW() - INTERVAL '1 day', $4,
            'Cross-year pay_date (2027-01-04) external_verified contingency run',
            2027, 2026, 12,
            250, 15000,
            'external_verified', 'SQL Payroll 2026', $5,
            'Verified against external PCB comparator before LHDN MTD cutover'
        )
        ON CONFLICT (company_id, payroll_group_id, period_year, period_month, version) DO NOTHING
        "#,
    )
    .bind(ext_run_id)
    .bind(hotel.company_id)
    .bind(hotel.payroll_group_id)
    .bind(kl_payroll_admin_id)
    .bind(&ext_sha)
    .execute(pool)
    .await?;

    let item_hana = det_id("pi:hotel-2026-12:hana");
    let item_budi = det_id("pi:hotel-2026-12:budi");
    for (
        iid,
        eid,
        basic,
        gross,
        epf_ee,
        epf_er,
        soc_ee,
        soc_er,
        eis_ee,
        eis_er,
        l24,
        cp38,
        net,
        emp_cost,
    ) in [
        (
            item_hana,
            hotel.employees[0],
            260_000_i64,
            260_000_i64,
            28_600_i64,
            33_800_i64,
            1_300_i64,
            4_550_i64,
            500_i64,
            500_i64,
            0_i64,
            15_000_i64,
            214_600_i64,
            298_850_i64,
        ),
        (
            item_budi,
            hotel.employees[3],
            310_000_i64,
            310_000_i64,
            34_100_i64,
            33_400_i64,
            1_600_i64,
            5_650_i64,
            600_i64,
            600_i64,
            250_i64,
            0_i64,
            273_600_i64,
            351_800_i64,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO payroll_items (
                id, payroll_run_id, employee_id, basic_salary, gross_salary, taxable_gross,
                epf_employee, epf_employer, socso_employee, socso_employer,
                eis_employee, eis_employer, lindung_24h_employee, cp38_amount,
                total_deductions, net_salary, employer_cost,
                ytd_gross, ytd_epf_employee, ytd_lindung_24h_employee, ytd_cp38, ytd_net
            ) VALUES (
                $1, $2, $3, $4, $5, $5,
                $6, $7, $8, $9, $10, $11, $12, $13,
                $6 + $8 + $10 + $12 + $13, $14, $15,
                $5, $6, $12, $13, $14
            )
            ON CONFLICT (payroll_run_id, employee_id) DO NOTHING
            "#,
        )
        .bind(iid)
        .bind(ext_run_id)
        .bind(eid)
        .bind(basic)
        .bind(gross)
        .bind(epf_ee)
        .bind(epf_er)
        .bind(soc_ee)
        .bind(soc_er)
        .bind(eis_ee)
        .bind(eis_er)
        .bind(l24)
        .bind(cp38)
        .bind(net)
        .bind(emp_cost)
        .execute(pool)
        .await?;
    }

    for (dkey, iid, cat, itype, desc, amt, taxable, stat) in [
        (
            "hana-basic",
            item_hana,
            "earning",
            "basic_salary",
            "Basic salary",
            260_000_i64,
            true,
            false,
        ),
        (
            "hana-cp38",
            item_hana,
            "deduction",
            "cp38",
            "CP38 tax arrears directive",
            15_000_i64,
            false,
            true,
        ),
        (
            "budi-basic",
            item_budi,
            "earning",
            "basic_salary",
            "Basic salary",
            310_000_i64,
            true,
            false,
        ),
        (
            "budi-l24",
            item_budi,
            "deduction",
            "lindung_24h",
            "LINDUNG 24 JAM (SKBBK)",
            250_i64,
            false,
            true,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO payroll_item_details (
                id, payroll_item_id, category, item_type, description, amount, is_taxable, is_statutory
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("pid:{dkey}")))
        .bind(iid)
        .bind(cat)
        .bind(itype)
        .bind(desc)
        .bind(amt)
        .bind(taxable)
        .bind(stat)
        .execute(pool)
        .await?;
    }

    // 6. Populate multi-editor SoD trails (`editor_ids`) across claims, leave_requests, overtime_applications, payroll_entries
    let sod_editors = [kl_hr_manager_id, kl_payroll_admin_id];
    for sql in [
        "UPDATE payroll_entries SET editor_ids = $2 WHERE company_id = $1 AND editor_ids = '{}'::uuid[]",
        "UPDATE claims SET editor_ids = $2 WHERE company_id = $1 AND status IN ('pending','approved') AND editor_ids = '{}'::uuid[]",
        "UPDATE leave_requests SET editor_ids = $2 WHERE company_id = $1 AND status IN ('pending','approved') AND editor_ids = '{}'::uuid[]",
        "UPDATE overtime_applications SET editor_ids = $2 WHERE company_id = $1 AND status IN ('pending','approved') AND editor_ids = '{}'::uuid[]",
    ] {
        sqlx::query(sql)
            .bind(c_kl)
            .bind(sod_editors)
            .execute(pool)
            .await?;
    }

    // 7. Optional Wave 3 (`1056_wave3_payroll_statutory`) payroll/statutory/payslip settings
    let has_wave3: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'companies' AND column_name = 'bank_originator_code')",
    )
    .fetch_one(pool)
    .await?;

    if has_wave3 {
        sqlx::query(
            r#"
            UPDATE companies
            SET bank_originator_code = 'MBB-AURELIA-01',
                payslip_mask_sensitive = TRUE,
                payslip_pdf_password_mode = 'ic_last6'
            WHERE id = $1
            "#,
        )
        .bind(c_kl)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            UPDATE companies
            SET bank_originator_code = 'CIMB-SALIMINN-01',
                payslip_mask_sensitive = FALSE,
                payslip_pdf_password_mode = 'none'
            WHERE id = $1
            "#,
        )
        .bind(hotel.company_id)
        .execute(pool)
        .await?;

        sqlx::query(
            "UPDATE employees SET socso_prior_contributor = TRUE, eis_prior_contributor = TRUE WHERE id = $1",
        )
        .bind(emp_kl_std)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            UPDATE employees
            SET spouse_disabled = TRUE,
                num_disabled_children = 1,
                num_children_18_plus_edu = 1
            WHERE id = $1
            "#,
        )
        .bind(emp_kl_married_zakat)
        .execute(pool)
        .await?;

        sqlx::query(
            "UPDATE employees SET bik_monthly_sen = 50000, vola_monthly_sen = 30000 WHERE id = $1",
        )
        .bind(emp_kl_high)
        .execute(pool)
        .await?;

        sqlx::query("UPDATE employees SET is_disabled = TRUE WHERE id = $1")
            .bind(emp_age75)
            .execute(pool)
            .await?;

        sqlx::query("UPDATE employees SET is_tax_resident = FALSE WHERE id = $1")
            .bind(hotel.employees[3])
            .execute(pool)
            .await?;

        sqlx::query(
            r#"
            UPDATE payroll_items
            SET epf_wage = 260000,
                socso_wage = 260000,
                eis_wage = 260000,
                hrdf_wage = 260000,
                hrdf_levy = 2600
            WHERE id = $1
            "#,
        )
        .bind(item_hana)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            UPDATE payroll_items
            SET epf_wage = 220000,
                socso_wage = 220000,
                eis_wage = 0,
                hrdf_wage = 0,
                hrdf_levy = 0
            WHERE id = $1
            "#,
        )
        .bind(item_budi)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO email_logs (
                id, company_id, employee_id, payslip_item_id, letter_type,
                recipient_email, recipient_name, subject, body_html,
                status, sent_at, created_by
            ) VALUES (
                $1, $2, $3, $4, 'payslip',
                'hana@saliminn-demo.test', 'Nurul Hana Mansor',
                'Salim Inn Hospitality — December 2026 Payslip',
                '<p>[dev-seed] Attached is your December 2026 payslip.</p>',
                'sent', NOW() - INTERVAL '1 hour', $5
            )
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(det_id("email-log:hotel-hana-payslip"))
        .bind(hotel.company_id)
        .bind(hotel.employees[0])
        .bind(item_hana)
        .bind(kl_payroll_admin_id)
        .execute(pool)
        .await?;
    }

    let _ = kl_admin_id;
    Ok(())
}
