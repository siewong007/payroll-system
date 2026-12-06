# WASM Phase 2 (PDF & Batch EA ZIP Offload) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Offload interactive single/bulk payslip PDFs, Borang EA PDFs, batch EA ZIPs, Form E PDFs, and Form CP22/CP22A PDFs from the VPS (`PDF_RENDER_SEMAPHORE(4)` + `spawn_blocking`) to a lazy Web Worker running shared pure-Rust `payroll-pdf` compiled to `wasm32-unknown-unknown`, with Vite-hashed external `NotoSans` font assets, `getrandom::fill` AES-256 encryption, streaming progress UI, and automatic server fallback.

**Architecture:** Extract pure PDF layout, formatting, AES-256 encryption (`lopdf` + `getrandom::fill`), and `zip` Deflate batch packaging into `backend/crates/payroll-pdf` (`serde`-only DTOs, zero `sqlx`/`axum`/`std::fs`). The Axum API delegates its native PDF rendering (including outbox email payslips) to `payroll-pdf` and exposes thin, permission- and PDPA-enforced `/render-data` JSON endpoints. A thin `backend/crates/payroll-pdf-wasm` wrapper compiles to `frontend/src/wasm/generated/payroll-pdf-wasm/` (`<= 550 KB` brotli), runs inside `pdfWorker.ts` with Vite-hashed `NotoSans-{Regular,Bold}.ttf` cached in memory + Service Worker, and uses `runWithFallback` (`workerClient.ts`) to fall back cleanly to the preserved Axum binary endpoints when WASM/Workers are unavailable or batch sizes exceed client caps (`500` bulk payslips / `300` EA ZIPs).

**Tech Stack:** Rust (edition 2024, `printpdf 0.13.0`, `lopdf 0.47.0`, `zip 9` deflate-only, `getrandom 0.4`, `time 0.3`, `serde`, `thiserror`, `wasm-bindgen`, `wasm-bindgen-test`), TypeScript 7, React 19, Vite 8 / Rolldown, Vitest, Playwright.

---

## Global Constraints

- Design spec: `docs/superpowers/specs/2026-12-06-wasm-compute-migration-design.md` (Section 3.2).
- **Single source of truth:** `backend/src/services/{pdf_helpers,payslip_pdf_service,ea_form_service,cp22_service}.rs` and `payroll-pdf-wasm` MUST call the exact same `payroll-pdf` rendering functions.
- **Zero `std::fs`, `std::env`, `aws_lc_rs`, `sqlx`, `axum`, or `jiff` inside `payroll-pdf`:** Pass `PdfAssets { regular_font, bold_font, cjk_font, logo }` and `today: time::Date` explicitly.
- **Externalized Vite-hashed fonts:** Never `include_bytes!`-embed `NotoSans-*.ttf` into `payroll-pdf-wasm`, and never serve them from an unhashed `/assets/fonts/*.ttf` path (`sw.js` caches `/assets/*` as immutable). Import the `.ttf` files as Vite static assets so Rolldown outputs `/assets/NotoSans-*.ttf` content-hashed URLs.
- **PDPA & encryption invariants:**
  - When `company.payslip_mask_sensitive == true`, the backend MUST mask `ic_number` and `bank_account_number` **before** serializing `/render-data` JSON.
  - When `company.payslip_pdf_password_mode == "ic_last6"`, single-payslip `/render-data` carries only the pre-derived `pdf_user_password` (`derive_ic_last6_password`) for authorized callers; full unmasked IC is never shipped solely for password derivation. Bulk payslip PDFs remain unencrypted (matching current `generate_bulk_payslips`).
- **Bundle & initial-load gates:** Initial landing bundle delta **0 KB**; `payroll_pdf_wasm_bg.wasm` brotli size `<= 550 KB` (`scripts/build-wasm.sh`); bulk email PDF attachment rendering stays strictly server-side.

---

### Task 1: Create `backend/crates/payroll-pdf` Pure Shared Crate & Golden Tests

**Files:**

