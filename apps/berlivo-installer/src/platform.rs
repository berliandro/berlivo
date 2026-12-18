//! Thin process helpers shared by the installer.
//!
//! Child processes are started without a console window so a silent install
//! never flashes a terminal, and the app is launched detached so the installer
//! can exit immediately.

use std::path::Path;
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result};

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
pub const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Hide the console window of a child process (no-op off Windows).
pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

/// Run a program hidden and wait for it.
pub fn run_hidden(exe: &Path, args: &[&str]) -> Result<ExitStatus> {
    let mut command = Command::new(exe);
    command.args(args);
    hide_console(&mut command);
    command
        .status()
        .with_context(|| format!("running {}", exe.display()))
}

/// Run a PowerShell snippet hidden and wait for it.
pub fn run_powershell_hidden(script: &str) -> Result<ExitStatus> {
    #[cfg(windows)]
    {
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ]);
        hide_console(&mut command);
        command.status().context("running PowerShell")
    }
    #[cfg(not(windows))]
    {
        let _ = script;
        anyhow::bail!("PowerShell helpers are only used on Windows")
    }
}

/// Start a program without inheriting the installer's console and without
/// waiting for it.
pub fn launch_detached(exe: &Path) -> Result<()> {
    let mut command = Command::new(exe);
    if let Some(parent) = exe.parent() {
        command.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(DETACHED_PROCESS);
    }
    command
        .spawn()
        .with_context(|| format!("starting {}", exe.display()))?;
    Ok(())
}

/// Quote a path for a single-quoted PowerShell string.
pub fn ps_quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_quoting_doubles_apostrophes() {
        assert_eq!(
            ps_quote(Path::new(r"C:\It's here\Berlivo.lnk")),
            r"C:\It''s here\Berlivo.lnk"
        );
        assert_eq!(
            ps_quote(Path::new(r"C:\plain\Berlivo")),
            r"C:\plain\Berlivo"
        );
    }
}
