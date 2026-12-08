#!/usr/bin/env bash
# Attendance fixes (migration 1065 follow-up) for every active company,
# labelled Ekoway / Salim Inn / Other.
#
# Run by .github/workflows/host-ops.yml:
#   attendance-fixes-preview — read-only: enrolment gate, placeholder absences
#                              (deletable vs kept), auto-closed check-ins,
#                              early-leave counts, job run log, April 2026
#                              Salim Inn consistency.
#   attendance-fixes-apply   — one-off: back up every auto-generated placeholder
#                              absence (ops_backup table + full pg_dump under
#                              /opt/payroll/backups), then delete only the
#                              placeholders outside processed payroll periods and
#                              not staged as unpaid-absence deductions.
#
# A placeholder is a row the auto-absent job wrote with no punch:
# status=absent, method=manual, created_by NULL, the job's fixed note, and
# check-in = check-out. HR-entered absences and real punches are never touched.
#
# Public output is counts per company label only: no names, IC, bank, salary,
# email, tokens, kiosk links or IP addresses.
set -Eeuo pipefail
umask 077

ACTION=${1:-preview}
PLACEHOLDER_NOTE='Auto-marked absent (no check-in recorded)'

# ── pure helpers (unit-tested; also used by the host-only part) ──
af_co_cte() {
  cat <<'SQL'
co AS (
  SELECT c.id,
         CASE WHEN lower(c.name) LIKE 'ekoway%' THEN 'Ekoway'
              WHEN lower(btrim(c.name)) = 'salim inn' THEN 'Salim Inn'
              ELSE 'Other' END AS lbl,
         COALESCE((SELECT ws.timezone FROM company_work_schedules ws
                   WHERE ws.company_id = c.id AND ws.is_default LIMIT 1),
                  'Asia/Kuala_Lumpur') AS tz
  FROM companies c WHERE c.is_active
)
SQL
}

# Placeholders with their keep reasons. Columns: id, company_id, lbl, d,
# locked (processed payroll period), staged (unpaid-absence entry exists).
af_ph_cte() {
  cat <<SQL
ph AS (
  SELECT ar.id, ar.company_id, co.lbl,
         (ar.check_in_at AT TIME ZONE co.tz)::date AS d,
         EXISTS (
           SELECT 1 FROM payroll_items pi
           JOIN payroll_runs pr ON pr.id = pi.payroll_run_id
           WHERE pi.employee_id = ar.employee_id
             AND pr.status IN ('processing','processed','pending_approval','approved','paid')
             AND (ar.check_in_at AT TIME ZONE co.tz)::date BETWEEN pr.period_start AND pr.period_end
         ) AS locked,
         EXISTS (
           SELECT 1 FROM payroll_entries pe
           WHERE pe.company_id = ar.company_id
             AND pe.employee_id = ar.employee_id
             AND pe.item_type = 'attendance_unpaid_absence'
             AND pe.period_year = EXTRACT(YEAR FROM (ar.check_in_at AT TIME ZONE co.tz))::int
             AND pe.period_month = EXTRACT(MONTH FROM (ar.check_in_at AT TIME ZONE co.tz))::int
         ) AS staged
  FROM attendance_records ar
  JOIN co ON co.id = ar.company_id
  WHERE ar.status = 'absent'
    AND ar.method = 'manual'
    AND ar.created_by IS NULL
    AND ar.notes = '${PLACEHOLDER_NOTE}'
    AND ar.check_out_at = ar.check_in_at
)
SQL
}

