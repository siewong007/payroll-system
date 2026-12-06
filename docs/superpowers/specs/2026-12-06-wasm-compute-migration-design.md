# WASM Compute Migration Design Specification

**Date:** 2026-12-06  
**Status:** Phase 0–1 implemented (hardening in Phase 1.5); Phases 2–5A planned  
**Architecture:** Approach A — Split shared Cargo workspace crates (`backend/crates/*`) + per-domain lazy Web Workers (`frontend/src/wasm/`), progressive enhancement with server authority and automatic fallback.

---

## Executive Summary & Goals

The payroll system already pairs a pure-Rust Axum backend with a code-split React 19 / Vite 8 PWA deployed behind Cloudflare and Caddy on a single AIC VPS. Today, several CPU- and memory-intensive operations contend for VPS worker threads or ship heavy JavaScript decoders to mobile devices:

1. **VPS bottlenecks:** Synchronous `printpdf`/`lopdf` + ZIP batch renders (`PDF_RENDER_SEMAPHORE(4)` + `tokio::task::spawn_blocking`), `calamine`/`rust_xlsxwriter` workbook parsing and template generation, synchronous 100k-row attendance CSV exports, and repeated interactive payroll/offboarding/leave round-trips.
2. **Frontend bundle & main-thread jank:** Previously `vendor-qr` (`html5-qrcode`) was **359.9 KB** and ran JS ZXing decoding on the main thread when `BarcodeDetector` was unavailable (removed in Phase 1 in favor of `payroll-qr-wasm`, 18.6 KB brotli). Remaining client bottlenecks include `BackupPage.tsx` synchronous `JSON.parse()` on up to 100 MB archives, duplicated JS CSV/money/leave-eligibility logic, and server round-trips for letter previews, ICS parsing/exports, and what-if calculators.

This specification defines a **multi-phase (Phases 0–5A, plus optional 5B) progressive-enhancement migration** to WebAssembly (`wasm32-unknown-unknown`) built around three non-negotiable constraints:

- **Single source of truth:** Shared business logic (PDF layouts/encryption, XLSX parsing/validation/templates, and Malaysian statutory/payroll/leave/shift calculations) lives in pure Rust crates under `backend/crates/*`, compiled natively by `payroll-system` and to `wasm32` for the browser.
- **Zero initial PWA cost:** Initial landing pages load **0 KB** of WASM. Each domain loads its own `.wasm` module inside an isolated dedicated Web Worker only when a user opens that feature.
- **Server authority & seamless fallback:** Axum remains authoritative for payroll commits, statutory verification gates, auth/TOTP/bcrypt, audit logging, and email attachment rendering. Every browser WASM flow falls back automatically to the existing `/api/*` endpoint if `Worker`/`WebAssembly` is unavailable, blocked, or exceeds client batch memory limits.

---

## Section 1: Workload Audit, Priority Ranking & Non-Candidates

### 1.1 Ranked Migration Phases (Phases 0–5)

