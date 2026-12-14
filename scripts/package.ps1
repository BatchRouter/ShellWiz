#Requires -Version 5.1

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$distDirectory = Join-Path $projectRoot 'dist'

& (Join-Path $PSScriptRoot 'verify.ps1')

$archiveName = 'ShellWiz-windows-x64.zip'
$archivePath = Join-Path $distDirectory $archiveName
$archiveInputs = @(
    (Join-Path $distDirectory 'ShellWiz.exe')
    (Join-Path $distDirectory 'FileWiz.exe')
    (Join-Path $distDirectory 'KeyWiz.exe')
    (Join-Path $distDirectory 'ShellWizSetup.exe')
    (Join-Path $projectRoot 'README.md')
    (Join-Path $projectRoot 'LICENSE')
    (Join-Path $projectRoot 'NOTICE')
    (Join-Path $projectRoot 'notices')
)
Compress-Archive -LiteralPath $archiveInputs -DestinationPath $archivePath -Force

$hash = Get-FileHash -LiteralPath $archivePath -Algorithm SHA256
$checksumPath = Join-Path $distDirectory ($archiveName + '.sha256')
Set-Content -LiteralPath $checksumPath -Value "$($hash.Hash.ToLowerInvariant()) *$archiveName" -Encoding ASCII

Write-Host "Packaged $archivePath"
Write-Host "Wrote $checksumPath"
