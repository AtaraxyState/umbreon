# À lancer une fois : installe Rust pour ce compte seulement (dossiers .cargo et .rustup), sans Visual Studio.
# powershell -ExecutionPolicy Bypass -File tools\windows\preparer.ps1
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$bin = "$env:USERPROFILE\.cargo\bin"
if (-not (Test-Path "$bin\cargo.exe")) {
  # La version « gnu » de Rust apporte son propre éditeur de liens : la version habituelle demanderait Visual Studio.
  $from = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe'
  $exe = "$env:TEMP\rustup-init.exe"
  Invoke-WebRequest $from -OutFile $exe -UseBasicParsing
  $said = (Invoke-WebRequest "$from.sha256" -UseBasicParsing).Content
  if ($said -is [byte[]]) { $said = [Text.Encoding]::ASCII.GetString($said) }
  if ((Get-FileHash $exe -Algorithm SHA256).Hash -ne ($said -split '\s')[0]) { throw "rustup-init.exe n'est pas celui que Rust annonce" }
  & $exe -y -q --default-host x86_64-pc-windows-gnu --profile minimal --target x86_64-pc-windows-msvc
  if ($LASTEXITCODE) { throw "rustup : code $LASTEXITCODE" }
  Remove-Item $exe
}
$env:PATH = "$bin;$env:PATH"
rustup target add x86_64-pc-windows-msvc
cargo --version
Push-Location "$PSScriptRoot\..\.."
cargo fetch --locked
Pop-Location
'Prêt. Ensuite : tools\windows\construire.ps1'
