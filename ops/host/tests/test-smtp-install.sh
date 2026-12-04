#!/usr/bin/env bash
# SMTP install must preserve other secrets.env keys and never print the password.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

SECRET_VALUE='AbcdefGhijkl1234'

mkdir -p "$tmp/bundle/secrets" "$tmp/app"
printf '%s\n' 'smtp.gmail.com' >"$tmp/bundle/secrets/SMTP_HOST"
printf '%s\n' '587' >"$tmp/bundle/secrets/SMTP_PORT"
printf '%s\n' 'payrollmy996@gmail.com' >"$tmp/bundle/secrets/SMTP_USERNAME"
printf '%s\n' "$SECRET_VALUE" >"$tmp/bundle/secrets/SMTP_PASSWORD"
printf '%s\n' 'payrollmy996@gmail.com' >"$tmp/bundle/secrets/SMTP_FROM_EMAIL"
printf '%s\n' 'PayrollMY' >"$tmp/bundle/secrets/SMTP_FROM_NAME"

cat >"$tmp/app/secrets.env" <<'ENV'
# keep this comment
JWT_SECRET=keep-this-jwt-value
POSTGRES_PASSWORD=keep-this-pg-value
export FRONTEND_URL=https://payrollmy.com
ENV

cat >"$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$SMTP_INSTALL_MAIL_FIXTURE"; }
ho_log() { :; }
STUB
cp "$here/bin/smtp-install.sh" "$tmp/smtp-install.sh"
chmod +x "$tmp/smtp-install.sh"

export BUNDLE="$tmp/bundle"
export SMTP_INSTALL_ALLOW_NONROOT=1
export SMTP_INSTALL_SECRETS_FILE="$tmp/app/secrets.env"
export SMTP_INSTALL_APP_DIR="$tmp/app"
export SMTP_INSTALL_BACKUP_FILE="$tmp/app/secrets.env.pre-smtp-install"
export SMTP_INSTALL_SKIP_AUTH=1
export SMTP_INSTALL_SKIP_RECREATE=1
export SMTP_INSTALL_MAIL_FIXTURE="$tmp/private"

bash "$tmp/smtp-install.sh" >"$tmp/public" 2>&1
grep -Fxq 'smtp_install=ok' "$tmp/public"
grep -Fxq 'smtp_host=smtp.gmail.com' "$tmp/public"
grep -Fxq 'smtp_port=587' "$tmp/public"
grep -Fxq 'smtp_from_email=payrollmy996@gmail.com' "$tmp/public"
grep -Fxq 'smtp_from_name=PayrollMY' "$tmp/public"
grep -Fxq 'smtp_password=set' "$tmp/public"
grep -Fxq 'auth_precheck=skipped' "$tmp/public"
grep -Fxq 'backend_recreated=skipped' "$tmp/public"
grep -Fq 'JWT_SECRET=keep-this-jwt-value' "$tmp/app/secrets.env"
grep -Fq 'POSTGRES_PASSWORD=keep-this-pg-value' "$tmp/app/secrets.env"
grep -Fq 'export FRONTEND_URL=https://payrollmy.com' "$tmp/app/secrets.env"
grep -Fq 'SMTP_HOST=smtp.gmail.com' "$tmp/app/secrets.env"
grep -Fq "SMTP_PASSWORD=${SECRET_VALUE}" "$tmp/app/secrets.env"
grep -Fq 'keep this comment' "$tmp/app/secrets.env"
[[ $(stat -c %a "$tmp/app/secrets.env") == 600 ]]
grep -Fq 'JWT_SECRET=keep-this-jwt-value' "$tmp/app/secrets.env.pre-smtp-install"
if grep -Fq "$SECRET_VALUE" "$tmp/app/secrets.env.pre-smtp-install"; then
  echo 'New password was written into the pre-change backup' >&2
  exit 1
fi
if grep -Fq "$SECRET_VALUE" "$tmp/public" || grep -Fq "$SECRET_VALUE" "$tmp/private"; then
  echo 'SMTP password leaked from smtp-install' >&2
  exit 1
fi
if grep -Fq 'keep-this-jwt-value' "$tmp/public" || grep -Fq 'keep-this-pg-value' "$tmp/public"; then
  echo 'Unrelated secret leaked to public output' >&2
  exit 1
fi

# Second run must replace SMTP_* in place and still keep other keys.
printf '%s\n' 'PayrollMY' >"$tmp/bundle/secrets/SMTP_FROM_NAME"
bash "$tmp/smtp-install.sh" >"$tmp/public" 2>&1
count=$(grep -c '^SMTP_HOST=' "$tmp/app/secrets.env")
[[ "$count" == 1 ]]
grep -Fq 'JWT_SECRET=keep-this-jwt-value' "$tmp/app/secrets.env"

# Mismatched username/from must fail before writing a new password into an
# already-installed file: use a clean file that never received SMTP settings.
cat >"$tmp/app/fresh.env" <<'ENV'
JWT_SECRET=keep-this-jwt-value
POSTGRES_PASSWORD=keep-this-pg-value
ENV
export SMTP_INSTALL_SECRETS_FILE="$tmp/app/fresh.env"
export SMTP_INSTALL_BACKUP_FILE="$tmp/app/fresh.env.bak"
printf '%s\n' 'other@gmail.com' >"$tmp/bundle/secrets/SMTP_USERNAME"
if bash "$tmp/smtp-install.sh" >"$tmp/public" 2>&1; then
  echo 'mismatched username should fail' >&2
  exit 1
fi
grep -Fq 'ERROR: SMTP_USERNAME and SMTP_FROM_EMAIL must match' "$tmp/public"
if grep -Fq "$SECRET_VALUE" "$tmp/app/fresh.env"; then
  echo 'Password written after a validation failure' >&2
  exit 1
fi
if grep -Fq "$SECRET_VALUE" "$tmp/public"; then
  echo 'SMTP password leaked on validation failure' >&2
  exit 1
fi

# Shell metacharacters in SMTP_FROM_NAME must be rejected before writing secrets.env.
printf '%s\n' 'payrollmy996@gmail.com' >"$tmp/bundle/secrets/SMTP_USERNAME"
printf '%s\n' 'Payroll$(id)' >"$tmp/bundle/secrets/SMTP_FROM_NAME"
if bash "$tmp/smtp-install.sh" >"$tmp/public" 2>&1; then
  echo 'shell metacharacters in SMTP_FROM_NAME should fail' >&2
  exit 1
fi
grep -Fq 'SMTP_FROM_NAME' "$tmp/public"

echo 'smtp-install tests passed'
