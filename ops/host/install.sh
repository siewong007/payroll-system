#!/usr/bin/env bash
# Idempotent installer for the vps-av1w host-ops bundle (monitoring, backups,
# hardening). Run as root by .github/workflows/host-ops.yml:
#
#   install.sh <bundle-dir> [install|report|audit|mail-test|staging-*|sandbox-*|kiosk-salim-inn|kiosk-access|attendance-roweslee|ekoway-users|ekoway-test-passwords|smtp-status|smtp-install|smtp-test-send|smtp-reset-rurin|salim-inn-working-days-status|salim-inn-working-days-apply|salim-inn-auto-absent-preview|data-audit|attendance-fixes-preview|attendance-fixes-apply|salim-21dec-lookup|alisa-lookup|alisa-reset-apply|alisa-reset-link|salim-inn-shifts-export|salim-inn-roster-preview|salim-inn-roster-apply|salim-inn-roster-verify|smtp-reset-alisa-lookup|smtp-reset-alisa]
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
OUR_TIMERS=(check graceride-backup offsite restore-drill security)

[[ $EUID -eq 0 ]] || { echo "must run as root" >&2; exit 1; }
[[ -d "$BUNDLE/bin" && -d "$BUNDLE/systemd" && -d "$BUNDLE/conf" ]] || { echo "bad bundle" >&2; exit 1; }

# Salim Inn staging pause/resume (see bin/staging.sh). Touches nothing else.
case "$MODE" in
  staging-status|staging-stop|staging-start) exec bash "$BUNDLE/bin/staging.sh" "${MODE#staging-}" ;;
  sandbox-status|sandbox-plan|sandbox-retire) exec bash "$BUNDLE/bin/sandbox.sh" "${MODE#sandbox-}" ;;
  audit) exec bash "$BUNDLE/bin/audit.sh" ;;  # read-only, mails the report
  kiosk-salim-inn) exec bash "$BUNDLE/bin/kiosk-salim-inn.sh" ;;  # one-off: Salim Inn Front Desk kiosk
  kiosk-access) exec bash "$BUNDLE/bin/kiosk-access.sh" ;;  # read-only: kiosk company scope
  attendance-roweslee) exec bash "$BUNDLE/bin/attendance-roweslee.sh" ;;  # read-only: roweslee late lookup
  salim-inn-working-days-status) exec bash "$BUNDLE/bin/salim-inn-working-days.sh" status ;;  # read-only: Salim Inn weekday flags + weekend totals
  salim-inn-working-days-apply) exec bash "$BUNDLE/bin/salim-inn-working-days.sh" apply ;;  # one-off: all 7 working days for Salim Inn only
  salim-inn-split-shifts-status) exec bash "$BUNDLE/bin/salim-inn-split-shifts.sh" status ;;  # read-only: Salim Inn break and attendance settings
  salim-inn-split-shifts-apply) exec bash "$BUNDLE/bin/salim-inn-split-shifts.sh" apply ;;  # one-off: back up, enable split shifts for Salim Inn only, audit
  salim-inn-auto-absent-preview) exec bash "$BUNDLE/bin/salim-inn-auto-absent-preview.sh" ;;  # read-only: who the weekend auto-absent job would mark
  data-audit) exec bash "$BUNDLE/bin/data-audit.sh" ;;  # read-only: production data audit (counts only)
  attendance-fixes-preview) exec bash "$BUNDLE/bin/attendance-fixes.sh" preview ;;  # read-only: attendance fix counts per company
  attendance-fixes-apply) exec bash "$BUNDLE/bin/attendance-fixes.sh" apply ;;
  salim-21dec-lookup) exec bash "$BUNDLE/bin/salim-21dec-lookup.sh" ;;  # read-only: Salim Inn 21 Dec 2026 attendance rows  # one-off: back up + delete auto placeholder absences outside processed payroll
  ekoway-users) export BUNDLE; exec bash "$BUNDLE/bin/ekoway-users.sh" ;;  # read-only: Ekoway login inventory
  alisa-reset-link) exec bash "$BUNDLE/bin/alisa-reset-link.sh" ;;  # one-off encrypted reset link
  salim-inn-shifts-export) exec bash "$BUNDLE/bin/salim-inn-shifts-export.sh" ;;  # read-only encrypted shift export
  salim-inn-roster-preview) exec bash "$BUNDLE/bin/salim-inn-roster.sh" preview ;;  # read-only: Salim Inn roster 31 Dec-3 Jan load preview
  salim-inn-roster-apply) exec bash "$BUNDLE/bin/salim-inn-roster.sh" apply ;;  # one-off: back up + load Salim Inn roster 31 Dec-3 Jan as dated overrides
  salim-inn-roster-verify) exec bash "$BUNDLE/bin/salim-inn-roster.sh" verify ;;  # read-only: read back Salim Inn roster 31 Dec-3 Jan
  smtp-reset-alisa-lookup) exec bash "$BUNDLE/bin/smtp-reset-alisa.sh" lookup ;;  # read-only: check for Alicia/Alecia before emailing Alisa
  smtp-reset-alisa) exec bash "$BUNDLE/bin/smtp-reset-alisa.sh" send ;;  # one-off: email standard password reset to Salim Inn EMP07 only
  alisa-lookup) export BUNDLE; exec bash "$BUNDLE/bin/alisa-reset.sh" lookup ;;  # read-only
  alisa-reset-apply) export BUNDLE; exec bash "$BUNDLE/bin/alisa-reset.sh" apply ;;  # one-off password reset
  ekoway-test-passwords) export BUNDLE; exec bash "$BUNDLE/bin/ekoway-test-passwords.sh" ;;  # one-off: apply pre-hashed test passwords
  smtp-status) exec bash "$BUNDLE/bin/smtp-status.sh" ;;  # read-only: app SMTP mailer config (no secret values)
  smtp-install) export BUNDLE; exec bash "$BUNDLE/bin/smtp-install.sh" ;;  # one-off: write Gmail SMTP into secrets.env and recreate backend
  smtp-test-send) exec bash "$BUNDLE/bin/smtp-test-send.sh" ;;  # one-off: test mail to the configured From address
  smtp-reset-rurin) exec bash "$BUNDLE/bin/smtp-reset-rurin.sh" ;;  # one-off: resend forgot-password mail for the unique rurin match
