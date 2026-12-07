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

1. `0001_schema.sql` — canonical fresh schema baseline generated from PostgreSQL 19 Beta 2 (`uuidv7()`, `pg_trgm`, `btree_gist`, tenant composite FKs, immutable `company_id` triggers, statutory/payroll constraints, merit/demerit, leaver archive, per-staff shift schedules & templates, `ES256` device binding, security hardening, and opening-balance/anti-buddy-punching tables).
2. `0002_seed.sql` — idempotent system/reference defaults (`platform_settings`) and explicitly unverified academic statutory fixtures (`legacy-prototype-*-2024`). Contains **no** demo company, personal data, known password, or privileged account.
3. **Immutable forward migrations (above `1052`, starting at `1053_*.sql`)** — versions 3, 4, and 1000–1052 (`LEGACY_SQUASH_TIP = 1052`) belong to the retired squashed chain still present in restored dumps and production `_sqlx_migrations`. Forward migrations `1053`–`1064` add unified Code Setup (`1053`), Pay Components (`1054`), EA 1955 leave/roster/kiosk hardening (`1055`), statutory/bank/GL/Form E/CP22 exports (`1056`), Letters v2/Notifications SSE/Audit v2/Backup v1.2 (`1057`), enterprise hierarchy/approvals/swaps/leases (`1058`), query performance & DB invariants (`1059`–`1061`), seasonal/CNY theme columns (`1062`–`1063`), and security/concurrency/invariant constraints (`1064`, including monotonic `background_jobs.lease_epoch`, `INV-09` break/checkout triggers, QR token replay uniqueness with legacy pair dedup, dual `audit_logs.old_target_employee_id`, and Level-2 `escalate_role_snapshot`). `0003_*.sql` would collide with retired version 3 and must never be used.

All migrations are embedded via `sqlx::migrate!("./migrations")` and recorded in `public._sqlx_migrations`. `core::db::run_migrations` rejects divergent mid-chain gaps while warning without aborting on strictly newer ahead-of-binary versions during rollback. Once deployed, every migration file is **strictly immutable** (enforced in CI by `backend-migrations`; returning to two files requires an explicit, tested rebaseline with `[migration-override]`).

For local development after a schema reset or clean rebuild, run `bun run db:reset` (`./scripts/reset-local-db.sh`) to drop/recreate the local database and apply `0001_schema.sql` + `0002_seed.sql`.

## Core domain tables and invariants

### Payroll and statutory tables

