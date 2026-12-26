param(
    [string]$AppExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo-app.exe'),
    [string]$CliExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo.exe'),
    [string]$BerlivoHome = (Join-Path $env:TEMP 'berlivo-qa\trayqa-home'),
    [string]$OutDir = (Join-Path $env:TEMP 'berlivo-qa')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class TrayQa {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int idx);
  public struct RECT { public int Left, Top, Right, Bottom; }
  public static IntPtr FindChildByClass(IntPtr parent, string wanted) { IntPtr found = IntPtr.Zero; EnumChildWindows(parent, (h, l) => { var c = new StringBuilder(128); GetClassNameW(h, c, 128); if (c.ToString() == wanted) { found = h; return false; } return true; }, IntPtr.Zero); return found; }
  public static void RightClick(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(0x0008, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80); mouse_event(0x0010, 0, 0, 0, UIntPtr.Zero); }
  public static void LeftClick(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80); mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); }
  public static void Escape() { keybd_event(0x1B, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); keybd_event(0x1B, 0, 2, UIntPtr.Zero); }
  public static string RectOf(IntPtr h, out int x, out int y, out int w, out int ht) {
    RECT r; GetWindowRect(h, out r); x = r.Left; y = r.Top; w = r.Right - r.Left; ht = r.Bottom - r.Top; return r.Left + "," + r.Top + " " + w + "x" + ht;
  }
}
"@
[TrayQa]::SetProcessDPIAware() | Out-Null
$root = [System.Windows.Automation.AutomationElement]::RootElement
$script:failures = 0
function Check([bool]$Cond, [string]$Label) {
    if ($Cond) { Write-Host "ok    $Label" -ForegroundColor Green } else { Write-Host "FAIL  $Label" -ForegroundColor Red; $script:failures++ }
}
function Get-TrayButton {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) { try { if ($el.Current.ClassName -eq 'SystemTray.NormalButton' -and $el.Current.Name -match 'Berlivo') { return $el } } catch {} }
    return $null
}
function Open-Overflow {
    if (Get-TrayButton) { return $true }
    $tray = [TrayQa]::FindWindowW('Shell_TrayWnd', $null)
    $bridge = [TrayQa]::FindChildByClass($tray, 'Windows.UI.Composition.DesktopWindowContentBridge')
    $bEl = [System.Windows.Automation.AutomationElement]::FromHandle($bridge)
    $chev = $bEl.FindFirst([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, 'Show Hidden Icons')))
    if (-not $chev) { return $false }
    $chev.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1000
    return [bool](Get-TrayButton)
}
function Save-Crop([int]$X, [int]$Y, [int]$W, [int]$H, [string]$Path) {
    $bmp = New-Object System.Drawing.Bitmap $W, $H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()
}
function Get-AppRect {
    $h = [TrayQa]::FindWindowW([NullString]::Value, 'Berlivo')
    $x = 0; $y = 0; $w = 0; $ht = 0
    [TrayQa]::RectOf($h, [ref]$x, [ref]$y, [ref]$w, [ref]$ht) | Out-Null
    return [pscustomobject]@{ x = $x; y = $y; w = $w; h = $ht; hwnd = $h }
}
function Api([string]$Method, [string]$Path, $Body = $null) {
    $api = Get-Content -Raw (Join-Path $BerlivoHome 'local\local-api.json') | ConvertFrom-Json
    $headers = @{ Authorization = "Bearer $($api.token)" }
    $uri = "http://127.0.0.1:$($api.port)$Path"
    if ($Method -eq 'GET') { return Invoke-RestMethod -Method Get -Uri $uri -Headers $headers }
    return Invoke-RestMethod -Method Post -Uri $uri -Headers $headers -ContentType 'application/json' -Body ($Body | ConvertTo-Json)
}
function Open-TrayMenu {
    if (-not (Open-Overflow)) { throw 'tray overflow icon not found' }
    $btn = Get-TrayButton
    $r = $btn.Current.BoundingRectangle
    $cx = [int]($r.X + $r.Width / 2); $cy = [int]($r.Y + $r.Height / 2)
    [TrayQa]::RightClick($cx, $cy)
    Start-Sleep -Milliseconds 800
    $m = [TrayQa]::FindWindowW('#32768', $null)
    if ($m -eq [IntPtr]::Zero) { throw 'tray popup menu did not open' }
    $mx = 0; $my = 0; $mw = 0; $mh = 0
    [TrayQa]::RectOf($m, [ref]$mx, [ref]$my, [ref]$mw, [ref]$mh) | Out-Null
    return [pscustomobject]@{ hwnd = $m; x = $mx; y = $my; w = $mw; h = $mh; btn = $btn }
}
function Click-MenuItem($Menu, [int]$RelY) {
    $px = $Menu.x + [int]($Menu.w / 2)
    $py = $Menu.y + $RelY
    [TrayQa]::LeftClick($px, $py)
    Start-Sleep -Milliseconds 900
}
function Wait-Exit($Proc, [int]$TimeoutSeconds = 8) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not $Proc.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 150 }
    $Proc.Refresh()
    return $Proc.HasExited
}

