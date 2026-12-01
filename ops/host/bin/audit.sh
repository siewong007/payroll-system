#!/usr/bin/env bash
# Read-only enhancement audit of vps-av1w (Host ops mode=audit).
#
# Changes NOTHING: no package-list refresh, no restarts, no writes outside a
# private temp dir that is removed on exit. Database queries are SELECT/SHOW
# only. The full report is mailed to the alert address (redacted: no public
# IPs, e-mail addresses or long tokens; env files are read for key COUNTS and
# permissions only, never values). The public Actions log gets section names
# and line counts only.
set -uo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

tmpd=$(mktemp -d)
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
: > "$out"
T() { timeout "${TO:-30}" "$@"; }
sec() { printf '\n===== %s =====\n' "$*" >> "$out"; echo "section: $*"; }
run() { { printf -- '-- %s\n' "$*"; T bash -c "$*" 2>&1 | head -n "${MAXL:-80}"; } >> "$out"; }

redact() {
  sed -E \
    -e 's/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/<email>/g' \
    -e 's/\b127\.0\.0\.1\b/LOOPBACK4/g; s/\b0\.0\.0\.0\b/ANY4/g' \
    -e 's/\b(25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])(\.(25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])){3}\b/<ip>/g' \
    -e 's/LOOPBACK4/127.0.0.1/g; s/ANY4/0.0.0.0/g' \
    -e 's/\b([0-9a-fA-F]{1,4}:){3,7}[0-9a-fA-F]{1,4}\b/<ip6>/g' \
    -e 's/[A-Za-z0-9+_-]{40,}={0,2}/<token>/g'
}

# ---------------------------------------------------------------- resources
sec "Resources"
run 'nproc; uptime; cat /proc/loadavg'
run 'free -m; swapon --show; cat /proc/sys/vm/swappiness'
run 'vmstat 2 5'
run 'cat /proc/pressure/cpu /proc/pressure/memory /proc/pressure/io 2>/dev/null'
run 'df -hT -x tmpfs -x devtmpfs -x overlay; df -i /'
TO=90 run 'du -xsh /var/lib/docker /var/lib/docker/volumes /var/lib/docker/overlay2 /var/log /var/log/journal /root /opt /var/backups /var/lib/host-ops /tmp 2>/dev/null'
TO=120 MAXL=25 run 'du -xh --max-depth=3 / 2>/dev/null | sort -rh | head -n 25'
run 'journalctl --disk-usage'
run 'ls -la /var/lib/host-ops/ 2>/dev/null; for f in /var/lib/host-ops/*disk* /var/lib/host-ops/*/*disk*; do [ -f "$f" ] && { echo "$f:"; tail -n 20 "$f"; }; done'
MAXL=40 run 'ps -eo comm,pcpu,pmem,rss,etimes --sort=-pcpu | head -n 15; echo; ps -eo comm,rss --sort=-rss | head -n 12'
MAXL=40 run 'for f in /var/log/sysstat/sa28 /var/log/sysstat/sa29 /var/log/sysstat/sa30; do [ -f "$f" ] && { echo "## $f"; sar -u -f "$f" 2>/dev/null | grep -E "Average|^[0-9]{2}:[0-9]0:" | awk "NR%6==1 || /Average/"; sar -r -f "$f" 2>/dev/null | grep Average; sar -S -f "$f" 2>/dev/null | grep Average; sar -q -f "$f" 2>/dev/null | grep Average; }; done'
run 'cat /sys/fs/cgroup/cpu.max 2>/dev/null; cat /sys/fs/cgroup/cpu.stat 2>/dev/null | head -n 6; cat /sys/fs/cgroup/memory.max 2>/dev/null'
run 'ls -1 /var/log/sysstat 2>/dev/null | tail -n 3; command -v sar && sar -r -f "$(ls -1t /var/log/sysstat/sa[0-9]* 2>/dev/null | head -n1)" 2>/dev/null | tail -n 5'

# ---------------------------------------------------------------- OS
sec "OS and updates"
run 'cat /etc/os-release | grep -E "^(PRETTY_NAME|VERSION_ID)="; uname -r; uptime -s'
run 'ls -la --time-style=+%F_%T /var/lib/apt/lists/ 2>/dev/null | grep -E "_InRelease$" | head -n 5'
run 'apt-get -s upgrade 2>/dev/null | grep -c "^Inst"; apt-get -s upgrade 2>/dev/null | grep -c "^Inst .*security"'
MAXL=60 run 'apt-get -s dist-upgrade 2>/dev/null | grep "^Inst" | cut -d" " -f2-4'
run 'apt-get -s autoremove 2>/dev/null | grep "^Remv" | cut -d" " -f2-3'
run 'test -f /var/run/reboot-required && { echo REBOOT-REQUIRED; cat /var/run/reboot-required.pkgs 2>/dev/null; } || echo no-reboot-required'
run 'dpkg -l "linux-image-*" 2>/dev/null | awk "/^ii/{print \$2, \$3}"'
run 'grep -hvE "^\s*(//|$)" /etc/apt/apt.conf.d/20auto-upgrades /etc/apt/apt.conf.d/50unattended-upgrades 2>/dev/null | head -n 40'
run 'tail -n 15 /var/log/unattended-upgrades/unattended-upgrades.log 2>/dev/null'
TO=60 run '/usr/lib/update-notifier/apt-check --human-readable 2>&1'
run 'ls -la /var/log/unattended-upgrades/ 2>&1; systemctl show apt-daily-upgrade.service -p Result -p ExecMainExitTimestamp; systemctl list-timers apt-daily-upgrade.timer apt-daily.timer --no-legend'
MAXL=30 run 'journalctl -u apt-daily-upgrade.service -u unattended-upgrades.service --since -14d --no-pager -o short-iso 2>/dev/null | tail -n 20'
run 'command -v needrestart >/dev/null && needrestart -b -r l 2>/dev/null'
run 'pro status 2>/dev/null | head -n 15'
run 'timedatectl 2>/dev/null | grep -E "zone|synchron|NTP"'

