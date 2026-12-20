# Exercise the installer only on a disposable Windows CI runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:OPEN360_DISPOSABLE -ne '1') { throw 'Requires a disposable CI runner.' }
$setup = (Get-Item 'dist\*-Setup.exe').FullName
$app = "$env:LOCALAPPDATA\Programs\Open360 Link"
$data = "$env:APPDATA\Open360 Link"
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Open360 Link.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Open360 Link.lnk'
$registration = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VeriumLabs.Open360Link_is1'
if ((Test-Path $app) -or (Test-Path $data)) { throw 'Expected a clean runner.' }

function Invoke-Setup($program, $options) {
    $process = Start-Process -FilePath $program -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART $options" -Wait -PassThru
    if ($process.ExitCode) { throw "$program exited with $($process.ExitCode)" }
}

$hash = (Get-FileHash 'dist\Open360 Link.exe').Hash
Expand-Archive -Path 'dist\*-Portable.zip' -DestinationPath "$env:RUNNER_TEMP\portable"
if ((Get-FileHash "$env:RUNNER_TEMP\portable\Open360 Link.exe").Hash -ne $hash) { throw 'ZIP content mismatch.' }
Invoke-Setup $setup
foreach ($dir in @($app, "$env:RUNNER_TEMP\portable")) {
    if ((Get-FileHash "$dir\WinSparkle.dll").Hash -ne (Get-FileHash 'dist\WinSparkle.dll').Hash) { throw 'Updater DLL mismatch.' }
}
if ((Get-FileHash "$app\Open360 Link.exe").Hash -ne $hash) { throw 'Installer content mismatch.' }
if (!(Test-Path $menu) -or !(Test-Path $registration) -or (Test-Path $desktop)) { throw 'Unexpected installation defaults.' }

New-Item -ItemType Directory -Path "$data\thumbnails" | Out-Null
$files = 'preferences.json', 'scenes.json', 'thumbnails\sample.png'
foreach ($file in $files) { Set-Content "$data\$file" 'preserve' }
Invoke-Setup $setup '/TASKS=desktopicon'
if (!(Test-Path $desktop)) { throw 'Missing optional desktop shortcut.' }
Invoke-Setup "$app\unins000.exe"
foreach ($path in @("$app\Open360 Link.exe", $menu, $desktop, $registration)) {
    if (Test-Path $path) { throw "Uninstall left $path behind." }
}
foreach ($file in $files) {
    if ((Get-Content "$data\$file") -ne 'preserve') { throw "Changed $file." }
}
