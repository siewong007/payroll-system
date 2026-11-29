#!/usr/bin/env bash
# bin/render-mail.py: valid multipart/alternative, escaped HTML, no external assets.
set -Eeuo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
fail() { echo "FAIL: $*" >&2; exit 1; }
out=$(python3 "$here/bin/render-mail.py" <<'JSON'
{"to":"ops@example.com","subject":"[vps-av1w] Test","host":"vps-av1w","headline":"Backup failed",
 "rows":[{"status":"ok","service":"payroll-backup.service","detail":"ok","last_success":"29 Nov 01:30 MYT"},
         {"status":"fail","service":"<script>x</script>","detail":"exit 1","last_success":""}],
 "notes":["Run it again"],"details":"line1\nline2"}
JSON
)
python3 - "$out" <<'PY' || fail "MIME structure"
import email, sys
m = email.message_from_string(sys.argv[1])
assert m.get_content_type() == "multipart/alternative", m.get_content_type()
types = [p.get_content_type() for p in m.walk()][1:]
assert types == ["text/plain", "text/html"], types
html = m.get_payload()[1].get_payload(decode=True).decode()
plain = m.get_payload()[0].get_payload(decode=True).decode()
assert "<script>" not in html and "&lt;script&gt;" in html
for bad in ("http://", "https://", "<img", "<link", "@import", "url("):
    assert bad not in html, bad
assert "Action needed" in html and "FAIL" in html and "#b42318" in html and "#067647" in html
assert "[FAIL] <script>x</script>" in plain and "What to do:" in plain
PY
echo "render-mail tests passed"