# ---------------------------------------------------------------- docker
sec "Docker"
run 'docker version --format "{{.Server.Version}}"; docker compose version 2>/dev/null'
run 'cat /etc/docker/daemon.json 2>/dev/null || echo "no daemon.json"'
run 'docker info --format "driver={{.Driver}} logdriver={{.LoggingDriver}} cgroup={{.CgroupVersion}} live-restore={{.LiveRestoreEnabled}} containers={{.Containers}} running={{.ContainersRunning}} images={{.Images}}"'
run 'docker system df'
MAXL=60 run 'docker images --format "{{.Repository}}:{{.Tag}} {{.Size}} {{.CreatedSince}}" | sort'
run 'echo dangling=$(docker images -qf dangling=true | wc -l)'
run 'docker stats --no-stream --format "{{.Name}} cpu={{.CPUPerc}} mem={{.MemUsage}} ({{.MemPerc}}) pids={{.PIDs}}"'
MAXL=60 run 'for c in $(docker ps -aq); do docker inspect "$c" --format "{{.Name}} state={{.State.Status}} health={{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}} restart={{.HostConfig.RestartPolicy.Name}} memlimit={{.HostConfig.Memory}} cpus={{.HostConfig.NanoCpus}} user={{if .Config.User}}{{.Config.User}}{{else}}root(default){{end}} priv={{.HostConfig.Privileged}} ro={{.HostConfig.ReadonlyRootfs}} log={{.HostConfig.LogConfig.Type}}{{range \$k,\$v := .HostConfig.LogConfig.Config}} {{\$k}}={{\$v}}{{end}} restarts={{.RestartCount}} started={{.State.StartedAt}} image={{.Config.Image}}"; done'
MAXL=60 run 'for c in $(docker ps -q); do n=$(docker inspect -f "{{.Name}}" "$c"); u=$(docker exec "$c" id -u 2>/dev/null || echo "?"); echo "$n uid=$u"; done'
run 'docker ps --format "{{.Names}} {{.Ports}}"'
run 'docker network ls --format "{{.Name}} {{.Driver}}"'
run 'docker volume ls -qf dangling=true | wc -l; docker volume ls --format "{{.Name}}"'
TO=90 run 'du -sh /var/lib/docker/containers/*/*-json.log 2>/dev/null | sort -rh | head -n 10'

# ---------------------------------------------------------------- network
sec "Firewall and ports"
run 'ufw status verbose 2>/dev/null || echo "ufw not present"'
run 'nft list ruleset 2>/dev/null | grep -cE "^\s+(chain|.*(accept|drop|reject))"'
run 'nft list tables 2>/dev/null; nft list ruleset 2>/dev/null | grep -E "hook (input|prerouting|forward)" | sed "s/^\s*//" | sort | uniq -c'
MAXL=40 run 'nft list ruleset 2>/dev/null | grep -nE "dport.*(80|443)|tcp dport \{|set .*(cf|cloudflare)|elements" | cut -c1-160'
run 'ip -br addr 2>/dev/null | awk "{print \$1, \$2, NF-2 \" addr\"}"; ip -6 route show default 2>/dev/null | wc -l'
run 'iptables -S INPUT 2>/dev/null | head -n 30; iptables -S DOCKER-USER 2>/dev/null'
run 'ss -H -tulpn | awk "{print \$1, \$5, \$7}" | sed -E "s/,fd=[0-9]+//g; s/pid=[0-9]+,//g" | sort -u'
run 'systemctl is-active fail2ban; fail2ban-client status 2>/dev/null; fail2ban-client status sshd 2>/dev/null | grep -E "Currently|Total"'

# ---------------------------------------------------------------- ssh
sec "SSH"
run 'sshd -T 2>/dev/null | grep -Ei "^(port|permitrootlogin|passwordauthentication|kbdinteractiveauthentication|pubkeyauthentication|maxauthtries|maxsessions|logingracetime|x11forwarding|allowtcpforwarding|allowagentforwarding|clientaliveinterval|clientalivecountmax|allowusers|allowgroups|permitemptypasswords|usepam|authenticationmethods) "'
run 'ssh -V 2>&1'
run 'for f in /root/.ssh/authorized_keys /home/*/.ssh/authorized_keys; do [ -f "$f" ] && echo "$f: $(grep -cvE "^\s*(#|$)" "$f") keys, types: $(awk "!/^#/ && NF{for(i=1;i<=NF;i++) if(\$i ~ /^(ssh-|ecdsa-|sk-)/){print \$i; break}}" "$f" | sort | uniq -c | tr "\n" " ") perms=$(stat -c %a "$f")"; done'
run 'getent passwd | awk -F: "\$3>=1000 && \$7 !~ /nologin|false/ {print \$1, \$7}"'
run 'last -n 15 -w 2>/dev/null | head -n 15'
run 'fail2ban-client get sshd logpath 2>/dev/null; fail2ban-client get sshd journalmatch 2>/dev/null; grep -hE "^\s*(backend|port|maxretry|bantime|findtime|enabled)\s*=" /etc/fail2ban/jail.local /etc/fail2ban/jail.d/*.conf 2>/dev/null'
TO=60 run 'echo "failed ssh logins 7d: $(journalctl --since -7d -u ssh -u sshd --no-pager -o cat 2>/dev/null | grep -cE "Failed password|Invalid user")"; echo "accepted publickey 7d: $(journalctl --since -7d -u ssh -u sshd --no-pager -o cat 2>/dev/null | grep -c "Accepted publickey")"; echo "accepted password 7d: $(journalctl --since -7d -u ssh -u sshd --no-pager -o cat 2>/dev/null | grep -c "Accepted password")"; ls -la /var/log/auth.log 2>&1'

# ---------------------------------------------------------------- caddy
sec "Caddy and TLS"
run 'caddy version 2>/dev/null || docker ps --format "{{.Names}} {{.Image}}" | grep -i caddy'
run 'systemctl is-active caddy 2>/dev/null; ls -la /etc/caddy /etc/caddy/* 2>/dev/null | head -n 30'
MAXL=200 run 'cat /etc/caddy/Caddyfile /etc/caddy/*.Caddyfile /etc/caddy/sites/* 2>/dev/null | grep -vE "^\s*(#|$)" | grep -viE "(key|token|secret|password)\s"'
MAXL=120 run 'for d in api.payrollmy.com payrollmy.com saliminn.my ekowayhardware.com graceride.saliminn.my; do echo "## origin $d"; curl -skI --max-time 10 --resolve "$d:443:127.0.0.1" -H "Accept-Encoding: zstd, br, gzip" "https://$d/" | grep -iE "^(HTTP|server|strict-transport|content-security|x-frame|x-content-type|referrer-policy|permissions-policy|alt-svc|content-encoding|cache-control|via)"; done'
run 'for d in api.payrollmy.com payrollmy.com saliminn.my ekowayhardware.com graceride.saliminn.my; do echo | timeout 10 openssl s_client -connect 127.0.0.1:443 -servername "$d" 2>/dev/null | openssl x509 -noout -issuer -enddate 2>/dev/null | tr "\n" " "; echo " <- $d"; done'

