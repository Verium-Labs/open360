# Build the unsigned x64 installer and standalone ZIP from the same executable.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $compiler = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    if (!$compiler) {
        $compiler = (Get-Item "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" -ErrorAction SilentlyContinue).FullName
    }
    if (!$compiler) { throw 'Install Inno Setup 6.3 or later and put ISCC.exe on PATH.' }

    $metadata = cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not read Cargo metadata.' }
    $version = ($metadata.packages | Where-Object name -eq 'open360').version
    $numericVersion = $version -replace "-alpha\.", "."
    $target = 'x86_64-pc-windows-msvc'
    cargo build --locked --release --target $target
    if ($LASTEXITCODE) { throw 'Windows release build failed.' }

    $dist = (New-Item -ItemType Directory -Force -Path dist).FullName
    $binary = Join-Path $dist 'Open360 Link.exe'
    Copy-Item (Join-Path $metadata.target_directory "$target\release\open360.exe") $binary
    $files = @($binary)
    $defines = @()
    if ($env:OPEN360_SDK) {
        $defines += "/DUpdaterDir=$dist"
        Copy-Item "$env:OPEN360_SDK/x64/Release/WinSparkle.dll" $dist
        Get-Content "$env:OPEN360_SDK/COPYING", "$env:OPEN360_SDK/COPYING.expat" | Set-Content "$dist/WinSparkle-LICENSE.txt"
        $files += "$dist/WinSparkle.dll", "$dist/WinSparkle-LICENSE.txt"
    }
    & $compiler @defines "/DAppVersion=$version" "/DNumericVersion=$numericVersion" "/DBinary=$binary" "/O$dist" "$PSScriptRoot\installer.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup compilation failed.' }
    Compress-Archive -LiteralPath $files -Force -DestinationPath "$dist\Open360-Link-$version-Windows-x64-Portable.zip"
} finally {
    Pop-Location
}
