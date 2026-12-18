//! Berlivo's silent, per-user Windows installer.
//!
//! Everything lives under `%LOCALAPPDATA%` and `HKCU`, so installing,
//! updating and uninstalling never needs elevation (no UAC prompt). The
//! installer embeds `berlivo-app.exe` and `berlivo.exe` at compile time, writes
//! them next to a copy of itself, adds the install directory to the user PATH,
//! registers an Add/Remove Programs entry and creates a Start Menu shortcut.
//!
//! `--dry-run` writes the embedded files into `--dir` but skips PATH, registry,
//! shortcuts and launching, so tests can exercise the installer without
//! touching the real machine.

use std::path::PathBuf;

pub mod cli;
pub mod files;
pub mod install;
pub mod path_env;
pub mod payload;
pub mod platform;
pub mod process;
pub mod registry;
pub mod shortcut;
pub mod uninstall;

#[cfg(test)]
mod testutil;

/// Version reported by `--version` and in Add/Remove Programs.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_EXE: &str = "berlivo-app.exe";
pub const CLI_EXE: &str = "berlivo.exe";
pub const SETUP_EXE: &str = "berlivo-setup.exe";
/// Overrides the install directory (lower priority than `--dir`).
pub const INSTALL_DIR_ENV: &str = "BERLIVO_INSTALL_DIR";

/// Console output helper. `--silent`/`--quiet` suppresses informational lines;
/// warnings and errors always go to stderr.
#[derive(Clone, Copy, Debug)]
pub struct Reporter {
    quiet: bool,
}

impl Reporter {
    pub fn new(quiet: bool) -> Self {
        Self { quiet }
    }

    pub fn info(&self, message: impl AsRef<str>) {
        if !self.quiet {
            println!("{}", message.as_ref());
        }
    }

    pub fn warn(&self, message: impl AsRef<str>) {
        eprintln!("warning: {}", message.as_ref());
    }
}

/// Default install directory (`%LOCALAPPDATA%\Programs\Berlivo`).
pub fn default_install_dir() -> PathBuf {
    berlivo_core::updates::default_install_dir()
}

/// `--dir`, then `BERLIVO_INSTALL_DIR`, then the per-user default.
pub fn resolve_install_dir(explicit: Option<PathBuf>) -> PathBuf {
    explicit
        .or_else(|| {
            std::env::var_os(INSTALL_DIR_ENV)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(default_install_dir)
}

/// The uninstaller usually runs from the directory it is removing, so prefer
/// its own location over the default when no directory was given.
pub fn resolve_uninstall_dir(explicit: Option<PathBuf>) -> PathBuf {
    if explicit.is_some() {
        return resolve_install_dir(explicit);
    }
    if let Some(dir) = std::env::var_os(INSTALL_DIR_ENV).filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        let named_setup = exe
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(SETUP_EXE));
        if named_setup {
            if let Some(parent) = exe.parent() {
                if parent.join(APP_EXE).exists() || parent.join(CLI_EXE).exists() {
                    return parent.to_path_buf();
                }
            }
        }
    }
    default_install_dir()
}

/// Run the parsed command line. Returns an error for `main` to print and turn
/// into a non-zero exit code; there are no prompts and no panics on failure.
pub fn run(cli: cli::Cli) -> anyhow::Result<()> {
    if cli.dry_run && cli.dir.is_none() {
        Reporter::new(cli.silent).warn(
            "--dry-run still writes files in the resolved install directory; pass --dir to use a scratch directory",
        );
    }
    if cli.uninstall {
        uninstall::uninstall(&uninstall::UninstallOptions {
            dir: resolve_uninstall_dir(cli.dir),
            purge: cli.purge,
            dry_run: cli.dry_run,
            quiet: cli.silent,
        })
    } else {
        install::install(&install::InstallOptions {
            dir: resolve_install_dir(cli.dir),
            dry_run: cli.dry_run,
            no_launch: cli.no_launch,
            desktop: cli.desktop,
            quiet: cli.silent,
            copy_setup: true,
        })
    }
}