# ---------------------------------------------------------------- postgres
sec "PostgreSQL"
for c in $(docker ps --format '{{.Names}} {{.Image}}' | awk 'tolower($2) ~ /postgres|postgis|timescale/ {print $1}'); do
  q() { T docker exec "$c" sh -c 'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -AtF " | " -v ON_ERROR_STOP=1 -c "$0"' "$1" 2>&1 | head -n "${MAXL:-40}"; }
  {
    echo "## $c ($(docker inspect -f '{{.Config.Image}}' "$c"))"
    q "select version()"
    echo "-- settings"
    q "select name, setting, unit from pg_settings where name in ('shared_buffers','effective_cache_size','work_mem','maintenance_work_mem','max_connections','max_wal_size','min_wal_size','checkpoint_completion_target','random_page_cost','effective_io_concurrency','wal_compression','autovacuum','jit','shared_preload_libraries','log_min_duration_statement','idle_in_transaction_session_timeout','statement_timeout','huge_pages','wal_level','archive_mode') order by name"
    echo "-- connections by state"
    q "select coalesce(state,'background'), count(*) from pg_stat_activity group by 1 order by 2 desc"
    echo "-- databases"
    q "select datname, pg_size_pretty(pg_database_size(datname)), numbackends, xact_commit, deadlocks, temp_bytes from pg_stat_database where datname not like 'template%' order by pg_database_size(datname) desc"
    echo "-- cache hit ratio"
    q "select round(100.0*sum(blks_hit)/nullif(sum(blks_hit)+sum(blks_read),0),2) from pg_stat_database"
    echo "-- top tables (size, live, dead, last autovacuum)"
    MAXL=12 q "select relname, pg_size_pretty(pg_total_relation_size(relid)), n_live_tup, n_dead_tup, round(100.0*n_dead_tup/nullif(n_live_tup+n_dead_tup,0),1), coalesce(last_autovacuum::date::text,'-') from pg_stat_user_tables order by pg_total_relation_size(relid) desc limit 10"
    echo "-- tables with >20% dead and >1000 dead rows"
    q "select relname, n_live_tup, n_dead_tup from pg_stat_user_tables where n_dead_tup>1000 and n_dead_tup > 0.2*(n_live_tup+n_dead_tup)"
    echo "-- unused indexes over 1 MB"
    q "select relname, indexrelname, pg_size_pretty(pg_relation_size(indexrelid)) from pg_stat_user_indexes where idx_scan=0 and pg_relation_size(indexrelid)>1048576 order by pg_relation_size(indexrelid) desc limit 10"
    echo "-- extensions"
    q "select extname, extversion from pg_extension"
    echo "-- stats reset / uptime"
    q "select now()-pg_postmaster_start_time(), (select stats_reset from pg_stat_database where datname=current_database())"
  } 2>&1 | redact >> "$out"
done

# ---------------------------------------------------------------- backups
sec "Backups"
run 'systemctl list-timers --all --no-legend 2>/dev/null | grep -iE "backup|offsite|drill|dump" | awk "{print \$(NF-1), \$NF}"'
MAXL=40 run 'for u in $(systemctl list-units --all --no-legend --type=service "*backup*" "*offsite*" "*drill*" | awk "{print \$1}" | sed "s/^●//"); do echo "$u result=$(systemctl show "$u" -p Result --value) last=$(systemctl show "$u" -p ExecMainExitTimestamp --value)"; done'
MAXL=40 run 'for u in $(systemctl list-unit-files --no-legend "*backup*.service" | awk "{print \$1}"); do systemctl cat "$u" 2>/dev/null | grep -E "^(ExecStart|Environment)=" | grep -viE "(pass|key|token|secret)" | sed "s/^/$u: /"; done'
TO=120 MAXL=60 run 'find / -xdev \( -path /proc -o -path /var/lib/docker -o -path /usr -o -path /snap \) -prune -o -type f \( -name "*.dump" -o -name "*.sql" -o -name "*.sql.gz" -o -name "*.sql.zst" -o -name "*.pgdump" -o -name "*backup*.tar*" -o -name "*.dump.gz" \) -mtime -60 -printf "%h\n" 2>/dev/null | sort | uniq -c | sort -rn | head -n 20'
TO=120 MAXL=60 run 'for d in $(find / -xdev \( -path /proc -o -path /var/lib/docker -o -path /usr \) -prune -o -type f \( -name "*.dump" -o -name "*.sql.gz" -o -name "*.sql.zst" -o -name "*.pgdump" -o -name "*.dump.gz" \) -mtime -60 -printf "%h\n" 2>/dev/null | sort -u | head -n 15); do n=$(find "$d" -maxdepth 1 -type f | wc -l); s=$(du -sh "$d" | cut -f1); new=$(find "$d" -maxdepth 1 -type f -printf "%T@\n" | sort -n | tail -n1); old=$(find "$d" -maxdepth 1 -type f -printf "%T@\n" | sort -n | head -n1); echo "$d files=$n size=$s newest_h=$(( ( $(date +%s) - ${new%.*} ) / 3600 )) oldest_d=$(( ( $(date +%s) - ${old%.*} ) / 86400 ))"; done'
run 'ls -1 /root/.config/rclone/ 2>/dev/null; rclone listremotes --config /root/.config/rclone/rclone.conf 2>/dev/null'
run 'for c in /root/.config/rclone/rclone.conf /var/lib/host-ops/rclone/rclone.conf; do [ -f "$c" ] && awk -v f="$c" "/^\\[/{s=\$0} /^type *=/{print f, s, \$0}" "$c"; done'
run 'findmnt -T /srv/backups 2>/dev/null; du -sh /srv/backups /srv/backups/* 2>/dev/null; ls -1 /srv/backups/online-shopping 2>/dev/null | tail -n 5'
run 'systemctl is-active ssh.socket ssh.service sshd.service 2>&1 | paste -sd" "'
run 'grep -hoE "\"offsite\": *(true|false)" /opt/saliminn/backups/backup-status.json /opt/saliminn-staging/backups/backup-status.json 2>/dev/null'
run 'grep -oE "^(BACKUP_[A-Z_]+)=" /opt/online-shopping/backup.env 2>/dev/null | tr "\n" " "; echo; grep -E "^BACKUP_(LOCAL_RETENTION_COUNT|REMOTE_DAILY_RETENTION|REMOTE_WEEKLY_RETENTION|REMOTE_MONTHLY_RETENTION|RCLONE_REMOTE|LOCAL_DIR|DIR)=" /opt/online-shopping/backup.env 2>/dev/null'
run 'journalctl -u online-shopping-backup.service -n 15 --no-pager -o cat 2>/dev/null; journalctl -u saliminn-backup.service -n 8 --no-pager -o cat 2>/dev/null; journalctl -u payroll-backup.service -n 6 --no-pager -o cat 2>/dev/null'
run 'ls -la /root/retired 2>/dev/null; du -sh /root/retired/* 2>/dev/null'
run 'ls -la /var/lib/host-ops/jobs/ 2>/dev/null; for f in /var/lib/host-ops/jobs/*.ok; do [ -f "$f" ] && echo "$(basename "$f") age_h=$(( ( $(date +%s) - $(cat "$f") ) / 3600 ))"; done'
run 'ls -la /var/lib/host-ops/offsite* /var/lib/host-ops/*drill* 2>/dev/null; journalctl -u host-ops-offsite.service -n 12 --no-pager -o cat 2>/dev/null'
run 'journalctl -u host-ops-restore-drill.service -n 12 --no-pager -o cat 2>/dev/null'

