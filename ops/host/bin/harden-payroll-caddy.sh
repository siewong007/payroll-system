#!/usr/bin/env bash
# Enforce Cloudflare-only origin access (`respond @not_cloudflare_origin 403`)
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
  if [[ -n "${BACKUP_FILE:-}" ]]; then rm -f -- "$BACKUP_FILE" || true; fi
  if [[ -n "${TMP_OUT:-}" ]]; then rm -f -- "$TMP_OUT" || true; fi
}
trap cleanup_tmp EXIT

if [[ ! -d "$CADDY_DIR" ]]; then
  echo "caddy api hardening: directory missing ($CADDY_DIR)"
  exit 0
fi

escaped_domain=${API_DOMAIN//./\\.}
domain_re="(^|,)[[:space:]]*(https?://)?${escaped_domain}(:[0-9]+)?([[:space:]]*,|[[:space:]]*\\{|$)"
matches=()
while IFS= read -r -d '' candidate; do
  if grep -Eq "$domain_re" "$candidate" 2>/dev/null; then
    matches+=("$candidate")
  fi
done < <(find "$CADDY_DIR" -maxdepth 2 -type f \( -name 'Caddyfile' -o -name '*.Caddyfile' -o -name '*.caddy' -o -path "$CADDY_DIR/conf.d/*" -o -path "$CADDY_DIR/sites/*" \) ! -name '*.pem' ! -name '*.key' ! -name '*.bak' -print0 2>/dev/null)

if (( ${#matches[@]} == 0 )); then
  echo "caddy api hardening: no site block for $API_DOMAIN"
  exit 0
fi

for cf in "${matches[@]}"; do
  base=$(basename "$cf")
  TMP_OUT=$(mktemp)

  awk_rc=0
  awk -v dom="$API_DOMAIN" -v cidrs="$CF_CIDRS" '
    function strip_comment(line,    i, ch, prev, in_q, out) {
      in_q = 0; prev = ""; out = ""
      for (i = 1; i <= length(line); i++) {
        ch = substr(line, i, 1)
        if (ch == "\"" && prev != "\\") {
          in_q = !in_q
        } else if (ch == "#" && !in_q && (i == 1 || prev == " " || prev == "\t")) {
          break
        }
        out = out ch
        prev = ch
      }
      return out
    }
    function brace_delta(line,    clean, i, ch, prev, in_q, d) {
      clean = strip_comment(line)
      in_q = 0; prev = ""; d = 0
      for (i = 1; i <= length(clean); i++) {
        ch = substr(clean, i, 1)
        if (ch == "\"" && prev != "\\") {
          in_q = !in_q
        } else if (!in_q) {
          if (ch == "{") d++
          else if (ch == "}") d--
        }
        prev = ch
      }
      return d
    }
    function starts_site_block(line, target,    clean, pos, before, n, i, tok, toks) {
      clean = strip_comment(line)
      if (clean !~ /\{[ \t]*$/) return 0
      pos = index(clean, "{")
      if (pos <= 1) return 0
      before = substr(clean, 1, pos - 1)
      n = split(before, toks, /,[ \t]*/)
      for (i = 1; i <= n; i++) {
        tok = toks[i]
        gsub(/^[ \t]+|[ \t]+$/, "", tok)
        sub(/^https?:\/\//, "", tok)
        sub(/:[0-9]+$/, "", tok)
        if (tok == target) return 1
      }
      return 0
    }
    function leading_ws(line) {
      if (match(line, /^[ \t]+/)) return substr(line, RSTART, RLENGTH)
      return ""
    }
    function flush_site_block(    i, pad, seen_respond, seen_matcher, clean_line) {
      seen_respond = 0
      seen_matcher = 0
      pad = ""
      for (i = 1; i <= blk_n; i++) {
        if (pad == "" && blk[i] ~ /^[ \t]+[^ \t}]/) {
          pad = leading_ws(blk[i])
        }
        clean_line = strip_comment(blk[i])
        if (clean_line ~ /^[ \t]*respond[ \t]+@not_cloudflare(_origin)?[ \t]+403([ \t]|$)/) {
          seen_respond = 1
        }
        if (clean_line ~ /^[ \t]*@not_cloudflare_origin[ \t]+not[ \t]+remote_ip[ \t]+/) {
          seen_matcher = 1
        }
      }
      if (pad == "") pad = open_indent "    "

      print open_line
      if (seen_respond) {
        for (i = 1; i <= blk_n; i++) print blk[i]
        return
      }

      changed = 1
      if (!seen_matcher) {
        print pad "# Enforce Cloudflare-only origin access and strip spoofable proxy headers (managed by host-ops)."
        print pad "@not_cloudflare_origin not remote_ip " cidrs
        print pad "respond @not_cloudflare_origin 403"
        print pad "request_header @not_cloudflare_origin -CF-Connecting-IP"
        print pad "request_header @not_cloudflare_origin -X-Real-IP"
      } else {
        print pad "respond @not_cloudflare_origin 403"
      }
      for (i = 1; i <= blk_n; i++) print blk[i]
    }
    BEGIN {
      depth = 0; in_target = 0; matched = 0; changed = 0; blk_n = 0
    }
    {
      if (in_target) {
        blk[++blk_n] = $0
        depth += brace_delta($0)
        if (depth <= 0) {
          depth = 0
          flush_site_block()
          in_target = 0
          blk_n = 0
        }
        next
      }

      if (depth == 0 && starts_site_block($0, dom)) {
        matched = 1
        open_line = $0
        open_indent = leading_ws($0)
        blk_n = 0
        depth += brace_delta($0)
        if (depth <= 0) {
          depth = 0
          print open_line
        } else {
          in_target = 1
        }
        next
      }

      depth += brace_delta($0)
      if (depth < 0) depth = 0
      print
    }
    END {
      if (in_target) flush_site_block()
      if (!matched) exit 2
      if (!changed) exit 3
    }
  ' "$cf" > "$TMP_OUT" || awk_rc=$?

  if [[ "$awk_rc" -eq 2 ]]; then
    rm -f -- "$TMP_OUT"
    TMP_OUT=""
    echo "caddy api hardening: no site block for $API_DOMAIN in $base"
    continue
  elif [[ "$awk_rc" -eq 3 ]]; then
    rm -f -- "$TMP_OUT"
    TMP_OUT=""
    echo "caddy api hardening: already present in $base"
    continue
  elif [[ "$awk_rc" -ne 0 ]]; then
    echo "caddy api hardening: failed to inject rules into $base" >&2
    exit 1
  fi

  BACKUP_FILE=$(mktemp)
  cp -p -- "$cf" "$BACKUP_FILE"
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
  echo "caddy api hardening: enabled Cloudflare-only origin enforcement in $base"
done
