$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

# Cargo writes progress/warnings to stderr. Windows PowerShell 5 turns native
# stderr into a terminating NativeCommandError when $ErrorActionPreference is
# 'Stop', so run cargo through cmd /c and check the exit code ourselves.
& cmd /c "cargo fmt --all -- --check"
if ($LASTEXITCODE -ne 0) { throw 'cargo fmt check failed' }

& cmd /c "cargo test --workspace"
if ($LASTEXITCODE -ne 0) { throw 'cargo test failed' }

& cmd /c "cargo clippy --workspace --all-targets -- -D warnings"
if ($LASTEXITCODE -ne 0) { throw 'cargo clippy failed' }

Write-Host 'All checks passed.'