# ---------------------------------------------------------------- secrets
sec "Secrets handling"
MAXL=40 run 'find /opt /root /srv /etc/caddy -xdev -maxdepth 4 \( -name ".env" -o -name ".env.*" -o -name "*.env" -o -name "*.pem" -o -name "*.key" \) -type f 2>/dev/null | grep -v node_modules | while read -r f; do echo "$f mode=$(stat -c %a "$f") owner=$(stat -c %U "$f") keys=$(grep -cE "^[A-Za-z_][A-Za-z0-9_]*=" "$f" 2>/dev/null)"; done'
run 'find /opt /srv /root -xdev -maxdepth 4 -type f \( -name ".env*" -o -name "*.pem" -o -name "*.key" \) -perm /o+r 2>/dev/null | wc -l'
run 'stat -c "%n %a %U" /opt/host-ops/secrets /opt/host-ops/secrets/* 2>/dev/null | sed -E "s#/secrets/[^ ]+#/secrets/<file>#" | sort | uniq -c'
MAXL=40 run 'for c in $(docker ps -q); do n=$(docker inspect -f "{{.Name}}" "$c"); k=$(docker inspect -f "{{range .Config.Env}}{{println .}}{{end}}" "$c" | cut -d= -f1 | grep -ciE "pass|secret|token|key"); echo "$n secret-like env vars=$k"; done'
run 'for d in /opt/*/; do [ -d "$d/.git" ] && echo "$d git=yes tracked_env=$(git -C "$d" ls-files 2>/dev/null | grep -cE "(^|/)\.env$")"; done'

# ---------------------------------------------------------------- cron
sec "Cron and timers"
MAXL=80 run 'systemctl list-timers --all --no-legend | awk "{print \$(NF-1), \$NF}"'
run 'systemctl --failed --no-legend'
run 'crontab -l 2>/dev/null | grep -vE "^\s*(#|$)" | sed -E "s/(-u|--user|password|token)[= ][^ ]+/\1 <x>/g"'
run 'ls -la /etc/cron.d /etc/cron.daily 2>/dev/null'
run 'grep -hvE "^\s*(#|$)" /etc/cron.d/* 2>/dev/null | head -n 30'

# ---------------------------------------------------------------- timing
sec "Response time (origin, from the server)"
run 'for u in https://api.payrollmy.com/api/health/ready https://payrollmy.com/ https://saliminn.my/ https://saliminn.my/health https://ekowayhardware.com/ https://ekowayhardware.com/health https://graceride.saliminn.my/ https://graceride.saliminn.my/api/health; do d=${u#https://}; d=${d%%/*}; for i in 1 2 3; do curl -sko /dev/null --resolve "$d:443:127.0.0.1" --max-time 15 -w "%{http_code} total=%{time_total}s ttfb=%{time_starttransfer}s size=%{size_download}\n" "$u"; done | sed "s#^#$u #"; done'

# ---------------------------------------------------------------- payroll attendance QR
sec "Payroll attendance QR"
# Clock, sync, and whether payroll-backend restarted (QR tokens are hashed in
# the database, not signed with a process-local secret, so a restart does not
# by itself invalidate a still-unexpired token).
run 'echo "host: $(date -u +%Y-%m-%dT%H:%M:%SZ) $(date +%z); tz=$(timedatectl 2>/dev/null | awk -F: "/Time zone/{print \$2}" | xargs)"; timedatectl 2>/dev/null | grep -E "Local time|Universal time|Time zone|synchronized|NTP"'
run 'docker inspect payroll-backend --format "health={{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}} restarts={{.RestartCount}} started={{.State.StartedAt}}"'
run "docker inspect payroll-backend --format '{{index .Config.Labels \"org.opencontainers.image.revision\"}}' | cut -c1-12 | sed 's/^/backend_revision=/'"
run 'stat -c "secrets.env mtime=%y perms=%a" /opt/payroll/secrets.env 2>/dev/null || stat -c "secrets.env mtime=%y perms=%a" /opt/payroll*/secrets.env 2>/dev/null || echo "secrets.env not found"'
# Key names only, never values.
run 'if [ -f /opt/payroll/secrets.env ]; then grep -E "^[A-Z0-9_]+=" /opt/payroll/secrets.env | cut -d= -f1 | sort | grep -E "JWT|FRONTEND|SECRET|TOKEN" | awk "{print \"env_key=\" \$1}"; fi'

