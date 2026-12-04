#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=../bin/kiosk-salim-inn.sh
source "$here/bin/kiosk-salim-inn.sh"

# sha256_hex matches the lowercase digest the app stores
got=$(sha256_hex 'abc')
[[ "$got" == 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad' ]]

secret=$(make_secret)
[[ ${#secret} == 64 ]]
[[ "$secret" =~ ^[0-9a-f]{64}$ ]]
[[ "$(token_prefix_of "$secret")" == "$(sha256_hex "$secret" | cut -c1-8)" ]]

url=$(public_url_of 'https://payrollmy.com/' "$secret")
[[ "$url" == "https://payrollmy.com/kiosk#$secret" ]]

tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
write_secret_file "$tmp/link.txt" "$url" '11111111-1111-1111-1111-111111111111' '2026-12-01T00:00:00+00' 'Salim Inn' 'Salim Inn Front Desk'
[[ "$(stat -c '%a' "$tmp/link.txt")" == "600" ]]
IFS=$'\t' read -r file_id file_url < <(read_secret_file "$tmp/link.txt")
[[ "$file_id" == '11111111-1111-1111-1111-111111111111' ]]
[[ "$file_url" == "$url" ]]

openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$tmp/priv.pem" >/dev/null 2>&1
openssl pkey -in "$tmp/priv.pem" -pubout -out "$tmp/pub.pem"
wrapped=$(wrap_url "$url" "$tmp/pub.pem")
[[ "$wrapped" == WRAP:v1:* ]]
if grep -Fq "$secret" <<<"$wrapped"; then
  echo 'ciphertext must not contain the secret' >&2
  exit 1
fi
if grep -Fq 'https://' <<<"$wrapped"; then
  echo 'ciphertext must not contain the url' >&2
  exit 1
fi
b64=${wrapped#WRAP:v1:}
printf '%s' "$b64" | base64 -d > "$tmp/cipher.bin"
openssl pkeyutl -decrypt -inkey "$tmp/priv.pem" \
  -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256 \
  -in "$tmp/cipher.bin" -out "$tmp/plain"
[[ "$(cat "$tmp/plain")" == "$url" ]]

# committed wrap key is a public key and matches default_wrap_pub
pub=$(default_wrap_pub)
grep -q 'BEGIN PUBLIC KEY' "$pub"
! grep -q 'PRIVATE' "$pub"

echo 'kiosk-salim-inn tests passed'
