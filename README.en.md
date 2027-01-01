# Chantepart

[Français](README.md)

A song or a printed score, written for your instrument and your level.

- **From a song**, Chantepart isolates the voice and writes down the melody, at three levels of difficulty.
- **From a score** (PDF, scan or photo), it reads the music, helps you correct it, transposes it, simplifies it
  and lays it out again.

It is a portable desktop app for Windows and Linux, in English and French. Everything happens on your computer:
no song or score is ever sent over the Internet.

## From a song

- **Input**: MP3, WAV, FLAC, OGG, M4A or AIFF, up to 15 minutes, or your own singing through the microphone.
- **28 instruments**: clarinets, flutes, oboe, bassoon, saxophones, trumpets, cornet, flugelhorn, horns,
  trombones, euphoniums, tubas and basses, violin, viola, cello. Transposition, clef and range are taken care of.
- **3 levels**

  | | Beginner | Intermediate | Expert |
  |---|---|---|---|
  | Rhythm | eighth notes at most, no syncopation | 16th notes | 16th notes and triplets |
  | Key signature | 1 accidental (2 for strings) | 3 accidentals | the song's own |
  | Range | narrow | usual | extended |

- **Corrections**: change the pitch, duration or position of one note, or of several at once (Shift+click).
  Your corrections follow the song: they stay when you change instrument, level, tempo or time signature.
- **Loop-based songs**: a correction can apply to every identical loop, and a passage you have cleaned up can be
  copied to the loops that resemble it.
