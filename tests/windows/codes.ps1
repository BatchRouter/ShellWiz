# Types short codes into a small app on a Windows machine of GitHub, and reads
# back what the app got. It uses the keyboard and changes the settings of
# ShellWiz, so it is not for a computer that somebody is using.
param(
    [Parameter(Mandatory)][string] $Program,
    [string] $Folder = 'screens'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This types into whatever is open. It is only for a machine of GitHub.' }

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
New-Item -ItemType Directory -Force $Folder | Out-Null
$Folder = (Resolve-Path $Folder).Path
$settings = Join-Path $env:LOCALAPPDATA 'ShellWiz'
New-Item -ItemType Directory -Force $settings | Out-Null
Set-Content -Path (Join-Path $settings 'welcomed') -Value ''
Set-Content -Path (Join-Path $settings 'short-codes.json') -Encoding utf8NoBOM -Value @'
{"codes": [
  {"code": ";mail", "text": "someone@example.org"},
  {"code": ";hi", "text": "Hello {cursor},\nBest regards"},
  {"code": ";clip", "text": "[{clipboard}]"}
]}
'@

# A window with a field, a password field and a field of several lines. What is
# in each is written to a file of that name.
$app = Join-Path $Folder 'codes-app.ps1'
Set-Content -Path $app -Encoding utf8 -Value @'
param([string] $Folder)
Add-Type -AssemblyName System.Windows.Forms
$form = [Windows.Forms.Form]@{ Text = 'Codes app'; Width = 460; Height = 320; TopMost = $true; StartPosition = 'CenterScreen' }
$plain = [Windows.Forms.TextBox]@{ Name = 'plain'; Left = 10; Top = 10; Width = 420 }
$secret = [Windows.Forms.TextBox]@{ Name = 'secret'; Left = 10; Top = 50; Width = 420; UseSystemPasswordChar = $true }
$lines = [Windows.Forms.TextBox]@{ Name = 'lines'; Left = 10; Top = 90; Width = 420; Height = 150; Multiline = $true; AcceptsReturn = $true }
foreach ($field in $plain, $secret, $lines) {
    $field.add_TextChanged({ [IO.File]::WriteAllText((Join-Path $Folder ($this.Name + '.txt')), $this.Text) })
    $form.Controls.Add($field)
}
$form.add_Shown({ $form.Activate(); $plain.Focus() })
[Windows.Forms.Application]::Run($form)
'@

function Send-Text([string] $Text) {
    foreach ($letter in $Text.ToCharArray()) {
        [System.Windows.Forms.SendKeys]::SendWait($letter)
        Start-Sleep -Milliseconds 40
    }
    Start-Sleep -Milliseconds 1500
}
function Send-Key([string] $Key) {
    [System.Windows.Forms.SendKeys]::SendWait($Key)
    Start-Sleep -Milliseconds 400
}
$script:failed = 0
function Test-Field([string] $Name, [string] $Wanted, [string] $What) {
    $file = Join-Path $Folder "$Name.txt"
    $got = if (Test-Path $file) { [IO.File]::ReadAllText($file) } else { '' }
    if ($got -ceq $Wanted) { "OK: $What" } else { "NOT OK: ${What}: got '$got'"; $script:failed++ }
}
function Save-Screen([string] $Name) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [System.Drawing.Bitmap]::new($size.Width, $size.Height)
    $paint = [System.Drawing.Graphics]::FromImage($picture)
    $paint.CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save((Join-Path $Folder "$Name.png"))
    $paint.Dispose()
    $picture.Dispose()
}

(New-Object -ComObject Shell.Application).MinimizeAll()
$shell = Start-Process $Program -PassThru
Start-Sleep -Seconds 20
$window = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $app, $Folder
Start-Sleep -Seconds 8
(New-Object -ComObject WScript.Shell).AppActivate('Codes app') | Out-Null
Start-Sleep -Seconds 1
try {
    Send-Text 'to ;mail'
    Test-Field plain 'to someone@example.org' 'a code becomes its text'
    Send-Key '^a'; Send-Key '{BACKSPACE}'
    Send-Text ';mai'; Send-Key '{LEFT}'; Send-Key '{RIGHT}'; Send-Text 'l'
    Test-Field plain ';mail' 'not after the arrows'
    Send-Key '{TAB}'; Send-Text ';mail'
    Test-Field secret ';mail' 'not in a password field'
    Send-Key '{TAB}'; Send-Text ';hi'; Send-Text 'you'
    Test-Field lines "Hello you,`r`nBest regards" 'two lines and the cursor'
    Save-Screen 'codes'
    Send-Key '^a'; Send-Key '{BACKSPACE}'
    Set-Clipboard -Value 'copied words'
    Send-Text ';clip'
    Test-Field lines '[copied words]' 'the clipboard'
} finally {
    $window, $shell | Where-Object { -not $_.HasExited } | Stop-Process -Force
    Remove-Item (Join-Path $settings 'short-codes.json') -ErrorAction SilentlyContinue
}
$log = Join-Path ([IO.Path]::GetTempPath()) 'ShellWiz-prototype.log'
if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 20 }
if ($script:failed) { throw "$script:failed of the checks of short codes failed." }
