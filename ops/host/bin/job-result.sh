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
# Jobs of a stack that is paused on purpose (Host ops staging-stop /
# sandbox-stop, registry in $HOST_OPS_STATE/paused) neither mail nor ping
# healthchecks.io: a failing or silent job there is expected, not an alert.
target=""
case "$slug" in
  saliminn-staging-*) target=staging ;;
  *hitpay-sandbox*) target=sandbox ;;
esac
if [[ -n "$target" ]]; then
  if [[ -e "$HOST_OPS_STATE/paused/$target" ]] \
     || [[ "$target" == staging && -e "${HOST_OPS_STAGING_MARKER:-/opt/saliminn-staging/PAUSED}" ]]; then
    ho_log INFO "$unit finished (${SERVICE_RESULT:-unknown}) while $target is paused; no mail or heartbeat"
    exit 0
  fi
fi
hc=true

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

tmpd=$(mktemp -d)
trap 'rm -rf -- "$tmpd"' EXIT

if $ok; then
  if $hc; then ho_ping "$slug"; fi
  ho_mark_success "$slug"
  if [[ -f "$state" ]]; then
    since=$(sed -n 's/^since=//p' "$state")
    rm -f "$state"
    since_txt=$(TZ=Asia/Kuala_Lumpur date -d "@${since:-$now}" '+%d %b %H:%M MYT' 2>/dev/null || echo unknown)
    printf 'ok|%s|Succeeding again (had been failing since %s)|%s\n' "$unit" "$since_txt" "$(ho_last_success "$slug" || true)" > "$tmpd/rows"
    printf 'No action needed.\n' > "$tmpd/notes"
    ho_mail_rich "RECOVERED: $unit" ok "$unit recovered" "" "$tmpd/rows" "$tmpd/notes" ""
  fi
  exit 0
fi

if $hc; then ho_ping "$slug" fail; fi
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
  since_txt=$(TZ=Asia/Kuala_Lumpur date -d "@$since" '+%d %b %H:%M MYT')
  printf 'fail|%s|Result %s%s. Failing since %s|%s\n' "$unit" "$result" \
    "${code:+ ($code${status:+, status $status})}" "$since_txt" "$(ho_last_success "$slug" || echo 'not seen yet')" > "$tmpd/rows"
  {
    printf 'Check the journal lines below for the cause.\n'
    printf 'Run it again by hand: systemctl start %s\n' "$unit"
    printf 'You will get a reminder every %s h while it keeps failing, and one mail when it recovers.\n' "$((remind / 3600))"
  } > "$tmpd/notes"
  journal_tail > "$tmpd/details"
  ho_mail_rich "$label: $unit" fail "$unit $( [[ $label == FAILED ]] && echo failed || echo 'is still failing')" "" \
    "$tmpd/rows" "$tmpd/notes" "$tmpd/details"
  last_mail=$now
fi
umask 077
printf 'since=%s\nlast_mail=%s\nresult=%s\n' "$since" "$last_mail" "$result" > "$state.tmp" && mv "$state.tmp" "$state"
exit 0
