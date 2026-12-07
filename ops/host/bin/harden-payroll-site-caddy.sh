#!/usr/bin/env bash
# Enforce a WASM-safe Content-Security-Policy ('wasm-unsafe-eval', never
# 'unsafe-eval') and baseline security headers on any host Caddyfile site
# block serving payrollmy.com, leaving sibling site blocks (e.g. api) intact.
set -euo pipefail

CADDY_DIR=${CADDY_DIR:-/etc/caddy}
CADDY_MAIN=${CADDY_MAIN:-$CADDY_DIR/Caddyfile}
SITE_DOMAIN=${SITE_DOMAIN:-payrollmy.com}
CADDY_BIN=${CADDY_BIN:-caddy}
SYSTEMCTL_BIN=${SYSTEMCTL_BIN:-systemctl}

SITE_CSP="default-src 'self'; script-src 'self' 'wasm-unsafe-eval' https://challenges.cloudflare.com https://static.cloudflareinsights.com 'sha256-DlTXsejZP+LgYiwCB//PPGKoT/lcq5MWK1RV4bXN3wM='; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https://api.payrollmy.com https://*.googleusercontent.com; font-src 'self' data:; connect-src 'self' https://api.payrollmy.com https://challenges.cloudflare.com https://cloudflareinsights.com; frame-src https://challenges.cloudflare.com; worker-src 'self'; manifest-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"

BACKUP_FILE=""
TMP_OUT=""
cleanup_tmp() {
  if [[ -n "${BACKUP_FILE:-}" ]]; then rm -f -- "$BACKUP_FILE" || true; fi
  if [[ -n "${TMP_OUT:-}" ]]; then rm -f -- "$TMP_OUT" || true; fi
}
trap cleanup_tmp EXIT

if [[ ! -d "$CADDY_DIR" ]]; then
  echo "caddy site hardening: directory missing ($CADDY_DIR)"
  exit 0
fi