- Create: `backend/crates/payroll-pdf/Cargo.toml`
- Create: `backend/crates/payroll-pdf/src/lib.rs`
- Create: `backend/crates/payroll-pdf/src/error.rs`
- Create: `backend/crates/payroll-pdf/src/types.rs`
- Create: `backend/crates/payroll-pdf/src/helpers.rs`
- Create: `backend/crates/payroll-pdf/src/payslip.rs`
- Create: `backend/crates/payroll-pdf/src/ea_form.rs`
- Create: `backend/crates/payroll-pdf/src/cp22.rs`
- Modify: `backend/Cargo.lock` (updated via `cargo check`)

**Interfaces:**

- Produces (`payroll-pdf`):
  - `pub enum PdfError` (`#[derive(Debug, thiserror::Error)]`)
  - `pub struct PdfAssets<'a> { pub regular_font: &'a [u8], pub bold_font: &'a [u8], pub cjk_font: Option<&'a [u8]>, pub logo_bytes: Option<&'a [u8]> }`
  - `pub struct PdfFonts` (`register_from_assets(doc: &mut PdfDocument, assets: &PdfAssets<'_>) -> Result<Self, PdfError>`) + `ParsedFontCache` for reusing parsed fonts across multi-page/batch documents
  - Pure `serde::{Serialize, Deserialize}` DTOs mirroring existing backend structs:
    - `PayslipData`, `CompanyPdfInfo`, `PayslipLineItem` (mirroring `models/payslip.rs` + `models/payroll/run.rs::PayrollItemDetail`), `PayslipRenderPayload` (includes `pdf_user_password: Option<String>`), `BulkPayslipsRenderPayload`
    - `EaFormData`, `FormESummary`, `FormERow` (mirroring `models/ea_form.rs` + `models/statutory.rs`)
    - `Cp22Data`, `Cp22aData` (mirroring `services/cp22_service.rs`)
  - Pure functions:
    - `mask_ic`, `mask_bank_account`, `derive_ic_last6_password`, `sen_to_rm`, `unclassified_earnings`, `needs_cjk_fallback`
    - `generate_pdf_owner_password() -> Result<String, PdfError>` and `encrypt_pdf_aes256(pdf_bytes: &[u8], user_password: &str, owner_password: &str) -> Result<Vec<u8>, PdfError>` using `getrandom::fill` (replacing `aws_lc_rs::rand::fill`)
    - `render_payslip_pdf(&PayslipRenderPayload, &PdfAssets<'_>) -> Result<Vec<u8>, PdfError>`
    - `render_bulk_payslips_pdf(&BulkPayslipsRenderPayload, &PdfAssets<'_>, &mut dyn FnMut(usize, usize)) -> Result<Vec<u8>, PdfError>`
    - `render_ea_form_pdf(&EaFormData, &PdfAssets<'_>) -> Result<Vec<u8>, PdfError>`
    - `render_batch_ea_zip(year: i32, &[EaFormData], &PdfAssets<'_>, &mut dyn FnMut(usize, usize)) -> Result<Vec<u8>, PdfError>`
    - `render_form_e_pdf(&FormESummary, &PdfAssets<'_>) -> Result<Vec<u8>, PdfError>`
    - `render_cp22_pdf(&Cp22Data, today: time::Date, &PdfAssets<'_>) -> Result<Vec<u8>, PdfError>`
    - `render_cp22a_pdf(&Cp22aData, today: time::Date, &PdfAssets<'_>) -> Result<Vec<u8>, PdfError>`

- [ ] **Step 1: Scaffold `backend/crates/payroll-pdf/Cargo.toml` and module skeletons**

  Use `printpdf = { version = "0.13.0", default-features = false, features = ["png", "jpeg"] }`, `lopdf = { version = "0.47.0", default-features = false }`, `zip = { version = "9", default-features = false, features = ["deflate"] }`, `getrandom = "0.4"`, `serde = { version = "1", features = ["derive"] }`, `time = { version = "0.3", features = ["serde-human-readable", "formatting", "parsing", "macros"] }`, `thiserror = "2"`.

