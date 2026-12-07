# Payroll module

This document covers the implemented payroll subsystem — domain boundaries, calculation engine, run lifecycle, statutory rules, permissions, schema invariants, and test coverage. Read alongside [features.md](features.md), [database.md](database.md), and [legal.md](legal.md).

## Domain boundaries and read models

Payroll consumes operational records owned elsewhere without re-owning them:

| Module                  | Owns                                                            | Payroll touches it for                                           |
| ----------------------- | --------------------------------------------------------------- | ---------------------------------------------------------------- |
| Employees               | Identity, employment dates, department, bank, statutory numbers | Run population, payment-file fields, department cost allocation  |
| Attendance / scheduling | Shifts, clock-in/out, breaks, exceptions, OT records            | Approved / derived OT hours as an earnings input                 |
| Leave                   | Requests, approvals, balances, paid/unpaid classification       | Approved unpaid leave as a deduction and statutory-base offset   |
| Claims                  | Claim records and approvals                                     | Approved claims as reimbursement lines (outside gross/statutory) |
| Accounting              | GL, journals, payables, reconciliation                          | Balanced journal **preview** only (no ledger posting)            |

Request flow: `handlers/payroll.rs` (thin, permission-gated) → `services/payroll_service.rs` / `payroll_lifecycle_service.rs` / `services/payroll_engine/` → `repositories/` + `repositories/reads/` → PostgreSQL.

Read-model modules:

- `repositories/reads/payroll.rs` — run-scoped projections for bulk engine prefetch, item summaries, payment-file rows, and department totals.
- `repositories/reads/payroll_overview.rs` — powers `GET /api/payroll/overview` (`/payroll` dashboard): committed current-period totals (`processed | pending_approval | approved | paid`), prior-period variance, status pipeline counts, 12-period trend, department split, 5 recent runs, and live `action_queue` checks (pending lifecycle actions, unprocessed staged entries, missing DOB/group/bank/statutory IDs/resignation dates).
- `repositories/reads/reports.rs` — period and department aggregations reused across reports and overview.

### Pay Intelligence (`services/payroll_intelligence_service.rs`)

- **Payroll Run Variance Forensics** (`GET /api/payroll/runs/{id}/variance`, `Permission::ViewPayroll`) — compares a committed run against the prior baseline run (`find_previous_baseline_run` & `list_run_items_for_variance`) in `PayrollVarianceModal`, breaking down gross, net, employer cost, statutory legs (EPF, SOCSO, EIS, PCB), headcount changes, joiners/leavers, and top employee movers.
- **Exact Compensation & Reverse Gross-Up Simulator** (`POST /api/payroll/simulate`, `Permission::ViewPayroll`, routed at `/payroll/simulator`) — uses live `StatutoryTables`, KWSP Third Schedule Parts A–F (including >RM20,000 formula when full <RM20k bands exist, failing closed otherwise), SOCSO/EIS RM6,000 ceilings, LINDUNG 24h, and LHDN PCB brackets to support both forward gross-to-net modeling and binary-search reverse net-to-gross solving.
- **HRDF & Schedule 2 precision fixes** — `hrdf_liable_rows` uses `BOOL_AND(pi.hrdf_wage IS NOT NULL)` so persisted snapshots keep their exact levy while legacy rows without `hrdf_wage` compute from liable wages × `rate_percent`; `pcb_calculator` applies exact rational ceiling and LHDN Schedule 2 Step 2 anti-over-withholding clamping.

## Calculation engine (`services/payroll_engine/`)

`services/payroll_engine/` is the sole payroll calculator.

### Money and precision

- All money values are integer **sen** (`bigint` / `i64`) end to end — never `f64`.
- Quantities (hours, days, divisors) use `rust_decimal::Decimal`, serialized as strings (`serde-with-str`).
- Rounding funnels through `round_sen`; machine-readable statutory/payment CSV exports use `csv_helpers::sen_to_plain_rm` with formula neutralization.

### Execution structure

