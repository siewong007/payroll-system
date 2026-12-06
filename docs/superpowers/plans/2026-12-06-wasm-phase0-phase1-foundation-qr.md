# WASM Phase 0 & Phase 1 (Foundation & QR Scanner) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Establish the Cargo/Vite/CSP/CI WASM workspace foundation (Phase 0) and migrate camera QR decoding off `html5-qrcode` into a lazy Web Worker running Rust `quircs` WASM (Phase 1).

**Architecture:** Convert `backend/Cargo.toml` into the Cargo workspace root (`members = [".", "crates/*"]`, `default-members = ["."]`, `resolver = "3"`) so native `payroll-system` builds, `Cargo.lock`, Docker caching, and existing scripts remain stable while `backend/crates/*-wasm` crates compile via `wasm-pack --target web` into `frontend/src/wasm/generated/`. On the frontend, `workerClient.ts` provides lazy per-domain Web Workers with idle reclamation, cancellation, zero-copy transfers, and `runWithFallback()`, while `useQrCameraScanner` uses native `BarcodeDetector` when present and falls back to `qrWorker.ts` (`payroll-qr-wasm`) without shipping `html5-qrcode`.

**Tech Stack:** Rust (edition 2024, `wasm32-unknown-unknown`, `wasm-bindgen`, `wasm-pack`, `quircs`), TypeScript 7, React 19, Vite 8 / Rolldown, Vitest, Playwright, Caddy, GitHub Actions.

## Global Constraints

- Design spec: `docs/superpowers/specs/2026-12-06-wasm-compute-migration-design.md`.
- Preserve `backend/Cargo.toml` as the Cargo workspace root (`version = "0.2.0"`, synced across `package.json`, `frontend/package.json`, `backend/Cargo.toml`, and `backend/Cargo.lock` via `scripts/version.mjs`).
- Never add `'unsafe-eval'` or `Cross-Origin-Embedder-Policy` (`COEP`) — only `'wasm-unsafe-eval'` in `script-src`, preserving Cloudflare Turnstile (`challenges.cloudflare.com`) and Google OAuth avatars (`*.googleusercontent.com`).
- Generated `wasm-pack` outputs under `frontend/src/wasm/generated/` must remain `.gitignore`d (built by `scripts/build-wasm.sh`).
- Initial page bundle delta must remain **0 KB**; `payroll-qr-wasm` `.wasm` brotli size must stay `<= 75 KB`.
- Preserve `parseScanToken()` validation, duplicate-token cooldown/suppression, torch control, manual entry, and kiosk error hints in `QrScanSheet.tsx` and `AttendanceKioskPublic.tsx`.
- Keep all UI strings i18n-compliant across `en`, `ms`, `zh-CN`, `zh-TW` (`node scripts/i18n-scan.mjs --ci`).

---

## Phase 0: WASM Foundation

### Task 1: Cargo Workspace Root & `wasm32-unknown-unknown` Configuration

**Files:**

- Modify: `rust-toolchain.toml`
- Modify: `backend/Cargo.toml`
- Create: `backend/.cargo/config.toml`

**Interfaces:**

- Consumes: existing `backend/Cargo.toml` (`[package] name = "payroll-system"`, `version = "0.2.0"`, `edition = "2024"`).
- Produces: Cargo workspace root at `backend/Cargo.toml` (`members = [".", "crates/*"]`, `default-members = ["."]`, `resolver = "3"`, `[workspace.package] version = "0.2.0"`, `[profile.wasm-release]`) and `wasm32` `getrandom_backend="wasm_js"` flag in `backend/.cargo/config.toml`.

- [ ] **Step 1: Verify clean baseline before workspace refactor**

Run: `cd backend && cargo check --all-targets`
Expected: PASS with 0 errors.

- [ ] **Step 2: Add `wasm32-unknown-unknown` target to `rust-toolchain.toml`**

Update `rust-toolchain.toml`:

```toml
[toolchain]
channel = "stable"
components = ["rustfmt", "clippy"]
targets = ["wasm32-unknown-unknown"]
```

