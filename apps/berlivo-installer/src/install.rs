//! The install flow: files first, then per-user integration, then launch.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};

use crate::payload::Payloads;
use crate::{files, process, registry, shortcut, Reporter, APP_EXE, CLI_EXE, SETUP_EXE, VERSION};

#[derive(Clone, Debug)]
pub struct InstallOptions {
    pub dir: PathBuf,
    pub dry_run: bool,
    pub no_launch: bool,
    pub desktop: bool,
    pub quiet: bool,
    /// Copy the running installer to `<dir>\berlivo-setup.exe` for later
    /// uninstall (tests turn this off to avoid copying the test executable).
    pub copy_setup: bool,
}

pub fn install(options: &InstallOptions) -> Result<()> {
    install_with_payloads(options, Payloads::embedded())
}

/// Install with explicit payloads so tests can use small fake binaries and
/// never depend on the release build having happened.
pub fn install_with_payloads(options: &InstallOptions, payloads: Payloads<'_>) -> Result<()> {
    payloads.validate()?;
    let reporter = Reporter::new(options.quiet);
    let dir = &options.dir;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    reporter.info(format!(
        "Installing Berlivo {VERSION} into {}",
        dir.display()
    ));

    if !options.dry_run {
        // A previous copy may still hold berlivo-app.exe open. Ask it to quit
        // first; a stuck process is handled by the replacement retries below.
        process::quit_running_app(dir, Duration::from_millis(1200));
    }

    files::write_with_retry(
        &dir.join(APP_EXE),
        payloads.app,
        files::REPLACE_ATTEMPTS,
        files::REPLACE_DELAY,
    )
    .context("installing berlivo-app.exe")?;
    files::write_with_retry(
        &dir.join(CLI_EXE),
        payloads.cli,
        files::REPLACE_ATTEMPTS,
        files::REPLACE_DELAY,
    )
    .context("installing berlivo.exe")?;

    if options.copy_setup {
        match files::copy_current_exe(&dir.join(SETUP_EXE)) {
            Ok(true) => reporter.info("Saved berlivo-setup.exe for later uninstall"),
            Ok(false) => {} // already running from the install directory
            Err(error) => return Err(error).context("saving the installer for later uninstall"),
        }
    }

    // Sweep leftovers from earlier installs/updates: `*.old`, `*.new` and
    // `*.old.exe` backups (for example a self-update helper that was still
    // running when it renamed berlivo.exe aside). Best effort, never fatal.
    let mut warnings = Vec::new();
    let stale_failures = files::cleanup_stale_artifacts(dir, 5, files::REPLACE_DELAY);
    if !stale_failures.is_empty() {
        warnings.push(format!(
            "could not delete stale backups: {}",
            stale_failures.join(", ")
        ));
    }

    if options.dry_run {
        for warning in warnings {
            reporter.warn(warning);
        }
        reporter.info("Dry run: skipped PATH, registry, shortcuts and launch");
        return Ok(());
    }

    let path_changed = registry::add_to_user_path(dir).context("updating the user PATH")?;
    reporter.info(if path_changed {
        "Added the install directory to the user PATH"
    } else {
        "The install directory is already on the user PATH"
    });

    let size_kb = registry::estimate_size_kb(installed_sizes(dir));
    registry::write_uninstall_entry(&registry::UninstallEntry::new(dir, VERSION, Some(size_kb)))
        .context("writing the uninstall registry entry")?;
    match shortcut::start_menu_shortcut() {
        Some(lnk) => {
            if let Err(error) = shortcut::create_shortcut(&lnk, &dir.join(APP_EXE)) {
                warnings.push(format!("Start Menu shortcut: {error:#}"));
            }
        }
        None => warnings.push("Start Menu shortcut: APPDATA is not set".to_owned()),
    }
    if options.desktop {
        match shortcut::desktop_shortcut() {
            Some(lnk) => {
                if let Err(error) = shortcut::create_shortcut(&lnk, &dir.join(APP_EXE)) {
                    warnings.push(format!("Desktop shortcut: {error:#}"));
                }
            }
            None => warnings.push("Desktop shortcut: USERPROFILE is not set".to_owned()),
        }
    }

    if !options.no_launch {
        if let Err(error) = process::launch_app(&dir.join(APP_EXE)) {
            warnings.push(format!("launching Berlivo: {error:#}"));
        }
    }
    for warning in warnings {
        reporter.warn(warning);
    }
    reporter.info("Berlivo is installed.");
    Ok(())
}

fn installed_sizes(dir: &Path) -> Vec<u64> {
    [APP_EXE, CLI_EXE, SETUP_EXE]
        .iter()
        .filter_map(|name| std::fs::metadata(dir.join(name)).ok())
        .map(|metadata| metadata.len())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn options(dir: PathBuf) -> InstallOptions {
        InstallOptions {
            dir,
            dry_run: true,
            no_launch: true,
            desktop: false,
            quiet: true,
            copy_setup: false,
        }
    }

    #[test]
    fn dry_run_writes_the_payloads_and_skips_machine_changes() {
        let temp = TempDir::new("install");
        let dir = temp.path().join("Berlivo");
        install_with_payloads(
            &options(dir.clone()),
            Payloads {
                app: b"app-binary",
                cli: b"cli-binary",
            },
        )
        .expect("install");
        assert_eq!(
            std::fs::read(dir.join(APP_EXE)).expect("app"),
            b"app-binary"
        );
        assert_eq!(
            std::fs::read(dir.join(CLI_EXE)).expect("cli"),
            b"cli-binary"
        );
        assert!(!dir.join(SETUP_EXE).exists());
    }

    #[test]
    fn install_refuses_placeholder_payloads_before_writing_anything() {
        let temp = TempDir::new("placeholder");
        let dir = temp.path().join("Berlivo");
        let error = install_with_payloads(
            &options(dir.clone()),
            Payloads {
                app: b"",
                cli: b"cli-binary",
            },
        )
        .expect_err("must fail");
        assert!(error
            .to_string()
            .contains("release binaries were not embedded"));
        assert!(!dir.exists());
    }

    #[test]
    fn dry_run_install_cleans_stale_backup_artifacts() {
        let temp = TempDir::new("install-stale");
        let dir = temp.path().join("Berlivo");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("berlivo-app.old.exe"), b"old").expect("old app");
        std::fs::write(dir.join("berlivo.old.exe"), b"old").expect("old cli");
        std::fs::write(dir.join("berlivo.new"), b"tmp").expect("new cli");
        std::fs::write(dir.join("notes.txt"), b"keep").expect("keep");
        install_with_payloads(
            &options(dir.clone()),
            Payloads {
                app: b"app-binary",
                cli: b"cli-binary",
            },
        )
        .expect("install");
        assert!(!dir.join("berlivo-app.old.exe").exists());
        assert!(!dir.join("berlivo.old.exe").exists());
        assert!(!dir.join("berlivo.new").exists());
        assert!(dir.join("notes.txt").exists());
        assert_eq!(
            std::fs::read(dir.join(APP_EXE)).expect("app"),
            b"app-binary"
        );
    }

    #[test]
    fn installed_sizes_only_counts_existing_files() {
        let temp = TempDir::new("sizes");
        std::fs::write(temp.path().join(APP_EXE), b"1234").expect("app");
        assert_eq!(installed_sizes(temp.path()), vec![4]);
    }
}
