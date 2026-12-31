# Installs the last SoundEra, then Vizamba over it the way SoundEra's updater does, and checks what is left.
# For a throw-away Windows machine only (GitHub's): it installs programs and writes to the user's data folder.
# Twice: once SoundEra quits while the installer starts, as it does when it updates itself, once it stays open.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$old = 'https://github.com/soleKepler/vizamba/releases/download/v0.44.0n.64/SoundEra-0.44.0n.64-Setup.exe'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CLOSEAPPLICATIONS'
$fails = @()
function Check([string]$what, [bool]$ok) { Write-Host ("{0} {1}" -f ($(if ($ok) { 'ok  ' } else { 'FAIL' })), $what); if (-not $ok) { $script:fails += $what } }
# Not -Wait: the installers start the program, and that would be waited for too.
function Finish($p) { if (-not $p.WaitForExit(180000)) { throw 'the installer did not finish' }; if ($p.ExitCode -ne 0) { throw "the installer ended with $($p.ExitCode)" } }
function Entry { Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6C0E4A55-2B3D-4B7A-9D2F-5A8E1C7B9F10}_is1' -ErrorAction SilentlyContinue }

$first = Join-Path $env:TEMP 'SoundEra-Setup.exe'
Invoke-WebRequest $old -OutFile $first
$log = Join-Path $env:TEMP 'vizamba-setup.log'
foreach ($quits in $true, $false) {
  $p = Start-Process $first -ArgumentList $quiet -PassThru; $null = $p.Handle; Finish $p
  $dir = (Entry).InstallLocation
  Write-Host "SoundEra quits by itself: $quits"
  Check 'SoundEra is installed' ([bool]$dir -and (Test-Path (Join-Path $dir 'SoundEra.exe')))
  if ($fails) { exit 1 }
  Start-Sleep 10
  Check 'SoundEra is running' ([bool](Get-Process SoundEra -ErrorAction SilentlyContinue))
  New-Item -ItemType Directory -Force "$env:APPDATA\soundera" | Out-Null
  Set-Content "$env:APPDATA\soundera\kept.txt" 'kept'

  $p = Start-Process $Setup -ArgumentList ($quiet + "/LOG=$log") -PassThru; $null = $p.Handle
  if ($quits) { Start-Sleep 1; Get-Process SoundEra -ErrorAction SilentlyContinue | Stop-Process -Force }
  try { Finish $p } catch { Get-Content $log -Tail 60 | Out-Host; throw }
  Check 'Vizamba is in the same folder' (Test-Path (Join-Path $dir 'Vizamba.exe'))
  Check 'SoundEra.exe is gone' (-not (Test-Path (Join-Path $dir 'SoundEra.exe')))
  Check 'Windows lists one program, Vizamba' ((Entry).DisplayName -like 'Vizamba*')
  Check 'the Start menu has Vizamba' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Vizamba\Vizamba.lnk")
  Check 'the Start menu has no SoundEra' (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\SoundEra"))
  # The installer starts Vizamba, which moves the folder before anything else.
  for ($i = 0; $i -lt 30 -and -not (Test-Path "$env:APPDATA\vizamba\kept.txt"); $i++) { Start-Sleep 1 }
  Check 'the data moved to the new name' ((Test-Path "$env:APPDATA\vizamba\kept.txt") -and -not (Test-Path "$env:APPDATA\soundera"))
  Start-Sleep 10
  Check 'Vizamba started and keeps running' ([bool](Get-Process Vizamba -ErrorAction SilentlyContinue))
  Get-ChildItem "$env:APPDATA\vizamba" -ErrorAction SilentlyContinue | Select-Object Name, Length | Format-Table | Out-String | Write-Host
  Get-Process Vizamba -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep 2
  $p = Start-Process (Entry).UninstallString.Trim('"') -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru; $null = $p.Handle; Finish $p
  # It finishes in a copy of itself after this one has ended.
  Start-Sleep 5
  Check 'Vizamba uninstalls' (-not (Test-Path (Join-Path $dir 'Vizamba.exe')) -and -not (Entry))
  Remove-Item -Recurse -Force "$env:APPDATA\vizamba" -ErrorAction SilentlyContinue
}
if ($fails) { exit 1 }
