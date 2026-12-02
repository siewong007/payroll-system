#!/usr/bin/env bash
# Read-only: whether the PayrollMY app SMTP mailer is configured, plus recent
# reset-mail activity. Public Actions output is set/unset flags, non-secret
# host/port/from values, and numeric counts. SMTP_PASSWORD and any other secret
# values are never printed (not even to the mailed report).
set -Eeuo pipefail
umask 077

tmpd=$(mktemp -d) || exit 1
trap 'rm -rf -- "$tmpd"' EXIT
out="$tmpd/report"
# The caller sends stdout/stderr to a public Actions log. Route probes and
# mailer chatter to the private report; use fd 3 for the fixed public summary.
exec 3>&1
exec >>"$out" 2>&1

# shellcheck source=lib.sh
source "$(dirname "$(readlink -f "$0")")/lib.sh"

die() { printf 'ERROR: %s\n' "$*" >&3; exit 1; }

SECRETS_FILE=${SMTP_STATUS_SECRETS_FILE:-/opt/payroll/secrets.env}

# Print the value of KEY from a KEY=VALUE env file without sourcing it (so the
# file cannot execute anything, and values never enter the shell via `set -a`).
# Supports an optional `export ` prefix and single- or double-quoted values.
# Prints nothing and returns 1 if the key is absent.
read_env_key() {
  local file=$1 key=$2
  [[ -f "$file" ]] || return 1
  awk -v key="$key" '
    BEGIN { found=0 }
    /^[[:space:]]*#/ { next }
    /^[[:space:]]*$/ { next }
    {
      line=$0
      sub(/\r$/, "", line)
      sub(/^[[:space:]]+/, "", line)
      sub(/^export[[:space:]]+/, "", line)
      if (index(line, key "=") != 1) next
      val=substr(line, length(key) + 2)
      if (val ~ /^".*"$/) val=substr(val, 2, length(val) - 2)
      else if (val ~ /^'\''.*'\''$/) val=substr(val, 2, length(val) - 2)
      print val
      found=1
      exit
    }
    END { if (!found) exit 1 }
  ' "$file"
}

flag() {
  local v=$1
  if [[ -n "$v" ]]; then printf 'set'; else printf 'unset'; fi
}

enabled() {
  local host=$1 from=$2
  if [[ -n "$host" && -n "$from" ]]; then printf 'yes'; else printf 'no'; fi
}

