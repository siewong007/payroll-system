# Security Policy

## Supported Versions

This project is an academic and portfolio-oriented prototype. Security fixes are handled on the active integration branches (`main` / `master`) unless a separate release branch is explicitly maintained.

| Version           | Supported                           |
| ----------------- | ----------------------------------- |
| `main` / `master` | Yes                                 |
| Other branches    | No, unless stated by the maintainer |

## Reporting a Vulnerability

Please do not open a public GitHub issue for a suspected security vulnerability.

Report security concerns privately to the repository maintainer with:

- A clear description of the issue.
- Steps to reproduce, if available.
- Affected endpoint, file, or workflow.
- Potential impact and suggested mitigation, if known.

## Security Scope

Examples of issues worth reporting:

- Authentication or authorization bypass.
- Exposure of payroll, employee, or company data.
- Insecure token, cookie, or session behavior.
- SQL injection, command injection, or path traversal.
- Unsafe file upload, download, or Web Push endpoint behavior.
- Secrets committed to the repository.

## Out of Scope

- Reports based only on missing production hardening for a local academic prototype.
- Vulnerabilities requiring access to a developer's local machine.
- Denial-of-service findings without a practical exploit path.
- Dependency warnings without a reachable security impact.

## Local Development Secrets

- Do not commit real `.env` files and rotate any secret that is accidentally committed.
- Use strong, distinct values for `JWT_SECRET`, `TOTP_ENCRYPTION_KEY` (never reuse `JWT_SECRET`), `VAPID_PRIVATE_KEY`, database passwords, OAuth2 credentials, Turnstile keys, and SMTP credentials.
- `AppConfig::validate_production_secrets` fails closed on short (<32 chars) or placeholder (e.g. `.env.example`) secrets, invalid `CLIENT_IP_HEADER` names, and missing or Cloudflare dummy test `TURNSTILE_SECRET_KEY` values when `RUST_ENV=production` or `FRONTEND_URL` uses HTTPS (unless `ALLOW_UNCONFIGURED_TURNSTILE=true` is explicitly set).
- Treat payroll, banking, NRIC/passport, and employee health/claim data as sensitive personal data under the Malaysian **Personal Data Protection Act 2010 / (Amendment) Act 2024**, even in test scenarios.

## Implemented Security Controls

