<#
.SYNOPSIS
    Builds, optionally signs, packages and verifies a Berlivo release into dist\.

.DESCRIPTION
    Steps:
      1. cargo test --workspace (unless -SkipTests)
      2. build release app + CLI
      3. optional Authenticode signing of the app + CLI (so the installer embeds signed payloads)
      4. build the installer (embeds the signed app + CLI)
      5. optional Authenticode signing of the installer
      6. copy artifacts + docs into dist\, write SHA256SUMS.txt, build the zip
      7. run scripts/verify-release.ps1 (PE subsystem/icon/version, sums, zip, signature)

    Code signing is optional and configured through parameters or environment variables:
      BERLIVO_SIGN_THUMBPRINT   SHA-1 thumbprint of a code-signing cert in Cert:\CurrentUser\My
      BERLIVO_SIGN_CERT         path to a .pfx file (use with BERLIVO_SIGN_PASSWORD)
      BERLIVO_SIGN_PASSWORD     password for the .pfx
      BERLIVO_SIGNTOOL          explicit signtool.exe path (else PATH, then Windows Kits)
      BERLIVO_TIMESTAMP_URL     RFC 3161 timestamp server (default http://timestamp.digicert.com)

    With no certificate configured the build stays unsigned (SmartScreen will warn);
    -RequireSigning turns that into an error. No certificate is stored in the repository.

    Cargo runs through cmd /c because Windows PowerShell 5 turns cargo's stderr output
    into a terminating NativeCommandError when $ErrorActionPreference is 'Stop'.
#>
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$RequireSigning,
    [string]$SignThumbprint = $env:BERLIVO_SIGN_THUMBPRINT,
    [string]$SignCertFile = $env:BERLIVO_SIGN_CERT,
    [string]$SignCertPassword = $env:BERLIVO_SIGN_PASSWORD,
    [string]$SignTool = $env:BERLIVO_SIGNTOOL,
    [string]$TimestampUrl = $(if ($env:BERLIVO_TIMESTAMP_URL) { $env:BERLIVO_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' })
)
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

function Invoke-Cargo {
    param([string]$Command, [string]$What)
    Write-Host "> cargo $Command"
    & cmd /c "cargo $Command"
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit $LASTEXITCODE)" }
}

function Quote-Arg([string]$Value) {
    if ($Value -match '[\s"]') { return '"' + ($Value -replace '"', '\"') + '"' }
    return $Value
}

function Find-SignTool([string]$Explicit) {
    if (-not [string]::IsNullOrWhiteSpace($Explicit)) {
        if (Test-Path -LiteralPath $Explicit) { return (Resolve-Path -LiteralPath $Explicit).Path }
        throw "signtool.exe not found at BERLIVO_SIGNTOOL/-SignTool: $Explicit"
    }
    $command = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    if ($kits -and (Test-Path -LiteralPath $kits)) {
        $candidates = Get-ChildItem -LiteralPath $kits -Directory -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending |
            ForEach-Object { Join-Path $_.FullName 'x64\signtool.exe' } |
            Where-Object { Test-Path -LiteralPath $_ }
        $first = @($candidates) | Select-Object -First 1
        if ($first) { return $first }
    }
    throw 'signtool.exe not found; install the Windows SDK or set BERLIVO_SIGNTOOL'
}

function Invoke-SignFile {
    param([string]$Path, [string]$Version)
    $arguments = @('sign', '/fd', 'SHA256')
    if (-not [string]::IsNullOrWhiteSpace($SignThumbprint)) {
        $arguments += @('/sha1', ($SignThumbprint -replace '\s', ''))
    } else {
        $arguments += @('/f', (Quote-Arg $SignCertFile))
        if (-not [string]::IsNullOrEmpty($SignCertPassword)) { $arguments += @('/p', (Quote-Arg $SignCertPassword)) }
    }
    $arguments += @('/tr', $TimestampUrl, '/td', 'SHA256', '/d', (Quote-Arg "Berlivo $Version"), (Quote-Arg $Path))
    $shown = $arguments -join ' '
    if (-not [string]::IsNullOrEmpty($SignCertPassword)) {
        $shown = $shown.Replace((Quote-Arg $SignCertPassword), '<redacted>')
    }
    Write-Host "> signtool $shown"
    # Start-Process avoids PowerShell 5 turning signtool stderr into a terminating error.
    $process = Start-Process -FilePath $script:SignToolPath -ArgumentList $arguments -Wait -PassThru -NoNewWindow
    if ($process.ExitCode -ne 0) { throw "signtool sign failed for $Path (exit $($process.ExitCode))" }
    assert-signed $Path
}

function Assert-Signed([string]$Path) {
    $sig = Get-AuthenticodeSignature -LiteralPath $Path
    if ($sig.Status -ne 'Valid') {
        throw "Authenticode verification failed for $Path`: $($sig.Status) - $($sig.StatusMessage)"
    }
    if (-not $sig.SignerCertificate) { throw "no signer certificate reported for $Path" }
    if (-not $sig.TimeStamperCertificate) { throw "signature for $Path has no RFC 3161 timestamp" }
    Write-Host "Signed $Path`n  signer: $($sig.SignerCertificate.Subject)`n  timestamp: $($sig.TimeStamperCertificate.Subject) (status $($sig.Status))"
}

$version = (Select-String -Path 'Cargo.toml' -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'could not read the workspace version from Cargo.toml' }

$hasThumbprint = -not [string]::IsNullOrWhiteSpace($SignThumbprint)
$hasCertFile = -not [string]::IsNullOrWhiteSpace($SignCertFile)
$signingConfigured = $hasThumbprint -or $hasCertFile
if ($hasThumbprint -and $hasCertFile) { throw 'set either BERLIVO_SIGN_THUMBPRINT or BERLIVO_SIGN_CERT, not both' }
if ($RequireSigning -and -not $signingConfigured) {
    throw 'Signing is required (-RequireSigning) but no certificate is configured (BERLIVO_SIGN_THUMBPRINT or BERLIVO_SIGN_CERT)'
}
if ($signingConfigured) {
    if ($hasCertFile -and -not (Test-Path -LiteralPath $SignCertFile)) { throw "signing certificate file not found: $SignCertFile" }
    $script:SignToolPath = Find-SignTool $SignTool
    Write-Host "Code signing enabled with $($script:SignToolPath)"
} else {
    Write-Host 'Code signing not configured: binaries will be UNSIGNED and SmartScreen will warn on download.' -ForegroundColor Yellow
}

if (-not $SkipTests) {
    Invoke-Cargo 'test --workspace' 'workspace tests'
}

Write-Host 'Building release app and CLI...'
Invoke-Cargo 'build --release -p berlivo-app -p berlivo' 'release app/CLI build'

if ($signingConfigured) {
    # Sign before building the installer so its embedded payloads are signed too.
    Invoke-SignFile (Join-Path $repoRoot 'target\release\berlivo-app.exe') $version
    Invoke-SignFile (Join-Path $repoRoot 'target\release\berlivo.exe') $version
}

Write-Host 'Building installer (embeds the release binaries)...'
Invoke-Cargo 'build --release -p berlivo-setup' 'installer build'

if ($signingConfigured) {
    Invoke-SignFile (Join-Path $repoRoot 'target\release\berlivo-setup.exe') $version
}

$dist = Join-Path $repoRoot 'dist'
if (Test-Path -LiteralPath $dist) { Remove-Item -Recurse -Force -LiteralPath $dist }
New-Item -ItemType Directory -Force -Path $dist | Out-Null

foreach ($name in 'berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe') {
    Copy-Item -LiteralPath "target\release\$name" -Destination (Join-Path $dist $name) -Force
}
Copy-Item -LiteralPath README.md, LICENSE, THIRD_PARTY_NOTICES.md, CHANGELOG.md -Destination $dist -Force
$docsDist = Join-Path $dist 'docs'
New-Item -ItemType Directory -Force -Path $docsDist | Out-Null
Copy-Item -LiteralPath docs\parity-checklist.md, docs\installer.md, docs\providers.md, docs\architecture.md, docs\security.md, docs\release-checklist.md -Destination $docsDist -Force

# SHA256SUMS.txt format expected by the updater: "<sha256>  <file name>".
$sums = foreach ($name in 'berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe') {
    $hash = (Get-FileHash -LiteralPath (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name"
}
$sumsPath = Join-Path $dist 'SHA256SUMS.txt'
[System.IO.File]::WriteAllLines($sumsPath, [string[]]$sums, [System.Text.Encoding]::ASCII)

# The zip includes SHA256SUMS.txt (the three executable digests); the zip's own
# digest cannot be inside the zip, so it is appended to the loose file afterwards.
$zipName = "Berlivo-$version-windows-x64.zip"
$zipPath = Join-Path $dist $zipName
Compress-Archive -Path (Join-Path $dist '*') -DestinationPath $zipPath
$zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
Add-Content -LiteralPath $sumsPath -Value "$zipHash  $zipName" -Encoding ASCII

Write-Host 'Verifying release artifacts...'
& (Join-Path $PSScriptRoot 'verify-release.ps1') -DistDir $dist -Version $version -RequireSigned:$signingConfigured
if ($LASTEXITCODE -ne 0) { throw "release verification failed for Berlivo $version" }

Write-Host "Release $version built in dist\:"
Get-ChildItem -LiteralPath $dist | Select-Object Name, Length | Format-Table -AutoSize
Write-Host "Upload berlivo-app.exe, berlivo.exe, berlivo-setup.exe, $zipName and SHA256SUMS.txt to the GitHub Release."
