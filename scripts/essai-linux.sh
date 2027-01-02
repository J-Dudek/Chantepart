#!/usr/bin/env bash
# Installe Chantepart et s'en sert comme un utilisateur.
# Usage : scripts/essai-linux.sh archive.tar.gz [partition]
#   décompresse la version portable, l'ouvre, et lui fait lire une partition ;
# ou      scripts/essai-linux.sh paquet.deb|paquet.rpm [dossier]
#   installe le paquet et l'ouvre ; le fait se mettre à jour lui-même avec les paquets plus récents
#   de ce dossier ; puis le désinstalle.
# Demande xvfb, xdotool et ImageMagick ; python3 pour la mise à jour ; les droits d'administrateur
# pour un paquet.
set -euo pipefail

package="$(realpath "$1")"
extra="${2:+$(realpath "$2")}"
if [ -z "${DISPLAY:-}" ]; then
  # Sans « -noreset », l'écran se réinitialise quand l'application se ferme pour redémarrer, et la
  # nouvelle ne peut pas toujours s'y ouvrir.
  exec xvfb-run -a -s '-screen 0 1280x900x24 -noreset' "$0" "$package" ${extra:+"$extra"}
fi
dir="$(mktemp -d)"
jobs=()
stop() {
  [ ${#jobs[@]} -eq 0 ] || kill "${jobs[@]}" 2>/dev/null || true
}
trap stop EXIT
fail() {
  import -window root essai.png || true
  echo "$1" >&2
  exit 1
}

# Attend que la fenêtre affiche l'interface.
shown() {
  local colours=0
  for _ in $(seq 30); do
    sleep 2
    pgrep -f "$1" >/dev/null || fail "L'application s'est fermée."
    window="$(xdotool search --onlyvisible --name Chantepart | tail -1 || true)"
    [ -n "$window" ] || continue
    # Une page vide n'a qu'une poignée de couleurs ; l'interface affichée en a des centaines.
    colours="$(import -window root png:- | identify -format %k png:-)"
    if [ "$colours" -gt 100 ]; then
      echo "Interface affichée ($colours couleurs)."
      return
    fi
  done
  fail "Rien ne s'affiche ($colours couleurs)."
}

# Actionne un bouton, d'après son rang dans la page.
press_button() {
  xdotool windowfocus "$window" || true
  for _ in $(seq "$1"); do
    sleep 1
    xdotool key Tab
  done
  sleep 1
  xdotool key Return
}

portable() {
  tar -xzf "$package" -C "$dir"
  local data="$dir/Chantepart/donnees-chantepart"
  # Les conteneurs ne savent pas monter une AppImage.
  [ -e /dev/fuse ] || export APPIMAGE_EXTRACT_AND_RUN=1
  "$dir/Chantepart/Chantepart.AppImage" ${extra:+"$extra"} &
  jobs+=($!)
  shown Chantepart.AppImage
  [ -n "$extra" ] || return 0
  # Il propose de télécharger le moteur ; la lecture suit d'elle-même.
  press_button 1
  for _ in $(seq 150); do
    sleep 2
    kill -0 "${jobs[0]}" || fail "L'application s'est fermée."
    if [ -s "$data/reprise/parties.json" ]; then
      grep -q 'Le Retour des hirondelles' "$data/reprise/parties.json"
      echo "Partition lue."
      return
    fi
  done
  ls -R "$data" | head -40 >&2
  fail "La partition n'a pas été lue."
}

installed() {
  case "$package" in
    *.deb) dpkg-query -W -f '${Version}' chantepart 2>/dev/null || true ;;
    # rpm écrit « n'est pas installé » là où l'on attend la version.
    *) ! rpm -q chantepart >/dev/null 2>&1 || rpm -q --qf '%{VERSION}' chantepart ;;
  esac
}

# Attend une fenêtre de la version donnée, relancée par la mise à jour.
updated() {
  for _ in $(seq 120); do
    sleep 2
    [ "$(installed)" = "$1" ] && return
  done
  fail "La mise à jour n'a pas été installée : $(installed) au lieu de $1."
}

system_package() {
  case "$package" in
    *.deb) DEBIAN_FRONTEND=noninteractive apt-get install -y "$package" ;;
    *) dnf install -y "$package" ;;
  esac
  echo "Version installée : $(installed)."
  grep -q 'MimeType=.*application/x-chantepart' /usr/share/applications/Chantepart.desktop
  grep -q x-chantepart /usr/share/mime/packages/chantepart.xml

  # Personne n'est là pour donner un mot de passe : ce script a déjà les droits.
  mkdir "$dir/bin"
  printf '#!/bin/sh\nexec "$@"\n' >"$dir/bin/pkexec"
  chmod +x "$dir/bin/pkexec"
  if [ -n "$extra" ]; then
    python3 -m http.server 8787 --bind 127.0.0.1 --directory "$extra" >/dev/null 2>&1 &
    jobs+=($!)
  fi
  PATH="$dir/bin:$PATH" chantepart &
  shown /usr/bin/chantepart
  if [ -n "$extra" ]; then
    sleep 3
    # « Mettre à jour », après le menu de la langue.
    press_button 2
    updated "$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$extra/versions.json" | head -1)"
    echo "Mise à jour installée : $(installed)."
    sleep 5
    shown /usr/bin/chantepart
  fi
  pkill -f /usr/bin/chantepart || true
  sleep 2

  case "$package" in
    *.deb) apt-get remove -y chantepart ;;
    *) dnf remove -y chantepart ;;
  esac
  [ ! -e /usr/bin/chantepart ] && [ -z "$(installed)" ] || fail "Il reste des fichiers."
  echo "Désinstallé."
}

case "$package" in
  *.tar.gz) portable ;;
  *) system_package ;;
esac
