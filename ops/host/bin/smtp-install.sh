#!/usr/bin/env bash
# One-off: write PayrollMY app SMTP settings from the incoming host-ops bundle
# into /opt/payroll/secrets.env and recreate payroll-backend. Other env
# entries are preserved. Secrets are never echoed and are not installed into
# /opt/host-ops (they live in the incoming bundle only).
set -Eeuo pipefail
umask 077

tmpd=$(mktemp -d) || exit 1
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
exec 3>&1
exec >>"$out" 2>&1

# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

SECRETS_FILE=${SMTP_INSTALL_SECRETS_FILE:-/opt/payroll/secrets.env}
APP_DIR=${SMTP_INSTALL_APP_DIR:-/opt/payroll}
COMPOSE_FILE=${SMTP_INSTALL_COMPOSE_FILE:-$APP_DIR/docker-compose.prod.yml}
CURRENT_TAG_FILE=${SMTP_INSTALL_TAG_FILE:-$APP_DIR/current-tag}
BACKUP_FILE=${SMTP_INSTALL_BACKUP_FILE:-$APP_DIR/secrets.env.pre-smtp-install}

bundle_secret() {
  local name=$1
  if [[ -n "${BUNDLE:-}" && -s "$BUNDLE/secrets/$name" ]]; then
    printf '%s\n' "$BUNDLE/secrets/$name"
    return 0
  fi
  return 1
}

read_secret_file() {
  local f=$1
  [[ -f "$f" ]] || return 1
  # Trim a single trailing newline and all internal whitespace (app passwords
  # are often copied with spaces every four characters).
  python3 -c '
import sys
p = sys.argv[1]
with open(p, "rb") as fh:
    raw = fh.read()
text = raw.decode("utf-8", "replace").strip()
sys.stdout.write("".join(text.split()))
' "$f"
}

read_from_name_file() {
  local f=$1
  [[ -f "$f" ]] || return 1
  python3 -c '
import sys
with open(sys.argv[1], "rb") as fh:
    raw = fh.read()
text = raw.decode("utf-8", "replace").strip()
if any(ord(c) < 32 or ord(c) == 127 for c in text):
    sys.exit(1)
sys.stdout.write(text)
' "$f"
}

[[ $EUID -eq 0 || -n "${SMTP_INSTALL_ALLOW_NONROOT:-}" ]] || die "must run as root"

host_path=$(bundle_secret SMTP_HOST) || die "missing bundle secret SMTP_HOST"
port_path=$(bundle_secret SMTP_PORT) || die "missing bundle secret SMTP_PORT"
user_path=$(bundle_secret SMTP_USERNAME) || die "missing bundle secret SMTP_USERNAME"
pass_path=$(bundle_secret SMTP_PASSWORD) || die "missing bundle secret SMTP_PASSWORD"
from_path=$(bundle_secret SMTP_FROM_EMAIL) || die "missing bundle secret SMTP_FROM_EMAIL"
name_path=$(bundle_secret SMTP_FROM_NAME) || die "missing bundle secret SMTP_FROM_NAME"

host=$(read_secret_file "$host_path")
port=$(read_secret_file "$port_path")
user=$(read_secret_file "$user_path")
from=$(read_secret_file "$from_path")
name=$(read_from_name_file "$name_path") || die "SMTP_FROM_NAME contains invalid characters"
# Keep the password only in a 0600 file under tmpd, never in a printed variable path.
umask 077
read_secret_file "$pass_path" >"$tmpd/password"
chmod 0600 "$tmpd/password"
pass_len=$(wc -c <"$tmpd/password" | tr -d ' ')

[[ "$host" == "smtp.gmail.com" ]] || die "SMTP_HOST must be smtp.gmail.com"
[[ "$port" == "587" ]] || die "SMTP_PORT must be 587"
[[ "$user" == "$from" ]] || die "SMTP_USERNAME and SMTP_FROM_EMAIL must match"
[[ "$from" =~ ^[A-Za-z0-9._%+-]+@gmail\.com$ ]] || die "SMTP_FROM_EMAIL must be a gmail.com address"
[[ "$name" =~ ^[A-Za-z0-9\ ._-]{1,80}$ ]] || die "SMTP_FROM_NAME contains invalid characters or length"
[[ "$pass_len" == "16" ]] || die "SMTP_PASSWORD must be 16 characters after removing spaces"
python3 -c 'import sys; v=open(sys.argv[1]).read(); sys.exit(0 if v.isalnum() else 1)' "$tmpd/password" \
  || die "SMTP_PASSWORD must be alphanumeric after removing spaces"

