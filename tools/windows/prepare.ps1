# Run once: installs Rust for this account only (.cargo and .rustup folders), without Visual Studio.
# powershell -ExecutionPolicy Bypass -File tools\windows\prepare.ps1
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$bin = "$env:USERPROFILE\.cargo\bin"
if (-not (Test-Path "$bin\cargo.exe")) {
  # The "gnu" Rust brings its own linker: the usual one would want Visual Studio.
  $from = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe'
  $exe = "$env:TEMP\rustup-init.exe"
  Invoke-WebRequest $from -OutFile $exe -UseBasicParsing
  $said = (Invoke-WebRequest "$from.sha256" -UseBasicParsing).Content
  if ($said -is [byte[]]) { $said = [Text.Encoding]::ASCII.GetString($said) }
  if ((Get-FileHash $exe -Algorithm SHA256).Hash -ne ($said -split '\s')[0]) { throw 'rustup-init.exe is not the one Rust announces' }
  & $exe -y -q --default-host x86_64-pc-windows-gnu --profile minimal --target x86_64-pc-windows-msvc
  if ($LASTEXITCODE) { throw "rustup: code $LASTEXITCODE" }
  Remove-Item $exe
}
$env:PATH = "$bin;$env:PATH"
rustup target add x86_64-pc-windows-msvc
cargo --version
Push-Location "$PSScriptRoot\..\.."
cargo fetch --locked
Pop-Location
'Ready. Next: tools\windows\build.ps1'
