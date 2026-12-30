# Met dans dist\ ce qu'une version publie : l'installateur, l'archive sans installation et leurs empreintes.
# Rien de personnel n'y entre : tout vient du dépôt. À lancer après la compilation (construire.ps1 ou GitHub).
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$exe = "$root\target\x86_64-pc-windows-msvc\release\umbreon.exe"
$dist = "$root\dist\windows"
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
$folder = "$dist\umbreon"
New-Item $folder -ItemType Directory -Force | Out-Null
# L'installateur est le programme lui-même : il se reconnaît à son nom.
Copy-Item $exe "$dist\umbreon-setup.exe"
Copy-Item $exe, "$root\README.md", "$root\THIRD-PARTY.md" $folder
Copy-Item "$root\licences" $folder -Recurse
if (Test-Path "$root\LICENSE") { Copy-Item "$root\LICENSE" $folder }
Compress-Archive $folder "$dist\umbreon-portable.zip"
Remove-Item $folder -Recurse -Force
$sums = Get-ChildItem $dist -File | Sort-Object Name | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($sums -join "`n") + "`n")
Get-ChildItem $dist | Format-Table Name, Length -AutoSize
