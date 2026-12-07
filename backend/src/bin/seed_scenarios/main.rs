//! Comprehensive, idempotent development & benchmark scenario seeder covering all
//! 62 public PostgreSQL tables, every RBAC role, multi-tenant timezones,
//! Malaysian statutory archetypes, payroll lifecycle transitions, attendance,
//! leave/overtime/claims approvals, teams, documents, notifications, Web Push,
//! background jobs, bulk imports, and audit history.
//!
//! Safety: refuses execution if any `APP_ENV`/`RUST_ENV`/`ENVIRONMENT` equals
//! `production` or `prod`, or if `DATABASE_URL` points to a non-local host
//! without `ALLOW_DEV_SEED=true`. Never touches `0002_seed.sql` or `2024` test
//! fixtures (`test-fixture-*-2024`, `legacy-prototype-*-2024`).
//!
//! Usage:
//!   cargo run --features dev-seed --bin seed_scenarios
//!   cargo run --features dev-seed --bin seed_scenarios -- --reset
//!   cargo run --features dev-seed --bin seed_scenarios -- --reset --purge-test-junk
//!   cargo run --features dev-seed --bin seed_scenarios -- --reset --scale=perf

mod builders;
mod cleanup;
mod code_setup_components;
mod helpers;
mod merit_archive;
mod payroll_launch;
mod perf;
mod shifts_attendance;
mod statutory;
mod wave4_wave5;

use std::env;
use std::process;

use payroll_system::core::crypto::{encrypt_secret_for_user, sha256_hex};
use payroll_system::core::db::{create_pool, run_migrations};
use rust_decimal_macros::dec;
use serde_json::json;
use sqlx::PgPool;
use time::{Duration as TimeDuration, OffsetDateTime};

