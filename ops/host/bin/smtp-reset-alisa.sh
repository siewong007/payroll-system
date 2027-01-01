#!/usr/bin/env bash
# Alisa (Salim Inn EMP07) password-reset email, following smtp-reset-rurin.
#   lookup: read-only search of all companies for a separate Alicia / Alecia.
#   send:   repeat that search; if none, mint a fresh 1-hour token like the
#           app's forgot-password flow and email only Alisa.
# The current password is unchanged. The raw token and link are never printed.
set -Eeuo pipefail
umask 077
[[ $EUID -eq 0 || -n "${ALISA_TEST_PSQL:-}" ]] || { echo "ERROR: must run as root" >&2; exit 1; }
case "${1:-}" in lookup|send) ;; *) echo "ERROR: action must be lookup or send" >&2; exit 1 ;; esac
export ALISA_EMAIL_ACTION="$1"
exec python3 - <<'PY'
import hashlib, html, json, os, re, shlex, smtplib, ssl, subprocess, sys, uuid
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
from email.utils import formataddr, formatdate, make_msgid
from pathlib import Path

MYT = timezone(timedelta(hours=8))
ACTION = os.environ["ALISA_EMAIL_ACTION"]
TEST = os.environ.get("ALISA_TEST_PSQL")
SOURCE = "host-ops smtp-reset-alisa-2027-01-01"

def die(msg, code=1):
    print("ERROR: " + msg, file=sys.stderr)
    sys.exit(code)

def fmt(dt):
    return dt.astimezone(MYT).strftime("%Y-%m-%d %H:%M:%S MYT")

def clean(v):
    return re.sub(r"[\r\n\t]+", " ", str(v if v is not None else "(none)")).strip()

def mask(v):
    if not v or "@" not in v:
        return "(none)" if not v else "***"
    local, _, domain = v.partition("@")
    return (local[:1] or "") + "***@" + domain

