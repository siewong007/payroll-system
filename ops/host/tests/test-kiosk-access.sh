#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
bash -n "$here/bin/kiosk-access.sh"
grep -q 'never emails' "$here/bin/kiosk-access.sh"
grep -q 'kiosk-access' "$here/bin/kiosk-access.sh"
# script must not SELECT email or full_name
if grep -Ei 'full_name|\.email|u\.email' "$here/bin/kiosk-access.sh"; then
  echo 'kiosk-access.sh must not query emails or names' >&2
  exit 1
fi
echo 'kiosk-access tests passed'