- [ ] **Step 2: Write failing unit tests in `payroll-pdf`**

  Using `NotoSans-{Regular,Bold}.ttf` loaded only inside `#[cfg(test)]`:
  1. `render_payslip_pdf` produces valid `%PDF-` bytes containing employee number, period, net salary, and `unclassified_earnings` fallback line when itemized earnings do not sum to gross; when `pdf_user_password` is `Some("345678")`, `lopdf::Document::load_mem_with_password` fails without password and succeeds with `"345678"`.
  2. `render_bulk_payslips_pdf` emits a multi-page PDF with progress callbacks `(1, N)..(N, N)`.
  3. `render_ea_form_pdf` & `render_batch_ea_zip` produce valid PDF + `PK` Deflate ZIP with deduplicated filenames (`safe_ea_filename`).
  4. `render_form_e_pdf`, `render_cp22_pdf`, and `render_cp22a_pdf` render non-empty PDFs with explicit `today` (no wall-clock calls).

- [ ] **Step 3: Run tests to verify red baseline**

  Run: `cd backend && cargo test -p payroll-pdf`
  Expected: FAIL (`todo!()` / unimplemented).

- [ ] **Step 4: Implement pure modules (`helpers`, `payslip`, `ea_form`, `cp22`)**

  Port the existing rendering logic from `backend/src/services/{pdf_helpers,payslip_pdf_service,ea_form_service,cp22_service}.rs`, switching `aws_lc_rs::rand::fill` to `getrandom::fill` and injecting fonts/logo via `PdfAssets`.

- [ ] **Step 5: Run tests & clippy natively and for `wasm32-unknown-unknown`**

  Run:

  ```bash
  cd backend
  cargo test -p payroll-pdf
  cargo clippy -p payroll-pdf --target wasm32-unknown-unknown --all-targets -- -D warnings
  ```

  Expected: PASS with 0 warnings.

---

### Task 2: Delegate Backend PDF Services to `payroll-pdf`

**Files:**

- Modify: `backend/Cargo.toml` (add `payroll-pdf = { path = "crates/payroll-pdf" }` and `getrandom = "0.4"` if needed)
- Modify: `backend/src/services/pdf_helpers.rs`
- Modify: `backend/src/services/payslip_pdf_service.rs`
- Modify: `backend/src/services/ea_form_service.rs`
- Modify: `backend/src/services/cp22_service.rs`

**Interfaces:**

- Consumes: `payroll_pdf::*`, host `OnceLock` `NotoSans` + optional `PDF_CJK_FONT_PATH` bytes, `core::upload_path::confine_existing_file` logo reads, `PDF_RENDER_SEMAPHORE(4)`.
- Produces: Identical public async signatures on `payslip_pdf_service`, `ea_form_service`, and `cp22_service`, plus `build_payslip_render_payload(...)`, `build_bulk_payslips_render_payload(...)`, `build_cp22_data(...)`, `build_cp22a_data(...)`, and PDPA-masked payload helpers for Task 3.

- [ ] **Step 1: Add `payroll-pdf` dependency to `backend/Cargo.toml`**
- [ ] **Step 2: Create host `PdfAssets` provider in `backend/src/services/pdf_helpers.rs`**

  Keep `OnceLock` parsing/caching of bundled `NotoSans-{Regular,Bold}.ttf` and host CJK fonts in `pdf_helpers.rs`, plus `load_company_logo_bytes(logo_url: Option<&str>) -> Option<Vec<u8>>` using `confine_existing_file`. Map `payroll_pdf::PdfError` to `AppError::Internal`.

- [ ] **Step 3: Re-wire `payslip_pdf_service.rs`, `ea_form_service.rs`, and `cp22_service.rs` to delegate rendering to `payroll-pdf`**

  Keep `PDF_RENDER_SEMAPHORE(4)` + `tokio::task::spawn_blocking` (`run_pdf_render`) intact, and ensure bulk email payslip outbox rendering (`generate_payslip_pdf_by_item_id`) continues working transparently.

- [ ] **Step 4: Run full backend test suite to verify zero behavioral regression**

  Run:

  ```bash
  cd backend && cargo clippy --workspace --all-targets -- -D warnings
  set -a && source ../.env && set +a && cargo test --workspace
  ```

  Expected: All existing payslip/EA/Form E/CP22/email tests PASS.

