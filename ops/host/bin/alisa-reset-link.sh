#!/usr/bin/env bash
# One-off: mint a one-hour password reset link for Salim Inn EMP07 (Alisa),
# matching the super-admin "Generate reset link" feature.
# No email is sent and the current password is unchanged.
# The link is returned only encrypted to the operator's one-time public key.
set -Eeuo pipefail
umask 077
[[ $EUID -eq 0 || -n "${ALISA_TEST_PSQL:-}" ]] || { echo "ERROR: must run as root" >&2; exit 1; }

exec python3 - <<'PY'
import base64, hashlib, hmac, json, os, re, shlex, subprocess, sys, tempfile

PUB = '-----BEGIN PUBLIC KEY-----\nMIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAtR6cSBk+7AEA4RbVDafu\nTFpuus0RCoFCb+6/AAfFbxxCh8wgEbXrv+CsKzq+qMcPdq+yhfAFKj255wS3qJpY\nfIR/2Z1Rerb2AZhjdbQnA2ukwT9jFvEDSEGPLB5VKqfvmrm+RpyWN5UWc1UFw46l\n5gFCY1aikw/2bonqh3s2eqo8yVEw47yH7bPuyVS3VgqhflRLQzTLup4FzbzaKuoZ\nmAnwiMGXXtkUoQ7jOjCKJBwpXA/H3bOJKxsjv0DsqwP2OHnv/O3e0zkrFOLKWxnN\nn8tZ7KKPNIiGulLS6rkw0IYxtTqz1YBs6ac9UxRxzTfLld+tWqq8ojora5hWzCOW\nqp/MOoK3Y70/IJSVyPxVhg4FqqhWKV7j6WeDCS1Uf5vuIyC6dL2K/eqJ/Auj8D6T\nwPXQ7DcetWIwcWkwue6TktfEBaKKpnuBkrWLPPWHc4pu/wRaD+BagoZ0yKQaP9wS\n+9H5Fr/l8Rfy0+QhwvePPVTm3bAGM/3NCYHtv+y+3s/nAgMBAAE=\n-----END PUBLIC KEY-----'

def die(msg):
    print("ERROR: " + msg, file=sys.stderr)
    sys.exit(1)

