[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Collections.Generic;
public static class Q {
 [DllImport("winsqlite3.dll")] static extern int sqlite3_open_v2([MarshalAs(UnmanagedType.LPStr)] string f, out IntPtr db, int flags, IntPtr v);
 [DllImport("winsqlite3.dll", CharSet=CharSet.Unicode)] static extern int sqlite3_prepare16_v2(IntPtr db, string s, int n, out IntPtr st, IntPtr t);
 [DllImport("winsqlite3.dll")] static extern int sqlite3_step(IntPtr st); [DllImport("winsqlite3.dll")] static extern int sqlite3_column_count(IntPtr st);
 [DllImport("winsqlite3.dll")] static extern IntPtr sqlite3_column_blob(IntPtr st, int i); [DllImport("winsqlite3.dll")] static extern int sqlite3_column_bytes(IntPtr st, int i);
 [DllImport("winsqlite3.dll")] static extern int sqlite3_finalize(IntPtr st); [DllImport("winsqlite3.dll")] static extern int sqlite3_close(IntPtr db); [DllImport("winsqlite3.dll")] static extern IntPtr sqlite3_errmsg16(IntPtr db);
 public static List<string> Run(string f, string s) { var o = new List<string>(); IntPtr db, st; int r = sqlite3_open_v2(f, out db, 1, IntPtr.Zero); if (r != 0) { o.Add("open " + r); return o; }
  r = sqlite3_prepare16_v2(db, s, -1, out st, IntPtr.Zero); if (r != 0) { o.Add("prepare " + r + " " + Marshal.PtrToStringUni(sqlite3_errmsg16(db))); return o; }
  while (sqlite3_step(st) == 100) { var l = new StringBuilder(); for (int i = 0; i < sqlite3_column_count(st); i++) { int n = sqlite3_column_bytes(st, i); var b = new byte[n]; if (n > 0) Marshal.Copy(sqlite3_column_blob(st, i), b, 0, n); l.Append(Encoding.UTF8.GetString(b)).Append(" | "); } o.Add(l.ToString()); }
  sqlite3_finalize(st); sqlite3_close(db); return o; }
 [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindFirstChangeNotificationW(string p, bool sub, int f);
 [DllImport("kernel32.dll")] public static extern int WaitForSingleObject(IntPtr h, int ms); [DllImport("kernel32.dll")] public static extern bool FindNextChangeNotification(IntPtr h);
}
'@
$db = "$env:LOCALAPPDATA\Microsoft\Windows\Notifications\wpndatabase.db"
[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]; [void][Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]
$ps = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
function Send($x, $tag = '', $app = $ps) { $d = New-Object Windows.Data.Xml.Dom.XmlDocument; $d.LoadXml($x); $n = New-Object Windows.UI.Notifications.ToastNotification $d; if ($tag) { $n.Tag = $tag }; [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show($n) }
function Toast($title, $body = '', $rest = '', $more = '', $pics = '') { "<toast launch='ouvert' $more><visual><binding template='ToastGeneric'>$pics<text>$title</text>$(if ($body) { "<text>$body</text>" })</binding></visual>$rest</toast>" }
function Rows { [Q]::Run($db, "select n.Id, n.Tag, h.PrimaryId from Notification n join NotificationHandler h on h.RecordId = n.HandlerId where n.Type='toast' order by n.[Order]") }
Add-Type -AssemblyName System.Drawing
function Photo($name, $w = 600, $h = 1200, $x = 3240, $y = 0) { $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $b.Save("\\host.lan\Data\out\$name.png"); $g.Dispose() }
function Cpu { $t = 0; Get-Process umbreon -ErrorAction SilentlyContinue | ForEach-Object { $t += $_.TotalProcessorTime.TotalMilliseconds }; $t }
function Log($n = 6) { [Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Content "$env:TEMP\pnl\umbreon.log" -Encoding utf8 | Select-Object -Last $n }
Add-Type -Namespace M -Name M -MemberDefinition '[DllImport("user32")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e); [DllImport("user32")] public static extern bool SetProcessDPIAware();'
[void][M.M]::SetProcessDPIAware()
function At($x, $y) { [void][M.M]::SetCursorPos([int]$x, [int]$y); [M.M]::mouse_event(1, 1, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 120 }
function Click($x, $y, $right) { At $x $y; $d = if ($right) { 8 } else { 2 }; [M.M]::mouse_event($d, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 40; [M.M]::mouse_event($d * 2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 120 }
Add-Type -Namespace K -Name K -MemberDefinition '[StructLayout(LayoutKind.Sequential)] public struct D { public IntPtr a; public int n; public IntPtr p; } [DllImport("user32", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t); [DllImport("user32")] public static extern IntPtr SendMessage(IntPtr h, int m, IntPtr w, ref D d); public static void Ask(string s) { var b = System.Text.Encoding.UTF8.GetBytes(s); var p = Marshal.AllocHGlobal(b.Length); Marshal.Copy(b, 0, p, b.Length); var d = new D { a = (IntPtr)1, n = b.Length, p = p }; SendMessage(FindWindow("UmbreonBar", null), 0x4A, IntPtr.Zero, ref d); Marshal.FreeHGlobal(p); }'
Add-Type -Namespace Z -Name Z -MemberDefinition '[DllImport("ntdll")] static extern int NtQueryWnfStateData(ref ulong name, IntPtr type, IntPtr scope, out uint stamp, byte[] buf, ref int len); public static int Read(ulong name) { var b = new byte[64]; int n = 64; uint s; int r = NtQueryWnfStateData(ref name, IntPtr.Zero, IntPtr.Zero, out s, b, ref n); return r < 0 ? r : BitConverter.ToInt32(b, 0); }'
function Profile { @('everything', 'priority only', 'alarms only')[[Z.Z]::Read(0xd83063ea3bf1c75)] }
function Panel($page) { [K.K]::Ask("0 panel-toggle control-center $page"); Start-Sleep -Milliseconds 700 }
function In($x, $y) { Click (1474 + 1.5 * $x) (50 + 1.5 * $y); Start-Sleep -Milliseconds 350 }
