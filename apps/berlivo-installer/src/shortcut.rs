//! Start Menu and Desktop shortcuts.
//!
//! Shortcuts are `.lnk` files created through the `WScript.Shell` COM object in
//! a hidden PowerShell process: no console window appears, and it avoids
//! hand-rolling the `IShellLink` COM interfaces. Failures are reported to the
//! caller, which treats a missing shortcut as a warning rather than a failed
//! install.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::platform;

pub const SHORTCUT_NAME: &str = "Berlivo.lnk";

/// `<APPDATA>\Microsoft\Windows\Start Menu\Programs\Berlivo.lnk`.
pub fn start_menu_shortcut() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|appdata| {
            appdata
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join(SHORTCUT_NAME)
        })
}

/// `<USERPROFILE>\Desktop\Berlivo.lnk` (best effort; a redirected Desktop is
/// only removed on uninstall).
pub fn desktop_shortcut() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|home| home.join("Desktop").join(SHORTCUT_NAME))
}

/// PowerShell that creates (or replaces) one shortcut.
pub fn shortcut_script(lnk: &Path, target: &Path, working_dir: &Path) -> String {
    let lnk = platform::ps_quote(lnk);
    let target = platform::ps_quote(target);
    let working_dir = platform::ps_quote(working_dir);
    format!(
        "$ErrorActionPreference = 'Stop'\n\
         $shell = New-Object -ComObject WScript.Shell\n\
         $shortcut = $shell.CreateShortcut('{lnk}')\n\
         $shortcut.TargetPath = '{target}'\n\
         $shortcut.WorkingDirectory = '{working_dir}'\n\
         $shortcut.IconLocation = '{target},0'\n\
         $shortcut.Description = 'Berlivo'\n\
         $shortcut.Save()\n"
    )
}

pub fn create_shortcut(lnk: &Path, target: &Path) -> Result<()> {
    if let Some(parent) = lnk.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let working_dir = target.parent().unwrap_or(Path::new("."));
    let status = platform::run_powershell_hidden(&shortcut_script(lnk, target, working_dir))?;
    if !status.success() {
        anyhow::bail!("PowerShell could not create {} ({status})", lnk.display());
    }
    Ok(())
}

/// Remove a shortcut. `Ok(false)` means it was not there.
pub fn remove_shortcut(lnk: &Path) -> std::io::Result<bool> {
    match std::fs::remove_file(lnk) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_targets_the_app_and_quotes_apostrophes() {
        let lnk = Path::new(
            r"C:\Users\O'Brien\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Berlivo.lnk",
        );
        let target = Path::new(r"C:\Users\O'Brien\AppData\Local\Programs\Berlivo\berlivo-app.exe");
        let script = shortcut_script(lnk, target, target.parent().unwrap());
        assert!(
            script.contains(r"C:\Users\O''Brien\AppData\Local\Programs\Berlivo\berlivo-app.exe")
        );
        assert!(script.contains(r"C:\Users\O''Brien\AppData\Roaming"));
        assert!(script.contains("$shortcut.TargetPath ="));
        assert!(script.contains("$shortcut.Save()"));
        assert!(!script.contains("O'Brien'")); // never leave a single quote unescaped
    }

    #[test]
    fn removing_a_missing_shortcut_is_not_an_error() {
        let temp = crate::testutil::TempDir::new("shortcut");
        assert!(!remove_shortcut(&temp.path().join(SHORTCUT_NAME)).expect("remove"));
    }
}
