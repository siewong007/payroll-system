#!/usr/bin/env bash
set -euo pipefail

# Automated PostgreSQL 19 Beta 2 + age encrypted backup and clean pg_restore DR drill.
# Exercises the full migration chain (0001_schema..latest), seeds realistic Dec 2026
# statutory/opening-balance/payroll data, dumps via `pg_dump --format=custom --no-owner --no-acl`,
# verifies TOC, encrypts with an ephemeral `age` keypair, proves raw ciphertext cannot be
# read by pg_restore, decrypts, restores into an empty target DB, and asserts identical
# `_sqlx_migrations` count, deterministic SHA-256 row/value fingerprint, and surviving
# launch schema constraints.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [[ -f "$REPO_ROOT/.env" ]]; then
  set -a
  # shellcheck source=/dev/null
  source "$REPO_ROOT/.env"
  set +a
fi

PG_CONTAINER="${PG_CONTAINER:-payroll-system-db-1}"
PG_HOST="${PG_HOST:-127.0.0.1}"
PG_PORT="${PG_PORT:-${POSTGRES_PORT:-5434}}"
PG_USER="${PG_USER:-${POSTGRES_USER:-payroll}}"
PG_PASSWORD="${PG_PASSWORD:-${POSTGRES_PASSWORD:-payroll_secret_change_me}}"

if [[ ! "$PG_USER" =~ ^[A-Za-z0-9_]+$ ]]; then
  echo "ERROR: invalid PG_USER identifier" >&2
  exit 1
fi

for tool in age age-keygen; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "ERROR: required tool '$tool' not found in PATH" >&2
    exit 1
  fi