- `payroll_runs` — period, group, `tax_year`, `(contribution_year, contribution_month)`, `calculation_mode` (`engine` / `external_verified`), `external_source_*` provenance, totals (`total_lindung_24h_employee`, `total_cp38`), lifecycle timestamps, `submitted_by`, `cancelled_by`/`cancelled_at`/`cancel_reason` with consistency checks, `calculation_snapshot`, and partial unique index `payroll_runs_one_active_period` (`status <> 'cancelled'`).
- `payroll_items` — per-employee committed figures including `taxable_gross`, `lindung_24h_employee`, `cp38_amount`, bounds checks (`1021`), and frozen `ytd_*` totals.
- `payroll_item_details` — explainable earning/deduction/statutory line items behind each payslip (with same-company optional `pay_component_id` FK and snapshot flags, `1054`).
- `payroll_entries` — staged manual, OT, or unpaid-leave entries (`overtime_application_id`, `leave_request_id`, `pay_component_id`, `is_processed`), reverted on run deletion, cancellation, or reversal.
- `payroll_opening_balance_batches`, `employee_opening_balances` (incl. `staged_side_effects` jsonb staging TP3/CP38/leave writes until reconciliation, `1052`), `employee_tp1_claims`, `employee_cp38_directives` — Jan–Nov YTD migration with 12-field control totals, four-eyes reconciliation, immutable `raw_source_json` evidence, TP1 relief claims, and CP38 arrears directives.
- `payroll_groups`, `pay_components` (per-company earning/deduction catalog governing EPF/SOCSO/EIS/PCB/HRDF eligibility, annual tax-exempt caps, `proration_mode`, EA boxes, and GL codes, seeded via `provision_company_defaults`, `1054`), `employee_allowances` (with optional `pay_component_id`), and `salary_history` (`change_type` vocabulary + `notes` + `approved_by`/`approved_at`), alongside `companies_unpaid_leave_divisor_chk` (`1..=31`) and non-negative financial amount CHECK constraints (`1052`).
- `background_jobs` — tracks async `payroll_run` and `employee_import` jobs with partial unique indexes preventing concurrent runs for `(company_id, payroll_group_id, period_year, period_month)` and concurrent active `employee_import` jobs per `(company_id, session_id)` (`status = 'pending'`, fixed in `1053` from `1052`'s `'queued'`).
- `statutory_rule_sets` + `epf_rates` (`A`–`F`), `socso_rates`, `eis_rates`, `lindung_24h_rates`, `pcb_brackets`, `pcb_reliefs`, and `tp3_records`.

### Statutory data safety gate

`statutory_rule_sets` records a stable dataset key, domain, effective interval, status (`prototype` / `verified` / `retired`), source document metadata, SHA-256 digest, and verification timestamp, guarded by an exclusion constraint allowing at most one overlapping `verified` rule set per domain. Lookup queries join through `statutory_rule_sets` and fail closed in production if verified data is missing. Automatic PCB stays disabled (`platform_settings.pcb_calculator_status <> 'enabled'`) until the calculator passes LHDN computerised-MTD conformance. See [legal.md#part-iii-malaysian-statutory-compliance-guide-2026](legal.md#part-iii-malaysian-statutory-compliance-guide-2026) and [payroll.md](payroll.md).

### Merit and people-archive tables

- `merit_items` — company-scoped catalog rows with `department`, `polarity` (`merit` / `demerit`), `score_mode` (`fixed` / `per_minute`), `points`, optional `guidance`, and `template_key`. The `merit_items_points_check` constraint allows fixed merits `+1…+50`, fixed demerits `−1…−50`, and per-minute demerits `−1…−60`; `merit_items_company_template_key` keeps one row per template key and `enforce_immutable_company_id` locks tenancy.
- `merit_entries` — per-employee marks with `occurred_on`, `quantity` (`1…1440`), an immutable `points_applied` snapshot, optional `note`, and `recorded_by`. `enforce_merit_entry_same_company` rejects an employee or item from another company and rejects inactive items; `(company_id, employee_id, occurred_on)` and `(company_id, occurred_on)` indexes support monthly scoring.
- `employees.archived_at` / `users.archived_at` — leaver archive markers (`1044`). Unlike `deleted_at`, they preserve payroll, payslip, and statutory history. Archived users fail login lookups (`archived_at IS NULL`) until restored, and restoring an employee leaves both the employee and login inactive until a super admin reactivates them.

### Attendance, identity, and collaboration tables

- `attendance_records`, `attendance_qr_tokens`, `attendance_qr_token_claims`, `attendance_kiosk_credentials`, `attendance_personal_qr_tokens`, `attendance_device_challenges` — attendance history plus multi-use TTL tokens, 30 s per-employee decode-time QR claims (`1045`), kiosk scoping, and session/cookie-bound anti-buddy-punching challenges (`session_id`, `cookie_device_id`, `1052`; `used` on a QR token means administratively revoked).
- `employee_attendance_devices`, `attendance_network_observations`, `attendance_network_dismissals`, `company_networks`, `company_locations` — WebCrypto ECDSA P-256 device binding (`key_algorithm = 'ES256'`, `1051`, plus durable `employees.attendance_device_enrolled_once`, `1052`), server-observed network learning/approval, and geofence locations.
- `company_work_schedules`, `shift_templates` (fixed & flexible `is_open`), `employee_work_schedules`, `employee_shift_off_days`, `employee_dated_shifts`, `effective_employee_shift(uuid, date)`, `working_day_config`, `holidays` — company-timezone schedules, reusable shift templates, versioned weekly patterns, one-date off days, dated roster overrides resolved by `effective_employee_shift`, working-day rules, and public holidays.
- `leave_types`, `leave_balances`, `leave_requests`, `claims`, `overtime_applications` — self-service requests and maker-checker approval state (with strict `/api/uploads/` URL scheme checks on `claims` and `leave_requests`).
- `teams`, `team_members`, `documents`, `document_categories`, `email_templates`, `email_logs` — collaboration, documents (`/api/uploads/` or `https://` URL checks), and transactional email.
- `users`, `user_companies`, `user_groups`, `user_group_members`, `user_group_permissions`, `user_sessions`, `refresh_tokens`, `mfa_challenges`, `passkey_credentials` (globally unique `credential_id`, `1052`), `user_totp`, `user_totp_backup_codes`, `oauth2_accounts`, `oauth2_states` — identity, tenancy, sessions, MFA, and OAuth2 state.
- `audit_logs`, `platform_settings`, `background_jobs`, `bulk_import_sessions`, `uploaded_files` — audit, platform policy, async jobs, import sessions, and managed uploads (`NOT NULL` security booleans and `companies.logo_url` scheme checks enforced in `1052`).
- `code_groups` & `code_items` (`1053`) — unified reference-code dictionary (`system`, `company`, and `hybrid` scopes via `code_items_scope_check`, immutable `company_id` trigger, JSONB i18n/metadata including `MY_BANK` BIC/IBG codes, and per-tenant defaults in `provision_company_defaults`).

### Notifications, uploads, and tenancy

- `push_subscriptions` & `push_outbox` store browser Web Push keys (`endpoint`, `p256dh`, `auth`), failure tracking, revocation timestamps, relative-URL CHECK constraints (`push_outbox_url_relative_chk`), and durable delivery retries; `cleanup_user_company_dependents` marks pending `push_outbox` rows `gone` when a user loses company membership (`1052`).
- `uploaded_files` tracks managed `/api/uploads/<name>` ownership per tenant alongside single-component path/scheme checks.
- Critical tenant-owned child tables enforce composite `(parent_id, company_id)` foreign keys and `enforce_immutable_company_id` triggers (extended across 15+ operational, merit, payroll, attendance, schedule, and push tables in `1052`); companyless junctions (`payroll_items`, `leave_balances`, `team_members`) enforce same-company constraint triggers, and database functions pin explicit `search_path` settings (`1052`).
- UUID primary keys default to native `uuidv7()`; `pg_trgm` GIN expression indexes accelerate employee search; partial indexes exclude terminal/irrelevant rows; multicolumn statistics guide PostgreSQL 19 query planning.

## SQLx offline cache

Compile-time SQLx macros (`query!`, `query_as!`, `query_scalar!`) are verified against `backend/.sqlx/` in CI and Docker builds (`SQLX_OFFLINE=true`). After adding or modifying a macro query against a migrated PostgreSQL 19 database:

```bash
cd backend
DATABASE_URL=postgres://... cargo sqlx prepare
SQLX_OFFLINE=true cargo check --all-targets
```

## Backup, restore, and PostgreSQL 19 operations

- **Nightly & pre-deploy dumps**: `deploy/payroll-backup.sh` writes local custom-format dumps (`pg_dump --format=custom --no-owner --no-acl -U payroll payroll_db`), optionally encrypts them with `age` when `BACKUP_AGE_RECIPIENT` is configured, verifies archive readability with `pg_restore --list`, and retains 14 dumps in `/opt/payroll/backups` (`chmod 0600`). [ops/host/](../ops/host/README.md) (`host-ops-offsite` and `host-ops-restore-drill`) syncs encrypted off-host copies (`rclone crypt`) and runs monthly container restore drills. Copy dumps off-host manually before risky maintenance.
- **Encrypted backup & DR drill**: `scripts/verify-backup-restore.sh` (and the CI `backend-dr-drill` job) exercises `pg_dump --format=custom`, `age` encryption, ciphertext rejection, decryption, clean `pg_restore --single-transaction --exit-on-error`, and deterministic SHA-256 fingerprint verification across all migrations (`0001_schema`..latest). See [launch-readiness-dec2026.md](launch-readiness-dec2026.md).
- **Restore / container migration**: `deploy/migrate-database.sh` and `pg_restore` against a clean volume handle controlled restores. Never mount an older PostgreSQL major-version data directory directly under PostgreSQL 19, and keep a verified logical backup before any beta-to-RC/GA upgrade.
- **No seed credentials**: Do not add organization data or credentials to `0002_seed.sql`; create the initial administrator with `cargo run --bin bootstrap_admin`.
