# Kills the worker and samples the second monitor's place: it must go back to its normal spot, then the manager returns.
$d = "$env:TEMP\pnl"; $e = "$d\umbreon.exe"
if (-not (Get-Process umbreon -ErrorAction SilentlyContinue)) { Start-Process $e; Start-Sleep 4 }
$w = Get-CimInstance Win32_Process -Filter "name='umbreon.exe'" | Where-Object CommandLine -Match 'worker'; "worker $($w.ProcessId)"
$t = [Diagnostics.Stopwatch]::StartNew(); Stop-Process -Id $w.ProcessId -Force; $last = ''
while ($t.ElapsedMilliseconds -lt 4000) { $s = ([W]::Screens() | Where-Object { $_ -match '2560x1440' }).Split('|')[3]; if ($s -ne $last) { "{0,5} ms {1}" -f $t.ElapsedMilliseconds, $s; $last = $s }; Start-Sleep -Milliseconds 15 }
$n = Get-CimInstance Win32_Process -Filter "name='umbreon.exe'" | Where-Object CommandLine -Match 'worker'; "new worker $($n.ProcessId)"
[void](Send-Umbreon 'dump'); Start-Sleep -Milliseconds 400; "wrong: $(@(Get-Content "$d\umbreon-state.txt" | Select-String 'WRONG').Count)"; Get-Content "$d\umbreon.log" -Encoding utf8 | Select-String 'guard'
