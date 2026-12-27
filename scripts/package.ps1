#Requires -Version 5.1

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$distDirectory = Join-Path $projectRoot 'dist'

& (Join-Path $PSScriptRoot 'verify.ps1')

$archiveName = 'ShellWiz-windows-x64.zip'
$archivePath = Join-Path $distDirectory $archiveName
# The public installer pins this ZIP's checksum. Ship offline directions
# instead of embedding a stale (or self-referential) checksum in the ZIP.
$readme = Get-Content -LiteralPath (Join-Path $projectRoot 'README.md') -Raw -Encoding UTF8
$quickStart = $readme.IndexOf('## Quick start', [StringComparison]::Ordinal)
if ($quickStart -lt 0) { throw 'The portable guide needs the Quick start section.' }
$portableGuide = @'
<p align="center"><img src="notices/shellwiz.svg" width="96" height="96" alt=""></p>
<h1 align="center">ShellWiz</h1>
<p align="center">Windows 11 x64 portable preview</p>

Extract the whole ZIP. Exit any running copy of ShellWiz from its taskbar chevron.
Open ShellWiz.exe for a portable session or ShellWizSetup.exe to install for your account.
Keep the companion apps, guide and notices together.

'@
$guidePath = Join-Path $distDirectory 'README.md'
Set-Content -LiteralPath $guidePath -Value ($portableGuide + "`r`n" + $readme.Substring($quickStart)) -Encoding UTF8
$archiveInputs = @(
    (Join-Path $distDirectory 'ShellWiz.exe')
    (Join-Path $distDirectory 'FileWiz.exe')
    (Join-Path $distDirectory 'KeyWiz.exe')
    (Join-Path $distDirectory 'ShellWizSetup.exe')
    $guidePath
    (Join-Path $projectRoot 'LICENSE')
    (Join-Path $projectRoot 'NOTICE')
    (Join-Path $distDirectory 'notices')
)
Compress-Archive -LiteralPath $archiveInputs -DestinationPath $archivePath -Force

$hash = Get-FileHash -LiteralPath $archivePath -Algorithm SHA256
$checksumPath = Join-Path $distDirectory ($archiveName + '.sha256')
Set-Content -LiteralPath $checksumPath -Value "$($hash.Hash.ToLowerInvariant()) *$archiveName" -Encoding ASCII

Write-Host "Packaged $archivePath"
Write-Host "Wrote $checksumPath"
