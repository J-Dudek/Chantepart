# Third-party components

[Français](LICENCES-TIERCES.md)

## Analysis models

They are not included in Chantepart: the app downloads them from their authors.

| Model | Authors | Terms |
|---|---|---|
| [GAME 1.0.3 small](https://github.com/openvpi/GAME) | openvpi | CC BY-NC-SA 4.0: no commercial use |
| [Kim Vocal 2](https://github.com/TRvlvr/model_repo) | KimberleyJensen, UVR community | no explicit license published |
| [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), converted by [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (optional, for lyrics) | NVIDIA | CC BY 4.0 |

For commercial use or wide distribution, GAME has to be replaced and the authors of Kim Vocal 2 have to give their
permission.

## Score reading engine

It is not included either. The app downloads it from its authors with your first score, without modifying it, and
runs it as an independent program.

| Component | Authors | License |
|---|---|---|
| [Audiveris 5.11](https://github.com/Audiveris/audiveris) | Audiveris | AGPL-3.0 |
| [Tesseract 4.1 data](https://github.com/tesseract-ocr/tessdata), French and English | Google, Tesseract | Apache-2.0 |

## Included components

| Component | License |
|---|---|
| [Basic Pitch](https://github.com/spotify/basic-pitch), ICASSP 2022 model (Spotify) | Apache-2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | MIT |
| [Verovio](https://github.com/rism-digital/verovio) | LGPL-3.0 |
| [WebKitGTK](https://webkitgtk.org), [GTK](https://gtk.org), [GStreamer](https://gstreamer.freedesktop.org), PulseAudio (Linux version) | LGPL |
| [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) (Versilian Studios): instrument sounds, trimmed, equalized and looped | CC0 1.0 |
| Saxophone from [tonejs-instruments](https://github.com/nbrosowsky/tonejs-instruments) (N. Brosowsky, based on Karoryfer Samples), trimmed, equalized and looped | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| Leipzig font (Verovio) | SIL OFL 1.1 |
| Liberation Serif fonts | SIL OFL 1.1 |
| DejaVu Serif font | DejaVu license (Bitstream Vera) |
| Sora and IBM Plex Mono fonts (design-j6n) | SIL OFL 1.1 |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | MPL-2.0 |
| [Tauri](https://tauri.app), [Angular](https://angular.dev), Rubato, RealFFT, svg2pdf, [hayro](https://github.com/LaurenzV/hayro), image, tiff, roxmltree, tar, cab, msi, bzip2, ruzstd, CPAL | MIT or Apache-2.0 |

The license texts are in `crates/chantepart-core/fonts` (fonts) and `crates/chantepart-core/modeles` (Basic Pitch).
