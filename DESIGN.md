# Umbreon: Umbriel + Noctalia on Windows

Called Oberon until 27 December 2026; `old.rs` takes over what that name left. Status: all of it works in the VM and is packaged
(`tools/package.sh`). The version of 27 December ran on the real machine; full-screen games and a forced stop were wrong there and are
corrected since, not yet tried again on it.

**Goal.** Boot Windows and get the desktop this machine already runs under Linux: Umbriel's scrolling layout, Noctalia's
attached bar and panels, the Tokyo Night Moon palette, the same keys. Built on Linux, used on the Windows side of the dual boot.

**Hard limit: fast, and as little CPU and RAM as possible.** Nothing may run when nothing moves: no polling, no per-frame timer at rest,
no permanent mouse hook, no overlay windows holding pictures. When two designs both work, the one that costs less at rest wins.

## 1. The setup being copied

Read from `~/.config/umbriel/`, `~/.local/state/noctalia/settings.toml` and the running session.

| | Value |
|---|---|
| Left monitor | Dell S2721DS, 2560x1440 at 75 Hz, scale 1.0 |
| Right monitor (main) | 3840x2160 at 155 Hz, scale 1.45 |
| Layout | scrolling, new columns 0.5, presets 1/3, 1/2, 2/3, gap 8 |
| Windows | radius 12, border 2, springs (stiffness 800 to 900, critically damped) |
| Bar | top, attached to the edge, 34 px, inset 100 px each end, radius 12, concave corners, no capsules |
| Palette | Tokyo Night Moon, dark |
| Off, so not planned | dock, desktop widgets, night light |
| Own plugins | `rain/mediaserver`, `rain/llm`, `rain/dns` |

Noctalia's `example.toml` shows a floating bar (margins 180 / 10). The compiled defaults, which are what this machine uses, do not.

## 2. What each project gives us

| Project | Licence | Use |
|---|---|---|
| WinRust | MIT or Apache-2.0 | How to read the disk's table of files (code reused, see `THIRD-PARTY.md`). Reference for what Explorer does and how to live with it: notification icons, taskbar. **Not the base any more**, see section 3 |
| Umbriel | MIT | Port `src/layout/scrolling.cpp` and its unit tests; action names; config format |
| Noctalia | MIT | Palettes, `lib/ui/style.h` tokens, panel layouts |
| flow-wm | MIT | A scrolling WM for Windows in Rust. Reference for hooks, drag and drop, invisible borders. Code may be reused with its notice |
| LeopardWM, GlazeWM (GPL-3.0), Seelen UI (AGPL-3.0), komorebi (custom licence) | not compatible | Public docs and issues only. No code from these |

WinRust is further along than its README suggests. It already has automatic tiling (dwindle and master, `Win+Alt+Y`), a gradient ring
on the active tile, a dock, and DWM previews. It has no scrolling layout, no per-monitor workspaces and no palette roles.

## 3. Shape

One program, `umbreon.exe` (2.6 MB, no C runtime), run as three processes, and for an instant for what is slow or heavy (`--apps`, `--files`, `--folder`):

| Process | Job | Private memory |
|---|---|---|
| guard | Remembers windows and monitors, starts the other two, restarts them, puts everything back | 1.5 MB |
| `--worker` | The window manager: layout, keys, mouse doors | 2.1 MB |
| `--bar` | The bar on each monitor, notification icons, panels, overview, notifications | 5.5 MB, 12 MB after every panel was opened, on the real PC |

```
crates/strip-core/      layout, no Windows calls, tested on Linux
crates/umbreon-config/  Umbriel's TOML, windows.toml, tested on Linux
crates/umbreon-win/     Windows basics: no C runtime, monitors, doors, window list
crates/umbreon-ui/      bar and panels, drawn in memory, tested on Linux
crates/umbreon-wm/      the program: worker.rs, keys.rs, bar.rs, paint.rs, tray.rs, audio.rs, taskbar.rs, main.rs (guard)
```

