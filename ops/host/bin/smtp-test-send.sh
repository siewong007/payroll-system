#!/usr/bin/env bash
# One-off: send a single test message to the configured SMTP From address
# (the Gmail mailbox itself), and try the app forgot-password path on
# localhost so we can look for "System email sent" in backend logs.
# Never prints SMTP_PASSWORD. Does not use staff mailboxes.
set -Eeuo pipefail
umask 077

tmpd=$(mktemp -d) || exit 1
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
exec 3>&1
exec >>"$out" 2>&1

# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

SECRETS_FILE=${SMTP_TEST_SECRETS_FILE:-/opt/payroll/secrets.env}
API_URL=${SMTP_TEST_API_URL:-http://127.0.0.1:8080}

[[ $EUID -eq 0 || -n "${SMTP_TEST_ALLOW_NONROOT:-}" ]] || die "must run as root"
[[ -f "$SECRETS_FILE" ]] || die "secrets.env is missing"
command -v python3 >/dev/null 2>&1 || die "python3 is required"

# Extract non-secret SMTP values and the password into a 0600 side file.
python3 - "$SECRETS_FILE" "$tmpd" <<'PY' || die "could not read SMTP settings from secrets.env"
import sys
from pathlib import Path
src, dest = sys.argv[1:3]
vals = {}
for line in Path(src).read_text(encoding="utf-8").splitlines():
    s = line.strip()
    if s.startswith("export "):
        s = s[len("export "):]
    if not s or s.startswith("#") or "=" not in s:
        continue
    k, v = s.split("=", 1)
    if v[:1] in ('"', "'") and v[-1:] == v[:1] and len(v) >= 2:
        v = v[1:-1]
    vals[k] = v
need = ["SMTP_HOST", "SMTP_PORT", "SMTP_USERNAME", "SMTP_PASSWORD", "SMTP_FROM_EMAIL"]
missing = [k for k in need if not vals.get(k)]
if missing:
    sys.exit(1)
Path(dest, "host").write_text(vals["SMTP_HOST"], encoding="utf-8")
Path(dest, "port").write_text(vals["SMTP_PORT"], encoding="utf-8")
Path(dest, "user").write_text(vals["SMTP_USERNAME"], encoding="utf-8")
Path(dest, "from").write_text(vals["SMTP_FROM_EMAIL"], encoding="utf-8")
Path(dest, "name").write_text(vals.get("SMTP_FROM_NAME") or "PayrollMY", encoding="utf-8")
pw = Path(dest, "password")
pw.write_text(vals["SMTP_PASSWORD"], encoding="utf-8")
pw.chmod(0o600)
PY

host=$(cat "$tmpd/host")
port=$(cat "$tmpd/port")
user=$(cat "$tmpd/user")
from=$(cat "$tmpd/from")
from_name=$(cat "$tmpd/name")

[[ "$from" =~ ^[A-Za-z0-9._%+-]+@gmail\.com$ ]] || die "refusing to send a test to a non-gmail From address"
[[ "$user" == "$from" ]] || die "SMTP_USERNAME and SMTP_FROM_EMAIL do not match"

sent_at_myt=$(TZ=Asia/Kuala_Lumpur date '+%Y-%m-%d %H:%M:%S %Z')
subject="PayrollMY SMTP install test ${sent_at_myt}"
# Mark a log cursor before we do anything, so counts only cover this run.
log_since=$(date -u '+%Y-%m-%dT%H:%M:%SZ')

direct=fail
direct_detail='not attempted'
if [[ -z "${SMTP_TEST_SKIP_DIRECT:-}" ]]; then
  if python3 - "$host" "$port" "$user" "$from" "$from_name" "$subject" "$sent_at_myt" "$tmpd/password" <<'PY'
import smtplib, ssl, sys
from email.message import EmailMessage
host, port, user, to, name, subject, when, pw_path = sys.argv[1:9]
password = open(pw_path, encoding="utf-8").read()
body = (
    "This is a one-off PayrollMY SMTP install test sent to the configured "
    "From address itself.\n\n"
    f"Sent at: {when}\n"
    "You can delete this message.\n"
)
msg = EmailMessage()
msg["From"] = f"{name} <{to}>"
msg["To"] = to
msg["Subject"] = subject
msg.set_content(body)
ctx = ssl.create_default_context()
with smtplib.SMTP(host, int(port), timeout=30) as smtp:
    smtp.ehlo("payrollmy-smtp-test")
    smtp.starttls(context=ctx)
    smtp.ehlo("payrollmy-smtp-test")
    smtp.login(user, password)
    smtp.send_message(msg)
print("sent")
PY
  then
    direct=ok
    direct_detail='sent to From address (direct SMTP, STARTTLS)'
  else
    direct=fail
    direct_detail='direct SMTP send failed'
  fi
fi

# Is this address a login in the app? Count only.
user_exists=n/a
if command -v docker >/dev/null 2>&1 && docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db; then
  if counts=$(docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -v ON_ERROR_STOP=1 -c "$0"' \
    "SELECT count(*) FROM users WHERE lower(email) = lower('$from') AND deleted_at IS NULL" 2>/dev/null) \
     && [[ "$counts" =~ ^[0-9]+$ ]]; then
    user_exists=$counts
  fi
fi

# Try the app forgot-password path on loopback. Turnstile may reject this.
forgot_http=n/a
forgot_note='not attempted'
if [[ -z "${SMTP_TEST_SKIP_FORGOT:-}" ]]; then
  code=$(curl -sS -o "$tmpd/forgot.body" -w '%{http_code}' --max-time 20 \
    -H 'Content-Type: application/json' \
    -d "{\"email\":\"$from\"}" \
    "$API_URL/api/auth/forgot-password" || echo '000')
  forgot_http=$code
  # Body may say verification required; do not assume it contains secrets.
  if grep -qi 'Human verification required' "$tmpd/forgot.body" 2>/dev/null; then
    forgot_note='turnstile required'
  elif grep -qi 'password reset link has been sent' "$tmpd/forgot.body" 2>/dev/null; then
    forgot_note='app accepted request'
  else
    forgot_note='see status code'
  fi
fi

# Give the in-process mailer a moment, then count log lines since we started.
if [[ -z "${SMTP_TEST_SKIP_LOG_WAIT:-}" ]]; then
  sleep 5
fi
system_sent=0
system_skip=0
system_fail=0
log_ok=no
if command -v docker >/dev/null 2>&1 && docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-backend; then
  if docker logs --since "$log_since" payroll-backend >"$tmpd/blog" 2>"$tmpd/blog.err"; then
    log_ok=yes
    system_sent=$(grep -cF 'System email sent' "$tmpd/blog" || true)
    system_skip=$(grep -cF 'SMTP not configured, skipping system email' "$tmpd/blog" || true)
    system_fail=$(grep -cE 'System email attempt failed|Exhausted retries sending system email' "$tmpd/blog" || true)
  fi
  rm -f -- "$tmpd/blog" "$tmpd/blog.err"
fi

rm -f -- "$tmpd/password"

{
  echo '===== PayrollMY SMTP test send ====='
  echo "to=$from (configured From address only)"
  echo "subject=$subject"
  echo "sent_at_myt=$sent_at_myt"
  echo "direct_smtp=$direct ($direct_detail)"
  echo "login_exists_for_from_address=$user_exists"
  echo "forgot_password_http=$forgot_http ($forgot_note)"
  echo "logs: $log_ok since=$log_since"
  echo "system_email_sent=$system_sent"
  echo "system_email_skipped_unconfigured=$system_skip"
  echo "system_email_failed=$system_fail"
} >>"$out" 2>&1

if declare -F ho_mail_rich >/dev/null 2>&1; then
  ho_mail_rich \
    "PayrollMY SMTP test send" \
    "info" \
    "PayrollMY SMTP test send" \
    "One test message was sent to the configured From address. The app password is not included. Public Actions output has the address, timestamps, and log counts." \
    "" "" "$out"
fi

printf 'direct_smtp=%s\nsent_to=%s\nsent_at_myt=%s\nsubject=%s\nlogin_exists_for_from=%s\nforgot_password_http=%s\nforgot_note=%s\nlog_ok=%s\nsystem_email_sent=%s\nsystem_email_skipped=%s\nsystem_email_failed=%s\nreport_mailed=yes\n' \
  "$direct" "$from" "$sent_at_myt" "$subject" "$user_exists" "$forgot_http" "$forgot_note" \
  "$log_ok" "$system_sent" "$system_skip" "$system_fail" >&3
exit 0
