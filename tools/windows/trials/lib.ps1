# Shared by the jobs: Win32 calls, screenshots, monitors.
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Collections.Generic;
public static class W {
  [DllImport("user32")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32")] public static extern bool GetCursorPos(out System.Drawing.Point p);
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmDeviceName; public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra; public int dmFields;
    public int x, y, dmDisplayOrientation, dmDisplayFixedOutput; public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmFormName; public short dmLogPixels; public int dmBitsPerPel, w, h, dmDisplayFlags, hz;
    public int a, b, c, d, e, f, g, i; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct DD { public int cb;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string text; public int flags;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string key; }
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern bool EnumDisplayDevices(string d, int i, ref DD dd, int f);
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern bool EnumDisplaySettings(string d, int i, ref DEVMODE m);
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern int ChangeDisplaySettingsEx(string d, ref DEVMODE m, IntPtr h, int f, IntPtr p);
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern int ChangeDisplaySettingsEx(string d, IntPtr m, IntPtr h, int f, IntPtr p);
  public static string Class(IntPtr h) { var s = new StringBuilder(200); GetClassName(h, s, 200); return s.ToString(); }
  public static List<string> Screens() { var l = new List<string>(); for (int i = 0; ; i++) { var d = new DD(); d.cb = Marshal.SizeOf(d); if (!EnumDisplayDevices(null, i, ref d, 0)) break;
      var m = new DEVMODE(); m.dmSize = (short)Marshal.SizeOf(m); bool ok = EnumDisplaySettings(d.name, -1, ref m);
      l.Add(d.name + "|" + d.text + "|flags " + d.flags + "|" + (ok ? m.x + "," + m.y + " " + m.w + "x" + m.h + "@" + m.hz : "off")); } return l; }
  public static int Set(string dev, int x, int y, int w, int h, int hz, bool primary) { var m = new DEVMODE(); m.dmSize = (short)Marshal.SizeOf(m);
      m.x = x; m.y = y; m.w = w; m.h = h; m.hz = hz; m.dmFields = 0x20 | 0x80000 | 0x100000 | 0x400000; return ChangeDisplaySettingsEx(dev, ref m, IntPtr.Zero, 1 | 0x10000000 | (primary ? 0x10 : 0), IntPtr.Zero); }
  public static int Off(string dev) { var m = new DEVMODE(); m.dmSize = (short)Marshal.SizeOf(m); m.dmFields = 0x20 | 0x80000 | 0x100000; return ChangeDisplaySettingsEx(dev, ref m, IntPtr.Zero, 1 | 0x10000000, IntPtr.Zero); }
  public static int Apply() { return ChangeDisplaySettingsEx(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero); }
}
'@ -ReferencedAssemblies System.Drawing
[void][W]::SetProcessDpiAwarenessContext([IntPtr](-4))
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Ob {
  [StructLayout(LayoutKind.Sequential)] struct CD { public IntPtr d; public int n; public IntPtr p; }
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32")] static extern IntPtr SendMessageTimeout(IntPtr h, int m, IntPtr w, ref CD l, int f, int ms, out IntPtr r);
  public static bool Do(string s) { var h = FindWindow("UmbreonDesk", null); if (h == IntPtr.Zero) return false; var b = Encoding.UTF8.GetBytes(s); var c = new CD(); c.d = (IntPtr)1; c.n = b.Length;
    c.p = Marshal.AllocHGlobal(b.Length + 1); Marshal.Copy(b, 0, c.p, b.Length); IntPtr r; SendMessageTimeout(h, 0x4A, IntPtr.Zero, ref c, 2, 5000, out r); Marshal.FreeHGlobal(c.p); return r == (IntPtr)1; }
}
'@
# Same message as "umbreon --do", without starting a program each time.
function Send-Umbreon($a) { [Ob]::Do($a) }
# The state once every window is in its place, or what it still is after 1.5 s.
function State($d) { for ($k = 0; $k -lt 6; $k++) { Remove-Item "$d\umbreon-state.txt" -ErrorAction SilentlyContinue; [void][Ob]::Do('dump')
    for ($i = 0; $i -lt 50 -and -not ((Test-Path "$d\umbreon-state.txt") -and (Get-Item "$d\umbreon-state.txt").Length); $i++) { Start-Sleep -Milliseconds 10 }; Start-Sleep -Milliseconds 20
    $s = Get-Content "$d\umbreon-state.txt"; if ($s -and -not ($s | Select-String WRONG)) { break }; Start-Sleep -Milliseconds 200 }; $s }
Add-Type -AssemblyName System.Drawing
function Shot($name, $width = 1600) {
  $x = [W]::GetSystemMetrics(76); $y = [W]::GetSystemMetrics(77); $w = [W]::GetSystemMetrics(78); $h = [W]::GetSystemMetrics(79)
  $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size)
  $s = New-Object Drawing.Bitmap $b, $width, ([int]($h * $width / $w)); $s.Save("\\host.lan\Data\out\$name.png"); $g.Dispose(); $b.Dispose(); $s.Dispose()
}
