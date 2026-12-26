# Opens settings pages one after another and keeps a picture of each, on a Windows
# machine of GitHub. It moves the mouse and minimizes all windows, so it is not
# for a computer that somebody is using.
param(
    [Parameter(Mandatory)][string] $Program,
    # A page, and after a colon how often to scroll down for one more picture.
    [Parameter(Mandatory)][string[]] $Pages,
    [string] $Folder = 'screens',
    # Our own look: light, or contrast for high contrast. Without one it is dark.
    [ValidateSet('', 'light', 'contrast')][string] $Look = ''
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Wiz -Name Mouse -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, int extra);
'@

function Save-Screen([string] $Name) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [System.Drawing.Bitmap]::new($size.Width, $size.Height)
    $paint = [System.Drawing.Graphics]::FromImage($picture)
    $paint.CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save((Join-Path $Folder "$Name.png"))
    $paint.Dispose()
    $picture.Dispose()
}

New-Item -ItemType Directory -Force $Folder | Out-Null
$Folder = (Resolve-Path $Folder).Path
$settings = Join-Path $env:LOCALAPPDATA 'ShellWiz'
$prefix = ''
if ($Look) {
    $prefix = "$Look-"
    New-Item -ItemType Directory -Force $settings | Out-Null
    Set-Content -Path (Join-Path $settings 'look.txt') -Value $Look
    if ($Look -eq 'light') {
        Set-Content -Path (Join-Path $settings 'desktop.json') -Value '{"appearance":{"brightness":"Light"}}'
    }
}
# The console of the machine would lie over the window.
(New-Object -ComObject Shell.Application).MinimizeAll()
$failed = @()
foreach ($entry in $Pages) {
    $page, $scrolls = $entry.Split(':')
    $process = Start-Process $Program -ArgumentList '--settings', $page -PassThru
    Start-Sleep -Seconds 15
    Save-Screen "$prefix$page"
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    [void][Wiz.Mouse]::SetCursorPos($size.Width * 3 / 5, $size.Height / 2)
    for ($step = 1; $step -le [int]$scrolls; $step++) {
        [Wiz.Mouse]::mouse_event(0x0800, 0, 0, -600, 0)
        Start-Sleep -Seconds 2
        Save-Screen "$prefix$page-$step"
    }
    if ($process.HasExited) { $failed += $page } else { Stop-Process -Id $process.Id -Force }
    Start-Sleep -Seconds 1
}
$log = Join-Path ([IO.Path]::GetTempPath()) 'ShellWiz-prototype.log'
if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 40 }
# The next run starts dark again.
if ($Look) { Remove-Item (Join-Path $settings 'look.txt'), (Join-Path $settings 'desktop.json') -ErrorAction SilentlyContinue }
if ($failed) { throw "These pages ended the program: $($failed -join ', ')" }
