<#
.SYNOPSIS
    Generates a minimal CycloneDX 1.5 SBOM (JSON) from Cargo.lock metadata.

.DESCRIPTION
    Uses `cargo metadata --locked --filter-platform x86_64-pc-windows-msvc`, so
    the component list matches what is actually compiled for the Windows
    release (Linux/GTK-only optional crates are excluded). No extra tooling is
    required; attach the output to CI artifacts or a release support bundle.

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\generate-sbom.ps1 -Out sbom.cdx.json
#>
param(
    [string]$Out = 'sbom.cdx.json'
)
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

$version = (Select-String -Path (Join-Path $repoRoot 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
# cargo writes diagnostics to stderr; run through cmd /c so PowerShell 5 does
# not abort on NativeCommandError, and keep stdout (the JSON metadata) clean.
$raw = & cmd /c "cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc 2>NUL"
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed (exit $LASTEXITCODE)" }
$meta = ($raw -join "`n") | ConvertFrom-Json
$packages = @($meta.packages | Sort-Object name, version)

$components = foreach ($pkg in $packages) {
    $licenses = @()
    if ($pkg.license -and $pkg.license.Trim()) {
        $expr = $pkg.license.Trim()
        if ($expr -match '\s(OR|AND|WITH)\s|/') {
            $licenses = @([ordered]@{ expression = ($expr -replace '/', ' OR ') })
        } else {
            $licenses = @([ordered]@{ license = [ordered]@{ id = $expr } })
        }
    }
    $component = [ordered]@{
        type = 'library'
        'bom-ref' = "$($pkg.name)@$($pkg.version)"
        name = $pkg.name
        version = $pkg.version
        purl = "pkg:cargo/$($pkg.name)@$($pkg.version)"
    }
    if ($licenses.Count -gt 0) { $component.licenses = $licenses }
    if ($pkg.source) { $component.externalReferences = @([ordered]@{ type = 'distribution'; url = $pkg.source }) }
    $component
}

$bom = [ordered]@{
    bomFormat = 'CycloneDX'
    specVersion = '1.5'
    version = 1
    metadata = [ordered]@{
        timestamp = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        tools = @([ordered]@{ vendor = 'Berliandro'; name = 'scripts/generate-sbom.ps1'; version = $version })
        component = [ordered]@{
            type = 'application'
            name = 'berlivo'
            version = $version
            purl = "pkg:cargo/berlivo@$version"
        }
    }
    components = @($components)
}

$outPath = if ([IO.Path]::IsPathRooted($Out)) { $Out } else { Join-Path $repoRoot $Out }
if (Test-Path -LiteralPath $outPath) { Remove-Item -LiteralPath $outPath -Force }
$json = $bom | ConvertTo-Json -Depth 12
# UTF-8 without BOM so JSON tools parse it cleanly.
[IO.File]::WriteAllText($outPath, $json, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "Wrote CycloneDX 1.5 SBOM: $outPath ($($packages.Count) components, Berlivo $version)"
