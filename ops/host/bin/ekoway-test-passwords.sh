#!/usr/bin/env bash
# One-off: set pre-hashed bcrypt passwords on eligible Ekoway Hardware-only
# non-admin test accounts. Hashes come from the incoming bundle secret
# EKOWAY_TEST_PASSWORD_HASHES (or HASHES_FILE in tests). The secret is not
# installed on the host. Public Actions output is numeric totals only.
# Details (emails and classes, never hashes or plaintext) are mailed.
set -Eeuo pipefail
umask 077

tmpd=$(mktemp -d) || exit 1
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
exec 3>&1
exec >>"$out" 2>&1

# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

# Bcrypt cost-12 hash as produced by the app (auth_service::hash_password).
is_bcrypt12() {
  [[ "$1" =~ ^\$2[aby]\$12\$[A-Za-z0-9./]{53}$ ]]
}

is_email() {
  [[ "$1" =~ ^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}$ ]]
}

resolve_hashes_file() {
  if [[ -n "${HASHES_FILE:-}" ]]; then
    [[ -f "$HASHES_FILE" ]] || return 1
    printf '%s\n' "$HASHES_FILE"
    return
  fi
  if [[ -n "${BUNDLE:-}" && -s "$BUNDLE/secrets/EKOWAY_TEST_PASSWORD_HASHES" ]]; then
    printf '%s\n' "$BUNDLE/secrets/EKOWAY_TEST_PASSWORD_HASHES"
    return
  fi
  return 1
}

