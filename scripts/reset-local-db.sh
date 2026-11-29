#!/usr/bin/env bash
set -euo pipefail

# Drops and recreates the local development PostgreSQL database, then runs the
# full SQLx migration chain (0001_schema, 0002_seed, and any 0003_*+ files).
# Refuses non-local DATABASE_URL hosts so it can never wipe a remote database.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [[ -f "$REPO_ROOT/.env" ]]; then
  set -a
  # shellcheck source=/dev/null
  source "$REPO_ROOT/.env"
  set +a
fi

PG_USER="${POSTGRES_USER:-payroll}"
PG_PASSWORD="${POSTGRES_PASSWORD:-}"
PG_DB="${POSTGRES_DB:-payroll_db}"
PG_HOST="${POSTGRES_HOST:-127.0.0.1}"
PG_PORT="${POSTGRES_PORT:-5434}"
PG_CONTAINER="${PG_CONTAINER:-payroll-system-db-1}"

if [[ -n "${DATABASE_URL:-}" ]]; then
  parsed_host="$(node -e 'const u = new URL(process.argv[1]); console.log(u.hostname);' "$DATABASE_URL" 2>/dev/null || true)"
  parsed_port="$(node -e 'const u = new URL(process.argv[1]); console.log(u.port || "5432");' "$DATABASE_URL" 2>/dev/null || true)"
  parsed_db="$(node -e 'const u = new URL(process.argv[1]); console.log(u.pathname.replace(/^\//, ""));' "$DATABASE_URL" 2>/dev/null || true)"
  parsed_user="$(node -e 'const u = new URL(process.argv[1]); console.log(decodeURIComponent(u.username || ""));' "$DATABASE_URL" 2>/dev/null || true)"
  parsed_pass="$(node -e 'const u = new URL(process.argv[1]); console.log(decodeURIComponent(u.password || ""));' "$DATABASE_URL" 2>/dev/null || true)"
  [[ -n "$parsed_host" ]] && PG_HOST="$parsed_host"
  [[ -n "$parsed_port" ]] && PG_PORT="$parsed_port"
  [[ -n "$parsed_db" ]] && PG_DB="$parsed_db"
  [[ -n "$parsed_user" ]] && PG_USER="$parsed_user"
  [[ -n "$parsed_pass" ]] && PG_PASSWORD="$parsed_pass"
fi

if [[ "$PG_HOST" != "127.0.0.1" && "$PG_HOST" != "localhost" && "$PG_HOST" != "::1" ]]; then
  echo "ERROR: refusing to reset non-local database host '$PG_HOST'" >&2
  exit 1
fi

if [[ -z "$PG_PASSWORD" ]]; then
  echo "ERROR: POSTGRES_PASSWORD (or DATABASE_URL password) is required" >&2
  exit 1
fi

TARGET_URL="postgres://${PG_USER}:${PG_PASSWORD}@${PG_HOST}:${PG_PORT}/${PG_DB}"

run_psql() {
  if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx "$PG_CONTAINER"; then
    docker exec -i -e PGPASSWORD="$PG_PASSWORD" "$PG_CONTAINER" psql "$@"
  else
    PGPASSWORD="$PG_PASSWORD" psql -h "$PG_HOST" -p "$PG_PORT" "$@"
  fi
}

echo "Resetting local database '$PG_DB' on ${PG_HOST}:${PG_PORT}..."
run_psql -U "$PG_USER" -d postgres -v ON_ERROR_STOP=1 <<SQL
DROP DATABASE IF EXISTS "$PG_DB" WITH (FORCE);
CREATE DATABASE "$PG_DB" OWNER "$PG_USER";
SQL

echo "Applying migrations from backend/migrations..."
(cd "$REPO_ROOT/backend" && DATABASE_URL="$TARGET_URL" cargo sqlx migrate run)

expected_count="$(find "$REPO_ROOT/backend/migrations" -maxdepth 1 -name '*.sql' | wc -l | tr -d ' ')"
applied_count="$(run_psql -U "$PG_USER" -d "$PG_DB" -At -v ON_ERROR_STOP=1 -c "SELECT COUNT(*) FROM public._sqlx_migrations WHERE success = TRUE;")"

if [[ "$applied_count" != "$expected_count" ]]; then
  echo "ERROR: expected $expected_count migrations applied, got $applied_count" >&2
  exit 1
fi

echo "Local database reset complete ($applied_count migrations applied)."
