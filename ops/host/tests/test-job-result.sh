#!/usr/bin/env bash
# Unit test for bin/job-result.sh: mail on new failure, no repeat inside the
# reminder window, reminder after it, one recovery mail, heartbeat URLs.
set -Eeuo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin" "$tmp/secrets" "$tmp/state"
cat > "$tmp/bin/fake-mail" <<'S'
#!/usr/bin/env bash
cat >> "$MAILBOX"; echo "=====" >> "$MAILBOX"
S
cat > "$tmp/bin/curl" <<'S'
#!/usr/bin/env bash
for a in "$@"; do [[ "$a" == https://* ]] && echo "$a" >> "$PINGS"; done; exit 0
S
printf '#!/bin/sh\necho "journal line"\n' > "$tmp/bin/journalctl"
printf '#!/bin/sh\nexit 0\n' > "$tmp/bin/logger"
chmod +x "$tmp"/bin/*
export PATH="$tmp/bin:$PATH" MAILBOX="$tmp/mailbox" PINGS="$tmp/pings"
export HOST_OPS_SECRETS="$tmp/secrets" HOST_OPS_STATE="$tmp/state" HOST_OPS_MAIL_CMD="fake-mail"
printf 'ops@example.com\n' > "$tmp/secrets/ALERT_EMAIL"
printf 'pingkey123\n' > "$tmp/secrets/HC_PING_KEY"
run() { SERVICE_RESULT=$1 EXIT_CODE=exited EXIT_STATUS=${2:-0} "$here/bin/job-result.sh" demo-backup.service; }
mails() { grep -c '^Subject:' "$MAILBOX" 2>/dev/null || echo 0; }
fail() { echo "FAIL: $*" >&2; exit 1; }

run success;          [[ $(mails) == 0 ]] || fail "success should not mail"
run exit-code 1;      [[ $(mails) == 1 ]] || fail "first failure should mail"
grep -q 'Subject: \[.*\] FAILED: demo-backup.service' "$MAILBOX" || fail "failure subject"
grep -q '^To: ops@example.com' "$MAILBOX" || fail "recipient"
grep -q 'multipart/alternative' "$MAILBOX" || fail "mail should be multipart/alternative"
grep -q 'Content-Type: text/html' "$MAILBOX" || fail "mail should carry an HTML part"
grep -q 'Content-Type: text/plain' "$MAILBOX" || fail "mail should carry a plain-text part"
run exit-code 1;      [[ $(mails) == 1 ]] || fail "repeat failure inside window must not mail"
sed -i 's/^last_mail=.*/last_mail=1/' "$tmp/state/jobs/demo-backup.failed"
run exit-code 1;      [[ $(mails) == 2 ]] || fail "reminder after window"
grep -q 'STILL FAILING' "$MAILBOX" || fail "reminder subject"
run success;          [[ $(mails) == 3 ]] || fail "recovery should mail once"
grep -q 'RECOVERED: demo-backup.service' "$MAILBOX" || fail "recovery subject"
run success;          [[ $(mails) == 3 ]] || fail "second success must not mail"
grep -q 'https://hc-ping.com/pingkey123/demo-backup/fail?create=1' "$PINGS" || fail "fail ping"
grep -q 'https://hc-ping.com/pingkey123/demo-backup?create=1' "$PINGS" || fail "success ping"
: > "$PINGS"; touch "$tmp/PAUSED"
HOST_OPS_STAGING_MARKER="$tmp/PAUSED" SERVICE_RESULT=success "$here/bin/job-result.sh" saliminn-staging-backup.service
[[ ! -s "$PINGS" ]] || fail "paused staging job must not ping"
m=$(mails); HOST_OPS_STAGING_MARKER="$tmp/PAUSED" SERVICE_RESULT=exit-code "$here/bin/job-result.sh" saliminn-staging-backup.service
[[ $(mails) == "$m" ]] || fail "paused staging job must not mail"
mkdir -p "$tmp/state/paused"; touch "$tmp/state/paused/sandbox"
SERVICE_RESULT=exit-code "$here/bin/job-result.sh" online-shopping-hitpay-sandbox-backup.service
[[ $(mails) == "$m" && ! -s "$PINGS" ]] || fail "paused sandbox job must not mail or ping"
HOST_OPS_STAGING_MARKER="$tmp/PAUSED" SERVICE_RESULT=success "$here/bin/job-result.sh" saliminn-backup.service
grep -q '/saliminn-backup?create=1' "$PINGS" || fail "production job must still ping while staging is paused"
rm "$tmp/secrets/HC_PING_KEY"; : > "$PINGS"
run success; [[ ! -s "$PINGS" ]] || fail "no ping without key"
grep -q 'pingkey123' "$MAILBOX" && fail "ping key leaked into mail"
echo "job-result tests passed"
