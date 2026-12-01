#!/usr/bin/env bash
# Count only completion statuses for the QR check-in route in the local audit window.
set -euo pipefail

report_day=${1:-$(TZ=Asia/Kuala_Lumpur date +%F)}
if ! since=$(date -u -d "TZ=\"Asia/Kuala_Lumpur\" ${report_day} 06:50:00" +%FT%TZ 2>/dev/null) ||
   ! until=$(date -u -d "TZ=\"Asia/Kuala_Lumpur\" ${report_day} 07:10:00" +%FT%TZ 2>/dev/null); then
  echo 'backend QR counts unavailable (invalid report date)'
  exit 1
fi
printf -- '-- backend QR check-in 06:50–07:10 MYT (%s to %s, end exclusive)\n' "$since" "$until"

# Docker can return partial output on failure. Publish counts only on success,
# and print fixed labels plus totals, never full lines or Docker error details.
if counts=$(
  timeout 30 docker logs --timestamps --since "$since" --until "$until" payroll-backend 2>&1 |
    python3 -c '
import collections
import json
import re
import sys

start, end = sys.argv[1:]
route = "/api/attendance/check-in/qr"
stamp_pattern = re.compile(r"^20[0-9]{2}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?Z$")
pretty_route = re.compile(r"\buri=" + re.escape(route) + r"(?:[\s}]|$)")
pretty_method = re.compile(r"\bmethod=POST(?:[\s}]|$)")
pretty_status = re.compile(r"\bstatus=([1-5][0-9]{2})(?:[\s}]|$)")
counts = collections.Counter()
total = expired = 0

for line in sys.stdin:
    stamp, _, body = line.partition(" ")
    if not stamp_pattern.fullmatch(stamp) or not start <= stamp[:19] < end:
        continue
    if "Invalid or expired QR" in body:
        expired += 1
    if body.startswith("{"):
        try:
            event = json.loads(body)
        except json.JSONDecodeError:
            continue
        if not isinstance(event, dict) or not isinstance(event.get("fields"), dict):
            continue
        fields = event["fields"]
        nested_spans = event.get("spans")
        spans = [event.get("span"), *(nested_spans if isinstance(nested_spans, list) else [])]
        if fields.get("message") != "request completed" or not any(
            isinstance(span, dict) and span.get("uri") == route and span.get("method") == "POST"
            for span in spans
        ):
            continue
        value = str(fields.get("status", ""))
        status = re.match(r"([1-5][0-9]{2})(?:\s|$)", value)
    else:
        if "request completed" not in body or not pretty_route.search(body) or not pretty_method.search(body):
            continue
        status = pretty_status.search(body)
    total += 1
    if status:
        counts[status.group(1)] += 1

print(" ".join([
    f"log_lines_qr_checkin={total}",
    *(f"status{code}={counts[code]}" for code in ("200", "400", "401", "403", "409", "429")),
    f"expired_qr_phrase={expired}",
]))
' "${since%Z}" "${until%Z}"
); then
  printf '%s\n' "$counts"
else
  echo 'backend QR counts unavailable (log collection failed)'
  exit 1
fi
