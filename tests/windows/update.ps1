# Installs ShellWiz on a Windows machine of GitHub, updates it, goes back from
# a version that does not work, and removes it. It replaces the installed ShellWiz, so it
# is not for a computer that somebody is using.
param([Parameter(Mandatory)][string] $Programs)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This replaces the installed ShellWiz. It is only for a machine of GitHub.' }

$Programs = (Resolve-Path $Programs).Path
$root = Join-Path $env:LOCALAPPDATA 'Programs\ShellWiz'
$updates = Join-Path $env:LOCALAPPDATA 'ShellWiz\update'
$record = Join-Path $updates 'record.json'
$small = Join-Path $env:SystemRoot 'System32\where.exe'
$script:failed = 0
function Test-That([bool] $Right, [string] $What) {
    if ($Right) { "OK: $What" } else { "NOT OK: $What"; $script:failed++ }
}
# The folder that fetching a version leaves behind.
function New-Version([string] $Version, [string] $Shell) {
    $files = Join-Path $updates $Version
    New-Item -ItemType Directory -Force (Join-Path $files 'notices') | Out-Null
    Copy-Item $Shell (Join-Path $files 'ShellWiz.exe')
    foreach ($name in 'FileWiz.exe', 'KeyWiz.exe') { Copy-Item $small (Join-Path $files $name) }
    Copy-Item (Join-Path $Programs 'setup.exe') (Join-Path $files 'ShellWizSetup.exe')
    foreach ($name in 'README.md', 'notices\LICENSE.txt') { Set-Content (Join-Path $files $name) $Version }
    Set-Content $record "{`"version`":`"$Version`",`"state`":`"Waiting`"}"
}
function Get-State { (Get-Content -Raw $record | ConvertFrom-Json).state }
function Get-Installed { (Get-Content -Raw (Join-Path $root 'README.md')).Trim() }
function Wait-State([string] $State, [int] $Seconds) {
    for ($i = 0; $i -lt $Seconds; $i++) {
        if ((Get-State) -eq $State) { break }
        Start-Sleep -Seconds 1
    }
    "It took $i seconds until $(Get-State)."
    # Setup cleans up after that.
    for ($i = 0; $i -lt 30 -and (Get-Process ShellWizSetup -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Seconds 1 }
}
function Stop-All {
    Get-Process ShellWizSetup, ShellWiz -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
}
function Start-Installed { Start-Process (Join-Path $root 'ShellWiz.exe') }
Add-Type -Namespace Win -Name Bar -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string kind, string title);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
public static bool Shown() { return IsWindowVisible(FindWindow("Shell_TrayWnd", null)); }
'@
function Save-Setup {
    Add-Type -AssemblyName System.Drawing, System.Windows.Forms
    $window = Start-Process (Join-Path $root 'ShellWizSetup.exe') -PassThru
    Start-Sleep -Seconds 8
    $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($area.Width, $area.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
    New-Item -ItemType Directory -Force screens | Out-Null
    $picture.Save((Join-Path (Resolve-Path screens) 'setup.png'))
    if (-not $window.HasExited) { Stop-Process -Id $window.Id -Force }
}
function Test-Clean { -not (Test-Path (Join-Path $root '.shellwiz-setup')) }

New-Item -ItemType Directory -Force $root, $updates | Out-Null
Set-Content (Join-Path $env:LOCALAPPDATA 'ShellWiz\welcomed') ''
# The machine has no graphics card.
Copy-Item (Join-Path $Programs 'opengl32.dll') $root
$shell = Join-Path $Programs 'shellwiz.exe'
# A taskbar that an earlier step left would keep the new one from showing.
Stop-All
try {
    New-Version '1.0.0' $shell
    Start-Process (Join-Path $updates '1.0.0\ShellWizSetup.exe') -ArgumentList '--update'
    Wait-State 'Kept' 150
    Test-That ((Get-State) -eq 'Kept' -and (Get-Installed) -eq '1.0.0') 'the first version is installed and holds'

    Stop-All
    New-Version '1.0.1' $shell
    Start-Installed
    Wait-State 'Kept' 150
    Test-That ((Get-State) -eq 'Kept' -and (Get-Installed) -eq '1.0.1') 'a waiting version comes by itself at the start'
    Test-That (Test-Clean) 'nothing of the version before stays'

    Stop-All
    New-Version '1.0.2' $small
    Start-Installed
    Wait-State 'Broken' 60
    Start-Sleep -Seconds 5
    Test-That ((Get-State) -eq 'Broken' -and (Get-Installed) -eq '1.0.1') 'a broken version goes back by itself'
    Test-That ([bool](Get-Process ShellWiz -ErrorAction SilentlyContinue)) 'the taskbar runs again'
    Test-That (Test-Clean) 'nothing of the broken version stays'

    Stop-All
    New-Version '1.0.3' $shell
    Start-Installed
    Wait-State 'Trying' 60
    Start-Sleep -Seconds 10
    # As signing out does.
    Stop-All
    Test-That ((Get-State) -eq 'Trying' -and -not (Test-Clean)) 'signing out early leaves the way back'
    Start-Installed
    Wait-State 'Kept' 150
    Test-That ((Get-State) -eq 'Kept' -and (Get-Installed) -eq '1.0.3') 'the next start goes on'
    Test-That (Test-Clean) 'and cleans up'
    # One that waits and one that shows the taskbar, for each display.
    $count = @(Get-Process ShellWiz -ErrorAction SilentlyContinue).Count
    Test-That ($count -ge 1 -and $count -le 6) "there are $count processes"

    Save-Setup
    $apps = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ShellWiz'
    $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    Set-ItemProperty $run ShellWiz "`"$root\ShellWiz.exe`""
    $tool = Join-Path $root 'Tools\keep.txt'
    New-Item -ItemType Directory -Force (Split-Path $tool) | Out-Null
    Set-Content $tool 'tool'
    Test-That (-not [Win.Bar]::Shown()) 'the taskbar of Windows is hidden while ours runs'
    # Everything of ours was ended by force before, more than once. The bar that
    # runs now has to know that the hidden one is its own to bring back.
    # What the list of apps in Windows runs.
    $command = (Get-ItemProperty $apps).QuietUninstallString
    "Removing with $command"
    $null, $program, $rest = $command.Split('"', 3)
    Start-Process $program -ArgumentList $rest.Trim()
    for ($i = 0; $i -lt 60 -and (Test-Path $apps); $i++) { Start-Sleep -Seconds 1 }
    Start-Sleep -Seconds 3
    "It took $i seconds to remove."
    Test-That ([Win.Bar]::Shown()) 'the taskbar of Windows is back'
    Test-That (-not (Get-Process ShellWiz -ErrorAction SilentlyContinue)) 'nothing of it runs'
    Test-That (-not (Test-Path $apps) -and -not (Get-ItemProperty $run).PSObject.Properties['ShellWiz']) 'Windows no longer knows it'
    $rest = @(Get-ChildItem $root -Recurse -File | ForEach-Object Name | Sort-Object)
    Test-That (($rest -join ' ') -eq 'keep.txt opengl32.dll') "only these files stay: $($rest -join ' ')"
    Test-That (Test-Path (Join-Path $env:LOCALAPPDATA 'ShellWiz\welcomed')) 'the settings stay'

    New-Version '1.0.4' $shell
    Start-Process (Join-Path $updates '1.0.4\ShellWizSetup.exe') -ArgumentList '--update'
    Wait-State 'Kept' 150
    Stop-All
    Test-That (-not [Win.Bar]::Shown()) 'ended by force, the taskbar of Windows stays hidden'
    Start-Process (Join-Path $root 'ShellWizSetup.exe') -ArgumentList '--remove', '--quiet'
    for ($i = 0; $i -lt 60 -and (Test-Path $apps); $i++) { Start-Sleep -Seconds 1 }
    Start-Sleep -Seconds 3
    Test-That ([Win.Bar]::Shown() -and -not (Test-Path $apps)) 'and removing brings it back'
} finally {
    Stop-All
    $log = Join-Path ([IO.Path]::GetTempPath()) 'ShellWiz-prototype.log'
    if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 60 }
}
if ($script:failed) { throw "$script:failed of the checks of updates failed." }
