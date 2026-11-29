#!/usr/bin/env bash
# Idempotent installer for the vps-av1w host-ops bundle (monitoring, backups,
# hardening). Run as root by .github/workflows/host-ops.yml:
#
#   install.sh <bundle-dir> [install|report]
#
# <bundle-dir>/secrets/<NAME> holds one GitHub secret per file (0600). Only the
# names in ALLOWED_SECRETS are accepted; a name that is absent from the bundle
# is removed from the host, so deleting a GitHub secret turns its feature off.
#
# Output printed here lands in a PUBLIC Actions log: it reports only on/off
# states and counts - never addresses, IPs, paths of secrets or values. The
# detailed report is mailed to the alert address instead.
set -Eeuo pipefail

BUNDLE=${1:?bundle dir required}
MODE=${2:-install}
HOST_OPS_DIR=/opt/host-ops
export HOST_OPS_DIR
ALLOWED_SECRETS=(
  ALERT_EMAIL HC_PING_KEY
  OFFSITE_RCLONE_CONF OFFSITE_CRYPT_PASSWORD
  GC_PROM_URL GC_PROM_USER GC_LOKI_URL GC_LOKI_USER GC_API_TOKEN
  CF_ORIGIN_PAYROLL_PEM CF_ORIGIN_SALIMINN_PEM CF_ORIGIN_EKOWAY_PEM
)
# Existing jobs (owned by other repos) that get the heartbeat + mail hook.
EXTERNAL_UNITS=(
  payroll-backup.service payroll-watchdog.service
  saliminn-backup.service saliminn-backup-health.service
  saliminn-staging-backup.service
  online-shopping-backup.service online-shopping-backup-health.service
  online-shopping-disk-usage.service
)
OUR_TIMERS=(check graceride-backup offsite restore-drill prune security)

[[ $EUID -eq 0 ]] || { echo "must run as root" >&2; exit 1; }
[[ -d "$BUNDLE/bin" && -d "$BUNDLE/systemd" && -d "$BUNDLE/conf" ]] || { echo "bad bundle" >&2; exit 1; }

summary=()    # public, sanitized
details=()    # mailed only
say() { summary+=("$*"); details+=("$*"); printf '%s\n' "$*"; }
note() { details+=("$*"); }
apt_install() {
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=300 install -y --no-install-recommends "$@" >/dev/null
}
apt_updated=false
apt_update_once() {
  $apt_updated && return 0
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=300 update -qq >/dev/null 2>&1 || true
  apt_updated=true
}
unit_exists() { [[ -n "$(systemctl list-unit-files --no-legend "$1" 2>/dev/null)" ]]; }

