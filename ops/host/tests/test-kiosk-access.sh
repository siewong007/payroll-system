#!/usr/bin/env bash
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
    grep -Fq 'count(*)' <<< "$query"
    if grep -Ei 'full_name|\.email|\.name|\.label|user_companies|employee_id' <<< "$query"; then
      exit 1
    fi
    echo 'fictional-company-diagnostic' >&2
    printf '%s\n' "$FIXTURE"
    exit "${FIXTURE_EXIT:-0}"
    ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$tmp/docker"
export PATH="$tmp:$PATH" KIOSK_ALLOW_NONROOT=1
FIXTURE='4|3|1|1|6|5' bash "$here/bin/kiosk-access.sh" > "$tmp/actual" 2>&1
printf '%s\n' privileged_accounts=4 active_privileged_accounts=3 super_admin_accounts=1 active_super_admin_accounts=1 kiosk_credentials=6 active_kiosk_credentials=5 > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/actual"

if FIXTURE='4|3|1|1|6|5' FIXTURE_EXIT=1 bash "$here/bin/kiosk-access.sh" > "$tmp/actual" 2>&1; then
  exit 1
fi
printf '%s\n' 'ERROR: kiosk inventory counts unavailable' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/actual"

if FIXTURE=$'4|3|1|1|6|5\nfictional-company | fictional-account | fictional-kiosk' bash "$here/bin/kiosk-access.sh" > "$tmp/actual" 2>&1; then
  exit 1
fi
printf '%s\n' 'ERROR: unexpected kiosk inventory response' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/actual"
echo 'kiosk-access tests passed'
