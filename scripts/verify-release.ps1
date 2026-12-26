<#
.SYNOPSIS
    Post-build gates for a Berlivo dist/ directory.

.DESCRIPTION
    Verifies the release artifacts before anything is uploaded:

    - the five release assets exist (app, CLI, setup, zip, SHA256SUMS.txt);
    - PE subsystem numbers (app/setup = 2 GUI, CLI = 3 console);
    - PE resources (icon + version for app and setup; the CLI is a plain console binary);
    - version metadata matches the workspace version;
    - SHA256SUMS.txt digests match the files (SHA256SUMS itself is not listed);
    - the zip contains the same binaries/docs and the same binary bytes;
    - Authenticode status: always reported, required when -RequireSigned is set.

    Exits non-zero when any gate fails.
#>
[CmdletBinding()]
param(
    [string]$DistDir = 'dist',
    [string]$Version,
    [switch]$RequireSigned
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot
if (-not $Version) {
    $Version = (Select-String -Path (Join-Path $repoRoot 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
}
if (-not (Test-Path -LiteralPath $DistDir)) { throw "dist directory not found: $DistDir" }
$dist = (Resolve-Path -LiteralPath $DistDir).Path

$script:failures = New-Object System.Collections.Generic.List[string]
function Fail([string]$Message) {
    $script:failures.Add($Message)
    Write-Host "FAIL  $Message" -ForegroundColor Red
}
function Pass([string]$Message) {
    Write-Host "ok    $Message" -ForegroundColor Green
}

function Read-PeInfo {
    param([Parameter(Mandatory)][string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x40) { throw "$Path is too small to be a PE file" }
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($pe -lt 0 -or ($pe + 24 + 72) -gt $bytes.Length) { throw "$Path has a bad PE header offset" }
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x00004550) { throw "$Path is not a PE file" }
    $sections = [BitConverter]::ToUInt16($bytes, $pe + 6)
    $optSize = [BitConverter]::ToUInt16($bytes, $pe + 20)
    $opt = $pe + 24
    $magic = [BitConverter]::ToUInt16($bytes, $opt)
    if ($magic -eq 0x10B) { $dirs = $opt + 96 }
    elseif ($magic -eq 0x20B) { $dirs = $opt + 112 }
    else { throw "$Path has an unknown optional-header magic 0x$($magic.ToString('x'))" }
    $subsystem = [BitConverter]::ToUInt16($bytes, $opt + 68)

    $resRva = [BitConverter]::ToUInt32($bytes, $dirs + 16)
    $resSize = [BitConverter]::ToUInt32($bytes, $dirs + 20)
    $types = New-Object System.Collections.Generic.List[int]
    $groupIconCount = 0
    if ($resRva -ne 0 -and $resSize -ne 0) {
        $secTable = $opt + $optSize
        $rootOffset = -1
        for ($i = 0; $i -lt $sections; $i++) {
            $s = $secTable + $i * 40
            $va = [BitConverter]::ToUInt32($bytes, $s + 12)
            $rawSize = [BitConverter]::ToUInt32($bytes, $s + 16)
            $rawPtr = [BitConverter]::ToUInt32($bytes, $s + 20)
            $virtSize = [BitConverter]::ToUInt32($bytes, $s + 8)
            $span = [Math]::Max($virtSize, $rawSize)
            if ($resRva -ge $va -and $resRva -lt ($va + $span)) {
                $rootOffset = $rawPtr + ($resRva - $va)
                break
            }
        }
        if ($rootOffset -ge 0 -and ($rootOffset + 16) -le $bytes.Length) {
            $named = [BitConverter]::ToUInt16($bytes, $rootOffset + 12)
            $ids = [BitConverter]::ToUInt16($bytes, $rootOffset + 14)
            $count = $named + $ids
            for ($i = 0; $i -lt $count; $i++) {
                $entry = $rootOffset + 16 + $i * 8
                if (($entry + 8) -gt $bytes.Length) { break }
                $id = [BitConverter]::ToUInt32($bytes, $entry)
                if (($id -band 0x80000000) -eq 0) {
                    $types.Add([int]$id)
                    if ($id -eq 3) {
                        # RT_ICON: each leaf entry is one icon size (16/24/32/48/64/128/256).
                        $data = [BitConverter]::ToUInt32($bytes, $entry + 4)
                        if (($data -band 0x80000000) -ne 0) {
                            $sub = $rootOffset + [int]($data -band 0x7FFFFFFF)
                            if (($sub + 16) -le $bytes.Length) {
                                $groupIconCount += [BitConverter]::ToUInt16($bytes, $sub + 12) + [BitConverter]::ToUInt16($bytes, $sub + 14)
                            }
                        }
                    }
                }
            }
        }
    }
    [pscustomobject]@{
        Subsystem      = [int]$subsystem
        ResourceTypes  = $types.ToArray()
        GroupIconCount = $groupIconCount
    }
}

$versioned = @(
    @{ Name = 'berlivo-app.exe'; Subsystem = 2; NeedsIcon = $true; OriginalName = 'berlivo-app.exe'; Description = 'Berlivo - cloud voice-to-text' },
    @{ Name = 'berlivo.exe'; Subsystem = 3; NeedsIcon = $false; OriginalName = ''; Description = '' },
    @{ Name = 'berlivo-setup.exe'; Subsystem = 2; NeedsIcon = $true; OriginalName = 'berlivo-setup.exe'; Description = 'Berlivo Setup' }
)
$zipName = "Berlivo-$Version-windows-x64.zip"
$requiredFiles = @('berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe', $zipName, 'SHA256SUMS.txt')

Write-Host "Verifying Berlivo $Version in $dist"

# 1. Assets exist.
foreach ($name in $requiredFiles) {
    if (Test-Path -LiteralPath (Join-Path $dist $name)) { Pass "asset $name" }
    else { Fail "missing release asset: $name" }
}

# 2-4. PE subsystem, resources, version metadata.
foreach ($spec in $versioned) {
    $path = Join-Path $dist $spec.Name
    if (-not (Test-Path -LiteralPath $path)) { continue }
    try {
        $pe = Read-PeInfo -Path $path
    } catch {
        Fail "$($spec.Name): $($_.Exception.Message)"
        continue
    }
    if ($pe.Subsystem -eq $spec.Subsystem) {
        Pass "$($spec.Name) PE subsystem = $($pe.Subsystem) ($(if ($spec.Subsystem -eq 2) { 'GUI' } else { 'console' }))"
    } else {
        Fail "$($spec.Name) PE subsystem = $($pe.Subsystem), expected $($spec.Subsystem) ($(if ($spec.Subsystem -eq 2) { 'GUI' } else { 'console' }))"
    }
    $hasVersion = $pe.ResourceTypes -contains 16
    if ($spec.NeedsIcon) {
        if (-not $hasVersion) { Fail "$($spec.Name) has no RT_VERSION resource" }
        $hasIcon = ($pe.ResourceTypes -contains 3) -and ($pe.ResourceTypes -contains 14)
        if ($hasIcon -and $pe.GroupIconCount -ge 4) {
            Pass "$($spec.Name) embeds icon group ($($pe.GroupIconCount) images) + version resource"
        } else {
            Fail "$($spec.Name) is missing its icon resources (types: $($pe.ResourceTypes -join ','))"
        }
        $info = (Get-Item -LiteralPath $path).VersionInfo
        if ($info.FileVersion -ne $Version -or $info.ProductVersion -ne $Version) {
            Fail "$($spec.Name) version metadata FileVersion='$($info.FileVersion)' ProductVersion='$($info.ProductVersion)', expected '$Version'"
        } elseif ($info.ProductName -ne 'Berlivo' -or $info.CompanyName -ne 'Berliandro' -or $info.OriginalFilename -ne $spec.OriginalName -or $info.FileDescription -ne $spec.Description) {
            Fail "$($spec.Name) version metadata mismatch: ProductName='$($info.ProductName)' CompanyName='$($info.CompanyName)' OriginalFilename='$($info.OriginalFilename)' FileDescription='$($info.FileDescription)'"
        } else {
            Pass "$($spec.Name) version metadata $Version (Berlivo, Berliandro, $($spec.OriginalName))"
        }
    } else {
        # The CLI is a plain console binary without embedded resources.
        Pass "$($spec.Name) console binary (version reported by --version)"
    }
}

# 5. SHA256SUMS.txt matches the files on disk.
$sumsPath = Join-Path $dist 'SHA256SUMS.txt'
$sumMap = @{}
if (Test-Path -LiteralPath $sumsPath) {
    foreach ($line in Get-Content -LiteralPath $sumsPath) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$') {
            $sumMap[$Matches[2]] = $Matches[1].ToLowerInvariant()
        } elseif ($line.Trim().Length -gt 0) {
            Fail "SHA256SUMS.txt has a malformed line: $line"
        }
    }
    if ($sumMap.ContainsKey('SHA256SUMS.txt')) { Fail 'SHA256SUMS.txt lists itself' }
    $expectedSums = @('berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe', $zipName)
    foreach ($name in $expectedSums) {
        $path = Join-Path $dist $name
        if (-not $sumMap.ContainsKey($name)) { Fail "SHA256SUMS.txt is missing an entry for $name"; continue }
        if (-not (Test-Path -LiteralPath $path)) { continue }
        $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -eq $sumMap[$name]) { Pass "SHA256 $name = $actual" }
        else { Fail "SHA256 mismatch for $name`: SHA256SUMS says $($sumMap[$name]), file is $actual" }
    }
    foreach ($key in $sumMap.Keys) {
        if ($expectedSums -notcontains $key) { Fail "SHA256SUMS.txt has an unexpected entry: $key" }
    }
}

