# AGENTS.md

This file provides unified guidance to AI coding agents and contributors working in this repository.

## Commands

All commands run from the repo root unless noted.

### Local services

```bash
cp .env.example .env        # first time only, from the repo root
docker compose up -d        # Postgres 19 Beta 2 on 127.0.0.1:5434
```

Requires `POSTGRES_PASSWORD`, `JWT_SECRET`, and `TOTP_ENCRYPTION_KEY` (dedicated AES key for stored TOTP secrets; generate with `openssl rand -hex 32`, never reuse `JWT_SECRET`) in the root `.env`.

### Root workspace (monorepo scripts & hooks)

Runtime versions are pinned via `rust-toolchain.toml` (`stable` with `rustfmt` and `clippy`) and `.bun-version` (`1.3.14`), alongside `.editorconfig` and `.prettierrc.json`. Run `bun install` at the repo root to wire Husky + `lint-staged` pre-commit hooks, then run full-repo gates from the root:

```bash
bun run lint                # cargo clippy -- -D warnings, eslint, i18n-scan --ci, and version:check
bun run format              # cargo fmt + prettier across root/docs config & markdown
bun run format:check        # verify formatting without writing
bun run typecheck           # frontend tsc -b --noEmit
bun run test                # backend cargo test + frontend Vitest suite
bun run test:wasm           # native unit tests for backend/crates/* (no DB required)
bun run test:e2e            # isolated full-stack Playwright E2E suite via ./scripts/run-e2e.sh
bun run build:wasm          # compile backend/crates/*-wasm into frontend/src/wasm/generated/
bun run lint:wasm           # cargo clippy on wasm32-unknown-unknown for *-wasm crates
bun run build               # WASM build + backend cargo build + frontend production build
bun run version:check       # verify root, frontend, and backend SemVer parity
bun run version:bump <part> # bump SemVer across all workspace manifests (--release updates CHANGELOG.md)
```

### Backend (Rust / Axum, edition 2024)

```bash
cd backend
cargo run                   # starts API on :8080, auto-runs sqlx migrations
cargo fmt --check           # CI enforces this
cargo clippy -- -D warnings # CI enforces -D warnings
cargo test                  # integration tests require DATABASE_URL + JWT_SECRET
cargo test <name>           # run a single test by substring
```

Migrations live in `backend/migrations/` and are embedded via `sqlx::migrate!` — they run on every `cargo run`. `0001_schema.sql` and `0002_seed.sql` form the clean baseline (consolidating the retired chain `3, 4, 1000–1052`). A restored dump or production DB still holds those retired rows, so forward files must use a version above `1052` (starting from `1053_*.sql`) — never `0003_*.sql`, which collides with retired version 3. Every deployed migration is strictly immutable (enforced by CI); future production changes must add the next numbered migration file, and returning to two files requires an explicit, tested rebaseline (`[migration-override]`). Use `bun run db:reset` (`./scripts/reset-local-db.sh`) to cleanly reset and migrate the local development database.

Data access lives in `backend/src/repositories/` (including `reads/` projections); handlers and services must not embed request-time SQL. Compile-time-checked `sqlx::query!`/`query_as!`/`query_scalar!` macros are verified against the committed `backend/.sqlx/` offline cache, so CI lint and the Docker build need no database (`SQLX_OFFLINE=true`). **After adding or changing a macro query, regenerate the cache** against a migrated DB and commit it:

```bash
DATABASE_URL=postgres://… cargo sqlx prepare   # writes backend/.sqlx/
```

Forgetting this makes the build fail with "no cached data for this query" — that is the guardrail, not a flake.

The canonical target is **PostgreSQL 19 Beta 2**. `0001_schema.sql` uses native `uuidv7()` and permits PostgreSQL 18 only for the documented AWS RDS 18.4 compatibility exception. Use the pinned `postgres:19beta2-alpine` image locally. A data volume created by an earlier major version cannot be opened directly by 19; use `pg_upgrade` or dump/restore for valuable data, or recreate a disposable local volume. See [docs/database.md](docs/database.md).

