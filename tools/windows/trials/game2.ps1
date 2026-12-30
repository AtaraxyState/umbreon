Get-Process umbreon | Select-Object -First 1 | ForEach-Object { "$($_.Path)" }
St 'before'
foreach ($a in 'plain', 'top', 'mini', 'late') {
  "=== $a"; Start-Process "$jd\fakegame.exe" $a; Start-Sleep 4; if ("$(Front)" -notmatch "WindowsForms") { "not in front: clicked"; Click 200 1500 }; Start-Sleep -Milliseconds 800; St 'game'
  if ($a -eq 'plain') { Photo j0 3840 2160 0 0 }
  [void](Send-Umbreon 'window-focus-left'); Start-Sleep -Milliseconds 1500; St 'left'
  if ($a -eq 'plain') { Photo j1 3840 2160 0 0 }
  [void](Send-Umbreon 'window-focus-right'); Start-Sleep -Milliseconds 1500; St 'right'
  if ($a -eq 'mini') { Photo j2 3840 2160 0 0 }
  Get-Process fakegame | Stop-Process -Force; Start-Sleep 1; St 'closed'
}
Get-Content "$env:TEMP\pnl\umbreon.log" -Encoding utf8 -Tail 8
