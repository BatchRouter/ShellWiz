# Tests and builds ShellWiz and leaves the checked ZIP in dist. BuildWiz runs this.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent)

rustup component add rustfmt clippy

# The build machines have no graphics card, so the probes draw with this OpenGL driver. It stays out of the ZIP.
$driver = Join-Path $env:RUNNER_TEMP 'mesa.7z'
curl.exe -fsSL --retry 3 --max-time 300 -o $driver 'https://github.com/mmozeiko/build-mesa/releases/download/26.3.2/mesa-llvmpipe-x64-26.3.2.7z'
if ((Get-FileHash $driver -Algorithm SHA256).Hash -ne '904093888e5ddd8a07388929341a75499f45ff6c5c2927fe2ad071a6ad004de8') {
    throw 'The download of the OpenGL driver is damaged.'
}
7z e $driver opengl32.dll -odist -y
if (!(Test-Path dist/opengl32.dll)) { throw 'The OpenGL driver is missing.' }

try {
    ./scripts/package.ps1
} catch {
    # What the probes wrote, without paths and ids.
    $log = Join-Path ([IO.Path]::GetTempPath()) 'ShellWiz-prototype.log'
    if (Test-Path -LiteralPath $log) {
        Get-Content -LiteralPath $log -Tail 30 | ForEach-Object {
            Write-Host "Probe | $($_ -replace '(?i)[a-z]:\\.*', '[path]' -replace '[a-fA-F0-9]{24,}', '[id]')"
        }
    }
    throw
}

python -B packaging/windows/check_zip.py dist/ShellWiz-windows-x64.zip
# Everything else in dist is inside the ZIP already, or only for the probes.
Get-ChildItem dist -Exclude ShellWiz-windows-x64.zip | Remove-Item -Recurse
