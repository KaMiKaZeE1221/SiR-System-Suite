param(
    [switch]$Debug
)

# Builds SiR System Suite and copies its runtime folders beside the executable,
# exactly as the installer lays them out:
#   sensor-host\     SiR.SensorHost (LibreHardwareMonitor, PresentMon, PawnIO setup, watchdog)
#   network-engine\  PulseNetworkEngine + the official signed WinDivert 2.2.2 driver

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$sensorSource = Join-Path $repoRoot 'sensor-host\bin'
$engineSource = Join-Path $repoRoot 'native\network-engine\build\x64\Release'
$engineFiles = @('PulseNetworkEngine.exe', 'WinDivert.dll', 'WinDivert64.sys', 'WinDivert-LICENSE.txt')
# SHA-256 of the official signed WinDivert 2.2.2 x64 driver; the app checks the same hash.
$winDivertSha256 = '8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2'

foreach ($file in @('SiR.SensorHost.exe', 'PawnIO_setup.exe', 'SiR.Watchdog.exe')) {
    if (-not (Test-Path -LiteralPath (Join-Path $sensorSource $file))) {
        throw "Missing sensor host file: sensor-host\bin\$file"
    }
}
foreach ($file in $engineFiles) {
    if (-not (Test-Path -LiteralPath (Join-Path $engineSource $file))) {
        throw "Missing network engine file: native\network-engine\build\x64\Release\$file"
    }
}
$driverHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $engineSource 'WinDivert64.sys')).Hash
if ($driverHash -ne $winDivertSha256) {
    throw "WinDivert64.sys is not the official signed WinDivert 2.2.2 driver (SHA-256 $driverHash)."
}

$cargoArguments = @('build', '--manifest-path', (Join-Path $repoRoot 'Cargo.toml'), '-p', 'sir-system-suite')
if (-not $Debug) {
    $cargoArguments += '--release'
}
& cargo @cargoArguments
if ($LASTEXITCODE -ne 0) {
    throw "Cargo build failed with exit code $LASTEXITCODE."
}

$profile = if ($Debug) { 'debug' } else { 'release' }
$outputDirectory = Join-Path $repoRoot "target\$profile"

# SiR's frame limiter: the DLL loaded into games (64 and 32-bit) and the 32-bit
# injector, in framecap\ beside the suite.
$frameCapArguments = @('build', '--manifest-path', (Join-Path $repoRoot 'Cargo.toml'), '-p', 'framecap-hook', '-p', 'framecap')
if (-not $Debug) {
    $frameCapArguments += '--release'
}
& cargo @frameCapArguments
if ($LASTEXITCODE -ne 0) {
    throw "Frame limiter build (64-bit) failed with exit code $LASTEXITCODE."
}
& cargo @frameCapArguments --target i686-pc-windows-msvc
if ($LASTEXITCODE -ne 0) {
    throw "Frame limiter build (32-bit) failed with exit code $LASTEXITCODE."
}
$frameCapOutput = Join-Path $outputDirectory 'framecap'
New-Item -ItemType Directory -Force -Path $frameCapOutput | Out-Null
Copy-Item -LiteralPath (Join-Path $outputDirectory 'sir_framecap.dll') -Destination (Join-Path $frameCapOutput 'sir_framecap64.dll') -Force
$output32 = Join-Path $repoRoot "target\i686-pc-windows-msvc\$profile"
Copy-Item -LiteralPath (Join-Path $output32 'sir_framecap.dll') -Destination (Join-Path $frameCapOutput 'sir_framecap32.dll') -Force
Copy-Item -LiteralPath (Join-Path $output32 'sir-framecap-inject.exe') -Destination (Join-Path $frameCapOutput 'sir-framecap-inject32.exe') -Force

$sensorOutput = Join-Path $outputDirectory 'sensor-host'
if (Test-Path -LiteralPath $sensorOutput) {
    Remove-Item -LiteralPath $sensorOutput -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $sensorOutput | Out-Null
Copy-Item -Path (Join-Path $sensorSource '*') -Destination $sensorOutput -Recurse -Force

$engineOutput = Join-Path $outputDirectory 'network-engine'
New-Item -ItemType Directory -Force -Path $engineOutput | Out-Null
foreach ($file in $engineFiles) {
    Copy-Item -LiteralPath (Join-Path $engineSource $file) -Destination $engineOutput -Force
}

Write-Host "Built $(Join-Path $outputDirectory 'sir-system-suite.exe')"
Write-Host "Copied sensor-host, network-engine and framecap beside it"