# SELECT form of the auto-absent insert in mark_absent_returning (company
# branch, backend/src/repositories/attendance_records.rs): same enrolment gate,
# payroll lock, shift/calendar, holiday, leave, open-session and punch rules, but
# only counts. Placeholders: @TZ@ @DATE@ @CID@ @CUTOFF@.
af_next_absence_sql() {
  cat <<'SQL'
SELECT count(*)::text FROM (
SELECT 1
                   FROM employees e
                   LEFT JOIN working_day_config wdc
                       ON wdc.company_id = e.company_id
                       AND wdc.day_of_week = EXTRACT(DOW FROM '@DATE@'::date)::int
                   LEFT JOIN company_work_schedules ws
                       ON ws.company_id = e.company_id
                       AND ws.is_default = TRUE
                   LEFT JOIN LATERAL effective_employee_shift(e.id, '@DATE@'::date) ews ON TRUE
                   WHERE e.company_id = '@CID@'::uuid
                     AND e.is_active = TRUE
                     AND e.deleted_at IS NULL
                     AND e.date_joined <= '@DATE@'::date
                     AND (e.date_resigned IS NULL OR e.date_resigned >= '@DATE@'::date)
                     AND public.attendance_enrolled(e.id)
                     AND NOT public.attendance_period_locked(e.id, '@DATE@'::date)
                     AND CASE
                           WHEN ews.is_active IS TRUE
                               THEN NOT ews.is_day_off AND NOT ews.is_open AND ews.start_time < '@CUTOFF@'::time
                           WHEN (
                               SELECT COUNT(*) = 7 AND bool_and(is_working_day)
                               FROM working_day_config w
                               WHERE w.company_id = e.company_id
                           ) THEN FALSE
                           WHEN EXISTS (
                               SELECT 1 FROM working_day_config w
                               WHERE w.company_id = e.company_id
                           ) THEN COALESCE(wdc.is_working_day, FALSE) AND COALESCE(ws.start_time, TIME '09:00') < '@CUTOFF@'::time
                           ELSE EXTRACT(DOW FROM '@DATE@'::date)::int BETWEEN 1 AND 5 AND COALESCE(ws.start_time, TIME '09:00') < '@CUTOFF@'::time
                         END
                     AND (
                         COALESCE(ews.has_date_override, FALSE) = TRUE
                         OR NOT EXISTS (
                             SELECT 1 FROM holidays h
                             WHERE h.company_id = e.company_id
                               AND (
                                   EXISTS (
                                       SELECT 1 FROM holiday_exceptions he
                                       WHERE he.holiday_id = h.id
                                         AND he.company_id = h.company_id
                                         AND he.override_date = '@DATE@'::date
                                   )
                                   OR (
                                       NOT EXISTS (
                                           SELECT 1 FROM holiday_exceptions he
                                           WHERE he.holiday_id = h.id
                                             AND he.company_id = h.company_id
                                             AND he.occurrence_year = EXTRACT(YEAR FROM '@DATE@'::date)::int
                                             AND (he.override_date IS NULL OR he.override_date <> '@DATE@'::date)
                                       )
                                       AND (
                                           h.date = '@DATE@'::date
                                           OR (
                                               h.is_recurring
                                               AND h.date <= '@DATE@'::date
                                               AND EXTRACT(MONTH FROM h.date)::int = EXTRACT(MONTH FROM '@DATE@'::date)::int
                                               AND EXTRACT(DAY FROM h.date)::int = EXTRACT(DAY FROM '@DATE@'::date)::int
                                           )
                                       )
                                   )
                               )
                         )
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM leave_requests lr
                         WHERE lr.employee_id = e.id
                           AND lr.status = 'approved'
                           AND '@DATE@'::date BETWEEN lr.start_date AND lr.end_date
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records open_ar
                         WHERE open_ar.employee_id = e.id
                           AND open_ar.check_out_at IS NULL
                           AND open_ar.check_in_at > (('@DATE@'::date)::timestamp AT TIME ZONE '@TZ@') - INTERVAL '24 hours'
                           AND open_ar.check_in_at < ('@DATE@'::date + 1)::timestamp AT TIME ZONE '@TZ@'
                     )
                     AND NOT EXISTS (
                         SELECT 1 FROM attendance_records ar
                         WHERE ar.employee_id = e.id
                           AND ar.check_in_at >= ('@DATE@'::date)::timestamp AT TIME ZONE '@TZ@'
                           AND ar.check_in_at < ('@DATE@'::date + 1)::timestamp AT TIME ZONE '@TZ@'
                     )
) would_mark
SQL
}

