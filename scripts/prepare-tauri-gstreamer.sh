#!/usr/bin/env bash
set -euo pipefail

# Keep this checksum in sync with the pinned Tauri CLI's gst_plugin.rs.
sha256=7e94585bd146e20022df4fee574f10967840bae9ded3b5099a13b182cdb0d2f8
url='https://github.com/tauri-apps/tauri-gstreamer-plugin/releases/download/gst-plugin-tauri-v0.0.2/libgsttauriasset-x86_64.so'
cache="${XDG_CACHE_HOME:-$HOME/.cache}/tauri/gstreamer-1.0/x86_64"
mkdir -p "$cache"
tmp=$(mktemp "$cache/download.XXXXXXXX")
trap 'rm -f "$tmp"' EXIT

curl --fail --location --silent --show-error --retry 3 \
  "${url}?run=${GITHUB_RUN_ID:-local}-${GITHUB_RUN_ATTEMPT:-0}" --output "$tmp"
echo "$sha256  $tmp" | sha256sum --check --status || {
  echo "Tauri GStreamer plugin checksum mismatch; refusing to cache the download." >&2
  exit 1
}
mv -f "$tmp" "$cache/libgsttauriasset.so"
