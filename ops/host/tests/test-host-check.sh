#!/usr/bin/env bash
# bin/host-check.sh with a stubbed docker: detects restarts, OOM and reclaimable space.
set -Eeuo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
cat > "$tmp/bin/docker" <<'S'
#!/usr/bin/env bash
case "$1 $2" in
  "ps -aq") echo a; echo b ;;
  "inspect --format") cat "$DOCKER_STATE" ;;
  "system df") printf 'Images|%s (74%%)\nContainers|0B (0%%)\nLocal Volumes|1GB (0%%)\nBuild Cache|0B\n' "$RECLAIM" ;;
esac
S
printf '#!/bin/sh\nexit 0\n' > "$tmp/bin/logger"
chmod +x "$tmp"/bin/*
export PATH="$tmp/bin:$PATH" HOST_OPS_STATE="$tmp/state" DOCKER_STATE="$tmp/ds" RECLAIM=1.2GB
fail() { echo "FAIL: $*" >&2; exit 1; }
printf '/payroll-db 0 false running\n/saliminn-backend 2 false running\n' > "$tmp/ds"
"$here/bin/host-check.sh" >/dev/null || fail "baseline run should pass"
printf '/payroll-db 0 false running\n/saliminn-backend 3 true running\n' > "$tmp/ds"
out=$("$here/bin/host-check.sh") && fail "restart should fail"
grep -q 'saliminn-backend restarted 1' <<<"$out" || fail "restart finding: $out"
grep -q 'saliminn-backend was OOM-killed' <<<"$out" || fail "oom finding"
"$here/bin/host-check.sh" >/dev/null || fail "steady state should pass"
RECLAIM=6.5GB
out=$("$here/bin/host-check.sh") && fail "reclaimable should fail"
grep -q 'Docker has 6 GB' <<<"$out" || fail "reclaim finding: $out"
echo "host-check tests passed"