af_sql_is_read_only() {
  local s=$1
  [[ "$s" =~ ^[[:space:]]*(WITH|SELECT|SHOW)[[:space:]] ]] || return 1
  [[ "$s" != *';'* ]] || return 1
  ! grep -Eiq '(^|[^a-z_])(insert|update|delete|truncate|drop|alter|create|grant|revoke|copy|vacuum|reindex|call|do)[[:space:]]+(into|from|table|set|index|database|schema|extension|function|role|user|only|\$)' <<<"$s" || return 1
  return 0
}

# Backup table name for a UTC stamp like 20261209T030000Z.
af_backup_table() {
  [[ "${1:-}" =~ ^[0-9]{8}T[0-9]{6}Z$ ]] || return 1
  printf 'ops_backup.attendance_placeholders_%s\n' "$(tr 'TZ' 't_' <<<"$1" | tr -d '_')"
}

# The apply transaction: backup copy, then delete only deletable placeholders
# that are in the backup, then verify the deleted count. Single transaction.
af_apply_sql() {
  local table=$1
  cat <<SQL
BEGIN;
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '120s';
CREATE SCHEMA IF NOT EXISTS ops_backup;
REVOKE ALL ON SCHEMA ops_backup FROM PUBLIC;
CREATE TABLE ${table} AS
  WITH $(af_co_cte), $(af_ph_cte)
  SELECT ar.*, ph.lbl AS backup_company_label, ph.d AS backup_local_date,
         ph.locked AS backup_locked, ph.staged AS backup_staged, now() AS backed_up_at
  FROM attendance_records ar JOIN ph ON ph.id = ar.id;
ALTER TABLE ${table} ADD PRIMARY KEY (id);
CREATE TEMP TABLE af_deleted ON COMMIT DROP AS
  WITH del AS (
    DELETE FROM attendance_records ar
    USING ${table} b
    WHERE ar.id = b.id
      AND NOT b.backup_locked
      AND NOT b.backup_staged
      AND ar.status = 'absent'
      AND ar.created_by IS NULL
      AND ar.notes = '${PLACEHOLDER_NOTE}'
    RETURNING ar.id
  ) SELECT id FROM del;
DO \$\$
DECLARE want bigint; got bigint;
BEGIN
  SELECT count(*) INTO want FROM ${table} WHERE NOT backup_locked AND NOT backup_staged;
  SELECT count(*) INTO got FROM af_deleted;
  IF want <> got THEN
    RAISE EXCEPTION 'deleted % rows, expected %', got, want;
  END IF;
END
\$\$;
COMMIT;
SQL
}

if [[ "${BASH_SOURCE[0]}" != "$0" ]]; then
  return 0
fi

# ── host-only below ──
case "$ACTION" in
  preview|apply) ;;
  *) printf 'ERROR: unknown action: %s (use preview or apply)\n' "$ACTION" >&2; exit 1 ;;
esac

out=$(mktemp) || exit 1
trap 'rm -f -- "$out"' EXIT
exec 3>&1
exec 1>"$out" 2>&1
die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

psql_run() { # sql [read-only]
  local sql=$1 ro=${2:-ro} opts='-c statement_timeout=120000 -c lock_timeout=5000'
  if [[ "$ro" == ro ]]; then
    af_sql_is_read_only "$sql" || { echo "refused non-read-only SQL" >&2; return 97; }
    opts="-c default_transaction_read_only=on $opts"
  fi
  if [[ -n "${ATTENDANCE_FIXES_PSQL:-}" ]]; then
    # shellcheck disable=SC2086
    printf '%s\n' "$sql" | PGOPTIONS="$opts" $ATTENDANCE_FIXES_PSQL -X -q -At -F '|' -v ON_ERROR_STOP=1 -f -
  else
    printf '%s\n' "$sql" | docker exec -i -e PGOPTIONS="$opts" payroll-db sh -c \
      'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -f -'
  fi
}

# Public-safe: errors print only a missing-object/timeout hint, never data.
check() { # name sql
  local name=$1 sql=$2 res rc hint
  set +e
  res=$(psql_run "$sql" 2>&1)
  rc=$?
  set -e
  if (( rc != 0 )); then
    hint=$(grep -Eo '(relation|column|function|table) "[A-Za-z0-9_.]+" does not exist|canceling statement due to statement timeout|refused non-read-only SQL' <<<"$res" | head -1 || true)
    printf '%s|ERROR|%s\n' "$name" "${hint:-query failed}" >&3
    return 0
  fi
  [[ -n "$res" ]] || { printf '%s|(no rows)\n' "$name" >&3; return 0; }
  while IFS= read -r line; do printf '%s|%s\n' "$name" "$line" >&3; done <<<"$res"
}

