#!/usr/bin/env bash
# Read-only: how many Salim Inn staff the auto-absent job would mark on
# this weekend (Sat+Sun, company timezone, usually Asia/Kuala_Lumpur).
# Mirrors mark_absent_returning, including the 7-day skip for staff who
# have no personal shift. Never writes attendance, never touches Ekoway.
#
# Run by .github/workflows/host-ops.yml (mode=salim-inn-auto-absent-preview).
# Public Actions output is totals only (no names, bank, IC, salary, or email).
set -Eeuo pipefail
umask 077

# Pure helpers (unit-tested).
weekend_dates_sql() {
  cat <<'SQL'
SELECT
  CASE EXTRACT(DOW FROM local_today)::int
    WHEN 0 THEN local_today - 6
    WHEN 6 THEN local_today
    ELSE local_today + ((6 - EXTRACT(DOW FROM local_today)::int + 7) % 7)
  END AS sat,
  CASE EXTRACT(DOW FROM local_today)::int
    WHEN 0 THEN local_today
    WHEN 6 THEN local_today + 1
    ELSE local_today + ((6 - EXTRACT(DOW FROM local_today)::int + 7) % 7) + 1
  END AS sun
FROM (SELECT (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date AS local_today) t
SQL
}

# ── host-only below ──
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

[[ $EUID -eq 0 || -n "${SALIM_WORKING_DAYS_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

company_sql=$(cat <<'SQL'
SELECT c.id::text,
       c.name,
       COALESCE(c.timezone, 'Asia/Kuala_Lumpur')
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
IFS='|' read -r company_id company_name tz <<<"${company_rows[0]}"
[[ -n "$company_id" ]] || die "Salim Inn id missing"
if grep -qi 'ekoway' <<<"$company_name"; then
  die "refusing to continue: resolved name is not Salim Inn"
fi

pattern_row=$(payroll_psql "
SELECT COALESCE(string_agg(CASE WHEN is_working_day THEN '1' ELSE '0' END, '' ORDER BY day_of_week), '')
FROM working_day_config
WHERE company_id = '${company_id}'::uuid
")
case "$pattern_row" in
  1111111) pattern=all_seven ;;
  0111110) pattern=weekdays_mon_fri ;;
  '') pattern=default_mon_fri ;;
  *) pattern="custom:${pattern_row}" ;;
esac

weekend_row=$(payroll_psql "$(weekend_dates_sql)")
[[ -n "$weekend_row" ]] || die "weekend dates query returned no row"
IFS='|' read -r sat sun <<<"$weekend_row"
[[ -n "$sat" && -n "$sun" ]] || die "weekend dates missing"

# Same owed-day rule as mark_absent_returning: personal shift wins;
# a 7-day company without a personal shift is skipped; otherwise the
# company calendar (or Mon–Fri default) applies. Late overnight shifts
# are judged the next day and are not counted here. Read-only: no INSERT.
preview_for() {
  local target=$1
  payroll_psql "
SELECT count(*)::text
FROM employees e
LEFT JOIN working_day_config wdc
    ON wdc.company_id = e.company_id
    AND wdc.day_of_week = EXTRACT(DOW FROM '${target}'::date)::int
LEFT JOIN LATERAL effective_employee_shift(e.id, '${target}'::date) ews ON TRUE
WHERE e.company_id = '${company_id}'::uuid
  AND e.is_active = TRUE
  AND e.deleted_at IS NULL
  AND e.date_joined <= '${target}'::date
  AND (e.date_resigned IS NULL OR e.date_resigned >= '${target}'::date)
  AND CASE
        WHEN ews.is_active IS TRUE
            THEN NOT ews.is_day_off AND NOT ews.is_open AND ews.start_time < TIME '12:30'
        WHEN (
            SELECT COUNT(*) = 7 AND bool_and(is_working_day)
            FROM working_day_config w
            WHERE w.company_id = e.company_id
        ) THEN FALSE
        WHEN EXISTS (
            SELECT 1 FROM working_day_config w
            WHERE w.company_id = e.company_id
        ) THEN COALESCE(wdc.is_working_day, FALSE)
        ELSE EXTRACT(DOW FROM '${target}'::date)::int BETWEEN 1 AND 5
      END
  AND NOT EXISTS (
      SELECT 1 FROM holidays h
      WHERE h.company_id = e.company_id
        AND (
            h.date = '${target}'::date
            OR (
                h.is_recurring
                AND h.date <= '${target}'::date
                AND EXTRACT(MONTH FROM h.date)::int = EXTRACT(MONTH FROM '${target}'::date)::int
                AND EXTRACT(DAY FROM h.date)::int = EXTRACT(DAY FROM '${target}'::date)::int
            )
        )
  )
  AND NOT EXISTS (
      SELECT 1 FROM leave_requests lr
      WHERE lr.employee_id = e.id
        AND lr.status = 'approved'
        AND '${target}'::date BETWEEN lr.start_date AND lr.end_date
  )
  AND NOT EXISTS (
      SELECT 1 FROM attendance_records ar
      WHERE ar.employee_id = e.id
        AND ar.check_in_at >= ('${target}'::date)::timestamp AT TIME ZONE '${tz}'
        AND ar.check_in_at < ('${target}'::date + 1)::timestamp AT TIME ZONE '${tz}'
  )
"
}

would_sat=$(preview_for "$sat")
would_sun=$(preview_for "$sun")
[[ -n "$would_sat" && -n "$would_sun" ]] || die "preview counts query returned no row"

staff_row=$(payroll_psql "
SELECT
  count(*)::text,
  count(*) FILTER (
    WHERE EXISTS (
      SELECT 1 FROM employee_work_schedules s
      WHERE s.employee_id = e.id AND s.is_active = TRUE
    )
  )::text,
  count(*) FILTER (
    WHERE NOT EXISTS (
      SELECT 1 FROM employee_work_schedules s
      WHERE s.employee_id = e.id AND s.is_active = TRUE
    )
  )::text
FROM employees e
WHERE e.company_id = '${company_id}'::uuid
  AND e.is_active = TRUE
  AND e.deleted_at IS NULL
  AND (e.date_resigned IS NULL OR e.date_resigned >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date)
")
[[ -n "$staff_row" ]] || die "staff counts query returned no row"
IFS='|' read -r staff_active staff_with_own staff_without_own <<<"$staff_row"

{
  printf 'company=Salim Inn\n'
  printf 'action=preview\n'
  printf 'applied=0\n'
  printf 'calendar=%s\n' "$pattern"
  printf 'sat=%s\n' "$sat"
  printf 'sun=%s\n' "$sun"
  printf 'would_mark_sat=%s\n' "$would_sat"
  printf 'would_mark_sun=%s\n' "$would_sun"
  printf 'staff_active=%s\n' "$staff_active"
  printf 'staff_with_own_schedule=%s\n' "$staff_with_own"
  printf 'staff_without_own_schedule=%s\n' "$staff_without_own"
} >&3

{
  printf 'Salim Inn auto-absent weekend preview (read-only)\n'
  printf 'company name: %s\n' "$company_name"
  printf 'calendar: %s\n' "$pattern"
  printf 'Saturday %s would mark: %s\n' "$sat" "$would_sat"
  printf 'Sunday %s would mark: %s\n' "$sun" "$would_sun"
  printf 'Active staff: %s (own schedule %s, no own schedule %s)\n' \
    "$staff_active" "$staff_with_own" "$staff_without_own"
  printf '\nNo attendance records were changed. Ekoway was not touched.\n'
}

if type ho_mail >/dev/null 2>&1; then
  ho_mail "PayrollMY: Salim Inn auto-absent weekend preview" info <"$out" || true
fi
