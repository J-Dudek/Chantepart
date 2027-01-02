#!/usr/bin/env bash
# Essaie scripts/version.sh dans un dépôt jetable.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/version.sh"
CHANTEPART_DEPOT="$(mktemp -d)"
export CHANTEPART_DEPOT
trap 'rm -rf "$CHANTEPART_DEPOT"' EXIT
cd "$CHANTEPART_DEPOT"
git init -q
git config user.name essai
git config user.email essai@example.invalid
git config commit.gpgsign false
git config tag.gpgsign false
printf '[workspace.package]\nversion = "0.1.0"\n\n[dependencies]\nautre = { version = "9.9.9" }\n' >Cargo.toml
printf 'name = "autre"\nversion = "0.1.0"\n\nname = "chantepart-core"\nversion = "0.1.0"\n' >Cargo.lock

commit() { # fichier message
  echo "$2" >>"$1"
  git add . && git commit -qm "$2"
}
expect() { # attendu obtenu
  [ "$1" = "$2" ] || { echo "Attendu « $1 », obtenu « $2 »." >&2; exit 1; }
}

commit code "Premier commit"
expect 0.1.0 "$("$script" suivante)"
git tag v0.1.0
expect "" "$("$script" changements)"
commit README.md "Documentation"
expect "" "$("$script" changements)"
commit code "Une correction"
expect code "$("$script" changements)"
expect 0.1.1 "$("$script" suivante)"
expect 1.0.0 "$("$script" suivante majeure)"
commit code "Une nouveauté [mineure]"
commit code "Une autre correction"
expect 0.2.0 "$("$script" suivante)"
commit code "À garder pour plus tard [sans version]"
expect "" "$("$script" suivante)"
expect 0.1.1 "$("$script" suivante corrective)"
commit code "Tout change [Majeure]"
expect 1.0.0 "$("$script" suivante)"
git tag v0.9.0 && git tag v0.10.0 && git tag vieux && git tag v1.0
commit code "Encore une correction"
expect 0.10.1 "$("$script" suivante)"
"$script" ecrire 0.11.0
expect 0.11.0 "$("$script" suivante)"
expect '[workspace.package] version = "0.11.0"  [dependencies] autre = { version = "9.9.9" }' "$(tr '\n' ' ' <Cargo.toml | sed 's/ $//')"
expect 'name = "autre" version = "0.1.0"  name = "chantepart-core" version = "0.11.0"' "$(tr '\n' ' ' <Cargo.lock | sed 's/ $//')"
if "$script" ecrire 1.2 2>/dev/null; then echo "1.2 aurait dû être refusé." >&2; exit 1; fi
echo "Numéros de version : tout est juste."
