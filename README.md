# Umbreon

[![CI](https://github.com/AtaraxyState/umbreon/actions/workflows/ci.yml/badge.svg)](https://github.com/AtaraxyState/umbreon/actions/workflows/ci.yml)

A scrolling window manager, a bar and panels for Windows 11, in Rust. It brings the look and the behaviour of two Linux projects to
Windows: the scrolling layout of Umbriel and the shell of [Noctalia](https://github.com/noctalia-dev/noctalia-shell). It is a personal
project, not affiliated with either.

The rule behind every choice: fast, and as little CPU and memory as possible. Nothing runs when nothing moves.

![Windows as columns on a strip that scrolls, two of them stacked, the overview, then a second workspace](docs/windows.gif)

## What it does

- **Windows**: columns on a scrolling strip, workspaces on each monitor, floating windows, overview, full-screen games as columns.
- **Bar**: workspaces, clock, media, notification icons, network, Bluetooth, volume, brightness, battery, system monitor.
- **Panels**: launcher (programs, files, calculator, emoji), control centre, wallpapers and colour palettes, clipboard, session, settings.
- **Also**: notifications, screenshots with an annotation editor, colour picker, zoom, a small file explorer (`umbreon.exe --explorer`).
- **Settings**: reads Umbriel's `config.toml`; what is specific to Windows goes in `windows.toml`.

The launcher with its calculator and emoji, the control centre, the weather and the session panel:

![Panels opening from the bar](docs/panels.gif)

Palettes, light mode, and colours taken from the wallpaper:

![The bar, a panel and the file explorer changing colours](docs/colours.gif)

Explorer stays the Windows shell. Umbreon hides its taskbar while it runs and puts everything back when it leaves.

## Status

Used on one real machine with two monitors, and still changing. Before you try it:

- The program is not signed. Microsoft Defender has removed an *installed* copy (`Behavior:Win32/Persistence.A!ml`), and the trial copy with it.
- It uses a global keyboard hook. Nothing is done to hide it from anti-cheats, and one may object: leave Umbreon before playing if in doubt.
- It asks for administrator rights at start, unless `admin = false` in `windows.toml`.
- Leave it with Win+Esc, not with the Task Manager.

## Install

From the [releases](https://github.com/AtaraxyState/umbreon/releases):

- **`umbreon-setup.exe`** installs it and starts it with the session. It asks whether to use administrator rights: with them, shortcuts and
  the mouse also work in front of administrator windows. Run a newer one to update; remove it from Windows' Settings > Apps.
- **`umbreon-portable.zip`** installs nothing: unpack it and run `umbreon.exe`.

Win+F2 shows the shortcuts, Win alone the launcher. Settings are in the bar's own window, and in `%APPDATA%\umbreon` once installed (next to
the program otherwise): they stay when you update or uninstall.

Without questions, for scripts: `umbreon-setup.exe --install user quiet` (or `admin`), and `umbreon.exe --remove quiet`. The exit code is 0
when it worked; otherwise `%LOCALAPPDATA%\Umbreon\setup.log` says why.

## Build

No Visual Studio needed. In PowerShell, from this folder:

```powershell
powershell -ExecutionPolicy Bypass -File tools\windows\prepare.ps1      # once: installs Rust for this account
powershell -ExecutionPolicy Bypass -File tools\windows\build.ps1        # builds, copies to ..\Umbreon and starts it
powershell -ExecutionPolicy Bypass -File tools\windows\build.ps1 -Tests # the same, after the tests
```

`cargo test` runs the tests of the parts that do not call Windows, on Linux too. The scenarios in `tools\windows\trials` take over the mouse
and the keyboard: read their `README.md` first.

## Layout of the code

| Folder | Contents |
|---|---|
| `crates/strip-core` | the scrolling layout, without any call to Windows |
| `crates/umbreon-config` | the settings files |
| `crates/umbreon-ui` | the bar and the panels, drawn in memory |
| `crates/umbreon-win` | Windows basics, without the C library |
| `crates/umbreon-wm` | the program |
| `spikes/edge-test` | the first experiment, on the edges between monitors |
| `tools` | building, packaging, making the fonts and sounds |
| `docs` | the pictures above, filmed on a clean machine by the "Pictures" workflow |

[DESIGN.md](DESIGN.md) explains how it works and why, [CONTRIBUTING.md](CONTRIBUTING.md) how to help and how releases are made. The user guide is [tools/GUIDE.txt](tools/GUIDE.txt).

## Licences

Umbreon is under the [MIT licence](LICENSE). What comes from other projects keeps its own: see [THIRD-PARTY.md](THIRD-PARTY.md), with the
full texts in `licences/`.