- [ ] **Step 3: Configure `getrandom` JS backend for `wasm32` in `backend/.cargo/config.toml`**

Create `backend/.cargo/config.toml`:

```toml
[target.wasm32-unknown-unknown]
rustflags = ['--cfg', 'getrandom_backend="wasm_js"']
```

- [ ] **Step 4: Convert `backend/Cargo.toml` to workspace root**

At the top of `backend/Cargo.toml` (keeping `[package]` fields intact so existing `scripts/version.mjs` regexes work until Task 2 updates them, or inheriting `version.workspace = true`):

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

Create an empty placeholder file or wait until Task 6 creates `backend/crates/payroll-qr-wasm/Cargo.toml` (only include `"crates/*"` once the first member exists, or verify `cargo check` accepts empty glob — note: Cargo errors if `"crates/*"` matches zero crates, so either create `backend/crates/payroll-qr-wasm` immediately or add `"crates/*"` when Task 6 creates the first crate; verify with `cargo check`).

- [ ] **Step 5: Verify workspace and toolchain**

Run: `rustup target list --installed && cd backend && cargo check --all-targets`
Expected: `wasm32-unknown-unknown` is listed and `cargo check --all-targets` passes cleanly.

- [ ] **Step 6: Commit Task 1**

```bash
git add rust-toolchain.toml backend/Cargo.toml backend/.cargo/config.toml
git commit -m "chore(wasm): configure rust-toolchain and backend wasm32 cargo config"
```

---

### Task 2: Monorepo Build Script, Versioning, `.gitignore` & Dockerfile Isolation

**Files:**

- Modify: `.gitignore`
- Create: `scripts/build-wasm.sh`
- Modify: `package.json`
- Modify: `scripts/version.mjs`
- Modify: `infra/Dockerfile`

**Interfaces:**

- Consumes: `backend/Cargo.toml` workspace root, `backend/Cargo.lock`, `scripts/version.mjs` (`readCargoTomlVersion`, `readCargoLockVersion`, `updateFile`).
- Produces: `./scripts/build-wasm.sh`, `bun run build:wasm`, `bun run lint:wasm`, workspace-aware `scripts/version.mjs`, and `infra/Dockerfile` building `--bin payroll-system` only.

- [ ] **Step 1: Ignore generated WASM artifacts in `.gitignore`**

Append to `.gitignore`:

```gitignore
# Generated wasm-pack outputs (built via scripts/build-wasm.sh)
frontend/src/wasm/generated/
```

- [ ] **Step 2: Write `scripts/build-wasm.sh`**

Create `scripts/build-wasm.sh` (`chmod +x`):

```bash
#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATES_DIR="$ROOT_DIR/backend/crates"
OUT_BASE="$ROOT_DIR/frontend/src/wasm/generated"

mkdir -p "$OUT_BASE"

if ! command -v wasm-pack >/dev/null 2>&1; then
  echo "error: wasm-pack is required. Install with: cargo install wasm-pack --locked" >&2
  exit 1
fi

EXTRA_FLAGS=()
if [[ "${REQUIRE_WASM_OPT:-0}" == "1" ]] && ! command -v wasm-opt >/dev/null 2>&1; then
  echo "error: REQUIRE_WASM_OPT=1 set but wasm-opt (binaryen) is not installed" >&2
  exit 1
fi
if ! command -v wasm-opt >/dev/null 2>&1; then
  echo "warn: wasm-opt not found; building with --no-opt (local dev only)" >&2
  EXTRA_FLAGS+=(--no-opt)
fi

shopt -s nullglob
wasm_crates=("$CRATES_DIR"/*-wasm)
shopt -u nullglob

if [[ ${#wasm_crates[@]} -eq 0 ]]; then
  echo "No *-wasm crates found under $CRATES_DIR; nothing to build."
  exit 0
fi

for crate_dir in "${wasm_crates[@]}"; do
  crate_name="$(basename "$crate_dir")"
  out_dir="$OUT_BASE/$crate_name"
  echo "Building $crate_name -> $out_dir"
  wasm-pack build "$crate_dir" \
    --target web \
    --release \
    --out-dir "$out_dir" \
    "${EXTRA_FLAGS[@]}"
  rm -f "$out_dir/.gitignore"
done
```

