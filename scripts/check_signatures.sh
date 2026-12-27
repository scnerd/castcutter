#!/usr/bin/env bash
# Checks every .sig file in a folder against the public key that the app is built with. A release that
# the installed apps refuse could never be put right by an update, since they would refuse that too.
#
# Usage: TAURI_UPDATER_PUBKEY=... scripts/check_signatures.sh FOLDER   (needs minisign)
set -euo pipefail

folder=$1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "::error::$1 (docs/release.md, One-time setup)"
  exit 1
}

# Both are minisign files in base64. The app takes the key as it stands, so nothing is trimmed here.
[[ ${TAURI_UPDATER_PUBKEY:-} =~ ^[A-Za-z0-9+/]+=*$ ]] || fail "TAURI_UPDATER_PUBKEY is not one line of base64"
base64 -d <<< "$TAURI_UPDATER_PUBKEY" > "$work/key.pub" || fail "TAURI_UPDATER_PUBKEY is not base64"

shopt -s nullglob
signatures=("$folder"/*.sig)
[[ ${#signatures[@]} -gt 0 ]] || fail "nothing in $folder is signed"
for signature in "${signatures[@]}"; do
  base64 -d "$signature" > "$work/one.minisig"
  minisign -V -p "$work/key.pub" -m "${signature%.sig}" -x "$work/one.minisig" ||
    fail "$(basename "$signature") does not belong to TAURI_UPDATER_PUBKEY"
done
