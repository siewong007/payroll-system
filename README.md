<div align="center">

![Payroll System logo](frontend/public/branding/payrollmy-lockup-light.svg)

# Payroll System

**A full-stack payroll, attendance, statutory compliance, and HR workflow platform for Malaysian SMEs.**

[![CI](https://img.shields.io/github/actions/workflow/status/siewong007/payroll-system/ci.yml?label=CI&style=flat-square)](https://github.com/siewong007/payroll-system/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust)](backend/Cargo.toml)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=white)](frontend/package.json)
[![Version](https://img.shields.io/badge/version-0.2.0-blue?style=flat-square)](backend/Cargo.toml)
[![Last Commit](https://img.shields.io/github/last-commit/siewong007/payroll-system?style=flat-square)](https://github.com/siewong007/payroll-system/commits)

</div>

## Project Overview 📌

Payroll System (`PayrollMY`) is an academic and portfolio-grade full-stack platform modeling Malaysian SME payroll and HR administration workflows. It combines employee lifecycle management with leaver archiving, monthly payroll calculation and four-eyes approvals, statutory contribution modeling (EPF, SOCSO, EIS, LINDUNG 24 JAM, PCB, Form EA, Form E/CP8D), merit/demerit scoring, QR/WebAuthn/geofenced/network-bound/device-bound attendance tracking, per-staff shift scheduling and weekly Excel roster import, employee self-service, a localized Help Centre, installable PWA & Web Push notifications, reporting, and production host-ops automation.

Built as a React single-page application / PWA backed by a Rust Axum API and PostgreSQL 19 Beta 2 database, it requires independent legal, tax, and security verification before adoption with live organizational data.

## Documentation Index 📚

Each document type lives in a single canonical file:

| Document                                                             | Purpose                                                                                                         |
| -------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| [docs/architecture.md](docs/architecture.md)                         | System context, backend layering, background workers (`workers.rs`), RBAC, PWA/Web Push & invariants            |
| [docs/database.md](docs/database.md)                                 | PostgreSQL 19 Beta 2 policy, clean baseline (`0001`–`0002`), forward migrations (`1053`–`1064`), SQLx & backups |
| [docs/features.md](docs/features.md)                                 | End-to-end vs conditional capability catalogue and known limitations                                            |
| [docs/payroll.md](docs/payroll.md)                                   | Calculation engine, run lifecycle, statutory gate, permissions, and payroll test suites                         |
| [docs/launch-readiness-dec2026.md](docs/launch-readiness-dec2026.md) | Dec 2026 launch & 2027 transition controls, opening balances, DR drill, and external blockers                   |
| [docs/i18n.md](docs/i18n.md)                                         | Four-locale architecture (`en`, `ms`, `zh-CN`, `zh-TW`), formatters, terminology, and gates                     |
| [docs/legal.md](docs/legal.md)                                       | Terms of Use, bilingual EN/BM PDPA Notice (Act 709 / A1727), and 2026 Malaysian Statutory Guide                 |
| [ops/host/README.md](ops/host/README.md)                             | Host ops monitoring, alerting, encrypted off-host backups, restore drills, hardening & runbooks (AIC VPS)       |
| [AGENTS.md](AGENTS.md)                                               | Unified developer & AI coding agent handbook and CodeGraph workflow                                             |
| [CONTRIBUTING.md](CONTRIBUTING.md)                                   | Setup, architecture rules, SQLx cache regeneration, and PR checks                                               |
| [SECURITY.md](SECURITY.md)                                           | Vulnerability reporting, security controls, and prototype boundaries                                            |
| [CHANGELOG.md](CHANGELOG.md)                                         | Release history and unreleased changes                                                                          |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)                             | Community standards                                                                                             |

## Key Features ✨

| Area                      | Implemented capabilities                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Authentication & security | In-memory JWT access tokens, rotated `httpOnly` refresh cookies with reuse detection, `v4:` HKDF-SHA256 TOTP 2FA + O(1) backup recovery codes + code sign-in, globally unique WebAuthn passkeys, Google OAuth2, production fail-closed Turnstile, session revocation (`/account`), admin single-reveal 1-hour password reset links, mobile top-bar company switcher                                                                                                                                                                                                  |
| Roles & user groups       | 8 canonical roles (`super_admin`, `admin`, `manager`, `payroll_admin`, `hr_manager`, `finance`, `exec`, `employee`), additive company-scoped `user_groups`, capability-based `PermissionGuard` routing, `/admin/platform` 2FA policy & health console, `/admin/attendance-settings`                                                                                                                                                                                                                                                                                  |
| Employee management       | Employee CRUD, salary history with `change_type` classification, TP3 records, async CSV/XLSX bulk import (`202` + `/api/jobs/{id}`), portal account provisioning with forced first-login password rotation, admin-only leaver archive/restore (`archived_at`)                                                                                                                                                                                                                                                                                                        |
| Merit & demerit           | Company-scoped catalog (`manage_merit`), fixed/per-minute merits and demerits, monthly scores from a base of 100 with performance bands, printed Housekeeping & Receptionist hotel sheet, audited mark recording at `/merit`                                                                                                                                                                                                                                                                                                                                         |
| Payroll                   | Payroll overview dashboard (`/payroll`), Pay Intelligence (run variance forensics & exact forward/reverse gross-up simulator `/payroll/simulator`), preview with Minimum Wages Order 2024 (RM1,700) & statutory diagnostics, async run processing, four-eyes approval, cancellation, paid-run reversal, `taxable_gross` tracking, Jan–Nov opening balances with four-eyes reconciliation & staged side effects, external-verified import & `GET .../parallel-validate` comparator, 6 bank payment formats, 4 GL accounting exports                                   |
| Statutory payroll         | Effective-dated `statutory_rule_sets`, KWSP Third Schedule Parts A–F (incl. Oct 2025 2% foreign-worker Part F & s.43(1) age-75 cessation), PERKESO SOCSO, EIS (RM6,000 ceiling) & `LINDUNG 24 JAM` (SKBBK, effective `2026-06-01`), TP1 claims & CP38 directives, exports, Form EA, Form E summary & CP8D CSV; production PCB fails closed pending LHDN conformance                                                                                                                                                                                                  |
| Attendance & shifts       | Multi-use expiring QR kiosk attendance (`/kiosk#<secret>`) with decode-time reservation (`1045`) & 10 s rotation grace, WebCrypto ES256 device binding with staged key rotation (`1051`), EXIF-stripped verification photos, personal QR / kiosk camera / QR+Face ID check-in, 24h overnight check-out, geofencing, office-network binding, anomaly tracking, per-staff shift scheduling (`1046`–`1050`: fixed/flexible templates, overnight shifts, one-date off days, dated overrides, bulk planner, weekly Excel roster import), auto-absent catch-up, CSV export |
| Employee portal           | Self-service profile, payslip PDFs, leave requests, expense claims, overtime requests, team calendar, in-app notifications, and attendance history                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Approvals                 | Maker-checker leave, claims, overtime, and four-eyes payroll approval workbenches                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Documents & communication | Authorized uploads (`uploaded_files` + magic-byte & single-segment path guards, `404` on denial), expiry tracking, email/letter templates with retryable outbox, SSRF-hardened ICS calendar import                                                                                                                                                                                                                                                                                                                                                                   |
| PWA & Web Push            | Installable PWA (`manifest.webmanifest`, `sw.js`, `offline.html`, `OfflineBanner`), iOS/Android/desktop install & notification cards, RFC 8291/8292 VAPID Web Push delivery outbox (`push_subscriptions`, `push_outbox`, `/api/notifications/test-push`)                                                                                                                                                                                                                                                                                                             |
| Localization & UX         | Full four-locale support (`en`, `ms`, `zh-CN`, `zh-TW`), light/dark/system appearance & admin-restricted seasonal/CNY themes (`1062`–`1063`), translucent cards, global command palette (`⌘K`), client-side WASM PDF & QR Web Workers, localized Help Centre (`/help`, `/app/help`, `/portal/help`)                                                                                                                                                                                                                                                                  |
| Legal, PDPA & ops         | In-app `/terms`, `/privacy`, `/compliance` backed by [docs/legal.md](docs/legal.md), 7-year audit trail with automated daily PDPA retention purges, company backup/restore, PostgreSQL 19 Beta 2 migrations, CI/DR drill & `ops/host/` AIC VPS monitoring/off-host `rclone crypt` backups                                                                                                                                                                                                                                                                            |

## Tech Stack 🧰

| Layer                 | Technology                                                                                                                                                                                                                                                              |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Frontend / PWA        | React 19, TypeScript 7, Vite 8, Tailwind CSS 4, React Router 8, TanStack Query 5, i18next 27, Axios, Service Worker + Web Manifest                                                                                                                                      |
| Backend               | Rust 2024, Axum 0.8, Tokio, SQLx 0.9, Tower HTTP, `tower_governor`                                                                                                                                                                                                      |
| Database              | PostgreSQL 19 Beta 2 (native `uuidv7()`)                                                                                                                                                                                                                                |
| Auth, crypto & push   | JWT (HS256 via `aws_lc_rs`), bcrypt, AES-GCM TOTP 2FA, `httpOnly` cookies, WebAuthn (`webauthn-rs`), OAuth2, Turnstile, RFC 8291/8292 Web Push                                                                                                                          |
| Documents and exports | `printpdf`, `rust_xlsxwriter`, `calamine`, `zip`, `csv`, `lettre`                                                                                                                                                                                                       |
| DevOps                | Docker Compose, GitHub Actions (`main`/`master`), Caddy (`deploy/payrollmy-site.Caddyfile.example`), local verified nightly dumps, `ops/host/` (Grafana Alloy, fail2ban, `rclone crypt` off-host backups, monthly restore drills, `uptime.yml`) & unprivileged watchdog |

## Architecture

```mermaid
flowchart LR
    Browser["Browser / Employee PWA / Kiosk"] --> Frontend["React SPA & Service Worker\nVite dev server or host Caddy"]
    Frontend --> Api["Axum API\n/api/*"]
    Api --> Handlers["Handlers\nHTTP extraction & permission gates"]
    Handlers --> Services["Services\nBusiness workflows & transactions"]
    Services --> Repositories["Repositories & Read Models\nSQLx compile-time checked"]
    Repositories --> Postgres[("PostgreSQL 19 Beta 2")]
    Services --> Exports["PDF, CSV, XLSX & local uploads"]
    Services --> Delivery["SMTP outbox & Web Push outbox"]
    Background["Scheduled workers (workers.rs) & background_jobs"] --> Repositories
```

```text
Browser / PWA -> Vite proxy or Cloudflare + Host Caddy -> Axum /api -> handler -> service -> repository -> PostgreSQL
```

Handlers stay thin; business logic and transactions live in services; request-time SQL lives in repositories and read models. See [docs/architecture.md](docs/architecture.md) and [docs/database.md](docs/database.md).

### Production Deployment

GitHub Actions (`ci.yml` → `deploy.yml` / `deploy-backend.yml`) runs on `main` and `master`, rejects superseded commits, builds the Vite SPA to `/opt/payrollmy-site` (served by host Caddy behind Cloudflare, with non-Cloudflare API traffic rejected `403` via `deploy/deploy.sh`; reference frontend config in [deploy/payrollmy-site.Caddyfile.example](deploy/payrollmy-site.Caddyfile.example)), and ships a checksummed `linux/amd64` backend container image (`infra/Dockerfile`) to the AIC VPS alongside PostgreSQL 19 Beta 2. `deploy/payroll-backup.sh` keeps 14 verified local nightly `pg_dump` archives (with optional `age` encryption via `BACKUP_AGE_RECIPIENT`), `deploy/payroll-watchdog.sh` runs unprivileged from `/usr/local/libexec/payroll-watchdog.sh` (`/etc/payroll-watchdog.env`, `/var/log/payroll-watchdog`) to monitor `/api/health/ready` and disk usage, and [ops/host/](ops/host/README.md) (`host-ops.yml`, `uptime.yml`) adds free host monitoring, alerting, encrypted off-host backup sync (`rclone crypt`), monthly restore drills, Grafana Alloy log scrubbing, fail2ban, and staging pause/resume.

## Project Structure

```text
payroll-system/
├── backend/
│   ├── migrations/
│   │   ├── 0001_schema.sql      # canonical baseline schema (PostgreSQL 19 Beta 2)
│   │   ├── 0002_seed.sql        # reference defaults + prototype fixtures; no credentials
│   │   └── 1053–1064_*.sql      # immutable forward migrations (Code Setup, Pay Components, EA 1955, Statutory, HR Ops, Enterprise, Performance, Festive Themes, Security/Concurrency invariants)
│   ├── src/
│   │   ├── core/                # config, auth, permissions, Turnstile, SSRF & path guards, redaction
│   │   ├── handlers/            # thin Axum HTTP handlers
│   │   ├── models/              # DTOs and domain structs
│   │   ├── repositories/        # SQLx data access + reads/ projections
│   │   ├── routes/              # all /api route definitions
│   │   ├── services/            # business logic, statutory engine, email & push outbox
│   │   ├── workers.rs           # background retention, auto-absent, email/push outbox & upload sweep loops
│   │   └── tests/               # 31 backend unit, property, and integration test modules
│   ├── Cargo.toml
│   └── .sqlx/                   # committed offline query metadata
├── frontend/
│   ├── public/                  # manifest.webmanifest, sw.js, offline.html, icons/, branding/
│   └── src/
│       ├── api/                 # Axios API modules (shared client)
│       ├── components/          # reusable UI, PWA cards, OfflineBanner & layout shells
│       ├── context/             # AuthProvider, ThemeProvider & PwaProvider
│       ├── i18n/                # en, ms, zh-CN, zh-TW locales & serverErrorMap
│       ├── lib/                 # formatters, WebAuthn, PWA helpers, CSV & centralized ROUTES
│       ├── pages/               # route-level feature, admin, portal, help & legal screens
│       ├── tests/               # 53 Vitest component, parity & unit suites
│       └── types/               # TypeScript domain types
├── infra/                       # backend Dockerfile
├── deploy/                      # production Compose, Caddy example, deploy, backup & watchdog scripts
├── ops/host/                    # AIC VPS host monitoring, alerting, rclone crypt backups, restore drills & hardening
├── scripts/                     # i18n-scan, audit-ignore check, server error map, VAPID keygen, codegraph
├── docs/
│   ├── architecture.md          # living system architecture
│   ├── database.md              # PostgreSQL 19 policy, migrations & backup/restore guide
│   ├── features.md              # implemented feature catalogue & constraints
│   ├── payroll.md               # payroll engine, lifecycle, statutory gate & testing
│   ├── i18n.md                  # 4-locale workflow, terminology dictionary & CI gates
│   ├── launch-readiness-dec2026.md # Dec 2026 launch controls, DR drill & external blockers
│   └── legal.md                 # Terms of Use, bilingual PDPA Notice & 2026 Malaysian Statutory Guide
├── docker-compose.yml           # local PostgreSQL 19 Beta 2
├── AGENTS.md
├── CHANGELOG.md
├── CODE_OF_CONDUCT.md
├── CONTRIBUTING.md
├── LICENSE
├── README.md
└── SECURITY.md
```

## Installation Guide 🚀

### Prerequisites

- Docker and Docker Compose
- Rust stable toolchain (pinned in `rust-toolchain.toml` with `rustfmt` and `clippy`)
- Bun 1.3.14 (pinned in `.bun-version`)

### 1. Clone and Configure

```bash
git clone https://github.com/siewong007/payroll-system.git
cd payroll-system
cp .env.example .env
```

The root `.env` is shared by Docker Compose and the backend (`dotenvy` loads it automatically when running from `backend/`).

### 2. Start PostgreSQL and Run Backend & Frontend

```bash
docker compose up -d        # PostgreSQL 19 Beta 2 on 127.0.0.1:5434
```

Backend (terminal 1):

```bash
cd backend
cargo run                   # API on http://localhost:8080, auto-applies migrations
```

Frontend (terminal 2):

```bash
cd frontend
bun install
bun run dev                 # Vite on http://localhost:5173, proxies /api → :8080
```

Verify health:

```bash
curl http://localhost:8080/api/health
# ok
```

## Environment Variables

See [.env.example](.env.example) for full descriptions.

| Variable                                                                                        | Required           | Description                                                                                                     |
| ----------------------------------------------------------------------------------------------- | ------------------ | --------------------------------------------------------------------------------------------------------------- |
| `POSTGRES_DB`, `POSTGRES_USER`, `POSTGRES_PORT`, `POSTGRES_PASSWORD`                            | Local compose      | Local PostgreSQL 19 Beta 2 settings (default port `5434`)                                                       |
| `DATABASE_URL`                                                                                  | Backend            | PostgreSQL connection string                                                                                    |
| `DB_MAX_CONNECTIONS`                                                                            | Optional           | PostgreSQL pool max connections (defaults to `10`, clamped to `2..=50`)                                         |
| `JWT_SECRET`                                                                                    | Backend            | Secret used to sign HS256 JWTs                                                                                  |
| `TOTP_ENCRYPTION_KEY`                                                                           | Backend            | Dedicated AES key for stored TOTP 2FA secrets (must differ from `JWT_SECRET`)                                   |
| `JWT_EXPIRY_HOURS`                                                                              | Backend            | Access token lifetime in hours (defaults to `1`)                                                                |
| `RUST_ENV`, `RUST_LOG`, `LOG_FORMAT`                                                            | Optional           | `development`/`production` secret mode, tracing filter, `pretty` or `json` logs                                 |
| `SERVER_HOST`, `SERVER_PORT`                                                                    | Backend            | Backend bind host and port (`0.0.0.0:8080`)                                                                     |
| `FRONTEND_URL`, `API_PUBLIC_URL`                                                                | Backend / Optional | Allowed CORS origin & email/link base; optional split API origin for OAuth2 callback                            |
| `TRUST_PROXY_HEADERS`                                                                           | Optional           | Trust `X-Forwarded-For` / `X-Real-IP` only behind a sole reverse proxy (default `false`)                        |
| `CLIENT_IP_HEADER`                                                                              | Optional           | Single-address edge header (e.g. `cf-connecting-ip`) used when `TRUST_PROXY_HEADERS=true`                       |
| `TURNSTILE_SECRET_KEY`                                                                          | Optional / Prod    | Cloudflare Turnstile secret; unset skips in dev/CI, required in prod unless `ALLOW_UNCONFIGURED_TURNSTILE=true` |
| `ALLOW_UNCONFIGURED_TURNSTILE`                                                                  | Optional           | Defaults to `false`; explicit escape hatch allowing production startup without `TURNSTILE_SECRET_KEY`           |
| `WEBAUTHN_RP_ID`, `WEBAUTHN_RP_ORIGIN`                                                          | Backend            | WebAuthn relying party ID and origin URL                                                                        |
| `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`                                                      | Optional           | Google OAuth2 credentials                                                                                       |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM_EMAIL`, `SMTP_FROM_NAME` | Optional           | SMTP mail delivery settings                                                                                     |
| `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY`, `VAPID_SUBJECT`                                        | Optional           | Web Push VAPID keys (`bun scripts/generate-vapid-keys.mjs`; `mailto:` or `https://`)                            |
| `VITE_API_URL`, `VITE_TURNSTILE_SITE_KEY`                                                       | Optional frontend  | Split-origin API base URL and Turnstile public site key                                                         |

## Create the Initial Administrator

Fresh databases contain no demo users or default passwords. Once migrations have run, create the first company and `super_admin` account once:

```bash
cd backend
export BOOTSTRAP_COMPANY_NAME="Example Company Sdn Bhd"
export BOOTSTRAP_ADMIN_NAME="System Administrator"
export BOOTSTRAP_ADMIN_EMAIL="admin@example.com"
read -s BOOTSTRAP_ADMIN_PASSWORD && export BOOTSTRAP_ADMIN_PASSWORD
cargo run --bin bootstrap_admin
unset BOOTSTRAP_ADMIN_PASSWORD
```

## API Endpoint Overview 🔌

All backend routes live in `backend/src/routes/mod.rs` under `/api`. Most endpoints require `Authorization: Bearer <access-token>`.

| Module                      | Representative endpoints                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Health                      | `GET /api/health`, `GET /api/health/ready`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Auth & 2FA                  | `POST /api/auth/login`, `POST /api/auth/login/code`, `POST /api/auth/2fa/verify`, `POST /api/auth/refresh`, `POST /api/auth/logout`, `PUT /api/auth/change-password`, `PUT /api/auth/switch-company`                                                                                                                                                                                                                                                                                                                                      |
| Passkeys, OAuth2 & sessions | `POST /api/auth/passkey/register/begin`, `POST /api/auth/passkey/discoverable/begin`, `GET /api/auth/oauth2/providers`, `GET /api/auth/oauth2/google/callback`, `GET/DELETE /api/auth/sessions`                                                                                                                                                                                                                                                                                                                                           |
| Admin, platform & groups    | `GET/POST /api/admin/companies`, `GET/POST /api/admin/users`, `POST /api/admin/users/{id}/{2fa/reset,password-reset-link}`, `GET/PUT /api/admin/platform/{2fa-policy,attendance-method}`, `GET /api/admin/platform/health`, `GET/POST /api/user-groups`, `GET /api/auth/permissions/matrix`                                                                                                                                                                                                                                               |
| Employees & imports         | `GET/POST /api/employees`, `GET/PUT/DELETE /api/employees/{id}`, `POST /api/employees/{id}/{archive,unarchive}`, `GET /api/employees/{id}/salary-history`, `POST /api/employees/{id}/tp3`, `GET/POST /api/employees/{id}/{tp1-claims,cp38-directives}`, `POST /api/employees/import/{validate,confirm}`                                                                                                                                                                                                                                   |
| Merit & demerit             | `GET/POST /api/merit/items`, `PUT/DELETE /api/merit/items/{id}`, `POST /api/merit/template`, `GET/POST /api/merit/entries`, `DELETE /api/merit/entries/{id}`, `GET /api/merit/summary`                                                                                                                                                                                                                                                                                                                                                    |
| Background jobs             | `GET /api/jobs/{id}` (polls async payroll processing and bulk employee imports)                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Payroll & entries           | `GET /api/payroll/overview`, `POST /api/payroll/preview`, `POST /api/payroll/run` (`202`), `GET/POST /api/payroll/opening-balances`, `POST /api/payroll/opening-balances/{id}/reconcile`, `POST /api/payroll/runs/import-external`, `GET /api/payroll/runs/{id}/parallel-validate`, `GET /api/payroll/runs/{id}`, `PUT /api/payroll/runs/{id}/{submit-approval,approve,return,lock,cancel,reverse}`, `GET /api/payroll/runs/{id}/{payment-file,journal-preview}`, `GET/POST /api/payroll/entries`                                         |
| Portal & uploads            | `GET /api/portal/profile`, `GET /api/portal/payslips`, `GET/POST /api/portal/leave/requests`, `GET/POST /api/portal/claims`, `GET/POST /api/portal/overtime`, `POST /api/uploads`, `GET /api/uploads/{filename}`                                                                                                                                                                                                                                                                                                                          |
| Notifications & Web Push    | `GET /api/notifications`, `GET /api/notifications/count`, `PUT /api/notifications/read-all`, `GET /api/notifications/push-config`, `POST/DELETE /api/notifications/subscriptions`, `POST /api/notifications/test-push`                                                                                                                                                                                                                                                                                                                    |
| Approvals                   | `GET /api/approvals/pending-count`, `GET/POST /api/approvals/{leave,claims,overtime}`, `PUT /api/approvals/{leave,claims,overtime}/{id}/{approve,reject,cancel}`                                                                                                                                                                                                                                                                                                                                                                          |
| Attendance, kiosk & network | `POST /api/attendance/qr/generate`, `POST /api/attendance/kiosk/{qr,check-in}`, `POST /api/attendance/check-in/qr/claim`, `POST /api/attendance/check-in/{qr,qr-face-id,face-id/begin}`, `POST /api/attendance/personal-qr`, `POST /api/attendance/check-out`, `GET /api/attendance/devices`, `POST /api/attendance/devices/{challenge,enroll}`, `POST /api/attendance/devices/{id}/{approve,revoke}`, `GET/PUT /api/attendance/security-settings`, `GET /api/attendance/{summary,export,anomalies}`, `GET/POST /api/attendance/networks` |
| Calendar, teams & shifts    | `GET/POST /api/calendar/holidays`, `POST /api/calendar/import-ics`, `GET/POST /api/teams`, `GET/PUT /api/work-schedules/default`, `GET/POST /api/shift-templates`, `GET /api/employee-shifts`, `PUT /api/employee-shifts/off-days`, `POST /api/employee-shifts/bulk/{preview,publish}`, `GET /api/employee-shifts/import/template`, `POST /api/employee-shifts/import/{preview,publish}`, `GET/POST /api/geofence/locations`                                                                                                              |
| Documents, email & reports  | `GET/POST /api/documents`, `GET/POST /api/email/templates`, `POST /api/email/send`, `GET /api/dashboard/summary`, `GET /api/reports/{payroll-summary,leave,claims,statutory,ea-form,form-e}`, `GET /api/reports/statutory/{epf,socso,eis,pcb,lindung-24h,cp8d}-export`, `GET /api/audit-logs`, `GET /api/audit-logs/filters`, `GET/POST /api/admin/backup/{export,import}`                                                                                                                                                                |

## Legal, Privacy (PDPA) & Malaysian Statutory Compliance ⚖️

All legal and compliance documentation lives in [docs/legal.md](docs/legal.md) and is rendered in-app at `/terms`, `/privacy`, and `/compliance`:

- **[Terms and Conditions of Use](docs/legal.md#part-i-terms-and-conditions-of-use)** — Employer (Data Controller) and User obligations under Malaysian law.
- **[Privacy Policy & Bilingual PDPA Notice](docs/legal.md#part-ii-privacy-policy-and-pdpa-notice)** — bilingual English & Bahasa Malaysia Section 7 notice aligned with the _Personal Data Protection Act 2010 (Act 709)_ and _Personal Data Protection (Amendment) Act 2024 (Act A1727)_ (DPO governance, 72-hour data breach notification, data portability, WebAuthn biometric boundary, Web Push disclosures, and retention schedules).
- **[2026 Malaysian Statutory Compliance Guide](docs/legal.md#part-iii-malaysian-statutory-compliance-guide-2026)** — maps _Employment Act 1955_ (+ May 2025 Sabah/Sarawak alignment), _Minimum Wages Order 2024_ (RM1,700/month), _EPF Act 1991_ Third Schedule Parts A–F (incl. Oct 2025 2% foreign-worker Part F & s.43(1) age-75 cessation), _PERKESO Act 4 & Act 800_ (RM6,000 ceiling), _Income Tax Act 1967_ (YA 2025/2026 reliefs, Form EA, MyTax e-PCB Plus), and _HRD Corp Act 612_.

## Roadmap and Future Improvements 🗺️

- **LHDN & Official Statutory Schedules:** Import verified official 2026 KWSP (Parts A–F) and PERKESO (RM6,000 ceiling, foreign-worker & _Lindung 24 Jam_) schedules, complete LHDN computerised-MTD conformance vectors (incl. TP1 monthly relief claims), and add employee-level PERKESO entry-age/prior-contribution fields.
- **Malaysian Statutory Filings & HR Depth:** Add automated HRD Corp (Act 612) levy booking lines on payroll runs, year-end leave carry-forward batch UI, and leave-type tenure bands (UI/API workflows for Form E/CP8D, opening balances, TP1/CP38, CP22/CP22A, batch & portal EA forms, HRD Corp export, document/probation compliance alerts, payroll-group & pay-component CRUD, and offboarding final-settlement previews are already implemented).
- **API & Testing Tooling:** Publish and drift-check an OpenAPI 3.1 contract with generated TypeScript types, and add external error-monitoring integration.
- **Scale & Ops:** Add kiosk/geofence-site recording on attendance records, off-cycle supplemental payroll runs, and distributed job leases for multi-replica deployments.

## Limitations

- Distributed under the [MIT License](LICENSE) as an academic/portfolio system; independent legal, tax, and security verification is required before live organizational adoption.
- Bundled `0002_seed.sql` statutory rows are unverified academic fixtures; production payroll fails closed until official KWSP/PERKESO schedules are verified and automatic PCB passes LHDN conformance.
- SMTP email, Google OAuth2, WebAuthn origins, Cloudflare Turnstile, and VAPID Web Push require environment-specific configuration.
- "Face ID" attendance uses device-local W3C WebAuthn assertions and is not a server-side facial recognition service.
- File uploads reside on the API container's local disk rather than external object storage, and in-process background jobs assume a single active API instance.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening an issue or pull request, and run the unified checks from the repo root:

```bash
bun install                 # installs Husky + lint-staged pre-commit hooks
bun run format:check
bun run lint                # cargo clippy, eslint, and i18n-scan --ci
bun run typecheck
bun run test                # backend cargo test + frontend Vitest suite
bun run test:e2e            # isolated full-stack Playwright E2E suite (Postgres + API + browser)
bun run build
```

## License

Licensed under the [MIT License](LICENSE).
