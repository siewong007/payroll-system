# System architecture

This is the living architecture reference for the implemented payroll and HR system. Feature completeness and known gaps are tracked in [features.md](features.md), the database baseline and migration contract in [database.md](database.md), the payroll subsystem in [payroll.md](payroll.md), localization rules in [i18n.md](i18n.md), and regulatory/PDPA governance in [legal.md](legal.md).

## System context

```mermaid
flowchart LR
    Browser["Browser / Employee PWA / Kiosk"] --> Edge["Vite proxy or Cloudflare + Host Caddy"]
    Edge --> API["Axum API /api/*"]
    API --> Handlers["Handlers"]
    Handlers --> Services["Domain services"]
    Services --> Repositories["Repositories and read models"]
    Repositories --> Database[("PostgreSQL 19 Beta 2")]
    Services --> Files["Local uploads and generated exports"]
    Services --> SMTP["SMTP provider (SharedMailer)"]
    Services --> WebPush["Web Push endpoints (SharedPushClient)"]
    Jobs["In-process scheduled loops & background_jobs"] --> Services
```

The React single-page application calls one Axum API. During development Vite proxies `/api`; in production Cloudflare fronts the AIC VPS, where host Caddy serves the built static PWA from `/opt/payrollmy-site` (reference config in [deploy/payrollmy-site.Caddyfile.example](../deploy/payrollmy-site.Caddyfile.example)) and reverse-proxies `/api` to the API container on `127.0.0.1:8080`. All backend routes are composed in [backend/src/routes/mod.rs](../backend/src/routes/mod.rs) from domain submodules under `backend/src/routes/`.

## Backend boundaries

| Layer                 | Responsibility                                                                                             |
| --------------------- | ---------------------------------------------------------------------------------------------------------- |
| `handlers/`           | HTTP extraction, authentication context, permission checks, validation, and response mapping               |
| `services/`           | Business rules, workflow orchestration, transaction boundaries, and audit intent                           |
| `repositories/`       | One-table SQL operations, generic over `impl sqlx::Executor<'_, Database = Postgres>`                      |
| `repositories/reads/` | Cross-table projections, reports, and denormalized read models                                             |
| `models/`             | API/domain structures and SQLx result projections                                                          |
| `core/`               | Configuration, database pool/migrator, JWT & permissions, Turnstile, SSRF/path guards, cookies, `AppState` |

Request-time SQL belongs strictly in `repositories/` and `repositories/reads/`. A service passes `&PgPool` or composes multiple repository calls inside one `&mut Transaction`. `AppState` shares `{ pool, config, webauthn, mailer, push }`. `AppResult<T>` is the common error boundary; `sqlx::Error` converts to `AppError::Database`, while `AppError::Internal` is logged and returned as a generic HTTP 500.

## Background workers and async jobs

The API process owns **scheduled background loops** in `backend/src/workers.rs` (wrapping PostgreSQL advisory locks in panic-safe RAII `AdvisoryLockGuard` drop guards) plus an in-process **`background_jobs` async executor** (`202 Accepted` + `GET /api/jobs/{id}` polling for `payroll_run` and `employee_import`, with boot-time recovery marking interrupted in-flight jobs failed and `job_service::wait_for_in_flight` draining active tasks before pool close on shutdown):

