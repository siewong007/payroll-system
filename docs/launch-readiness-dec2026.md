# December 2026 Production Launch & 2027 Statutory Readiness Record

**Last updated:** 2026-12-05  
**Target initial payroll cycle:** December 2026  
**Status:** **CONDITIONAL HOLD ON AUTOMATIC PAYROLL** — HR, attendance, leave, and approvals are ready for controlled production use; **automatic payroll MUST NOT be declared production-ready** until all external blockers in Section 1 are cleared and signed off.

---

## 1. Production Acceptance Gate & Unresolved External Blockers

In accordance with the launch governance policy, payroll processing cannot be declared production-ready until every acceptance criterion below is satisfied:

| Acceptance Criterion                                 | Engineering Control in Repo                                                                                                                                                                                                          | Current Status / External Blocker                                                                                                                                                                                                                                                                                                     |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Applicable 2026 statutory rules verified             | `statutory_rule_sets` finite-end constraint (`effective_to IS NOT NULL`), fail-closed `0002_seed.sql` academic fixtures, `LINDUNG 24 JAM` (`lindung_24h`) schema & calculator                                                        | **EXTERNAL BLOCKER:** Bundled `0002_seed.sql` schedules remain unverified academic fixtures. Official 2026 KWSP, PERKESO SOCSO, EIS, and LINDUNG 24 JAM (SKBBK, effective 1 June 2026) schedules must be imported with `source_url`, `source_version`, `source_sha256`, finite `effective_to`, and independent verification sign-off. |
| LHDN computerised-MTD verification & 2027 transition | `platform_settings.pcb_calculator_status` fails closed unless `'enabled'`; `2027` fails closed until verified 2027 `statutory_rule_sets` are imported                                                                                | **EXTERNAL BLOCKER:** Contact LHDN regarding late-2026 verification eligibility and the 2027 computerised-MTD verification process; validate official LHDN 2026 testing questions/conformance vectors in `backend/src/tests/fixtures/pcb_regression_vectors.json` before enabling automatic PCB.                                      |
| Opening balances independently reconciled            | P0 Jan–Nov 2026 batch importer (`payroll_opening_balance_batches`), 12-field control totals, four-eyes reconciliation (`imported_by <> reconciled_by`), immutable JSON evidence (`raw_source_json`), TP1/TP3/CP38/leave migration    | **OPERATIONAL STEP AT CUTOVER:** Finance/payroll operations must import and complete second-reviewer reconciliation of Jan–Nov 2026 YTD opening balances before running or importing December 2026 payroll.                                                                                                                           |
| Payroll regression tests pass                        | `statutory_tests`, `payroll_tests`, `payroll_lifecycle_tests`, `export_and_report_tests`, and `launch_readiness_tests`                                                                                                               | **READY (internal fixtures):** Suite enforces finite-end statutory gates, LINDUNG 24h rules, Jan–Nov opening balance + Dec payroll + 12-month EA/Form E/CP8D continuity, cross-year Jan 2027 reset, and external import / parallel validation. Official conformance vectors remain external.                                          |
| Approval & audit controls functional                 | Four-eyes approval on payroll runs and opening balance reconciliation; transactional audit logs; capability RBAC (`admin`/`manager`/`exec` denied payroll writes)                                                                    | **READY:** Verified in code and backend test suite.                                                                                                                                                                                                                                                                                   |
| Encrypted database backup & restoration demonstrated | `scripts/verify-backup-restore.sh` (`pg_dump --format=custom`, `age` encryption, clean `pg_restore` drill) + CI `backend-dr-drill` job                                                                                               | **READY:** Verified locally against PostgreSQL 19 Beta 2 and enforced in GitHub Actions CI.                                                                                                                                                                                                                                           |
| Material security risks resolved or mitigated        | `rsa 0.10.0`, `libsqlite3-sys 0.40.0`, `0` unignored vulnerabilities in `cargo audit`; `bun audit --audit-level=moderate` clean; `1052_security_hardening.sql` landed; `chrono`/`chrono-tz` governed by `.github/audit-ignores.json` | **PENDING FINAL 2026-12-28 REVIEW:** Complete the final pre-production advisory review by **28 December 2026** before the non-extending **31 December 2026** deadline.                                                                                                                                                                |
| First payroll calculation independently validated    | Non-destructive `GET /api/payroll/runs/{id}/parallel-validate` comparator + `POST /api/payroll/runs/import-external`                                                                                                                 | **EXTERNAL BLOCKER:** Independent December 2026 parallel-run comparison and finance/tax sign-off against officially supported external payroll software must be completed and archived before final payment release.                                                                                                                  |

### Contingency Path While Automatic PCB Gate Remains Closed

HR, attendance, leave, and maker-checker approval workflows may enter production independently of automatic payroll calculation. While `platform_settings.pcb_calculator_status <> 'enabled'` or before LHDN computerised-MTD sign-off completes:

