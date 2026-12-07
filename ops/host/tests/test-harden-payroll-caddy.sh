#!/usr/bin/env bash
# Verify host API Caddyfile Cloudflare IP-header stripping injection, idempotency,
# and revert-on-error behaviour.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

mkdir -p "$tmp/bin" "$tmp/etc-caddy"

cat >"$tmp/bin/caddy" <<'STUB'
#!/usr/bin/env bash
set -eu
echo "caddy $*" >> "$TEST_CALL_LOG"
exit "${CADDY_VALIDATE_EXIT:-0}"
STUB
chmod +x "$tmp/bin/caddy"

cat >"$tmp/bin/systemctl" <<'STUB'
#!/usr/bin/env bash
set -eu
echo "systemctl $*" >> "$TEST_CALL_LOG"
count=0
if [[ -f "$TEST_RELOAD_COUNT_FILE" ]]; then
  count=$(cat "$TEST_RELOAD_COUNT_FILE")
fi
count=$((count + 1))
printf '%s\n' "$count" > "$TEST_RELOAD_COUNT_FILE"
if [[ "${RELOAD_FAIL_ONCE:-0}" == "1" && "$count" -eq 1 ]]; then
  exit 1
fi
exit "${SYSTEMCTL_RELOAD_EXIT:-0}"
STUB
chmod +x "$tmp/bin/systemctl"

export CADDY_DIR="$tmp/etc-caddy"
export CADDY_MAIN="$tmp/etc-caddy/Caddyfile"
export CADDY_BIN="$tmp/bin/caddy"
export SYSTEMCTL_BIN="$tmp/bin/systemctl"
export TEST_CALL_LOG="$tmp/calls.log"
export TEST_RELOAD_COUNT_FILE="$tmp/reload.count"

printf 'import /etc/caddy/payrollmy.Caddyfile\n' > "$CADDY_MAIN"

# 1. Injects into unhardened api.payrollmy.com block and leaves payrollmy.com intact
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
payrollmy.com {
    root * /opt/payrollmy-site
}

api.payrollmy.com {
    tls {$TLS_PAYROLL}
    reverse_proxy 127.0.0.1:8080
}
EOF

: > "$TEST_CALL_LOG"
: > "$TEST_RELOAD_COUNT_FILE"
out=$(bash "$here/bin/harden-payroll-caddy.sh")
grep -Fq 'caddy api hardening: enabled Cloudflare-only origin enforcement in payrollmy.Caddyfile' <<<"$out"
grep -Fq 'respond @not_cloudflare_origin 403' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'request_header @not_cloudflare_origin -CF-Connecting-IP' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'request_header @not_cloudflare_origin -X-Real-IP' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq "caddy validate --config $CADDY_MAIN" "$TEST_CALL_LOG"
grep -Fq 'systemctl reload caddy' "$TEST_CALL_LOG"

# Verify injection only appears inside api.payrollmy.com
[[ "$(grep -c '@not_cloudflare_origin' "$CADDY_DIR/payrollmy.Caddyfile")" -eq 4 ]]
frontend_block=$(awk '/^payrollmy\.com / { p = 1 } p { print } p && /^\}/ { p = 0 }' "$CADDY_DIR/payrollmy.Caddyfile")
[[ "$(grep -c 'request_header\|respond' <<<"$frontend_block" || true)" -eq 0 ]]

# 2. Re-run is a strict no-op (no duplicate lines, no second reload)
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/after_first.Caddyfile"
: > "$TEST_CALL_LOG"
out2=$(bash "$here/bin/harden-payroll-caddy.sh")
grep -Fq 'caddy api hardening: already present in payrollmy.Caddyfile' <<<"$out2"
diff -u "$tmp/after_first.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"
[[ ! -s "$TEST_CALL_LOG" ]]

# 2b. Legacy header-strip-only block upgrades to include respond 403
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
https://api.payrollmy.com {
    @not_cloudflare_origin not remote_ip 173.245.48.0/20
    request_header @not_cloudflare_origin -CF-Connecting-IP
    reverse_proxy 127.0.0.1:8080
}
EOF
out2b=$(bash "$here/bin/harden-payroll-caddy.sh")
grep -Fq 'caddy api hardening: enabled Cloudflare-only origin enforcement in payrollmy.Caddyfile' <<<"$out2b"
grep -Fq 'respond @not_cloudflare_origin 403' "$CADDY_DIR/payrollmy.Caddyfile"

# 3. File already hardened with `respond @not_cloudflare 403` is a no-op
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
api.payrollmy.com {
    @not_cloudflare not remote_ip 173.245.48.0/20
    respond @not_cloudflare 403
    reverse_proxy 127.0.0.1:8080
}
EOF
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/respond_only.Caddyfile"
out3=$(bash "$here/bin/harden-payroll-caddy.sh")
grep -Fq 'caddy api hardening: already present in payrollmy.Caddyfile' <<<"$out3"
diff -u "$tmp/respond_only.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"

# 4. Validation failure reverts verbatim and skips reload
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
api.payrollmy.com {
    reverse_proxy 127.0.0.1:8080
}
EOF
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/orig_validate_fail.Caddyfile"
: > "$TEST_CALL_LOG"
if CADDY_VALIDATE_EXIT=1 bash "$here/bin/harden-payroll-caddy.sh" >"$tmp/err.out" 2>&1; then
  echo 'expected validation failure to exit non-zero' >&2
  exit 1
fi
grep -Fq 'validation failed for payrollmy.Caddyfile - reverted' "$tmp/err.out"
diff -u "$tmp/orig_validate_fail.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"
! grep -Fq 'systemctl reload' "$TEST_CALL_LOG"

# 5. Reload failure reverts verbatim and calls fallback reload
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/orig_reload_fail.Caddyfile"
: > "$TEST_CALL_LOG"
printf '0\n' > "$TEST_RELOAD_COUNT_FILE"
if RELOAD_FAIL_ONCE=1 bash "$here/bin/harden-payroll-caddy.sh" >"$tmp/err2.out" 2>&1; then
  echo 'expected reload failure to exit non-zero' >&2
  exit 1
fi
grep -Fq 'reload failed for payrollmy.Caddyfile - reverted' "$tmp/err2.out"
diff -u "$tmp/orig_reload_fail.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"
[[ "$(grep -c '^systemctl reload caddy$' "$TEST_CALL_LOG")" -eq 2 ]]

echo 'harden-payroll-caddy tests passed'
