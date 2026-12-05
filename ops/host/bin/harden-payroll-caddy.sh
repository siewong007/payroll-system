#!/usr/bin/env bash
# Strip spoofable Cloudflare/proxy client-IP headers from non-Cloudflare peers
# inside any host Caddyfile block serving api.payrollmy.com.
set -euo pipefail

CADDY_DIR=${CADDY_DIR:-/etc/caddy}
CADDY_MAIN=${CADDY_MAIN:-$CADDY_DIR/Caddyfile}
API_DOMAIN=${API_DOMAIN:-api.payrollmy.com}
CADDY_BIN=${CADDY_BIN:-caddy}
SYSTEMCTL_BIN=${SYSTEMCTL_BIN:-systemctl}

CF_CIDRS="173.245.48.0/20 103.21.244.0/22 103.22.200.0/22 103.31.4.0/22 141.101.64.0/18 108.162.192.0/18 190.93.240.0/20 188.114.96.0/20 197.234.240.0/22 198.41.128.0/17 162.158.0.0/15 104.16.0.0/13 104.24.0.0/14 172.64.0.0/13 131.0.72.0/22 2400:cb00::/32 2606:4700::/32 2803:f800::/32 2405:b500::/32 2405:8100::/32 2a06:98c0::/29 2c0f:f248::/32"

BACKUP_FILE=""
TMP_OUT=""
cleanup_tmp() {
  [[ -n "${BACKUP_FILE:-}" ]] && rm -f -- "$BACKUP_FILE" || true
  [[ -n "${TMP_OUT:-}" ]] && rm -f -- "$TMP_OUT" || true
}
trap cleanup_tmp EXIT

if [[ ! -d "$CADDY_DIR" ]]; then
  echo "caddy api hardening: directory missing ($CADDY_DIR)"
  exit 0
fi

domain_re="^[[:space:]]*${API_DOMAIN//./\\.}[[:space:]]*\\{"
matches=()
while IFS= read -r -d '' candidate; do
  if grep -Eq "$domain_re" "$candidate" 2>/dev/null; then
    matches+=("$candidate")
  fi
done < <(find "$CADDY_DIR" -maxdepth 2 -type f \( -name 'Caddyfile' -o -name '*.Caddyfile' \) -print0 2>/dev/null)

if (( ${#matches[@]} == 0 )); then
  echo "caddy api hardening: no site block for $API_DOMAIN"
  exit 0
fi

for cf in "${matches[@]}"; do
  base=$(basename "$cf")
  if grep -Eq 'respond[[:space:]]+@not_cloudflare[[:space:]]+403|request_header[[:space:]]+.*-CF-Connecting-IP' "$cf" 2>/dev/null; then
    echo "caddy api hardening: already present in $base"
    continue
  fi

  BACKUP_FILE=$(mktemp)
  TMP_OUT=$(mktemp)
  cp -p -- "$cf" "$BACKUP_FILE"

  if ! awk -v dom="$API_DOMAIN" -v cidrs="$CF_CIDRS" '
    function starts_site_block(line, target,    trimmed) {
      trimmed = line
      sub(/^[ \t]+/, "", trimmed)
      if (substr(trimmed, 1, length(target)) != target) return 0
      trimmed = substr(trimmed, length(target) + 1)
      sub(/^[ \t]+/, "", trimmed)
      return substr(trimmed, 1, 1) == "{"
    }
    BEGIN { injected = 0 }
    {
      print
      if (!injected && starts_site_block($0, dom)) {
        indent = ""
        if (match($0, /^[ \t]+/)) {
          indent = substr($0, RSTART, RLENGTH)
        }
        pad = indent "    "
        print pad "# Strip spoofable Cloudflare/proxy IP headers from non-Cloudflare peers (managed by host-ops)."
        print pad "@not_cloudflare_origin not remote_ip " cidrs
        print pad "request_header @not_cloudflare_origin -CF-Connecting-IP"
        print pad "request_header @not_cloudflare_origin -X-Real-IP"
        injected = 1
      }
    }
    END {
      if (!injected) exit 2
    }
  ' "$cf" > "$TMP_OUT"; then
    echo "caddy api hardening: failed to inject rules into $base" >&2
    exit 1
  fi

  cat "$TMP_OUT" > "$cf"

  if ! "$CADDY_BIN" validate --config "$CADDY_MAIN" >/dev/null 2>&1; then
    cat "$BACKUP_FILE" > "$cf"
    echo "caddy api hardening: validation failed for $base - reverted" >&2
    exit 1
  fi

  if ! "$SYSTEMCTL_BIN" reload caddy >/dev/null 2>&1; then
    cat "$BACKUP_FILE" > "$cf"
    "$SYSTEMCTL_BIN" reload caddy >/dev/null 2>&1 || true
    echo "caddy api hardening: reload failed for $base - reverted" >&2
    exit 1
  fi

  rm -f -- "$BACKUP_FILE" "$TMP_OUT"
  BACKUP_FILE=""
  TMP_OUT=""
  echo "caddy api hardening: enabled CF-Connecting-IP stripping in $base"
done
