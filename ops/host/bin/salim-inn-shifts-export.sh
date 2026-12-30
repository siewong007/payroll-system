#!/usr/bin/env bash
# Read-only export of Salim Inn shift arrangements (1 Dec 2026 - 31 Jan 2027).
# Only employee code, name, position/department and shift fields are selected.
# The result is encrypted to the operator's one-time public key.
set -Eeuo pipefail
umask 077
[[ $EUID -eq 0 || -n "${ALISA_TEST_PSQL:-}" ]] || { echo "ERROR: must run as root" >&2; exit 1; }

exec python3 - <<'PY'
import base64, gzip, hashlib, hmac, json, os, re, shlex, subprocess, sys, tempfile

PUB = '-----BEGIN PUBLIC KEY-----\nMIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAv7bJS9gbhs2FuMJgqGhI\nhlLucynX2SRiqMZNWn4tThsb5Qe+Z1rDIv+Tj9ZcgsNNT8RFfzK2W5WNaIMeHq9g\nsoU8mp5XEsJ83gw9zFa5LHvB1hGgVhliyQw7AQGYaLf/0dyb/8gf9rz0JeHOmZUV\nGMqlDJXhMw46bWoByaiTAYphjb2CDA4UpiOxgg1iBwt338m6bYiQIklk7Q7pb4bl\nY7DkVeuKScCtdt0GDX4VbAOPpZy4aUfh35QfFzlG6wyeQe4TcW1a6WoJPvFxSC7h\nOG0N3OYStszQIw344GXAgfiudkqiuw7KVyet3lKYcu04IZ1RyzECrjwfLxlKL5+t\nOwIFakskLnBAK8KOaw/ngYv9uITQrNj9Yn7WGIZwXxaoO8JVorN6d5F8It8xB6Ho\nfGRCve0Vr7rdR0cyJxB9wY8fYZaRUqGXR1cRdn1BODzIXi9eVickcSb8q1k0sHj4\nEWr5L0H1fcI+Lo0tpUCCFCPn4Y+GPL5Nr8OkI01xG2NZAgMBAAE=\n-----END PUBLIC KEY-----'
QUERY = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;\nWITH co AS (\n SELECT id FROM companies WHERE lower(btrim(name)) = 'salim inn' AND is_active\n),\nemp AS (\n SELECT e.id, e.employee_number, e.full_name, e.department, e.designation\n FROM employees e JOIN co ON co.id = e.company_id\n WHERE e.is_active = TRUE AND e.deleted_at IS NULL AND e.archived_at IS NULL\n   AND (e.date_resigned IS NULL OR e.date_resigned >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date)\n)\nSELECT jsonb_build_object(\n 'extracted_at', to_char(now() AT TIME ZONE 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:MI:SS'),\n 'company_count', (SELECT count(*) FROM co),\n 'defaults', COALESCE((SELECT jsonb_agg(jsonb_build_object(\n     'name', w.name, 'is_default', w.is_default, 'start', to_char(w.start_time,'HH24:MI'),\n     'end', to_char(w.end_time,'HH24:MI'), 'grace', w.grace_minutes,\n     'break', w.unpaid_break_minutes, 'timezone', w.timezone) ORDER BY w.is_default DESC, w.name)\n   FROM company_work_schedules w JOIN co ON co.id=w.company_id), '[]'::jsonb),\n 'working_days', COALESCE((SELECT jsonb_agg(jsonb_build_object('dow', w.day_of_week, 'working', w.is_working_day) ORDER BY w.day_of_week)\n   FROM working_day_config w JOIN co ON co.id=w.company_id), '[]'::jsonb),\n 'employees', COALESCE((SELECT jsonb_agg(jsonb_build_object(\n     'code', e.employee_number, 'name', e.full_name, 'department', e.department, 'position', e.designation) ORDER BY e.employee_number)\n   FROM emp e), '[]'::jsonb),\n 'weekly', COALESCE((SELECT jsonb_agg(jsonb_build_object(\n     'code', e.employee_number, 'dow', w.day_of_week, 'effective_from', w.effective_from,\n     'start', to_char(w.start_time,'HH24:MI'), 'end', to_char(w.end_time,'HH24:MI'),\n     'grace', w.grace_minutes, 'active', w.is_active, 'off', w.is_day_off, 'open', w.is_open,\n     'template', t.name) ORDER BY e.employee_number, w.effective_from, w.day_of_week)\n   FROM employee_work_schedules w JOIN emp e ON e.id=w.employee_id\n   LEFT JOIN shift_templates t ON t.id=w.shift_template_id\n   WHERE w.company_id IN (SELECT id FROM co)), '[]'::jsonb),\n 'dated', COALESCE((SELECT jsonb_agg(jsonb_build_object(\n     'code', e.employee_number, 'date', s.work_date,\n     'start', to_char(s.start_time,'HH24:MI'), 'end', to_char(s.end_time,'HH24:MI'),\n     'grace', s.grace_minutes, 'active', s.is_active, 'open', s.is_open, 'template', t.name)\n     ORDER BY s.work_date, e.employee_number)\n   FROM employee_dated_shifts s JOIN emp e ON e.id=s.employee_id\n   LEFT JOIN shift_templates t ON t.id=s.shift_template_id\n   WHERE s.company_id IN (SELECT id FROM co) AND s.work_date BETWEEN DATE '2026-12-01' AND DATE '2027-01-31'), '[]'::jsonb),\n 'off_days', COALESCE((SELECT jsonb_agg(jsonb_build_object('code', e.employee_number, 'date', o.work_date)\n     ORDER BY o.work_date, e.employee_number)\n   FROM employee_shift_off_days o JOIN emp e ON e.id=o.employee_id\n   WHERE o.company_id IN (SELECT id FROM co) AND o.work_date BETWEEN DATE '2026-12-01' AND DATE '2027-01-31'), '[]'::jsonb),\n 'swaps', COALESCE((SELECT jsonb_agg(jsonb_build_object(\n     'requester_code', a.employee_number, 'requester_name', a.full_name, 'requester_date', s.requester_work_date,\n     'target_code', b.employee_number, 'target_name', b.full_name, 'target_date', s.target_work_date,\n     'status', s.status) ORDER BY s.requester_work_date, a.employee_number)\n   FROM shift_swaps s\n   JOIN employees a ON a.id=s.requester_employee_id\n   JOIN employees b ON b.id=s.target_employee_id\n   WHERE s.company_id IN (SELECT id FROM co)\n     AND (s.requester_work_date BETWEEN DATE '2026-12-01' AND DATE '2027-01-31'\n       OR s.target_work_date BETWEEN DATE '2026-12-01' AND DATE '2027-01-31')), '[]'::jsonb),\n 'mismatched_weekly', (SELECT count(*) FROM employee_work_schedules w JOIN emp e ON e.id=w.employee_id\n     WHERE w.company_id NOT IN (SELECT id FROM co))\n)::text;\nCOMMIT;\n"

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

data = json.loads(sql(QUERY, readonly=True))
if data["company_count"] != 1:
    die("expected exactly one active Salim Inn company")
print("employees=%d" % len(data["employees"]))
for k in ("weekly", "dated", "off_days", "swaps"):
    print("%s=%d" % (k, len(data[k])))
compressed = base64.b64encode(gzip.compress(json.dumps(data).encode())).decode()
print(encrypted({"gzip": compressed}))
PY
