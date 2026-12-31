#!/usr/bin/env bash
# Décompresse la version portable et s'en sert comme un utilisateur : elle s'ouvre, télécharge le
# moteur de lecture et lit une partition.
# Usage : scripts/essai-linux.sh archive.tar.gz [partition] (demande xvfb, xdotool et ImageMagick)
set -euo pipefail

archive="$(realpath "$1")"
score="${2:+$(realpath "$2")}"
if [ -z "${DISPLAY:-}" ]; then
  exec xvfb-run -a -s '-screen 0 1280x900x24' "$0" "$archive" ${score:+"$score"}
fi
dir="$(mktemp -d)"
tar -xzf "$archive" -C "$dir"
data="$dir/Chantepart/donnees-chantepart"
# Les conteneurs ne savent pas monter une AppImage.
[ -e /dev/fuse ] || export APPIMAGE_EXTRACT_AND_RUN=1

"$dir/Chantepart/Chantepart.AppImage" ${score:+"$score"} &
app=$!
trap 'kill $app 2>/dev/null || true' EXIT
running() { kill -0 $app || { echo "L'application s'est fermée." >&2; exit 1; }; }

colours=0
for _ in $(seq 30); do
  sleep 2
  running
  window="$(xdotool search --onlyvisible --name Chantepart | tail -1 || true)"
  [ -n "$window" ] || continue
  # Une page vide n'a qu'une poignée de couleurs ; l'interface affichée en a des centaines.
  colours="$(import -window root png:- | identify -format %k png:-)"
  [ "$colours" -le 100 ] || break
done
if [ "$colours" -le 100 ]; then
  echo "Rien ne s'affiche ($colours couleurs)." >&2
  exit 1
fi
echo "Interface affichée ($colours couleurs)."
[ -n "$score" ] || exit 0

# Le premier bouton propose de télécharger le moteur ; la lecture suit d'elle-même.
xdotool windowfocus "$window" || true
sleep 2
xdotool key Tab
sleep 1
xdotool key Return
for _ in $(seq 150); do
  sleep 2
  running
  if [ -s "$data/reprise/parties.json" ]; then
    grep -q 'Le Retour des hirondelles' "$data/reprise/parties.json"
    echo "Partition lue."
    exit 0
  fi
done
import -window root essai.png || true
echo "La partition n'a pas été lue." >&2
ls -R "$data" | head -40 >&2
exit 1
