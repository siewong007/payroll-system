# Formal Verification Artifacts

This directory houses formal specifications and instructions for verifying critical domain invariants alongside our Rust `proptest` and TypeScript `fast-check` suites.

## Kani Bounded Model Checking (Rust)

Kani harnesses live inline behind `#[cfg(kani)] mod kani_proofs` in the production modules:

- `backend/src/core/permission.rs` — verifies monotonic RBAC role ceilings, `filter_group_permissions_for_roles` exclusions (`exec`, `employee`, `manager`, platform permissions), and admin privilege-hiding across all 256 role subsets.
- `backend/src/services/pcb_calculator.rs` — verifies PCB progressive-tax monotonicity, 5-sen ceiling rounding bounds, and integer overflow freedom.
- `backend/src/services/epf_service.rs` — verifies EPF statutory contribution bounds and non-negativity across all residency, age, and contribution-option paths.
- `backend/src/services/shift_rules.rs` — verifies Employment Act 1955 s.60A shift normal/OT splits, 104h/month ceiling checks, and zero-duration boundary handling.

Run locally with Kani installed:

```bash
cd backend
cargo kani --tests
```

The workspace configures `[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ["cfg(kani)"] }` in `backend/Cargo.toml` so `cargo clippy --all-targets` passes cleanly without warnings.

## TLA+ Protocol Specifications

TLC specs in `formal/tla/` model concurrent state machines that cannot be exhaustively explored by single-process unit tests:

- `PayrollLifecycle.tla` / `PayrollLifecycle.cfg` — enforces segregation of duties (`submitter != approver`) and prevents out-of-order deletion/cancellation when downstream months depend on prior YTD state.
- `RefreshTokenRotation.tla` / `RefreshTokenRotation.cfg` — proves refresh token reuse revokes the entire token family and archived users never retain active sessions.
- `BackgroundJobLease.tla` / `BackgroundJobLease.cfg` — proves fenced worker lease epochs prevent stale workers from overwriting reaped jobs.
- `AttendanceDeviceRotation.tla` / `AttendanceDeviceRotation.cfg` — proves pending key rotation keeps at most one approved ECDSA P-256 key active and check-out always closes open breaks.

Run with TLC (`tla2tools.jar`):

```bash
java -cp tla2tools.jar tlc2.TLC -config formal/tla/PayrollLifecycle.cfg formal/tla/PayrollLifecycle.tla
```
