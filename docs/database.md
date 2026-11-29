# Database baseline, schema, and PostgreSQL policy

## Version policy

| Environment                   | Version              | Policy                                                  |
| ----------------------------- | -------------------- | ------------------------------------------------------- |
| Docker Compose                | PostgreSQL 19 Beta 2 | Pinned by `postgres:19beta2-alpine` image tag           |
| GitHub Actions database tests | PostgreSQL 19 Beta 2 | Pinned by `postgres:19beta2-alpine` service image       |
| Production (AIC VPS)          | PostgreSQL 19 Beta 2 | Pinned `postgres:19beta2` container in production stack |

There is no Terraform or managed-database module in this repository (AWS infrastructure was retired and removed in September 2026). The PostgreSQL 18 allowance in `0001_schema.sql` remains documented only for an optional managed-Postgres exception (such as AWS RDS 18.4) that does not yet offer production PostgreSQL 19.

PostgreSQL 19 Beta 2 is a pre-release build: upstream advises against unattended beta upgrades because catalog formats can change prior to 19.0 GA. Any major-version move requires `pg_upgrade`, logical replication, or `pg_dump`/`pg_restore`; a data volume created by an older major version cannot be mounted directly by PostgreSQL 19.

## Clean baseline and forward migration chain

`backend/migrations/` contains:

1. `0001_schema.sql` — canonical fresh schema baseline generated from PostgreSQL 19 Beta 2 (`uuidv7()`, `pg_trgm`, `btree_gist`, tenant composite FKs, immutable `company_id` triggers, statutory/payroll constraints, and opening-balance/anti-buddy-punching tables).
2. `0002_seed.sql` — idempotent system/reference defaults (`platform_settings`) and explicitly unverified academic statutory fixtures (`legacy-prototype-*-2024`). Contains **no** demo company, personal data, known password, or privileged account.
3. **Immutable forward migrations (`1043_*.sql` onward)** — versions 3, 4, and 1000–1042 belong to the retired chain, including any restored dump, so a new file must use a version above 1042. `0003_*.sql` would collide with retired version 3 and would not create its tables.

All migrations are embedded via `sqlx::migrate!("./migrations")` and recorded in `public._sqlx_migrations`. `core::db::run_migrations` rejects divergent mid-chain gaps while warning without aborting on strictly newer ahead-of-binary versions during rollback. Once deployed, every migration file is **strictly immutable** (enforced in CI by `backend-migrations`; returning to two files requires an explicit, tested rebaseline with `[migration-override]`).

For local development after a schema reset or clean rebuild, run `bun run db:reset` (`./scripts/reset-local-db.sh`) to drop/recreate the local database and apply `0001_schema.sql` + `0002_seed.sql`.

## Core domain tables and invariants

### Payroll and statutory tables

- `payroll_runs` — period, group, `tax_year`, `(contribution_year, contribution_month)`, `calculation_mode` (`engine` / `external_verified`), `external_source_*` provenance, totals (`total_lindung_24h_employee`, `total_cp38`), lifecycle timestamps, `submitted_by`, `cancelled_by`/`cancelled_at`/`cancel_reason` with consistency checks, `calculation_snapshot`, and partial unique index `payroll_runs_one_active_period` (`status <> 'cancelled'`).
- `payroll_items` — per-employee committed figures including `taxable_gross`, `lindung_24h_employee`, `cp38_amount`, bounds checks (`1021`), and frozen `ytd_*` totals.
- `payroll_item_details` — explainable earning/deduction/statutory line items behind each payslip.
- `payroll_entries` — staged manual, OT, or unpaid-leave entries (`overtime_application_id`, `leave_request_id`, `is_processed`), reverted on run deletion, cancellation, or reversal.
- `payroll_opening_balance_batches`, `employee_opening_balances`, `employee_tp1_claims`, `employee_cp38_directives` — Jan–Nov YTD migration with 12-field control totals, four-eyes reconciliation, immutable `raw_source_json` evidence, TP1 relief claims, and CP38 arrears directives.
- `payroll_groups`, `employee_allowances`, and `salary_history` (`change_type` vocabulary + `notes` + `approved_by`/`approved_at`).
- `background_jobs` — tracks async `payroll_run` and `employee_import` jobs with a partial unique index preventing concurrent runs for `(company_id, payroll_group_id, period_year, period_month)`.
- `statutory_rule_sets` + `epf_rates` (`A`–`F`), `socso_rates`, `eis_rates`, `lindung_24h_rates`, `pcb_brackets`, `pcb_reliefs`, and `tp3_records`.

