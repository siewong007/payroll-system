# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Unified project versioning & website release update prompt** — added `scripts/version.mjs` (`bun run version:check` / `version:bump`, enforced in CI) keeping root `package.json`, `frontend/package.json`, `backend/Cargo.toml`, and `backend/Cargo.lock` synced; Vite builds now emit uncached `/version.json` (`version`, `revision`, `buildId`, `builtAt`), stamp `SW_BUILD_ID` into `dist/sw.js`, and hold upgraded service workers in the `waiting` state until user confirmation; and `PwaProvider` + `AppUpdatePrompt` pop a dismissible release notification (`Update now` / `Later`) alongside version visibility and manual update checks in `AppInstallCard`, `PlatformSettingsPage`, and `AuthLayout`.
- **7-day auto-absence waits for a personal shift** — On a company calendar with all 7 days working (hotel / shift operation), the daily auto-absent job skips staff who do not yet have their own shift. It starts judging each person automatically once a shift is saved under Attendance → Shifts (including a Day off). Monday–Friday companies are unchanged: unscheduled staff are still auto-marked on weekdays. The unpaid-leave divisor is not modified.
- **7-day company working days (hotel / shift operation)** — Attendance → Settings now has the same weekday toggles as Calendar → Working Days, plus quick presets for all 7 days (hotel / shift operation) and weekdays only (Mon–Fri). Selecting all 7 days shows that staff still need rest days via Attendance → Shifts (already honoured by late checks and auto-absence) and that leave / unpaid-leave / rest-day overtime still follow the _company_ calendar, not each staff member’s Day off. Monthly salary proration is unchanged (calendar days). Public holidays stay on the Holidays tab.
- **Weekend leave on a 7-day calendar** — Leave day counting (and the Create Leave form) now uses the company’s configured working days instead of always skipping Saturday and Sunday. After a hotel is set to all 7 days, a request such as 12–13 December 2026 (Sat–Sun) counts as 2 days and can be submitted. End date now defaults to the start date so a one-day leave is start = end. The “no working days” error explains that company rest days and public holidays are excluded and points admins to Attendance → Settings.

