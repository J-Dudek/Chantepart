# Guide d'utilisation

[← Retour au README](../../README.md) · [English](../en/guide.md)

- [Depuis un morceau](#depuis-un-morceau)
- [Depuis une partition](#depuis-une-partition)
- [Mise en page et export](#mise-en-page-et-export)
- [Bibliothèque](#bibliothèque)
- [Raccourcis clavier](#raccourcis-clavier)
- [Langue](#langue)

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
- **Retour de MuseScore** : une partie corrigée ailleurs reprend sa place, avec le même en-tête et la même mise en
  page.

Sur nos pages d'essai, environ 98 notes sur 100 sont exactes avec un scan net et 94 avec une photo ordinaire.
Avec une photo floue, très penchée ou d'une page gondolée, on peut tomber à 60 : mieux vaut alors la reprendre,
bien à plat et bien éclairée. Les partitions manuscrites et les tablatures ne sont pas prises en charge.

Le moteur de lecture (116 Mo) est téléchargé à la première partition. Il demande un ordinateur 64 bits à
processeur Intel ou AMD. Comptez une demi-minute par page.

## Mise en page et export

Pour une partition, les deux se trouvent en haut de la fenêtre : « Mise en page » à côté de « Notes », et « Exporter »
à droite.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../images/mise-en-page-fr-sombre.webp">
  <img src="../images/mise-en-page-fr-clair.webp" width="800" alt="La mise en page : papier, taille des portées, espace entre les lignes, mesures par ligne">
</picture>
</p>

- **Papier** : A4, Letter (États-Unis), A5 ou carton de lyre (A5 couché, en gros).
- **Réglages** : taille des portées, espace entre les lignes, mesures par ligne, ou tout sur une seule page.
- **Formats** : PDF, MusicXML, MIDI et WAV, partie par partie ou toutes d'un coup.

## Bibliothèque

- **Ranger** : « Ranger… » place la partition ouverte dans la bibliothèque, comme nouveau morceau ou avec les parties
  d'un morceau déjà présent. Une mélodie tirée d'un enregistrement s'y range aussi.
- **Retrouver** : les morceaux se cherchent par titre ou par auteur, et leurs parties sont rangées par instrument et
  par voix. Dites ce que vous jouez : vos parties passent devant.
- **Distribuer** : une partie, toutes les voix d'un instrument ou le morceau entier, en PDF ou en MusicXML.

La bibliothèque est un simple dossier de projets `.chantepart`, dans « Documents/Chantepart » (ou à côté de la
version portable). Vous pouvez en choisir un autre, par exemple un dossier partagé entre musiciens.

## Raccourcis clavier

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

## Langue

L'application suit la langue du système : le français s'il est en français, l'anglais sinon. Un
menu, sur l'accueil et au bas des réglages, permet d'en changer à tout moment ; ce choix est retenu.
