#!/usr/bin/env bash
# Shared pause registry for stacks that are stopped on purpose (sourced by
# staging.sh and sandbox.sh; job-result.sh reads the same registry).
#
#   /var/lib/host-ops/paused/<target>   one file per paused target, first
#                                       line = "since" timestamp (UTC)
#
# Targets: staging (Salim Inn staging). "sandbox" rules remain only for the retired HitPay sandbox cleanup.
# While a target is listed, its checks are removed from the on-host
# workflow-monitor, its systemd jobs neither mail nor ping healthchecks.io,
# and Host ops status mails show it as PAUSED.

PAUSE_REG=${HOST_OPS_STATE:-/var/lib/host-ops}/paused
WM=${HOST_OPS_WM:-/opt/workflow-monitor/workflow-monitor.sh}
WM_PRISTINE="$PAUSE_REG/.workflow-monitor.sh.orig"
WM_LEGACY=/var/lib/host-ops/staging-pause/workflow-monitor.sh.live
WM_TAG='muted by host-ops pause registry'

pause_sync() {  # staging paused before the registry existed
  install -d -m 0700 "$PAUSE_REG"
  if [[ -e /opt/saliminn-staging/PAUSED && ! -e "$PAUSE_REG/staging" ]]; then
    head -n 1 /opt/saliminn-staging/PAUSED > "$PAUSE_REG/staging"
  fi
}
pause_set()   { pause_sync; [[ -e "$PAUSE_REG/$1" ]] || date -u '+%Y-%m-%d %H:%M UTC' > "$PAUSE_REG/$1"; }
pause_clear() { pause_sync; rm -f "$PAUSE_REG/$1"; }
pause_list()  { pause_sync; find "$PAUSE_REG" -maxdepth 1 -type f ! -name '.*' ! -name '*.*' -printf '%f\n' | sort; }
pause_since() { head -n 1 "$PAUSE_REG/$1" 2>/dev/null; }
wm_muted()    { [[ -f "$WM" ]] && grep -qE "$WM_TAG|staging paused by host-ops" "$WM"; }

# Rebuild workflow-monitor.sh from its pristine copy with the checks of every
# paused target removed. Each required pattern must match exactly once, the
# result must pass bash -n, otherwise nothing is written.
wm_render() {
  [[ -f "$WM" ]] || { echo "workflow-monitor: not installed"; return 0; }
  pause_sync
  if ! wm_muted; then
    cp -p "$WM" "$WM_PRISTINE"           # unmuted file = the current original
  elif [[ ! -f "$WM_PRISTINE" ]]; then
    [[ -f "$WM_LEGACY" ]] || { echo "workflow-monitor: muted but no saved original"; return 1; }
    cp -p "$WM_LEGACY" "$WM_PRISTINE"
  fi
  local targets tmp
  targets=$(pause_list | tr '\n' ' ')
  tmp=$(mktemp "$PAUSE_REG/.wm.XXXXXX")
  python3 - "$WM_PRISTINE" "$tmp" "$WM_TAG" $targets <<'PY' || { rm -f "$tmp"; return 1; }
import re, sys
src, dst, tag, targets = sys.argv[1], sys.argv[2], sys.argv[3], set(sys.argv[4:])
s = open(src).read()
def sub(pat, rep, lo=1, hi=1):
    global s
    s, n = re.subn(pat, rep, s)
    if not lo <= n <= hi:
        sys.exit(f"workflow-monitor: pattern matched {n} times (expected {lo}-{hi}): {pat[:50]}")
prefixes = []
if "staging" in targets:
    sub(r'(?m)^(\s*)(check_status_json /opt/saliminn-staging/\S+ saliminn-staging\b.*)$', r'\1: # paused (staging): \2')
    sub(r'"3031 / saliminn-staging-backend"\s*', '')
    sub(r'"8083 / saliminn-staging-frontend"\s*', '')
    sub(r'(\s)staging\.saliminn\.my(?=[\s;\\])', r'\1')
    prefixes.append('saliminn-staging-')
if "sandbox" in targets:
    sub(r'"4001 [^"]*"\s*', '')
    sub(r'(?m)^(\s*)(check_status_json \S*sandbox\S*.*)$', r'\1: # paused (sandbox): \2', 0, 5)
    sub(r'(\s)sandbox-payments\.ekowayhardware\.com(?=[\s;\\])', r'\1', 0, 1)
    prefixes.append('online-shopping-hitpay-sandbox-')
if prefixes:
    sub(r"(docker ps -a --format '\{\{\.Names\}\}\|\{\{\.Status\}\}' 2>/dev/null)\)",
        r"\1 | grep -Ev '^(" + "|".join(prefixes) + r")')")
    s = s.replace('\n', f'\n# {tag}: {" ".join(sorted(targets))} (Host ops <target>-start restores)\n', 1)
open(dst, 'w').write(s)
PY
  bash -n "$tmp" || { rm -f "$tmp"; echo "workflow-monitor: rendered file failed bash -n"; return 1; }
  if ! cmp -s "$tmp" "$WM"; then
    install -m "$(stat -c %a "$WM")" -o "$(stat -c %u "$WM")" -g "$(stat -c %g "$WM")" "$tmp" "$WM"
  fi
  rm -f "$tmp"
  echo "workflow-monitor: muted for: ${targets:-nothing (all checks active)}"
}

