#!/usr/bin/env bash
# Read-only production data audit (attendance first, then payroll / leave /
# integrity / indexes) for every active company, labelled Ekoway / Salim Inn /
# Other. Counts and distributions only: no names, IC, bank, salary, email,
# tokens, kiosk links or IP addresses are ever selected into the output.
#
# Safety: every statement runs with default_transaction_read_only=on and must
# start with WITH/SELECT/SHOW; nothing here can INSERT/UPDATE/DELETE.
#
# Run by .github/workflows/host-ops.yml (mode=data-audit). Output is public.
# Line format: <check>|<company>|<value...>  (see the three helpers below)
set -Eeuo pipefail
umask 077

# ── pure helpers (unit-tested; also used by the host-only part) ──
audit_co_cte() {
  cat <<'SQL'
co AS (
  SELECT c.id,
         CASE WHEN lower(c.name) LIKE 'ekoway%' THEN 'Ekoway'
              WHEN lower(btrim(c.name)) = 'salim inn' THEN 'Salim Inn'
              ELSE 'Other' END AS lbl,
         c.timezone AS tz
  FROM companies c WHERE c.is_active
)
SQL
}

audit_a_cte() {
  cat <<'SQL'
a AS (
  SELECT ar.id, ar.company_id, ar.employee_id, ar.check_in_at, ar.check_out_at,
         ar.method, ar.status, ar.notes, ar.created_by, ar.created_at, ar.updated_at,
         ar.hours_worked, ar.overtime_hours, ar.is_outside_geofence, ar.is_offsite_network,
         ar.is_untrusted_device, ar.latitude, ar.anomaly_flags, ar.qr_token_id,
         ar.check_in_device_id, ar.check_in_photo_url, ar.check_in_photo_purged_at, ar.check_out_photo_purged_at,
         co.lbl, co.tz,
         (ar.check_in_at AT TIME ZONE co.tz)::date AS d,
         (ar.check_in_at AT TIME ZONE co.tz)::time AS t_in,
         (ar.check_out_at AT TIME ZONE co.tz)::time AS t_out,
         (ar.check_out_at AT TIME ZONE co.tz)::date AS d_out,
         (ar.status = 'absent' AND ar.created_by IS NULL
            AND ar.notes = 'Auto-marked absent (no check-in recorded)') AS is_auto_absent
  FROM attendance_records ar JOIN co ON co.id = ar.company_id
)
SQL
}

audit_e_cte() {
  cat <<'SQL'
e AS (
  SELECT x.id, x.company_id, x.date_joined, x.date_resigned, x.is_active,
         x.deleted_at, x.archived_at, co.lbl, co.tz,
         (x.is_active AND x.deleted_at IS NULL AND x.archived_at IS NULL
            AND (x.date_resigned IS NULL
                 OR x.date_resigned >= (now() AT TIME ZONE co.tz)::date)) AS live
  FROM employees x JOIN co ON co.id = x.company_id
)
SQL
}

# cnt: offender query returns (company_id, d). Prints total and last-90-days.
audit_cnt_sql() {
  printf 'WITH %s, %s, %s, f AS (\n%s\n)\n' "$(audit_co_cte)" "$(audit_a_cte)" "$(audit_e_cte)" "$1"
  cat <<'SQL'
SELECT co.lbl, count(f.company_id)::text,
       (count(*) FILTER (WHERE f.d >= (now() AT TIME ZONE co.tz)::date - 90))::text
FROM co LEFT JOIN f ON f.company_id = co.id
GROUP BY co.lbl ORDER BY co.lbl
SQL
}

# grp: query returns (lbl, key, value); co/a/e CTEs are available.
audit_grp_sql() {
  printf 'WITH %s, %s, %s\n%s\n' "$(audit_co_cte)" "$(audit_a_cte)" "$(audit_e_cte)" "$1"
}

audit_sql_is_read_only() {
  local s=$1
  [[ "$s" =~ ^[[:space:]]*(WITH|SELECT|SHOW)[[:space:]] ]] || return 1
  [[ "$s" != *';'* ]] || return 1  # one statement only
  ! grep -Eiq '(^|[^a-z_])(insert|update|delete|truncate|drop|alter|create|grant|revoke|copy|vacuum|reindex|call|do)[[:space:]]+(into|from|table|set|index|database|schema|extension|function|role|user|only|\$)' <<<"$s" || return 1
  return 0
}

if [[ "${BASH_SOURCE[0]}" != "$0" ]]; then
  return 0
fi

# ── host-only below ──
out=$(mktemp) || exit 1
trap 'rm -f -- "$out"' EXIT
exec 3>&1
exec 1>"$out" 2>&1
die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

psql_ro() {
  local sql=$1
  audit_sql_is_read_only "$sql" || { echo "refused non-read-only SQL" >&2; return 97; }
  local opts='-c default_transaction_read_only=on -c statement_timeout=90000 -c lock_timeout=2000 -c idle_in_transaction_session_timeout=60000'
  if [[ -n "${DATA_AUDIT_PSQL:-}" ]]; then
    # shellcheck disable=SC2086
    printf '%s\n' "$sql" | PGOPTIONS="$opts" $DATA_AUDIT_PSQL -X -q -At -F '|' -v ON_ERROR_STOP=1 -f -
  else
    printf '%s\n' "$sql" | docker exec -i -e PGOPTIONS="$opts" payroll-db sh -c \
      'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -f -'
  fi
}

# Public-safe error: only "missing relation/column" style hints, never data.
run_check() { # name  sql
  local name=$1 sql=$2 res rc
  set +e
  res=$(psql_ro "$sql" 2>&1)
  rc=$?
  set -e
  if (( rc != 0 )); then
    local hint
    hint=$(grep -Eo '(relation|column|function|table) "[A-Za-z0-9_.]+" does not exist|canceling statement due to statement timeout|refused non-read-only SQL' <<<"$res" | head -1 || true)
    printf '%s|ERROR|%s\n' "$name" "${hint:-query failed}"
    return 0
  fi
  [[ -n "$res" ]] || { printf '%s|(no rows)\n' "$name"; return 0; }
  while IFS= read -r line; do printf '%s|%s\n' "$name" "$line"; done <<<"$res"
}

cnt() { run_check "$1" "$(audit_cnt_sql "$2")"; }
grp() { run_check "$1" "$(audit_grp_sql "$2")"; }
raw() { run_check "$1" "$2"; }

[[ $EUID -eq 0 || -n "${DATA_AUDIT_PSQL:-}" ]] || die "must run as root"
if [[ -z "${DATA_AUDIT_PSQL:-}" ]]; then
  command -v docker >/dev/null 2>&1 || die "docker unavailable"
  docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"
fi

psql_ro "SELECT 1" >/dev/null || die "database not reachable"

emit() { # prints through fd 3 (public) as well as the buffer
  while IFS= read -r l; do printf '%s\n' "$l" >&3; done
}

