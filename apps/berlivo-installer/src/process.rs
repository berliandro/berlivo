//! Best-effort control of a running Berlivo before its files are replaced.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::platform;

/// Whether `berlivo-app.exe` from exactly `dir` is running. PowerShell reads
/// each process path so a copy running elsewhere is left alone; any failure is
/// reported as "not running" and the install continues.
pub fn is_app_running_from(dir: &Path) -> bool {
    #[cfg(windows)]
    {
        platform::run_powershell_hidden(&running_from_script(&dir.join(crate::APP_EXE)))
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        false
    }
}

/// Ask the running app (if any) to quit, then wait briefly for it to release
/// its executable. Never fails: the file replacement below retries anyway.
pub fn quit_running_app(dir: &Path, wait: Duration) {
    // Nothing to stop on a fresh install; avoids paying for a PowerShell call.
    if !dir.join(crate::APP_EXE).exists() {
        return;
    }
    if !is_app_running_from(dir) {
        return;
    }
    let cli = dir.join(crate::CLI_EXE);
    if cli.exists() {
        run_quit_cli(&cli);
    }
    std::thread::sleep(wait);
}

fn run_quit_cli(cli: &Path) {
    let mut command = std::process::Command::new(cli);
    command.arg("quit");
    platform::hide_console(&mut command);
    let Ok(mut child) = command.spawn() else {
        return;
    };
    // The CLI talks to the app's local API; do not let a hung app hang setup.
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Start the installed app detached so setup can exit immediately.
pub fn launch_app(exe: &Path) -> Result<()> {
    platform::launch_detached(exe)
}

/// PowerShell that exits 0 only when the app at `target` is running.
pub fn running_from_script(target: &Path) -> String {
    let target = platform::ps_quote(target);
    format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$target = [IO.Path]::GetFullPath('{target}')
$found = $false
foreach ($process in @(Get-Process -Name 'berlivo-app' -ErrorAction SilentlyContinue)) {{
  try {{
    if ($process.Path -and ([IO.Path]::GetFullPath($process.Path) -ieq $target)) {{ $found = $true }}
  }} catch {{ }}
}}
if ($found) {{ exit 0 }} else {{ exit 1 }}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_check_script_quotes_the_target() {
        let script = running_from_script(Path::new(r"C:\It's here\berlivo-app.exe"));
        assert!(script.contains(r"C:\It''s here\berlivo-app.exe"));
        assert!(script.contains("Get-Process -Name 'berlivo-app'"));
        assert!(script.contains("exit 0"));
    }
}
