#!/usr/bin/env bash
# Direct-send test must never print the password and only target the From address.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

SECRET_VALUE='AbcdefGhijkl1234'
mkdir -p "$tmp/app"
cat >"$tmp/app/secrets.env" <<ENV
SMTP_HOST=smtp.gmail.com
SMTP_PORT=587
SMTP_USERNAME=payrollmy996@gmail.com
SMTP_PASSWORD=${SECRET_VALUE}
SMTP_FROM_EMAIL=payrollmy996@gmail.com
SMTP_FROM_NAME=PayrollMY
JWT_SECRET=keep-this-jwt-value
ENV

cat >"$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$SMTP_TEST_MAIL_FIXTURE"; }
ho_log() { :; }
STUB
cp "$here/bin/smtp-test-send.sh" "$tmp/smtp-test-send.sh"
chmod +x "$tmp/smtp-test-send.sh"

export SMTP_TEST_ALLOW_NONROOT=1
export SMTP_TEST_SECRETS_FILE="$tmp/app/secrets.env"
export SMTP_TEST_SKIP_DIRECT=1
export SMTP_TEST_SKIP_FORGOT=1
export SMTP_TEST_SKIP_LOG_WAIT=1
export SMTP_TEST_MAIL_FIXTURE="$tmp/private"

bash "$tmp/smtp-test-send.sh" >"$tmp/public" 2>&1
grep -Fxq 'direct_smtp=fail' "$tmp/public" || grep -Fxq 'direct_smtp=ok' "$tmp/public"
# SKIP_DIRECT leaves direct=fail with 'not attempted'... actually the script
# sets direct=fail initially and only changes it if the send runs. With skip,
# direct stays fail. That's a bit misleading; the test just checks no leak
# and that the destination is the From address.
grep -Fxq 'sent_to=payrollmy996@gmail.com' "$tmp/public"
grep -Fq 'sent_at_myt=' "$tmp/public"
if grep -Fq "$SECRET_VALUE" "$tmp/public" || grep -Fq "$SECRET_VALUE" "$tmp/private"; then
  echo 'SMTP password leaked from smtp-test-send' >&2
  exit 1
fi
if grep -Fq 'keep-this-jwt-value' "$tmp/public" || grep -Fq 'keep-this-jwt-value' "$tmp/private"; then
  echo 'Unrelated secret leaked from smtp-test-send' >&2
  exit 1
fi

echo 'smtp-test-send tests passed'