### Frontend (React 19 + Vite 8 + TS 7)

```bash
cd frontend
bun install
bun run dev                 # Vite on :5173, proxies /api → :8080
bun run build               # tsc -b && vite build (CI runs both)
bun run lint                # eslint (CI enforces)
bun run test                # Vitest suite (CI enforces)
bun run test:e2e            # isolated Playwright suite (expects API proxy or use root test:e2e)
bun run typecheck           # type check (CI enforces)
```

Tailwind CSS v4 is wired via `@tailwindcss/vite`. Path alias `@/*` → `src/*`.

## Architecture

### Request flow

Browser / PWA → Vite dev proxy (or Cloudflare → host Caddy in prod) → Axum at `/api/*` → handler → service → repository → Postgres. All routes are defined in one place: `backend/src/routes/mod.rs`. Everything is nested under `/api`.

### Backend layering (strict, enforced by convention)

- `handlers/` — thin HTTP glue. Extract `AuthUser`, parse JSON, call a service, map to JSON response. Do not put business logic here.
- `services/` — business logic and orchestration (e.g. `payroll_engine`, `pcb_calculator`, `epf_service`, `eis_service`, `socso_service`, `attendance_service`, `merit_service`, `merit_catalog`, `push_service`). Services compose repository calls, own transaction boundaries, map absence to `NotFound`/`Conflict`, take `&PgPool`, and return `AppResult<T>`. No raw SQL in services.
- `models/` — data structs and SQLx read/DTO projections (no SQL). Naming is by domain (`employee.rs`, `payroll.rs`, `attendance.rs`, `notification.rs`, `user_company.rs`, etc.).
- `repositories/` — per-table SQL operations (`employees.rs`, `payroll_runs.rs`, `push_subscriptions.rs`, `push_outbox.rs`, …) plus `reads/` for cross-table joins/aggregations grouped by use-case. Functions are generic over `impl sqlx::Executor<'_, Database = Postgres>` so services can pass `&pool` or compose calls in `&mut tx`. Request-time SQL lives here; see [docs/architecture.md](docs/architecture.md).
- `core/` — cross-cutting: `app_state` (`AppState { pool, config, webauthn, mailer, push }`), `auth` (JWT + `AuthUser` extractor), `permission` (`Permission` enum & role/group matrix), `config` (env loading + `BUILD_REVISION`), `db` (pool + migrate), `cookie`, `turnstile`, `http_client`, `upload_path`, `redact`, `error` (`AppError` → HTTP via `IntoResponse`).

Errors: every fallible path returns `AppResult<T>` (`Result<T, AppError>`). `AppError::Database` wraps `sqlx::Error` via `#[from]`, so use `?` freely. `AppError::Internal` is logged and returned as a generic 500; all other variants surface their message to the client.

Auth & authorization: JWT in `Authorization: Bearer`, refresh token in `httpOnly` cookie (rotated atomically with reuse detection). `AuthUser` is an Axum extractor. Always enforce allow-list capability checks via `auth.require_permission(Permission::...)` (or `auth.can(...)`) rather than role deny-lists (`require_non_employee`). Canonical role strings (`core::permission::ALL_ROLES`, enforced by `users_roles_valid`): `super_admin`, `admin`, `manager`, `payroll_admin`, `hr_manager`, `finance`, `exec`, `employee`.

