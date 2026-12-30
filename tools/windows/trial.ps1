# Runs one or more trial scenarios, one after the other, as administrator (Windows asks each time).
# powershell -ExecutionPolicy Bypass -File tools\windows\trial.ps1 game2 f11
# CAREFUL: they take the mouse and the keyboard. Read trials\README.md first.
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Names)
$ErrorActionPreference = 'Stop'
$games = Get-Process VALORANT*, vgc, vgtray -ErrorAction SilentlyContinue
if ($games) { throw "Refused: $(($games.Name | Sort-Object -Unique) -join ', ') is running. No simulated mouse or keyboard in front of an anti-cheat." }
$folder = Join-Path (Split-Path (Resolve-Path "$PSScriptRoot\..\..").Path) 'Umbreon'
$out = "$env:TEMP\umbreon-trials"; New-Item $out -ItemType Directory -Force | Out-Null
foreach ($n in $Names) {
  $s = "$out\$n.ps1"; $r = "$out\$n.txt"
  $text = foreach ($f in 'lib', 'noteslib', 'olib', 'ttlib', 'gamelib', $n) { [IO.File]::ReadAllText("$PSScriptRoot\trials\$f.ps1") }
  # Written for the virtual machine, where the program and the pictures are elsewhere.
  $text = ($text -join "`r`n").Replace('$env:TEMP\pnl', $folder).Replace('\\host.lan\Data\out', $out)
  [IO.File]::WriteAllText($s, $text, (New-Object Text.UTF8Encoding $true))
  Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -Command `"& '$s' *> '$r'`"" -Verb RunAs -WindowStyle Hidden -Wait
  "===== $n"; Get-Content $r
}
"Pictures and texts: $out"
