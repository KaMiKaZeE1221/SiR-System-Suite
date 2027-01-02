param(
    # Folder holding WinDivert 2.2.2's include\windivert.h and x64\WinDivert.lib.
    [string]$WinDivert = (Join-Path $PSScriptRoot '..\..\SiR_Task_Manager\vendor\WinDivert'),
    # MSVC build tools (any edition with VC\Auxiliary\Build\vcvars64.bat).
    [string]$BuildTools = (Join-Path $PSScriptRoot '..\..\SiR_Task_Manager\.toolchain\vs-buildtools'),
    # Builds and runs the engine's tests instead. They use a stand-in for the driver,
    # so they need no administrator rights and touch no real traffic.
    [switch]$Test
)

# Builds PulseNetworkEngine.exe into native\network-engine\build\x64\Release.

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$engine = Join-Path $repoRoot 'native\network-engine'
$release = Join-Path $engine 'build\x64\Release'
$work = Join-Path $repoRoot 'target\network-engine'
New-Item -ItemType Directory -Force -Path $work | Out-Null

$vcvars = Join-Path $BuildTools 'VC\Auxiliary\Build\vcvars64.bat'
foreach ($path in @($vcvars, (Join-Path $WinDivert 'include\windivert.h'), (Join-Path $WinDivert 'x64\WinDivert.lib'))) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Missing $path" }
}

if ($Test) {
    $source = Join-Path $engine 'tests\engine_tests.cpp'
    $output = Join-Path $work 'engine-tests.exe'
} else {
    $source = Join-Path $engine 'PulseNetworkEngine.cpp'
    $output = Join-Path $work 'PulseNetworkEngine.exe'
}
$script = @"
@echo off
call "$vcvars" >nul || exit /b 1
cl /nologo /std:c++17 /O2 /GL /MT /EHsc /W4 /guard:cf /utf-8 /I"$WinDivert\include" /I"$engine" /Fo"$work\\" /Fe"$output" "$source" /link /LTCG /guard:cf /DYNAMICBASE /HIGHENTROPYVA /NXCOMPAT "$WinDivert\x64\WinDivert.lib" ws2_32.lib iphlpapi.lib advapi32.lib winmm.lib
exit /b %ERRORLEVEL%
"@
$batch = Join-Path $work 'build.cmd'
Set-Content -LiteralPath $batch -Value $script -Encoding ASCII
& cmd.exe /c $batch
if ($LASTEXITCODE -ne 0) { throw "The engine build failed with exit code $LASTEXITCODE." }

if ($Test) {
    Copy-Item -LiteralPath (Join-Path $release 'WinDivert.dll') -Destination $work -Force
    $runs = foreach ($group in 1..7) {
        $log = Join-Path $work "engine-tests-$group.log"
        $process = Start-Process -FilePath $output -ArgumentList $group -WorkingDirectory $work -NoNewWindow -PassThru -RedirectStandardOutput $log
        $null = $process.Handle # keeps the exit code readable
        [pscustomobject]@{ Process = $process; Log = $log }
    }
    $failed = 0
    foreach ($run in $runs) {
        $run.Process.WaitForExit()
        Get-Content -LiteralPath $run.Log
        if ($run.Process.ExitCode -ne 0) { $failed++ }
    }
    if ($failed) { throw "$failed engine test group(s) failed." }
} else {
    Copy-Item -LiteralPath $output -Destination $release -Force
    Write-Host "Built $(Join-Path $release 'PulseNetworkEngine.exe')"
}
