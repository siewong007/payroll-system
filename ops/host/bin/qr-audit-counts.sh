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
    awk -v start="${since%Z}" -v end="${until%Z}" '
      $1 !~ /^20[0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9](\.[0-9]+)?Z$/ { next }
      { stamp = substr($1, 1, 19) }
      stamp < start || stamp >= end { next }
      /request completed/ && /method=POST([[:space:]}]|$)/ && /uri=\/api\/attendance\/check-in\/qr([[:space:]}]|$)/ {
        total++
        if (match($0, /status=[1-5][0-9][0-9]([[:space:]}]|$)/)) by_status[substr($0, RSTART + 7, 3)]++
      }
      /Invalid or expired QR/ { expired_phrase++ }
      END {
        printf "log_lines_qr_checkin=%d status200=%d status400=%d status401=%d status403=%d status409=%d status429=%d expired_qr_phrase=%d\n",
          total, by_status[200], by_status[400], by_status[401], by_status[403], by_status[409], by_status[429], expired_phrase
      }
    '
); then
  printf '%s\n' "$counts"
else
  echo 'backend QR counts unavailable (log collection failed)'
  exit 1
fi