1. Compute December 2026 figures using an LHDN-verified external calculator or verified payroll software.
2. Record and review the reconciled Jan–Nov 2026 opening balances via the P0 opening balance batch workflow.
3. Record the December 2026 run via `POST /api/payroll/runs/import-external` (`calculation_mode = 'external_verified'`), preserving `external_source_system`, `external_source_sha256`, and `external_review_notes` while atomically retiring matching staged inputs via `consume_staged_inputs`.
4. Complete standard four-eyes submission, approval, bank payment CSV generation, GL journal preview, and statutory/EA/Form E/CP8D exports on the imported run.
5. Whenever candidate statutory tables are loaded in staging, run `GET /api/payroll/runs/{id}/parallel-validate` against the imported run to inspect employee-by-employee statutory variances without modifying live run records.

---

## 2. Statutory Compliance & Period-Dimension Design

Implemented in [0001_schema.sql](../backend/migrations/0001_schema.sql) and `backend/src/services/`:

- **Finite-end statutory rule sets:** `statutory_rule_sets_verified_finite_end_check` enforces `status <> 'verified' OR effective_to IS NOT NULL`. Verified 2026 rule sets expire on `2026-12-31` and cannot silently remain active on `2027-01-01` or later dates.
- **Fail-closed fixtures preserved:** `0002_seed.sql` prototype rows remain unverified; `statutory_rules::require_all_verified` and `require_verified` continue to block automatic payroll without verified, non-overlapping tables and `pcb_calculator_status = 'enabled'`.
- **PERKESO LINDUNG 24 JAM (SKBBK):** Implemented in `lindung_24h_rates`, `lindung_24h_rates.rs`, and `lindung_24h_service.rs`:
  - Returns `0` prior to `2026-06-01` (`LINDUNG_24H_EFFECTIVE_FROM`).
  - Applies employee-borne contributions on covered dates with no upper age cap.
  - Enforces mandatory coverage for foreign workers (`employees_lindung_24h_foreigner_check` in Postgres + `employee_service` and `lindung_24h_service` guards reject `residency_status = 'foreigner'` with `lindung_24h_opted_out = true`).
  - Credits GL account `2115` (`LINDUNG 24 JAM (SKBBK) payable`) in `payroll_service::journal_preview` and exports dedicated monthly remittance CSV via `GET /api/reports/statutory/lindung-24h-export`.
- **Period dimensions (`wage period` vs `pay_date` vs `tax_year` vs `contribution_year/month`):**
  - `payroll_runs` separates `(period_year, period_month)` (wage period), `pay_date`, `tax_year` (defaults to `pay_date` year on LHDN payment/cash basis for YTD, PCB annualisation, Form EA, Form E, and CP8D), and `(contribution_year, contribution_month)` (defaults to wage period year/month for EPF/SOCSO/EIS/LINDUNG 24h remittance exports).
  - Concurrent run serialization locks `(company_id, tax_year)` (`acquire_tax_year_lock`), and previews emit a `cross_year_payment` warning when `tax_year != period_year` (e.g., December 2026 wages paid in early January 2027).

---

## 3. Opening Balances & YTD Migration (P0)

Implemented in [opening_balance_service.rs](../backend/src/services/opening_balance_service.rs) and `backend/src/repositories/opening_balances.rs`:

1. **Batch import (`POST /api/payroll/opening-balances`):** Accepts Jan–Nov (`as_of_month IN 1..=11`) cumulative figures (basic, allowances, bonus, commission, overtime, unpaid leave deduction, non-taxable pay, gross, taxable gross, EPF/SOCSO/EIS employee & employer, LINDUNG 24h employee, PCB/MTD, CP38, Zakat, net pay, TP1 relief YTD), optional TP3 prior-employer figures, active CP38 arrears directives, leave balance entitlements/taken/carried forward, and `raw_source_json`. Validates exact 12-field `control_totals` against row sums before saving a `draft` batch with SHA-256 source digest, `employee_opening_balances.staged_side_effects` (`1052`), and audit log entry.
2. **Engine guard:** Unreconciled `draft` opening balance batches for a `tax_year` block payroll preview (`unreconciled_opening_balances`), engine processing, and external payroll import until reconciled or superseded.
3. **Four-eyes reconciliation (`POST /api/payroll/opening-balances/{id}/reconcile`):** Requires `ApprovePayroll` permission from a reviewer other than `imported_by`, verifies no later committed runs exist after `as_of_month` for `(company_id, tax_year)`, supersedes any previous reconciled batch for the tax year, applies staged TP3/CP38/leave side effects, and transitions the batch to `reconciled`.
4. **Continuity & Jan 2027 reset:** Reconciled opening balances seed Dec 2026 `payroll_engine` YTD/TP1 accumulations and combine with committed Dec runs in Form EA (`ea_form_service`, including pre-December leavers), Form E summaries (`GET /api/reports/form-e`), and CP8D CSV exports (`GET /api/reports/statutory/cp8d-export`), without pulling 2026 balances into `tax_year = 2027`.
5. **CP38 & TP1 support:** Employee TP1 tax relief claims (`POST/GET /api/employees/{id}/tp1-claims`) and CP38 directives (`POST/GET /api/employees/{id}/cp38-directives`, `DELETE .../deactivate`) integrate with PCB computation, CP39 column 6 output, GL account `2135` (`CP38 tax arrears payable`), Form EA, and CP8D.

