#!/usr/bin/env bash
# ExecStopPost hook attached (by drop-in) to every monitored systemd job.
#
#   ExecStopPost=-+/opt/host-ops/bin/job-result.sh %n
#
# The "+" runs the hook outside the unit's User= and sandbox (e.g. payroll-watchdog
# runs unprivileged under ProtectSystem=strict), so it can read its config and
# write its state on every unit.
#
# systemd passes $SERVICE_RESULT / $EXIT_CODE / $EXIT_STATUS. This script:
#   1. pings healthchecks.io (success or /fail) when HC_PING_KEY is configured,
#      so a job that stops running at all is caught off-host;
#   2. emails the alert address on a NEW failure, again at most every
#      HOST_OPS_REMIND_SECONDS while it keeps failing, and once on recovery.
set -Euo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

unit=${1:?unit name required}
[[ "$unit" =~ ^[A-Za-z0-9@._-]+$ ]] || exit 0
slug=${unit%.service}
slug=${slug//[^a-zA-Z0-9-]/-}
slug=${slug,,}
remind=${HOST_OPS_REMIND_SECONDS:-21600}

result=${SERVICE_RESULT:-unknown}
code=${EXIT_CODE:-}
status=${EXIT_STATUS:-}
ok=false
if [[ "$result" == "success" ]]; then ok=true; fi

install -d -m 0700 "$HOST_OPS_STATE/jobs"
state="$HOST_OPS_STATE/jobs/$slug.failed"
now=$(date +%s)

journal_tail() {
  journalctl -u "$unit" -n "${HOST_OPS_JOURNAL_LINES:-25}" --no-pager -o short-iso 2>/dev/null \
    | cut -c1-400 || true
}

if $ok; then
  ho_ping "$slug"
  if [[ -f "$state" ]]; then
    since=$(sed -n 's/^since=//p' "$state")
    rm -f "$state"
    ho_mail "RECOVERED: $unit" <<MAIL
$unit is succeeding again as of $(ho_myt).
It had been failing since $(TZ=Asia/Kuala_Lumpur date -d "@${since:-$now}" '+%d %b %H:%M MYT' 2>/dev/null || echo unknown).
MAIL
  fi
  exit 0
fi

ho_ping "$slug" fail
since=$now
last_mail=0
if [[ -f "$state" ]]; then
  since=$(sed -n 's/^since=//p' "$state")
  last_mail=$(sed -n 's/^last_mail=//p' "$state")
fi
[[ "$since" =~ ^[0-9]+$ ]] || since=$now
[[ "$last_mail" =~ ^[0-9]+$ ]] || last_mail=0
send=false
if (( last_mail == 0 || now - last_mail >= remind )); then send=true; fi
if $send; then
  label="FAILED"
  (( last_mail > 0 )) && label="STILL FAILING"
  ho_mail "$label: $unit" <<MAIL
$unit did not succeed at $(ho_myt).
Result: $result ${code:+(code $code${status:+, status $status})}
Failing since: $(TZ=Asia/Kuala_Lumpur date -d "@$since" '+%d %b %H:%M MYT')

You will get a reminder every $((remind / 3600)) h while it keeps failing, and one mail when it recovers.

Last journal lines:
$(journal_tail)
MAIL
  last_mail=$now
fi
umask 077
printf 'since=%s\nlast_mail=%s\nresult=%s\n' "$since" "$last_mail" "$result" > "$state.tmp" && mv "$state.tmp" "$state"
exit 0