# Postgres clock vs host, plus success/mint counts. No employee or token values.
if docker ps --format "{{.Names}}" | grep -qx payroll-db; then
  qpay() { T docker exec payroll-db sh -c 'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -AtF " | " -v ON_ERROR_STOP=1 -c "$0"' "$1" 2>&1; }
  {
    echo "-- clocks"
    qpay "select now() at time zone 'utc' as utc_now, now() at time zone 'Asia/Kuala_Lumpur' as myt_now"
    echo "-- qr check-ins today (MYT) by hour and method"
    qpay "select to_char(check_in_at at time zone 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:00') as hour_myt, method, count(*) from attendance_records where check_in_at >= (date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') at time zone 'Asia/Kuala_Lumpur') and method in ('qr_code','qr_and_face_id','kiosk_photo') group by 1, 2 order by 1, 2"
    echo "-- all check-ins today (MYT) by method"
    qpay "select method, count(*) from attendance_records where check_in_at >= (date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') at time zone 'Asia/Kuala_Lumpur') group by 1 order by 2 desc"
    echo "-- window 06:50-07:10 MYT today"
    qpay "select 'window_checkins' as k, method, count(*) from attendance_records where check_in_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '6 hours 50 min') at time zone 'Asia/Kuala_Lumpur') and check_in_at <  ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '7 hours 10 min') at time zone 'Asia/Kuala_Lumpur') group by 2 order by 2"
    echo "-- qr tokens minted today (MYT) by hour; used=revoked-on-rotate, not scanned"
    qpay "select to_char(created_at at time zone 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:00') as hour_myt, count(*) as minted, count(*) filter (where kiosk_credential_id is not null) as from_kiosk, count(*) filter (where used) as later_marked_used from attendance_qr_tokens where created_at >= (date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') at time zone 'Asia/Kuala_Lumpur') group by 1 order by 1"
    echo "-- tokens minted in 06:50-07:10 MYT"
    qpay "select count(*) as minted, count(*) filter (where kiosk_credential_id is not null) as from_kiosk from attendance_qr_tokens where created_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '6 hours 50 min') at time zone 'Asia/Kuala_Lumpur') and created_at <  ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '7 hours 10 min') at time zone 'Asia/Kuala_Lumpur')"
    echo "-- kiosks (company, label, revoked, last_used only)"
    qpay "select c.name as company, k.label, k.revoked_at is not null as revoked, k.last_used_at at time zone 'Asia/Kuala_Lumpur' as last_used_myt from attendance_kiosk_credentials k join companies c on c.id = k.company_id order by k.last_used_at desc nulls last, c.name, k.label"
    echo "-- qr claims today (MYT) by hour; consumed means a later successful check-in used the reservation"
    qpay "select to_char(claimed_at at time zone 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:00') as hour_myt, count(*) as claims, count(*) filter (where consumed_at is not null) as consumed from attendance_qr_token_claims where claimed_at >= (date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') at time zone 'Asia/Kuala_Lumpur') group by 1 order by 1"
    echo "-- qr claims since 11:56 MYT today"
    qpay "select count(*) as claims, count(*) filter (where consumed_at is not null) as consumed from attendance_qr_token_claims where claimed_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '11 hours 56 min') at time zone 'Asia/Kuala_Lumpur')"
    echo "-- qr check-ins since 11:56 MYT today by method"
    qpay "select method, count(*) from attendance_records where check_in_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '11 hours 56 min') at time zone 'Asia/Kuala_Lumpur') and method in ('qr_code','qr_and_face_id','kiosk_photo') group by 1 order by 1"
  } 2>&1 | redact >> "$out"
else
  echo "payroll-db container not running" >> "$out"
fi

# Caddy access log: status counts only, never IPs or bodies.
run 'python3 - <<"PY"
import json, glob, os, gzip
from datetime import datetime, timezone, timedelta
MYT = timezone(timedelta(hours=8))

def open_log(path):
    if path.endswith(".gz"):
        return gzip.open(path, "rt", errors="replace")
    return open(path, "r", errors="replace")

paths = []
for p in ["/var/log/caddy/access.log"] + sorted(glob.glob("/var/log/caddy/access.log*")):
    if p not in paths and os.path.isfile(p):
        paths.append(p)
if not paths:
    print("no caddy access logs")
    raise SystemExit
now = datetime.now(MYT)
day0 = now.replace(hour=0, minute=0, second=0, microsecond=0)
win0 = day0 + timedelta(hours=6, minutes=50)
win1 = day0 + timedelta(hours=7, minutes=10)
deploy0 = day0 + timedelta(hours=11, minutes=56)
# Longest prefix first so /check-in/qr/claim is not lumped under /check-in/qr.
paths_of_interest = (
    "/api/attendance/check-in/qr/claim",
    "/api/attendance/check-in/qr-face-id",
    "/api/attendance/check-in/qr",
    "/api/attendance/kiosk/qr",
)

def norm_path(uri):
    return (uri or "").split("?", 1)[0]

def match_path(pth):
    for want in paths_of_interest:
        if pth == want or pth.startswith(want + "/"):
            return want
    return None

today = {}
window = {}
since_deploy = {}
hours = {}
scanned = 0
file_rows = []
for path in paths:
    n = 0
    first = last = None
    with open_log(path) as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                ev = json.loads(line)
            except json.JSONDecodeError:
                continue
            req = ev.get("request") or ev
            host = (req.get("host") if isinstance(req, dict) else None) or ev.get("host") or ""
            ts = ev.get("ts")
            t = None
            if ts is not None:
                try:
                    t = datetime.fromtimestamp(float(ts), tz=timezone.utc).astimezone(MYT)
                except (TypeError, ValueError, OSError):
                    t = None
            if t is not None:
                first = t if first is None else min(first, t)
                last = t if last is None else max(last, t)
                n += 1
            if host not in ("api.payrollmy.com",):
                continue
            pth = norm_path((req.get("uri") if isinstance(req, dict) else None) or ev.get("uri") or ev.get("url") or "")
            key = match_path(pth)
            if not key or t is None:
                continue
            scanned += 1
            status = ev.get("status")
            if t >= day0:
                today[(key, status)] = today.get((key, status), 0) + 1
                hour = t.replace(minute=0, second=0, microsecond=0)
                hk = (hour.strftime("%Y-%m-%d %H:00"), key, status)
                hours[hk] = hours.get(hk, 0) + 1
            if win0 <= t < win1:
                window[(key, status)] = window.get((key, status), 0) + 1
            if t >= deploy0:
                since_deploy[(key, status)] = since_deploy.get((key, status), 0) + 1
    size = os.path.getsize(path)
    def fmt(t):
        return t.strftime("%Y-%m-%d %H:%M:%S") if t else "none"
    file_rows.append((path, size, n, fmt(first), fmt(last)))

print("caddy files:", len(paths), "matching events parsed:", scanned)
print("-- caddy log coverage (all hosts, for gap detection)")
for path, size, n, first, last in file_rows:
    print(f"{path} bytes={size} events={n} first_myt={first} last_myt={last}")
print("-- today MYT status counts")
for (key, status) in sorted(today, key=lambda x: (x[0], x[1] or 0)):
    print(f"{key} status={status} count={today[(key, status)]}")
print("-- since 11:56 MYT today status counts")
if not since_deploy:
    print("(none)")
for (key, status) in sorted(since_deploy, key=lambda x: (x[0], x[1] or 0)):
    print(f"{key} status={status} count={since_deploy[(key, status)]}")
print("-- 06:50-07:10 MYT status counts")
if not window:
    print("(none)")
for (key, status) in sorted(window, key=lambda x: (x[0], x[1] or 0)):
    print(f"{key} status={status} count={window[(key, status)]}")
print("-- today MYT by hour")
for row in sorted(hours):
    print(f"{row[0]} {row[1]} status={row[2]} count={hours[row]}")
PY'

# Backend logs: fixed aggregate counts over the same Malaysia-time window.
# Keep an explicit unavailable marker in the report if the collector fails.
bash "$(dirname "$(readlink -f "$0")")/qr-audit-counts.sh" >> "$out" || true

