# Really installs, updates and removes Umbreon, both ways, and looks at what is there after each step.
# Only for GitHub's machines: anywhere else it would replace somebody's installation.
param([string]$Image)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only on GitHub''s machines: this really installs and removes Umbreon.' }
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$version = (Get-Content "$root\Cargo.toml" | Select-String '^version = "(.+)"').Matches[0].Groups[1].Value
# Like a folder of downloads, with a file that is not ours.
$down = "$env:RUNNER_TEMP\downloads"
New-Item $down -ItemType Directory -Force | Out-Null
$setup = "$down\umbreon-setup (1).exe"
Copy-Item "$root\dist\windows\umbreon-setup.exe" $setup
'x = 1' | Set-Content "$down\other.toml"
$listed = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Umbreon'

function Invoke-Setup([string]$Program, [string]$Arguments) {
  $log = "$env:LOCALAPPDATA\Umbreon\setup.log"
  if (Test-Path $log) { Remove-Item $log }
  $p = Start-Process $Program $Arguments -PassThru
  # Without this, the exit code is lost.
  $null = $p.Handle
  if (-not $p.WaitForExit(90000)) { $p.Kill(); throw "${Arguments}: not done after 90 s" }
  if ($p.ExitCode -ne 0) { throw "${Arguments}: code $($p.ExitCode). $(if (Test-Path $log) { Get-Content $log -Raw -Encoding UTF8 })" }
  "ok  $Arguments"
}
function Assert-That([string]$What, [bool]$Holds) { if (-not $Holds) { throw "not true: $What" }; "ok  $What" }
function Wait-Gone([string]$Path) { for ($i = 0; $i -lt 60 -and (Test-Path $Path); $i++) { Start-Sleep -Milliseconds 500 }; -not (Test-Path $Path) }

# The window that asks, as a picture: nobody else looks at it before a release.
$p = Start-Process $setup -PassThru
for ($i = 0; $i -lt 40 -and -not $p.MainWindowHandle; $i++) { Start-Sleep -Milliseconds 250; $p.Refresh() }
Assert-That 'the window that asks opens' ([bool]$p.MainWindowHandle)
Start-Sleep 1
if ($Image) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object Drawing.Bitmap $s.Width, $s.Height
  $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size)
  $b.Save($Image)
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$w = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
$seen = @($w.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { "$($_.Current.AutomationId) $($_.Current.Name)" })
$seen
Assert-That 'it has its two large buttons' (@($seen -match '^CommandLink_10[01] ').Count -eq 2)
$p.Kill(); $p.WaitForExit()

foreach ($way in 'user', 'admin') {
  "== $way"
  $dir = if ($way -eq 'user') { "$env:LOCALAPPDATA\Programs\Umbreon" } else { "$env:ProgramFiles\Umbreon" }
  $hive = if ($way -eq 'user') { 'HKCU:' } else { 'HKLM:' }
  $menu = "$(if ($way -eq 'user') { $env:APPDATA } else { $env:ProgramData })\Microsoft\Windows\Start Menu\Programs\Umbreon.lnk"
  Invoke-Setup $setup "--install $way quiet"
  Assert-That "the program is in $dir" ((Get-FileHash "$dir\umbreon.exe").Hash -eq (Get-FileHash $setup).Hash)
  Assert-That 'licences and guide' ((Get-Item "$dir\LICENCES.txt").Length -gt 30000 -and (Test-Path "$dir\GUIDE.txt"))
  Assert-That 'in the list of apps' ((Get-ItemProperty "$hive\$listed").DisplayVersion -eq $version)
  Assert-That 'in the Start menu' (Test-Path $menu)
  Assert-That 'first settings' ((Test-Path "$env:APPDATA\umbreon\config.toml") -and (Test-Path "$env:APPDATA\umbreon\windows.toml"))
  Assert-That 'the file next to it was not taken' (-not (Test-Path "$env:APPDATA\umbreon\other.toml"))
  if ($way -eq 'user') {
    Assert-That 'starts with the session' ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').Umbreon -eq "`"$dir\umbreon.exe`"")
    Assert-That 'without administrator rights' ([bool](Select-String "$env:APPDATA\umbreon\windows.toml" -Pattern '^admin = false'))
  } else {
    Assert-That 'starts with the session' ([bool](Get-ScheduledTask Umbreon))
  }
  # Updated while a window of the file explorer still runs.
  Add-Content "$env:APPDATA\umbreon\config.toml" '# mine'
  $open = Start-Process "$dir\umbreon.exe" "--explorer $env:SystemDrive\" -PassThru
  Start-Sleep 2
  Assert-That 'a window of the file explorer is open' (-not $open.HasExited)
  Invoke-Setup $setup "--install $way quiet"
  Assert-That 'the program in use was put aside' (@(Get-ChildItem $dir -Filter 'umbreon-old*.exe').Count -eq 1)
  Assert-That 'the settings stay' ([bool](Select-String "$env:APPDATA\umbreon\config.toml" -Pattern '^# mine'))
  $open.Kill(); $open.WaitForExit()
  Invoke-Setup "$dir\umbreon.exe" '--remove quiet'
  Assert-That 'the folder is gone' (Wait-Gone $dir)
  Assert-That 'gone from the list of apps' (-not (Test-Path "$hive\$listed"))
  Assert-That 'gone from the Start menu' (-not (Test-Path $menu))
  Assert-That 'starts no more' (-not (Get-ScheduledTask Umbreon -ErrorAction SilentlyContinue) -and -not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').Umbreon)
  Assert-That 'the settings outlive it' (Test-Path "$env:APPDATA\umbreon\config.toml")
}