- `exec` is read-only and holds no payroll/report write permissions; `admin` and `manager` hold no payroll permissions; `manager` also excludes `import_employees` and platform-only permissions but keeps `view_audit_log` (payroll and `bank_*` audit keys are redacted for callers without `view_payroll`), and `user_service::hides_privileged_users` hides `admin`/`super_admin` accounts, and anyone with `archived_at` set, from callers holding neither role.
- Company-scoped `user_groups` combine additively via `filter_group_permissions_for_roles`, blocking platform-only permissions (`manage_company_groups`, `manage_users`, `manage_companies`, `manage_backups`, `manage_platform_settings`) for all groups, blocking payroll permissions for `exec`/`employee`/`manager`/`admin`, and keeping `exec`-only users read-only. Group management uses `Permission::ManageCompanyGroups` (`super_admin`, `admin`, `manager`) with a strict monotonic ceiling so non-`super_admin` callers may only grant or edit groups whose permissions are a subset of their own.
- Multi-company users switch active company via `PUT /api/auth/switch-company`, which re-issues the JWT with a new `company_id`.
- `archived_at` on `employees` and `users` marks a leaver without soft deletion. Only `admin`/`super_admin` can call `POST /api/employees/{id}/archive` or `/unarchive` (and the archive service refuses self-archiving); `manager` and below receive `404` for archived people, login lookups require `archived_at IS NULL`, and the archive transaction revokes linked sessions, refresh tokens, MFA challenges, and push subscriptions. Restoring leaves the person and login inactive until a super admin reactivates them.

Audit trail: covers credential lifecycle (login success at `issue_session`, login failures, logout, password change/reset inside rotation transactions, TOTP enable/disable/reset with 24h per-user `two_factor_grace_until` window under hard 2FA), business mutations, employee archive/restore, and merit catalog/entry changes; supports `super_admin`-gated `company`/`platform`/`all` scopes, search, and `no-store` CSV/JSON export (`/audit-logs/export`). Payroll audit payloads apply strict allowlist redaction and mask foreign `company_id` values. Locked-out 2FA users are recovered via `POST /api/admin/users/{id}/2fa/reset` (`super_admin`, password re-confirmed, self-reset refused, session-revoking, granting a 24h re-enrollment grace period, audited in-transaction), and `POST /api/admin/users/{id}/password-reset-link` (`super_admin`) invalidates prior unused tokens and returns a single-reveal 1-hour reset URL while keeping raw tokens out of audit logs and `Debug` output.

Rate limiting & body bounds: applied per route group in `routes/mod.rs` via `tower_governor` with a 60-second state-pruning task — `ClientIpKeyExtractor` (gated by `TRUST_PROXY_HEADERS` and optional `CLIENT_IP_HEADER`, e.g. `cf-connecting-ip`) on unauthenticated endpoints and `SessionOrIpKeyExtractor` on expensive authenticated routes. Authenticated API routes default to `Cache-Control: no-store, private, no-transform`, and `NoStorePredicate` disables compression on `no-store` responses against BREACH. Explicit `DefaultBodyLimit::max(...)` layers protect `/uploads`, `/admin/backup/import`, `/employees/import/validate`, `/calendar/import-ics-file`, `/employee-shifts/import/publish` (4 MB), and attendance photo check-in/out endpoints (1 MB).

Bot protection: Cloudflare Turnstile (`core::turnstile::verify` / `verify_any_action`) is enforced at the top of `/auth/login`, `/auth/login/code`, `/auth/2fa/verify`, `/auth/forgot-password`, `/auth/reset-password`, `/auth/passkey/check`, `/auth/passkey/discoverable/begin`, and `/auth/oauth2/google/authorize`. Unset `TURNSTILE_SECRET_KEY` skips verification in dev/CI; in production (`RUST_ENV=production` or non-local HTTPS `FRONTEND_URL`) `AppConfig::validate_production_secrets` fails closed on missing or dummy (`1x0000000000000000000000000000000AA`) keys unless `ALLOW_UNCONFIGURED_TURNSTILE=true` is explicitly set, and active verification failures fail closed (`400` missing, `403` rejected, `502` upstream unreachable).

Seven background tasks spawn from `backend/src/workers.rs` alongside the `background_jobs` async executor (`payroll_run`, `employee_import`, and `backup_import` enqueue a row and return `202` for `GET /api/jobs/{id}` to poll, using durable worker leases and `job_service::wait_for_in_flight` draining active tasks on shutdown inside a 20 s worker shutdown timeout; PostgreSQL advisory locks are wrapped in panic-safe RAII `AdvisoryLockGuard` drop guards; `DB_MAX_CONNECTIONS` configures the Postgres pool size, defaulting to `10` clamped to `2..=50`):