report_units() {
  local u result status when
  echo "--- host-ops job status ---"
  for t in "${OUR_TIMERS[@]}"; do
    u="host-ops-$t.service"
    unit_exists "$u" || { echo "$u: not installed"; continue; }
    result=$(systemctl show "$u" -p Result --value 2>/dev/null)
    status=$(systemctl show "$u" -p ExecMainStatus --value 2>/dev/null)
    when=$(systemctl show "$u" -p ExecMainExitTimestamp --value 2>/dev/null)
    next=$(systemctl show "host-ops-$t.timer" -p NextElapseUSecRealtime --value 2>/dev/null)
    echo "$u: last=${when:-never} result=${result:-?} exit=${status:-?} next=${next:-?}"
  done
  for u in "${EXTERNAL_UNITS[@]}"; do
    unit_exists "$u" || continue
    result=$(systemctl show "$u" -p Result --value 2>/dev/null)
    when=$(systemctl show "$u" -p ExecMainExitTimestamp --value 2>/dev/null)
    hooked=no
    [[ -f "/etc/systemd/system/$u.d/50-host-ops.conf" ]] && hooked=yes
    echo "$u: last=${when:-never} result=${result:-?} hook=$hooked"
  done
  echo "fail2ban: $(systemctl is-active fail2ban 2>/dev/null || true)"
  echo "unattended-upgrades: $(systemctl is-enabled unattended-upgrades 2>/dev/null || true)"
  if unit_exists alloy.service; then echo "alloy: $(systemctl is-active alloy 2>/dev/null || true)"; else echo "alloy: not installed"; fi
  if command -v fail2ban-client >/dev/null 2>&1 && fail2ban-client ping >/dev/null 2>&1; then
    echo "fail2ban sshd: $(fail2ban-client status sshd 2>/dev/null | sed -n 's/.*Total banned:[[:space:]]*/total banned /p')"
  fi
  # payroll-watchdog's own messages are written to be secret-free (see
  # deploy/payroll-watchdog.sh), so its latest one is safe for a public log.
  if [[ "$(systemctl show payroll-watchdog.service -p Result --value 2>/dev/null)" != "success" ]]; then
    echo "payroll-watchdog last message: $(journalctl -t payroll-watchdog -n 1 -o cat --no-pager 2>/dev/null | cut -c1-300)"
  fi
  echo "disk /: $(df --output=pcent / | tail -n 1 | tr -d ' ') used, inodes $(df --output=ipcent / | tail -n 1 | tr -d ' ')"
  echo "memory available: $(awk '/MemAvailable/ {printf "%d MB", $2/1024}' /proc/meminfo)"
  echo "containers running: $(docker ps -q 2>/dev/null | wc -l), unhealthy: $(docker ps -q --filter health=unhealthy 2>/dev/null | wc -l)"
  local d n
  for d in /opt/payroll/backups /opt/saliminn/backups /opt/online-shopping/backups /opt/grace-ride/backups; do
    [[ -d "$d" ]] || { echo "backups $(basename "$(dirname "$d")"): none"; continue; }
    n=$(find "$d" -maxdepth 1 -type f \( -name '*.dump' -o -name '*.age' -o -name '*.tar.gz' \) | wc -l)
    echo "backups $(basename "$(dirname "$d")"): $n file(s), $(du -sh "$d" 2>/dev/null | cut -f1), newest $(find "$d" -maxdepth 1 -type f \( -name '*.dump' -o -name '*.age' \) -printf '%TY-%Tm-%Td %TH:%TM UTC\n' 2>/dev/null | sort | tail -n 1)"
  done
}

if [[ "$MODE" == "report" ]]; then
  report_units
  exit 0
fi

