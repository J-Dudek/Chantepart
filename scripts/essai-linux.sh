#!/usr/bin/env bash
# Décompresse la version portable et vérifie qu'elle s'ouvre, comme chez un utilisateur.
# Usage : scripts/essai-linux.sh archive.tar.gz (demande xvfb, xdotool et ImageMagick)
set -euo pipefail

archive="$(realpath "$1")"
if [ -z "${DISPLAY:-}" ]; then
  exec xvfb-run -a -s '-screen 0 1280x900x24' "$0" "$archive"
fi
dir="$(mktemp -d)"
tar -xzf "$archive" -C "$dir"
# Les conteneurs ne savent pas monter une AppImage.
[ -e /dev/fuse ] || export APPIMAGE_EXTRACT_AND_RUN=1

"$dir/Chantepart/Chantepart.AppImage" &
app=$!
trap 'kill $app 2>/dev/null || true' EXIT
colours=0
for _ in $(seq 30); do
  sleep 2
  kill -0 $app || { echo "L'application s'est fermée." >&2; exit 1; }
  window="$(xdotool search --onlyvisible --name Chantepart | tail -1 || true)"
  [ -n "$window" ] || continue
  # Une page vide n'a qu'une poignée de couleurs ; l'interface affichée en a des centaines.
  colours="$(import -window root png:- | identify -format %k png:-)"
  if [ "$colours" -gt 100 ]; then
    [ -n "$(ls -A "$dir/Chantepart/donnees-chantepart")" ] || echo "Dossier de données encore vide."
    echo "Interface affichée ($colours couleurs)."
    exit 0
  fi
done
echo "Rien ne s'affiche ($colours couleurs)." >&2
exit 1
