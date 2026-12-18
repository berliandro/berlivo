param(
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

if (-not $SkipTests) {
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw 'workspace tests failed' }
}

Write-Host 'Building release app and CLI...'
cargo build --release -p berlivo-app -p berlivo
if ($LASTEXITCODE -ne 0) { throw 'release app/CLI build failed' }

Write-Host 'Building installer (embeds the release binaries)...'
cargo build --release -p berlivo-setup
if ($LASTEXITCODE -ne 0) { throw 'installer build failed' }

$version = (Select-String -Path 'Cargo.toml' -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$dist = Join-Path (Get-Location) 'dist'
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Force $dist | Out-Null

foreach ($name in 'berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe') {
    Copy-Item "target\release\$name" (Join-Path $dist $name) -Force
}
Copy-Item README.md, LICENSE, THIRD_PARTY_NOTICES.md (Join-Path $dist '') -Force
New-Item -ItemType Directory -Force (Join-Path $dist 'docs') | Out-Null
Copy-Item docs\parity-checklist.md, docs\installer.md, docs\providers.md, docs\architecture.md (Join-Path $dist 'docs') -Force

# SHA256SUMS.txt format expected by the updater: "<sha256>  <file name>".
$sums = foreach ($name in 'berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe') {
    $hash = (Get-FileHash (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name"
}
$sums | Set-Content (Join-Path $dist 'SHA256SUMS.txt') -Encoding ASCII

$zipName = "Berlivo-$version-windows-x64.zip"
Compress-Archive -Path (Join-Path $dist '*') -DestinationPath (Join-Path $dist $zipName)
$zipHash = (Get-FileHash (Join-Path $dist $zipName) -Algorithm SHA256).Hash.ToLowerInvariant()
Add-Content (Join-Path $dist 'SHA256SUMS.txt') "$zipHash  $zipName"

Write-Host "Release $version built in dist\:"
Get-ChildItem $dist | Select-Object Name, Length | Format-Table -AutoSize
Write-Host "Upload berlivo-app.exe, berlivo.exe, berlivo-setup.exe, $zipName and SHA256SUMS.txt to the GitHub Release."
