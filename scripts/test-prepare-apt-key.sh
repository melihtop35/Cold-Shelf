#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
umask 077
mkdir "$tmp/source" "$tmp/import" "$tmp/verify" "$tmp/public-only" "$tmp/protected-source" "$tmp/protected-import" "$tmp/wrong-pass"

export GNUPGHOME="$tmp/source"
gpg --batch --passphrase '' --quick-generate-key 'ColdShelf test key' ed25519 sign 0 >/dev/null 2>&1
APT_GPG_PRIVATE_KEY=$(gpg --batch --armor --export-secret-keys)
APT_GPG_PASSPHRASE='test-passphrase'
export APT_GPG_PRIVATE_KEY APT_GPG_PASSPHRASE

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
grep -q 'does not contain a valid OpenPGP private key' "$tmp/error.log"

APT_GPG_PRIVATE_KEY='-----BEGIN PGP PRIVATE KEY BLOCK-----
invalid
-----END PGP PRIVATE KEY BLOCK-----'
export APT_GPG_PRIVATE_KEY
if bash "$root/scripts/prepare-apt-key.sh" "$tmp/corrupt.gpg" >"$tmp/error.log" 2>&1; then
  echo "Corrupted key unexpectedly succeeded" >&2
  exit 1
fi
grep -q 'private-key header but GPG cannot parse' "$tmp/error.log"

export GNUPGHOME="$tmp/public-only"
APT_GPG_PRIVATE_KEY=$(gpg --batch --armor --export --no-default-keyring --keyring "$tmp/coldshelf.gpg")
export APT_GPG_PRIVATE_KEY
if bash "$root/scripts/prepare-apt-key.sh" "$tmp/public-only.gpg" >"$tmp/error.log" 2>&1; then
  echo "Public key unexpectedly succeeded" >&2
  exit 1
fi
grep -q 'does not contain a valid OpenPGP private key' "$tmp/error.log"

export GNUPGHOME="$tmp/protected-source"
gpg --batch --pinentry-mode loopback --passphrase 'test-passphrase' \
  --quick-generate-key 'ColdShelf protected test key' ed25519 sign 0 >/dev/null 2>&1
APT_GPG_PRIVATE_KEY=$(gpg --batch --pinentry-mode loopback --passphrase 'test-passphrase' --armor --export-secret-keys)
APT_GPG_PASSPHRASE='test-passphrase'
export APT_GPG_PRIVATE_KEY APT_GPG_PASSPHRASE
export GNUPGHOME="$tmp/protected-import"
bash "$root/scripts/prepare-apt-key.sh" "$tmp/protected.gpg" >/dev/null
[[ -s "$tmp/protected.gpg" ]]

export GNUPGHOME="$tmp/wrong-pass"
APT_GPG_PASSPHRASE='wrong-passphrase'
export APT_GPG_PASSPHRASE
if bash "$root/scripts/prepare-apt-key.sh" "$tmp/wrong-pass.gpg" >"$tmp/error.log" 2>&1; then
  echo "Wrong passphrase unexpectedly succeeded" >&2
  exit 1
fi
grep -Eq 'Could not import the OpenPGP private key|APT signing test failed' "$tmp/error.log"

APT_GPG_PASSPHRASE=''
export APT_GPG_PASSPHRASE
if bash "$root/scripts/prepare-apt-key.sh" "$tmp/missing-pass.gpg" >"$tmp/error.log" 2>&1; then
  echo "Missing passphrase unexpectedly succeeded" >&2
  exit 1
fi
grep -q 'APT_GPG_PASSPHRASE is not configured' "$tmp/error.log"

echo "APT key preparation tests passed"
