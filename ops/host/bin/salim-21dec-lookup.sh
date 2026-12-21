#!/usr/bin/env bash
# Read-only: Salim Inn attendance rows for 21 Dec 2026 (MYT), to see whether a
# 2:52 PM check-in/check-out was auto-closed or a real check-out.
# Public output: employee code + first name, times to the second (MYT), status,
# flags, method, audit action/description, QR action/used/times, job runs.
# Never prints IPs, user agents, photos, tokens/hashes, bank, IC, salary, email.
set -Eeuo pipefail
umask 077

DAY=2026-12-21
TZN=Asia/Kuala_Lumpur

q() { # read-only query
  printf '%s\n' "$1" | docker exec -i -e PGOPTIONS='-c default_transaction_read_only=on -c statement_timeout=60000' payroll-db sh -c \
    'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -f -'
}

[[ $EUID -eq 0 ]] || { echo "ERROR: must run as root" >&2; exit 1; }
docker ps --format '{{.Names}}' | grep -qx payroll-db || { echo "ERROR: payroll-db unavailable" >&2; exit 1; }

CID=$(q "SELECT id FROM companies WHERE lower(btrim(name)) = 'salim inn' AND is_active LIMIT 1")
[[ "$CID" =~ ^[0-9a-f-]{36}$ ]] || { echo "ERROR: Salim Inn not resolved" >&2; exit 1; }

echo "# salim-21dec-lookup (read-only). day=$DAY tz=$TZN"
echo "company_settings|allow_split_shifts"
q "SELECT allow_split_shifts::text FROM companies WHERE id = '$CID'" | sed 's/^/company_settings|/'

