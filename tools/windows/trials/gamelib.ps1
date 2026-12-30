$jd = "$env:TEMP\game"; New-Item $jd -ItemType Directory -Force | Out-Null
$src = @'
using System; using System.Drawing; using System.Windows.Forms; using System.Runtime.InteropServices;
class Game : Form {
 [DllImport("user32")] static extern bool SetProcessDPIAware();
 bool mini, full; Timer t = new Timer();
 protected override CreateParams CreateParams { get { var c = base.CreateParams; if (full) c.Style = unchecked((int)0x80000000) | 0x10000000; return c; } }
 Game(string[] a) { mini = Array.IndexOf(a, "mini") >= 0; TopMost = Array.IndexOf(a, "top") >= 0; Text = "Fake game"; BackColor = Color.DarkGreen; StartPosition = FormStartPosition.Manual; KeyPreview = true;
  if (Array.IndexOf(a, "late") >= 0) { FormBorderStyle = FormBorderStyle.None; Bounds = new Rectangle(900, 500, 800, 500); t.Interval = 4000; t.Tick += (s, e) => { t.Stop(); Full(); }; t.Start(); } else { FormBorderStyle = FormBorderStyle.None; full = true; Bounds = Screen.PrimaryScreen.Bounds; if (Array.IndexOf(a, "max") >= 0) { full = false; WindowState = FormWindowState.Maximized; } }
  KeyDown += (s, e) => { if (e.KeyCode == Keys.F2) { full = false; FormBorderStyle = FormBorderStyle.FixedSingle; Bounds = new Rectangle(300, 300, 1280, 720); } if (e.KeyCode == Keys.F3) Full(); };
  Deactivate += (s, e) => { if (mini && full) WindowState = FormWindowState.Minimized; }; }
 void Full() { full = true; FormBorderStyle = FormBorderStyle.None; Bounds = Screen.PrimaryScreen.Bounds; }
 protected override void OnPaint(PaintEventArgs e) { e.Graphics.DrawString("FAKE GAME", new Font("Segoe UI", 60), Brushes.White, 200, 200); }
 [STAThread] static void Main(string[] a) { SetProcessDPIAware(); Application.Run(new Game(a)); } }
'@
if ($true) { [IO.File]::WriteAllText("$jd\j.cs", $src); & "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /out:"$jd\fakegame.exe" "$jd\j.cs" | Out-Null }
function Bars { $o = @(); $h = [IntPtr]::Zero; while (($h = [U9.V]::FindWindowEx([IntPtr]::Zero, $h, $script:strip, [NullString]::Value)) -ne [IntPtr]::Zero) { $o += [U9.V]::IsWindowVisible($h) }; "bars visible: $($o -join ' ')" }
Add-Type -Namespace U9 -Name V -MemberDefinition '[DllImport("user32", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t); [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h); [DllImport("user32")] public static extern bool IsIconic(IntPtr h);'
$strip = 'UmbreonStrip'
function St($n) { $j = Get-Process fakegame -ErrorAction SilentlyContinue; "$n | front $(Front) | $(Bars) | game $(if ($j) { "$($j.MainWindowHandle) $(Offs $j.MainWindowHandle) mini $([U9.V]::IsIconic($j.MainWindowHandle))" })" }
