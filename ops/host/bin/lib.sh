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
    v=$(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' <<<"$v")
    [[ -n "$v" ]] && { printf '%s' "$v"; return 0; }
  done
  return 1
}

# ho_mail SUBJECT  (body on stdin). Never fails the caller.
ho_mail() {
  local subject=$1 to from body
  body=$(cat)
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
  {
    printf 'To: %s\n' "$to"
    [[ -n "$from" ]] && printf 'From: %s\n' "$from"
    printf 'Subject: [%s] %s\n' "$(hostname)" "$subject"
    printf 'Content-Type: text/plain; charset=UTF-8\n'
    printf 'Auto-Submitted: auto-generated\n\n'
    printf '%s\n\n' "$body"
    printf -- '-- \nhost-ops on %s, %s (MYT)\n' "$(hostname)" "$(TZ=Asia/Kuala_Lumpur date '+%a %d %b %Y %H:%M')"
  } | "${mail_cmd[@]}" >/dev/null 2>&1 || ho_log WARN "mail command failed: $subject"
  return 0
}

# ho_ping SLUG [fail|start]. healthchecks.io ping-key URLs auto-create checks.
ho_ping() {
  local slug=$1 kind=${2:-} key url
  key=$(ho_secret HC_PING_KEY) || return 0
  [[ "$slug" =~ ^[a-z0-9-]+$ ]] || return 0
  url="https://hc-ping.com/${key}/${slug}"
  [[ -n "$kind" ]] && url="$url/$kind"
  curl -fsS -m 10 --retry 3 --retry-delay 2 -o /dev/null --proto =https "$url?create=1" 2>/dev/null \
    || ho_log WARN "healthchecks ping failed for $slug"
  return 0
}

ho_myt() { TZ=Asia/Kuala_Lumpur date '+%a %d %b %Y, %H:%M MYT'; }
