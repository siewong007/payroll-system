#!/usr/bin/env bash
# Monthly host security report: Lynis hardening index and warnings, fail2ban
# ban counts, pending security updates and SSH auth settings. Mailed to the
# alert address. Read-only: it changes nothing.
set -Euo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

report=$(mktemp)
trap 'rm -f -- "$report"' EXIT
{
  echo "Security report for $(hostname), $(ho_myt)"
  echo
  if command -v lynis >/dev/null 2>&1; then
    lynis audit system --quick --no-colors --cronjob >/dev/null 2>&1 || true
    dat=/var/log/lynis-report.dat
    if [[ -r "$dat" ]]; then
      echo "Lynis hardening index: $(sed -n 's/^hardening_index=//p' "$dat")"
      echo
      echo "Warnings:"
      sed -n 's/^warning\[\]=//p' "$dat" | cut -d'|' -f1-2 | sed 's/^/  - /' | head -n 30
      echo
      echo "Top suggestions:"
      sed -n 's/^suggestion\[\]=//p' "$dat" | cut -d'|' -f1-2 | sed 's/^/  - /' | head -n 20
    fi
  else
    echo "Lynis not installed."
  fi
  echo
  if command -v fail2ban-client >/dev/null 2>&1 && fail2ban-client ping >/dev/null 2>&1; then
    echo "fail2ban sshd jail:"
    fail2ban-client status sshd 2>/dev/null | grep -E 'Total (failed|banned)|Currently banned' | sed 's/^[ |`-]*/  /'
  else
    echo "fail2ban: not running"
  fi
  echo
  pending=$(apt-get -s upgrade 2>/dev/null | grep -c '^Inst .*security' || true)
  echo "Pending security updates: ${pending:-unknown}"
  [[ -f /var/run/reboot-required ]] && echo "A reboot is required to finish updates (not done automatically)."
  echo
  echo "SSH effective settings:"
  sshd -T 2>/dev/null | grep -Ei '^(passwordauthentication|permitrootlogin|kbdinteractiveauthentication|pubkeyauthentication) ' | sed 's/^/  /'
} > "$report" 2>&1

cat "$report"
ho_mail "Monthly security report" < "$report"
exit 0