1. `RunPeriod::resolve` — resolves period bounds in the **company's validated IANA timezone**.
2. `gather_run_inputs` — bulk prefetches eligible employees in the payroll group, overlapping recurring allowance windows, staged `payroll_entries`, approved overtime/claims/unpaid leave, prior YTD figures (including `taxable_gross`), and a single `StatutoryTables` snapshot (`services/statutory_tables.rs`).
3. `compute_payslip` — **pure** per-employee calculation over `BulkPayrollData` and `StatutoryTables`:
   - Prorated basic salary (`EA 1955 s.18B` calendar days) and prorated overlapping recurring allowances (with YTD `tax_exempt_cap_sen` exemptions enforced by `pay_components`).
   - Overtime (`EA 1955 s.60I` 26-day ORP, `effective_hours_per_day`, and `1.5×`/`2.0×`/`3.0×` day-type multipliers).
   - Claims reimbursements (paid on top of net; excluded from gross and statutory bases).
   - Unpaid-leave deductions (reducing EPF/SOCSO/EIS and PCB taxable bases while keeping contracted gross visible).
   - **EPF** (`epf_service`): KWSP Third Schedule Parts `A`–`F` & age-75 cessation (`s.43(1)`), excluding overtime (`s.2`).
   - **SOCSO & EIS** (`socso_service`, `eis_service`): includes overtime, clamped at the **RM6,000/month** ceiling (`600_000` sen), supporting foreigner schemes and `socso_prior_contributor` / `eis_prior_contributor` eligibility rules for ages 55–59 and 57–59.
   - **LINDUNG 24 JAM (SKBBK)** (`lindung_24h_service`): effective `2026-06-01`, employee-borne, no upper age cap, mandatory for foreign workers (`employees_lindung_24h_foreigner_check` prohibits `lindung_24h_opted_out = true` for foreigners), voluntary opt-out for citizens/PRs.
   - **HRDF Levy** (`hrdf_levy`): per-employee statutory wage & company-borne HRD Corp levy snapshot when `hrdf_enabled` is active.
   - **PCB** (`pcb_calculator`): tracks `taxable_gross` (excluding unpaid leave and non-taxable/exempt-capped allowances, plus monthly `bik_monthly_sen` & `vola_monthly_sen`), LHDN Schedule 2 bonus/commission differential and `K_t` cap, 5-sen ceil rounding, RM10 minimum PCB threshold, combined EPF+life RM350 cap, non-resident 30% flat withholding (`!is_tax_resident`), spouse rebate, self/spouse/child disability & 18+ higher-education reliefs, Zakat offset, `tp1_relief_ytd` (opening + validated `employee_tp1_claims` with catalog annual caps), active `employee_cp38_directives`, and YTD + TP3 accumulation.
4. `process_payroll` / `process_payroll_inner_with_dimensions` — computes **all** employees before persisting any row (so errors surface together with zero partial writes), then calls `persist_payslip` to write `payroll_items` and `payroll_item_details`. Separates wage period (`period_year`/`period_month`), `pay_date`, `tax_year` (defaults to `pay_date` year), and `(contribution_year, contribution_month)`.
5. `preview_payroll` / `preview_payroll_with_dimensions` (`POST /api/payroll/preview`) — executes the exact same computation without persisting, returning per-employee projections plus `blocking` (`unreconciled_opening_balances`, etc.) and `warnings` (`cross_year_payment`, `missing_date_of_birth`, `epf_category_override`, `below_minimum_wage` under _Minimum Wages Order 2024_ RM1,700/month, `missing_earlier_period`, `missing_bank_account`) diagnostics.

### Explainability and traceability

Every payslip stores itemized `payroll_item_details` lines (`GET /api/payroll/runs/{run}/items/{emp}/breakdown`), and every run records a `calculation_snapshot` capturing the verified rule-set IDs and overtime configuration used at computation time. Approved `overtime_applications`, `claims`, `leave_requests`, and staged `payroll_entries` (`overtime_application_id`, `leave_request_id`) trace directly to the run and revert atomically if a run is deleted, cancelled, or reversed.

## Run lifecycle and workflows

```text
draft → processing → processed → pending_approval → approved → paid
                       └──────────────┬──────────────────┘
                                  cancelled
```

| Transition       | From → To                                   | Permission           | Notes                                                                                                   |
| ---------------- | ------------------------------------------- | -------------------- | ------------------------------------------------------------------------------------------------------- |
| Process          | — → `processing` → `processed`              | `ManagePayrollDraft` | Enqueued via `background_jobs` (`202 Accepted` + `GET /api/jobs/{id}`); one active run per group/period |
| Submit           | `processed` → `pending_approval`            | `SubmitPayroll`      | Records `submitted_by`                                                                                  |
| Approve          | `pending_approval` → `approved`             | `ApprovePayroll`     | Four-eyes check: approver ≠ preparer and ≠ submitter                                                    |
| Return           | `pending_approval` → `processed`            | `ApprovePayroll`     | Reopens run for controlled PCB adjustments                                                              |
| Lock / Mark paid | `approved` → `paid`                         | `MarkPayrollPaid`    | Sets `locked_*` timestamps and enables portal payslip visibility                                        |
| Cancel           | `draft`/`processed` → `cancelled`           | `ManagePayrollDraft` | Preparer withdrawal with mandatory reason (≤500 chars); blocked if a later committed run exists         |
| Cancel (review)  | `pending_approval`/`approved` → `cancelled` | `ApprovePayroll`     | Approver cancellation with mandatory reason; reverts staged entries/claims atomically                   |
| Reverse          | `paid` → `cancelled`                        | `ApprovePayroll`     | Finance reversal (`PUT /api/payroll/runs/{id}/reverse`) with mandatory reason; reverts staged inputs    |
| Delete           | `draft`/`processed` → removed               | `ManagePayrollDraft` | Hard delete of pre-submission run; reverts staged inputs                                                |

