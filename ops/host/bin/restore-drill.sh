#!/usr/bin/env bash
# Monthly automated restore drill.
#
# For each stack, the newest plaintext custom-format dump is restored into a
# throwaway PostgreSQL container that uses the SAME image as the live database,
# has no network, and is capped at 384 MB RAM / half a CPU. The drill passes
# when pg_restore succeeds and the restored database has tables with rows.
# The container and its anonymous volume are always removed.
#
# Age-encrypted dumps (*.age) cannot be restored here because the private key
# is deliberately not on this host; for those the drill checks the age header
# and freshness only.
set -Euo pipefail
# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

MAX_AGE_HOURS=${DRILL_MAX_AGE_HOURS:-48}

# label|live db container|backup dir|dump glob
stacks=(
  "payroll|payroll-db|/opt/payroll/backups|nightly-*.dump*"
  "saliminn|saliminn-db|/opt/saliminn/backups|nightly-*.dump"
  "online-shopping|online-shopping-db|/opt/online-shopping/backups|*.dump.age"
  "grace-ride|grace-ride-db|/opt/grace-ride/backups|nightly-*.dump"
)

results=()
failures=0
drill=""
cleanup() { [[ -n "$drill" ]] && docker rm -f -v "$drill" >/dev/null 2>&1 || true; }
trap cleanup EXIT

newest() { find "$1" -maxdepth 1 -type f -name "$2" -printf '%T@ %p\n' 2>/dev/null | sort -rn | head -n 1 | cut -d' ' -f2-; }

for entry in "${stacks[@]}"; do
  IFS='|' read -r label live dir glob <<<"$entry"
  if ! docker inspect "$live" >/dev/null 2>&1; then
    results+=("SKIP $label: $live is not running on this host"); continue
  fi
  dump=$(newest "$dir" "$glob")
  if [[ -z "$dump" ]]; then
    results+=("FAIL $label: no backup matching $glob in $dir"); failures=$((failures + 1)); continue
  fi
  age_h=$(( ( $(date +%s) - $(stat -c %Y "$dump") ) / 3600 ))
  stale=""
  tag="OK  "
  if (( age_h > MAX_AGE_HOURS )); then stale=" (newest backup is ${age_h} h old)"; tag="FAIL"; failures=$((failures + 1)); fi

  if [[ "$dump" == *.age ]]; then
    if head -c 64 "$dump" | grep -q 'age-encryption.org/v1'; then
      results+=("$tag $label: $(basename "$dump") is a valid age file, ${age_h} h old (restore needs the offline key)$stale")
    else
      results+=("FAIL $label: $(basename "$dump") has no age header"); failures=$((failures + 1))
    fi
    continue
  fi

  size=$(stat -c %s "$dump")
  free=$(df --output=avail -B1 /var/lib/docker 2>/dev/null | tail -n 1 | tr -d ' ')
  if [[ "$free" =~ ^[0-9]+$ ]] && (( free < size * 6 + 1073741824 )); then
    results+=("FAIL $label: not enough free disk to restore safely"); failures=$((failures + 1)); continue
  fi

  image=$(docker inspect --format '{{.Config.Image}}' "$live")
  drill="host-ops-drill-$label-$$"
  if ! docker run -d --name "$drill" --network none --memory 384m --cpus 0.5 \
      -e POSTGRES_HOST_AUTH_METHOD=trust -e POSTGRES_DB=drill \
      --tmpfs /tmp "$image" -c shared_buffers=32MB -c max_connections=10 -c fsync=off >/dev/null 2>&1; then
    results+=("FAIL $label: could not start a drill container from $image"); failures=$((failures + 1)); drill=""; continue
  fi
  ready=false
  for _ in $(seq 1 60); do
    if docker exec "$drill" pg_isready -U postgres -d drill >/dev/null 2>&1; then ready=true; break; fi
    sleep 2
  done
  if ! $ready; then
    results+=("FAIL $label: drill PostgreSQL did not become ready"); failures=$((failures + 1)); cleanup; drill=""; continue
  fi
  sleep 3
  start=$(date +%s)
  restore_rc=0
  errlog=$(docker exec -i "$drill" pg_restore -U postgres -d drill --no-owner --no-acl < "$dump" 2>&1 >/dev/null) || restore_rc=$?
  secs=$(( $(date +%s) - start ))
  read -r tables rows < <(docker exec "$drill" psql -U postgres -d drill -Atq -F' ' -c \
    "SELECT count(*), coalesce(sum(n_live_tup),0) FROM pg_stat_user_tables;" 2>/dev/null || echo "0 0")
  # n_live_tup lags until ANALYZE; run it for an honest row count.
  docker exec "$drill" psql -U postgres -d drill -q -c 'ANALYZE;' >/dev/null 2>&1 || true
  read -r tables rows < <(docker exec "$drill" psql -U postgres -d drill -Atq -F' ' -c \
    "SELECT count(*), coalesce(sum(n_live_tup),0) FROM pg_stat_user_tables;" 2>/dev/null || echo "${tables:-0} ${rows:-0}")
  nerr=$(grep -c 'ERROR' <<<"$errlog" || true)
  if (( restore_rc == 0 )) && (( tables > 0 )); then
    results+=("$tag $label: restored $(basename "$dump") in ${secs}s - $tables tables, about $rows rows$stale")
  elif (( tables > 0 )); then
    results+=("WARN $label: restored $(basename "$dump") with $nerr error(s) - $tables tables, about $rows rows. First error: $(grep -m1 ERROR <<<"$errlog" | cut -c1-200)")
    failures=$((failures + 1))
  else
    results+=("FAIL $label: restore of $(basename "$dump") produced no tables. $(grep -m1 ERROR <<<"$errlog" | cut -c1-200)")
    failures=$((failures + 1))
  fi
  cleanup
  drill=""
done

report=$(printf '%s\n' "${results[@]}")
printf '%s\n' "$report"
tmpd=$(mktemp -d)
for line in "${results[@]}"; do
  tag=${line%% *}; rest=${line#"$tag"}; rest=${rest# }; rest=${rest# }; rest=${rest# }
  stack=${rest%%:*}; detail=${rest#*: }
  case "$tag" in OK) st=ok ;; FAIL) st=fail ;; WARN) st=warn ;; *) st=skip ;; esac
  last=""; [[ "$st" == ok ]] && last=$(ho_myt)
  printf '%s|%s|%s|%s\n' "$st" "$stack" "${detail//|//}" "$last"
done > "$tmpd/rows"
if (( failures > 0 )); then
  printf '%s\n' "Look at the FAIL rows: a missing or stale dump means that stack's nightly backup job is not running." \
    "Restore errors usually mean a dump from an older schema or a missing extension; re-run with: systemctl start host-ops-restore-drill" > "$tmpd/notes"
  ho_mail_rich "Restore drill FAILED" fail "Monthly restore drill failed" \
    "Each stack's newest backup was restored into a throwaway database with no network." "$tmpd/rows" "$tmpd/notes" ""
  rm -rf "$tmpd"
  exit 1
fi
printf '%s\n' "No action needed. The next drill runs on the 1st of next month at 04:00 MYT." \
  "Online-shopping dumps are age-encrypted with an offline key, so only their header and age are checked here." > "$tmpd/notes"
ho_mail_rich "Restore drill passed" ok "Monthly restore drill passed" \
  "Each stack's newest backup was restored into a throwaway database with no network, then removed." "$tmpd/rows" "$tmpd/notes" ""
rm -rf "$tmpd"
exit 0