# ---------------------------------------------------------------- files
install -d -m 0755 "$HOST_OPS_DIR" "$HOST_OPS_DIR/bin" "$HOST_OPS_DIR/conf"
install -d -m 0700 "$HOST_OPS_DIR/secrets" /var/lib/host-ops
install -m 0755 "$BUNDLE"/bin/*.sh "$HOST_OPS_DIR/bin/"
install -m 0644 "$BUNDLE"/conf/* "$HOST_OPS_DIR/conf/"
for name in "${ALLOWED_SECRETS[@]}"; do
  if [[ -s "$BUNDLE/secrets/$name" ]]; then
    install -m 0600 "$BUNDLE/secrets/$name" "$HOST_OPS_DIR/secrets/$name"
  else
    rm -f "$HOST_OPS_DIR/secrets/$name"
  fi
done
# Refuse anything not on the allow-list.
find "$HOST_OPS_DIR/secrets" -type f | while read -r f; do
  n=$(basename "$f"); keep=false
  for a in "${ALLOWED_SECRETS[@]}"; do [[ "$n" == "$a" ]] && keep=true; done
  $keep || rm -f "$f"
done
# shellcheck source=bin/lib.sh
source "$HOST_OPS_DIR/bin/lib.sh"
has() { ho_has_secret "$1"; }

if alert_to=$(ho_alert_email); then
  say "alert email: configured ($(has ALERT_EMAIL && echo GitHub secret || echo workflow-monitor MAIL_TO))"
  note "alert recipient: $alert_to"
else
  say "alert email: NOT configured (set ALERT_EMAIL)"
fi
command -v sendmail >/dev/null 2>&1 && say "sendmail: present" || say "sendmail: MISSING - mail alerts cannot be sent"

# ------------------------------------------------------------- packages
need=()
command -v fail2ban-client >/dev/null 2>&1 || need+=(fail2ban)
command -v lynis >/dev/null 2>&1 || need+=(lynis)
dpkg -s unattended-upgrades >/dev/null 2>&1 || need+=(unattended-upgrades)
command -v jq >/dev/null 2>&1 || need+=(jq)
if has OFFSITE_RCLONE_CONF && ! command -v rclone >/dev/null 2>&1; then need+=(rclone); fi
if (( ${#need[@]} > 0 )); then
  apt_update_once
  if apt_install "${need[@]}"; then say "packages installed: ${need[*]}"; else say "WARNING: package install failed for: ${need[*]}"; fi
else
  say "packages: all present"
fi

# --------------------------------------------------- unattended upgrades
install -m 0644 "$BUNDLE/conf/52host-ops-unattended-upgrades" /etc/apt/apt.conf.d/52host-ops-unattended-upgrades
install -m 0644 "$BUNDLE/conf/20host-ops-auto-upgrades" /etc/apt/apt.conf.d/20host-ops-auto-upgrades
install -d -m 0755 /etc/needrestart/conf.d
install -m 0644 "$BUNDLE/conf/needrestart-host-ops.conf" /etc/needrestart/conf.d/50-host-ops.conf
if dpkg -s unattended-upgrades >/dev/null 2>&1; then
  systemctl enable --now unattended-upgrades >/dev/null 2>&1 || true
  systemctl enable --now apt-daily.timer apt-daily-upgrade.timer >/dev/null 2>&1 || true
  say "unattended-upgrades: security-only, no auto-reboot, Docker/containerd/Caddy excluded, needrestart list-only"
fi

# ------------------------------------------------------------- fail2ban
if command -v fail2ban-client >/dev/null 2>&1; then
  banaction=""
  if command -v nft >/dev/null 2>&1 && nft add table inet host_ops_probe >/dev/null 2>&1; then
    nft delete table inet host_ops_probe >/dev/null 2>&1 || true
    banaction=nftables-allports
  elif command -v iptables >/dev/null 2>&1 && iptables -w -L INPUT -n >/dev/null 2>&1; then
    banaction=iptables-allports
  fi
  # How do SSH clients appear? If every accepted login comes from one private
  # address the NAT hides real IPs and banning is pointless (and ignored).
  srcs=$(journalctl -u ssh -u sshd --since "-14 days" --no-pager -o cat 2>/dev/null \
    | sed -n 's/^Accepted [a-z-]* for [^ ]* from \([^ ]*\) port.*/\1/p' | sort -u || true)
  n_src=$(grep -c . <<<"$srcs" || true)
  n_public=$(grep -cvE '^(10\.|172\.(1[6-9]|2[0-9]|3[01])\.|192\.168\.|127\.|::1|fe80:)' <<<"$srcs" || true)
  note "ssh: $n_src distinct accepted source address(es) in 14 days, $n_public public"
  if [[ -z "$banaction" ]]; then
    systemctl disable --now fail2ban >/dev/null 2>&1 || true
    say "fail2ban: NOT enabled - no usable nftables/iptables inside this container"
  else
    sed -e "s/@BANACTION@/$banaction/" -e "s/@BANACTION_ALLPORTS@/$banaction/" \
      "$BUNDLE/conf/fail2ban-sshd.local" > /etc/fail2ban/jail.d/host-ops-sshd.local
    chmod 0644 /etc/fail2ban/jail.d/host-ops-sshd.local
    systemctl enable fail2ban >/dev/null 2>&1 || true
    if systemctl restart fail2ban && sleep 6 && fail2ban-client status sshd >/dev/null 2>&1; then
      if [[ "$n_src" -gt 0 && "$n_public" -eq 0 ]]; then
        say "fail2ban: running ($banaction), but SSH clients arrive via a private NAT address, so bans cannot target attackers"
      else
        say "fail2ban: sshd jail active ($banaction, 6 failures in 10 min -> 1 h ban, escalating)"
      fi
    else
      systemctl disable --now fail2ban >/dev/null 2>&1 || true
      rm -f /etc/fail2ban/jail.d/host-ops-sshd.local
      say "WARNING: fail2ban failed to start with $banaction; disabled again"
    fi
  fi
fi

# --------------------------------------------- SSH password login (opt-in)
if [[ "${SSH_DISABLE_PASSWORD:-false}" == "true" ]]; then
  keys=$(grep -cE '^(ssh-|ecdsa-|sk-)' /root/.ssh/authorized_keys 2>/dev/null || echo 0)
  if (( keys < 2 )); then
    say "ssh: password login left ON - fewer than 2 authorized keys, refusing to risk a lockout"
  else
    install -m 0644 "$BUNDLE/conf/sshd-host-ops.conf" /etc/ssh/sshd_config.d/10-host-ops.conf
    if sshd -t 2>/dev/null; then
      systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || systemctl restart ssh 2>/dev/null || true
      say "ssh: password and keyboard-interactive login disabled (keys only)"
    else
      rm -f /etc/ssh/sshd_config.d/10-host-ops.conf
      say "WARNING: sshd -t rejected the hardening file; reverted"
    fi
  fi