---

### Task 3: Add Thin JSON `/render-data` Endpoints, PDPA Masking, SQLx Cache & OpenAPI

**Files:**

- Modify: `backend/src/routes/payroll.rs` (`export_routes()`)
- Modify: `backend/src/routes/portal.rs` (`export_routes()`)
- Modify: `backend/src/handlers/payroll.rs`
- Modify: `backend/src/handlers/report.rs`
- Modify: `backend/src/handlers/portal.rs`
- Modify: `backend/src/services/payslip_pdf_service.rs`
- Modify: `backend/src/services/ea_form_service.rs`
- Modify: `backend/src/services/cp22_service.rs`
- Modify: `backend/.sqlx/*` (if any new queries are added; existing `reads/*` queries can be reused)
- Modify: `docs/openapi.json` (`node scripts/generate-openapi.mjs`)
- Create/Modify: `backend/src/tests/pdf_render_data_tests.rs` (or module in `backend/src/tests/`)

**Interfaces (all placed inside `export_routes()` so `export_rate_limit`, `no-store, private, no-transform`, and `X-Content-Type-Options: nosniff` apply):**

- `GET /api/portal/payslips/{id}/render-data` → `Json<payroll_pdf::PayslipRenderPayload>` (requires employee ownership; applies `payslip_mask_sensitive` and derives `pdf_user_password` server-side before masking!)
- `GET /api/payroll/runs/{run_id}/items/{employee_id}/payslip-render-data` → `Json<payroll_pdf::PayslipRenderPayload>` (`Permission::ViewPayroll`)
- `GET /api/payroll/runs/{run_id}/payslips/render-data` → `Json<payroll_pdf::BulkPayslipsRenderPayload>` (`Permission::ViewPayroll`)
- `GET /api/reports/ea-form/render-data?year=&employee_id=` → `Json<payroll_pdf::EaFormData>` (`Permission::ViewReports`)
- `GET /api/reports/ea-form/batch-render-data?year=` → `Json<Vec<payroll_pdf::EaFormData>>` (`Permission::ViewReports`)
- `GET /api/portal/ea-form/render-data?year=` → `Json<payroll_pdf::EaFormData>` (authenticated employee)
- `GET /api/reports/cp22/{employee_id}/render-data` → `Json<payroll_pdf::Cp22Data>` (`Permission::ViewReports`)
- `GET /api/reports/cp22a/{employee_id}/render-data?year=` → `Json<payroll_pdf::Cp22aData>` (`Permission::ViewReports`)
- Form E reuses existing `GET /api/reports/form-e?year=` (`FormESummary`).

- [ ] **Step 1: Write failing RBAC & PDPA masking integration tests**

  Verify:
  1. Unauthorized roles (`exec`, `manager`, cross-company user, wrong employee on portal) get `403`/`404`.
  2. When `payslip_mask_sensitive == true` and `payslip_pdf_password_mode == "ic_last6"`, `/render-data` returns masked `ic_number` (`********5678`) + masked `bank_account_number` AND exact `pdf_user_password: Some("345678")`.
  3. Rendering `payroll_pdf::render_payslip_pdf` on the returned `/render-data` JSON matches the binary `GET .../payslip.pdf` text content identically.

- [ ] **Step 2: Implement service payload builders + Axum handlers + route registrations**
- [ ] **Step 3: Refresh SQLx offline cache & OpenAPI spec**

  Run:

  ```bash
  set -a && source .env && set +a
  cd backend && cargo sqlx prepare
  cd .. && node scripts/generate-openapi.mjs
  cd backend && cargo test --workspace
  ```

  Expected: PASS.

---

### Task 4: Create `backend/crates/payroll-pdf-wasm` & Browser Parity Tests

**Files:**

- Create: `backend/crates/payroll-pdf-wasm/Cargo.toml`
- Create: `backend/crates/payroll-pdf-wasm/src/lib.rs`
- Modify: `backend/Cargo.lock`

