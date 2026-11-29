#!/usr/bin/env bash
# Nightly logical backup of the Grace Ride database. Grace Ride's deploy only
# takes pre-roll dumps, so before this job there was no scheduled backup.
#
# pg_dump runs inside grace-ride-db using the container's own POSTGRES_USER /
# POSTGRES_DB, so no credentials live in this script. The archive is verified
# with pg_restore --list before it replaces anything. Keeps the newest 14.
set -Eeuo pipefail
CONTAINER=${GRACERIDE_DB_CONTAINER:-grace-ride-db}
BACKUP_DIR=${GRACERIDE_BACKUP_DIR:-/opt/grace-ride/backups}
KEEP=${GRACERIDE_BACKUP_KEEP:-14}

if ! docker inspect "$CONTAINER" >/dev/null 2>&1; then
  echo "$CONTAINER not present on this host; nothing to back up"
  exit 0
fi
install -d -m 0700 "$BACKUP_DIR"
ts=$(date -u +%Y%m%dT%H%M%SZ)
final="$BACKUP_DIR/nightly-$ts.dump"
tmp=$(mktemp "$BACKUP_DIR/.nightly.XXXXXX")
trap 'rm -f -- "$tmp"' EXIT

# shellcheck disable=SC2016  # expanded inside the container
docker exec "$CONTAINER" sh -c 'pg_dump --format=custom --no-owner --no-acl -U "$POSTGRES_USER" -d "${POSTGRES_DB:-$POSTGRES_USER}"' > "$tmp"
test -s "$tmp"
docker exec -i "$CONTAINER" pg_restore --list < "$tmp" > /dev/null
chmod 0600 "$tmp"
mv "$tmp" "$final"
trap - EXIT

find "$BACKUP_DIR" -maxdepth 1 -type f -name 'nightly-*.dump' -printf '%T@ %p\n' \
  | sort -rn | awk -v keep="$KEEP" 'NR > keep {print $2}' | xargs -r rm -f --
echo "grace-ride backup ok: $(basename "$final") ($(stat -c %s "$final") bytes)"
