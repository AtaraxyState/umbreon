function Js { [void](Send-Umbreon 'dump'); Start-Sleep -Milliseconds 300; Get-Content "$env:TEMP\pnl\umbreon-state.txt" -Encoding utf8 | Select-String 'fakegame' | ForEach-Object { "   $_" } }
"=== late, in front"; Start-Process "$jd\fakegame.exe" -ArgumentList top, late; Start-Sleep -Milliseconds 2000; Click 1300 750; Start-Sleep 4; St 'game'; Js
[void](Send-Umbreon 'window-focus-left'); Start-Sleep -Milliseconds 1200; St 'left'
[void](Send-Umbreon 'window-focus-right'); Start-Sleep -Milliseconds 1200; St 'right'
Key 0x71 1500; St 'F2: windowed'; Js; Photo j0 3840 2160 0 0
Key 0x72 1500; St 'F3: full again'; Js
[void](Send-Umbreon 'workspace-switch 2'); Start-Sleep -Milliseconds 1200; St 'workspace 2'
[void](Send-Umbreon 'workspace-switch 1'); Start-Sleep -Milliseconds 1200; St 'workspace 1'; Js
Get-Process fakegame | Stop-Process -Force; Start-Sleep 1; St 'closed'
"=== its launcher goes away"
$n = Start-Process "$env:windir\System32\charmap.exe" -PassThru; Start-Sleep 2; $r = Start-Process regedit -PassThru; Start-Sleep 2; "launcher $(Front)"
Start-Process "$jd\fakegame.exe" mini; Start-Sleep -Milliseconds 900; Get-Process regedit | Stop-Process -Force; Start-Sleep 2; St 'game'
Get-Process fakegame, charmap | Stop-Process -Force; Start-Sleep 1
