param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$Version
)

$ErrorActionPreference = 'Stop'
$outputFile = (Resolve-Path -LiteralPath $Installer).Path
$outputDirectory = Split-Path -Parent $outputFile
$version = $Version

# latest.yml in electron-builder's format, so the in-app updater can find,
# size-check and SHA-512-verify this installer.
$sha512 = [System.Security.Cryptography.SHA512]::Create()
$stream = [System.IO.File]::OpenRead($outputFile)
try { $sha512Base64 = [Convert]::ToBase64String($sha512.ComputeHash($stream)) } finally { $stream.Dispose(); $sha512.Dispose() }
$installerName = Split-Path -Leaf $outputFile
$installerSize = (Get-Item -LiteralPath $outputFile).Length
$releaseDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'")
$latestYml = @"
version: $version
files:
  - url: $installerName
    sha512: $sha512Base64
    size: $installerSize
path: $installerName
sha512: $sha512Base64
releaseDate: '$releaseDate'
"@
[System.IO.File]::WriteAllText((Join-Path $outputDirectory 'latest.yml'), $latestYml.Replace("`r`n", "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))
Write-Host "Wrote $(Join-Path $outputDirectory 'latest.yml')"
