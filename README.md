# Chantepart

[English](README.en.md)

Un morceau ou une partition imprimée, écrits pour votre instrument et votre niveau.

- **Depuis un morceau**, Chantepart isole la voix et écrit la mélodie, en trois niveaux de difficulté.
- **Depuis une partition** (PDF, scan ou photo), il relit la musique, vous aide à la corriger, la transpose,
  la simplifie et la remet en page.

Application de bureau pour Windows et Linux, à installer ou portable, en français et en anglais. Tout se passe sur
l'ordinateur : ni morceau ni partition ne sont envoyés sur Internet.

## Depuis un morceau

- **Entrée** : MP3, WAV, FLAC, OGG, M4A ou AIFF, 15 minutes au plus, ou un chant pris au micro.
- **28 instruments** : clarinettes, flûtes, hautbois, basson, saxophones, trompettes, cornet, bugle, cors,
  trombones, euphoniums, tubas et contrebasses, violon, alto, violoncelle. La transposition, la clé et la
  tessiture sont gérées.
- **3 niveaux**

  | | Débutant | Intermédiaire | Expert |
  |---|---|---|---|
  | Rythme | croches au plus, sans syncope | doubles croches | doubles croches et triolets |
  | Armure | 1 altération (2 pour les cordes) | 3 altérations | celle du morceau |
  | Tessiture | réduite | courante | étendue |

- **Correction** : changez la hauteur, la durée ou la place d'une note, ou de plusieurs à la fois (Maj+clic).
  Vos corrections suivent le morceau : elles restent quand vous changez d'instrument, de niveau, de tempo ou
  de mesure.
- **Morceaux en boucle** : une correction peut valoir pour toutes les boucles identiques, et un passage mis au
  propre se recopie sur celles qui lui ressemblent.