# 6. Zip contents and bytes.
$zipPath = Join-Path $dist $zipName
if (Test-Path -LiteralPath $zipPath) {
    $zipExpected = @(
        'berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe', 'SHA256SUMS.txt',
        'README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'CHANGELOG.md',
        'docs/parity-checklist.md', 'docs/installer.md', 'docs/providers.md', 'docs/architecture.md',
        'docs/security.md', 'docs/release-checklist.md'
    )
    $zip = $null
    try {
        $zip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
        $entries = @{}
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName.EndsWith('/')) { continue }
            $entries[$entry.FullName.Replace('\', '/')] = $entry
        }
        foreach ($name in $zipExpected) {
            if (-not $entries.ContainsKey($name)) { Fail "zip is missing $name" }
        }
        foreach ($name in @('berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe')) {
            $disk = Join-Path $dist $name
            if (-not $entries.ContainsKey($name) -or -not (Test-Path -LiteralPath $disk)) { continue }
            $sha = [System.Security.Cryptography.SHA256]::Create()
            try {
                $stream = $entries[$name].Open()
                try {
                    $zipHash = ([BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-', '').ToLowerInvariant()
                } finally { $stream.Dispose() }
            } finally { $sha.Dispose() }
            $diskHash = (Get-FileHash -LiteralPath $disk -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($zipHash -eq $diskHash) { Pass "zip entry $name matches dist/$name" }
            else { Fail "zip entry $name differs from dist/$name" }
        }
        # The copy of SHA256SUMS.txt inside the zip is created before the zip hash exists,
        # so it must contain the three executable digests (and optionally the zip digest).
        if ($entries.ContainsKey('SHA256SUMS.txt')) {
            $reader = New-Object System.IO.StreamReader($entries['SHA256SUMS.txt'].Open())
            try { $zipSumsText = $reader.ReadToEnd() } finally { $reader.Dispose() }
            foreach ($name in @('berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe')) {
                $hash = (Get-FileHash -LiteralPath (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
                if ($zipSumsText -notmatch "(?m)^$hash\s+\*?$([regex]::Escape($name))\s*$") {
                    Fail "zip SHA256SUMS.txt does not list the current digest for $name"
                }
            }
            Pass 'zip SHA256SUMS.txt matches the packaged executables'
        }
    } catch {
        Fail "zip verification failed: $($_.Exception.Message)"
    } finally {
        if ($zip) { $zip.Dispose() }
    }
}

# 7. Authenticode signatures.
$signedCount = 0
foreach ($name in @('berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe')) {
    $path = Join-Path $dist $name
    if (-not (Test-Path -LiteralPath $path)) { continue }
    $sig = Get-AuthenticodeSignature -LiteralPath $path
    $signer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { '(none)' }
    $stamped = if ($sig.TimeStamperCertificate) { 'RFC3161 timestamped' } else { 'no timestamp' }
    if ($sig.Status -eq 'Valid' -and $sig.TimeStamperCertificate) {
        $signedCount++
        Pass "$name Authenticode Valid ($signer; $stamped)"
    } elseif ($sig.Status -eq 'NotSigned') {
        if ($RequireSigned) { Fail "$name is not Authenticode-signed (-RequireSigned)" }
        else { Write-Host "unsigned  $name (no Authenticode signature; SmartScreen may warn)" -ForegroundColor Yellow }
    } else {
        $msg = "$name Authenticode status $($sig.Status) ($signer; $stamped): $($sig.StatusMessage)"
        if ($RequireSigned) { Fail $msg } else { Write-Host "warning   $msg" -ForegroundColor Yellow }
    }
}
if ($RequireSigned -and $signedCount -lt 3 -and $script:failures.Count -eq 0) {
    Fail 'not every executable is validly signed'
}

if ($script:failures.Count -gt 0) {
    Write-Host "Release verification FAILED ($($script:failures.Count) problem(s))." -ForegroundColor Red
    exit 1
}
Write-Host "Release verification passed for Berlivo $Version." -ForegroundColor Green
if ($signedCount -lt 3) {
    Write-Host 'Note: unsigned releases will trigger a Microsoft Defender SmartScreen warning on download.' -ForegroundColor Yellow
}
exit 0
