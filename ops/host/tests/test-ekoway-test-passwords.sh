#!/usr/bin/env bash
# Hash-file validation and public-output privacy for the password apply mode.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

# Valid cost-12 bcrypt shape (not a real production hash).
VALID_HASH='$2b$12$XXXXXXXXXXXXXXXXXXXXX.YYYYYYYYYYYYYYYYYYYYYYYYYYYYYYY'
# The 53-char alphabet part below is exactly 53 dots/letters after $2b$12$.
VALID_HASH='$2b$12$0123456789012345678901uabcdefghijkmnopqrstuvwxyzABCDE'

cat > "$tmp/lib.sh" <<'STUB'
ho_mail_rich() { cp -- "$7" "$EKOWAY_PW_MAIL_FIXTURE"; }
ho_log() { :; }
STUB

cp "$here/bin/ekoway-test-passwords.sh" "$tmp/ekoway-test-passwords.sh"
chmod +x "$tmp/ekoway-test-passwords.sh"
export EKOWAY_USERS_ALLOW_NONROOT=1
export EKOWAY_PW_MAIL_FIXTURE="$tmp/private"

# Missing secret
if HASHES_FILE="$tmp/missing" bash "$tmp/ekoway-test-passwords.sh" > "$tmp/public" 2>&1; then
  echo 'missing secret should fail' >&2
  exit 1
fi
printf '%s\n' 'ERROR: password hash secret missing' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"

# Empty secret
: > "$tmp/hashes"
if HASHES_FILE="$tmp/hashes" bash "$tmp/ekoway-test-passwords.sh" > "$tmp/public" 2>&1; then
  echo 'empty secret should fail' >&2
  exit 1
fi
printf '%s\n' 'ERROR: password hash secret is empty' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"

# Invalid hash
printf 'staff.one@example.test\tnot-a-hash\n' > "$tmp/hashes"
if HASHES_FILE="$tmp/hashes" bash "$tmp/ekoway-test-passwords.sh" > "$tmp/public" 2>&1; then
  echo 'invalid hash should fail' >&2
  exit 1
fi
printf '%s\n' 'ERROR: password hash secret has an invalid hash' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"
if grep -Fq 'not-a-hash' "$tmp/public"; then
  echo 'Invalid hash escaped to public output' >&2
  exit 1
fi
if grep -Fq 'staff.one@example.test' "$tmp/public"; then
  echo 'Login name escaped to public output on invalid hash' >&2
  exit 1
fi

# Duplicate login
printf 'staff.one@example.test\t%s\nstaff.one@example.test\t%s\n' "$VALID_HASH" "$VALID_HASH" > "$tmp/hashes"
if HASHES_FILE="$tmp/hashes" bash "$tmp/ekoway-test-passwords.sh" > "$tmp/public" 2>&1; then
  echo 'duplicate login should fail' >&2
  exit 1
fi
printf '%s\n' 'ERROR: password hash secret has a duplicate login name' > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"

# Admin-looking email in a valid file still must not appear in public fixture output
printf 'staff.one@example.test\t%s\nadmin.user@example.test\t%s\n' "$VALID_HASH" "$VALID_HASH" > "$tmp/hashes"
APPLY_FIXTURE='1|1|0|2' HASHES_FILE="$tmp/hashes" bash "$tmp/ekoway-test-passwords.sh" > "$tmp/public" 2>&1
printf '%s\n' secret_rows=2 updated=1 skipped_not_eligible=1 skipped_unknown=0 sessions_revoked=2 report_mailed=yes > "$tmp/expected"
diff -u "$tmp/expected" "$tmp/public"
if grep -Fq 'staff.one@example.test' "$tmp/public" || grep -Fq 'admin.user@example.test' "$tmp/public"; then
  echo 'Login name escaped to public output' >&2
  exit 1
fi
if grep -Fq "$VALID_HASH" "$tmp/public" || grep -Fq "$VALID_HASH" "$tmp/private"; then
  echo 'Hash escaped to public or mailed output' >&2
  exit 1
fi

# Source script must never select secret or bank columns in its apply SQL
if grep -Ei 'bank_account|ic_number|basic_salary|passport_number|photo_url|token_hash|secret_hash|account_number|secret_encrypted' "$here/bin/ekoway-test-passwords.sh"; then
  echo 'Apply script mentions a sensitive column' >&2
  exit 1
fi

echo 'ekoway-test-passwords tests passed'
