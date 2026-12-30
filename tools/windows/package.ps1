# Puts in dist\windows what a release publishes: the installer, the archive that installs nothing, and their checksums.
# Nothing personal goes in: all of it comes from the repository. Run it after the build (build.ps1, or GitHub).
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$exe = "$root\target\x86_64-pc-windows-msvc\release\umbreon.exe"
$dist = "$root\dist\windows"
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
$folder = "$dist\umbreon"
New-Item $folder -ItemType Directory -Force | Out-Null
# The installer is the program itself: it knows by its name.
Copy-Item $exe "$dist\umbreon-setup.exe"
Copy-Item $exe, "$root\tools\GUIDE.txt", "$root\THIRD-PARTY.md" $folder
Copy-Item "$root\licences" $folder -Recurse
if (Test-Path "$root\LICENSE") { Copy-Item "$root\LICENSE" $folder }
Compress-Archive $folder "$dist\umbreon-portable.zip"
Remove-Item $folder -Recurse -Force
$sums = Get-ChildItem $dist -File | Sort-Object Name | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($sums -join "`n") + "`n")
Get-ChildItem $dist | Format-Table Name, Length -AutoSize
