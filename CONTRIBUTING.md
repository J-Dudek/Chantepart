# Contribuer à Chantepart

[← Retour au README](README.md) · [English](CONTRIBUTING.en.md)

Merci de votre aide. Voici les façons les plus simples d'en apporter :

- **Signaler un problème** : [ouvrez une issue](https://github.com/J-Dudek/Chantepart/issues) avec votre système, la
  version de Chantepart et ce que vous attendiez. Ne joignez pas de morceau ni de partition protégés par le droit
  d'auteur : une capture de la mesure concernée suffit souvent.
- **Ajouter un instrument** ou **corriger un texte** : voir plus bas, aucune de ces deux tâches ne demande de connaître
  tout le code.
- **Proposer du code** : pour un changement important, parlez-en d'abord dans une issue. Une demande de fusion doit
  passer les tests, et en ajouter pour ce qu'elle change.

Les commentaires, les tests et les messages de commit sont en français, les identifiants en anglais. L'organisation du
code est décrite dans [l'architecture](docs/fr/architecture.md).

## Préparer son poste

Il faut Rust 1.96 ou plus récent, Node 24 et, sous Linux, `libwebkit2gtk-4.1-dev`, `librsvg2-dev`,
`libasound2-dev` et `patchelf`. Toutes les commandes se lancent depuis la racine du dépôt.

```sh
./scripts/onnxruntime.sh linux      # ou windows : récupère et vérifie ONNX Runtime
npm --prefix apps/desktop ci
npm --prefix apps/desktop run tauri dev    # lance l'application (Ctrl+C pour l'arrêter)
```

## Tester

Tests et paquets (sous Linux, ceux-ci demandent aussi `gstreamer1.0-plugins-good`, `gstreamer1.0-pulseaudio`,
`gstreamer1.0-alsa` et `rpm`) :

```sh
npm --prefix apps/desktop run lint
npm --prefix apps/desktop test
npm --prefix apps/desktop run e2e   # la première fois : (cd apps/desktop && npx playwright install chromium)
npm --prefix apps/desktop run build  # l'application se compile avec son interface
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/paquets.sh linux          # versions portable et installables, dans paquets/
```

## Essayer en ligne de commande

```sh
export ORT_DYLIB_PATH=apps/desktop/src-tauri/lib/libonnxruntime.so
cargo run --release -p chantepart-cli -- install
cargo run --release -p chantepart-cli -- convert chanson.mp3 -i saxophone-alto -o sortie
cargo run --release -p chantepart-cli -- lire page1.jpg page2.jpg -o sortie
```

Les messages et les partitions sont dans la langue du système ; `--langue fr` ou `--langue en` l'impose.

## Ajouter un instrument

Copiez un fichier de `crates/chantepart-core/instruments`, adaptez-le et déclarez-le dans
`src/instrument.rs`. `transposition` est le nombre de demi-tons entre le son réel et la note écrite (2 pour
une clarinette si♭). `name` et `family` se donnent en français et en anglais. `sound.bank` désigne une banque
de `crates/chantepart-core/sons` et `sound.shift` le décalage de registre. Les tests vérifient la cohérence du
profil.

Les banques sont préparées par `scripts/sons.py` à partir d'enregistrements libres.

## Ajouter ou corriger un texte

Un texte s'écrit toujours dans les deux langues. Ceux de l'interface sont dans
`apps/desktop/src/app/core/i18n` : `fr.ts` donne leur forme, et `en.ts` ne compile que s'il les a tous. Ceux du
moteur passent par `text!("en français", "in English")` ; l'interface affiche l'un ou l'autre.

## La CI

- **Une branche** : tests rapides de ce qui a changé, moteur ou interface. Rien pour la documentation seule.
- **Une demande de fusion** : tout, des vrais modèles à l'installation des paquets sous Windows et Linux. En brouillon,
  elle s'en tient aux tests rapides.
- **La fusion dans `main`** : paquets, essais, publication. Les tests et l'essai de mise à jour ne sont refaits que
  si `main` a avancé depuis la demande de fusion.

## Publier une version

Fusionner dans `main` publie une version : la CI choisit le numéro, construit les paquets, les essaie (installation, mise
à jour, désinstallation), les signe et les publie. Les applications installées proposent alors cette version.

Le numéro se choisit dans le titre de la demande de fusion ou dans un message de commit :

| Mention | Version suivante, après 0.1.4 |
|---|---|
| aucune | 0.1.5, pour une correction |
| `[mineure]` | 0.2.0, pour une nouveauté |
| `[majeure]` | 1.0.0 |
| `[sans version]` | rien n'est publié ; ces changements partiront avec la version suivante |

Un changement qui ne touche que la documentation ou la CI ne publie rien. Le dernier numéro publié est celui de la
dernière étiquette ; celui de `Cargo.toml` n'a pas à être changé. Pour publier sans fusion, lancez le workflow « CI » à la
main depuis `main`, dans l'onglet Actions.

La première fois, il faut créer la clé qui signe les mises à jour. Gardez-en une copie en lieu sûr : sans elle, les
applications déjà installées refuseraient toute nouvelle version.

```sh
cd apps/desktop
npx tauri signer generate -w CLE      # CLE : un fichier hors du dépôt ; choisissez un mot de passe
gh secret set TAURI_SIGNING_PRIVATE_KEY < CLE
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
gh variable set CHANTEPART_CLE_PUBLIQUE < CLE.pub
```
