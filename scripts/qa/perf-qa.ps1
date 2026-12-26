param(
    [string]$OldExe = (Join-Path $env:TEMP 'berlivo-qa\perf-old-0.5.1.exe'),
    [string]$NewExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo-app.exe'),
    [string]$CliExe = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'target\release\berlivo.exe'),
    [int]$Seconds = 20
)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System; using System.Runtime.InteropServices;
public class PerfWin {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hWnd, int idx);
  public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
function Get-Api([string]$DataRoot) { Get-Content -Raw (Join-Path $DataRoot 'local\local-api.json') | ConvertFrom-Json }
function Invoke-Api($Api, [string]$Method, [string]$Path, $Body) {
    $headers = @{ Authorization = "Bearer $($Api.token)" }
    $uri = "http://127.0.0.1:$($Api.port)$Path"
    if ($Method -eq 'GET') { return Invoke-RestMethod -Method Get -Uri $uri -Headers $headers }
    return Invoke-RestMethod -Method Post -Uri $uri -Headers $headers -ContentType 'application/json' -Body ($Body | ConvertTo-Json)
}
function Measure-Parked([string]$Label, [string]$Exe, [string]$DataRoot) {
    if (Test-Path $DataRoot) { Remove-Item -Recurse -Force $DataRoot }
    New-Item -ItemType Directory -Force -Path $DataRoot | Out-Null
    $env:BERLIVO_HOME = $DataRoot
    $env:BERLIVO_SKIP_ONBOARDING = '1'
    $p = Start-Process -FilePath $Exe -ArgumentList '--hidden' -PassThru
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline -and -not (Test-Path (Join-Path $DataRoot 'local\local-api.json'))) { Start-Sleep -Milliseconds 250 }
    Start-Sleep -Seconds 3
    $p.Refresh()
    $h = [PerfWin]::FindWindowW([NullString]::Value, 'Berlivo')
    $r = New-Object PerfWin+RECT; [PerfWin]::GetWindowRect($h, [ref]$r) | Out-Null
    $ex = [PerfWin]::GetWindowLong($h, -20) -band 0xffffffff
    $api = Get-Api $DataRoot
    $status = Invoke-Api $api GET '/status' $null
    $cpu0 = $p.TotalProcessorTime.TotalMilliseconds
    $ws0 = $p.WorkingSet64
    $priv0 = $p.PrivateMemorySize64
    Start-Sleep -Seconds $Seconds
    $p.Refresh()
    $cpu1 = $p.TotalProcessorTime.TotalMilliseconds
    $ws1 = $p.WorkingSet64
    $priv1 = $p.PrivateMemorySize64
    $cpuMs = $cpu1 - $cpu0
    $cpuPct = ($cpuMs / ($Seconds * 1000.0)) * 100.0
    # Wake latency while parked idle: POST /dictation start answered by UiSender.
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $resp = Invoke-Api $api POST '/dictation' @{ action = 'start' }
    $sw.Stop()
    $wakeMs = $sw.Elapsed.TotalMilliseconds
    $st2 = Invoke-Api $api GET '/status' $null
    Invoke-Api $api POST '/dictation' @{ action = 'cancel' } | Out-Null
    Start-Sleep -Milliseconds 600
    & $CliExe quit | Out-Null
    $deadline = (Get-Date).AddSeconds(8)
    while (-not $p.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 150 }
    if (-not $p.HasExited) { $p.Kill() }
    [pscustomobject]@{
        Build = $Label
        Parked = ($r.Left -lt -10000)
        ExStyle = ('0x{0:x}' -f $ex)
        CpuMsInWindow = [math]::Round($cpuMs, 1)
        CpuPctOfOneCore = [math]::Round($cpuPct, 3)
        WorkingSetMB = [math]::Round($ws1 / 1MB, 1)
        PrivateMB = [math]::Round($priv1 / 1MB, 1)
        Wake_ms = [math]::Round($wakeMs, 1)
        StateAfterWake = $st2.state
    }
}
Get-Process berlivo-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -like '*\target\release\berlivo-app.exe' -or $_.Path -like '*\berlivo-qa\perf-old-*') } | Stop-Process -Force
Start-Sleep -Milliseconds 500
$old = Measure-Parked 'v0.5.1 (250 ms idle cadence)' $OldExe (Join-Path $env:TEMP 'berlivo-qa\perf-home-old')
$new = Measure-Parked 'main (new parked idle cadence)' $NewExe (Join-Path $env:TEMP 'berlivo-qa\perf-home-new')
$new2 = Measure-Parked 'main (new, second run)' $NewExe (Join-Path $env:TEMP 'berlivo-qa\perf-home-new')
$old, $new, $new2 | Format-Table -AutoSize | Out-String -Width 200
Remove-Item Env:BERLIVO_HOME, Env:BERLIVO_SKIP_ONBOARDING -ErrorAction SilentlyContinue
