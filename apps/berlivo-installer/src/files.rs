//! File placement that tolerates a still-running app holding locks.
//!
//! Executables are written to a sibling temporary file first and swapped in, so
//! a failed replacement never leaves a truncated executable behind. Locked
//! files are retried briefly (the app was asked to quit first) and then reported
//! as a clear error instead of a panic.

use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};

pub const REPLACE_ATTEMPTS: u32 = 30;
pub const REPLACE_DELAY: Duration = Duration::from_millis(100);

/// Write `bytes` to `target`, replacing a locked file with retries.
pub fn write_with_retry(target: &Path, bytes: &[u8], attempts: u32, delay: Duration) -> Result<()> {
    if bytes.is_empty() {
        bail!("refusing to write an empty payload to {}", target.display());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let temporary = target.with_extension("new");
    std::fs::write(&temporary, bytes)
        .with_context(|| format!("writing {}", temporary.display()))?;
    let mut last_error = None;
    for _ in 0..attempts.max(1) {
        match replace_file(&temporary, target) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last_error = Some(error);
                std::thread::sleep(delay);
            }
        }
    }
    let _ = std::fs::remove_file(&temporary);
    Err(last_error.unwrap_or_else(|| std::io::Error::other("file replacement failed")))
        .with_context(|| {
            format!(
                "could not replace {}; close Berlivo and run the installer again",
                target.display()
            )
        })
}

fn replace_file(temporary: &Path, target: &Path) -> std::io::Result<()> {
    if !target.exists() {
        return std::fs::rename(temporary, target);
    }
    let backup = target.with_extension("old");
    let _ = std::fs::remove_file(&backup);
    std::fs::rename(target, &backup)?;
    match std::fs::rename(temporary, target) {
        Ok(()) => {
            let _ = std::fs::remove_file(&backup);
            Ok(())
        }
        Err(error) => {
            let _ = std::fs::rename(&backup, target);
            Err(error)
        }
    }
}

/// Delete a file with retries. `Ok(false)` means it was already gone.
pub fn remove_with_retry(path: &Path, attempts: u32, delay: Duration) -> Result<bool> {
    let mut last_error = None;
    for _ in 0..attempts.max(1) {
        match std::fs::remove_file(path) {
            Ok(()) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => {
                last_error = Some(error);
                std::thread::sleep(delay);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| std::io::Error::other("file removal failed")))
        .with_context(|| format!("could not delete {}", path.display()))
}

/// Copy the running installer next to the installed binaries so
/// `--uninstall` keeps working later. Returns `false` when the installer is
/// already running from that location (nothing to copy).
pub fn copy_current_exe(target: &Path) -> Result<bool> {
    let current = std::env::current_exe().context("resolving the running installer executable")?;
    if same_file_path(&current, target) {
        return Ok(false);
    }
    let bytes =
        std::fs::read(&current).with_context(|| format!("reading {}", current.display()))?;
    write_with_retry(target, &bytes, REPLACE_ATTEMPTS, REPLACE_DELAY)?;
    Ok(true)
}

/// Compare two paths the way Windows does (canonical when possible, then
/// case-insensitive).
pub fn same_file_path(a: &Path, b: &Path) -> bool {
    let (a, b) = (path_key(a), path_key(b));
    #[cfg(windows)]
    {
        a.eq_ignore_ascii_case(&b)
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn path_key(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| {
        let parent = path
            .parent()
            .and_then(|parent| std::fs::canonicalize(parent).ok())
            .unwrap_or_default();
        parent.join(path.file_name().unwrap_or_default())
    });
    resolved.to_string_lossy().replace('/', "\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::time::Duration;

    const FAST: Duration = Duration::from_millis(1);

    #[test]
    fn writes_and_replaces_executables() {
        let temp = TempDir::new("files");
        let target = temp.path().join("berlivo-app.exe");
        write_with_retry(&target, b"first", 3, FAST).expect("first write");
        assert_eq!(std::fs::read(&target).expect("read"), b"first");
        write_with_retry(&target, b"second", 3, FAST).expect("second write");
        assert_eq!(std::fs::read(&target).expect("read"), b"second");
        assert!(!target.with_extension("new").exists());
        assert!(!target.with_extension("old").exists());
    }

    #[test]
    fn refuses_empty_payloads() {
        let temp = TempDir::new("empty");
        let target = temp.path().join("berlivo.exe");
        let error = write_with_retry(&target, b"", 3, FAST).expect_err("must fail");
        assert!(error.to_string().contains("empty payload"));
        assert!(!target.exists());
    }

    #[test]
    fn removes_files_and_reports_missing_ones() {
        let temp = TempDir::new("remove");
        let target = temp.path().join("berlivo.exe");
        std::fs::write(&target, b"x").expect("write");
        assert!(remove_with_retry(&target, 3, FAST).expect("remove"));
        assert!(!target.exists());
        assert!(!remove_with_retry(&target, 3, FAST).expect("already gone"));
    }

    #[test]
    fn compares_paths_case_insensitively_on_windows() {
        let temp = TempDir::new("paths");
        let file = temp.path().join("Berlivo.exe");
        std::fs::write(&file, b"x").expect("write");
        assert!(same_file_path(&file, &file));
        if cfg!(windows) {
            let upper = temp.path().join("BERLIVO.EXE");
            assert!(same_file_path(&file, &upper));
        }
    }
}
