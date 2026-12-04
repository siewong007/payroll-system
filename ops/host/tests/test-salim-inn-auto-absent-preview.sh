#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=../bin/salim-inn-auto-absent-preview.sh
source "$here/bin/salim-inn-auto-absent-preview.sh"

sql=$(weekend_dates_sql)
grep -Fq "Asia/Kuala_Lumpur" <<<"$sql"
grep -Fq 'local_today' <<<"$sql"

src=$(cat "$here/bin/salim-inn-auto-absent-preview.sh")
grep -Fq "lower(btrim(c.name)) = 'salim inn'" <<<"$src"
grep -Fq 'AND c.is_active = TRUE' <<<"$src"
grep -Fq 'bool_and(is_working_day)' <<<"$src"
grep -Fq 'THEN FALSE' <<<"$src"
grep -Fq 'SELECT count(*)::text' <<<"$src"
! grep -Eiq 'insert[[:space:]]+into[[:space:]]+attendance_records|delete[[:space:]]+from[[:space:]]+attendance_records|update[[:space:]]+attendance_records|update[[:space:]]+employees|unpaid_leave_divisor' <<<"$src"
! grep -qi ekoway <<<"$src"

echo 'salim-inn-auto-absent-preview tests passed'