{
echo "# data-audit v1 (read-only). format: check|company|total|last90d  or  check|company|key|value"
raw meta_now "SELECT now()::text, current_setting('TimeZone'), (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::text"
raw meta_db "SELECT pg_size_pretty(pg_database_size(current_database())), version() ~ 'PostgreSQL 1[6-9]'"
raw meta_migrations "SELECT max(version)::text, count(*)::text, count(*) FILTER (WHERE success)::text FROM _sqlx_migrations"
raw meta_migration_tail "SELECT version::text, success::text FROM _sqlx_migrations ORDER BY version DESC LIMIT 4"
grp meta_company "SELECT co.lbl, 'tz', co.tz FROM co UNION ALL SELECT co.lbl, 'active_staff', count(*)::text FROM co JOIN e ON e.company_id=co.id AND e.live GROUP BY co.lbl UNION ALL SELECT co.lbl, 'inactive_or_resigned_staff', count(*)::text FROM co JOIN e ON e.company_id=co.id AND NOT e.live GROUP BY co.lbl ORDER BY 1,2"
grp meta_company_settings "SELECT c.lbl, 'modes', 'geofence=' || x.geofence_mode || ' network=' || x.attendance_network_mode || ' device=' || x.attendance_device_mode || ' photo=' || x.attendance_photo_mode || ' split_shifts=' || x.allow_split_shifts::text || ' divisor=' || CASE WHEN x.unpaid_leave_divisor IS NULL THEN 'unset' ELSE 'set' END FROM companies x JOIN co c ON c.id=x.id ORDER BY 1"
grp meta_calendar "SELECT co.lbl, 'working_day_pattern_sun_to_sat', COALESCE((SELECT string_agg(CASE WHEN w.is_working_day THEN '1' ELSE '0' END, '' ORDER BY w.day_of_week) FROM working_day_config w WHERE w.company_id=co.id), 'none') FROM co ORDER BY 1"
grp meta_default_schedule "SELECT co.lbl, 'default_schedule', COALESCE(ws.start_time::text||'-'||ws.end_time::text||' grace='||ws.grace_minutes||' break='||COALESCE(ws.unpaid_break_minutes,0)||' tz='||ws.timezone, 'none') FROM co LEFT JOIN company_work_schedules ws ON ws.company_id=co.id AND ws.is_default ORDER BY 1"

echo "## A. volume"
cnt rec_total "SELECT company_id, d FROM a"
grp rec_range "SELECT co.lbl, 'first_to_last_local_date', COALESCE(min(a.d)::text||' .. '||max(a.d)::text,'none') FROM co LEFT JOIN a ON a.company_id=co.id GROUP BY co.lbl ORDER BY 1"
grp rec_status_method "SELECT lbl, status||'/'||method||CASE WHEN is_auto_absent THEN '(auto)' ELSE '' END, count(*)::text FROM a GROUP BY 1,2 ORDER BY 1,2"
grp rec_by_month "SELECT lbl, to_char(d,'YYYY-MM'), count(*)::text FROM a WHERE d >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date - 120 GROUP BY 1,2 ORDER BY 1,2"

echo "## B. open / stale records"
cnt open_now_lt16h "SELECT company_id, d FROM a WHERE check_out_at IS NULL AND status <> 'absent' AND check_in_at >= now() - interval '16 hours'"
cnt open_stale_gt16h "SELECT company_id, d FROM a WHERE check_out_at IS NULL AND status <> 'absent' AND check_in_at < now() - interval '16 hours'"
cnt open_stale_gt48h "SELECT company_id, d FROM a WHERE check_out_at IS NULL AND status <> 'absent' AND check_in_at < now() - interval '48 hours'"
cnt open_absent_placeholder "SELECT company_id, d FROM a WHERE check_out_at IS NULL AND status = 'absent'"
grp open_oldest_days "SELECT co.lbl, 'oldest_open_days', COALESCE(max(floor(extract(epoch FROM now()-a.check_in_at)/86400)),0)::text FROM co LEFT JOIN a ON a.company_id=co.id AND a.check_out_at IS NULL AND a.status<>'absent' GROUP BY co.lbl ORDER BY 1"
cnt open_stale_with_overtime_null "SELECT company_id, d FROM a WHERE check_out_at IS NULL AND status <> 'absent' AND check_in_at < now() - interval '16 hours' AND overtime_hours IS NULL"

echo "## C. duplicate / overlapping punches"
cnt dup_same_checkin_instant "SELECT company_id, min(d) AS d FROM a WHERE NOT is_auto_absent GROUP BY company_id, employee_id, check_in_at HAVING count(*) > 1"
cnt punch_within_5min_of_previous "SELECT b.company_id, b.d FROM (SELECT a.company_id, a.d, a.check_in_at, lag(a.check_in_at) OVER (PARTITION BY a.employee_id ORDER BY a.check_in_at) AS prev FROM a WHERE a.status <> 'absent') b WHERE b.check_in_at - b.prev < interval '5 minutes'"
cnt overlapping_intervals "SELECT x.company_id, x.d FROM a x JOIN a y ON x.employee_id = y.employee_id AND x.id < y.id AND x.status <> 'absent' AND y.status <> 'absent' AND tstzrange(x.check_in_at, COALESCE(x.check_out_at, now()), '[)') && tstzrange(y.check_in_at, COALESCE(y.check_out_at, now()), '[)')"
cnt multiple_records_same_local_day "SELECT company_id, d FROM a WHERE status <> 'absent' GROUP BY company_id, employee_id, d HAVING count(*) > 1"
cnt absent_placeholder_plus_real_record_same_day "SELECT ab.company_id, ab.d FROM a ab WHERE ab.is_auto_absent AND EXISTS (SELECT 1 FROM a r WHERE r.employee_id = ab.employee_id AND r.d = ab.d AND r.status <> 'absent')"
cnt duplicate_auto_absent_same_day "SELECT company_id, min(d) AS d FROM a WHERE is_auto_absent GROUP BY company_id, employee_id, d HAVING count(*) > 1"

echo "## C2. split sessions on the same shift day"
SPLIT_SESSIONS="SELECT ar.id, ar.company_id, ar.employee_id, ar.status, ar.method, ar.early_leave_minutes, (ar.check_in_at AT TIME ZONE z.tz)::date AS d, public.attendance_work_date(ar.employee_id, ar.company_id, ar.check_in_at, z.tz) AS work_date, row_number() OVER (PARTITION BY ar.company_id, ar.employee_id, public.attendance_work_date(ar.employee_id, ar.company_id, ar.check_in_at, z.tz) ORDER BY ar.check_in_at, ar.id) AS n, row_number() OVER (PARTITION BY ar.company_id, ar.employee_id, public.attendance_work_date(ar.employee_id, ar.company_id, ar.check_in_at, z.tz) ORDER BY ar.check_in_at DESC, ar.id DESC) AS n_desc, public.attendance_period_locked(ar.employee_id, (ar.check_in_at AT TIME ZONE z.tz)::date) AS locked FROM attendance_records ar JOIN (SELECT co.id, COALESCE((SELECT ws.timezone FROM company_work_schedules ws WHERE ws.company_id = co.id AND ws.is_default LIMIT 1), 'Asia/Kuala_Lumpur') AS tz FROM co) z ON z.id = ar.company_id WHERE ar.status <> 'absent'"
cnt split_late_return_sessions "SELECT company_id, d FROM ($SPLIT_SESSIONS) s WHERE n > 1 AND status = 'late'"
cnt split_late_return_manual "SELECT company_id, d FROM ($SPLIT_SESSIONS) s WHERE n > 1 AND status = 'late' AND method = 'manual'"
cnt split_late_return_payroll_locked "SELECT company_id, d FROM ($SPLIT_SESSIONS) s WHERE n > 1 AND status = 'late' AND locked"
cnt split_late_return_day_first_not_late "SELECT company_id, d FROM ($SPLIT_SESSIONS) s WHERE n > 1 AND status = 'late' AND EXISTS (SELECT 1 FROM ($SPLIT_SESSIONS) f WHERE f.company_id = s.company_id AND f.employee_id = s.employee_id AND f.work_date = s.work_date AND f.n = 1 AND f.status <> 'late')"
cnt split_early_leave_on_break "SELECT company_id, d FROM ($SPLIT_SESSIONS) s WHERE n_desc > 1 AND early_leave_minutes IS NOT NULL"
cnt split_early_leave_on_break_payroll_locked "SELECT company_id, d FROM ($SPLIT_SESSIONS) s WHERE n_desc > 1 AND early_leave_minutes IS NOT NULL AND locked"

echo "## D. impossible / absurd durations"
cnt checkout_before_checkin "SELECT company_id, d FROM a WHERE check_out_at < check_in_at"
grp checkout_order_constraint "SELECT 'all', conname, convalidated::text FROM pg_constraint WHERE conname = 'attendance_records_checkout_order_check'"
cnt dur_gt16h "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND check_out_at - check_in_at > interval '16 hours'"
cnt dur_12_to_16h "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND check_out_at - check_in_at > interval '12 hours' AND check_out_at - check_in_at <= interval '16 hours'"
cnt dur_lt5min_nonzero "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND check_out_at > check_in_at AND check_out_at - check_in_at < interval '5 minutes'"
cnt dur_zero_non_absent "SELECT company_id, d FROM a WHERE check_out_at = check_in_at AND status <> 'absent'"
cnt closed_without_hours_worked "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND hours_worked IS NULL"
cnt hours_exceed_elapsed "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND hours_worked > extract(epoch FROM check_out_at - check_in_at) / 3600 + 0.02"
cnt hours_zero_but_elapsed_gt1h "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND hours_worked = 0 AND check_out_at - check_in_at > interval '1 hour'"
cnt future_dated_checkin "SELECT company_id, d FROM a WHERE check_in_at > now() + interval '5 minutes'"
cnt future_dated_checkout "SELECT company_id, d FROM a WHERE check_out_at > now() + interval '5 minutes'"

echo "## E. overnight / timezone"
cnt span_local_midnight "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND d_out <> d"
cnt checkin_before_0600_local "SELECT company_id, d FROM a WHERE status <> 'absent' AND t_in < time '06:00'"
cnt early_morning_belongs_to_prev_overnight_shift "SELECT a.company_id, a.d FROM a CROSS JOIN LATERAL effective_employee_shift(a.employee_id, a.d - 1) y WHERE a.status <> 'absent' AND a.t_in < time '08:00' AND y.is_active AND NOT y.is_day_off AND NOT y.is_open AND y.end_time <= y.start_time"
cnt auto_absent_but_worked_after_midnight "SELECT ab.company_id, ab.d FROM a ab CROSS JOIN LATERAL effective_employee_shift(ab.employee_id, ab.d) s JOIN a w ON w.employee_id = ab.employee_id AND w.d = ab.d + 1 AND w.status <> 'absent' AND w.t_in < time '08:00' WHERE ab.is_auto_absent AND s.is_active AND s.end_time <= s.start_time"
cnt utc_date_differs_from_local_date "SELECT company_id, d FROM a WHERE status <> 'absent' AND (check_in_at AT TIME ZONE 'UTC')::date <> d"
cnt auto_absent_placeholder_not_local_midnight "SELECT company_id, d FROM a WHERE is_auto_absent AND t_in <> time '00:00'"
grp tz_company_vs_default_schedule "SELECT co.lbl, 'companies.timezone_vs_default_schedule_timezone', CASE WHEN ws.timezone IS NULL THEN 'no_default_schedule' WHEN ws.timezone = co.tz THEN 'match' ELSE 'MISMATCH' END FROM co LEFT JOIN company_work_schedules ws ON ws.company_id=co.id AND ws.is_default ORDER BY 1"
grp job_bookmark "SELECT co.lbl, 'auto_absent_last_run_date_days_behind_today', COALESCE(((now() AT TIME ZONE co.tz)::date - c.auto_absent_last_run_date)::text, 'never') FROM co JOIN companies c ON c.id=co.id ORDER BY 1"

echo "## F. flags vs effective shift (current schedule applied retroactively)"
SHIFT_JOIN="SELECT a.company_id, a.d, a.status, a.t_in, a.t_out, a.d_out, a.method, COALESCE(CASE WHEN ews.is_active THEN ews.start_time END, ws.start_time) AS st, COALESCE(CASE WHEN ews.is_active THEN ews.grace_minutes END, ws.grace_minutes, 0) AS gr, COALESCE(CASE WHEN ews.is_active THEN ews.end_time END, ws.end_time) AS en, COALESCE(ews.is_active,false) AS personal, COALESCE(ews.is_day_off,false) AS off, COALESCE(ews.is_open,false) AS opn FROM a LEFT JOIN LATERAL effective_employee_shift(a.employee_id, a.d) ews ON true LEFT JOIN company_work_schedules ws ON ws.company_id = a.company_id AND ws.is_default WHERE a.status IN ('present','late','half_day')"
cnt late_flag_but_within_grace_personal "SELECT x.company_id, x.d FROM ($SHIFT_JOIN AND a.method <> 'manual') x WHERE x.personal AND x.st IS NOT NULL AND NOT x.off AND NOT x.opn AND x.en > x.st AND x.status = 'late' AND x.t_in <= x.st + make_interval(mins => x.gr)"
cnt late_flag_but_within_grace_default "SELECT x.company_id, x.d FROM ($SHIFT_JOIN AND a.method <> 'manual') x WHERE NOT x.personal AND x.st IS NOT NULL AND x.en > x.st AND x.status = 'late' AND x.t_in <= x.st + make_interval(mins => x.gr)"
cnt present_flag_but_after_grace_personal "SELECT x.company_id, x.d FROM ($SHIFT_JOIN AND a.method <> 'manual') x WHERE x.personal AND x.st IS NOT NULL AND NOT x.off AND NOT x.opn AND x.en > x.st AND x.status = 'present' AND x.t_in > x.st + make_interval(mins => x.gr + 1) AND x.t_in < x.en"
cnt present_flag_but_after_grace_default "SELECT x.company_id, x.d FROM ($SHIFT_JOIN AND a.method <> 'manual') x WHERE NOT x.personal AND x.st IS NOT NULL AND x.en > x.st AND x.status = 'present' AND x.t_in > x.st + make_interval(mins => x.gr + 1) AND x.t_in < x.en"
cnt manual_status_disagrees_with_shift "SELECT x.company_id, x.d FROM ($SHIFT_JOIN AND a.method = 'manual' AND a.status IN ('present','late')) x WHERE x.st IS NOT NULL AND NOT x.off AND NOT x.opn AND x.en > x.st AND ((x.status = 'late' AND x.t_in <= x.st + make_interval(mins => x.gr)) OR (x.status = 'present' AND x.t_in > x.st + make_interval(mins => x.gr + 1) AND x.t_in < x.en))"
cnt worked_on_personal_day_off "SELECT x.company_id, x.d FROM ($SHIFT_JOIN) x WHERE x.personal AND x.off"
cnt left_early_gt30m_no_flag_exists "SELECT x.company_id, x.d FROM ($SHIFT_JOIN AND a.method <> 'manual' AND a.check_out_at IS NOT NULL) x WHERE x.st IS NOT NULL AND NOT x.off AND NOT x.opn AND x.en > x.st AND x.d_out = x.d AND x.t_out < x.en - interval '30 minutes' AND x.status IN ('present','late')"
cnt half_day_status "SELECT company_id, d FROM a WHERE status = 'half_day'"
grp status_enum_has_early_leave "SELECT 'all', 'attendance_records.status_allowed', pg_get_constraintdef(oid) FROM pg_constraint WHERE conname = 'attendance_records_status_check'"

echo "## G. absences"
cnt absent_all "SELECT company_id, d FROM a WHERE status = 'absent'"
cnt absent_auto "SELECT company_id, d FROM a WHERE is_auto_absent"
cnt absent_manual_or_hr "SELECT company_id, d FROM a WHERE status = 'absent' AND NOT is_auto_absent"
cnt absent_on_approved_leave "SELECT a.company_id, a.d FROM a WHERE a.status = 'absent' AND EXISTS (SELECT 1 FROM leave_requests lr WHERE lr.employee_id = a.employee_id AND lr.status = 'approved' AND a.d BETWEEN lr.start_date AND lr.end_date)"
cnt absent_on_pending_leave "SELECT a.company_id, a.d FROM a WHERE a.status = 'absent' AND EXISTS (SELECT 1 FROM leave_requests lr WHERE lr.employee_id = a.employee_id AND lr.status = 'pending' AND a.d BETWEEN lr.start_date AND lr.end_date)"
cnt auto_absent_on_company_holiday "SELECT a.company_id, a.d FROM a WHERE a.is_auto_absent AND EXISTS (SELECT 1 FROM holidays h WHERE h.company_id = a.company_id AND (h.date = a.d OR (h.is_recurring AND h.date <= a.d AND EXTRACT(MONTH FROM h.date) = EXTRACT(MONTH FROM a.d) AND EXTRACT(DAY FROM h.date) = EXTRACT(DAY FROM a.d))))"
cnt auto_absent_on_non_working_calendar_day "SELECT a.company_id, a.d FROM a WHERE a.is_auto_absent AND CASE WHEN EXISTS (SELECT 1 FROM working_day_config w WHERE w.company_id = a.company_id) THEN NOT COALESCE((SELECT w.is_working_day FROM working_day_config w WHERE w.company_id = a.company_id AND w.day_of_week = EXTRACT(DOW FROM a.d)::int), false) ELSE EXTRACT(DOW FROM a.d)::int IN (0,6) END"
cnt auto_absent_on_personal_day_off "SELECT a.company_id, a.d FROM a CROSS JOIN LATERAL effective_employee_shift(a.employee_id, a.d) s WHERE a.is_auto_absent AND s.is_active AND s.is_day_off"
cnt absent_outside_employment_dates "SELECT a.company_id, a.d FROM a JOIN employees x ON x.id = a.employee_id WHERE a.status = 'absent' AND (a.d < x.date_joined OR (x.date_resigned IS NOT NULL AND a.d > x.date_resigned))"
cnt absent_with_hours_or_real_checkout "SELECT company_id, d FROM a WHERE status = 'absent' AND NOT is_auto_absent AND (hours_worked IS NOT NULL AND hours_worked > 0)"
cnt absent_hr_edited_placeholders "SELECT company_id, d FROM a WHERE status = 'absent' AND created_by IS NULL AND method = 'manual' AND NOT is_auto_absent"

echo "## H. staff with no shift"
grp staff_shift_coverage "SELECT co.lbl, k, v::text FROM co CROSS JOIN LATERAL (VALUES ('active_staff', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live)), ('with_active_personal_schedule', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active))), ('without_personal_schedule', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND NOT EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active))), ('with_a_day_off_row', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active AND w.is_day_off))), ('with_fewer_than_7_schedule_days', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active) AND (SELECT count(DISTINCT w.day_of_week) FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active) < 7)), ('dated_shift_or_off_rows_future', (SELECT count(*) FROM employee_dated_shifts s WHERE s.company_id=co.id AND s.work_date >= (now() AT TIME ZONE co.tz)::date) + (SELECT count(*) FROM employee_shift_off_days o WHERE o.company_id=co.id AND o.work_date >= (now() AT TIME ZONE co.tz)::date))) t(k, v) ORDER BY 1, 2"
cnt auto_absent_by_staff_never_scheduled "SELECT a.company_id, a.d FROM a WHERE a.is_auto_absent AND NOT EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id = a.employee_id)"
grp staff_without_schedule_by_calendar "SELECT co.lbl, 'no_schedule_staff_on_7day_calendar_skipped_by_job', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND NOT EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active))::text FROM co WHERE (SELECT COUNT(*) = 7 AND bool_and(is_working_day) FROM working_day_config w WHERE w.company_id = co.id) ORDER BY 1"
grp staff_with_partial_schedule_gap "SELECT co.lbl, 'staff_with_schedule_on_7day_calendar_with_unscheduled_weekdays', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND EXISTS (SELECT 1 FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active) AND (SELECT count(DISTINCT w.day_of_week) FROM employee_work_schedules w WHERE w.employee_id=e.id AND w.is_active) < 7)::text FROM co WHERE (SELECT COUNT(*) = 7 AND bool_and(is_working_day) FROM working_day_config w WHERE w.company_id = co.id) ORDER BY 1"

echo "## I. inactive / terminated staff"
cnt rec_after_resignation_non_absent "SELECT a.company_id, a.d FROM a JOIN employees x ON x.id = a.employee_id WHERE a.status <> 'absent' AND x.date_resigned IS NOT NULL AND a.d > x.date_resigned"
cnt rec_before_joined_non_absent "SELECT a.company_id, a.d FROM a JOIN employees x ON x.id = a.employee_id WHERE a.status <> 'absent' AND a.d < x.date_joined"
cnt rec_for_deactivated_employee_after_deactivation "SELECT a.company_id, a.d FROM a JOIN employees x ON x.id = a.employee_id WHERE (NOT x.is_active OR x.deleted_at IS NOT NULL OR x.archived_at IS NOT NULL) AND a.check_in_at > COALESCE(x.deleted_at, x.archived_at, x.updated_at)"
cnt open_record_for_inactive_employee "SELECT a.company_id, a.d FROM a JOIN employees x ON x.id = a.employee_id WHERE a.check_out_at IS NULL AND a.status <> 'absent' AND (NOT x.is_active OR x.deleted_at IS NOT NULL OR x.archived_at IS NOT NULL)"
grp resigned_still_active "SELECT co.lbl, 'resigned_but_is_active_true', count(e.id)::text FROM co LEFT JOIN e ON e.company_id=co.id AND e.is_active AND e.date_resigned IS NOT NULL AND e.date_resigned < (now() AT TIME ZONE co.tz)::date GROUP BY co.lbl ORDER BY 1"
grp inactive_with_schedule_or_pending "SELECT co.lbl, 'inactive_staff_with_pending_leave_or_ot', ((SELECT count(*) FROM leave_requests lr JOIN e ON e.id=lr.employee_id WHERE e.company_id=co.id AND NOT e.live AND lr.status='pending') + (SELECT count(*) FROM overtime_applications o JOIN e ON e.id=o.employee_id WHERE e.company_id=co.id AND NOT e.live AND o.status='pending'))::text FROM co ORDER BY 1"

echo "## J. kiosk / QR / geo / device"
cnt outside_geofence "SELECT company_id, d FROM a WHERE is_outside_geofence"
cnt offsite_network "SELECT company_id, d FROM a WHERE is_offsite_network"
cnt untrusted_device "SELECT company_id, d FROM a WHERE is_untrusted_device"
cnt qr_or_face_without_gps "SELECT company_id, d FROM a WHERE method IN ('qr_code','face_id','qr_and_face_id') AND latitude IS NULL AND status <> 'absent'"
cnt kiosk_without_photo "SELECT company_id, d FROM a WHERE method = 'kiosk_photo' AND check_in_photo_url IS NULL AND check_in_photo_purged_at IS NULL"
cnt photo_purged "SELECT company_id, d FROM a WHERE check_in_photo_purged_at IS NOT NULL"
grp anomaly_flags "SELECT lbl, f, count(*)::text FROM a, unnest(a.anomaly_flags) f GROUP BY 1,2 ORDER BY 1,2"
grp anomaly_flags_90d "SELECT lbl, f, count(*)::text FROM a, unnest(a.anomaly_flags) f WHERE a.d >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date - 90 GROUP BY 1,2 ORDER BY 1,2"
grp kiosk_credentials "SELECT co.lbl, 'kiosk_creds_active_revoked_idle30d', count(*) FILTER (WHERE k.revoked_at IS NULL)::text || '/' || count(*) FILTER (WHERE k.revoked_at IS NOT NULL)::text || '/' || count(*) FILTER (WHERE k.revoked_at IS NULL AND (k.last_used_at IS NULL OR k.last_used_at < now() - interval '30 days'))::text FROM co LEFT JOIN attendance_kiosk_credentials k ON k.company_id=co.id GROUP BY co.lbl ORDER BY 1"
grp device_enrolment "SELECT co.lbl, 'devices_by_status', COALESCE(d.status,'none') || '=' || count(d.id)::text FROM co LEFT JOIN employee_attendance_devices d ON d.company_id=co.id GROUP BY co.lbl, d.status ORDER BY 1,2"
grp qr_token_hygiene "SELECT co.lbl, 'personal_qr_tokens_total_expired_gt7d_unused_expired', count(t.id)::text || '/' || count(*) FILTER (WHERE t.expires_at < now() - interval '7 days')::text || '/' || count(*) FILTER (WHERE t.expires_at < now() AND NOT t.used)::text FROM co LEFT JOIN attendance_personal_qr_tokens t ON t.company_id=co.id GROUP BY co.lbl ORDER BY 1"
grp kiosk_qr_token_rows "SELECT co.lbl, 'kiosk_qr_tokens_total_expired_gt1d', count(t.id)::text || '/' || count(*) FILTER (WHERE t.expires_at < now() - interval '1 day')::text FROM co LEFT JOIN attendance_qr_tokens t ON t.company_id=co.id GROUP BY co.lbl ORDER BY 1"
cnt record_with_missing_qr_token_row "SELECT a.company_id, a.d FROM a WHERE a.qr_token_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM attendance_qr_tokens t WHERE t.id = a.qr_token_id)"

echo "## K. manual edits / audit trail"
cnt manual_hr_records_total "SELECT company_id, d FROM a WHERE method = 'manual' AND NOT is_auto_absent"
cnt manual_without_create_audit "SELECT a.company_id, a.d FROM a WHERE a.method = 'manual' AND NOT a.is_auto_absent AND a.created_by IS NOT NULL AND NOT EXISTS (SELECT 1 FROM audit_logs al WHERE al.entity_type = 'attendance_record' AND al.entity_id = a.id)"
cnt edited_long_after_checkout_without_audit "SELECT a.company_id, a.d FROM a WHERE NOT a.is_auto_absent AND a.check_in_photo_purged_at IS NULL AND a.check_out_photo_purged_at IS NULL AND a.updated_at > GREATEST(COALESCE(a.check_out_at, a.check_in_at), a.created_at) + interval '5 minutes' AND NOT EXISTS (SELECT 1 FROM audit_logs al WHERE al.entity_type = 'attendance_record' AND al.entity_id = a.id AND al.created_at >= COALESCE(a.check_out_at, a.check_in_at))"
grp audit_attendance_actions_90d "SELECT co.lbl, al.action, count(*)::text FROM audit_logs al JOIN co ON co.id = al.company_id WHERE al.entity_type = 'attendance_record' AND al.created_at > now() - interval '90 days' GROUP BY 1,2 ORDER BY 1,2"
grp audit_log_size "SELECT 'all', 'audit_logs_rows_oldest', (SELECT count(*) FROM audit_logs)::text || ' / ' || COALESCE((SELECT min(created_at)::date::text FROM audit_logs),'none')"
cnt audit_row_missing_company "SELECT a.company_id, a.d FROM a WHERE EXISTS (SELECT 1 FROM audit_logs al WHERE al.entity_type='attendance_record' AND al.entity_id=a.id AND al.company_id IS NULL)"

echo "## L. overtime inputs"
grp ot_totals "SELECT lbl, 'records_with_ot_gt0_and_sum_hours', count(*)::text || ' / ' || COALESCE(sum(overtime_hours),0)::text FROM a WHERE status <> 'absent' AND overtime_hours > 0 GROUP BY 1 ORDER BY 1"
cnt ot_gt_12h_in_a_record "SELECT company_id, d FROM a WHERE overtime_hours > 12"
cnt ot_unrated_closed_null "SELECT company_id, d FROM a WHERE check_out_at IS NOT NULL AND status <> 'absent' AND overtime_hours IS NULL"
cnt ot_excluded_geofence_or_offsite "SELECT company_id, d FROM a WHERE overtime_hours > 0 AND (is_outside_geofence OR is_offsite_network)"
cnt ot_record_shadowed_by_approved_application "SELECT a.company_id, a.d FROM a WHERE a.overtime_hours > 0 AND EXISTS (SELECT 1 FROM overtime_applications o WHERE o.employee_id = a.employee_id AND o.ot_date = a.d AND o.status IN ('approved','processed'))"
cnt ot_on_personal_day_off "SELECT a.company_id, a.d FROM a CROSS JOIN LATERAL effective_employee_shift(a.employee_id, a.d) s WHERE a.overtime_hours > 0 AND s.is_active AND s.is_day_off"
grp ot_applications_by_status "SELECT co.lbl, o.status, count(*)::text FROM overtime_applications o JOIN co ON co.id=o.company_id GROUP BY 1,2 ORDER BY 1,2"
cnt ot_app_without_attendance_that_day "SELECT o.company_id, o.ot_date AS d FROM overtime_applications o WHERE o.status IN ('approved','processed') AND NOT EXISTS (SELECT 1 FROM a WHERE a.employee_id = o.employee_id AND a.d = o.ot_date AND a.status <> 'absent')"
cnt ot_app_hours_exceed_attendance_hours "SELECT o.company_id, o.ot_date AS d FROM overtime_applications o WHERE o.status IN ('approved','processed') AND o.hours > COALESCE((SELECT sum(a.hours_worked) FROM a WHERE a.employee_id = o.employee_id AND a.d = o.ot_date AND a.status <> 'absent'), 0) + 0.01"
cnt ot_app_on_leave_day "SELECT o.company_id, o.ot_date AS d FROM overtime_applications o WHERE o.status IN ('approved','processed') AND EXISTS (SELECT 1 FROM leave_requests lr WHERE lr.employee_id = o.employee_id AND lr.status = 'approved' AND o.ot_date BETWEEN lr.start_date AND lr.end_date)"
cnt ot_app_pending_gt14d "SELECT o.company_id, o.ot_date AS d FROM overtime_applications o WHERE o.status = 'pending' AND o.created_at < now() - interval '14 days'"
cnt ot_app_approved_unlinked_in_finalized_period "SELECT o.company_id, o.ot_date AS d FROM overtime_applications o WHERE o.status = 'approved' AND o.payroll_run_id IS NULL AND EXISTS (SELECT 1 FROM payroll_runs r WHERE r.company_id = o.company_id AND r.status IN ('approved','paid') AND o.ot_date BETWEEN r.period_start AND r.period_end)"
cnt ot_app_hours_gt_ceiling_12 "SELECT o.company_id, o.ot_date AS d FROM overtime_applications o WHERE o.hours > 12"
grp ot_settings_present "SELECT co.lbl, 'overtime_setting_keys', COALESCE((SELECT string_agg(cs.key, ',' ORDER BY cs.key) FROM company_settings cs WHERE cs.company_id=co.id AND cs.key IN ('overtime_multiplier_normal','overtime_multiplier_rest','overtime_multiplier_public','max_overtime_hours_per_day','effective_hours_per_day','working_days_per_month')), 'none (statutory defaults)') FROM co ORDER BY 1"

echo "## M. leave"
grp leave_by_status "SELECT co.lbl, lr.status, count(*)::text FROM leave_requests lr JOIN co ON co.id=lr.company_id GROUP BY 1,2 ORDER BY 1,2"
cnt lb_negative_remaining "SELECT x.company_id, make_date(lb.year,1,1) AS d FROM leave_balances lb JOIN employees x ON x.id = lb.employee_id WHERE lb.entitled_days + COALESCE(lb.carried_forward,0) - lb.taken_days - lb.pending_days < 0"
cnt lb_negative_component "SELECT x.company_id, make_date(lb.year,1,1) AS d FROM leave_balances lb JOIN employees x ON x.id = lb.employee_id WHERE lb.taken_days < 0 OR lb.pending_days < 0 OR lb.entitled_days < 0"
cnt lb_taken_differs_from_approved_requests "SELECT x.company_id, make_date(lb.year,1,1) AS d FROM leave_balances lb JOIN employees x ON x.id = lb.employee_id LEFT JOIN LATERAL (SELECT COALESCE(sum(lr.days),0) s FROM leave_requests lr WHERE lr.employee_id = lb.employee_id AND lr.leave_type_id = lb.leave_type_id AND lr.status = 'approved' AND EXTRACT(YEAR FROM lr.start_date)::int = lb.year) q ON true WHERE abs(q.s - lb.taken_days) > 0.01"
cnt lb_pending_differs_from_pending_requests "SELECT x.company_id, make_date(lb.year,1,1) AS d FROM leave_balances lb JOIN employees x ON x.id = lb.employee_id LEFT JOIN LATERAL (SELECT COALESCE(sum(lr.days),0) s FROM leave_requests lr WHERE lr.employee_id = lb.employee_id AND lr.leave_type_id = lb.leave_type_id AND lr.status = 'pending' AND EXTRACT(YEAR FROM lr.start_date)::int = lb.year) q ON true WHERE abs(q.s - lb.pending_days) > 0.01"
grp lb_years "SELECT co.lbl, lb.year::text, count(*)::text FROM leave_balances lb JOIN employees x ON x.id=lb.employee_id JOIN co ON co.id=x.company_id GROUP BY 1,2 ORDER BY 1,2"
grp lb_active_staff_missing_current_year "SELECT co.lbl, 'active_staff_without_any_balance_row_this_year', count(e.id)::text FROM co LEFT JOIN e ON e.company_id=co.id AND e.live AND NOT EXISTS (SELECT 1 FROM leave_balances lb WHERE lb.employee_id=e.id AND lb.year = EXTRACT(YEAR FROM now() AT TIME ZONE co.tz)::int) GROUP BY co.lbl ORDER BY 1"
cnt lr_end_before_start "SELECT company_id, start_date AS d FROM leave_requests WHERE end_date < start_date"
cnt lr_days_nonpositive "SELECT company_id, start_date AS d FROM leave_requests WHERE days <= 0 AND status <> 'cancelled'"
cnt lr_days_exceed_calendar_span "SELECT company_id, start_date AS d FROM leave_requests WHERE days > (end_date - start_date + 1) + 0.01"
cnt lr_approved_overlap_same_employee "SELECT x.company_id, x.start_date AS d FROM leave_requests x JOIN leave_requests y ON x.employee_id = y.employee_id AND x.id < y.id AND x.status = 'approved' AND y.status = 'approved' AND x.start_date <= y.end_date AND y.start_date <= x.end_date"
cnt lr_days_differs_from_company_calendar "SELECT lr.company_id, lr.start_date AS d FROM leave_requests lr WHERE lr.status IN ('approved','pending') AND lr.days = floor(lr.days) AND lr.days <> (SELECT count(*) FROM generate_series(lr.start_date, lr.end_date, interval '1 day') g(day) WHERE CASE WHEN EXISTS (SELECT 1 FROM working_day_config w WHERE w.company_id = lr.company_id) THEN COALESCE((SELECT w.is_working_day FROM working_day_config w WHERE w.company_id = lr.company_id AND w.day_of_week = EXTRACT(DOW FROM g.day)::int), false) ELSE EXTRACT(DOW FROM g.day)::int BETWEEN 1 AND 5 END AND NOT EXISTS (SELECT 1 FROM holidays h WHERE h.company_id = lr.company_id AND (h.date = g.day::date OR (h.is_recurring AND h.date <= g.day::date AND EXTRACT(MONTH FROM h.date) = EXTRACT(MONTH FROM g.day) AND EXTRACT(DAY FROM h.date) = EXTRACT(DAY FROM g.day)))))"
cnt lr_approved_for_inactive_employee "SELECT lr.company_id, lr.start_date AS d FROM leave_requests lr JOIN employees x ON x.id = lr.employee_id WHERE lr.status = 'approved' AND lr.end_date >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date AND (NOT x.is_active OR x.deleted_at IS NOT NULL)"
cnt lr_pending_gt14d "SELECT company_id, start_date AS d FROM leave_requests WHERE status = 'pending' AND created_at < now() - interval '14 days'"
cnt lr_pending_start_date_already_past "SELECT company_id, start_date AS d FROM leave_requests WHERE status = 'pending' AND start_date < (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date - 7"

echo "## N. payroll vs attendance"
grp payroll_runs_by_status "SELECT co.lbl, r.status::text, count(*)::text || ' (' || min(r.period_year*100+r.period_month)::text || '..' || max(r.period_year*100+r.period_month)::text || ')' FROM payroll_runs r JOIN co ON co.id=r.company_id GROUP BY 1,2 ORDER BY 1,2"
cnt att_created_after_run_processed "SELECT r.company_id, r.period_end AS d FROM payroll_runs r JOIN a ON a.company_id = r.company_id AND a.d BETWEEN r.period_start AND r.period_end JOIN employees x ON x.id = a.employee_id AND (r.payroll_group_id IS NULL OR x.payroll_group_id = r.payroll_group_id) WHERE r.status IN ('processed','pending_approval','approved','paid') AND r.processed_at IS NOT NULL AND a.created_at > r.processed_at + interval '1 minute'"
cnt att_updated_after_run_processed "SELECT r.company_id, r.period_end AS d FROM payroll_runs r JOIN a ON a.company_id = r.company_id AND a.d BETWEEN r.period_start AND r.period_end JOIN employees x ON x.id = a.employee_id AND (r.payroll_group_id IS NULL OR x.payroll_group_id = r.payroll_group_id) WHERE r.status IN ('processed','pending_approval','approved','paid') AND r.processed_at IS NOT NULL AND a.updated_at > r.processed_at + interval '1 minute' AND a.created_at <= r.processed_at + interval '1 minute'"
cnt auto_absent_created_after_run_processed "SELECT r.company_id, r.period_end AS d FROM payroll_runs r JOIN a ON a.company_id = r.company_id AND a.d BETWEEN r.period_start AND r.period_end WHERE r.status IN ('processed','pending_approval','approved','paid') AND r.processed_at IS NOT NULL AND a.is_auto_absent AND a.created_at > r.processed_at"
cnt absent_unstaged_employee_months_in_runs "SELECT r.company_id, r.period_end AS d FROM payroll_runs r JOIN (SELECT DISTINCT company_id, employee_id, to_char(d,'YYYY-MM') ym FROM a WHERE status = 'absent') ab ON ab.company_id = r.company_id AND ab.ym = to_char(r.period_end,'YYYY-MM') WHERE r.status IN ('processed','pending_approval','approved','paid') AND NOT EXISTS (SELECT 1 FROM payroll_entries pe WHERE pe.employee_id = ab.employee_id AND pe.item_type = 'attendance_unpaid_absence' AND pe.period_year = EXTRACT(YEAR FROM r.period_end)::int AND pe.period_month = EXTRACT(MONTH FROM r.period_end)::int) AND NOT EXISTS (SELECT 1 FROM leave_requests lr WHERE lr.employee_id = ab.employee_id AND lr.status='approved' AND to_char(lr.start_date,'YYYY-MM') = ab.ym)"
cnt staged_absence_days_differ_from_current_absent_days "SELECT pe.company_id, make_date(pe.period_year, pe.period_month, 1) AS d FROM payroll_entries pe WHERE pe.item_type = 'attendance_unpaid_absence' AND pe.quantity IS NOT NULL AND pe.quantity <> (SELECT count(DISTINCT a.d) FROM a WHERE a.employee_id = pe.employee_id AND a.status = 'absent' AND EXTRACT(YEAR FROM a.d)::int = pe.period_year AND EXTRACT(MONTH FROM a.d)::int = pe.period_month AND NOT EXISTS (SELECT 1 FROM leave_requests lr WHERE lr.employee_id = a.employee_id AND lr.status = 'approved' AND a.d BETWEEN lr.start_date AND lr.end_date))"
grp payroll_months_without_run "SELECT co.lbl, 'months_in_last_12_with_no_non_cancelled_run', (SELECT count(*) FROM generate_series(date_trunc('month', now() AT TIME ZONE co.tz) - interval '11 months', date_trunc('month', now() AT TIME ZONE co.tz), interval '1 month') g(m) WHERE EXISTS (SELECT 1 FROM e WHERE e.company_id = co.id AND e.date_joined <= (g.m + interval '1 month - 1 day')::date AND (e.date_resigned IS NULL OR e.date_resigned >= g.m::date)) AND NOT EXISTS (SELECT 1 FROM payroll_runs r WHERE r.company_id = co.id AND r.status <> 'cancelled' AND r.period_year = EXTRACT(YEAR FROM g.m)::int AND r.period_month = EXTRACT(MONTH FROM g.m)::int))::text FROM co ORDER BY 1"
cnt runs_stuck_processing_or_old_draft "SELECT r.company_id, r.period_end AS d FROM payroll_runs r WHERE (r.status = 'processing' AND r.updated_at < now() - interval '1 hour') OR (r.status = 'draft' AND r.updated_at < now() - interval '30 days')"
cnt finalized_runs_without_snapshot "SELECT r.company_id, r.period_end AS d FROM payroll_runs r WHERE r.status IN ('approved','paid') AND r.calculation_snapshot IS NULL"
grp payroll_unpaid_leave_divisor "SELECT co.lbl, 'divisor_vs_calendar_working_days_this_month', CASE WHEN c.unpaid_leave_divisor IS NULL THEN 'unset (uses calendar working days of month)' ELSE 'fixed=' || c.unpaid_leave_divisor::text END FROM co JOIN companies c ON c.id=co.id ORDER BY 1"

echo "## O. orphans / integrity / uniqueness"
grp not_valid_constraints "SELECT 'all', conrelid::regclass::text || '.' || conname, 'NOT VALID' FROM pg_constraint WHERE NOT convalidated ORDER BY 2"
grp tables_without_primary_key "SELECT 'all', c.relname, 'no PK' FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind='r' AND NOT EXISTS (SELECT 1 FROM pg_constraint k WHERE k.conrelid=c.oid AND k.contype='p') ORDER BY 2"
grp fk_without_supporting_index "SELECT 'all', c.conrelid::regclass::text || '(' || (SELECT string_agg(a.attname, ',' ORDER BY k.ord) FROM unnest(c.conkey) WITH ORDINALITY k(attnum, ord) JOIN pg_attribute a ON a.attrelid=c.conrelid AND a.attnum=k.attnum) || ')', 'rows~' || COALESCE((SELECT n_live_tup FROM pg_stat_user_tables s WHERE s.relid=c.conrelid),0)::text FROM pg_constraint c WHERE c.contype='f' AND NOT EXISTS (SELECT 1 FROM pg_index i WHERE i.indrelid=c.conrelid AND (i.indkey::int2[])[0:cardinality(c.conkey)-1] = c.conkey) AND COALESCE((SELECT n_live_tup FROM pg_stat_user_tables s WHERE s.relid=c.conrelid),0) >= 200 ORDER BY 3 DESC, 2 LIMIT 25"
cnt dup_employee_number "SELECT company_id, CURRENT_DATE AS d FROM employees GROUP BY company_id, lower(btrim(employee_number)) HAVING count(*) > 1"
cnt dup_active_ic_within_company "SELECT company_id, CURRENT_DATE AS d FROM employees WHERE is_active AND deleted_at IS NULL AND ic_number IS NOT NULL AND btrim(ic_number) <> '' GROUP BY company_id, regexp_replace(ic_number,'[^0-9A-Za-z]','','g') HAVING count(*) > 1"
cnt dup_active_email_within_company "SELECT company_id, CURRENT_DATE AS d FROM employees WHERE is_active AND deleted_at IS NULL AND email IS NOT NULL AND btrim(email) <> '' GROUP BY company_id, lower(btrim(email)) HAVING count(*) > 1"
grp working_day_config_rows "SELECT co.lbl, 'working_day_config_row_count', (SELECT count(*) FROM working_day_config w WHERE w.company_id=co.id)::text FROM co ORDER BY 1"
cnt dup_holiday_same_date_name "SELECT company_id, min(date) AS d FROM holidays GROUP BY company_id, date, lower(btrim(name)) HAVING count(*) > 1"
grp holiday_coverage_by_year "SELECT co.lbl, EXTRACT(YEAR FROM h.date)::int::text, count(*)::text || CASE WHEN count(*) FILTER (WHERE h.is_recurring) > 0 THEN ' (recurring ' || count(*) FILTER (WHERE h.is_recurring)::text || ')' ELSE '' END FROM holidays h JOIN co ON co.id=h.company_id WHERE h.date >= date '2025-01-01' GROUP BY 1,2 ORDER BY 1,2"
cnt break_open_on_closed_record "SELECT b.company_id, CURRENT_DATE AS d FROM attendance_breaks b JOIN attendance_records r ON r.id = b.attendance_record_id WHERE b.ended_at IS NULL AND r.check_out_at IS NOT NULL"
cnt break_longer_than_3h "SELECT b.company_id, CURRENT_DATE AS d FROM attendance_breaks b WHERE b.ended_at IS NOT NULL AND b.ended_at - b.started_at > interval '3 hours'"
grp background_jobs_state "SELECT co.lbl, j.status, count(*)::text FROM background_jobs j JOIN co ON co.id=COALESCE(j.target_company_id, j.company_id) WHERE j.created_at > now() - interval '30 days' GROUP BY 1,2 ORDER BY 1,2"
grp background_jobs_stuck "SELECT 'all', 'running_with_expired_lease', count(*)::text FROM background_jobs WHERE status='running' AND lease_expires_at < now()"

echo "## P. indexes / performance (statistics since last stats reset)"
raw perf_stats_reset "SELECT COALESCE(stats_reset::text,'never') FROM pg_stat_database WHERE datname = current_database()"
raw perf_attendance_indexes "SELECT s.indexrelname, s.idx_scan::text, pg_size_pretty(pg_relation_size(s.indexrelid)) FROM pg_stat_user_indexes s WHERE s.relname='attendance_records' ORDER BY s.idx_scan DESC"
raw perf_hot_tables "SELECT relname, 'seq=' || seq_scan::text, 'idx=' || COALESCE(idx_scan,0)::text, 'live=' || n_live_tup::text, 'dead=' || n_dead_tup::text, COALESCE(last_autovacuum::date::text,'never') FROM pg_stat_user_tables WHERE relname IN ('attendance_records','employee_work_schedules','employee_dated_shifts','employee_shift_off_days','leave_requests','leave_balances','holidays','audit_logs','overtime_applications','payroll_entries','payroll_items','employees','working_day_config','attendance_breaks') ORDER BY relname"
raw perf_largest_tables "SELECT relname, pg_size_pretty(pg_total_relation_size(relid)), 'live=' || n_live_tup::text FROM pg_stat_user_tables ORDER BY pg_total_relation_size(relid) DESC LIMIT 8"
raw perf_unused_big_indexes "SELECT s.relname || '.' || s.indexrelname, 'scans=' || s.idx_scan::text, pg_size_pretty(pg_relation_size(s.indexrelid)) FROM pg_stat_user_indexes s JOIN pg_index i ON i.indexrelid=s.indexrelid WHERE s.idx_scan = 0 AND NOT i.indisunique AND NOT i.indisprimary AND pg_relation_size(s.indexrelid) > 262144 ORDER BY pg_relation_size(s.indexrelid) DESC LIMIT 12"
raw perf_pg_stat_statements "SELECT CASE WHEN EXISTS (SELECT 1 FROM pg_extension WHERE extname='pg_stat_statements') THEN 'installed' ELSE 'not installed' END"
raw perf_sessions "SELECT COALESCE(state,'null'), count(*)::text FROM pg_stat_activity WHERE datname = current_database() GROUP BY 1 ORDER BY 1"

echo "## Q. non-attendance data quality (counts only)"
grp q_employees "SELECT co.lbl, k, v::text FROM co CROSS JOIN LATERAL (VALUES ('live_staff', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL)), ('missing_bank_account', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND (x.bank_account_number IS NULL OR btrim(x.bank_account_number)=''))), ('missing_ic_and_passport', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND COALESCE(btrim(x.ic_number),'')='' AND COALESCE(btrim(x.passport_number),'')='')), ('missing_epf_number', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND COALESCE(btrim(x.epf_number),'')='')), ('missing_socso_number', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND COALESCE(btrim(x.socso_number),'')='')), ('missing_tax_number', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND COALESCE(btrim(x.tax_identification_number),'')='')), ('missing_email', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND COALESCE(btrim(x.email),'')='')), ('no_payroll_group', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND x.payroll_group_id IS NULL)), ('basic_salary_zero_or_null', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND COALESCE(x.basic_salary,0) <= 0)), ('basic_below_rm1700_minimum_wage', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND x.basic_salary > 0 AND x.basic_salary < 170000)), ('date_joined_in_future', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.date_joined > (now() AT TIME ZONE co.tz)::date)), ('implausible_age_lt16_or_gt75', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND x.date_of_birth IS NOT NULL AND (age(x.date_of_birth) < interval '16 years' OR age(x.date_of_birth) > interval '75 years'))), ('non_malaysian_active', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND lower(COALESCE(x.nationality,'malaysian')) NOT IN ('malaysian','malaysia','warganegara'))), ('probation_end_passed_unconfirmed', (SELECT count(*) FROM employees x WHERE x.company_id=co.id AND x.is_active AND x.deleted_at IS NULL AND x.probation_end < (now() AT TIME ZONE co.tz)::date AND x.confirmation_date IS NULL))) t(k, v) ORDER BY 1,2"
grp q_users "SELECT co.lbl, k, v::text FROM co CROSS JOIN LATERAL (VALUES ('active_users', (SELECT count(*) FROM users u WHERE u.company_id=co.id AND u.is_active AND u.deleted_at IS NULL)), ('active_admin_like_without_totp', (SELECT count(*) FROM users u WHERE u.company_id=co.id AND u.is_active AND u.deleted_at IS NULL AND ('admin' = ANY(u.roles) OR 'super_admin' = ANY(u.roles) OR 'payroll_admin' = ANY(u.roles) OR 'hr_manager' = ANY(u.roles)) AND NOT EXISTS (SELECT 1 FROM user_totp t WHERE t.user_id=u.id AND t.enabled))), ('never_logged_in', (SELECT count(*) FROM users u WHERE u.company_id=co.id AND u.is_active AND u.deleted_at IS NULL AND u.last_login IS NULL)), ('must_change_password_pending', (SELECT count(*) FROM users u WHERE u.company_id=co.id AND u.is_active AND u.deleted_at IS NULL AND u.must_change_password)), ('locked_now', (SELECT count(*) FROM users u WHERE u.company_id=co.id AND u.login_locked_until > now())), ('user_without_employee_link', (SELECT count(*) FROM users u WHERE u.company_id=co.id AND u.is_active AND u.deleted_at IS NULL AND u.employee_id IS NULL)), ('live_staff_without_login', (SELECT count(*) FROM e WHERE e.company_id=co.id AND e.live AND NOT EXISTS (SELECT 1 FROM users u WHERE u.employee_id=e.id AND u.is_active AND u.deleted_at IS NULL)))) t(k, v) ORDER BY 1,2"
grp q_hygiene "SELECT 'all', k, v::text FROM (VALUES ('refresh_tokens_expired_rows', (SELECT count(*) FROM refresh_tokens WHERE expires_at < now() - interval '7 days')), ('user_sessions_expired_rows', (SELECT count(*) FROM user_sessions WHERE expires_at < now() - interval '7 days')), ('email_logs_failed_or_stuck', (SELECT count(*) FROM email_logs WHERE status NOT IN ('sent','delivered') AND created_at > now() - interval '30 days')), ('push_outbox_failed_30d', (SELECT count(*) FROM push_outbox WHERE status NOT IN ('sent','pending') AND created_at > now() - interval '30 days')), ('push_outbox_pending_gt1d', (SELECT count(*) FROM push_outbox WHERE status = 'pending' AND created_at < now() - interval '1 day')), ('notifications_unread_gt30d', (SELECT count(*) FROM notifications WHERE NOT is_read AND created_at < now() - interval '30 days')), ('claims_pending_gt30d', (SELECT count(*) FROM claims WHERE status = 'pending' AND created_at < now() - interval '30 days')), ('password_reset_requests_unused_unexpired', (SELECT count(*) FROM password_reset_requests WHERE completed_at IS NULL AND reset_token_expires_at > now()))) t(k, v) ORDER BY 2"
echo "## done"
} 2>&1 | emit
