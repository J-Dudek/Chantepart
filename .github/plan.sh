#!/usr/bin/env bash
# Décide de ce que la CI doit faire, et l'écrit dans GITHUB_OUTPUT. Voir CONTRIBUTING.md.
set -euo pipefail

moteur=false interface=false chaine=false windows=false paquets=false essai_maj=false version=''
tree="$(git rev-parse 'HEAD^{tree}')"

# Choisit les vérifications utiles aux fichiers modifiés.
selon() {
  local files="$1"
  if grep -qE '^(\.github/|scripts/|crates/|apps/desktop/src-tauri/|Cargo\.|deny\.toml|rust|\.cargo/)' <<<"$files"; then moteur=true; fi
  if grep -qE '^(\.github/|apps/desktop/)' <<<"$(grep -v '^apps/desktop/src-tauri/' <<<"$files")"; then interface=true; fi
}
# Ce qui n'est fait qu'avant une fusion, parce que c'est long.
complet() {
  chaine=$moteur
  if $moteur || $interface; then windows=true; fi
}

case "$EVENEMENT" in
  schedule)
    moteur=true interface=true
    complet
    ;;
  pull_request)
    selon "$(git diff --name-only HEAD^1 HEAD)"
    if [ "$BROUILLON" != true ]; then
      complet
      paquets=$windows essai_maj=$windows
    fi
    ;;
  push | workflow_dispatch)
    if [ "$GITHUB_REF" != refs/heads/main ]; then
      [ "$EVENEMENT" = push ] || { echo "::error::Une version ne se publie que depuis main."; exit 1; }
      pulls="$(gh api "repos/$GITHUB_REPOSITORY/pulls?state=open&head=${GITHUB_REPOSITORY_OWNER}:$GITHUB_REF_NAME" --jq length)"
      if [ "$pulls" != 0 ]; then
        echo "Une demande de fusion est ouverte : c'est elle qui vérifie cette branche."
      else
        selon "$(git diff --name-only "$(git merge-base origin/main HEAD)" HEAD)"
      fi
    else
      changes="$(scripts/version.sh changements)"
      if [ -n "$changes" ] || [ "$EVENEMENT" = workflow_dispatch ]; then
        version="$(scripts/version.sh suivante "$NIVEAU")"
        if [ -n "$version" ] && { [ -z "$CLE_PUBLIQUE" ] || [ "$CLE_PRIVEE" != true ]; }; then
          message="La version $version n'est pas publiée : il manque la clé de signature (voir CONTRIBUTING.md). Une fois la clé en place, relancez la CI."
          [ "$EVENEMENT" = push ] || { echo "::error::$message"; exit 1; }
          echo "::warning::$message"
          version=''
        fi
        # Le contenu exact a-t-il déjà passé toutes les vérifications dans sa demande de fusion ?
        verified="$(gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?name=verifie-$tree" \
          --jq '[.artifacts[] | select(.expired | not) | select(.workflow_run.head_repository_id == .workflow_run.repository_id)] | length')"
        if [ "$verified" = 0 ]; then
          moteur=true interface=true
          complet
          essai_maj=true
        else
          echo "Contenu déjà vérifié dans sa demande de fusion."
        fi
        if [ -n "$version" ]; then paquets=true; fi
      fi
    fi
    ;;
esac

moteur=false interface=false chaine=false windows=false paquets=true essai_maj=false version=0.1.1
{
  echo "moteur=$moteur"
  echo "interface=$interface"
  echo "chaine=$chaine"
  echo "windows=$windows"
  echo "paquets=$paquets"
  echo "essai_maj=$essai_maj"
  echo "version=$version"
  echo "arbre=$tree"
} | tee -a "$GITHUB_OUTPUT"
echo "Moteur : $moteur · interface : $interface · chaîne complète : $chaine · Windows : $windows · paquets : $paquets${version:+ · version $version}" >>"$GITHUB_STEP_SUMMARY"
