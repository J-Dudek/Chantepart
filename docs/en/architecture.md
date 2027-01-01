# Architecture

[← Back to the README](../../README.en.md) · [Français](../fr/architecture.md)

## From a song to the score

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

## From a printed page to the score

1. **Pages**: reading the PDF (hayro) or the image, removing shadows, finding the staves and straightening the page
   along their lines.
2. **Notes**: Audiveris, run as a separate program, with Tesseract for the text. Doubtful pages are read again from
   a slightly different image, and the correct measures of this second reading complete the first one.
3. **Putting it back in order**: repairs, multi-measure rests, heading, splitting into parts, checking durations.
4. **Simplified version**: the melody goes through the same arranger as a song's.

## How the code is organized

| Folder | Contents |
|---|---|
| `crates/chantepart-core` | the engine, in Rust |
| `crates/chantepart-core/instruments` | one JSON file per instrument |
| `crates/chantepart-core/sons` | instrument sounds |
| `crates/chantepart-sheets` | reading printed scores |
| `crates/chantepart-cli` | the command line |
| `apps/desktop` | the app (Tauri 2, Angular, design-j6n) |

## Security

- The interface has no access to the disk or the network: it asks the engine, which only opens the files chosen by
  the user.
- Strict content policy; no external page can be displayed.
- Models and libraries are downloaded over HTTPS and verified with a SHA-256 checksum.
- Signed updates: the app refuses a package without a signature, or signed for another version number.
- The CI looks for known vulnerabilities on every change and every week.