esac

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

# Alloy's own telemetry on 127.0.0.1:12345 - counts only, no labels or secrets.
alloy_report() {
  systemctl is-active --quiet alloy 2>/dev/null || return 0
  local m
  m=$(curl -fsS -m 10 http://127.0.0.1:12345/metrics 2>/dev/null) || { echo "alloy telemetry: unreachable"; return 0; }
  sum() { awk -v n="$1" '$1 ~ "^"n"({|$)" {s += $NF} END {printf "%.0f", s}' <<<"$m"; }
  echo "alloy memory: $(systemctl show alloy -p MemoryCurrent --value | awk '{printf "%d MB", $1/1048576}')"
  echo "alloy metrics: samples sent $(sum prometheus_remote_storage_samples_total), failed $(sum prometheus_remote_storage_samples_failed_total), retried $(sum prometheus_remote_storage_samples_retried_total), dropped $(sum prometheus_remote_storage_samples_dropped_total)"
  echo "alloy logs: entries sent $(sum loki_write_sent_entries_total), dropped $(sum loki_write_dropped_entries_total), journal read $(sum loki_source_journal_target_lines_total)"
  echo "alloy logs: push responses $(awk '$1 ~ /^loki_write_request_duration_seconds_count/ {match($1, /status_code="[0-9]+"/); c = substr($1, RSTART + 13, 3); n[c] += $NF} END {for (k in n) printf "%s=%d ", k, n[k]}' <<<"$m")"
  local comps
  comps=$(curl -fsS -m 10 http://127.0.0.1:12345/api/v0/web/components 2>/dev/null || true)
  if [[ -n "$comps" ]] && command -v jq >/dev/null 2>&1; then
    echo "alloy components: $(jq -r '[.[] | .health.state] | group_by(.) | map("\(.[0])=\(length)") | join(" ")' <<<"$comps" 2>/dev/null)"
    jq -r '.[] | select(.health.state != "healthy") | "  unhealthy: \(.localID): \(.health.message // "" | .[0:160])"' <<<"$comps" 2>/dev/null \
      | grep -viE 'password|token|authorization' || true
  fi
  # Read-back check with the same (normally write-only) token: prints HTTP code and series count only.
  if ho_has_secret GC_PROM_URL && ho_has_secret GC_PROM_USER && ho_has_secret GC_API_TOKEN; then
    local q code n prom_user prom_token
    q="${HOST_OPS_STATE}/promq.json"
    prom_user=$(ho_secret GC_PROM_USER)
    prom_token=$(ho_secret GC_API_TOKEN)
    code=$(printf 'user = "%s:%s"\n' "${prom_user//\"/\\\"}" "${prom_token//\"/\\\"}" \
      | curl -sS -m 15 --proto =https --proto-redir =https -o "$q" -w '%{http_code}' -K - \
      --data-urlencode 'query=count by (__name__) ({instance="vps-av1w", __name__=~"node_cpu_seconds_total|node_memory_MemAvailable_bytes|node_filesystem_avail_bytes"})' \
      "$(ho_secret GC_PROM_URL | sed 's#/push$##')/api/v1/query" 2>/dev/null || echo 000)
    n=$( [[ "$code" == 200 ]] && jq -r '[.data.result[] | "\(.metric.__name__)=\(.value[1])"] | join(" ")' "$q" 2>/dev/null || true)
    echo "grafana cloud read-back (prometheus): HTTP $code ${n:+- $n}"
    rm -f "$q"
  fi
  if ho_has_secret GC_LOKI_URL && ho_has_secret GC_LOKI_USER && ho_has_secret GC_API_TOKEN; then
    local q code n loki_user loki_token
    q="${HOST_OPS_STATE}/lokiq.json"
    loki_user=$(ho_secret GC_LOKI_USER)
    loki_token=$(ho_secret GC_API_TOKEN)
    code=$(printf 'user = "%s:%s"\n' "${loki_user//\"/\\\"}" "${loki_token//\"/\\\"}" \
      | curl -sS -m 15 --proto =https --proto-redir =https -G -o "$q" -w '%{http_code}' -K - \
      --data-urlencode 'query=sum by (job) (count_over_time({host="vps-av1w"}[15m]))' \
      "$(ho_secret GC_LOKI_URL | sed 's#/loki/api/v1/push$##')/loki/api/v1/query" 2>/dev/null || echo 000)
    n=$( [[ "$code" == 200 ]] && jq -r '[.data.result[] | "\(.metric.job)=\(.value[1])"] | join(" ")' "$q" 2>/dev/null || true)
    echo "grafana cloud read-back (loki, last 15 min): HTTP $code ${n:+- $n}"
    rm -f "$q"
  fi
}

# Last healthchecks.io response per job (slug + HTTP code; never the key).
ping_report() {
  local d="${HOST_OPS_STATE}/pings" f n created ok bad
  [[ -d "$d" ]] || { echo "healthchecks pings: none recorded yet"; return 0; }
  n=0; created=0; ok=0; bad=0
  for f in "$d"/*; do
    [[ -f "$f" ]] || continue
    n=$((n + 1))
    read -r code body when < "$f"
    case "$code" in 200) ok=$((ok + 1)) ;; 201) created=$((created + 1)); ok=$((ok + 1)) ;; *) bad=$((bad + 1)) ;; esac
    echo "  ping $(basename "$f"): HTTP $code ${body:-} at $(date -u -d "@$when" '+%H:%M UTC' 2>/dev/null)"
  done
  echo "healthchecks pings: $n job(s), $ok answered OK ($created newly created on last ping), $bad failing"
}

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
  alloy_report
  ping_report
  echo "paused on purpose: $(paused_rows | cut -d'|' -f2 | sed 's/ (.*//' | paste -sd, - | sed 's/,/, /g')"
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

# Rows for the HTML status mail: "status|service|detail|last success".
# Prints the paused target (staging) a unit belongs to, if paused.
paused_target_of() {
  local t=""
  case "$1" in saliminn-staging-*) t=staging ;; esac
  [[ -n "$t" && -e /var/lib/host-ops/paused/$t ]] && echo "$t"
  [[ "$t" == staging && ! -e /var/lib/host-ops/paused/staging && -e /opt/saliminn-staging/PAUSED ]] && echo staging
  return 0
}
paused_rows() {
  local t name
  [[ -e /opt/saliminn-staging/PAUSED ]] && { install -d -m 0700 /var/lib/host-ops/paused; [[ -e /var/lib/host-ops/paused/staging ]] || head -n 1 /opt/saliminn-staging/PAUSED > /var/lib/host-ops/paused/staging; }
  for t in $(find /var/lib/host-ops/paused -maxdepth 1 -type f ! -name '.*' ! -name '*.*' -printf '%f\n' 2>/dev/null | sort); do
    [[ -e /var/lib/host-ops/paused/$t ]] || continue
    case $t in staging) name="Salim Inn staging (staging.saliminn.my)" ;; *) name=$t ;; esac
    printf 'paused|%s|Paused on purpose since %s; monitoring muted. Resume: Host ops mode=%s-start|\n' "$name" "$(head -n 1 /var/lib/host-ops/paused/$t)" "$t"
  done
}