1. **Daily PDPA-aligned retention cleanup** (24h, advisory lock `7_492_026_101`) of stale `refresh_tokens` (>30d), unreferenced expired `attendance_qr_tokens` (>7d), aged `attendance_network_observations`, expired network dismissals, `audit_logs` (>2,555d / 7yr per ITA 1967 s.82), `notifications` (90d read / 365d unread), `email_logs` (>180d), `user_sessions` (30d revoked / 90d inactive), expired `bulk_import_sessions`, `password_reset_requests` (>30d), expired `passkey_challenges`, expired `oauth2_states`, expired `mfa_challenges`, finished `background_jobs` (>30d), unreferenced `uploaded_files` (>24h, excluding attendance photos), stale `push_subscriptions` (30d revoked / 180d inactive), old `push_outbox` rows (>30d), expired attendance verification photos (7–90d per company setting), expired `attendance_device_challenges` / `attendance_personal_qr_tokens`, and stale revoked/pending `employee_attendance_devices` (90d/30d).
2. **Daily & hourly catch-up auto-absent task** at `:35` hourly + 12:30 PM MYT (04:30 UTC via `core::schedule::next_daily_run_utc` / `next_hourly_run_utc`, plus startup pass, advisory lock `7_492_026_102`), evaluated per company timezone from the last bookmarked run while skipping approved `leave_requests`, non-working days, rest days, flexible-attendance days, and public holidays, and emitting `auto_absent` notifications.
3. **Transactional email outbox poller** (15s tick, batch 25, `FOR UPDATE SKIP LOCKED`, exponential retry backoff) reusing `AppState.mailer`.
4. **Web Push outbox poller** (5s tick, batch 50, `FOR UPDATE SKIP LOCKED`, retry backoff `[30s, 120s, 600s]`, max 4 attempts, auto-revoking `404`/`410` subscriptions) using `AppState.push` (`SharedPushClient`, RFC 8291 AES-128-GCM + RFC 8292 VAPID ES256).
5. **Periodic unreferenced-upload sweep** (4h tick, advisory lock `7_492_026_103`) pruning orphaned staging uploads older than 24h while keeping referenced attendance verification photos intact.
6. **Daily HR compliance alerts** (advisory lock `7_492_026_104`) fanning out upcoming probation-end and document-expiry notifications to active company admins.
7. **Background job lease reaper** (60s tick, advisory lock `7_492_026_105`) calling `job_service::reap_expired_leases` to recover or fail stale leased `background_jobs`.

Loops 1–6 record health heartbeats surfaced on `/api/health/ready` (failing closed as `"degraded"` if health lookup fails) and `/api/admin/platform/health`. Real-time in-app notifications stream via authenticated SSE (`GET /api/notifications/stream`, carrying `template_key` + `params_json` for 4-locale rendering), and `bun scripts/generate-openapi.mjs` regenerates `docs/openapi.json` directly from the Axum route modules.

### Attendance & shift scheduling (`services/attendance_service/`, `services/attendance_device_service.rs`, `services/shift_schedule_service/`)

