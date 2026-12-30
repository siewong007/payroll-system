#!/usr/bin/env bash
# Salim Inn duty roster 31 Dec 2026 - 3 Jan 2027 -> date-specific shift overrides.
# Usage: salim-inn-roster.sh preview|apply|verify   (preview/verify read-only; apply backs up then writes idempotently)
set -Eeuo pipefail
umask 077
[[ $EUID -eq 0 || -n "${ROSTER_TEST_PSQL:-}" ]] || { echo "ERROR: must run as root" >&2; exit 1; }
ACTION="${1:-}"
case "$ACTION" in preview|apply|verify) ;; *) echo "ERROR: action must be preview, apply or verify" >&2; exit 1 ;; esac
export ROSTER_ACTION="$ACTION"
exec python3 - <<'PY'
import base64, gzip, hashlib, hmac, json, os, shlex, subprocess, sys, tempfile
from datetime import datetime, timezone

ACTION = os.environ["ROSTER_ACTION"]
PUB = """-----BEGIN PUBLIC KEY-----
MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEA0LHofZ6yxgY5ydUyJEB3
zcdQ4eT7bftKhmaOMmBLcgEQ0lo3QiDVkO6LGYro8/jP2jKSdxLhRmBsj8hliRja
G+/ie8Ptzb2bjVFqt2iHWH8AVRuxpyxC4qrGJWHiILv83dfozPsvTkOLG2LDeDx+
jdBikdH58nUWQ6lljgdYpVp/vPDQdE4RQv6J3CzBxGiVjpXO6QRs6hWwkFVSRVqq
//avrniNU7bJHQUdNZl8VsssVNM6hxA/BZzL+r/batPlRMASAz729kmtKAHtTFa9
mBgGQYNXFh/das7CrfW4UpZt7pHQyJNMXp40tN33SM9+Zb4JEEGXcpdQ2CDE3yod
AweBCWvhhTk1XAluOlcim/8xmXyYpKP2xoze+jLfkIErei8ENfkOhBNJ/lWgx/9F
FyRVkC5sr/E3iYbYzDXpprACTK1+aSrmw8tx2tQMKduM+CRhF95BpTkFqIjwVSlI
ktslro0KTJ6FR/c3RjfOqhJj3nk1oUMJapdmEEFL+qQFAgMBAAE=
-----END PUBLIC KEY-----"""

MAP = [
    ("EMP01", "Siow", "siow"),
    ("EMP03", "Rowes", "rowes"),
    ("EMP08", "Morgan", "morgan"),
    ("EMP06", "Mahathir", "mahathir"),
    ("EMP009", "Shally", "shally"),
    ("EMP04", "Rurin", "rurin"),
    ("EMP07", "Alisa", "alisa"),
    ("EMP05", "Ranny", "ranny"),
]
# (date, code, kind, start, end, roster label)
PLAN = [
 ("2026-12-31","EMP009","work","07:00","14:30","7am- 2.30pm (2.30-3)"),
 ("2026-12-31","EMP03","work","15:00","22:30","3pm - 10.30pm"),
 ("2026-12-31","EMP06","work","22:30","06:00","10.30pm- 6am"),
 ("2026-12-31","EMP08","work","23:30","07:00","11.30pm- 7am"),
 ("2026-12-31","EMP01","off",None,None,"OFF"),
 ("2026-12-31","EMP04","work","06:00","14:30","6am - 2.30pm"),
 ("2026-12-31","EMP07","off",None,None,"AL25"),
 ("2026-12-31","EMP05","work","09:00","17:30","9am - 5.30pm"),
 ("2027-01-01","EMP01","work","07:00","14:30","7am - 2.30pm (2.30-3)"),
 ("2027-01-01","EMP009","work","15:00","22:30","3pm - 10.30pm"),
 ("2027-01-01","EMP08","work","22:30","06:00","10.30pm - 6am"),
 ("2027-01-01","EMP06","work","23:30","07:00","11.30pm - 7am"),
 ("2027-01-01","EMP03","off",None,None,"PH"),
 ("2027-01-01","EMP04","work","06:00","14:30","6am - 2.30pm"),
 ("2027-01-01","EMP07","work","08:00","16:30","8am - 4.30pm"),
 ("2027-01-01","EMP05","off",None,None,"PH"),
 ("2027-01-02","EMP01","work","07:00","14:30","7am - 2.30pm (2.30-3)"),
 ("2027-01-02","EMP009","work","15:00","22:30","3pm - 10.30pm"),
 ("2027-01-02","EMP06","work","22:30","06:00","10.30pm - 6am"),
 ("2027-01-02","EMP03","work","23:30","07:00","11.30pm - 7am"),
 ("2027-01-02","EMP08","off",None,None,"OFF"),
 ("2027-01-02","EMP04","work","06:00","14:30","6am - 2.30pm"),
 ("2027-01-02","EMP07","off",None,None,"OFF"),
 ("2027-01-02","EMP05","work","09:00","17:30","9am - 5.30pm"),
 ("2027-01-03","EMP01","work","07:00","14:30","7am- 2.30pm (2.30-3)"),
 ("2027-01-03","EMP009","work","15:00","22:30","3pm - 10.30pm"),
 ("2027-01-03","EMP08","work","22:30","06:00","10.30pm- 6am"),
 ("2027-01-03","EMP06","work","23:30","07:00","11.30pm- 7am"),
 ("2027-01-03","EMP03","off",None,None,"OFF"),
 ("2027-01-03","EMP04","off",None,None,"OFF"),
 ("2027-01-03","EMP07","work","08:00","16:30","8am - 4.30pm"),
 ("2027-01-03","EMP05","work","06:00","14:30","6am - 2.30pm"),
]
GRACE = 15
D1, D2 = "2026-12-31", "2027-01-03"

