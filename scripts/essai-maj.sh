#!/usr/bin/env bash
# Prépare dans essai-maj/ l'essai d'une mise à jour : une version 0.0.1 qui cherche la suivante sur ce
# poste, et les paquets de paquets/ signés avec une clé jetable.
# Usage : scripts/essai-maj.sh [linux|windows], après scripts/paquets.sh
set -euo pipefail

system="${1:-linux}"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/essai-maj"
bundle="$root/target/release/bundle"
address="http://127.0.0.1:8787"
rm -rf "$out" "$bundle"
mkdir -p "$out/suivante"
cd "$root/apps/desktop"

key="$(mktemp -d)"
trap 'rm -rf "$key"' EXIT
npx tauri signer generate --ci -w "$key/cle" >/dev/null
CHANTEPART_CLE_PUBLIQUE="$(cat "$key/cle.pub")"
TAURI_SIGNING_PRIVATE_KEY="$(cat "$key/cle")"
TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
export CHANTEPART_CLE_PUBLIQUE TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD

config="$key/config.json"
# L'interface vient d'être construite par paquets.sh.
printf '{"version":"0.0.1","build":{"beforeBuildCommand":""},"plugins":{"updater":{"pubkey":"%s","endpoints":["%s/versions.json"],"dangerousInsecureTransportProtocol":true}}}' \
  "$CHANTEPART_CLE_PUBLIQUE" "$address" >"$config"
if [ "$system" = windows ]; then
  # Pilotable : l'essai y clique comme un utilisateur.
  npx tauri build --bundles nsis --features pilotage --config "$config"
  mv "$bundle"/nsis/*-setup.exe "$out/ancienne-setup.exe"
  cp "$root"/paquets/*-setup.exe "$out/suivante/"
else
  npx tauri build --bundles deb,rpm --config "$config"
  mv "$bundle"/deb/*.deb "$out/ancienne.deb"
  mv "$bundle"/rpm/*.rpm "$out/ancienne.rpm"
  cp "$root"/paquets/*.{deb,rpm} "$out/suivante/"
fi
"$root/scripts/signer.sh" "$out/suivante" "$address"
