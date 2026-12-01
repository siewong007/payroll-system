#!/usr/bin/env bash
# Read-only: reconstruct why the employee matching "roweslee" was marked late.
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

[[ $EUID -eq 0 || -n "${ATTENDANCE_LATE_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

# Tagged so tests can distinguish the counts query from the private report.
# Search is name / employee number / user full name / email local-part only.
# Never select bank, IC, salary, email, phone, photos, or secrets.
COUNTS_SQL=$(cat <<'SQL'
/* attendance_late_counts */
WITH norm AS (
  SELECT 'roweslee'::text AS q,
         lower('roweslee') AS qn
),
matches AS (
  SELECT e.id AS employee_id
  FROM employees e
  CROSS JOIN norm
  WHERE e.deleted_at IS NULL
    AND (
      lower(regexp_replace(e.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(e.employee_number) LIKE '%' || norm.qn || '%'
      OR EXISTS (
        SELECT 1 FROM users u
        WHERE u.employee_id = e.id AND u.deleted_at IS NULL
          AND (
            lower(regexp_replace(u.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
            OR lower(split_part(u.email, '@', 1)) = norm.qn
          )
      )
    )
),
window_start AS (
  SELECT ((date_trunc('day', now() AT TIME ZONE 'Asia/Kuala_Lumpur') - interval '13 days')
          AT TIME ZONE 'Asia/Kuala_Lumpur') AS ts
),
sched AS (
  SELECT
    ar.id,
    ar.status AS stored_status,
    CASE
      WHEN timing.start_time IS NULL THEN 'present'
      WHEN delta > shift_len AND delta >= 1080 THEN 'present'
      WHEN delta > timing.grace_minutes THEN 'late'
      WHEN delta = timing.grace_minutes AND now_sec > start_sec THEN 'late'
      ELSE 'present'
    END AS computed_status
  FROM attendance_records ar
  JOIN matches m ON m.employee_id = ar.employee_id
  JOIN window_start w ON true
  JOIN employees e ON e.id = ar.employee_id
  LEFT JOIN company_work_schedules cws
    ON cws.company_id = ar.company_id AND cws.is_default = TRUE
  CROSS JOIN LATERAL (
    SELECT COALESCE(cws.timezone, 'Asia/Kuala_Lumpur') AS tz
  ) zone
  CROSS JOIN LATERAL (
    SELECT (ar.check_in_at AT TIME ZONE zone.tz) AS local_ts
  ) loc
  LEFT JOIN employee_work_schedules ews
    ON ews.employee_id = ar.employee_id
   AND ews.day_of_week = EXTRACT(DOW FROM loc.local_ts)::smallint
   AND ews.is_active = TRUE
  CROSS JOIN LATERAL (
    SELECT
      COALESCE(ews.start_time, cws.start_time) AS start_time,
      COALESCE(ews.end_time, cws.end_time) AS end_time,
      COALESCE(ews.grace_minutes, cws.grace_minutes) AS grace_minutes
  ) timing
  CROSS JOIN LATERAL (
    SELECT
      ((EXTRACT(HOUR FROM loc.local_ts)::int * 60 + EXTRACT(MINUTE FROM loc.local_ts)::int)
        - (EXTRACT(HOUR FROM timing.start_time)::int * 60 + EXTRACT(MINUTE FROM timing.start_time)::int)
        + 1440) % 1440 AS delta,
      ((EXTRACT(HOUR FROM timing.end_time)::int * 60 + EXTRACT(MINUTE FROM timing.end_time)::int)
        - (EXTRACT(HOUR FROM timing.start_time)::int * 60 + EXTRACT(MINUTE FROM timing.start_time)::int)
        + 1440) % 1440 AS shift_len,
      EXTRACT(SECOND FROM loc.local_ts)::int AS now_sec,
      EXTRACT(SECOND FROM timing.start_time)::int AS start_sec
  ) math
  WHERE ar.check_in_at >= w.ts
)
SELECT
  (SELECT count(*) FROM matches),
  (SELECT count(*) FROM employee_work_schedules ews
     JOIN matches m ON m.employee_id = ews.employee_id
    WHERE ews.is_active),
  (SELECT count(*) FROM attendance_records ar
     JOIN matches m ON m.employee_id = ar.employee_id
     JOIN window_start w ON ar.check_in_at >= w.ts),
  (SELECT count(*) FROM attendance_records ar
     JOIN matches m ON m.employee_id = ar.employee_id
     JOIN window_start w ON ar.check_in_at >= w.ts
    WHERE ar.status = 'late'),
  (SELECT count(*) FROM sched WHERE stored_status IS DISTINCT FROM computed_status)
SQL
)

if ! counts=$(payroll_psql "$COUNTS_SQL" 2>/dev/null); then
  die "attendance late counts unavailable"
fi
[[ "$counts" =~ ^[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+$ ]] || die "unexpected attendance late response"
IFS='|' read -r employee_matches employee_day_schedules checkins_14d late_checkins_14d status_mismatch_14d <<< "$counts"

{
  cat <<'HDR'
Read-only late reconstruction for the employee matching "roweslee".
Nothing was changed. Times below are Asia/Kuala_Lumpur (MYT, UTC+8)
unless a different schedule timezone is named.

How late is decided (no "timerole" identifier exists):
  1. Take now and the weekday in the company default work-schedule timezone
     (Asia/Kuala_Lumpur if none / invalid; companies.timezone is not used).
  2. Prefer an active employee_work_schedules row for that weekday.
  3. Otherwise use the company default company_work_schedules row
     (is_default = true). Default if never edited: 09:00-18:00, 15 min grace.
  4. If no schedule exists at all, the check-in is recorded as present.
  5. Late when local arrival is after start_time + grace_minutes.
     Arrivals up to 6 hours before start (or outside a night-shift window
     in that early band) stay present.
The stored status is set at check-in and is not recomputed later, except
when an admin corrects the record. Reconstruction below uses the schedule
as it is now; a later schedule edit can make computed_status disagree.

There is no time-role / shift-code field. Identifiers are:
  company_work_schedules.id (named schedule, usually "Default")
  employee_work_schedules.id (per employee, per weekday) — write UI is not
  in the product yet (roadmap only).

HDR

  echo '===== Employee matches ====='
  echo 'columns: company | employee_number | full_name | active | user_roles | company_tz | schedule_tz'
  payroll_psql "$(cat <<'SQL'
/* attendance_late_report */
WITH norm AS (SELECT lower('roweslee') AS qn)
SELECT
  c.name,
  e.employee_number,
  e.full_name,
  CASE WHEN e.is_active THEN 'active' ELSE 'inactive' END,
  coalesce((
    SELECT array_to_string(ARRAY(SELECT r FROM unnest(u.roles) AS r ORDER BY 1), ',')
    FROM users u
    WHERE u.employee_id = e.id AND u.deleted_at IS NULL
    LIMIT 1
  ), '(no user)'),
  c.timezone,
  coalesce(cws.timezone, '(no default schedule)')
FROM employees e
JOIN companies c ON c.id = e.company_id
LEFT JOIN company_work_schedules cws
  ON cws.company_id = e.company_id AND cws.is_default = TRUE
CROSS JOIN norm
WHERE e.deleted_at IS NULL
  AND (
    lower(regexp_replace(e.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
    OR lower(e.employee_number) LIKE '%' || norm.qn || '%'
    OR EXISTS (
      SELECT 1 FROM users u
      WHERE u.employee_id = e.id AND u.deleted_at IS NULL
        AND (
          lower(regexp_replace(u.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
          OR lower(split_part(u.email, '@', 1)) = norm.qn
        )
    )
  )
ORDER BY c.name, e.employee_number
SQL
  )" || echo '(query failed)'

  echo
  echo '===== Company default work schedules (matched companies) ====='
  echo 'columns: company | schedule_name | start | end | grace_minutes | timezone | is_default'
  payroll_psql "$(cat <<'SQL'
/* attendance_late_report */
WITH norm AS (SELECT lower('roweslee') AS qn),
matches AS (
  SELECT DISTINCT e.company_id
  FROM employees e
  CROSS JOIN norm
  WHERE e.deleted_at IS NULL
    AND (
      lower(regexp_replace(e.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(e.employee_number) LIKE '%' || norm.qn || '%'
      OR EXISTS (
        SELECT 1 FROM users u
        WHERE u.employee_id = e.id AND u.deleted_at IS NULL
          AND (
            lower(regexp_replace(u.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
            OR lower(split_part(u.email, '@', 1)) = norm.qn
          )
      )
    )
)
SELECT
  c.name,
  cws.name,
  to_char(cws.start_time, 'HH24:MI:SS'),
  to_char(cws.end_time, 'HH24:MI:SS'),
  cws.grace_minutes,
  cws.timezone,
  CASE WHEN cws.is_default THEN 'yes' ELSE 'no' END
FROM company_work_schedules cws
JOIN companies c ON c.id = cws.company_id
JOIN matches m ON m.company_id = cws.company_id
ORDER BY c.name, cws.is_default DESC, cws.name
SQL
  )" || echo '(query failed)'

  echo
  echo '===== Employee weekday schedules (if any) ====='
  echo 'columns: company | employee_number | dow | start | end | grace_minutes | active'
  payroll_psql "$(cat <<'SQL'
/* attendance_late_report */
WITH norm AS (SELECT lower('roweslee') AS qn),
matches AS (
  SELECT e.id AS employee_id
  FROM employees e
  CROSS JOIN norm
  WHERE e.deleted_at IS NULL
    AND (
      lower(regexp_replace(e.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(e.employee_number) LIKE '%' || norm.qn || '%'
      OR EXISTS (
        SELECT 1 FROM users u
        WHERE u.employee_id = e.id AND u.deleted_at IS NULL
          AND (
            lower(regexp_replace(u.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
            OR lower(split_part(u.email, '@', 1)) = norm.qn
          )
      )
    )
)
SELECT
  c.name,
  e.employee_number,
  (ARRAY['Sun','Mon','Tue','Wed','Thu','Fri','Sat'])[ews.day_of_week + 1],
  to_char(ews.start_time, 'HH24:MI:SS'),
  to_char(ews.end_time, 'HH24:MI:SS'),
  ews.grace_minutes,
  CASE WHEN ews.is_active THEN 'yes' ELSE 'no' END
FROM employee_work_schedules ews
JOIN matches m ON m.employee_id = ews.employee_id
JOIN employees e ON e.id = ews.employee_id
JOIN companies c ON c.id = ews.company_id
ORDER BY c.name, e.employee_number, ews.day_of_week
SQL
  )" || echo '(none or query failed)'

  echo
  echo '===== Check-ins last 14 local days (including today MYT) ====='
  echo 'columns: company | employee_number | check_in_myt | dow | stored_status | method | rule_applied | start | end | grace | tz | minutes_after_start | minutes_past_grace | computed_status | mismatch | manually_noted'
  payroll_psql "$(cat <<'SQL'
/* attendance_late_report */
WITH norm AS (SELECT lower('roweslee') AS qn),
matches AS (
  SELECT e.id AS employee_id
  FROM employees e
  CROSS JOIN norm
  WHERE e.deleted_at IS NULL
    AND (
      lower(regexp_replace(e.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(e.employee_number) LIKE '%' || norm.qn || '%'
      OR EXISTS (
        SELECT 1 FROM users u
        WHERE u.employee_id = e.id AND u.deleted_at IS NULL
          AND (
            lower(regexp_replace(u.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
            OR lower(split_part(u.email, '@', 1)) = norm.qn
          )
      )
    )
),
window_start AS (
  SELECT ((date_trunc('day', now() AT TIME ZONE 'Asia/Kuala_Lumpur') - interval '13 days')
          AT TIME ZONE 'Asia/Kuala_Lumpur') AS ts
)
SELECT
  c.name,
  e.employee_number,
  to_char(loc.local_ts, 'YYYY-MM-DD HH24:MI:SS'),
  (ARRAY['Sun','Mon','Tue','Wed','Thu','Fri','Sat'])[EXTRACT(DOW FROM loc.local_ts)::int + 1],
  ar.status,
  ar.method,
  CASE
    WHEN ews.id IS NOT NULL THEN 'employee_day'
    WHEN cws.id IS NOT NULL THEN 'company_default'
    ELSE 'no_schedule'
  END,
  to_char(timing.start_time, 'HH24:MI:SS'),
  to_char(timing.end_time, 'HH24:MI:SS'),
  timing.grace_minutes,
  zone.tz,
  math.delta,
  GREATEST(math.delta - COALESCE(timing.grace_minutes, 0), 0),
  CASE
    WHEN timing.start_time IS NULL THEN 'present'
    WHEN math.delta > math.shift_len AND math.delta >= 1080 THEN 'present'
    WHEN math.delta > timing.grace_minutes THEN 'late'
    WHEN math.delta = timing.grace_minutes AND math.now_sec > math.start_sec THEN 'late'
    ELSE 'present'
  END,
  CASE
    WHEN timing.start_time IS NULL THEN
      CASE WHEN ar.status = 'present' THEN 'no' ELSE 'YES' END
    WHEN (
      CASE
        WHEN math.delta > math.shift_len AND math.delta >= 1080 THEN 'present'
        WHEN math.delta > timing.grace_minutes THEN 'late'
        WHEN math.delta = timing.grace_minutes AND math.now_sec > math.start_sec THEN 'late'
        ELSE 'present'
      END
    ) IS DISTINCT FROM ar.status THEN 'YES'
    ELSE 'no'
  END,
  CASE WHEN ar.notes IS NULL OR ar.notes = '' THEN 'no' ELSE 'yes' END
FROM attendance_records ar
JOIN matches m ON m.employee_id = ar.employee_id
JOIN window_start w ON ar.check_in_at >= w.ts
JOIN employees e ON e.id = ar.employee_id
JOIN companies c ON c.id = ar.company_id
LEFT JOIN company_work_schedules cws
  ON cws.company_id = ar.company_id AND cws.is_default = TRUE
CROSS JOIN LATERAL (
  SELECT COALESCE(cws.timezone, 'Asia/Kuala_Lumpur') AS tz
) zone
CROSS JOIN LATERAL (
  SELECT (ar.check_in_at AT TIME ZONE zone.tz) AS local_ts
) loc
LEFT JOIN employee_work_schedules ews
  ON ews.employee_id = ar.employee_id
 AND ews.day_of_week = EXTRACT(DOW FROM loc.local_ts)::smallint
 AND ews.is_active = TRUE
CROSS JOIN LATERAL (
  SELECT
    COALESCE(ews.start_time, cws.start_time) AS start_time,
    COALESCE(ews.end_time, cws.end_time) AS end_time,
    COALESCE(ews.grace_minutes, cws.grace_minutes) AS grace_minutes
) timing
CROSS JOIN LATERAL (
  SELECT
    ((EXTRACT(HOUR FROM loc.local_ts)::int * 60 + EXTRACT(MINUTE FROM loc.local_ts)::int)
      - (EXTRACT(HOUR FROM timing.start_time)::int * 60 + EXTRACT(MINUTE FROM timing.start_time)::int)
      + 1440) % 1440 AS delta,
    ((EXTRACT(HOUR FROM timing.end_time)::int * 60 + EXTRACT(MINUTE FROM timing.end_time)::int)
      - (EXTRACT(HOUR FROM timing.start_time)::int * 60 + EXTRACT(MINUTE FROM timing.start_time)::int)
      + 1440) % 1440 AS shift_len,
    EXTRACT(SECOND FROM loc.local_ts)::int AS now_sec,
    EXTRACT(SECOND FROM timing.start_time)::int AS start_sec
) math
ORDER BY loc.local_ts DESC, e.employee_number
SQL
  )" || echo '(query failed)'

  echo
  echo '===== Work schedule audit (last 30 days, matched companies) ====='
  echo 'columns: at_myt | action | company | schedule_name | old_start>new_start | old_end>new_end | old_grace>new_grace | old_tz>new_tz'
  payroll_psql "$(cat <<'SQL'
/* attendance_late_report */
WITH norm AS (SELECT lower('roweslee') AS qn),
matches AS (
  SELECT DISTINCT e.company_id
  FROM employees e
  CROSS JOIN norm
  WHERE e.deleted_at IS NULL
    AND (
      lower(regexp_replace(e.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(e.employee_number) LIKE '%' || norm.qn || '%'
      OR EXISTS (
        SELECT 1 FROM users u
        WHERE u.employee_id = e.id AND u.deleted_at IS NULL
          AND (
            lower(regexp_replace(u.full_name, '\s+', '', 'g')) LIKE '%' || norm.qn || '%'
            OR lower(split_part(u.email, '@', 1)) = norm.qn
          )
      )
    )
)
SELECT
  to_char(al.created_at AT TIME ZONE 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:MI:SS'),
  al.action,
  coalesce(c.name, '(unknown)'),
  coalesce(al.new_values->>'name', al.old_values->>'name', ''),
  coalesce(al.old_values->>'start_time', '-') || '>' || coalesce(al.new_values->>'start_time', '-'),
  coalesce(al.old_values->>'end_time', '-') || '>' || coalesce(al.new_values->>'end_time', '-'),
  coalesce(al.old_values->>'grace_minutes', '-') || '>' || coalesce(al.new_values->>'grace_minutes', '-'),
  coalesce(al.old_values->>'timezone', '-') || '>' || coalesce(al.new_values->>'timezone', '-')
FROM audit_logs al
LEFT JOIN companies c ON c.id = al.company_id
JOIN matches m ON m.company_id = al.company_id
WHERE al.entity_type = 'work_schedule'
  AND al.created_at >= now() - interval '30 days'
ORDER BY al.created_at DESC
SQL
  )" || echo '(none or query failed)'
} >>"$out" 2>&1

ho_mail_rich \
  "Roweslee late attendance lookup" \
  "info" \
  "Roweslee late attendance lookup" \
  "Read-only reconstruction of why the employee matching roweslee was marked late. Nothing was changed. Public Actions output has totals only." \
  "" "" "$out"

printf 'employee_matches=%s\nemployee_day_schedules=%s\ncheckins_14d=%s\nlate_checkins_14d=%s\nstatus_mismatch_14d=%s\nreport_mailed=yes\n' \
  "$employee_matches" "$employee_day_schedules" "$checkins_14d" "$late_checkins_14d" "$status_mismatch_14d" >&3
exit 0