escaped_domain=${SITE_DOMAIN//./\\.}
domain_re="(^|,)[[:space:]]*(https?://)?${escaped_domain}(:[0-9]+)?([[:space:]]*,|[[:space:]]*\\{|$)"
matches=()
while IFS= read -r -d '' candidate; do
  if grep -Eq "$domain_re" "$candidate" 2>/dev/null; then
    matches+=("$candidate")
  fi
done < <(find "$CADDY_DIR" -maxdepth 2 -type f \( -name 'Caddyfile' -o -name '*.Caddyfile' -o -name '*.caddy' -o -path "$CADDY_DIR/conf.d/*" -o -path "$CADDY_DIR/sites/*" \) ! -name '*.pem' ! -name '*.key' ! -name '*.bak' -print0 2>/dev/null)

if (( ${#matches[@]} == 0 )); then
  echo "caddy site hardening: no site block for $SITE_DOMAIN"
  exit 0
fi

for cf in "${matches[@]}"; do
  base=$(basename "$cf")
  TMP_OUT=$(mktemp)

  awk_rc=0
  awk -v dom="$SITE_DOMAIN" -v csp="$SITE_CSP" -v sq="'" '
    function strip_comment(line,    i, ch, prev, in_q, out) {
      in_q = 0
      prev = ""
      out = ""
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
      in_q = 0
      prev = ""
      d = 0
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
    function header_name(line, in_hdr,    s) {
      s = strip_comment(line)
      sub(/^[ \t]+/, "", s)
      if (in_hdr) {
        if (s ~ /^\}/ || s == "") return ""
        sub(/^[+?]/, "", s)
        if (s ~ /^[A-Za-z0-9-]+([ \t]|$)/) {
          sub(/[ \t].*$/, "", s)
          return tolower(s)
        }
        return ""
      }
      if (s !~ /^header[ \t]+/) return ""
      sub(/^header[ \t]+/, "", s)
      if (s ~ /^\{/) return ""
      sub(/^[+?]/, "", s)
      if (s ~ /^[A-Za-z0-9-]+([ \t]|$)/) {
        sub(/[ \t].*$/, "", s)
        return tolower(s)
      }
      return ""
    }
    function is_hardened_csp(line) {
      return (index(line, sq "wasm-unsafe-eval" sq) > 0 && index(line, sq "unsafe-eval" sq) == 0 && index(line, "sha256-DlTXsejZP+LgYiwCB//PPGKoT/lcq5MWK1RV4bXN3wM=") > 0)
    }
    function leading_ws(line) {
      if (match(line, /^[ \t]+/)) return substr(line, RSTART, RLENGTH)
      return ""
    }
    function flush_site_block(    i, pad, seen_xfo, seen_csp, seen_coop, seen_corp, seen_xcto, seen_rp, seen_pp, hname, csp_ok, line_pad, in_hdr, hdr_depth, clean_l) {
      seen_xfo = 0; seen_csp = 0; seen_coop = 0; seen_corp = 0
      seen_xcto = 0; seen_rp = 0; seen_pp = 0
      csp_ok = 0
      pad = ""
      in_hdr = 0; hdr_depth = 0
      for (i = 1; i <= blk_n; i++) {
        if (pad == "" && blk[i] ~ /^[ \t]+[^ \t}]/) {
          pad = leading_ws(blk[i])
        }
        clean_l = strip_comment(blk[i])
        if (!in_hdr && clean_l ~ /^[ \t]*header([ \t]+[^ \t{]+)?[ \t]*\{[ \t]*$/) {
          in_hdr = 1
          hdr_depth = brace_delta(blk[i])
          continue
        }
        hname = header_name(blk[i], in_hdr)
        if (hname == "x-frame-options") seen_xfo = 1
        else if (hname == "content-security-policy") {
          seen_csp = 1
          if (is_hardened_csp(blk[i])) csp_ok = 1
        } else if (hname == "cross-origin-opener-policy") seen_coop = 1
        else if (hname == "cross-origin-resource-policy") seen_corp = 1
        else if (hname == "x-content-type-options") seen_xcto = 1
        else if (hname == "referrer-policy") seen_rp = 1
        else if (hname == "permissions-policy") seen_pp = 1
        if (in_hdr) {
          hdr_depth += brace_delta(blk[i])
          if (hdr_depth <= 0) {
            in_hdr = 0
            hdr_depth = 0
          }
        }
      }
      if (pad == "") pad = open_indent "    "

      print open_line
      if (csp_ok && seen_xfo && seen_coop && seen_corp && seen_xcto && seen_rp && seen_pp) {
        for (i = 1; i <= blk_n; i++) print blk[i]
        return
      }

      changed = 1
      print pad "# Security headers & WASM-safe CSP (managed by host-ops)."
      if (!seen_xfo) print pad "header X-Frame-Options \"DENY\""
      if (!seen_csp) print pad "header Content-Security-Policy \"" csp "\""
      if (!seen_coop) print pad "header Cross-Origin-Opener-Policy \"same-origin\""
      if (!seen_corp) print pad "header Cross-Origin-Resource-Policy \"same-origin\""
      if (!seen_xcto) print pad "header X-Content-Type-Options \"nosniff\""
      if (!seen_rp) print pad "header Referrer-Policy \"strict-origin-when-cross-origin\""
      if (!seen_pp) print pad "header Permissions-Policy \"camera=(self), geolocation=(self), microphone=()\""

      in_hdr = 0; hdr_depth = 0
      for (i = 1; i <= blk_n; i++) {
        clean_l = strip_comment(blk[i])
        if (!in_hdr && clean_l ~ /^[ \t]*header([ \t]+[^ \t{]+)?[ \t]*\{[ \t]*$/) {
          in_hdr = 1
          hdr_depth = brace_delta(blk[i])
          print blk[i]
          continue
        }
        hname = header_name(blk[i], in_hdr)
        if (hname == "content-security-policy" && !is_hardened_csp(blk[i])) {
          line_pad = leading_ws(blk[i])
          if (line_pad == "") line_pad = pad
          if (in_hdr) {
            print line_pad "Content-Security-Policy \"" csp "\""
          } else {
            print line_pad "header Content-Security-Policy \"" csp "\""
          }
        } else {
          print blk[i]
        }
        if (in_hdr) {
          hdr_depth += brace_delta(blk[i])
          if (hdr_depth <= 0) {
            in_hdr = 0
            hdr_depth = 0
          }
        }
      }
    }
    BEGIN {
      depth = 0
      in_target = 0
      matched = 0
      changed = 0
      blk_n = 0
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
      if (in_target) {
        flush_site_block()
      }
      if (!matched) exit 2
      if (!changed) exit 3
    }
  ' "$cf" > "$TMP_OUT" || awk_rc=$?

  if [[ "$awk_rc" -eq 2 ]]; then
    rm -f -- "$TMP_OUT"
    TMP_OUT=""
    echo "caddy site hardening: no site block for $SITE_DOMAIN in $base"
    continue
  elif [[ "$awk_rc" -eq 3 ]]; then
    rm -f -- "$TMP_OUT"
    TMP_OUT=""
    echo "caddy site hardening: already present in $base"
    continue
  elif [[ "$awk_rc" -ne 0 ]]; then
    echo "caddy site hardening: failed to update $base" >&2
    exit 1
  fi

  BACKUP_FILE=$(mktemp)
  cp -p -- "$cf" "$BACKUP_FILE"
  cat "$TMP_OUT" > "$cf"

  if ! "$CADDY_BIN" validate --config "$CADDY_MAIN" >/dev/null 2>&1; then
    cat "$BACKUP_FILE" > "$cf"
    echo "caddy site hardening: validation failed for $base - reverted" >&2
    exit 1
  fi

  if ! "$SYSTEMCTL_BIN" reload caddy >/dev/null 2>&1; then
    cat "$BACKUP_FILE" > "$cf"
    "$SYSTEMCTL_BIN" reload caddy >/dev/null 2>&1 || true
    echo "caddy site hardening: reload failed for $base - reverted" >&2
    exit 1
  fi

  rm -f -- "$BACKUP_FILE" "$TMP_OUT"
  BACKUP_FILE=""
  TMP_OUT=""
  echo "caddy site hardening: enabled WASM-safe CSP and security headers in $base"
done
