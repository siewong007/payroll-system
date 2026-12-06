#!/usr/bin/env bash
set -euo pipefail

# Runs the full-stack Playwright E2E test suite against an isolated local
# PostgreSQL database (`payroll_db_e2e`), freshly seeded via `seed_scenarios`,
# an ephemeral Axum API server, and a Vite dev server managed by Playwright.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [[ -f "$REPO_ROOT/.env" ]]; then
  set -a
  # shellcheck source=/dev/null
  source "$REPO_ROOT/.env"
  set +a
fi

PG_USER="${POSTGRES_USER:-payroll}"
PG_PASSWORD="${POSTGRES_PASSWORD:-test_password}"
PG_HOST="${POSTGRES_HOST:-127.0.0.1}"
PG_PORT="${POSTGRES_PORT:-5434}"
PG_CONTAINER="${PG_CONTAINER:-payroll-system-db-1}"
E2E_DB="${E2E_POSTGRES_DB:-payroll_db_e2e}"

if [[ -n "${E2E_DATABASE_URL:-}" ]]; then
  TARGET_URL="$E2E_DATABASE_URL"
  parsed_host="$(TARGET_URL="$TARGET_URL" node -e 'const u = new URL(process.env.TARGET_URL); console.log(u.hostname);' 2>/dev/null || true)"
  parsed_port="$(TARGET_URL="$TARGET_URL" node -e 'const u = new URL(process.env.TARGET_URL); console.log(u.port || "5432");' 2>/dev/null || true)"
  parsed_db="$(TARGET_URL="$TARGET_URL" node -e 'const u = new URL(process.env.TARGET_URL); console.log(u.pathname.replace(/^\//, ""));' 2>/dev/null || true)"
  parsed_user="$(TARGET_URL="$TARGET_URL" node -e 'const u = new URL(process.env.TARGET_URL); console.log(decodeURIComponent(u.username || ""));' 2>/dev/null || true)"
  parsed_pass="$(TARGET_URL="$TARGET_URL" node -e 'const u = new URL(process.env.TARGET_URL); console.log(decodeURIComponent(u.password || ""));' 2>/dev/null || true)"
  [[ -n "$parsed_host" ]] && PG_HOST="$parsed_host"
  [[ -n "$parsed_port" ]] && PG_PORT="$parsed_port"
  [[ -n "$parsed_db" ]] && E2E_DB="$parsed_db"
  [[ -n "$parsed_user" ]] && PG_USER="$parsed_user"
  [[ -n "$parsed_pass" ]] && PG_PASSWORD="$parsed_pass"
else
  TARGET_URL="postgres://${PG_USER}:${PG_PASSWORD}@${PG_HOST}:${PG_PORT}/${E2E_DB}"
fi

if [[ ! "$E2E_DB" =~ ^[A-Za-z0-9_]+$ || ! "$PG_USER" =~ ^[A-Za-z0-9_]+$ ]]; then
  echo "ERROR: invalid database or user identifier" >&2
  exit 1
fi

if [[ "$PG_HOST" != "127.0.0.1" && "$PG_HOST" != "localhost" && "$PG_HOST" != "::1" ]]; then
  echo "ERROR: refusing to run E2E suite against non-local database host '$PG_HOST'" >&2
  exit 1
fi

E2E_API_PORT="${E2E_API_PORT:-18080}"
E2E_WEB_PORT="${E2E_WEB_PORT:-15173}"
E2E_JWT_SECRET="${E2E_JWT_SECRET:-e2e-jwt-secret-not-for-production-32chars}"
E2E_TOTP_ENCRYPTION_KEY="${E2E_TOTP_ENCRYPTION_KEY:-e2e-totp-encryption-key-not-for-prod-32}"

run_psql() {
  if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx "$PG_CONTAINER"; then
    PGPASSWORD="$PG_PASSWORD" docker exec -i -e PGPASSWORD "$PG_CONTAINER" psql "$@"
  else
    PGPASSWORD="$PG_PASSWORD" psql -h "$PG_HOST" -p "$PG_PORT" "$@"
  fi
}

API_PID=""
API_LOG="$(mktemp -t payroll-e2e-api.XXXXXX.log)"
E2E_TOTP_STATE_FILE="$(mktemp -t payroll-e2e-totp.XXXXXX.json)"
rm -f "$E2E_TOTP_STATE_FILE"
TEST_EXIT_CODE=0