- **Mesures** : 2/4, 3/4, 4/4, 6/8, 9/8 et 12/8, trouvées automatiquement ou imposées.
- **En plus des notes** : accords (dans le ton de l'instrument ou pour piano et guitare), barres de reprise,
  paroles.
- **Écoute** : la partition jouée par de vrais sons d'instruments (à vitesse réduite si besoin), seule ou sur
  l'accompagnement du morceau débarrassé de la voix ; ou bien la voix isolée, ou le morceau.
  La sélection peut tourner en boucle, pour travailler un passage.
- **Export** : PDF A4, Letter (États-Unis), A5 ou carton de lyre (A5 couché, en gros), MusicXML (MuseScore,
  Finale, Sibelius…), MIDI et WAV. « Plusieurs pupitres » écrit d'un coup un PDF par instrument, tous
  dans la même tonalité ; chacun reçoit la même mélodie, ce n'est pas une harmonisation.
- **Projet** : le fichier `.chantepart` garde l'analyse, les corrections et le son (environ 2 Mo par minute). Le
  partager revient donc à partager le morceau.

La transcription automatique n'est pas parfaite : comptez quelques corrections. Une voix claire et un
tempo stable donnent les meilleurs résultats ; les chœurs superposés, les moins bons.

**Passages dits, rap et voix parlée.** Quand un chanteur dit sa phrase au lieu de la tenir, l'air est encore là :
Chantepart suit l'intonation et la pose sur la gamme et les accords, comme le ferait un arrangeur. Pour un vrai
rap, le résultat est une proposition, pas une transcription. Les mesures concernées sont signalées. Vous pouvez
aussi n'écrire que le rythme, ou laisser ces passages en silence.

**Mélodie des instruments.** Le réglage « Mélodie suivie » relève la ligne principale des instruments plutôt
que la voix : utile pour le rap et les morceaux instrumentaux. C'est moins précis, car plusieurs instruments
jouent en même temps : des notes d'accompagnement peuvent s'y glisser.

**Paroles.** Elles demandent un modèle de plus (490 Mo, 700 Mo une fois installé), proposé à la première
demande. Il reconnaît 25 langues d'Europe, dont le français. Les mots et leur place sont à relire, surtout
quand le chant est rapide : chaque syllabe se corrige sous sa note, avec un tiret final si le mot continue.

**Accords.** Seuls les accords majeurs et mineurs sont reconnus. Ils viennent de l'accompagnement : une voix
seule n'en donne pas.

## Depuis une partition

- **Entrée** : PDF, JPEG, PNG, TIFF, WebP, BMP ou GIF, 40 pages au plus, et MusicXML. Plusieurs photos
  forment les pages d'une même partition.
- **Nettoyage** : ombres, page de biais, tournée ou gondolée, lignes trop pâles. Chaque page est remise à plat
  avant d'être lue.
- **Lecture** par [Audiveris](https://github.com/Audiveris/audiveris) : notes, rythmes, nuances, articulations,
  reprises, silences comptés, tempo, titre et instrument. Un fichier qui contient plusieurs parties est découpé, une
  partie par instrument. Une partie imprimée deux fois par feuille n'en fait qu'une : les exemplaires se
  complètent. Une page illisible est signalée, sans faire perdre les autres.
- **Contrôle** : les mesures dont la durée ne tombe pas juste sont relues, puis signalées en rouge. Un clic
  montre la même mesure sur l'original, à côté.
- **Correction** : hauteur, durée, altérations, accords, ajout et retrait de notes ou de mesures, armure,
  chiffrage, silences à compter.
- **Transposition** vers les 28 instruments, et **simplification** de la mélodie selon les trois niveaux. Chaque
  version s'ajoute à côté de l'original, qui ne change pas.
- **Écoute** avec le son de l'instrument, reprises, nuances et points d'orgue compris.
- **Mise en page** en A4, Letter, A5 ou pour lyre : taille des portées, espace entre les lignes, mesures par
  ligne, ou tout sur une seule page.
- **Retour de MuseScore** : une partie corrigée ailleurs reprend sa place, avec le même en-tête et la même mise en
  page.
- **Export** en PDF, MusicXML, MIDI et WAV, partie par partie ou toutes d'un coup.

Sur nos pages d'essai, environ 98 notes sur 100 sont exactes avec un scan net et 94 avec une photo ordinaire.
Avec une photo floue, très penchée ou d'une page gondolée, on peut tomber à 65 : mieux vaut alors la reprendre,
bien à plat et bien éclairée. Les partitions manuscrites et les tablatures ne sont pas prises en charge.

Le moteur de lecture (116 Mo) est téléchargé à la première partition. Il demande un ordinateur 64 bits à
processeur Intel ou AMD. Comptez une demi-minute par page.

## Bibliothèque

- **Ranger** : « Ranger… » place la partition ouverte dans la bibliothèque, comme nouveau morceau ou avec les parties
  d'un morceau déjà présent. Une mélodie tirée d'un enregistrement s'y range aussi.
- **Retrouver** : les morceaux se cherchent par titre ou par auteur, et leurs parties sont rangées par instrument et
  par voix. Dites ce que vous jouez : vos parties passent devant.
- **Distribuer** : une partie, toutes les voix d'un instrument ou le morceau entier, en PDF ou en MusicXML.

La bibliothèque est un simple dossier de projets `.chantepart`, dans « Documents/Chantepart » (ou à côté de la
version portable). Vous pouvez en choisir un autre, par exemple un dossier partagé entre musiciens.

## Configuration minimale

| | Minimum | Conseillé |
|---|---|---|
| Système | Windows 10 à jour ou Windows 11 ; Linux sorti depuis 2022 (Ubuntu 22.04, Debian 12, Fedora…) | |
| Processeur | Intel ou AMD, 64 bits, 2 cœurs | 4 cœurs |
| Mémoire vive | 4 Go | 8 Go |
| Disque | 600 Mo, ou 1,3 Go avec les paroles | |
| Écran | 1024 × 768 | 1440 × 900 |
| Internet | à l'installation et à la première utilisation | |

Il n'y a pas de version pour Mac, ni pour les processeurs ARM. Aucune carte graphique n'est nécessaire.

Sur un petit processeur à 2 cœurs, une chanson de 3 minutes demande environ 3 minutes d'analyse, et une page de
partition une demi-minute.

## Installer

Tout se trouve sur la [page des versions](https://github.com/J-Dudek/chantepart/releases/latest). Il n'y a rien à
compiler.

| Système | Version installée | Version portable |
|---|---|---|
| Windows | `windows-x64-setup.exe` | `windows-x64-portable.zip` |
| Ubuntu, Debian, Mint | `linux-x64.deb` | `linux-x64-portable.tar.gz` |
| Fedora | `linux-x64.rpm` | `linux-x64-portable.tar.gz` |

- **Version installée** : elle a sa place dans le menu, ouvre les projets `.chantepart` d'un double-clic et se met
  à jour elle-même. Sous Windows, elle s'installe sans droits d'administrateur. Sous Linux, ouvrez le paquet, ou
  tapez `sudo apt install ./Chantepart-….deb` (`sudo dnf install ./Chantepart-….rpm` sur Fedora).
- **Version portable** : décompressez l'archive où vous voulez, sur une clé USB par exemple, et lancez
  `Chantepart.exe` ou `Chantepart.AppImage`.

Le programme n'est pas signé auprès de Microsoft : Windows peut afficher un avertissement (« Informations
complémentaires », puis « Exécuter quand même »). WebView2 est nécessaire ; il est déjà présent sur Windows 11 et
sur les Windows 10 à jour, et l'installeur l'ajoute s'il manque.

**Mises à jour.** À chaque lancement, l'application demande à GitHub s'il existe une version plus récente, et vous la
propose. La version installée la télécharge, vérifie sa signature, l'installe et se rouvre ; sous Linux, le système
demande votre mot de passe. La version portable ouvre la page de téléchargement : remplacez le programme, et
gardez le dossier `donnees-chantepart`. Rien d'autre n'est envoyé, et la case au bas de l'accueil coupe cette
recherche.

**Désinstaller.** Passez par les paramètres de Windows, ou par `sudo apt remove chantepart` (`sudo dnf remove
chantepart`). Vos projets restent. Les modèles et les réglages aussi : sous Windows, la désinstallation propose
de les effacer ; sous Linux, supprimez `~/.local/share/fr.byj6n.chantepart`. Une version portable s'efface avec son
dossier.

Au premier morceau, l'application télécharge ses deux modèles d'analyse (112 Mo) ; à la première partition, le
moteur de lecture (116 Mo). Leur empreinte est vérifiée. Sur un poste sans accès à GitHub, ces fichiers peuvent
être importés à la main.

**Données.** La version portable range tout dans `donnees-chantepart`, à côté d'elle, tant que `portable.txt`
(Windows) ou ce dossier (Linux) s'y trouve. La version installée utilise votre dossier personnel.

**Langue.** L'application suit la langue du système : le français s'il est en français, l'anglais sinon. Un
menu, sur l'accueil et au bas des réglages, permet d'en changer à tout moment ; ce choix est retenu.

## Raccourcis

Pour un morceau :

| Touche | Action |
|---|---|
| ← → | note précédente, suivante |
| ↑ ↓ (avec Maj) | un demi-ton (une octave) |
| Maj+clic, Maj+← → | étendre la sélection |
| Ctrl+clic, Ctrl+A | ajouter une note à la sélection, tout prendre |
| Alt+← → | avancer, retarder d'une double croche |
| Inser, Suppr | ajouter une note, la remplacer par un silence |
| Ctrl+Z, Ctrl+Y | annuler, rétablir |
| Espace | écouter, arrêter |
| Ctrl+S (avec Maj) | enregistrer (sous un autre nom) |

Pour une partition, comme dans MuseScore :

| Touche | Action |
|---|---|
| ← → | note précédente, suivante |
| ↑ ↓ (avec Ctrl) | un degré (une octave) |
| 7, 6, 5, 4, 3, 2 | ronde, blanche, noire, croche, double, triple croche |
| . | pointer |
| + ou Inser, 0 | ajouter une note, un silence |
| Suppr | remplacer par un silence, puis le retirer |

## Comment ça marche

1. **Lecture** du fichier et mise à 44,1 kHz (Symphonia, Rubato).
2. **Isolation de la voix** par un réseau MDX-Net (Kim Vocal 2).
3. **Transcription** en notes par [GAME](https://github.com/openvpi/GAME).
4. **Mélodie des instruments** par [Basic Pitch](https://github.com/spotify/basic-pitch), puis suivi de la
   ligne du dessus.
5. **Rythme** : tempo, temps et mesures, d'après l'accompagnement et ses changements d'accords.
6. **Arrangement** : mise en mesure, tonalité, octave, simplification selon le niveau, puis corrections de
   l'utilisateur, retenues en secondes et en sons réels.
7. **Paroles**, sur demande, par
   [Parakeet TDT](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3).
8. **Gravure** par [Verovio](https://www.verovio.org).

Pour une partition imprimée :

1. **Pages** : lecture du PDF (hayro) ou de l'image, retrait des ombres, repérage des portées et redressement de la
   page le long de leurs lignes.
2. **Notes** : Audiveris, lancé comme un programme à part, avec Tesseract pour les textes. Les pages douteuses
   sont relues sur une image un peu différente, et les mesures justes de cette seconde lecture complètent la
   première.
3. **Remise en ordre** : réparations, silences comptés, en-tête, découpage en parties, contrôle des durées.
4. **Version simplifiée** : la mélodie passe par le même arrangement que celle d'un morceau.

| Dossier | Contenu |
|---|---|
| `crates/chantepart-core` | le moteur, en Rust |
| `crates/chantepart-core/instruments` | un fichier JSON par instrument |
| `crates/chantepart-core/sons` | les sons d'instruments |
| `crates/chantepart-sheets` | la lecture des partitions imprimées |
| `crates/chantepart-cli` | la ligne de commande |
| `apps/desktop` | l'application (Tauri 2, Angular, design-j6n) |

### Ajouter un instrument

Copiez un fichier de `crates/chantepart-core/instruments`, adaptez-le et déclarez-le dans
`src/instrument.rs`. `transposition` est le nombre de demi-tons entre le son réel et la note écrite (2 pour
une clarinette si♭). `name` et `family` se donnent en français et en anglais. `sound.bank` désigne une banque
de `crates/chantepart-core/sons` et `sound.shift` le décalage de registre. Les tests vérifient la cohérence du
profil.

Les banques sont préparées par `scripts/sons.py` à partir d'enregistrements libres.

### Ajouter ou corriger un texte

Un texte s'écrit toujours dans les deux langues. Ceux de l'interface sont dans
`apps/desktop/src/app/core/i18n` : `fr.ts` donne leur forme, et `en.ts` ne compile que s'il les a tous. Ceux du
moteur passent par `text!("en français", "in English")` ; l'interface affiche l'un ou l'autre.

## Développer

Cette partie ne concerne que ceux qui modifient le code.

Il faut Rust 1.96 ou plus récent, Node 24 et, sous Linux, `libwebkit2gtk-4.1-dev`, `librsvg2-dev`,
`libasound2-dev` et `patchelf`. Toutes les commandes se lancent depuis la racine du dépôt.

```sh
./scripts/onnxruntime.sh linux      # ou windows : récupère et vérifie ONNX Runtime
npm --prefix apps/desktop ci
npm --prefix apps/desktop run tauri dev    # lance l'application (Ctrl+C pour l'arrêter)
```

Tests et paquets (sous Linux, ceux-ci demandent aussi `gstreamer1.0-plugins-good`, `gstreamer1.0-pulseaudio`,
`gstreamer1.0-alsa` et `rpm`) :

```sh
npm --prefix apps/desktop test
npm --prefix apps/desktop run e2e   # la première fois : (cd apps/desktop && npx playwright install chromium)
cargo test --workspace
./scripts/paquets.sh linux          # versions portable et installables, dans paquets/
```

En ligne de commande :

```sh
export ORT_DYLIB_PATH=apps/desktop/src-tauri/lib/libonnxruntime.so
cargo run --release -p chantepart-cli -- install
cargo run --release -p chantepart-cli -- convert chanson.mp3 -i saxophone-alto -o sortie
cargo run --release -p chantepart-cli -- lire page1.jpg page2.jpg -o sortie
```

Les messages et les partitions sont dans la langue du système ; `--langue fr` ou `--langue en` l'impose.

### Publier une version

1. Changez `version` dans `Cargo.toml`, lancez `cargo check` et validez.
2. Poussez l'étiquette du même numéro : `git tag v1.2.3 && git push origin v1.2.3`.

La CI construit les paquets, les essaie (installation, mise à jour, désinstallation), les signe et les publie. Les
applications installées proposent alors cette version.

La première fois, il faut créer la clé qui signe les mises à jour. Gardez-en une copie en lieu sûr : sans elle, les
applications déjà installées refuseraient toute nouvelle version.

```sh
cd apps/desktop
npx tauri signer generate -w ~/.tauri/chantepart.key      # choisissez un mot de passe
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/chantepart.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
gh variable set CHANTEPART_CLE_PUBLIQUE < ~/.tauri/chantepart.key.pub
```

## Sécurité

- L'interface n'accède ni au disque ni au réseau : elle demande au moteur, qui n'ouvre que les fichiers
  désignés par l'utilisateur.
- Politique de contenu stricte ; aucune page extérieure ne peut être affichée.
- Modèles et bibliothèques téléchargés en HTTPS et vérifiés par empreinte SHA-256.
- Mises à jour signées : l'application refuse un paquet sans signature, ou signé pour un autre numéro de version.
- La CI recherche les failles connues à chaque modification et chaque semaine.

## Licences et droits

Le code est sous licence MIT. Les modèles ont leurs propres conditions, voir
[LICENCES-TIERCES.md](LICENCES-TIERCES.md) : **GAME interdit l'usage commercial**.

La partition d'une chanson protégée reste soumise au droit d'auteur. Gardez-la pour votre usage personnel.
