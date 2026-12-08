#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=../bin/attendance-fixes.sh
source "$here/bin/attendance-fixes.sh"

ph=$(af_ph_cte)
# Placeholders are only the job's own rows: no creator, fixed note, no punch.
grep -Fq "ar.created_by IS NULL" <<<"$ph"
grep -Fq "ar.notes = 'Auto-marked absent (no check-in recorded)'" <<<"$ph"
grep -Fq "ar.check_out_at = ar.check_in_at" <<<"$ph"
grep -Fq "ar.status = 'absent'" <<<"$ph"
# Kept: processed payroll periods and staged deductions.
grep -Fq "'processing','processed','pending_approval','approved','paid'" <<<"$ph"
grep -Fq "item_type = 'attendance_unpaid_absence'" <<<"$ph"
grep -Fq "lower(btrim(c.name)) = 'salim inn'" <<<"$(af_co_cte)"

af_sql_is_read_only "WITH $(af_co_cte), ${ph} SELECT count(*) FROM ph"
! af_sql_is_read_only "DELETE FROM attendance_records"
! af_sql_is_read_only "SELECT 1; DELETE FROM attendance_records"

[[ "$(af_backup_table 20261209T030000Z)" == ops_backup.attendance_placeholders_20261209t030000 ]]
! af_backup_table "x; DROP TABLE y" >/dev/null
! af_backup_table "" >/dev/null

apply=$(af_apply_sql ops_backup.attendance_placeholders_20261209t030000)
grep -Fq "BEGIN;" <<<"$apply"
grep -Fq "COMMIT;" <<<"$apply"
grep -Fq "CREATE TABLE ops_backup.attendance_placeholders_20261209t030000 AS" <<<"$apply"
grep -Fq "NOT b.backup_locked" <<<"$apply"
grep -Fq "NOT b.backup_staged" <<<"$apply"
grep -Fq "RAISE EXCEPTION" <<<"$apply"
# The backup is created before the delete.
(( $(grep -n 'CREATE TABLE ops_backup' <<<"$apply" | cut -d: -f1) < $(grep -n 'DELETE FROM attendance_records' <<<"$apply" | cut -d: -f1) ))
# Only one DELETE, scoped to the backup table.
[[ $(grep -c 'DELETE FROM' <<<"$apply") == 1 ]]

src=$(cat "$here/bin/attendance-fixes.sh")
# Never select personal identifiers or secrets.
! grep -Eiq 'full_name|ic_number|bank_account|password|token_hash|email|ip_address' <<<"$src"

echo 'attendance-fixes tests passed'

# Next-run preview is a pure SELECT mirroring the job's enrolment gate and payroll lock.
nr=$(af_next_absence_sql)
af_sql_is_read_only "$nr"
grep -Fq "public.attendance_enrolled(e.id)" <<<"$nr"
grep -Fq "attendance_period_locked" <<<"$nr"