[[ $EUID -eq 0 || -n "${ATTENDANCE_FIXES_PSQL:-}" ]] || die "must run as root"
if [[ -z "${ATTENDANCE_FIXES_PSQL:-}" ]]; then
  command -v docker >/dev/null 2>&1 || die "docker unavailable"
  docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"
fi
psql_run "SELECT 1" >/dev/null || die "database not reachable"

placeholder_summary() { # name
  check "$1" "WITH $(af_co_cte), $(af_ph_cte)
SELECT co.lbl,
       count(ph.id)::text AS total,
       (count(ph.id) FILTER (WHERE NOT ph.locked AND NOT ph.staged))::text AS deletable,
       (count(ph.id) FILTER (WHERE ph.locked))::text AS kept_locked,
       (count(ph.id) FILTER (WHERE ph.staged AND NOT ph.locked))::text AS kept_staged_only
FROM co LEFT JOIN ph ON ph.company_id = co.id
GROUP BY co.lbl ORDER BY co.lbl"
}

printf '# attendance-fixes %s. format: check|company|values...\n' "$ACTION" >&3

if [[ "$ACTION" == apply ]]; then
  migrated=$(psql_run "SELECT count(*) FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'attendance_records' AND column_name = 'auto_closed_at'")
  [[ "$migrated" == 1 ]] || die "migration 1065 is not applied yet; deploy first"

  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  table=$(af_backup_table "$stamp") || die "bad stamp"
  printf 'placeholders_before|company|total|deletable|kept_locked|kept_staged_only\n' >&3
  placeholder_summary placeholders_before

  # 1. Full database dump (custom format) before any change.
  if [[ -z "${ATTENDANCE_FIXES_PSQL:-}" ]]; then
    bdir=/opt/payroll/backups
    [[ -d "$bdir" ]] || die "backup directory missing"
    dump="$bdir/attendance-pre-cleanup-$stamp.dump"
    docker exec payroll-db sh -c \
      'pg_dump --format=custom --no-owner --no-acl -U "${POSTGRES_USER:-postgres}" "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}"' \
      >"$dump" || die "pg_dump failed"
    chmod 600 "$dump"
    [[ -s "$dump" ]] || die "pg_dump produced an empty file"
    docker exec -i payroll-db pg_restore --list <"$dump" >/dev/null || die "pg_dump file does not list"
    printf 'pg_dump|file=%s|bytes=%s\n' "$(basename "$dump")" "$(stat -c %s "$dump")" >&3
  else
    printf 'pg_dump|skipped (test mode)\n' >&3
  fi

  # 2. Backup table + scoped delete, one transaction.
  psql_run "$(af_apply_sql "$table")" rw >/dev/null || die "cleanup transaction failed (rolled back)"
  printf 'backup_table|%s\n' "$table" >&3

  printf 'cleanup|company|backed_up|deleted|kept_locked|kept_staged_only\n' >&3
  check cleanup "SELECT b.backup_company_label,
       count(*)::text,
       (count(*) FILTER (WHERE NOT b.backup_locked AND NOT b.backup_staged AND ar.id IS NULL))::text,
       (count(*) FILTER (WHERE b.backup_locked))::text,
       (count(*) FILTER (WHERE b.backup_staged AND NOT b.backup_locked))::text
FROM ${table} b LEFT JOIN attendance_records ar ON ar.id = b.id
GROUP BY b.backup_company_label ORDER BY b.backup_company_label"
  check cleanup_still_present "SELECT count(*)::text FROM ${table} b JOIN attendance_records ar ON ar.id = b.id WHERE NOT b.backup_locked AND NOT b.backup_staged"
  printf 'placeholders_after|company|total|deletable|kept_locked|kept_staged_only\n' >&3
  placeholder_summary placeholders_after
