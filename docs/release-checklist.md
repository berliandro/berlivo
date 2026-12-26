# Berlivo release checklist

Run this list for every GitHub release. Commands are Windows PowerShell 5.1
compatible; cargo is always invoked through `cmd /c` because PowerShell turns
cargo's stderr output into a terminating `NativeCommandError` when
`$ErrorActionPreference = 'Stop'`.

## 1. Pre-release

- [ ] Bump `version` in the workspace `Cargo.toml` (all crates inherit it); let
      the next build refresh `Cargo.lock`.
- [ ] Update `README.md` "Current status", `CHANGELOG.md`, and the evidence
      snapshot in `docs/parity-checklist.md` (real asset sizes, verified items).
- [ ] Update `docs/architecture.md`, `docs/design/DESIGN.md` and
      `docs/design/PRODUCT.md` when behavior or geometry changed.
- [ ] Run the dependency audit: `cargo audit` (see `docs/security.md`; exits 0
      with `.cargo/audit.toml`, remaining warnings are unmaintained-informational).
- [ ] Run the interactive desktop QA from `scripts\qa\` against the new
      release build (`winstate-qa.ps1`, `tray-qa.ps1`, `a11y-qa.ps1`,
      `perf-qa.ps1`; see `scripts\qa\README.md`).
- [ ] Run all checks:

      powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1

      (equivalent to `cargo fmt --all -- --check`,
      `cargo test --workspace`,
      `cargo clippy --workspace --all-targets -- -D warnings`).
- [ ] Confirm `git status` has no unintended changes; leave unrelated
      working-tree leftovers alone unless the user approved cleanup.
- [ ] Decide signing: if a certificate is available configure
      `BERLIVO_SIGN_THUMBPRINT` (or `BERLIVO_SIGN_CERT` +
      `BERLIVO_SIGN_PASSWORD`) and pass `-RequireSigning`. Otherwise release
      unsigned and keep the SmartScreen note in the release text.

## 2. Build, sign and package

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1 -RequireSigning
# omit -RequireSigning (or the whole switch) when no certificate is configured
```

The script runs, in order:

1. `cargo test --workspace` (skip with `-SkipTests` only for a re-package of an
   already-tested tree).
2. `cargo build --release -p berlivo-app -p berlivo`.
3. When signing is configured, Authenticode-signs `target\release\berlivo-app.exe`
   and `target\release\berlivo.exe` **before** the installer is built, so the
   installer embeds signed payloads.
4. `cargo build --release -p berlivo-setup` (embeds the app + CLI).
5. When signing is configured, Authenticode-signs `berlivo-setup.exe`.
6. Copies the three executables, `README.md`, `LICENSE`,
   `THIRD_PARTY_NOTICES.md`, `CHANGELOG.md` and
   `docs\{parity-checklist,installer,providers,architecture,security,release-checklist}.md`
   into `dist\`, writes `SHA256SUMS.txt` (`<sha256>  <file>` lowercase, ASCII,
   no BOM), builds `Berlivo-<version>-windows-x64.zip`, and appends the zip
   digest to `SHA256SUMS.txt`.
7. Runs `scripts\verify-release.ps1` and fails the release when any gate fails.

`dist\` is git-ignored. The five published assets are `berlivo-app.exe`,
`berlivo.exe`, `berlivo-setup.exe`, `Berlivo-<version>-windows-x64.zip` and
`SHA256SUMS.txt`.

## 3. Post-build gates (`scripts\verify-release.ps1`)

Run standalone at any time:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release.ps1 -DistDir dist -Version <version>
# add -RequireSigned after signing
```

- [ ] All five assets exist (no extras are required, none may be missing).
- [ ] PE subsystem: `berlivo-app.exe` = 2 (GUI), `berlivo-setup.exe` = 2 (GUI),
      `berlivo.exe` = 3 (console).
- [ ] PE resources: app and setup embed an icon group (RT_ICON ≥ 4 sizes +
      RT_GROUP_ICON) and RT_VERSION; the CLI is a plain console binary.
- [ ] Version metadata on app and setup: FileVersion/ProductVersion = workspace
      version, ProductName `Berlivo`, CompanyName `Berliandro`,
      OriginalFilename `berlivo-app.exe` / `berlivo-setup.exe`,
      FileDescription `Berlivo - cloud voice-to-text` / `Berlivo Setup`.
- [ ] `SHA256SUMS.txt` has exactly four entries (app, CLI, setup, zip), all
      matching the files on disk, and does not list itself.
