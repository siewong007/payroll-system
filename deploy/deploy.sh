#!/usr/bin/env bash
# Deploy the payroll backend on the AIC cloud VPS.
#
# Usage (as root):
#   deploy.sh <40-character-git-sha> <extracted-release-directory>
#
# The GitHub workflow builds a linux/amd64 image and transfers it over SSH.
# This script verifies and loads that image, preserves host-generated secrets
# and application data, waits for every service to become healthy, and rolls
# the backend image back when a release fails. It never contacts ECR, S3,
# SSM, Secrets Manager, Route53, or another billable deployment service.
#
# secrets.env is intentionally NOT auto-generated here (unlike sibling apps
# on this VPS): payroll's database was migrated from a pre-existing native
# Postgres cluster, and POSTGRES_PASSWORD/JWT_SECRET must be the values
# chosen during that migration (JWT_SECRET reused from the native process so
# existing sessions keep validating). A missing secrets.env fails loudly
# instead of inventing values that would point at an empty database.
set -Eeuo pipefail
umask 077

readonly APP_DIR=/opt/payroll
readonly RELEASES_DIR="$APP_DIR/releases"
readonly COMPOSE_FILE="$APP_DIR/docker-compose.prod.yml"
readonly SECRETS_FILE="$APP_DIR/secrets.env"
readonly CURRENT_TAG_FILE="$APP_DIR/current-tag"
readonly BACKUP_DIR="$APP_DIR/backups"
readonly LOCK_FILE="$APP_DIR/deploy.lock"
readonly CADDY_FILE=/etc/caddy/Caddyfile
readonly CADDY_SITE_FILE=/etc/caddy/payroll.Caddyfile
readonly API_DOMAIN="${PAYROLL_API_DOMAIN:-api.payrollmy.com}"
readonly POSTGRES_IMAGE=postgres:19beta2@sha256:70005d4e7503d0f3970cdc2ddd01a48a0427b85be30a757f873fdd4cd49aa98c
readonly COMPOSE_VERSION=v5.1.4
readonly COMPOSE_SHA256=33b208d7e76639db742fae84b966cc01dacae58ca3fc4dabbc907045aefdf0c4

TAG="${1:-}"
RELEASE_DIR="${2:-}"
COMPOSE_COMMAND=()
# Set by backup_existing_database and read by the failure path. It used to be a
# function-local, so the one artefact that can undo a migration was created on
# every deploy and named nowhere.
PREDEPLOY_BACKUP=""

log() {
  printf '[payroll-deploy] %s\n' "$*"
}

die() {
  printf '[payroll-deploy] ERROR: %s\n' "$*" >&2
  exit 1
}

[[ $EUID -eq 0 ]] || die "run this script as root (sudo)"
[[ "$TAG" =~ ^[0-9a-f]{40}$ ]] || die "image tag must be a 40-character lowercase Git commit SHA"
[[ -n "$RELEASE_DIR" && -d "$RELEASE_DIR" ]] || die "release directory does not exist: $RELEASE_DIR"

install -d -m 0750 "$APP_DIR" "$RELEASES_DIR"
exec 9>"$LOCK_FILE"
flock -n 9 || die "another payroll deployment is already running"

required_payload=(
  deploy.sh
  docker-compose.prod.yml
  payroll-backup.sh
  payroll-backup.service
  payroll-backup.timer
  payroll-watchdog.sh
  payroll-watchdog.service
  payroll-watchdog.timer
  SHA256SUMS
  images/backend.tar.gz
)
for payload in "${required_payload[@]}"; do
  [[ -f "$RELEASE_DIR/$payload" ]] || die "release payload is missing $payload"
done

(
  cd "$RELEASE_DIR"
  sha256sum --check SHA256SUMS
) || die "release checksum verification failed"

