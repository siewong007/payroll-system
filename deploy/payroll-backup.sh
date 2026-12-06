#!/usr/bin/env bash
# Nightly local database backup (plan item 1).
#
# Dumps the payroll_db volume the same way the pre-deploy path does
# (`pg_dump --format=custom --no-owner --no-acl`), verifies the archive is
# readable with `pg_restore --list`, then keeps the newest $LOCAL_KEEP dumps in
# /opt/payroll/backups.
#
# Local-only by owner decision (2026-09-25): the AWS account that held the
# off-host S3 copy was emptied, and no other cloud destination is used. A loss
# of the VPS therefore loses the live database AND these backups together;
# copy a dump off the host by hand before any risky maintenance.
#
# Restore: follow docs/database.md's pg_restore guidance against a fresh
# volume, using a nightly-*.dump from /opt/payroll/backups.
set -o errexit
set -o pipefail
set -o nounset
umask 077

readonly APP_DIR="/opt/payroll"
readonly BACKUP_DIR="$APP_DIR/backups"
readonly LOG_DIR="$APP_DIR/logs"
readonly BACKUP_ENV_FILE="$APP_DIR/backup.env"
readonly LOCAL_KEEP=14
readonly CONTAINER="payroll-db"

log() { printf '%s [backup] %s\n' "$(date -u +%Y-%m-%dT%H%M%SZ)" "$*" >> "$LOG_DIR/backup.log"; }
die() { log "FATAL: $*"; echo "payroll-backup: $*" >&2; exit 1; }

install -d -m 0700 "$BACKUP_DIR" -o root -g root
install -d -m 0750 "$LOG_DIR" -o root -g root
touch "$LOG_DIR/backup.log" && chmod 0640 "$LOG_DIR/backup.log" 2>/dev/null || true

# Verified before the lock: if flock were missing, `flock … || exit 0` below
# would misread every failure as "already running" and skip backups forever,
# silently.
command -v flock >/dev/null || die "flock is not installed"

# One backup at a time, ever. A second concurrent run would race the prune.
lock_path="/run/payroll-backup.lock"
if [[ -d /run/payroll-backup && -w /run/payroll-backup ]]; then
  lock_path="/run/payroll-backup/lock"
fi
exec 9>"$lock_path"
flock -n 9 || exit 0

docker inspect --format '{{.State.Running}}' "$CONTAINER" 2>/dev/null \
  | grep -q true || die "$CONTAINER is not running"

timestamp=$(date -u +%Y%m%dT%H%M%SZ)
final="$BACKUP_DIR/nightly-$timestamp.dump"
tmp_dump=$(mktemp "$BACKUP_DIR/.nightly.XXXXXX")
tmp_enc=""
cleanup() { rm -f -- "$tmp_dump" "${tmp_enc:-}"; }
trap cleanup EXIT

log "Starting database dump"
# Same invocation as the pre-deploy backup so either artefact restores the
# same way. The container-local unix socket authenticates peer trust; no
# password crosses anything.
docker exec "$CONTAINER" \
  pg_dump --format=custom --no-owner --no-acl -U payroll payroll_db \
  > "$tmp_dump"

dump_bytes=$(stat -c '%s' "$tmp_dump")
(( dump_bytes > 512 )) || die "dump is suspiciously small ($dump_bytes bytes)"

# A dump that pg_restore cannot list is not a backup.
tables=$(docker exec -i "$CONTAINER" pg_restore --list < "$tmp_dump" \
  | grep -c 'TABLE DATA' || true)
(( tables > 0 )) || die "dump contains no table data"

BACKUP_AGE_RECIPIENT=""
if [[ -r "$BACKUP_ENV_FILE" ]]; then
  raw_rec_line=$(grep -m1 -E '^[[:space:]]*BACKUP_AGE_RECIPIENT=' "$BACKUP_ENV_FILE" 2>/dev/null || true)
  if [[ -n "$raw_rec_line" ]]; then
    raw_rec=${raw_rec_line#*=}
    raw_rec=${raw_rec%$'\r'}
    raw_rec=$(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' <<<"$raw_rec")
    if [[ ( $raw_rec == \"*\" && $raw_rec == *\" ) || ( $raw_rec == \'*\' && $raw_rec == *\' ) ]]; then
      raw_rec=${raw_rec:1:${#raw_rec}-2}
    fi
    BACKUP_AGE_RECIPIENT=$raw_rec
  fi
fi

if [[ -n "$BACKUP_AGE_RECIPIENT" ]]; then
  command -v age >/dev/null || die "BACKUP_AGE_RECIPIENT is set but 'age' is not installed"
  tmp_enc=$(mktemp "$BACKUP_DIR/.nightly.age.XXXXXX")
  age -r "$BACKUP_AGE_RECIPIENT" -o "$tmp_enc" "$tmp_dump"
  chmod 0600 "$tmp_enc"
  final="${final}.age"
  mv -- "$tmp_enc" "$final"
  rm -f -- "$tmp_dump"
  tmp_enc=""
else
  chmod 0600 "$tmp_dump"
  mv -- "$tmp_dump" "$final"
fi
trap - EXIT
log "Verified $final ($dump_bytes bytes, $tables tables with data)"

mapfile -t old < <(
  find "$BACKUP_DIR" -maxdepth 1 -type f \( -name 'nightly-*.dump' -o -name 'nightly-*.dump.age' \) -printf '%T@ %p\n' \
    | sort -nr | cut -d' ' -f2-
)
for ((i = LOCAL_KEEP; i < ${#old[@]}; i++)); do
  rm -f -- "${old[$i]}"
done

log "Backup complete: $(basename "$final")"

readonly UPLOADS_DIR="$APP_DIR/data/uploads"
if [[ -d "$UPLOADS_DIR" ]]; then
  uploads_final="$BACKUP_DIR/uploads-$timestamp.tar.gz"
  tmp_uploads=$(mktemp "$BACKUP_DIR/.uploads.XXXXXX")
  tmp_uploads_enc=""
  cleanup_uploads() { rm -f -- "$tmp_uploads" "${tmp_uploads_enc:-}"; }
  trap cleanup_uploads EXIT
  tar -C "$UPLOADS_DIR" -czf "$tmp_uploads" .
  if [[ -n "$BACKUP_AGE_RECIPIENT" ]]; then
    tmp_uploads_enc=$(mktemp "$BACKUP_DIR/.uploads.age.XXXXXX")
    age -r "$BACKUP_AGE_RECIPIENT" -o "$tmp_uploads_enc" "$tmp_uploads"
    chmod 0600 "$tmp_uploads_enc"
    uploads_final="${uploads_final}.age"
    mv -- "$tmp_uploads_enc" "$uploads_final"
    rm -f -- "$tmp_uploads"
    tmp_uploads_enc=""
  else
    chmod 0600 "$tmp_uploads"
    mv -- "$tmp_uploads" "$uploads_final"
  fi
  trap - EXIT
  log "Uploads backup complete: $(basename "$uploads_final")"

  mapfile -t old_uploads < <(
    find "$BACKUP_DIR" -maxdepth 1 -type f \( -name 'uploads-*.tar.gz' -o -name 'uploads-*.tar.gz.age' \) -printf '%T@ %p\n' \
      | sort -nr | cut -d' ' -f2-
  )
  for ((i = LOCAL_KEEP; i < ${#old_uploads[@]}; i++)); do
    rm -f -- "${old_uploads[$i]}"
  done
fi
