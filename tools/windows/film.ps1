# Films Umbreon for the README: docs\*.gif. Only on GitHub's machines (workflow "Pictures"): it takes over the screen and the keyboard,
# and nothing of a real person's desktop can end up in a public picture.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only on GitHub''s machines: this takes over the screen and the keyboard.' }
$root = Split-Path (Split-Path $PSScriptRoot)
$out = "$root\docs"
$work = "$env:RUNNER_TEMP\film"
$mine = "$work\umbreon"
New-Item $mine, $out -ItemType Directory -Force | Out-Null

Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Stage {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; public short spec, driver, size, extra; public int fields, x, y, turn, fixedOut;
    public short color, duplex, yres, tt, collate; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string form; public short pixels; public int bits, w, h, flags, hz;
    public int a, b, c, d, e, f, g, i; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int n, ref Mode m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref Mode m, int f);
  public static int Size(int w, int h) { var m = new Mode(); m.size = (short)Marshal.SizeOf(typeof(Mode)); EnumDisplaySettingsW(null, -1, ref m); m.w = w; m.h = h; m.fields = 0x180000; return ChangeDisplaySettingsW(ref m, 0); }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  // What the machine itself left open, so that only our own windows are filmed.
  public static List<string> Clear() { var l = new List<string>(); EnumWindows((h, _) => { var s = new StringBuilder(200); GetClassNameW(h, s, 200); var c = s.ToString();
    if (IsWindowVisible(h) && c != "Progman" && c != "WorkerW" && c != "Shell_TrayWnd") { l.Add(c); ShowWindow(h, 0); } return true; }, IntPtr.Zero); return l; }
  public static void MouseAway() { SetCursorPos(799, 899); }
}
"@
"screen: $([Stage]::Size(1600, 900))"
"hidden: $([Stage]::Clear() -join ', ')"
[Stage]::MouseAway()

# The terminal in the colours of the rest.
$wt = "$env:LOCALAPPDATA\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState"
New-Item $wt -ItemType Directory -Force | Out-Null
@"
{ "theme": "night", "showTabsInTitlebar": true,
  "profiles": { "defaults": { "colorScheme": "night", "padding": "14", "font": { "size": 11 } } },
  "schemes": [ { "name": "night", "background": "#222436", "foreground": "#C8D3F5", "cursorColor": "#C8D3F5", "selectionBackground": "#2D3F76",
    "black": "#1B1D2B", "red": "#FF757F", "green": "#C3E88D", "yellow": "#FFC777", "blue": "#82AAFF", "purple": "#C099FF", "cyan": "#86E1FC", "white": "#828BB8",
    "brightBlack": "#444A73", "brightRed": "#FF757F", "brightGreen": "#C3E88D", "brightYellow": "#FFC777", "brightBlue": "#82AAFF", "brightPurple": "#C099FF", "brightCyan": "#86E1FC", "brightWhite": "#C8D3F5" } ],
  "themes": [ { "name": "night", "window": { "applicationTheme": "dark" }, "tab": { "background": "#222436" }, "tabRow": { "background": "#1E2030", "unfocusedBackground": "#1E2030" } } ] }
"@ | Out-File "$wt\settings.json" -Encoding ascii