1. **Daily PDPA retention cleanup** (24-hour interval, PostgreSQL advisory lock `7_492_026_101`): purges expired/revoked `refresh_tokens` (>30 days), unreferenced expired `attendance_qr_tokens` (>7 days), aged `attendance_network_observations` (`OBSERVATION_RETENTION_DAYS`), expired network dismissals, `audit_logs` older than 7 years (`2,555` days per _Income Tax Act 1967 s.82_), `notifications` (90 days read / 365 days unread), `email_logs` (>180 days), `user_sessions` (30 days revoked / 90 days inactive), expired `bulk_import_sessions`, `password_reset_requests` (>30 days), expired `passkey_challenges`, expired `oauth2_states`, expired `mfa_challenges`, finished `background_jobs` (>30 days), unreferenced `uploaded_files` (>24 hours, excluding attendance verification photos), stale `push_subscriptions` (30 days revoked / 180 days inactive), old `push_outbox` rows (>30 days), expired attendance verification photos (7–90 days per company policy), expired `attendance_device_challenges` / `attendance_personal_qr_tokens`, and stale revoked/pending `employee_attendance_devices` (90d/30d).
2. **Daily auto-absent catch-up** (04:30 UTC / 12:30 PM MYT via `core::schedule::next_daily_run_utc`, plus once at startup, advisory lock `7_492_026_102`): evaluates each company in its own validated IANA timezone from its last bookmarked run date (capped at 14 days), skipping approved `leave_requests`, non-working days, rest days, flexible-attendance days (`is_open`), and public holidays while evaluating evening/overnight shifts the following day.
3. **Transactional email outbox worker** (15-second tick, batch size 25 using `FOR UPDATE SKIP LOCKED` and exponential backoff): delivers queued messages through `AppState.mailer` (`SharedMailer`).
4. **Web Push outbox worker** (5-second tick, batch size 50 using `FOR UPDATE SKIP LOCKED`, retry backoff `[30s, 120s, 600s]`, max 4 attempts): encrypts RFC 8291 AES-128-GCM payloads and signs RFC 8292 VAPID ES256 headers via `AppState.push` (`SharedPushClient`), automatically revoking subscriptions on `404`/`410`.
5. **Periodic unreferenced-upload sweep** (4-hour interval, advisory lock `7_492_026_103`): prunes orphaned staging uploads older than 24 hours (leaving referenced attendance verification photos intact until their 7–90 day expiry).
6. **Daily HR compliance alerts** (advisory lock `7_492_026_104`): fans out upcoming probation-end and document-expiry notifications to active company admins.
7. **Background job lease reaper** (60-second interval, advisory lock `7_492_026_105`): calls `job_service::reap_expired_leases` to recover or fail `background_jobs` whose worker heartbeat lease expired.

Loops 1–6 record heartbeats via `job_health_service` into `platform_settings`, surfaced in sanitized form on `GET /api/health/ready` and in detail on `GET /api/admin/platform/health` (`super_admin`). Advisory locks, worker lease heartbeats (`leased_by`, `lease_expires_at`), and atomic `background_jobs` claiming support safe durable execution without a Redis tier.

## Paused & Deferred Tiers (Decision Record — 2026-12-06)

- **Redis Tier — Paused:** No Redis daemon or managed Redis service is used. Durable job queuing, worker leases, and advisory locks remain PostgreSQL-backed; read-through caching uses a bounded in-process Rust RAM cache (≤8 MB on the single-node VPS) with synchronous write-through invalidation. Re-evaluate only if horizontal multi-instance API scaling becomes necessary.
- **iOS Native Development — Paused:** Native SwiftUI/iOS work (see [festive-themes-native-roadmap.md](festive-themes-native-roadmap.md) Section 3) is paused. Mobile delivery targets the responsive React 19 PWA across iOS Safari, Android Chrome/WebView, and desktop browsers.

## Identity, roles, tenancy, and abuse controls

Access tokens are HS256 JWTs carried as `Authorization: Bearer` tokens and held **in memory only** on the frontend. Refresh tokens are opaque, rotated atomically with reuse detection, SHA-256 hashed in PostgreSQL, and stored in an `httpOnly` cookie (`localStorage` mirrors display profile metadata only).

Canonical roles (`core::permission::ALL_ROLES`, enforced by `users_roles_valid`):

`super_admin`, `admin`, `manager`, `payroll_admin`, `hr_manager`, `finance`, `exec`, `employee`