if (Test-Path $BerlivoHome) { Remove-Item -Recurse -Force $BerlivoHome }
New-Item -ItemType Directory -Force -Path $BerlivoHome | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Get-Process berlivo-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -like '*\target\release\berlivo-app.exe' -or $_.Path -like '*\target\debug\berlivo-app.exe') } | Stop-Process -Force
Start-Sleep -Milliseconds 500
$env:BERLIVO_HOME = $BerlivoHome
$env:BERLIVO_SKIP_ONBOARDING = '1'
$proc = Start-Process -FilePath $AppExe -PassThru
$deadline = (Get-Date).AddSeconds(20)
while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 300
    if ((Test-Path (Join-Path $BerlivoHome 'local\local-api.json')) -and [TrayQa]::FindWindowW($null, 'Berlivo') -ne [IntPtr]::Zero) { break }
}
Start-Sleep -Seconds 1
$orig = Get-AppRect
Write-Host "app pid=$($proc.Id) rect=$($orig.x),$($orig.y) $($orig.w)x$($orig.h)"
# The tray icon may take a moment to register with Explorer.
$btn = $null
for ($i = 0; $i -lt 12 -and -not $btn; $i++) { Open-Overflow | Out-Null; $btn = Get-TrayButton; if (-not $btn) { Start-Sleep -Milliseconds 500 } }
Check ([bool]$btn) 'tray icon appears in the notification area'
$label = $btn.Current.Name
Check ($label -match 'cloud voice-to-text') "idle tray tooltip: '$label'"
$br = $btn.Current.BoundingRectangle
Save-Crop ([int]$br.X) ([int]$br.Y) ([int]$br.Width) ([int]$br.Height) (Join-Path $OutDir 'tray-icon-idle.png')

# Idle popup menu.
$menu = Open-TrayMenu
Write-Host "menu window rect: $($menu.x),$($menu.y) $($menu.w)x$($menu.h)"
Save-Crop ($menu.x - 10) ($menu.y - 10) ($menu.w + 30) ($menu.h + 30) (Join-Path $OutDir 'tray-menu-idle.png')
Click-MenuItem $menu 62
$status = Api GET '/status'
$log = Get-Content -Raw (Join-Path $BerlivoHome 'local\logs\berlivo.ndjson')
Check ($status.state -eq 'recording') "tray menu 'Start dictation' clicked -> engine state '$($status.state)'"
Check ($log -match '"event":"tray","message":"started dictation"') 'log records tray started dictation'
Start-Sleep -Milliseconds 500

# Recording tooltip + icon in the overflow flyout.
[TrayQa]::Escape() | Out-Null
Start-Sleep -Milliseconds 400
$btn = $null
for ($i = 0; $i -lt 6 -and -not $btn; $i++) { Open-Overflow | Out-Null; $btn = Get-TrayButton; if (-not $btn) { Start-Sleep -Milliseconds 400 } }
Check ([bool]$btn -and $btn.Current.Name -match 'recording dictation') "recording tray tooltip: '$($btn.Current.Name)'"
$br = $btn.Current.BoundingRectangle
Save-Crop ([int]$br.X) ([int]$br.Y) ([int]$br.Width) ([int]$br.Height) (Join-Path $OutDir 'tray-icon-recording.png')
# Hover to capture what the shell displays as the live tooltip.
[TrayQa]::SetCursorPos([int]($br.X + $br.Width / 2), [int]($br.Y + $br.Height / 2)) | Out-Null
Start-Sleep -Milliseconds 1500
Save-Crop ([int]($br.X - 140)) ([int]($br.Y - 120)) ([int]($br.Width + 280)) ([int]($br.Height + 160)) (Join-Path $OutDir 'tray-hover-recording.png')
Start-Sleep -Milliseconds 300

# Recording popup menu: dynamic 'Stop dictation' label.
$menu = Open-TrayMenu
Save-Crop ($menu.x - 10) ($menu.y - 10) ($menu.w + 30) ($menu.h + 30) (Join-Path $OutDir 'tray-menu-recording.png')
Click-MenuItem $menu 62
$log = Get-Content -Raw (Join-Path $BerlivoHome 'local\logs\berlivo.ndjson')
Check ($log -match '"event":"tray","message":"stopped dictation"') 'tray menu second item stopped dictation (log)'
Start-Sleep -Milliseconds 1200

# Left click on the tray icon restores a parked window.
[TrayQa]::Escape() | Out-Null
Start-Sleep -Milliseconds 300
Api POST '/window' @{ action = 'hide' } | Out-Null
Start-Sleep -Milliseconds 900
$parked = Get-AppRect
Check ($parked.x -lt -10000) "window parked before tray left-click (rect $($parked.x),$($parked.y))"
$btn = $null
for ($i = 0; $i -lt 6 -and -not $btn; $i++) { Open-Overflow | Out-Null; $btn = Get-TrayButton; if (-not $btn) { Start-Sleep -Milliseconds 400 } }
$br = $btn.Current.BoundingRectangle
[TrayQa]::LeftClick([int]($br.X + $br.Width / 2), [int]($br.Y + $br.Height / 2))
Start-Sleep -Milliseconds 1300
$restored = Get-AppRect
Check ($restored.x -eq $orig.x -and $restored.y -eq $orig.y -and $restored.w -eq $orig.w -and $restored.h -eq $orig.h) "left-click tray icon restored window rect $($restored.x),$($restored.y) $($restored.w)x$($restored.h)"
$ex = [TrayQa]::GetWindowLong($restored.hwnd, -20) -band 0xffffffff
Check (($ex -band 0x00040000) -ne 0) "restored window has WS_EX_APPWINDOW (exstyle 0x$($ex.ToString('x')))"

# Quit through the tray menu.
$menu = Open-TrayMenu
Click-MenuItem $menu 144
Check (Wait-Exit $proc) 'tray menu Quit Berlivo exited the process'
Check (-not (Test-Path (Join-Path $BerlivoHome 'local\local-api.json'))) 'local-api.json removed on quit'
Get-Content (Join-Path $BerlivoHome 'local\logs\berlivo.ndjson') -Tail 6

if ($script:failures -gt 0) { Write-Host "TRAY QA FAILED ($script:failures)" -ForegroundColor Red; exit 1 }
Write-Host 'TRAY QA PASSED' -ForegroundColor Green
exit 0