- [ ] **Step 3: Add `build:wasm` and `lint:wasm` scripts to root `package.json`**

Add scripts in `package.json`:

```json
"build:wasm": "./scripts/build-wasm.sh",
"lint:wasm": "cd backend && for d in crates/*-wasm; do [ -d \"$d\" ] && cargo clippy --manifest-path \"$d/Cargo.toml\" --target wasm32-unknown-unknown --all-targets -- -D warnings; done"
```

- [ ] **Step 4: Update `scripts/version.mjs` for workspace crates**

Extend `scripts/version.mjs` so:

- `readAllVersions()` checks `[workspace.package]` version (if present) alongside `[package]`, and verifies every `backend/crates/*/Cargo.toml` either uses `version.workspace = true` or matches the root SemVer.
- `bump` updates `[workspace.package]` version and all workspace crate entries in `backend/Cargo.lock` (matching any `name = "payroll-*"` workspace member alongside `"payroll-system"`).
- Verify by running `node scripts/version.mjs check`.

- [ ] **Step 5: Update `infra/Dockerfile` for Cargo workspace**

Update `infra/Dockerfile` lines 9–31:

```dockerfile
FROM chef AS planner
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates
COPY backend/src ./src
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --bin payroll-system --recipe-path recipe.json

ENV SQLX_OFFLINE=true
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates
COPY backend/src ./src
COPY backend/assets ./assets
COPY backend/migrations ./migrations
COPY backend/.sqlx ./.sqlx
ARG GIT_SHA=dev
ENV APP_BUILD_SHA=${GIT_SHA}
RUN cargo build --release --bin payroll-system
```

- [ ] **Step 6: Run verification checks**

Run: `bun run build:wasm && bun run version:check`
Expected: `No *-wasm crates found...` exits 0; `version:check` prints `0.2.0` and exits 0.

- [ ] **Step 7: Commit Task 2**

```bash
git add .gitignore scripts/build-wasm.sh package.json scripts/version.mjs infra/Dockerfile
git commit -m "chore(wasm): add build-wasm script, workspace version checks, and dockerfile isolation"
```

---

### Task 3: CSP, Caddy MIME Headers & Security Regression Tests

**Files:**

- Modify: `frontend/index.html`
- Modify: `deploy/payrollmy-site.Caddyfile.example`
- Modify: `frontend/src/tests/SecurityHardening.test.tsx`

**Interfaces:**

- Consumes: `frontend/index.html:18-21`, `deploy/payrollmy-site.Caddyfile.example:18,40-47`, `frontend/src/tests/SecurityHardening.test.tsx:57-70`.
- Produces: `'wasm-unsafe-eval'` in `script-src` without `'unsafe-eval'` or `COEP`, plus explicit `application/wasm` MIME directive in Caddy example and regression assertions.

- [ ] **Step 1: Write the failing CSP/WASM regression test in `frontend/src/tests/SecurityHardening.test.tsx`**

Append to `describe('SecurityHardening', ...)` in `frontend/src/tests/SecurityHardening.test.tsx`:

```ts
it('allows wasm-unsafe-eval without unsafe-eval or COEP in index.html and Caddyfile CSP', () => {
  const indexPath = path.resolve(import.meta.dirname, '../../index.html');
  const caddyPath = path.resolve(
    import.meta.dirname,
    '../../../deploy/payrollmy-site.Caddyfile.example',
  );
  const indexHtml = fs.readFileSync(indexPath, 'utf8');
  const caddyConf = fs.readFileSync(caddyPath, 'utf8');

  expect(indexHtml).toContain("'wasm-unsafe-eval'");
  expect(caddyConf).toContain("'wasm-unsafe-eval'");
  expect(indexHtml).not.toContain("'unsafe-eval'");
  expect(caddyConf).not.toContain("'unsafe-eval'");
  expect(caddyConf).not.toContain('Cross-Origin-Embedder-Policy');
  expect(caddyConf).toContain('application/wasm');
});
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cd frontend && bun run test src/tests/SecurityHardening.test.tsx`
Expected: FAIL because `'wasm-unsafe-eval'` and `application/wasm` are not yet present.

