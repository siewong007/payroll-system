#!/usr/bin/env bash
# Nightly encrypted off-host copy of every stack's backups (free tier only).
#
# Destination: any rclone remote named "offsite" (intended: a Google Drive
# account's free 15 GB, which needs no card and simply stops accepting files
# when full - it can never bill). Everything is wrapped in an rclone "crypt"
# layer, so file contents AND names are encrypted before they leave the host.
#
# Configured by two secrets (see ops/host/README.md):
#   OFFSITE_RCLONE_CONF   - the [offsite] section from `rclone config`
#   OFFSITE_CRYPT_PASSWORD - long random passphrase (keep a copy off this host!)
# Without them the job logs "not configured" and exits 0.
set -Eeuo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

KEEP_DAYS=${OFFSITE_KEEP_DAYS:-14}
FOLDER=${OFFSITE_FOLDER:-vps-av1w-backups}
USAGE_WARN_PCT=${OFFSITE_USAGE_WARN_PCT:-85}

if ! ho_has_secret OFFSITE_RCLONE_CONF || ! ho_has_secret OFFSITE_CRYPT_PASSWORD; then
  echo "offsite backup not configured (OFFSITE_RCLONE_CONF / OFFSITE_CRYPT_PASSWORD missing); skipping"
  exit 0
fi
command -v rclone >/dev/null 2>&1 || { echo "rclone is not installed" >&2; exit 1; }

conf="$HOST_OPS_STATE/rclone/rclone.conf"
install -d -m 0700 "$HOST_OPS_STATE/rclone"
# Seed once; afterwards rclone keeps refreshed OAuth tokens in this file. A new
# secret value (different checksum) replaces it.
seed_sum=$(sha256sum "$HOST_OPS_SECRETS/OFFSITE_RCLONE_CONF" | cut -d' ' -f1)
if [[ ! -s "$conf" || "$(cat "$conf.seed" 2>/dev/null)" != "$seed_sum" ]]; then
  install -m 0600 "$HOST_OPS_SECRETS/OFFSITE_RCLONE_CONF" "$conf"
  printf '%s' "$seed_sum" > "$conf.seed"
fi
grep -q '^\[offsite\]' "$conf" || { echo "OFFSITE_RCLONE_CONF has no [offsite] section" >&2; exit 1; }

export RCLONE_CONFIG="$conf"
export RCLONE_CONFIG_OFFSITECRYPT_TYPE=crypt
export RCLONE_CONFIG_OFFSITECRYPT_REMOTE="offsite:$FOLDER"
export RCLONE_CONFIG_OFFSITECRYPT_FILENAME_ENCRYPTION=standard
export RCLONE_CONFIG_OFFSITECRYPT_DIRECTORY_NAME_ENCRYPTION=true
RCLONE_CONFIG_OFFSITECRYPT_PASSWORD=$(ho_secret OFFSITE_CRYPT_PASSWORD | rclone obscure -)
export RCLONE_CONFIG_OFFSITECRYPT_PASSWORD
common=(--transfers 2 --checkers 4 --bwlimit 8M --retries 3 --low-level-retries 10 --stats-one-line --stats 0 -q)

# label|source dir|include pattern(s, comma separated)
sources=(
  "payroll|/opt/payroll/backups|nightly-*,uploads-*"
  "saliminn|/opt/saliminn/backups|nightly-*,uploads-*"
  "online-shopping|/opt/online-shopping/backups|*.age,*.sha256"
  "grace-ride|/opt/grace-ride/backups|nightly-*"
)

failed=()
copied=0
for entry in "${sources[@]}"; do
  IFS='|' read -r label dir patterns <<<"$entry"
  [[ -d "$dir" ]] || { echo "skip $label: $dir does not exist"; continue; }
  inc=()
  IFS=',' read -r -a pats <<<"$patterns"
  for p in "${pats[@]}"; do inc+=(--include "$p"); done
  # Only recent files; older ones are already off-host or past retention.
  if rclone copy "$dir" "offsitecrypt:$label" "${inc[@]}" --max-age 3d --max-depth 1 "${common[@]}"; then
    n=$(rclone lsf "offsitecrypt:$label" --files-only 2>/dev/null | wc -l)
    echo "ok $label: $n file(s) off-host"
    copied=$((copied + 1))
  else
    failed+=("$label")
  fi
  rclone delete "offsitecrypt:$label" --min-age "${KEEP_DAYS}d" "${common[@]}" || true
done

# Free tier guard: warn well before the account fills up.
about=$(rclone about offsite: --json 2>/dev/null || true)
if [[ -n "$about" ]] && command -v jq >/dev/null 2>&1; then
  total=$(jq -r '.total // empty' <<<"$about")
  used=$(jq -r '.used // empty' <<<"$about")
  if [[ "$total" =~ ^[0-9]+$ && "$used" =~ ^[0-9]+$ ]] && (( total > 0 )); then
    pct=$((used * 100 / total))
    echo "offsite account usage: ${pct}%"
    if (( pct >= USAGE_WARN_PCT )); then
      failed+=("offsite storage ${pct}% full (lower OFFSITE_KEEP_DAYS)")
    fi
  fi
fi

if (( ${#failed[@]} > 0 )); then
  echo "offsite copy FAILED for: ${failed[*]}" >&2
  exit 1
fi
echo "offsite copy complete for $copied stack(s); remote retention ${KEEP_DAYS} days"
