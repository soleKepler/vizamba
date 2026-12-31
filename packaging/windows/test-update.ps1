# Installs the last SoundEra, then Vizamba over it the way SoundEra's updater does, and checks what is left.
# For a throw-away Windows machine only (GitHub's): it installs programs and writes to the user's data folder.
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
$p = Start-Process $first -ArgumentList $quiet -PassThru; $null = $p.Handle; Finish $p
$dir = (Entry).InstallLocation
Check 'SoundEra is installed' ([bool]$dir -and (Test-Path (Join-Path $dir 'SoundEra.exe')))
if ($fails) { exit 1 }
Start-Sleep 10
New-Item -ItemType Directory -Force "$env:APPDATA\soundera" | Out-Null
Set-Content "$env:APPDATA\soundera\kept.txt" 'kept'

$p = Start-Process $Setup -ArgumentList $quiet -PassThru; $null = $p.Handle
Start-Sleep 1
Get-Process SoundEra -ErrorAction SilentlyContinue | Stop-Process -Force
Finish $p
Check 'Vizamba is in the same folder' (Test-Path (Join-Path $dir 'Vizamba.exe'))
Check 'SoundEra.exe is gone' (-not (Test-Path (Join-Path $dir 'SoundEra.exe')))
Check 'Windows lists one program, Vizamba' ((Entry).DisplayName -like 'Vizamba*')
Check 'the Start menu has Vizamba' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Vizamba\Vizamba.lnk")
Check 'the Start menu has no SoundEra' (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\SoundEra"))
# The installer starts Vizamba, which moves the folder before anything else.
for ($i = 0; $i -lt 30 -and -not (Test-Path "$env:APPDATA\vizamba\kept.txt"); $i++) { Start-Sleep 1 }
Check 'the data moved to the new name' ((Test-Path "$env:APPDATA\vizamba\kept.txt") -and -not (Test-Path "$env:APPDATA\soundera"))
Get-ChildItem "$env:APPDATA\vizamba" -ErrorAction SilentlyContinue | Select-Object Name, Length | Format-Table | Out-String | Write-Host
Get-Process Vizamba -ErrorAction SilentlyContinue | Stop-Process -Force
if ($fails) { exit 1 }
