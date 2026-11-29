#!/usr/bin/env bash
# RETIRE the Ekoway HitPay sandbox (online-shopping-hitpay-sandbox-*,
# sandbox-payments.ekowayhardware.com) on vps-av1w. Authorised by John on
# 29 Nov 2026 ("You may remove the hitpay sandbox entirely").
#
#   sandbox.sh status  read-only: what of the sandbox is still on the host
#   sandbox.sh plan    read-only: exactly what retire would back up and remove
#   sandbox.sh retire  1. final backup (pg_dump verified with pg_restore --list,
#                         raw volume tarball, app dir, container config, Caddy
#                         block) into /root/retired/hitpay-sandbox-<UTC> (0700,
#                         files 0600). Any backup failure aborts with nothing
#                         removed.
#                      2. remove containers, volumes, networks, images, the
#                         compose/app directory and the Caddy site block
#                      3. drop it from the pause registry and, permanently,
#                         from workflow-monitor
#   stop / start       retired: print a notice and exit.
#
# Run by .github/workflows/host-ops.yml (mode=sandbox-status|plan|retire).
# Output lands in a PUBLIC Actions log: names, states and sizes only.
set -Eeuo pipefail
umask 077
ACTION=${1:-status}
HOST=sandbox-payments.ekowayhardware.com
PREFIX=online-shopping-hitpay-sandbox-
RETIRED_ROOT=/root/retired
HERE=$(dirname "$(readlink -f "$0")")
# shellcheck source=pause-lib.sh
source "$HERE/pause-lib.sh"

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
[[ $EUID -eq 0 ]] || die "must run as root"

