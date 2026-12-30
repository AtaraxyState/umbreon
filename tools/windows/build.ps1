# Builds, replaces the program in the trial folder and starts it again. The settings in that folder are left alone.
# powershell -ExecutionPolicy Bypass -File tools\windows\build.ps1 [-Tests] [-NoStart] [-Folder PATH]
param([switch]$Tests, [switch]$NoStart, [string]$Folder)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
if (-not $Folder) { $Folder = Join-Path (Split-Path $root) 'Umbreon' }
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = 'rust-lld'
Push-Location $root
try {
  if ($Tests) { cargo test; if ($LASTEXITCODE) { throw 'some tests fail' } }
  cargo build --release -p umbreon-wm --target x86_64-pc-windows-msvc
  if ($LASTEXITCODE) { throw 'the build fails' }
} finally { Pop-Location }
$new = "$root\target\x86_64-pc-windows-msvc\release\umbreon.exe"
New-Item $Folder -ItemType Directory -Force | Out-Null
$exe = "$Folder\umbreon.exe"
# Windows of Umbreon's file explorer stay open, with the old program. The guard runs as administrator: its command line cannot be read.
function Get-Running { @(Get-CimInstance Win32_Process -Filter "Name='umbreon.exe'" | Where-Object { $_.CommandLine -notmatch '--explorer' }) }
if (Get-Running) {
  Start-Process $new '--do "session-quit skip-confirmation"' -Wait
  for ($i = 0; $i -lt 50 -and (Get-Running); $i++) { Start-Sleep -Milliseconds 200 }
  if (Get-Running) { throw 'Umbreon is still running: leave it with Win+Esc' }
}
Get-ChildItem $Folder -Filter 'umbreon-*.exe' | Where-Object { $_.Name -match '^umbreon-(old|ancien)' } | ForEach-Object { try { Remove-Item $_.FullName -Force -ErrorAction Stop } catch {} }
try { Copy-Item $new $exe -Force -ErrorAction Stop } catch {
  # A program that runs cannot be replaced, but it can change its name.
  Rename-Item $exe "umbreon-old-$(Get-Date -Format HHmmss).exe"
  Copy-Item $new $exe
}
"$((Get-Item $exe).Length) bytes: $exe"
if (-not $NoStart) { Start-Process $exe; "Started. Windows asks for administrator rights. Log: $Folder\umbreon.log" }