- **Immutability**: `approved` and `paid` runs reject PCB or line mutations; cancelled runs remain for auditability and are exempt from `payroll_runs_one_active_period`, allowing immediate re-runs.
- **Period dimensions (`wage period` vs `pay_date` vs `tax_year` vs `contribution_year/month`)**: `payroll_runs` distinguishes earned `(period_year, period_month)`, cash `pay_date` (used via `StatutoryTables::load_on_for_tax_year` for statutory rate selection alongside income-tax `tax_year`), income-tax `tax_year` (defaulting to `pay_date` year for YTD, PCB, Form EA, Form E, and CP8D), and statutory remittance `(contribution_year, contribution_month)` (defaulting to `(period_year, period_month)` for EPF/SOCSO/EIS/LINDUNG 24h exports). Annual leave encashment is excluded from EPF/SOCSO/EIS statutory wages.
- **External-verified import & parallel-run validation**: While automatic PCB remains gated (`pcb_calculator_status <> 'enabled'`), `POST /api/payroll/runs/import-external` records externally calculated runs (`calculation_mode = 'external_verified'`) with SHA-256 evidence, atomically consumes matching staged entries/claims/OT via `consume_staged_inputs`, validates monetary bounds (`0..=MAX_MONEY_SEN`) and arithmetic, blocks post-import `update_item_pcb` mutation, and enforces the standard four-eyes submit → approve workflow. `GET /api/payroll/runs/{id}/parallel-validate` runs a non-destructive engine comparison against stored figures.
- **Opening balances & YTD migration (P0)**: `payroll_opening_balance_batches` and `employee_opening_balances` import Jan–Nov (`as_of_month` `1..=11`) cumulative figures with exact 12-field control-total verification, immutable JSON evidence, staged TP1/TP3/CP38/leave side effects (`employee_opening_balances.staged_side_effects`, `1052`) until four-eyes reconciliation (`imported_by <> reconciled_by`), draft batch discard (`DELETE /api/payroll/opening-balances/{id}`), unreconciled-draft blocking, and clean `tax_year` boundaries.
- **Outputs**: Bank salary-payment files (`GET /api/payroll/runs/{id}/payment-file`, `MarkPayrollPaid`, audited without account numbers) across 6 formats (`csv`, `maybank_m2e`, `cimb_bizchannel`, `public_bank`, `rhb_reflex`, `duitnow_bulk`, optional `value_date` & `bank_originator_code`), balanced GL journal preview & multi-system GL exports (`GET /api/payroll/runs/{id}/gl-export` supporting `csv`, `autocount`, `sql_accounting`, `xero` mapped via `pay_components.gl_account_code`), Unicode TTF (`NotoSans`) payslip PDFs (`payslip_pdf_service` with logo, configurable `payslip_mask_sensitive` masking, `ic_last6` AES-256 PDF password encryption, per-employee download & outbox email dispatch `POST /api/payroll/runs/{id}/email-payslips`), statutory preflight (`GET /api/reports/statutory/preflight`) & official portal formats (`statutory_export_service`: KWSP `iakaun`, PERKESO `assist`, LHDN `ecp39`, LHDN `epraisi`, HRD Corp `etris`), official Borang EA Sections A–F (`ea_form_service`) & Form E cover PDF (`GET /api/reports/form-e-pdf`), and 30-day CP22/CP22A filing queue (`GET /api/reports/cp22-queue`).

## Statutory rules and fail-closed gate

