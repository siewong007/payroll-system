#!/usr/bin/env bash
# Set or report Salim Inn's company working days (hotel: all 7 days).
# Never touches Ekoway or any other company, and never changes attendance
# records, salaries, or unpaid-leave divisors.
#
# Run by .github/workflows/host-ops.yml:
#   salim-inn-working-days-status  — read-only
#   salim-inn-working-days-apply   — upsert Sat+Sun (and any missing weekdays)
#                                    as working days for the unique Salim Inn row
#
# Public Actions output is totals and the working-day pattern only. A detailed
# report (employee numbers, not bank / IC / salary / email) is mailed to the
# alert address when one is configured.
set -Eeuo pipefail
umask 077

LOOKBACK_DAYS=90
ACTION=${1:-status}

# Pure helpers (unit-tested; no docker, no mail).
pattern_label() {
  case "${1:-}" in
    '') echo default_mon_fri ;;
    0111110) echo weekdays_mon_fri ;;
    1111111) echo all_seven ;;
    *) echo "custom:${1}" ;;
  esac
}

# Sunday-first 0/1 string from "dow:flag" rows (flag t/true/1). Missing days
# are 0 here; an empty input means no rows (default Mon–Fri in the app).
pattern_from_rows() {
  local rows=${1-} out="" dow flag bit i
  if [[ -z "$rows" ]]; then
    printf '%s\n' ""
    return
  fi
  for i in 0 1 2 3 4 5 6; do
    bit=0
    while IFS='|' read -r dow flag; do
      [[ "$dow" == "$i" ]] || continue
      case "$flag" in
        t|true|TRUE|1) bit=1 ;;
      esac
    done <<<"$rows"
    out+="$bit"
  done
  printf '%s\n' "$out"
}

# ── host-only below (skipped by unit tests that source this file) ──
if [[ "${BASH_SOURCE[0]}" != "$0" ]]; then
  return 0
fi

tmpd=$(mktemp -d) || exit 1
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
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

case "$ACTION" in
  status|apply) ;;
  *) die "unknown action: $ACTION (use status or apply)" ;;
esac

