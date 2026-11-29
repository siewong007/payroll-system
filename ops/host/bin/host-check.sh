#!/usr/bin/env bash
# Hourly host guardrails that the existing workflow-monitor does not cover:
#   - inode usage on / (a full inode table breaks writes with free space left)
#   - container restarts / OOM kills since the previous run (crash loops)
#   - Docker image + build-cache reclaimable space
# Prints each finding and exits 1 on any, so job-result.sh mails it.
set -Euo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

INODE_THRESHOLD=${INODE_THRESHOLD:-85}
RECLAIM_THRESHOLD_GB=${RECLAIM_THRESHOLD_GB:-5}
findings=()

inode_pct=$(df --output=ipcent / 2>/dev/null | tail -n 1 | tr -dc '0-9')
if [[ -n "$inode_pct" ]] && (( inode_pct >= INODE_THRESHOLD )); then
  findings+=("Inode usage on / is ${inode_pct}% (>= ${INODE_THRESHOLD}%)")
fi

if command -v docker >/dev/null 2>&1; then
  install -d -m 0700 "$HOST_OPS_STATE"
  prev="$HOST_OPS_STATE/restart-counts"
  cur=$(mktemp)
  docker ps -aq 2>/dev/null | xargs -r docker inspect \
    --format '{{.Name}} {{.RestartCount}} {{.State.OOMKilled}} {{.State.Status}}' 2>/dev/null \
    | sed 's#^/##' | sort > "$cur" || true
  if [[ -f "$prev" ]]; then
    while read -r name count oom state; do
      old=$(awk -v n="$name" '$1==n {print $2}' "$prev")
      if [[ -n "$old" && "$count" =~ ^[0-9]+$ && "$old" =~ ^[0-9]+$ ]] && (( count > old )); then
        findings+=("Container $name restarted $((count - old)) time(s) since last check (state: $state)")
      fi
      if [[ "$oom" == "true" ]]; then
        old_oom=$(awk -v n="$name" '$1==n {print $3}' "$prev")
        [[ "$old_oom" == "true" ]] || findings+=("Container $name was OOM-killed")
      fi
    done < "$cur"
  fi
  mv "$cur" "$prev"

  reclaim_bytes=$(docker system df --format '{{.Type}}|{{.Reclaimable}}' 2>/dev/null \
    | awk -F'|' '$1=="Images" || $1=="Build Cache" {print $2}' \
    | sed -E 's/[[:space:]]*\(.*\)//' \
    | awk '
        function b(v,  n,u){n=v+0; u=v; gsub(/[0-9.]/,"",u);
          if(u=="kB"||u=="KB")return n*1e3; if(u=="MB")return n*1e6; if(u=="GB")return n*1e9; if(u=="TB")return n*1e12; return n}
        {s+=b($1)} END{printf "%d", s}')
  if [[ "$reclaim_bytes" =~ ^[0-9]+$ ]] && (( reclaim_bytes >= RECLAIM_THRESHOLD_GB * 1000000000 )); then
    findings+=("Docker has $((reclaim_bytes / 1000000000)) GB of reclaimable images/build cache (weekly prune keeps rollback images)")
  fi
fi

if (( ${#findings[@]} > 0 )); then
  printf 'FINDING: %s\n' "${findings[@]}"
  exit 1
fi
echo "host-check ok (inodes ${inode_pct:-?}%)"