- **Session, Cookie & MFA Hardening:** Access tokens stay in memory only; refresh tokens rotate atomically with reuse detection via `httpOnly` cookies (`__Host-` prefix + strict `Path=/` on HTTPS, fail-closed on duplicate cookies) and SHA-256 hashes in PostgreSQL (`revoked_at` tracking). `AuthUser` re-hydrates live DB roles and rejects deactivated/archived/company-removed sessions. Passwords are capped at 72 UTF-8 bytes before bcrypt verification, failed login/step-up counters reserve attempts atomically under row locks (`FOR UPDATE`), and TOTP secrets use `v4:` HKDF-SHA256 + `user_id` AAD under `TOTP_ENCRYPTION_KEY` with atomic step anti-replay (`last_used_step`), HMAC-SHA256 backup-code lookup hashes, timing-equalized code login, `spawn_blocking` bcrypt verification, and passkey global uniqueness (`credential_id`). Password changes and resets revoke all active `user_sessions` and `refresh_tokens` in-transaction; `super_admin`-generated password reset links (`POST /api/admin/users/{id}/password-reset-link`) invalidate prior unused tokens, reveal the 1-hour URL once, and keep raw tokens out of audit logs and `Debug` output. OAuth2 logins exchange via cookie-backed `/auth/refresh`, bind `/authorize` state with an `httpOnly` cookie, and validate returned authorization origins on the frontend (`https://accounts.google.com/o/oauth2/*`).
- **RBAC, Payroll Integrity, Delegation & Maker-Checker Separation:** Platform-only privileges (`manage_users`, `manage_companies`, `manage_backups`, `manage_platform_settings`) are blocked from company-scoped `user_groups`; non-super-admins can delegate/modify only groups whose permissions they hold, and removing group members requires step-up authentication. Conflicting preparation/employee-write (`submit_payroll`, `manage_payroll_draft`, `manage_employees`, `import_employees`) and financial approval/payment (`approve_payroll`, `mark_payroll_paid`) capabilities cannot coexist; maker-checker and self-targeting guards enforce across payroll, TP1/CP38 opening balances (which stage side effects until batch reconciliation), merit entries, leave/claim/overtime approvals, and `employee` hierarchy edits. `manager` accounts cannot view `admin`/`super_admin` directory entries, sensitive dependent counts, or anyone with `archived_at` set across employee directories, documents, shifts, approvals, attendance devices, uploads, email logs, or Web Push outbox/subscriptions (`u.archived_at IS NULL` + active company membership). Audit logs enforce strict allowlist redaction on payroll entities and mask foreign `company_id` values. External-verified payroll imports validate monetary bounds (`0..=MAX_MONEY_SEN`) and arithmetic, and block post-import `update_item_pcb` mutation.
- **Anti-Buddy-Punching Attendance Controls:** Company-configurable WebCrypto ECDSA P-256 device binding (`employee_attendance_devices.key_algorithm = 'ES256'`, staged key rotation keeping the existing approved key active until HR approves replacement, durable first-device enrollment tracking across purges, 45 s session/cookie-bound challenges, and `device_cookie_changed` anomaly flagging), live EXIF/metadata-stripped verification photos (6-photo/employee/day cap, `7`–`90` day auto-purge), rotating short-lived kiosk (`30 s`, with decode-time `attendance_qr_token_claims` 30 s reservation and 10 s rotation grace capped at 45 s total life) and admin/personal pass (`60 s`, hashed `token_prefix`) QR tokens, kiosk camera photo-mode/network/archive enforcement, fail-closed Teredo/6to4 IPv6 handling in network `enforce` mode, `k >= 2` k-anonymity on learned network candidates, `httpOnly` browser marker cookie (`att_device_id`), and forensic anomaly detection (`attendance_service`).
- **Bot, Rate, Compression & Payload Controls:** Cloudflare Turnstile guards unauthenticated credential-free endpoints (`/auth/login`, `/auth/login/code`, `/auth/2fa/verify`, `/auth/forgot-password`, `/auth/reset-password`, `/auth/passkey/check`, `/auth/passkey/discoverable/begin`, `/auth/oauth2/google/authorize`) when enabled (fail-closed: `400` missing, `403` rejected, `502` upstream unreachable), paired with IP-keyed (`ClientIpKeyExtractor` normalized for IPv4-mapped IPv6 and `/64` prefixes, gated by `TRUST_PROXY_HEADERS` and optional `CLIENT_IP_HEADER`) and session-keyed (`SessionOrIpKeyExtractor`) `tower_governor` limiters with periodic pruning, `NoStorePredicate` compression suppression on `no-store` responses against BREACH, and explicit `DefaultBodyLimit` bounds on upload, import (including 4 MB Excel roster import), and attendance photo (`1 MB`) endpoints.
- **Authorized File Storage, Import Bounds & Path Containment:** Uploaded attachments and receipts are validated by extension (SVG excluded), 10 MB size cap, magic-byte inspection, and single-component path containment (`core::upload_path`), tracked per tenant in `uploaded_files`, and authorized per-user via reverse-reference ownership (`upload_service::read_authorized`, returning uniform `404` on denial with `Content-Disposition: attachment` for non-images; attendance verification photos cannot be attached to other tables). Excel imports inspect ZIP archives with decompressed size caps before parsing.
- **SSRF & Web Push Protection:** Calendar ICS URL imports (`core::http_client`) and Web Push endpoint deliveries (`push_service`) block loopback, private, link-local, ULA, CGNAT, multicast, and IPv4-mapped/compatible IPv6 ranges; ICS fetches disable redirects and cap responses at 2 MB / 500 events; Web Push payloads are RFC 8291 AES-128-GCM encrypted and RFC 8292 VAPID signed, auto-revoking `404`/`410` subscriptions.
- **PDPA Minimization & Retention:** Initial passwords are randomly generated (never derived from NRIC or defaults) and redacted from `email_logs` and structured logs (`core::redact::email`); attendance network learning never exposes `employee_id → IP` mappings; automated daily jobs enforce 7-year (`2,555`-day) audit retention alongside shorter purges for sessions, tokens, reset/challenge states, finished jobs, unreferenced uploads, email logs, push subscriptions/outbox, and network observations. See [docs/legal.md](docs/legal.md#part-ii-privacy-policy-and-pdpa-notice) for the **72-hour mandatory Data Breach Notification (Section 12B PDPA)** procedure.

## Known Prototype & Architectural Considerations

The repository requires independent organizational review before deployment with live employee data:

- **Application-Enforced Tenancy:** Tenant isolation is enforced by capability permissions, composite `(parent_id, company_id)` foreign keys, immutable `company_id` triggers, and company-scoped SQL predicates (verified by `route_inventory_tests` and `route_auth_tests`); PostgreSQL row-level security (`RLS`) is not enabled.
- **Kiosk Display URLs:** The public kiosk display route (`/kiosk#<secret>`, with legacy `/kiosk/:kioskKey` support) passes its revocable credential in the URL fragment, loads it into memory, and scrubs it immediately via `history.replaceState` so wall-mounted displays survive setup without leaking secrets in HTTP `Referer` headers or server logs; kiosk devices should still be physically secured and rotated if decommissioned.
- **Dependency & Pre-Production Advisory Review:** Pre-production audit verified `sqlx 0.9.1` compiles solely the PostgreSQL backend (`libsqlite3-sys` updated to `0.40.0`, resolving `RUSTSEC-2026-0459`) and `webauthn-rs 0.6.2` uses RSA strictly for public-key signature verification (`rsa` updated to `0.10.0` via `crypto-glue 0.2.3`, resolving `RUSTSEC-2023-0071`). Zero unignored CVEs remain in `cargo audit` or `bun audit`. Remaining upstream `unmaintained` warnings (`chrono` `RUSTSEC-2026-0543` and `chrono-tz` `RUSTSEC-2026-0555`) are tracked in [.github/audit-ignores.json](.github/audit-ignores.json) for final review by **2026-12-28** with a hard non-extending deadline of **2026-12-31**.
- **In-Process Background Workers:** Scheduled tasks coordinate across replicas via PostgreSQL advisory locks (`pg_try_advisory_lock`) and atomic `background_jobs` / `FOR UPDATE SKIP LOCKED` claiming, though execution occurs inside the API process rather than a separate worker tier.
- **Backup, Worker & Transport Hardening:** Backup restores enforce strict managed-upload-only URLs on claims/leave requests, `https://`-only links on documents/logos, `confine_existing_file` path verification prior to cleanup unlink, `1..=31` `unpaid_leave_divisor` bounds, statutory provenance preservation, automatic reset of restored `pending_approval` payroll runs back to `processed`, and archived-employee login exclusion. Background jobs serialize enqueueing under row locks with a process-wide semaphore cap, advisory locks are wrapped in panic-safe RAII drop guards, and production builds reject cleartext non-local `VITE_API_URL` targets. Host Caddy rejects non-Cloudflare origin traffic (`403`), host-ops workflows validate inputs and stream SQL without container `/tmp` staging, systemd units run under strict filesystem sandboxing, and Grafana Alloy scrubs JWT/Bearer/secret patterns before shipping logs.
- **Statutory Fail-Closed Gate:** Statutory rows shipped in `0002_seed.sql` are unverified academic fixtures. Production calculations fail closed unless source-linked EPF/SOCSO/EIS schedules are independently verified (`status = 'verified'`), and automatic PCB remains disabled until the calculator passes LHDN computerised-MTD conformance testing.

Fresh databases contain no demo organizations or known credentials. Create the initial administrator with `cargo run --bin bootstrap_admin` and unset its password environment variable immediately after use.
