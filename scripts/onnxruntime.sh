#!/usr/bin/env bash
# Récupère ONNX Runtime chez Microsoft, vérifie son empreinte et le range dans
# apps/desktop/src-tauri/lib. Usage : scripts/onnxruntime.sh [linux|windows]
set -euo pipefail

version=1.32.0
case "${1:-linux}" in
  linux)
    archive="onnxruntime-linux-x64-$version.tgz"
    sum=bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503
    source="onnxruntime-linux-x64-$version/lib/libonnxruntime.so.$version"
    target=libonnxruntime.so
    ;;
  windows)
    archive="onnxruntime-win-x64-$version.zip"
    sum=aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127
    source="onnxruntime-win-x64-$version/lib/onnxruntime.dll"
    target=onnxruntime.dll
    ;;
  *)
    echo "Système inconnu : $1" >&2
    exit 1
    ;;
esac

lib="$(cd "$(dirname "$0")/.." && pwd)/apps/desktop/src-tauri/lib"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl --fail --silent --show-error --location --proto '=https' --output "$work/$archive" \
  "https://github.com/microsoft/onnxruntime/releases/download/v$version/$archive"
(cd "$work" && echo "$sum  $archive" | sha256sum --check --quiet)
case "$archive" in
  *.tgz) tar -xzf "$work/$archive" -C "$work" "$source" ;;
  *.zip)
    if command -v unzip >/dev/null; then
      unzip -q "$work/$archive" "$source" -d "$work"
    else
      # Git Bash n'a pas unzip ; 7-Zip est présent sur les machines de la CI.
      (cd "$work" && 7z x -bso0 "$archive" "$source")
    fi
    ;;
esac
mkdir -p "$lib"
cp "$work/$source" "$lib/$target"
echo "ONNX Runtime $version prêt : $lib/$target"
