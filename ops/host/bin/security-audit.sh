#!/usr/bin/env bash
# Monthly host security report: Lynis hardening index and warnings, fail2ban
# ban counts, pending security updates and SSH auth settings. Mailed to the
# alert address. Read-only: it changes nothing.
set -Euo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

tmpd=$(mktemp -d)
trap 'rm -rf -- "$tmpd"' EXIT
rows="$tmpd/rows"; notes="$tmpd/notes"; details="$tmpd/details"
: > "$rows"; : > "$notes"; : > "$details"
now=$(ho_myt)

if command -v lynis >/dev/null 2>&1; then
  lynis audit system --quick --no-colors --cronjob >/dev/null 2>&1 || true
  dat=/var/log/lynis-report.dat
  if [[ -r "$dat" ]]; then
    idx=$(sed -n 's/^hardening_index=//p' "$dat")
    nwarn=$(grep -c '^warning\[\]=' "$dat" || true)
    nsug=$(grep -c '^suggestion\[\]=' "$dat" || true)
    st=ok; (( ${idx:-0} < 60 )) && st=warn
    printf '%s|Lynis hardening index|%s / 100, %s suggestion(s)|%s\n' "$st" "${idx:-?}" "$nsug" "$now" >> "$rows"
    st=ok; (( nwarn > 0 )) && st=warn
    printf '%s|Lynis warnings|%s warning(s)|%s\n' "$st" "$nwarn" "$now" >> "$rows"
    {
      echo "Warnings:"
      sed -n 's/^warning\[\]=//p' "$dat" | cut -d'|' -f1-2 | tr '|' ' ' | sed 's/^/  - /' | head -n 30
      echo
      echo "Top suggestions:"
      sed -n 's/^suggestion\[\]=//p' "$dat" | cut -d'|' -f1-2 | tr '|' ' ' | sed 's/^/  - /' | head -n 20
    } >> "$details"
    (( nwarn > 0 )) && echo "Review the Lynis warnings listed under Details." >> "$notes"
  fi
else
  echo "skip|Lynis|not installed|" >> "$rows"
fi

if command -v fail2ban-client >/dev/null 2>&1 && fail2ban-client ping >/dev/null 2>&1; then
  f2b=$(fail2ban-client status sshd 2>/dev/null)
  cur=$(sed -n 's/.*Currently banned:[[:space:]]*//p' <<<"$f2b")
  tot=$(sed -n 's/.*Total banned:[[:space:]]*//p' <<<"$f2b")
  fails=$(sed -n 's/.*Total failed:[[:space:]]*//p' <<<"$f2b")
  printf 'ok|fail2ban (SSH)|%s banned now, %s total, %s failed logins|%s\n' "${cur:-0}" "${tot:-0}" "${fails:-0}" "$now" >> "$rows"
else
  echo "fail|fail2ban (SSH)|not running|" >> "$rows"
  echo "fail2ban is not running: re-run the Host ops workflow in install mode." >> "$notes"
fi

pending=$(apt-get -s upgrade 2>/dev/null | grep -c '^Inst .*security' || true)
st=ok; (( ${pending:-0} > 0 )) && st=warn
printf '%s|Security updates|%s pending (installed automatically each night)|%s\n' "$st" "${pending:-0}" "$now" >> "$rows"
if [[ -f /var/run/reboot-required ]]; then
  echo "warn|Reboot|required to finish updates (never automatic)|" >> "$rows"
  echo "A reboot is pending. Pick a quiet time; all sites restart with the container." >> "$notes"
else
  printf 'ok|Reboot|not required|%s\n' "$now" >> "$rows"
fi
pa=$(sshd -T 2>/dev/null | awk '$1=="passwordauthentication" {print $2}')
if [[ "$pa" == "no" ]]; then
  printf 'ok|SSH password login|off (keys only)|%s\n' "$now" >> "$rows"
else
  echo "warn|SSH password login|${pa:-unknown} - root can still log in with a password|" >> "$rows"
  echo "Turn off SSH passwords: set the GitHub variable SSH_DISABLE_PASSWORD=true once your own key works." >> "$notes"
fi
[[ -s "$notes" ]] || echo "No action needed." > "$notes"

cat "$rows"
ho_mail_rich "Monthly security report" "" "Monthly security report" "" "$rows" "$notes" "$details"
exit 0
