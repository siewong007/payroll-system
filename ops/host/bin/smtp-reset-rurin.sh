#!/usr/bin/env bash
# One-off: look up the login matching "rurin". If there is exactly one active
# match who has a recent unfulfilled forgot-password request, mint a fresh
# 1-hour reset token the same way the app does (expire older pending/approved
# rows, insert an approved hash-only row, write a password_reset_requested
# audit), and send the standard "Reset your PayrollMY password" email over
# the app's SMTP settings. The raw token and reset URL are never printed,
# mailed, or written to email_logs.
set -Eeuo pipefail
umask 077

tmpd=$(mktemp -d) || exit 1
# Always drop the raw token file first if it exists.
cleanup() { rm -rf -- "$tmpd"; }
trap cleanup EXIT
out="$tmpd/report"
exec 3>&1
exec >>"$out" 2>&1

# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

QUERY=${SMTP_RESET_QUERY:-rurin}
SECRETS_FILE=${SMTP_RESET_SECRETS_FILE:-/opt/payroll/secrets.env}
[[ "$QUERY" =~ ^[A-Za-z0-9._-]+$ ]] || die "invalid lookup query"
[[ $EUID -eq 0 || -n "${SMTP_RESET_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"
docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db || die "payroll-db container unavailable"

payroll_psql() {
  docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -c "$0"' \
    "$1"
}

mask_email() {
  python3 -c '
import sys
v = sys.argv[1]
if "@" not in v:
    print("***")
    raise SystemExit
local, _, domain = v.partition("@")
if not local or not domain:
    print("***")
elif len(local) == 1:
    print(f"*@{domain}")
else:
    print(f"{local[0]}***@{domain}")
' "$1"
}

# Tagged so tests can reject queries that select secrets or the raw token.
# Never select bank, IC, salary, password hashes, or reset_token_hash.
COUNTS_SQL=$(cat <<SQL
/* smtp_reset_rurin_counts */
WITH norm AS (SELECT lower('${QUERY}') AS qn),
matches AS (
  SELECT DISTINCT u.id
  FROM users u
  CROSS JOIN norm
  LEFT JOIN employees e ON e.id = u.employee_id AND e.deleted_at IS NULL
  WHERE u.deleted_at IS NULL
    AND (
      lower(regexp_replace(coalesce(u.full_name, ''), '\\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(coalesce(u.email, '')) LIKE '%' || norm.qn || '%'
      OR lower(split_part(coalesce(u.email, ''), '@', 1)) = norm.qn
      OR lower(regexp_replace(coalesce(e.full_name, ''), '\\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(coalesce(e.employee_number, '')) LIKE '%' || norm.qn || '%'
    )
)
SELECT count(*) FROM matches
SQL
)

if ! match_count=$(payroll_psql "$COUNTS_SQL" 2>/dev/null); then
  die "rurin lookup counts unavailable"
fi
[[ "$match_count" =~ ^[0-9]+$ ]] || die "unexpected rurin lookup response"

DETAIL_SQL=$(cat <<SQL
/* smtp_reset_rurin_detail */
WITH norm AS (SELECT lower('${QUERY}') AS qn),
matches AS (
  SELECT DISTINCT u.id, u.email, u.full_name, u.roles, u.is_active, u.company_id,
    u.archived_at
  FROM users u
  CROSS JOIN norm
  LEFT JOIN employees e ON e.id = u.employee_id AND e.deleted_at IS NULL
  WHERE u.deleted_at IS NULL
    AND (
      lower(regexp_replace(coalesce(u.full_name, ''), '\\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(coalesce(u.email, '')) LIKE '%' || norm.qn || '%'
      OR lower(split_part(coalesce(u.email, ''), '@', 1)) = norm.qn
      OR lower(regexp_replace(coalesce(e.full_name, ''), '\\s+', '', 'g')) LIKE '%' || norm.qn || '%'
      OR lower(coalesce(e.employee_number, '')) LIKE '%' || norm.qn || '%'
    )
)
SELECT
  m.id::text,
  m.email,
  replace(replace(replace(coalesce(m.full_name, ''), '|', ' '), E'\n', ' '), E'\r', ' '),
  coalesce(array_to_string(m.roles, ','), ''),
  CASE WHEN m.is_active AND m.archived_at IS NULL THEN 'yes' ELSE 'no' END,
  replace(replace(replace(coalesce((
    SELECT string_agg(DISTINCT c.name, ', ' ORDER BY c.name)
    FROM (
      SELECT c.name FROM companies c WHERE c.id = m.company_id
      UNION
      SELECT c.name FROM user_companies uc
      JOIN companies c ON c.id = uc.company_id
      WHERE uc.user_id = m.id
    ) c
  ), '(none)'), '|', ' '), E'\n', ' '), E'\r', ' '),
  (SELECT count(*) FROM password_reset_requests r
    WHERE r.user_id = m.id AND r.requested_at >= now() - interval '14 days'
      AND r.status IS DISTINCT FROM 'completed'),
  (SELECT count(*) FROM password_reset_requests r
    WHERE r.user_id = m.id AND r.requested_at >= now() - interval '14 days'
      AND r.status = 'completed'),
  coalesce((
    SELECT r.status FROM password_reset_requests r
    WHERE r.user_id = m.id
    ORDER BY r.requested_at DESC LIMIT 1
  ), 'none')
FROM matches m
ORDER BY m.email
SQL
)

sent=no
sent_at_myt=''
expires_at_myt=''
masked='(none)'
company='(none)'
roles='(none)'
active='n/a'
unfulfilled=0
completed=0
last_status=none
full_name=''
login_email=''
user_id=''

{
  echo "===== Rurin password-reset lookup (query=${QUERY}) ====="
  echo "match_count=$match_count"
} >>"$out"

if [[ "$match_count" == "0" ]]; then
  echo "No user matched. Nothing was sent." >>"$out"
elif [[ "$match_count" != "1" ]]; then
  echo "Multiple matches; not sending. Masked identities:" >>"$out"
  if rows=$(payroll_psql "$DETAIL_SQL" 2>/dev/null); then
    while IFS='|' read -r _id email name rls act comps unf comp last; do
      echo "  $(mask_email "$email") | $name | $comps | roles=$rls | active=$act | unfulfilled_14d=$unf | completed_14d=$comp | last=$last" >>"$out"
    done <<<"$rows"
  fi
else
  if ! row=$(payroll_psql "$DETAIL_SQL" 2>/dev/null) || [[ -z "$row" ]]; then
    die "rurin detail lookup failed"
  fi
  # One row expected: id|email|name|roles|active|companies|unfulfilled|completed|last
  IFS='|' read -r user_id login_email full_name roles active company unfulfilled completed last_status <<<"$row"
  [[ "$user_id" =~ ^[0-9a-fA-F-]{36}$ ]] || die "unexpected user id shape"
  masked=$(mask_email "$login_email")
  {
    echo "name=$full_name"
    echo "login_email=$login_email"
    echo "login_email_masked=$masked"
    echo "company=$company"
    echo "roles=$roles"
    echo "active=$active"
    echo "unfulfilled_reset_requests_14d=$unfulfilled"
    echo "completed_reset_requests_14d=$completed"
    echo "last_request_status=$last_status"
  } >>"$out"
fi

# Stop without sending unless there is exactly one active match with a recent
# unfulfilled (not completed) forgot-password request.
skip_reason=''
if [[ "$match_count" == "0" ]]; then
  skip_reason="no_match"
elif [[ "$match_count" != "1" ]]; then
  skip_reason="multiple_matches"
elif [[ "$active" != "yes" ]]; then
  skip_reason="inactive"
elif [[ ! "$unfulfilled" =~ ^[1-9][0-9]*$ ]]; then
  skip_reason="no_unfulfilled_request"
fi

if [[ -n "$skip_reason" ]]; then
  echo "send=skipped ($skip_reason)" >>"$out"
  if declare -F ho_mail_rich >/dev/null 2>&1; then
    ho_mail_rich \
      "PayrollMY rurin password-reset lookup" \
      "info" \
      "PayrollMY rurin password-reset lookup" \
      "Read-only lookup (and send, only if a unique match with an unfulfilled request). The reset token and link are not included." \
      "" "" "$out"
  fi
  printf 'match_count=%s\nlogin_email_masked=%s\ncompany=%s\nroles=%s\nactive=%s\nunfulfilled_14d=%s\ncompleted_14d=%s\nlast_request_status=%s\nsent=%s\nskip_reason=%s\nreport_mailed=yes\n' \
    "$match_count" "$masked" "$company" "$roles" "$active" "$unfulfilled" "$completed" "$last_status" "$sent" "$skip_reason" >&3
  exit 0
fi

if [[ -n "${SMTP_RESET_LOOKUP_ONLY:-}" ]]; then
  echo "send=skipped (lookup_only)" >>"$out"
  if declare -F ho_mail_rich >/dev/null 2>&1; then
    ho_mail_rich \
      "PayrollMY rurin password-reset lookup" \
      "info" \
      "PayrollMY rurin password-reset lookup" \
      "Read-only lookup only. Nothing was sent. The reset token and link are not included." \
      "" "" "$out"
  fi
  printf 'match_count=%s\nlogin_email_masked=%s\ncompany=%s\nroles=%s\nactive=%s\nunfulfilled_14d=%s\ncompleted_14d=%s\nlast_request_status=%s\nsent=no\nskip_reason=lookup_only\nreport_mailed=yes\n' \
    "$match_count" "$masked" "$company" "$roles" "$active" "$unfulfilled" "$completed" "$last_status" >&3
  exit 0
fi

command -v python3 >/dev/null 2>&1 || die "python3 is required to mint and send the reset"
[[ -f "$SECRETS_FILE" ]] || die "secrets.env is missing"

# Read SMTP + frontend URL into side files. Password and the raw token stay 0600.
python3 - "$SECRETS_FILE" "$tmpd" <<'PY' || die "could not read SMTP settings from secrets.env"
import sys
from pathlib import Path
src, dest = Path(sys.argv[1]), Path(sys.argv[2])
vals = {}
for line in src.read_text(encoding="utf-8").splitlines():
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
(dest / "host").write_text(vals["SMTP_HOST"], encoding="utf-8")
(dest / "port").write_text(vals["SMTP_PORT"], encoding="utf-8")
(dest / "user").write_text(vals["SMTP_USERNAME"], encoding="utf-8")
(dest / "from").write_text(vals["SMTP_FROM_EMAIL"], encoding="utf-8")
(dest / "name").write_text(vals.get("SMTP_FROM_NAME") or "PayrollMY", encoding="utf-8")
frontend = (vals.get("FRONTEND_URL") or "https://payrollmy.com").rstrip("/")
(dest / "frontend").write_text(frontend, encoding="utf-8")
pw = dest / "password"
pw.write_text(vals["SMTP_PASSWORD"], encoding="utf-8")
pw.chmod(0o600)
PY

# Mint token to a 0600 file (never print). Hash and expiry go to SQL.
python3 - "$tmpd" <<'PY' || die "failed to mint reset token"
import hashlib, sys, uuid
from datetime import datetime, timedelta, timezone
from pathlib import Path
dest = Path(sys.argv[1])
raw = f"rst_{uuid.uuid4()}_{uuid.uuid4()}"
token_hash = hashlib.sha256(raw.encode("utf-8")).hexdigest()
expires = datetime.now(timezone.utc) + timedelta(hours=1)
(dest / "token").write_text(raw, encoding="utf-8")
(dest / "token").chmod(0o600)
(dest / "token_hash").write_text(token_hash, encoding="utf-8")
(dest / "expires_at").write_text(expires.strftime("%Y-%m-%dT%H:%M:%SZ"), encoding="utf-8")
PY

token_hash=$(cat "$tmpd/token_hash")
expires_at_utc=$(cat "$tmpd/expires_at")
[[ "$token_hash" =~ ^[0-9a-f]{64}$ ]] || die "unexpected token hash shape"
[[ "$expires_at_utc" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]] || die "unexpected expiry shape"
expires_at_myt=$(python3 - "$tmpd/expires_at" <<'PY'
import sys
from datetime import datetime
from zoneinfo import ZoneInfo
with open(sys.argv[1], encoding="utf-8") as fh:
    s = fh.read().strip()
dt = datetime.strptime(s, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=ZoneInfo("UTC")).astimezone(ZoneInfo("Asia/Kuala_Lumpur"))
print(dt.strftime("%Y-%m-%d %H:%M:%S %Z"))
PY
)
masked_sql=${masked//\'/\'\'}

# Expire older unused tokens and insert the new approved hash in one statement.
# Never select the raw token or write it to SQL (only the SHA-256 hash).
MINT_SQL=$(cat <<SQL
WITH locked AS (
  SELECT id, company_id FROM users
   WHERE id = '${user_id}'::uuid
     AND is_active = TRUE AND deleted_at IS NULL AND archived_at IS NULL
     AND EXISTS (
       SELECT 1 FROM password_reset_requests r
       WHERE r.user_id = users.id
         AND r.requested_at >= now() - interval '14 days'
         AND r.status IS DISTINCT FROM 'completed'
     )
   FOR UPDATE
),
expired AS (
  UPDATE password_reset_requests r
     SET status = 'expired'
    FROM locked
   WHERE r.user_id = locked.id AND r.status IN ('pending', 'approved')
  RETURNING r.id
),
ins AS (
  INSERT INTO password_reset_requests (user_id, status, reset_token_hash, reset_token_expires_at)
  SELECT id, 'approved', '${token_hash}', '${expires_at_utc}'::timestamptz FROM locked
  RETURNING id
),
aud AS (
  INSERT INTO audit_logs (
    company_id, user_id, action, entity_type, entity_id, old_values, new_values, description
  )
  SELECT
    company_id,
    id,
    'password_reset_requested',
    'auth',
    id,
    NULL,
    jsonb_build_object(
      'email', '${masked_sql}',
      'expires_at', '${expires_at_utc}',
      'source', 'host-ops smtp-reset-rurin'
    ),
    'Password reset requested'
  FROM locked
  RETURNING id
)
SELECT count(*)::text FROM locked, ins, aud;
SQL
)

# Publish the lookup to the public log before minting, so a later failure still
# identifies the match (masked) without a token.
printf 'match_count=%s
login_email_masked=%s
company=%s
roles=%s
active=%s
unfulfilled_14d=%s
completed_14d=%s
last_request_status=%s
'   "$match_count" "$masked" "$company" "$roles" "$active" "$unfulfilled" "$completed" "$last_status" >&3

if [[ -z "${SMTP_RESET_SKIP_DB:-}" ]]; then
  set +e
  mint_out=$(payroll_psql "$MINT_SQL" 2>"$tmpd/mint.err")
  mint_rc=$?
  set -e
  mint_out=$(tr -d '[:space:]' <<<"$mint_out")
  if [[ "$mint_rc" -ne 0 || "$mint_out" != "1" ]]; then
    # Redact hashes and anything token-like before showing a hint.
    err=$(tr '\n' ' ' <"$tmpd/mint.err" 2>/dev/null | sed -E 's/[0-9a-f]{64}/[hash]/g; s/rst_[^[:space:]]+/[token]/g; s/reset-password#token=[^[:space:]]+/[link]/g' || true)
    die "failed to mint the reset request in the database (psql_rc=${mint_rc} rows=${mint_out:-none}${err:+; $err})"
  fi
  echo "database: expired older unused tokens and inserted a new approved request" >>"$out"
fi

# Send the standard app email. The raw token is read only inside this process
# and is never written to stdout, the report, or email_logs.
send=fail
if [[ -z "${SMTP_RESET_SKIP_SEND:-}" ]]; then
  if python3 - "$tmpd" "$login_email" "$full_name" <<'PY'
import html, smtplib, ssl, sys
from email.message import EmailMessage
from pathlib import Path

dest = Path(sys.argv[1])
to_email = sys.argv[2]
user_name = sys.argv[3]
raw = (dest / "token").read_text(encoding="utf-8").strip()
frontend = (dest / "frontend").read_text(encoding="utf-8").strip().rstrip("/")
reset_url = f"{frontend}/reset-password#token={raw}"
host = (dest / "host").read_text(encoding="utf-8").strip()
port = int((dest / "port").read_text(encoding="utf-8").strip())
smtp_user = (dest / "user").read_text(encoding="utf-8").strip()
from_email = (dest / "from").read_text(encoding="utf-8").strip()
from_name = (dest / "name").read_text(encoding="utf-8").strip()
password = (dest / "password").read_text(encoding="utf-8")

safe_name = html.escape(user_name)
safe_url = html.escape(reset_url)
body = f"""<!DOCTYPE html>
<html>
<head><meta charset="utf-8"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px; color: #333;">
  <div style="background: #000; color: #fff; padding: 24px; border-radius: 12px 12px 0 0; text-align: center;">
    <h1 style="margin: 0; font-size: 24px;">Password Reset</h1>
  </div>
  <div style="border: 1px solid #e5e7eb; border-top: none; padding: 24px; border-radius: 0 0 12px 12px;">
    <p>Hi <strong>{safe_name}</strong>,</p>
    <p>We received a request to reset your password. Click the button below to set a new password:</p>
    <p style="text-align: center; margin: 24px 0;">
      <a href="{safe_url}" style="background: #000; color: #fff; padding: 12px 32px; border-radius: 8px; text-decoration: none; font-weight: 600; display: inline-block;">
        Reset Password
      </a>
    </p>
    <p style="font-size: 13px; color: #6b7280;">This link will expire in 1 hour. If you didn't request this, you can safely ignore this email.</p>
  </div>
  <p style="text-align: center; font-size: 12px; color: #9ca3af; margin-top: 16px;">
    This is an automated message from PayrollMY.
  </p>
</body>
</html>"""
msg = EmailMessage()
msg["From"] = f"{from_name} <{from_email}>"
msg["To"] = to_email
msg["Subject"] = "Reset your PayrollMY password"
msg.set_content("Please use an HTML mail client to reset your PayrollMY password. This link expires in 1 hour.")
msg.add_alternative(body, subtype="html")
ctx = ssl.create_default_context()
with smtplib.SMTP(host, port, timeout=30) as smtp:
    smtp.ehlo("payrollmy-smtp-reset")
    smtp.starttls(context=ctx)
    smtp.ehlo("payrollmy-smtp-reset")
    smtp.login(smtp_user, password)
    smtp.send_message(msg)
print("sent")
PY
  then
    send=ok
  else
    send=fail
  fi
else
  send=skipped
fi

# Drop the raw token and SMTP password immediately.
rm -f -- "$tmpd/token" "$tmpd/password"
sent_at_myt=$(TZ=Asia/Kuala_Lumpur date '+%Y-%m-%d %H:%M:%S %Z')
if [[ "$send" == "ok" ]]; then
  sent=yes
elif [[ "$send" == "skipped" ]]; then
  sent=no
  skip_reason=${skip_reason:-send_skipped}
else
  sent=no
  skip_reason=send_failed
fi

{
  echo "send=$send"
  echo "sent_at_myt=$sent_at_myt"
  echo "expires_at_myt=$expires_at_myt"
  echo "email_logs: system reset mail is not written to email_logs (same as the app forgot-password path)"
  echo "The raw reset token and URL were not written to this report."
} >>"$out"

if declare -F ho_mail_rich >/dev/null 2>&1; then
  ho_mail_rich \
    "PayrollMY rurin password-reset email" \
    "info" \
    "PayrollMY rurin password-reset email" \
    "A standard 1-hour password-reset email was processed for the unique 'rurin' match. The reset token and link are not included in this mail." \
    "" "" "$out"
fi

if [[ "$send" != "ok" && "$send" != "skipped" ]]; then
  printf 'ERROR: SMTP send failed after minting a reset request; token and link were not printed. sent=no skip_reason=send_failed\n' >&3
  printf 'match_count=%s\nlogin_email_masked=%s\ncompany=%s\nroles=%s\nactive=%s\nunfulfilled_14d=%s\ncompleted_14d=%s\nlast_request_status=%s\nsent=no\nskip_reason=send_failed\nexpires_at_myt=%s\nreport_mailed=yes\n' \
    "$match_count" "$masked" "$company" "$roles" "$active" "$unfulfilled" "$completed" "$last_status" "$expires_at_myt" >&3
  exit 1
fi

printf 'match_count=%s\nlogin_email_masked=%s\ncompany=%s\nroles=%s\nactive=%s\nunfulfilled_14d=%s\ncompleted_14d=%s\nlast_request_status=%s\nsent=%s\nsent_at_myt=%s\nexpires_at_myt=%s\nskip_reason=%s\nreport_mailed=yes\n' \
  "$match_count" "$masked" "$company" "$roles" "$active" "$unfulfilled" "$completed" "$last_status" "$sent" "$sent_at_myt" "$expires_at_myt" "${skip_reason:-none}" >&3
exit 0