- **Security hardening (`1052_security_hardening.sql`)** — added global WebAuthn `credential_id` uniqueness, `employee_opening_balances.staged_side_effects` (deferring TP3/CP38/leave writes until four-eyes reconciliation), durable `employees.attendance_device_enrolled_once`, session/cookie-bound `attendance_device_challenges`, cross-tenant composite foreign keys & `enforce_immutable_company_id` triggers across 15+ tables, `cleanup_user_company_dependents` marking pending `push_outbox` rows `gone` on company removal, `NOT NULL` security booleans, financial/URL CHECK constraints, active `employee_import` job deduplication, explicit `search_path` on DB functions, `NoStorePredicate` BREACH compression suppression, `v4:` HKDF-SHA256 TOTP encryption, `ALLOW_UNCONFIGURED_TURNSTILE` production fail-closed guard, and `CLIENT_IP_HEADER`.
- **Staged attendance-device key rotation (`1051_attendance_device_key_algorithm.sql`)** — enforced `key_algorithm = 'ES256'` on `employee_attendance_devices` and kept an employee's existing approved browser key active while a replacement key awaits HR approval.
- **Weekly Excel roster import, dated shifts, one-date off days & flexible shift templates (`1048`–`1050`)** — added `employee_shift_off_days`, `employee_dated_shifts` with `effective_employee_shift(person, target)`, flexible `shift_templates.is_open`, week-grid cell editing, downloadable `.xlsx` template with a sample shift and hour list, zip-guarded preview/publish, and the staff Help Centre manual (`import-roster`).
- **Per-employee attendance modes (`1047_open_attendance.sql`)** — added flexible/open attendance (`is_open`) alongside fixed shifts, rest days, and company defaults.
- **Shift planner roster & atomic bulk shift scheduling** — added the roster overview, change review, and `POST /api/employee-shifts/bulk/{preview,publish}` workflows.
- **Help Centre (`/help`, `/app/help`, `/portal/help`)** — added a four-locale (`en`, `ms`, `zh-CN`, `zh-TW`) Help Centre with 11 public, portal, and permission-filtered staff articles backed by a dedicated `help` i18n module.
- **Kiosk QR decode-time reservation & extended rotation grace (`1045_qr_token_claims.sql`)** — added 30 s per-employee decode-time claims (`POST /api/attendance/check-in/qr/claim`), 10 s rotation grace capped at 45 s total life, company-named wrong-workplace QR errors, and reject-reason logging.
- **Admin-generated password reset link** — added `POST /api/admin/users/{id}/password-reset-link` (`super_admin`) on the Users page, invalidating prior unused tokens, revealing a 1-hour reset URL once, and keeping raw tokens out of audit logs and `Debug` output.
- **Host ops runbooks & hardening (`ops/host/`, `host-ops.yml`)** — added operational modes (`kiosk-access`, `kiosk-salim-inn`, `attendance-roweslee`, `ekoway-users`, `ekoway-test-passwords`, `smtp-status`, `smtp-install`, `smtp-test-send`, `smtp-reset-rurin`, `mail-test`), per-mode secret scoping, strict systemd sandboxing, SSH hardening, Grafana Alloy secret/JWT log scrubbing, and host Caddy `403` Cloudflare origin enforcement.
- **UX & mobile workflow upgrades** — refined mobile navigation, responsive tables, and interactive workflows across admin and portal pages (covered by `MobileUx.test.tsx` and `UxMaximization.test.tsx`).
- **Per-staff shift scheduling (`1046_employee_shifts.sql`)** — Attendance → Shifts lets admins and managers set each staff member's own start, end and grace time for every weekday, mark rest days, or leave a day on the company schedule. A saved week starts from an effective date (today or later), so earlier days and their recorded statuses are never rewritten; an upcoming change can be removed before it starts. Overnight shifts (end before start, e.g. 22:00–07:00) are judged against the shift that started the day before, so a 00:10 arrival counts as late for last night's shift and a rest day is never late. Reusable shift templates (e.g. Morning, Night) fill a week in one step. The auto-absent job skips staff on a rest day, includes staff who have their own shift on a company non-working day, and judges evening and overnight shifts (starting 12:30 or later) the next day, after the shift has ended. Staff without their own schedule keep the existing company-schedule behaviour. Translated into English, Malay and Chinese.
- **Mobile company switcher** — the signed-in company is shown in the mobile top bar and can be switched there when the account belongs to more than one company. The Open menu keeps a labelled Company switcher, and a loading placeholder is shown while the company list loads. Super admins also get a Switch to action on the Companies page for companies they belong to.
- **Read-only audit (`ops/host/bin/audit.sh`)** — Host ops `mode=audit` collects a redacted snapshot for enhancement reviews and mails it to the alert address. It changes nothing on the server; the public log shows section names only.
- **Retire the Ekoway HitPay sandbox (`sandbox.sh plan|retire`)** — Host ops `mode=sandbox-retire` takes a verified final backup to `/root/retired/`, then removes the sandbox containers, volumes, networks, images, app dir and Caddy site, and drops it from workflow-monitor, the pause registry and the uptime check.
- **Pause registry + HitPay sandbox pause (`ops/host/bin/pause-lib.sh`, `sandbox.sh`)** — Host ops `mode=sandbox-stop|start|status`; one registry (`/var/lib/host-ops/paused`) drives workflow-monitor muting, silent job hooks and PAUSED rows in status mails for both staging and the sandbox; the uptime check reports the sandbox as PAUSED.
- **Pause / resume Salim Inn staging (`ops/host/bin/staging.sh`)** — Host ops `mode=staging-stop` takes a final staging backup, mutes the staging backup timers, swaps staging.saliminn.my to a 503 "Staging is paused" page and stops the `saliminn-staging-*` containers with restart policy `no` (volumes, data, images and secrets kept). `mode=staging-start` restores containers, Caddy config and timers; `mode=staging-status` is read-only. The external uptime check reports a paused staging as PAUSED instead of DOWN.
- **Host ops for the AIC VPS (`ops/host/`, `host-ops.yml`, `uptime.yml`)** — free-only monitoring and hardening for vps-av1w: mail + recovery alerts and healthchecks.io heartbeats on every backup/watchdog job, hourly inode/container-restart/Docker-space checks, a nightly Grace Ride backup, encrypted off-host backup copies (Google Drive free tier via rclone crypt), a monthly restore drill, weekly dangling-image prune, fail2ban, security-only unattended-upgrades, a monthly Lynis report, optional Cloudflare Origin CA install and Grafana Cloud (free) metrics/logs, and an external uptime/SSH/cert check every 10 minutes from GitHub Actions. Account-backed features stay off until their secret exists.
- **Merit & demerit scoring (`1043_merit_demerit.sql`)** — company-scoped `merit_items` catalog (fixed merits/demerits plus a per-minute late demerit) and `merit_entries` marks. Each month scores from a base of 100 and maps to an excellent / very good / good / satisfactory / needs-improvement band. Adds the `/merit` scores and catalog UI, a loadable printed Housekeeping & Receptionist hotel sheet, the `manage_merit` permission, audit logging, and the `merit` i18n namespace in all four locales.
- **Archive leavers (`1044_archive_people.sql`)** — `archived_at` on users and employees hides a person from the manager role and every role below admin. Admin and super admin archive and restore them. Login stays off until a super admin activates the account, and payroll history is left in place. Where the row exists, the migration archives the former receptionist supervisor EMP02.
- **PWA installability & Web Push notifications (`1034_push_notifications.sql`)** —
  added web manifest (`frontend/public/manifest.webmanifest`), service worker
  (`frontend/public/sw.js`) with offline fallback (`/offline.html`) and
  `OfflineBanner`, iOS/Android/desktop install & notification activation cards
  (`AppInstallCard`, `NotificationActivationCard`), `push_subscriptions` and
  durable `push_outbox` tables, RFC 8291 AES-128-GCM + RFC 8292 VAPID ES256
  delivery worker (`push_service.rs`, `scripts/generate-vapid-keys.mjs`),
  `/api/notifications/{push-config,subscriptions,test-push}`, and reference host
  Caddy config (`deploy/payrollmy-site.Caddyfile.example`).
