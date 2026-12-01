#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 || -z "${APT_GPG_PRIVATE_KEY:-}" || -z "${GNUPGHOME:-}" ]]; then
  echo "Provide an output path, GNUPGHOME, and the APT_GPG_PRIVATE_KEY secret." >&2
  exit 1
fi

if [[ -z "${APT_GPG_PASSPHRASE:-}" ]]; then
  echo "APT_GPG_PASSPHRASE is not configured; provide the passphrase for the APT signing key." >&2
  exit 1
fi

if ! printf '%s' "$APT_GPG_PRIVATE_KEY" | gpg --batch --list-packets 2>/dev/null \
  | grep '^:secret key packet:' >/dev/null; then
  if [[ "$APT_GPG_PRIVATE_KEY" == *"-----BEGIN PGP PRIVATE KEY BLOCK-----"* ]]; then
    echo "APT_GPG_PRIVATE_KEY has a private-key header but GPG cannot parse a private key. Check that the entire armored export was copied without alteration." >&2
  else
    echo "APT_GPG_PRIVATE_KEY does not contain a valid OpenPGP private key. Use the complete ASCII-armored private key export, not a Tauri key." >&2
  fi
  exit 1
fi

if ! printf '%s' "$APT_GPG_PRIVATE_KEY" | gpg --batch --pinentry-mode loopback \
  --passphrase-fd 3 --import 3<<<"$APT_GPG_PASSPHRASE" >/dev/null 2>&1; then
  echo "Could not import the OpenPGP private key. Check APT_GPG_PASSPHRASE and the runner's GPG configuration." >&2
  exit 1
fi

mapfile -t keys < <(gpg --batch --with-colons --list-secret-keys 2>/dev/null | awk -F: '$1 == "sec" { print $5 }')
if [[ ${#keys[@]} -ne 1 ]]; then
  echo "APT_GPG_PRIVATE_KEY must contain exactly one OpenPGP private key." >&2
  exit 1
fi

if ! printf 'ColdShelf APT signing key validation' | gpg --batch --yes \
  --pinentry-mode loopback --passphrase-fd 3 --local-user "${keys[0]}" \
  --detach-sign --output /dev/null 3<<<"$APT_GPG_PASSPHRASE" >/dev/null 2>&1; then
  echo "APT signing test failed. Check APT_GPG_PASSPHRASE and that the key can sign." >&2
  exit 1
fi

mkdir -p "$(dirname "$1")"
if ! gpg --batch --export "${keys[0]}" > "$1" || [[ ! -s "$1" ]]; then
  echo "Could not export the public key for the APT signing key." >&2
  exit 1
fi

printf '%s\n' "${keys[0]}"
