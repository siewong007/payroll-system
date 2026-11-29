#!/usr/bin/env bash
# Pause / resume the Salim Inn STAGING stack (staging.saliminn.my) on vps-av1w.
#
#   staging.sh status   read-only: containers, memory, timers, Caddy mode
#   staging.sh stop     final backup -> mute staging timers -> Caddy "paused"
#                       page -> stop containers (restart policy "no", so they
#                       stay down across reboots). Volumes, data, images and
#                       secrets are kept.
#   staging.sh start    undo all of the above and wait for health checks.
#
# Run by .github/workflows/host-ops.yml (mode=staging-status|stop|start).
# Only containers named saliminn-staging-* are ever touched: production
# saliminn, the HitPay sandbox and every other stack are out of scope.
# Output lands in a PUBLIC Actions log: names, states and sizes only.
set -Eeuo pipefail
umask 077

ACTION=${1:-status}
APP_DIR=/opt/saliminn-staging
MARKER="$APP_DIR/PAUSED"                      # read by hotel deploy-staging.yml
STATE_DIR=/var/lib/host-ops/staging-pause
CADDY_FILE=/etc/caddy/Caddyfile
SITE_FILE=/etc/caddy/saliminn-staging.Caddyfile
BACKUP_UNIT=saliminn-staging-backup.service
TIMERS=(saliminn-staging-backup.timer saliminn-staging-backup-health.timer)
# Dependency order for start; stop uses the reverse.
ORDER=(saliminn-staging-db saliminn-staging-backend saliminn-staging-frontend)
PREFIX=saliminn-staging-

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
[[ $EUID -eq 0 ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker missing"

mem_used_mb() { awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {printf "%d", (t-a)/1024}' /proc/meminfo; }
mem_avail_mb() { awk '/^MemAvailable:/ {printf "%d", $2/1024}' /proc/meminfo; }
mem_line() { echo "memory: used $(mem_used_mb) MB, available $(mem_avail_mb) MB of $(awk '/^MemTotal:/ {printf "%d", $2/1024}' /proc/meminfo) MB"; }

# Staging containers = the Compose project of saliminn-staging-db, filtered to
# the staging name prefix (belt and braces against touching anything else).
containers() {
  local proj names
  proj=$(docker inspect -f '{{index .Config.Labels "com.docker.compose.project"}}' saliminn-staging-db 2>/dev/null || true)
  if [[ -n "$proj" ]]; then
    names=$(docker ps -a --filter "label=com.docker.compose.project=$proj" --format '{{.Names}}')
  else
    names=$(docker ps -a --format '{{.Names}}')
  fi
  grep -E "^${PREFIX}" <<<"$names" | sort || true
}
ordered() {  # known order first, then any extra staging container
  local all c; all=$(containers)
  for c in "${ORDER[@]}"; do grep -qx "$c" <<<"$all" && echo "$c"; done
  grep -vxF -f <(printf '%s\n' "${ORDER[@]}") <<<"$all" | sed '/^$/d' || true
}
container_rows() {
  local c
  for c in $(ordered); do
    printf '  %-28s %-9s health=%-9s restart=%-15s mem=%s\n' "$c" \
      "$(docker inspect -f '{{.State.Status}}' "$c")" \
      "$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}-{{end}}' "$c")" \
      "$(docker inspect -f '{{.HostConfig.RestartPolicy.Name}}' "$c")" \
      "$(docker stats --no-stream --format '{{.MemUsage}}' "$c" 2>/dev/null | cut -d/ -f1 | tr -d ' ' || echo -)"
  done
}
staging_mem_mb() {
  local c total=0 v
  for c in $(ordered); do
    [[ "$(docker inspect -f '{{.State.Running}}' "$c")" == true ]] || continue
    v=$(docker stats --no-stream --format '{{.MemUsage}}' "$c" 2>/dev/null | cut -d/ -f1 \
        | awk '{n=$1+0; if ($1 ~ /GiB/) n*=1024; else if ($1 ~ /KiB/) n/=1024; else if ($1 ~ /B$/ && $1 !~ /MiB/) n/=1048576; printf "%d", n}')
    total=$((total + ${v:-0}))
  done
  echo "$total"
}
caddy_mode() {
  if [[ ! -f "$SITE_FILE" ]]; then echo "no site file"
  elif grep -q 'Staging is paused' "$SITE_FILE"; then echo "paused page"
  else echo "live (proxying to staging)"; fi
}
timer_rows() {
  local t
  for t in "${TIMERS[@]}"; do
    systemctl list-unit-files --no-legend "$t" 2>/dev/null | grep -q . || { echo "  $t: not installed"; continue; }
    echo "  $t: $(systemctl is-enabled "$t" 2>/dev/null || true), $(systemctl is-active "$t" 2>/dev/null || true)"
  done
}
volume_rows() {
  local c
  for c in $(ordered); do
    docker inspect -f '{{range .Mounts}}{{if eq .Type "volume"}}{{.Name}}{{"\n"}}{{end}}{{end}}' "$c"
  done | sed '/^$/d' | sort -u | sed 's/^/  volume kept: /'
}
# How the on-host workflow-monitor refers to staging (sanitized, no values
# that look like credentials, addresses or IPs).
monitor_refs() {
  local f
  for f in /opt/workflow-monitor/*; do
    [[ -f "$f" && -r "$f" ]] || continue
    case "$f" in *.py|*.html|*.png) continue ;; esac
    grep -nE 'staging|docker (ps|inspect)|EXPECTED|CONTAINER|IGNORE|SKIP|EXCLUDE|BACKUP_DIRS|URLS|ENDPOINT' "$f" 2>/dev/null \
      | grep -viE 'pass|token|secret|key=|smtp|auth|@' \
      | sed -E 's/[0-9]{1,3}(\.[0-9]{1,3}){3}/<ip>/g' | cut -c1-200 | sed "s#^#  $(basename "$f"):#" | head -n 40
  done
}

status() {
  log "staging: $([[ -e "$MARKER" ]] && echo "PAUSED since $(cat "$MARKER" 2>/dev/null | head -n 1)" || echo "not paused")"
  log "containers:"; container_rows
  log "staging containers memory: $(staging_mem_mb) MB"
  mem_line
  log "timers:"; timer_rows
  log "caddy staging site: $(caddy_mode); import present: $(grep -Fqx "import $SITE_FILE" "$CADDY_FILE" 2>/dev/null && echo yes || echo no)"
  volume_rows
  log "newest staging backup: $(find "$APP_DIR/backups" -maxdepth 1 -type f -name 'nightly-*.dump' -printf '%TY-%Tm-%Td %TH:%TM UTC %s bytes\n' 2>/dev/null | sort | tail -n 1)"
  log "workflow-monitor staging checks: $(grep -q 'staging paused by host-ops' "$WM" 2>/dev/null && echo muted || echo active)"
  log "workflow-monitor references:"; monitor_refs || true
}

# workflow-monitor (on-host, not in any repo) probes staging's backup status,
# containers, ports 3031/8083 and hostname. While paused, those exact entries
# are disabled in place; the original is saved and restored by start.
WM=/opt/workflow-monitor/workflow-monitor.sh
wm_mute() {
  [[ -f "$WM" ]] || { log "workflow-monitor: not installed"; return 0; }
  grep -q 'staging paused by host-ops' "$WM" && { log "workflow-monitor: staging checks already muted"; return 0; }
  cp -p "$WM" "$STATE_DIR/workflow-monitor.sh.live"
  local tmp; tmp=$(mktemp "$STATE_DIR/.wm.XXXXXX")
  python3 - "$WM" "$tmp" <<'PY' || { rm -f "$tmp"; return 1; }
import re, sys
src, dst = sys.argv[1], sys.argv[2]
s = open(src).read()
subs = [
    # backup freshness check for staging
    (r'(?m)^(\s*)(check_status_json /opt/saliminn-staging/\S+ saliminn-staging\b.*)$', r'\1: # staging paused by host-ops: \2'),
    # container status scan: hide staging containers
    (r"(docker ps -a --format '\{\{\.Names\}\}\|\{\{\.Status\}\}' 2>/dev/null)\)", r"\1 | grep -v '^saliminn-staging-')"),
    # local port probes
    (r'"3031 / saliminn-staging-backend"\s*', ''),
    (r'"8083 / saliminn-staging-frontend"\s*', ''),
    # public hostname probe (last item of its list)
    (r'(\s)staging\.saliminn\.my;', r'\1;'),
]
for pat, rep in subs:
    s, n = re.subn(pat, rep, s)
    if n != 1:
        sys.exit(f"workflow-monitor pattern matched {n} times, expected 1: {pat[:40]}")
s = s.replace('\n', '\n# staging paused by host-ops (mode=staging-stop); mode=staging-start restores the original\n', 1)
open(dst, 'w').write(s)
PY
  bash -n "$tmp" || { rm -f "$tmp"; return 1; }
  install -m "$(stat -c %a "$WM")" -o "$(stat -c %u "$WM")" -g "$(stat -c %g "$WM")" "$tmp" "$WM"
  rm -f "$tmp"
  log "workflow-monitor: staging checks muted (backup status, containers, ports 3031/8083, hostname)"
}
wm_restore() {
  [[ -f "$WM" ]] || return 0
  grep -q 'staging paused by host-ops' "$WM" || { log "workflow-monitor: staging checks active"; return 0; }
  if [[ -f "$STATE_DIR/workflow-monitor.sh.live" ]]; then
    cp -p "$STATE_DIR/workflow-monitor.sh.live" "$WM"
    log "workflow-monitor: staging checks restored"
  else
    log "workflow-monitor: WARNING saved original missing; staging checks still muted"; return 1
  fi
}

caddy_apply() {  # caddy_apply NEW_FILE -> installs as site file, validates, reloads; reverts on failure
  local new=$1 prev
  prev=$(mktemp "$STATE_DIR/.site.prev.XXXXXX")
  cp -p "$SITE_FILE" "$prev"
  install -m "$(stat -c %a "$SITE_FILE")" -o "$(stat -c %u "$SITE_FILE")" -g "$(stat -c %g "$SITE_FILE")" "$new" "$SITE_FILE"
  # `systemctl reload caddy` runs `caddy reload`, which validates the whole
  # config with the service's own environment and swaps it atomically.
  if systemctl reload caddy >/dev/null 2>&1; then
    rm -f "$prev"; return 0
  fi
  cp -p "$prev" "$SITE_FILE"; rm -f "$prev"
  systemctl reload caddy || true
  return 1
}

wait_healthy() {
  local c=$1 i s
  for i in $(seq 1 60); do
    s=$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' "$c")
    [[ "$s" == healthy || "$s" == running ]] && { log "  $c: $s"; return 0; }
    [[ "$s" == unhealthy || "$s" == exited ]] && [[ $i -gt 30 ]] && break
    sleep 5
  done
  log "  $c: $s (not healthy)"; return 1
}

abort_clean() { rm -f "$MARKER"; die "$@"; }

stop() {
  install -d -m 0700 "$STATE_DIR"
  if [[ -e "$MARKER" && "$(caddy_mode)" == "paused page" && -z "$(docker ps --filter "name=^${PREFIX}" -q)" ]]; then
    log "staging is already paused"; status; return 0
  fi
  [[ -n "$(containers)" ]] || die "no saliminn-staging-* containers found"
  log "--- before"; container_rows
  local before_used before_stack
  before_used=$(mem_used_mb); before_stack=$(staging_mem_mb)
  mem_line; log "staging containers memory: ${before_stack} MB"

  # 1. Final backup, before anything else changes. The marker goes first so
  #    the backup's heartbeat does not create a healthchecks.io check that
  #    would then go silent; it is removed again if the backup fails.
  date -u '+%Y-%m-%d %H:%M UTC' > "$MARKER"
  if systemctl list-unit-files --no-legend "$BACKUP_UNIT" | grep -q .; then
    log "--- final staging backup"
    systemctl start "$BACKUP_UNIT" || abort_clean "final backup failed; nothing was changed"
    [[ "$(systemctl show "$BACKUP_UNIT" -p Result --value)" == success ]] || abort_clean "final backup result not success; nothing was changed"
    local newest
    newest=$(find "$APP_DIR/backups" -maxdepth 1 -type f -name 'nightly-*.dump' -mmin -15 -printf '%f %s\n' 2>/dev/null | sort | tail -n 1)
    [[ -n "$newest" ]] || abort_clean "backup unit succeeded but no fresh file in $APP_DIR/backups; nothing was changed"
    log "final backup: ${newest#* } bytes, written $(date -u '+%Y-%m-%d %H:%M UTC')"
  else
    abort_clean "$BACKUP_UNIT not installed; refusing to stop without a final backup"
  fi

  wm_mute || abort_clean "could not mute workflow-monitor staging checks; nothing else was changed"

  # 2. Record what to restore, then mute staging timers.
  : > "$STATE_DIR/timers"
  local t c
  for t in "${TIMERS[@]}"; do
    systemctl list-unit-files --no-legend "$t" | grep -q . || continue
    if systemctl is-enabled --quiet "$t" 2>/dev/null; then echo "$t" >> "$STATE_DIR/timers"; fi
    systemctl disable --now "$t" >/dev/null 2>&1 || true
  done
  : > "$STATE_DIR/restart-policy"
  for c in $(ordered); do
    printf '%s %s\n' "$c" "$(docker inspect -f '{{.HostConfig.RestartPolicy.Name}}' "$c")" >> "$STATE_DIR/restart-policy"
  done
  log "timers muted: $(tr '\n' ' ' < "$STATE_DIR/timers")"

  # 3. Caddy: keep the live site file, serve a small paused page instead.
  if [[ -f "$SITE_FILE" ]] && ! grep -q 'Staging is paused' "$SITE_FILE"; then
    cp -p "$SITE_FILE" "$STATE_DIR/saliminn-staging.Caddyfile.live"
    local tmp
    tmp=$(mktemp "$STATE_DIR/.site.paused.XXXXXX")
    {
      echo "# Staging paused by payroll-system Host ops (mode=staging-stop) on $(date -u '+%Y-%m-%d %H:%M UTC')."
      echo "# The live config is kept in $STATE_DIR; mode=staging-start restores it."
      echo "staging.saliminn.my {"
      grep -E '^[[:space:]]*tls[[:space:]]' "$SITE_FILE" || true
      echo '    header {'
      echo '        -Server'
      echo '        Cache-Control "no-store"'
      echo '        Retry-After "3600"'
      echo '        X-Robots-Tag "noindex"'
      echo '    }'
      echo '    respond "Staging is paused. Production (saliminn.my) is not affected." 503'
      echo "}"
    } > "$tmp"
    caddy_apply "$tmp" || { rm -f "$tmp"; die "Caddy rejected the paused page; reverted (containers still running)"; }
    rm -f "$tmp"
  fi
  log "caddy staging site: $(caddy_mode)"
  log "local probe: $(curl -sk -m 10 --resolve staging.saliminn.my:443:127.0.0.1 -o /dev/null -w 'HTTP %{http_code}' https://staging.saliminn.my/health 2>/dev/null || echo 'no answer')"

  # 4. Stop containers (reverse order) and keep them down across reboots.
  local i list=()
  mapfile -t list < <(ordered)
  for (( i=${#list[@]}-1; i>=0; i-- )); do
    c=${list[$i]}
    [[ "$c" == "$PREFIX"* ]] || continue
    docker update --restart=no "$c" >/dev/null
    docker stop -t 60 "$c" >/dev/null
    log "stopped $c"
  done
  sleep 5
  log "--- after"; container_rows
  local after_used; after_used=$(mem_used_mb)
  mem_line
  log "memory freed: host used ${before_used} MB -> ${after_used} MB ($((before_used - after_used)) MB); staging containers were using ${before_stack} MB"
  volume_rows
}

start() {
  install -d -m 0700 "$STATE_DIR"
  [[ -n "$(containers)" ]] || die "no saliminn-staging-* containers found (redeploy with the hotel 'Deploy staging' workflow)"
  local before_used c pol ok=true
  before_used=$(mem_used_mb); mem_line
  for c in $(ordered); do
    pol=$(awk -v n="$c" '$1==n {print $2}' "$STATE_DIR/restart-policy" 2>/dev/null)
    [[ -z "$pol" || "$pol" == no ]] && pol=unless-stopped
    docker update --restart="$pol" "$c" >/dev/null
    docker start "$c" >/dev/null
    wait_healthy "$c" || ok=false
  done
  $ok || die "a staging container did not become healthy; staging is still marked paused"

  if [[ -f "$STATE_DIR/saliminn-staging.Caddyfile.live" ]] && grep -q 'Staging is paused' "$SITE_FILE" 2>/dev/null; then
    caddy_apply "$STATE_DIR/saliminn-staging.Caddyfile.live" || die "Caddy rejected the saved live config; paused page kept"
  fi
  log "caddy staging site: $(caddy_mode)"

  local t timers=()
  if [[ -s "$STATE_DIR/timers" ]]; then mapfile -t timers < "$STATE_DIR/timers"; else timers=("${TIMERS[@]}"); fi
  for t in "${timers[@]}"; do
    systemctl list-unit-files --no-legend "$t" | grep -q . || continue
    systemctl enable --now "$t" >/dev/null 2>&1 && log "timer enabled: $t"
  done
  wm_restore || ok=false
  rm -f "$MARKER"

  curl -fsS -m 10 -o /dev/null http://127.0.0.1:3031/health && log "backend health: ok" || { log "backend health: FAIL"; ok=false; }
  curl -fsS -m 10 -o /dev/null http://127.0.0.1:8083/health && log "frontend health: ok" || { log "frontend health: FAIL"; ok=false; }
  container_rows
  log "memory: host used ${before_used} MB -> $(mem_used_mb) MB"
  $ok
}

case "$ACTION" in
  status) status ;;
  stop) stop ;;
  start) start ;;
  *) die "usage: staging.sh status|stop|start" ;;
esac