- **`manager` role (`1031_manager_role.sql`) & platform/account consoles** —
  added the `manager` company-management role (excluding payroll, bulk import,
  and privileged `admin`/`super_admin` directory visibility), added
  `PlatformSettingsPage` (`/admin/platform`) for super-admin 2FA policy and
  background-job health inspection, and added `AccountSecurityPage`
  (`/account`) for self-service security, sessions, and PWA settings.
- **Legal, PDPA & 2026 Malaysian statutory compliance suite** — added
  consolidated [docs/legal.md](docs/legal.md) (Terms of Use, bilingual
  English/Bahasa Malaysia PDPA Notice aligned with the _Personal Data Protection
  (Amendment) Act 2024 [Act A1727]_, and 2026 Malaysian Statutory Compliance
  Guide) alongside localized in-app `/terms`, `/privacy`, and `/compliance`
  pages across `en`, `ms`, `zh-CN`, and `zh-TW`.
- **KWSP Third Schedule Parts A–F & Minimum Wages Order 2024 alignment** —
  expanded `epf_service` and `employees_epf_category_check` (`1029`) to support
  Malaysian citizen Part E (aged 60–74: 0% employee / 4% employer), PR Part C
  (aged 60–74), mandatory foreign-worker Part F (2% + 2% effective 1 October
  2025 under _EPF Amendment Act 2025_), and statutory cessation at age 75
  (_EPF Act 1991 s.43(1)_); added `below_minimum_wage` preview warnings for
  salaries below the RM1,700/month floor (_Minimum Wages Order 2024_); and
  normalized `permanent_resident` / `epf_category` handling.
- **Monorepo standards & modularity** — added root workspace scripts
  (`package.json`), Husky + `lint-staged`, Prettier, pinned runtimes
  (`.bun-version`, `rust-toolchain.toml`), centralized frontend route constants
  (`frontend/src/lib/routes.ts`), modularized oversized page modules, and added
  accessibility enhancements (skip-to-content links, 44px mobile touch targets).

### Changed

- **Phase 3 hardening & full-application audit fixes (`1032`, `1033`)** —
  added O(1) keyed SHA-256 TOTP backup-code lookup, retryable email outbox
  columns and worker, 10 employee domain CHECK constraints, `payroll_items.taxable_gross`
  for YTD PCB/EA accuracy, explicit `overtime_application_id`/`leave_request_id`
  FKs on `payroll_entries`, dropped `DEFAULT 'A'` on `employees.epf_category`
  for automatic category derivation, added `claims`/`tp3_records` CHECKs and
  unique `(user_id, provider)` index on `oauth2_accounts`, moved all remaining
  inline SQL into `repositories/`, rejected `.env.example` placeholder secrets in
  production, and redacted PII emails in `email_service` logs.