def die(msg):
    print("ERROR: " + msg, file=sys.stderr)
    sys.exit(1)

def run(cmd, data=b""):
    p = subprocess.run(cmd, input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return None if p.returncode != 0 else p.stdout

def sql(statement, readonly=True):
    opts = "-c statement_timeout=120000 -c lock_timeout=5000"
    if readonly:
        opts += " -c default_transaction_read_only=on"
    test = os.environ.get("ROSTER_TEST_PSQL")
    if test:
        cmd, env = shlex.split(test) + ["-X", "-q", "-At", "-v", "ON_ERROR_STOP=1", "-f", "-"], dict(os.environ, PGOPTIONS=opts)
    else:
        cmd, env = ["docker", "exec", "-i", "-e", "PGOPTIONS=" + opts, "payroll-db", "sh", "-c",
             'psql -X -q -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -v ON_ERROR_STOP=1 -f -'], None
    p = subprocess.run(cmd, input=statement.encode(), stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    if p.returncode != 0:
        err = p.stderr.decode(errors="replace").strip()
        if os.environ.get("ROSTER_TEST_PSQL"):
            open("/workspace/pm22/last.sql", "w").write(statement)
        die("database statement failed: " + (err if err else "unknown"))
    return p.stdout.decode().strip()

def encrypted(obj):
    data = json.dumps(obj, default=str).encode()
    with tempfile.TemporaryDirectory() as d:
        pub = os.path.join(d, "pub.pem")
        with open(pub, "w") as f:
            f.write(PUB + "\n")
        secret = os.urandom(64)
        iv = os.urandom(16)
        ct = run(["openssl", "enc", "-aes-256-cbc", "-K", secret[:32].hex(), "-iv", iv.hex()], data)
        wrapped = run(["openssl", "pkeyutl", "-encrypt", "-pubin", "-inkey", pub,
                       "-pkeyopt", "rsa_padding_mode:oaep", "-pkeyopt", "rsa_oaep_md:sha256"], secret)
        if ct is None or wrapped is None:
            die("could not encrypt result")
        mac = hmac.new(secret[32:], iv + ct, hashlib.sha256).digest()
    b = lambda x: base64.b64encode(x).decode()
    return "ENCRYPTED_RESULT:" + ".".join([b(wrapped), b(iv), b(ct), b(mac)])

def q(s):
    return "'" + str(s).replace("'", "''") + "'"

CODES = ",".join(q(c) for c, _, _ in MAP)
PLAN_VALUES = ",\n".join(
    "(%s::date, %s, %s, %s::time, %s::time, %s)" % (q(d), q(c), q(k), q(s) if s else "NULL", q(e) if e else "NULL", q(l))
    for d, c, k, s, e, l in PLAN)

BASE = f"""
co AS (SELECT id FROM companies WHERE lower(btrim(name)) = 'salim inn' AND is_active),
allemp AS (
  SELECT e.id, e.company_id, e.employee_number AS code, btrim(e.full_name) AS name,
         (e.is_active = TRUE AND e.deleted_at IS NULL AND e.archived_at IS NULL
          AND (e.date_resigned IS NULL OR e.date_resigned >= (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date)) AS active
  FROM employees e JOIN co ON co.id = e.company_id
),
plan AS (SELECT * FROM (VALUES
{PLAN_VALUES}
) v(work_date, code, kind, st, en, label)),
tgt AS (SELECT a.* FROM allemp a WHERE a.code IN ({CODES}) AND a.active)
"""

STATE = f"""BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
WITH {BASE}
SELECT jsonb_build_object(
 'at', to_char(now() AT TIME ZONE 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:MI:SS'),
 'today', (now() AT TIME ZONE 'Asia/Kuala_Lumpur')::date,
 'company_count', (SELECT count(*) FROM co),
 'employees', COALESCE((SELECT jsonb_agg(jsonb_build_object('code', code, 'name', name, 'active', active) ORDER BY code, name) FROM allemp), '[]'::jsonb),
 'dated', COALESCE((SELECT jsonb_agg(jsonb_build_object('code', a.code, 'date', s.work_date, 'active', s.is_active,
      'open', s.is_open, 'start', to_char(s.start_time,'HH24:MI'), 'end', to_char(s.end_time,'HH24:MI'),
      'grace', s.grace_minutes, 'template', s.shift_template_id IS NOT NULL) ORDER BY s.work_date, a.code)
    FROM employee_dated_shifts s JOIN allemp a ON a.id = s.employee_id
    WHERE s.work_date BETWEEN DATE '2026-12-28' AND DATE '2027-01-10'), '[]'::jsonb),
 'off_days', COALESCE((SELECT jsonb_agg(jsonb_build_object('code', a.code, 'date', o.work_date) ORDER BY o.work_date, a.code)
    FROM employee_shift_off_days o JOIN allemp a ON a.id = o.employee_id
    WHERE o.work_date BETWEEN DATE '2026-12-28' AND DATE '2027-01-10'), '[]'::jsonb),
 'effective', COALESCE((SELECT jsonb_agg(jsonb_build_object('code', t.code, 'date', d::date,
      'is_active', f.is_active, 'is_day_off', f.is_day_off, 'is_open', f.is_open,
      'start', to_char(f.start_time,'HH24:MI'), 'end', to_char(f.end_time,'HH24:MI'), 'grace', f.grace_minutes,
      'off_once', f.off_once, 'override', f.has_date_override,
      'enrolled', public.attendance_enrolled(t.id)) ORDER BY d, t.code)
    FROM tgt t CROSS JOIN generate_series(DATE '2026-12-28', DATE '2027-01-03', INTERVAL '1 day') d
    LEFT JOIN LATERAL public.effective_employee_shift(t.id, d::date) f ON TRUE), '[]'::jsonb),
 'weekly', COALESCE((SELECT jsonb_agg(jsonb_build_object('code', a.code, 'dow', w.day_of_week, 'from', w.effective_from,
      'active', w.is_active, 'off', w.is_day_off) ORDER BY a.code, w.effective_from, w.day_of_week)
    FROM employee_work_schedules w JOIN allemp a ON a.id = w.employee_id), '[]'::jsonb),
 'outside_md5', jsonb_build_object(
    'dated', (SELECT md5(COALESCE(string_agg(s::text, '|' ORDER BY s.employee_id, s.work_date), '')) FROM employee_dated_shifts s
              WHERE NOT (s.work_date BETWEEN DATE '{D1}' AND DATE '{D2}' AND s.employee_id IN (SELECT id FROM tgt))),
    'off', (SELECT md5(COALESCE(string_agg(o::text, '|' ORDER BY o.id), '')) FROM employee_shift_off_days o
              WHERE NOT (o.work_date BETWEEN DATE '{D1}' AND DATE '{D2}' AND o.employee_id IN (SELECT id FROM tgt))),
    'weekly', (SELECT md5(COALESCE(string_agg(w::text, '|' ORDER BY w::text), '')) FROM employee_work_schedules w),
    'attendance', (SELECT md5(COALESCE(string_agg(r::text, '|' ORDER BY r.id), '')) FROM attendance_records r),
    'leave', (SELECT md5(COALESCE(string_agg(l::text, '|' ORDER BY l.id), '')) FROM leave_requests l)
 ),
 'counts', jsonb_build_object(
    'dated_total', (SELECT count(*) FROM employee_dated_shifts),
    'off_total', (SELECT count(*) FROM employee_shift_off_days)),
 'backup_tables', COALESCE((SELECT jsonb_agg(table_name ORDER BY table_name) FROM information_schema.tables
    WHERE table_schema = 'ops_backup' AND table_name LIKE 'salim_roster_%'), '[]'::jsonb)
)::text;
COMMIT;
"""

def check_mapping(st):
    problems = []
    if st["company_count"] != 1:
        problems.append("expected exactly one active Salim Inn company, found %s" % st["company_count"])
    report = []
    for code, rname, token in MAP:
        by_code = [e for e in st["employees"] if e["code"] == code and e["active"]]
        by_name = [e for e in st["employees"] if e["active"] and token in e["name"].lower()]
        ok = len(by_code) == 1 and len(by_name) == 1 and by_name[0]["code"] == code and token in by_code[0]["name"].lower()
        if not ok:
            problems.append("%s (%s): code matches %d active, name matches %d active (%s)" % (
                rname, code, len(by_code), len(by_name), ",".join(e["code"] for e in by_name)))
        report.append({"roster_name": rname, "code": code, "db_name": by_code[0]["name"] if len(by_code) == 1 else None, "ok": ok})
    return report, problems

def plan_changes(st):
    dated = {(x["code"], x["date"]): x for x in st["dated"]}
    offs = {(x["code"], x["date"]) for x in st["off_days"]}
    out = []
    for d, c, k, s, e, l in PLAN:
        cur_d = dated.get((c, d))
        cur_o = (c, d) in offs
        acts = []
        if k == "off":
            if not cur_o:
                acts.append("insert off day")
        else:
            if cur_o:
                acts.append("remove off day")
            same = bool(cur_d) and cur_d["active"] and not cur_d["open"] and cur_d["start"] == s and cur_d["end"] == e and cur_d["grace"] == GRACE and not cur_d["template"]
            if not same:
                acts.append("replace dated shift" if cur_d else "insert dated shift")
        out.append({"date": d, "code": c, "kind": k, "want": l if k == "off" else "%s-%s" % (s, e), "label": l,
                    "current_dated": cur_d, "current_off": cur_o, "actions": acts or ["none (already matches)"]})
    return out

def verify(st):
    eff = {(x["code"], x["date"]): x for x in st["effective"]}
    rows, bad = [], 0
    for d, c, k, s, e, l in PLAN:
        f = eff.get((c, d))
        if f is None or f["is_active"] is not True:
            ok = False
        elif k == "off":
            ok = f["is_day_off"] is True and f["off_once"] is True
        else:
            ok = (not f["is_day_off"]) and (not f["is_open"]) and f["start"] == s and f["end"] == e and f["override"] is True
        bad += 0 if ok else 1
        # job inputs
        if ok and k == "work":
            overnight = e <= s
            end_h, end_m = int(e[:2]), int(e[3:])
            close_min = end_h * 60 + end_m + 240 + (1440 if overnight else 0)
            job = {"auto_absent_1230": s < "12:30", "late_shift_absent_pass": s >= "12:30",
                   "auto_close_at": "%02d:%02d%s" % ((close_min // 60) % 24, close_min % 60, " (+1 day)" if close_min >= 1440 and not overnight else (" (+2 days)" if close_min >= 2880 else "")),
                   "personal_shift": True}
        elif ok:
            job = {"auto_absent": "never (rest day)"}
        else:
            job = None
        rows.append({"date": d, "code": c, "roster": l, "effective": f, "ok": ok, "jobs": job})
    return rows, bad

def emit(obj):
    print(encrypted(obj))

st = json.loads(sql(STATE, readonly=True))
mapping, problems = check_mapping(st)
changes = plan_changes(st)
result = {"action": ACTION, "state_at": st["at"], "today": st["today"], "mapping": mapping, "mapping_problems": problems,
          "planned": changes, "dated_28_to_10": st["dated"], "off_days_28_to_10": st["off_days"],
          "effective_before": st["effective"], "weekly": st["weekly"], "outside_md5_before": st["outside_md5"],
          "counts_before": st["counts"], "backup_tables": st["backup_tables"]}

if ACTION in ("preview", "verify"):
    rows, bad = verify(st)
    result["readback"] = rows
    result["readback_mismatches"] = bad
    todo = sum(1 for c in changes if c["actions"] != ["none (already matches)"])
    print("action=%s mapping_ok=%s planned_changes=%d readback_mismatches=%d" % (ACTION, not problems, todo, bad))
    emit(result)
    if problems:
        sys.exit(2)
    sys.exit(0)

# ---- apply ----
if problems:
    result["aborted"] = "mapping not verified"
    print("action=apply mapping_ok=False aborted")
    emit(result)
    sys.exit(2)
if str(st["today"]) > D1:
    result["aborted"] = "31 Dec 2026 is in the past; the app would refuse this edit"
    print("action=apply aborted=past_date")
    emit(result)
    sys.exit(2)

stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
dump_info = "skipped (test mode)"
if not os.environ.get("ROSTER_TEST_PSQL"):
    bdir = "/opt/payroll/backups"
    if not os.path.isdir(bdir):
        die("backup directory missing")
    dump = os.path.join(bdir, "salim-roster-pre-load-%s.dump" % stamp)
    with open(dump, "wb") as f:
        p = subprocess.run(["docker", "exec", "payroll-db", "sh", "-c",
            'pg_dump --format=custom --no-owner --no-acl -U "${POSTGRES_USER:-postgres}" "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}"'],
            stdout=f, stderr=subprocess.PIPE)
    os.chmod(dump, 0o600)
    if p.returncode != 0 or os.path.getsize(dump) == 0:
        die("pg_dump failed")
    with open(dump, "rb") as f:
        chk = subprocess.run(["docker", "exec", "-i", "payroll-db", "pg_restore", "--list"], stdin=f, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    if chk.returncode != 0:
        die("pg_dump file does not list")
    dump_info = "%s (%d bytes)" % (dump, os.path.getsize(dump))

T_DATED = "ops_backup.salim_roster_dated_%s" % stamp.lower().replace("t", "_").replace("z", "")
T_OFF = "ops_backup.salim_roster_off_%s" % stamp.lower().replace("t", "_").replace("z", "")
T_WK = "ops_backup.salim_roster_weekly_%s" % stamp.lower().replace("t", "_").replace("z", "")

APPLY = f"""BEGIN;
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '120s';
CREATE SCHEMA IF NOT EXISTS ops_backup;
REVOKE ALL ON SCHEMA ops_backup FROM PUBLIC;
CREATE TEMP TABLE res (k text, v jsonb) ON COMMIT DROP;
CREATE TEMP TABLE t_co ON COMMIT DROP AS SELECT id FROM companies WHERE lower(btrim(name)) = 'salim inn' AND is_active;
CREATE TEMP TABLE t_tgt ON COMMIT DROP AS WITH {BASE} SELECT id FROM tgt;
DO $g$ BEGIN
  IF (SELECT count(*) FROM t_co) <> 1 OR (SELECT count(*) FROM t_tgt) <> 8 THEN
    RAISE EXCEPTION 'company or target staff check failed';
  END IF;
END $g$;
CREATE TABLE {T_DATED} AS WITH {BASE}
  SELECT s.*, a.code AS backup_code, now() AS backed_up_at FROM employee_dated_shifts s JOIN tgt a ON a.id = s.employee_id
  WHERE s.work_date BETWEEN DATE '2026-12-28' AND DATE '2027-01-03';
CREATE TABLE {T_OFF} AS WITH {BASE}
  SELECT o.*, a.code AS backup_code, now() AS backed_up_at FROM employee_shift_off_days o JOIN tgt a ON a.id = o.employee_id
  WHERE o.work_date BETWEEN DATE '2026-12-28' AND DATE '2027-01-03';
CREATE TABLE {T_WK} AS WITH {BASE}
  SELECT w.*, a.code AS backup_code, now() AS backed_up_at FROM employee_work_schedules w JOIN tgt a ON a.id = w.employee_id;
INSERT INTO res SELECT 'backup_rows', jsonb_build_object('dated', (SELECT count(*) FROM {T_DATED}),
  'off', (SELECT count(*) FROM {T_OFF}), 'weekly', (SELECT count(*) FROM {T_WK}));
WITH {BASE},
lk AS (SELECT e.id FROM employees e WHERE e.id IN (SELECT id FROM tgt) FOR UPDATE),
del_off AS (
  DELETE FROM employee_shift_off_days o USING plan p, tgt t
  WHERE p.kind = 'work' AND t.code = p.code AND o.employee_id = t.id AND o.work_date = p.work_date
    AND o.company_id = t.company_id
  RETURNING o.id),
ins_shift AS (
  INSERT INTO employee_dated_shifts (company_id, employee_id, work_date, is_active, is_open, start_time, end_time,
                                     grace_minutes, shift_template_id, created_by)
  SELECT t.company_id, t.id, p.work_date, TRUE, FALSE, p.st, p.en, {GRACE}, NULL, NULL
  FROM plan p JOIN tgt t ON t.code = p.code WHERE p.kind = 'work'
  ON CONFLICT (employee_id, work_date) DO UPDATE
  SET is_active = EXCLUDED.is_active, is_open = EXCLUDED.is_open, start_time = EXCLUDED.start_time,
      end_time = EXCLUDED.end_time, grace_minutes = EXCLUDED.grace_minutes,
      shift_template_id = EXCLUDED.shift_template_id, created_by = EXCLUDED.created_by
  WHERE (employee_dated_shifts.is_active, employee_dated_shifts.is_open, employee_dated_shifts.start_time,
         employee_dated_shifts.end_time, employee_dated_shifts.grace_minutes, employee_dated_shifts.shift_template_id)
        IS DISTINCT FROM (EXCLUDED.is_active, EXCLUDED.is_open, EXCLUDED.start_time, EXCLUDED.end_time,
                          EXCLUDED.grace_minutes, EXCLUDED.shift_template_id)
  RETURNING employee_id, work_date),
ins_off AS (
  INSERT INTO employee_shift_off_days (company_id, employee_id, work_date, created_by)
  SELECT t.company_id, t.id, p.work_date, NULL
  FROM plan p JOIN tgt t ON t.code = p.code
  WHERE p.kind = 'off' AND t.id IN (SELECT id FROM lk)
  ON CONFLICT (employee_id, work_date) DO NOTHING
  RETURNING employee_id, work_date)
INSERT INTO res SELECT 'written', jsonb_build_object('off_days_removed_for_work', (SELECT count(*) FROM del_off),
  'dated_shifts_inserted_or_updated', (SELECT count(*) FROM ins_shift), 'off_days_inserted', (SELECT count(*) FROM ins_off));
WITH {BASE},
bad AS (
  SELECT p.* FROM plan p JOIN tgt t ON t.code = p.code
  LEFT JOIN LATERAL public.effective_employee_shift(t.id, p.work_date) f ON TRUE
  WHERE NOT COALESCE(f.is_active, FALSE)
     OR (p.kind = 'off' AND NOT (f.is_day_off AND f.off_once))
     OR (p.kind = 'work' AND (f.is_day_off OR f.is_open OR f.start_time <> p.st OR f.end_time <> p.en)))
INSERT INTO res SELECT 'post_mismatches', to_jsonb((SELECT count(*) FROM bad));
DO $g$ BEGIN
  IF (SELECT (v)::int FROM res WHERE k = 'post_mismatches') <> 0 THEN
    RAISE EXCEPTION 'read-back mismatch after write; rolled back';
  END IF;
END $g$;
WITH {BASE}, w AS (SELECT v FROM res WHERE k = 'written')
INSERT INTO audit_logs (company_id, user_id, action, entity_type, entity_id, new_values, description)
SELECT (SELECT id FROM co), NULL, 'update', 'employee_dated_shift', NULL,
  jsonb_build_object('source', 'host ops salim-inn-roster-apply', 'period', '{D1}..{D2}', 'written', (SELECT v FROM w),
     'backup_tables', jsonb_build_array('{T_DATED}', '{T_OFF}', '{T_WK}')),
  'Dated shift overrides loaded from Salim Inn duty roster (host ops)'
WHERE ((SELECT v FROM w)->>'dated_shifts_inserted_or_updated')::int + ((SELECT v FROM w)->>'off_days_inserted')::int
    + ((SELECT v FROM w)->>'off_days_removed_for_work')::int > 0;
SELECT jsonb_object_agg(k, v)::text FROM res;
COMMIT;
"""
out = sql(APPLY, readonly=False)
applied = json.loads(out.splitlines()[-1])
after = json.loads(sql(STATE, readonly=True))
rows, bad = verify(after)
result.update({"pg_dump": dump_info, "backup_tables_written": [T_DATED, T_OFF, T_WK], "applied": applied,
               "after": {"dated_28_to_10": after["dated"], "off_days_28_to_10": after["off_days"],
                         "outside_md5": after["outside_md5"], "counts": after["counts"]},
               "outside_unchanged": after["outside_md5"] == st["outside_md5"],
               "readback": rows, "readback_mismatches": bad})
print("action=apply written=%s outside_unchanged=%s readback_mismatches=%d" % (json.dumps(applied.get("written")), after["outside_md5"] == st["outside_md5"], bad))
emit(result)

PY
