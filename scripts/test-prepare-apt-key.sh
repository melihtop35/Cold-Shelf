#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
umask 077
mkdir "$tmp/source" "$tmp/import" "$tmp/verify" "$tmp/public-only"

export GNUPGHOME="$tmp/source"
gpg --batch --passphrase '' --quick-generate-key 'ColdShelf test key' ed25519 sign 0 >/dev/null 2>&1
APT_GPG_PRIVATE_KEY=$(gpg --batch --armor --export-secret-keys)
export APT_GPG_PRIVATE_KEY

export GNUPGHOME="$tmp/import"
key_id=$(bash "$root/scripts/prepare-apt-key.sh" "$tmp/coldshelf.gpg")
[[ -n "$key_id" && -s "$tmp/coldshelf.gpg" ]]
printf 'test' | gpg --batch --yes --local-user "$key_id" --detach-sign --output "$tmp/test.sig"

export GNUPGHOME="$tmp/verify"
gpg --batch --import "$tmp/coldshelf.gpg" >/dev/null 2>&1
printf 'test' | gpg --batch --verify "$tmp/test.sig" - >/dev/null 2>&1
[[ -z "$(gpg --batch --with-colons --list-secret-keys 2>/dev/null)" ]]

export GNUPGHOME="$tmp/import"
APT_GPG_PRIVATE_KEY=invalid
export APT_GPG_PRIVATE_KEY
if bash "$root/scripts/prepare-apt-key.sh" "$tmp/invalid.gpg" >"$tmp/error.log" 2>&1; then
  echo "Invalid key unexpectedly succeeded" >&2
  exit 1
fi
grep -q 'not a valid OpenPGP private key' "$tmp/error.log"

export GNUPGHOME="$tmp/public-only"
APT_GPG_PRIVATE_KEY=$(gpg --batch --armor --export --no-default-keyring --keyring "$tmp/coldshelf.gpg")
export APT_GPG_PRIVATE_KEY
if bash "$root/scripts/prepare-apt-key.sh" "$tmp/public-only.gpg" >"$tmp/error.log" 2>&1; then
  echo "Public key unexpectedly succeeded" >&2
  exit 1
fi
grep -q 'exactly one OpenPGP private key' "$tmp/error.log"

echo "APT key preparation tests passed"