- **CI, deployment & documentation consolidation** — enabled CI/deploy
  workflows on both `main` and `master`, upgraded Rust & frontend dependencies,
  synchronized documentation with migrations `1000`–`1034`, consolidated docs to
  one canonical file per document type (`AGENTS.md`, `docs/*.md`), and erased
  implemented and stale plans/audits.

### Security

- **Bank details are payroll-only** — employee `bank_*` fields are now redacted
  with the payroll figures (`redact_payroll_fields`) on every employee
  list/detail/create/update response for callers without `view_payroll`
  (e.g. `hr_manager`, `manager`); audit diffs redact any `bank_*` key;
  `clear_bank_name`/`clear_bank_account_number` are rejected for those roles so
  an HR save cannot wipe stored banking; the employee detail and profile
  drawer show banking as restricted. Payroll roles and the employee's own
  portal profile are unchanged.
- **`manager` keeps the audit trail** — `view_audit_log` stays on the built-in
  `manager` role (a brief removal was reverted); payroll and `bank_*` keys in
  audit diffs remain redacted for callers without `view_payroll`.

### Fixed

- **CI, deploy & QR scanning hardening** — hardened GitHub Actions checkouts (`persist-credentials: false`), `bun ci --ignore-scripts`, `bun audit --audit-level=moderate`, `/tmp:rw,noexec,nosuid,nodev,size=16m` container tmpfs, `deploy.lock` `flock` handling, and QR location prompt / scanner cancellation behavior.
- **payroll-watchdog never ran** — the unit runs as `payroll-watchdog`, which cannot traverse `/opt/payroll` (0700 root), so every 5-minute run failed before its first check. The script now installs to `/usr/local/libexec`, its webhook env to `/etc/payroll-watchdog.env`, and its log to `/var/log/payroll-watchdog` (systemd `LogsDirectory=`).

## [0.2.0] - 2026-09-20

### Added

- **Background jobs** — payroll processing and whole-headcount employee imports
  now run as background jobs (`background_jobs` table): the endpoints enqueue a
  row and answer 202, an in-process executor writes throttled progress and the
  result for `GET /api/jobs/{id}` to poll, a partial unique index dedups
  concurrent submissions of the same (company, group, period) into a friendly
  409, and stale pending/running rows are marked failed at boot.

### Fixed

- **Deploy pipeline** — restored `1025_payroll_ops.sql` to the bytes production
  installed and moved the post-merge edit's intent into
  `1027_cancelled_run_timestamp_backfill.sql`.
- **CI migration gate** — fixed push-event diffing against the pre-push tip and
  added `[migration-override]` marker support for deliberate restores.
- **Deploy smoke** — accepted 400/403 fail-closed Turnstile responses on
  token-less login probes.

## [0.1.0] - 2026-09-20

First release.

### Added

- **Payroll engine** — run preview, payslip provenance, per-run statutory rule
  loading, run cancellation and paid-run reversal, payment files, journal
  preview, and an operational overview.
- **Statutory services** — EPF, SOCSO, EIS, and PCB calculation; statutory
  export files; payslip PDFs; EA form generation.
- **Attendance** — QR kiosk check-in with multi-use expiring tokens, Face ID
  (WebAuthn) check-in, geofencing, office-network binding with
  learn/warn/enforce modes, self-healing auto-absent marking, audited
  corrections, per-employee summaries, and CSV export.
- **Auth & security** — JWT sessions with refresh cookies and device/IP
  tracking, TOTP 2FA enforced for privileged roles, passkeys, Google OAuth2
  account linking, Cloudflare Turnstile bot protection, per-route and
  per-session rate limiting, and a user-groups permission layer.
- **Audit trail, employee management, portal, multi-company & i18n** —
  credential/workflow audit trail, bulk employee import, self-service portal,
  multi-company switching, four-locale i18n (`en`, `ms`, `zh-CN`, `zh-TW`), and
  production automation.

### Notes

- Requires PostgreSQL 19 Beta 2 (native `uuidv7()`); PostgreSQL 18 is supported
  only under the documented AWS RDS 18.4 compatibility exception.
- Bundled statutory rule rows are unverified academic fixtures: production
  payroll fails closed, and automatic PCB stays disabled until the calculator
  passes LHDN computerised-MTD conformance.

[0.2.0]: https://github.com/siewong007/payroll-system/releases/tag/v0.2.0
[0.1.0]: https://github.com/siewong007/payroll-system/releases/tag/v0.1.0
