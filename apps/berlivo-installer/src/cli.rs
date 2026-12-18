//! Command line flags. The installer is non-interactive: every flag only
//! selects behavior, nothing ever prompts.

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "berlivo-setup",
    version,
    about = "Install or remove Berlivo for the current user (no admin rights needed)",
    long_about = "Per-user Berlivo installer. With no arguments it silently installs into \
                  %LOCALAPPDATA%\\Programs\\Berlivo, updates the user PATH and Start Menu, \
                  registers an uninstall entry and starts Berlivo. All changes stay in HKCU \
                  and the user profile, so Windows never shows a UAC prompt."
)]
pub struct Cli {
    /// Remove Berlivo instead of installing it.
    #[arg(long)]
    pub uninstall: bool,

    /// With --uninstall: also delete user data in %APPDATA%\Berlivo and %LOCALAPPDATA%\Berlivo.
    #[arg(long, requires = "uninstall")]
    pub purge: bool,

    /// No prompts and no informational output (the installer is never interactive).
    #[arg(short = 'q', long, visible_alias = "quiet")]
    pub silent: bool,

    /// Do not start Berlivo after installing.
    #[arg(long)]
    pub no_launch: bool,

    /// Install directory (defaults to BERLIVO_INSTALL_DIR or %LOCALAPPDATA%\Programs\Berlivo).
    #[arg(long, value_name = "PATH")]
    pub dir: Option<PathBuf>,

    /// Also create a Desktop shortcut.
    #[arg(long)]
    pub desktop: bool,

    /// Write the files into --dir but skip PATH, registry, shortcuts and launch (tests).
    #[arg(long)]
    pub dry_run: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    #[test]
    fn no_arguments_is_a_valid_silent_install() {
        let cli = Cli::try_parse_from(["berlivo-setup"]).expect("parse");
        assert!(!cli.uninstall);
        assert!(!cli.purge);
        assert!(!cli.dry_run);
        assert!(cli.dir.is_none());
    }

    #[test]
    fn parses_uninstall_with_purge_and_quiet() {
        let cli = Cli::try_parse_from([
            "berlivo-setup",
            "--uninstall",
            "--purge",
            "--quiet",
            "--dir",
            r"C:\Temp\Berlivo",
        ])
        .expect("parse");
        assert!(cli.uninstall);
        assert!(cli.purge);
        assert!(cli.silent);
        assert_eq!(
            cli.dir.as_deref(),
            Some(std::path::Path::new(r"C:\Temp\Berlivo"))
        );
    }

    #[test]
    fn purge_requires_uninstall() {
        let error = Cli::try_parse_from(["berlivo-setup", "--purge"]).expect_err("must fail");
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn version_flag_prints_the_crate_version() {
        let error = Cli::try_parse_from(["berlivo-setup", "--version"]).expect_err("version exits");
        assert_eq!(error.kind(), ErrorKind::DisplayVersion);
        assert!(error.to_string().contains(env!("CARGO_PKG_VERSION")));
    }
}