EPF, SOCSO, EIS, LINDUNG 24 JAM, and PCB/MTD are table-driven, effective-dated with mandatory finite end dates (`statutory_rule_sets_verified_finite_end_check`), and versioned in `statutory_rule_sets` (`source_version`, `source_sha256`). See [legal.md#part-iii-malaysian-statutory-compliance-guide-2026](legal.md#part-iii-malaysian-statutory-compliance-guide-2026) and [launch-readiness-dec2026.md](launch-readiness-dec2026.md) for statutory rates, controls, and open production blockers.

- **Fail-closed posture**: Seeded rows in `0002_seed.sql` are `status = 'prototype'` academic fixtures. Production payroll refuses to run without verified, non-overlapping rule sets covering the effective date across `epf`, `socso`, `eis`, `pcb`, and (from `2026-06-01`) `lindung_24h`, and automatic PCB remains disabled (`platform_settings.pcb_calculator_status <> 'enabled'`) until the calculator passes LHDN computerised-MTD conformance. Verified 2026 rule sets expire cleanly on `2026-12-31` and fail closed for `2027` until verified 2027 schedules are imported.
- **Age & category rules**: `epf_service::derive_category_for` derives Parts `A`–`F` (including Oct 2025 2%+2% foreign-worker Part F) and `EXEMPT` at age 75+ (`s.43(1)`), honoring explicit `employees.epf_category` overrides (`NULL` default). `socso_service` and `eis_service` enforce the RM6,000 ceiling and fail closed on missing DOB, ages 55–59 (SOCSO), ages 57–59 (EIS), and foreign-worker PERKESO schemes lacking entry-age history.

## Permissions and separation of duties

The authoritative permission matrix lives in `backend/src/core/permission.rs`; the frontend reads `user.permissions` only for UI gating.

| Permission               | Held by                                                 | Gates                                                                 |
| ------------------------ | ------------------------------------------------------- | --------------------------------------------------------------------- |
| `view_payroll`           | `payroll_admin`, `finance`, `super_admin`               | Overview, runs list/detail, items, breakdown, run audit logs          |
| `manage_payroll_draft`   | `payroll_admin`, `super_admin`                          | Preview/run, staged entries, delete, PCB edit, cancel draft/processed |
| `submit_payroll`         | `payroll_admin`, `super_admin`                          | Submit run for approval                                               |
| `approve_payroll`        | `finance`, `super_admin`                                | Approve, return, cancel pending/approved, reverse paid                |
| `mark_payroll_paid`      | `finance`, `super_admin`                                | Mark paid/lock, payment-file CSV export, journal preview              |
| `view_salary_history`    | `payroll_admin`, `hr_manager`, `finance`, `super_admin` | Employee salary history endpoint                                      |
| `view_statutory_exports` | `payroll_admin`, `finance`, `super_admin`               | EPF, SOCSO, EIS, PCB exports and Form EA                              |

Invariants enforced by tests: `admin`, `manager`, and `exec` hold **no** payroll permissions; conflicting preparation/employee-write (`submit_payroll`, `manage_payroll_draft`, `manage_employees`, `import_employees`) and financial approval/payment (`approve_payroll`, `mark_payroll_paid`) capabilities cannot coexist in a role or effective `user_group` grants; backup restores reset `pending_approval` runs back to `processed`; and portal payslips are scoped to the caller's linked `employee_id` and visible only after approval/payment.

## Testing

Backend test suites under `backend/src/tests/` (run with `cargo test` with `DATABASE_URL` and `JWT_SECRET`):

- `payroll_tests` — engine correctness, proration, OT, claims, `taxable_gross`, population, and DB-free `proptest` / golden vectors
- `payroll_lifecycle_tests` — submit, approve, return, lock, cancel, paid-run reversal, and re-run after cancel
- `statutory_tests` — EPF Parts A–F & age 75 cessation, SOCSO/EIS RM6,000 ceiling & fail-closed guards, PCB brackets/bonus/zakat
- `export_and_report_tests` — statutory CSV/CP39 formatting, formula neutralization, and EA form golden checks
- `launch_readiness_tests` — finite-end 2026 vs fail-closed 2027 rules, LINDUNG 24 JAM age/foreigner guards, P0 Jan–Nov opening balances + Dec payroll + EA/Form E/CP8D + Jan 2027 cross-year reset, external-verified import, and parallel-run comparator
- `wave3_payroll_statutory_tests` — recurring allowances CRUD & YTD tax-exempt caps, TP1 catalog/caps/delete, statutory preflight & official portal formats, 6 bank payment formats & 4 GL accounting exports, Unicode/masked/AES-256 PDF decrypt verification, Borang EA Sections A–F, Form E PDF, CP22/CP22A queue, payslip email dispatch, and company payroll settings RBAC
- `audit_remediation_and_intelligence_tests` — Pay Intelligence variance forensics & reverse gross-up simulation alongside Wave 5 backup tenant-isolation checks
- `approval_flow_tests`, `route_auth_tests`, `route_inventory_tests`, `schema_invariant_tests`, and `security_hardening_tests` — four-eyes separation, permission gates, backup/worker invariants, and DB constraints

Frontend Vitest suites cover `PayrollPreview.test.tsx`, `PayrollIntelligence.test.tsx`, `Wave3PayrollUi.test.tsx`, `Csv.test.ts`, `Roles.test.ts`, and `ApiModulesExtended.test.ts`.