# Permanently drop the retired HitPay sandbox's checks from workflow-monitor:
# rewrites the saved original (or the live file when nothing is muted).
wm_strip_sandbox() {
  [[ -f "$WM" ]] || return 0
  pause_sync
  local base tmp
  if wm_muted; then
    [[ -f "$WM_PRISTINE" ]] || { [[ -f "$WM_LEGACY" ]] && cp -p "$WM_LEGACY" "$WM_PRISTINE"; }
    base=$WM_PRISTINE
  else
    base=$WM
  fi
  [[ -f "$base" ]] || { echo "workflow-monitor: no original to strip"; return 1; }
  cp -p "$base" "$PAUSE_REG/.workflow-monitor.sh.before-sandbox-retire"
  tmp=$(mktemp "$PAUSE_REG/.wm.XXXXXX")
  python3 - "$base" "$tmp" <<'PY' || { rm -f "$tmp"; return 1; }
import re, sys
s = open(sys.argv[1]).read()
s, a = re.subn(r'"4001 [^"]*"\s*', '', s)
s, b = re.subn(r'(?m)^(\s*)check_status_json \S*sandbox\S*.*\n', '', s)
s, c = re.subn(r'(\s)sandbox-payments\.ekowayhardware\.com(?=[\s;\\])', r'\1', s)
if a > 1 or c > 1:
    sys.exit("workflow-monitor: unexpected sandbox matches")
open(sys.argv[2], 'w').write(s)
print(f"workflow-monitor: sandbox checks removed permanently (port {a}, backup {b}, hostname {c})")
PY
  bash -n "$tmp" || { rm -f "$tmp"; echo "workflow-monitor: stripped file failed bash -n"; return 1; }
  install -m "$(stat -c %a "$base")" -o "$(stat -c %u "$base")" -g "$(stat -c %g "$base")" "$tmp" "$base"
  rm -f "$tmp"
}

