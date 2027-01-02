#!/usr/bin/env bash
# Numéros de version. La dernière version publiée est la plus grande étiquette vX.Y.Z du dépôt.
# Usage :
#   scripts/version.sh changements        fichiers livrés modifiés depuis la dernière version
#   scripts/version.sh suivante [niveau]  prochain numéro : corrective, mineure ou majeure ; sans
#                                         niveau, il est lu dans les messages de commit
#   scripts/version.sh ecrire X.Y.Z       donne ce numéro au programme
#
# Dans un message de commit, [mineure] ou [majeure] choisit le niveau ; sinon la version est
# corrective. [sans version] dans le dernier commit reporte la publication : rien n'est affiché.
# Un numéro de Cargo.toml plus grand que la dernière version publiée est pris tel quel.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "${CHANTEPART_DEPOT:-$root}"

current() { sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1; }
last() {
  git tag --merged HEAD --list 'v*' | sed -nE 's/^v([0-9]+\.[0-9]+\.[0-9]+)$/\1/p' | sort -V | tail -1
}
valid() { [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Numéro de version inattendu : « $1 »." >&2; exit 1; }; }

case "${1:-}" in
  changements)
    published="$(last)"
    if [ -n "$published" ]; then git diff --name-only "v$published" HEAD; else git ls-files; fi |
      grep -vE '^(docs/|\.github/|README|CONTRIBUTING|SECURITY|\.gitignore$)' || true
    ;;
  suivante)
    published="$(last)"
    declared="$(current)"
    valid "$declared"
    level="${2:-}"
    if [ -z "$level" ]; then
      if grep -qiF '[sans version]' <<<"$(git log -1 --format=%B)"; then exit 0; fi
      messages="$(git log --format=%B "${published:+v$published..}HEAD")"
      if grep -qiF '[majeure]' <<<"$messages"; then level=majeure
      elif grep -qiF '[mineure]' <<<"$messages"; then level=mineure
      else level=corrective; fi
    fi
    if [ "$(printf '%s\n' "${published:-0.0.0}" "$declared" | sort -V | tail -1)" = "$declared" ] &&
      [ "$declared" != "$published" ]; then
      echo "$declared"
      exit 0
    fi
    IFS=. read -r major minor patch <<<"$published"
    case "$level" in
      majeure) echo "$((major + 1)).0.0" ;;
      mineure) echo "$major.$((minor + 1)).0" ;;
      corrective) echo "$major.$minor.$((patch + 1))" ;;
      *) echo "Niveau inconnu : « $level »." >&2; exit 1 ;;
    esac
    ;;
  ecrire)
    valid "${2:-}"
    VERSION="$2" perl -0pi -e 's/^version = "[^"]*"/version = "$ENV{VERSION}"/m' Cargo.toml
    # Le verrou porte aussi le numéro : il doit suivre, sinon « --locked » refuserait de compiler.
    VERSION="$2" perl -0pi -e 's/(name = "chantepart[^"]*"\r?\nversion = ")[^"]*/$1$ENV{VERSION}/g' Cargo.lock
    [ "$(current)" = "$2" ]
    ;;
  *)
    sed -n '2,7p' "$0" >&2
    exit 1
    ;;
esac
