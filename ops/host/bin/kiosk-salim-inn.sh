#!/usr/bin/env bash
# One-off: ensure Salim Inn has an active "Salim Inn Front Desk" kiosk
# credential, using the same mint rules as
# attendance_service::create_kiosk_credential (64 hex chars, lowercase
# SHA-256 hash, 8-char prefix, audit row). Does not un-revoke older
# sample kiosks, and does not change geofence or attendance records.
#
# Run by .github/workflows/host-ops.yml (mode=kiosk-salim-inn).
# Output lands in a PUBLIC Actions log: company, label, created/reused,
# mint status and an RSA-OAEP ciphertext of the display URL. Never the
# plaintext secret, URL, token prefix, IDs, or file paths.
set -Eeuo pipefail
umask 077

COMPANY_NAME='Salim Inn'
KIOSK_LABEL='Salim Inn Front Desk'
DEFAULT_FRONTEND_URL='https://payrollmy.com'
DEFAULT_API_URL='https://api.payrollmy.com'
SECRET_FILE=${SECRET_FILE:-/root/private/salim-inn-kiosk-link.txt}
WRAP_PUB=${WRAP_PUB:-}

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

sha256_hex() {
  printf '%s' "$1" | sha256sum | awk '{print $1}'
}

make_secret() {
  openssl rand -hex 32
}

token_prefix_of() {
  sha256_hex "$1" | cut -c1-8
}

public_url_of() {
  local base=${1:?} secret=${2:?}
  printf '%s/kiosk#%s' "${base%/}" "$secret"
}

# Resolve the wrap public key: env override, then the bundle the
# installer shipped, then a checkout-relative path for unit tests.
default_wrap_pub() {
  local here bundle
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  if [[ -n "${BUNDLE:-}" && -f "$BUNDLE/conf/salim-inn-kiosk-wrap.pub" ]]; then
    printf '%s\n' "$BUNDLE/conf/salim-inn-kiosk-wrap.pub"
    return
  fi
  bundle=$(cd "$here/.." && pwd)
  if [[ -f "$bundle/conf/salim-inn-kiosk-wrap.pub" ]]; then
    printf '%s\n' "$bundle/conf/salim-inn-kiosk-wrap.pub"
    return
  fi
  die "wrap public key not found"
}

wrap_url() {
  local url=${1:?} pub=${2:?}
  [[ -f "$pub" ]] || die "wrap public key missing"
  (
    local work b64
    umask 077
    work=$(mktemp -d) || die "mktemp failed"
    trap 'rm -rf -- "$work"' EXIT
    printf '%s' "$url" > "$work/plain.txt"
    openssl pkeyutl -encrypt -pubin -inkey "$pub" \
      -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256 \
      -in "$work/plain.txt" -out "$work/cipher.bin" || die "url wrap failed"
    b64=$(base64 -w0 < "$work/cipher.bin" 2>/dev/null || base64 < "$work/cipher.bin" | tr -d '\n')
    printf 'WRAP:v1:%s\n' "$b64"
  )
}

# ── the rest of this file talks to the host and is skipped by unit tests ──

payroll_psql() {
  # $1 = SQL. No secrets here: callers pass hashes and ids only.
  docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -v ON_ERROR_STOP=1 -c "$0"' \
    "$1"
}

discover_frontend_url() {
  local name url
  while IFS= read -r name; do
    [[ -n "$name" ]] || continue
    url=$(docker exec "$name" printenv FRONTEND_URL 2>/dev/null || true)
    if [[ -n "$url" ]]; then
      printf '%s\n' "$url"
      return
    fi
  done < <(docker ps --format '{{.Names}}' | grep -E '^payroll' || true)
  printf '%s\n' "$DEFAULT_FRONTEND_URL"
}

discover_api_url() {
  local name url
  while IFS= read -r name; do
    [[ -n "$name" ]] || continue
    url=$(docker exec "$name" printenv API_PUBLIC_URL 2>/dev/null || true)
    if [[ -n "$url" ]]; then
      printf '%s\n' "$url"
      return
    fi
  done < <(docker ps --format '{{.Names}}' | grep -E '^payroll' || true)
  printf '%s\n' "$DEFAULT_API_URL"
}

