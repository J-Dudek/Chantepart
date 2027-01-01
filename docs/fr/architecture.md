# Architecture

[← Retour au README](../../README.md) · [English](../en/architecture.md)

## D'un morceau à la partition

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

## D'une page imprimée à la partition

1. **Pages** : lecture du PDF (hayro) ou de l'image, retrait des ombres, repérage des portées et redressement de la
   page le long de leurs lignes.
2. **Notes** : Audiveris, lancé comme un programme à part, avec Tesseract pour les textes. Les pages douteuses
   sont relues sur une image un peu différente, et les mesures justes de cette seconde lecture complètent la
   première.
3. **Remise en ordre** : réparations, silences comptés, en-tête, découpage en parties, contrôle des durées.
4. **Version simplifiée** : la mélodie passe par le même arrangement que celle d'un morceau.

## Organisation du code

| Dossier | Contenu |
|---|---|
| `crates/chantepart-core` | le moteur, en Rust |
| `crates/chantepart-core/instruments` | un fichier JSON par instrument |
| `crates/chantepart-core/sons` | les sons d'instruments |
| `crates/chantepart-sheets` | la lecture des partitions imprimées |
| `crates/chantepart-cli` | la ligne de commande |
| `apps/desktop` | l'application (Tauri 2, Angular, design-j6n) |

## Sécurité

- L'interface n'accède ni au disque ni au réseau : elle demande au moteur, qui n'ouvre que les fichiers
  désignés par l'utilisateur.
- Politique de contenu stricte ; aucune page extérieure ne peut être affichée.
- Modèles et bibliothèques téléchargés en HTTPS et vérifiés par empreinte SHA-256.
- Mises à jour signées : l'application refuse un paquet sans signature, ou signé pour un autre numéro de version.
- La CI recherche les failles connues à chaque modification et chaque semaine.