# Write parsed email<TAB>hash lines to $1. Reject the whole file on any error.
parse_hashes() {
  local src=$1 dest=$2 line email hash key
  : >"$dest"
  declare -A seen=()
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ -z "$line" || "$line" =~ ^[[:space:]]*# ]] && continue
    line=${line//$'\r'/}
    if [[ "$line" == *$'\t'* ]]; then
      email=${line%%$'\t'*}
      hash=${line#*$'\t'}
    elif [[ "$line" == *'|'* ]]; then
      email=${line%%|*}
      hash=${line#*|}
    else
      die "password hash secret has a malformed line"
    fi
    email=${email,,}
    email=${email##[[:space:]]}
    email=${email%%[[:space:]]}
    hash=${hash##[[:space:]]}
    hash=${hash%%[[:space:]]}
    is_email "$email" || die "password hash secret has an invalid login name"
    is_bcrypt12 "$hash" || die "password hash secret has an invalid hash"
    key=$email
    if [[ -n "${seen[$key]:-}" ]]; then
      die "password hash secret has a duplicate login name"
    fi
    seen[$key]=1
    printf '%s\t%s\n' "$email" "$hash" >>"$dest"
  done < "$src"
  [[ -s "$dest" ]] || die "password hash secret is empty"
}

hex_encode() {
  printf '%s' "$1" | xxd -p -c 256 | tr -d '\n'
}

[[ $EUID -eq 0 || -n "${EKOWAY_USERS_ALLOW_NONROOT:-}" ]] || die "must run as root"

src=
if ! src=$(resolve_hashes_file); then
  die "password hash secret missing"
fi

parse_hashes "$src" "$tmpd/pairs"
secret_rows=$(wc -l < "$tmpd/pairs")
secret_rows=${secret_rows//[[:space:]]/}

# Test hook: skip the database and emit a fixture counts line.
if [[ -n "${APPLY_FIXTURE:-}" ]]; then
  [[ "$APPLY_FIXTURE" =~ ^[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+$ ]] || die "unexpected ekoway password response"
  IFS='|' read -r updated skipped_not_eligible skipped_unknown sessions_revoked <<< "$APPLY_FIXTURE"
  printf 'fixture apply; no database changes\n' >>"$out"
  ho_mail_rich \
    "Ekoway test password apply" \
    "info" \
    "Ekoway test password apply" \
    "Fixture run; no passwords were changed." \
    "" "" "$out"
  printf 'secret_rows=%s\nupdated=%s\nskipped_not_eligible=%s\nskipped_unknown=%s\nsessions_revoked=%s\nreport_mailed=yes\n' \
    "$secret_rows" "$updated" "$skipped_not_eligible" "$skipped_unknown" "$sessions_revoked" >&3
  exit 0
fi

command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"
command -v xxd >/dev/null 2>&1 || die "xxd unavailable"

{
  printf 'BEGIN;\n'
  printf 'CREATE TEMP TABLE _pw (email text PRIMARY KEY, password_hash text NOT NULL);\n'
  while IFS=$'\t' read -r email hash; do
    printf "INSERT INTO _pw (email, password_hash) VALUES (convert_from(decode('%s','hex'),'UTF8'), convert_from(decode('%s','hex'),'UTF8'));\n" \
      "$(hex_encode "$email")" "$(hex_encode "$hash")"
  done < "$tmpd/pairs"
  cat <<'SQL'
CREATE TEMP TABLE _eligible AS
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
)
SELECT u.id, lower(u.email) AS email, u.company_id
FROM users u
LEFT JOIN per_user p ON p.user_id = u.id
WHERE u.deleted_at IS NULL
  AND NOT ('super_admin' = ANY(u.roles))
  AND NOT ('admin' = ANY(u.roles))
  AND COALESCE(p.company_count, 0) = 1
  AND COALESCE(p.ekoway_count, 0) = 1
  AND NOT (u.roles && ARRAY['payroll_admin','hr_manager','finance','exec','manager']::varchar[])
  AND COALESCE(u.is_active, FALSE) IS TRUE;

CREATE TEMP TABLE _apply_report (
  class text NOT NULL,
  email text NOT NULL,
  reason text NOT NULL,
  user_id uuid,
  company_id uuid
);

INSERT INTO _apply_report (class, email, reason, user_id, company_id)
SELECT
  CASE
    WHEN e.id IS NULL AND u.id IS NULL THEN 'skipped_unknown'
    WHEN e.id IS NULL THEN 'skipped_not_eligible'
    ELSE 'updated'
  END,
  p.email,
  CASE
    WHEN e.id IS NULL AND u.id IS NULL THEN 'no matching login'
    WHEN e.id IS NULL THEN 'not an eligible Ekoway-only non-admin test account'
    ELSE 'password hash applied; sessions revoked'
  END,
  e.id,
  e.company_id
FROM _pw p
LEFT JOIN _eligible e ON e.email = p.email
LEFT JOIN users u ON lower(u.email) = p.email AND u.deleted_at IS NULL;

UPDATE users u
SET password_hash = p.password_hash,
    must_change_password = FALSE,
    failed_login_attempts = 0,
    login_locked_until = NULL,
    updated_at = NOW()
FROM _pw p
JOIN _eligible e ON e.email = p.email
WHERE u.id = e.id
  AND lower(u.email) = p.email;

CREATE TEMP TABLE _revoked_sessions AS
SELECT us.id
FROM user_sessions us
JOIN _apply_report r ON r.class = 'updated' AND us.user_id = r.user_id
WHERE us.revoked_at IS NULL;

UPDATE user_sessions us
SET revoked_at = NOW()
FROM _revoked_sessions s
WHERE us.id = s.id;

UPDATE refresh_tokens rt
SET revoked = TRUE, revoked_at = NOW()
FROM _apply_report r
WHERE r.class = 'updated' AND rt.user_id = r.user_id AND rt.revoked = FALSE;

DELETE FROM mfa_challenges mc
USING _apply_report r
WHERE r.class = 'updated' AND mc.user_id = r.user_id;

UPDATE push_subscriptions ps
SET revoked_at = NOW(), updated_at = NOW()
FROM _apply_report r
WHERE r.class = 'updated' AND ps.user_id = r.user_id AND ps.revoked_at IS NULL;

INSERT INTO audit_logs
  (company_id, user_id, action, entity_type, entity_id, old_values, new_values, description, ip_address, user_agent)
SELECT
  r.company_id,
  r.user_id,
  'ops_password_reset',
  'auth',
  r.user_id,
  NULL,
  '{"sessions_revoked": true, "source": "host-ops-ekoway-test-passwords"}'::jsonb,
  'Password reset via host-ops; all sessions revoked',
  NULL,
  NULL
FROM _apply_report r
WHERE r.class = 'updated';

CREATE TEMP TABLE _counts AS
SELECT
  (SELECT count(*) FROM _apply_report WHERE class = 'updated') AS updated,
  (SELECT count(*) FROM _apply_report WHERE class = 'skipped_not_eligible') AS skipped_not_eligible,
  (SELECT count(*) FROM _apply_report WHERE class = 'skipped_unknown') AS skipped_unknown,
  (SELECT count(*) FROM _revoked_sessions) AS sessions_revoked;

COMMIT;

SELECT 'COUNTS|' || updated || '|' || skipped_not_eligible || '|' || skipped_unknown || '|' || sessions_revoked
FROM _counts;
SELECT 'ROW|' || class || '|' || email || '|' || reason
FROM _apply_report
ORDER BY class, email;
SQL
} > "$tmpd/apply.sql"

remote_sql="/tmp/ekoway-test-pw.$$.sql"
if ! docker cp "$tmpd/apply.sql" "payroll-db:$remote_sql" 2>/dev/null; then
  die "could not stage password apply script"
fi
# shellcheck disable=SC2016
if ! apply_out=$(docker exec payroll-db sh -c \
  'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -f "$0"; ec=$?; rm -f "$0"; exit $ec' \
  "$remote_sql" 2>/dev/null); then
  die "password apply failed"
fi

counts_line=$(printf '%s\n' "$apply_out" | grep -E '^COUNTS\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+$' | tail -n 1 || true)
[[ -n "$counts_line" ]] || die "unexpected ekoway password response"
IFS='|' read -r _tag updated skipped_not_eligible skipped_unknown sessions_revoked <<< "$counts_line"

{
  echo "Ekoway Hardware test-account password apply. Times are Asia/Kuala Lumpur (MYT)."
  echo "Hashes and plaintext were not written to this report."
  echo "Eligible accounts had sessions revoked."
  echo "columns: class | email | reason"
  echo
  printf '%s\n' "$apply_out" | sed -n 's/^ROW|//p'
} >>"$out" 2>&1

# Drop apply output from the private mail construction memory as soon as rows are copied.
unset apply_out

ho_mail_rich \
  "Ekoway test password apply" \
  "info" \
  "Ekoway test password apply" \
  "Pre-hashed passwords were applied only to eligible Ekoway Hardware-only non-admin test accounts. Public Actions output has totals only. Hashes are not included." \
  "" "" "$out"

printf 'secret_rows=%s\nupdated=%s\nskipped_not_eligible=%s\nskipped_unknown=%s\nsessions_revoked=%s\nreport_mailed=yes\n' \
  "$secret_rows" "$updated" "$skipped_not_eligible" "$skipped_unknown" "$sessions_revoked" >&3
exit 0
