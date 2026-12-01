#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cat >"$tmp/docker" <<'STUB'
#!/usr/bin/env bash
set -eu
printf '%s\n' "$@" > "$QR_ARGUMENTS"
cat "$QR_FIXTURE"
exit "${QR_EXIT:-0}"
STUB
chmod +x "$tmp/docker"
export PATH="$tmp:$PATH" QR_ARGUMENTS="$tmp/args" QR_FIXTURE="$tmp/events"
cat >"$QR_FIXTURE" <<'LOG'
2026-11-30T22:49:59.999999999Z INFO http_request{method=POST uri=/api/attendance/check-in/qr}: request completed status=400 Bad Request
2026-11-30T22:50:00.000000000Z INFO http_request{method=POST uri=/api/attendance/check-in/qr}: request completed status=200 OK
2026-11-30T22:58:00.432100000Z INFO http_request{request_id=fixture-not-for-output method=POST uri=/api/attendance/check-in/qr}: request completed status=400 Bad Request
2026-11-30T22:58:00.500000000Z {"level":"INFO","fields":{"message":"request completed","status":"400 Bad Request"},"span":{"name":"http_request","method":"POST","uri":"/api/attendance/check-in/qr","request_id":"fixture-not-for-output"}}
2026-11-30T22:58:00.600000000Z {"level":"INFO","fields":{"message":"request completed","status":"200 OK"},"spans":[{"name":"http_request","method":"POST","uri":"/api/attendance/check-in/qr-face-id"}]}
2026-11-30T22:58:01.000000000Z INFO http_request{method=POST uri=/api/attendance/check-in/qr-face-id}: request completed status=400 Bad Request
2026-11-30T22:58:02.000000000Z WARN Invalid or expired QR token=fixture-not-for-output
2026-11-30T23:10:00.000000000Z INFO http_request{method=POST uri=/api/attendance/check-in/qr}: request completed status=400 Bad Request
LOG
out=$(bash "$here/bin/qr-audit-counts.sh" 2026-12-01)
grep -Fxq '2026-11-30T22:50:00Z' "$QR_ARGUMENTS"
grep -Fxq '2026-11-30T23:10:00Z' "$QR_ARGUMENTS"
grep -Fq 'log_lines_qr_checkin=3 status200=1 status400=2' <<<"$out"
grep -Fq 'expired_qr_phrase=1' <<<"$out"
if grep -Fq 'fixture-not-for-output' <<<"$out"; then exit 1; fi
if failed=$(QR_EXIT=1 bash "$here/bin/qr-audit-counts.sh" 2026-12-01); then
  echo 'an incomplete collection must fail' >&2
  exit 1
fi
grep -Fq 'log collection failed' <<<"$failed"
if grep -Fq 'log_lines_qr_checkin=' <<<"$failed"; then exit 1; fi
: >"$QR_FIXTURE"
empty=$(bash "$here/bin/qr-audit-counts.sh" 2026-12-01)
grep -Fq 'log_lines_qr_checkin=0 status200=0 status400=0' <<<"$empty"
echo 'QR audit counts tests passed'
