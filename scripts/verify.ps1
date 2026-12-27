#Requires -Version 5.1

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$distDirectory = Join-Path $projectRoot 'dist'
$cargo = (Get-Command -Name cargo -CommandType Application).Source
$rustc = (Get-Command -Name rustc -CommandType Application).Source

function Invoke-Cargo {
    param([string[]] $CargoArguments)

    & $cargo @CargoArguments
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $($CargoArguments -join ' ') exited with code $LASTEXITCODE."
    }
}

function Assert-X64Executable {
    param([string] $Path)

    $reader = [System.IO.BinaryReader]::new([System.IO.File]::OpenRead($Path))
    try {
        if ($reader.ReadUInt16() -ne 0x5A4D) {
            throw "Missing DOS signature in $Path."
        }
        $reader.BaseStream.Position = 0x3C
        $peOffset = $reader.ReadUInt32()
        $reader.BaseStream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x00004550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw "Expected an x64 Windows executable at $Path."
        }
    }
    finally {
        $reader.Dispose()
    }
    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($Path))
    if ($text.IndexOf('VCRUNTIME140', [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "$Path needs the Visual C++ runtime, which a fresh Windows does not have."
    }
}

# The name, version, license and source of everything inside a program.
function Get-Part {
    param([string] $Manifest)

    $tree = Invoke-Cargo @('tree', '--locked', '--prefix', 'none', '--edges', 'normal',
        '--format', '{p}  {l}  {r}', '--manifest-path', $Manifest)
    # Folders of this computer and marks for repeated lines are left out.
    $tree | Where-Object { $_ } | ForEach-Object {
        $_ -replace ' \(\*\)$', '' -replace '^(\S+) v(\S+)( \([^)]*\))*', '$1 $2' `
            -replace '^(\S+ \S+)    ', '$1  license file in its source  '
    }
}

Push-Location -LiteralPath $projectRoot
try {
    $rustVersion = & $rustc -vV
    if ($LASTEXITCODE -ne 0 -or -not ($rustVersion -match '^host: x86_64-pc-windows-(gnu|msvc)$')) {
        throw 'Verification requires the native x64 Windows Rust toolchain (GNU or MSVC).'
    }
    Invoke-Cargo @('fmt', '--all', '--', '--check')
    Invoke-Cargo @('clippy', '--release', '--locked', '--all-targets', '--', '-D', 'warnings')
    Invoke-Cargo @('test', '--release', '--locked')
    Invoke-Cargo @('build', '--release', '--locked', '--bins')

    $hostTriple = ($rustVersion -match '^host: ')[0].Substring(6)
    $metadataJson = Invoke-Cargo @('metadata', '--format-version', '1', '--filter-platform', $hostTriple, '--locked')
    $metadata = ConvertFrom-Json -InputObject ($metadataJson -join "`n")
    # Build each standalone executable from the same revision as its library.
    # The companion repositories own their manifests, lockfiles and resources.
    $parts = @(Get-Part (Join-Path $projectRoot 'Cargo.toml'))
    foreach ($binary in @('filewiz', 'keywiz')) {
        $packages = @($metadata.packages | Where-Object { $_.name -eq $binary })
        if ($packages.Count -ne 1) {throw "Expected exactly one $binary dependency."}
        Invoke-Cargo @('build', '--locked', '--release', '--bin', $binary,
            '--manifest-path', $packages[0].manifest_path, '--target-dir', $metadata.target_directory)
        $parts += Get-Part $packages[0].manifest_path
    }
    $releaseDirectory = Join-Path $metadata.target_directory 'release'
    $shellBinary = Get-Item -LiteralPath (Join-Path $releaseDirectory 'shellwiz.exe')
    $fileBinary = Get-Item -LiteralPath (Join-Path $releaseDirectory 'filewiz.exe')
    $keysBinary = Get-Item -LiteralPath (Join-Path $releaseDirectory 'keywiz.exe')
    $setupBinary = Get-Item -LiteralPath (Join-Path $releaseDirectory 'setup.exe')
    Assert-X64Executable $keysBinary.FullName
    Assert-X64Executable $setupBinary.FullName
    Assert-X64Executable $shellBinary.FullName
    Assert-X64Executable $fileBinary.FullName

    $stagedShell = Join-Path $distDirectory 'ShellWiz.exe'
    $stagedFiles = Join-Path $distDirectory 'FileWiz.exe'
    New-Item -ItemType Directory -Path $distDirectory -Force | Out-Null
    Copy-Item -LiteralPath $shellBinary.FullName -Destination $stagedShell -Force
    Copy-Item -LiteralPath $fileBinary.FullName -Destination $stagedFiles -Force
    $stagedKeys = Join-Path $distDirectory 'KeyWiz.exe'
    $stagedSetup = Join-Path $distDirectory 'ShellWizSetup.exe'
    Copy-Item -LiteralPath $keysBinary.FullName -Destination $stagedKeys -Force
    Copy-Item -LiteralPath $setupBinary.FullName -Destination $stagedSetup -Force
    Copy-Item -LiteralPath (Join-Path $projectRoot 'README.md') -Destination $distDirectory -Force
    Copy-Item -LiteralPath (Join-Path $projectRoot 'notices') -Destination $distDirectory -Recurse -Force
    $partList = Join-Path $distDirectory 'notices/dependency-versions.txt'
    [System.IO.File]::WriteAllLines($partList, [string[]] @($parts | Sort-Object -Unique))
    foreach ($test in @(@($stagedSetup, '--verify-setup'), @($stagedKeys, '--self-check'))) {
        $check = Start-Process -FilePath $test[0] -ArgumentList $test[1] -WorkingDirectory $projectRoot -WindowStyle Hidden -Wait -PassThru
        if ($check.ExitCode -ne 0) {throw "$($test[1]) failed ($($check.ExitCode))."}
        Write-Host "$(Split-Path -Leaf $test[0]) $($test[1]) passed."
    }

    foreach ($mode in @('--verify-keywiz', '--verify-attach', '--verify-desktop', '--verify-session')) {
        # Both modes resolve their fixture data from src under the project root.
        $process = Start-Process -FilePath $stagedShell -ArgumentList $mode -WorkingDirectory $projectRoot `
            -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0) {
            throw "ShellWiz.exe $mode exited with code $($process.ExitCode)."
        }
        Write-Host "ShellWiz.exe $mode passed."
    }
}
finally {
    Pop-Location
}
