param(
    [string]$AppExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo-app.exe'),
    [string]$CliExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo.exe'),
    [string]$BerlivoHome = (Join-Path $env:TEMP 'berlivo-qa\winstate-home')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public class WsWin {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hWnd, int idx);
  public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[WsWin]::SetProcessDPIAware() | Out-Null

$script:failures = 0
function Check([bool]$Condition, [string]$Label) {
    if ($Condition) { Write-Host "ok    $Label" -ForegroundColor Green }
    else { Write-Host "FAIL  $Label" -ForegroundColor Red; $script:failures++ }
}
function Get-Rect([IntPtr]$Hwnd) {
    $r = New-Object WsWin+RECT
    [WsWin]::GetWindowRect($Hwnd, [ref]$r) | Out-Null
    [pscustomobject]@{ x = $r.Left; y = $r.Top; w = $r.Right - $r.Left; h = $r.Bottom - $r.Top }
}
function Read-Settings {
    $path = Join-Path $BerlivoHome 'data\settings.json'
    if (-not (Test-Path $path)) { return $null }
    return Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
}
function Write-Settings($Json) {
    $path = Join-Path $BerlivoHome 'data\settings.json'
    [IO.File]::WriteAllText($path, ($Json | ConvertTo-Json -Depth 20), (New-Object System.Text.UTF8Encoding($false)))
}
function Start-App {
    param([switch]$Hidden)
    $env:BERLIVO_HOME = $BerlivoHome
    $env:BERLIVO_SKIP_ONBOARDING = '1'
    Remove-Item Env:BERLIVO_HUD_PREVIEW -ErrorAction SilentlyContinue
    $spArgs = @{ FilePath = $AppExe; PassThru = $true }
    if ($Hidden) { $spArgs.ArgumentList = '--hidden' }
    $p = Start-Process @spArgs
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $hwnd = [WsWin]::FindWindowW([NullString]::Value, 'Berlivo')
        if ($hwnd -ne [IntPtr]::Zero -and (Test-Path (Join-Path $BerlivoHome 'local\local-api.json'))) { break }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
    $api = Get-Content -Raw (Join-Path $BerlivoHome 'local\local-api.json') | ConvertFrom-Json
    return [pscustomobject]@{ proc = $p; hwnd = $hwnd; port = $api.port; token = $api.token }
}
function Stop-App($App) {
    $env:BERLIVO_HOME = $BerlivoHome
    & $CliExe quit | Out-Null
    $deadline = (Get-Date).AddSeconds(10)
    while (-not $App.proc.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 150 }
    $App.proc.Refresh()
    return $App.proc.HasExited
}
function Api-Post($App, [string]$Path, $Body) {
    $headers = @{ Authorization = "Bearer $($App.token)" }
    return Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$($App.port)$Path" -Headers $headers -ContentType 'application/json' -Body ($Body | ConvertTo-Json)
}
function Wait-Settings([scriptblock]$Predicate, [int]$TimeoutMs = 3500) {
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    do {
        Start-Sleep -Milliseconds 200
        $s = Read-Settings
        if ($null -ne $s -and (& $Predicate $s)) { return $s }
    } while ((Get-Date) -lt $deadline)
    return (Read-Settings)
}

if (Test-Path $BerlivoHome) { Remove-Item -Recurse -Force $BerlivoHome }
New-Item -ItemType Directory -Force -Path $BerlivoHome | Out-Null
$work = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Write-Host "primary work area (physical): $($work.X),$($work.Y) $($work.Width)x$($work.Height)"

# 1. Fresh launch centers the default 1200x760 logical window at 150% DPI.
$app = Start-App
Start-Sleep -Milliseconds 900
$r = Get-Rect $app.hwnd
Write-Host "fresh default rect: $($r.x),$($r.y) $($r.w)x$($r.h)"
Check ($r.w -eq 1800 -and $r.h -eq 1140 -and $r.x -eq (($work.Width - 1800) / 2) -and $r.y -eq (($work.Height - 1140) / 2)) 'fresh launch centers 1800x1140 on the work area'
Check ($null -eq (Read-Settings).window_placement) 'no placement persisted before the window moves'

# 2. Move/resize -> debounced save of physical rect.
[WsWin]::SetWindowPos($app.hwnd, [IntPtr]::Zero, 300, 180, 1500, 950, 0x0004) | Out-Null
$s = Wait-Settings { param($s) $s.window_placement -and $s.window_placement.width -eq 1500 }
$wp = $s.window_placement
Check ($wp -and $wp.x -eq 300 -and $wp.y -eq 180 -and $wp.width -eq 1500 -and $wp.height -eq 950 -and -not $wp.maximized) "moved geometry persisted: $($wp | ConvertTo-Json -Compress)"
Check (Stop-App $app) 'quit via CLI exits cleanly after saved placement'

# 3. Relaunch restores the saved rect.
$app = Start-App
Start-Sleep -Milliseconds 1400
$r = Get-Rect $app.hwnd
Check ($r.x -eq 300 -and $r.y -eq 180 -and $r.w -eq 1500 -and $r.h -eq 950) "relaunch restored rect $($r.x),$($r.y) $($r.w)x$($r.h)"

# 4. Maximize -> persist maximized + keep normal rect.
[WsWin]::ShowWindow($app.hwnd, 3) | Out-Null
$s = Wait-Settings { param($s) $s.window_placement.maximized -eq $true }
$wp = $s.window_placement
Check ($wp.maximized -eq $true -and $wp.x -eq 300 -and $wp.y -eq 180 -and $wp.width -eq 1500 -and $wp.height -eq 950) "maximized persisted with normal rect kept: $($wp | ConvertTo-Json -Compress)"
Check (Stop-App $app) 'quit while maximized exits cleanly'

# 5. Relaunch maximized; un-maximize returns to the saved normal rect.
$app = Start-App
Start-Sleep -Milliseconds 1500
$zoomed = [WsWin]::IsZoomed($app.hwnd)
Check $zoomed 'relaunch restores maximized state'
[WsWin]::ShowWindow($app.hwnd, 9) | Out-Null
Start-Sleep -Milliseconds 1200
$r = Get-Rect $app.hwnd
Check ($r.x -eq 300 -and $r.y -eq 180 -and $r.w -eq 1500 -and $r.h -eq 950) "un-maximize returns to normal rect $($r.x),$($r.y) $($r.w)x$($r.h)"
Check (Stop-App $app) 'quit after un-maximize exits cleanly'

# 6. Minimized state must not overwrite the saved placement.
$app = Start-App
Start-Sleep -Milliseconds 1000
[WsWin]::ShowWindow($app.hwnd, 6) | Out-Null
Start-Sleep -Milliseconds 1500
$wp = (Read-Settings).window_placement
Check ($wp.x -eq 300 -and $wp.y -eq 180 -and $wp.width -eq 1500 -and $wp.height -eq 950 -and -not $wp.maximized) "minimizing does not overwrite placement: $($wp | ConvertTo-Json -Compress)"
[WsWin]::ShowWindow($app.hwnd, 9) | Out-Null
Start-Sleep -Milliseconds 800

# 7. First close-to-tray: saves placement, parks window, queues hint; show restores + logs hint.
$hide = Api-Post $app '/window' @{ action = 'hide' }
Start-Sleep -Milliseconds 1200
$r = Get-Rect $app.hwnd
$ex = [WsWin]::GetWindowLong($app.hwnd, -20) -band 0xffffffff
Check ($r.x -lt -10000 -and (($ex -band 0x00040000) -eq 0)) "hide parks window off-screen (rect $($r.x),$($r.y), exstyle 0x$($ex.ToString('x')))"
$s = Read-Settings
$wp = $s.window_placement
Check ($wp.x -eq 300 -and $wp.y -eq 180 -and $wp.width -eq 1500 -and $wp.height -eq 950 -and -not $wp.maximized) "hide persisted normal placement: $($wp | ConvertTo-Json -Compress)"
Check ($s.general.tray_hint_shown -eq $true) 'first hide sets general.tray_hint_shown'
$show = Api-Post $app '/window' @{ action = 'show' }
Start-Sleep -Milliseconds 1200
$r = Get-Rect $app.hwnd
Check ($r.x -eq 300 -and $r.y -eq 180 -and $r.w -eq 1500 -and $r.h -eq 950) "show restores rect $($r.x),$($r.y) $($r.w)x$($r.h)"
$log = Get-Content -Raw (Join-Path $BerlivoHome 'local\logs\berlivo.ndjson')
Check ($log -match 'first hide to tray; hint queued' -and $log -match 'first-run tray hint shown') 'tray hint queued on hide and shown on restore (log)'
# Second hide does not queue again.
Api-Post $app '/window' @{ action = 'hide' } | Out-Null
Start-Sleep -Milliseconds 600
Api-Post $app '/window' @{ action = 'show' } | Out-Null
Start-Sleep -Milliseconds 800
$log = Get-Content -Raw (Join-Path $BerlivoHome 'local\logs\berlivo.ndjson')
Check (([regex]::Matches($log, 'first-run tray hint shown')).Count -eq 1) 'first-run tray hint appears exactly once'
Check (Stop-App $app) 'quit after tray round-trip exits cleanly'

# 8. Off-screen saved placement is clamped into the visible work area (and persisted).
$s = Read-Settings
$s.window_placement = [pscustomobject]@{ x = 5000; y = 4000; width = 1500; height = 950; maximized = $false }
Write-Settings $s
$app = Start-App
Start-Sleep -Milliseconds 1600
$r = Get-Rect $app.hwnd
Write-Host "off-screen saved -> clamped rect: $($r.x),$($r.y) $($r.w)x$($r.h)"
Check ($r.x -ge $work.X -and $r.y -ge $work.Y -and ($r.x + $r.w) -le ($work.X + $work.Width) -and ($r.y + $r.h) -le ($work.Y + $work.Height)) 'off-screen placement clamped inside visible work area'
$s = Wait-Settings { param($s) $s.window_placement.x -lt 4000 }
$wp = $s.window_placement
Check ($wp.x -eq $r.x -and $wp.y -eq $r.y -and $wp.width -eq $r.w -and $wp.height -eq $r.h) "clamped placement persisted: $($wp | ConvertTo-Json -Compress)"
Check (Stop-App $app) 'quit after clamp test exits cleanly'

# 9. Hidden launch parks on the first frame; show restores the saved placement.
$saved = (Read-Settings).window_placement
$app = Start-App -Hidden
Start-Sleep -Milliseconds 1500
$r = Get-Rect $app.hwnd
$ex = [WsWin]::GetWindowLong($app.hwnd, -20) -band 0xffffffff
Check ($r.x -lt -10000 -and (($ex -band 0x00040000) -eq 0) -and (($ex -band 0x00000080) -ne 0)) "hidden launch parks off-screen without a taskbar button (rect $($r.x),$($r.y), exstyle 0x$($ex.ToString('x')))"
Api-Post $app '/window' @{ action = 'show' } | Out-Null
Start-Sleep -Milliseconds 1200
$r = Get-Rect $app.hwnd
Check ($r.x -eq $saved.x -and $r.y -eq $saved.y -and $r.w -eq $saved.width -and $r.h -eq $saved.height) "show after hidden launch restores saved rect $($r.x),$($r.y) $($r.w)x$($r.h)"
Check (Stop-App $app) 'final quit exits cleanly'
if ($script:failures -gt 0) { Write-Host "WINDOW-STATE QA FAILED ($script:failures)" -ForegroundColor Red; exit 1 }
Write-Host 'WINDOW-STATE QA PASSED' -ForegroundColor Green
exit 0