echo "records|emp_code|first_name|check_in|check_out|created|updated|status|method|hours|ot|auto_closed_at|anomaly_flags|early_leave_min|notes|qr_token|created_by_set|in_device|out_device|in_photo|out_photo"
q "SELECT e.employee_number, split_part(btrim(e.full_name), ' ', 1),
  to_char(ar.check_in_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS'),
  COALESCE(to_char(ar.check_out_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS'), '-'),
  to_char(ar.created_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS.MS'),
  to_char(ar.updated_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS.MS'),
  ar.status, ar.method, COALESCE(ar.hours_worked::text, '-'), COALESCE(ar.overtime_hours::text, '-'),
  COALESCE(to_char(ar.auto_closed_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS'), '-'),
  COALESCE(array_to_string(ar.anomaly_flags, ','), ''),
  COALESCE(ar.early_leave_minutes::text, '-'),
  left(regexp_replace(COALESCE(ar.notes, ''), '[\r\n|]+', ' ', 'g'), 120),
  CASE WHEN ar.qr_token_id IS NULL THEN 'no' ELSE 'yes' END,
  CASE WHEN ar.created_by IS NULL THEN 'no' ELSE 'yes' END,
  CASE WHEN ar.check_in_device_id IS NULL THEN 'no' ELSE 'yes' END,
  CASE WHEN ar.check_out_device_id IS NULL THEN 'no' ELSE 'yes' END,
  CASE WHEN ar.check_in_photo_url IS NULL THEN 'no' ELSE 'yes' END,
  CASE WHEN ar.check_out_photo_url IS NULL THEN 'no' ELSE 'yes' END
FROM attendance_records ar JOIN employees e ON e.id = ar.employee_id
WHERE ar.company_id = '$CID'
  AND (ar.check_in_at AT TIME ZONE '$TZN')::date = '$DAY'
ORDER BY ar.check_in_at" | sed 's/^/records|/'

echo "prior_days|emp_code|day|check_in|check_out|status|auto_closed"
q "SELECT e.employee_number, (ar.check_in_at AT TIME ZONE '$TZN')::date,
  to_char(ar.check_in_at AT TIME ZONE '$TZN', 'HH24:MI:SS'),
  COALESCE(to_char(ar.check_out_at AT TIME ZONE '$TZN', 'HH24:MI:SS'), '-'),
  ar.status, CASE WHEN ar.auto_closed_at IS NULL THEN 'no' ELSE 'yes' END
FROM attendance_records ar JOIN employees e ON e.id = ar.employee_id
WHERE ar.company_id = '$CID'
  AND (ar.check_in_at AT TIME ZONE '$TZN')::date BETWEEN '2026-12-14' AND '2026-12-20'
  AND ar.employee_id IN (SELECT employee_id FROM attendance_records WHERE company_id = '$CID' AND (check_in_at AT TIME ZONE '$TZN')::date = '$DAY')
ORDER BY e.employee_number, ar.check_in_at" | sed 's/^/prior_days|/'

echo "shifts|emp_code|dow|start|end|grace|day_off|active|effective_from"
q "SELECT e.employee_number, s.day_of_week, COALESCE(s.start_time::text,'-'), COALESCE(s.end_time::text,'-'),
  COALESCE(s.grace_minutes::text,'-'), s.is_day_off::text, s.is_active::text, COALESCE(s.effective_from::text,'-')
FROM employee_work_schedules s JOIN employees e ON e.id = s.employee_id
WHERE s.company_id = '$CID'
  AND s.employee_id IN (SELECT employee_id FROM attendance_records WHERE company_id = '$CID' AND (check_in_at AT TIME ZONE '$TZN')::date = '$DAY')
ORDER BY e.employee_number, s.day_of_week" | sed 's/^/shifts|/'
echo "company_default_schedule|start|end|grace"
q "SELECT start_time, end_time, grace_minutes FROM company_work_schedules WHERE company_id = '$CID' AND is_default" | sed 's/^/company_default_schedule|/'

echo "breaks|emp_code|started|ended"
q "SELECT e.employee_number, to_char(b.started_at AT TIME ZONE '$TZN', 'HH24:MI:SS'), COALESCE(to_char(b.ended_at AT TIME ZONE '$TZN', 'HH24:MI:SS'), '-')
FROM attendance_breaks b JOIN attendance_records ar ON ar.id = b.attendance_record_id JOIN employees e ON e.id = ar.employee_id
WHERE ar.company_id = '$CID' AND (ar.check_in_at AT TIME ZONE '$TZN')::date = '$DAY'
ORDER BY b.started_at" | sed 's/^/breaks|/'

echo "audit|emp_code|at|action|entity|description"
q "SELECT COALESCE(e.employee_number, '-'), to_char(a.created_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS.MS'),
  a.action, a.entity_type, left(regexp_replace(COALESCE(a.description, ''), '[\r\n|]+', ' ', 'g'), 120)
FROM audit_logs a
LEFT JOIN attendance_records ar ON ar.id = a.entity_id
LEFT JOIN employees e ON e.id = ar.employee_id
WHERE a.company_id = '$CID'
  AND a.entity_type LIKE 'attendance%'
  AND (a.created_at AT TIME ZONE '$TZN')::date = '$DAY'
ORDER BY a.created_at" | sed 's/^/audit|/'

echo "personal_qr|emp_code|action|created|expires|used"
q "SELECT e.employee_number, t.action,
  to_char(t.created_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS.MS'),
  to_char(t.expires_at AT TIME ZONE '$TZN', 'HH24:MI:SS'), t.used::text
FROM attendance_personal_qr_tokens t JOIN employees e ON e.id = t.employee_id
WHERE t.company_id = '$CID' AND (t.created_at AT TIME ZONE '$TZN')::date = '$DAY'
ORDER BY t.created_at" | sed 's/^/personal_qr|/'

echo "job_runs|job|target_date|started|affected|succeeded"
q "SELECT r.job, COALESCE(r.target_date::text, '-'), to_char(r.started_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS'), r.affected, r.succeeded::text
FROM attendance_job_runs r
WHERE r.company_id = '$CID' AND (r.started_at AT TIME ZONE '$TZN')::date = '$DAY'
ORDER BY r.started_at" | sed 's/^/job_runs|/'

echo "auto_closed_all|emp_code|check_in|check_out|auto_closed_at"
q "SELECT e.employee_number, to_char(ar.check_in_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS'),
  COALESCE(to_char(ar.check_out_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS'), '-'),
  to_char(ar.auto_closed_at AT TIME ZONE '$TZN', 'YYYY-MM-DD HH24:MI:SS')
FROM attendance_records ar JOIN employees e ON e.id = ar.employee_id
WHERE ar.company_id = '$CID' AND ar.auto_closed_at IS NOT NULL
ORDER BY ar.auto_closed_at" | sed 's/^/auto_closed_all|/'
echo "# done"