write_secret_file() {
  local path=${1:?} url=${2:?} credential_id=${3:?} created_at=${4:?} company=${5:?} label=${6:?}
  mkdir -p "$(dirname "$path")"
  chmod 700 "$(dirname "$path")"
  cat > "$path" <<EOF
# $label
# company: $company
# credential_id: $credential_id
# created_at: $created_at
# The fragment after # is the kiosk secret. Treat this file like a password.
$url
EOF
  chmod 600 "$path"
}

read_secret_file() {
  # Prints: credential_id<TAB>url
  local path=${1:?} id url
  [[ -f "$path" ]] || return 1
  id=$(awk -F': ' '/^# credential_id:/{print $2; exit}' "$path")
  url=$(awk '/^https:\/\//{print; exit}' "$path")
  [[ -n "$id" && -n "$url" ]] || return 1
  printf '%s\t%s\n' "$id" "$url"
}

mint_qr() {
  # Reads the display URL, posts to /api/attendance/kiosk/qr, prints
  # "http=<code> ttl=<n-or-none>". Never prints the secret or token.
  local url=${1:?} api=${2:?} secret hdr resp code ttl
  secret=${url##*#}
  [[ -n "$secret" && "$secret" != "$url" ]] || die "display url has no secret fragment"
  hdr=$(mktemp)
  resp=$(mktemp)
  printf 'Authorization: Kiosk %s\n' "$secret" > "$hdr"
  code=$(curl -sS -o "$resp" -w '%{http_code}' --max-time 20 \
    -X POST "${api%/}/api/attendance/kiosk/qr" -H @"$hdr" || true)
  rm -f "$hdr"
  ttl=none
  if [[ "$code" == "200" ]] && command -v python3 >/dev/null 2>&1; then
    ttl=$(python3 -c 'import json,sys
try:
    d=json.load(sys.stdin)
    v=d.get("ttl_seconds", d.get("ttlSeconds",""))
    print(v if v!="" else "none")
except Exception:
    print("none")' < "$resp" 2>/dev/null || echo none)
  fi
  rm -f "$resp"
  printf 'http=%s ttl=%s\n' "$code" "$ttl"
  [[ "$code" == "200" ]] || die "kiosk QR mint failed (HTTP $code)"
}

main() {
  [[ $EUID -eq 0 || -n "${KIOSK_ALLOW_NONROOT:-}" ]] || die "must run as root"
  command -v docker >/dev/null 2>&1 || die "docker missing"
  command -v openssl >/dev/null 2>&1 || die "openssl missing"
  command -v curl >/dev/null 2>&1 || die "curl missing"
  docker ps --format '{{.Names}}' | grep -qx payroll-db || die "payroll-db container not running"

  local wrap_pub company_id geofence existing_id created_by
  local state credential_id created_at url mint frontend api token_company
  wrap_pub=${WRAP_PUB:-$(default_wrap_pub)}

  local company_row
  company_row=$(payroll_psql "SELECT id::text || E'\\t' || geofence_mode FROM companies WHERE lower(name) = lower('${COMPANY_NAME//\'/\'\'}')")
  local n
  n=$(printf '%s\n' "$company_row" | grep -c . || true)
  [[ "$n" == "1" ]] || die "expected exactly one company named $COMPANY_NAME (found ${n:-0})"
  company_id=${company_row%%$'\t'*}
  geofence=${company_row#*$'\t'}
  [[ -n "$company_id" && -n "$geofence" ]] || die "could not read company row"

  existing_id=$(payroll_psql "SELECT id::text FROM attendance_kiosk_credentials WHERE company_id = '$company_id'::uuid AND label = '${KIOSK_LABEL//\'/\'\'}' AND revoked_at IS NULL ORDER BY created_at DESC LIMIT 1") || existing_id=

  if [[ -n "$existing_id" ]]; then
    local file_id file_url
    if ! IFS=$'\t' read -r file_id file_url < <(read_secret_file "$SECRET_FILE"); then
      die "an active $KIOSK_LABEL kiosk already exists, but the saved display link is missing; will not create a second one or un-revoke others"
    fi
    [[ "$file_id" == "$existing_id" ]] || die "saved display link is for a different credential than the active $KIOSK_LABEL kiosk"
    state=reused
    credential_id=$existing_id
    url=$file_url
    created_at=$(payroll_psql "SELECT created_at::text FROM attendance_kiosk_credentials WHERE id = '$credential_id'::uuid")
  else
    created_by=$(payroll_psql "
      SELECT u.id::text
      FROM users u
      WHERE u.deleted_at IS NULL AND u.is_active IS TRUE
        AND (
          (u.company_id = '$company_id'::uuid AND u.roles && ARRAY['admin','manager','super_admin']::varchar[])
          OR ('super_admin' = ANY(u.roles))
        )
      ORDER BY
        CASE WHEN u.company_id = '$company_id'::uuid THEN 0 ELSE 1 END,
        CASE WHEN 'super_admin' = ANY(u.roles) THEN 0
             WHEN 'admin' = ANY(u.roles) THEN 1
             ELSE 2 END,
        u.created_at
      LIMIT 1")
    [[ -n "$created_by" ]] || die "no active admin, manager, or super_admin to record as created_by"

    local secret hash prefix sql_file
    secret=$(make_secret)
    [[ ${#secret} == 64 ]] || die "secret generation produced unexpected length"
    hash=$(sha256_hex "$secret")
    prefix=$(token_prefix_of "$secret")
    frontend=$(discover_frontend_url)
    url=$(public_url_of "$frontend" "$secret")

    sql_file=$(mktemp)
    cat > "$sql_file" <<SQL
BEGIN;
WITH ins AS (
  INSERT INTO attendance_kiosk_credentials
    (company_id, label, token_hash, token_prefix, created_by)
  VALUES
    ('$company_id'::uuid, '${KIOSK_LABEL//\'/\'\'}', '$hash', '$prefix', '$created_by'::uuid)
  RETURNING id, created_at, company_id, label, token_prefix
)
, aud AS (
  INSERT INTO audit_logs
    (company_id, user_id, action, entity_type, entity_id, old_values, new_values, description, user_agent)
  SELECT
    ins.company_id,
    '$created_by'::uuid,
    'create',
    'attendance_kiosk_credential',
    ins.id,
    NULL,
    jsonb_build_object(
      'id', ins.id,
      'company_id', ins.company_id,
      'label', ins.label,
      'token_prefix', ins.token_prefix
    ),
    'Attendance kiosk credential created',
    'host-ops/kiosk-salim-inn'
  FROM ins
  RETURNING 1
)
SELECT ins.id::text || E'\\t' || ins.created_at::text FROM ins, aud;
COMMIT;
SQL
    local insert_row
    insert_row=$(docker exec -i payroll-db sh -c \
      'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -v ON_ERROR_STOP=1 -f -' \
      < "$sql_file") || { rm -f "$sql_file"; die "kiosk insert failed"; }
    rm -f "$sql_file"
    # psql may also print BEGIN/COMMIT when not fully -At on a script; keep the last tab-separated line
    insert_row=$(printf '%s\n' "$insert_row" | awk -F'\t' 'NF==2 {line=$0} END {print line}')
    credential_id=${insert_row%%$'\t'*}
    created_at=${insert_row#*$'\t'}
    [[ -n "$credential_id" && -n "$created_at" ]] || die "kiosk insert returned no id"
    write_secret_file "$SECRET_FILE" "$url" "$credential_id" "$created_at" "$COMPANY_NAME" "$KIOSK_LABEL"
    # drop secret from this shell as soon as the file is written
    unset secret hash prefix
    state=created
  fi

  frontend=${frontend:-$(discover_frontend_url)}
  api=$(discover_api_url)
  mint=$(mint_qr "$url" "$api")

  token_company=$(payroll_psql "
    SELECT c.name
    FROM attendance_qr_tokens t
    JOIN companies c ON c.id = t.company_id
    WHERE t.kiosk_credential_id = '$credential_id'::uuid
    ORDER BY t.created_at DESC
    LIMIT 1") || token_company=
  [[ "$token_company" == "$COMPANY_NAME" ]] || die "minted QR token was not scoped to $COMPANY_NAME"

  log "kiosk: $COMPANY_NAME / $KIOSK_LABEL"
  log "state: $state"
  log "geofence: $geofence (unchanged)"
  log "mint: $mint company=$token_company"
  wrap_url "$url" "$wrap_pub"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