| Phase         | Domain & Target Features                                                                                                                                                                                                                                                                                 | Current Bottleneck                                                                                                                              | Migration Value (VPS + UX)                                                                                                                                                                                                 | Crate(s)                                                    |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| **Phase 0**   | **WASM Foundation** (`backend/Cargo.toml` workspace, `.cargo/config.toml`, `rust-toolchain.toml`, `scripts/build-wasm.sh`, CSP/Caddy/SW, `infra/Dockerfile`, `scripts/version.mjs`, CI/CD, `workerClient.ts`)                                                                                            | Implemented in working tree; initial workspace & worker client harness                                                                          | Prerequisite for all phases with 0 KB initial PWA impact                                                                                                                                                                   | Workspace + `frontend/src/wasm/`                            |
| **Phase 1**   | **Camera QR Scanner** (`QrScanSheet.tsx`, `AttendanceKioskPublic.tsx`)                                                                                                                                                                                                                                   | `vendor-qr` (`html5-qrcode`) was 359.9 KB and ran JS ZXing on the main thread on iOS Safari / Firefox                                           | Implemented in working tree (`18.6 KB` brotli). Removes `html5-qrcode`; uses native `BarcodeDetector` (0 KB WASM) with `quircs` worker fallback _(chosen over `rqrr` because `rqrr`'s `g2p` embeds a 64 KB table)_         | `payroll-qr-wasm` _(frontend-only)_                         |
| **Phase 1.5** | **WASM Foundation & QR Hardening** (`ci.yml`, `deploy.yml`, `sw.js`, `vite.config.ts`, `workerClient.ts`, `qrWorker.ts`, `useQrCameraScanner.ts`, `payroll-qr-wasm` `Quirc` reuse + `decode_qr_rgba`)                                                                                                    | Uncommitted CI `download-artifact` bug, silent fallback death when WASM disabled/blocked, shared-worker abort leak, main-thread RGBA→luma loop  | Makes Phase 0–1 production-safe, CI-green (with `wasm-pack test --headless --chrome`), eliminates 512 KB/frame WASM churn + 2.6M px/s main-thread pixel loop, and hardens SW `.wasm` caching                               | Hardens Phase 0 + `payroll-qr-wasm`                         |
| **Phase 2**   | **PDF & Batch EA ZIP Rendering** (`pdf_helpers.rs`, `payslip_pdf_service.rs`, `ea_form_service.rs`, `cp22_service.rs`, `EmployeeTaxRecordsSection.tsx`)                                                                                                                                                  | #1 VPS CPU/RAM spike — `printpdf`/`lopdf` + `generate_batch_ea_zip` + `generate_bulk_payslips` contend on `PDF_RENDER_SEMAPHORE(4)`             | Highest VPS offload. Eliminates month-end/year-end VPS stalls; streams progress in UI; keeps ~1.1 MB NotoSans TTFs as Vite-hashed cached assets; enables opt-in offline payslip/EA re-render                               | `payroll-pdf` (shared) + `payroll-pdf-wasm`                 |
| **Phase 3**   | **Unified Spreadsheets, Exports & ICS** (`employee_import_service/`, `shift_schedule_service/import.rs`, `OpeningBalanceImportModal`, `ImportExternalPayrollModal`, `csv_helpers.rs`, `statutory_export_service.rs`, 6 Bank + 4 GL formats, 100k-row Attendance CSV, ICS)                                | `calamine` zip-bomb checks and `rust_xlsxwriter` template generation run on VPS; bad uploads fail after 4–20 MB upload; JS CSV/ICS duplication  | Instant (<100 ms) pre-upload diagnostics, `.xlsx` support in Opening Balances & External Payroll, zero-VPS templates, unified formula-neutralized CSV/statutory/bank/GL/attendance exports, and offline ICS preview/export | `payroll-spreadsheet` (shared) + `payroll-spreadsheet-wasm` |
| **Phase 4**   | **Pure Payroll, Statutory, Offboarding, Leave & Shift Calculation Core** (`payroll_engine/`, `pcb/epf/socso/eis/lindung_24h`, `statutory_tables.rs`, `offboarding_service.rs`, `leave_rules.rs` + `calculate_prorated_days`, `shift_rules.rs` + `build_compliance_warnings`, GL balancer, parallel diff) | Interactive payroll previews, manual PCB overrides, what-if final settlement, working-day counts & EA 1955 shift checks require VPS round-trips | Sub-5 ms interactive payroll/offboarding/OT previews, instant EA 1955 shift-roster & leave eligibility checks (eliminating portal-vs-report drift), exact `i64` sen + `Decimal` parity                                     | `payroll-calc` (shared) + `payroll-calc-wasm`               |
| **Phase 5A**  | **Streaming Backup Archive Inspector** (`backup_service/import/validate.rs`, `BackupPage.tsx`)                                                                                                                                                                                                           | `BackupPage.tsx` runs `file.text()` + synchronous `JSON.parse()` on main thread for up to 100 MB archives                                       | Eliminates multi-second browser UI freeze & 200–400 MB JS heap spikes via streaming worker metadata/row-cap/attendance-config validation in <50 ms (~1 MB RAM) before upload                                               | `payroll-backup-inspect` + `payroll-backup-wasm`            |
| **Phase 5B**  | **Optional Live Letter Composer Preview** (`email_service/templates.rs`, `LettersPage.tsx`)                                                                                                                                                                                                              | `/api/email/preview` server round-trip for 13 merge vars + `ammonia` HTML sanitization                                                          | Instant 0 ms live split-pane template preview with guaranteed `ammonia` XSS parity (gated on `<= 180 KB` brotli budget; server always re-sanitizes on save/send)                                                           | `payroll-letter` + `payroll-letter-wasm` _(optional)_       |

### 1.2 Verified Crate Compatibility (`backend/Cargo.lock`)

Inspection of `backend/Cargo.lock` confirms every core compute crate already uses pure-Rust internals compatible with `wasm32-unknown-unknown`:

| Crate (`backend/Cargo.lock`) | Relevant Transitive Dependencies                                                       | `wasm32-unknown-unknown` Notes                                                                                                             |
| ---------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| `printpdf 0.13.0`            | `allsorts-azul`, `flate2`, `image`, `lopdf`, `getrandom 0.4.3`, `wasm-bindgen`, `time` | Pure Rust; already declares `wasm-bindgen` support. Must pass font & logo `&[u8]` slices instead of calling `std::fs::read`.               |
| `lopdf 0.47.0`               | `aes`, `cbc`, `ecb`, `sha2`, `md-5`, `flate2`, `getrandom 0.4.3`, `rand 0.10.4`        | Pure Rust AES-256 PDF encryption (zero OpenSSL/C deps). Replace `aws_lc_rs::rand::fill` in `pdf_helpers.rs` with `getrandom::fill`.        |
| `calamine 0.39.0`            | `quick-xml`, `zip`, `encoding_rs`, `fast-float2`                                       | Pure Rust `Cursor<&[u8]>` parsing.                                                                                                         |
| `rust_xlsxwriter 0.104.0`    | `zip`                                                                                  | Pure Rust. Enable `wasm` feature or pass explicit dates instead of system clock defaults.                                                  |
| `zip 9.8.2`                  | `crc32fast`, `flate2`, `getrandom 0.4.3`                                               | Pure Rust when `default-features = false, features = ["deflate"]` (avoids C `bzip2`/`zstd` sys crates).                                    |
| `rust_decimal 1.43.0`        | `arrayvec`, `num-traits`, `serde`, `serde_json`                                        | Pure Rust fixed-point decimal; preserves exact sen rounding (`checked_round_sen`).                                                         |
| `time 0.3.55`                | `deranged`, `num-conv`, `time-core`, `time-macros`                                     | Pure Rust date arithmetic. Pass `today: Date` / `now` explicitly into shared crates rather than calling OS wall-clock helpers on `wasm32`. |
| `csv 1.4.0`                  | `csv-core`, `itoa`, `ryu`, `serde_core`                                                | Pure Rust RFC-4180 reader/writer.                                                                                                          |

Required compatibility & extraction rules for `wasm32-unknown-unknown`:

- Replace `aws_lc_rs::rand::fill` in `backend/src/services/pdf_helpers.rs` (`generate_pdf_owner_password` and `encrypt_pdf_aes256`) with `getrandom::fill` (backed by `aws-lc-rs`/OS RNG natively and Web Crypto `crypto.getRandomValues` via `getrandom_backend="wasm_js"` in the browser).
- Inject font bytes (`NotoSans-Regular.ttf`, `NotoSans-Bold.ttf`, optional CJK bytes) and optional logo bytes via a `PdfAssets` struct rather than reading `std::fs` paths inside shared rendering code.
- **Decouple `sqlx::FromRow` and `AppError`:** Shared `crates/payroll-*` crates must use pure `serde` DTOs and lightweight `thiserror` error enums (never depend on `sqlx`, `axum`, or `tokio`).
- **Keep `jiff` (`tzdb-bundle-always`) OUT of WASM crates:** Pass explicit `today: time::Date` / `now` and pre-resolved local timestamps from JS `Intl.DateTimeFormat` or server snapshots rather than bundling IANA TZDB or calling `OffsetDateTime::now_utc()` / `SystemTime::now()` on `wasm32`. Enable `rust_xlsxwriter`'s `wasm` feature (or explicit document timestamps) in `payroll-spreadsheet`.

### 1.3 Explicit Non-Candidates (Do NOT Migrate to WASM)

| Component / Feature                                                                                                                                    | Rationale for Staying Out of WASM                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `frontend/src/components/ui/FestiveAmbientLayer.tsx`                                                                                                   | Canvas 2D draw calls (`arc`, `fill`, `stroke`) must cross the JS–WASM boundary every particle per frame; FFI marshalling loses to JIT JS for 60–120 particles. Use JS `OffscreenCanvas` (or native SwiftUI/Compose per `docs/festive-themes-native-roadmap.md`) if ever needed.               |
| `frontend/src/components/attendance/LivePhotoCaptureModal.tsx` & `backend/src/services/attendance_service/photo.rs`                                    | Browser `canvas.toDataURL('image/jpeg')` already hardware-encodes and strips EXIF. Backend `photo.rs` must still strip JPEG/PNG/WebP metadata server-side as defense-in-depth for direct/tampered API requests.                                                                               |
| WebCrypto device binding (`lib/deviceKey.ts`) & WebAuthn (`lib/webauthn.ts`, `QrFaceIdStepModal.tsx`)                                                  | Hardware-backed non-extractable `CryptoKey` in IndexedDB and platform authenticators cannot live in WASM linear memory; moving them would weaken security.                                                                                                                                    |
| QR code display generation (`qrcode` 23 KB raw / ~8 KB gzipped JS chunk)                                                                               | Already lazy-loaded only on QR display routes (`QrPanel`, `AttendanceKioskPublic`, `PersonalKioskPassModal`), renders in <1 ms, and `qrcodegen` in WASM saves nothing while delaying kiosk boot.                                                                                              |
| Authoritative payroll commits, statutory verification gates, auth/bcrypt/TOTP/WebAuthn, audit logs, backup restore writes, bulk payslip email dispatch | Must remain server-authoritative in Axum + PostgreSQL for LHDN/KWSP/PERKESO/PDPA integrity and security.                                                                                                                                                                                      |
| DOM/React-bound UI, `DataTable`, `GeofenceMapPicker.tsx`, `Intl`/`i18next`, `axios`, `serverErrorMap.ts` (97 KB)                                       | React layout, browser ICU/CLDR, and HTTP networking gain nothing from WASM (`serverErrorMap.ts` should eventually migrate to structured error codes from `AppError`, not WASM regexes).                                                                                                       |
| Multi-threaded WASM (`SharedArrayBuffer` / `wasm-bindgen-rayon`)                                                                                       | Requires `Cross-Origin-Embedder-Policy: require-corp`, which conflicts with Cloudflare Turnstile (`frame-src https://challenges.cloudflare.com`) and Google OAuth avatars (`*.googleusercontent.com`). Independent single-threaded Web Workers provide non-blocking concurrency without COEP. |

---

## Section 2: Workspace, Build Pipeline, CSP/Caddy & Worker Architecture (Phase 0)

### 2.1 High-Level Architecture

```mermaid
flowchart LR
    subgraph Workspace["Cargo Workspace (backend/Cargo.toml)"]
        CorePDF["crates/payroll-pdf"]
        CoreSheet["crates/payroll-spreadsheet"]
        CoreCalc["crates/payroll-calc"]
        WasmQR["crates/payroll-qr-wasm"]
        WasmPDF["crates/payroll-pdf-wasm"]
        WasmSheet["crates/payroll-spreadsheet-wasm"]
        WasmCalc["crates/payroll-calc-wasm"]
        API["payroll-system (Axum API)"]
    end

    CorePDF --> API
    CoreSheet --> API
    CoreCalc --> API

    CorePDF --> WasmPDF
    CoreSheet --> WasmSheet
    CoreCalc --> WasmCalc

    WasmQR -->|"wasm-pack --target web"| GenQR["qrWorker.ts + .wasm"]
    WasmPDF -->|"wasm-pack --target web"| GenPDF["pdfWorker.ts + .wasm + external NotoSans TTFs"]
    WasmSheet -->|"wasm-pack --target web"| GenSheet["spreadsheetWorker.ts + .wasm"]
    WasmCalc -->|"wasm-pack --target web"| GenCalc["calcWorker.ts + .wasm"]

    subgraph Browser["Browser / Employee PWA"]
        UI["React 19 UI + workerClient.ts"]
        UI -->|"lazy load on demand"| GenQR
        UI -->|"lazy load on demand"| GenPDF
        UI -->|"lazy load on demand"| GenSheet
        UI -->|"lazy load on demand"| GenCalc
        UI -.->|"runWithFallback() on unsupported / cap / trap"| API
    end
```

### 2.2 Cargo Workspace Layout (`backend/Cargo.toml` Root)

`backend/Cargo.toml` becomes the Cargo workspace root rather than moving `Cargo.toml` to the repository root:

```toml
[workspace]
members = [".", "crates/*"]
default-members = ["."]
resolver = "3"

[workspace.package]
version = "0.2.0"
edition = "2024"

[profile.wasm-release]
inherits = "release"
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

Keeping the workspace rooted at `backend/` preserves `backend/Cargo.lock`, `backend/target/`, `scripts/run-e2e.sh`, `scripts/generate-openapi.mjs`, `scripts/check-audit-ignores.mjs`, CI `Swatinem/rust-cache` (`workspaces: backend`), and existing `cd backend && cargo ...` workflows.

Target & toolchain configuration:

- **`rust-toolchain.toml`:**
  ```toml
  [toolchain]
  channel = "stable"
  components = ["rustfmt", "clippy"]
  targets = ["wasm32-unknown-unknown"]
  ```
- **`backend/.cargo/config.toml`:**
  ```toml
  [target.wasm32-unknown-unknown]
  rustflags = ['--cfg', 'getrandom_backend="wasm_js"']
  ```
  Required for `getrandom 0.4.x` (pulled in by `printpdf`, `lopdf`, `zip`) to select the Web Crypto RNG backend cleanly without pulling native entropy into `wasm32`.

### 2.3 Build Pipeline, Vite 8 & Service Worker Integration

1. **`scripts/build-wasm.sh`** builds every existing `backend/crates/*-wasm` crate sequentially via:
   - `wasm-pack build <crate_dir> --target web --release --out-dir <repo>/frontend/src/wasm/generated/<crate_name>` (passing `-- --profile wasm-release` or configuring `package.metadata.wasm-pack.profile.release` with `wasm-opt = ["-Oz", "--enable-bulk-memory"]` when `wasm-opt` is installed, and `--no-opt` fallback with explicit warning for local dev when `wasm-opt` is absent; CI & release builds require `wasm-opt`).
   - Generated files live in `frontend/src/wasm/generated/` and are `.gitignore`d so binary `.wasm` blobs are never committed to Git.
   - Root `package.json` exposes `build:wasm` and `lint:wasm` (`cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings` on `*-wasm` crates).
2. **Vite 8 / Rolldown bundling:** `wasm-pack --target web` emits standard ES modules referencing `new URL('./<name>_bg.wasm', import.meta.url)` and `new Worker(new URL('./...Worker.ts', import.meta.url), { type: 'module' })`. `frontend/vite.config.ts` sets `worker: { format: 'es' }` so Vite 8 resolves both natively (single-chunk and multi-chunk workers) into content-hashed `/assets/*.wasm` and `/assets/*.js` files without `vite-plugin-wasm` or top-level-await plugins.
3. **Service Worker (`frontend/public/sw.js`):** Hashed `/assets/*.wasm` and Vite-hashed `/assets/NotoSans-*.ttf` match the existing `/assets/` immutable cache-first route. `sw.js` requires `response.status === 200`, requires `application/wasm` MIME for `.wasm` URLs (preventing permanent MIME poisoning), and wraps `cache.put` in `try/catch` (`QuotaExceededError` safety).

### 2.4 CSP, Caddy & Security Headers

`WebAssembly.instantiateStreaming` requires both a CSP allowance and the `application/wasm` MIME type (strictly enforced by `X-Content-Type-Options: nosniff`):

- **`frontend/index.html`** and **`deploy/payrollmy-site.Caddyfile.example`:** Update `script-src` by adding `'wasm-unsafe-eval'` (never `'unsafe-eval'`):
  ```text
  script-src 'self' 'wasm-unsafe-eval' https://challenges.cloudflare.com https://static.cloudflareinsights.com 'sha256-DlTXsejZP+LgYiwCB//PPGKoT/lcq5MWK1RV4bXN3wM=';
  ```
- **`deploy/payrollmy-site.Caddyfile.example`:** Add an explicit MIME guarantee before `/assets/*` handling:
  ```caddy
  @wasm path /assets/*.wasm
  header @wasm Content-Type "application/wasm"
  ```
- **Live VPS operational note:** Sync the same `'wasm-unsafe-eval'` `script-src` change (and `@wasm` MIME block) to the live `/etc/caddy/Caddyfile` `payrollmy.com` block on the AIC VPS before deploying Phase 1.
- **Keep existing headers untouched:** `worker-src 'self'`, `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin`, and **do not add `Cross-Origin-Embedder-Policy`**.

### 2.5 Docker, Versioning & CI/CD Updates

- **`infra/Dockerfile`:** Update `planner` and `builder` stages to `COPY backend/crates ./crates` alongside `Cargo.toml`/`Cargo.lock`/`src`, and pass `--bin payroll-system` to both `cargo chef cook --release --bin payroll-system --recipe-path recipe.json` and `cargo build --release --bin payroll-system` so `*-wasm` crates never enter the server Docker build.
- **`scripts/version.mjs`:** Keep root `package.json`, `frontend/package.json`, `backend/Cargo.toml` (`[workspace.package].version`), and all workspace member `[[package]]` entries in `backend/Cargo.lock` synchronized under `bun run version:check` and `bun run version:bump`.
- **`.github/workflows/ci.yml`:**
  - Add a dedicated `wasm-check` job (installs `wasm32-unknown-unknown`, `wasm-pack`, `binaryen`/`wasm-opt`, runs `cargo clippy` on WASM targets, builds all `*-wasm` crates, runs `wasm-pack test --headless --chrome`, and asserts brotli size budgets).
  - Run `./scripts/build-wasm.sh` before `bun run build` in `frontend-build` and before Playwright in `e2e`.
- **`.github/workflows/deploy.yml`:** Add Rust (`wasm32-unknown-unknown`) + `Swatinem/rust-cache` + `wasm-pack` + `wasm-opt` + `./scripts/build-wasm.sh` to `build-frontend` before `bun run build`.

### 2.6 Frontend Worker Client & Progressive Fallback Contract

All WASM domains share `frontend/src/wasm/workerClient.ts`:

```ts
export type WasmDomain = 'qr' | 'pdf' | 'spreadsheet' | 'calc';

export interface WorkerRequest<TPayload> {
  id: string;
  op: string;
  payload: TPayload;
}

export interface WorkerProgressEvent {
  id: string;
  progress: { done: number; total: number };
}

export interface WorkerResponse<TResult> {
  id: string;
  ok: boolean;
  result?: TResult;
  error?: string;
}
```

Behavioral guarantees:

1. **Lazy instantiation & idle reclamation:** Workers are created on first domain call and auto-terminated after 120 s of inactivity to release WASM linear memory on mobile devices.
2. **Zero-copy transfers:** Large outputs (`Uint8Array`/`ArrayBuffer` PDFs, ZIPs, XLSXs, camera frame luma buffers) move across `postMessage` via `Transferable` lists.
3. **Cancellation & timeouts:** Passing an `AbortSignal` or hitting an operation timeout terminates the stuck worker immediately and spawns a clean worker on the next request.
4. **Unified `runWithFallback(wasmFn, serverFallbackFn, { domain, op, signal })`:**
   - Checks `typeof Worker !== 'undefined'`, `typeof WebAssembly !== 'undefined'`, and `VITE_DISABLE_WASM_DOMAINS` (comma-separated runtime kill-switch).
   - Catches WASM compile/CSP errors, worker traps/OOM, or domain batch-cap exceptions, logs a structured non-PII diagnostic warning (`[wasm-fallback] domain=... op=... reason=...`), and transparently runs `serverFallbackFn`.
   - Propagates user-initiated `AbortError` instead of falling back.

---

## Section 3: Detailed Phase-by-Phase Migration Architecture (Phases 1–4)

### 3.1 Phase 1 — Camera QR Scanner (`payroll-qr-wasm`)

- **Crate:** `backend/crates/payroll-qr-wasm` (`quircs`, `wasm-bindgen`, `wasm-bindgen-test`). _(Chosen over `rqrr` because `rqrr` pulls in `g2p`'s 64 KB incompressible GF(256) lookup table.)_
  - Public WASM API: `decode_qr_luma(width: u32, height: u32, luma: &[u8]) -> Option<String>`.
  - Validates `luma.len() == (width * height) as usize` safely without panicking and runs `quircs::Quirc::default().identify(w, h, luma)`.
- **Frontend integration:**
  - `frontend/src/wasm/qrWorker.ts`: lazily initializes `payroll-qr-wasm`, decodes incoming transferred `Uint8Array` luma frames, and returns `{ id, ok: true, result: string | null }`.
  - `frontend/src/hooks/useQrCameraScanner.ts`: shared camera lifecycle hook replacing `html5-qrcode` in both `frontend/src/components/attendance/QrScanSheet.tsx` and `frontend/src/pages/attendance/AttendanceKioskPublic.tsx`:
    - Opens `navigator.mediaDevices.getUserMedia({ video: { facingMode, width: { ideal: 1280 }, height: { ideal: 720 } }, audio: false })`.
    - **Fast path:** Uses native `BarcodeDetector` (`formats: ['qr_code']`) when supported (0 KB WASM fetched on Android Chrome / Desktop Chrome).
    - **WASM fallback path:** Draws a centered responsive square ROI (~72% of `min(videoWidth, videoHeight)`, capped at `512x512`) to an offscreen `<canvas>` at ~10 fps, computes 8-bit luminance, transfers the `ArrayBuffer` to `qrWorker.ts`, and enforces strict **in-flight backpressure** (never queues a second frame while a decode is running).
    - Preserves `parseScanToken()`, duplicate-token suppression, torch toggle via `MediaStreamTrack.applyConstraints`, manual code entry, and clean camera stream teardown on close/unmount.
- **Cleanup:** Remove `html5-qrcode` from `frontend/package.json` and `vendor-qr` from `frontend/vite.config.ts`. Retain `qrcode` for QR rendering (`QrPanel.tsx`, `AttendanceKioskPublic.tsx`, `PersonalKioskPassModal.tsx`) — YAGNI.

### 3.2 Phase 2 — PDF & Batch EA ZIP Rendering (`payroll-pdf` + `payroll-pdf-wasm`)

- **Shared crate (`backend/crates/payroll-pdf`):**
  - Pure modules: `helpers` (formatting, `mask_ic`, `mask_bank_account`, `derive_ic_last6_password`, `sen_to_rm`, `unclassified_earnings`, `encrypt_pdf_aes256` using `getrandom::fill` + `lopdf`, `PdfAssets`/`PdfFonts`), `payslip`, `ea_form` (Form EA + Form E + batch ZIP builder via pure-Rust `zip` `Deflated`), and `cp22` (CP22 & CP22A).
  - Pure DTOs (`PayslipRenderInput`, `CompanyPdfInfo`, `EaFormData`, `FormESummary`, `Cp22Data`, `Cp22aData`, `PdfAssets`) live in `payroll-pdf` with `serde::{Serialize, Deserialize}`; `backend/src/models/*` wraps/converts SQLx rows into them.
- **Externalized fonts & logo handling:**
  - Copy `backend/assets/fonts/NotoSans-Regular.ttf` (556 KB) and `NotoSans-Bold.ttf` (562 KB) into Vite-managed static module imports (content-hashed `/assets/NotoSans-*.ttf` — **never** unhashed `/assets/fonts/*.ttf`, because `sw.js` caches `/assets/*` as immutable) fetched once and cached in memory + Service Worker on first PDF render. They are **never** `include_bytes!`-embedded inside `payroll-pdf-wasm`.
  - Optional lazy CJK font asset fetched only when input strings match `needs_cjk_fallback()`.
  - Company logo bytes (if configured) are fetched once through existing authenticated `GET /api/uploads/{filename}` as `ArrayBuffer` and passed into `PdfAssets`.
- **Frontend UI surfaces:** Wire `pdfWorker.ts` into `MyPayslips.tsx`, `PayrollDetail.tsx` (single + bulk), `EaFormTab.tsx`, `FormETab.tsx`, `Cp22QueueTab.tsx`, and `EmployeeTaxRecordsSection.tsx` (CP22/CP22A downloads), with optional per-device opt-in offline Payslip/EA PDF re-rendering from cached render-data JSON (explicitly disabled on shared `/kiosk` sessions for PDPA).
- **Thin JSON render-data endpoints (preserving exact `Permission`, `company_id`, `Cache-Control: no-store`, and export rate limits):**
  - `GET /api/portal/payslips/{id}/render-data`
  - `GET /api/payroll/runs/{run_id}/items/{employee_id}/payslip-render-data`
  - `GET /api/payroll/runs/{run_id}/payslips/render-data`
  - `GET /api/reports/ea-form/render-data?year=&employee_id=`
  - `GET /api/reports/ea-form/batch-render-data?year=`
  - `GET /api/portal/ea-form/render-data?year=`
  - `GET /api/reports/cp22/{employee_id}/render-data`
  - `GET /api/reports/cp22a/{employee_id}/render-data`
  - Form E reuses existing `GET /api/reports/form-e?year=`.
- **PDPA & encryption invariants:**
  - When `company.payslip_mask_sensitive == true`, the backend masks `ic_number` and `bank_account_number` **before** serializing render-data JSON so unmasked values never leave the server for masked payslips.
  - When `company.payslip_pdf_password_mode == "ic_last6"`, single-payslip render-data carries only the server-derived `pdf_user_password` (`derive_ic_last6_password`) for authorized callers so WASM encrypts with `lopdf` AES-256 + `getrandom` locally without exposing full unmasked IC when masking is enabled.
- **Client batch caps & fallback:** Client WASM handles up to `500` payslips in a bulk PDF and up to `300` EA forms in a batch ZIP, emitting `{ progress: { done, total } }` events to the UI. Runs exceeding those thresholds automatically invoke the existing server binary endpoints. Bulk email PDF dispatch remains exclusively server-side in `backend`.

### 3.3 Phase 3 — Unified Spreadsheets, Exports & ICS (`payroll-spreadsheet` + `payroll-spreadsheet-wasm`)

- **Shared crate (`backend/crates/payroll-spreadsheet`):**
  - Pure modules extracted from `employee_import_service/{parsing.rs, template.rs, values.rs}` (plus pure `validate_row`), `shift_schedule_service/{import.rs, import_settings.rs}`, `csv_helpers.rs` (`sen_to_plain_rm`, `neutralize_formula`, `cp39_field`), pure row-formatting & preflight functions from `statutory_export_service.rs` (EPF `csv`/`iakaun`, SOCSO `assist`, EIS, PCB `ecp39`, LINDUNG 24h, HRDF `etris`, CP8D `epraisi`, `statutory_preflight`, `build_hrdf_rows`), all **6 Malaysian bank formats** (`csv`, `maybank_m2e`, `cimb_bizchannel`, `public_bank`, `rhb_reflex`, `duitnow_bulk`), all **4 GL accounting formats** (`csv`, `autocount`, `sql_accounting`, `xero`), `ReportsPage` / `MeritPage` / `AuditTrailPage` / 100k-row Attendance CSV exporters, and pure RFC 5545 ICS parser/serializer (`calendar_service.rs::unfold_ics_lines` + `handlers/portal.rs` leave/shift ICS).
  - Enable `rust_xlsxwriter`'s `wasm` feature (or explicit document timestamps) so template generation never calls `SystemTime::now()` on `wasm32`.
- **Client flows:**
  - **Template downloads:** Employee import `.xlsx`/`.csv` and weekly shift roster `.xlsx` templates are generated directly inside `spreadsheetWorker.ts` using company settings/shift templates already present in React Query state (zero VPS CPU).
  - **Pre-upload validation & `.xlsx` unification:** Dropping an `.xlsx`/`.csv` file runs `validate_xlsx_archive` (zip-bomb guard) + header mapping + syntactic/type validation locally in <100 ms before uploading (up to **20 MB** for `/api/employees/import/validate` and **4 MB** for `/api/employee-shifts/import/preview`). Also migrate `OpeningBalanceImportModal.tsx` and `ImportExternalPayrollModal.tsx` into `spreadsheetWorker.ts` to replace duplicated JS CSV parsers and add `.xlsx` import support.
  - **Unified exports & ICS:** Statutory/bank/GL/reports/merit/audit/attendance CSV formatting runs in `spreadsheetWorker.ts` (formatting local timestamps via JS `Intl` so `jiff` TZDB stays out of WASM; backend fallback keeps `spawn_blocking`) and retires duplicated `frontend/src/lib/csv.ts`. `ImportIcsModal.tsx` parses local `.ics` files for pre-import holiday preview/conflict diff before upload (URL import stays server-side for SSRF protection), and Leave/Shift `.ics` exports run offline at 0 ms.

### 3.4 Phase 4 — Shared Payroll, Statutory, Offboarding, Leave & Shift Calculation Core (`payroll-calc` + `payroll-calc-wasm`)

- **Shared crate (`backend/crates/payroll-calc`):**
  - Pure data container `StatutoryTablesData` (`#[derive(Serialize, Deserialize)]`) + lookup methods separated from SQLx loading in `backend/src/services/statutory_tables.rs`.
  - Pure calculators: `epf_service::calculate_epf_with`, `socso_service::calculate_socso_with`, `eis_service::calculate_eis_with`, `lindung_24h_service::calculate_lindung_24h_with`, `pcb_calculator::calculate_pcb_with`, `payroll_engine/{compute.rs, types.rs}`, `OvertimeSettings::rate_overtime`, `checked_round_sen`, `offboarding_service.rs` (EA 1955 s.60E(3A) pro-ration & s.60I daily ORP encashment), pure `leave_rules.rs` + `portal_service::calculate_prorated_days` + `calendar_service::count_working_days_in_range` + canonical `check_leave_eligibility()`, `shift_rules.rs` + `shift_schedule_service.rs::build_compliance_warnings` + daily coverage, GL double-entry balancer (`journal_preview`), `parallel_validate_run` 8-field diffing, and Opening Balance 12-field control-total checks.
  - Money invariant preserved end to end: strictly `i64` sen and `rust_decimal::Decimal` (never `f64`), serialized as strings (`serde-with-str`).
- **Client flows:**
  - New read-only endpoint `GET /api/payroll/preview-inputs` (gated by `Permission::ManagePayroll` / `Permission::ViewPayroll`, `no-store`) returns `StatutoryTablesData`, `BulkPayrollData`, and active employee snapshots for the selected run/group. Interactive what-if adjustments, manual PCB override net-pay previews in `PayrollDetail.tsx`, and `ParallelValidateModal.tsx` diffs recalculate in <5 ms inside `calcWorker.ts`.
  - `EmployeeOffboardingCard.tsx` runs `offboarding_service` what-if resignation date previews locally at 0 ms; `ApplyLeaveForm.tsx` and `LeaveEntitlementReport.tsx` share canonical `check_leave_eligibility()` and `count_working_days_in_range` (eliminating `GET /api/portal/working-days` round-trips and portal-vs-report paternity drift); `Overtime.tsx` previews estimated OT RM pay; `ShiftsTab.tsx` surfaces EA 1955 roster warnings locally while editing.
  - **Authoritative commit:** Submitting a payroll run (`POST /api/payroll/runs`), leave request, final settlement staging, or shift publish always re-executes `payroll-calc` on the Axum backend inside PostgreSQL transactions with fail-closed statutory verification gates.

### 3.5 Phase 5 — Net-New Client Workloads

- **Phase 5A (`payroll-backup-inspect` + `payroll-backup-wasm`):** Streams `file.stream()` chunks into `backupWorker.ts`, extracts `metadata`, validates `SUPPORTED_FORMAT_VERSIONS`, and runs `validate_backup_row_caps` + `sanitize_attendance_config` warnings preview in <50 ms with constant ~1 MB RAM — eliminating `BackupPage.tsx`'s 100 MB main-thread `JSON.parse()` UI freeze before upload (with optional future `flate2` gzip streaming).
- **Phase 5B (Optional / Evaluated — `payroll-letter` + `payroll-letter-wasm`):** Compiles `email_service::templates` (`substitute_letter_variables` + `ammonia` HTML sanitization) for 0 ms live split-pane template preview in `LettersPage.tsx`, gated on keeping brotli size `<= 180 KB` (server always re-sanitizes on save/send).

---

## Section 4: Testing, Parity Verification, Telemetry, Bundle Budgets & Rollout Gates

### 4.1 Cross-Target Parity & Test Matrix

| Layer                          | Verification                                                                                                                                                                                              | Target / Tool                        |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| **Native Rust core**           | Unit tests + `proptest` suites inside each `backend/crates/payroll-*` crate                                                                                                                               | `cargo test --workspace`             |
| **Browser `wasm32` parity**    | Headless browser tests running identical golden fixtures (QR bitmaps, PDF structure + text via `lopdf` + AES-256 decrypt, XLSX round-trips, sen-exact statutory/PCB outputs)                              | `wasm-pack test --headless --chrome` |
| **Native vs WASM equivalence** | Deterministic golden snapshot comparison confirming zero byte/sen drift between Axum native and `wasm32` outputs                                                                                          | Shared fixture tests in `crates/*`   |
| **Frontend unit & fallback**   | Mocked worker happy paths + forced `Worker` absence / CSP block / worker trap / `VITE_DISABLE_WASM_DOMAINS` rollback triggering server fallback                                                           | `bun run test` (Vitest)              |
| **End-to-end with prod CSP**   | Built SPA served with `script-src` CSP (`'wasm-unsafe-eval'`, no `'unsafe-eval'`) verifying real `.wasm` instantiation, zero `securitypolicyviolation` events, QR decode, PDF `%PDF-` blob, XLSX download | `bun run test:e2e` (Playwright)      |

### 4.2 Brotli Bundle Size Budgets (Enforced in CI)

| Artifact                   | Budget (Brotli) | Notes                                                                            |
| -------------------------- | --------------- | -------------------------------------------------------------------------------- |
| **Initial app load delta** | **0 KB**        | Strictly lazy-loaded on domain use                                               |
| `payroll-qr-wasm`          | `<= 75 KB`      | Replaces 359.9 KB raw (`~110 KB` gzip) `vendor-qr` JS chunk (currently ~18.6 KB) |
| `payroll-pdf-wasm`         | `<= 550 KB`     | Vite-hashed NotoSans TTFs (~450 KB brotli combined) stay external & cached       |
| `payroll-spreadsheet-wasm` | `<= 380 KB`     | `calamine` + `rust_xlsxwriter` + `csv` + ICS + bank/GL/attendance formatters     |
| `payroll-calc-wasm`        | `<= 280 KB`     | `rust_decimal` + `time` + statutory/payroll/offboarding/leave/shift math         |
| `payroll-backup-wasm`      | `<= 120 KB`     | Streaming backup metadata & row-cap pre-upload validator                         |
| `payroll-letter-wasm`      | `<= 180 KB`     | Optional gate if live `ammonia` template preview is enabled                      |

### 4.3 Rollout Benchmark Gates & Instant Rollback

Before promoting each phase from dual-mode/verification to default:

1. **VPS metrics:** Measure peak CPU %, RSS memory, and concurrent API p95 latency during a 200-employee bulk payslip PDF and 200-employee batch EA ZIP export before vs. after offload.
2. **Client metrics:** Measure cold-start worker init + first-execution latency on desktop and mid-range mobile, verifying fallback rate `< 1%` on supported browsers.
3. **Instant rollback:** Setting `VITE_DISABLE_WASM_DOMAINS=<comma-list>` (or disabling a domain in `workerClient.ts`) routes requests back to preserved Axum binary endpoints without backend code or database changes.

---

## Subsystem Implementation Plan Breakdown

Because Phases 0–5 span independent subsystems, implementation plans are split cleanly:

1. **Completed & hardening:** `docs/superpowers/plans/2026-12-06-wasm-phase0-phase1-foundation-qr.md` — Phase 0 + Phase 1 (`payroll-qr-wasm`, `useQrCameraScanner`, `html5-qrcode` removal), plus Phase 1.5 hardening fixes.
2. **Plan 2 (ready):** `docs/superpowers/plans/2026-12-06-wasm-phase2-pdf-zip.md` — `payroll-pdf` + `payroll-pdf-wasm`, Vite-hashed NotoSans font assets, `getrandom::fill` migration, 8 `/render-data` endpoints, progress UI, and batch fallback.
3. **Plan 3 (after Phase 2):** `docs/superpowers/plans/YYYY-MM-DD-wasm-phase3-spreadsheets-exports.md` — `payroll-spreadsheet` + `payroll-spreadsheet-wasm`, pre-upload XLSX/CSV validation, Opening Balance & External Payroll unification, local templates, unified CSV/bank/GL/attendance exports, and ICS preview/export.
4. **Plan 4 (after Phase 3):** `docs/superpowers/plans/YYYY-MM-DD-wasm-phase4-payroll-calc-core.md` — `payroll-calc` + `payroll-calc-wasm`, `preview-inputs` snapshot endpoint, interactive what-if payroll/offboarding/OT previews, GL balancing, parallel diffing, and EA 1955 shift & leave checks.
5. **Plan 5 (after Phase 4):** `docs/superpowers/plans/YYYY-MM-DD-wasm-phase5-backup-inspector.md` — `payroll-backup-inspect` + `payroll-backup-wasm` streaming 100 MB archive inspector (plus optional Phase 5B letter preview evaluation).