- **Separate processes**, so a crash in the bar loses no window. The worker posts the state of the workspaces, the bar sends actions.
- **Our own bar, not a style of WinRust's.** The first plan was to fork its `topbar`. Built and run on 26 December: a 21 MB program of
  81,000 lines with a graphics engine inside, looking like Windows' taskbar. It hung the test session, and once killed it left Windows'
  taskbar in auto-hide for good. Ours draws a picture in memory when something changes and hands it to Windows, nothing else.
- **Administrator rights, asked once at start** (`admin = true` in `windows.toml`). Windows lets no ordinary program move the mouse, see
  keys or place windows while an administrator window is in front. What shortcuts and the bar start does not get these rights: it is
  started with those of the desktop. Before Umbreon starts by itself at sign-in, it must live in `Program Files`, where only an
  administrator can replace it.
- **Or without them, as the user chooses in the installer** (`install.rs`, `Way`). `--install` asks; `--install admin` and
  `--install user` do not. For the user alone it goes to `%LOCALAPPDATA%\Programs\Umbreon`, starts by the `Run` key of the user, is listed
  in "Installed apps" under `HKEY_CURRENT_USER`, and `admin` becomes `false` in `windows.toml`. A folder the user can write to must never be
  started as administrator without a question, so this way has no task. The two never stay together: each takes the other away.
- **Explorer stays the shell.** Its taskbar is hidden, never changed, and nothing about it outlives a sign-out.

## 4. The hard part: a scrolling strip across two monitors

Umbriel is a compositor and can cut a window off at a monitor's edge. Windows cannot: a half-visible column on the right monitor would
show its other half on the left one. LeopardWM documents this problem and suggests rearranging the monitors.

**Decision: let Windows do the cutting.** In Windows' desktop, the two monitors are placed corner to corner instead of side by side.
Nothing then lies beside, above or below either of them, so a window sliding off any edge goes into empty space and is clipped for free.
The physical monitors do not move; only Windows' map of them changes.

```
 before                      while Umbreon runs
 +------+----------+         +------+
 | Dell |    4K    |         | Dell |
 +------+          |         +------+----------+
        +----------+                |    4K    |
                                    +----------+
```

1. **The layout** is applied with `SetDisplayConfig` without the "save" flag. Leaving Umbreon restores it, and so does signing out or
   restarting. (`strip_core::desk::staircase`)
2. **The mouse** no longer crosses by itself. Each shared edge gets a "door": an invisible window one pixel wide that moves the cursor to
   the same relative height on the other monitor. It costs nothing until the cursor touches it, and goes back on top whenever an always-on-top window may cover it. A mouse hook exists only while a program
   holds the mouse (dragging), because doors hear nothing then. Windows 11's own "ease cursor movement" option may make doors
   unnecessary; the test checks it.
3. **Moving** is one asynchronous `SetWindowPos` per visible window per frame, position only. A frozen app cannot stall the others.
   A width change is applied once, at the start, never frame by frame. The loop is paced by the display clock and stops when the strip rests.
4. **Hidden windows** are parked just outside the *bounding box* of all monitors, nearest to their own monitor. Both parts matter:
   Chromium's source treats a window as hidden, and stops drawing it, only outside that box (empty space inside it counts as visible),
   and Windows would rescale a window that is nearest to the other monitor. (`strip_core::desk::park`)

A partly visible column is the real window: live, clickable, at no extra cost.

**Rejected.** Live DWM thumbnails on an overlay per monitor (the first version of this document): extra windows, extra composition, and
browsers might freeze in them. It stays as the fallback if Windows refuses the layout. Clipping each window with `SetWindowRgn`: needs a
call into the app on every frame and may cost it its shadow and rounded corners. Cloaking: undocumented.

