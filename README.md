# Chantepart

Du chant enregistré à la partition. Chantepart écoute un morceau, en isole la voix et écrit la mélodie
pour votre instrument, en trois niveaux de difficulté.

Application de bureau portable pour Windows et Linux. Tout se passe sur l'ordinateur : aucun morceau
n'est envoyé sur Internet.

## Ce que fait l'application

- **Entrée** : MP3, WAV, FLAC, OGG, M4A ou AIFF, 15 minutes au plus.
- **18 instruments** : clarinettes, flûtes, hautbois, basson, saxophones, trompette, cor, trombone,
  euphonium, tuba, violon, alto, violoncelle. La transposition, la clé et la tessiture sont gérées.
- **3 niveaux**

  | | Débutant | Intermédiaire | Expert |
  |---|---|---|---|
  | Rythme | croches au plus, sans syncope | doubles croches | doubles croches et triolets |
  | Armure | 1 altération (2 pour les cordes) | 3 altérations | celle du morceau |
  | Tessiture | réduite | courante | étendue |

- **Correction** : cliquez sur une note pour changer sa hauteur, sa durée, la lier, l'effacer. Tempo,
  mesure et premier temps se règlent aussi.
- **Écoute** : la partition (à vitesse réduite si besoin), la voix isolée, le morceau, ou les deux ensemble.
- **Export** : PDF A4 ou A5, MusicXML (MuseScore, Finale, Sibelius…) et MIDI.

La transcription automatique n'est pas parfaite : comptez quelques corrections. Une voix claire et un
tempo stable donnent les meilleurs résultats ; les chœurs superposés, les moins bons.

**Rap et voix parlée.** Il n'y a pas de mélodie à relever : ces passages sont repérés et écrits en croix sur
une seule note, pour en jouer le rythme. Vous pouvez aussi les laisser en silence.

**Mélodie des instruments.** Le réglage « Mélodie suivie » relève la ligne principale des instruments plutôt
que la voix : utile pour le rap et les morceaux instrumentaux. C'est moins précis, car plusieurs instruments
jouent en même temps : des notes d'accompagnement peuvent s'y glisser.

## Installer

- **Windows** : décompressez le `.zip` et lancez `Chantepart.exe`. Le programme n'est pas signé : Windows
  peut afficher un avertissement (« Informations complémentaires », puis « Exécuter quand même »).
  WebView2 est nécessaire ; il est déjà présent sur Windows 11 et sur les Windows 10 à jour.
- **Linux** : rendez l'`.AppImage` exécutable et lancez-la.

Prévoyez 8 Go de mémoire vive. Sur un petit processeur à 2 cœurs, une chanson de 3 minutes demande environ
3 minutes d'analyse.

Au premier lancement, l'application télécharge ses deux modèles d'analyse (112 Mo) et vérifie leur
empreinte. Sur un poste sans accès à GitHub, ils peuvent être importés à la main.

**Données.** Tant que `portable.txt` est à côté du programme, tout est rangé dans `donnees-chantepart`, au
même endroit. Sous Linux, créez ce dossier à côté de l'AppImage pour obtenir le même effet.

## Raccourcis de l'éditeur

| Touche | Action |
|---|---|
| ← → | note précédente, suivante |
| ↑ ↓ (avec Maj) | un demi-ton (une octave) |
| Inser, Suppr | ajouter une note, la remplacer par un silence |
| Ctrl+Z, Ctrl+Y | annuler, rétablir |
| Espace | écouter, arrêter |
| Ctrl+S (avec Maj) | enregistrer (sous un autre nom) |

## Comment ça marche

1. **Lecture** du fichier et mise à 44,1 kHz (Symphonia, Rubato).
2. **Isolation de la voix** par un réseau MDX-Net (Kim Vocal 2).
3. **Transcription** en notes par [GAME](https://github.com/openvpi/GAME).
4. **Mélodie des instruments** par [Basic Pitch](https://github.com/spotify/basic-pitch), puis suivi de la
   ligne du dessus.
5. **Rythme** : tempo, temps et mesures, d'après l'accompagnement.
6. **Arrangement** : mise en mesure, tonalité, octave, simplification selon le niveau.
7. **Gravure** par [Verovio](https://www.verovio.org).

| Dossier | Contenu |
|---|---|
| `crates/chantepart-core` | le moteur, en Rust |
| `crates/chantepart-core/instruments` | un fichier JSON par instrument |
| `crates/chantepart-cli` | la ligne de commande |
| `apps/desktop` | l'application (Tauri 2, Angular, design-j6n) |

### Ajouter un instrument

Copiez un fichier de `crates/chantepart-core/instruments`, adaptez-le et déclarez-le dans
`src/instrument.rs`. `transposition` est le nombre de demi-tons entre le son réel et la note écrite (2 pour
une clarinette si♭). Les tests vérifient la cohérence du profil.

## Développer

Il faut Rust 1.96 ou plus récent, Node 24 et, sous Linux, `libwebkit2gtk-4.1-dev`, `librsvg2-dev` et
`patchelf`. Toutes les commandes se lancent depuis la racine du dépôt.

```sh
./scripts/onnxruntime.sh linux      # ou windows : récupère et vérifie ONNX Runtime
npm --prefix apps/desktop ci
npm --prefix apps/desktop run tauri dev    # lance l'application (Ctrl+C pour l'arrêter)
```

Tests et version portable :

```sh
npm --prefix apps/desktop test
npm --prefix apps/desktop run e2e   # la première fois : (cd apps/desktop && npx playwright install chromium)
cargo test --workspace
./scripts/portable.sh linux         # résultat dans portable/
```

En ligne de commande :

```sh
export ORT_DYLIB_PATH=apps/desktop/src-tauri/lib/libonnxruntime.so
cargo run --release -p chantepart-cli -- install
cargo run --release -p chantepart-cli -- convert chanson.mp3 -i saxophone-alto -o sortie
```

Pousser une étiquette `v1.2.3` publie les versions Windows et Linux avec leurs empreintes.

## Sécurité

- L'interface n'accède ni au disque ni au réseau : elle demande au moteur, qui n'ouvre que les fichiers
  désignés par l'utilisateur.
- Politique de contenu stricte ; aucune page extérieure ne peut être affichée.
- Modèles et bibliothèques téléchargés en HTTPS et vérifiés par empreinte SHA-256.
- La CI recherche les failles connues à chaque modification et chaque semaine.

## Licences et droits

Le code est sous licence MIT. Les modèles ont leurs propres conditions, voir
[LICENCES-TIERCES.md](LICENCES-TIERCES.md) : **GAME interdit l'usage commercial**.

La partition d'une chanson protégée reste soumise au droit d'auteur. Gardez-la pour votre usage personnel.