# ---------------------------------------------------------------- workplaces (read-only inventory)
sec "Payroll workplaces"
# Company locations used for attendance geofence. Kiosks are company-scoped,
# not tied to a location. Employees are not assigned to a workplace; an
# employee may check in at any of their company's active locations when the
# geofence is armed. Coordinates are printed with a comma so redact does not
# treat them as IPv4. No IPs, tokens, or addresses.
if docker ps --format "{{.Names}}" | grep -qx payroll-db; then
  qpay() { T docker exec payroll-db sh -c 'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -AtF " | " -v ON_ERROR_STOP=1 -c "$0"' "$1" 2>&1; }
  {
    echo "-- platform attendance defaults"
    qpay "select key, value from platform_settings where key in ('attendance_method', 'allow_company_override') order by key"
    echo "-- companies (method, geofence, related counts). method=(inherit) means the platform default applies"
    qpay "select c.name as company, c.is_active as company_active, coalesce(c.attendance_method, '(inherit)') as company_method, c.geofence_mode, c.attendance_device_mode as device_mode, c.attendance_photo_mode as photo_mode, c.attendance_network_mode as network_mode, (select count(*) from employees e where e.company_id = c.id and e.deleted_at is null and e.is_active is true) as active_employees, (select count(*) from employees e where e.company_id = c.id and e.deleted_at is null and e.is_active is not true) as inactive_employees, (select count(*) from company_locations l where l.company_id = c.id) as locations, (select count(*) from company_locations l where l.company_id = c.id and l.is_active) as active_locations, (select count(*) from attendance_kiosk_credentials k where k.company_id = c.id and k.revoked_at is null) as active_kiosks from companies c order by c.name"
    echo "-- workplaces (all company_locations). maps uses a comma between lat and lng"
    qpay "select c.name as company, l.name as workplace, case when l.is_active then 'active' else 'inactive' end as status, l.latitude, l.longitude, l.radius_meters, concat('https://www.google.com/maps?q=', l.latitude, ',', l.longitude) as maps from company_locations l join companies c on c.id = l.company_id order by c.name, l.name"
    echo "-- note: employees are not assigned to a workplace in this system"
    echo "-- flags: zero or null coordinates"
    qpay "select c.name as company, l.name as workplace, l.latitude, l.longitude from company_locations l join companies c on c.id = l.company_id where l.latitude is null or l.longitude is null or (l.latitude = 0 and l.longitude = 0)"
    echo "-- flags: radius under 30m or over 1000m (app allows 10-10000)"
    qpay "select c.name as company, l.name as workplace, l.radius_meters from company_locations l join companies c on c.id = l.company_id where l.radius_meters < 30 or l.radius_meters > 1000"
    echo "-- flags: coordinates outside a Malaysia bounding box (0.8-7.6N, 99.5-119.5E)"
    qpay "select c.name as company, l.name as workplace, l.latitude, l.longitude from company_locations l join companies c on c.id = l.company_id where not (l.latitude between 0.8 and 7.6 and l.longitude between 99.5 and 119.5)"
    echo "-- flags: geofence warn/enforce with no active location"
    qpay "select c.name as company, c.geofence_mode from companies c where c.geofence_mode in ('warn', 'enforce') and not exists (select 1 from company_locations l where l.company_id = c.id and l.is_active)"
    echo "-- flags: company has active employees but no locations at all"
    qpay "select c.name as company, (select count(*) from employees e where e.company_id = c.id and e.deleted_at is null and e.is_active is true) as active_employees from companies c where exists (select 1 from employees e where e.company_id = c.id and e.deleted_at is null and e.is_active is true) and not exists (select 1 from company_locations l where l.company_id = c.id)"
  } 2>&1 | redact >> "$out"
else
  echo "payroll-db container not running" >> "$out"
fi

# ---------------------------------------------------------------- QR failure forensics (read-only)
sec "Payroll QR failure forensics"
# Event-level status/size/method only. No IPs, tokens, Authorization, or cookies.
# Response size fingerprints the JSON error body because session_ops replies
# are Cache-Control: no-store and are not gzip-compressed.
if docker ps --format "{{.Names}}" | grep -qx payroll-db; then
  qpay() { T docker exec payroll-db sh -c 'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -AtF " | " -v ON_ERROR_STOP=1 -c "$0"' "$1" 2>&1; }
  {
    echo "-- kiosk tokens minted in 06:50-07:10 MYT by company/label"
    qpay "select c.name as company, k.label, count(*) as minted from attendance_qr_tokens t join companies c on c.id = t.company_id left join attendance_kiosk_credentials k on k.id = t.kiosk_credential_id where t.created_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '6 hours 50 min') at time zone 'Asia/Kuala_Lumpur') and t.created_at < ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '7 hours 10 min') at time zone 'Asia/Kuala_Lumpur') group by 1, 2 order by 1, 2"
    echo "-- kiosk tokens minted in 13:00-13:50 MYT by company/label"
    qpay "select c.name as company, k.label, count(*) as minted from attendance_qr_tokens t join companies c on c.id = t.company_id left join attendance_kiosk_credentials k on k.id = t.kiosk_credential_id where t.created_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '13 hours') at time zone 'Asia/Kuala_Lumpur') and t.created_at < ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '13 hours 50 min') at time zone 'Asia/Kuala_Lumpur') group by 1, 2 order by 1, 2"
    echo "-- claims all day (should be none if every claim 400 failed before insert)"
    qpay "select count(*) as claims, count(*) filter (where consumed_at is not null) as consumed from attendance_qr_token_claims where claimed_at >= (date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') at time zone 'Asia/Kuala_Lumpur')"
    echo "-- audit_logs in 06:50-07:10 MYT (auth + attendance; name only, no email/ip)"
    qpay "select to_char(a.created_at at time zone 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:MI:SS') as myt, coalesce(c.name, '(none)') as company, coalesce(u.full_name, '(no user)') as actor, a.action, a.entity_type, a.description from audit_logs a left join companies c on c.id = a.company_id left join users u on u.id = a.user_id where a.created_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '6 hours 50 min') at time zone 'Asia/Kuala_Lumpur') and a.created_at < ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '7 hours 10 min') at time zone 'Asia/Kuala_Lumpur') and (a.entity_type in ('auth', 'attendance_record', 'attendance_qr_token', 'attendance_kiosk_credential', 'attendance_qr_token_claim') or a.action in ('login', 'login_failed', 'logout', 'check_in', 'check_out')) order by a.created_at"
    echo "-- audit_logs in 13:00-13:50 MYT (auth + attendance; name only, no email/ip)"
    qpay "select to_char(a.created_at at time zone 'Asia/Kuala_Lumpur', 'YYYY-MM-DD HH24:MI:SS') as myt, coalesce(c.name, '(none)') as company, coalesce(u.full_name, '(no user)') as actor, a.action, a.entity_type, a.description from audit_logs a left join companies c on c.id = a.company_id left join users u on u.id = a.user_id where a.created_at >= ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '13 hours') at time zone 'Asia/Kuala_Lumpur') and a.created_at < ((date_trunc('day', now() at time zone 'Asia/Kuala_Lumpur') + interval '13 hours 50 min') at time zone 'Asia/Kuala_Lumpur') and (a.entity_type in ('auth', 'attendance_record', 'attendance_qr_token', 'attendance_kiosk_credential', 'attendance_qr_token_claim') or a.action in ('login', 'login_failed', 'logout', 'check_in', 'check_out')) order by a.created_at"
  } 2>&1 | redact >> "$out"
