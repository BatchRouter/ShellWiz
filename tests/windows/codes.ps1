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
# Not SendKeys: right after its keys, what another program types can get lost,
# also the text of a code. After keys pressed like this it does not.
Add-Type -Namespace Wiz -Name Keys -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern short VkKeyScanW(char letter);
'@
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
# in each is written to a file of that name. It is a program of its own, because
# codes are off in PowerShell, as in all terminals.
$app = Join-Path $Folder 'codes-app.exe'
$source = Join-Path $Folder 'codes-app.cs'
Set-Content -Path $source -Encoding utf8 -Value @'
using System;
using System.IO;
using System.Windows.Forms;
static class CodesApp {
    static TextBox Field(Form form, string folder, string name, int top) {
        var field = new TextBox { Name = name, Left = 10, Top = top, Width = 420 };
        field.TextChanged += (_, e) => File.WriteAllText(Path.Combine(folder, name + ".txt"), field.Text);
        form.Controls.Add(field);
        return field;
    }
    [STAThread] static void Main(string[] args) {
        var form = new Form { Text = "Codes app", Width = 460, Height = 320, TopMost = true, StartPosition = FormStartPosition.CenterScreen };
        var plain = Field(form, args[0], "plain", 10);
        Field(form, args[0], "secret", 50).UseSystemPasswordChar = true;
        var lines = Field(form, args[0], "lines", 90);
        lines.Multiline = true;
        lines.AcceptsReturn = true;
        lines.Height = 150;
        form.Shown += (_, e) => { form.Activate(); plain.Focus(); };
        Application.Run(form);
    }
}
'@
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
& $compiler /nologo /target:winexe "/out:$app" /reference:System.Windows.Forms.dll $source
if ($LASTEXITCODE) { throw 'The small app could not be built.' }

function Send-Press([byte[]] $Keys) {
    # 1 is for the keys that a keyboard has twice, such as the arrows. 2 lets go.
    $flags = @{}
    foreach ($key in $Keys) { $flags[$key] = if ($key -ge 0x23 -and $key -le 0x27) { 1 } else { 0 } }
    foreach ($key in $Keys) { [Wiz.Keys]::keybd_event($key, 0, $flags[$key], [UIntPtr]::Zero) }
    [array]::Reverse($Keys)
    foreach ($key in $Keys) { [Wiz.Keys]::keybd_event($key, 0, $flags[$key] -bor 2, [UIntPtr]::Zero) }
}
function Send-Text([string] $Text) {
    foreach ($letter in $Text.ToCharArray()) {
        $found = [Wiz.Keys]::VkKeyScanW($letter)
        if ($found -lt 0 -or $found -gt 0xFF) { throw "'$letter' needs more than one key here." }
        Send-Press $found
        Start-Sleep -Milliseconds 40
    }
    Start-Sleep -Milliseconds 1500
}
$tab, $back, $left, $right = 0x09, 0x08, 0x25, 0x27
function Send-Key([byte[]] $Keys) {
    Send-Press $Keys
    Start-Sleep -Milliseconds 400
}
function Clear-Field {
    $shift, $control, $end, $start = 0x10, 0x11, 0x23, 0x24
    Send-Key $control, $start
    Send-Key $control, $shift, $end
    Send-Key $back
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
$window = Start-Process $app -PassThru -ArgumentList "`"$Folder`""
Start-Sleep -Seconds 8
(New-Object -ComObject WScript.Shell).AppActivate('Codes app') | Out-Null
Start-Sleep -Seconds 1
try {
    Send-Text 'to ;mail'
    Test-Field plain 'to someone@example.org' 'a code becomes its text'
    Clear-Field
    Send-Text ';mai'; Send-Key $left; Send-Key $right; Send-Text 'l'
    Test-Field plain ';mail' 'not after the arrows'
    Clear-Field
    Send-Text ';mail'
    Test-Field plain 'someone@example.org' 'and once more'
    Send-Key $tab; Send-Text ';mail'
    Test-Field secret ';mail' 'not in a password field'
    Send-Key $tab; Send-Text ';hi'; Send-Text 'you'
    Test-Field lines "Hello you,`r`nBest regards" 'two lines and the cursor'
    Save-Screen 'codes'
    Clear-Field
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
