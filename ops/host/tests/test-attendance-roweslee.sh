#!/usr/bin/env bash
# Public output must stay numeric totals; employee details stay in the mail.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

cat > "$tmp/docker" <<'STUB'
#!/usr/bin/env bash
set -eu
case "$1" in
  ps) echo payroll-db ;;
  exec)
    query=${!#}
    if grep -Ei 'bank_account|ic_number|basic_salary|password_hash|passport_number|photo_url|token_hash|secret_hash|account_number' <<< "$query"; then
      exit 1
    fi
    if grep -Eq 'SELECT[[:space:]]+.*\b(e|u)\.email\b' <<< "$query"; then
      exit 1
    fi
    echo 'fictional-person-roweslee' >&2
    if grep -q 'attendance_late_counts' <<< "$query"; then
      printf '%s\n' "$COUNTS_FIXTURE"
    else
      printf '%s\n' "$REPORT_FIXTURE"
    fi
    exit "${FIXTURE_EXIT:-0}"
    ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$tmp/docker"

cat > "$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$ATTENDANCE_LATE_MAIL_FIXTURE"; }
ho_log() { :; }
STUB

# The script sources lib.sh from its own directory, so run a copy beside the stub.
cp "$here/bin/attendance-roweslee.sh" "$tmp/attendance-roweslee.sh"
chmod +x "$tmp/attendance-roweslee.sh"
export PATH="$tmp:$PATH" ATTENDANCE_LATE_ALLOW_NONROOT=1
export ATTENDANCE_LATE_MAIL_FIXTURE="$tmp/private"

COUNTS_FIXTURE='1|0|5|2|0' REPORT_FIXTURE='fictional-company | EMP001 | fictional-person-roweslee | active' \
  bash "$tmp/attendance-roweslee.sh" > "$tmp/public" 2>&1
printf '%s\n' employee_matches=1 employee_day_schedules=0 checkins_14d=5 late_checkins_14d=2 status_mismatch_14d=0 report_mailed=yes > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"
grep -Fq 'fictional-person-roweslee' "$tmp/private"
grep -Fq 'EMP001' "$tmp/private"
if grep -Fq 'fictional-person-roweslee' "$tmp/public"; then
  echo 'Employee detail escaped to public output' >&2
  exit 1
fi
if grep -Fq 'EMP001' "$tmp/public"; then
  echo 'Employee number escaped to public output' >&2
  exit 1
fi

if COUNTS_FIXTURE='1|0|5|2|0' FIXTURE_EXIT=1 bash "$tmp/attendance-roweslee.sh" > "$tmp/public" 2>&1; then
  exit 1
fi
printf '%s\n' 'ERROR: attendance late counts unavailable' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"

if COUNTS_FIXTURE=$'1|0|5|2|0\nfictional-person-roweslee | late' bash "$tmp/attendance-roweslee.sh" > "$tmp/public" 2>&1; then
  exit 1
fi
printf '%s\n' 'ERROR: unexpected attendance late response' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"
if grep -Fq 'fictional-person-roweslee' "$tmp/public"; then
  echo 'Malformed counts leaked to public output' >&2
  exit 1
fi

echo 'attendance-roweslee tests passed'
