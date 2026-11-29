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
