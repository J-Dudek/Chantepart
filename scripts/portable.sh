#!/usr/bin/env bash
# Construit la version portable dans portable/. Usage : scripts/portable.sh [linux|windows]
set -euo pipefail

system="${1:-linux}"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/portable"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
rm -rf "$out"
mkdir -p "$out"
cd "$root/apps/desktop"

if [ "$system" = windows ]; then
  npx tauri build --no-bundle
  folder="$out/Chantepart"
  mkdir -p "$folder/lib"
  cp "$root/target/release/chantepart.exe" "$folder/Chantepart.exe"
  cp src-tauri/lib/onnxruntime.dll "$folder/lib/"
  cp "$root/LICENSE" "$folder/LICENCE.txt"
  cp "$root/LICENCES-TIERCES.md" "$folder/"
  printf 'Tant que ce fichier est ici, Chantepart range ses modèles et ses réglages dans\r\nle dossier « donnees-chantepart », à côté du programme.\r\n' >"$folder/portable.txt"
  (cd "$out" && 7z a -tzip -bso0 "Chantepart-$version-windows-x64-portable.zip" Chantepart)
  rm -r "$folder"
else
  npx tauri build --bundles appimage
  cp "$root"/target/release/bundle/appimage/*.AppImage "$out/Chantepart-$version-linux-x64.AppImage"
  chmod +x "$out"/*.AppImage
fi
ls -lh "$out"