- **QR tokens are multi-use within their TTL (30 s kiosk, 60 s admin/personal pass) with decode-time reservation (`1045`).** `used` on `attendance_qr_tokens` means _admin-revoked_ (set when a new token is generated), not _employee-scanned_. Minting is scoped per display surface (`kiosk_credential_id`, `NULL` = admin console), kiosk rotation keeps a 10 s grace capped at 45 s total life, and `POST /api/attendance/check-in/qr/claim` reserves a scanned token for 30 s per employee in `attendance_qr_token_claims` so GPS/device-proof/Face ID finish after display rotation. Wrong-workplace QR errors name the signed-in company and log reject reasons (`QR_REASON_*`). Do not reintroduce single-use logic.
- **Anti-buddy-punching, split shifts, breaks & kiosk lock (`1051`–`1058`)**: WebCrypto ECDSA P-256 device binding (`employee_attendance_devices.key_algorithm = 'ES256'`), durable `employees.attendance_device_enrolled_once`, 45 s session/cookie-bound challenges (`attendance_device_challenges`), staged key rotation that keeps the existing approved key active until HR approves replacement, EXIF-stripped live verification photos (6/employee/day cap, 7–90d auto-purge, `has_photo` list/export filter), tracked break punches (`/api/attendance/breaks/*`), `companies.allow_split_shifts` toggle for multiple shifts per day, optional bcrypt-hashed kiosk mode-switch PIN (`attendance_kiosk_credentials.pin_hash`) + tablet remember/unpair, personal QR pass (`/attendance/personal-qr`) & kiosk camera check-in (`/attendance/kiosk/check-in`), QR+Face ID (`/attendance/check-in/qr-face-id`), interactive zero-dep SVG `GeofenceMapPicker`, and anomaly reporting (`GET /api/attendance/anomalies`, incl. `overtime_exceeded_daily_cap` and time-bounded carpool pair dismissals `/api/attendance/anomalies/dismissals`).
- **Check-out matches the most recent open record within 24 hours**, not by calendar date, supporting overnight shifts. When only an older open session exists, check-out instructs the employee to contact an administrator rather than prompting check-in.
- **Check-out never fails on geofence** — an off-site or GPS-less check-out is recorded and OR-ed into `is_outside_geofence` for review.
- **`QrTokenResponse` carries `ttl_seconds`** — never hardcode `300` in the frontend.
- **Face ID check-in is a real WebAuthn ceremony** (`POST /api/attendance/check-in/face-id/begin` → verified assertion before insert).
- **Per-staff shift scheduling, swaps, hospitality week roster & EA 1955 leave (`1046`–`1050`, `1055`, `1058`)**: `shift_templates` (fixed timings, flexible `is_open`, and per-template `unpaid_break_minutes`), versioned `employee_work_schedules`, one-date off days, dated overrides (`PUT /employee-shifts/dated`), atomic week copy (`POST /employee-shifts/copy-week`), single-query weekly roster (`GET /employee-shifts/week` with daily coverage & EA 1955 warnings), `shift_published` notifications, colleague-accepted/manager-approved shift swaps (`/api/portal/shift-swaps`, `/api/employee-shifts/swaps`) using PDPA-safe `GET /api/portal/colleagues`, `/portal/shifts` & `.ics` feed, plus EA 1955 leave rules (`tenure_tiers`, `count_mode`, `prorate_mid_year`, `requires_attachment`, carry-forward expiry, AM/PM half-day, cross-year split, and offboarding s.60E(3A) pro-ration). Reporting hierarchy (`employees.manager_id`), `scope=team|all` approvals, two-level threshold approval rules, OOO delegations, four-eyes salary changes, and ESS profile change requests live under `/api/approvals/*` and `/api/portal/profile-change-requests`.
- **Auto-absent marking is date-parameterized and self-healing**, bounded by `date_joined`/`date_resigned` and bookmarked per company timezone (capped at 14 days; `POST /api/attendance/absent-run` bounded to 90 days). It skips rest days and `is_open` flexible days, includes staff with personal shifts on company non-working days, and evaluates evening/overnight shifts (starting ≥12:30) the following day. Check-in supersedes that day's cron-written placeholder in the same transaction (`created_by IS NULL`, method `manual`), preserving HR-edited rows.
- **Summary endpoint** (`GET /api/attendance/summary?date_from=&date_to=`) aggregates distinct local days (`late > half_day > present > absent`) with a `LEFT JOIN` so employees with zero records still appear. `GET /api/attendance/export` defaults to the current local month when no range is provided.
- **Corrections require a `reason`** (audited in-transaction) and use explicit clear flags (`clear_check_out` / `clear_notes`).
- **Attendance date filters must remain sargable** — compare raw `check_in_at timestamptz` against local-midnight bounds parameterized by company timezone rather than wrapping the column in `AT TIME ZONE`.