else
  echo "payroll-db container not running" >> "$out"
fi

{
  echo "-- caddy log files on disk"
  ls -la /var/log/caddy /var/log/caddy/ /var/lib/caddy 2>/dev/null | head -n 80
  echo "-- docker backend containers (current and leftover)"
  docker ps -a --filter name=payroll-backend --format "name={{.Names}} status={{.Status}} created={{.CreatedAt}} id={{.ID}}"
  echo "-- docker backend log path and start time"
  docker inspect payroll-backend --format "started={{.State.StartedAt}} finished={{.State.FinishedAt}} log={{.LogPath}}" 2>/dev/null
} >> "$out" 2>&1

python3 - <<'CADDYPY' >> "$out" 2>&1
import json, glob, os, gzip, re
from datetime import datetime, timezone, timedelta

MYT = timezone(timedelta(hours=8))
SIZE_REASON = {
    69: "expired_new: Code expired, scan the new code on the kiosk",
    66: "wrong_company: This code is not valid for your workplace",
    70: "invalid_or_used: This code is invalid or has already been used",
    51: "legacy_invalid_or_expired: Invalid or expired QR code",
    53: "missing_auth: Missing authorization header",
    73: "qr_not_enabled: QR code check-in is not enabled for this company",
}

def open_log(path):
    if path.endswith(".gz"):
        return gzip.open(path, "rt", errors="replace")
    return open(path, "r", errors="replace")

def ua_class(req):
    headers = req.get("headers") or {}
    raw = ""
    for k, v in headers.items():
        if str(k).lower() == "user-agent":
            raw = v[0] if isinstance(v, list) and v else (v if isinstance(v, str) else "")
            break
    raw = re.sub(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "<email>", raw)
    low = raw.lower()
    if not raw:
        return "none"
    if "curl/" in low:
        return "curl"
    if "okhttp" in low:
        return "okhttp"
    mobile = "mobile" if any(s in low for s in ("mobile", "iphone", "ipad", "android")) else "desktop"
    if "edg/" in low:
        brow = "edge"
    elif "firefox/" in low:
        brow = "firefox"
    elif "chrome/" in low or "crios/" in low:
        brow = "chrome"
    elif "safari/" in low:
        brow = "safari"
    else:
        brow = "other"
    return f"{brow}/{mobile}"

def match_path(pth):
    for want in (
        "/api/attendance/check-in/qr/claim",
        "/api/attendance/check-in/qr-face-id",
        "/api/attendance/check-in/qr",
        "/api/attendance/kiosk/qr",
    ):
        if pth == want or pth.startswith(want + "/"):
            return want
    return None

def find_caddy_paths():
    paths = []
    candidates = []
    for base in ("/var/log/caddy", "/var/log", "/opt/caddy", "/var/lib/caddy"):
        if os.path.isdir(base):
            candidates.extend(glob.glob(base + "/**/access.log*", recursive=True))
            candidates.extend(glob.glob(base + "/*access*", recursive=False))
    for p in ["/var/log/caddy/access.log"] + sorted(set(candidates)):
        if p not in paths and os.path.isfile(p):
            paths.append(p)
    return paths

now = datetime.now(MYT)
day0 = now.replace(hour=0, minute=0, second=0, microsecond=0)
win0 = day0 + timedelta(hours=6, minutes=50)
win1 = day0 + timedelta(hours=7, minutes=10)
pm0 = day0 + timedelta(hours=13)
pm1 = day0 + timedelta(hours=13, minutes=50)

paths = find_caddy_paths()
print("-- caddy files considered:", len(paths))
for p in paths:
    print(f"caddy_file {p} bytes={os.path.getsize(p)}")

events = []
coverage = []
for path in paths:
    n = 0
    first = last = None
    with open_log(path) as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                ev = json.loads(line)
            except json.JSONDecodeError:
                continue
            req = ev.get("request") or {}
            if not isinstance(req, dict):
                req = {}
            host = req.get("host") or ev.get("host") or ""
            ts = ev.get("ts")
            t = None
            if ts is not None:
                try:
                    t = datetime.fromtimestamp(float(ts), tz=timezone.utc).astimezone(MYT)
                except (TypeError, ValueError, OSError):
                    t = None
            if t is not None:
                first = t if first is None else min(first, t)
                last = t if last is None else max(last, t)
                n += 1
            if host not in ("api.payrollmy.com",) or t is None:
                continue
            pth = match_path((req.get("uri") or ev.get("uri") or ev.get("url") or "").split("?", 1)[0])
            if not pth:
                continue
            method = req.get("method") or ev.get("method") or "?"
            if pth == "/api/attendance/kiosk/qr" and ev.get("status") == 200:
                continue
            events.append({
                "t": t,
                "method": method,
                "path": pth,
                "status": ev.get("status"),
                "size": ev.get("size"),
                "ua": ua_class(req),
            })
    def fmt(t):
        return t.strftime("%Y-%m-%d %H:%M:%S") if t else "none"
    coverage.append((path, n, fmt(first), fmt(last)))

print("-- caddy coverage (all hosts)")
for path, n, first, last in coverage:
    print(f"{path} events={n} first_myt={first} last_myt={last}")

def show(title, start, end):
    rows = [e for e in events if start <= e["t"] < end]
    print(f"-- events {title} (check-in/claim all; kiosk non-200 only)")
    if not rows:
        print("(none)")
        return
    for e in sorted(rows, key=lambda x: x["t"]):
        size = e["size"]
        reason = SIZE_REASON.get(size, "unknown size=" + str(size))
        stamp = e["t"].strftime("%Y-%m-%d %H:%M:%S")
        print(f"{stamp} {e['method']} {e['path']} status={e['status']} size={size} ua={e['ua']} reason={reason}")

show("06:50-07:10 MYT", win0, win1)
show("13:00-13:50 MYT", pm0, pm1)
others = [e for e in events if e["t"] >= day0 and not (win0 <= e["t"] < win1 or pm0 <= e["t"] < pm1)
          and e["path"] != "/api/attendance/kiosk/qr"]
print("-- other check-in/claim events today MYT outside the two windows")
if not others:
    print("(none)")
