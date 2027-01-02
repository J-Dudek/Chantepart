# Contributing to Chantepart

[← Back to the README](README.en.md) · [Français](CONTRIBUTING.md)

Thank you for your help. Here are the simplest ways to contribute:

- **Report a problem**: [open an issue](https://github.com/J-Dudek/Chantepart/issues) with your system, the version of
  Chantepart and what you expected. Please do not attach copyrighted songs or scores: a screenshot of the measure is
  often enough.
- **Add an instrument** or **fix a text**: see below, neither requires knowing the whole code base.
- **Send code**: for a large change, please discuss it in an issue first. A pull request must pass the tests, and add
  some for what it changes.

Code comments, tests and commit messages are in French; identifiers are in English. How the code is organized is
described in the [architecture](docs/en/architecture.md).

## Setting up

You need Rust 1.96 or later, Node 24 and, on Linux, `libwebkit2gtk-4.1-dev`, `librsvg2-dev`, `libasound2-dev` and
`patchelf`. All commands are run from the root of the repository.

```sh
./scripts/onnxruntime.sh linux      # or windows: fetches and verifies ONNX Runtime
npm --prefix apps/desktop ci
npm --prefix apps/desktop run tauri dev    # starts the app (Ctrl+C to stop it)
```

## Testing

Tests and packages (on Linux, the latter also need `gstreamer1.0-plugins-good`, `gstreamer1.0-pulseaudio`,
`gstreamer1.0-alsa` and `rpm`):

```sh
npm --prefix apps/desktop run lint
npm --prefix apps/desktop test
npm --prefix apps/desktop run e2e   # the first time: (cd apps/desktop && npx playwright install chromium)
npm --prefix apps/desktop run build  # the app is compiled together with its interface
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/paquets.sh linux          # portable and installable versions, in paquets/
```

## Trying it from the command line

```sh
export ORT_DYLIB_PATH=apps/desktop/src-tauri/lib/libonnxruntime.so
cargo run --release -p chantepart-cli -- install
cargo run --release -p chantepart-cli -- convert song.mp3 -i saxophone-alto -o output
cargo run --release -p chantepart-cli -- lire page1.jpg page2.jpg -o output    # reads a printed score
```

Messages and scores are in your system's language; `--langue fr` or `--langue en` overrides it. The `--help` text is
in French only.

## Adding an instrument

Copy a file from `crates/chantepart-core/instruments`, adapt it and declare it in `src/instrument.rs`.
`transposition` is the number of semitones between the sounding pitch and the written note (2 for a B♭ clarinet).
`name` and `family` are given in French and in English. `sound.bank` names a bank in `crates/chantepart-core/sons`
and `sound.shift` its register offset. The tests check that the profile is consistent.

The banks are prepared from free recordings by `scripts/sons.py`.

## Adding or fixing a text

Every text is written in both languages. Those of the interface are in `apps/desktop/src/app/core/i18n`: `fr.ts`
sets their shape, and `en.ts` only compiles if it has them all. Those of the engine go through
`text!("en français", "in English")`; the interface shows one or the other.

## The CI

- **A branch**: quick tests of what changed, engine or interface. Nothing for documentation alone.
- **A pull request**: everything, from the real models to installing the packages on Windows and Linux. A draft only gets
  the quick tests.
- **Merging into `main`**: packages, trials, release. Tests and the update trial only run again if `main` has
  moved since the pull request.

## Publishing a version

Merging into `main` publishes a version: the CI picks the number, builds the packages, tries them (installation, update,
removal), signs them and publishes them. Installed apps then offer that version.

The number is chosen in the title of the pull request or in a commit message. The marks are in French:

| Mark | Next version, after 0.1.4 |
|---|---|
| none | 0.1.5, for a fix |
| `[mineure]` (minor) | 0.2.0, for a new feature |
| `[majeure]` (major) | 1.0.0 |
| `[sans version]` (no release) | nothing is published; these changes go out with the next version |

A change that only touches the documentation or the CI publishes nothing. The last published number is the one of the last
tag; the one in `Cargo.toml` does not need to change. To publish without merging, run the "CI" workflow by hand from
`main`, in the Actions tab.

The first time, you need to create the key that signs updates. Keep a copy in a safe place: without it, the apps
already installed would refuse any new version.

```sh
cd apps/desktop
npx tauri signer generate -w KEY      # KEY: a file outside the repository; choose a password
gh secret set TAURI_SIGNING_PRIVATE_KEY < KEY
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
gh variable set CHANTEPART_CLE_PUBLIQUE < KEY.pub
```
