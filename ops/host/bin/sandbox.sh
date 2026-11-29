#!/usr/bin/env bash
# Pause / resume the Ekoway HitPay sandbox (online-shopping-hitpay-sandbox-*,
# sandbox-payments.ekowayhardware.com) on vps-av1w.
#
#   sandbox.sh status  read-only
#   sandbox.sh stop    mark paused: mute its monitoring, serve a 503 "Sandbox is
#                      paused" page, stop any running sandbox container and set
#                      restart policy "no". Volumes and data are never touched.
#   sandbox.sh start   start db then backend (waiting for health), restore the
#                      Caddy block and monitoring.
#
# Run by .github/workflows/host-ops.yml (mode=sandbox-status|stop|start).
# Output lands in a PUBLIC Actions log: names, states and sizes only.
set -Eeuo pipefail
umask 077
ACTION=${1:-status}
HOST=sandbox-payments.ekowayhardware.com
PREFIX=online-shopping-hitpay-sandbox-
HERE=$(dirname "$(readlink -f "$0")")
# shellcheck source=pause-lib.sh
source "$HERE/pause-lib.sh"
STATE="$PAUSE_REG/sandbox.state"
CADDY_STATE="$PAUSE_REG/sandbox.caddy-block"

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
[[ $EUID -eq 0 ]] || die "must run as root"

containers() {  # db first, then the rest
  docker ps -a --format '{{.Names}}' | grep -E "^${PREFIX}" | sort | awk '/-db$/ {print; next} {rest = rest $0 "\n"} END {printf "%s", rest}' || true
}
rows() {
  local c
  for c in $(containers); do
    printf '  %-40s %-8s restart=%-15s volumes=%s\n' "$c" "$(docker inspect -f '{{.State.Status}}' "$c")" \
      "$(docker inspect -f '{{.HostConfig.RestartPolicy.Name}}' "$c")" \
      "$(docker inspect -f '{{range .Mounts}}{{if eq .Type "volume"}}{{.Name}} {{end}}{{end}}' "$c")"
  done
}
mem() { awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {printf "used %d MB, available %d MB", (t-a)/1024, a/1024}' /proc/meminfo; }

status() {
  pause_sync
  log "sandbox: $([[ -e "$PAUSE_REG/sandbox" ]] && echo "PAUSED since $(pause_since sandbox)" || echo "not paused")"
  log "paused targets: $(pause_list | tr '\n' ' ')"
  log "containers:"; rows
  log "caddy: $(grep -lE "host-ops paused: $HOST" /etc/caddy/Caddyfile /etc/caddy/*.Caddyfile 2>/dev/null | head -n 1 | sed 's/.*/paused page/' || true)"
  log "caddy site block in: $(grep -lE "^[[:space:]]*(https?://)?${HOST//./\\.}(:443)?[[:space:]]*\{" /etc/caddy/Caddyfile /etc/caddy/*.Caddyfile /etc/caddy/*.caddy 2>/dev/null | xargs -r -n1 basename | tr '\n' ' ')"
  log "local probe: $(curl -sk -m 10 --resolve "$HOST:443:127.0.0.1" -o /dev/null -w 'HTTP %{http_code}' "https://$HOST/" 2>/dev/null || echo 'no answer')"
  log "systemd units: $(systemctl list-unit-files --no-legend '*sandbox*' 2>/dev/null | awk '{print $1}' | tr '\n' ' ')"
  log "workflow-monitor: $(wm_muted && echo "muted for $(pause_list | tr '\n' ' ')" || echo 'all checks active')"
  log "workflow-monitor sandbox references:"
  grep -nE 'sandbox|hitpay|4001' "$WM" 2>/dev/null | grep -viE 'pass|token|secret|key=|smtp|auth|@' \
    | sed -E 's/[0-9]{1,3}(\.[0-9]{1,3}){3}/<ip>/g' | cut -c1-200 | sed 's/^/  /' | head -n 20 || true
  log "memory: $(mem)"
}

stop() {
  install -d -m 0700 "$PAUSE_REG"
  [[ -n "$(containers)" ]] || log "no ${PREFIX}* containers found (marking paused anyway)"
  log "--- before"; rows; log "memory: $(mem)"
  pause_set sandbox
  wm_render || { pause_clear sandbox; wm_render || true; die "could not mute workflow-monitor sandbox checks; nothing changed"; }
  local c rc=0
  [[ -s "$STATE" ]] || for c in $(containers); do
    printf '%s %s\n' "$c" "$(docker inspect -f '{{.HostConfig.RestartPolicy.Name}}' "$c")"
  done > "$STATE"
  caddy_block_pause "$HOST" "Sandbox is paused. ekowayhardware.com is not affected." "$CADDY_STATE" || rc=$?
  (( rc == 0 || rc == 2 )) || log "WARNING: Caddy paused page not applied (sandbox stays muted)"
  for c in $(containers | tac); do
    docker update --restart=no "$c" >/dev/null
    if [[ "$(docker inspect -f '{{.State.Running}}' "$c")" == true ]]; then docker stop -t 60 "$c" >/dev/null; log "stopped $c"; fi
  done
  log "--- after"; rows; log "memory: $(mem)"
  log "local probe: $(curl -sk -m 10 --resolve "$HOST:443:127.0.0.1" -o /dev/null -w 'HTTP %{http_code}' "https://$HOST/" 2>/dev/null || echo 'no answer')"
}

start() {
  [[ -n "$(containers)" ]] || die "no ${PREFIX}* containers found"
  local c pol s ok=true
  for c in $(containers); do
    pol=$(awk -v n="$c" '$1==n {print $2}' "$STATE" 2>/dev/null)
    [[ -z "$pol" || "$pol" == no ]] && pol=unless-stopped
    docker update --restart="$pol" "$c" >/dev/null
    docker start "$c" >/dev/null
    for _ in $(seq 1 36); do
      s=$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' "$c")
      [[ "$s" == healthy || "$s" == running ]] && break
      sleep 5
    done
    log "  $c: $s"
    [[ "$s" == healthy || "$s" == running ]] || ok=false
  done
  $ok || die "a sandbox container did not become healthy; still marked paused"
  caddy_block_restore "$HOST" "$CADDY_STATE" || ok=false
  pause_clear sandbox
  wm_render || ok=false
  rm -f "$STATE"
  rows; log "memory: $(mem)"
  $ok
}

case "$ACTION" in
  status) status ;; stop) stop ;; start) start ;;
  *) die "usage: sandbox.sh status|stop|start" ;;
esac
