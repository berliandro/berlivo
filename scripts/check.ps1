$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { throw 'cargo fmt check failed' }
cargo test --workspace
if ($LASTEXITCODE -ne 0) { throw 'cargo test failed' }
cargo clippy --workspace --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { throw 'cargo clippy failed' }
Write-Host 'All checks passed.'