containers() { docker ps -a --format '{{.Names}}' | grep -E "^${PREFIX}" | sort || true; }
db_container() { containers | grep -E -- '-db$' | head -n 1 || true; }
label() { docker inspect -f "{{index .Config.Labels \"$2\"}}" "$1" 2>/dev/null || true; }
project() { local c; c=$(containers | head -n 1); [[ -n "$c" ]] && label "$c" com.docker.compose.project; }
workdir() { local c; c=$(containers | head -n 1); [[ -n "$c" ]] && label "$c" com.docker.compose.project.working_dir; }
volumes() {
  local c p
  for c in $(containers); do docker inspect -f '{{range .Mounts}}{{if eq .Type "volume"}}{{.Name}}{{"\n"}}{{end}}{{end}}' "$c"; done
  p=$(project); [[ -n "$p" ]] && docker volume ls -q --filter "label=com.docker.compose.project=$p"
  docker volume ls -q | grep -E 'hitpay[-_]sandbox' || true
}
networks() {
  local c p
  for c in $(containers); do docker inspect -f '{{range $k, $v := .NetworkSettings.Networks}}{{$k}}{{"\n"}}{{end}}' "$c"; done
  p=$(project); [[ -n "$p" ]] && docker network ls -q --filter "label=com.docker.compose.project=$p" --format '{{.Name}}'
  return 0
}
images() { local c; for c in $(containers); do docker inspect -f '{{.Config.Image}}' "$c"; done; }
uniq_nonempty() { sed '/^$/d' | sort -u; }
binds() { local c; for c in $(containers); do docker inspect -f '{{range .Mounts}}{{if eq .Type "bind"}}{{.Source}}{{"\n"}}{{end}}{{end}}' "$c"; done | uniq_nonempty; }
caddy_file() {
  grep -lE "^[[:space:]]*(https?://)?${HOST//./\\.}(:443)?[[:space:]]*\{" /etc/caddy/Caddyfile /etc/caddy/*.Caddyfile /etc/caddy/*.caddy /etc/caddy/conf.d/* 2>/dev/null | head -n 1 || true
}
in_use_by_others() {  # image -> 0 if a non-sandbox container uses it
  docker ps -a --format '{{.Names}} {{.Image}}' | awk -v i="$1" -v p="^$PREFIX" '$2==i && $1 !~ p {f=1} END {exit !f}'
}
disk_mb() { df --output=used -B1M / | tail -n 1 | tr -d ' '; }

# Guards: refuse anything that does not look sandbox-only.
check_guards() {
  local wd v n
  wd=$(workdir)
  if [[ -n "$wd" ]]; then
    [[ "$wd" == /*sandbox* && "$wd" != / && "$wd" != /opt && "$wd" != /opt/online-shopping ]] \
      || die "compose working dir '$wd' does not look sandbox-only; refusing"
  fi
  for v in $(volumes | uniq_nonempty); do [[ "$v" == *sandbox* ]] || die "volume '$v' does not look sandbox-only; refusing"; done
  for n in $(networks | uniq_nonempty); do
    case "$n" in bridge|host|none) die "sandbox uses shared network '$n'; refusing" ;; esac
    [[ "$n" == *sandbox* ]] || die "network '$n' does not look sandbox-only; refusing"
  done
}

plan() {
  log "containers:"; for c in $(containers); do log "  $c ($(docker inspect -f '{{.State.Status}}' "$c"))"; done
  log "compose project: $(project)"
  log "compose/app dir: $(workdir) ($(du -sh "$(workdir)" 2>/dev/null | cut -f1))"
  log "bind mounts: $(binds | tr '\n' ' ')"
  log "volumes:"; for v in $(volumes | uniq_nonempty); do log "  $v ($(du -sh "$(docker volume inspect -f '{{.Mountpoint}}' "$v")" 2>/dev/null | cut -f1))"; done
  log "networks: $(networks | uniq_nonempty | tr '\n' ' ')"
  log "images:"; for i in $(images | uniq_nonempty); do
    log "  $i ($(docker image inspect -f '{{.Size}}' "$i" 2>/dev/null | awk '{printf "%d MB", $1/1048576}'))$(if in_use_by_others "$i"; then echo ' - shared with another container, will be kept'; elif [[ "${i%%:*}" != *sandbox* ]]; then echo ' - production image name (possible rollback image), will be kept'; fi)"
  done
  log "caddy site file: $(caddy_file | xargs -r basename)"
  log "registry: $(pause_list | tr '\n' ' ')"
  log "disk used on /: $(disk_mb) MB"
  check_guards && log "guards: ok"
}

status() {
  log "sandbox: $([[ -n "$(containers)" ]] && echo 'still present' || echo 'RETIRED (no containers)')"
  plan
  log "retired backups: $(find "$RETIRED_ROOT" -maxdepth 1 -name 'hitpay-sandbox-*' -printf '%f ' 2>/dev/null)"
}

retire() {
  [[ -n "$(containers)" ]] || { log "no sandbox containers left; cleaning registry/monitor only"; }
  check_guards
  local before_disk before_mem wd db ts B
  before_disk=$(disk_mb)
  before_mem=$(awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {printf "%d", (t-a)/1024}' /proc/meminfo)
  wd=$(workdir); db=$(db_container)
  mapfile -t VOLS < <(volumes | uniq_nonempty)
  mapfile -t NETS < <(networks | uniq_nonempty)
  mapfile -t IMGS < <(images | uniq_nonempty)
  mapfile -t CTRS < <(containers)
  log "--- plan"; plan

  # ---------------------------------------------------------------- backup
  if (( ${#CTRS[@]} )); then
    ts=$(date -u +%Y%m%dT%H%M%SZ)
    B="$RETIRED_ROOT/hitpay-sandbox-$ts"
    install -d -m 0700 "$RETIRED_ROOT" "$B"
    local started=false
    fail_backup() {
      $started && docker stop -t 30 "$db" >/dev/null 2>&1 || true
      rm -rf -- "$B"
      die "backup failed ($1); nothing was removed"
    }
    log "--- final backup -> $B"
    if [[ -n "$db" ]]; then
      local img i ready=false
      img=$(docker inspect -f '{{.Config.Image}}' "$db")
      # raw volume copy first, while the database is stopped (consistent)
      if [[ "$(docker inspect -f '{{.State.Running}}' "$db")" != true ]]; then
        for v in "${VOLS[@]}"; do
          docker run --rm --network none --entrypoint tar -v "$v:/v:ro" "$img" czf - -C /v . > "$B/volume-$v.tar.gz" \
            || fail_backup "volume tar $v"
        done
      fi
      docker start "$db" >/dev/null || fail_backup "cannot start db"
      started=true
      for i in $(seq 1 60); do
        docker exec "$db" sh -c 'pg_isready -q -U "${POSTGRES_USER:-postgres}"' >/dev/null 2>&1 && { ready=true; break; }
        sleep 2
      done
      $ready || fail_backup "db did not become ready"
      docker exec "$db" sh -c 'exec pg_dump -Fc -U "${POSTGRES_USER:-postgres}" "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}"' > "$B/db.dump" \
        || fail_backup "pg_dump"
      docker exec "$db" sh -c 'exec pg_dumpall --globals-only -U "${POSTGRES_USER:-postgres}"' > "$B/globals.sql" 2>/dev/null || true
      local tables
      tables=$(docker exec -i "$db" pg_restore --list < "$B/db.dump" | grep -c ' TABLE ' || true)
      [[ -s "$B/db.dump" ]] && docker exec -i "$db" pg_restore --list < "$B/db.dump" >/dev/null || fail_backup "pg_restore --list"
      log "db dump verified: $tables tables, $(du -h "$B/db.dump" | cut -f1)"
      docker stop -t 30 "$db" >/dev/null; started=false
      if ! ls "$B"/volume-*.tar.gz >/dev/null 2>&1; then
        for v in "${VOLS[@]}"; do
          docker run --rm --network none --entrypoint tar -v "$v:/v:ro" "$img" czf - -C /v . > "$B/volume-$v.tar.gz" \
            || fail_backup "volume tar $v"
        done
      fi
    fi
    for c in "${CTRS[@]}"; do docker inspect "$c" > "$B/inspect-$c.json" || fail_backup "inspect $c"; done
    if [[ -n "$wd" && -d "$wd" ]]; then
      tar czf "$B/app-dir.tar.gz" -C "$(dirname "$wd")" "$(basename "$wd")" || fail_backup "app dir tar"
    fi
    local b; for b in $(binds); do
      [[ -n "$wd" && "$b" == "$wd"* ]] && continue
      [[ "$b" == *sandbox* && -e "$b" ]] && { tar czf "$B/bind-$(echo "$b" | tr '/' '_').tar.gz" -C / "${b#/}" || fail_backup "bind $b"; }
    done
    local cf; cf=$(caddy_file); [[ -n "$cf" ]] && cp -p "$cf" "$B/caddy-$(basename "$cf")"
    [[ -f "$PAUSE_REG/sandbox.caddy-block" ]] && cp -p "$PAUSE_REG/sandbox.caddy-block" "$B/caddy-original-block.txt"
    for v in "${VOLS[@]}"; do gzip -t "$B/volume-$v.tar.gz" || fail_backup "volume tar $v corrupt"; done
    chmod 0600 "$B"/*
    (cd "$B" && sha256sum -- * > SHA256SUMS && chmod 0600 SHA256SUMS)
    log "backup complete: $B ($(du -sh "$B" | cut -f1)):"
    (cd "$B" && find . -maxdepth 1 -type f -printf '  %f %s bytes\n' | sort)
  fi

  # ---------------------------------------------------------------- remove
  log "--- removing"
  for c in "${CTRS[@]}"; do docker rm -f "$c" >/dev/null && log "removed container $c"; done
  for v in "${VOLS[@]}"; do docker volume rm "$v" >/dev/null && log "removed volume $v" || log "volume $v: could not remove"; done
  for n in "${NETS[@]}"; do docker network rm "$n" >/dev/null 2>&1 && log "removed network $n" || log "network $n: kept (in use or gone)"; done
  for i in "${IMGS[@]}"; do
    if in_use_by_others "$i"; then log "image $i: kept (used by another stack)"
    elif [[ "${i%%:*}" != *sandbox* ]]; then log "image $i: kept (production image name; may be a rollback image - left to that stack's own cleanup)"
    else docker image rm "$i" >/dev/null 2>&1 && log "removed image $i" || log "image $i: kept (in use or gone)"; fi
  done
  if [[ -n "$wd" && -d "$wd" && -n "${B:-}" && -s "$B/app-dir.tar.gz" ]]; then rm -rf -- "$wd" && log "removed app dir $wd"; fi

  # ---------------------------------------------------------------- caddy
  local cf ok=true
  cf=$(caddy_file)
  if [[ -n "$cf" ]]; then
    local prevdir; prevdir=$(mktemp -d "$PAUSE_REG/.caddy-retire.XXXXXX")
    cp -p /etc/caddy/Caddyfile "$prevdir/Caddyfile"; cp -p "$cf" "$prevdir/site"
    # Does the file hold anything besides the sandbox site (and our markers/comments)?
    if python3 - "$cf" "$HOST" <<'PY'
import re, sys
path, host = sys.argv[1:3]
lines = open(path).read().split('\n')
pat = re.compile(r'^\s*(https?://)?' + re.escape(host) + r'(:443)?\s*\{\s*$')
s = next(i for i, l in enumerate(lines) if pat.match(l))
d = 0
for e in range(s, len(lines)):
    code = re.sub(r'"(\\.|[^"\\])*"', '', lines[e]).split('#', 1)[0]
    d += code.count('{') - code.count('}')
    if d == 0: break
rest = [l for i, l in enumerate(lines) if not s <= i <= e and l.strip() and not l.strip().startswith('#')]
sys.exit(0 if not rest else 1)
PY
    then
      if [[ "$cf" != /etc/caddy/Caddyfile ]]; then
        grep -vxE "[[:space:]]*import[[:space:]]+${cf//./\\.}[[:space:]]*" /etc/caddy/Caddyfile > "$prevdir/new" || true
        if [[ -s "$prevdir/new" ]] && (( $(wc -l < "$prevdir/new") >= $(wc -l < /etc/caddy/Caddyfile) - 1 )); then
          cat "$prevdir/new" > /etc/caddy/Caddyfile
        fi
        rm -f "$cf"
      fi
    else
      python3 - "$cf" "$HOST" <<'PY'
import re, sys
path, host = sys.argv[1:3]
lines = open(path).read().split('\n')
pat = re.compile(r'^\s*(https?://)?' + re.escape(host) + r'(:443)?\s*\{\s*$')
s = next(i for i, l in enumerate(lines) if pat.match(l))
d = 0
for e in range(s, len(lines)):
    code = re.sub(r'"(\\.|[^"\\])*"', '', lines[e]).split('#', 1)[0]
    d += code.count('{') - code.count('}')
    if d == 0: break
if s > 0 and lines[s - 1].startswith('# host-ops paused:'): s -= 1
if e + 1 < len(lines) and lines[e + 1].startswith('# host-ops paused:'): e += 1
open(path, 'w').write('\n'.join(lines[:s] + lines[e + 1:]))
PY
    fi
    if systemctl reload caddy >/dev/null 2>&1; then
      log "caddy: $HOST site removed ($(basename "$cf"))"; rm -rf "$prevdir"
    else
      cp -p "$prevdir/Caddyfile" /etc/caddy/Caddyfile; cp -p "$prevdir/site" "$cf"; rm -rf "$prevdir"
      systemctl reload caddy >/dev/null 2>&1 || true
      log "caddy: reload rejected the removal; site file restored"; ok=false
    fi
  else
    log "caddy: no $HOST site block"
  fi

  # ---------------------------------------------------------------- monitor
  wm_strip_sandbox || ok=false
  pause_clear sandbox
  rm -f "$PAUSE_REG/sandbox.state" "$PAUSE_REG/sandbox.caddy-block"
  wm_render || ok=false

  log "--- result"
  log "containers left: $(containers | wc -l)"
  log "volumes left: $(docker volume ls -q | grep -c 'hitpay[-_]sandbox' || true)"
  log "disk used on /: ${before_disk} MB -> $(disk_mb) MB (freed $((before_disk - $(disk_mb))) MB)"
  log "memory used: ${before_mem} MB -> $(awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {printf "%d", (t-a)/1024}' /proc/meminfo) MB (containers were already stopped)"
  log "registry: $(pause_list | tr '\n' ' ')"
  log "local probe $HOST: $(curl -sk -m 10 --resolve "$HOST:443:127.0.0.1" -o /dev/null -w 'HTTP %{http_code}' "https://$HOST/" 2>/dev/null || echo 'no answer (no site)')"
  $ok
}

case "$ACTION" in
  status) status ;;
  plan) plan ;;
  retire) retire ;;
  stop|start) log "The HitPay sandbox was retired on 29 Nov 2026; there is nothing to $ACTION. Backups: $RETIRED_ROOT/hitpay-sandbox-*"; exit 0 ;;
  *) die "usage: sandbox.sh status|plan|retire" ;;
esac
