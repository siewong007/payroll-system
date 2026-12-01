#!/usr/bin/env bash
# Read-only: how kiosk minting is scoped in production (active company and
# memberships for privileged accounts, plus kiosk inventory).
#
# Run by .github/workflows/host-ops.yml (mode=kiosk-access).
# PUBLIC Actions log: company names, roles, and counts only — never emails,
# names, IDs, or secrets.
set -Eeuo pipefail
umask 077

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

payroll_psql() {
  docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F " | " -v ON_ERROR_STOP=1 -c "$0"' \
    "$1"
}

[[ $EUID -eq 0 || -n "${KIOSK_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker missing"
docker ps --format '{{.Names}}' | grep -qx payroll-db || die "payroll-db container not running"

log "===== Privileged accounts (no names or emails) ====="
log "columns: active | roles | active_company | memberships | employee_linked"
payroll_psql "
SELECT
  CASE WHEN u.is_active THEN 'active' ELSE 'inactive' END,
  array_to_string(ARRAY(SELECT r FROM unnest(u.roles) AS r ORDER BY 1), ','),
  coalesce(ac.name, '(none)'),
  coalesce((
    SELECT string_agg(c.name, ', ' ORDER BY c.name)
    FROM user_companies uc
    JOIN companies c ON c.id = uc.company_id
    WHERE uc.user_id = u.id
  ), '(none)'),
  CASE WHEN u.employee_id IS NULL THEN 'no' ELSE 'yes' END
FROM users u
LEFT JOIN companies ac ON ac.id = u.company_id
WHERE u.deleted_at IS NULL
  AND u.roles && ARRAY['super_admin','admin','manager']::varchar[]
ORDER BY
  CASE WHEN 'super_admin' = ANY(u.roles) THEN 0
       WHEN 'admin' = ANY(u.roles) THEN 1
       ELSE 2 END,
  u.created_at
"

log "===== Super admin count ====="
payroll_psql "
SELECT count(*) FILTER (WHERE 'super_admin' = ANY(roles) AND deleted_at IS NULL AND is_active)
  || ' active / '
  || count(*) FILTER (WHERE 'super_admin' = ANY(roles) AND deleted_at IS NULL)
  || ' total not-deleted'
FROM users
"

log "===== Kiosk credentials ====="
log "columns: company | label | status"
payroll_psql "
SELECT c.name, k.label,
  CASE WHEN k.revoked_at IS NULL THEN 'active' ELSE 'revoked' END
FROM attendance_kiosk_credentials k
JOIN companies c ON c.id = k.company_id
ORDER BY c.name, k.revoked_at IS NULL DESC, k.label
"
