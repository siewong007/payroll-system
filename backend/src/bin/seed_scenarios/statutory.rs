use payroll_system::core::crypto::sha256_hex;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::PgPool;
use uuid::Uuid;

use super::helpers::det_id;

async fn ensure_rule_set_window(
    pool: &PgPool,
    dataset_key: &str,
    rule_code: &str,
    effective_from: &str,
    effective_to: &str,
) -> Result<Uuid, Box<dyn std::error::Error>> {
    if let Some(existing) =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM statutory_rule_sets WHERE dataset_key = $1")
            .bind(dataset_key)
            .fetch_optional(pool)
            .await?
    {
        return Ok(existing);
    }

    if let Some(overlapping_verified) = sqlx::query_scalar::<_, Uuid>(
        r#"
        SELECT id FROM statutory_rule_sets
        WHERE rule_code = $1
          AND status = 'verified'
          AND daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]'::text)
              && daterange($2::date, $3::date, '[]'::text)
        ORDER BY effective_from DESC
        LIMIT 1
        "#,
    )
    .bind(rule_code)
    .bind(effective_from)
    .bind(effective_to)
    .fetch_optional(pool)
    .await?
    {
        return Ok(overlapping_verified);
    }

    let id = det_id(&format!("rule-set:{dataset_key}"));
    let sha = sha256_hex(dataset_key.as_bytes());
    sqlx::query(
        r#"
        INSERT INTO statutory_rule_sets (
            id, dataset_key, rule_code, effective_from, effective_to, status,
            source_url, source_version, source_sha256, verification_notes, verified_at
        )
        VALUES ($1, $2, $3, $4::date, $5::date, 'verified',
                'https://example.invalid/dev-seed-2026', '2026.1-dev-seed', $6,
                'Non-production development & benchmark fixture (2026)', NOW())
        ON CONFLICT (dataset_key) DO NOTHING
        "#,
    )
    .bind(id)
    .bind(dataset_key)
    .bind(rule_code)
    .bind(effective_from)
    .bind(effective_to)
    .bind(&sha)
    .execute(pool)
    .await?;

    Ok(id)
}

async fn ensure_rule_set(
    pool: &PgPool,
    dataset_key: &str,
    rule_code: &str,
) -> Result<Uuid, Box<dyn std::error::Error>> {
    ensure_rule_set_window(pool, dataset_key, rule_code, "2026-01-01", "2026-12-31").await
}

fn build_epf_bands_for_category(category: &str) -> Vec<(i64, i64, i64, i64)> {
    // Contiguous non-overlapping bands covering RM0.01 .. RM50,000 (1..=5_000_000 sen)
    // across KWSP Parts A-F. Steps:
    //   1..=200_000 in RM20 increments (2_000 sen)
    //   200_001..=2_000_000 in RM100 increments (10_000 sen)
    //   2_000_001..=5_000_000 in RM500 increments (50_000 sen)
    let mut ranges: Vec<(i64, i64)> = Vec::new();
    let mut cur = 1_i64;
    while cur <= 200_000 {
        let to = (cur + 1_999).min(200_000);
        ranges.push((cur, to));
        cur = to + 1;
    }
    while cur <= 2_000_000 {
        let to = (cur + 9_999).min(2_000_000);
        ranges.push((cur, to));
        cur = to + 1;
    }
    while cur <= 5_000_000 {
        let to = (cur + 49_999).min(5_000_000);
        ranges.push((cur, to));
        cur = to + 1;
    }

    let ceil_rm = |wage_sen: i64, bps: i64| -> i64 {
        if bps == 0 {
            return 0;
        }
        // Round up to nearest RM (100 sen) over bps/10_000.
        let numerator = wage_sen * bps;
        let divisor = 10_000 * 100;
        ((numerator + divisor - 1) / divisor) * 100
    };

    ranges
        .into_iter()
        .map(|(from, to)| {
            let (ee, er) = match category {
                // Part A: Citizen/PR <60 -> EE 11%, ER 13% up to RM5,000 else 12%
                "A" => (
                    ceil_rm(to, 1100),
                    ceil_rm(to, if to <= 500_000 { 1300 } else { 1200 }),
                ),
                // Part B: Foreign worker <60 -> EE 11%, ER RM5 fixed
                "B" => (ceil_rm(to, 1100), 500),
                // Part C: PR >=60 -> EE 5.5%, ER 6% up to RM5,000 / 6%
                "C" => (ceil_rm(to, 550), ceil_rm(to, 600)),
                // Part D: Foreign worker >=60 -> EE 5.5%, ER RM5 fixed
                "D" => (ceil_rm(to, 550), 500),
                // Part E: Citizen >=60 (until age 75 cessation in code) -> EE 0%, ER 4%
                "E" => (0, ceil_rm(to, 400)),
                // Part F: Citizen/PR voluntary lower EE (9%), ER 4%
                _ => (ceil_rm(to, 900), ceil_rm(to, 400)),
            };
            (from, to, ee, er)
        })
        .collect()
}