**Known costs.** Screenshots of the whole desktop get two empty quarters. On the lock screen and the UAC prompt there are no doors, so the
cursor crosses only at the corner, and no program may move it there. When Umbreon itself asks for administrator rights, it brings the
cursor to the main monitor just before. With three or more monitors, a middle one has no parking place that is both outside the box and nearest
to it.

### strip-core

```rust
struct Strip { columns: Vec<Column>, scroll: f64, focus: usize }
struct Column { extent: f64, saved: Option<f64>, rows: Vec<Row>, tabbed: bool, last_row: usize }

fn act(&mut Desk, Action) -> Vec<Effect>;           // every keybind goes through here
fn place(&Desk, &[Monitor]) -> Vec<(WindowId, Rect)>; // on screen, or parked
```

Column width is `round(extent * (V + gap)) - gap`, with `V` the usable width less the outer gaps. Focus scrolls the shortest distance that
reveals the whole column. A strip narrower than the screen is centred. All three are Umbriel's rules.

`Desk` holds each monitor's own list of workspaces, always ending in an empty one. Windows' virtual desktops are not used.

### Safety

- A small guard process remembers every window and the monitor layout before the first move. It puts them back on exit and after a crash,
  and starts the manager again. The corner layout is never saved, so signing out also undoes it.
