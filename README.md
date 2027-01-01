<div align="center">

<img src="apps/desktop/public/logo.svg" width="104" alt="">

# Chantepart

**Un morceau ou une partition imprimée, écrits pour votre instrument et votre niveau.**

[![CI](https://github.com/J-Dudek/Chantepart/actions/workflows/ci.yml/badge.svg)](https://github.com/J-Dudek/Chantepart/actions/workflows/ci.yml)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-123626)](LICENSE)
![Windows et Linux](https://img.shields.io/badge/Windows%20%7C%20Linux-64%20bits-123626)
![Rust, Tauri et Angular](https://img.shields.io/badge/Rust-Tauri%202%20%7C%20Angular-123626)

Français · [English](README.en.md)

[Télécharger](#télécharger) · [Guide](docs/fr/guide.md) · [Comment ça marche](#comment-ça-marche) · [Contribuer](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/partition-fr-sombre.webp">
  <img src="docs/images/partition-fr-clair.webp" width="900" alt="Une partition photographiée, relue par Chantepart : à gauche les notes à corriger, à droite la même mesure encadrée sur la photo">
</picture>

</div>

Chantepart est une application de bureau gratuite et libre pour les musiciens qui n'ont pas la bonne partition : celle
du morceau n'existe pas, elle est écrite pour un autre instrument, trop difficile, ou à peine lisible sur une photo.

**Tout se passe sur votre ordinateur.** Pas de compte, pas d'abonnement, et ni vos morceaux ni vos partitions ne sont
envoyés sur Internet.

## Ce que fait Chantepart

### 🎤 D'un morceau à une partition

Donnez-lui un MP3 : Chantepart isole la voix, relève la mélodie et l'écrit pour votre instrument.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/morceau-fr-sombre.webp">
  <img src="docs/images/morceau-fr-clair.webp" width="900" alt="La mélodie d'un chant, écrite pour clarinette avec ses accords">
</picture>
</p>

- **28 instruments**, avec la bonne transposition, la bonne clé et la bonne tessiture.
- **3 niveaux**, de débutant à expert : rythmes, armure et étendue s'adaptent.
- **Accords et paroles** ajoutés à la portée, si vous les voulez.
- **Écoute** avec de vrais sons d'instruments, seule ou sur l'accompagnement du morceau débarrassé de la voix.

### 📷 D'une photo à une partition propre

PDF, scan ou photo prise au pupitre : la page est redressée, lue, puis contrôlée mesure par mesure.

- **Les mesures douteuses sont signalées**, et un clic montre la même mesure sur l'original.
- **Correction des notes** à la souris ou au clavier, comme dans MuseScore.
- **Transposition** vers un autre instrument et **version simplifiée**, sans toucher à l'original.
- **Mise en page** en A4, Letter, A5 ou carton de lyre pour jouer en marchant.

### 📚 Une bibliothèque pour l'orchestre

Rangez vos morceaux, dites ce que vous jouez : vos parties passent devant.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/bibliotheque-fr-sombre.webp">
  <img src="docs/images/bibliotheque-fr-clair.webp" width="900" alt="La bibliothèque : les morceaux, et les parties d'un morceau rangées par instrument">
</picture>
</p>

Tout s'exporte en **PDF, MusicXML** (MuseScore, Finale, Sibelius…), **MIDI et WAV**. Le [guide](docs/fr/guide.md)
détaille chaque fonction et les raccourcis clavier.

## Télécharger

Les fichiers sont sur la [page des versions](https://github.com/J-Dudek/Chantepart/releases/latest).

| Système | Version installée | Version portable |
|---|---|---|
| **Windows** 10 et 11 | `windows-x64-setup.exe` | `windows-x64-portable.zip` |
| **Ubuntu, Debian, Mint** | `linux-x64.deb` | `linux-x64-portable.tar.gz` |
| **Fedora** | `linux-x64.rpm` | `linux-x64-portable.tar.gz` |

La version installée se met à jour elle-même. La version portable tient sur une clé USB, sans rien installer.

Il faut un processeur Intel ou AMD 64 bits, 4 Go de mémoire et 600 Mo de disque ; aucune carte graphique. Le détail,
les mises à jour et la désinstallation sont dans [Installer Chantepart](docs/fr/installation.md).

## Ce qu'il faut en attendre

Une machine ne remplace pas une oreille. Chantepart donne une bonne base, que vous terminez en quelques corrections.

| | Bon résultat | Résultat à reprendre |
|---|---|---|
| **Morceau** | voix claire, tempo stable | chœurs superposés, rap, voix noyée dans le mixage |
| **Partition** | scan net : environ 98 notes justes sur 100 ; photo ordinaire : 94 | photo floue ou page gondolée : parfois 60 |

Ces chiffres viennent de nos pages d'essai. Les partitions manuscrites et les tablatures ne sont pas prises en charge.

## Comment ça marche

```mermaid
flowchart LR
    M([Morceau]) --> V[Voix isolée] --> N[Notes] --> R[Rythme, accords<br>et tonalité] --> A
    P([Photo ou PDF]) --> D[Page redressée] --> L[Lecture] --> C[Contrôle<br>des mesures] --> A
    A[Votre instrument<br>et votre niveau] --> G[Gravure] --> E([PDF, MusicXML,<br>MIDI, WAV])
```

Le moteur est écrit en **Rust**, l'application en **Tauri 2** et **Angular**. Chantepart s'appuie sur d'excellents
projets : [Kim Vocal 2](https://github.com/TRvlvr/model_repo) pour isoler la voix,
[GAME](https://github.com/openvpi/GAME) et [Basic Pitch](https://github.com/spotify/basic-pitch) pour les notes,
[Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) pour les paroles,
[Audiveris](https://github.com/Audiveris/audiveris) pour lire les partitions, [Verovio](https://www.verovio.org) pour
les graver et [VSCO 2](https://github.com/sgossner/VSCO-2-CE) pour les sons.

L'[architecture](docs/fr/architecture.md) décrit chaque étape, l'organisation du code et les choix de sécurité.

## Documentation

| Document | Contenu |
|---|---|
| [Guide d'utilisation](docs/fr/guide.md) | toutes les fonctions, les raccourcis clavier |
| [Installation](docs/fr/installation.md) | configuration, mises à jour, désinstallation, poste hors ligne |
| [Architecture](docs/fr/architecture.md) | les étapes du traitement, le code, la sécurité |
| [Contribuer](CONTRIBUTING.md) | compiler, tester, ajouter un instrument ou une traduction |
| [Sécurité](SECURITY.md) | signaler une faille |

## Contribuer

Un instrument manque, une partition est mal lue, un mot sonne faux en anglais ?
[Ouvrez une issue](https://github.com/J-Dudek/Chantepart/issues) ou lisez [comment contribuer](CONTRIBUTING.md).

## Licence et droits

Le code est sous [licence MIT](LICENSE). Les modèles d'analyse ont leurs propres conditions, décrites dans
[LICENCES-TIERCES.md](LICENCES-TIERCES.md) : **GAME interdit l'usage commercial**.

La partition d'une chanson protégée reste soumise au droit d'auteur : gardez-la pour votre usage personnel.

Les captures montrent des œuvres du domaine public : le *Menuet en sol* de Christian Petzold et *Amazing Grace*.