# Non-secret display: empty -> (unset). Values are truncated and have control
# characters stripped so a mis-pasted secret cannot dump a long blob.
show_public() {
  local v=$1
  if [[ -z "$v" ]]; then
    printf '(unset)'
    return
  fi
  v=${v//$'\n'/ }
  v=${v//$'\r'/ }
  if (( ${#v} > 80 )); then
    v="${v:0:80}…"
  fi
  printf '%s' "$v"
}

payroll_psql() {
  docker exec payroll-db sh -c \
    'psql -X -U "${POSTGRES_USER:-postgres}" -d "${POSTGRES_DB:-${POSTGRES_USER:-postgres}}" -At -F "|" -v ON_ERROR_STOP=1 -c "$0"' \
    "$1"
}

[[ $EUID -eq 0 || -n "${SMTP_STATUS_ALLOW_NONROOT:-}" ]] || die "must run as root"
command -v docker >/dev/null 2>&1 || die "docker unavailable"

# --- secrets.env (file on disk) ---
file_present=missing
host_file='' port_file='' user_file='' from_file='' name_file=''
pass_file_set='unset'
if [[ -f "$SECRETS_FILE" ]]; then
  file_present=found
  host_file=$(read_env_key "$SECRETS_FILE" SMTP_HOST || true)
  port_file=$(read_env_key "$SECRETS_FILE" SMTP_PORT || true)
  user_file=$(read_env_key "$SECRETS_FILE" SMTP_USERNAME || true)
  from_file=$(read_env_key "$SECRETS_FILE" SMTP_FROM_EMAIL || true)
  name_file=$(read_env_key "$SECRETS_FILE" SMTP_FROM_NAME || true)
  # Read the password only to test presence, then discard immediately.
  if pass_tmp=$(read_env_key "$SECRETS_FILE" SMTP_PASSWORD 2>/dev/null || true); then
    if [[ -n "$pass_tmp" ]]; then pass_file_set='set'; fi
  fi
  unset pass_tmp
fi

# --- live container env (what the running backend actually has) ---
container_present=missing
host_ctr='' port_ctr='' user_ctr='' from_ctr='' name_ctr=''
pass_ctr_set='unset'
if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-backend; then
  container_present=found
  docker inspect payroll-backend --format '{{range .Config.Env}}{{println .}}{{end}}' \
    >"$tmpd/ctr.env" 2>/dev/null || die "could not inspect payroll-backend env"
  host_ctr=$(read_env_key "$tmpd/ctr.env" SMTP_HOST || true)
  port_ctr=$(read_env_key "$tmpd/ctr.env" SMTP_PORT || true)
  user_ctr=$(read_env_key "$tmpd/ctr.env" SMTP_USERNAME || true)
  from_ctr=$(read_env_key "$tmpd/ctr.env" SMTP_FROM_EMAIL || true)
  name_ctr=$(read_env_key "$tmpd/ctr.env" SMTP_FROM_NAME || true)
  if pass_tmp=$(read_env_key "$tmpd/ctr.env" SMTP_PASSWORD 2>/dev/null || true); then
    if [[ -n "$pass_tmp" ]]; then pass_ctr_set='set'; fi
  fi
  unset pass_tmp
  rm -f -- "$tmpd/ctr.env"
fi

# Compare non-secret fields + password presence (never the password itself).
file_enabled=$(enabled "$host_file" "$from_file")
ctr_enabled=$(enabled "$host_ctr" "$from_ctr")
matches=n/a
if [[ "$file_present" == found && "$container_present" == found ]]; then
  if [[ "$host_file" == "$host_ctr" && "$port_file" == "$port_ctr" \
     && "$user_file" == "$user_ctr" && "$from_file" == "$from_ctr" \
     && "$name_file" == "$name_ctr" && "$pass_file_set" == "$pass_ctr_set" ]]; then
    matches=yes
  else
    matches=no
  fi
fi

# Prefer live container values for the "is it actually on?" answer.
if [[ "$container_present" == found ]]; then
  smtp_enabled=$ctr_enabled
  host_show=$host_ctr
  port_show=$port_ctr
  user_show=$user_ctr
  from_show=$from_ctr
  name_show=$name_ctr
  user_flag=$(flag "$user_ctr")
  pass_flag=$pass_ctr_set
else
  smtp_enabled=$file_enabled
  host_show=$host_file
  port_show=$port_file
  user_show=$user_file
  from_show=$from_file
  name_show=$name_file
  user_flag=$(flag "$user_file")
  pass_flag=$pass_file_set
fi

# --- logs (counts only; raw lines stay in the temp dir and are deleted) ---
skip_system=0 sent_system=0 fail_system=0 exhausted=0 logged_not_sent=0
init_fail=0 bad_from=0 forgot_http=0
log_ok=no
log_note='payroll-backend logs unavailable'
if [[ "$container_present" == found ]]; then
  if docker logs --since 336h payroll-backend >"$tmpd/blog" 2>"$tmpd/blog.err"; then
    log_ok=yes
    # 14 days or whatever the 10m x 3 json-file rotation still holds.
    log_note='docker logs --since 336h (14d, or less if rotation dropped older lines)'
    skip_system=$(grep -cF 'SMTP not configured, skipping system email' "$tmpd/blog" || true)
    sent_system=$(grep -cF 'System email sent' "$tmpd/blog" || true)
    fail_system=$(grep -cF 'System email attempt failed' "$tmpd/blog" || true)
    exhausted=$(grep -cF 'Exhausted retries sending system email' "$tmpd/blog" || true)
    logged_not_sent=$(grep -cF 'SMTP not configured, email logged but not sent' "$tmpd/blog" || true)
    init_fail=$(grep -cF 'Failed to initialize SMTP transport' "$tmpd/blog" || true)
    bad_from=$(grep -cF 'Invalid SMTP From address' "$tmpd/blog" || true)
    forgot_http=$(grep -cE 'uri=/api/auth/forgot-password|"uri":"/api/auth/forgot-password"' "$tmpd/blog" || true)
  else
    log_note='docker logs failed'
  fi
  rm -f -- "$tmpd/blog" "$tmpd/blog.err"
fi

# --- database counts (no recipient emails, tokens, or bodies) ---
reset_14d=0 reset_open=0 reset_done=0 reset_expired=0
audit_requested=0 audit_completed=0 audit_admin_link=0
email_logs_14d=0 email_logs_failed=0 email_logs_smtp_unset=0 email_logs_sent=0 email_logs_welcome=0
db_ok=no
if docker ps --format '{{.Names}}' 2>/dev/null | grep -qx payroll-db; then
  if counts=$(payroll_psql "
SELECT
  (SELECT count(*) FROM password_reset_requests WHERE requested_at >= now() - interval '14 days'),
  (SELECT count(*) FROM password_reset_requests WHERE requested_at >= now() - interval '14 days' AND status IN ('pending','approved') AND (reset_token_expires_at IS NULL OR reset_token_expires_at > now())),
  (SELECT count(*) FROM password_reset_requests WHERE requested_at >= now() - interval '14 days' AND status = 'completed'),
  (SELECT count(*) FROM password_reset_requests WHERE requested_at >= now() - interval '14 days' AND status = 'expired'),
  (SELECT count(*) FROM audit_logs WHERE action = 'password_reset_requested' AND created_at >= now() - interval '14 days'),
  (SELECT count(*) FROM audit_logs WHERE action = 'password_reset_completed' AND created_at >= now() - interval '14 days'),
  (SELECT count(*) FROM audit_logs WHERE action = 'password_reset_link_generated' AND created_at >= now() - interval '14 days'),
  (SELECT count(*) FROM email_logs WHERE created_at >= now() - interval '14 days'),
  (SELECT count(*) FROM email_logs WHERE created_at >= now() - interval '14 days' AND status = 'failed'),
  (SELECT count(*) FROM email_logs WHERE created_at >= now() - interval '14 days' AND error_message = 'SMTP not configured'),
  (SELECT count(*) FROM email_logs WHERE created_at >= now() - interval '14 days' AND status = 'sent'),
  (SELECT count(*) FROM email_logs WHERE created_at >= now() - interval '14 days' AND letter_type = 'welcome')
" 2>/dev/null) && [[ "$counts" =~ ^[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+\|[0-9]+$ ]]; then
    db_ok=yes
    IFS='|' read -r reset_14d reset_open reset_done reset_expired \
      audit_requested audit_completed audit_admin_link \
      email_logs_14d email_logs_failed email_logs_smtp_unset email_logs_sent email_logs_welcome \
      <<<"$counts"
  fi
fi

# --- host postfix/Gmail relay (ops alerts; separate from the app mailer) ---
relayhost='(postconf unavailable)'
sasl_present=no
if command -v postconf >/dev/null 2>&1; then
  relayhost=$(postconf -h relayhost 2>/dev/null || echo '(error)')
  # Do not print sasl passwords. Presence and mode only.
  if [[ -e /etc/postfix/sasl_passwd ]]; then
    sasl_present="yes mode=$(stat -c %a /etc/postfix/sasl_passwd 2>/dev/null || echo '?')"
  fi
fi

{
  echo '===== PayrollMY app SMTP (read-only) ====='
  echo "secrets.env: $file_present"
  echo "payroll-backend container: $container_present"
  echo "smtp_enabled (host AND from address): live=$smtp_enabled file=$file_enabled container=$ctr_enabled"
  echo "container_matches_secrets_file: $matches"
  echo
  echo '--- secrets.env ---'
  echo "SMTP_HOST=$(show_public "$host_file")  [$(flag "$host_file")]"
  echo "SMTP_PORT=$(show_public "$port_file")  [$(flag "$port_file")]"
  echo "SMTP_USERNAME=$(show_public "$user_file")  [$(flag "$user_file")]"
  echo "SMTP_PASSWORD: $pass_file_set  (value never printed)"
  echo "SMTP_FROM_EMAIL=$(show_public "$from_file")  [$(flag "$from_file")]"
  echo "SMTP_FROM_NAME=$(show_public "$name_file")  [$(flag "$name_file")]"
  echo
  echo '--- payroll-backend container ---'
  echo "SMTP_HOST=$(show_public "$host_ctr")  [$(flag "$host_ctr")]"
  echo "SMTP_PORT=$(show_public "$port_ctr")  [$(flag "$port_ctr")]"
  echo "SMTP_USERNAME=$(show_public "$user_ctr")  [$(flag "$user_ctr")]"
  echo "SMTP_PASSWORD: $pass_ctr_set  (value never printed)"
  echo "SMTP_FROM_EMAIL=$(show_public "$from_ctr")  [$(flag "$from_ctr")]"
  echo "SMTP_FROM_NAME=$(show_public "$name_ctr")  [$(flag "$name_ctr")]"
  echo
  echo '===== Recent activity (last 14 days, or shorter if logs rotated) ====='
  echo "logs: $log_ok ($log_note)"
  echo "smtp_not_configured_skipped_system_emails=$skip_system"
  echo "system_emails_sent=$sent_system"
  echo "system_email_attempts_failed=$fail_system"
  echo "system_email_retries_exhausted=$exhausted"
  echo "letters_logged_but_not_sent_smtp_unset=$logged_not_sent"
  echo "smtp_transport_init_failures=$init_fail"
  echo "invalid_smtp_from=$bad_from"
  echo "forgot_password_http_log_lines=$forgot_http"
  echo
  echo "database: $db_ok"
  echo "password_reset_requests_14d=$reset_14d open=$reset_open completed=$reset_done expired=$reset_expired"
  echo "audit_password_reset_requested_14d=$audit_requested"
  echo "audit_password_reset_completed_14d=$audit_completed"
  echo "audit_admin_reset_link_generated_14d=$audit_admin_link"
  echo "email_logs_14d=$email_logs_14d failed=$email_logs_failed smtp_not_configured=$email_logs_smtp_unset sent=$email_logs_sent welcome=$email_logs_welcome"
  echo
  echo '===== Host ops alert relay (not the app mailer) ====='
  echo "postfix_relayhost=$(show_public "$relayhost")"
  echo "postfix_sasl_passwd: $sasl_present"
  echo
  echo 'Nothing was changed.'
} >>"$out" 2>&1

# Default the mail helper if tests stub it out by omitting lib functions.
if declare -F ho_mail_rich >/dev/null 2>&1; then
  ho_mail_rich \
    "PayrollMY SMTP mailer status" \
    "info" \
    "PayrollMY SMTP mailer status" \
    "Read-only check of the app SMTP mailer used for forgot-password emails. Password values are not included. Nothing was changed. Public Actions output has set/unset flags, non-secret host/port/from values, and counts." \
    "" "" "$out"
fi

# Public summary: no password values.
printf 'secrets_file=%s\ncontainer=%s\nsmtp_enabled=%s\nfile_smtp_enabled=%s\ncontainer_smtp_enabled=%s\ncontainer_matches_file=%s\n' \
  "$file_present" "$container_present" "$smtp_enabled" "$file_enabled" "$ctr_enabled" "$matches" >&3
printf 'smtp_host=%s\nsmtp_port=%s\nsmtp_from_email=%s\nsmtp_from_name=%s\nsmtp_username=%s\nsmtp_username_set=%s\nsmtp_password=%s\n' \
  "$(show_public "$host_show")" "$(show_public "$port_show")" "$(show_public "$from_show")" \
  "$(show_public "$name_show")" "$(show_public "$user_show")" "$user_flag" "$pass_flag" >&3
printf 'log_ok=%s\nsmtp_not_configured_skips=%s\nsystem_emails_sent=%s\nsystem_email_failures=%s\nsystem_email_exhausted=%s\nletters_logged_not_sent=%s\nforgot_password_http_lines=%s\n' \
  "$log_ok" "$skip_system" "$sent_system" "$fail_system" "$exhausted" "$logged_not_sent" "$forgot_http" >&3
printf 'db_ok=%s\nreset_requests_14d=%s\nreset_open=%s\nreset_completed_14d=%s\naudit_reset_requested_14d=%s\naudit_reset_completed_14d=%s\naudit_admin_links_14d=%s\nemail_logs_smtp_not_configured_14d=%s\nemail_logs_sent_14d=%s\n' \
  "$db_ok" "$reset_14d" "$reset_open" "$reset_done" "$audit_requested" "$audit_completed" "$audit_admin_link" "$email_logs_smtp_unset" "$email_logs_sent" >&3
printf 'postfix_relayhost=%s\npostfix_sasl_passwd=%s\nreport_mailed=yes\n' \
  "$(show_public "$relayhost")" "$sasl_present" >&3
exit 0