- **`manager`** (schema constraint `users_roles_valid`) holds all company-management capabilities except payroll capabilities (`is_payroll_capability`) and `import_employees` (it keeps `view_audit_log`, with payroll and `bank_*` audit keys redacted), excludes platform-only grants (`manage_users`, `manage_companies`, `manage_backups`, `manage_platform_settings`), and hides `admin`/`super_admin` accounts, and anyone with `archived_at` set, in user-directory, group-member, and employee-directory views (`user_service::hides_privileged_users`).
- **Additive `user_groups`** combine with role grants per request via `filter_group_permissions_for_roles`, which strips platform-only capabilities (including `manage_company_groups`) for all groups, strips payroll capabilities for `exec`/`employee`/`manager`/`admin`, and keeps `exec`-only users strictly read-only. Company group administration (`Permission::ManageCompanyGroups`) is delegable to `admin` and `manager` with a strict monotonic ceiling so callers can only grant or edit groups whose permissions are a subset of their own.
- **Multi-company context** is carried in the JWT `company_id` claim and switched via `PUT /api/auth/switch-company`. Every tenant-owned lookup requires company scope; composite `(parent_id, company_id)` foreign keys and immutable `company_id` triggers reinforce tenancy below the service layer.
- **MFA, Reset Links & Bot/Rate Controls**: TOTP 2FA secrets use `v4:` HKDF-SHA256 + `user_id` AAD under `TOTP_ENCRYPTION_KEY` (with atomic `last_used_step` anti-replay and brute-force lockout), alongside HMAC-SHA256 backup recovery codes (`code_lookup_hash` O(1) index), globally unique WebAuthn passkeys (`credential_id`), Google OAuth2 (with browser-bound state cookies), step-up authentication on privileged admin/group/kiosk mutations, `super_admin`-generated single-reveal 1-hour password reset links (`POST /api/admin/users/{id}/password-reset-link`), and Cloudflare Turnstile (`core::turnstile::verify` / `verify_any_action` on `/auth/login`, `/auth/login/code`, `/auth/2fa/verify`, `/auth/forgot-password`, `/auth/reset-password`, `/auth/passkey/check`, `/auth/passkey/discoverable/begin`, and `/auth/oauth2/google/authorize`, with production startup failing closed on missing/dummy keys unless `ALLOW_UNCONFIGURED_TURNSTILE=true`). `AuthUser` re-hydrates live DB roles and rejects deactivated, archived, or company-removed sessions. Rate limiting (`tower_governor` with periodic pruning) applies `ClientIpKeyExtractor` (gated by `TRUST_PROXY_HEADERS` and optional `CLIENT_IP_HEADER`) to unauthenticated endpoints and `SessionOrIpKeyExtractor` to expensive authenticated routes; authenticated API routes default to `Cache-Control: no-store, private, no-transform` with `NoStorePredicate` suppressing compression on `no-store` responses against BREACH, paired with explicit `DefaultBodyLimit` bounds on `/uploads`, `/admin/backup/import`, `/employees/import/validate`, `/calendar/import-ics-file`, `/employee-shifts/import/publish` (4 MB), and attendance photo routes (1 MB).
- **Bootstrap**: Fresh databases contain no login credentials; the one-time `bootstrap_admin` CLI creates the first company and `super_admin` account.

## Payroll, attendance, merit, and operational workflows