- [ ] The zip contains the three executables, docs and notices; its exe bytes
      match `dist\` and its own `SHA256SUMS.txt` copy lists the current exe
      digests.
- [ ] Authenticode: every exe reports `Valid` with an RFC 3161 timestamp when
      signing is configured; otherwise the script prints the unsigned status
      and the SmartScreen warning.

## 4. Code signing readiness

Signing is optional and never stored in the repository.

| Setting | Meaning |
| --- | --- |
| `BERLIVO_SIGN_THUMBPRINT` / `-SignThumbprint` | SHA-1 thumbprint of a code-signing certificate in `Cert:\CurrentUser\My` (preferred; no password on disk). |
| `BERLIVO_SIGN_CERT` / `-SignCertFile` | Path to a `.pfx`; use with `BERLIVO_SIGN_PASSWORD` / `-SignCertPassword`. |
| `BERLIVO_SIGNTOOL` / `-SignTool` | Explicit `signtool.exe`; otherwise PATH, then the newest x64 `signtool.exe` under `%ProgramFiles(x86)%\Windows Kits\10\bin`. |
| `BERLIVO_TIMESTAMP_URL` / `-TimestampUrl` | RFC 3161 timestamp server (default `http://timestamp.digicert.com`). |

The signing command follows Microsoft's current SignTool guidance:
`signtool sign /fd SHA256 /tr <url> /td SHA256 /sha1 <thumbprint> /d "Berlivo <version>" <file>`
(`/f` + `/p` instead of `/sha1` for a PFX). After each file the script checks
`Get-AuthenticodeSignature`: `Status` must be `Valid`, a signer certificate
must be present and `TimeStamperCertificate` must be non-null. Any failure
stops the release.

**Current state:** no code-signing certificate is available in this repository
or on the build machine, so published releases are unsigned and Windows
SmartScreen may show "Windows protected your PC" until the app gains
reputation or is signed. The zip file itself is not Authenticode-signed; only
the three executables are.

To verify a signed build manually:

```powershell
Get-AuthenticodeSignature dist\berlivo-app.exe, dist\berlivo.exe, dist\berlivo-setup.exe |
    Format-Table Path, Status, @{ n='Signer'; e={ $_.SignerCertificate.Subject } },
                 @{ n='Timestamp'; e={ $_.TimeStamperCertificate.Subject } }
```

Never add a self-signed or test certificate to the trusted root for testing
the release path; a self-signed test cert signs successfully but
`Get-AuthenticodeSignature` reports `UnknownError` and the release gate
correctly refuses it.

## 5. Publish

- [ ] Commit the release (`Berlivo X.Y.Z: <summary>`), tag `vX.Y.Z`, push
      `main` and the tag.
- [ ] Create the GitHub release with the five assets:

      gh release create vX.Y.Z dist\berlivo-app.exe dist\berlivo.exe dist\berlivo-setup.exe `
          "dist\Berlivo-X.Y.Z-windows-x64.zip" dist\SHA256SUMS.txt `
          --title "Berlivo X.Y.Z" --notes-file <notes.md>

- [ ] Optional: generate a CycloneDX SBOM (`scripts\generate-sbom.ps1 -Out
      sbom.cdx.json`) and attach it to the release notes or CI artifact.
- [ ] Verify the uploaded digests with `gh release view vX.Y.Z` (GitHub shows
      `sha256:` digests per asset) and compare them with the local
      `Get-FileHash` values in `dist\SHA256SUMS.txt`. `gh release list` must
      show the release as Latest.
- [ ] Wait for the GitHub API/Atom feed to pick up the new tag (usually
      seconds), then run the live updater test:

      cmd /c "cargo test -p berlivo-core --test live_updates -- --ignored --nocapture"

      Retry once if the API/Atom cache lags.
- [ ] End-to-end in-app update: install the previous release's setup, launch it
      on About (e.g. `BERLIVO_START_PANE=about` with a scratch `BERLIVO_HOME`),
      click **Install & restart** after the check shows the new version, then
      verify the installed app/CLI report the new version, the new process runs
      from the install dir, and `local\updates` no longer holds the staged
      folder. Re-run the new setup once to refresh the installed uninstaller
      copy/DisplayVersion and sweep any old-helper `*.old.exe` left by a
      pre-0.6.0 updater.
- [ ] Download at least `berlivo-setup.exe` and `SHA256SUMS.txt` from the
      release page and verify the digest locally.
- [ ] Install/upgrade check: run the new `berlivo-setup.exe` over the previous
      installed version, confirm `%LOCALAPPDATA%\Programs\Berlivo` contains only
      `berlivo-app.exe`, `berlivo.exe`, `berlivo-setup.exe` (no `*.old.exe` or
      `*.old` backups), `berlivo-setup --version` matches, the Start Menu
      shortcut icon resolves to `berlivo-app.exe,0`, and the app starts without
      a console window.
- [ ] Record the verified release in `README.md`, `CHANGELOG.md` and
      `docs/parity-checklist.md`.

## 6. If a gate or publish step fails

- Do not upload or retag over a failed build. Fix the cause and re-run
  `scripts\release.ps1` (the script recreates `dist\`).
- If `gh release create` fails midway, delete the draft/release first
  (`gh release delete vX.Y.Z --yes`) after confirming no asset was shared, then
  recreate it.
- If a digest mismatch is found after publishing, mark the release as a
  prerelease / remove the bad asset immediately and publish a fixed patch
  release; the updater refuses mismatched checksums, so installed copies will
  not swap to a bad binary.
