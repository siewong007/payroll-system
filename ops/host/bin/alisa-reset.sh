#!/usr/bin/env bash
# One-off lookup/reset for the account matching alisa, alissa or elisa.
#   lookup: read-only, masked candidates.
#   apply:  requires the temporary ALISA_RESET_HASH secret (user id + bcrypt hash),
#           re-checks that exactly one clear match exists and is that user,
#           and changes only that user's password_hash.
# Full login emails and the stored hash are returned only encrypted to the
# operator's one-time public key. Nothing is installed on the host.
set -Eeuo pipefail
umask 077

ACTION=${1:-lookup}
case "$ACTION" in
  lookup|apply|verify) ;;
  *) echo "ERROR: unknown action" >&2; exit 1 ;;
esac
[[ $EUID -eq 0 || -n "${ALISA_TEST_PSQL:-}" ]] || { echo "ERROR: must run as root" >&2; exit 1; }

exec python3 - "$ACTION" <<'PY'
import base64, hashlib, hmac, json, os, re, shlex, subprocess, sys, tempfile

action = sys.argv[1]
PUB = """-----BEGIN PUBLIC KEY-----
MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAtWUiiwhezQlE5arUgc2p
rnPvr1Tlgw7rXk62PwWu0ydMEnhZZE9BeASc6vjsmvv4O6JDMVPxDNgngIN0XRWC
iQu5xoDdZetCL0L87w3NcOFRGtj5d9oCiyQYGOVcsi4JooWBGGdtU/Y4Kv6rsxZb
gOK2NyJi+JC8u4jLCfkCMO/PecM+L0oWk9xWWX9uYhlWWjICOw56RSQq6Y8k6Ouu
g6ySmajZScQdoY9vWwEIewTo8z3pIRyiyHz/oiYVAhlLO86R/HKPbiKicWOo+7J7
QMXRcaWhC8PiMKygZ6lyBDXlj9UwjVO5RDXFfxN83IpFA3dlroyLBsmwLn+UtzMv
rN07h2GKigqZOC/30eqKnKNS/z4x5R5cYAIPYYfxqx6n4AFz5kXzgbjLd/mVugTZ
1XNphEQ6MxHNDXtKbxauR04yIgvZ7KOxdF58WwQBFGT51WER2ve8coacQzP94m5S
mZNc2ha+6jQPmihuyPooG0fRmN5ieuGH5WGW+vyq0kfNAgMBAAE=
-----END PUBLIC KEY-----"""

PATTERN = "(alisa|alissa|elisa)"

CANDIDATES = r"""
WITH scoped AS (
  SELECT c.id, c.name FROM companies c
  WHERE lower(c.name) LIKE 'ekoway%' OR lower(btrim(c.name)) = 'salim inn'
),
memberships AS (
  SELECT id AS user_id, company_id FROM users WHERE company_id IS NOT NULL
  UNION
  SELECT user_id, company_id FROM user_companies
),
matched_users AS (
  SELECT u.id FROM users u
  WHERE (u.full_name ~* '(alisa|alissa|elisa)' OR u.email ~* '(alisa|alissa|elisa)')
),
matched_emps AS (
  SELECT e.id FROM employees e
  WHERE (e.full_name ~* '(alisa|alissa|elisa)' OR COALESCE(e.email, '') ~* '(alisa|alissa|elisa)')
),
emp_links AS (
  SELECT me.id AS employee_id, u.id AS user_id
  FROM matched_emps me
  JOIN employees e ON e.id = me.id
  JOIN users u ON u.employee_id = e.id
)
"""

# Employees without an explicit link are matched to a user only by identical email.
LOOKUP = CANDIDATES + r"""
, email_links AS (
  SELECT me.id AS employee_id, u.id AS user_id
  FROM matched_emps me
  JOIN employees e ON e.id = me.id
  JOIN users u ON lower(u.email) = lower(e.email)
  WHERE NOT EXISTS (SELECT 1 FROM emp_links l WHERE l.employee_id = me.id)
),
links AS (
  SELECT * FROM emp_links UNION SELECT * FROM email_links
),
all_users AS (
  SELECT id FROM matched_users
  UNION
  SELECT user_id FROM links
),
user_rows AS (
  SELECT au.id AS key, jsonb_build_object(
    'kind', 'user',
    'user_id', u.id,
    'email', u.email,
    'roles', array_to_string(u.roles, ','),
    'active', u.is_active,
    'deleted', (u.deleted_at IS NOT NULL),
    'archived', (u.archived_at IS NOT NULL),
    'locked', COALESCE(u.login_locked_until > now(), false),
    'must_change_password', u.must_change_password,
    'company', COALESCE((SELECT string_agg(DISTINCT c.name, ' + ' ORDER BY c.name)
                         FROM companies c
                         WHERE c.id IN (SELECT company_id FROM memberships m WHERE m.user_id = u.id)
                            OR c.id IN (SELECT e2.company_id FROM employees e2
                                        WHERE e2.id = u.employee_id
                                           OR e2.id IN (SELECT employee_id FROM links WHERE user_id = u.id))), '-'),
    'in_scope', EXISTS (SELECT 1 FROM memberships m JOIN scoped s ON s.id = m.company_id WHERE m.user_id = u.id)
                OR EXISTS (SELECT 1 FROM links l JOIN employees e3 ON e3.id = l.employee_id
                           JOIN scoped s ON s.id = e3.company_id WHERE l.user_id = u.id),
    'employee_code', COALESCE((SELECT string_agg(DISTINCT e4.employee_number, ',')
                               FROM employees e4
                               WHERE e4.id = u.employee_id
                                  OR e4.id IN (SELECT employee_id FROM links WHERE user_id = u.id)), '-')
  ) AS data
  FROM all_users au JOIN users u ON u.id = au.id
),
orphan_rows AS (
  SELECT e.id AS key, jsonb_build_object(
    'kind', 'employee_without_login',
    'user_id', NULL,
    'email', COALESCE(e.email, ''),
    'roles', '-',
    'active', e.is_active,
    'deleted', (e.deleted_at IS NOT NULL),
    'archived', false,
    'locked', false,
    'must_change_password', false,
    'company', c.name,
    'in_scope', true,
    'employee_code', e.employee_number
  ) AS data
  FROM matched_emps me
  JOIN employees e ON e.id = me.id
  JOIN scoped c ON c.id = e.company_id
  WHERE NOT EXISTS (SELECT 1 FROM links l WHERE l.employee_id = e.id)
)
SELECT COALESCE(jsonb_agg(data ORDER BY user_id), '[]'::jsonb)::text
FROM (SELECT user_id, data FROM (SELECT key AS user_id, data FROM user_rows UNION ALL SELECT key, orphan_rows.data FROM orphan_rows) z
      WHERE (data->>'in_scope')::boolean) q
""" 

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