ensure_host_runtime() {
  [[ $(uname -m) == x86_64 ]] || die "this release targets the confirmed x86-64 production host"

  local packages=()
  command -v curl >/dev/null 2>&1 || packages+=(ca-certificates curl)
  command -v docker >/dev/null 2>&1 || packages+=(docker.io)
  command -v gzip >/dev/null 2>&1 || packages+=(gzip)
  command -v jq >/dev/null 2>&1 || packages+=(jq)
  command -v logrotate >/dev/null 2>&1 || packages+=(logrotate)
  command -v age >/dev/null 2>&1 || packages+=(age)

  if (( ${#packages[@]} > 0 )); then
    log "Installing the Docker runtime prerequisites (first deployment only)"
    apt-get update
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${packages[@]}"
  fi

  systemctl enable --now docker

  if docker compose version >/dev/null 2>&1; then
    COMPOSE_COMMAND=(docker compose)
  else
    log "Installing the pinned Docker Compose plugin (first deployment only)"
    local plugin_dir=/usr/local/lib/docker/cli-plugins
    local plugin_tmp
    install -d -m 0755 "$plugin_dir"
    plugin_tmp=$(mktemp "$plugin_dir/docker-compose.XXXXXX")
    curl --fail --silent --show-error --location \
      --proto =https --proto-redir =https --max-time 60 \
      "https://github.com/docker/compose/releases/download/$COMPOSE_VERSION/docker-compose-linux-x86_64" \
      --output "$plugin_tmp"
    if ! printf '%s  %s\n' "$COMPOSE_SHA256" "$plugin_tmp" | sha256sum --check --status -; then
      rm -f "$plugin_tmp"
      die "downloaded Docker Compose plugin failed checksum verification"
    fi
    chmod 0755 "$plugin_tmp"
    mv "$plugin_tmp" "$plugin_dir/docker-compose"
    docker compose version >/dev/null 2>&1 || die "Docker Compose plugin installation failed"
    COMPOSE_COMMAND=(docker compose)
  fi

  command -v caddy >/dev/null 2>&1 || die "host Caddy is missing; this VPS depends on it, so install/repair it manually"
  [[ -f "$CADDY_FILE" ]] || die "host Caddyfile is missing: $CADDY_FILE"
}

ensure_capacity() {
  local available_kib
  available_kib=$(df --output=avail -k "$APP_DIR" | tail -n 1 | tr -d ' ')
  [[ "$available_kib" =~ ^[0-9]+$ ]] || die "could not determine free disk space"
  (( available_kib >= 4194304 )) \
    || die "at least 4 GiB of free disk is required for images, rollback, and backup"
}

# secrets.env must already exist, seeded during the one-time migration runbook
# with the real POSTGRES_PASSWORD chosen for the new container-local DB user
# and the JWT_SECRET copied from the native backend's existing configuration.
ensure_secrets() {
  [[ -f "$SECRETS_FILE" ]] \
    || die "$SECRETS_FILE is missing. Seed it first (see the migration runbook) with POSTGRES_PASSWORD and JWT_SECRET; this script will not invent credentials for a production database."

  chmod 0600 "$SECRETS_FILE"
  set -a
  # This root-owned file is populated by the migration runbook, not by this script.
  # shellcheck disable=SC1090
  source "$SECRETS_FILE"
  set +a

  [[ "${POSTGRES_PASSWORD:-}" =~ ^[A-Za-z0-9._~-]{32,}$ ]] \
    || die "POSTGRES_PASSWORD in $SECRETS_FILE must be at least 32 URL-safe characters"
  local jwt_value=${JWT_SECRET:-}
  (( ${#jwt_value} >= 32 )) || die "JWT_SECRET in $SECRETS_FILE must be at least 32 characters"

  # TOTP_ENCRYPTION_KEY postdates both original secrets: it encrypts 2FA
  # enrolments under its own value precisely so JWT_SECRET can be rotated
  # without destroying them. Unlike the two above there is no historical value
  # to preserve, so minting it on first deploy after this change is safe —
  # every enrolment created before it existed was protected by the JWT-derived
  # key and is migrated at backend boot (see core::crypto).
  if [[ -z "${TOTP_ENCRYPTION_KEY:-}" ]]; then
    local totp_key
    totp_key=$(openssl rand -hex 32) \
      || die "TOTP_ENCRYPTION_KEY is missing from $SECRETS_FILE and could not be generated (openssl unavailable); add a 64-char random hex value manually"
    printf '\n# Minted by deploy.sh: dedicated AES key for TOTP secrets at rest.\nTOTP_ENCRYPTION_KEY=%s\n' "$totp_key" >> "$SECRETS_FILE"
    chmod 0600 "$SECRETS_FILE"
    export TOTP_ENCRYPTION_KEY="$totp_key"
  else
    local totp_value=${TOTP_ENCRYPTION_KEY}
    (( ${#totp_value} >= 32 )) \
      || die "TOTP_ENCRYPTION_KEY in $SECRETS_FILE must be at least 32 characters"
  fi

}

install_release_files() {
  install -m 0644 "$RELEASE_DIR/docker-compose.prod.yml" "$COMPOSE_FILE"
  install -m 0750 "$RELEASE_DIR/deploy.sh" "$APP_DIR/deploy.sh"

  # Ensure directories and unprivileged watchdog service user referenced by
  # systemd ReadWritePaths= exist before enabling/starting the units so mount
  # namespaces never fail with 226/NAMESPACE.
  if ! id -u payroll-watchdog >/dev/null 2>&1; then
    useradd --system --no-create-home --shell /usr/sbin/nologin payroll-watchdog
  fi
  install -d -m 0750 -o root -g root "$APP_DIR/logs"
  install -d -m 0700 -o root -g root "$BACKUP_DIR"

  # Sync ALERT_WEBHOOK_URL (only) from secrets.env into a watchdog-readable env file
  # so the watchdog unit runs unprivileged without access to JWT/TOTP/DB secrets.
  local webhook_line
  webhook_line=$(grep -m1 -E '^[[:space:]]*ALERT_WEBHOOK_URL=' "$SECRETS_FILE" 2>/dev/null || true)
  local watchdog_tmp
  # Outside /opt/payroll (0700 root) so the unprivileged watchdog can read it.
  watchdog_tmp=$(mktemp /etc/.payroll-watchdog.env.XXXXXX)
  if [[ -n "$webhook_line" ]]; then
    printf '%s\n' "$webhook_line" > "$watchdog_tmp"
  else
    : > "$watchdog_tmp"
  fi
  chown root:payroll-watchdog "$watchdog_tmp"
  chmod 0640 "$watchdog_tmp"
  mv -f "$watchdog_tmp" /etc/payroll-watchdog.env
  rm -f "$APP_DIR/watchdog.env"

  # Nightly local backup: the script runs from APP_DIR (the release directory
  # is wiped by cleanup_old_releases), and the timer is enabled idempotently on
  # every deploy so a fresh host or a drifted unit self-heals. It needs no
  # operator setup; failures land in /opt/payroll/logs/backup.log and journald.
  install -m 0750 "$RELEASE_DIR/payroll-backup.sh" "$APP_DIR/payroll-backup.sh"
  install -m 0644 "$RELEASE_DIR/payroll-backup.service" /etc/systemd/system/payroll-backup.service
  install -m 0644 "$RELEASE_DIR/payroll-backup.timer" /etc/systemd/system/payroll-backup.timer
  # The watchdog runs as payroll-watchdog, which cannot traverse /opt/payroll.
  install -d -m 0755 /usr/local/libexec
  install -m 0755 -o root -g root "$RELEASE_DIR/payroll-watchdog.sh" /usr/local/libexec/payroll-watchdog.sh
  rm -f "$APP_DIR/payroll-watchdog.sh"
  install -m 0644 "$RELEASE_DIR/payroll-watchdog.service" /etc/systemd/system/payroll-watchdog.service
  install -m 0644 "$RELEASE_DIR/payroll-watchdog.timer" /etc/systemd/system/payroll-watchdog.timer
  systemctl daemon-reload
  systemctl enable --now payroll-backup.timer >/dev/null 2>&1 || true
  systemctl enable --now payroll-watchdog.timer >/dev/null 2>&1 || true

  # The backend image runs as uid/gid 10001 (see infra/Dockerfile). Bind-mounted
  # application state must stay writable by that non-root user.
  install -d -m 0750 -o 10001 -g 10001 \
    "$APP_DIR/data" \
    "$APP_DIR/data/uploads"

  cat > /etc/logrotate.d/payroll <<'LOGROTATE'
/opt/payroll/logs/*.log /var/log/payroll-watchdog/*.log {
    daily
    maxsize 10M
    rotate 7
    missingok
    notifempty
    compress
    delaycompress
    copytruncate
}
LOGROTATE
  chmod 0644 /etc/logrotate.d/payroll
}

load_release_images() {
  log "Loading application image for $TAG"
  gzip -dc "$RELEASE_DIR/images/backend.tar.gz" | docker load >/dev/null
  docker image inspect "payroll-backend:$TAG" >/dev/null
  [[ $(docker image inspect --format '{{.Architecture}}' "payroll-backend:$TAG") == amd64 ]] \
    || die "backend image architecture is not amd64"

  if ! docker image inspect "$POSTGRES_IMAGE" >/dev/null 2>&1; then
    log "Pulling $POSTGRES_IMAGE (first deployment only)"
    docker pull "$POSTGRES_IMAGE" >/dev/null
  fi
}

compose() {
  local -a extra=()
  [[ -f /opt/vps-infra/overrides/payroll.resource.yml ]] && extra+=(--file /opt/vps-infra/overrides/payroll.resource.yml)
  "${COMPOSE_COMMAND[@]}" \
    --project-name payroll \
    --file "$COMPOSE_FILE" \
    "${extra[@]}" \
    "$@"
}

container_health() {
  docker inspect \
    --format '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' \
    "$1" 2>/dev/null || true
}

wait_for_healthy() {
  local container=$1
  local deadline=$((SECONDS + 240))
  local status
  while (( SECONDS < deadline )); do
    status=$(container_health "$container")
    case "$status" in
      healthy)
        log "$container is healthy"
        return 0
        ;;
      exited|dead|unhealthy)
        log "$container entered state: $status"
        return 1
        ;;
    esac
    sleep 3
  done
  log "$container did not become healthy before the timeout (last state: ${status:-missing})"
  return 1
}

deploy_tag() {
  local target_tag=$1
  local mode=${2:-deploy}
  export IMAGE_TAG=$target_tag
  compose config >/dev/null || return 1
  # Force a fresh backend container. An earlier failed start (e.g. a port
  # conflict during a pre-cutover auto-deploy) can leave a "Created" container
  # that `compose up` reuses WITHOUT applying the host port publish, so the
  # process is healthy inside the container but unreachable on 127.0.0.1:8080.
  # Removing it first guarantees compose creates a new one that binds the port.
  docker stop -t 30 payroll-backend >/dev/null 2>&1 || true
  docker rm -f payroll-backend >/dev/null 2>&1 || true
  compose up --detach --remove-orphans || return 1
  wait_for_healthy payroll-db || return 1
  wait_for_healthy payroll-backend || return 1
  # Verify from the HOST (port publish live) AND inside container loopback
  # (where ConnectInfo peer IP is 127.0.0.1 so `ready` emits `revision`).
  local host_ready ready_body
  host_ready=$(curl -fsS --max-time 10 http://127.0.0.1:8080/api/health/ready) || return 1
  if ! grep -Eq '"status"[[:space:]]*:[[:space:]]*"(ready|degraded)"' <<<"$host_ready"; then
    log "Host readiness status check failed on 127.0.0.1:8080: $host_ready"
    return 1
  fi
  ready_body=$(docker exec payroll-backend curl -fsS --max-time 10 http://127.0.0.1:8080/api/health/ready) || return 1
  if [[ "$mode" != "rollback" ]] || grep -Eq '"revision"[[:space:]]*:' <<<"$ready_body"; then
    if ! grep -Eq "\"revision\"[[:space:]]*:[[:space:]]*\"${target_tag}\"" <<<"$ready_body"; then
      log "Readiness revision mismatch on loopback probe (expected $target_tag): $ready_body"
      return 1
    fi
  fi
}

show_diagnostics() {
  compose ps >&2 || true
  compose logs --no-color --tail 100 postgres backend >&2 || true
}

backup_existing_database() {
  [[ $(docker inspect --format '{{.State.Running}}' payroll-db 2>/dev/null || true) == true ]] || return 0

  install -d -m 0700 "$BACKUP_DIR"
  local timestamp backup_tmp age_recipient
  timestamp=$(date -u +%Y%m%dT%H%M%SZ)
  age_recipient=${BACKUP_AGE_RECIPIENT:-}
  if [[ -z "$age_recipient" && -r "$APP_DIR/backup.env" ]]; then
    raw_age=$(grep -m1 -E '^[[:space:]]*BACKUP_AGE_RECIPIENT=' "$APP_DIR/backup.env" 2>/dev/null | cut -d= -f2- || true)
    raw_age=${raw_age%$'\r'}
    raw_age="${raw_age#"${raw_age%%[![:space:]]*}"}"
    raw_age="${raw_age%"${raw_age##*[![:space:]]}"}"
    if [[ ( $raw_age == \"*\" && $raw_age == *\" ) || ( $raw_age == \'*\' && $raw_age == *\' ) ]]; then
      raw_age=${raw_age:1:${#raw_age}-2}
    fi
    age_recipient=$raw_age
  fi
  if [[ -n "$age_recipient" ]] && ! command -v age >/dev/null 2>&1; then
    die "BACKUP_AGE_RECIPIENT is set but 'age' is not installed; refusing plaintext pre-deploy backup"
  fi
  backup_tmp=$(mktemp "$BACKUP_DIR/.predeploy.XXXXXX")
  log "Creating local pre-deploy database backup"
  if docker exec payroll-db \
    pg_dump --format=custom --no-owner --no-acl -U payroll payroll_db \
    > "$backup_tmp"; then
    chmod 0600 "$backup_tmp"
    if [[ -n "$age_recipient" ]]; then
      PREDEPLOY_BACKUP="$BACKUP_DIR/predeploy-$timestamp.dump.age"
      local enc_tmp
      enc_tmp=$(mktemp "$BACKUP_DIR/.predeploy.age.XXXXXX")
      if age -r "$age_recipient" -o "$enc_tmp" "$backup_tmp"; then
        chmod 0600 "$enc_tmp"
        mv "$enc_tmp" "$PREDEPLOY_BACKUP"
        rm -f "$backup_tmp"
      else
        rm -f "$enc_tmp" "$backup_tmp"
        PREDEPLOY_BACKUP=""
        die "encrypted pre-deploy database backup failed; refusing to deploy"
      fi
    else
      PREDEPLOY_BACKUP="$BACKUP_DIR/predeploy-$timestamp.dump"
      mv "$backup_tmp" "$PREDEPLOY_BACKUP"
    fi
    log "Pre-deploy database backup: $PREDEPLOY_BACKUP"
  else
    rm -f "$backup_tmp"
    PREDEPLOY_BACKUP=""
    die "database backup failed; refusing to deploy"
  fi

  local backups=() index
  mapfile -t backups < <(
    find "$BACKUP_DIR" -maxdepth 1 -type f \( -name 'predeploy-*.dump' -o -name 'predeploy-*.dump.age' \) -printf '%T@ %p\n' \
      | sort -nr \
      | cut -d' ' -f2-
  )
  for ((index = 5; index < ${#backups[@]}; index++)); do
    # This run's own dump sorts first by mtime, but it is the one the failure
    # path hands the operator — never bet a restore on a sort order.
    if [[ "${backups[$index]}" != "$PREDEPLOY_BACKUP" ]]; then
      rm -f -- "${backups[$index]}"
    fi
  done
}

# The image rollback below is not a schema rollback. A release that applied a
# migration and then failed its health gate leaves the previous binary facing a
# newer schema; core::db warns and boots in that case rather than crash-looping,
# but a migration that dropped or renamed a column still needs this dump. The
# restore is deliberately NOT automatic: deploy_tag replaces the container behind
# a Caddy upstream that is already live, so a release that merely missed the
# 240 s deadline may have served traffic and committed rows.
report_recovery_options() {
  log "Pre-deploy database backup: ${PREDEPLOY_BACKUP:-<none — payroll-db was not running when this deploy started>}"
  [[ -n "$PREDEPLOY_BACKUP" ]] || return 0
  log "If ${previous_tag:-the previous release} will not start because release $TAG applied a migration, restore the schema with:"
  if [[ "$PREDEPLOY_BACKUP" == *.age ]]; then
    log "  age -d -i /path/to/backup-age.key $PREDEPLOY_BACKUP | docker exec -i payroll-db pg_restore --clean --if-exists --no-owner --no-acl -U payroll -d payroll_db"
  else
    log "  docker exec -i payroll-db pg_restore --clean --if-exists --no-owner --no-acl -U payroll -d payroll_db < $PREDEPLOY_BACKUP"
  fi
  log "WARNING: that restore DISCARDS every row committed after the dump was taken."
}

configure_caddy() {
  # If a separate unmanaged Caddyfile already serves the API domain, validate
  # it and warn loudly if required proxy hardening directives are absent;
  # otherwise always reconcile $CADDY_SITE_FILE idempotently on deploy.
  local domain_re="^[[:space:]]*${API_DOMAIN//./\\.}[[:space:]]*\{"
  local external_match
  external_match=$(
    find /etc/caddy -type f \( -name 'Caddyfile' -o -name '*.Caddyfile' \) ! -path "$CADDY_SITE_FILE" -print0 2>/dev/null \
      | xargs -0 -r grep -lsE "$domain_re" || true
  )
  if [[ -n "$external_match" ]]; then
    local ext_file
    while IFS= read -r ext_file; do
      [[ -n "$ext_file" ]] || continue
      if ! grep -Eq 'respond[[:space:]]+@not_cloudflare[[:space:]]+403|request_header[[:space:]]+.*-CF-Connecting-IP' "$ext_file" 2>/dev/null; then
        die "$ext_file serves ${API_DOMAIN} without Cloudflare origin restriction or IP header stripping; refusing deploy"
      fi
    done < <(printf '%s\n' "$external_match")
    log "Host Caddy already serves ${API_DOMAIN}; existing hardened configuration validated."
    caddy validate --config "$CADDY_FILE" \
      || die "existing host Caddyfile failed validation; not reloading"
    return 0
  fi

  local site_tmp main_backup site_backup=""
  site_tmp=$(mktemp "$APP_DIR/.payroll.Caddyfile.XXXXXX")
  main_backup=$(mktemp "$APP_DIR/.Caddyfile.XXXXXX")
  cp -p "$CADDY_FILE" "$main_backup"
  if [[ -f "$CADDY_SITE_FILE" ]]; then
    site_backup=$(mktemp "$APP_DIR/.payroll.Caddyfile.previous.XXXXXX")
    cp -p "$CADDY_SITE_FILE" "$site_backup"
  fi

  # Caddy runs as the `caddy` user; the package normally creates this, but a
  # hand-rolled install may not have.
  install -d -o caddy -g caddy -m 0750 /var/log/caddy 2>/dev/null || mkdir -p /var/log/caddy

  # The access log is the only request-level evidence that exists anywhere in
  # this stack: Axum's TraceLayer emits at DEBUG and RUST_LOG is info, and
  # core::error maps 401/403 to a status code without logging. Without this
  # file a credential-stuffing run leaves no trace at all, and fail2ban has
  # nothing to read. JSON format so a jail filter can anchor on remote_ip.
  cat > "$site_tmp" <<CADDY
${API_DOMAIN} {
    header -Server
    header ?Strict-Transport-Security "max-age=31536000; includeSubDomains"
    header ?X-Content-Type-Options "nosniff"
    header ?X-Frame-Options "DENY"
    header ?Content-Security-Policy "default-src 'none'; frame-ancestors 'none'"

    log {
        output file /var/log/caddy/payroll-access.log {
            roll_size 20MiB
            roll_keep 5
            roll_keep_for 336h
        }
        format json
    }

    @not_cloudflare not remote_ip 173.245.48.0/20 103.21.244.0/22 103.22.200.0/22 103.31.4.0/22 141.101.64.0/18 108.162.192.0/18 190.93.240.0/20 188.114.96.0/20 197.234.240.0/22 198.41.128.0/17 162.158.0.0/15 104.16.0.0/13 104.24.0.0/14 172.64.0.0/13 131.0.72.0/22 2400:cb00::/32 2606:4700::/32 2803:f800::/32 2405:b500::/32 2405:8100::/32 2a06:98c0::/29 2c0f:f248::/32
    respond @not_cloudflare 403

    reverse_proxy 127.0.0.1:8080
}
CADDY

  install -m 0644 "$site_tmp" "$CADDY_SITE_FILE"
  if ! grep -Fqx "import $CADDY_SITE_FILE" "$CADDY_FILE"; then
    printf '\n# Payroll backend (managed by /opt/payroll/deploy.sh)\nimport %s\n' \
      "$CADDY_SITE_FILE" >> "$CADDY_FILE"
  fi

  if ! caddy validate --config "$CADDY_FILE"; then
    cp -p "$main_backup" "$CADDY_FILE"
    if [[ -n "$site_backup" ]]; then
      cp -p "$site_backup" "$CADDY_SITE_FILE"
    else
      rm -f "$CADDY_SITE_FILE"
    fi
    rm -f "$site_tmp" "$main_backup"
    [[ -z "$site_backup" ]] || rm -f "$site_backup"
    return 1
  fi

  if ! systemctl reload caddy; then
    cp -p "$main_backup" "$CADDY_FILE"
    if [[ -n "$site_backup" ]]; then
      cp -p "$site_backup" "$CADDY_SITE_FILE"
    else
      rm -f "$CADDY_SITE_FILE"
    fi
    systemctl reload caddy || true
    rm -f "$site_tmp" "$main_backup"
    [[ -z "$site_backup" ]] || rm -f "$site_backup"
    return 1
  fi

  rm -f "$site_tmp" "$main_backup"
  [[ -z "$site_backup" ]] || rm -f "$site_backup"
}

cleanup_old_releases() {
  local keep_current=$1 keep_previous=$2 directory basename
  for directory in "$RELEASES_DIR"/*; do
    [[ -d "$directory" ]] || continue
    basename=${directory##*/}
    if [[ "$basename" != "$keep_current" && "$basename" != "$keep_previous" ]]; then
      rm -rf -- "$directory"
    fi
  done
}

cleanup_old_images() {
  local repository=$1 keep_current=$2 keep_previous=$3 image_tag
  while IFS= read -r image_tag; do
    [[ -n "$image_tag" && "$image_tag" != '<none>' ]] || continue
    if [[ "$image_tag" != "$keep_current" && "$image_tag" != "$keep_previous" ]]; then
      docker image rm "$repository:$image_tag" >/dev/null 2>&1 || true
    fi
  done < <(docker image ls "$repository" --format '{{.Tag}}')
}

ensure_host_runtime
ensure_capacity
ensure_secrets
backup_existing_database
install_release_files
load_release_images

previous_tag=""
if [[ -s "$CURRENT_TAG_FILE" ]]; then
  read -r previous_tag < "$CURRENT_TAG_FILE"
  if [[ ! "$previous_tag" =~ ^[0-9a-f]{40}$ ]]; then
    log "Ignoring malformed previous release marker"
    previous_tag=""
  fi
fi

log "Starting release $TAG"
if deploy_tag "$TAG" && configure_caddy; then
  printf '%s\n' "$TAG" > "$CURRENT_TAG_FILE"
  chmod 0600 "$CURRENT_TAG_FILE"
  cleanup_old_images payroll-backend "$TAG" "$previous_tag"
  cleanup_old_releases "$TAG" "$previous_tag"
  log "Release $TAG is healthy on 127.0.0.1:8080"
  log "Caddy is configured for https://${API_DOMAIN}"
  exit 0
fi

log "Release $TAG failed; collecting diagnostics"
export IMAGE_TAG=$TAG
show_diagnostics
report_recovery_options

if [[ -n "$previous_tag" ]] \
  && docker image inspect "payroll-backend:$previous_tag" >/dev/null 2>&1; then
  log "Rolling the backend container back to $previous_tag"
  if [[ -f "$RELEASES_DIR/$previous_tag/docker-compose.prod.yml" ]]; then
    install -m 0644 "$RELEASES_DIR/$previous_tag/docker-compose.prod.yml" "$COMPOSE_FILE"
  fi
  if deploy_tag "$previous_tag" rollback; then
    log "Rollback succeeded"
  else
    log "Rollback failed; manual intervention is required"
    show_diagnostics
  fi
else
  log "No complete previous release is available for automatic rollback"
  compose stop backend >/dev/null 2>&1 || true
fi

# Repeated on purpose: the rollback attempt above emits a full diagnostics dump,
# and this is the line the operator needs after all of it has scrolled past.
report_recovery_options
die "deployment failed"
