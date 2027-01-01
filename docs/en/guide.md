# User guide

[← Back to the README](../../README.en.md) · [Français](../fr/guide.md)

- [From a song](#from-a-song)
- [From a score](#from-a-score)
- [Page layout and export](#page-layout-and-export)
- [Library](#library)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Language](#language)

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
- **Back from MuseScore**: a part corrected elsewhere takes its place again, with the same heading and layout.

On our test pages, about 98 notes out of 100 are right with a clean scan, and 94 with an ordinary photo. With a
photo that is blurred, taken at a steep angle or shows a curved page, this can drop to 60: it is then better to
take it again, flat and well lit. Handwritten scores and tablature are not supported.

The reading engine (116 MB) is downloaded with your first score. It requires a 64-bit computer with an Intel or
AMD processor. Allow about half a minute per page.

## Page layout and export

For a score, both are at the top of the window: "Page layout" next to "Notes", and "Export" on the right.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../images/mise-en-page-en-sombre.webp">
  <img src="../images/mise-en-page-en-clair.webp" width="800" alt="Page layout: paper, staff size, space between lines, measures per line">
</picture>
</p>

- **Paper**: A4, US Letter, A5 or lyre size (A5 landscape, large print).
- **Settings**: staff size, space between lines, measures per line, or everything on a single page.
- **Formats**: PDF, MusicXML, MIDI and WAV, part by part or all at once.

## Library

- **Filing**: "Add to library…" puts the open score in the library, as a new piece or with the parts of a piece that is
  already there. A melody taken from a recording can be filed too.
- **Finding**: pieces are searched by title or author, and their parts are sorted by instrument and number. Say what you
  play: your parts come first.
- **Handing out**: one part, every part of an instrument or the whole piece, as PDF or MusicXML.

The library is a plain folder of `.chantepart` projects, in "Documents/Chantepart" (or next to the portable version).
You can choose another one, for instance a folder shared between musicians.

## Keyboard shortcuts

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

## Language

The app follows your system's language: French if it is French, English otherwise. A menu, on the
home screen and below the settings, lets you switch at any time; your choice is remembered.
