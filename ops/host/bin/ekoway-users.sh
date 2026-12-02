#!/usr/bin/env bash
# Read-only: inventory login accounts that have Ekoway Hardware membership.
# Public Actions output is numeric totals only. The detailed report is mailed
# to the alert address and is never echoed to stdout/stderr of the workflow.
set -Eeuo pipefail
umask 077

tmpd=$(mktemp -d) || exit 1
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
# The caller sends stdout/stderr to a public Actions log. Route probes and
# mailer chatter to the private report; use fd 3 for the fixed public summary.
exec 3>&1
exec >>"$out" 2>&1

# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

payroll_psql() {
  docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -c "$0"' \
    "$1"
}

[[ $EUID -eq 0 || -n "${EKOWAY_USERS_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

# Tagged so tests can distinguish the counts query from the private report.
# Never select bank, IC, salary, employee email, phone, photos, password
# hashes, or other secrets. User email is the login name and is mailed only.
COUNTS_SQL=$(cat <<'SQL'
/* ekoway_users_counts */
WITH memberships AS (
  SELECT user_id, company_id FROM user_companies
  UNION
  SELECT id AS user_id, company_id FROM users WHERE company_id IS NOT NULL
),
named AS (
  SELECT m.user_id, m.company_id, c.name
  FROM memberships m
  JOIN companies c ON c.id = m.company_id
),
per_user AS (
  SELECT
    user_id,
    count(*) AS company_count,
    count(*) FILTER (WHERE lower(btrim(name)) = 'ekoway hardware') AS ekoway_count
  FROM named
  GROUP BY user_id
),
classified AS (
  SELECT
    CASE
      WHEN 'super_admin' = ANY(u.roles) THEN 'skip_super_admin'
      WHEN 'admin' = ANY(u.roles) THEN 'skip_admin'
      WHEN COALESCE(p.ekoway_count, 0) = 0 THEN 'skip_not_ekoway'
      WHEN COALESCE(p.company_count, 0) <> 1 OR COALESCE(p.ekoway_count, 0) <> 1 THEN 'skip_also_other_company'
      WHEN u.roles && ARRAY['payroll_admin','hr_manager','finance','exec','manager']::varchar[] THEN 'needs_confirmation'
      WHEN COALESCE(u.is_active, FALSE) IS NOT TRUE THEN 'needs_confirmation'
      ELSE 'reset_candidate'
    END AS class
  FROM users u
  LEFT JOIN per_user p ON p.user_id = u.id
  WHERE u.deleted_at IS NULL
    AND COALESCE(p.ekoway_count, 0) > 0
)
SELECT
  count(*),
  count(*) FILTER (WHERE class <> 'skip_also_other_company' AND class <> 'skip_not_ekoway'),
  count(*) FILTER (WHERE class = 'skip_super_admin'),
  count(*) FILTER (WHERE class = 'skip_admin'),
  count(*) FILTER (WHERE class = 'skip_also_other_company'),
  count(*) FILTER (WHERE class = 'needs_confirmation'),
  count(*) FILTER (WHERE class = 'reset_candidate')
FROM classified
SQL
)

if ! counts=$(payroll_psql "$COUNTS_SQL" 2>/dev/null); then
  die "ekoway user counts unavailable"
fi
[[ "$counts" =~ ^[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+$ ]] ||
  die "unexpected ekoway user response"
IFS='|' read -r ekoway_members ekoway_only excluded_super_admin excluded_admin excluded_also_other_company needs_confirmation reset_candidates <<< "$counts"

{
  echo "Ekoway Hardware login inventory (read-only). Times are Asia/Kuala Lumpur (MYT)."
  echo "Nothing was changed. Login name is the account email."
  echo "columns: class | email | roles | user_full_name | employee_number | employee_name | last_login_myt | active | totp_enabled | companies"
  echo
  payroll_psql "$(cat <<'SQL'
/* ekoway_users_report */
WITH memberships AS (
  SELECT user_id, company_id FROM user_companies
  UNION
  SELECT id AS user_id, company_id FROM users WHERE company_id IS NOT NULL
),
named AS (
  SELECT m.user_id, m.company_id, c.name
  FROM memberships m
  JOIN companies c ON c.id = m.company_id
),
per_user AS (
  SELECT
    user_id,
    count(*) AS company_count,
    count(*) FILTER (WHERE lower(btrim(name)) = 'ekoway hardware') AS ekoway_count,
    string_agg(name, ', ' ORDER BY name) AS company_names
  FROM named
  GROUP BY user_id
)
SELECT
  CASE
    WHEN 'super_admin' = ANY(u.roles) THEN 'skip_super_admin'
    WHEN 'admin' = ANY(u.roles) THEN 'skip_admin'
    WHEN COALESCE(p.ekoway_count, 0) = 0 THEN 'skip_not_ekoway'
    WHEN COALESCE(p.company_count, 0) <> 1 OR COALESCE(p.ekoway_count, 0) <> 1 THEN 'skip_also_other_company'
    WHEN u.roles && ARRAY['payroll_admin','hr_manager','finance','exec','manager']::varchar[] THEN 'needs_confirmation'
    WHEN COALESCE(u.is_active, FALSE) IS NOT TRUE THEN 'needs_confirmation'
    ELSE 'reset_candidate'
  END,
  u.email,
  array_to_string(u.roles, ','),
  u.full_name,
  coalesce(e.employee_number, ''),
  coalesce(e.full_name, ''),
  coalesce(to_char(u.last_login AT TIME ZONE 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:MI:SS'), 'never'),
  CASE WHEN u.is_active THEN 'yes' ELSE 'no' END,
  CASE WHEN EXISTS (
    SELECT 1 FROM user_totp t
    WHERE t.user_id = u.id AND t.enabled IS TRUE AND t.confirmed_at IS NOT NULL
  ) THEN 'yes' ELSE 'no' END,
  coalesce(p.company_names, '')
FROM users u
LEFT JOIN per_user p ON p.user_id = u.id
LEFT JOIN employees e ON e.id = u.employee_id
WHERE u.deleted_at IS NULL
  AND COALESCE(p.ekoway_count, 0) > 0
ORDER BY
  CASE
    WHEN 'super_admin' = ANY(u.roles) THEN 4
    WHEN 'admin' = ANY(u.roles) THEN 3
    WHEN COALESCE(p.company_count, 0) <> 1 OR COALESCE(p.ekoway_count, 0) <> 1 THEN 5
    WHEN u.roles && ARRAY['payroll_admin','hr_manager','finance','exec','manager']::varchar[] THEN 2
    WHEN COALESCE(u.is_active, FALSE) IS NOT TRUE THEN 2
    ELSE 1
  END,
  u.email
SQL
  )" || echo '(query failed)'
} >>"$out" 2>&1

ho_mail_rich \
  "Ekoway Hardware login inventory" \
  "info" \
  "Ekoway Hardware login inventory" \
  "Read-only inventory of login accounts with Ekoway Hardware membership. Nothing was changed. Public Actions output has totals only." \
  "" "" "$out"

printf 'ekoway_members=%s\nekoway_only=%s\nexcluded_super_admin=%s\nexcluded_admin=%s\nexcluded_also_other_company=%s\nneeds_confirmation=%s\nreset_candidates=%s\nreport_mailed=yes\n' \
  "$ekoway_members" "$ekoway_only" "$excluded_super_admin" "$excluded_admin" "$excluded_also_other_company" "$needs_confirmation" "$reset_candidates" >&3
exit 0
