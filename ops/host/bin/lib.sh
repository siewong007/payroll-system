#!/usr/bin/env bash
# Shared helpers for the vps-av1w host-ops jobs. Sourced, never executed.
#
# Configuration lives in one file per value under $HOST_OPS_SECRETS (mode 0600,
# written by install.sh from GitHub environment secrets). A missing file means
# the feature is not configured, and every job treats that as "skip", never as
# an error. Nothing here ever prints a secret value.

HOST_OPS_DIR=${HOST_OPS_DIR:-/opt/host-ops}
HOST_OPS_SECRETS=${HOST_OPS_SECRETS:-$HOST_OPS_DIR/secrets}
HOST_OPS_STATE=${HOST_OPS_STATE:-/var/lib/host-ops}
HOST_OPS_MAIL_CMD=${HOST_OPS_MAIL_CMD:-sendmail -t}
HOST_OPS_BIN=${HOST_OPS_BIN:-$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")}

ho_log() {
  local level=$1
  shift
  printf '%s [%s] %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$level" "$*" >&2
  logger -t host-ops "[$level] $*" 2>/dev/null || true
}

# ho_secret NAME -> prints the value (no trailing newline) or returns 1.
ho_secret() {
  local f="$HOST_OPS_SECRETS/$1"
  [[ -r "$f" && -s "$f" ]] || return 1
  # Strip one trailing newline / CR the GitHub UI may add.
  local v
  v=$(<"$f")
  v=${v%$'\r'}
  printf '%s' "$v"
}

ho_has_secret() { [[ -r "$HOST_OPS_SECRETS/$1" && -s "$HOST_OPS_SECRETS/$1" ]]; }

# Alert recipient: explicit ALERT_EMAIL secret, else the MAIL_TO already used by
# the existing workflow-monitor on this host.
ho_alert_email() {
  local v
  if v=$(ho_secret ALERT_EMAIL) && [[ -n "$v" ]]; then
    printf '%s' "$v"
    return 0
  fi
  local f line
  for f in /opt/workflow-monitor/*.env /opt/workflow-monitor/*.conf /opt/workflow-monitor/config \
           /etc/default/workflow-monitor /etc/workflow-monitor.env; do
    [[ -r "$f" ]] || continue
    line=$(grep -m1 -E '^[[:space:]]*(export[[:space:]]+)?MAIL_TO=' "$f" 2>/dev/null || true)
    [[ -n "$line" ]] || continue
    v=${line#*=}
    v=${v%$'\r'}
    v=${v//\"/}
    v=${v//\'/}
    v=$(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' <<<"$v")
    if [[ "$v" =~ ^[^[:space:]@]+@[^[:space:]@]+$ ]]; then
      printf '%s' "$v"
      return 0
    fi
  done
  return 1
}

ho_alert_from() {
  local f line v
  for f in /opt/workflow-monitor/*.env /opt/workflow-monitor/*.conf /opt/workflow-monitor/config \
           /etc/default/workflow-monitor /etc/workflow-monitor.env; do
    [[ -r "$f" ]] || continue
    line=$(grep -m1 -E '^[[:space:]]*(export[[:space:]]+)?MAIL_FROM=' "$f" 2>/dev/null || true)
    [[ -n "$line" ]] || continue
    v=${line#*=}
    v=${v//\"/}
    v=${v//\'/}
    v=$(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' <<<"$v" | tr -d '\r\n')
    [[ -n "$v" ]] && { printf '%s' "$v"; return 0; }
  done
  return 1
}

# ho_mail_rich SUBJECT STATUS HEADLINE INTRO ROWS_FILE NOTES_FILE DETAILS_FILE
#   STATUS     ok | warn | fail ("" = derive from rows)
#   ROWS_FILE  lines "status|service|detail|last success" (status ok/warn/fail/skip/info)
#   NOTES_FILE one action note per line
#   DETAILS    raw text shown in a monospace block
# Any file argument may be "" or missing. Sends multipart/alternative
# (plain text + HTML) through sendmail; falls back to plain text if the
# renderer is unavailable. Never fails the caller.
ho_mail_rich() {
  local subject=$1 status=${2:-} headline=${3:-} intro=${4:-} rows=${5:-} notes=${6:-} details=${7:-}
  local to from json msg
  if ! to=$(ho_alert_email); then
    ho_log WARN "no alert address configured; mail not sent: $subject"
    return 0
  fi
  read -r -a mail_cmd <<<"$HOST_OPS_MAIL_CMD"
  if ! command -v "${mail_cmd[0]}" >/dev/null 2>&1; then
    ho_log WARN "${mail_cmd[0]} not installed; mail not sent: $subject"
    return 0
  fi
  from=$(ho_alert_from || true)
  local host
  host=$(hostname)
  [[ -n "$rows" && -r "$rows" ]] || rows=/dev/null
  [[ -n "$notes" && -r "$notes" ]] || notes=/dev/null
  [[ -n "$details" && -r "$details" ]] || details=/dev/null
  if command -v python3 >/dev/null 2>&1 && command -v jq >/dev/null 2>&1 \
     && json=$(jq -n \
          --arg to "$to" --arg from "$from" --arg subject "[$host] $subject" --arg host "$host" \
          --arg status "$status" --arg headline "$headline" --arg intro "$intro" \
          --rawfile rows "$rows" --rawfile notes "$notes" --rawfile details "$details" \
          '{to:$to, from:$from, subject:$subject, host:$host, status:$status, headline:$headline,
            intro:$intro, details_title:"Details", details:($details|rtrimstr("\n")),
            notes:($notes|split("\n")|map(select(length>0))),
            rows:($rows|split("\n")|map(select(length>0)|split("|")
                  |{status:.[0], service:.[1], detail:(.[2] // ""), last_success:(.[3] // "")}))}') \
     && msg=$(python3 "$HOST_OPS_BIN/render-mail.py" <<<"$json" 2>/dev/null) && [[ -n "$msg" ]]; then
    printf '%s\n' "$msg" | "${mail_cmd[@]}" >/dev/null 2>&1 || ho_log WARN "mail command failed: $subject"
    return 0
  fi
  # Plain-text fallback: scrub CR/LF from headers to prevent SMTP header injection.
  local safe_to safe_from safe_subject safe_host
  safe_to=$(tr -d '\r\n' <<<"$to")
  safe_from=$(tr -d '\r\n' <<<"$from")
  safe_subject=$(tr -d '\r\n' <<<"$subject")
  safe_host=$(tr -d '\r\n' <<<"$host")
  {
    printf 'To: %s\n' "$safe_to"
    [[ -n "$safe_from" ]] && printf 'From: %s\n' "$safe_from"
    printf 'Subject: [%s] %s\nContent-Type: text/plain; charset=UTF-8\nAuto-Submitted: auto-generated\n\n' "$safe_host" "$safe_subject"
    [[ -n "$headline" ]] && printf '%s\n\n' "$headline"
    [[ -n "$intro" ]] && printf '%s\n\n' "$intro"
    tr '|' '\t' < "$rows"
    printf '\n'
    sed 's/^/ - /' "$notes"
    printf '\n'
    cat "$details"
  } | "${mail_cmd[@]}" >/dev/null 2>&1 || ho_log WARN "mail command failed: $subject"
  return 0
}

# ho_mail SUBJECT [STATUS] - body on stdin, shown as the Details block.
ho_mail() {
  local subject=$1 status=${2:-info} tmp
  tmp=$(mktemp)
  cat > "$tmp"
  ho_mail_rich "$subject" "$status" "$subject" "" "" "" "$tmp"
  rm -f "$tmp"
  return 0
}

# Record / read the last successful run of a job (epoch in a state file).
ho_mark_success() { install -d -m 0700 "$HOST_OPS_STATE/jobs"; date +%s > "$HOST_OPS_STATE/jobs/$1.ok"; }
ho_last_success() {
  local f="$HOST_OPS_STATE/jobs/$1.ok" t
  [[ -r "$f" ]] || return 1
  t=$(<"$f")
  [[ "$t" =~ ^[0-9]+$ ]] || return 1
  TZ=Asia/Kuala_Lumpur date -d "@$t" '+%d %b %H:%M MYT'
}

# ho_ping SLUG [fail|start]. healthchecks.io ping-key URLs auto-create checks.
ho_ping() {
  local slug=$1 kind=${2:-} key url escaped_url out code body
  key=$(ho_secret HC_PING_KEY) || return 0
  [[ "$slug" =~ ^[a-z0-9-]+$ ]] || return 0
  url="https://hc-ping.com/${key}/${slug}"
  [[ -n "$kind" ]] && url="$url/$kind"
  url="${url}?create=1"
  escaped_url=${url//\\/\\\\}
  escaped_url=${escaped_url//\"/\\\"}
  out=$(printf 'url = "%s"\n' "$escaped_url" | curl -sS -m 10 --retry 3 --retry-delay 2 --proto =https --proto-redir =https --max-redirs 0 -w '\n%{http_code}' -K - 2>/dev/null || true)
  code=$(tail -n 1 <<<"$out")
  body=$(head -n 1 <<<"$out" | tr -cd 'A-Za-z ()' | cut -c1-40)
  [[ "$code" =~ ^[0-9]{3}$ ]] || code=000
  install -d -m 0700 "$HOST_OPS_STATE/pings" 2>/dev/null || true
  printf '%s %s %s\n' "$code" "${body:-none}" "$(date +%s)" > "$HOST_OPS_STATE/pings/$slug${kind:+-$kind}" 2>/dev/null || true
  [[ "$code" == 200 || "$code" == 201 ]] || ho_log WARN "healthchecks ping for $slug returned HTTP $code"
  return 0
}

ho_myt() { TZ=Asia/Kuala_Lumpur date '+%a %d %b %Y, %H:%M MYT'; }