use builders::*;
use cleanup::*;
use code_setup_components::*;
use helpers::*;
use merit_archive::*;
use payroll_launch::*;
use perf::*;
use shifts_attendance::*;
use statutory::*;
use wave4_wave5::*;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let opts = parse_args().unwrap_or_else(|e| {
        eprintln!("Argument error: {e}");
        process::exit(1);
    });

    let database_url =
        env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set in environment or .env")?;
    if let Err(msg) = enforce_non_production_guards(&database_url) {
        eprintln!("{msg}");
        process::exit(1);
    }

    let totp_key = env::var("TOTP_ENCRYPTION_KEY")
        .unwrap_or_else(|_| "dev-seed-totp-key-only-for-local-seeding".to_string());

    let pool = create_pool(&database_url).await;
    run_migrations(&pool).await;

    let allow_override = env::var("ALLOW_DEV_SEED")
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !allow_override {
        let non_seed_companies: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM companies WHERE NOT (name = ANY($1)) AND name NOT LIKE 'test-fixture-%' AND name NOT LIKE 'legacy-prototype-%'",
        )
        .bind(SEEDED_COMPANY_NAMES)
        .fetch_one(&pool)
        .await?;
        if non_seed_companies > 0 {
            return Err(format!(
                "Refusing to seed: database contains {non_seed_companies} non-seed company record(s). Set ALLOW_DEV_SEED=true if intentional on a dev database."
            )
            .into());
        }
    }

    if opts.purge_test_junk {
        purge_test_junk(&pool).await?;
    }
    if opts.reset {
        reset_seeded_data(&pool).await?;
    }

    // 1. Platform + 2026 Verified Statutory Tables
    seed_statutory_2026(&pool).await?;

    // Compute ONE bcrypt hash (cost 10) for fast local dev login across seeded accounts.
    let pw_hash = bcrypt::hash(SEED_PASSWORD_PLAIN, 10)?;

    // 2. Three Multi-Tenant Companies
    let c_kl = insert_company_with_defaults(
        &pool,
        "kl",
        "Aurelia Tech Sdn Bhd",
        "202101008812",
        "Kuala Lumpur",
        "WP Kuala Lumpur",
        "Malaysia",
        "Asia/Kuala_Lumpur",
        "enforce",
        "enforce",
        "qr_code",
        true,
        26,
        Some(payroll_system::core::datetime::ymd(2026, 11, 25).unwrap()),
        payroll_system::core::datetime::hms(9, 0, 0).unwrap(),
        payroll_system::core::datetime::hms(18, 0, 0).unwrap(),
        [false, true, true, true, true, true, false], // Mon-Fri
    )
    .await?;

    let c_jb = insert_company_with_defaults(
        &pool,
        "jb",
        "Selatan Manufacturing Sdn Bhd",
        "201901004421",
        "Johor Bahru",
        "Johor",
        "Malaysia",
        "Asia/Kuala_Lumpur",
        "warn",
        "learn",
        "face_id",
        true,
        22,
        Some(payroll_system::core::datetime::ymd(2026, 11, 25).unwrap()),
        payroll_system::core::datetime::hms(22, 0, 0).unwrap(),
        payroll_system::core::datetime::hms(7, 0, 0).unwrap(), // overnight factory shift
        [true, true, true, true, true, false, false],          // Sun-Thu Johor workweek
    )
    .await?;

    let c_sg = insert_company_with_defaults(
        &pool,
        "sg",
        "Merlion Digital Pte Ltd",
        "20220091882Z",
        "Singapore",
        "Singapore",
        "Singapore",
        "Asia/Singapore",
        "none",
        "warn",
        "qr_code",
        false,
        22,
        Some(payroll_system::core::datetime::ymd(2026, 11, 25).unwrap()),
        payroll_system::core::datetime::hms(8, 30, 0).unwrap(),
        payroll_system::core::datetime::hms(17, 30, 0).unwrap(),
        [false, true, true, true, true, true, false],
    )
    .await?;

    // 3. Global & Admin Role Users (all 8 canonical roles)
    let all_companies = [c_kl, c_jb, c_sg];
    let super_admin_id = insert_user(
        &pool,
        "superadmin",
        "superadmin@payrollmy.test",
        &pw_hash,
        "Platform Super Admin",
        None,
        None,
        &["super_admin"],
        true,
        false,
        false,
        &all_companies,
    )
    .await?;

    let kl_admin_id = insert_user(
        &pool,
        "kl-admin",
        "admin@aureliatech.test",
        &pw_hash,
        "Aurelia Admin",
        Some(c_kl),
        None,
        &["admin"],
        true,
        false,
        false,
        &[c_kl],
    )
    .await?;

    let kl_payroll_admin_id = insert_user(
        &pool,
        "kl-payroll-admin",
        "payroll@aureliatech.test",
        &pw_hash,
        "Siti Payroll Admin",
        Some(c_kl),
        None,
        &["payroll_admin"],
        true,
        false,
        false,
        &[c_kl, c_jb, c_sg],
    )
    .await?;

    let kl_hr_manager_id = insert_user(
        &pool,
        "kl-hr",
        "hr@aureliatech.test",
        &pw_hash,
        "Nurul HR Manager",
        Some(c_kl),
        None,
        &["hr_manager"],
        true,
        false,
        false,
        &[c_kl],
    )
    .await?;

    let kl_finance_id = insert_user(
        &pool,
        "kl-finance",
        "finance@aureliatech.test",
        &pw_hash,
        "Daniel Finance Controller",
        Some(c_kl),
        None,
        &["finance"],
        true,
        false,
        false,
        &all_companies,
    )
    .await?;

    let kl_exec_id = insert_user(
        &pool,
        "kl-exec",
        "exec@aureliatech.test",
        &pw_hash,
        "Datuk Amir Executive",
        Some(c_kl),
        None,
        &["exec"],
        true,
        false,
        false,
        &all_companies,
    )
    .await?;

    let _must_change_user_id = insert_user(
        &pool,
        "kl-mustchange",
        "newbie@aureliatech.test",
        &pw_hash,
        "New Hire Force Password Change",
        Some(c_kl),
        None,
        &["manager"],
        true,
        true,
        false,
        &[c_kl],
    )
    .await?;

    let inactive_sa_id = insert_user(
        &pool,
        "inactive-sa",
        "inactive.sa@payrollmy.test",
        &pw_hash,
        "Inactive Super Admin",
        Some(c_kl),
        None,
        &["super_admin"],
        false,
        false,
        false,
        &[c_kl],
    )
    .await?;

    let _soft_deleted_user_id = insert_user(
        &pool,
        "deleted-user",
        "departed.ops@aureliatech.test",
        &pw_hash,
        "Departed User Account",
        Some(c_kl),
        None,
        &["manager"],
        false,
        false,
        true,
        &[c_kl],
    )
    .await?;

    let jb_admin_id = insert_user(
        &pool,
        "jb-admin",
        "admin@selatanmfg.test",
        &pw_hash,
        "Selatan Plant Admin",
        Some(c_jb),
        None,
        &["admin", "payroll_admin"],
        true,
        false,
        false,
        &[c_jb],
    )
    .await?;

    let sg_admin_id = insert_user(
        &pool,
        "sg-admin",
        "admin@merliondigital.test",
        &pw_hash,
        "Merlion Director",
        Some(c_sg),
        None,
        &["admin", "payroll_admin"],
        true,
        false,
        false,
        &[c_sg],
    )
    .await?;

    // 4. Payroll Groups (clean payable vs isolated fail-closed group)
    let pg_kl_exec = ensure_group(
        &pool,
        "kl-exec",
        c_kl,
        "Monthly Executive",
        "Primary Malaysian payroll group for monthly salaried staff",
    )
    .await?;
    let pg_kl_ops = ensure_group(
        &pool,
        "kl-ops",
        c_kl,
        "Operations",
        "Contract, intern, daily and hourly operations staff",
    )
    .await?;
    let pg_kl_edge = ensure_group(
        &pool,
        "kl-edge",
        c_kl,
        "Edge Cases / Manual Review",
        "Fail-closed statutory archetypes excluded from automatic batch runs",
    )
    .await?;
    let pg_jb_shift = ensure_group(
        &pool,
        "jb-shift",
        c_jb,
        "Plant Shift",
        "24x7 overnight manufacturing group",
    )
    .await?;
    let pg_jb_mgmt = ensure_group(
        &pool,
        "jb-mgmt",
        c_jb,
        "Management",
        "Selatan management payroll",
    )
    .await?;
    let pg_sg_core =
        ensure_group(&pool, "sg-core", c_sg, "SG Core", "Merlion Singapore staff").await?;

    // 5. Company Locations & Networks (Geofencing + IP binding)
    for (loc_key, cid, name, lat, lng, radius, active) in [
        ("kl-hq", c_kl, "KLCC Menara HQ", 3.1578, 101.7119, 250, true),
        ("kl-pj", c_kl, "PJ Jaya33 Hub", 3.1095, 101.6373, 200, true),
        (
            "kl-old",
            c_kl,
            "Old Damansara Office",
            3.1360,
            101.6290,
            150,
            false,
        ),
        (
            "jb-plant",
            c_jb,
            "Pasir Gudang Plant",
            1.4726,
            103.9029,
            300,
            true,
        ),
        (
            "sg-cbd",
            c_sg,
            "Raffles Place Hub",
            1.2842,
            103.8515,
            150,
            true,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO company_locations (id, company_id, name, latitude, longitude, radius_meters, is_active)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("loc:{loc_key}")))
        .bind(cid)
        .bind(name)
        .bind(lat)
        .bind(lng)
        .bind(radius)
        .bind(active)
        .execute(&pool)
        .await?;
    }

    for (nkey, cid, label, net, plen, actor, learned) in [
        (
            "kl-fiber",
            c_kl,
            "KL HQ Fiber Gateway",
            "203.0.113.0",
            24_i16,
            kl_admin_id,
            false,
        ),
        (
            "kl-pj",
            c_kl,
            "PJ Branch Corp VPN",
            "198.51.100.0",
            24_i16,
            kl_admin_id,
            true,
        ),
        (
            "jb-gw",
            c_jb,
            "Pasir Gudang ISP",
            "203.0.114.0",
            24_i16,
            jb_admin_id,
            false,
        ),
        (
            "sg-gw",
            c_sg,
            "Raffles Fibre",
            "198.51.101.0",
            24_i16,
            sg_admin_id,
            false,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO company_networks (id, company_id, label, network, prefix_len, approved_by, learned_from_observation)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (company_id, network, prefix_len) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("net:{nkey}")))
        .bind(cid)
        .bind(label)
        .bind(net)
        .bind(plen)
        .bind(actor)
        .bind(learned)
        .execute(&pool)
        .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO attendance_network_dismissals (id, company_id, network, prefix_len, dismissed_by)
        VALUES ($1, $2, '192.0.2.0', 24, $3)
        ON CONFLICT (company_id, network, prefix_len) DO NOTHING
        "#,
    )
    .bind(det_id("net-dismiss:kl"))
    .bind(c_kl)
    .bind(kl_admin_id)
    .execute(&pool)
    .await?;

    // 6. Leave Types (for all 3 companies)
    let kl_lt_annual = ensure_leave_type(
        &pool,
        "kl",
        c_kl,
        "Annual Leave",
        dec!(16),
        true,
        dec!(5),
        3,
        true,
    )
    .await?;
    let kl_lt_medical = ensure_leave_type(
        &pool,
        "kl",
        c_kl,
        "Medical Leave",
        dec!(14),
        true,
        dec!(0),
        0,
        true,
    )
    .await?;
    let kl_lt_unpaid = ensure_leave_type(
        &pool,
        "kl",
        c_kl,
        "Unpaid Leave",
        dec!(30),
        false,
        dec!(0),
        0,
        false,
    )
    .await?;
    let kl_lt_repl = ensure_leave_type(
        &pool,
        "kl",
        c_kl,
        "Replacement Leave",
        dec!(0),
        true,
        dec!(5),
        6,
        true,
    )
    .await?;
    let _kl_lt_mat = ensure_leave_type(
        &pool,
        "kl",
        c_kl,
        "Maternity Leave",
        dec!(98),
        true,
        dec!(0),
        0,
        false,
    )
    .await?;
    let _kl_lt_pat = ensure_leave_type(
        &pool,
        "kl",
        c_kl,
        "Paternity Leave",
        dec!(7),
        true,
        dec!(0),
        0,
        false,
    )
    .await?;

    let jb_lt_annual = ensure_leave_type(
        &pool,
        "jb",
        c_jb,
        "Annual Leave",
        dec!(14),
        true,
        dec!(5),
        3,
        true,
    )
    .await?;
    let _jb_lt_repl = ensure_leave_type(
        &pool,
        "jb",
        c_jb,
        "Replacement Leave",
        dec!(0),
        true,
        dec!(3),
        3,
        true,
    )
    .await?;
    let sg_lt_annual = ensure_leave_type(
        &pool,
        "sg",
        c_sg,
        "Annual Leave",
        dec!(18),
        true,
        dec!(5),
        3,
        true,
    )
    .await?;

    // 7. Holidays (including earlier-year recurring + 2026 federal & state holidays)
    for (hkey, cid, name, date, htype, recurring, state) in [
        (
            "kl-ny",
            c_kl,
            "New Year's Day",
            payroll_system::core::datetime::ymd(2020, 1, 1).unwrap(),
            "public_holiday",
            true,
            None,
        ),
        (
            "kl-merdeka",
            c_kl,
            "Hari Kebangsaan (Merdeka)",
            payroll_system::core::datetime::ymd(2020, 8, 31).unwrap(),
            "public_holiday",
            true,
            None,
        ),
        (
            "kl-fed",
            c_kl,
            "Federal Territory Day",
            payroll_system::core::datetime::ymd(2026, 2, 1).unwrap(),
            "state_holiday",
            false,
            Some("WP Kuala Lumpur"),
        ),
        (
            "kl-raya",
            c_kl,
            "Hari Raya Aidilfitri",
            payroll_system::core::datetime::ymd(2026, 3, 20).unwrap(),
            "public_holiday",
            false,
            None,
        ),
        (
            "kl-co",
            c_kl,
            "Aurelia Founders Day",
            payroll_system::core::datetime::ymd(2026, 12, 24).unwrap(),
            "company_holiday",
            false,
            None,
        ),
        (
            "jb-sultan",
            c_jb,
            "Sultan of Johor Birthday",
            payroll_system::core::datetime::ymd(2026, 3, 23).unwrap(),
            "state_holiday",
            false,
            Some("Johor"),
        ),
        (
            "jb-merdeka",
            c_jb,
            "Hari Kebangsaan",
            payroll_system::core::datetime::ymd(2020, 8, 31).unwrap(),
            "public_holiday",
            true,
            None,
        ),
        (
            "sg-nd",
            c_sg,
            "Singapore National Day",
            payroll_system::core::datetime::ymd(2020, 8, 9).unwrap(),
            "public_holiday",
            true,
            None,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO holidays (id, company_id, name, date, holiday_type, is_recurring, state, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("hol:{hkey}")))
        .bind(cid)
        .bind(name)
        .bind(date)
        .bind(htype)
        .bind(recurring)
        .bind(state)
        .bind(if cid == c_kl { kl_admin_id } else if cid == c_jb { jb_admin_id } else { sg_admin_id })
        .execute(&pool)
        .await?;
    }

    // 8. Employees covering all Malaysian statutory & employment archetypes
    // --- Company 1: Monthly Executive (clean payable across 2026) ---
    let emp_std = insert_employee(
        &pool,
        "kl-std",
        c_kl,
        Some(pg_kl_exec),
        "AT-0001",
        "Aisyah Binti Ahmad",
        payroll_system::core::datetime::ymd(1992, 3, 15),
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
        15_000,
        10_000,
        "Engineering",
        "Senior Backend Engineer",
        "permanent",
        payroll_system::core::datetime::ymd(2022, 1, 10).unwrap(),
        None,
        None,
        None,
        None,
        450_000,
        None,
        None,
        "1140-9001-0001",
        true,
        "aisyah@aureliatech.test",
    )
    .await?;

    let emp_min_wage = insert_employee(
        &pool,
        "kl-min",
        c_kl,
        Some(pg_kl_exec),
        "AT-0002",
        "Kumar A/L Subramaniam",
        payroll_system::core::datetime::ymd(1999, 7, 10),
        "male",
        "indian",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Support",
        "Junior Desk Coordinator",
        "permanent",
        payroll_system::core::datetime::ymd(2024, 4, 1).unwrap(),
        None,
        None,
        None,
        None,
        150_000,
        None,
        None,
        "1140-9001-0002",
        true,
        "kumar@aureliatech.test",
    )
    .await?;

    let emp_married_zakat = insert_employee(
        &pool,
        "kl-zakat",
        c_kl,
        Some(pg_kl_exec),
        "AT-0003",
        "Farid Bin Razak",
        payroll_system::core::datetime::ymd(1987, 11, 2),
        "male",
        "malay",
        "Malaysian",
        "citizen",
        "married",
        true,
        3,
        Some("A"),
        true,
        12_000,
        0,
        20_000,
        "Product",
        "Engineering Manager",
        "permanent",
        payroll_system::core::datetime::ymd(2020, 6, 1).unwrap(),
        None,
        None,
        None,
        None,
        850_000,
        None,
        None,
        "1140-9001-0003",
        true,
        "farid@aureliatech.test",
    )
    .await?;

    let emp_tp3_inc = insert_employee(
        &pool,
        "kl-tp3",
        c_kl,
        Some(pg_kl_exec),
        "AT-0004",
        "Mei Ling Tan",
        payroll_system::core::datetime::ymd(1989, 4, 20),
        "female",
        "chinese",
        "Malaysian",
        "citizen",
        "married",
        false,
        1,
        Some("A"),
        false,
        0,
        0,
        0,
        "Finance",
        "Lead Financial Analyst",
        "permanent",
        payroll_system::core::datetime::ymd(2026, 1, 2).unwrap(),
        None,
        None,
        None,
        None,
        1_200_000,
        None,
        None,
        "1140-9001-0004",
        true,
        "meiling@aureliatech.test",
    )
    .await?;

    let emp_high = insert_employee(
        &pool,
        "kl-high",
        c_kl,
        Some(pg_kl_exec),
        "AT-0005",
        "Jason Lim Wei Sheng",
        payroll_system::core::datetime::ymd(1984, 1, 12),
        "male",
        "chinese",
        "Malaysian",
        "citizen",
        "married",
        true,
        2,
        Some("A"),
        false,
        0,
        0,
        0,
        "Executive",
        "VP Engineering",
        "permanent",
        payroll_system::core::datetime::ymd(2019, 2, 1).unwrap(),
        None,
        None,
        None,
        None,
        2_800_000,
        None,
        None,
        "1140-9001-0005-OLD",
        true,
        "jason.lim@aureliatech.test",
    )
    .await?;

    let _emp_age62_part_e = insert_employee(
        &pool,
        "kl-age62",
        c_kl,
        Some(pg_kl_exec),
        "AT-0006",
        "Haji Ismail Bin Yusof",
        payroll_system::core::datetime::ymd(1964, 2, 1),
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
        "Advisory",
        "Senior Principal Advisor",
        "permanent",
        payroll_system::core::datetime::ymd(2016, 1, 1).unwrap(),
        None,
        None,
        None,
        None,
        650_000,
        None,
        None,
        "1140-9001-0006",
        true,
        "ismail@aureliatech.test",
    )
    .await?;

    let _emp_age65_part_c_pr = insert_employee(
        &pool,
        "kl-pr65",
        c_kl,
        Some(pg_kl_exec),
        "AT-0007",
        "Anita Sharma",
        payroll_system::core::datetime::ymd(1961, 1, 5),
        "female",
        "indian",
        "Indian",
        "permanent_resident",
        "widowed",
        false,
        0,
        Some("C"),
        false,
        0,
        0,
        0,
        "Legal",
        "Compliance Counsel",
        "permanent",
        payroll_system::core::datetime::ymd(2018, 3, 1).unwrap(),
        None,
        None,
        None,
        None,
        750_000,
        None,
        None,
        "1140-9001-0007",
        true,
        "anita@aureliatech.test",
    )
    .await?;

    let _emp_age76_cessation = insert_employee(
        &pool,
        "kl-age76",
        c_kl,
        Some(pg_kl_exec),
        "AT-0008",
        "Dr. Wong Kok Wing",
        payroll_system::core::datetime::ymd(1950, 1, 10),
        "male",
        "chinese",
        "Malaysian",
        "citizen",
        "married",
        false,
        0,
        Some("E"),
        false,
        0,
        0,
        0,
        "Advisory",
        "Board Fellow",
        "permanent",
        payroll_system::core::datetime::ymd(2015, 1, 1).unwrap(),
        None,
        None,
        None,
        None,
        500_000,
        None,
        None,
        "1140-9001-0008",
        true,
        "dr.wong@aureliatech.test",
    )
    .await?;

    let _emp_mid_join = insert_employee(
        &pool,
        "kl-midjoin",
        c_kl,
        Some(pg_kl_exec),
        "AT-0009",
        "Siti Sarah Zainal",
        payroll_system::core::datetime::ymd(1995, 8, 18),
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
        "Engineering",
        "QA Automation Engineer",
        "permanent",
        payroll_system::core::datetime::ymd(2026, 6, 15).unwrap(),
        None,
        None,
        None,
        None,
        420_000,
        None,
        None,
        "1140-9001-0009",
        true,
        "sarah@aureliatech.test",
    )
    .await?;

    let _emp_mid_resign = insert_employee(
        &pool,
        "kl-resign",
        c_kl,
        Some(pg_kl_exec),
        "AT-0010",
        "Hafizuddin Ali",
        payroll_system::core::datetime::ymd(1993, 9, 25),
        "male",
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
        "Engineering",
        "DevOps Engineer",
        "permanent",
        payroll_system::core::datetime::ymd(2023, 2, 1).unwrap(),
        None,
        None,
        Some(payroll_system::core::datetime::ymd(2026, 8, 20).unwrap()),
        Some("Relocated overseas"),
        520_000,
        None,
        None,
        "1140-9001-0010",
        true,
        "hafiz@aureliatech.test",
    )
    .await?;

    let emp_q1_deleted = insert_employee(
        &pool,
        "kl-q1del",
        c_kl,
        Some(pg_kl_exec),
        "AT-0011",
        "Priya Nair",
        payroll_system::core::datetime::ymd(1994, 5, 12),
        "female",
        "indian",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Design",
        "UX Researcher",
        "permanent",
        payroll_system::core::datetime::ymd(2022, 5, 1).unwrap(),
        None,
        None,
        Some(payroll_system::core::datetime::ymd(2026, 3, 31).unwrap()),
        Some("End of term"),
        480_000,
        None,
        None,
        "1140-9001-0011",
        true,
        "priya.nair@aureliatech.test",
    )
    .await?;

    // --- Company 1: Operations Group (contract, intern, daily, hourly, probationer) ---
    let emp_contract = insert_employee(
        &pool,
        "kl-contract",
        c_kl,
        Some(pg_kl_ops),
        "AT-0012",
        "Nadia Chong",
        payroll_system::core::datetime::ymd(1996, 10, 4),
        "female",
        "chinese",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Operations",
        "Implementation Consultant",
        "contract",
        payroll_system::core::datetime::ymd(2026, 8, 1).unwrap(),
        Some(payroll_system::core::datetime::ymd(2026, 10, 1).unwrap()),
        Some(payroll_system::core::datetime::ymd(2026, 12, 15).unwrap()),
        None,
        None,
        380_000,
        None,
        None,
        "1140-9001-0012",
        true,
        "nadia@aureliatech.test",
    )
    .await?;

    let _emp_intern = insert_employee(
        &pool,
        "kl-intern",
        c_kl,
        Some(pg_kl_ops),
        "AT-0013",
        "Danial Haikal",
        payroll_system::core::datetime::ymd(2003, 12, 19),
        "male",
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
        "Engineering",
        "Software Engineering Intern",
        "intern",
        payroll_system::core::datetime::ymd(2026, 9, 1).unwrap(),
        None,
        None,
        None,
        None,
        120_000,
        None,
        None,
        "1140-9001-0013",
        true,
        "danial@aureliatech.test",
    )
    .await?;

    let _emp_daily = insert_employee(
        &pool,
        "kl-daily",
        c_kl,
        Some(pg_kl_ops),
        "AT-0014",
        "Muthu Veloo",
        payroll_system::core::datetime::ymd(1991, 6, 8),
        "male",
        "indian",
        "Malaysian",
        "citizen",
        "married",
        false,
        2,
        Some("A"),
        false,
        0,
        0,
        0,
        "Operations",
        "Field Technician",
        "daily_rated",
        payroll_system::core::datetime::ymd(2025, 3, 1).unwrap(),
        None,
        None,
        None,
        None,
        240_000,
        None,
        Some(11_000),
        "1140-9001-0014",
        true,
        "muthu@aureliatech.test",
    )
    .await?;

    let _emp_hourly = insert_employee(
        &pool,
        "kl-hourly",
        c_kl,
        Some(pg_kl_ops),
        "AT-0015",
        "Joyce Yap",
        payroll_system::core::datetime::ymd(1998, 2, 22),
        "female",
        "chinese",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("F"),
        false,
        0,
        0,
        0,
        "Support",
        "Weekend Concierge",
        "hourly_rated",
        payroll_system::core::datetime::ymd(2025, 5, 15).unwrap(),
        None,
        None,
        None,
        None,
        220_000,
        Some(2_500),
        None,
        "1140-9001-0015",
        true,
        "joyce@aureliatech.test",
    )
    .await?;

    // --- Company 1: Isolated Fail-Closed Edge Cases / Manual Review Group ---
    let _emp_foreigner = insert_employee(
        &pool,
        "kl-foreigner",
        c_kl,
        Some(pg_kl_edge),
        "AT-9001",
        "Arjun Pratama",
        payroll_system::core::datetime::ymd(1993, 4, 9),
        "male",
        "other",
        "Indonesian",
        "foreigner",
        "single",
        false,
        0,
        Some("B"),
        true,
        0,
        0,
        0,
        "Engineering",
        "Visiting Solutions Architect",
        "contract",
        payroll_system::core::datetime::ymd(2025, 1, 15).unwrap(),
        None,
        None,
        None,
        None,
        620_000,
        None,
        None,
        "1140-9900-0001",
        true,
        "arjun@aureliatech.test",
    )
    .await?;

    let _emp_age57 = insert_employee(
        &pool,
        "kl-age57",
        c_kl,
        Some(pg_kl_edge),
        "AT-9002",
        "Shahrul Nizam",
        payroll_system::core::datetime::ymd(1969, 1, 15),
        "male",
        "malay",
        "Malaysian",
        "citizen",
        "married",
        false,
        0,
        Some("A"),
        true,
        0,
        0,
        0,
        "Operations",
        "Fleet Supervisor",
        "permanent",
        payroll_system::core::datetime::ymd(2020, 1, 1).unwrap(),
        None,
        None,
        None,
        None,
        480_000,
        None,
        None,
        "1140-9900-0002",
        true,
        "shahrul@aureliatech.test",
    )
    .await?;

    let _emp_null_dob = insert_employee(
        &pool,
        "kl-nulldob",
        c_kl,
        Some(pg_kl_edge),
        "AT-9003",
        "Missing DOB Profile",
        None,
        "female",
        "other",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Operations",
        "Onboarding Draft",
        "permanent",
        payroll_system::core::datetime::ymd(2026, 11, 1).unwrap(),
        None,
        None,
        None,
        None,
        300_000,
        None,
        None,
        "1140-9900-0003",
        true,
        "nulldob@aureliatech.test",
    )
    .await?;

    let _emp_inactive_no_resign = insert_employee(
        &pool,
        "kl-inact",
        c_kl,
        Some(pg_kl_edge),
        "AT-9004",
        "Suspended Without Resign Date",
        payroll_system::core::datetime::ymd(1990, 6, 1),
        "male",
        "malay",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Operations",
        "Suspended Staff",
        "permanent",
        payroll_system::core::datetime::ymd(2024, 1, 1).unwrap(),
        None,
        None,
        None,
        None,
        320_000,
        None,
        None,
        "1140-9900-0004",
        false,
        "suspended@aureliatech.test",
    )
    .await?;

    let emp_neg_net = insert_employee(
        &pool,
        "kl-negnet",
        c_kl,
        Some(pg_kl_edge),
        "AT-9005",
        "Over-Deducted Staff",
        payroll_system::core::datetime::ymd(1995, 3, 3),
        "female",
        "chinese",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Operations",
        "Manual Review Staff",
        "permanent",
        payroll_system::core::datetime::ymd(2025, 6, 1).unwrap(),
        None,
        None,
        None,
        None,
        100_000,
        None,
        None,
        "1140-9900-0005",
        true,
        "overdeduct@aureliatech.test",
    )
    .await?;

    // --- Company 2 (Selatan JB) & Company 3 (Merlion SG) Employees ---
    let emp_jb_shift1 = insert_employee(
        &pool,
        "jb-s1",
        c_jb,
        Some(pg_jb_shift),
        "SM-0001",
        "Zulhilmi Bin Bakar",
        payroll_system::core::datetime::ymd(1990, 9, 12),
        "male",
        "malay",
        "Malaysian",
        "citizen",
        "married",
        false,
        2,
        Some("A"),
        true,
        3_000,
        0,
        0,
        "Production",
        "Night Shift Lead",
        "permanent",
        payroll_system::core::datetime::ymd(2021, 5, 1).unwrap(),
        None,
        None,
        None,
        None,
        360_000,
        None,
        None,
        "2210-1001-0001",
        true,
        "zulhilmi@selatanmfg.test",
    )
    .await?;
    let emp_jb_shift2 = insert_employee(
        &pool,
        "jb-s2",
        c_jb,
        Some(pg_jb_shift),
        "SM-0002",
        "Suresh Krishnan",
        payroll_system::core::datetime::ymd(1994, 11, 20),
        "male",
        "indian",
        "Malaysian",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Production",
        "CNC Operator",
        "permanent",
        payroll_system::core::datetime::ymd(2023, 7, 1).unwrap(),
        None,
        None,
        None,
        None,
        290_000,
        None,
        None,
        "2210-1001-0002",
        true,
        "suresh@selatanmfg.test",
    )
    .await?;
    let _emp_jb_mgmt = insert_employee(
        &pool,
        "jb-mgmt",
        c_jb,
        Some(pg_jb_mgmt),
        "SM-0003",
        "Tan Bee Leng",
        payroll_system::core::datetime::ymd(1985, 4, 18),
        "female",
        "chinese",
        "Malaysian",
        "citizen",
        "married",
        true,
        1,
        Some("A"),
        false,
        0,
        0,
        0,
        "Management",
        "Plant Director",
        "permanent",
        payroll_system::core::datetime::ymd(2019, 1, 1).unwrap(),
        None,
        None,
        None,
        None,
        950_000,
        None,
        None,
        "2210-1001-0003",
        true,
        "beeleng@selatanmfg.test",
    )
    .await?;

    let emp_sg1 = insert_employee(
        &pool,
        "sg-1",
        c_sg,
        Some(pg_sg_core),
        "MD-0001",
        "Marcus Tan",
        payroll_system::core::datetime::ymd(1988, 7, 14),
        "male",
        "chinese",
        "Singaporean",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Platform",
        "Staff SRE",
        "permanent",
        payroll_system::core::datetime::ymd(2022, 10, 1).unwrap(),
        None,
        None,
        None,
        None,
        1_100_000,
        None,
        None,
        "3310-8001-0001",
        true,
        "marcus@merliondigital.test",
    )
    .await?;
    let _emp_sg2 = insert_employee(
        &pool,
        "sg-2",
        c_sg,
        Some(pg_sg_core),
        "MD-0002",
        "Cheryl Koh",
        payroll_system::core::datetime::ymd(1993, 1, 29),
        "female",
        "chinese",
        "Singaporean",
        "citizen",
        "single",
        false,
        0,
        Some("A"),
        false,
        0,
        0,
        0,
        "Sales",
        "Regional AE",
        "permanent",
        payroll_system::core::datetime::ymd(2024, 3, 1).unwrap(),
        None,
        None,
        None,
        None,
        780_000,
        None,
        None,
        "3310-8001-0002",
        true,
        "cheryl@merliondigital.test",
    )
    .await?;

    // Link manager & employee users to Employee records
    let kl_manager_id = insert_user(
        &pool,
        "kl-manager",
        "manager@aureliatech.test",
        &pw_hash,
        "Farid Manager",
        Some(c_kl),
        Some(emp_married_zakat),
        &["manager"],
        true,
        false,
        false,
        &[c_kl],
    )
    .await?;
    let kl_employee_user_id = insert_user(
        &pool,
        "kl-employee",
        "employee@aureliatech.test",
        &pw_hash,
        "Aisyah Binti Ahmad",
        Some(c_kl),
        Some(emp_std),
        &["employee"],
        true,
        false,
        false,
        &[c_kl],
    )
    .await?;
    let jb_employee_user_id = insert_user(
        &pool,
        "jb-employee",
        "zulhilmi@selatanmfg.test",
        &pw_hash,
        "Zulhilmi Bin Bakar",
        Some(c_jb),
        Some(emp_jb_shift1),
        &["employee"],
        true,
        false,
        false,
        &[c_jb],
    )
    .await?;
    let _sg_employee_user_id = insert_user(
        &pool,
        "sg-employee",
        "marcus@merliondigital.test",
        &pw_hash,
        "Marcus Tan",
        Some(c_sg),
        Some(emp_sg1),
        &["employee"],
        true,
        false,
        false,
        &[c_sg],
    )
    .await?;

    // 9. User Groups, Members (after user_companies!), Non-Platform Permissions
    let ug_kl_approvers = det_id("ug:kl-approvers");
    sqlx::query(
        r#"
        INSERT INTO user_groups (id, company_id, name, description, created_by)
        VALUES ($1, $2, 'Leave & Claim Reviewers', 'Additive approval permissions for managers', $3)
        ON CONFLICT (company_id, name) DO NOTHING
        "#,
    )
    .bind(ug_kl_approvers)
    .bind(c_kl)
    .bind(kl_admin_id)
    .execute(&pool)
    .await?;

    sqlx::query(
        "INSERT INTO user_group_members (group_id, user_id, added_by) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(ug_kl_approvers)
    .bind(kl_manager_id)
    .bind(kl_admin_id)
    .execute(&pool)
    .await?;

    for perm in ["view_approvals", "manage_approvals", "view_employees"] {
        sqlx::query(
            "INSERT INTO user_group_permissions (group_id, permission, granted_by) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(ug_kl_approvers)
        .bind(perm)
        .bind(kl_admin_id)
        .execute(&pool)
        .await?;
    }

    // 10. Auth & MFA State (TOTP, Backup Codes, Passkeys, OAuth2, Challenges, Sessions, Tokens)
    let totp_active_secret = encrypt_secret_for_user(
        "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
        &totp_key,
        super_admin_id,
    )?;
    let totp_locked_secret =
        encrypt_secret_for_user("KRSXG5CTMVRXEZLUKRSXG5CTMVRXEZLU", &totp_key, kl_finance_id)?;
    let totp_pending_secret = encrypt_secret_for_user(
        "MFRGGZDFMZTWQ2LKMFRGGZDFMZTWQ2LK",
        &totp_key,
        kl_employee_user_id,
    )?;

    for (ukey, uid, sec, enabled, confirmed, failed, locked_until) in [
        (
            "sa",
            super_admin_id,
            &totp_active_secret,
            true,
            true,
            0,
            None,
        ),
        (
            "fin",
            kl_finance_id,
            &totp_locked_secret,
            true,
            true,
            5,
            Some(OffsetDateTime::now_utc() + TimeDuration::minutes(15)),
        ),
        (
            "emp",
            kl_employee_user_id,
            &totp_pending_secret,
            false,
            false,
            0,
            None,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO user_totp (
                id, user_id, secret_encrypted, enabled, confirmed_at,
                failed_attempts, locked_until
            ) VALUES ($1, $2, $3, $4, CASE WHEN $5 THEN NOW() - INTERVAL '10 days' ELSE NULL END, $6, $7)
            ON CONFLICT (user_id) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("totp:{ukey}")))
        .bind(uid)
        .bind(sec)
        .bind(enabled)
        .bind(confirmed)
        .bind(failed)
        .bind(locked_until)
        .execute(&pool)
        .await?;
    }

    let unused_code = "ABCD-1234-UNUSED";
    let used_code = "EFGH-5678-USED";
    let backup_hash_unused = bcrypt::hash(unused_code, 4)?;
    let backup_hash_used = bcrypt::hash(used_code, 4)?;
    let backup_lookup_unused = backup_code_lookup_hash(&totp_key, super_admin_id, unused_code);
    let backup_lookup_used = backup_code_lookup_hash(&totp_key, super_admin_id, used_code);
    for (bkey, hash, lookup_hash, used) in [
        ("unused", &backup_hash_unused, &backup_lookup_unused, false),
        ("used", &backup_hash_used, &backup_lookup_used, true),
    ] {
        sqlx::query(
            r#"
            INSERT INTO user_totp_backup_codes (id, user_id, code_hash, used_at, code_lookup_hash)
            VALUES ($1, $2, $3, CASE WHEN $4 THEN NOW() - INTERVAL '1 day' ELSE NULL END, $5)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("totp-bc:{bkey}")))
        .bind(super_admin_id)
        .bind(hash)
        .bind(used)
        .bind(lookup_hash)
        .execute(&pool)
        .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO passkey_credentials (id, user_id, credential_name, credential_json, credential_id, last_used_at)
        VALUES
            ($1, $2, 'MacBook Touch ID', $3, 'dev-seed-passkey-sa', NOW() - INTERVAL '1 day'),
            ($4, $5, 'Aisyah iPhone Passkey', $6, 'dev-seed-passkey-emp', NOW() - INTERVAL '3 days')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("passkey:sa"))
    .bind(super_admin_id)
    .bind(json!({"cred": {"cred_id": "dev-seed-passkey-sa", "public_key_alg": -7}}))
    .bind(det_id("passkey:emp"))
    .bind(kl_employee_user_id)
    .bind(json!({"cred": {"cred_id": "dev-seed-passkey-emp", "public_key_alg": -7}}))
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO passkey_challenges (id, user_id, challenge_type, state_json, email, expires_at)
        VALUES ($1, $2, 'authentication', $3, 'employee@aureliatech.test', NOW() + INTERVAL '5 minutes')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("pk-chal:emp"))
    .bind(kl_employee_user_id)
    .bind(json!({"challenge": "dev-seed-webauthn-state"}))
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO oauth2_accounts (id, user_id, provider, provider_user_id, provider_email, provider_name)
        VALUES ($1, $2, 'google', 'google-sub-dev-seed-001', 'aisyah.google@example.test', 'Aisyah Google')
        ON CONFLICT (provider, provider_user_id) DO NOTHING
        "#,
    )
    .bind(det_id("oauth2:emp"))
    .bind(kl_employee_user_id)
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO oauth2_states (state, code_verifier, expires_at)
        VALUES ('dev-seed-oauth2-state-001', 'dev-seed-pkce-verifier-001', NOW() + INTERVAL '10 minutes')
        ON CONFLICT (state) DO NOTHING
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO mfa_challenges (jti, user_id, attempts, expires_at)
        VALUES ($1, $2, 1, NOW() + INTERVAL '5 minutes')
        ON CONFLICT (jti) DO NOTHING
        "#,
    )
    .bind(det_id("mfa-chal:sa"))
    .bind(super_admin_id)
    .execute(&pool)
    .await?;

    for (pkey, uid, st, rev) in [
        ("pend", kl_employee_user_id, "pending", None),
        ("app", kl_hr_manager_id, "approved", Some(kl_admin_id)),
        ("rej", kl_manager_id, "rejected", Some(kl_admin_id)),
        (
            "comp",
            kl_payroll_admin_id,
            "completed",
            Some(super_admin_id),
        ),
        ("exp", inactive_sa_id, "expired", None),
    ] {
        sqlx::query(
            r#"
            INSERT INTO password_reset_requests (id, user_id, status, reviewed_by, reviewed_at, reset_token_hash, reset_token_expires_at)
            VALUES ($1, $2, $3, $4, CASE WHEN $4 IS NOT NULL THEN NOW() - INTERVAL '2 days' ELSE NULL END,
                    $5, NOW() + INTERVAL '1 hour')
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("pwr:{pkey}")))
        .bind(uid)
        .bind(st)
        .bind(rev)
        .bind(if st == "approved" { Some(sha256_hex(b"dev-seed-reset-token")) } else { None })
        .execute(&pool)
        .await?;
    }

    let sess_active_sa = det_id("sess:sa-active");
    let sess_active_emp = det_id("sess:emp-active");
    let sess_revoked_emp = det_id("sess:emp-revoked");
    let sess_admin = det_id("sess:kl-admin-expired");
    sqlx::query(
        r#"
        INSERT INTO user_sessions (id, user_id, user_agent, ip_address, expires_at, revoked_at)
        VALUES
            ($1, $2, 'Mozilla/5.0 SeedBrowser/1.0', '203.0.113.10'::inet, NOW() + INTERVAL '7 days', NULL),
            ($3, $4, 'Mozilla/5.0 EmpMobile/1.0', '203.0.113.11'::inet, NOW() + INTERVAL '7 days', NULL),
            ($5, $4, 'Mozilla/5.0 OldDevice/1.0', '198.51.100.25'::inet, NOW() + INTERVAL '7 days', NOW() - INTERVAL '1 day'),
            ($6, $7, 'Mozilla/5.0 AdminBrowser/1.0', '203.0.113.12'::inet, NOW() + INTERVAL '7 days', NULL)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(sess_active_sa)
    .bind(super_admin_id)
    .bind(sess_active_emp)
    .bind(kl_employee_user_id)
    .bind(sess_revoked_emp)
    .bind(sess_admin)
    .bind(kl_admin_id)
    .execute(&pool)
    .await?;

    for (tkey, uid, sid, raw_tok, revoked, exp_days) in [
        (
            "active",
            super_admin_id,
            sess_active_sa,
            "dev-seed-rt-active",
            false,
            7_i64,
        ),
        (
            "revoked",
            kl_employee_user_id,
            sess_revoked_emp,
            "dev-seed-rt-revoked",
            true,
            7_i64,
        ),
        (
            "expired",
            kl_admin_id,
            sess_admin,
            "dev-seed-rt-expired",
            false,
            -5_i64,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at, revoked, session_id, revoked_at)
            VALUES ($1, $2, $3, NOW() + ($4 || ' days')::interval, $5, $6, CASE WHEN $5 THEN NOW() ELSE NULL END)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("rt:{tkey}")))
        .bind(uid)
        .bind(sha256_hex(raw_tok.as_bytes()))
        .bind(exp_days)
        .bind(revoked)
        .bind(sid)
        .execute(&pool)
        .await?;
    }

    // 11. Employee Allowances, Work Schedules, Salary History, TP3, Teams & Team Members, Leave Balances
    sqlx::query(
        r#"
        INSERT INTO employee_allowances (id, employee_id, company_id, category, name, amount, is_taxable, is_recurring, effective_from, is_active)
        VALUES
            ($1, $2, $3, 'earning', 'Transport Allowance', 35000, TRUE, TRUE, DATE '2026-01-01', TRUE),
            ($4, $5, $3, 'earning', 'Medical Optical Exempt', 20000, FALSE, TRUE, DATE '2026-01-01', TRUE),
            ($6, $7, $3, 'deduction', 'Excess Recovery', 200000, FALSE, TRUE, DATE '2026-01-01', TRUE)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("ea:std-transport"))
    .bind(emp_std)
    .bind(c_kl)
    .bind(det_id("ea:std-med"))
    .bind(emp_married_zakat)
    .bind(det_id("ea:negnet"))
    .bind(emp_neg_net)
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO employee_work_schedules (id, employee_id, company_id, day_of_week, start_time, end_time, grace_minutes, is_active)
        VALUES ($1, $2, $3, 1, TIME '08:30:00', TIME '17:30:00', 10, TRUE)
        ON CONFLICT (employee_id, day_of_week, effective_from) DO NOTHING
        "#,
    )
    .bind(det_id("ews:std-mon"))
    .bind(emp_std)
    .bind(c_kl)
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO salary_history (id, employee_id, company_id, old_salary, new_salary, effective_date, reason, change_type, created_by, approved_by, approved_at)
        VALUES
            ($1, $2, $3, 1000000, 1200000, DATE '2026-07-01', 'Mid-year performance review', 'increment', $4, $5, TIMESTAMPTZ '2026-06-25T10:00:00Z'),
            ($6, $7, $3, 0, 450000, DATE '2022-01-10', 'Initial offer', 'new_hire', $4, $5, TIMESTAMPTZ '2022-01-05T10:00:00Z')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("salhist:tp3"))
    .bind(emp_tp3_inc)
    .bind(c_kl)
    .bind(kl_hr_manager_id)
    .bind(kl_finance_id)
    .bind(det_id("salhist:std"))
    .bind(emp_std)
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO tp3_records (id, employee_id, company_id, tax_year, previous_employer_name, previous_income_ytd, previous_epf_ytd, previous_pcb_ytd, previous_socso_ytd, previous_zakat_ytd, created_by)
        VALUES ($1, $2, $3, 2026, 'Previous FinTech Sdn Bhd', 2400000, 264000, 145000, 19800, 0, $4)
        ON CONFLICT (employee_id, tax_year) DO NOTHING
        "#,
    )
    .bind(det_id("tp3:meiling-2026"))
    .bind(emp_tp3_inc)
    .bind(c_kl)
    .bind(kl_payroll_admin_id)
    .execute(&pool)
    .await?;

    let team_kl_eng = det_id("team:kl-eng");
    sqlx::query(
        "INSERT INTO teams (id, company_id, name, description, tag, created_by) VALUES ($1, $2, 'Core Platform', 'Backend & Payroll Engineers', 'engineering', $3) ON CONFLICT (company_id, name) DO NOTHING",
    )
    .bind(team_kl_eng)
    .bind(c_kl)
    .bind(kl_hr_manager_id)
    .execute(&pool)
    .await?;

    for (mkey, eid, role) in [
        ("lead", emp_married_zakat, "lead"),
        ("mem1", emp_std, "member"),
        ("mem2", emp_high, "member"),
    ] {
        sqlx::query(
            "INSERT INTO team_members (id, team_id, employee_id, role) VALUES ($1, $2, $3, $4) ON CONFLICT (team_id, employee_id) DO NOTHING",
        )
        .bind(det_id(&format!("tmem:{mkey}")))
        .bind(team_kl_eng)
        .bind(eid)
        .bind(role)
        .execute(&pool)
        .await?;
    }

    for (yr, emp_id, _cid, lt_id, ent, taken, pend, cf) in [
        (
            2025,
            emp_std,
            c_kl,
            kl_lt_annual,
            dec!(16),
            dec!(10),
            dec!(0),
            dec!(2),
        ),
        (
            2026,
            emp_std,
            c_kl,
            kl_lt_annual,
            dec!(16),
            dec!(3),
            dec!(1),
            dec!(5),
        ),
        (
            2026,
            emp_std,
            c_kl,
            kl_lt_medical,
            dec!(14),
            dec!(2),
            dec!(0),
            dec!(0),
        ),
        (
            2026,
            emp_std,
            c_kl,
            kl_lt_repl,
            dec!(2),
            dec!(0),
            dec!(0),
            dec!(0),
        ),
        (
            2026,
            emp_married_zakat,
            c_kl,
            kl_lt_annual,
            dec!(18),
            dec!(4),
            dec!(0),
            dec!(4),
        ),
        (
            2026,
            emp_jb_shift1,
            c_jb,
            jb_lt_annual,
            dec!(14),
            dec!(2),
            dec!(0),
            dec!(2),
        ),
        (
            2026,
            emp_sg1,
            c_sg,
            sg_lt_annual,
            dec!(18),
            dec!(5),
            dec!(0),
            dec!(3),
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO leave_balances (id, employee_id, leave_type_id, year, entitled_days, taken_days, pending_days, carried_forward)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (employee_id, leave_type_id, year) DO NOTHING
            "#,
        )
        .bind(det_id(&format!("lb:{yr}:{emp_id}:{lt_id}")))
        .bind(emp_id)
        .bind(lt_id)
        .bind(yr)
        .bind(ent)
        .bind(taken)
        .bind(pend)
        .bind(cf)
        .execute(&pool)
        .await?;
    }

    // 12. Uploaded Files, Leave Requests, Overtime Applications, Claims, Documents
    for (ukey, stored_name, cid, up_by) in [
        (
            "receipt1",
            "dev-seed-receipt-2026-01.pdf",
            c_kl,
            kl_employee_user_id,
        ),
        ("mc1", "dev-seed-mc-2026-02.pdf", c_kl, kl_employee_user_id),
        (
            "contract1",
            "dev-seed-employment-contract.pdf",
            c_kl,
            kl_hr_manager_id,
        ),
        (
            "expat1",
            "dev-seed-work-permit-expiry.pdf",
            c_kl,
            kl_hr_manager_id,
        ),
    ] {
        let _ = ukey;
        sqlx::query(
            "INSERT INTO uploaded_files (stored_name, company_id, uploaded_by) VALUES ($1, $2, $3) ON CONFLICT (stored_name) DO NOTHING",
        )
        .bind(stored_name)
        .bind(cid)
        .bind(up_by)
        .execute(&pool)
        .await?;
    }

    let lr_dec_unpaid = det_id("lr:std-unpaid-dec");
    for (lkey, lid, eid, cid, lt_id, sd, ed, days, status, att) in [
        (
            "std-ann-app",
            det_id("lr:std-ann-app"),
            emp_std,
            c_kl,
            kl_lt_annual,
            payroll_system::core::datetime::ymd(2026, 2, 10).unwrap(),
            payroll_system::core::datetime::ymd(2026, 2, 11).unwrap(),
            dec!(2),
            "approved",
            None,
        ),
        (
            "std-mc-app",
            det_id("lr:std-mc-app"),
            emp_std,
            c_kl,
            kl_lt_medical,
            payroll_system::core::datetime::ymd(2026, 5, 6).unwrap(),
            payroll_system::core::datetime::ymd(2026, 5, 6).unwrap(),
            dec!(1),
            "approved",
            Some("/api/uploads/dev-seed-mc-2026-02.pdf"),
        ),
        (
            "std-pend",
            det_id("lr:std-pend"),
            emp_std,
            c_kl,
            kl_lt_annual,
            payroll_system::core::datetime::ymd(2026, 12, 28).unwrap(),
            payroll_system::core::datetime::ymd(2026, 12, 28).unwrap(),
            dec!(1),
            "pending",
            None,
        ),
        (
            "std-rej",
            det_id("lr:std-rej"),
            emp_contract,
            c_kl,
            kl_lt_annual,
            payroll_system::core::datetime::ymd(2026, 10, 5).unwrap(),
            payroll_system::core::datetime::ymd(2026, 10, 5).unwrap(),
            dec!(1),
            "rejected",
            None,
        ),
        (
            "std-canc",
            det_id("lr:std-canc"),
            emp_min_wage,
            c_kl,
            kl_lt_annual,
            payroll_system::core::datetime::ymd(2026, 4, 2).unwrap(),
            payroll_system::core::datetime::ymd(2026, 4, 2).unwrap(),
            dec!(1),
            "cancelled",
            None,
        ),
        (
            "std-unpaid-dec",
            lr_dec_unpaid,
            emp_min_wage,
            c_kl,
            kl_lt_unpaid,
            payroll_system::core::datetime::ymd(2026, 12, 7).unwrap(),
            payroll_system::core::datetime::ymd(2026, 12, 8).unwrap(),
            dec!(2),
            "approved",
            None,
        ),
    ] {
        let _ = lkey;
        sqlx::query(
            r#"
            INSERT INTO leave_requests (
                id, employee_id, company_id, leave_type_id, start_date, end_date,
                days, reason, status, attachment_url, reviewed_by, reviewed_at, created_by
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, 'Scenario leave request', $8, $9,
                CASE WHEN $8 IN ('approved','rejected') THEN $10 ELSE NULL END,
                CASE WHEN $8 IN ('approved','rejected') THEN NOW() - INTERVAL '3 days' ELSE NULL END,
                $11
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(lid)
        .bind(eid)
        .bind(cid)
        .bind(lt_id)
        .bind(sd)
        .bind(ed)
        .bind(days)
        .bind(status)
        .bind(att)
        .bind(kl_hr_manager_id)
        .bind(kl_employee_user_id)
        .execute(&pool)
        .await?;
    }

    let ot_dec_app = det_id("ot:std-dec-app");
    for (oid, eid, cid, date, st, et, hrs, otype, status) in [
        (
            ot_dec_app,
            emp_std,
            c_kl,
            payroll_system::core::datetime::ymd(2026, 12, 3).unwrap(),
            payroll_system::core::datetime::hms(18, 30, 0).unwrap(),
            payroll_system::core::datetime::hms(21, 30, 0).unwrap(),
            dec!(3.0),
            "normal",
            "approved",
        ),
        (
            det_id("ot:jb-overnight"),
            emp_jb_shift2,
            c_jb,
            payroll_system::core::datetime::ymd(2026, 11, 14).unwrap(),
            payroll_system::core::datetime::hms(22, 0, 0).unwrap(),
            payroll_system::core::datetime::hms(2, 0, 0).unwrap(),
            dec!(4.0),
            "rest_day",
            "pending",
        ),
        (
            det_id("ot:ph-rej"),
            emp_min_wage,
            c_kl,
            payroll_system::core::datetime::ymd(2026, 8, 31).unwrap(),
            payroll_system::core::datetime::hms(9, 0, 0).unwrap(),
            payroll_system::core::datetime::hms(13, 0, 0).unwrap(),
            dec!(4.0),
            "public_holiday",
            "rejected",
        ),
        (
            det_id("ot:canc"),
            emp_contract,
            c_kl,
            payroll_system::core::datetime::ymd(2026, 10, 12).unwrap(),
            payroll_system::core::datetime::hms(19, 0, 0).unwrap(),
            payroll_system::core::datetime::hms(21, 0, 0).unwrap(),
            dec!(2.0),
            "normal",
            "cancelled",
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO overtime_applications (
                id, employee_id, company_id, ot_date, start_time, end_time,
                hours, ot_type, reason, status, reviewed_by, reviewed_at, created_by
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, 'Production release support', $9,
                CASE WHEN $9 IN ('approved','rejected') THEN $10 ELSE NULL END,
                CASE WHEN $9 IN ('approved','rejected') THEN NOW() - INTERVAL '2 days' ELSE NULL END,
                $11
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(oid)
        .bind(eid)
        .bind(cid)
        .bind(date)
        .bind(st)
        .bind(et)
        .bind(hrs)
        .bind(otype)
        .bind(status)
        .bind(if cid == c_kl {
            kl_hr_manager_id
        } else {
            jb_admin_id
        })
        .bind(if cid == c_kl {
            kl_employee_user_id
        } else {
            jb_admin_id
        })
        .execute(&pool)
        .await?;
    }

    // 13. Real Payroll Runs + Lifecycle Transitions (Jan..=Nov 2026)
    //     Step 13a: Process Jan..=Mar 2026 BEFORE soft-deleting Q1 resignee (Priya Nair)
    for month in 1..=3_i32 {
        let pay_date = payroll_system::core::datetime::ymd(2026, month as u32, 28).unwrap();
        ensure_active_payroll_run(
            &pool,
            c_kl,
            pg_kl_exec,
            2026,
            month,
            pay_date,
            kl_payroll_admin_id,
            "payroll@aureliatech.test",
            kl_finance_id,
            "finance@aureliatech.test",
            "paid",
            "Monthly executive run",
        )
        .await?;
    }

    // Soft-delete Priya Nair AFTER March 2026 run so EA form tests retain paid soft-deleted staff!
    sqlx::query(
        "UPDATE employees SET is_active = FALSE, deleted_at = COALESCE(deleted_at, TIMESTAMPTZ '2026-04-05T09:00:00Z'), updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(emp_q1_deleted)
    .execute(&pool)
    .await?;

    // Process Apr..=Jun 2026 BEFORE updating Jason Lim's bank account (verifying payslip bank snapshot)
    for month in 4..=6_i32 {
        let pay_date = payroll_system::core::datetime::ymd(2026, month as u32, 28).unwrap();
        ensure_active_payroll_run(
            &pool,
            c_kl,
            pg_kl_exec,
            2026,
            month,
            pay_date,
            kl_payroll_admin_id,
            "payroll@aureliatech.test",
            kl_finance_id,
            "finance@aureliatech.test",
            "paid",
            "Monthly executive run",
        )
        .await?;
    }

    sqlx::query("UPDATE employees SET bank_account_number = '1140-9001-0005-NEW', updated_at = NOW() WHERE id = $1")
        .bind(emp_high)
        .execute(&pool)
        .await?;

    // Jul, Aug (v1 cancelled -> v2 paid), Sep (approved), Oct (pending_approval), Nov (processed)
    let kl_jul_run = ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_exec,
        2026,
        7,
        payroll_system::core::datetime::ymd(2026, 7, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "paid",
        "Monthly executive run (post-increment)",
    )
    .await?;
    let _kl_aug_run = ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_exec,
        2026,
        8,
        payroll_system::core::datetime::ymd(2026, 8, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "cancel_then_paid",
        "August revised payroll run",
    )
    .await?;
    let _kl_sep_run = ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_exec,
        2026,
        9,
        payroll_system::core::datetime::ymd(2026, 9, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "approved",
        "September approved run",
    )
    .await?;
    let _kl_oct_run = ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_exec,
        2026,
        10,
        payroll_system::core::datetime::ymd(2026, 10, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "pending_approval",
        "October awaiting finance sign-off",
    )
    .await?;
    let _kl_nov_run = ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_exec,
        2026,
        11,
        payroll_system::core::datetime::ymd(2026, 11, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "processed",
        "November processed draft for QA inspection",
    )
    .await?;

    // Operations, Selatan JB & Merlion SG payroll runs
    ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_ops,
        2026,
        9,
        payroll_system::core::datetime::ymd(2026, 9, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "paid",
        "Operations September",
    )
    .await?;
    ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_ops,
        2026,
        10,
        payroll_system::core::datetime::ymd(2026, 10, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "paid",
        "Operations October",
    )
    .await?;
    ensure_active_payroll_run(
        &pool,
        c_kl,
        pg_kl_ops,
        2026,
        11,
        payroll_system::core::datetime::ymd(2026, 11, 28).unwrap(),
        kl_payroll_admin_id,
        "payroll@aureliatech.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "processed",
        "Operations November",
    )
    .await?;

    ensure_active_payroll_run(
        &pool,
        c_jb,
        pg_jb_shift,
        2026,
        9,
        payroll_system::core::datetime::ymd(2026, 9, 28).unwrap(),
        jb_admin_id,
        "admin@selatanmfg.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "paid",
        "Plant Shift September",
    )
    .await?;
    ensure_active_payroll_run(
        &pool,
        c_jb,
        pg_jb_shift,
        2026,
        10,
        payroll_system::core::datetime::ymd(2026, 10, 28).unwrap(),
        jb_admin_id,
        "admin@selatanmfg.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "paid",
        "Plant Shift October",
    )
    .await?;
    ensure_active_payroll_run(
        &pool,
        c_jb,
        pg_jb_shift,
        2026,
        11,
        payroll_system::core::datetime::ymd(2026, 11, 28).unwrap(),
        jb_admin_id,
        "admin@selatanmfg.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "pending_approval",
        "Plant Shift November",
    )
    .await?;

    ensure_active_payroll_run(
        &pool,
        c_sg,
        pg_sg_core,
        2026,
        10,
        payroll_system::core::datetime::ymd(2026, 10, 28).unwrap(),
        sg_admin_id,
        "admin@merliondigital.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "paid",
        "SG Core October",
    )
    .await?;
    ensure_active_payroll_run(
        &pool,
        c_sg,
        pg_sg_core,
        2026,
        11,
        payroll_system::core::datetime::ymd(2026, 11, 28).unwrap(),
        sg_admin_id,
        "admin@merliondigital.test",
        kl_finance_id,
        "finance@aureliatech.test",
        "approved",
        "SG Core November",
    )
    .await?;

    // 14. Staged Unprocessed Payroll Entries for Dec 2026 (including OT/unpaid links)
    for (ekey, eid, cat, itype, desc, amt, qty, rate, tax, ot_id, lr_id) in [
        (
            "bonus",
            emp_std,
            "earning",
            "bonus",
            "Year-End Performance Bonus",
            200_000_i64,
            None,
            None,
            true,
            None,
            None,
        ),
        (
            "comm",
            emp_married_zakat,
            "earning",
            "commission",
            "Q4 Delivery Milestone Commission",
            150_000,
            None,
            None,
            true,
            None,
            None,
        ),
        (
            "ot",
            emp_std,
            "earning",
            "overtime",
            "Approved Dec Overtime (3h x 1.5)",
            9_730,
            Some(dec!(3.0)),
            Some(3_243),
            true,
            Some(ot_dec_app),
            None,
        ),
        (
            "unpaid",
            emp_min_wage,
            "deduction",
            "unpaid_leave",
            "Approved Unpaid Leave (2 days)",
            11_538,
            Some(dec!(2.0)),
            Some(5_769),
            false,
            None,
            Some(lr_dec_unpaid),
        ),
        (
            "loan",
            emp_high,
            "deduction",
            "loan_deduction",
            "Laptop Purchase Installment",
            30_000,
            None,
            None,
            false,
            None,
            None,
        ),
        (
            "ma",
            emp_tp3_inc,
            "earning",
            "monthly_allowance",
            "December Client Hosting Stipend",
            40_000,
            None,
            None,
            true,
            None,
            None,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO payroll_entries (
                id, employee_id, company_id, period_year, period_month,
                category, item_type, description, amount, quantity, rate,
                is_taxable, is_processed, created_by, overtime_application_id, leave_request_id
            ) VALUES ($1, $2, $3, 2026, 12, $4, $5, $6, $7, $8, $9, $10, FALSE, $11, $12, $13)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("pe-dec:{ekey}")))
        .bind(eid)
        .bind(c_kl)
        .bind(cat)
        .bind(itype)
        .bind(desc)
        .bind(amt)
        .bind(qty)
        .bind(rate)
        .bind(tax)
        .bind(kl_payroll_admin_id)
        .bind(ot_id)
        .bind(lr_id)
        .execute(&pool)
        .await?;
    }

    // 15. Claims (all 6 lifecycle statuses including processed linked to Jul 2026 run)
    for (ckey, eid, title, amt, cat, edate, st, receipt, pr_id) in [
        (
            "draft",
            emp_std,
            "Co-working Day Pass",
            4_500_i64,
            "other",
            payroll_system::core::datetime::ymd(2026, 11, 20).unwrap(),
            "draft",
            None,
            None,
        ),
        (
            "pend",
            emp_std,
            "Grab Airport Ride",
            7_800,
            "travel",
            payroll_system::core::datetime::ymd(2026, 11, 22).unwrap(),
            "pending",
            Some("/api/uploads/dev-seed-receipt-2026-01.pdf"),
            None,
        ),
        (
            "app",
            emp_min_wage,
            "Client Lunch Receipt",
            12_400,
            "meal",
            payroll_system::core::datetime::ymd(2026, 11, 15).unwrap(),
            "approved",
            None,
            None,
        ),
        (
            "rej",
            emp_contract,
            "Unapproved Hardware",
            45_000,
            "equipment",
            payroll_system::core::datetime::ymd(2026, 10, 18).unwrap(),
            "rejected",
            None,
            None,
        ),
        (
            "proc",
            emp_std,
            "AWS Summit Kuala Lumpur",
            65_000,
            "training",
            payroll_system::core::datetime::ymd(2026, 7, 12).unwrap(),
            "processed",
            Some("/api/uploads/dev-seed-receipt-2026-01.pdf"),
            Some(kl_jul_run),
        ),
        (
            "canc",
            emp_high,
            "Withdrawn Mileage",
            9_000,
            "travel",
            payroll_system::core::datetime::ymd(2026, 9, 4).unwrap(),
            "cancelled",
            None,
            None,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO claims (
                id, employee_id, company_id, title, amount, category, receipt_url,
                expense_date, status, submitted_at, reviewed_by, reviewed_at, payroll_run_id, created_by
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9,
                CASE WHEN $9 <> 'draft' THEN NOW() - INTERVAL '5 days' ELSE NULL END,
                CASE WHEN $9 IN ('approved','rejected','processed') THEN $10 ELSE NULL END,
                CASE WHEN $9 IN ('approved','rejected','processed') THEN NOW() - INTERVAL '2 days' ELSE NULL END,
                $11, $12
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("claim:{ckey}")))
        .bind(eid)
        .bind(c_kl)
        .bind(title)
        .bind(amt)
        .bind(cat)
        .bind(receipt)
        .bind(edate)
        .bind(st)
        .bind(kl_finance_id)
        .bind(pr_id)
        .bind(kl_employee_user_id)
        .execute(&pool)
        .await?;
    }

    // 16. Document Categories & Documents
    let cat_hr = det_id("dcat:hr");
    let cat_id = det_id("dcat:id");
    for (id, name, desc) in [
        (
            cat_hr,
            "Employment Contracts",
            "Signed offers and addendums",
        ),
        (
            cat_id,
            "Visas & Work Permits",
            "Expatriate and statutory permits",
        ),
    ] {
        sqlx::query(
            "INSERT INTO document_categories (id, company_id, name, description) VALUES ($1, $2, $3, $4) ON CONFLICT (company_id, name) DO NOTHING",
        )
        .bind(id)
        .bind(c_kl)
        .bind(name)
        .bind(desc)
        .execute(&pool)
        .await?;
    }

    for (dkey, eid, cat_id_ref, title, fname, url, status, exp, conf, del) in [
        (
            "active",
            Some(emp_std),
            cat_hr,
            "Aisyah Employment Contract",
            "employment-contract.pdf",
            "/api/uploads/dev-seed-employment-contract.pdf",
            "active",
            Some(payroll_system::core::datetime::ymd(2026, 12, 8).unwrap()),
            true,
            false,
        ),
        (
            "expired",
            Some(emp_contract),
            cat_id,
            "Annual Work Pass",
            "work-permit-expiry.pdf",
            "/api/uploads/dev-seed-work-permit-expiry.pdf",
            "expired",
            Some(payroll_system::core::datetime::ymd(2026, 1, 15).unwrap()),
            false,
            false,
        ),
        (
            "archived",
            None,
            cat_hr,
            "2024 Company Handbook",
            "handbook-2024.pdf",
            "https://example.invalid/handbook-2024.pdf",
            "archived",
            None,
            false,
            false,
        ),
        (
            "deleted",
            Some(emp_std),
            cat_hr,
            "Superseded Draft Letter",
            "superseded.pdf",
            "/api/uploads/dev-seed-employment-contract.pdf",
            "archived",
            None,
            false,
            true,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO documents (
                id, company_id, employee_id, category_id, title, file_name, file_url,
                file_size, mime_type, status, expiry_date, is_confidential, deleted_at, created_by
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, 42100, 'application/pdf', $8::document_status,
                $9, $10, CASE WHEN $11 THEN NOW() - INTERVAL '1 day' ELSE NULL END, $12
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("doc:{dkey}")))
        .bind(c_kl)
        .bind(eid)
        .bind(cat_id_ref)
        .bind(title)
        .bind(fname)
        .bind(url)
        .bind(status)
        .bind(exp)
        .bind(conf)
        .bind(del)
        .bind(kl_hr_manager_id)
        .execute(&pool)
        .await?;
    }

    // 17. Attendance Kiosk Credentials, QR Tokens, Observations & Records
    let kiosk_kl = det_id("kiosk:kl-lobby");
    let kiosk_rev = det_id("kiosk:kl-revoked");
    for (kid, cid, label, raw_tok, rev) in [
        (
            kiosk_kl,
            c_kl,
            "KLCC Ground Lobby iPad",
            "ksk-live-dev-seed-001",
            false,
        ),
        (
            kiosk_rev,
            c_kl,
            "Decommissioned Reception Terminal",
            "ksk-rev-dev-seed-002",
            true,
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO attendance_kiosk_credentials (id, company_id, label, token_hash, token_prefix, created_by, revoked_at)
            VALUES ($1, $2, $3, $4, $5, $6, CASE WHEN $7 THEN NOW() - INTERVAL '14 days' ELSE NULL END)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(kid)
        .bind(cid)
        .bind(label)
        .bind(sha256_hex(raw_tok.as_bytes()))
        .bind(&raw_tok[..8])
        .bind(kl_admin_id)
        .bind(rev)
        .execute(&pool)
        .await?;
    }

    let qr_kiosk_live = det_id("qr:kiosk-live");
    for (qid, tok, used, exp_mins, kcred) in [
        (
            qr_kiosk_live,
            "dev-seed-qr-kiosk-live",
            false,
            5_i64,
            Some(kiosk_kl),
        ),
        (
            det_id("qr:admin-live"),
            "dev-seed-qr-admin-live",
            false,
            5,
            None,
        ),
        (
            det_id("qr:expired"),
            "dev-seed-qr-expired",
            false,
            -60,
            Some(kiosk_kl),
        ),
        (
            det_id("qr:revoked"),
            "dev-seed-qr-revoked",
            true,
            5,
            Some(kiosk_kl),
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO attendance_qr_tokens (id, company_id, token, expires_at, used, kiosk_credential_id)
            VALUES ($1, $2, $3, NOW() + ($4 || ' minutes')::interval, $5, $6)
            ON CONFLICT (token) DO NOTHING
            "#,
        )
        .bind(qid)
        .bind(c_kl)
        .bind(tok)
        .bind(exp_mins)
        .bind(used)
        .bind(kcred)
        .execute(&pool)
        .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO attendance_network_observations (
            id, company_id, employee_id, network, prefix_len,
            observation_count, anchored_count, denied_count
        )
        VALUES
            ($1, $2, $3, '198.51.100.0', 24, 6, 4, 0),
            ($4, $2, $5, '203.0.115.0', 24, 3, 0, 2)
        ON CONFLICT (company_id, employee_id, network, prefix_len) DO NOTHING
        "#,
    )
    .bind(det_id("nobs:anchored"))
    .bind(c_kl)
    .bind(emp_std)
    .bind(det_id("nobs:denied"))
    .bind(emp_min_wage)
    .execute(&pool)
    .await?;

    // Attendance records covering qr_code, face_id, manual, auto-absent, overnight, outside geofence, open shift
    let kl_cin = payroll_system::core::datetime::utc_ymd_hms(2026, 11, 23, 1, 0, 0).unwrap();
    for (
        akey,
        cid,
        eid,
        cin,
        cout,
        method,
        st,
        lat,
        lng,
        clat,
        clng,
        notes,
        qid,
        cby,
        hw,
        ot,
        ogeo,
        onet,
    ) in [
        (
            "kl-present",
            c_kl,
            emp_std,
            kl_cin,
            Some(kl_cin + TimeDuration::hours(9)),
            "qr_code",
            "present",
            Some(3.1578),
            Some(101.7119),
            Some(3.1579),
            Some(101.7120),
            Some("On-site QR check-in"),
            Some(det_id("qr:expired")),
            None,
            Some(dec!(8.0)),
            Some(dec!(0.0)),
            false,
            Some(false),
        ),
        (
            "kl-late-ogeo",
            c_kl,
            emp_min_wage,
            kl_cin + TimeDuration::days(1) + TimeDuration::minutes(35),
            Some(kl_cin + TimeDuration::days(1) + TimeDuration::hours(11)),
            "face_id",
            "late",
            Some(3.0500),
            Some(101.5500),
            Some(3.1578),
            Some(101.7119),
            Some("Late & off-site"),
            None,
            None,
            Some(dec!(9.5)),
            Some(dec!(1.5)),
            true,
            Some(true),
        ),
        (
            "kl-half",
            c_kl,
            emp_contract,
            kl_cin + TimeDuration::days(2),
            Some(kl_cin + TimeDuration::days(2) + TimeDuration::hours(4)),
            "manual",
            "half_day",
            None,
            None,
            None,
            None,
            Some("Admin half-day entry"),
            None,
            Some(kl_hr_manager_id),
            Some(dec!(4.0)),
            Some(dec!(0.0)),
            false,
            None,
        ),
        (
            "kl-autoabs",
            c_kl,
            emp_married_zakat,
            payroll_system::core::datetime::utc_ymd_hms(2026, 11, 20, 0, 0, 0).unwrap(),
            Some(payroll_system::core::datetime::utc_ymd_hms(2026, 11, 20, 0, 0, 0).unwrap()),
            "manual",
            "absent",
            None,
            None,
            None,
            None,
            Some("Auto-marked absent (no check-in recorded)"),
            None,
            None,
            Some(dec!(0.0)),
            Some(dec!(0.0)),
            false,
            None,
        ),
        (
            "jb-overnight",
            c_jb,
            emp_jb_shift1,
            payroll_system::core::datetime::utc_ymd_hms(2026, 11, 24, 14, 0, 0).unwrap(),
            Some(payroll_system::core::datetime::utc_ymd_hms(2026, 11, 24, 23, 0, 0).unwrap()),
            "face_id",
            "present",
            Some(1.4726),
            Some(103.9029),
            Some(1.4726),
            Some(103.9029),
            Some("Night shift completed"),
            None,
            None,
            Some(dec!(8.0)),
            Some(dec!(1.0)),
            false,
            Some(false),
        ),
        (
            "kl-open",
            c_kl,
            emp_std,
            OffsetDateTime::now_utc() - TimeDuration::hours(2),
            None,
            "qr_code",
            "present",
            Some(3.1578),
            Some(101.7119),
            None,
            None,
            Some("Currently clocked in"),
            Some(qr_kiosk_live),
            None,
            None,
            None,
            false,
            Some(false),
        ),
    ] {
        let _ = akey;
        sqlx::query(
            r#"
            INSERT INTO attendance_records (
                id, company_id, employee_id, check_in_at, check_out_at, method, status,
                latitude, longitude, checkout_latitude, checkout_longitude, notes,
                qr_token_id, created_by, hours_worked, overtime_hours,
                is_outside_geofence, is_offsite_network
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("att:{akey}")))
        .bind(cid)
        .bind(eid)
        .bind(cin)
        .bind(cout)
        .bind(method)
        .bind(st)
        .bind(lat)
        .bind(lng)
        .bind(clat)
        .bind(clng)
        .bind(notes)
        .bind(qid)
        .bind(cby)
        .bind(hw)
        .bind(ot)
        .bind(ogeo)
        .bind(onet)
        .execute(&pool)
        .await?;
    }

    // 18. Email Templates & Email Logs
    let tmpl_welcome = det_id("etmpl:kl-welcome");
    sqlx::query(
        r#"
        INSERT INTO email_templates (id, company_id, name, letter_type, subject, body_html, created_by)
        VALUES ($1, $2, 'Standard Welcome Letter', 'welcome', 'Welcome to {{company_name}}', '<p>Welcome {{employee_name}}</p>', $3)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(tmpl_welcome)
    .bind(c_kl)
    .bind(kl_hr_manager_id)
    .execute(&pool)
    .await?;

    for (ekey, st, att, next_retry, err) in [
        ("pend-new", "pending", 0, None, None),
        (
            "pend-retry",
            "pending",
            1,
            Some(OffsetDateTime::now_utc() + TimeDuration::minutes(5)),
            Some("Temporary 421 SMTP backoff"),
        ),
        ("sent", "sent", 1, None, None),
        (
            "failed",
            "failed",
            3,
            None,
            Some("550 5.1.1 Mailbox unavailable"),
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO email_logs (
                id, company_id, employee_id, template_id, letter_type,
                recipient_email, recipient_name, subject, body_html,
                status, error_message, sent_at, created_by, attempts, next_retry_at
            ) VALUES (
                $1, $2, $3, $4, 'welcome', 'aisyah@aureliatech.test', 'Aisyah Binti Ahmad',
                'Welcome to Aurelia Tech', '<p>Welcome Aisyah</p>', $5, $6,
                CASE WHEN $5 = 'sent' THEN NOW() - INTERVAL '1 day' ELSE NULL END,
                $7, $8, $9
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("elog:{ekey}")))
        .bind(c_kl)
        .bind(emp_std)
        .bind(tmpl_welcome)
        .bind(st)
        .bind(err)
        .bind(kl_hr_manager_id)
        .bind(att)
        .bind(next_retry)
        .execute(&pool)
        .await?;
    }

    // 19. Notifications, Web Push Subscriptions & Outbox
    let notif_unread = det_id("notif:emp-unread");
    let notif_read = det_id("notif:emp-read");
    sqlx::query(
        r#"
        INSERT INTO notifications (id, user_id, company_id, notification_type, title, message, is_read, read_at)
        VALUES
            ($1, $2, $3, 'payslip_ready', 'Payslip Available', 'Your August 2026 payslip is ready.', FALSE, NULL),
            ($4, $2, $3, 'leave_approved', 'Leave Approved', 'Your annual leave has been approved.', TRUE, NOW() - INTERVAL '1 day')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(notif_unread)
    .bind(kl_employee_user_id)
    .bind(c_kl)
    .bind(notif_read)
    .execute(&pool)
    .await?;

    let (p256_a, auth_a) = synthetic_p256dh_and_auth(1);
    let (p256_b, auth_b) = synthetic_p256dh_and_auth(2);
    let push_sub_live = det_id("psub:emp-fcm");
    let push_sub_rev = det_id("psub:sa-moz-revoked");
    sqlx::query(
        r#"
        INSERT INTO push_subscriptions (id, user_id, company_id, session_id, endpoint, p256dh, auth, user_agent, revoked_at)
        VALUES
            ($1, $2, $3, $4, 'https://fcm.googleapis.com/fcm/send/dev-seed-sub-001', $5, $6, 'Chrome/130 Android', NULL),
            ($7, $8, $3, $9, 'https://updates.push.services.mozilla.com/wpush/v2/dev-seed-sub-002', $10, $11, 'Firefox/132', NOW() - INTERVAL '3 days')
        ON CONFLICT (endpoint) DO NOTHING
        "#,
    )
    .bind(push_sub_live)
    .bind(kl_employee_user_id)
    .bind(c_kl)
    .bind(sess_active_emp)
    .bind(&p256_a)
    .bind(&auth_a)
    .bind(push_sub_rev)
    .bind(super_admin_id)
    .bind(sess_active_sa)
    .bind(&p256_b)
    .bind(&auth_b)
    .execute(&pool)
    .await?;

    for (okey, sub_id, uid, nid, st, att, err) in [
        (
            "pend",
            push_sub_live,
            kl_employee_user_id,
            Some(notif_unread),
            "pending",
            0,
            None,
        ),
        (
            "sent",
            push_sub_live,
            kl_employee_user_id,
            Some(notif_read),
            "sent",
            1,
            None,
        ),
        (
            "fail",
            push_sub_live,
            kl_employee_user_id,
            None,
            "failed",
            4,
            Some("503 Push gateway timeout"),
        ),
        (
            "gone",
            push_sub_rev,
            super_admin_id,
            None,
            "gone",
            1,
            Some("410 Gone"),
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO push_outbox (
                id, subscription_id, user_id, company_id, notification_id,
                title, body, status, attempts, last_error, sent_at
            ) VALUES (
                $1, $2, $3, $4, $5, 'Payroll Notification', 'Dev seed push event',
                $6, $7, $8, CASE WHEN $6 = 'sent' THEN NOW() - INTERVAL '1 day' ELSE NULL END
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("pout:{okey}")))
        .bind(sub_id)
        .bind(uid)
        .bind(c_kl)
        .bind(nid)
        .bind(st)
        .bind(att)
        .bind(err)
        .execute(&pool)
        .await?;
    }

    // 20. Bulk Import Sessions, Background Jobs & Audit Logs
    for (bkey, st, rcnt, vcnt) in [
        ("pend", "pending", 10, 10),
        ("conf", "confirmed", 25, 25),
        ("exp", "expired", 12, 11),
        ("fail", "failed", 8, 2),
    ] {
        sqlx::query(
            r#"
            INSERT INTO bulk_import_sessions (
                id, company_id, user_id, file_name, row_count, valid_count,
                validated_data, status, confirmed_at, expires_at
            ) VALUES (
                $1, $2, $3, $4, $5, $6, '[{"employee_number":"IMP-001"}]'::jsonb, $7,
                CASE WHEN $7 = 'confirmed' THEN NOW() - INTERVAL '2 days' ELSE NULL END,
                NOW() + INTERVAL '2 hours'
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("bimp:{bkey}")))
        .bind(c_kl)
        .bind(kl_hr_manager_id)
        .bind(format!("employees_{bkey}.csv"))
        .bind(rcnt)
        .bind(vcnt)
        .bind(st)
        .execute(&pool)
        .await?;
    }

    for (jkey, jtype, st, pdone, ptot, group_tag, month_tag, err) in [
        (
            "pend",
            "payroll_run",
            "pending",
            0,
            11,
            "pg-sim-p",
            "12",
            None,
        ),
        (
            "run",
            "employee_import",
            "running",
            12,
            25,
            "imp-r",
            "12",
            None,
        ),
        (
            "succ",
            "payroll_run",
            "succeeded",
            11,
            11,
            "pg-sim-s",
            "10",
            None,
        ),
        (
            "fail",
            "employee_import",
            "failed",
            3,
            10,
            "imp-f",
            "11",
            Some("CSV row 4 missing date_joined"),
        ),
    ] {
        sqlx::query(
            r#"
            INSERT INTO background_jobs (
                id, company_id, job_type, status, payload, progress_done, progress_total,
                error, created_by, started_at, finished_at
            ) VALUES (
                $1, $2, $3, $4,
                jsonb_build_object('payroll_group_id', $5, 'period_year', '2026', 'period_month', $6),
                $7, $8, $9, $10,
                CASE WHEN $4 <> 'pending' THEN NOW() - INTERVAL '5 minutes' ELSE NULL END,
                CASE WHEN $4 IN ('succeeded','failed') THEN NOW() - INTERVAL '1 minute' ELSE NULL END
            )
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(det_id(&format!("bgj:{jkey}")))
        .bind(c_kl)
        .bind(jtype)
        .bind(st)
        .bind(group_tag)
        .bind(month_tag)
        .bind(pdone)
        .bind(ptot)
        .bind(err)
        .bind(kl_payroll_admin_id)
        .execute(&pool)
        .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (id, user_id, company_id, action, entity_type, entity_id, new_values, description)
        VALUES ($1, $2, $3, 'seed_scenario', 'company', $3, '{"source":"seed_scenarios"}'::jsonb, '[dev-seed] Scenario dataset initialized')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(det_id("audit:init"))
    .bind(super_admin_id)
    .bind(c_kl)
    .execute(&pool)
    .await?;

    // 21. Shifts, Hospitality Tenant, Anti-Buddy-Punching Devices, Merit/Archive, Payroll Launch, Code Setup & Pay Components
    let hotel = seed_shifts_and_attendance(
        &pool,
        &pw_hash,
        super_admin_id,
        kl_payroll_admin_id,
        kl_finance_id,
        kl_exec_id,
        c_kl,
        c_jb,
        c_sg,
        kl_admin_id,
        emp_std,
        kl_employee_user_id,
        qr_kiosk_live,
        None,
    )
    .await?;

    seed_merit_and_archive(&pool, &pw_hash, c_kl, pg_kl_exec, kl_admin_id, &hotel).await?;

    seed_payroll_launch_and_sod(
        &pool,
        c_kl,
        c_jb,
        pg_kl_exec,
        kl_admin_id,
        kl_payroll_admin_id,
        kl_hr_manager_id,
        kl_finance_id,
        emp_std,
        emp_married_zakat,
        emp_high,
        emp_jb_shift1,
        &hotel,
    )
    .await?;

    seed_code_setup_and_pay_components(&pool, super_admin_id, c_kl, c_jb, c_sg, &hotel, emp_std)
        .await?;

    seed_wave4_and_wave5(
        &pool,
        c_kl,
        kl_admin_id,
        kl_manager_id,
        kl_hr_manager_id,
        kl_employee_user_id,
        emp_std,
        emp_married_zakat,
        kl_cin,
        &hotel,
    )
    .await?;

    // Optional --scale=perf bulk dataset
    if opts.scale == Scale::Perf {
        seed_perf_scale(&pool, c_kl, pg_kl_exec, kl_lt_annual, kl_employee_user_id).await?;
    }

    let covered_tables = verify_all_public_tables_seeded(&pool).await?;

    println!();
    println!("=== Scenario Seeder Complete ===");
    println!("Password (all dev accounts): {SEED_PASSWORD_PLAIN}");
    println!("Companies:");
    println!(
        "  1. Aurelia Tech Sdn Bhd (KL, Asia/Kuala_Lumpur, geofence=enforce, network=enforce) [{c_kl}]"
    );
    println!("  2. Selatan Manufacturing Sdn Bhd (JB Sun-Thu, overnight shift) [{c_jb}]");
    println!("  3. Merlion Digital Pte Ltd (SG, Asia/Singapore) [{c_sg}]");
    println!(
        "  4. Salim Inn Hospitality Sdn Bhd (7-day ops, merit/demerit, ES256 device+photo) [{}]",
        hotel.company_id
    );
    println!("Key Logins:");
    println!(
        "  super_admin   : superadmin@payrollmy.test (all 4 companies, TOTP active + passkey)"
    );
    println!("  admin         : admin@aureliatech.test (KL)");
    println!("  payroll_admin : payroll@aureliatech.test (all 4 companies)");
    println!("  hr_manager    : hr@aureliatech.test (KL)");
    println!("  finance       : finance@aureliatech.test (all 4 companies, TOTP locked)");
    println!("  exec          : exec@aureliatech.test (all 4 companies, read-only)");
    println!("  manager       : manager@aureliatech.test (Farid + additive approver group)");
    println!("  force-pwd-chg : newbie@aureliatech.test (must_change_password=true)");
    println!(
        "  employee      : employee@aureliatech.test (Aisyah, unconfirmed TOTP + Google OAuth2)"
    );
    println!(
        "  hotel logins  : admin@saliminn-demo.test | manager@saliminn-demo.test | hana@saliminn-demo.test | budi@saliminn-demo.test"
    );
    println!("  hotel kiosk   : secret=ksk-hotel-dev-seed-003 (PIN: 2468, split shifts enabled)");
    println!("  JB/SG admins  : admin@selatanmfg.test | admin@merliondigital.test");
    println!(
        "Scale mode      : {} ({covered_tables}/{covered_tables} public tables populated)",
        if opts.scale == Scale::Perf {
            "perf"
        } else {
            "standard"
        }
    );

    // Confirm reference to jb_employee_user_id not unused if optimized away later
    let _ = jb_employee_user_id;

    Ok(())
}

async fn verify_all_public_tables_seeded(
    pool: &PgPool,
) -> Result<usize, Box<dyn std::error::Error>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT tablename FROM pg_tables WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations' ORDER BY tablename",
    )
    .fetch_all(pool)
    .await?;

    let mut empty_tables = Vec::new();
    for table in &tables {
        let query_str = format!("SELECT COUNT(*) FROM public.\"{table}\"");
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(query_str))
            .fetch_one(pool)
            .await?;
        if count <= 0 {
            empty_tables.push(table.clone());
        }
    }

    if !empty_tables.is_empty() {
        return Err(format!(
            "Seed coverage check failed — {} of {} public tables have 0 rows: {}",
            empty_tables.len(),
            tables.len(),
            empty_tables.join(", ")
        )
        .into());
    }

    Ok(tables.len())
}