status_rows() {
  local u t slug result when last st detail next pt
  for t in "${OUR_TIMERS[@]}"; do
    u="host-ops-$t.service"; slug="host-ops-$t"
    unit_exists "$u" || continue
    result=$(systemctl show "$u" -p Result --value 2>/dev/null)
    when=$(systemctl show "$u" -p ExecMainExitTimestampMonotonic --value 2>/dev/null)
    next=$(systemctl show "host-ops-$t.timer" -p NextElapseUSecRealtime --value 2>/dev/null)
    last=$(ho_last_success "$slug" 2>/dev/null || true)
    if [[ "$when" == 0 || -z "$when" ]]; then st=info; detail="Scheduled, not run yet"
    elif [[ "$result" == success ]]; then st=ok; detail="Last run succeeded"
    else st=fail; detail="Last run: $result"; fi
    [[ -n "$next" ]] && detail="$detail. Next: $(TZ=Asia/Kuala_Lumpur date -d "$next" '+%d %b %H:%M MYT' 2>/dev/null || echo "$next")"
    printf '%s|%s|%s|%s\n' "$st" "$(systemctl show "$u" -p Description --value | sed 's/ (host-ops)$//')" "$detail" "$last"
  done
  for u in "${EXTERNAL_UNITS[@]}" $(systemctl list-unit-files --no-legend 'workflow-monitor*.service' 2>/dev/null | awk '{print $1}'); do
    unit_exists "$u" || continue
    result=$(systemctl show "$u" -p Result --value 2>/dev/null)
    slug=${u%.service}
    last=$(ho_last_success "$slug" 2>/dev/null || true)
    if [[ -z "$last" && "$result" == success ]]; then
      last=$(TZ=Asia/Kuala_Lumpur date -d "$(systemctl show "$u" -p ExecMainExitTimestamp --value)" '+%d %b %H:%M MYT' 2>/dev/null || true)
    fi
    if [[ "$result" == success ]]; then st=ok; detail="Last run succeeded"; else st=fail; detail="Last run: $result"; fi
    pt=$(paused_target_of "$u")
    [[ -n "$pt" ]] && { st=paused; detail="Paused on purpose with $pt (no alerts). Resume: Host ops mode=$pt-start"; }
    printf '%s|%s|%s|%s\n' "$st" "$u" "$detail" "$last"
  done
}

