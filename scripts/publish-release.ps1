param(
    [switch]$SkipBuild,
    # Publish an installer that is already in V<version>\ instead of building one.
    [string]$Version,
    [string]$Repository = 'KaMiKaZeE1221/SiR-System-Suite'
)

# Builds the installer and latest.yml, then publishes a GitHub release with the
# GitHub CLI (gh). The in-app updater reads latest.yml from the newest release,
# so every release must include both files.
# Release notes come from this version's section in CHANGELOG.md.

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

if (-not $Version) {
    $build = Join-Path $PSScriptRoot 'build-installer.ps1'
    if ($SkipBuild) { & $build -SkipBuild } else { & $build }
    $manifest = Get-Content (Join-Path $repoRoot 'crates\suite\Cargo.toml') -Raw
    if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'Could not read the version.' }
    $Version = $Matches[1]
}

$installer = Join-Path $repoRoot "V$Version\SiR-System-Suite-Setup-$Version.exe"
$latest = Join-Path $repoRoot "V$Version\latest.yml"
if (-not (Test-Path -LiteralPath $installer)) { throw "Missing $installer" }
if (-not (Test-Path -LiteralPath $latest)) {
    & (Join-Path $PSScriptRoot 'write-latest-yml.ps1') -Installer $installer -Version $Version
}

# Notes: the CHANGELOG section for this version, up to the next "## " heading.
$changelog = [System.IO.File]::ReadAllText((Join-Path $repoRoot 'CHANGELOG.md'), [System.Text.Encoding]::UTF8)
$pattern = "(?ms)^## \[?$([regex]::Escape($Version))\]?[^\n]*\n(.*?)(?=^## |\z)"
$notes = if ($changelog -match $pattern) { $Matches[1].Trim() } else { "SiR System Suite $Version" }
$notesFile = Join-Path ([System.IO.Path]::GetTempPath()) "sir-system-suite-notes-$Version.md"
[System.IO.File]::WriteAllText($notesFile, $notes, (New-Object System.Text.UTF8Encoding $false))

$tag = "V${Version}_Release"
& gh release create $tag $installer $latest --repo $Repository --title "SiR System Suite $Version" --notes-file $notesFile --verify-tag --latest
if ($LASTEXITCODE -ne 0) { throw "gh release create failed with exit code $LASTEXITCODE." }
Remove-Item -LiteralPath $notesFile -ErrorAction SilentlyContinue
Write-Host "Published $tag to https://github.com/$Repository/releases/tag/$tag"