# Pre-flight AUTH on this host (the one that will send). No mail is sent.
auth_precheck=skipped
if [[ -z "${SMTP_INSTALL_SKIP_AUTH:-}" ]]; then
  command -v python3 >/dev/null 2>&1 || die "python3 is required for the SMTP AUTH precheck"
  if python3 - "$from" "$tmpd/password" <<'PY'
import smtplib, ssl, sys
user = sys.argv[1]
password = open(sys.argv[2], encoding="utf-8").read()
ctx = ssl.create_default_context()
try:
    with smtplib.SMTP("smtp.gmail.com", 587, timeout=25) as smtp:
        smtp.ehlo("payrollmy-smtp-install")
        smtp.starttls(context=ctx)
        smtp.ehlo("payrollmy-smtp-install")
        smtp.login(user, password)
except smtplib.SMTPAuthenticationError as e:
    print(f"AUTH rejected smtp_code={e.smtp_code}", file=sys.stderr)
    sys.exit(2)
except Exception as e:
    print(f"{type(e).__name__}", file=sys.stderr)
    sys.exit(1)
sys.exit(0)
PY
  then
    auth_precheck=ok
  else
    die "SMTP AUTH precheck failed for $from (no mail sent; secrets.env not changed)"
  fi
fi

[[ -f "$SECRETS_FILE" ]] || die "secrets.env is missing"
if [[ -z "${SMTP_INSTALL_SKIP_RECREATE:-}" && -e "$APP_DIR/deploy.lock" ]] && ! flock -n "$APP_DIR/deploy.lock" -c true; then
  die "a payroll deploy is running (deploy.lock is held); secrets.env not changed"
fi
# Backup the pre-change file once. Do not overwrite an existing backup: a
# later run would otherwise copy the already-installed app password into it.
if [[ -z "${SMTP_INSTALL_SKIP_BACKUP:-}" && ! -e "$BACKUP_FILE" ]]; then
  install -m 0600 "$SECRETS_FILE" "$BACKUP_FILE"
fi

# Upsert SMTP_* keys; preserve every other line. Password is read from the
# side file so it never appears in this process's argv.
python3 - "$SECRETS_FILE" "$tmpd/secrets.new" "$tmpd/password" "$host" "$port" "$user" "$from" "$name" <<'PY'
import sys
from pathlib import Path

src, dest, pw_path, host, port, user, from_email, from_name = sys.argv[1:9]
password = Path(pw_path).read_text(encoding="utf-8")
def format_env_value(val: str) -> str:
    if any(ch.isspace() for ch in val):
        return f'"{val}"'
    return val

values = {
    "SMTP_HOST": host,
    "SMTP_PORT": port,
    "SMTP_USERNAME": user,
    "SMTP_PASSWORD": password,
    "SMTP_FROM_EMAIL": from_email,
    "SMTP_FROM_NAME": format_env_value(from_name),
}
order = list(values.keys())
text = Path(src).read_text(encoding="utf-8")
if not text.endswith("\n") and text:
    text += "\n"
lines = text.splitlines(keepends=True)
seen = set()
out = []
for line in lines:
    raw = line.strip("\n")
    stripped = raw.strip()
    if stripped.startswith("export "):
        body = stripped[len("export "):]
        prefix = "export "
    else:
        body = stripped
        prefix = ""
    key = None
    if body and not body.startswith("#") and "=" in body:
        key = body.split("=", 1)[0].strip()
    if key in values:
        out.append(f"{prefix}{key}={values[key]}\n")
        seen.add(key)
    else:
        out.append(line if line.endswith("\n") else line + "\n")
missing = [k for k in order if k not in seen]
if missing:
    if out and out[-1].strip():
        out.append("\n")
    out.append("# App SMTP mailer (Gmail), added by host-ops smtp-install.\n")
    for k in missing:
        out.append(f"{k}={values[k]}\n")
Path(dest).write_text("".join(out), encoding="utf-8")
PY
chmod 0600 "$tmpd/secrets.new"
# Confirm the upsert wrote the expected non-secret values and a 16-char password
# without printing the password.
python3 - "$tmpd/secrets.new" "$from" "$tmpd/password" <<'PY' || die "secrets.env upsert did not validate"
import sys
from pathlib import Path
path, expect_from, pw_path = sys.argv[1:4]
password = Path(pw_path).read_text(encoding="utf-8")
vals = {}
for line in Path(path).read_text(encoding="utf-8").splitlines():
    s = line.strip()
    if s.startswith("export "):
        s = s[len("export "):]
    if not s or s.startswith("#") or "=" not in s:
        continue
    k, v = s.split("=", 1)
    if len(v) >= 2 and v[0] == v[-1] and v[0] in ('"', "'"):
        v = v[1:-1]
    vals[k] = v
