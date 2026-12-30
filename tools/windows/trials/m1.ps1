function Costs($t) {
  $cl = @{}; Get-CimInstance Win32_Process -Filter "Name='umbreon.exe'" | ForEach-Object { $cl[[int]$_.ProcessId] = (($_.CommandLine -replace '^"[^"]*"|^\S+', '').Trim() -replace '^$', 'guard') }
  $ws = @{}; Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'umbreon%'" | ForEach-Object { $ws[[int]$_.IDProcess] = [int]($_.WorkingSetPrivate / 1KB) }
  $r = Get-Process umbreon | Sort-Object { $cl[$_.Id] } | ForEach-Object { "$(($cl[$_.Id] -split ' ')[0]) $([int]($_.PrivateMemorySize64/1KB)) KB ($($ws[$_.Id]) in memory, $([int]($_.WorkingSet64/1KB)) with shared), $($_.HandleCount) h, $([int]$_.TotalProcessorTime.TotalMilliseconds) ms" }
  "${t}: $($r -join ' | ')"
}
$seen = ""; Start-Sleep -Seconds 4; Costs 'started'
foreach ($k in 1, 2) {
  foreach ($p in 'launcher', 'control-center', 'wallpaper', 'clipboard', 'session') { [void](Send-Umbreon "noctalia msg panel-open $p"); Start-Sleep -Milliseconds 1100; [void]$null; $script:seen += "$((Front) -replace ".* ") "; Key 0x1B 600; Shut }
  Over open; Over close; Start-Sleep -Milliseconds 600
  Start-Sleep -Seconds 2; Costs "after all panels, round $k"
}
Start-Sleep -Seconds 5; Costs 'five seconds later'
Get-Content "$env:TEMP\pnl\umbreon.log" -Encoding utf8 -Tail 6
"opened: $seen"
