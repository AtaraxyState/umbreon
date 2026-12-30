# Installe, met à jour et retire vraiment Umbreon, des deux façons, et regarde ce qui est là à chaque étape.
# Pour les machines de GitHub seulement : ailleurs, il remplacerait l'installation de quelqu'un.
param([string]$Image)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Seulement sur les machines de GitHub : cet essai installe et retire vraiment Umbreon.' }
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$version = (Get-Content "$root\Cargo.toml" | Select-String '^version = "(.+)"').Matches[0].Groups[1].Value
# Comme un dossier de téléchargements, avec un fichier qui n'est pas à nous.
$down = "$env:RUNNER_TEMP\telechargements"
New-Item $down -ItemType Directory -Force | Out-Null
$setup = "$down\umbreon-setup (1).exe"
Copy-Item "$root\dist\windows\umbreon-setup.exe" $setup
'x = 1' | Set-Content "$down\autre.toml"
$listed = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Umbreon'

function Invoke-Setup([string]$Program, [string]$Arguments) {
  $log = "$env:LOCALAPPDATA\Umbreon\setup.log"
  if (Test-Path $log) { Remove-Item $log }
  $p = Start-Process $Program $Arguments -PassThru
  if (-not $p.WaitForExit(90000)) { $p.Kill(); throw "$Arguments : pas fini après 90 s" }
  if ($p.ExitCode) { throw "$Arguments : code $($p.ExitCode). $(if (Test-Path $log) { Get-Content $log -Raw -Encoding UTF8 })" }
  "ok  $Arguments"
}
function Assert-That([string]$What, [bool]$True) { if (-not $True) { throw "faux : $What" }; "ok  $What" }
function Wait-Gone([string]$Path) { for ($i = 0; $i -lt 60 -and (Test-Path $Path); $i++) { Start-Sleep -Milliseconds 500 }; -not (Test-Path $Path) }

# La fenêtre de choix, en image : personne d'autre ne la regarde avant une version.
$p = Start-Process $setup -PassThru
for ($i = 0; $i -lt 40 -and -not $p.MainWindowHandle; $i++) { Start-Sleep -Milliseconds 250; $p.Refresh() }
Assert-That 'la fenêtre de choix s''ouvre' ([bool]$p.MainWindowHandle)
if ($Image) {
  Start-Sleep 1
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object Drawing.Bitmap $s.Width, $s.Height
  $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size)
  $b.Save($Image)
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$w = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
$links = $w.FindAll('Descendants', (New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty, 'CommandLink_100')))
Assert-That 'elle a ses deux grands boutons' ($links.Count -eq 1)
$p.Kill(); $p.WaitForExit()

foreach ($way in 'user', 'admin') {
  $dir = if ($way -eq 'user') { "$env:LOCALAPPDATA\Programs\Umbreon" } else { "$env:ProgramFiles\Umbreon" }
  $hive = if ($way -eq 'user') { 'HKCU:' } else { 'HKLM:' }
  $menu = if ($way -eq 'user') { $env:APPDATA } else { $env:ProgramData }
  Invoke-Setup $setup "--install $way quiet"
  Assert-That "$dir : programme" ((Get-FileHash "$dir\umbreon.exe").Hash -eq (Get-FileHash $setup).Hash)
  Assert-That 'licences' ((Get-Item "$dir\LICENCES.txt").Length -gt 30000)
  Assert-That 'liste des applications' ((Get-ItemProperty "$hive\$listed").DisplayVersion -eq $version)
  Assert-That 'menu Démarrer' (Test-Path "$menu\Microsoft\Windows\Start Menu\Programs\Umbreon.lnk")
  Assert-That 'réglages de départ' ((Test-Path "$env:APPDATA\umbreon\config.toml") -and (Test-Path "$env:APPDATA\umbreon\windows.toml"))
  Assert-That 'le fichier d''à côté n''a pas été pris' (-not (Test-Path "$env:APPDATA\umbreon\autre.toml"))
  if ($way -eq 'user') {
    Assert-That 'démarre avec la session' ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').Umbreon -eq "`"$dir\umbreon.exe`"")
    Assert-That 'sans droits administrateur' ([bool](Select-String "$env:APPDATA\umbreon\windows.toml" -Pattern '^admin = false'))
  } else {
    Assert-That 'démarre avec la session' ([bool](Get-ScheduledTask Umbreon))
  }
  # Mettre à jour pendant qu'une fenêtre de l'explorateur tourne encore.
  Add-Content "$env:APPDATA\umbreon\config.toml" '# à moi'
  $open = Start-Process "$dir\umbreon.exe" "--explorer $env:SystemDrive\" -PassThru
  Start-Sleep 2
  Assert-That 'une fenêtre de l''explorateur est ouverte' (-not $open.HasExited)
  Invoke-Setup $setup "--install $way quiet"
  Assert-That 'l''ancien programme est mis de côté' (@(Get-ChildItem $dir -Filter 'umbreon-ancien*.exe').Count -eq 1)
  Assert-That 'les réglages restent' ([bool](Select-String "$env:APPDATA\umbreon\config.toml" -Pattern 'à moi' -Encoding UTF8))
  $open.Kill(); $open.WaitForExit()
  Invoke-Setup "$dir\umbreon.exe" '--remove quiet'
  Assert-That 'dossier retiré' (Wait-Gone $dir)
  Assert-That 'plus dans la liste' (-not (Test-Path "$hive\$listed"))
  Assert-That 'plus dans le menu' (-not (Test-Path "$menu\Microsoft\Windows\Start Menu\Programs\Umbreon.lnk"))
  Assert-That 'plus de tâche' (-not (Get-ScheduledTask Umbreon -ErrorAction SilentlyContinue))
  Assert-That 'les réglages restent après la désinstallation' (Test-Path "$env:APPDATA\umbreon\config.toml")
}
