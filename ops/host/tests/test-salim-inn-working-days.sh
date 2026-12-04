#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=../bin/salim-inn-working-days.sh
source "$here/bin/salim-inn-working-days.sh"

[[ "$(pattern_label '')" == default_mon_fri ]]
[[ "$(pattern_label 0111110)" == weekdays_mon_fri ]]
[[ "$(pattern_label 1111111)" == all_seven ]]
[[ "$(pattern_label 0111111)" == custom:0111111 ]]

[[ "$(pattern_from_rows '')" == "" ]]
[[ "$(pattern_from_rows $'0|f\n1|t\n2|t\n3|t\n4|t\n5|t\n6|f')" == 0111110 ]]
[[ "$(pattern_from_rows $'0|t\n1|t\n2|t\n3|t\n4|t\n5|t\n6|t')" == 1111111 ]]

src=$(cat "$here/bin/salim-inn-working-days.sh")
grep -Fq "lower(btrim(c.name)) = 'salim inn'" <<<"$src"
grep -Fq 'AND c.is_active = TRUE' <<<"$src"
# Apply is scoped to the resolved uuid; it must not mention Ekoway or rewrite records.
apply=$(awk '/ACTION" == apply/,/applied=1/' <<<"$src")
grep -Fq 'INSERT INTO working_day_config' <<<"$apply"
grep -Fq 'generate_series(0, 6)' <<<"$apply"
grep -Fq 'is_working_day = TRUE' <<<"$apply"
! grep -qi ekoway <<<"$apply"
! grep -Eiq 'update[[:space:]]+attendance_records|delete[[:space:]]+from[[:space:]]+attendance_records|update[[:space:]]+employees|unpaid_leave_divisor' <<<"$apply"

# Default action is read-only.
grep -Fq 'ACTION=${1:-status}' <<<"$src"

echo 'salim-inn-working-days tests passed'