feature_rows() {
  local now z f
  now=$(ho_myt)
  if ho_alert_email >/dev/null; then echo "ok|Alert email|Configured; this mail proves delivery|$now"; else echo "fail|Alert email|No address configured|"; fi
  if ho_has_secret HC_PING_KEY; then echo "ok|healthchecks.io heartbeats|Every job pings after it runs|"; else echo "skip|healthchecks.io heartbeats|Waiting for HC_PING_KEY secret|"; fi
  if ho_has_secret OFFSITE_RCLONE_CONF && ho_has_secret OFFSITE_CRYPT_PASSWORD; then
    echo "ok|Off-host backup copy|Encrypted nightly copy at 03:15 MYT|$(ho_last_success host-ops-offsite 2>/dev/null || true)"
  else echo "skip|Off-host backup copy|Waiting for OFFSITE_RCLONE_CONF and OFFSITE_CRYPT_PASSWORD|"; fi
  if systemctl is-active --quiet fail2ban 2>/dev/null; then echo "ok|fail2ban (SSH)|sshd jail active|$now"; else echo "fail|fail2ban (SSH)|Not running|"; fi
  if systemctl is-enabled --quiet unattended-upgrades 2>/dev/null; then echo "ok|Security updates|Installed nightly, no auto-reboot|$now"; else echo "warn|Security updates|unattended-upgrades not enabled|"; fi
  for z in payroll saliminn ekoway; do
    f=/etc/caddy/certs/$z-origin.pem
    if [[ -s "$f" ]]; then echo "ok|Origin certificate ($z)|Installed in Caddy|"; else echo "skip|Origin certificate ($z)|Waiting for CF_ORIGIN_${z^^}_PEM|"; fi
  done
  if systemctl is-active --quiet alloy 2>/dev/null; then echo "ok|Grafana Cloud metrics + logs|Alloy running|$now"; else echo "skip|Grafana Cloud metrics + logs|Waiting for GC_* secrets|"; fi
  if [[ "$(sshd -T 2>/dev/null | awk '$1=="passwordauthentication" {print $2}')" == no ]]; then
    echo "ok|SSH password login|Off (keys only)|"
  else echo "warn|SSH password login|Still on|"; fi
}

