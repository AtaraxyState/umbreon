# Changelog

One section per version, the newest first. The release workflow copies the section of the tag into the release: the number after `##`
must be the version in `Cargo.toml`.

## 1.0.1

- The settings window follows what is changed elsewhere while it is open: palette, light or dark, how the wallpaper fills the screen,
  and the choices of the launcher.
- In a narrow settings window, "Override" and "Reset" go below the text instead of over it.
- The MIT licence, now also in the portable archive.
- Newest versions of the Windows and TOML libraries.

## 1.0.0

First public version.

- Scrolling window layout with workspaces on each monitor, floating windows, tabs, scratchpad and overview, after Umbriel.
- Bar and panels after Noctalia: launcher, control centre, wallpapers and palettes, clipboard, notifications, session, settings.
- Most of Noctalia's settings that mean something on Windows: bar position and auto-hide, capsules, panel placement, notifications,
  on-screen displays, screenshots, day and night, high contrast, screen corners.
- Screenshots with an annotation editor, colour picker, zoom, and a small file explorer that can be turned off.
- One-file installer, with or without administrator rights. It updates in place and keeps your settings.
- Light: about 9 MB of memory for its three processes at rest, 15 MB once every panel was opened. Nothing runs when nothing moves.

Known limits: the program is not signed, and the mouse does not cross freely between monitors on the lock screen or where Windows asks for
administrator rights.
