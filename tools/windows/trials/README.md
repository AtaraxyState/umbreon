# Trial scenarios

Run by `..\trial.ps1 NAME`. All of them **take the mouse and the keyboard** for a few seconds to two minutes: tell whoever uses the PC, ask, and
touch nothing meanwhile. Refused when Valorant or Vanguard runs. Save your work first.

| Name | What it checks | What it touches |
|---|---|---|
| `f11` | a program's own full screen (F11) and ours, the bar hidden | opens and closes an Explorer window, puts the window in front in full screen for a moment |
| `game2` | a fake game in full screen, of four kinds; leaving it and coming back | builds and runs `%TEMP%\game\fakegame.exe` |
| `game3` | the same one: going windowed, workspaces, its launcher closing | also opens and **closes regedit and charmap** |
| `m1` | memory and processor after all the panels | opens and closes the panels |
| `kill` | everything goes back in place when the processes are ended | **ends Umbreon several times**, closes regedit |
| `v-crash` | the return after a crash of the window manager | ends that process; the workspaces are forgotten |
| `v-drag` | 132 crossings to the other monitor with a button held | presses on what is at the left of the main monitor: put an empty window there |

The others (title bars, settings, a monitor unplugged, Explorer restarted) are not here: they delete settings, close programs or change the
monitors. Rewrite them with care if one is needed.

`lib`, `noteslib`, `olib`, `ttlib` and `gamelib` hold the shared functions. Positions in pixels suppose a main 4K monitor at the right and a 2560x1440
one at the left. Pictures and texts go to `%TEMP%\umbreon-trials`.
