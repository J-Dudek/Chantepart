#!/usr/bin/env bash
# Construit dans paquets/ la version portable et les versions installables.
# Usage : scripts/paquets.sh [linux|windows]
# CHANTEPART_CLE_PUBLIQUE, si elle est donnée, permet à l'application de vérifier ses mises à jour.
set -euo pipefail

system="${1:-linux}"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/paquets"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
name="$out/Chantepart-$version-$system-x64"
bundle="$root/target/release/bundle"
rm -rf "$out" "$bundle"
mkdir -p "$out"
cd "$root/apps/desktop"

options=()
if [ -n "${CHANTEPART_CLE_PUBLIQUE:-}" ]; then
  config="$(mktemp --suffix=.json)"
  trap 'rm -f "$config"' EXIT
  printf '{"plugins":{"updater":{"pubkey":"%s"}}}' "$CHANTEPART_CLE_PUBLIQUE" >"$config"
  options=(--config "$config")
fi

folder="$out/Chantepart"
if [ "$system" = windows ]; then
  npx tauri build --bundles nsis "${options[@]}"
  mv "$bundle"/nsis/*-setup.exe "$name-setup.exe"
  mkdir -p "$folder/lib"
  cp "$root/target/release/chantepart.exe" "$folder/Chantepart.exe"
  cp src-tauri/lib/onnxruntime.dll "$folder/lib/"
  printf 'Tant que ce fichier est ici, Chantepart range ses modèles et ses réglages dans\r\nle dossier « donnees-chantepart », à côté du programme.\r\n\r\nAs long as this file is here, Chantepart keeps its models and settings in the\r\n"donnees-chantepart" folder, next to the program.\r\n' >"$folder/portable.txt"
else
  npx tauri build --bundles appimage,deb,rpm "${options[@]}"
  mv "$bundle"/deb/*.deb "$name.deb"
  mv "$bundle"/rpm/*.rpm "$name.rpm"
  # Une archive garde le droit d'exécution, que le navigateur retire à une AppImage seule.
  mkdir -p "$folder/donnees-chantepart"
  cp "$bundle"/appimage/*.AppImage "$folder/Chantepart.AppImage"
  chmod +x "$folder/Chantepart.AppImage"
fi
cp "$root/LICENSE" "$folder/LICENCE.txt"
cp "$root"/{LICENCES-TIERCES,THIRD-PARTY-LICENSES}.md "$folder/"
if [ "$system" = windows ]; then
  (cd "$out" && 7z a -tzip -bso0 "$name-portable.zip" Chantepart)
else
  tar -czf "$name-portable.tar.gz" -C "$out" Chantepart
fi
rm -r "$folder"
ls -lh "$out"