[[ $EUID -eq 0 || -n "${SALIM_WORKING_DAYS_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

# Unique active company whose trimmed name is exactly "Salim Inn" (case-insensitive).
# Never selected by a leading match, so "Salim Inn 2" cannot be picked by accident.
company_sql=$(cat <<'SQL'
SELECT c.id::text,
       c.name,
       CASE WHEN c.unpaid_leave_divisor IS NULL THEN 'unset' ELSE 'set:' || c.unpaid_leave_divisor::text END
FROM companies c
WHERE lower(btrim(c.name)) = 'salim inn'
  AND c.is_active = TRUE
ORDER BY c.id
SQL
)

mapfile -t company_rows < <(payroll_psql "$company_sql")
n_companies=${#company_rows[@]}
if (( n_companies != 1 )); then
  die "expected exactly one active company named Salim Inn, found $n_companies"
fi
IFS='|' read -r company_id company_name divisor_state <<<"${company_rows[0]}"
[[ -n "$company_id" ]] || die "Salim Inn id missing"
# Belt and braces: never operate if the resolved name looks like Ekoway.
if grep -qi 'ekoway' <<<"$company_name"; then
  die "refusing to continue: resolved name is not Salim Inn"
fi

read_days_sql() {
  cat <<SQL
SELECT day_of_week::text, is_working_day::text
FROM working_day_config
WHERE company_id = '${company_id}'::uuid
ORDER BY day_of_week
SQL
}

days_before=$(payroll_psql "$(read_days_sql)" || true)
pattern_before=$(pattern_from_rows "$days_before")
label_before=$(pattern_label "$pattern_before")

counts_sql=$(cat <<SQL
WITH lookback AS (
  SELECT (date_trunc('day', now() AT TIME ZONE 'Asia/Kuala_Lumpur') - interval '${LOOKBACK_DAYS} days')
         AT TIME ZONE 'Asia/Kuala_Lumpur' AS start_ts,
         (date_trunc('day', now() AT TIME ZONE 'Asia/Kuala_Lumpur') + interval '1 day')
         AT TIME ZONE 'Asia/Kuala_Lumpur' AS end_ts
),
rec AS (
  SELECT ar.status, ar.method, ar.created_by, ar.notes, ar.employee_id,
         EXTRACT(DOW FROM (ar.check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur'))::int AS dow
  FROM attendance_records ar
  CROSS JOIN lookback w
  WHERE ar.company_id = '${company_id}'::uuid
    AND ar.check_in_at >= w.start_ts
    AND ar.check_in_at < w.end_ts
    AND EXTRACT(DOW FROM (ar.check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur'))::int IN (0, 6)
),
staff AS (
  SELECT e.id,
         EXISTS (
           SELECT 1 FROM employee_work_schedules s
           WHERE s.employee_id = e.id AND s.is_active = TRUE
         ) AS has_own,
         EXISTS (
           SELECT 1 FROM employee_work_schedules s
           WHERE s.employee_id = e.id AND s.is_active = TRUE AND s.is_day_off = TRUE
             AND s.day_of_week IN (0, 6)
         ) AS weekend_day_off
  FROM employees e
  WHERE e.company_id = '${company_id}'::uuid
    AND e.is_active = TRUE
    AND e.deleted_at IS NULL
    AND (e.date_resigned IS NULL OR e.date_resigned >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date)
)
SELECT
  (SELECT count(*) FROM rec WHERE status = 'absent' AND method = 'manual' AND created_by IS NULL
     AND notes = 'Auto-marked absent (no check-in recorded)') AS weekend_auto_absent,
  (SELECT count(*) FROM rec WHERE status = 'late') AS weekend_late,
  (SELECT count(*) FROM rec WHERE status = 'present') AS weekend_present,
  (SELECT count(*) FROM rec WHERE status NOT IN ('absent', 'late', 'present')) AS weekend_other,
  (SELECT count(*) FROM rec) AS weekend_records,
  (SELECT count(*) FROM staff) AS staff_active,
  (SELECT count(*) FROM staff WHERE has_own) AS staff_with_own_schedule,
  (SELECT count(*) FROM staff WHERE NOT has_own) AS staff_without_own_schedule,
  (SELECT count(*) FROM staff WHERE weekend_day_off) AS staff_with_weekend_day_off
SQL
)

counts_row=$(payroll_psql "$counts_sql")
[[ -n "$counts_row" ]] || die "weekend attendance counts query returned no row"
IFS='|' read -r weekend_auto_absent weekend_late weekend_present weekend_other weekend_records \
  staff_active staff_with_own staff_without_own staff_weekend_off \
  <<<"$counts_row"

review_sql=$(cat <<SQL
SELECT e.employee_number, count(*)::text
FROM attendance_records ar
JOIN employees e ON e.id = ar.employee_id
WHERE ar.company_id = '${company_id}'::uuid
  AND ar.check_in_at >= (date_trunc('day', now() AT TIME ZONE 'Asia/Kuala_Lumpur') - interval '${LOOKBACK_DAYS} days')
        AT TIME ZONE 'Asia/Kuala_Lumpur'
  AND ar.check_in_at < (date_trunc('day', now() AT TIME ZONE 'Asia/Kuala_Lumpur') + interval '1 day')
        AT TIME ZONE 'Asia/Kuala_Lumpur'
  AND EXTRACT(DOW FROM (ar.check_in_at AT TIME ZONE 'Asia/Kuala_Lumpur'))::int IN (0, 6)
  AND ar.status = 'absent'
  AND ar.method = 'manual'
  AND ar.created_by IS NULL
  AND ar.notes = 'Auto-marked absent (no check-in recorded)'
GROUP BY e.employee_number
ORDER BY e.employee_number
SQL
)
review_rows=$(payroll_psql "$review_sql" || true)

applied=0
label_after=$label_before
pattern_after=$pattern_before
if [[ "$ACTION" == apply ]]; then
  apply_sql=$(cat <<SQL
INSERT INTO working_day_config (company_id, day_of_week, is_working_day)
SELECT '${company_id}'::uuid, d, TRUE
FROM generate_series(0, 6) AS d
ON CONFLICT (company_id, day_of_week) DO UPDATE
  SET is_working_day = TRUE, updated_at = NOW()
SQL
)
  payroll_psql "$apply_sql" >/dev/null
  days_after=$(payroll_psql "$(read_days_sql)")
  pattern_after=$(pattern_from_rows "$days_after")
  label_after=$(pattern_label "$pattern_after")
  if [[ "$label_after" != all_seven ]]; then
    die "apply ran but working days are $label_after, not all_seven"
  fi
  applied=1
fi

{
  printf 'company=Salim Inn\n'
  printf 'action=%s\n' "$ACTION"
  printf 'applied=%s\n' "$applied"
  printf 'before=%s\n' "$label_before"
  printf 'after=%s\n' "$label_after"
  printf 'unpaid_leave_divisor=%s\n' "$divisor_state"
  printf 'lookback_days=%s\n' "$LOOKBACK_DAYS"
  printf 'weekend_auto_absent=%s\n' "$weekend_auto_absent"
  printf 'weekend_late=%s\n' "$weekend_late"
  printf 'weekend_present=%s\n' "$weekend_present"
  printf 'weekend_other=%s\n' "$weekend_other"
  printf 'weekend_records=%s\n' "$weekend_records"
  printf 'staff_active=%s\n' "$staff_active"
  printf 'staff_with_own_schedule=%s\n' "$staff_with_own"
  printf 'staff_without_own_schedule=%s\n' "$staff_without_own"
  printf 'staff_with_weekend_day_off=%s\n' "$staff_weekend_off"
} >&3

{
  printf 'Salim Inn working days (%s)\n' "$ACTION"
  printf 'company name: %s\n' "$company_name"
  printf 'before: %s (%s)\n' "$label_before" "${pattern_before:-empty}"
  printf 'after: %s (%s)\n' "$label_after" "${pattern_after:-empty}"
  printf 'unpaid_leave_divisor: %s\n' "$divisor_state"
  printf 'applied: %s\n' "$applied"
  printf '\nWeekend attendance in the last %s days (Sat+Sun, MYT):\n' "$LOOKBACK_DAYS"
  printf '  auto-absent: %s\n' "$weekend_auto_absent"
  printf '  late: %s\n' "$weekend_late"
  printf '  present: %s\n' "$weekend_present"
  printf '  other: %s\n' "$weekend_other"
  printf '  records: %s\n' "$weekend_records"
  printf '\nActive staff: %s (own schedule %s, no own schedule %s, weekend Day off %s)\n' \
    "$staff_active" "$staff_with_own" "$staff_without_own" "$staff_weekend_off"
  printf '\nAuto-absent weekend rows by employee number (no names, bank, IC, salary, or email):\n'
  if [[ -z "$review_rows" ]]; then
    printf '  none\n'
  else
    printf '%s\n' "$review_rows" | awk -F'|' '{printf "  %s: %s\n", $1, $2}'
  fi
  printf '\nNo attendance records were changed. Ekoway was not touched.\n'
} 

if type ho_mail >/dev/null 2>&1; then
  ho_mail "PayrollMY: Salim Inn working days ($ACTION)" info <"$out" || true
fi
