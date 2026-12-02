#!/usr/bin/env bash
# SMTP status must never print password values, in public output or mail.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

SECRET_VALUE='s3cret-PASS-word-99AB'

cat > "$tmp/docker" <<'STUB'
#!/usr/bin/env bash
set -eu
case "$1" in
  ps)
    echo payroll-db
    echo payroll-backend
    ;;
  inspect)
    cat "$SMTP_CTR_ENV_FIXTURE"
    ;;
  logs)
    cat "$SMTP_LOG_FIXTURE"
    ;;
  exec)
    query=${!#}
    if grep -Ei 'bank_account|ic_number|basic_salary|password_hash|passport_number|photo_url|token_hash|secret_hash|account_number|secret_encrypted|reset_token_hash|recipient_email|body_html' <<< "$query"; then
      exit 1
    fi
    printf '%s\n' "$SMTP_SQL_FIXTURE"
    exit 0
    ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$tmp/docker"

cat > "$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$SMTP_STATUS_MAIL_FIXTURE"; }
ho_log() { :; }
STUB

cp "$here/bin/smtp-status.sh" "$tmp/smtp-status.sh"
chmod +x "$tmp/smtp-status.sh"

export PATH="$tmp:$PATH" SMTP_STATUS_ALLOW_NONROOT=1
export SMTP_STATUS_MAIL_FIXTURE="$tmp/private"
export SMTP_STATUS_SECRETS_FILE="$tmp/secrets.env"
export SMTP_CTR_ENV_FIXTURE="$tmp/ctr.env"
export SMTP_LOG_FIXTURE="$tmp/blog"
export SMTP_SQL_FIXTURE='3|1|1|1|4|1|2|7|5|5|0|3'

# --- configured: password in both file and container must never leak ---
cat > "$SMTP_STATUS_SECRETS_FILE" <<ENV
# comment should be ignored
export SMTP_HOST='smtp.gmail.com'
SMTP_PORT="587"
SMTP_USERNAME="sender@example.test"
SMTP_PASSWORD=${SECRET_VALUE}
SMTP_FROM_EMAIL="sender@example.test"
SMTP_FROM_NAME="PayrollMY"
ENV
cat > "$SMTP_CTR_ENV_FIXTURE" <<ENV
PATH=/usr/bin
SMTP_HOST=smtp.gmail.com
SMTP_PORT=587
SMTP_USERNAME=sender@example.test
SMTP_PASSWORD=${SECRET_VALUE}
SMTP_FROM_EMAIL=sender@example.test
SMTP_FROM_NAME=PayrollMY
JWT_SECRET=should-not-appear-either
ENV
cat > "$SMTP_LOG_FIXTURE" <<'LOG'
{"level":"WARN","fields":{"message":"SMTP not configured, skipping system email to u***@example.test"}}
{"level":"INFO","fields":{"message":"System email sent to u***@example.test"}}
{"level":"WARN","fields":{"message":"System email attempt failed"}}
{"level":"ERROR","fields":{"message":"Exhausted retries sending system email"}}
INFO http_request{method=POST uri=/api/auth/forgot-password}: request completed status=200 OK
WARN SMTP not configured, email logged but not sent: 00000000-0000-0000-0000-000000000000
LOG

bash "$tmp/smtp-status.sh" > "$tmp/public" 2>&1
grep -Fxq 'secrets_file=found' "$tmp/public"
grep -Fxq 'container=found' "$tmp/public"
grep -Fxq 'smtp_enabled=yes' "$tmp/public"
grep -Fxq 'container_matches_file=yes' "$tmp/public"
grep -Fxq 'smtp_host=smtp.gmail.com' "$tmp/public"
grep -Fxq 'smtp_port=587' "$tmp/public"
grep -Fxq 'smtp_from_email=sender@example.test' "$tmp/public"
grep -Fxq 'smtp_from_name=PayrollMY' "$tmp/public"
grep -Fxq 'smtp_username=sender@example.test' "$tmp/public"
grep -Fxq 'smtp_username_set=set' "$tmp/public"
grep -Fxq 'smtp_password=set' "$tmp/public"
grep -Fxq 'smtp_not_configured_skips=1' "$tmp/public"
grep -Fxq 'system_emails_sent=1' "$tmp/public"
grep -Fxq 'system_email_failures=1' "$tmp/public"
grep -Fxq 'system_email_exhausted=1' "$tmp/public"
grep -Fxq 'letters_logged_not_sent=1' "$tmp/public"
grep -Fxq 'forgot_password_http_lines=1' "$tmp/public"
grep -Fxq 'reset_requests_14d=3' "$tmp/public"
grep -Fxq 'email_logs_smtp_not_configured_14d=5' "$tmp/public"
grep -Fq 'sender@example.test' "$tmp/private"
if grep -Fq "$SECRET_VALUE" "$tmp/public" || grep -Fq "$SECRET_VALUE" "$tmp/private"; then
  echo 'SMTP password leaked' >&2
  exit 1