else
  printf 'placeholders|company|total|deletable|kept_locked|kept_staged_only\n' >&3
  placeholder_summary placeholders
fi

# Enrolment gate: who the auto-absent job can still consider.
printf 'enrolment|company|active_staff|enrolled|not_enrolled\n' >&3
check enrolment "WITH $(af_co_cte),
e AS (
  SELECT x.id, x.company_id FROM employees x JOIN co ON co.id = x.company_id
  WHERE x.is_active AND x.deleted_at IS NULL AND x.archived_at IS NULL
    AND (x.date_resigned IS NULL OR x.date_resigned >= (now() AT TIME ZONE co.tz)::date)
)
SELECT co.lbl, count(e.id)::text,
       (count(e.id) FILTER (WHERE public.attendance_enrolled(e.id)))::text,
       (count(e.id) FILTER (WHERE NOT public.attendance_enrolled(e.id)))::text
FROM co LEFT JOIN e ON e.company_id = co.id
GROUP BY co.lbl ORDER BY co.lbl"

# Run log (last 3 days): runs, rows written, failures per job.
printf 'job_runs_3d|company|job|runs|affected|failed|last_run_utc\n' >&3
check job_runs_3d "WITH $(af_co_cte)
SELECT co.lbl, r.job, count(*)::text, COALESCE(sum(r.affected), 0)::text,
       (count(*) FILTER (WHERE NOT r.succeeded))::text,
       to_char(max(r.started_at) AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI')
FROM attendance_job_runs r JOIN co ON co.id = r.company_id
WHERE r.started_at >= now() - interval '3 days'
GROUP BY co.lbl, r.job ORDER BY co.lbl, r.job"

printf 'auto_closed|company|flagged_total|open_sessions_now|open_over_16h\n' >&3
check auto_closed "WITH $(af_co_cte)
SELECT co.lbl,
       (count(ar.id) FILTER (WHERE ar.auto_closed_at IS NOT NULL))::text,
       (count(ar.id) FILTER (WHERE ar.check_out_at IS NULL))::text,
       (count(ar.id) FILTER (WHERE ar.check_out_at IS NULL AND ar.check_in_at < now() - interval '16 hours'))::text
FROM co LEFT JOIN attendance_records ar ON ar.company_id = co.id
GROUP BY co.lbl ORDER BY co.lbl"

printf 'early_leave|company|flagged|closed_present_late|skipped_locked\n' >&3
check early_leave "WITH $(af_co_cte)
SELECT co.lbl,
       (count(ar.id) FILTER (WHERE ar.early_leave_minutes IS NOT NULL))::text,
       (count(ar.id) FILTER (WHERE ar.check_out_at IS NOT NULL AND ar.status IN ('present','late')))::text,
       (count(ar.id) FILTER (WHERE ar.check_out_at IS NOT NULL AND ar.status IN ('present','late')
            AND ar.early_leave_minutes IS NULL AND ar.auto_closed_at IS NULL
            AND public.attendance_period_locked(ar.employee_id, (ar.check_in_at AT TIME ZONE co.tz)::date)
            AND public.attendance_early_leave_minutes(ar.employee_id, ar.company_id, ar.check_in_at,
                  ar.check_out_at, ar.status, co.tz) IS NOT NULL))::text
FROM co LEFT JOIN attendance_records ar ON ar.company_id = co.id
GROUP BY co.lbl ORDER BY co.lbl"

# April 2026 Salim Inn: attendance changed after the payroll run that covers it
# was processed (already inconsistent; reported only, never changed).
printf 'salim_apr2026|runs_covering|records_in_period|records_changed_after_processing\n' >&3
check salim_apr2026 "WITH $(af_co_cte),
r AS (
  SELECT pr.id, pr.period_start, pr.period_end, COALESCE(pr.processed_at, pr.updated_at) AS processed_at
  FROM payroll_runs pr JOIN co ON co.id = pr.company_id
  WHERE co.lbl = 'Salim Inn' AND pr.period_year = 2026 AND pr.period_month = 4
    AND pr.status IN ('processing','processed','pending_approval','approved','paid')
)
SELECT (SELECT count(*) FROM r)::text,
       count(DISTINCT ar.id)::text,
       (count(DISTINCT ar.id) FILTER (WHERE ar.updated_at > r.processed_at OR ar.created_at > r.processed_at))::text
FROM r
JOIN payroll_items pi ON pi.payroll_run_id = r.id
JOIN co ON co.lbl = 'Salim Inn'
JOIN attendance_records ar ON ar.employee_id = pi.employee_id AND ar.company_id = co.id
 AND (ar.check_in_at AT TIME ZONE co.tz)::date BETWEEN r.period_start AND r.period_end"

# Rows kept in each ops_backup placeholder backup table, per company label.
printf 'backup_rows|table|company|rows|locked|staged\n' >&3
bt_list=$(psql_run "SELECT table_name FROM information_schema.tables WHERE table_schema = 'ops_backup' AND table_name LIKE 'attendance_placeholders_%' ORDER BY 1" 2>/dev/null || true)
if [[ -z "$bt_list" ]]; then
  printf 'backup_rows|(none)\n' >&3
else
  while IFS= read -r bt; do
    [[ "$bt" =~ ^attendance_placeholders_[0-9]{8}t[0-9]{6}$ ]] || continue
    check backup_rows "SELECT '${bt}', backup_company_label, count(*)::text,
       (count(*) FILTER (WHERE backup_locked))::text, (count(*) FILTER (WHERE backup_staged))::text
FROM ops_backup.${bt} GROUP BY backup_company_label ORDER BY 2"
  done <<<"$bt_list"
fi

# Next scheduled absence run (daily 12:30 company-local + startup pass): per
# company, the dates it will cover and how many staff it would mark if nobody
# punches in first. Late-shift (overnight) marking is not included.
printf 'next_absence_run|company|enrolled_staff|from|to|would_mark_total\n' >&3
nr_rows=$(psql_run "WITH $(af_co_cte)
SELECT co.id::text, co.lbl, co.tz,
       (SELECT count(*) FROM employees e WHERE e.company_id = co.id AND e.is_active AND e.deleted_at IS NULL
          AND public.attendance_enrolled(e.id))::text,
       ((now() AT TIME ZONE co.tz)::date + CASE WHEN (now() AT TIME ZONE co.tz)::time < TIME '12:30' THEN 0 ELSE 1 END)::text,
       COALESCE(c.auto_absent_last_run_date::text, '')
FROM co JOIN companies c ON c.id = co.id ORDER BY co.lbl" 2>/dev/null || true)
while IFS='|' read -r nr_id nr_lbl nr_tz nr_enrolled nr_to nr_book; do
  [[ -n "$nr_id" ]] || continue
  [[ "$nr_id" =~ ^[0-9a-f-]{36}$ && "$nr_to" =~ ^[0-9-]{10}$ && "$nr_tz" =~ ^[A-Za-z0-9_/+-]+$ ]] || continue
  nr_from=$nr_to
  if [[ "$nr_book" =~ ^[0-9-]{10}$ ]]; then
    nr_from=$(date -u -d "$nr_book + 1 day" +%F)
    nr_floor=$(date -u -d "$nr_to - 14 day" +%F)
    [[ "$nr_from" < "$nr_floor" ]] && nr_from=$nr_floor
  fi
  total=0 d=$nr_from n=0
  while [[ ! "$d" > "$nr_to" ]] && (( n < 16 )); do
    sql=$(af_next_absence_sql | sed -e "s|@TZ@|${nr_tz}|g" -e "s|@DATE@|${d}|g" -e "s|@CID@|${nr_id}|g" -e "s|@CUTOFF@|12:30:00|g")
    c=$(psql_run "$sql" 2>/dev/null || true)
    [[ "$c" =~ ^[0-9]+$ ]] || { total=ERROR; break; }
    total=$(( total + c ))
    d=$(date -u -d "$d + 1 day" +%F); n=$(( n + 1 ))
  done
  printf 'next_absence_run|%s|%s|%s|%s|%s\n' "$nr_lbl" "$nr_enrolled" "$nr_from" "$nr_to" "$total" >&3
done <<<"$nr_rows"

printf '# done\n' >&3
