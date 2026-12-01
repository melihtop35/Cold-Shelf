#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 || -z "${APT_GPG_PRIVATE_KEY:-}" || -z "${GNUPGHOME:-}" ]]; then
  echo "Provide an output path, GNUPGHOME, and the APT_GPG_PRIVATE_KEY secret." >&2
  exit 1
fi

if ! printf '%s' "$APT_GPG_PRIVATE_KEY" | gpg --batch --import >/dev/null 2>&1; then
  echo "APT_GPG_PRIVATE_KEY is not a valid OpenPGP private key. Use an ASCII-armored GPG secret-key export, not a Tauri signing key." >&2
  exit 1
fi

mapfile -t keys < <(gpg --batch --with-colons --list-secret-keys 2>/dev/null | awk -F: '$1 == "sec" { print $5 }')
if [[ ${#keys[@]} -ne 1 ]]; then
  echo "APT_GPG_PRIVATE_KEY must contain exactly one OpenPGP private key." >&2
  exit 1
fi

mkdir -p "$(dirname "$1")"
if ! gpg --batch --export "${keys[0]}" > "$1" || [[ ! -s "$1" ]]; then
  echo "Could not export the public key for the APT signing key." >&2
  exit 1
fi

printf '%s\n' "${keys[0]}"
