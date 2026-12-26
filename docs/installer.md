# Berlivo Windows installer

`apps/berlivo-installer` builds `berlivo-setup.exe`, the per-user installer for
Berlivo. It installs silently, never prompts, and never needs administrator
rights: everything it writes lives in the current user's profile and `HKCU`.

## Build order

The installer embeds the app and CLI at compile time, so build them first:

```powershell
cargo build --release -p berlivo-app -p berlivo
cargo build --release -p berlivo-setup
```

`target\release\berlivo-setup.exe` is the installer. It contains
`berlivo-app.exe` and `berlivo.exe`; you only ship the one file.
`scripts\release.ps1` runs tests, both builds, optional Authenticode signing
(app + CLI before the installer so the embedded payloads are signed too),
packaging into `dist\` and the `scripts\verify-release.ps1` gates. See
`docs\release-checklist.md`. The older `build-installer.ps1` helper only runs
the two builds for local testing and does not produce a verified release.

Release `berlivo-app.exe` and `berlivo-setup.exe` are Windows GUI-subsystem
executables with the multi-size `apps\berlivo-app\assets\berlivo.ico` icon and
version metadata embedded by their `build.rs` (via `winresource`). Launching
the app from the Start Menu, taskbar or the silent installer therefore never
opens a console window. When `berlivo-setup.exe` is run from cmd/PowerShell it
attaches to the parent console for `--version`, `--help` and error output; when
double-clicked, errors appear in a native dialog. `berlivo.exe` remains a
console app for its CLI.

If the release binaries are missing (for example a plain `cargo check`), the
build script embeds empty placeholders and prints a `cargo:warning`. The
resulting installer still compiles but refuses to run with:

> release binaries were not embedded; build berlivo-app and berlivo first

## Install

```powershell
.\berlivo-setup.exe                 # silent install, then start Berlivo
.\berlivo-setup.exe --silent        # same, without informational output (--quiet works too)
.\berlivo-setup.exe --no-launch     # do not start Berlivo afterwards
.\berlivo-setup.exe --dir D:\Apps\Berlivo
.\berlivo-setup.exe --desktop       # also create a Desktop shortcut
```

What the install does:

1. Resolves the install directory: `--dir`, then `BERLIVO_INSTALL_DIR`, then
   `%LOCALAPPDATA%\Programs\Berlivo`, and creates it.
2. If `berlivo-app.exe` from that directory is running, asks it to quit via
   `berlivo.exe quit`, waits briefly, then replaces the files with short
   retries. Locked files produce a clear error, never a panic.
3. Writes `berlivo-app.exe`, `berlivo.exe` and a copy of itself as
   `berlivo-setup.exe` (used later for uninstall).
4. Appends the directory to the user `PATH` (`HKCU\Environment`, keeping the
   existing value and its `REG_SZ`/`REG_EXPAND_SZ` type, case-insensitive
   duplicate check) and broadcasts `WM_SETTINGCHANGE`.
5. Writes the Add/Remove Programs entry under
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Berlivo`.
6. Creates `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Berlivo.lnk`
   through a hidden PowerShell `WScript.Shell` call (no console window).
7. Starts `berlivo-app.exe` detached unless `--no-launch` is given.

A freshly opened terminal picks up the new `PATH`; already running shells and
apps do not.

## Uninstall

```powershell
.\berlivo-setup.exe --uninstall
.\berlivo-setup.exe --uninstall --silent   # QuietUninstallString
.\berlivo-setup.exe --uninstall --purge    # also delete user data
```

Uninstall asks the app to quit, removes the Start Menu and Desktop shortcuts,
the `Run` value `Berlivo`, the uninstall registry entry and the install
directory from the user `PATH`, deletes the three executables plus any stale
`*.old` / `*.new` backup artifacts (the running setup schedules its own
deletion through a hidden `cmd`), and removes the directory when empty. User
data in `%APPDATA%\Berlivo` and `%LOCALAPPDATA%\Berlivo` is kept unless
`--purge` is passed.

## Testing without touching the machine

`--dry-run` writes the embedded files into `--dir` but skips `PATH`, registry,
shortcuts, launching and user-data deletion. Always pass a scratch `--dir`:
the dry run still writes (and, with `--uninstall`, deletes) files inside the
resolved directory.

```powershell
.\berlivo-setup.exe --dir $env:TEMP\Berlivo-test --no-launch --dry-run
.\berlivo-setup.exe --uninstall --dir $env:TEMP\Berlivo-test --dry-run --purge
```

`cargo test -p berlivo-setup` uses this mode for its integration test. When the
release binaries were not embedded, the integration test reports a skip.

## Why there is no UAC prompt

UAC only appears when a process asks for administrator rights. `berlivo-setup`
writes exclusively to:

- `%LOCALAPPDATA%\Programs\Berlivo` (install files)
- `HKCU\Environment` (user `PATH`)
- `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Berlivo`
- `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (only removed)
- `%APPDATA%\Microsoft\Windows\Start Menu\Programs` and the Desktop

All of these are owned by the current user, so the installer runs with the
default (standard) token and Windows never shows the consent dialog. The
machine-wide `PATH` and `HKLM` are never modified.
