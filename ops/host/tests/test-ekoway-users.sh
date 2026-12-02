#!/usr/bin/env bash
# Public output must stay numeric totals; account details stay in the mail.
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
    if grep -Ei 'bank_account|ic_number|basic_salary|password_hash|passport_number|photo_url|token_hash|secret_hash|account_number|secret_encrypted' <<< "$query"; then
      exit 1
    fi
    if grep -Eq 'SELECT[[:space:]]+.*\be\.email\b' <<< "$query"; then
      exit 1
    fi
    echo 'fictional-person-ekoway' >&2
    if grep -q 'ekoway_users_counts' <<< "$query"; then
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
ho_mail_rich() { cp -- "$7" "$EKOWAY_USERS_MAIL_FIXTURE"; }
ho_log() { :; }
STUB

cp "$here/bin/ekoway-users.sh" "$tmp/ekoway-users.sh"
chmod +x "$tmp/ekoway-users.sh"
export PATH="$tmp:$PATH" EKOWAY_USERS_ALLOW_NONROOT=1
export EKOWAY_USERS_MAIL_FIXTURE="$tmp/private"

COUNTS_FIXTURE='8|6|0|1|2|1|4' REPORT_FIXTURE='reset_candidate | staff.one@example.test | employee | fictional-person-ekoway | EMP001 | fictional-person-ekoway | never | yes | no | Ekoway Hardware' \
  bash "$tmp/ekoway-users.sh" > "$tmp/public" 2>&1
printf '%s\n' ekoway_members=8 ekoway_only=6 excluded_super_admin=0 excluded_admin=1 excluded_also_other_company=2 needs_confirmation=1 reset_candidates=4 report_mailed=yes > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"
grep -Fq 'fictional-person-ekoway' "$tmp/private"
grep -Fq 'staff.one@example.test' "$tmp/private"
if grep -Fq 'fictional-person-ekoway' "$tmp/public"; then
  echo 'Account detail escaped to public output' >&2
  exit 1
fi
if grep -Fq 'staff.one@example.test' "$tmp/public"; then
  echo 'Login name escaped to public output' >&2
  exit 1
fi

if COUNTS_FIXTURE='8|6|0|1|2|1|4' FIXTURE_EXIT=1 bash "$tmp/ekoway-users.sh" > "$tmp/public" 2>&1; then
  exit 1
fi
printf '%s\n' 'ERROR: ekoway user counts unavailable' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"

if COUNTS_FIXTURE=$'8|6|0|1|2|1|4\nfictional-person-ekoway | staff.one@example.test' bash "$tmp/ekoway-users.sh" > "$tmp/public" 2>&1; then
  exit 1
fi
printf '%s\n' 'ERROR: unexpected ekoway user response' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"
if grep -Fq 'fictional-person-ekoway' "$tmp/public"; then
  echo 'Malformed counts leaked to public output' >&2
  exit 1
fi
if grep -Fq 'staff.one@example.test' "$tmp/public"; then
  echo 'Malformed counts leaked a login name to public output' >&2
  exit 1
fi

echo 'ekoway-users tests passed'