pub(super) async fn seed_statutory_2026(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    // Dev-seed platform settings: enable company overrides & PCB engine for local scenario runs
    for (k, v) in [
        ("allow_company_override", "true"),
        ("attendance_method", "face_id"),
        ("pcb_calculator_status", "enabled"),
    ] {
        sqlx::query(
            "INSERT INTO platform_settings (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = NOW()",
        )
        .bind(k)
        .bind(v)
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "INSERT INTO platform_settings (key, value) VALUES ('enforce_2fa', 'false') ON CONFLICT (key) DO NOTHING",
    )
    .execute(pool)
    .await?;

    let epf_rs = ensure_rule_set(pool, "dev-seed-epf-2026", "epf").await?;
    let socso_rs = ensure_rule_set(pool, "dev-seed-socso-2026", "socso").await?;
    let eis_rs = ensure_rule_set(pool, "dev-seed-eis-2026", "eis").await?;
    let pcb_rs = ensure_rule_set(pool, "dev-seed-pcb-2026", "pcb").await?;
    let lindung_rs = ensure_rule_set_window(
        pool,
        "dev-seed-lindung-24h-2026",
        "lindung_24h",
        "2026-06-01",
        "2026-12-31",
    )
    .await?;

    // EPF rates (Parts A..F up to RM50,000)
    let epf_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM epf_rates WHERE rule_set_id = $1")
            .bind(epf_rs)
            .fetch_one(pool)
            .await?;
    if epf_exists == 0 {
        let mut ids = Vec::new();
        let mut w_from = Vec::new();
        let mut w_to = Vec::new();
        let mut ee = Vec::new();
        let mut er = Vec::new();
        let mut cats = Vec::new();
        for cat in ["A", "B", "C", "D", "E", "F"] {
            for (idx, (from, to, emp, emr)) in
                build_epf_bands_for_category(cat).into_iter().enumerate()
            {
                ids.push(det_id(&format!("epf-2026:{cat}:{idx}")));
                w_from.push(from);
                w_to.push(to);
                ee.push(emp);
                er.push(emr);
                cats.push(cat.to_string());
            }
        }
        sqlx::query(
            r#"
            INSERT INTO epf_rates (
                id, wage_from, wage_to, employee_contribution, employer_contribution,
                category, effective_from, effective_to, rule_set_id
            )
            SELECT u.id, u.wf, u.wt, u.ee, u.er, u.cat::bpchar,
                   DATE '2026-01-01', DATE '2026-12-31', $7
            FROM UNNEST($1::uuid[], $2::bigint[], $3::bigint[], $4::bigint[], $5::bigint[], $6::text[])
                 AS u(id, wf, wt, ee, er, cat)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(&ids)
        .bind(&w_from)
        .bind(&w_to)
        .bind(&ee)
        .bind(&er)
        .bind(&cats)
        .bind(epf_rs)
        .execute(pool)
        .await?;
    }

    // SOCSO rates (copy 2024 1..=600_000 bands or generate fallback)
    let socso_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM socso_rates WHERE rule_set_id = $1")
            .bind(socso_rs)
            .fetch_one(pool)
            .await?;
    if socso_exists == 0 {
        let inserted = sqlx::query(
            r#"
            INSERT INTO socso_rates (
                wage_from, wage_to, first_cat_employee, first_cat_employer,
                second_cat_employer, effective_from, effective_to, rule_set_id
            )
            SELECT wage_from, wage_to, first_cat_employee, first_cat_employer,
                   second_cat_employer, DATE '2026-01-01', DATE '2026-12-31', $1
            FROM socso_rates
            WHERE effective_from = DATE '2024-01-01'
            ORDER BY wage_from
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(socso_rs)
        .execute(pool)
        .await?
        .rows_affected();

        if inserted == 0 {
            let mut from = 1_i64;
            while from <= 600_000 {
                let to = (from + 9_999).min(600_000);
                let mid = (from + to) / 2;
                let ee = (mid * 5 / 1000).min(2_975);
                let er1 = (mid * 175 / 10_000).min(10_415);
                let er2 = (mid * 125 / 10_000).min(7_440);
                sqlx::query(
                    r#"
                    INSERT INTO socso_rates (
                        id, wage_from, wage_to, first_cat_employee, first_cat_employer,
                        second_cat_employer, effective_from, effective_to, rule_set_id
                    ) VALUES ($1, $2, $3, $4, $5, $6, DATE '2026-01-01', DATE '2026-12-31', $7)
                    ON CONFLICT DO NOTHING
                    "#,
                )
                .bind(det_id(&format!("socso-2026-fb:{from}")))
                .bind(from)
                .bind(to)
                .bind(ee)
                .bind(er1)
                .bind(er2)
                .bind(socso_rs)
                .execute(pool)
                .await?;
                from = to + 1;
            }
        }
    }

    // EIS rates (copy 2024 1..=500_000 bands AND extend up to RM6,000 ceiling)
    let eis_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM eis_rates WHERE rule_set_id = $1")
            .bind(eis_rs)
            .fetch_one(pool)
            .await?;
    if eis_exists == 0 {
        let base_inserted = sqlx::query(
            r#"
            INSERT INTO eis_rates (
                wage_from, wage_to, employee_contribution, employer_contribution,
                effective_from, effective_to, rule_set_id
            )
            SELECT wage_from, wage_to, employee_contribution, employer_contribution,
                   DATE '2026-01-01', DATE '2026-12-31', $1
            FROM eis_rates
            WHERE effective_from = DATE '2024-01-01'
            ORDER BY wage_from
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(eis_rs)
        .execute(pool)
        .await?
        .rows_affected();

        let ext_start = if base_inserted > 0 {
            500_001_i64
        } else {
            1_i64
        };
        let mut cur = ext_start;
        while cur <= 600_000 {
            let to = (cur + 9_999).min(600_000);
            let contrib = (((cur + to) / 2) * 2 / 1000 / 5 * 5).clamp(10, 1_190);
            sqlx::query(
                r#"
                INSERT INTO eis_rates (
                    id, wage_from, wage_to, employee_contribution, employer_contribution,
                    effective_from, effective_to, rule_set_id
                ) VALUES ($1, $2, $3, $4, $4, DATE '2026-01-01', DATE '2026-12-31', $5)
                ON CONFLICT DO NOTHING
                "#,
            )
            .bind(det_id(&format!("eis-2026:{cur}")))
            .bind(cur)
            .bind(to)
            .bind(contrib)
            .bind(eis_rs)
            .execute(pool)
            .await?;
            cur = to + 1;
        }
    }

    // PCB brackets (2026 contiguous from 0 .. 9_999_999_999)
    let pcb_brackets_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pcb_brackets WHERE rule_set_id = $1")
            .bind(pcb_rs)
            .fetch_one(pool)
            .await?;
    if pcb_brackets_exists == 0 {
        let brackets: [(i64, i64, Decimal, i64); 10] = [
            (0, 500_000, dec!(0.00), 0),
            (500_001, 2_000_000, dec!(1.00), 0),
            (2_000_001, 3_500_000, dec!(3.00), 15_000),
            (3_500_001, 5_000_000, dec!(6.00), 60_000),
            (5_000_001, 7_000_000, dec!(11.00), 150_000),
            (7_000_001, 10_000_000, dec!(19.00), 370_000),
            (10_000_001, 40_000_000, dec!(25.00), 940_000),
            (40_000_001, 60_000_000, dec!(26.00), 8_440_000),
            (60_000_001, 200_000_000, dec!(28.00), 13_640_000),
            (200_000_001, 9_999_999_999, dec!(30.00), 52_840_000),
        ];
        for (idx, (from, to, rate, cum)) in brackets.iter().enumerate() {
            sqlx::query(
                r#"
                INSERT INTO pcb_brackets (
                    id, chargeable_income_from, chargeable_income_to, tax_rate_percent,
                    cumulative_tax, effective_year, rule_set_id
                ) VALUES ($1, $2, $3, $4, $5, 2026, $6)
                ON CONFLICT DO NOTHING
                "#,
            )
            .bind(det_id(&format!("pcb-bracket-2026:{idx}")))
            .bind(*from)
            .bind(*to)
            .bind(*rate)
            .bind(*cum)
            .bind(pcb_rs)
            .execute(pool)
            .await?;
        }
    }

    // All 16 statutory PCB relief keys for 2026 (including Wave 3 LHDN MTD keys)
    let reliefs: [(&str, i64, &str); 16] = [
        (
            "individual",
            900_000,
            "Individual and dependent relatives relief",
        ),
        ("spouse", 400_000, "Non-working spouse / alimony relief"),
        ("child_under_18", 200_000, "Unmarried child under 18 relief"),
        (
            "child_18_plus_education",
            800_000,
            "Unmarried child 18+ in higher education",
        ),
        (
            "disabled_individual",
            700_000,
            "Additional disabled individual relief RM7,000",
        ),
        (
            "disabled_spouse",
            600_000,
            "Additional disabled spouse relief RM6,000",
        ),
        (
            "disabled_child",
            800_000,
            "Additional disabled child relief RM8,000",
        ),
        ("socso_relief", 35_000, "SOCSO contribution relief cap"),
        ("eis_relief", 35_000, "EIS contribution relief cap"),
        (
            "socso_eis_combined_relief",
            35_000,
            "Combined SOCSO & EIS relief cap RM350 (ITA 1967 s.46(1)(n))",
        ),
        (
            "epf_additional",
            400_000,
            "EPF statutory contribution relief cap",
        ),
        (
            "life_insurance",
            300_000,
            "Life insurance premium relief cap",
        ),
        (
            "medical_insurance",
            300_000,
            "Medical & education insurance relief cap",
        ),
        ("lifestyle_relief", 250_000, "Lifestyle relief cap"),
        (
            "tax_rebate_individual",
            40_000,
            "Individual tax rebate (chargeable <= RM35k)",
        ),
        (
            "tax_rebate_spouse",
            40_000,
            "Spouse tax rebate RM400 if chargeable income <= RM35,000 (ITA 1967 s.6A(2))",
        ),
    ];
    for (rtype, amt, desc) in reliefs {
        sqlx::query(
            r#"
            INSERT INTO pcb_reliefs (id, relief_type, amount, effective_year, description, rule_set_id)
            VALUES ($1, $2, $3, 2026, $4, $5)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("pcb-relief-2026:{rtype}")))
        .bind(rtype)
        .bind(amt)
        .bind(desc)
        .bind(pcb_rs)
        .execute(pool)
        .await?;
    }

    // Verified dev-seed LINDUNG 24 JAM (SKBBK) bands effective 2026-06-01..2026-12-31
    let lindung_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM lindung_24h_rates WHERE rule_set_id = $1")
            .bind(lindung_rs)
            .fetch_one(pool)
            .await?;
    if lindung_exists == 0 {
        let mut from = 1_i64;
        let mut band_idx = 0_usize;
        while from <= 600_000 {
            let to = (from + 49_999).min(600_000);
            let contrib = (50 + (band_idx as i64 * 25)).min(350);
            sqlx::query(
                r#"
                INSERT INTO lindung_24h_rates (
                    id, rule_set_id, wage_from, wage_to, employee_contribution,
                    effective_from, effective_to
                ) VALUES ($1, $2, $3, $4, $5, DATE '2026-06-01', DATE '2026-12-31')
                ON CONFLICT DO NOTHING
                "#,
            )
            .bind(det_id(&format!("lindung-2026:{from}")))
            .bind(lindung_rs)
            .bind(from)
            .bind(to)
            .bind(contrib)
            .execute(pool)
            .await?;
            from = to + 1;
            band_idx += 1;
        }
    }

    Ok(())
}