assert vals.get("SMTP_HOST") == "smtp.gmail.com"
assert vals.get("SMTP_PORT") == "587"
assert vals.get("SMTP_USERNAME") == expect_from
assert vals.get("SMTP_FROM_EMAIL") == expect_from
assert vals.get("SMTP_FROM_NAME")
assert vals.get("SMTP_PASSWORD") == password
sys.exit(0)
PY
mv "$tmpd/secrets.new" "$SECRETS_FILE"
chmod 0600 "$SECRETS_FILE"
secrets_mode=$(stat -c %a "$SECRETS_FILE")

backend_recreated=skipped
backend_health=n/a
image_tag=n/a
if [[ -z "${SMTP_INSTALL_SKIP_RECREATE:-}" ]]; then
  command -v docker >/dev/null 2>&1 || die "docker unavailable"
  [[ -f "$COMPOSE_FILE" ]] || die "compose file missing"
  if [[ -s "$CURRENT_TAG_FILE" ]]; then
    image_tag=$(tr -d '[:space:]' <"$CURRENT_TAG_FILE")
  else
    image_tag=$(docker inspect payroll-backend --format '{{.Config.Image}}' 2>/dev/null | sed 's/^payroll-backend://')
  fi
  [[ -n "$image_tag" && "$image_tag" != "n/a" ]] || die "could not determine IMAGE_TAG"
  # deploy.sh keeps this file around and holds an flock on it only while a
  # deploy is actually running. Presence of the file is not a live deploy.
  if [[ -e "$APP_DIR/deploy.lock" ]] && ! flock -n "$APP_DIR/deploy.lock" -c true; then
    die "a payroll deploy is running (deploy.lock is held); not recreating the backend"
  fi
  # Pass secrets.env via Docker Compose --env-file instead of sourcing into root shell.
  IMAGE_TAG="$image_tag" docker compose --env-file "$SECRETS_FILE" --project-name payroll --file "$COMPOSE_FILE" \
    up --detach --no-deps --force-recreate backend
  backend_recreated=yes
  deadline=$((SECONDS + 180))
  backend_health=unknown
  while (( SECONDS < deadline )); do
    backend_health=$(docker inspect --format '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' payroll-backend 2>/dev/null || echo missing)
    case "$backend_health" in
      healthy) break ;;
      exited|dead|unhealthy) die "payroll-backend entered state: $backend_health after recreate" ;;
    esac
    sleep 3
  done
  [[ "$backend_health" == "healthy" ]] || die "payroll-backend did not become healthy (last state: $backend_health)"
  ready=$(curl -fsS --max-time 10 http://127.0.0.1:8080/api/health/ready) \
    || die "host readiness probe failed after SMTP install"
  grep -Eq '"status"[[:space:]]*:[[:space:]]*"(ready|degraded)"' <<<"$ready" \
    || die "unexpected readiness body after SMTP install"
fi

rm -f -- "$tmpd/password"

{
  echo '===== PayrollMY SMTP install ====='
  echo "from=$from"
  echo "host=$host port=$port name=$name"
  echo "username=$user"
  echo "password=set (length $pass_len, value never printed)"
  echo "auth_precheck=$auth_precheck"
  echo "secrets_file_mode=$secrets_mode"
  echo "backup_written=$([ -f "$BACKUP_FILE" ] && echo yes || echo no)"
  echo "backend_recreated=$backend_recreated"
  echo "backend_health=$backend_health"
  echo "image_tag=${image_tag:0:12}"
  echo 'SMTP_PASSWORD was not copied to /opt/host-ops and will not be needed as a GitHub secret after this write (deploy.sh sources secrets.env).'
} >>"$out" 2>&1

if declare -F ho_mail_rich >/dev/null 2>&1; then
  ho_mail_rich \
    "PayrollMY SMTP mailer installed" \
    "info" \
    "PayrollMY SMTP mailer installed" \
    "One-off write of Gmail SMTP settings into secrets.env and backend recreate. The app password is not included in this mail. Public Actions output has the From address and set/unset flags only." \
    "" "" "$out"
fi

printf 'smtp_install=ok\nsmtp_host=%s\nsmtp_port=%s\nsmtp_from_email=%s\nsmtp_from_name=%s\nsmtp_username=%s\nsmtp_password=set\nauth_precheck=%s\nsecrets_file_mode=%s\nbackend_recreated=%s\nbackend_health=%s\nreport_mailed=yes\n' \
  "$host" "$port" "$from" "$name" "$user" "$auth_precheck" "$secrets_mode" "$backend_recreated" "$backend_health" >&3
exit 0