### Statutory data safety gate

`statutory_rule_sets` records a stable dataset key, domain, effective interval, status (`prototype` / `verified` / `retired`), source document metadata, SHA-256 digest, and verification timestamp, guarded by an exclusion constraint allowing at most one overlapping `verified` rule set per domain. Lookup queries join through `statutory_rule_sets` and fail closed in production if verified data is missing. Automatic PCB stays disabled (`platform_settings.pcb_calculator_status <> 'enabled'`) until the calculator passes LHDN computerised-MTD conformance. See [legal.md#part-iii-malaysian-statutory-compliance-guide-2026](legal.md#part-iii-malaysian-statutory-compliance-guide-2026) and [payroll.md](payroll.md).

### Notifications, uploads, and tenancy

- `push_subscriptions` & `push_outbox` store browser Web Push keys (`endpoint`, `p256dh`, `auth`), failure tracking, revocation timestamps, and durable delivery retries.
- `uploaded_files` tracks managed `/api/uploads/<name>` ownership per tenant alongside single-component path/scheme checks.
- Critical tenant-owned child tables enforce composite `(parent_id, company_id)` foreign keys and immutable `company_id` triggers; companyless junctions (`payroll_items`, `leave_balances`, `team_members`) enforce same-company constraint triggers.
- UUID primary keys default to native `uuidv7()`; `pg_trgm` GIN expression indexes accelerate employee search; partial indexes exclude terminal/irrelevant rows; multicolumn statistics guide PostgreSQL 19 query planning.

## SQLx offline cache

Compile-time SQLx macros (`query!`, `query_as!`, `query_scalar!`) are verified against `backend/.sqlx/` in CI and Docker builds (`SQLX_OFFLINE=true`). After adding or modifying a macro query against a migrated PostgreSQL 19 database:

```bash
cd backend
DATABASE_URL=postgres://... cargo sqlx prepare
SQLX_OFFLINE=true cargo check --all-targets
```

## Backup, restore, and PostgreSQL 19 operations

- **Nightly & pre-deploy dumps**: `deploy/payroll-backup.sh` writes local custom-format dumps (`pg_dump --format=custom --no-owner --no-acl -U payroll payroll_db`), verifies archive readability with `pg_restore --list`, and retains 14 dumps in `/opt/payroll/backups` (`chmod 0600`). Copy dumps off-host manually before risky maintenance.
- **Encrypted backup & DR drill**: `scripts/verify-backup-restore.sh` (and the CI `backend-dr-drill` job) exercises `pg_dump --format=custom`, `age` encryption, ciphertext rejection, decryption, clean `pg_restore --single-transaction --exit-on-error`, and deterministic SHA-256 fingerprint verification across all migrations (`0001_schema`..latest). See [launch-readiness-dec2026.md](launch-readiness-dec2026.md).
- **Restore / container migration**: `deploy/migrate-database.sh` and `pg_restore` against a clean volume handle controlled restores. Never mount an older PostgreSQL major-version data directory directly under PostgreSQL 19, and keep a verified logical backup before any beta-to-RC/GA upgrade.
- **No seed credentials**: Do not add organization data or credentials to `0002_seed.sql`; create the initial administrator with `cargo run --bin bootstrap_admin`.
