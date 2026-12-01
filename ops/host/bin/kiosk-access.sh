#!/usr/bin/env bash
# Read-only kiosk-access mode. Public Actions output is limited to totals.
set -Eeuo pipefail
umask 077

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

payroll_psql() {
  docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -c "$0"' \
    "$1"
}

[[ $EUID -eq 0 || -n "${KIOSK_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

# Select only arithmetic totals. Neither SQL output nor database diagnostics
# reach stdout/stderr until the complete response passes a numeric shape check.
if ! counts=$(payroll_psql "
SELECT
  count(*) FILTER (WHERE u.roles && ARRAY['super_admin','admin','manager']::varchar[]),
  count(*) FILTER (WHERE u.is_active AND u.roles && ARRAY['super_admin','admin','manager']::varchar[]),
  count(*) FILTER (WHERE 'super_admin' = ANY(u.roles)),
  count(*) FILTER (WHERE u.is_active AND 'super_admin' = ANY(u.roles)),
  (SELECT count(*) FROM attendance_kiosk_credentials),
  (SELECT count(*) FROM attendance_kiosk_credentials WHERE revoked_at IS NULL)
FROM users u
WHERE u.deleted_at IS NULL
" 2>/dev/null); then
  die "kiosk inventory counts unavailable"
fi
[[ "$counts" =~ ^[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+$ ]] ||
  die "unexpected kiosk inventory response"
IFS='|' read -r privileged active_privileged super_admins active_super_admins kiosks active_kiosks <<< "$counts"
printf 'privileged_accounts=%s\nactive_privileged_accounts=%s\nsuper_admin_accounts=%s\nactive_super_admin_accounts=%s\nkiosk_credentials=%s\nactive_kiosk_credentials=%s\n' \
  "$privileged" "$active_privileged" "$super_admins" "$active_super_admins" "$kiosks" "$active_kiosks"