### Attendance network binding (`services/attendance_network_service.rs`)

- **Only server-observed client IP is trusted** (`core::client_ip`). Never add a client-supplied SSID/BSSID input.
- **Proof boundary**: egress prefix proves network path, not physical location (stated in the schema and admin UI).
- **Learning never self-promotes**: `attendance_network_observations` requires corroboration via a kiosk-minted QR token or `geofence_service::geofence_anchor` (never `!validate_geofence`), and only `ManageAttendanceNetworks` approves `company_networks`.
- **Anti-lockout & PDPA**: enforcement stays inert with zero approved networks; `set_mode("enforce")` and deleting the last active network while enforcing are refused; check-out never blocks; non-public/unroutable IPs flag rather than block; `denied_count` tracks blocked attempts; no endpoint exposes `employee_id → IP` mappings.

### Merit & demerit subsystem (`services/merit_service.rs`, `services/merit_catalog.rs`)

- **Base score and bands are fixed**: every month starts at `100`; `band_for_score` maps `≥95` excellent, `≥85` very_good, `≥75` good, `≥60` satisfactory, and anything lower to `needs_improvement`.
- **Catalog constraints live in both the service and `merit_items_points_check`**: fixed merits `+1…+50`, fixed demerits `−1…−50`, per-minute demerits `−1…−60`. Only the late row uses `score_mode = 'per_minute'`.
- **Entries snapshot `points_applied`** (`item.points × quantity`), so editing a catalog item never rewrites past months. Quantity is `1…99` for fixed items and `1…1440` for per-minute items.
- **Deactivate, don't delete, when used**: `remove_item` deactivates an item that already has entries; only unused items are deleted. `merit_entries` rejects inactive items at the database trigger.
- **Hotel sheet upserts by `template_key`** (`merit_catalog::HOTEL_SHEET`, 71 rows across Housekeeping and Receptionist). Reloading it resets edited points, including the per-minute late rate, to the printed sheet.
- **Company scope is enforced below the service**: `enforce_immutable_company_id` on both tables plus `enforce_merit_entry_same_company` on insert. Every mutation is audit logged (`merit_item` / `merit_entry`).
- **Permission**: read handlers under `/api/merit/*` require `Permission::ViewMerit` (`super_admin`, `admin`, `manager`, `hr_manager`); write handlers (catalog CRUD, template reload, entry create/bulk/delete) require `Permission::ManageMerit` (`super_admin`, `admin`, `manager`). `admin`/`super_admin` employee targets stay hidden from non-privileged callers (`hide_privileged`).

### Payroll engine (`services/payroll_engine/`)

