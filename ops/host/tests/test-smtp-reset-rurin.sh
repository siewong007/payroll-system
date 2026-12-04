#!/usr/bin/env bash
# Lookup/send must not print the reset token or link, and must not send when
# the match is missing, ambiguous, or has no unfulfilled request.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

cat >"$tmp/docker" <<'STUB'
#!/usr/bin/env bash
set -eu
case "$1" in
  ps) echo payroll-db ;;
  exec)
    query=${!#}
    if grep -Eiq 'bank_account|ic_number|basic_salary|password_hash|passport_number|photo_url|token_hash|secret_hash|account_number|secret_encrypted|reset_token_hash' <<< "$query"; then
      # The mint path INSERTs reset_token_hash (a SHA-256 hex, not the raw
      # token). Allow that write; still reject SELECTing it back.
      if grep -qiE 'SELECT[[:space:]]+.*reset_token_hash' <<< "$query"; then
        exit 1
      fi
      if ! grep -q 'INSERT INTO password_reset_requests' <<< "$query"; then
        exit 1
      fi
    fi
    if grep -q 'smtp_reset_rurin_counts' <<< "$query"; then
      printf '%s\n' "$COUNTS_FIXTURE"
    elif grep -q 'smtp_reset_rurin_detail' <<< "$query"; then
      printf '%s\n' "$DETAIL_FIXTURE"
    elif grep -q 'INSERT INTO password_reset_requests' <<< "$query"; then
      printf '%s\n' "${MINT_FIXTURE:-ok}"
    else
      exit 1
    fi
    exit 0
    ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$tmp/docker"

cat >"$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$SMTP_RESET_MAIL_FIXTURE"; }
ho_log() { :; }
STUB
cp "$here/bin/smtp-reset-rurin.sh" "$tmp/smtp-reset-rurin.sh"
chmod +x "$tmp/smtp-reset-rurin.sh"

export PATH="$tmp:$PATH" SMTP_RESET_ALLOW_NONROOT=1
export SMTP_RESET_MAIL_FIXTURE="$tmp/private"
export SMTP_RESET_QUERY=rurin

# --- no match ---
COUNTS_FIXTURE=0 DETAIL_FIXTURE='' \
  bash "$tmp/smtp-reset-rurin.sh" >"$tmp/public" 2>&1
grep -Fxq 'match_count=0' "$tmp/public"
grep -Fxq 'sent=no' "$tmp/public"
grep -Fxq 'skip_reason=no_match' "$tmp/public"
if grep -Eq 'rst_|reset-password#token=' "$tmp/public" "$tmp/private"; then
  echo 'token leaked on no-match' >&2
  exit 1
fi

# --- two matches: do not send; full emails stay out of public output ---
COUNTS_FIXTURE=2 DETAIL_FIXTURE=$'11111111-1111-1111-1111-111111111111|rurin.one@example.test|Rurin One|employee|yes|Ekoway Hardware|1|0|expired\n22222222-2222-2222-2222-222222222222|rurin.two@example.test|Rurin Two|employee|yes|Salim Inn|1|0|approved' \
  bash "$tmp/smtp-reset-rurin.sh" >"$tmp/public" 2>&1
grep -Fxq 'match_count=2' "$tmp/public"
grep -Fxq 'skip_reason=multiple_matches' "$tmp/public"
grep -Fxq 'sent=no' "$tmp/public"
if grep -Fq 'rurin.one@example.test' "$tmp/public" || grep -Fq 'rurin.two@example.test' "$tmp/public"; then
  echo 'full email escaped to public output on multiple matches' >&2
  exit 1
fi
grep -Fq 'r***@example.test' "$tmp/private"

# --- unique match, no unfulfilled request: do not send ---
COUNTS_FIXTURE=1 DETAIL_FIXTURE='aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa|rurin@example.test|Rurin Example|employee|yes|Ekoway Hardware|0|1|completed' \
  bash "$tmp/smtp-reset-rurin.sh" >"$tmp/public" 2>&1
grep -Fxq 'match_count=1' "$tmp/public"
grep -Fxq 'login_email_masked=r***@example.test' "$tmp/public"
grep -Fxq 'company=Ekoway Hardware' "$tmp/public"
grep -Fxq 'roles=employee' "$tmp/public"
grep -Fxq 'skip_reason=no_unfulfilled_request' "$tmp/public"
grep -Fxq 'sent=no' "$tmp/public"
if grep -Fq 'rurin@example.test' "$tmp/public"; then
  echo 'full email escaped to public output' >&2
  exit 1
fi
grep -Fq 'login_email=rurin@example.test' "$tmp/private"

# --- unique active match with unfulfilled request: mint + skip send, no leak ---
mkdir -p "$tmp/app"
cat >"$tmp/app/secrets.env" <<'ENV'
SMTP_HOST=smtp.gmail.com
SMTP_PORT=587
SMTP_USERNAME=payrollmy996@gmail.com
SMTP_PASSWORD=AbcdefGhijkl1234
SMTP_FROM_EMAIL=payrollmy996@gmail.com
SMTP_FROM_NAME=PayrollMY
FRONTEND_URL=https://payrollmy.com
ENV
export SMTP_RESET_SECRETS_FILE="$tmp/app/secrets.env"
export SMTP_RESET_SKIP_DB=1 SMTP_RESET_SKIP_SEND=1
COUNTS_FIXTURE=1 DETAIL_FIXTURE='aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa|rurin@example.test|Rurin Example|employee|yes|Ekoway Hardware|2|0|expired' \
  bash "$tmp/smtp-reset-rurin.sh" >"$tmp/public" 2>&1
grep -Fxq 'match_count=1' "$tmp/public"
grep -Fxq 'login_email_masked=r***@example.test' "$tmp/public"
grep -Fxq 'unfulfilled_14d=2' "$tmp/public"
grep -Fxq 'sent=no' "$tmp/public"
grep -Fxq 'skip_reason=send_skipped' "$tmp/public"
grep -Fq 'expires_at_myt=' "$tmp/public"
if grep -Eq 'rst_|reset-password#token=' "$tmp/public" "$tmp/private"; then
  echo 'token or reset link leaked' >&2
  exit 1
fi
if grep -Fq 'AbcdefGhijkl1234' "$tmp/public" "$tmp/private"; then
  echo 'SMTP password leaked' >&2
  exit 1
fi
if grep -Fq 'rurin@example.test' "$tmp/public"; then
  echo 'full email escaped to public output on send path' >&2
  exit 1
fi
# Full login stays in the mailed report only (never the token).
grep -Fq 'login_email=rurin@example.test' "$tmp/private"

# --- DETAIL_SQL sanitizes pipe/newline delimiters and MINT_SQL safely quotes single quotes ---
grep -Fq "replace(replace(replace(coalesce(m.full_name" "$here/bin/smtp-reset-rurin.sh"
unset SMTP_RESET_SKIP_DB
COUNTS_FIXTURE=1 DETAIL_FIXTURE=$'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb|\'rurin@example.test|Rurin Quote|employee|yes|Ekoway Hardware|1|0|expired' MINT_FIXTURE=1 \
  bash "$tmp/smtp-reset-rurin.sh" >"$tmp/public" 2>&1
grep -Fxq 'match_count=1' "$tmp/public"
grep -Fxq "login_email_masked='***@example.test" "$tmp/public"
grep -Fq "login_email='rurin@example.test" "$tmp/private"

echo 'smtp-reset-rurin tests passed'