# Replace one Caddy site block (matched by its single address) with a paused
# page, keeping the original block text for caddy_block_restore.
caddy_block_pause() {  # host message statefile
  local host=$1 msg=$2 state=$3 f found=""
  for f in /etc/caddy/Caddyfile /etc/caddy/*.Caddyfile /etc/caddy/*.caddy /etc/caddy/conf.d/*; do
    [[ -f "$f" ]] || continue
    grep -qE "^[[:space:]]*(https?://)?${host//./\\.}(:443)?[[:space:]]*\{" "$f" && { found=$f; break; }
  done
  [[ -n "$found" ]] || { echo "caddy: no site block for $host"; return 2; }
  grep -q "host-ops paused: $host" "$found" && { echo "caddy: $host already paused"; return 0; }
  local tmp prev
  tmp=$(mktemp "$PAUSE_REG/.caddy.XXXXXX"); prev=$(mktemp "$PAUSE_REG/.caddy.prev.XXXXXX")
  cp -p "$found" "$prev"
  python3 - "$found" "$tmp" "$host" "$msg" "$state" <<'PY' || { rm -f "$tmp" "$prev"; return 1; }
import re, sys
path, out, host, msg, state = sys.argv[1:6]
lines = open(path).read().split('\n')
pat = re.compile(r'^\s*(https?://)?' + re.escape(host) + r'(:443)?\s*\{\s*$')
start = next((i for i, l in enumerate(lines) if pat.match(l)), None)
if start is None:
    sys.exit("site line not found")
depth, end = 0, None
for i in range(start, len(lines)):
    code = re.sub(r'"(\\.|[^"\\])*"', '', lines[i]).split('#', 1)[0]
    depth += code.count('{') - code.count('}')
    if depth == 0:
        end = i; break
if end is None:
    sys.exit("unbalanced braces")
block = lines[start:end + 1]
open(state, 'w').write(path + '\n' + '\n'.join(block) + '\n')
tls = [l for l in block[1:-1] if re.match(r'^\s*tls\s', l)]
paused = [f'# host-ops paused: {host} BEGIN (original kept in {state})', block[0]] + tls + [
    '    header {', '        -Server', '        Cache-Control "no-store"', '        X-Robots-Tag "noindex"', '    }',
    f'    respond "{msg}" 503', '}', f'# host-ops paused: {host} END']
open(out, 'w').write('\n'.join(lines[:start] + paused + lines[end + 1:]))
PY
  install -m "$(stat -c %a "$found")" -o "$(stat -c %u "$found")" -g "$(stat -c %g "$found")" "$tmp" "$found"
  rm -f "$tmp"
  if systemctl reload caddy >/dev/null 2>&1; then rm -f "$prev"; echo "caddy: $host shows the paused page"; return 0; fi
  cp -p "$prev" "$found"; rm -f "$prev"; systemctl reload caddy >/dev/null 2>&1 || true
  echo "caddy: reload rejected the paused block for $host; reverted"; return 1
}
caddy_block_restore() {  # host statefile
  local host=$1 state=$2 f tmp prev
  [[ -f "$state" ]] || { echo "caddy: nothing saved for $host"; return 0; }
  f=$(head -n 1 "$state")
  grep -q "host-ops paused: $host BEGIN" "$f" 2>/dev/null || { echo "caddy: $host not paused"; return 0; }
  tmp=$(mktemp "$PAUSE_REG/.caddy.XXXXXX"); prev=$(mktemp "$PAUSE_REG/.caddy.prev.XXXXXX")
  cp -p "$f" "$prev"
  python3 - "$f" "$tmp" "$host" "$state" <<'PY' || { rm -f "$tmp" "$prev"; return 1; }
import sys
path, out, host, state = sys.argv[1:5]
orig = open(state).read().split('\n', 1)[1].rstrip('\n').split('\n')
lines = open(path).read().split('\n')
b = next(i for i, l in enumerate(lines) if l.startswith(f'# host-ops paused: {host} BEGIN'))
e = next(i for i, l in enumerate(lines) if l.startswith(f'# host-ops paused: {host} END'))
open(out, 'w').write('\n'.join(lines[:b] + orig + lines[e + 1:]))
PY
  install -m "$(stat -c %a "$f")" -o "$(stat -c %u "$f")" -g "$(stat -c %g "$f")" "$tmp" "$f"
  rm -f "$tmp"
  if systemctl reload caddy >/dev/null 2>&1; then rm -f "$prev"; echo "caddy: $host restored"; return 0; fi
  cp -p "$prev" "$f"; rm -f "$prev"; systemctl reload caddy >/dev/null 2>&1 || true
  echo "caddy: reload rejected the restored block for $host; paused page kept"; return 1
}