- [ ] **Step 3: Update `frontend/index.html` and `deploy/payrollmy-site.Caddyfile.example`**

In `frontend/index.html` (`script-src`):

```html
content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval' https://challenges.cloudflare.com
https://static.cloudflareinsights.com 'sha256-DlTXsejZP+LgYiwCB//PPGKoT/lcq5MWK1RV4bXN3wM='; ..."
```

In `deploy/payrollmy-site.Caddyfile.example`:

- Add `'wasm-unsafe-eval'` to `script-src` on line 18 (keep exact inline SHA-256 hash).
- Add explicit MIME header block before `handle /assets/*`:

```caddy
    @wasm path /assets/*.wasm
    header @wasm Content-Type "application/wasm"
```

_(Operational reminder in PR notes: sync `'wasm-unsafe-eval'` and `@wasm` to live `/etc/caddy/Caddyfile` on the AIC VPS before releasing Phase 1.)_

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd frontend && bun run test src/tests/SecurityHardening.test.tsx src/tests/Pwa.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit Task 3**

```bash
git add frontend/index.html deploy/payrollmy-site.Caddyfile.example frontend/src/tests/SecurityHardening.test.tsx
git commit -m "chore(security): permit wasm-unsafe-eval and application/wasm MIME in CSP/Caddy"
```

---

### Task 4: Frontend Lazy Worker Client & `runWithFallback()` Harness

**Files:**

- Create: `frontend/src/wasm/workerClient.ts`
- Create: `frontend/src/tests/WasmWorkerClient.test.ts`

**Interfaces:**

- Produces (`frontend/src/wasm/workerClient.ts`):
  - `export type WasmDomain = 'qr' | 'pdf' | 'spreadsheet' | 'calc'`
  - `export interface WorkerCallOptions { timeoutMs?: number; signal?: AbortSignal; transfer?: Transferable[]; onProgress?: (done: number, total: number) => void; }`
  - `export class WasmUnavailableError extends Error`
  - `export class LazyWasmWorker { call<TReq, TRes>(op: string, payload: TReq, opts?: WorkerCallOptions): Promise<TRes>; terminate(): void; }`
  - `export function isWasmDomainEnabled(domain: WasmDomain): boolean`
  - `export async function runWithFallback<T>(wasmFn: () => Promise<T>, fallbackFn: () => Promise<T>, meta: { domain: WasmDomain; op: string; signal?: AbortSignal }): Promise<T>`

- [ ] **Step 1: Write failing unit tests in `frontend/src/tests/WasmWorkerClient.test.ts`**

Test cases:

1. `LazyWasmWorker` does not construct the underlying `Worker` until `.call(...)` is invoked; reuses the worker across calls; terminates after idle timeout.
2. Emits `onProgress(done, total)` events before resolving final result.
3. Rejects with `AbortError` and terminates the worker when `AbortSignal` aborts; next call spawns a fresh worker.
4. Rejects on timeout and terminates the worker.
5. `runWithFallback`:
   - Returns WASM result when `wasmFn` succeeds.
   - Calls `fallbackFn` and logs `[wasm-fallback]` when `Worker` or `WebAssembly` is missing, when `VITE_DISABLE_WASM_DOMAINS` includes the domain, or when `wasmFn` rejects with a non-abort error.
   - Does **not** call `fallbackFn` when `wasmFn` rejects with `AbortError`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd frontend && bun run test src/tests/WasmWorkerClient.test.ts`
Expected: FAIL (`Cannot find module '@/wasm/workerClient'`).

- [ ] **Step 3: Implement `frontend/src/wasm/workerClient.ts`**

Implement `LazyWasmWorker`, `isWasmDomainEnabled`, `WasmUnavailableError`, and `runWithFallback` cleanly with zero external dependencies, strict TypeScript types, `crypto.randomUUID()` fallback counter for request IDs, and `clearTimeout` cleanup on settle/abort.

- [ ] **Step 4: Run test and typecheck to verify pass**

Run: `cd frontend && bun run test src/tests/WasmWorkerClient.test.ts && bun run typecheck && bun run lint`
Expected: PASS.

- [ ] **Step 5: Commit Task 4**

```bash
git add frontend/src/wasm/workerClient.ts frontend/src/tests/WasmWorkerClient.test.ts
git commit -m "feat(wasm): add lazy Web Worker client and progressive fallback harness"
```

---

### Task 5: CI & Deploy Pipeline Integration

**Files:**

- Modify: `.github/workflows/ci.yml`
- Modify: `.github/workflows/deploy.yml`

**Interfaces:**

- Consumes: `scripts/build-wasm.sh`, `package.json` (`build:wasm`, `lint:wasm`), existing CI jobs `frontend-build` and `e2e` in `.github/workflows/ci.yml`, and `build-frontend` in `.github/workflows/deploy.yml`.
- Produces: `wasm-check` job in `ci.yml` (enforcing clippy, `wasm-pack test --headless --chrome`, and brotli size budgets) plus WASM compilation before Vite builds in `ci.yml` (`frontend-build`, `e2e`) and `deploy.yml` (`build-frontend`).

- [ ] **Step 1: Add `wasm-check` job and wire WASM build into `frontend-build` and `e2e` in `.github/workflows/ci.yml`**

In `.github/workflows/ci.yml`:

- Add `wasm-check` job (runs on `ubuntu-latest`, `dtolnay/rust-toolchain` with `targets: wasm32-unknown-unknown`, `Swatinem/rust-cache`, installs `wasm-pack` + `binaryen`, runs `bun run lint:wasm`, `REQUIRE_WASM_OPT=1 ./scripts/build-wasm.sh`, `wasm-pack test --headless --chrome` for every `backend/crates/*-wasm` crate, and checks `brotli -c` byte budgets).
- Update `frontend-build` and `e2e` to set up Rust (`wasm32-unknown-unknown`), `Swatinem/rust-cache`, `wasm-pack`, `binaryen`, and run `REQUIRE_WASM_OPT=1 ./scripts/build-wasm.sh` before `bun run build` / `./scripts/run-e2e.sh`.

- [ ] **Step 2: Wire WASM build into `.github/workflows/deploy.yml`**

In `.github/workflows/deploy.yml` (`build-frontend` job), add Rust toolchain (`wasm32-unknown-unknown`), `Swatinem/rust-cache`, `wasm-pack` + `binaryen` install, and `REQUIRE_WASM_OPT=1 ./scripts/build-wasm.sh` right before `bun run build`.

- [ ] **Step 3: Validate YAML syntax & Prettier**

Run: `bunx prettier --check .github/workflows/ci.yml .github/workflows/deploy.yml`
Expected: PASS.

- [ ] **Step 4: Commit Task 5**

```bash
git add .github/workflows/ci.yml .github/workflows/deploy.yml
git commit -m "ci(wasm): add wasm-check job and build wasm before SPA builds"
```

---

## Phase 1: Camera QR Scanner Migration (`payroll-qr-wasm`)

### Task 6: `backend/crates/payroll-qr-wasm` Crate & Golden Tests

**Files:**

- Create: `backend/crates/payroll-qr-wasm/Cargo.toml`
- Create: `backend/crates/payroll-qr-wasm/src/lib.rs`
- Modify: `backend/Cargo.toml` (add `"crates/*"` to `[workspace] members` if deferred in Task 1)
- Modify: `backend/Cargo.lock` (regenerated via `cargo check`)

**Interfaces:**

- Produces (`backend/crates/payroll-qr-wasm/src/lib.rs`):
  - `#[wasm_bindgen] pub fn decode_qr_luma(width: u32, height: u32, luma: &[u8]) -> Option<String>`

- [ ] **Step 1: Create `backend/crates/payroll-qr-wasm/Cargo.toml`**

```toml
[package]
name = "payroll-qr-wasm"
version.workspace = true
edition.workspace = true
publish = false

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
quircs = "0.10"
wasm-bindgen = "0.2"

[dev-dependencies]
qrcodegen = "1.8"
wasm-bindgen-test = "0.3"
```

_(Verify `rqrr` latest compatible version on crates.io when executing; `[package.metadata.wasm-pack.profile.release]` can set `wasm-opt = ["-Oz", "--enable-bulk-memory"]`.)_

- [ ] **Step 2: Write failing Rust unit & WASM tests in `backend/crates/payroll-qr-wasm/src/lib.rs`**

Test cases using `qrcodegen::QrCode::encode_text` rendered to an 8-bit grayscale buffer (with quiet zone & 4x pixel scale):

1. Decodes `https://payrollmy.com/attendance/scan?token=abc123XYZ` back to exact string.
2. Decodes raw token string `kiosk-token-001`.
3. Returns `None` on blank white image, random noise buffer, and mismatched buffer length (`luma.len() != width * height`) without panicking.
4. Same tests annotated for `#[wasm_bindgen_test::wasm_bindgen_test]` as well as `#[test]`.

- [ ] **Step 3: Run tests to verify failure before implementation**

Run: `cd backend && cargo test -p payroll-qr-wasm`
Expected: FAIL (`todo!()` or unimplemented `decode_qr_luma`).

- [ ] **Step 4: Implement `decode_qr_luma` in `backend/crates/payroll-qr-wasm/src/lib.rs`**

```rust
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn decode_qr_luma(width: u32, height: u32, luma: &[u8]) -> Option<String> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    let expected = w.checked_mul(h)?;
    if w == 0 || h == 0 || luma.len() != expected {
        return None;
    }

    let mut decoder = quircs::Quirc::default();
    for code in decoder.identify(w, h, luma) {
        if let Ok(code) = code
            && let Ok(decoded) = code.decode()
            && let Ok(text) = String::from_utf8(decoded.payload)
        {
            return Some(text);
        }
    }
    None
}
```

- [ ] **Step 5: Run native tests, clippy, WASM build, and size check**

Run:

```bash
cd backend && cargo test -p payroll-qr-wasm
bun run lint:wasm
bun run build:wasm
ls -lh frontend/src/wasm/generated/payroll-qr-wasm/
```

Expected: all tests & clippy pass; generated `.wasm` brotli size `<= 75 KB`.

- [ ] **Step 6: Commit Task 6**

```bash
git add backend/Cargo.toml backend/Cargo.lock backend/crates/payroll-qr-wasm
git commit -m "feat(wasm): add payroll-qr-wasm crate using quircs"
```

---

### Task 7: `qrWorker.ts` & Shared `useQrCameraScanner` Hook

**Files:**

- Create: `frontend/src/wasm/qrWorker.ts`
- Create: `frontend/src/hooks/useQrCameraScanner.ts`
- Create: `frontend/src/tests/UseQrCameraScanner.test.tsx`

**Interfaces:**

- Consumes: `frontend/src/wasm/workerClient.ts` (`LazyWasmWorker`, `isWasmDomainEnabled`), `frontend/src/wasm/generated/payroll-qr-wasm/payroll_qr_wasm.js` (`default` init + `decode_qr_luma`).
- Produces:
  - `frontend/src/wasm/qrWorker.ts`: Web Worker handling `{ id, op: 'decode', payload: { width, height, luma: Uint8Array } }`.
  - `frontend/src/hooks/useQrCameraScanner.ts`:
    ```ts
    export interface UseQrCameraScannerOptions {
      enabled: boolean;
      facingMode: 'environment' | 'user';
      videoRef: React.RefObject<HTMLVideoElement | null>;
      onDecoded: (rawText: string) => void;
      onError?: (err: unknown) => void;
      onReady?: () => void;
      fps?: number;
    }
    export interface UseQrCameraScannerResult {
      phase: 'idle' | 'starting' | 'scanning' | 'failed';
      torchAvailable: boolean;
      torchOn: boolean;
      toggleTorch: () => Promise<void>;
      retry: () => void;
    }
    export function useQrCameraScanner(opts: UseQrCameraScannerOptions): UseQrCameraScannerResult;
    ```

- [ ] **Step 1: Write failing hook unit tests in `frontend/src/tests/UseQrCameraScanner.test.tsx`**

Test cases:

1. Uses native `BarcodeDetector` when available on `globalThis` without loading the WASM worker.
2. Falls back to `qrWorker` when `BarcodeDetector` is absent, sends grayscale cropped `Uint8Array`, drops overlapping frames while one decode is in flight (backpressure), and calls `onDecoded` when a string returns.
3. Stops all `MediaStreamTrack`s cleanly on unmount or `enabled=false`.
4. Surfaces camera permission failure via `phase === 'failed'` and `onError`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd frontend && bun run test src/tests/UseQrCameraScanner.test.tsx`
Expected: FAIL (`Cannot find module '@/hooks/useQrCameraScanner'`).

- [ ] **Step 3: Implement `frontend/src/wasm/qrWorker.ts` and `frontend/src/hooks/useQrCameraScanner.ts`**

- `qrWorker.ts`: caches `await init()` promise once, decodes `luma` with `decode_qr_luma(width, height, luma)`, posts `{ id, ok: true, result }`.
- `useQrCameraScanner.ts`: manages `getUserMedia`, responsive square ROI crop (`72%` of min dimension, max `512px` edge), luminance extraction (`(77*R + 150*G + 29*B) >> 8`), `BarcodeDetector` fast-path, `LazyWasmWorker` fallback, torch capabilities/toggle, and clean cancellation.

- [ ] **Step 4: Run tests, typecheck, and lint**

Run: `cd frontend && bun run test src/tests/UseQrCameraScanner.test.tsx && bun run typecheck && bun run lint`
Expected: PASS.

- [ ] **Step 5: Commit Task 7**

```bash
git add frontend/src/wasm/qrWorker.ts frontend/src/hooks/useQrCameraScanner.ts frontend/src/tests/UseQrCameraScanner.test.tsx
git commit -m "feat(attendance): add qrWorker and useQrCameraScanner hook"
```

---

### Task 8: Migrate `QrScanSheet.tsx` & `AttendanceKioskPublic.tsx` and Remove `html5-qrcode`

**Files:**

- Modify: `frontend/src/components/attendance/QrScanSheet.tsx`
- Modify: `frontend/src/pages/attendance/AttendanceKioskPublic.tsx`
- Modify: `frontend/src/tests/CheckIn.test.tsx`
- Modify: `frontend/src/tests/KioskQr.test.tsx` (verify/update if camera path is exercised)
- Modify: `frontend/package.json`
- Modify: `frontend/bun.lock` (via `bun install`)
- Modify: `frontend/vite.config.ts`

**Interfaces:**

- Consumes: `useQrCameraScanner` from `frontend/src/hooks/useQrCameraScanner.ts`, `parseScanToken` from `frontend/src/lib/attendance.ts`.
- Produces: Native `<video>` + `useQrCameraScanner` scanning in `QrScanSheet` (`facingMode: 'environment'`) and `AttendanceKioskPublic` (`facingMode: 'user'`), with zero `html5-qrcode` dependency or `vendor-qr` chunk.

- [ ] **Step 1: Update `CheckIn.test.tsx` mock from `html5-qrcode` to `@/hooks/useQrCameraScanner`**

Replace the `vi.mock('html5-qrcode', ...)` block in `frontend/src/tests/CheckIn.test.tsx:18-34` with a mock of `@/hooks/useQrCameraScanner` capturing `onDecoded` and `onReady` so all existing check-in QR scenarios run against the new hook boundary.

- [ ] **Step 2: Migrate `QrScanSheet.tsx` and `AttendanceKioskPublic.tsx` to `useQrCameraScanner`**

- In `QrScanSheet.tsx`: replace `Html5Qrcode` setup with `<video ref={videoRef} playsInline muted autoPlay ... />` + `useQrCameraScanner({ enabled: true, facingMode: 'environment', videoRef, onDecoded: handleDecoded, onReady: () => onCameraReadyRef.current?.(), onError: ... })`; keep `parseScanToken`, `lastRejectedTokenRef`, manual entry dialog, focus trap, and Escape handling unchanged.
- In `AttendanceKioskPublic.tsx`: replace `Html5Qrcode` setup in the kiosk camera check-in mode with `<video ref={kioskVideoRef} playsInline muted autoPlay ... />` + `useQrCameraScanner({ enabled: mode === 'checkin', facingMode: 'user', videoRef: kioskVideoRef, onDecoded: handleDecoded, onError: ... })`; keep the 2-second countdown and `4500 ms` duplicate-token cooldown unchanged.

- [ ] **Step 3: Remove `html5-qrcode` and `vendor-qr` chunk split**

- Remove `"html5-qrcode"` from `frontend/package.json` and run `cd frontend && bun install`.
- Remove `if (moduleId.includes('html5-qrcode')) return 'vendor-qr'` from `frontend/vite.config.ts:182`.

- [ ] **Step 4: Run full verification gates**

Run:

```bash
cd frontend && bun run typecheck && bun run lint && bun run test
cd .. && bun run build:wasm && cd frontend && bun run build
ls -lhS dist/assets/*.js dist/assets/*.wasm
cd .. && bun run lint && bun run test
```

Expected:

- All frontend & backend tests, clippy, eslint, i18n-scan, version check, and production build pass.
- `vendor-qr-*.js` (359.9 KB) is gone from `frontend/dist/assets/`.
- `payroll_qr_wasm_bg-*.wasm` is present under `frontend/dist/assets/` and brotli-compresses to `<= 75 KB`.
- Run Playwright E2E (`bun run test:e2e`) when PostgreSQL is running to verify zero console/CSP errors.

- [ ] **Step 5: Commit Task 8**

```bash
git add frontend/src/components/attendance/QrScanSheet.tsx frontend/src/pages/attendance/AttendanceKioskPublic.tsx frontend/src/tests/CheckIn.test.tsx frontend/package.json frontend/bun.lock frontend/vite.config.ts
git commit -m "perf(attendance): replace html5-qrcode with lazy Rust quircs WASM scanner"
```

---

## Follow-up Subsystem Plans (To Be Authored After Phase 0+1 Verification)

Once Phase 0 and Phase 1 are shipped and verified in CI/staging, author independent implementation plans for each remaining domain:

1. `docs/superpowers/plans/YYYY-MM-DD-wasm-phase2-pdf-zip.md` — Extract `payroll-pdf` + `payroll-pdf-wasm`, externalize `NotoSans` TTF assets, migrate `aws_lc_rs::rand::fill` to `getrandom::fill`, add `/render-data` endpoints, and move interactive PDF/EA ZIP downloads to `pdfWorker.ts` with batch caps & progress UI.
2. `docs/superpowers/plans/YYYY-MM-DD-wasm-phase3-spreadsheets-exports.md` — Extract `payroll-spreadsheet` + `payroll-spreadsheet-wasm` (`calamine`, `rust_xlsxwriter`, `csv`, `csv_helpers`), implement client-side `.xlsx` templates, instant pre-upload validation, and statutory/bank/GL formatting in `spreadsheetWorker.ts`.
3. `docs/superpowers/plans/YYYY-MM-DD-wasm-phase4-payroll-calc-core.md` — Extract `payroll-calc` + `payroll-calc-wasm` (`StatutoryTablesData`, EPF/SOCSO/EIS/LINDUNG 24h/PCB, `payroll_engine::compute`, `leave_rules`, `shift_rules`), add `GET /api/payroll/preview-inputs`, and enable <5 ms interactive what-if previews & EA 1955 shift checks in `calcWorker.ts`.
