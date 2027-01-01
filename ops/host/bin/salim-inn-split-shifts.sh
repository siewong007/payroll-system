#!/usr/bin/env bash
# Enable split shifts for Salim Inn only, saving as the admin attendance
# security settings UI does (attendance_device_service::update_security_settings).
#
# Run by .github/workflows/host-ops.yml:
#   salim-inn-split-shifts-status  — read-only settings and related rules
#   salim-inn-split-shifts-apply   — commit a backup, then enable and audit
#
# Public Actions output contains settings and counts only.
set -Eeuo pipefail
umask 077

ACTION="${1:-status}"
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

case "$ACTION" in
  status|apply) ;;
  *) die "unknown action (use status or apply)" ;;
esac

[[ $EUID -eq 0 ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

tmpd=$(mktemp -d)
trap 'rm -rf -- "$tmpd"' EXIT
backup=""

payroll_psql() {
  {
    printf '\\set VERBOSITY verbose\n'
    cat
  } >"$tmpd/raw.sql"
  if [[ -n "$backup" ]]; then
    sed "s/__BACKUP__/$backup/g" "$tmpd/raw.sql" >"$tmpd/input.sql"
  else
    cp "$tmpd/raw.sql" "$tmpd/input.sql"
  fi
  local rc=0
  docker exec -i payroll-db sh -c \
    'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1' \
    <"$tmpd/input.sql" 2>"$tmpd/error" || rc=$?
  grep -oE 'backup[|]ops_backup[.][a-z0-9_]+[|]rows=[0-9]+[|]allow_split_shifts=[a-z]+' "$tmpd/error" || true
  if (( rc != 0 )); then
    # Do not expose database details, which can contain row data.
    grep -oE 'ERROR: +[A-Z0-9]{5}(: split-shifts: [a-z0-9 ]+)?' "$tmpd/error" >&2 || true
    return "$rc"
  fi
}

status_report() {
payroll_psql <<'SQL'
BEGIN TRANSACTION READ ONLY;
SET LOCAL statement_timeout = '30s';
DO $check$
DECLARE n integer;
BEGIN
  SELECT count(*) INTO n FROM companies
   WHERE lower(btrim(name)) = 'salim inn' AND is_active = TRUE;
  IF n <> 1 THEN
    RAISE EXCEPTION 'split-shifts: expected exactly one active salim inn';
  END IF;
END
$check$;

WITH co AS (
  SELECT c.* FROM companies c
   WHERE lower(btrim(c.name)) = 'salim inn' AND c.is_active = TRUE
)
SELECT 'company|Salim Inn|allow_split_shifts=' || c.allow_split_shifts::text
       || '|device_mode=' || c.attendance_device_mode
       || '|device_auto_approve_first=' || c.attendance_device_auto_approve_first::text
       || '|photo_mode=' || c.attendance_photo_mode
       || '|photo_retention_days=' || c.attendance_photo_retention_days::text
  FROM co c;

SELECT 'company_access|Salim Inn|method_override=' || COALESCE(
         (SELECT c.attendance_method FROM companies c WHERE lower(btrim(c.name))='salim inn' AND c.is_active),
         'none')
       || '|platform_method=' || COALESCE((SELECT value FROM platform_settings WHERE key='attendance_method'), 'qr_code')
       || '|geofence=' || c.geofence_mode
       || '|network=' || c.attendance_network_mode
       || '|timezone=' || COALESCE(c.timezone, 'none')
  FROM companies c
 WHERE lower(btrim(c.name)) = 'salim inn' AND c.is_active = TRUE;

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'schedule|default=' || ws.is_default::text
       || '|' || to_char(ws.start_time,'HH24:MI') || '-' || to_char(ws.end_time,'HH24:MI')
       || '|grace=' || COALESCE(ws.grace_minutes::text,'none')
       || '|half_day_hours=' || COALESCE(ws.half_day_hours::text,'none')
       || '|unpaid_break_minutes=' || COALESCE(ws.unpaid_break_minutes::text,'none')
  FROM company_work_schedules ws JOIN co ON co.id=ws.company_id
 ORDER BY ws.is_default DESC, ws.start_time;

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'shift_templates|open=' || COALESCE(st.is_open::text,'none')
       || '|' || COALESCE(to_char(st.start_time,'HH24:MI'),'none') || '-' || COALESCE(to_char(st.end_time,'HH24:MI'),'none')
       || '|unpaid_break_minutes=' || COALESCE(st.unpaid_break_minutes::text,'company_default')
       || '|templates=' || count(*)::text
  FROM shift_templates st JOIN co ON co.id=st.company_id
 GROUP BY st.is_open, st.start_time, st.end_time, st.unpaid_break_minutes
 ORDER BY st.start_time;

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'dated_shifts_next_7_days|open=' || COALESCE(d.is_open::text,'none')
       || '|' || COALESCE(to_char(d.start_time,'HH24:MI'),'none') || '-' || COALESCE(to_char(d.end_time,'HH24:MI'),'none')
       || '|unpaid_break_minutes=' || COALESCE(st.unpaid_break_minutes::text,'company_default')
       || '|rows=' || count(*)::text
  FROM employee_dated_shifts d JOIN co ON co.id=d.company_id
  LEFT JOIN shift_templates st ON st.id=d.shift_template_id
 WHERE d.is_active
   AND d.work_date BETWEEN (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date
                       AND (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date + 6
 GROUP BY d.is_open, d.start_time, d.end_time, st.unpaid_break_minutes
 ORDER BY d.start_time;

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'kiosks|active=' || count(*) FILTER (WHERE k.revoked_at IS NULL)::text
       || '|active_with_pin=' || count(*) FILTER (WHERE k.revoked_at IS NULL AND k.pin_hash IS NOT NULL)::text
       || '|revoked=' || count(*) FILTER (WHERE k.revoked_at IS NOT NULL)::text
  FROM attendance_kiosk_credentials k JOIN co ON co.id=k.company_id;

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'devices|status=' || d.status || '|count=' || count(*)::text
  FROM employee_attendance_devices d JOIN co ON co.id=d.company_id
 GROUP BY d.status ORDER BY d.status;

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'recent_records_30d|logged_in_session_breaks=' ||
         (SELECT count(*) FROM attendance_breaks b JOIN co ON co.id=b.company_id
           WHERE b.started_at >= now() - interval '30 days')::text
       || '|auto_closed=' || count(*) FILTER (WHERE ar.auto_closed_at IS NOT NULL)::text
       || '|open=' || count(*) FILTER (WHERE ar.check_out_at IS NULL AND ar.status <> 'absent')::text
       || '|half_day=' || count(*) FILTER (WHERE ar.status='half_day')::text
  FROM attendance_records ar JOIN co ON co.id=ar.company_id
 WHERE ar.check_in_at >= now() - interval '30 days';

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'other_companies|active=' || count(*) FILTER (WHERE c.is_active)::text
       || '|split_shifts_enabled=' || count(*) FILTER (WHERE c.allow_split_shifts)::text
  FROM companies c WHERE c.id NOT IN (SELECT id FROM co);

WITH co AS (SELECT id FROM companies WHERE lower(btrim(name))='salim inn' AND is_active)
SELECT 'audit|host_ops_entries=' || count(*)::text
       || '|enabled_false_to_true=' || count(*) FILTER (
            WHERE a.old_values->>'allow_split_shifts'='false'
              AND a.new_values->>'allow_split_shifts'='true')::text
  FROM audit_logs a JOIN co ON co.id=a.company_id
 WHERE a.entity_type='attendance_security_settings'
   AND a.action='update'
   AND a.user_agent='host-ops salim-inn-split-shifts-apply';

DO $b$
DECLARE t record; n bigint; prior text;
BEGIN
  FOR t IN
    SELECT c.relname
      FROM pg_class c JOIN pg_namespace s ON s.oid=c.relnamespace
     WHERE s.nspname='ops_backup' AND c.relkind='r'
       AND c.relname LIKE 'salim_split_shifts_%'
     ORDER BY c.relname
  LOOP
    EXECUTE format(
      'SELECT count(*), max(company_row->>''allow_split_shifts'') FROM ops_backup.%I b
         WHERE b.id IN (SELECT id FROM companies WHERE lower(btrim(name))=''salim inn'' AND is_active)',
      t.relname) INTO n, prior;
    RAISE NOTICE 'backup|ops_backup.%|rows=%|allow_split_shifts=%', t.relname, n, COALESCE(prior,'unknown');
  END LOOP;
END
$b$;
COMMIT;
SQL
}

if [[ "$ACTION" == "apply" ]]; then
  state=$(payroll_psql <<'SQL'
BEGIN TRANSACTION READ ONLY;
SELECT count(*)::text || '|' || COALESCE(bool_or(allow_split_shifts)::text,'none')
  FROM companies
 WHERE lower(btrim(name))='salim inn' AND is_active=TRUE;
COMMIT;
SQL
)
  [[ "$state" == "1|true" || "$state" == "1|false" ]] || die "expected exactly one active company named Salim Inn"
  if [[ "$state" == "1|true" ]]; then
    echo "applied|false|already enabled; nothing changed"
  else
    suffix="$(date -u +%Y%m%dt%H%M%Sz)_$(od -An -N3 -tx1 /dev/urandom | tr -d ' \n')"
    [[ "$suffix" =~ ^[0-9]{8}t[0-9]{6}z_[a-f0-9]+$ ]] || die "invalid backup suffix"
    backup="ops_backup.salim_split_shifts_$suffix"

    # Commit the backup before changing any setting.
    payroll_psql <<'SQL'
BEGIN;
SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '30s';
DO $g$
BEGIN
  PERFORM pg_advisory_xact_lock(1067, 2027);
  PERFORM 1 FROM companies
   WHERE lower(btrim(name))='salim inn' AND is_active=TRUE
   FOR UPDATE;
  IF (SELECT count(*) FROM companies
       WHERE lower(btrim(name))='salim inn' AND is_active=TRUE) <> 1 THEN
    RAISE EXCEPTION 'split-shifts: expected exactly one active salim inn';
  END IF;
END
$g$;
CREATE SCHEMA IF NOT EXISTS ops_backup;
CREATE TABLE __BACKUP__ AS
SELECT c.id, to_jsonb(c) AS company_row, now() AS backed_up_at
  FROM companies c
 WHERE lower(btrim(c.name))='salim inn' AND c.is_active=TRUE;
REVOKE ALL ON __BACKUP__ FROM PUBLIC;
DO $g$
BEGIN
  IF (SELECT count(*) FROM __BACKUP__) <> 1 THEN
    RAISE EXCEPTION 'split-shifts: backup row count mismatch';
  END IF;
  IF (SELECT company_row->>'allow_split_shifts' FROM __BACKUP__) <> 'false' THEN
    RAISE EXCEPTION 'split-shifts: setting already changed';
  END IF;
END
$g$;
COMMIT;
SELECT 'backup_created|__BACKUP__|rows=' || count(*)::text FROM __BACKUP__;
SQL

    payroll_psql <<'SQL'
BEGIN;
SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '30s';
DO $g$
DECLARE
  cid uuid;
  oldc companies%ROWTYPE;
  newc companies%ROWTYPE;
  saved jsonb;
  v_device text;
  v_photo text;
  old_json jsonb;
  new_json jsonb;
  n integer;
BEGIN
  PERFORM pg_advisory_xact_lock(1067, 2027);
  PERFORM 1 FROM companies
   WHERE lower(btrim(name))='salim inn' AND is_active=TRUE
   FOR UPDATE;
  SELECT count(*) INTO n FROM companies
   WHERE lower(btrim(name))='salim inn' AND is_active=TRUE;
  IF n <> 1 THEN
    RAISE EXCEPTION 'split-shifts: expected exactly one active salim inn';
  END IF;
  SELECT c.* INTO oldc FROM companies c
   WHERE lower(btrim(c.name))='salim inn' AND c.is_active=TRUE;
  cid := oldc.id;

  SELECT count(*) INTO n FROM __BACKUP__ WHERE id=cid;
  IF n <> 1 OR (SELECT count(*) FROM __BACKUP__) <> 1 THEN
    RAISE EXCEPTION 'split-shifts: backup missing';
  END IF;
  SELECT b.company_row INTO saved FROM __BACKUP__ b WHERE b.id=cid;
  IF saved IS DISTINCT FROM to_jsonb(oldc) THEN
    RAISE EXCEPTION 'split-shifts: company changed since backup';
  END IF;

  v_device := regexp_replace(oldc.attendance_device_mode, '^[[:space:]]+|[[:space:]]+$', '', 'g');
  IF v_device NOT IN ('none','warn','enforce') THEN
    RAISE EXCEPTION 'split-shifts: invalid device mode';
  END IF;
  v_photo := regexp_replace(oldc.attendance_photo_mode, '^[[:space:]]+|[[:space:]]+$', '', 'g');
  IF v_photo NOT IN ('none','optional','required') THEN
    RAISE EXCEPTION 'split-shifts: invalid photo mode';
  END IF;
  IF oldc.attendance_photo_retention_days NOT BETWEEN 7 AND 90 THEN
    RAISE EXCEPTION 'split-shifts: invalid photo retention days';
  END IF;

  UPDATE companies
     SET attendance_device_mode = v_device,
         attendance_device_auto_approve_first = oldc.attendance_device_auto_approve_first,
         attendance_photo_mode = v_photo,
         attendance_photo_retention_days = oldc.attendance_photo_retention_days,
         allow_split_shifts = TRUE,
         updated_at = NOW()
   WHERE id = cid
  RETURNING * INTO newc;

  old_json := jsonb_build_object(
    'device_mode', oldc.attendance_device_mode,
    'device_auto_approve_first', oldc.attendance_device_auto_approve_first,
    'photo_mode', oldc.attendance_photo_mode,
    'photo_retention_days', oldc.attendance_photo_retention_days,
    'allow_split_shifts', oldc.allow_split_shifts);
  new_json := jsonb_build_object(
    'device_mode', newc.attendance_device_mode,
    'device_auto_approve_first', newc.attendance_device_auto_approve_first,
    'photo_mode', newc.attendance_photo_mode,
    'photo_retention_days', newc.attendance_photo_retention_days,
    'allow_split_shifts', newc.allow_split_shifts);

  INSERT INTO audit_logs
    (company_id, user_id, action, entity_type, entity_id, old_values, new_values, description, ip_address, user_agent)
  VALUES
    (cid, NULL, 'update', 'attendance_security_settings', cid, old_json, new_json,
     'Attendance anti-buddy-punching settings updated', NULL, 'host-ops salim-inn-split-shifts-apply');

  IF newc.allow_split_shifts IS DISTINCT FROM TRUE
     OR (to_jsonb(newc) - ARRAY['attendance_device_mode','attendance_photo_mode','allow_split_shifts','updated_at'])
        IS DISTINCT FROM
        (saved - ARRAY['attendance_device_mode','attendance_photo_mode','allow_split_shifts','updated_at']) THEN
    RAISE EXCEPTION 'split-shifts: unexpected settings change';
  END IF;
END
$g$;
COMMIT;
SELECT 'applied|true';
SELECT 'allow_split_shifts|before=false|after=true';
SQL
  fi
fi

echo "action|$ACTION"
status_report