- **Ended by force.** If only the guard is ended, the worker notices (it waits on the guard's mutex), leaves and puts everything back
  itself. If all three are ended at once, nothing of ours is left to do it: `avant.bin` in `%LOCALAPPDATA%\Umbreon` then still says how
  things were, so starting again and leaving normally repairs them. Tried on the real machine with the Task Manager on 27 December.
- When Windows closes the session, the manager is told first and everything goes back before programs save where their windows are.
- `umbreon.log` has times, program names, late frames and which programs fell behind while moving. Never window titles. Five old logs are kept.
- Not managed: dialogs, tool windows, always-on-top windows, elevated windows when we are not elevated.
- **Full-screen games and videos are managed**: a window without a title bar, exactly as large as its monitor, is a full-screen column of
  the strip, even when always on top (then only if it is in front, so that overlays are left alone). The bar of that monitor hides, the
  shortcuts leave the game and come back to it, it is not moved as long as it is where it should be. One that minimizes itself when it
  loses the keyboard keeps its place. One that turns into a window floats.
- Windows does not announce every change of window in front (a click on a window it announced too early): after each batch of events we
  look for ourselves.
- A window that refuses its size keeps its minimum and the column widens to fit, as in Umbriel.

## 5. Config: the same file

`umbreon` reads Umbriel's `config.toml` format: same tables, same action names. `Mod` is the Windows key. Included files are read first
and `config.toml` wins over them, as in Umbriel. Unknown keys are logged and skipped. Windows-only differences go in a second file, so the Linux file can be copied over untouched:

```toml
# %APPDATA%\umbreon\windows.toml
[outputs]                      # Linux connector -> Windows monitor
"HDMI-A-1" = "DELL S2721DS"
"DP-3" = "primary"

[commands]                     # rewrites for spawn
"kitty" = "wt.exe"
"noctalia msg panel-toggle launcher" = "panel launcher"

[apps]                         # app_id -> exe, for window rules
"com-ankamagames-wakfu-client-WakfuClient" = "Wakfu.exe"   # name to confirm on Windows
```

Keys that change:

| Key | Linux | Windows |
|---|---|---|
| `Mod+L` | focus right | **Locks the PC.** Windows keeps this one. `Mod+Right` works. Turning locking off by policy would free it; not done by default |
| `Mod+Escape` | quit session | Leaves Umbreon: windows go back, the normal taskbar returns |
| `Mod+Return` | kitty | Windows Terminal |
| `Mod+A` | launcher `/ai` | Waits for the plugin port (step 6) |
| `Mod+Ctrl+Wheel` | zoom | Windows Magnifier |

Shortcuts with no Windows equivalent are not taken, so Windows keeps its own: `Win+V` clipboard, `Win+Shift+S` screenshot,
`Ctrl+Shift+Escape` Task Manager, media and volume keys. Everything else in the current file is meant to work as written.

## 6. Look

Noctalia has 15 colour roles. The bar uses four of them today, written in `bar.rs`: surface `#1f2335`, on_surface `#a9b1d6`,
primary `#7a88cf`, secondary `#d7729f`. Reading them from a Noctalia palette file comes with the panels.

The others: surface_container `#2c314a`, outline_variant `#4b517a`, tertiary and hover `#9cd58a`, error `#f7768e`.

Tokens: radii 3 / 6 / 9 / 12, spaces 4 / 8 / 12 / 16, panel and card padding 14, text 11 / 13 / 14 / 16 / 20, controls 32 / 38 / 44,
animation 100 / 200 / 400 ms.

In order: bar (launcher, wallpaper, workspaces; clock; media, tray, notifications, clipboard, network, Bluetooth, volume, brightness,
control centre, session), attached control centre (700 px, sidebar), floating launcher (760 px, centred), on-screen volume display,
notification toasts.

Windows draws the coloured border of other apps' windows itself, 1 px and at no cost. Its rounded corners are smaller than Umbriel's 12.

## 7. Build and test

Our programs avoid the C runtime, so they link into a finished `.exe` on Linux with no Microsoft files at all.

```
cargo test                                                                       # strip-core and umbreon-config, on Linux
cargo build --release -p umbreon-wm -p edge-test --target x86_64-pc-windows-msvc  # the Windows programs
```

1. **Linux tests.** `strip-core` and `umbreon-config` run with plain `cargo test`. Umbriel's scrolling tests are ported, and the real
   `config.toml` is a test fixture. Most behaviour bugs should die here.
2. **Wine in Docker**, two simulated monitors. Good for logic and crashes. It found one real bug: a display clock that returns at once made
   the loop burn a whole core. Side by side, 404 spills onto the other monitor; corner to corner, 0.
3. **Windows 11 VM**, in `~/VMs/oberon-win11` (`dockurr/windows`, plus Virtual Display Driver for two monitors like the real ones: 3840x2160
   at 155 Hz and 150 %, 2560x1440 at 60 Hz). `./vm up -d` starts it, `./vm run jobs/x.ps1` runs a script in its desktop, `./hmp` presses its
   real keys and moves its real mouse, `./shot` takes a picture. No GPU, so it says nothing about smoothness.
4. **Real Windows.** Two monitors, 155 Hz, games.

**On the real machine.** From 27 December 2026 the work goes on in Windows itself: `tools/windows/prepare.ps1` installs Rust with its own linker (no Visual
Studio), `build.ps1` builds, replaces and restarts the program, `trial.ps1` runs a scenario. Checked in the VM: same tests, same size.
The drive is BitLocker-encrypted and Windows cannot read btrfs: from Linux, copying needs the user to unlock the drive first.

### Before the first run on Windows

- **Have the BitLocker recovery key somewhere other than that drive.** Without it, Linux cannot help if Windows stops booting.
- Nothing is installed at first. `umbreon.exe` runs from a folder and changes no system setting until step 4.

## 8. Order of work

Features first; tuning comes later, on the real machine. Each step ends with something to check.

| Step | Result | Done when |
|---|---|---|
| 1. Edge test | `dist/oberon-edge.exe` | **Done.** Real Windows: layout accepted, 0 spills, 0 late frames out of 1153 at 155 Hz, 0.06 % CPU at rest |
| 2. `strip-core` + config | Library, tested on Linux | **Done.** 36 tests, plus 30,000 random sessions with monitors going to sleep. The real files load: 66 shortcuts, 24 entries skipped, all known |
| 3. `umbreon` | `dist/umbreon.zip` | **Works in the VM** (final build: 234 window positions checked, none wrong). Left: a day of normal use on the real machine |
| 4. Bar | Our own, Noctalia's sizes, colours and icons | **Done in the VM**, with its gestures, media, brightness, all palettes and the colours of the wallpaper |
| 5. Panels | Control centre, launcher, volume display, toasts | **Done in the VM**, with wallpapers, clipboard, session, screenshots and their editor, colour picker |
| 6. The rest | Overview and hot corner, zoom, cheatsheet, wallpaper palettes, the plugins | **Done in the VM**, with Win + mouse, NumLock, `/file`, `/dns`, `/vpn`, the agent, the settings window. Not ported: MediaServer, LLM |
| 7. Real machine | A day of normal use, then tuning | Left |

## 9. What will not match

- **Lock screen.** Windows' own. Replacing it is not possible for a normal program.
- **Blur behind other apps' windows, GLSL effects.** These need a compositor. Our own bar and panels need none: on this user's Linux they are opaque
  (bar 1.0, panels `solid`, toasts and volume 0.97), so the blur set in Umbriel does not show there.
- **Title bars.** Those Windows draws are taken away (`no_titles`), a thin edge of about 8 px stays. Programs that draw their own keep it.
- **Noctalia's settings window** is there, with what has a meaning on Windows. It writes `noctalia.toml` with Noctalia's names. All of them are
  in one table, `umbreon-ui/src/prefs.rs`. Left out: what belongs to Wayland, systemd or the lock screen, the dock, the desktop widgets, a bar
  on the left or right, online calendars, custom palettes and the message shown when a program uses the microphone or the camera.
- **One of these defaults differs from Noctalia's.** The on-screen display for the microphone level is off, because programs change that level by themselves.
- **Day and night** follow the sun of the weather's town, or the times written in the settings (`umbreon-wm/src/day.rs`).
- **Anti-cheats.** Nothing is done to a game besides showing, placing and giving it the keyboard, and nothing to hide from its anti-cheat.
  One may still object to a global keyboard hook: only a trial on the real machine can say.
- **Antivirus.** On 27 December, Defender in the VM took the installed program for malware (`Behavior:Win32/Persistence.A!ml`) and removed
  it: an unsigned program that has itself started as administrator with the session. The copy run without installing was left alone.
  Installing without administrator rights removes what looks worst, the task that starts it as administrator, but promises nothing: Defender
  also blocked the file itself afterwards, in the build folder. We do not disguise it. The remedies are a signature, a report to Microsoft as a false positive, or the user allowing it.

## 10. What the tests settled, and what is left

Settled in the VM, with Windows 11 build 26200:

- **The mouse got stuck on the real machine for three reasons**, all found and fixed: an administrator window in front, the taskbar after a
  click, an always-on-top window against the edge. The VM had missed the first because its administrator separation was off. It is on now.
  The third needs two signs from Windows: a change of window in front, and `EVENT_OBJECT_REORDER` on the desktop, the only one sent when a
  window already in front becomes always on top.
- **The bar does not change smoothness**: 269 late frames of 1419 with it, 269 of 1418 without, at 155 Hz. The VM has no graphics card and
  misses about 17-19 % of frames at 155 Hz, 0.7 % at 60 Hz. Compare runs only at the same rate; the log now writes it.
- **QEMU's PS/2 mouse sometimes holds movements back** and delivers them with the next one. A mouse test that reports no movement at all is
  that, not Umbreon. `jobs/drag.ps1` makes its input inside Windows and does not suffer from it.

- The mouse crosses through the doors both ways, at the matching height, and carries a window along.
- Noctalia's commands can also be sent from outside: `umbreon.exe --do "noctalia msg ..."`.
- Notepad, Paint, Explorer, Task Manager, Edge, Calculator and Settings tile, float, minimize and go full screen by themselves (F11).
- Win+key never opens Start; Win alone still does. With Start open, a shortcut closes it and the window gets the keyboard.
- A crash puts the monitors back in 0.1 s and the manager is running again after 0.5 s. Workspaces are forgotten.
- A monitor that disappears and returns gets its windows back.
- 0 ms of CPU in ten idle seconds, and with the mouse moving.
- **`/file`**: the disk's own table (`$MFT`) read in 2 MB blocks, after WinRust, instead of one file after the other through Windows: 0.2 s
  instead of 0.3 (1.35 s when nothing is cached), for 207,000 names instead of 161,000, since a file with several names has them all. Both ways
  gave the same names, folders and kinds for every file. Freshly written files come first. A search takes 0.4 to 5 ms in 350,000 names. If the
  table is in too many pieces or cannot be read, the old way answers.
- **Memory freed is given back** after the start and when a panel closes (`rt::trim`, the counterpart of the `malloc_trim` of Umbriel and
  Noctalia): the bar holds 5.2 MB instead of 6.8 after two rounds of all panels.
- **The graphics card, asked of the kernel** (`card.rs`, `D3DKMTQueryStatistics`, as the Task Manager does). NVIDIA's `nvml.dll` loads a second
  copy of itself that stays after `FreeLibrary`: 20 MB until the program ended, from the first look at the control centre. Windows' counters
  (PDH) kept 4 MB for one number on the bar; they are now opened only to follow another program, which must not be opened itself. The
  bar went from 36 MB to 12 MB after two rounds of all panels, and its peak from 51 to 26. `nvidia-smi` shows a higher use on an idle card: it counts otherwise.
  Reading one engine takes 0.4 ms, so only the first, those at work and one of the others in turn are read each second: 750 ms of CPU in
  three minutes, against 859 with the counters and about 1,800 when all 14 were read.
- **The border is held for a moment** (`glow.rs`): Windows Terminal sets its own colour up to 15 ms after it takes or loses the keyboard, and one
  picture of it shows as a blink. A thread sets ours without a pause for 40 ms (0.6 µs a call), now and then until 250 ms, and ends.
- **The background thread gives freed memory back as it ends** (`later.rs`): 5.4 MB at rest instead of 6.4.
- **`umbreon-ui` is compiled for speed** (`opt-level = 3`): drawing is 1.3 to 1.8 times as fast for 240 KB more. The other crates gain nothing.
- **The overview**: our own work is 0.1 to 0.3 ms a picture. The rest (2 to 3 ms, up to 90 in the VM) is Windows taking the places of the
  miniatures; only those that changed are said again, about 48 of 129. Measure it on the real graphics card before changing anything.

Still open, only the real machine can say:

- Whether the screens blink when the layout is applied, and whether a line shows at the edge.
- First run on the real machine, 2026-12-26: both monitors accepted the corner layout, no error, one administrator window left out.
- Whether heavy apps (browsers, Discord, games) keep up at 155 Hz (the log now counts it), and what anti-cheats think of the keyboard hook.
- Whether browsers really use less CPU once parked. Read in Chromium's source, not measured.

Known limits: without administrator rights (refused at start), an administrator window in front stops the mouse and shortcuts. A new window
shows for an instant where Windows put it before it joins the strip. Programs that ask Windows where the taskbar is get no answer while our
bar runs, so a few may open their small window in an odd place. Explorer keeps the room of its hidden taskbar, so a maximized window that
Umbreon does not manage stops 48 px (at 100 %) above the bottom of the screen; windows in the strip use the full height. Windows' second
taskbar blinks for about 3 s after the start. Task Manager in full screen stops 2 px short of the edge on a 2560 px monitor.

## 11. Upstream's notice about Anthropic

WinRust's repository carries a statement refusing use of its material for training by Anthropic. It says other people and companies may use the
code under its licences. A part of ours comes from it since 27 December: reading the disk's table (see `THIRD-PARTY.md`). Two things follow: check the
model-training setting of the Claude account used on this project, and do not send upstream any commit that credits Claude, since their checks
reject it.