def sql(statement, readonly=True):
    opts = "-c statement_timeout=60000 -c lock_timeout=5000"
    if readonly:
        opts += " -c default_transaction_read_only=on"
    if TEST:
        env = dict(os.environ, PGOPTIONS=opts)
        cmd = shlex.split(TEST) + ["-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", "-f", "-"]
    else:
        env = None
        cmd = ["docker", "exec", "-i", "-e", "PGOPTIONS=" + opts, "payroll-db", "sh", "-c",
               'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -v ON_ERROR_STOP=1 -f -']
    p = subprocess.run(cmd, input=statement.encode(), stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    if p.returncode != 0:
        die("database query failed; check state before retrying")
    return p.stdout.decode().strip()

TARGET = """
SELECT u.id
FROM users u
JOIN employees e ON e.id = u.employee_id
JOIN companies c ON c.id = e.company_id
WHERE lower(u.email) = 'alisaabat52@gmail.com'
  AND lower(btrim(c.name)) = 'salim inn'
  AND e.employee_number = 'EMP07'
  AND u.roles = ARRAY['employee']::varchar[]
  AND u.is_active AND u.deleted_at IS NULL AND u.archived_at IS NULL
  AND e.is_active AND e.deleted_at IS NULL AND e.archived_at IS NULL
"""

# Search every company so neither Salim Inn nor Ekoway can be missed.
MATCHES = """
SELECT 'user' AS kind, u.id::text AS uid,
       coalesce((SELECT string_agg(DISTINCT x.name, ', ') FROM (
          SELECT c.name FROM companies c WHERE c.id IN (u.company_id, e.company_id)
          UNION
          SELECT c.name FROM user_companies uc JOIN companies c ON c.id = uc.company_id WHERE uc.user_id = u.id
       ) x), '(none)') AS company,
       array_to_string(u.roles, ',') AS role, coalesce(e.employee_number, '(none)') AS code,
       u.email::text AS email,
       (u.is_active AND u.deleted_at IS NULL AND u.archived_at IS NULL) AS active
FROM users u
LEFT JOIN employees e ON e.id = u.employee_id
WHERE lower(concat_ws(' ', u.full_name, u.email, e.full_name, e.email)) ~ '(alicia|alecia)'
UNION ALL
SELECT 'employee', NULL::text, c.name::text, '(no login)', e.employee_number::text, e.email::text,
       (e.is_active AND e.deleted_at IS NULL AND e.archived_at IS NULL)
FROM employees e
JOIN companies c ON c.id = e.company_id
WHERE lower(concat_ws(' ', e.full_name, e.email)) ~ '(alicia|alecia)'
  AND NOT EXISTS (SELECT 1 FROM users u WHERE u.employee_id = e.id)
"""

lookup = json.loads(sql(
    "SELECT jsonb_build_object("
    " 'companies', (SELECT coalesce(jsonb_agg(name ORDER BY name), '[]'::jsonb) FROM companies),"
    " 'targets', (SELECT coalesce(jsonb_agg(jsonb_build_object("
    "       'id', u.id, 'email', u.email, 'name', u.full_name)), '[]'::jsonb)"
    "    FROM users u WHERE u.id IN (" + TARGET + ")),"
    " 'matches', (SELECT coalesce(jsonb_agg(to_jsonb(m)), '[]'::jsonb) FROM (" + MATCHES + ") m)"
    ")::text;"
))

targets = lookup["targets"]
target_id = targets[0]["id"] if len(targets) == 1 else None
print("companies_searched=" + ", ".join(clean(c) for c in lookup["companies"]))
print("target_count=%d" % len(targets))
separate = []
for m in lookup["matches"]:
    is_self = target_id is not None and m["uid"] == target_id
    print("alicia_match=%s | company=%s | role=%s | code=%s | email=%s | active=%s | same_as_alisa=%s" % (
        clean(m["kind"]), clean(m["company"]), clean(m["role"]), clean(m["code"]),
        mask(m["email"]), str(bool(m["active"])).lower(), str(is_self).lower()))
    if m["active"] and not is_self:
        separate.append(m)
print("alicia_matches=%d" % len(lookup["matches"]))
print("separate_active_alicia=%d" % len(separate))

if ACTION == "lookup":
    if len(targets) == 1:
        t = targets[0]
        print("target=Salim Inn | EMP07 | employee | " + mask(t["email"]))
        print("reset_requests=" + sql("""
SELECT coalesce(string_agg(status, ',' ORDER BY requested_at), '(none)')
FROM password_reset_requests WHERE user_id = '%s'::uuid AND status IN ('pending','approved')
""" % target_id))
    print("sent=no")
    sys.exit(0)

if separate:
    die("a separate active Alicia/Alecia exists; nothing sent", 2)
if len(targets) != 1 or not re.fullmatch(r"[0-9a-f-]{36}", target_id or ""):
    die("confirmed account not uniquely found; nothing sent")

t = targets[0]
uid = target_id
to_email = t["email"]
if to_email.lower() != "alisaabat52@gmail.com":
    die("unexpected recipient; nothing sent")

vals = {}
secrets_file = os.environ.get("ALISA_TEST_SECRETS", "/opt/payroll/secrets.env") if TEST else "/opt/payroll/secrets.env"
try:
    for line in Path(secrets_file).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("export "):
            line = line[len("export "):]
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        if len(v) >= 2 and v[0] in ('"', "'") and v[-1] == v[0]:
            v = v[1:-1]
        if k.startswith("SMTP_"):
            vals[k] = v
except OSError:
    die("could not read SMTP settings; nothing sent")
if any(not vals.get(k) for k in ["SMTP_HOST", "SMTP_PORT", "SMTP_USERNAME", "SMTP_PASSWORD", "SMTP_FROM_EMAIL"]):
    die("SMTP settings incomplete; nothing sent")
from_email = vals["SMTP_FROM_EMAIL"].strip()
from_name = (vals.get("SMTP_FROM_NAME") or "PayrollMY").strip()
if from_email.lower() != "payrollmy996@gmail.com" or from_name != "PayrollMY":
    die("unexpected sender settings; nothing sent")

if TEST:
    frontend = "http://localhost:5173"
else:
    p = subprocess.run(["docker", "inspect", "--format", "{{json .Config.Env}}", "payroll-backend"],
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode != 0:
        die("could not read backend frontend URL; nothing sent")
    urls = [e.split("=", 1)[1] for e in json.loads(p.stdout) if e.startswith("FRONTEND_URL=")]
    if len(urls) != 1:
        die("backend FRONTEND_URL missing; nothing sent")
    frontend = urls[0].strip().rstrip("/")
    if not re.fullmatch(r"https://[A-Za-z0-9.-]+(:[0-9]+)?(/[A-Za-z0-9._~/-]*)?", frontend):
        die("unexpected frontend URL; nothing sent")

# Connect and authenticate before minting, so a login failure changes nothing.
smtp = None
try:
    smtp = smtplib.SMTP(vals["SMTP_HOST"].strip(), int(vals["SMTP_PORT"].strip()), timeout=30)
    smtp.ehlo("payrollmy-smtp-reset")
    if not (TEST and os.environ.get("ALISA_TEST_PLAIN") == "1"):
        smtp.starttls(context=ssl.create_default_context())
        smtp.ehlo("payrollmy-smtp-reset")
    smtp.login(vals["SMTP_USERNAME"], vals["SMTP_PASSWORD"])
except Exception as ex:
    die("SMTP connection or login failed (%s); nothing sent" % type(ex).__name__)

raw = "rst_%s_%s" % (uuid.uuid4(), uuid.uuid4())
token_hash = hashlib.sha256(raw.encode("utf-8")).hexdigest()
expires = datetime.now(timezone.utc) + timedelta(hours=1)
expires_iso = expires.isoformat()

stmt = """
BEGIN;
CREATE TEMP TABLE res (expired integer) ON COMMIT DROP;
DO $body$
DECLARE
  target_company uuid;
  before_password text;
  n integer;
BEGIN
  SELECT company_id, password_hash INTO target_company, before_password
    FROM users
   WHERE id = '%(uid)s'::uuid
   FOR UPDATE;
  IF NOT FOUND OR (SELECT count(*) FROM (%(target)s) x WHERE x.id = '%(uid)s'::uuid) <> 1 THEN
    RAISE EXCEPTION 'target account unavailable';
  END IF;
  IF EXISTS (SELECT 1 FROM (%(matches)s) m WHERE m.active AND m.uid IS DISTINCT FROM '%(uid)s') THEN
    RAISE EXCEPTION 'separate Alicia exists';
  END IF;
  IF EXISTS (SELECT 1 FROM audit_logs WHERE entity_id = '%(uid)s'::uuid
             AND action = 'password_reset_requested' AND new_values->>'source' = '%(source)s') THEN
    RAISE EXCEPTION 'this reset email was already requested';
  END IF;

  UPDATE password_reset_requests SET status = 'expired'
   WHERE user_id = '%(uid)s'::uuid AND status IN ('pending', 'approved');
  GET DIAGNOSTICS n = ROW_COUNT;

  INSERT INTO password_reset_requests (user_id, status, reset_token_hash, reset_token_expires_at)
  VALUES ('%(uid)s'::uuid, 'approved', '%(hash)s', '%(expires)s'::timestamptz);

  INSERT INTO audit_logs (company_id, user_id, action, entity_type, entity_id, new_values, description)
  VALUES (target_company, '%(uid)s'::uuid, 'password_reset_requested', 'auth', '%(uid)s'::uuid,
          jsonb_build_object('email', 'a***@gmail.com', 'expires_at', '%(expires)s', 'source', '%(source)s'),
          'Password reset requested');

  IF (SELECT password_hash FROM users WHERE id = '%(uid)s'::uuid) IS DISTINCT FROM before_password THEN
    RAISE EXCEPTION 'password changed unexpectedly';
  END IF;
  INSERT INTO res VALUES (n);
END
$body$;
SELECT expired FROM res;
COMMIT;
""" % dict(uid=uid, target=TARGET, matches=MATCHES, source=SOURCE, hash=token_hash, expires=expires_iso)
expired = sql(stmt, readonly=False)
print("recipient=Salim Inn | EMP07 | " + mask(to_email))
print("previous_open_requests_expired=" + expired)
print("expires_at_myt=" + fmt(expires))

safe_name = html.escape(t["name"])
safe_url = html.escape(frontend + "/reset-password#token=" + raw)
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
msg["From"] = formataddr((from_name, from_email))
msg["To"] = to_email
msg["Subject"] = "Reset your PayrollMY password"
msg["Date"] = formatdate(localtime=False)
message_id = make_msgid(domain="payrollmy.com")
msg["Message-ID"] = message_id
msg.set_content("Please use an HTML mail client to reset your PayrollMY password. This link expires in 1 hour.")
msg.add_alternative(body, subtype="html")

captured = {}
original_data = smtp.data
def recording_data(data):
    code, resp = original_data(data)
    captured["code"] = code
    captured["response"] = resp.decode("utf-8", "replace") if isinstance(resp, bytes) else str(resp)
    return code, resp
smtp.data = recording_data

accepted = False
try:
    refused = smtp.send_message(msg, from_addr=from_email, to_addrs=[to_email])
    accepted = not refused and captured.get("code") == 250
except Exception as ex:
    print("send_error=" + type(ex).__name__)
sent_at = datetime.now(timezone.utc)
try:
    smtp.quit()
except Exception:
    pass

response = clean(captured.get("response", ""))
response = response.replace(raw, "[redacted]").replace(token_hash, "[redacted]")
print("sent=" + ("yes" if accepted else "no"))
if accepted:
    print("sent_at_myt=" + fmt(sent_at))
print("message_id=" + message_id)
print("smtp_response=" + clean((str(captured.get("code", "")) + " " + response)))
print("refused_recipients=%d" % (0 if accepted else 1))
if not accepted:
    die("SMTP did not confirm acceptance; do not retry without checking state")
PY