**Interfaces (`#[wasm_bindgen]` exports):**

- `render_payslip_pdf(payload_json: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>, logo: Option<Vec<u8>>) -> Result<Vec<u8>, JsValue>`
- `render_bulk_payslips_pdf(payload_json: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>, logo: Option<Vec<u8>>, on_progress: &js_sys::Function) -> Result<Vec<u8>, JsValue>`
- `render_ea_form_pdf(data_json: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>) -> Result<Vec<u8>, JsValue>`
- `render_batch_ea_zip(year: i32, items_json: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>, on_progress: &js_sys::Function) -> Result<Vec<u8>, JsValue>`
- `render_form_e_pdf(summary_json: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>) -> Result<Vec<u8>, JsValue>`
- `render_cp22_pdf(data_json: &str, today_iso: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>) -> Result<Vec<u8>, JsValue>`
- `render_cp22a_pdf(data_json: &str, today_iso: &str, regular_font: &[u8], bold_font: &[u8], cjk_font: Option<Vec<u8>>) -> Result<Vec<u8>, JsValue>`

- [ ] **Step 1: Create `Cargo.toml` (`cdylib`, `rlib`, `wasm-opt = ["-Oz", "--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext"]`)**
- [ ] **Step 2: Implement `src/lib.rs` + `#[cfg(target_arch = "wasm32")] mod wasm_tests` with `wasm_bindgen_test_configure!(run_in_browser)`**

  Test golden payslip PDF + AES-256 `lopdf` decryption, EA PDF, Form E PDF, CP22/CP22A PDFs, and batch EA ZIP in real headless Chrome.

- [ ] **Step 3: Build & check `<= 550 KB` brotli size budget**

  Run:

  ```bash
  bun run lint:wasm
  REQUIRE_WASM_OPT=1 ./scripts/build-wasm.sh
  ```

  Expected: `payroll_pdf_wasm_bg.wasm` brotli size `<= 550 KB`.

---

### Task 5: Frontend `pdfWorker.ts`, Vite-Hashed Font Assets & `pdfClient.ts`

**Files:**

- Create: `frontend/src/wasm/pdfWorker.ts`
- Create: `frontend/src/wasm/pdfClient.ts`
- Create: `frontend/src/wasm/fontAssets.ts` (imports Vite-managed `.ttf` URLs generated/synced by `scripts/build-wasm.sh` into `frontend/src/wasm/generated/fonts/` so Vite emits content-hashed `/assets/NotoSans-*.ttf`)
- Modify: `scripts/build-wasm.sh` (copy `backend/assets/fonts/NotoSans-{Regular,Bold}.ttf` into `frontend/src/wasm/generated/fonts/`)
- Create: `frontend/src/tests/WasmPdfClient.test.ts`

**Interfaces (`frontend/src/wasm/pdfClient.ts`):**

- `CLIENT_MAX_BULK_PAYSLIPS = 500`, `CLIENT_MAX_BATCH_EA = 300`
- `export type PdfProgressCallback = (done: number, total: number) => void`
- `renderPayslipPdfViaWasm(payloadJson: string, logoUrl?: string | null): Promise<Uint8Array>`
- `renderBulkPayslipsViaWasm(payloadJson: string, logoUrl?: string | null, onProgress?: PdfProgressCallback, signal?: AbortSignal): Promise<Uint8Array>`
- `renderEaFormViaWasm(dataJson: string): Promise<Uint8Array>`
- `renderBatchEaZipViaWasm(year: number, itemsJson: string, onProgress?: PdfProgressCallback, signal?: AbortSignal): Promise<Uint8Array>`
- `renderFormEViaWasm(summaryJson: string): Promise<Uint8Array>`
- `renderCp22ViaWasm(dataJson: string, todayIso: string): Promise<Uint8Array>`
- `renderCp22aViaWasm(dataJson: string, todayIso: string): Promise<Uint8Array>`

