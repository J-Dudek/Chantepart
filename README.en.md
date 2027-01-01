<div align="center">

<img src="apps/desktop/public/logo.svg" width="104" alt="">

# Chantepart

**A song or a printed score, written for your instrument and your level.**

[![CI](https://github.com/J-Dudek/Chantepart/actions/workflows/ci.yml/badge.svg)](https://github.com/J-Dudek/Chantepart/actions/workflows/ci.yml)
[![MIT license](https://img.shields.io/badge/license-MIT-123626)](LICENSE)
![Windows and Linux](https://img.shields.io/badge/Windows%20%7C%20Linux-64--bit-123626)
![Rust, Tauri and Angular](https://img.shields.io/badge/Rust-Tauri%202%20%7C%20Angular-123626)

[Français](README.md) · English

[Download](#download) · [Guide](docs/en/guide.md) · [How it works](#how-it-works) · [Contribute](CONTRIBUTING.en.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/partition-en-sombre.webp">
  <img src="docs/images/partition-en-clair.webp" width="900" alt="A photographed score read by Chantepart: the notes to correct on the left, the same measure framed on the photo on the right">
</picture>

</div>

Chantepart is a free, open-source desktop app for musicians who do not have the right sheet music: the song has none, it
is written for another instrument, it is too difficult, or it is barely readable on a photo.

**Everything happens on your computer.** No account, no subscription, and neither your songs nor your scores are ever
sent over the Internet.

## What Chantepart does

### 🎤 From a song to a score

Give it an MP3: Chantepart isolates the voice, picks out the melody and writes it for your instrument.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/morceau-en-sombre.webp">
  <img src="docs/images/morceau-en-clair.webp" width="900" alt="The melody of a sung hymn, written for clarinet with its chords">
</picture>
</p>

- **28 instruments**, with the right transposition, clef and range.
- **3 levels**, from beginner to expert: rhythms, key signature and range adapt.
- **Chords and lyrics** added to the staff, if you want them.
- **Playback** with real instrument sounds, alone or over the song's backing track with the voice removed.

### 📷 From a photo to a clean score

A PDF, a scan or a photo taken at the music stand: the page is straightened, read, then checked measure by measure.

- **Doubtful measures are pointed out**, and one click shows the same measure on the original.
- **Note editing** with the mouse or the keyboard, as in MuseScore.
- **Transposition** to another instrument and a **simplified version**, without touching the original.
- **Page layout** in A4, US Letter, A5 or lyre size, to play while marching.

### 📚 A library for the whole band

File your pieces and say what you play: your parts come first.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/bibliotheque-en-sombre.webp">
  <img src="docs/images/bibliotheque-en-clair.webp" width="900" alt="The library: the pieces, and the parts of one piece sorted by instrument">
</picture>
</p>

Everything can be exported to **PDF, MusicXML** (MuseScore, Finale, Sibelius…), **MIDI and WAV**. The
[guide](docs/en/guide.md) describes every feature and the keyboard shortcuts.

## Download

The files are on the [releases page](https://github.com/J-Dudek/Chantepart/releases/latest).

| System | Installed version | Portable version |
|---|---|---|
| **Windows** 10 and 11 | `windows-x64-setup.exe` | `windows-x64-portable.zip` |
| **Ubuntu, Debian, Mint** | `linux-x64.deb` | `linux-x64-portable.tar.gz` |
| **Fedora** | `linux-x64.rpm` | `linux-x64-portable.tar.gz` |

The installed version updates itself. The portable version fits on a USB stick, with nothing to install.

You need a 64-bit Intel or AMD processor, 4 GB of memory and 600 MB of disk space; no graphics card. Details, updates
and removal are covered in [Installing Chantepart](docs/en/installation.md).

## What to expect

A machine does not replace an ear. Chantepart gives you a good starting point, which you finish with a few corrections.

| | Good result | Needs more work |
|---|---|---|
| **Song** | clear voice, steady tempo | stacked backing vocals, rap, a voice buried in the mix |
| **Score** | clean scan: about 98 notes right out of 100; ordinary photo: 94 | blurred photo or curved page: sometimes 60 |

These figures come from our test pages. Handwritten scores and tablature are not supported.

## How it works

```mermaid
flowchart LR
    M([Song]) --> V[Isolated voice] --> N[Notes] --> R[Rhythm, chords<br>and key] --> A
    P([Photo or PDF]) --> D[Straightened page] --> L[Reading] --> C[Measure<br>check] --> A
    A[Your instrument<br>and your level] --> G[Engraving] --> E([PDF, MusicXML,<br>MIDI, WAV])
```

The engine is written in **Rust**, the app in **Tauri 2** and **Angular**. Chantepart builds on excellent
projects: [Kim Vocal 2](https://github.com/TRvlvr/model_repo) to isolate the voice,
[GAME](https://github.com/openvpi/GAME) and [Basic Pitch](https://github.com/spotify/basic-pitch) for the notes,
[Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) for the lyrics,
[Audiveris](https://github.com/Audiveris/audiveris) to read scores, [Verovio](https://www.verovio.org) to engrave them,
and [VSCO 2](https://github.com/sgossner/VSCO-2-CE) for the sounds.

The [architecture](docs/en/architecture.md) page describes each step, how the code is organized and the security choices.

## Documentation

| Document | Contents |
|---|---|
| [User guide](docs/en/guide.md) | every feature, keyboard shortcuts |
| [Installation](docs/en/installation.md) | requirements, updates, removal, offline computers |
| [Architecture](docs/en/architecture.md) | processing steps, code, security |
| [Contributing](CONTRIBUTING.en.md) | building, testing, adding an instrument or a translation |
| [Security](SECURITY.md) | reporting a vulnerability |

## Contributing

An instrument is missing, a score is misread, a word sounds wrong?
[Open an issue](https://github.com/J-Dudek/Chantepart/issues) or read [how to contribute](CONTRIBUTING.en.md).

## License and rights

The code is under the [MIT license](LICENSE). The analysis models have their own terms, described in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md): **GAME forbids commercial use**.

The score of a copyrighted song is still covered by copyright: keep it for your personal use.

The screenshots show works in the public domain: Christian Petzold's *Minuet in G* and *Amazing Grace*.