done
if ! command -v sqlx >/dev/null 2>&1 && ! command -v cargo >/dev/null 2>&1; then
  echo "ERROR: required tool 'sqlx' or 'cargo' not found in PATH" >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  sha256_stdin() { sha256sum | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
  sha256_stdin() { shasum -a 256 | awk '{print $1}'; }
else
  echo "ERROR: required tool 'sha256sum' or 'shasum' not found in PATH" >&2
  exit 1
fi

run_pg() {
  if [[ -n "$PG_CONTAINER" ]]; then
    PGPASSWORD="$PG_PASSWORD" docker exec -i -e PGPASSWORD "$PG_CONTAINER" "$@"
  else
    PGPASSWORD="$PG_PASSWORD" "$@" -h "$PG_HOST" -p "$PG_PORT"
  fi
}

if [[ -n "$PG_CONTAINER" ]]; then
  if ! docker exec "$PG_CONTAINER" pg_isready -h 127.0.0.1 -U "$PG_USER" >/dev/null 2>&1; then
    echo "ERROR: PostgreSQL container '$PG_CONTAINER' is not running or not ready" >&2
    exit 1
  fi
else
  if ! pg_isready -h "$PG_HOST" -p "$PG_PORT" -U "$PG_USER" >/dev/null 2>&1; then
    echo "ERROR: PostgreSQL at ${PG_HOST}:${PG_PORT} is not ready" >&2
    exit 1
  fi
fi

SUFFIX="$$_$(date +%s)"
SRC_DB="payroll_dr_src_${SUFFIX}"
DST_DB="payroll_dr_dst_${SUFFIX}"
TMP_DIR="$(mktemp -d)"

cleanup() {
  set +e
  if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
    rm -rf "$TMP_DIR"
  fi
  run_pg psql -U "$PG_USER" -d postgres -v ON_ERROR_STOP=0 >/dev/null 2>&1 <<SQL
DROP DATABASE IF EXISTS "$SRC_DB" WITH (FORCE);
DROP DATABASE IF EXISTS "$DST_DB" WITH (FORCE);
SQL
}
trap cleanup EXIT

echo "[1/7] Creating ephemeral source ($SRC_DB) and target ($DST_DB) databases..."
run_pg psql -U "$PG_USER" -d postgres -v ON_ERROR_STOP=1 <<SQL
CREATE DATABASE "$SRC_DB" OWNER "$PG_USER";
CREATE DATABASE "$DST_DB" OWNER "$PG_USER";
SQL

echo "[2/7] Applying full migration chain to $SRC_DB..."
SRC_URL="postgres://${PG_USER}:${PG_PASSWORD}@${PG_HOST}:${PG_PORT}/${SRC_DB}"
if command -v sqlx >/dev/null 2>&1; then
  (cd "$REPO_ROOT/backend" && DATABASE_URL="$SRC_URL" sqlx migrate run)
else
  (cd "$REPO_ROOT/backend" && DATABASE_URL="$SRC_URL" cargo sqlx migrate run)
fi

EXPECTED_MIGRATIONS="$(find "$REPO_ROOT/backend/migrations" -maxdepth 1 -name '*.sql' | wc -l | tr -d ' ')"

echo "[3/7] Seeding realistic December 2026 statutory, opening-balance, and payroll records..."
run_pg psql -U "$PG_USER" -d "$SRC_DB" -v ON_ERROR_STOP=1 <<'SQL'
BEGIN;

INSERT INTO companies (id, name, registration_number, tax_number, epf_number, socso_code, eis_code, timezone)
VALUES (
    '019b0000-0000-7000-8000-000000000001',
    'DR Verification Sdn Bhd',
    '202601000999',
    'E 99887766-00',
    '12345678',
    'A1234567B',
    'E1234567C',
    'Asia/Kuala_Lumpur'
);

INSERT INTO payroll_groups (id, company_id, name, description, cutoff_day, payment_day, is_active)
VALUES (
    '019b0000-0000-7000-8000-000000000010',
    '019b0000-0000-7000-8000-000000000001',
    'Monthly HQ',
    'DR drill monthly group',
    25,
    28,
    TRUE
);

INSERT INTO users (id, email, password_hash, full_name, company_id, roles, is_active)
VALUES
    ('019b0000-0000-7000-8000-000000000020', 'importer-dr@example.test', '$2b$12$drplaceholderhash', 'DR Importer', '019b0000-0000-7000-8000-000000000001', ARRAY['payroll_admin']::varchar[], TRUE),
    ('019b0000-0000-7000-8000-000000000021', 'reviewer-dr@example.test', '$2b$12$drplaceholderhash', 'DR Reviewer', '019b0000-0000-7000-8000-000000000001', ARRAY['finance']::varchar[], TRUE);

INSERT INTO employees (
    id, company_id, employee_number, full_name, residency_status, employment_type,
    date_joined, basic_salary, lindung_24h_opted_out, payroll_group_id, is_active
)
VALUES
    (
        '019b0000-0000-7000-8000-000000000030',
        '019b0000-0000-7000-8000-000000000001',
        'EMP-DR-001',
        'Amina Binti Ahmad',
        'citizen',
        'permanent',
        '2025-01-01',
        500000,
        FALSE,
        '019b0000-0000-7000-8000-000000000010',
        TRUE
    ),
    (
        '019b0000-0000-7000-8000-000000000031',
        '019b0000-0000-7000-8000-000000000001',
        'EMP-DR-002',
        'Budi Santoso',
        'foreigner',
        'permanent',
        '2026-03-01',
        320000,
        FALSE,
        '019b0000-0000-7000-8000-000000000010',
        TRUE
    );

INSERT INTO statutory_rule_sets (
    id, dataset_key, rule_code, effective_from, effective_to, status,
    source_url, source_version, source_sha256, verification_notes, verified_at
) VALUES
    (
        '019b0000-0000-7000-8000-000000000040',
        'dr-lindung-2026',
        'lindung_24h',
        '2026-06-01',
        '2026-12-31',
        'verified',
        'https://www.perkeso.gov.my/dr-test',
        'SKBBK-2026.1',
        repeat('a', 64),
        'DR verification fixture',
        NOW()
    );

INSERT INTO lindung_24h_rates (id, rule_set_id, wage_from, wage_to, employee_contribution, effective_from, effective_to)
VALUES
    ('019b0000-0000-7000-8000-000000000041', '019b0000-0000-7000-8000-000000000040', 0, 9999999, 250, '2026-06-01', '2026-12-31');

INSERT INTO payroll_opening_balance_batches (
    id, company_id, tax_year, as_of_month, source_system, source_filename, source_sha256,
    status, employee_count, control_total_gross, control_total_taxable_gross, control_total_pcb,
    control_total_epf_employee, control_total_epf_employer, control_total_socso_employee,
    control_total_socso_employer, control_total_eis_employee, control_total_eis_employer,
    control_total_lindung_24h_employee, control_total_cp38, control_total_zakat,
    imported_by, reconciled_by, reconciled_at, reconciliation_notes
) VALUES (
    '019b0000-0000-7000-8000-000000000050',
    '019b0000-0000-7000-8000-000000000001',
    2026,
    11,
    'Legacy Payroll System',
    'ytd_jan_nov_2026.json',
    repeat('b', 64),
    'reconciled',
    1,
    5500000,
    5500000,
    165000,
    605000,
    660000,
    21725,
    75900,
    8690,
    8690,
    1500,
    0,
    0,
    '019b0000-0000-7000-8000-000000000020',
    '019b0000-0000-7000-8000-000000000021',
    NOW(),
    'Reconciled in DR drill'
);

INSERT INTO employee_opening_balances (
    id, batch_id, company_id, employee_id, tax_year, as_of_month, months_worked,
    basic_ytd, gross_ytd, taxable_gross_ytd, epf_employee_ytd, epf_employer_ytd,
    socso_employee_ytd, socso_employer_ytd, eis_employee_ytd, eis_employer_ytd,
    lindung_24h_employee_ytd, pcb_ytd, cp38_ytd, zakat_ytd, net_ytd, tp1_relief_ytd,
    raw_source_json
) VALUES (
    '019b0000-0000-7000-8000-000000000051',
    '019b0000-0000-7000-8000-000000000050',
    '019b0000-0000-7000-8000-000000000001',
    '019b0000-0000-7000-8000-000000000030',
    2026,
    11,
    11,
    5500000,
    5500000,
    5500000,
    605000,
    660000,
    21725,
    75900,
    8690,
    8690,
    1500,
    165000,
    0,
    0,
    4698085,
    120000,
    '{"source":"dr-fixture","employee_number":"EMP-DR-001"}'::jsonb
);

INSERT INTO employee_tp1_claims (id, company_id, employee_id, tax_year, claim_month, relief_code, amount_sen, description, created_by)
VALUES (
    '019b0000-0000-7000-8000-000000000052',
    '019b0000-0000-7000-8000-000000000001',
    '019b0000-0000-7000-8000-000000000030',
    2026,
    12,
    'lifestyle',
    100000,
    'TP1 Dec claim',
    '019b0000-0000-7000-8000-000000000020'
);

INSERT INTO employee_cp38_directives (
    id, company_id, employee_id, tax_year, directive_reference, monthly_amount,
    start_month, end_month, is_active, created_by
) VALUES (
    '019b0000-0000-7000-8000-000000000053',
    '019b0000-0000-7000-8000-000000000001',
    '019b0000-0000-7000-8000-000000000030',
    2026,
    'LHDN-CP38-2026-999',
    20000,
    12,
    12,
    TRUE,
    '019b0000-0000-7000-8000-000000000020'
);

INSERT INTO payroll_runs (
    id, company_id, payroll_group_id, period_year, period_month,
    tax_year, contribution_year, contribution_month,
    period_start, period_end, pay_date, status,
    total_gross, total_net, total_employer_cost,
    total_epf_employee, total_epf_employer, total_socso_employee, total_socso_employer,
    total_eis_employee, total_eis_employer, total_lindung_24h_employee, total_pcb, total_cp38, total_zakat,
    employee_count, version, calculation_mode,
    external_source_system, external_source_sha256, external_review_notes,
    processed_by, approved_by
) VALUES (
    '019b0000-0000-7000-8000-000000000060',
    '019b0000-0000-7000-8000-000000000001',
    '019b0000-0000-7000-8000-000000000010',
    2026,
    12,
    2026,
    2026,
    12,
    '2026-12-01',
    '2026-12-31',
    '2026-12-28',
    'approved',
    500000,
    407260,
    567690,
    55000,
    60000,
    1975,
    6900,
    790,
    790,
    250,
    15000,
    20000,
    0,
    1,
    1,
    'external_verified',
    'LHDN e-PCB Verified Export',
    repeat('c', 64),
    'Reviewed by finance',
    '019b0000-0000-7000-8000-000000000020',
    '019b0000-0000-7000-8000-000000000021'
);

INSERT INTO payroll_items (
    id, payroll_run_id, employee_id, basic_salary, gross_salary, taxable_gross,
    epf_employee, epf_employer, socso_employee, socso_employer, eis_employee, eis_employer,
    lindung_24h_employee, pcb_amount, cp38_amount, total_deductions, net_salary, employer_cost,
    ytd_gross, ytd_epf_employee, ytd_pcb, ytd_socso_employee, ytd_eis_employee,
    ytd_lindung_24h_employee, ytd_cp38, ytd_net
) VALUES (
    '019b0000-0000-7000-8000-000000000061',
    '019b0000-0000-7000-8000-000000000060',
    '019b0000-0000-7000-8000-000000000030',
    500000,
    500000,
    500000,
    55000,
    60000,
    1975,
    6900,
    790,
    790,
    250,
    15000,
    20000,
    93015,
    407260,
    567690,
    6000000,
    660000,
    180000,
    23700,
    9480,
    1750,
    20000,
    5105345
);

INSERT INTO payroll_item_details (payroll_item_id, category, item_type, description, amount, is_taxable, is_statutory)
VALUES
    ('019b0000-0000-7000-8000-000000000061', 'earning', 'basic_salary', 'Basic salary', 500000, TRUE, FALSE),
    ('019b0000-0000-7000-8000-000000000061', 'deduction', 'lindung_24h', 'LINDUNG 24 JAM (SKBBK)', 250, FALSE, TRUE),
    ('019b0000-0000-7000-8000-000000000061', 'deduction', 'cp38', 'CP38 tax arrears deduction', 20000, FALSE, TRUE);

COMMIT;
SQL

fingerprint_db() {
  local db="$1"
  run_pg psql -U "$PG_USER" -d "$db" -At -v ON_ERROR_STOP=1 <<'SQL'
SELECT 'migrations:' || COUNT(*) FROM _sqlx_migrations WHERE success = TRUE
UNION ALL
SELECT 'companies:' || COUNT(*) || ':' || COALESCE(string_agg(id::text || '=' || name, ',' ORDER BY id), '') FROM companies
UNION ALL
SELECT 'employees:' || COUNT(*) || ':' || COALESCE(SUM(basic_salary), 0)::text FROM employees
UNION ALL
SELECT 'statutory_rule_sets:' || COUNT(*) || ':' || COALESCE(SUM((status = 'verified')::int), 0)::text FROM statutory_rule_sets
UNION ALL
SELECT 'lindung_24h_rates:' || COUNT(*) || ':' || COALESCE(SUM(employee_contribution), 0)::text FROM lindung_24h_rates
UNION ALL
SELECT 'opening_batches:' || COUNT(*) || ':' || COALESCE(SUM(control_total_gross + control_total_pcb), 0)::text FROM payroll_opening_balance_batches
UNION ALL
SELECT 'opening_rows:' || COUNT(*) || ':' || COALESCE(SUM(gross_ytd + pcb_ytd + lindung_24h_employee_ytd + cp38_ytd + tp1_relief_ytd), 0)::text FROM employee_opening_balances
UNION ALL
SELECT 'tp1_claims:' || COUNT(*) || ':' || COALESCE(SUM(amount_sen), 0)::text FROM employee_tp1_claims
UNION ALL
SELECT 'cp38_directives:' || COUNT(*) || ':' || COALESCE(SUM(monthly_amount), 0)::text FROM employee_cp38_directives
UNION ALL
SELECT 'payroll_runs:' || COUNT(*) || ':' || COALESCE(SUM(total_gross + total_net + total_lindung_24h_employee + total_cp38), 0)::text FROM payroll_runs
UNION ALL
SELECT 'payroll_items:' || COUNT(*) || ':' || COALESCE(SUM(net_salary + lindung_24h_employee + cp38_amount + ytd_lindung_24h_employee + ytd_cp38), 0)::text FROM payroll_items
UNION ALL
SELECT 'payroll_item_details:' || COUNT(*) || ':' || COALESCE(SUM(amount), 0)::text FROM payroll_item_details
ORDER BY 1;
SQL
}

SRC_REPORT="$(fingerprint_db "$SRC_DB")"
SRC_SHA="$(printf '%s\n' "$SRC_REPORT" | sha256_stdin)"
SRC_MIGRATIONS="$(echo "$SRC_REPORT" | awk -F: '/^migrations:/ {print $2}')"

if [[ "$SRC_MIGRATIONS" != "$EXPECTED_MIGRATIONS" ]]; then
  echo "ERROR: expected $EXPECTED_MIGRATIONS applied migrations in $SRC_DB, got $SRC_MIGRATIONS" >&2
  exit 1
fi

echo "[4/7] Taking custom-format pg_dump and verifying TOC..."
run_pg pg_dump -U "$PG_USER" -d "$SRC_DB" --format=custom --no-owner --no-acl >"$TMP_DIR/dump.pgcustom"
run_pg pg_restore --list <"$TMP_DIR/dump.pgcustom" >"$TMP_DIR/toc.txt"
test -s "$TMP_DIR/toc.txt"

echo "[5/7] Encrypting dump with ephemeral age identity and proving ciphertext opacity..."
age-keygen -o "$TMP_DIR/key.age" 2>"$TMP_DIR/keygen.err"
PUBKEY="$(awk '/^# public key:/ {print $4}' "$TMP_DIR/key.age")"
if [[ -z "$PUBKEY" ]]; then
  cat "$TMP_DIR/keygen.err" >&2
  echo "ERROR: failed to extract age public key" >&2
  exit 1
fi
age -r "$PUBKEY" -o "$TMP_DIR/dump.pgcustom.age" "$TMP_DIR/dump.pgcustom"

if run_pg pg_restore --list <"$TMP_DIR/dump.pgcustom.age" >/dev/null 2>&1; then
  echo "ERROR: pg_restore unexpectedly accepted encrypted ciphertext without decryption" >&2
  exit 1
fi

echo "[6/7] Decrypting and restoring into clean $DST_DB with --single-transaction --exit-on-error..."
age -d -i "$TMP_DIR/key.age" -o "$TMP_DIR/restored.pgcustom" "$TMP_DIR/dump.pgcustom.age"
run_pg pg_restore \
  -U "$PG_USER" \
  -d "$DST_DB" \
  --no-owner \
  --no-acl \
  --single-transaction \
  --exit-on-error \
  <"$TMP_DIR/restored.pgcustom"

echo "[7/7] Verifying restored migrations, SHA-256 fingerprint, and schema constraints..."
DST_REPORT="$(fingerprint_db "$DST_DB")"
DST_SHA="$(printf '%s\n' "$DST_REPORT" | sha256_stdin)"

if [[ "$SRC_SHA" != "$DST_SHA" ]]; then
  echo "ERROR: restored database fingerprint mismatch!" >&2
  diff -u <(printf '%s\n' "$SRC_REPORT") <(printf '%s\n' "$DST_REPORT") || true
  exit 1
fi

# Prove DB constraints survived pg_restore intact.
if run_pg psql -U "$PG_USER" -d "$DST_DB" -v ON_ERROR_STOP=1 >/dev/null 2>&1 <<'SQL'
INSERT INTO statutory_rule_sets (dataset_key, rule_code, effective_from, effective_to, status)
VALUES ('should-fail-infinite-verified', 'epf', '2027-01-01', NULL, 'verified');
SQL
then
  echo "ERROR: statutory_rule_sets_verified_finite_end_check did not survive pg_restore" >&2
  exit 1
fi

if run_pg psql -U "$PG_USER" -d "$DST_DB" -v ON_ERROR_STOP=1 >/dev/null 2>&1 <<'SQL'
UPDATE employees SET lindung_24h_opted_out = TRUE WHERE id = '019b0000-0000-7000-8000-000000000031';
SQL
then
  echo "ERROR: employees_lindung_24h_foreigner_check did not survive pg_restore" >&2
  exit 1
fi

echo "DR drill PASSED: migrations=$EXPECTED_MIGRATIONS fingerprint_sha256=$DST_SHA (encrypted age -> pg_restore verified)"