def run(cmd, data=b""):
    p = subprocess.run(cmd, input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode != 0:
        return None
    return p.stdout

def sql(statement, readonly=True):
    opts = "-c statement_timeout=60000 -c lock_timeout=5000"
    if readonly:
        opts += " -c default_transaction_read_only=on"
    test = os.environ.get("ALISA_TEST_PSQL")
    if test:
        env = dict(os.environ, PGOPTIONS=opts)
        cmd = shlex.split(test) + ["-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", "-f", "-"]
    else:
        env = None
        cmd = ["docker", "exec", "-i", "-e", "PGOPTIONS=" + opts, "payroll-db", "sh", "-c",
               'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -v ON_ERROR_STOP=1 -f -']
    p = subprocess.run(cmd, input=statement.encode(), stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    if p.returncode != 0:
        die("database query failed")
    return p.stdout.decode().strip()

def encrypted(obj):
    data = json.dumps(obj).encode()
    with tempfile.TemporaryDirectory() as d:
        pub = os.path.join(d, "pub.pem")
        keyf = os.path.join(d, "key")
        with open(pub, "w") as f:
            f.write(PUB)
        secret = os.urandom(64)
        with open(keyf, "wb") as f:
            f.write(secret)
        iv = os.urandom(16)
        ct = run(["openssl", "enc", "-aes-256-cbc", "-K", secret[:32].hex(), "-iv", iv.hex()], data)
        wrapped = run(["openssl", "pkeyutl", "-encrypt", "-pubin", "-inkey", pub,
                       "-pkeyopt", "rsa_padding_mode:oaep", "-pkeyopt", "rsa_oaep_md:sha256"], secret)
        if ct is None or wrapped is None:
            die("could not encrypt private result")
        mac = hmac.new(secret[32:], iv + ct, hashlib.sha256).digest()
    b = lambda x: base64.b64encode(x).decode()
    return "ENCRYPTED_RESULT:" + ".".join([b(wrapped), b(iv), b(ct), b(mac)])

import uuid
from datetime import datetime, timedelta, timezone

test = os.environ.get("ALISA_TEST_PSQL")
if test:
    frontend = "http://localhost:5173"
else:
    # Read only FRONTEND_URL from the backend configuration.
    env = run(["docker", "inspect", "--format", "{{json .Config.Env}}", "payroll-backend"])
    if env is None:
        die("could not read backend configuration; nothing changed")
    values = [e.split("=", 1)[1] for e in json.loads(env) if e.startswith("FRONTEND_URL=")]
    if len(values) != 1:
        die("backend FRONTEND_URL missing; nothing changed")
    frontend = values[0].strip().rstrip("/")
if not re.fullmatch(r"https://[A-Za-z0-9.-]+(:[0-9]+)?(/[A-Za-z0-9._~/-]*)?", frontend) and not test:
    die("unexpected frontend URL; nothing changed")

target_sql = """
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
found = sql(target_sql).splitlines()
if len(found) != 1 or not re.fullmatch(r"[0-9a-f-]{36}", found[0]):
    die("confirmed account not uniquely found; nothing changed")
uid = found[0]

raw = "rst_%s_%s" % (uuid.uuid4(), uuid.uuid4())
token_hash = hashlib.sha256(raw.encode("utf-8")).hexdigest()
expires = datetime.now(timezone.utc) + timedelta(hours=1)
expires_iso = expires.isoformat()
url = frontend + "/reset-password#token=" + raw
# Encrypt before changing anything, so an encryption failure cannot strand a token.
payload = encrypted({"reset_url": url, "user_id": uid, "expires_at": expires_iso})

stmt = """
BEGIN;
DO $body$
DECLARE
  target_company uuid;
  before_password text;
BEGIN
  SELECT company_id, password_hash INTO target_company, before_password
    FROM users
   WHERE id = '%(uid)s'::uuid
     AND lower(email) = 'alisaabat52@gmail.com'
     AND roles = ARRAY['employee']::varchar[]
     AND is_active AND deleted_at IS NULL AND archived_at IS NULL
   FOR UPDATE;
  IF NOT FOUND THEN
    RAISE EXCEPTION 'target account unavailable';
  END IF;

  UPDATE password_reset_requests
     SET status = 'expired'
   WHERE user_id = '%(uid)s'::uuid AND status IN ('pending', 'approved');

  INSERT INTO password_reset_requests (user_id, status, reset_token_hash, reset_token_expires_at)
  VALUES ('%(uid)s'::uuid, 'approved', '%(hash)s', '%(expires)s'::timestamptz);

  INSERT INTO audit_logs (company_id, user_id, action, entity_type, entity_id, new_values, description)
  VALUES (target_company, NULL, 'password_reset_link_generated', 'auth', '%(uid)s'::uuid,
          jsonb_build_object('expires_at', '%(expires)s', 'source', 'host-ops alisa-reset-link'),
          'Administrator generated a password reset link via host ops');

  IF (SELECT password_hash FROM users WHERE id = '%(uid)s'::uuid) IS DISTINCT FROM before_password THEN
    RAISE EXCEPTION 'password changed unexpectedly';
  END IF;
END
$body$;
COMMIT;
""" % {"uid": uid, "hash": token_hash, "expires": expires_iso}
sql(stmt, readonly=False)

check = sql("""
SELECT count(*)::text
FROM password_reset_requests
WHERE user_id = '%s'::uuid
  AND reset_token_hash = '%s'
  AND status = 'approved'
  AND completed_at IS NULL
  AND reset_token_expires_at > now()
""" % (uid, token_hash))

print("generated=1")
print("email_sent=false")
print("password_changed=false")
print("stored_valid=" + str(check == "1").lower())
print("expires_at_myt=" + expires.astimezone(timezone(timedelta(hours=8))).strftime("%Y-%m-%d %H:%M:%S MYT"))
print(payload)
PY