- **Payroll**: See [payroll.md](payroll.md) for the complete calculation engine, `StatutoryTables` snapshot, `taxable_gross` / `calculation_snapshot`, regular and off-cycle run types (`regular`, `bonus`, `commission`, `off_cycle`, `final_settlement` with `run_sequence` and optional `employee_ids` scoping), **Pay Intelligence** (`GET /api/payroll/runs/{id}/variance` forensics + `POST /api/payroll/simulate` forward/reverse gross-up simulator), run lifecycle (`processing` → `processed` → `pending_approval` → `approved` → `paid` / `cancelled`), four-eyes approval, and fail-closed statutory gates.
- **Attendance & shift scheduling**: Supports multi-use expiring QR tokens scoped per kiosk/admin surface (`used` = administratively revoked) with decode-time per-employee reservation (`POST /api/attendance/check-in/qr/claim`, `attendance_qr_token_claims`, 30 s claim, 10 s rotation grace capped at 45 s total life, company-named wrong-workplace errors), WebCrypto ECDSA P-256 device binding (`employee_attendance_devices.key_algorithm = 'ES256'`, staged key rotation keeping the approved key active until HR approves replacement, durable `employees.attendance_device_enrolled_once`, 45 s session/cookie-bound challenges), EXIF-stripped live verification photos (6/employee/day cap, 7–90d purge), personal QR pass, kiosk camera check-in, QR+Face ID & server-verified WebAuthn ("Face ID") check-in, 24-hour overnight check-out (never blocked by geofence), tracked break punches (`/api/attendance/breaks/*`), `none`/`warn`/`enforce` geofencing with zero-dependency SVG `GeofenceMapPicker`, `none`/`learn`/`warn`/`enforce` office-network binding (`core::client_ip`, anchored proposals without exposing `employee_id → IP` mappings), per-staff shift scheduling (`services/shift_schedule_service/`, `1046`–`1050`, `1058`: fixed & flexible `is_open` templates, versioned weekday schedules, overnight shifts, one-date off days, dated overrides via `effective_employee_shift(person, target)`, colleague-accepted/manager-approved shift swaps backed by PDPA-safe `GET /api/portal/colleagues`, atomic bulk planner, and zip-guarded weekly `.xlsx` roster import), self-healing per-timezone auto-absent catch-up, distinct-day summary read models, audited corrections, anomaly reporting (`/attendance/anomalies` with time-bounded carpool pair dismissals), and CSV export.
- **Merit & demerit**: `services::merit_service` owns a company-scoped catalog (`merit_items`) and monthly marks (`merit_entries`, including bulk `POST /api/merit/entries/bulk` duplicate-skipping). Items are `merit` (fixed +1…+50), `demerit` (fixed −1…−50), or `demerit` with `score_mode = per_minute` (−1…−60 per minute, the printed late-arrival row). Each entry snapshots `points_applied`, and month scores start at `100` with the bands `excellent ≥95`, `very_good ≥85`, `good ≥75`, `satisfactory ≥60`, and `needs_improvement` below `60`. `merit_catalog::HOTEL_SHEET` is the printed 71-row Housekeeping & Receptionist template; loading it upserts by `template_key`, so edited points return to the printed sheet on reload. Reads require `Permission::ViewMerit` (`hr_manager`, `manager`, `admin`, `super_admin`) and writes require `Permission::ManageMerit`; every mutation is audit logged.
- **Employee, Approvals, HR Comms, Notifications SSE, OpenAPI, Backup v1.2 & Audit v2**: Core HR with cycle-validated reporting hierarchy (`employees.manager_id`), four-eyes salary history approvals (`pending_approval`/`approved`/`rejected`), ESS profile change requests (bank/contact/tax relief), explicit `POST /api/employees/{id}/provision-account`, TP3/TP1/CP38, async CSV/XLSX bulk import (with payroll-group name lookup and one-time credentials CSV download), portal leave/claim/overtime submissions, approval workbench (`scope=team|all`, two-level threshold approval rules, OOO delegations, search/department filters + `bulk-action`), recurring holiday `holiday_exceptions` + approved leave calendar overlay, portal `/portal/documents` & document/category CRUD, Letters v2 (13 merge variables, formatting toolbar, CC/BCC/Reply-To/attachments, `send-bulk`, filtered logs & retry), Notifications v2 with live authenticated SSE (`/api/notifications/stream`), 4-locale structured templates (`template_key` + `params_json`), `user_notification_preferences` & push device revoke, OpenAPI 3.1 contract generation (`bun scripts/generate-openapi.mjs` → `docs/openapi.json`), company JSON backup v1.2 (14 v1.2 tables, `export_warnings`, and `backup_import` background jobs via `/admin/backup/import-async`), platform-scoped `super_admin` audit search + CSV/JSON exports (`/audit-logs/export`), `cleanup_user_company_dependents` marking pending `push_outbox` rows `gone` on membership removal, and leaver archiving (`archived_at` on employees and users).

## Frontend structure, PWA, and i18n

`frontend/src/App.tsx` centralizes routes in `lib/routes.ts` (`ROUTES`) across two lazy-loaded shells:

- `AppLayout` for administration, HR, payroll, reports, attendance, merit/demerit (`/merit`), staff Help Centre (`/app/help`, `/app/help/:slug`), mobile top-bar company switcher, `/account` (`AccountSecurityPage`), and `/admin/attendance-settings` / `/admin/platform` (`PlatformSettingsPage`);
- `PortalLayout` for employee self-service (`/portal/profile`, `/portal/payslips`, `/portal/leave`, `/portal/claims`, `/portal/overtime`, `/portal/team-calendar`, `/portal/documents`, `/portal/shifts`, `/portal/notifications`, `/portal/attendance`, `/portal/help`, `/portal/help/:slug`).