# The same wallpaper once more, over the icons of the desktop and what Windows writes in its corner on these machines.
@"
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition 'using System; using System.Windows.Forms; using System.Runtime.InteropServices;
public class Back : Form {
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint f);
  protected override bool ShowWithoutActivation { get { return true; } }
  protected override CreateParams CreateParams { get { var p = base.CreateParams; p.ExStyle |= 0x08000080; return p; } }
  protected override void OnShown(EventArgs e) { SetWindowPos(Handle, (IntPtr)1, 0, 0, 1600, 900, 0x10); }
}'
`$b = New-Object Back
`$b.FormBorderStyle = 'None'; `$b.ShowInTaskbar = `$false; `$b.StartPosition = 'Manual'; `$b.Size = New-Object Drawing.Size 1600, 900
`$b.BackgroundImage = [Drawing.Image]::FromFile('$root\docs\dunes.jpg'); `$b.BackgroundImageLayout = 'Stretch'
[Windows.Forms.Application]::Run(`$b)
"@ | Out-File "$work\back.ps1" -Encoding utf8
$back = Start-Process powershell.exe "-NoProfile -ExecutionPolicy Bypass -File `"$work\back.ps1`"" -WindowStyle Hidden -PassThru
Start-Sleep 5

# Something neutral to show: this very repository.
$demo = "$env:SystemDrive\umbreon"
New-Item $demo -ItemType Directory -Force | Out-Null
foreach ($d in 'crates', 'licences', 'sounds', 'tools') { Copy-Item "$root\$d" $demo -Recurse -Force }
foreach ($f in 'README.md', 'DESIGN.md', 'CHANGELOG.md', 'THIRD-PARTY.md', 'LICENSE', 'Cargo.toml') { Copy-Item "$root\$f" $demo }
Copy-Item "$root\tools\GUIDE.txt" $demo
$common = @'
$Host.UI.RawUI.WindowTitle = 'umbreon'
$e = [char]27
function prompt { "$e[38;2;130;170;255m~/umbreon$e[0m $e[38;2;195;232;141m>$e[0m " }
Set-Location "$env:SystemDrive\umbreon"
Clear-Host

'@
$common + @'
"$(prompt)cat crates/strip-core/src/desk.rs"
foreach ($l in (Get-Content 'crates\strip-core\src\desk.rs' -Encoding UTF8 | Select-Object -Skip 9 -First 34)) {
  if ($l -match '^\s*//') { "$e[38;2;99;109;166m$l$e[0m"; continue }
  $l = [regex]::Replace($l, '\b(pub|fn|let|mut|struct|enum|impl|for|in|if|else|match|use|const|return)\b', "$e[38;2;192;153;255m`$1$e[39m")
  [regex]::Replace($l, '\b(i32|f64|usize|bool|Rect|Vec|Option)\b', "$e[38;2;134;225;252m`$1$e[39m")
}
'@ | Out-File "$work\code.ps1" -Encoding utf8
$common + @'
"$(prompt)ls crates"
Get-ChildItem crates -Directory | ForEach-Object {
  $n = (Get-ChildItem $_.FullName -Recurse -Filter *.rs | Get-Content | Measure-Object -Line).Lines
  "  $e[38;2;130;170;255m{0,-16}$e[0m{1,7:n0} lines" -f $_.Name, $n
}
""
"$(prompt)Get-Process umbreon"
Get-Process umbreon | Sort-Object PrivateMemorySize64 | ForEach-Object { "  umbreon  $e[38;2;195;232;141m{0,6:n1} MB$e[0m" -f ($_.PrivateMemorySize64 / 1MB) }
""
'@ | Out-File "$work\small.ps1" -Encoding utf8

$common + @'
"$(prompt)cat GUIDE.txt"
Get-Content GUIDE.txt -Encoding UTF8 | Select-Object -First 36
'@ | Out-File "$work\guide.ps1" -Encoding utf8

$exe = "$mine\umbreon.exe"
Copy-Item "$root\target\x86_64-pc-windows-msvc\release\umbreon.exe" $exe
$utf8 = New-Object Text.UTF8Encoding($false)
$c = [IO.File]::ReadAllText("$root\crates\umbreon-config\src\config.toml").Replace('show_cheatsheet = true', 'show_cheatsheet = false')
[IO.File]::WriteAllText("$mine\config.toml", $c, $utf8)
$c = [IO.File]::ReadAllText("$root\crates\umbreon-config\src\windows.toml").Replace('admin = true', 'admin = false')
[IO.File]::WriteAllText("$mine\windows.toml", $c, $utf8)
[IO.File]::WriteAllText("$mine\noctalia.toml", @"
[bar.default]
start = ["launcher", "wallpaper", "workspaces", "system-monitor"]
end = ["notifications", "clipboard", "network", "volume", "control-center", "session"]

[control_center]
avatar = '$root\docs\dunes.jpg'

[location]
address = "Paris"

[widget.network]
show_label = false
"@, $utf8)

function Send-Umbreon([string]$Command, [int]$Wait = 600) { Start-Process $exe "--do `"$Command`"" -Wait; Start-Sleep -Milliseconds $Wait }
function Get-State { Send-Umbreon 'dump' 700; Get-Content "$mine\umbreon-state.txt" -Encoding UTF8 }
function Open-Terminal([string]$Script) { Start-Process wt.exe "-w new powershell -NoProfile -NoLogo -NoExit -ExecutionPolicy Bypass -File `"$Script`""; Start-Sleep 6 }
function Send-Keys([string[]]$Keys) { foreach ($k in $Keys) { [Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds 120 } }

# Films while $Scene runs, then makes the GIF: colours chosen for it, and only what changes in each picture.
function Save-Film([string]$Name, [scriptblock]$Scene) {
  $raw = "$work\$Name.mkv"
  $i = New-Object Diagnostics.ProcessStartInfo 'ffmpeg', "-y -loglevel error -f gdigrab -framerate 30 -draw_mouse 0 -i desktop -c:v libx264rgb -preset ultrafast -qp 0 `"$raw`""
  $i.RedirectStandardInput = $true; $i.UseShellExecute = $false; $i.CreateNoWindow = $true
  $p = [Diagnostics.Process]::Start($i)
  Start-Sleep -Milliseconds 1500
  & $Scene
  $p.StandardInput.Write('q'); $p.StandardInput.Flush()
  if (-not $p.WaitForExit(30000)) { $p.Kill(); throw "${Name}: ffmpeg does not stop" }
  $look = 'fps=20,scale=1120:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle'
  & ffmpeg -y -loglevel error -ss 0.7 -i $raw -filter_complex $look "$out\$Name.gif"
  if ($LASTEXITCODE) { throw "${Name}: ffmpeg $LASTEXITCODE" }
  "{0}.gif {1:n1} MB" -f $Name, ((Get-Item "$out\$Name.gif").Length / 1MB)
}

try {
  Start-Process $exe
  Start-Sleep 6
  Send-Umbreon "noctalia msg wallpaper-set $root\docs\dunes.jpg" 2500
  Send-Umbreon 'noctalia msg color-scheme-set community Tokyo Night Moon' 3000

  Open-Terminal "$work\code.ps1"
  Start-Process $exe "--explorer $demo"
  Start-Sleep 3
  if ((Get-State) -match 'floats \[\d') { Send-Umbreon 'window-toggle-floating' }
  Open-Terminal "$work\small.ps1"
  Send-Umbreon 'window-set-primary-extent 0.333'
  Start-Process msedge.exe "--app=https://github.com/AtaraxyState/umbreon --no-first-run --no-default-browser-check --disable-sync --force-dark-mode --user-data-dir=`"$work\edge`""
  Start-Sleep 12
  Send-Umbreon 'window-set-primary-extent 0.5'
  Send-Umbreon 'workspace-switch --index 2'
  Open-Terminal "$work\guide.ps1"
  Send-Umbreon 'window-set-primary-extent 0.8'
  Send-Umbreon 'workspace-switch --index 1'
  Send-Umbreon 'column-focus-first' 1200
  Get-State

  # Each command takes about 0.4 s to start: the waits come on top.
  Save-Film 'windows' {
    Send-Umbreon 'window-focus-right' 300
    Send-Umbreon 'window-focus-right' 300
    Send-Umbreon 'window-focus-right' 900
    Send-Umbreon 'window-focus-left' 400
    Send-Umbreon 'window-consume-left' 900
    Send-Umbreon 'window-consume-or-expel-right' 700
    Send-Umbreon 'overview-open' 1500
    Send-Umbreon 'overview-close' 500
    Send-Umbreon 'workspace-switch --index 2' 900
    Send-Umbreon 'workspace-switch --index 1' 600
    Send-Umbreon 'column-focus-first' 900
  }
  Get-State

  Save-Film 'panels' {
    Send-Umbreon 'noctalia msg panel-open launcher' 700
    Send-Keys '1', '2', '*', '7', '.', '5'
    Start-Sleep -Milliseconds 1000
    Send-Keys (1..6 | ForEach-Object { '{BACKSPACE}' })
    Send-Keys '/', 'e', 'm', 'o', ' ', 'c', 'a', 't'
    Start-Sleep -Milliseconds 1200
    Send-Umbreon 'noctalia msg panel-toggle launcher' 200
    Send-Umbreon 'noctalia msg panel-open control-center' 1800
    Send-Umbreon 'noctalia msg panel-toggle control-center' 200
    Send-Umbreon 'noctalia msg panel-open control-center weather' 1800
    Send-Umbreon 'noctalia msg panel-toggle control-center' 200
    Send-Umbreon 'noctalia msg panel-open session' 1300
    Send-Umbreon 'noctalia msg panel-toggle session' 700
  }

  Send-Umbreon 'noctalia msg panel-open control-center system' 4000
  Save-Film 'colours' {
    foreach ($p in 'Catppuccin', 'Gruvbox', 'Nord') { Send-Umbreon "noctalia msg color-scheme-set builtin $p" 900 }
    Send-Umbreon 'noctalia msg theme-mode-set light' 1200
    Send-Umbreon 'noctalia msg theme-mode-set dark' 700
    Send-Umbreon 'noctalia msg color-scheme-set wallpaper m3-content' 1200
    Send-Umbreon 'noctalia msg color-scheme-set community Tokyo Night Moon' 900
  }
}
finally {
  Send-Umbreon 'session-quit skip-confirmation' 1500
  Stop-Process $back.Id -ErrorAction SilentlyContinue
  Copy-Item "$mine\umbreon.log", "$mine\umbreon-state.txt" $work -ErrorAction SilentlyContinue
}
