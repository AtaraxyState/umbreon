# Compile, remplace le programme dans le dossier d'essai et le relance. Les réglages du dossier ne sont pas touchés.
# powershell -ExecutionPolicy Bypass -File tools\windows\construire.ps1 [-Tests] [-SansLancer] [-Dossier CHEMIN]
param([switch]$Tests, [switch]$SansLancer, [string]$Dossier)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
if (-not $Dossier) { $Dossier = Join-Path (Split-Path $root) 'Umbreon' }
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = 'rust-lld'
Push-Location $root
try {
  if ($Tests) { cargo test; if ($LASTEXITCODE) { throw 'des tests échouent' } }
  cargo build --release -p umbreon-wm --target x86_64-pc-windows-msvc
  if ($LASTEXITCODE) { throw 'la compilation échoue' }
} finally { Pop-Location }
$new = "$root\target\x86_64-pc-windows-msvc\release\umbreon.exe"
New-Item $Dossier -ItemType Directory -Force | Out-Null
$exe = "$Dossier\umbreon.exe"
# Les fenêtres de l'explorateur Umbreon restent ouvertes, avec l'ancien programme. La garde tourne en administrateur : sa ligne de commande est illisible.
function Get-Running { @(Get-CimInstance Win32_Process -Filter "Name='umbreon.exe'" | Where-Object { $_.CommandLine -notmatch '--explorer' }) }
if (Get-Running) {
  Start-Process $new '--do "session-quit skip-confirmation"' -Wait
  for ($i = 0; $i -lt 50 -and (Get-Running); $i++) { Start-Sleep -Milliseconds 200 }
  if (Get-Running) { throw 'Umbreon tourne encore : le quitter avec Win+Échap' }
}
Get-ChildItem $Dossier -Filter 'umbreon-ancien*.exe' | ForEach-Object { try { Remove-Item $_.FullName -Force -ErrorAction Stop } catch {} }
try { Copy-Item $new $exe -Force -ErrorAction Stop } catch {
  # Un programme ouvert ne peut pas être remplacé, mais il peut changer de nom.
  Rename-Item $exe "umbreon-ancien-$(Get-Date -Format HHmmss).exe"
  Copy-Item $new $exe
}
foreach ($f in 'windows.toml') { if (-not (Test-Path "$Dossier\$f")) { Copy-Item "$root\crates\umbreon-config\tests\$f" $Dossier } }
if (-not (Test-Path "$Dossier\sounds")) { Copy-Item "$root\sounds" $Dossier -Recurse }
"$((Get-Item $exe).Length) octets : $exe"
if (-not $SansLancer) { Start-Process $exe; "Lancé. Windows demande l'autorisation administrateur. Journal : $Dossier\umbreon.log" }