else
  if [[ -f /etc/ssh/sshd_config.d/10-host-ops.conf ]]; then
    rm -f /etc/ssh/sshd_config.d/10-host-ops.conf
    sshd -t 2>/dev/null && { systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || true; }
  fi
  say "ssh: password login unchanged (set variable SSH_DISABLE_PASSWORD=true to turn it off)"
fi

# --------------------------------------------------------------- systemd
install -m 0644 "$BUNDLE"/systemd/*.service "$BUNDLE"/systemd/*.timer /etc/systemd/system/
hooked=()
units=("${EXTERNAL_UNITS[@]}")
while read -r u _; do [[ -n "$u" ]] && units+=("$u"); done < <(systemctl list-unit-files --no-legend 'workflow-monitor*.service' 2>/dev/null)
for u in "${units[@]}"; do
  unit_exists "$u" || continue
  install -d -m 0755 "/etc/systemd/system/$u.d"
  printf '# Managed by payroll-system ops/host/install.sh\n[Service]\nExecStopPost=-+/opt/host-ops/bin/job-result.sh %%n\n' \
    > "/etc/systemd/system/$u.d/50-host-ops.conf"
  hooked+=("$u")
done
systemctl daemon-reload
for t in "${OUR_TIMERS[@]}"; do systemctl enable --now "host-ops-$t.timer" >/dev/null; done
say "timers enabled: ${OUR_TIMERS[*]}"
say "heartbeat+mail hook on ${#hooked[@]} existing job(s): ${hooked[*]}"
has HC_PING_KEY && say "healthchecks.io: configured" || say "healthchecks.io: not configured (HC_PING_KEY)"
if has OFFSITE_RCLONE_CONF && has OFFSITE_CRYPT_PASSWORD; then say "offsite backup: configured (nightly 03:15 MYT)"; else say "offsite backup: not configured (OFFSITE_RCLONE_CONF, OFFSITE_CRYPT_PASSWORD)"; fi

# ------------------------------------------------ Cloudflare Origin CA certs
declare -A ZONE_DOMAIN=([PAYROLL]=payrollmy.com [SALIMINN]=saliminn.my [EKOWAY]=ekowayhardware.com)
caddy_files=$(find /etc/caddy -maxdepth 2 -type f \( -name 'Caddyfile' -o -name '*.Caddyfile' \) 2>/dev/null)
for z in PAYROLL SALIMINN EKOWAY; do
  dom=${ZONE_DOMAIN[$z]}
  placeholder=no
  [[ -n "$caddy_files" ]] && xargs -r grep -lF "{\$TLS_$z" <<<"$caddy_files" >/dev/null 2>&1 && placeholder=yes
  if ! has "CF_ORIGIN_${z}_PEM"; then
    say "origin cert $dom: not provided (CF_ORIGIN_${z}_PEM); Caddy placeholder TLS_$z present: $placeholder"
    continue
  fi
  pem="$HOST_OPS_DIR/secrets/CF_ORIGIN_${z}_PEM"
  work=$(mktemp -d)
  awk '/-----BEGIN CERTIFICATE-----/,/-----END CERTIFICATE-----/' "$pem" > "$work/cert.pem"
  awk '/-----BEGIN (RSA |EC )?PRIVATE KEY-----/,/-----END (RSA |EC )?PRIVATE KEY-----/' "$pem" > "$work/key.pem"
  ok=true
  issuer=$(openssl x509 -in "$work/cert.pem" -noout -issuer 2>/dev/null || true)
  sans=$(openssl x509 -in "$work/cert.pem" -noout -ext subjectAltName 2>/dev/null || true)
  grep -qi 'CloudFlare' <<<"$issuer" || ok=false
  grep -qF "DNS:$dom" <<<"$sans" || ok=false
  grep -qF "DNS:*.$dom" <<<"$sans" || ok=false
  openssl x509 -in "$work/cert.pem" -noout -checkend 2592000 >/dev/null 2>&1 || ok=false
  c_pub=$(openssl x509 -in "$work/cert.pem" -noout -pubkey 2>/dev/null | sha256sum)
  k_pub=$(openssl pkey -in "$work/key.pem" -pubout 2>/dev/null | sha256sum)
  [[ "$c_pub" == "$k_pub" ]] || ok=false
  if ! $ok; then
    say "origin cert $dom: REJECTED (must be a Cloudflare Origin CA cert for $dom and *.$dom, with its matching key)"
    rm -rf "$work"; continue
  fi
  install -d -m 0750 -o root -g caddy /etc/caddy/certs 2>/dev/null || install -d -m 0750 /etc/caddy/certs
  lc=${z,,}
  install -m 0640 -o root -g caddy "$work/cert.pem" "/etc/caddy/certs/$lc-origin.pem" 2>/dev/null || install -m 0640 "$work/cert.pem" "/etc/caddy/certs/$lc-origin.pem"
  install -m 0640 -o root -g caddy "$work/key.pem" "/etc/caddy/certs/$lc-origin.key" 2>/dev/null || install -m 0640 "$work/key.pem" "/etc/caddy/certs/$lc-origin.key"
  rm -rf "$work"
  if [[ "$placeholder" != yes ]]; then
    say "origin cert $dom: installed, but no {\$TLS_$z} placeholder in /etc/caddy - not activated"
    continue
  fi
  want="/etc/caddy/certs/$lc-origin.pem /etc/caddy/certs/$lc-origin.key"
  # Where is TLS_$z defined today? Prefer editing an EnvironmentFile in place.
  target=""
  for ef in $(systemctl show caddy -p EnvironmentFiles --value 2>/dev/null | awk '{for (i = 1; i <= NF; i++) if ($i ~ /^\//) print $i}'); do
    [[ -f "$ef" ]] && grep -qE "^[[:space:]]*(export[[:space:]]+)?TLS_$z=" "$ef" && target=$ef
  done
  backup=$(mktemp)
  dropin=/etc/systemd/system/caddy.service.d/zz-host-ops-tls-$lc.conf
  if [[ -n "$target" ]]; then
    cp -p "$target" "$backup"
    if grep -qF "TLS_$z=\"$want\"" "$target"; then say "origin cert $dom: already active"; rm -f "$backup"; continue; fi
    sed -i -E "s#^([[:space:]]*(export[[:space:]]+)?TLS_$z=).*#\\1\"$want\"#" "$target"
  else
    [[ -f "$dropin" ]] && cp -p "$dropin" "$backup" || : > "$backup"
    if [[ -f "$dropin" ]] && grep -qF "$want" "$dropin"; then say "origin cert $dom: already active"; rm -f "$backup"; continue; fi
    install -d -m 0755 /etc/systemd/system/caddy.service.d
    printf '# Managed by payroll-system ops/host/install.sh\n[Service]\nEnvironment="TLS_%s=%s"\n' "$z" "$want" > "$dropin"
  fi
  revert() {
    if [[ -n "$target" ]]; then cp -p "$backup" "$target"; elif [[ -s "$backup" ]]; then cp -p "$backup" "$dropin"; else rm -f "$dropin"; fi
    systemctl daemon-reload; systemctl reload caddy >/dev/null 2>&1 || true
  }
  systemctl daemon-reload
  if ! systemctl reload caddy >/dev/null 2>&1; then
    revert; say "origin cert $dom: Caddy rejected the reload - reverted, sites unchanged"; rm -f "$backup"; continue
  fi
  sleep 3
  served=$(echo | timeout 10 openssl s_client -connect 127.0.0.1:443 -servername "$dom" 2>/dev/null | openssl x509 -noout -issuer 2>/dev/null || true)
  if [[ -n "$served" ]] && ! grep -qi CloudFlare <<<"$served"; then
    revert; say "origin cert $dom: Caddy still served a different cert - reverted"; rm -f "$backup"; continue
  fi
  say "origin cert $dom: ACTIVE (Cloudflare Origin CA). Next: set SSL/TLS mode to Full (strict) for $dom"
  rm -f "$backup"
done

# ------------------------------------------------ Grafana Alloy (free tier)
if has GC_PROM_URL && has GC_PROM_USER && has GC_LOKI_URL && has GC_LOKI_USER && has GC_API_TOKEN; then
  if ! command -v alloy >/dev/null 2>&1; then
    install -d -m 0755 /etc/apt/keyrings
    if curl -fsSL https://apt.grafana.com/gpg.key | gpg --dearmor --yes -o /etc/apt/keyrings/grafana.gpg 2>/dev/null; then
      echo "deb [signed-by=/etc/apt/keyrings/grafana.gpg] https://apt.grafana.com stable main" > /etc/apt/sources.list.d/grafana.list
      apt_updated=false; apt_update_once
      apt_install alloy || true
    fi
  fi
  if command -v alloy >/dev/null 2>&1; then
    install -d -m 0755 /etc/alloy
    install -m 0644 "$BUNDLE/conf/config.alloy" /etc/alloy/config.alloy
    umask 077
    {
      printf 'GC_PROM_URL=%s\n' "$(ho_secret GC_PROM_URL)"
      printf 'GC_PROM_USER=%s\n' "$(ho_secret GC_PROM_USER)"
      printf 'GC_LOKI_URL=%s\n' "$(ho_secret GC_LOKI_URL)"
      printf 'GC_LOKI_USER=%s\n' "$(ho_secret GC_LOKI_USER)"
      printf 'GC_API_TOKEN=%s\n' "$(ho_secret GC_API_TOKEN)"
    } > "$HOST_OPS_DIR/alloy.env"
    umask 022
    chgrp alloy "$HOST_OPS_DIR/alloy.env" 2>/dev/null && chmod 0640 "$HOST_OPS_DIR/alloy.env"
    usermod -aG docker,systemd-journal alloy 2>/dev/null || true
    install -d -m 0755 /etc/systemd/system/alloy.service.d
    printf '# Managed by payroll-system ops/host/install.sh\n[Service]\nEnvironmentFile=%s\nMemoryMax=300M\nCPUQuota=25%%\nNice=5\n' \
      "$HOST_OPS_DIR/alloy.env" > /etc/systemd/system/alloy.service.d/50-host-ops.conf
    systemctl daemon-reload
    systemctl enable alloy >/dev/null 2>&1 || true
    systemctl restart alloy || true
    sleep 15
    if systemctl is-active --quiet alloy; then
      say "Grafana Alloy: running (metrics + logs to Grafana Cloud free tier, capped at 300 MB RAM)"
    else
      systemctl disable --now alloy >/dev/null 2>&1 || true
      say "WARNING: Grafana Alloy did not stay up; disabled. Check journalctl -u alloy"
    fi
  else
    say "WARNING: Grafana Alloy could not be installed"
  fi
else
  if systemctl is-enabled --quiet alloy 2>/dev/null; then systemctl disable --now alloy >/dev/null 2>&1 || true; fi
  say "Grafana Cloud metrics/logs: not configured (GC_PROM_URL, GC_PROM_USER, GC_LOKI_URL, GC_LOKI_USER, GC_API_TOKEN)"
fi

# ------------------------------------------------------------ first runs
systemctl start host-ops-check.service || true
systemctl start host-ops-graceride-backup.service || true
say "first run: host-check $(systemctl show host-ops-check.service -p Result --value), grace-ride backup $(systemctl show host-ops-graceride-backup.service -p Result --value)"
if [[ "${RUN_DRILL_NOW:-false}" == "true" ]]; then
  systemctl start --no-block host-ops-restore-drill.service
  say "restore drill: started in the background (result is mailed)"
fi
if has OFFSITE_RCLONE_CONF && has OFFSITE_CRYPT_PASSWORD && [[ ! -f /var/lib/host-ops/offsite.first-run ]]; then
  systemctl start --no-block host-ops-offsite.service && touch /var/lib/host-ops/offsite.first-run
  say "offsite backup: first copy started in the background"
fi

report=$(report_units)
printf '%s\n' "$report"
{
  printf 'host-ops was installed or updated on %s at %s.\n\n' "$(hostname)" "$(ho_myt)"
  printf '%s\n' "${details[@]}"
  printf '\n%s\n' "$report"
  printf '\nThis mail also confirms that alert email delivery works.\n'
} | ho_mail "host-ops installed: monitoring and backup jobs updated"