fi
if grep -Fq 'should-not-appear-either' "$tmp/public" || grep -Fq 'should-not-appear-either' "$tmp/private"; then
  echo 'Unrelated secret leaked' >&2
  exit 1
fi

# --- unset: empty optional SMTP vars ---
: > "$SMTP_STATUS_SECRETS_FILE"
cat > "$SMTP_CTR_ENV_FIXTURE" <<'ENV'
JWT_SECRET=should-not-appear-either
SMTP_HOST=
SMTP_PORT=
SMTP_USERNAME=
SMTP_PASSWORD=
SMTP_FROM_EMAIL=
SMTP_FROM_NAME=
ENV
: > "$SMTP_LOG_FIXTURE"
SMTP_SQL_FIXTURE='0|0|0|0|0|0|0|0|0|0|0|0' \
  bash "$tmp/smtp-status.sh" > "$tmp/public" 2>&1
grep -Fxq 'smtp_enabled=no' "$tmp/public"
grep -Fxq 'smtp_host=(unset)' "$tmp/public"
grep -Fxq 'smtp_from_email=(unset)' "$tmp/public"
grep -Fxq 'smtp_password=unset' "$tmp/public"
grep -Fxq 'smtp_username_set=unset' "$tmp/public"
if grep -Fq 'should-not-appear-either' "$tmp/public" || grep -Fq 'should-not-appear-either' "$tmp/private"; then
  echo 'Unrelated secret leaked when SMTP unset' >&2
  exit 1
fi

# --- host set but from missing: smtp_enabled must stay no ---
printf 'SMTP_HOST=smtp.gmail.com\nSMTP_PASSWORD=%s\n' "$SECRET_VALUE" > "$SMTP_STATUS_SECRETS_FILE"
cat > "$SMTP_CTR_ENV_FIXTURE" <<ENV
SMTP_HOST=smtp.gmail.com
SMTP_PASSWORD=${SECRET_VALUE}
ENV
bash "$tmp/smtp-status.sh" > "$tmp/public" 2>&1
grep -Fxq 'smtp_enabled=no' "$tmp/public"
grep -Fxq 'smtp_password=set' "$tmp/public"
if grep -Fq "$SECRET_VALUE" "$tmp/public" || grep -Fq "$SECRET_VALUE" "$tmp/private"; then
  echo 'SMTP password leaked when half-configured' >&2
  exit 1
fi

# --- file configured, container empty: mismatch ---
cat > "$SMTP_STATUS_SECRETS_FILE" <<ENV
SMTP_HOST=smtp.gmail.com
SMTP_PORT=587
SMTP_USERNAME=sender@example.test
SMTP_PASSWORD=${SECRET_VALUE}
SMTP_FROM_EMAIL=sender@example.test
SMTP_FROM_NAME=PayrollMY
ENV
cat > "$SMTP_CTR_ENV_FIXTURE" <<'ENV'
SMTP_HOST=
SMTP_FROM_EMAIL=
ENV
bash "$tmp/smtp-status.sh" > "$tmp/public" 2>&1
grep -Fxq 'smtp_enabled=no' "$tmp/public"
grep -Fxq 'file_smtp_enabled=yes' "$tmp/public"
grep -Fxq 'container_smtp_enabled=no' "$tmp/public"
grep -Fxq 'container_matches_file=no' "$tmp/public"
if grep -Fq "$SECRET_VALUE" "$tmp/public" || grep -Fq "$SECRET_VALUE" "$tmp/private"; then
  echo 'SMTP password leaked on mismatch' >&2
  exit 1
fi

echo 'smtp-status tests passed'
