# Builds the per-user Berlivo installer (no admin rights needed).
#
# Usage (from anywhere):
#   powershell -ExecutionPolicy Bypass -File apps\berlivo-installer\build-installer.ps1
#
# The app and CLI must be embedded, so they are built first, then the installer,
# then the three executables are copied to dist\.
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Push-Location $root
try {
    cargo build --release -p berlivo-app -p berlivo
    if ($LASTEXITCODE -ne 0) { throw "building berlivo-app and berlivo failed" }
    cargo build --release -p berlivo-setup
    if ($LASTEXITCODE -ne 0) { throw "building berlivo-setup failed" }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    foreach ($name in 'berlivo-app.exe', 'berlivo.exe', 'berlivo-setup.exe') {
        Copy-Item (Join-Path $root "target\release\$name") (Join-Path $dist $name) -Force
    }
    Write-Host "Release assets written to $dist"
} finally {
    Pop-Location
}