- **Time signatures**: 2/4, 3/4, 4/4, 6/8, 9/8 and 12/8, detected automatically or set by you.
- **Besides the notes**: chords (in the instrument's key, or for piano and guitar), repeat signs, lyrics.
- **Playback**: the score played with real instrument sounds (slowed down if you like), on its own or over the
  song's backing track with the voice removed; or the isolated voice, or the song itself. The selection can be
  looped to practice a passage.
- **Export**: PDF in A4, US Letter, A5 or lyre size (A5 landscape, large print), MusicXML (MuseScore, Finale,
  Sibelius…), MIDI and WAV. "Several instruments at once" writes one PDF per instrument, all in the same key;
  each one gets the same melody, so this is not a harmonization.
- **Project**: the `.chantepart` file holds the analysis, the corrections and the sound (about 2 MB per minute).
  Sharing it therefore means sharing the song.

Automatic transcription is not perfect: expect to make a few corrections. A clear voice and a steady tempo give
the best results, stacked backing vocals the worst.

**Spoken passages and rap.** When a singer speaks a line instead of holding it, the tune is still there:
Chantepart follows the intonation and fits it to the scale and the chords, as an arranger would. For actual rap,
the result is a suggestion, not a transcription. The measures concerned are pointed out. You can also write only
the rhythm, or leave these passages as rests.

**Instrumental melody.** The "Melody to follow" setting picks up the main line of the instruments instead of the
voice, which helps with rap and instrumental music. It is less accurate because several instruments play at the
same time: some accompaniment notes may slip in.

**Lyrics.** They need one more model (490 MB, 700 MB once installed), offered the first time you ask for them. It
recognizes 25 European languages, including English and French. The words and their position need proofreading,
especially in fast songs: each syllable can be corrected under its note, with a final hyphen if the word goes on.

**Chords.** Only major and minor chords are recognized. They come from the backing track: a voice on its own has
none.

## From a score

- **Input**: PDF, JPEG, PNG, TIFF, WebP, BMP or GIF, up to 40 pages, and MusicXML. Several photos make up the
  pages of a single score.
- **Cleaning**: shadows, skewed, rotated or curved pages, faint lines. Every page is flattened before it is read.
- **Reading** with [Audiveris](https://github.com/Audiveris/audiveris): notes, rhythms, dynamics, articulations,
  repeats, multi-measure rests, tempo, title and instrument. A file that contains several parts is split, one
  part per instrument. A part printed twice per sheet makes only one: the copies complete each other. A page that
  cannot be read is reported, without losing the others.
- **Checking**: measures whose length does not add up are read again, then shown in red. One click shows the same
  measure on the original, side by side.
- **Corrections**: pitch, duration, accidentals, chords, adding and removing notes or measures, key signature,
  time signature, multi-measure rests.
- **Transposition** to any of the 28 instruments, and **simplification** of the melody to any of the three levels.
  Each version is added next to the original, which does not change.
- **Playback** with the sound of the instrument, including repeats, dynamics and fermatas.
- **Page layout** in A4, US Letter, A5 or lyre size: staff size, space between lines, measures per line, or
  everything on a single page.
- **Export** to PDF, MusicXML, MIDI and WAV, part by part or all at once.

On our test pages, about 98 notes out of 100 are right with a clean scan, and 94 with an ordinary photo. With a
photo that is blurred, taken at a steep angle or shows a curved page, this can drop to 65: it is then better to
take it again, flat and well lit. Handwritten scores and tablature are not supported.

The reading engine (116 MB) is downloaded with your first score. It requires a 64-bit computer with an Intel or
AMD processor. Allow about half a minute per page.

## Installing

There is nothing to install or compile. Download the archive for your system from the
[releases page](https://github.com/J-Dudek/chantepart/releases/latest).

- **Windows**: unzip the `.zip` and run `Chantepart.exe`. The program is not signed, so Windows may show a warning
  ("More info", then "Run anyway"). WebView2 is required; it is already there on Windows 11 and on up-to-date
  Windows 10.
- **Linux** (Ubuntu 22.04, Debian 12, Fedora or later): extract the `.tar.gz` and run `Chantepart.AppImage`.

Plan for 4 GB of free memory. On a small 2-core processor, a 3-minute song takes about 3 minutes to analyze.

With your first song, the app downloads its two analysis models (112 MB); with your first score, the reading
engine (116 MB). Their checksums are verified. On a computer that cannot reach GitHub, these files can be imported
by hand.

**Data.** As long as `portable.txt` is next to the program, everything is kept in `donnees-chantepart`, in the same
place. On Linux, this folder is already next to the AppImage; without it, everything would go to your home folder.

**Language.** The app follows your system's language: French if it is French, English otherwise. A menu, on the
home screen and below the settings, lets you switch at any time; your choice is remembered.

## Shortcuts

For a song:

| Key | Action |
|---|---|
| ← → | previous, next note |
| ↑ ↓ (with Shift) | one semitone (one octave) |
| Shift+click, Shift+← → | extend the selection |
| Ctrl+click, Ctrl+A | add a note to the selection, select all |
| Alt+← → | one 16th note earlier, later |
| Insert, Delete | add a note, replace it with a rest |
| Ctrl+Z, Ctrl+Y | undo, redo |
| Space | play, stop |
| Ctrl+S (with Shift) | save (under another name) |

For a score, as in MuseScore:

| Key | Action |
|---|---|
| ← → | previous, next note |
| ↑ ↓ (with Ctrl) | one step (one octave) |
| 7, 6, 5, 4, 3, 2 | whole, half, quarter, eighth, 16th, 32nd note |
| . | dot |
| + or Insert, 0 | add a note, a rest |
| Delete | replace with a rest, then remove it |

## How it works

1. **Decoding** the file and resampling it to 44.1 kHz (Symphonia, Rubato).
2. **Separating the voice** with an MDX-Net network (Kim Vocal 2).
3. **Transcribing** it into notes with [GAME](https://github.com/openvpi/GAME).
4. **Instrumental melody** with [Basic Pitch](https://github.com/spotify/basic-pitch), then tracking of the top
   line.
5. **Rhythm**: tempo, beats and measures, from the backing track and its chord changes.
6. **Arranging**: barlines, key, octave, simplification for the chosen level, then the user's corrections, which
   are stored in seconds and in sounding pitch.
7. **Lyrics**, on request, with [Parakeet TDT](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3).
8. **Engraving** with [Verovio](https://www.verovio.org).

For a printed score:

1. **Pages**: reading the PDF (hayro) or the image, removing shadows, finding the staves and straightening the page
   along their lines.
2. **Notes**: Audiveris, run as a separate program, with Tesseract for the text. Doubtful pages are read again from
   a slightly different image, and the correct measures of this second reading complete the first one.
3. **Putting it back in order**: repairs, multi-measure rests, heading, splitting into parts, checking durations.
4. **Simplified version**: the melody goes through the same arranger as a song's.

| Folder | Contents |
|---|---|
| `crates/chantepart-core` | the engine, in Rust |
| `crates/chantepart-core/instruments` | one JSON file per instrument |
| `crates/chantepart-core/sons` | instrument sounds |
| `crates/chantepart-sheets` | reading printed scores |
| `crates/chantepart-cli` | the command line |
| `apps/desktop` | the app (Tauri 2, Angular, design-j6n) |

Code comments, tests and commit messages are in French; identifiers are in English.

### Adding an instrument

Copy a file from `crates/chantepart-core/instruments`, adapt it and declare it in `src/instrument.rs`.
`transposition` is the number of semitones between the sounding pitch and the written note (2 for a B♭ clarinet).
`name` and `family` are given in French and in English. `sound.bank` names a bank in `crates/chantepart-core/sons`
and `sound.shift` its register offset. The tests check that the profile is consistent.

The banks are prepared from free recordings by `scripts/sons.py`.

### Adding or fixing a text

Every text is written in both languages. Those of the interface are in `apps/desktop/src/app/core/i18n`: `fr.ts`
sets their shape, and `en.ts` only compiles if it has them all. Those of the engine go through
`text!("en français", "in English")`; the interface shows one or the other.

## Development

This section is only for people who change the code.

You need Rust 1.96 or later, Node 24 and, on Linux, `libwebkit2gtk-4.1-dev`, `librsvg2-dev`, `libasound2-dev` and
`patchelf`. All commands are run from the root of the repository.

```sh
./scripts/onnxruntime.sh linux      # or windows: fetches and verifies ONNX Runtime
npm --prefix apps/desktop ci
npm --prefix apps/desktop run tauri dev    # starts the app (Ctrl+C to stop it)
```

Tests and portable version (on Linux, the latter also needs `gstreamer1.0-plugins-good`, `gstreamer1.0-pulseaudio`
and `gstreamer1.0-alsa`):

```sh
npm --prefix apps/desktop test
npm --prefix apps/desktop run e2e   # the first time: (cd apps/desktop && npx playwright install chromium)
cargo test --workspace
./scripts/portable.sh linux         # result in portable/
```

From the command line:

```sh
export ORT_DYLIB_PATH=apps/desktop/src-tauri/lib/libonnxruntime.so
cargo run --release -p chantepart-cli -- install
cargo run --release -p chantepart-cli -- convert song.mp3 -i saxophone-alto -o output
cargo run --release -p chantepart-cli -- lire page1.jpg page2.jpg -o output    # reads a printed score
```

Messages and scores are in your system's language; `--langue fr` or `--langue en` overrides it. The `--help` text is
in French only.

Pushing a `v1.2.3` tag publishes the Windows and Linux versions with their checksums.

## Security

- The interface has no access to the disk or the network: it asks the engine, which only opens the files chosen by
  the user.
- Strict content policy; no external page can be displayed.
- Models and libraries are downloaded over HTTPS and verified with a SHA-256 checksum.
- The CI looks for known vulnerabilities on every change and every week.

## Licenses and rights

The code is under the MIT license. The models have their own terms, see
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md): **GAME forbids commercial use**.

The score of a copyrighted song is still covered by copyright. Keep it for your personal use.