---

## 4. Security Advisory Management & Deadlines

Reviewed direct and transitive graphs for `sqlx` (`0.9.1`), `webauthn-rs` (`0.6.2`), and workspace crates prior to launch:

- **Resolved advisories (`cargo audit` reports `0` vulnerabilities across Workspace/Lockfile; `bun audit --audit-level=moderate` enforced in CI):**
  - Updated `rsa` to `0.10.0` (via `crypto-glue 0.2.3`) for `webauthn-rs` public-key signature verification (resolves `RUSTSEC-2023-0071`; `webauthn-rs` does not perform RSA private-key decryption in server validation).
  - Updated `libsqlite3-sys` to `0.40.0` (resolves `RUSTSEC-2026-0459`; `sqlx` in this codebase enables only the `postgres` backend feature).
  - Removed all CVE ignores from `.github/workflows/ci.yml`, `backend/deny.toml`, and `.github/audit-ignores.json`.
- **Non-extending advisory governance (`.github/audit-ignores.json` + `scripts/check-audit-ignores.mjs`):**
  - `chrono` (`RUSTSEC-2026-0543`, `unmaintained`, no known CVE) and `chrono-tz` (`RUSTSEC-2026-0555`, `unmaintained`, no known CVE) carry mandatory review date **`2026-12-28`** and hard deadline **`2026-12-31`** with `auto_extend: false`.
  - CI script `node scripts/check-audit-ignores.mjs` fails automatically if any ignore/review deadline expires or sets `auto_extend: true`.

---

## 5. Encrypted Backups & Automated Disaster-Recovery Drill

- **Script:** [scripts/verify-backup-restore.sh](../scripts/verify-backup-restore.sh) executes end-to-end against PostgreSQL 19 Beta 2:
  1. Applies migrations (`0001_schema`..latest) into a clean source database and seeds realistic December 2026 tenant/statutory/opening-balance/run records.
  2. Captures deterministic schema & row SHA-256 fingerprint.
  3. Runs `pg_dump --format=custom --no-owner --no-acl`, verifies plaintext archive TOC (`pg_restore --list`), encrypts with an ephemeral `age` X25519 identity, confirms raw ciphertext is rejected by `pg_restore`, decrypts, restores with `pg_restore --single-transaction --exit-on-error` into a clean target database, recomputes the fingerprint (must match byte-for-byte), and verifies surviving launch check constraints.
- **CI enforcement:** GitHub Actions job `backend-dr-drill` in `.github/workflows/ci.yml` installs `age` and `sqlx-cli` and runs `./scripts/verify-backup-restore.sh` against a `postgres:19beta2-alpine` container on every push/PR.

---

## 6. Operational Milestones & Deferred Post-Launch Backlog

### Operational Milestones

- **December 2026:** Final security advisory review completed by **2026-12-28** (before **2026-12-31** cutoff); HR/attendance/leave live; Jan–Nov 2026 opening balances reconciled under four-eyes; December 2026 payroll executed via LHDN-verified external calculation import or verified statutory rules after parallel-run sign-off.
- **January 2027:** December 2026 statutory remittances (KWSP, PERKESO SOCSO/EIS/LINDUNG 24h, LHDN CP39 using `(contribution_year=2026, contribution_month=12)`); clean `tax_year = 2027` YTD reset; import & verify official **2027** statutory rule sets before unlocking January 2027 automatic payroll.
- **February 2027:** Generate and issue **2026 Form EA** (`ea_form_service`, verifying combined Jan–Nov opening balances + December committed runs and pre-December leavers).
- **March 2027:** Generate and verify **2026 Form E** summary and **CP8D** submission CSV (`GET /api/reports/form-e`, `GET /api/reports/statutory/cp8d-export`).

### Intentionally Deferred Until After First Successful Payroll Cycle

Per the December 2026 engineering priority order, structural refactoring without direct launch necessity was deferred:

- Automated OpenAPI/TypeScript schema code generation (TS interfaces are modularized under `frontend/src/types/`).
- Completed ahead of schedule (prior audit): modular file decomposition of `services/payroll_engine/`, `services/attendance_service/`, `ApprovalsPage.tsx`, `CalendarPage.tsx`, and other large modules.