Enforces one active `regular` run per `(company, payroll_group, year, month)` while supporting sequential `bonus`, `commission`, `off_cycle`, and `final_settlement` runs (`run_type`, `run_sequence`, optional `employee_ids` scoping), acquires tax-year advisory locks, preflights finite-end source-linked verified statutory rule sets using `pay_date` (`StatutoryTables::load_on_for_tax_year`) and reconciled opening balances (`employee_opening_balances.staged_side_effects` defers TP3/CP38/leave side effects until four-eyes reconciliation; draft batches can be discarded via `DELETE /api/payroll/opening-balances/{id}`), and composes `epf_service` (KWSP Parts A–F & s.43(1) age-75 cessation) + `socso_service` + `eis_service` (RM6,000 ceiling + foreigner/`prior_contributor` 55–59/57–59 eligibility) + `lindung_24h_service` (SKBBK, effective `2026-06-01`, mandatory for foreigners) + HRDF levy snapshots + `pcb_calculator` (Schedule 2 differential/5-sen ceil/RM10 threshold/combined RM350 cap/non-resident 30%/disability+18+ reliefs/BIK+VOLA/TP1 catalog claims with annual caps/CP38 directives) while enforcing YTD `tax_exempt_cap_sen` on recurring allowances (`services/employee_allowance_service.rs`), excluding annual-leave encashment from EPF/SOCSO/EIS inside a transaction, and surfacing `below_minimum_wage` (including hourly/daily equivalents) and `cross_year_payment` warnings. Downstream statutory/banking/document outputs (`1056`) support `statutory_preflight`, official portal formats (`iakaun`, `assist`, `ecp39`, `epraisi`, `etris`), 6 Malaysian bank payment formats (`csv`, `maybank_m2e`, `cimb_bizchannel`, `public_bank`, `rhb_reflex`, `duitnow_bulk`), multi-system GL exports (`csv`, `autocount`, `sql_accounting`, `xero`), Unicode TTF (`NotoSans`) PDFs with logo, sensitive masking (`payslip_mask_sensitive`), and AES-256 `ic_last6` encryption, official Borang EA Sections A–F & Form E PDFs, 30-day CP22/CP22A queue, and bulk payslip email dispatch. Runs separate wage period (`period_year`/`period_month`), `pay_date`, `tax_year`, and `(contribution_year, contribution_month)` dimensions; external-verified runs (`POST /api/payroll/runs/import-external`, enforcing `0..=MAX_MONEY_SEN` bounds, arithmetic checks, `consume_staged_inputs` retirement, and blocking post-import `update_item_pcb`) provide an auditable contingency path while automatic PCB remains fail-closed, and `GET /api/payroll/runs/{id}/parallel-validate` supports non-destructive comparator validation. Bundled `0002_seed.sql` rows are unverified academic fixtures; production payroll fails closed, and automatic PCB stays disabled until LHDN computerised-MTD conformance passes. See [docs/payroll.md](docs/payroll.md), [docs/legal.md](docs/legal.md), and [docs/launch-readiness-dec2026.md](docs/launch-readiness-dec2026.md).

Preserve these engine invariants:

- **Calculation is separate from persistence**: `compute_payslip` is pure over `BulkPayrollData` + `StatutoryTables`; `process_payroll` computes every employee before `persist_payslip` writes anything.
- **Statutory rules are read once per run** into `StatutoryTables` (`services/statutory_tables.rs`); calculators are pure (`calculate_*_with`) with zero per-employee queries.
- **`POST /api/payroll/preview`** shares the exact calculation path without writing, returning `blocking`/`warnings` diagnostics.
- **Explainability & provenance**: `payroll_item_details` stores itemized lines, `payroll_items.taxable_gross` tracks taxable pay for YTD/EA accuracy, and `payroll_runs.calculation_snapshot` captures the rule sets and overtime settings used.

### Frontend layout

- `App.tsx` is the router with route constants in `lib/routes.ts` (`ROUTES`). Two authenticated shells: `AppLayout` (admin/HR/ops, merit/demerit at `/merit`, staff Help Centre at `/app/help` & `/app/help/:slug`, mobile top-bar company switcher, `/account`, and `super_admin` `/admin/attendance-settings` & `/admin/platform`) and `PortalLayout` (employee self-service, plus `/portal/help` & `/portal/help/:slug`). Public routes: `/login`, `/help`, `/help/:slug`, `/oauth2/*`, `/forgot-password`, `/reset-password`, `/change-password`, `/attendance/scan`, `/kiosk#<secret>` (fragment-scrubbed via `history.replaceState`; legacy `/kiosk/:kioskKey`), `/terms`, `/privacy`, `/compliance`.
- Capability-based `PermissionGuard` wraps routes using `user.permissions` (`role_permissions ∪ active user_groups`, with `exec` denied payroll/report/write permissions and `manager` denied payroll).
- `api/client.ts` — single Axios instance. Access token lives in memory only; refresh uses the `httpOnly` cookie with a single queued 401 refresh. Never create a second HTTP client.
- `context/AuthProvider.tsx` restores sessions via `/auth/refresh` on mount (`localStorage` mirrors display data only). `PwaProvider`, `manifest.webmanifest`, `sw.js` (stamped with `SW_BUILD_ID` at build time), `version.json`, `AppUpdatePrompt`, `offline.html`, `OfflineBanner`, `AppInstallCard`, and `NotificationActivationCard` handle PWA installability, Web Push subscriptions, and website release update notifications.
- **i18n**: four first-class locales (`en`, `ms`, `zh-CN`, `zh-TW`) split into domain modules under `i18n/locales/<lang>/` (including `help` alongside `common`, `auth`, `employees`, `attendance`, `payroll`, `approvals`, `admin`, `merit`, and `serverErrors`) and typed via `Messages = typeof en`, `serverErrorMap.ts`, `lib/format.ts` (`intlLocale()`), `src/tests/I18n.test.ts`, and `bun scripts/i18n-scan.mjs --ci` (`// i18n-ok` for intentional literals). See [docs/i18n.md](docs/i18n.md).