Public routes cover `/login`, `/help`, `/help/:slug`, `/oauth2/callback`, `/oauth2/link`, `/forgot-password`, `/reset-password`, `/change-password`, `/attendance/scan` (auth-guarded check-in), `/kiosk#<secret>` (fragment-scrubbed kiosk display; legacy `/kiosk/:kioskKey`), `/terms`, `/privacy`, and `/compliance`.

`frontend/src/api/client.ts` is the sole Axios client (single queued 401 refresh, 30s React Query `staleTime`, `OfflineBanner`, `RouteErrorBoundary`, global `MutationCache` error toast). `PwaProvider`, `frontend/public/manifest.webmanifest`, `frontend/public/sw.js` (stamped with `SW_BUILD_ID` at build time), `/version.json`, `AppUpdatePrompt`, and `offline.html` deliver installability across iOS Safari, Android, and desktop, Web Push subscription management (`AppInstallCard`, `NotificationActivationCard`), and website release update notifications. All UI copy and mapped server errors support `en`, `ms`, `zh-CN`, and `zh-TW` ([i18n.md](i18n.md)).

## Data, deployment, and backups

- **Database**: Clean `0001_schema.sql` + `0002_seed.sql` baseline (forward migrations `1053`–`1064`, above retired versions 3, 4, and 1000–1052; next `1065`) on **PostgreSQL 19 Beta 2** ([database.md](database.md)), with monotonic `background_jobs.lease_epoch` fencing and dual `audit_logs.old_target_employee_id` materialization.
- **Deployment**: GitHub Actions workflows (`ci.yml`, `deploy.yml`, `deploy-backend.yml`) trigger on `main` and `master`. Production builds the static SPA to `/opt/payrollmy-site` (host Caddy), rejects non-Cloudflare API traffic (`403` via `deploy/deploy.sh`), and ships a checksummed `linux/amd64` Docker image (`infra/Dockerfile`) to the AIC VPS behind Cloudflare.
- **Backups & Monitoring**: Since the 2026-09-25 AWS decommission, `deploy/payroll-backup.sh` creates nightly local `pg_dump --format=custom` backups verified via `pg_restore --list` (retaining 14 dumps in `/opt/payroll/backups`, with optional `age` encryption via `BACKUP_AGE_RECIPIENT`), `deploy/payroll-watchdog.sh` runs unprivileged from `/usr/local/libexec/payroll-watchdog.sh` (`/etc/payroll-watchdog.env`, `/var/log/payroll-watchdog`) to monitor `/api/health/ready` and disk usage, and [ops/host/](../ops/host/README.md) (`host-ops.yml`, `uptime.yml`) manages free host monitoring, alerting, encrypted off-host backup sync (`rclone crypt`), monthly restore drills, Grafana Alloy log scrubbing, fail2ban, and staging pause/resume.
- **Uploads**: Stored on the API container's local `uploads/` bind mount, tracked in `uploaded_files`, and served only after per-user reverse-reference authorization (`404` on denial).

## Architectural invariants

- Keep handlers thin and put business rules in `services/`.
- Keep request-time SQL in `repositories/` or `repositories/reads/`.
- Gate every handler explicitly with allow-list `Permission` checks and enforce `company_id` scope on every tenant-owned lookup.
- Use `rust_decimal::Decimal` and integer `sen` (`i64`) for money, never `f64`.
- Interpret business dates and attendance schedules in the company's validated IANA timezone (`Asia/Kuala_Lumpur` default); store instants as UTC `timestamptz`.
- Preserve payroll and attendance state-machine checks at both service and database boundaries.
- Keep merit items and entries company-scoped; entries snapshot `points_applied` and the database trigger rejects cross-company or inactive items.
- Treat `archived_at` as distinct from `deleted_at`: archiving keeps payroll history and revokes logins, while soft deletion removes the person from normal operation.
- Extend `frontend/src/api/client.ts` rather than introducing a second HTTP client or parallel auth state.
