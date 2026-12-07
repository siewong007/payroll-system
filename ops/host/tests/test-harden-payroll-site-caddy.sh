#!/usr/bin/env bash
# Verify host SPA Caddyfile WASM-safe CSP & security-header injection,
# legacy CSP upgrade, idempotency, block isolation, and revert-on-error.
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

# 1. Injects CSP & security headers into unhardened payrollmy.com while leaving api.payrollmy.com intact
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
payrollmy.com {
    root * /opt/payrollmy-site
    encode zstd gzip
}

api.payrollmy.com {
    header ?Content-Security-Policy "default-src 'none'; frame-ancestors 'none'"
    reverse_proxy 127.0.0.1:8080
}
EOF

: > "$TEST_CALL_LOG"
: > "$TEST_RELOAD_COUNT_FILE"
out=$(bash "$here/bin/harden-payroll-site-caddy.sh")
grep -Fq 'caddy site hardening: enabled WASM-safe CSP and security headers in payrollmy.Caddyfile' <<<"$out"
grep -Fq "'wasm-unsafe-eval'" "$CADDY_DIR/payrollmy.Caddyfile"
! grep -Fq "'unsafe-eval'" "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header X-Frame-Options "DENY"' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header X-Content-Type-Options "nosniff"' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header Cross-Origin-Opener-Policy "same-origin"' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header Cross-Origin-Resource-Policy "same-origin"' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header Referrer-Policy "strict-origin-when-cross-origin"' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header Permissions-Policy "camera=(self), geolocation=(self), microphone=()"' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq "caddy validate --config $CADDY_MAIN" "$TEST_CALL_LOG"
grep -Fq 'systemctl reload caddy' "$TEST_CALL_LOG"

api_block=$(awk '/^api\.payrollmy\.com / { p = 1 } p { print } p && /^\}/ { p = 0 }' "$CADDY_DIR/payrollmy.Caddyfile")
[[ "$(grep -c 'Content-Security-Policy' <<<"$api_block")" -eq 1 ]]
grep -Fq "default-src 'none'; frame-ancestors 'none'" <<<"$api_block"
[[ "$(grep -c 'X-Frame-Options' <<<"$api_block" || true)" -eq 0 ]]

# 2. Re-run is a strict no-op
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/after_first.Caddyfile"
: > "$TEST_CALL_LOG"
out2=$(bash "$here/bin/harden-payroll-site-caddy.sh")
grep -Fq 'caddy site hardening: already present in payrollmy.Caddyfile' <<<"$out2"
diff -u "$tmp/after_first.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"
[[ ! -s "$TEST_CALL_LOG" ]]

# 3. Upgrades legacy CSP without duplicating existing X-Frame-Options or Content-Security-Policy
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
payrollmy.com {
    root * /opt/payrollmy-site
    header X-Frame-Options "DENY"
    header Content-Security-Policy "default-src 'self'; script-src 'self' 'unsafe-eval'"
}
EOF
: > "$TEST_CALL_LOG"
out3=$(bash "$here/bin/harden-payroll-site-caddy.sh")
grep -Fq 'caddy site hardening: enabled WASM-safe CSP and security headers in payrollmy.Caddyfile' <<<"$out3"
[[ "$(grep -c 'Content-Security-Policy' "$CADDY_DIR/payrollmy.Caddyfile")" -eq 1 ]]
[[ "$(grep -c 'X-Frame-Options' "$CADDY_DIR/payrollmy.Caddyfile")" -eq 1 ]]
grep -Fq "'wasm-unsafe-eval'" "$CADDY_DIR/payrollmy.Caddyfile"
! grep -Fq "'unsafe-eval'" "$CADDY_DIR/payrollmy.Caddyfile"

# 4. Matches scheme and multi-hostname blocks (e.g. https://payrollmy.com, www.payrollmy.com)
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
https://payrollmy.com, www.payrollmy.com {
    root * /opt/payrollmy-site
}
EOF
: > "$TEST_CALL_LOG"
out4=$(bash "$here/bin/harden-payroll-site-caddy.sh")
grep -Fq 'caddy site hardening: enabled WASM-safe CSP and security headers in payrollmy.Caddyfile' <<<"$out4"
grep -Fq "'wasm-unsafe-eval'" "$CADDY_DIR/payrollmy.Caddyfile"

# 4b. Multi-line header { ... } block with CSP missing sibling headers adds only missing headers & upgrades CSP hash
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
payrollmy.com {
    header {
        X-Frame-Options "DENY"
        Content-Security-Policy "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'"
    }
    root * /opt/payrollmy-site
}
EOF
: > "$TEST_CALL_LOG"
out4b=$(bash "$here/bin/harden-payroll-site-caddy.sh")
grep -Fq 'caddy site hardening: enabled WASM-safe CSP and security headers in payrollmy.Caddyfile' <<<"$out4b"
[[ "$(grep -c 'X-Frame-Options' "$CADDY_DIR/payrollmy.Caddyfile")" -eq 1 ]]
[[ "$(grep -c 'Content-Security-Policy' "$CADDY_DIR/payrollmy.Caddyfile")" -eq 1 ]]
grep -Fq 'sha256-DlTXsejZP+LgYiwCB//PPGKoT/lcq5MWK1RV4bXN3wM=' "$CADDY_DIR/payrollmy.Caddyfile"
grep -Fq 'header X-Content-Type-Options "nosniff"' "$CADDY_DIR/payrollmy.Caddyfile"

# 5. Validation failure reverts verbatim and skips reload
cat >"$CADDY_DIR/payrollmy.Caddyfile" <<'EOF'
payrollmy.com {
    root * /opt/payrollmy-site
}
EOF
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/orig_validate_fail.Caddyfile"
: > "$TEST_CALL_LOG"
if CADDY_VALIDATE_EXIT=1 bash "$here/bin/harden-payroll-site-caddy.sh" >"$tmp/err.out" 2>&1; then
  echo 'expected validation failure to exit non-zero' >&2
  exit 1
fi
grep -Fq 'validation failed for payrollmy.Caddyfile - reverted' "$tmp/err.out"
diff -u "$tmp/orig_validate_fail.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"
! grep -Fq 'systemctl reload' "$TEST_CALL_LOG"

# 6. Reload failure reverts verbatim and executes fallback reload
cp -p "$CADDY_DIR/payrollmy.Caddyfile" "$tmp/orig_reload_fail.Caddyfile"
: > "$TEST_CALL_LOG"
printf '0\n' > "$TEST_RELOAD_COUNT_FILE"
if RELOAD_FAIL_ONCE=1 bash "$here/bin/harden-payroll-site-caddy.sh" >"$tmp/err2.out" 2>&1; then
  echo 'expected reload failure to exit non-zero' >&2
  exit 1
fi
grep -Fq 'reload failed for payrollmy.Caddyfile - reverted' "$tmp/err2.out"
diff -u "$tmp/orig_reload_fail.Caddyfile" "$CADDY_DIR/payrollmy.Caddyfile"
[[ "$(grep -c '^systemctl reload caddy$' "$TEST_CALL_LOG")" -eq 2 ]]

echo 'harden-payroll-site-caddy tests passed'
