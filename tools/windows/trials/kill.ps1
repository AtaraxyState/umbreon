Add-Type -AssemblyName System.Windows.Forms
function Scr($n) { "$n | $(([W]::Screens() | Where-Object { $_ -notmatch 'off$' } | ForEach-Object { $_.Split('|')[3] }) -join ' ; ') | taskbar $([U9.V]::IsWindowVisible([U9.V]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, 'Shell_TrayWnd', [NullString]::Value))) | processes $((Get-Process umbreon -ErrorAction SilentlyContinue | Measure-Object).Count) | kept $(Test-Path "$env:LOCALAPPDATA\Umbreon\avant.bin")" }
$e = "$env:TEMP\pnl\umbreon.exe"; Start-Process regedit; Start-Sleep 2
Scr 'running'
$g = Get-CimInstance Win32_Process -Filter "name='umbreon.exe'" | Where-Object { $_.CommandLine -notmatch '--' }
Stop-Process -Id $g.ProcessId -Force; Start-Sleep 3; Scr 'guard killed'
"regedit $(Offs (Get-Process regedit).MainWindowHandle)"
Start-Process $e; Start-Sleep 5; Scr 'started again'
Get-Process umbreon | Stop-Process -Force; Start-Sleep 2; Scr 'all killed'
Start-Process $e; Start-Sleep 5; Scr 'started again'
[void](Send-Umbreon 'session-quit skip-confirmation'); Start-Sleep 3; Scr 'quit'
"regedit $(Offs (Get-Process regedit).MainWindowHandle)"; Get-Process regedit | Stop-Process -Force
Start-Process $e; Start-Sleep 4; Scr 'running'
Get-Content "$env:TEMP\pnl\umbreon-1.log" -Encoding utf8 -Tail 3
