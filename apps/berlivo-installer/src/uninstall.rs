//! The uninstall flow: stop the app, undo per-user integration, delete files.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;

use crate::{files, process, registry, shortcut, Reporter, APP_EXE, CLI_EXE, SETUP_EXE};

#[derive(Clone, Debug)]
pub struct UninstallOptions {
    pub dir: PathBuf,
    pub purge: bool,
    pub dry_run: bool,
    pub quiet: bool,
}

pub fn uninstall(options: &UninstallOptions) -> Result<()> {
    let reporter = Reporter::new(options.quiet);
    let dir = &options.dir;
    reporter.info(format!("Uninstalling Berlivo from {}", dir.display()));

    if !options.dry_run {
        process::quit_running_app(dir, Duration::from_millis(1200));
    }

    if options.dry_run {
        reporter.info("Dry run: skipped PATH, registry and shortcuts");
    } else {
        remove_shortcuts(&reporter);
        registry::remove_run_value()?;
        registry::remove_uninstall_entry()?;
        if registry::remove_from_user_path(dir)? {
            reporter.info("Removed the install directory from the user PATH");
        }
    }

    // Delete the installed executables. Collect failures so one locked file
    // does not leave the others behind.
    let mut failures = Vec::new();
    for name in files::cleanup_stale_artifacts(dir, 20, Duration::from_millis(100)) {
        failures.push(format!("{name}: could not delete stale backup"));
    }
    for name in [APP_EXE, CLI_EXE] {
        if let Err(error) =
            files::remove_with_retry(&dir.join(name), 20, Duration::from_millis(100))
        {
            failures.push(format!("{name}: {error:#}"));
        }
    }

    let setup = dir.join(SETUP_EXE);
    let running_setup = std::env::current_exe()
        .ok()
        .is_some_and(|current| files::same_file_path(&current, &setup));
    if running_setup {
        schedule_self_delete(&setup)?;
        reporter.info("berlivo-setup.exe will delete itself in a few seconds");
    } else if let Err(error) = files::remove_with_retry(&setup, 20, Duration::from_millis(100)) {
        failures.push(format!("{SETUP_EXE}: {error:#}"));
    }

    if !failures.is_empty() {
        anyhow::bail!(
            "could not delete every installed file (close Berlivo and retry): {}",
            failures.join("; ")
        );
    }

    // Only succeeds when nothing else (logs, user files) is left inside.
    let _ = std::fs::remove_dir(dir);

    if options.purge {
        if options.dry_run {
            reporter.info(
                "Dry run: would delete user data under %APPDATA%\\Berlivo and %LOCALAPPDATA%\\Berlivo",
            );
        } else {
            purge_user_data(&reporter)?;
        }
    }
    reporter.info("Berlivo is uninstalled.");
    Ok(())
}

fn remove_shortcuts(reporter: &Reporter) {
    for lnk in [
        shortcut::start_menu_shortcut(),
        shortcut::desktop_shortcut(),
    ]
    .into_iter()
    .flatten()
    {
        match shortcut::remove_shortcut(&lnk) {
            Ok(true) => reporter.info(format!("Removed {}", lnk.display())),
            Ok(false) => {}
            Err(error) => reporter.warn(format!("could not remove {}: {error}", lnk.display())),
        }
    }
}

/// Delete the roaming and local application data directories (`--purge`).
pub fn purge_user_data(reporter: &Reporter) -> Result<()> {
    let paths = berlivo_core::paths::AppPaths::discover()?;
    for dir in [&paths.data_dir, &paths.local_dir] {
        match remove_dir_if_present(dir) {
            Ok(true) => reporter.info(format!("Deleted {}", dir.display())),
            Ok(false) => {}
            Err(error) => reporter.warn(format!("could not delete {}: {error}", dir.display())),
        }
    }
    Ok(())
}

/// Remove a directory tree. `Ok(false)` means it did not exist.
pub fn remove_dir_if_present(dir: &Path) -> std::io::Result<bool> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// A running executable cannot delete itself; let a hidden shell do it after
/// this process exits.
fn schedule_self_delete(path: &Path) -> Result<()> {
    let mut command = std::process::Command::new("cmd.exe");
    let dir = path.parent().unwrap_or(Path::new("."));
    let command_line = format!(
        "ping 127.0.0.1 -n 3 >NUL & del /f /q \"{}\" & rmdir \"{}\" 2>NUL",
        path.display(),
        dir.display()
    );
    // Pass the command line verbatim: the default Rust argument quoting escapes
    // the embedded quotes as \" which cmd.exe does not understand, so the
    // delayed delete silently did nothing.
    command.arg("/C");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(&command_line);
    }
    #[cfg(not(windows))]
    {
        command.arg(&command_line);
    }
    crate::platform::hide_console(&mut command);
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| anyhow::anyhow!("scheduling self-delete: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn dry_run_uninstall_deletes_files_and_the_empty_directory() {
        let temp = TempDir::new("uninstall");
        let dir = temp.path().join("Berlivo");
        std::fs::create_dir_all(&dir).expect("dir");
        for name in [APP_EXE, CLI_EXE, SETUP_EXE] {
            std::fs::write(dir.join(name), b"binary").expect("write");
        }
        uninstall(&UninstallOptions {
            dir: dir.clone(),
            purge: true,
            dry_run: true,
            quiet: true,
        })
        .expect("uninstall");
        assert!(!dir.exists());
    }

    #[test]
    fn dry_run_uninstall_removes_stale_backups_too() {
        let temp = TempDir::new("uninstall-stale");
        let dir = temp.path().join("Berlivo");
        std::fs::create_dir_all(&dir).expect("dir");
        for name in [
            APP_EXE,
            CLI_EXE,
            SETUP_EXE,
            "berlivo-app.old.exe",
            "berlivo.old.exe",
            "berlivo-app.old",
        ] {
            std::fs::write(dir.join(name), b"binary").expect("write");
        }
        uninstall(&UninstallOptions {
            dir: dir.clone(),
            purge: false,
            dry_run: true,
            quiet: true,
        })
        .expect("uninstall");
        assert!(!dir.exists());
    }

    #[test]
    fn uninstall_tolerates_a_partly_removed_install() {
        let temp = TempDir::new("partial");
        let dir = temp.path().join("Berlivo");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join(APP_EXE), b"binary").expect("write");
        uninstall(&UninstallOptions {
            dir: dir.clone(),
            purge: false,
            dry_run: true,
            quiet: true,
        })
        .expect("uninstall");
        assert!(!dir.exists());
    }

    #[cfg(windows)]
    #[test]
    fn scheduled_self_delete_removes_the_setup_and_empty_directory() {
        let temp = TempDir::new("selfdelete");
        let dir = temp.path().join("Berlivo");
        std::fs::create_dir_all(&dir).expect("dir");
        let setup = dir.join(SETUP_EXE);
        std::fs::write(&setup, b"running-installer-image").expect("write");
        schedule_self_delete(&setup).expect("schedule");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while (setup.exists() || dir.exists()) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!setup.exists(), "setup should delete itself after exit");
        assert!(!dir.exists(), "empty install directory should be removed");
    }

    #[test]
    fn remove_dir_if_present_reports_whether_it_removed_anything() {
        let temp = TempDir::new("purge");
        let dir = temp.path().join("data");
        std::fs::create_dir_all(dir.join("nested")).expect("dir");
        std::fs::write(dir.join("nested").join("file"), b"x").expect("write");
        assert!(remove_dir_if_present(&dir).expect("remove"));
        assert!(!remove_dir_if_present(&dir).expect("already gone"));
    }
}
