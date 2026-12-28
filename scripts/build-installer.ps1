param(
    [switch]$SkipBuild
)

# Builds V<version>\SiR-System-Suite-Setup-<version>.exe and latest.yml.
# Attach both files to the GitHub release; the in-app updater reads latest.yml.

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

if (-not $SkipBuild) {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build.ps1')
    if ($LASTEXITCODE -ne 0) {
        throw "Build failed with exit code $LASTEXITCODE."
    }
}

$manifest = Get-Content (Join-Path $repoRoot 'crates\suite\Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Could not read the suite version from crates\suite\Cargo.toml.'
}
$version = $Matches[1]
$numeric = ($version -split '[-+]')[0]
$parts = @($numeric.Split('.') | ForEach-Object { [int]$_ })
while ($parts.Count -lt 4) { $parts += 0 }
$viVersion = ($parts[0..3] -join '.')

$makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'tauri\NSIS-3.13\makensis.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'),
        (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
    )
    $makensis = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}
if (-not $makensis) {
    throw 'makensis.exe was not found. Install NSIS 3.'
}

$sourceDirectory = Join-Path $repoRoot 'target\release'
foreach ($required in @('sir-system-suite.exe', 'sensor-host\SiR.SensorHost.exe', 'sensor-host\PawnIO_setup.exe', 'network-engine\PulseNetworkEngine.exe', 'network-engine\WinDivert64.sys', 'framecap\sir_framecap64.dll', 'framecap\sir_framecap32.dll', 'framecap\sir-framecap-inject32.exe')) {
    if (-not (Test-Path -LiteralPath (Join-Path $sourceDirectory $required))) {
        throw "Missing build output: $required"
    }
}

$outputDirectory = Join-Path $repoRoot "V$version"
New-Item -ItemType Directory -Force -Path $outputDirectory | Out-Null
$outputFile = Join-Path $outputDirectory "SiR-System-Suite-Setup-$version.exe"

& $makensis /V2 /INPUTCHARSET UTF8 `
    "/DVERSION=$version" `
    "/DVIVERSION=$viVersion" `
    "/DSRCDIR=$sourceDirectory" `
    "/DROOTDIR=$repoRoot" `
    "/DOUTFILE=$outputFile" `
    (Join-Path $repoRoot 'installer\sir-system-suite.nsi')
if ($LASTEXITCODE -ne 0) {
    throw "makensis failed with exit code $LASTEXITCODE."
}

$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $outputFile).Hash
Write-Host "Built $outputFile"
Write-Host "SHA-256 $hash"

& (Join-Path $PSScriptRoot 'write-latest-yml.ps1') -Installer $outputFile -Version $version
