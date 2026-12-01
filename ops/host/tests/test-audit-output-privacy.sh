#!/usr/bin/env bash
# Exercise the production output boundary with synthetic details only.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
# Keep the real setup and finalization, replacing all host probes with fixtures.
# Retain the old stdout-copy block, if present, so this fails against the
# previously shipped script as well as against a future reintroduction.
awk '
  /^# ---+ resources$/ {
    print "sec \"Payroll attendance QR\"";
    print "echo \"fictional-kiosk-qa\" >> \"$out\"";
    print "sec \"Payroll workplaces\"";
    print "echo \"fictional-company-qa | 3.123456,101.654321\" >> \"$out\"";
    print "sec \"Payroll QR failure forensics\"";
    print "echo \"fictional-person-qa | attendance_action\" >> \"$out\"";
    print "echo \"fictional-stderr-qa\" >&2";
    skip=1
  }
  /^# Echo the redacted QR and workplace sections/ { skip=0 }
  /^# ---+ misc$/ { skip=1 }
  /^lines=\$\(wc -l/ { skip=0 }
  !skip { print }
' "$here/bin/audit.sh" > "$tmp/audit.sh"
cat > "$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$AUDIT_MAIL_FIXTURE"; }
STUB
export AUDIT_MAIL_FIXTURE="$tmp/private"
bash "$tmp/audit.sh" > "$tmp/public" 2>&1
for detail in fictional-kiosk-qa fictional-company-qa '3.123456,101.654321' fictional-person-qa fictional-stderr-qa; do
  grep -Fq -- "$detail" "$tmp/private"
  if grep -Fq -- "$detail" "$tmp/public"; then
    echo 'Audit detail escaped to public output' >&2
    exit 1
  fi
done
grep -Fxq 'section: Payroll attendance QR' "$tmp/public"
grep -Fxq 'section: Payroll workplaces' "$tmp/public"
grep -Eq '^Audit finished: [0-9]+ lines in the private report; no report details printed\.$' "$tmp/public"
echo 'audit output privacy tests passed'
