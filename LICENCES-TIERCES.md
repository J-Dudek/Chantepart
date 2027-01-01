# Composants tiers

[English](THIRD-PARTY-LICENSES.md)

## Modèles d'analyse

Ils ne sont pas inclus dans Chantepart : l'application les télécharge chez leurs auteurs.

| Modèle | Auteurs | Conditions |
|---|---|---|
| [GAME 1.0.3 small](https://github.com/openvpi/GAME) | openvpi | CC BY-NC-SA 4.0 : pas d'usage commercial |
| [Kim Vocal 2](https://github.com/TRvlvr/model_repo) | KimberleyJensen, communauté UVR | aucune licence explicite publiée |
| [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), converti par [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (facultatif, pour les paroles) | NVIDIA | CC BY 4.0 |

Pour un usage commercial ou une distribution large, il faut remplacer GAME et obtenir l'accord des
auteurs de Kim Vocal 2.

## Moteur de lecture des partitions

Il n'est pas inclus non plus. L'application le télécharge chez ses auteurs à la première partition, sans le
modifier, et le lance comme un programme indépendant.

| Composant | Auteurs | Licence |
|---|---|---|
| [Audiveris 5.11](https://github.com/Audiveris/audiveris) | Audiveris | AGPL-3.0 |
| [Données de Tesseract 4.1](https://github.com/tesseract-ocr/tessdata), français et anglais | Google, Tesseract | Apache-2.0 |

## Composants inclus

| Composant | Licence |
|---|---|
| [Basic Pitch](https://github.com/spotify/basic-pitch), modèle ICASSP 2022 (Spotify) | Apache-2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | MIT |
| [Verovio](https://github.com/rism-digital/verovio) | LGPL-3.0 |
| [WebKitGTK](https://webkitgtk.org), [GTK](https://gtk.org), [GStreamer](https://gstreamer.freedesktop.org), PulseAudio (version Linux) | LGPL |
| [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) (Versilian Studios) : sons des instruments, rognés, égalisés et bouclés | CC0 1.0 |
| Saxophone de [tonejs-instruments](https://github.com/nbrosowsky/tonejs-instruments) (N. Brosowsky, d'après Karoryfer Samples), rogné, égalisé et bouclé | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| Police Leipzig (Verovio) | SIL OFL 1.1 |
| Polices Liberation Serif | SIL OFL 1.1 |
| Police DejaVu Serif | licence DejaVu (Bitstream Vera) |
| Polices Sora et IBM Plex Mono (design-j6n) | SIL OFL 1.1 |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | MPL-2.0 |
| [Tauri](https://tauri.app), [Angular](https://angular.dev), Rubato, RealFFT, svg2pdf, [hayro](https://github.com/LaurenzV/hayro), image, tiff, roxmltree, tar, cab, msi, bzip2, ruzstd, CPAL | MIT ou Apache-2.0 |

Les textes des licences se trouvent dans `crates/chantepart-core/fonts` (polices) et
`crates/chantepart-core/modeles` (Basic Pitch).