cleanup() {
  local exit_code="${1:-0}"
  if [[ -n "$API_PID" ]] && kill -0 "$API_PID" >/dev/null 2>&1; then
    kill "$API_PID" >/dev/null 2>&1 || true
    wait "$API_PID" >/dev/null 2>&1 || true
  fi
  if [[ "$exit_code" -ne 0 && -s "$API_LOG" ]]; then
    echo "=== E2E API server log tail ===" >&2
    tail -n 60 "$API_LOG" >&2 || true
  fi
  rm -f "$API_LOG" "$E2E_TOTP_STATE_FILE"
}

trap 'rc=$?; cleanup "$rc"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

if [[ "${E2E_SKIP_DB_RECREATE:-0}" != "1" ]]; then
  echo "Recreating isolated E2E database '$E2E_DB' on ${PG_HOST}:${PG_PORT}..."
  run_psql -U "$PG_USER" -d postgres -v ON_ERROR_STOP=1 <<SQL
DROP DATABASE IF EXISTS "$E2E_DB" WITH (FORCE);
CREATE DATABASE "$E2E_DB" OWNER "$PG_USER";
SQL
fi

if [[ "${E2E_SKIP_BACKEND_BUILD:-0}" != "1" ]]; then
  echo "Building backend API and dev-seed binaries..."
  if [[ -n "${SQLX_OFFLINE:-}" ]]; then
    (cd "$REPO_ROOT/backend" && cargo build --features dev-seed --bin payroll-system --bin seed_scenarios)
  elif compgen -G "$REPO_ROOT/backend/.sqlx/query-*.json" >/dev/null 2>&1; then
    (cd "$REPO_ROOT/backend" && SQLX_OFFLINE=true cargo build --features dev-seed --bin payroll-system --bin seed_scenarios)
  else
    (cd "$REPO_ROOT/backend" && env -u SQLX_OFFLINE cargo build --features dev-seed --bin payroll-system --bin seed_scenarios)
  fi
fi

if [[ "${E2E_SKIP_WASM_BUILD:-0}" != "1" ]]; then
  echo "Building frontend WASM packages..."
  "$REPO_ROOT/scripts/build-wasm.sh"
fi

echo "Seeding E2E scenarios into '$E2E_DB'..."
DATABASE_URL="$TARGET_URL" \
TOTP_ENCRYPTION_KEY="$E2E_TOTP_ENCRYPTION_KEY" \
FRONTEND_URL="http://localhost:${E2E_WEB_PORT}" \
  "$REPO_ROOT/backend/target/debug/seed_scenarios" --reset

echo "Starting E2E API server on http://127.0.0.1:${E2E_API_PORT}..."
DATABASE_URL="$TARGET_URL" \
JWT_SECRET="$E2E_JWT_SECRET" \
TOTP_ENCRYPTION_KEY="$E2E_TOTP_ENCRYPTION_KEY" \
JWT_EXPIRY_HOURS="1" \
SERVER_HOST="127.0.0.1" \
SERVER_PORT="$E2E_API_PORT" \
FRONTEND_URL="http://localhost:${E2E_WEB_PORT}" \
WEBAUTHN_RP_ID="localhost" \
WEBAUTHN_RP_ORIGIN="http://localhost:${E2E_WEB_PORT}" \
TRUST_PROXY_HEADERS="true" \
CLIENT_IP_HEADER="x-e2e-client-ip" \
TURNSTILE_SECRET_KEY="" \
RUST_LOG="warn,payroll_system=info" \
  "$REPO_ROOT/backend/target/debug/payroll-system" >"$API_LOG" 2>&1 &
API_PID=$!

healthy=0
for _ in $(seq 1 120); do
  if ! kill -0 "$API_PID" >/dev/null 2>&1; then
    echo "ERROR: E2E API server exited prematurely" >&2
    exit 1
  fi
  if curl -fsS "http://127.0.0.1:${E2E_API_PORT}/api/health" >/dev/null 2>&1; then
    healthy=1
    break
  fi
  sleep 0.5
done

if [[ "$healthy" -ne 1 ]]; then
  echo "ERROR: E2E API server did not become healthy within 60s" >&2
  exit 1
fi

echo "Running Playwright E2E suite against http://localhost:${E2E_WEB_PORT}..."
set +e
(
  cd "$REPO_ROOT/frontend"
  E2E_API_PORT="$E2E_API_PORT" \
  E2E_WEB_PORT="$E2E_WEB_PORT" \
  E2E_TOTP_STATE_FILE="$E2E_TOTP_STATE_FILE" \
  bunx playwright test "$@"
)
TEST_EXIT_CODE=$?
set -e

exit "$TEST_EXIT_CODE"
