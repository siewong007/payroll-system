use sqlx::PgPool;
use std::env;
use std::sync::atomic::{AtomicU64, Ordering};
use uuid::Uuid;

/// Try to connect to the test database and ensure migrations are applied.
///
/// Returns `None` when `DATABASE_URL` is unset or the pool cannot be built,
/// which lets tests skip cleanly in environments without Postgres (e.g.
/// running `cargo test` on a laptop with no docker-compose running).
///
/// The database must already be migrated — run `sqlx migrate run` (or start
/// the backend once) before `cargo test`.
pub async fn test_pool() -> Option<PgPool> {
    static FIXTURES_INITIALIZED: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

    // Load the repo-root .env so a bare `cargo test` from backend/ works —
    // CONTRIBUTING tells contributors to run exactly that (plan item 32).
    dotenvy::dotenv().ok();

    let Some(url) = env::var("DATABASE_URL").ok().filter(|u| !u.is_empty()) else {
        // No DATABASE_URL at all: the caller decides whether that is fine.
        eprintln!("SKIP: DATABASE_URL not set");
        return None;
    };

    // A configured database that cannot be reached is an environment failure,
    // NOT a skip. Silently reporting `ok` for 130 integration tests is how a
    // broken local setup went unnoticed.
    let pool = match sqlx::postgres::PgPoolOptions::new()
        .max_connections(8)
        .connect(&url)
        .await
    {
        Ok(pool) => pool,
        Err(e) => panic!(
            "DATABASE_URL is set but PostgreSQL is unreachable: {e}. Start docker compose (`docker compose up -d`) or unset DATABASE_URL."
        ),
    };

    // Seed global test-only statutory rule sets once per test binary under an
    // advisory lock so parallel test tasks (and concurrent test processes)
    // never race on `statutory_rule_sets_no_overlap` or row locks.
    FIXTURES_INITIALIZED
        .get_or_init(|| async {
            let mut tx = pool.begin().await.expect("begin test fixture setup tx");
            sqlx::query("SELECT pg_advisory_xact_lock(7492026001)")
                .execute(&mut *tx)
                .await
                .expect("acquire test fixture advisory lock");

            // The repository deliberately ships only immutable, unverified academic
            // statutory fixtures. Test builds attach those rows to distinct test-only
            // verified datasets; production cannot promote a `legacy-prototype-*` key.
            sqlx::query(
                r#"
                UPDATE statutory_rule_sets
                SET status = 'prototype', verified_at = NULL, updated_at = NOW()
                WHERE dataset_key LIKE 'legacy-prototype-%'
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("keep legacy statutory fixtures unverified");

            sqlx::query(
                r#"
                INSERT INTO statutory_rule_sets (
                    dataset_key, rule_code, effective_from, effective_to, status,
                    source_url, source_version, source_sha256,
                    verification_notes, verified_at
                ) VALUES
                    ('test-fixture-epf-2024', 'epf', '2024-01-01', '2024-12-31', 'verified',
                     'https://example.invalid/test-statutory-fixture', 'test-only', repeat('0', 64),
                     'Enabled only by the Rust test harness', NOW()),
                    ('test-fixture-socso-2024', 'socso', '2024-01-01', '2024-12-31', 'verified',
                     'https://example.invalid/test-statutory-fixture', 'test-only', repeat('0', 64),
                     'Enabled only by the Rust test harness', NOW()),
                    ('test-fixture-eis-2024', 'eis', '2024-01-01', '2024-12-31', 'verified',
                     'https://example.invalid/test-statutory-fixture', 'test-only', repeat('0', 64),
                     'Enabled only by the Rust test harness', NOW()),
                    ('test-fixture-pcb-2024', 'pcb', '2024-01-01', '2024-12-31', 'verified',
                     'https://example.invalid/test-statutory-fixture', 'test-only', repeat('0', 64),
                     'Enabled only by the Rust test harness', NOW())
                ON CONFLICT (dataset_key) DO UPDATE SET
                    status = EXCLUDED.status,
                    source_url = EXCLUDED.source_url,
                    source_version = EXCLUDED.source_version,
                    source_sha256 = EXCLUDED.source_sha256,
                    verification_notes = EXCLUDED.verification_notes,
                    verified_at = EXCLUDED.verified_at,
                    updated_at = NOW()
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("create test-only statutory rule sets");

            for (table, filter_col, filter_val, dataset_key) in [
                ("epf_rates", "effective_from", "DATE '2024-01-01'", "test-fixture-epf-2024"),
                ("socso_rates", "effective_from", "DATE '2024-01-01'", "test-fixture-socso-2024"),
                ("eis_rates", "effective_from", "DATE '2024-01-01'", "test-fixture-eis-2024"),
                ("pcb_brackets", "effective_year", "2024", "test-fixture-pcb-2024"),
                ("pcb_reliefs", "effective_year", "2024", "test-fixture-pcb-2024"),
            ] {
                let statement = format!(
                    "UPDATE {table}
                     SET rule_set_id = (SELECT id FROM statutory_rule_sets WHERE dataset_key = $1)
                     WHERE {filter_col} = {filter_val}
                       AND (rule_set_id IS NULL OR rule_set_id IN (
                           SELECT id FROM statutory_rule_sets WHERE dataset_key LIKE 'legacy-prototype-%'
                       ))"
                );
                sqlx::query(sqlx::AssertSqlSafe(statement))
                    .bind(dataset_key)
                    .execute(&mut *tx)
                    .await
                    .expect("attach statutory rows to a test-only rule set");
            }

            // The PCB gate is data-driven now; tests exercise the calculator through
            // the same path production takes, so the setting is enabled here and every
            // test inherits it.
            sqlx::query(
                r#"
                INSERT INTO platform_settings (key, value)
                VALUES ('pcb_calculator_status', 'enabled')
                ON CONFLICT (key) DO UPDATE SET value = 'enabled', updated_at = NOW()
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("enable the PCB calculator for this test run");

            // Keep test runs deterministic on fresh DBs (`0002_seed.sql` seeds
            // `allow_company_override = 'false'`, while parallel attendance tests
            // exercise company-level overrides and expect the platform default
            // to stay `'qr_code'`).
            sqlx::query(
                r#"
                INSERT INTO platform_settings (key, value)
                VALUES
                    ('attendance_method', 'qr_code'),
                    ('allow_company_override', 'true')
                ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = NOW()
                "#,
            )
            .execute(&mut *tx)
            .await
            .expect("configure deterministic attendance platform settings for test run");

            tx.commit().await.expect("commit test fixture setup");
        })
        .await;

    Some(pool)
}

/// Skip the current test if no database is reachable.
///
/// Use as:
/// ```ignore
/// let Some(pool) = skip_if_no_db().await else { return };
/// ```
pub async fn skip_if_no_db() -> Option<PgPool> {
    match test_pool().await {
        Some(p) => Some(p),
        None => {
            eprintln!("SKIP: DATABASE_URL not set or PostgreSQL is unreachable");
            None
        }
    }
}

/// Monotonic per-process counter used to give each seeded row a unique
/// `employee_number` / company name suffix. Tests share a Postgres instance
/// and can run in any order, so suffixes combine a UUID with this counter to
/// avoid UNIQUE collisions without needing `TRUNCATE` between tests.
static SEED_COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_seed_id() -> u64 {
    SEED_COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// A fresh company + employee with sensible defaults for tests that only care
/// about the employee existing (e.g. attendance, payroll_engine). Returns
/// `(company_id, employee_id)`.
///
/// Rows persist across test runs — every call uses fresh UUIDs and a unique
/// `employee_number`, so tests can't collide on the `(company_id, employee_number)`
/// unique index.
pub async fn seed_company_and_employee(pool: &PgPool) -> (Uuid, Uuid) {
    let company_id = seed_company(pool).await;
    let employee_id = seed_employee(pool, company_id, None, 500_000).await;
    (company_id, employee_id)
}

pub async fn seed_company(pool: &PgPool) -> Uuid {
    let seq = next_seed_id();
    let company_id = Uuid::new_v4();
    let company_name = format!("TestCo-{}-{}", seq, &company_id.to_string()[..8]);
    sqlx::query("INSERT INTO companies (id, name) VALUES ($1, $2)")
        .bind(company_id)
        .bind(&company_name)
        .execute(pool)
        .await
        .expect("insert company");
    company_id
}

pub async fn seed_payroll_group(pool: &PgPool, company_id: Uuid) -> Uuid {
    let seq = next_seed_id();
    let group_id = Uuid::new_v4();
    sqlx::query("INSERT INTO payroll_groups (id, company_id, name) VALUES ($1, $2, $3)")
        .bind(group_id)
        .bind(company_id)
        .bind(format!("Test Group {seq}"))
        .execute(pool)
        .await
        .expect("insert payroll_group");
    group_id
}

/// Insert an employee with the given basic salary (in sen). `group_id` is
/// optional — set it when the test will run the payroll engine.
pub async fn seed_employee(
    pool: &PgPool,
    company_id: Uuid,
    group_id: Option<Uuid>,
    basic_salary_sen: i64,
) -> Uuid {
    let seq = next_seed_id();
    let employee_id = Uuid::new_v4();
    let employee_number = format!("E-{}-{}", seq, &employee_id.to_string()[..8]);
    sqlx::query(
        r#"INSERT INTO employees
           (id, company_id, employee_number, full_name, date_joined,
            basic_salary, payroll_group_id, date_of_birth, epf_category)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'A')"#,
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(&employee_number)
    .bind("Test Employee")
    .bind(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap())
    .bind(basic_salary_sen)
    .bind(group_id)
    .bind(chrono::NaiveDate::from_ymd_opt(1990, 1, 1).unwrap())
    .execute(pool)
    .await
    .expect("insert employee");
    employee_id
}

/// Insert a user (used as `processed_by` for payroll runs).
pub async fn seed_user(pool: &PgPool, company_id: Uuid, role: &str) -> Uuid {
    let seq = next_seed_id();
    let user_id = Uuid::new_v4();
    let email = format!("test-{seq}-{}@example.invalid", &user_id.to_string()[..8]);
    sqlx::query(
        r#"INSERT INTO users (id, email, password_hash, full_name, roles, company_id)
           VALUES ($1, $2, 'x', 'Test User', ARRAY[$3]::VARCHAR(50)[], $4)"#,
    )
    .bind(user_id)
    .bind(&email)
    .bind(role)
    .bind(company_id)
    .execute(pool)
    .await
    .expect("insert user");
    sqlx::query(
        r#"INSERT INTO user_companies (user_id, company_id)
           VALUES ($1, $2)
           ON CONFLICT DO NOTHING"#,
    )
    .bind(user_id)
    .bind(company_id)
    .execute(pool)
    .await
    .expect("insert user_company");
    user_id
}
