#!/usr/bin/env bash
set -euo pipefail

if [[ -d "${HOME:-}/.cargo/bin" ]]; then
  export PATH="${HOME}/.cargo/bin:${PATH}"
fi

# Size-focused release settings for WASM crates without altering [profile.release]
# for native backend builds (and without STRIP=true so wasm-bindgen retains
# target_features for wasm-opt).
export CARGO_PROFILE_RELEASE_OPT_LEVEL=z
export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_PANIC=abort
export CARGO_PROFILE_RELEASE_STRIP=none

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATES_DIR="$ROOT_DIR/backend/crates"
OUT_BASE="$ROOT_DIR/frontend/src/wasm/generated"

mkdir -p "$OUT_BASE"
mkdir -p "$OUT_BASE/fonts"
cp "$ROOT_DIR/backend/assets/fonts/NotoSans-Regular.ttf" "$OUT_BASE/fonts/NotoSans-Regular.ttf"
cp "$ROOT_DIR/backend/assets/fonts/NotoSans-Bold.ttf" "$OUT_BASE/fonts/NotoSans-Bold.ttf"

if ! command -v wasm-pack >/dev/null 2>&1; then
  echo "error: wasm-pack is required. Install with: cargo install wasm-pack --locked" >&2
  exit 1
fi

EXTRA_FLAGS=()
if [[ "${WASM_NO_OPT:-0}" == "1" && "${REQUIRE_WASM_OPT:-0}" == "1" ]]; then
  echo "error: WASM_NO_OPT=1 and REQUIRE_WASM_OPT=1 cannot both be set" >&2
  exit 1
fi
if [[ "${WASM_NO_OPT:-0}" == "1" ]]; then
  EXTRA_FLAGS+=(--no-opt)
elif [[ "${REQUIRE_WASM_OPT:-0}" == "1" ]] && ! command -v wasm-opt >/dev/null 2>&1; then
  # wasm-pack downloads its own cached wasm-opt unless --no-opt is passed,
  # so log when relying on wasm-pack's managed binaryen tool.
  echo "info: wasm-opt not on PATH; wasm-pack will use its managed binaryen tool"
fi

shopt -s nullglob
wasm_crates=("$CRATES_DIR"/*-wasm)
shopt -u nullglob

if [[ ${#wasm_crates[@]} -eq 0 ]]; then
  echo "No *-wasm crates found under $CRATES_DIR; nothing to build."
  exit 0
fi

budget_for_crate() {
  case "$1" in
    payroll-qr-wasm) echo $((75 * 1024)) ;;
    payroll-pdf-wasm) echo $((550 * 1024)) ;;
    payroll-spreadsheet-wasm) echo $((380 * 1024)) ;;
    payroll-calc-wasm) echo $((280 * 1024)) ;;
    payroll-backup-wasm) echo $((120 * 1024)) ;;
    *) echo 0 ;;
  esac
}

for crate_dir in "${wasm_crates[@]}"; do
  crate_name="$(basename "$crate_dir")"
  out_dir="$OUT_BASE/$crate_name"
  echo "Building $crate_name -> $out_dir"
  wasm-pack build "$crate_dir" \
    --target web \
    --release \
    --out-dir "$out_dir" \
    ${EXTRA_FLAGS[@]+"${EXTRA_FLAGS[@]}"}
  rm -f "$out_dir/.gitignore"

  wasm_file="$out_dir/${crate_name//-/_}_bg.wasm"
  if [[ -f "$wasm_file" ]]; then
    raw_bytes="$(wc -c < "$wasm_file" | tr -d ' ')"
    if command -v brotli >/dev/null 2>&1; then
      brotli_bytes="$(brotli -c "$wasm_file" | wc -c | tr -d ' ')"
      echo "  size: ${raw_bytes} B raw, ${brotli_bytes} B brotli"
      budget="$(budget_for_crate "$crate_name")"
      if [[ "$budget" -gt 0 && "$brotli_bytes" -gt "$budget" ]]; then
        echo "error: $crate_name brotli size (${brotli_bytes} B) exceeds budget (${budget} B)" >&2
        exit 1
      fi
    else
      echo "  size: ${raw_bytes} B raw (brotli not installed; skipping brotli check)"
      if [[ "${REQUIRE_WASM_OPT:-0}" == "1" || "${CI:-false}" == "true" ]]; then
        echo "error: brotli is required when REQUIRE_WASM_OPT=1 or CI=true" >&2
        exit 1
      fi
    fi
  fi
done
