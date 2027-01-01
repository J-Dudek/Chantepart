#!/usr/bin/env bash
# Signe les paquets d'un dossier et y écrit versions.json, que l'application consulte pour savoir
# s'il existe une version plus récente.
# Usage : scripts/signer.sh dossier adresse-de-téléchargement
# La clé privée est lue dans TAURI_SIGNING_PRIVATE_KEY, son mot de passe dans
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD. CHANTEPART_CLE_PUBLIQUE sert à vérifier que l'application
# acceptera ces signatures, si minisign est installé.
set -euo pipefail

folder="$(realpath "$1")"
address="${2%/}"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
key="$(mktemp)"
trap 'rm -f "$key"' EXIT
base64 -d <<<"$CHANTEPART_CLE_PUBLIQUE" >"$key"

platforms=()
# add cible fichier
add() {
  local file="$folder/Chantepart-$version-$2"
  [ -f "$file" ] || return 0
  (cd "$root/apps/desktop" && npx tauri signer sign --app-version "$version" "$file" >/dev/null)
  if command -v minisign >/dev/null; then
    base64 -d "$file.sig" >"$file.minisig"
    minisign -Vqm "$file" -p "$key"
    rm "$file.minisig"
  fi
  platforms+=("$(jq -n --arg target "$1" --arg url "$address/$(basename "$file")" \
    --rawfile signature "$file.sig" '{($target): {$url, $signature}}')")
  rm "$file.sig"
}
add windows-x86_64-nsis windows-x64-setup.exe
add windows-x86_64-portable windows-x64-portable.zip
add linux-x86_64-deb linux-x64.deb
add linux-x86_64-rpm linux-x64.rpm
add linux-x86_64-portable linux-x64-portable.tar.gz
[ ${#platforms[@]} -gt 0 ] || { echo "Aucun paquet de la version $version dans $folder." >&2; exit 1; }

printf '%s\n' "${platforms[@]}" |
  jq -s --arg version "$version" --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    '{$version, pub_date: $date, platforms: add}' >"$folder/versions.json"
echo "versions.json : $version, ${#platforms[@]} paquets."