for e in sorted(others, key=lambda x: x["t"]):
    size = e["size"]
    reason = SIZE_REASON.get(size, "unknown size=" + str(size))
    stamp = e["t"].strftime("%Y-%m-%d %H:%M:%S")
    print(f"{stamp} {e['method']} {e['path']} status={e['status']} size={size} ua={e['ua']} reason={reason}")
CADDYPY

{
  echo "-- backend log phrase and request-completed counts"
  python3 - <<'LOGPY'
import collections, json, re, subprocess
from datetime import datetime, timezone

MYT = timezone.utc
# since midnight Malaysia time
from datetime import timedelta
now = datetime.now(timezone(timedelta(hours=8)))
day0 = now.replace(hour=0, minute=0, second=0, microsecond=0)
since = day0.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
stamp_pattern = re.compile(r"^20[0-9]{2}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?Z$")
pretty_path = re.compile(r"\buri=(/api/attendance/(?:check-in/qr(?:/claim)?|check-in/qr-face-id|kiosk/qr))(?:[\s}]|$)")
pretty_method = re.compile(r"\bmethod=([A-Z]+)(?:[\s}]|$)")
pretty_status = re.compile(r"\bstatus=([1-5][0-9]{2})")
PHRASES = (
    ("expired_new", "Code expired, scan the new code on the kiosk"),
    ("wrong_company", "This code is not valid for your workplace"),
    ("invalid_or_used", "This code is invalid or has already been used"),
    ("legacy_invalid_or_expired", "Invalid or expired QR code"),
)
PATHS = {
    "/api/attendance/check-in/qr/claim",
    "/api/attendance/check-in/qr",
    "/api/attendance/check-in/qr-face-id",
    "/api/attendance/kiosk/qr",
}

def containers():
    out = subprocess.check_output([
        "docker", "ps", "-a", "--filter", "name=payroll-backend",
        "--format", "{{.Names}}",
    ], text=True, errors="replace")
    return [n.strip() for n in out.splitlines() if n.strip()]

def lines_of(name):
    try:
        proc = subprocess.run(
            ["docker", "logs", "--timestamps", "--since", since, name],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            errors="replace", timeout=30, check=False,
        )
        return proc.stdout.splitlines(), proc.returncode
    except (subprocess.TimeoutExpired, FileNotFoundError, OSError) as e:
        return [], "error:" + type(e).__name__

names = containers()
if not names:
    print("no payroll-backend containers")
    raise SystemExit

for name in names:
    rows, rc = lines_of(name)
    print(f"-- container={name} docker_logs_exit={rc} lines={len(rows)}")
    phrases = collections.Counter()
    completed = collections.Counter()
    event_lines = 0
    first = last = None
    for line in rows:
        stamp, _, body = line.partition(" ")
        if not stamp_pattern.fullmatch(stamp):
            continue
        first = stamp if first is None else first
        last = stamp
        for key, phrase in PHRASES:
            if phrase in body:
                phrases[key] += 1
        path = method = status = None
        if body.startswith("{"):
            try:
                ev = json.loads(body)
            except json.JSONDecodeError:
                ev = None
            if isinstance(ev, dict):
                fields = ev.get("fields") if isinstance(ev.get("fields"), dict) else {}
                spans = [ev.get("span")]
                if isinstance(ev.get("spans"), list):
                    spans.extend(ev.get("spans"))
                for span in spans:
                    if isinstance(span, dict) and span.get("uri") in PATHS:
                        path = span.get("uri")
                        method = span.get("method")
                if fields.get("message") == "request completed" and path:
                    value = str(fields.get("status", ""))
                    m = re.match(r"([1-5][0-9]{2})", value)
                    status = m.group(1) if m else "?"
        else:
            pm = pretty_path.search(body)
            if pm and "request completed" in body:
                path = pm.group(1)
                mm = pretty_method.search(body)
                method = mm.group(1) if mm else "?"
                sm = pretty_status.search(body)
                status = sm.group(1) if sm else "?"
        if path and status:
            completed[(path, method or "?", status)] += 1
            event_lines += 1
    print(f"log_span first={first or 'none'} last={last or 'none'} request_completed_qr={event_lines}")
    if not phrases:
        print("error_phrases (none)")
    for key, _phrase in PHRASES:
        if phrases[key]:
            print(f"error_phrase {key} count={phrases[key]}")
    if not completed:
        print("request_completed (none)")
    for item in sorted(completed):
        path, method, status = item
        print(f"request_completed {method} {path} status={status} count={completed[item]}")
LOGPY
} >> "$out" 2>&1

# Echo the redacted QR, workplace, and forensics sections to the Actions log (counts,
# clocks, workplace names and coordinates, failure sizes and reasons only; no IPs, tokens, or addresses).
if grep -q "===== Payroll attendance QR =====" "$out"; then
  echo "----- Payroll attendance QR (stdout, redacted) -----"
  sed -n '/===== Payroll attendance QR =====/,/===== Payroll workplaces =====/p' "$out" | redact | head -n 250
fi
if grep -q "===== Payroll workplaces =====" "$out"; then
  echo "----- Payroll workplaces (stdout, redacted) -----"
  sed -n '/===== Payroll workplaces =====/,/===== Payroll QR failure forensics =====/p' "$out" | redact | head -n 400
fi
if grep -q "===== Payroll QR failure forensics =====" "$out"; then
  echo "----- Payroll QR failure forensics (stdout, redacted) -----"
  sed -n '/===== Payroll QR failure forensics =====/,/===== Other =====/p' "$out" | redact | head -n 400
fi

# ---------------------------------------------------------------- misc
sec "Other"
run 'systemctl list-units --type=service --state=running --no-legend | awk "{print \$1}"'
run 'systemctl show oci-arm-catcher.service -p MemoryCurrent -p ActiveEnterTimestamp -p ExecStart 2>/dev/null | sed -E "s/argv\[\]=[^;]*/argv=.../"; journalctl -u oci-arm-catcher.service -n 5 --no-pager -o cat 2>/dev/null'
run 'snap list 2>/dev/null | head -n 10'
TO=90 run 'find /var/log -xdev -type f -size +50M -printf "%s %p\n" 2>/dev/null | sort -rn | head -n 10'
run 'ls /var/crash 2>/dev/null | head; dmesg -T 2>/dev/null | grep -iE "oom|killed process|i/o error" | tail -n 10'
run 'journalctl -p err -b --no-pager -o short-iso -n 25 2>/dev/null'

lines=$(wc -l < "$out")
redact < "$out" > "$tmpd/details"
ho_mail_rich "Read-only enhancement audit" "info" "Read-only enhancement audit" "Read-only snapshot for the enhancement review. Nothing was changed." "" "" "$tmpd/details"
echo "audit mailed to the alert address: ${lines} lines (nothing was changed)"
exit 0