send_status_mail() {
  local subject=$1 intro=$2 d
  d=$(mktemp -d)
  { feature_rows; paused_rows; status_rows; } > "$d/rows"
  {
    grep -q '^fail|' "$d/rows" && echo "Rows marked FAIL need a look: the job's own failure mail has the journal lines."
    grep -q 'HC_PING_KEY' "$d/rows" && echo "Add the HC_PING_KEY secret (free healthchecks.io) so a job that stops running is noticed."
    grep -q 'OFFSITE_RCLONE_CONF' "$d/rows" && echo "Add OFFSITE_RCLONE_CONF and OFFSITE_CRYPT_PASSWORD to turn on the free off-host backup copy."
    grep -q 'CF_ORIGIN_' "$d/rows" && echo "Add the Cloudflare Origin CA certificates, then switch SSL/TLS to Full (strict)."
    grep -q 'GC_\* secrets' "$d/rows" && echo "Add the Grafana Cloud free-tier secrets for metrics and log history."
    grep -q '^warn|SSH password login' "$d/rows" && echo "Set SSH_DISABLE_PASSWORD=true once your own SSH key works."
    true
  } > "$d/notes"
  printf '%s\n' "${details[@]}" > "$d/details"
  report_units >> "$d/details" 2>/dev/null || true
  ho_mail_rich "$subject" "" "$subject" "$intro" "$d/rows" "$d/notes" "$d/details"
  rm -rf "$d"
}

