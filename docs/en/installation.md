# Installing Chantepart

[← Back to the README](../../README.en.md) · [Français](../fr/installation.md)

## System requirements

| | Minimum | Recommended |
|---|---|---|
| System | up-to-date Windows 10, or Windows 11; a Linux released since 2022 (Ubuntu 22.04, Debian 12, Fedora…) | |
| Processor | Intel or AMD, 64-bit, 2 cores | 4 cores |
| Memory | 4 GB | 8 GB |
| Disk | 600 MB, or 1.3 GB with lyrics | |
| Screen | 1024 × 768 | 1440 × 900 |
| Internet | to install, and the first time you use it | |

There is no version for Mac, nor for ARM processors. No graphics card is needed.

On a small 2-core processor, a 3-minute song takes about 3 minutes to analyze, and a page of sheet music half a
minute.

## Choosing a file

Everything is on the [releases page](https://github.com/J-Dudek/Chantepart/releases/latest). There is nothing to
compile.

| System | Installed version | Portable version |
|---|---|---|
| Windows | `windows-x64-setup.exe` | `windows-x64-portable.zip` |
| Ubuntu, Debian, Mint | `linux-x64.deb` | `linux-x64-portable.tar.gz` |
| Fedora | `linux-x64.rpm` | `linux-x64-portable.tar.gz` |

- **Installed version**: it has its place in the menu, opens `.chantepart` projects with a double-click and updates
  itself. On Windows, it installs without administrator rights. On Linux, open the package, or type
  `sudo apt install ./Chantepart-….deb` (`sudo dnf install ./Chantepart-….rpm` on Fedora).
- **Portable version**: extract the archive wherever you like, on a USB stick for instance, and run `Chantepart.exe`
  or `Chantepart.AppImage`.

## Windows warning

The program is not signed with Microsoft, so Windows may show a warning ("More info", then "Run anyway").

The app needs WebView2, which is already there on Windows 11 and on up-to-date Windows 10. The installer adds it if it
is missing.

## Updates

Each time it starts, the app asks GitHub whether there is a newer version, and offers it to you. The
installed version downloads it, checks its signature, installs it and opens again; on Linux, the system asks for your
password. The portable version opens the download page: replace the program, and keep the `donnees-chantepart` folder.
Nothing else is sent, and the checkbox at the bottom of the home screen turns this off.

## Uninstalling

Use the Windows settings, or `sudo apt remove chantepart` (`sudo dnf remove chantepart`). Your
projects stay. So do the models and settings: on Windows, the uninstaller offers to delete them; on Linux, delete
`~/.local/share/fr.byj6n.chantepart`. A portable version goes away with its folder.

## What is downloaded

With your first song, the app downloads its two analysis models (112 MB); with your first score, the reading
engine (116 MB). Their checksums are verified. On a computer that cannot reach GitHub, these files can be imported
by hand.

## Where the data is

The portable version keeps everything in `donnees-chantepart`, next to itself, as long as `portable.txt`
(Windows) or that folder (Linux) is there, library included. The installed version uses your home folder, and keeps the
library in "Documents/Chantepart".
