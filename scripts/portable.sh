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
  cp "$root"/{LICENCES-TIERCES,THIRD-PARTY-LICENSES}.md "$folder/"
  printf 'Tant que ce fichier est ici, Chantepart range ses modèles et ses réglages dans\r\nle dossier « donnees-chantepart », à côté du programme.\r\n\r\nAs long as this file is here, Chantepart keeps its models and settings in the\r\n"donnees-chantepart" folder, next to the program.\r\n' >"$folder/portable.txt"
  (cd "$out" && 7z a -tzip -bso0 "Chantepart-$version-windows-x64-portable.zip" Chantepart)
  rm -r "$folder"
else
  rm -rf "$root/target/release/bundle/appimage"
  npx tauri build --bundles appimage
  # Une archive garde le droit d'exécution, que le navigateur retire à une AppImage seule.
  folder="$out/Chantepart"
  mkdir -p "$folder/donnees-chantepart"
  cp "$root"/target/release/bundle/appimage/*.AppImage "$folder/Chantepart.AppImage"
  chmod +x "$folder/Chantepart.AppImage"
  cp "$root/LICENSE" "$folder/LICENCE.txt"
  cp "$root"/{LICENCES-TIERCES,THIRD-PARTY-LICENSES}.md "$folder/"
  tar -czf "$out/Chantepart-$version-linux-x64-portable.tar.gz" -C "$out" Chantepart
  rm -r "$folder"
fi
ls -lh "$out"