if [[ "$MODE" == "mail-test" ]]; then
  # shellcheck source=bin/lib.sh
  source "$HOST_OPS_DIR/bin/lib.sh"
  install -m 0755 "$BUNDLE"/bin/*.sh "$BUNDLE"/bin/*.py "$HOST_OPS_DIR/bin/"
  details=("Test message requested from the Host ops workflow.")
  send_status_mail "Test: server monitoring report" "This is a test of the new HTML alert format. Real alerts use the same layout."
  echo "test mail sent"
  exit 0
fi

if [[ "$MODE" == "report" ]]; then
  # shellcheck source=bin/lib.sh
  source "$HOST_OPS_DIR/bin/lib.sh"
  report_units
  exit 0
fi

# ---------------------------------------------------------------- files
install -d -m 0755 "$HOST_OPS_DIR" "$HOST_OPS_DIR/bin" "$HOST_OPS_DIR/conf"
install -d -m 0700 "$HOST_OPS_DIR/secrets" /var/lib/host-ops
install -m 0755 "$BUNDLE"/bin/*.sh "$BUNDLE"/bin/*.py "$HOST_OPS_DIR/bin/"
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
  if [[ -f /etc/ssh/sshd_config.d/10-host-ops.conf && "${SSH_ALLOW_PASSWORD_ROLLBACK:-false}" == "true" ]]; then
    rm -f /etc/ssh/sshd_config.d/10-host-ops.conf
    sshd -t 2>/dev/null && { systemctl reload ssh 2>/dev/null || systemctl reload sshd 2>/dev/null || true; }
    say "ssh: password hardening removed (SSH_ALLOW_PASSWORD_ROLLBACK=true)"
  elif [[ -f /etc/ssh/sshd_config.d/10-host-ops.conf ]]; then
    say "ssh: keeping existing 10-host-ops.conf password hardening in place (set SSH_ALLOW_PASSWORD_ROLLBACK=true to revert)"
  else
    say "ssh: password login unchanged (set variable SSH_DISABLE_PASSWORD=true to turn it off)"
  fi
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
if systemctl list-unit-files --no-legend host-ops-prune.timer 2>/dev/null | grep -q host-ops-prune.timer; then
  systemctl disable --now host-ops-prune.timer >/dev/null 2>&1 || true
fi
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
  # shellcheck disable=SC2064
  trap "rm -rf -- '$work'" EXIT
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
  trap - EXIT
done

# ---------------------------------------- Payroll API Caddy header hardening
if caddy_harden_out=$("$HOST_OPS_DIR/bin/harden-payroll-caddy.sh" 2>&1); then
  while IFS= read -r line; do [[ -n "$line" ]] && say "$line"; done <<<"$caddy_harden_out"
else
  while IFS= read -r line; do [[ -n "$line" ]] && say "$line"; done <<<"$caddy_harden_out"
  exit 1
fi

# --------------------------------------- Payroll SPA Caddy header hardening
if site_caddy_harden_out=$("$HOST_OPS_DIR/bin/harden-payroll-site-caddy.sh" 2>&1); then
  while IFS= read -r line; do [[ -n "$line" ]] && say "$line"; done <<<"$site_caddy_harden_out"
else
  while IFS= read -r line; do [[ -n "$line" ]] && say "$line"; done <<<"$site_caddy_harden_out"
  exit 1
fi

# ------------------------------------------------ Grafana Alloy (free tier)
# Two install paths: Grafana's signed apt repo, else the official release
# binary (checksum-verified) under our own systemd unit. Either way Alloy is
# capped (GOMEMLIMIT 180 MiB, MemoryMax 320 MB, CPUQuota 25%) for this 2 GB box.
alloy_from_apt() {
  install -d -m 0755 /etc/apt/keyrings
  local key
  key=$(mktemp)
  curl -fsSL --proto =https --proto-redir =https --retry 3 https://apt.grafana.com/gpg.key -o "$key" || { rm -f "$key"; return 1; }
  if ! command -v gpg >/dev/null 2>&1; then apt_update_once; apt_install gnupg || true; fi
  gpg --dearmor --yes -o /etc/apt/keyrings/grafana.gpg < "$key" 2>/dev/null || { rm -f "$key"; return 1; }
  rm -f "$key"
  chmod 0644 /etc/apt/keyrings/grafana.gpg
  echo "deb [signed-by=/etc/apt/keyrings/grafana.gpg] https://apt.grafana.com stable main" > /etc/apt/sources.list.d/grafana.list
  # apt-daily may hold the lists lock right after unattended-upgrades is enabled;
  # DPkg::Lock::Timeout does not cover `apt-get update`, so retry it.
  local out
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    out=$(DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=120 \
            -o Dir::Etc::sourcelist=sources.list.d/grafana.list -o Dir::Etc::sourceparts=- \
            -o APT::Get::List-Cleanup=0 update 2>&1) && apt-cache policy alloy 2>/dev/null | grep -q 'Candidate: [0-9]' && break
    grep -q 'Could not get lock\|is held by' <<<"$out" || { printf '%s\n' "$out" | grep -E '^(E|W|Err):' | head -n 5 | sed 's/^/  apt: /'; }
    sleep 15
  done
  apt-cache policy alloy 2>/dev/null | grep -q 'Candidate: [0-9]' || return 1
  apt_install alloy
}

alloy_from_release() {
  local tmp base=https://github.com/grafana/alloy/releases/latest/download
  tmp=$(mktemp -d)
  curl -fsSL --proto =https --proto-redir =https --retry 3 -o "$tmp/alloy-linux-amd64.zip" "$base/alloy-linux-amd64.zip" \
    && curl -fsSL --proto =https --proto-redir =https --retry 3 -o "$tmp/SHA256SUMS" "$base/SHA256SUMS" || { rm -rf "$tmp"; return 1; }
  (cd "$tmp" && grep ' alloy-linux-amd64.zip$' SHA256SUMS | sha256sum --check --status -) || { echo "  alloy release checksum mismatch"; rm -rf "$tmp"; return 1; }
  python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extract("alloy-linux-amd64", sys.argv[2])' \
    "$tmp/alloy-linux-amd64.zip" "$tmp" || { rm -rf "$tmp"; return 1; }
  install -m 0755 "$tmp/alloy-linux-amd64" /usr/local/bin/alloy
  rm -rf "$tmp"
  id -u alloy >/dev/null 2>&1 || useradd --system --home-dir /var/lib/alloy --shell /usr/sbin/nologin alloy
  install -d -m 0750 -o alloy -g alloy /var/lib/alloy /var/lib/alloy/data
  cat > /etc/systemd/system/alloy.service <<'UNIT'
# Managed by payroll-system ops/host/install.sh (release-binary install)
[Unit]
Description=Grafana Alloy (host-ops)
Wants=network-online.target
After=network-online.target docker.service

[Service]
User=alloy
Group=alloy
WorkingDirectory=/var/lib/alloy
ExecStart=/usr/local/bin/alloy run --storage.path=/var/lib/alloy/data --server.http.listen-addr=127.0.0.1:12345 --disable-reporting /etc/alloy/config.alloy
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target
UNIT
}

if has GC_PROM_URL && has GC_PROM_USER && has GC_LOKI_URL && has GC_LOKI_USER && has GC_API_TOKEN; then
  alloy_via=existing
  if ! command -v alloy >/dev/null 2>&1; then
    if alloy_from_apt && command -v alloy >/dev/null 2>&1; then
      alloy_via="Grafana apt repo"
    else
      rm -f /etc/apt/sources.list.d/grafana.list
      say "Grafana apt repo unavailable here; using the official release binary"
      if alloy_from_release; then alloy_via="release binary"; else alloy_via=""; fi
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
    # /opt/host-ops is 0755, so the alloy user can reach its env file.
    usermod -aG docker,systemd-journal alloy 2>/dev/null || true
    if ! alloy fmt /etc/alloy/config.alloy >/dev/null 2>&1; then
      say "WARNING: Alloy rejected config.alloy (alloy fmt); not starting"
    else
      install -d -m 0755 /etc/systemd/system/alloy.service.d
      printf '# Managed by payroll-system ops/host/install.sh\n[Service]\nEnvironmentFile=%s\nEnvironment=GOMEMLIMIT=180MiB\nEnvironment=GOGC=50\nMemoryMax=320M\nMemoryHigh=260M\nCPUQuota=25%%\nNice=5\nNoNewPrivileges=yes\nProtectSystem=strict\nProtectHome=yes\nPrivateDevices=yes\nProtectKernelTunables=yes\nProtectKernelModules=yes\nProtectControlGroups=yes\nRestrictSUIDSGID=yes\nReadWritePaths=/var/lib/alloy\n' \
        "$HOST_OPS_DIR/alloy.env" > /etc/systemd/system/alloy.service.d/50-host-ops.conf
      systemctl daemon-reload
      systemctl enable alloy >/dev/null 2>&1 || true
      systemctl restart alloy || true
      sleep 45
      if systemctl is-active --quiet alloy; then
        say "Grafana Alloy: running via ${alloy_via:-?} ($(alloy --version 2>/dev/null | head -n 1 | awk '{print $1, $2, $3}')), capped at 320 MB"
      else
        say "WARNING: Grafana Alloy did not stay up; disabled. Last log lines:"
        journalctl -u alloy -n 8 --no-pager -o cat 2>/dev/null | grep -viE 'password|token|authorization' | cut -c1-200 | sed 's/^/  alloy: /'
        systemctl disable --now alloy >/dev/null 2>&1 || true
      fi
    fi
  else
    say "WARNING: Grafana Alloy could not be installed (apt and release binary both failed)"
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
send_status_mail "Monitoring installed or updated" "host-ops was installed or updated on this server. This mail also confirms that alert email delivery works."
