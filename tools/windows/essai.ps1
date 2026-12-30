# Lance un ou plusieurs scénarios d'essai, l'un après l'autre, en administrateur (Windows demande à chaque fois).
# powershell -ExecutionPolicy Bypass -File tools\windows\essai.ps1 jeu2 f11
# ATTENTION : ils prennent la souris et le clavier. Lire essais\LISEZMOI.md avant.
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Noms)
$ErrorActionPreference = 'Stop'
$jeux = Get-Process VALORANT*, vgc, vgtray -ErrorAction SilentlyContinue
if ($jeux) { throw "Refusé : $(($jeux.Name | Sort-Object -Unique) -join ', ') tourne. Pas de souris ni de clavier simulés devant un anti-triche." }
$Dossier = Join-Path (Split-Path (Resolve-Path "$PSScriptRoot\..\..").Path) 'Umbreon'
$out = "$env:TEMP\umbreon-essais"; New-Item $out -ItemType Directory -Force | Out-Null
foreach ($n in $Noms) {
  $s = "$out\$n.ps1"; $r = "$out\$n.txt"
  $text = foreach ($f in 'lib', 'noteslib', 'olib', 'ttlib', 'jeulib', $n) { [IO.File]::ReadAllText("$PSScriptRoot\essais\$f.ps1") }
  # Écrits pour la machine virtuelle : là, le programme et les images sont ailleurs.
  $text = ($text -join "`r`n").Replace('$env:TEMP\pnl', $Dossier).Replace('\\host.lan\Data\out', $out)
  [IO.File]::WriteAllText($s, $text, (New-Object Text.UTF8Encoding $true))
  Start-Process powershell "-NoProfile -ExecutionPolicy Bypass -Command `"& '$s' *> '$r'`"" -Verb RunAs -WindowStyle Hidden -Wait
  "===== $n"; Get-Content $r
}
"Images et textes : $out"