### Infra

`infra/` holds only `infra/Dockerfile` (multi-stage build for the backend image). There is no Terraform (AWS resources were decommissioned on 2026-09-25). Production runs on the AIC VPS behind Cloudflare: host Caddy serves the SPA from `/opt/payrollmy-site` (reference config in `deploy/payrollmy-site.Caddyfile.example`), rejects non-Cloudflare API traffic (`403` via `deploy/deploy.sh`), and proxies `/api` to the backend container; uploads live on `/opt/payroll/data/uploads`; `deploy/payroll-backup.sh` keeps 14 verified local nightly `pg_dump` archives (with optional `age` encryption via `BACKUP_AGE_RECIPIENT`); `deploy/payroll-watchdog.sh` runs unprivileged from `/usr/local/libexec/payroll-watchdog.sh` (`/etc/payroll-watchdog.env`, `/var/log/payroll-watchdog`) to monitor `/api/health/ready` and disk usage; and `ops/host/` (`.github/workflows/host-ops.yml`, `uptime.yml`; see [ops/host/README.md](ops/host/README.md)) manages free host monitoring, alerting, encrypted off-host backup sync (`rclone crypt`), monthly restore drills, Grafana Alloy log scrubbing, fail2ban, and staging pause/resume.

## Conventions specific to this repo

- Money uses integer `sen` (`i64`) and `rust_decimal::Decimal` end to end; never `f64`. Serde serializes decimals as strings (`serde-with-str`) — mirror that in TS types.
- Dates for attendance/scheduling are interpreted in the company's validated IANA timezone (`Asia/Kuala_Lumpur` default); UTC is used for storage and the background scheduler.
- Treat deployed migrations as immutable. Add a new numbered file for later schema/data changes; only an explicit rebaseline may squash history. Update `frontend/src/types/` to match any API contract change.
- Keep handlers thin; keep SQL strictly in `repositories/` or `repositories/reads/`.
- Do not introduce a second HTTP client on the frontend — extend `api/client.ts` or add `api/<module>.ts` using it.

## CodeGraph

This project maintains a CodeGraph knowledge graph at `graphify-out/graph.json` (`graphify-out/` and `graphify` / `graphify-mcp` are the backing runtime names; the tool is exposed as the `codegraph` MCP server in `.mcp.json` and `./scripts/codegraph`).

- **Start codebase exploration with `codegraph`**: use `codegraph_explore` (MCP) or `./scripts/codegraph query "<question>"` / `path` / `explain` / `node` / `callers` / `callees` / `impact` before broad grep/glob sweeps, then read exact target line ranges before editing.
- **Keep the graph current after code changes**: run `./scripts/codegraph update .` (AST-only, no API key; pass `--force` if a refactor legitimately shrinks the graph).
- **Dirty `graphify-out/` files** are expected and gitignored; never skip CodeGraph because of them unless debugging stale graph output.
- **HTML visualization note**: `graphify-out/graph.html` exceeds the 5,000-node default cap (`GRAPHIFY_VIZ_NODE_LIMIT` must be raised, e.g. `8000`). Use `./scripts/codegraph update .` to regenerate the full node-level HTML; `export html` produces an aggregated community meta-graph instead.