- [ ] **Step 1: Update `scripts/build-wasm.sh` to copy `NotoSans-{Regular,Bold}.ttf` into `frontend/src/wasm/generated/fonts/`**
- [ ] **Step 2: Write failing unit tests in `frontend/src/tests/WasmPdfClient.test.ts`**

  Verify:
  1. Lazy worker creation only on first PDF call, zero initial import cost.
  2. Exceeding `CLIENT_MAX_BULK_PAYSLIPS` (500) or `CLIENT_MAX_BATCH_EA` (300) triggers `runWithFallback` to the server binary endpoint cleanly.
  3. Progress callbacks forward `(done, total)` updates and `AbortSignal` cancels worker cleanly.
  4. `VITE_DISABLE_WASM_DOMAINS=pdf` routes straight to server binary download.

- [ ] **Step 3: Implement `fontAssets.ts`, `pdfWorker.ts` (caching font `Uint8Array`s + authenticated logo fetch via `/api/uploads/{filename}`), and `pdfClient.ts`**
- [ ] **Step 4: Run Vitest & typecheck**

  Run: `cd frontend && bun run test src/tests/WasmPdfClient.test.ts && bun run typecheck && bun run lint`
  Expected: PASS.

---

### Task 6: Wire Frontend PDF Download Flows, Progress UI & E2E/Benchmark Verification

**Files:**

- Modify: `frontend/src/api/portal.ts` (`downloadPayslipPdf`, `downloadMyEaForm`)
- Modify: `frontend/src/api/payroll.ts` (`downloadRunPayslips`, `downloadEmployeePayslipPdf`)
- Modify: `frontend/src/api/reports.ts` (`downloadEaForm`, `downloadBatchEaForms`, `downloadFormEPdf`, `downloadCp22Form`, `downloadCp22aForm`)
- Modify: `frontend/src/pages/portal/MyPayslips.tsx`
- Modify: `frontend/src/pages/payroll/PayrollDetail.tsx` (progress indicator for bulk payslips)
- Modify: `frontend/src/pages/reports/EaFormTab.tsx` (progress indicator for batch EA ZIP)
- Modify: `frontend/src/pages/reports/FormETab.tsx`
- Modify: `frontend/src/pages/reports/Cp22QueueTab.tsx`
- Modify: `frontend/src/pages/employees/EmployeeTaxRecordsSection.tsx` (CP22/CP22A downloads)
- Modify: `frontend/e2e/payroll-reports.spec.ts` (assert `%PDF-` / `PK` magic bytes + zero `securitypolicyviolation` + zero `.wasm` in initial landing response)

- [ ] **Step 1: Add `/render-data` fetchers + `runWithFallback` wrappers inside `api/{portal,payroll,reports}.ts`**

  Each `download*` function keeps its exact existing public signature (with optional `{ onProgress, signal }` on bulk methods) so callers require minimal UI churn, falling back automatically to the preserved binary blob endpoint if WASM is disabled/unavailable, fails, or exceeds the client batch cap.

- [ ] **Step 2: Wire progress state & cancellation in `PayrollDetail.tsx` and `EaFormTab.tsx`, and verify `EmployeeTaxRecordsSection.tsx` CP22/CP22A triggers**
- [ ] **Step 3: Add Playwright E2E test under production CSP**

  Verify:
  - Initial page load downloads `0` `.wasm` and `0` `.ttf` files.
  - Clicking Payslip PDF, Form EA, Batch EA ZIP, Form E, and CP22/CP22A downloads valid `%PDF-` / `PK` blobs with zero `console.error`, `pageerror`, or `securitypolicyviolation`.
  - Confirm `NotoSans-*.ttf` and `payroll_pdf_wasm_bg-*.wasm` are cached cleanly in `payrollmy-assets-v2`.

- [ ] **Step 4: Run full verification gates & 200-employee VPS benchmark**

  Run:

  ```bash
  bun run build:wasm
  bun run lint
  bun run format:check
  bun run test
  bun run typecheck
  cd frontend && bun run build
  cd .. && bun run test:e2e
  ```

  Benchmark a 200-employee bulk payslip PDF and 200-employee batch EA ZIP before vs. after offload (recording VPS peak CPU %, RSS delta, and cold/warm client render times) before promoting Phase 2 as default.