def clean(v):
    return re.sub(r"[\r\n|]+", " ", str(v))

def mask(email):
    if not email:
        return "-"
    local, sep, domain = email.partition("@")
    return local[:2] + "***" + sep + domain if sep else "***"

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
    print("ENCRYPTED_RESULT:" + ".".join([b(wrapped), b(iv), b(ct), b(mac)]))

uuid_re = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
hash_re = re.compile(r"^\$2[aby]\$12\$[A-Za-z0-9./]{53}$")

target = None
new_hash = None
if action in ("apply", "verify"):
    bundle = os.environ.get("BUNDLE", "")
    path = os.path.join(bundle, "secrets", "ALISA_RESET_HASH")
    if not bundle or not os.path.isfile(path):
        die("temporary reset secret missing")
    with open(path) as f:
        lines = [x.strip() for x in f.read().splitlines() if x.strip()]
    if len(lines) != 2 or not (uuid_re.match(lines[0]) or lines[0] == "salim-inn-EMP07") or not hash_re.match(lines[1]):
        die("temporary reset secret malformed")
    target, new_hash = lines

rows = json.loads(sql(LOOKUP))
print("candidates=%d" % len(rows))
for r in rows:
    print("candidate|%s|company=%s|role=%s|employee=%s|email=%s|active=%s|deleted=%s|locked=%s|must_change_password=%s" % (
        r["kind"], clean(r["company"]), clean(r["roles"]), clean(r["employee_code"]),
        clean(mask(r["email"])), str(r["active"]).lower(), str(r["deleted"]).lower(),
        str(r["locked"]).lower(), str(r["must_change_password"]).lower()))

# A deleted employee with no login account is not a login candidate.
rows = [r for r in rows if not (r["kind"] == "employee_without_login" and r["deleted"])]

unique = (len(rows) == 1 and rows[0]["kind"] == "user" and not rows[0]["deleted"]
          and not rows[0]["archived"] and rows[0]["active"]
          and "super_admin" not in rows[0]["roles"].split(","))

if action == "lookup":
    if unique:
        encrypted({"email": rows[0]["email"], "user_id": rows[0]["user_id"]})
    print("unique_eligible=" + str(unique).lower())
    sys.exit(0)

if not unique:
    die("not exactly one eligible account; nothing changed")
if rows[0]["company"] != "Salim Inn" or rows[0]["employee_code"] != "EMP07" or rows[0]["roles"] != "employee":
    die("matched account is not the confirmed Salim Inn employee; nothing changed")
if target == "salim-inn-EMP07":
    target = rows[0]["user_id"]
if rows[0]["user_id"] != target:
    die("matched account differs from the previously checked account; nothing changed")

if action == "apply":
    # Only the password hash changes. The target was identified by the earlier read-only lookup.
    stmt = """
BEGIN;
DO $body$
DECLARE n integer;
BEGIN
  UPDATE users
     SET password_hash = '%s'
   WHERE id = '%s'::uuid
     AND deleted_at IS NULL
     AND archived_at IS NULL
     AND is_active
     AND NOT ('super_admin' = ANY(roles));
  GET DIAGNOSTICS n = ROW_COUNT;
  IF n <> 1 THEN
    RAISE EXCEPTION 'expected to update one user';
  END IF;
END
$body$;
COMMIT;
""" % (new_hash, target)
    sql(stmt, readonly=False)
    print("updated=1")

stored = json.loads(sql("SELECT jsonb_build_object('email', email, 'user_id', id, 'hash', password_hash)::text FROM users WHERE id = '%s'::uuid" % target))
print("stored_hash_equals_supplied=" + str(hmac.compare_digest(stored["hash"], new_hash)).lower())
encrypted(stored)
PY
