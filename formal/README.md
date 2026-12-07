# Formal Verification Artifacts

This directory houses formal specifications and instructions for verifying critical domain invariants alongside our Rust `proptest` and TypeScript `fast-check` suites.

## Kani Bounded Model Checking (Rust)

Kani harnesses live inline behind `#[cfg(kani)] mod kani_proofs` in the production modules:

- `backend/src/core/permission.rs` — exhaustively proves over all 256 subsets of `ALL_ROLES` (`mask: u8`) that `filter_group_permissions_for_roles` never grants platform-only capabilities or `ManageCompanyGroups`, restricted non-payroll roles (`admin`, `manager`, `exec`, `employee`) and empty role sets never gain payroll permissions via groups, `exec`-only users remain strictly read-only, and non-`super_admin` monotonic group ceilings hold.
- `backend/src/services/pcb_calculator.rs` — verifies PCB progressive-tax monotonicity, exact rational ceiling + 5-sen rounding bounds (`>= ceil(remaining_tax / rem)`), monotonic non-decreasing response in `remaining_tax`, and integer overflow freedom.
- `backend/src/services/epf_service.rs` — verifies EPF statutory contribution bounds, non-negativity across residency/age/category paths, KWSP Part A 13% bonus proviso, and `ceil_ringgit_from_rate` next-Ringgit ceiling invariants (`>= exact`, `< exact + 100`, `val % 100 == 0`).
- `backend/src/services/shift_rules.rs` — verifies Employment Act 1955 s.60A shift normal/OT splits, 104h/month ceiling checks, and zero-duration boundary handling.

Run locally with Kani installed:

```bash
cd backend
cargo kani --tests
```

The workspace configures `[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ["cfg(kani)"] }` in `backend/Cargo.toml` so `cargo clippy --all-targets` passes cleanly without warnings.

## TLA+ Protocol Specifications

TLC specs in `formal/tla/` model concurrent state machines that cannot be exhaustively explored by single-process unit tests:

- `PayrollLifecycle.tla` / `PayrollLifecycle.cfg` — enforces segregation of duties (`submitter != approver`), models `ReturnForChanges` and `ReversePaid`, and proves chronological cancellation/reversal (`ChronologicalCancellation`).
- `RefreshTokenRotation.tla` / `RefreshTokenRotation.cfg` — models `passwordVersion`, `ChangePassword`, and unified-TX `AttemptLoginWithVersion`, proving stale passwords never issue active tokens (`StalePasswordCannotIssueToken`), token reuse revokes the family, and archived users retain zero active sessions.
- `BackgroundJobLease.tla` / `BackgroundJobLease.cfg` — models fenced `HeartbeatRenew` and `CompleteFenced`, proving fenced lease epochs prevent stale workers from corrupting reaped jobs (`StaleWorkerCannotCorruptState`).
- `AttendanceDeviceRotation.tla` / `AttendanceDeviceRotation.cfg` — proves pending key rotation keeps at most one approved ECDSA P-256 key active and check-out always closes open breaks.

Run with TLC (`tla2tools.jar`):

```bash
java -cp tla2tools.jar tlc2.TLC -config formal/tla/PayrollLifecycle.cfg formal/tla/PayrollLifecycle.tla
```
