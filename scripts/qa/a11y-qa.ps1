param(
    [string]$AppExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo-app.exe'),
    [string]$CliExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo.exe'),
    [string]$BerlivoHome = (Join-Path $env:TEMP 'berlivo-qa\a11y-home')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public class A11yQa {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
}
"@
$script:failures = 0
function Check([bool]$Cond, [string]$Label) {
    if ($Cond) { Write-Host "ok    $Label" -ForegroundColor Green } else { Write-Host "FAIL  $Label" -ForegroundColor Red; $script:failures++ }
}
function Start-App([string]$Pane = '') {
    if (Test-Path $BerlivoHome) {
        if (Test-Path (Join-Path $BerlivoHome 'local\local-api.json')) { Remove-Item (Join-Path $BerlivoHome 'local\local-api.json') -Force }
    } else { New-Item -ItemType Directory -Force -Path $BerlivoHome | Out-Null }
    $env:BERLIVO_HOME = $BerlivoHome
    $env:BERLIVO_SKIP_ONBOARDING = '1'
    if ($Pane) { $env:BERLIVO_START_PANE = $Pane } else { Remove-Item Env:BERLIVO_START_PANE -ErrorAction SilentlyContinue }
    $p = Start-Process -FilePath $AppExe -PassThru
    $deadline = (Get-Date).AddSeconds(20)
    $hwnd = [IntPtr]::Zero
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 300
        $hwnd = [A11yQa]::FindWindowW([NullString]::Value, 'Berlivo')
        if ($hwnd -ne [IntPtr]::Zero -and (Test-Path (Join-Path $BerlivoHome 'local\local-api.json'))) { break }
    }
    Start-Sleep -Seconds 2
    return [pscustomobject]@{ proc = $p; hwnd = $hwnd; root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd) }
}
function Find-Element($Root, [string]$Type, [string]$NamePattern) {
    $all = $Root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) { try { if ($el.Current.ControlType.ProgrammaticName -eq "ControlType.$Type" -and $el.Current.Name -match $NamePattern) { return $el } } catch {} }
    return $null
}
function Stop-App($App) {
    $env:BERLIVO_HOME = $BerlivoHome
    & $CliExe quit | Out-Null
    $deadline = (Get-Date).AddSeconds(8)
    while (-not $App.proc.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 150 }
    $App.proc.Refresh()
    return $App.proc.HasExited
}
function Api([string]$Method, [string]$Path, $Body = $null) {
    $api = Get-Content -Raw (Join-Path $BerlivoHome 'local\local-api.json') | ConvertFrom-Json
    $headers = @{ Authorization = "Bearer $($api.token)" }
    if ($Method -eq 'GET') { return Invoke-RestMethod -Method Get -Uri "http://127.0.0.1:$($api.port)$Path" -Headers $headers }
    return Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$($api.port)$Path" -Headers $headers -ContentType 'application/json' -Body ($Body | ConvertTo-Json)
}

Get-Process berlivo-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -like '*\target\release\berlivo-app.exe' -or $_.Path -like '*\target\debug\berlivo-app.exe') } | Stop-Process -Force
Start-Sleep -Milliseconds 400
if (Test-Path $BerlivoHome) { Remove-Item -Recurse -Force $BerlivoHome }

# --- Dictate pane: AccessKit/UIA roles, names and value, plus UIA activation.
$app = Start-App ''
foreach ($name in @('Minimize window', 'Maximize window', 'Close window')) {
    Check ([bool](Find-Element $app.root 'Button' $name)) "window control button '$name' exposed to UIA"
}
$start = Find-Element $app.root 'Button' '^Start dictation$'
Check ([bool]$start) "hardware button 'Start dictation' exposed to UIA"
$seg = Find-Element $app.root 'Button' 'Clean / RAW'
Check ([bool]$seg -and $seg.Current.Name -match 'selected Clean') "segmented control: '$($seg.Current.Name)'"
$sens = Find-Element $app.root 'Slider' '^Input sensitivity$'
$sensValue = $null
if ($sens) { try { $sensValue = $sens.GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).Current.Value } catch {} }
Check ([bool]$sens -and $sensValue -eq 50) "fader 'Input sensitivity' slider value=$sensValue"
$tone = Find-Element $app.root 'Slider' '^Tone volume$'
Check ([bool]$tone) 'rotary trim knob named Tone volume'
$smart = Find-Element $app.root 'CheckBox' 'Gemini first'
$smartLabel = if ($smart) { $smart.Current.Name } else { 'missing' }
Check ([bool]$smart) "toggle labelled '$smartLabel'"

if ($start) {
    $start.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1200
    $status = Api GET '/status'
    Check ($status.state -eq 'recording') "UIA Invoke on 'Start dictation' started recording (state '$($status.state)')"
    Api POST '/dictation' @{ action = 'cancel' } | Out-Null
    Start-Sleep -Milliseconds 900
    $status = Api GET '/status'
    Check ($status.state -ne 'recording') "cancel returned engine to '$($status.state)'"
}
Check (Stop-App $app) 'quit dictate instance'

# --- Settings pane: labelled toggles are CheckBox roles with on/off state.
$app = Start-App 'settings'
$sfx = Find-Element $app.root 'CheckBox' '^Sound effects$'
Check ([bool]$sfx) "settings toggle exposed as CheckBox 'Sound effects'"
$before = $null
if ($sfx) {
    $toggle = $sfx.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $before = $toggle.Current.ToggleState
    $toggle.Toggle()
    Start-Sleep -Milliseconds 900
    $after = $toggle.Current.ToggleState
    Check ($before -ne $after) "UIA Toggle flipped Sound effects ($before -> $after)"
    $settings = Get-Content -Raw (Join-Path $BerlivoHome 'data\settings.json') | ConvertFrom-Json
    Check ($settings.audio.sound_effects -eq ($after -eq [System.Windows.Automation.ToggleState]::On)) 'settings.json audio.sound_effects matches the toggled state'
}
$allCheck = $app.root.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::CheckBox)))
$named = 0; $generic = 0
foreach ($c in $allCheck) { try { if ($c.Current.Name -and $c.Current.Name -ne 'Toggle') { $named++ } else { $generic++ } } catch {} }
Write-Host "settings checkboxes: $named named, $generic generic('Toggle')"
Check ($named -ge 3) 'multiple settings toggles carry their setting title as accessible name'
Check (Stop-App $app) 'quit settings instance'

if ($script:failures -gt 0) { Write-Host "ACCESSIBILITY QA FAILED ($script:failures)" -ForegroundColor Red; exit 1 }
Write-Host 'ACCESSIBILITY QA PASSED' -ForegroundColor Green
exit 0
