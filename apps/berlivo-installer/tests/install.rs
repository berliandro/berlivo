//! End-to-end check of the silent install/uninstall path in a temp directory.
//!
//! `--dry-run` keeps it away from the real PATH, registry, shortcuts and
//! launch. When the release binaries were not embedded (a plain `cargo test`
//! without a prior release build) the installer exits with a helpful error and
//! there is nothing to verify, so the test reports a skip instead.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "berlivo-setup-integration-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn setup_exe() -> &'static str {
    env!("CARGO_BIN_EXE_berlivo-setup")
}

#[test]
fn silent_install_then_uninstall_in_a_temp_dir() {
    let temp = TempDir::new();
    let install_dir = temp.path().join("Berlivo");
    let install_dir_arg = install_dir.to_str().expect("utf-8 temp path");

    let install = Command::new(setup_exe())
        .args([
            "--dir",
            install_dir_arg,
            "--no-launch",
            "--dry-run",
            "--silent",
        ])
        .output()
        .expect("run the installer");
    if !install.status.success() {
        let stderr = String::from_utf8_lossy(&install.stderr);
        if stderr.contains("release binaries were not embedded") {
            eprintln!("skipping: release binaries were not embedded for this build");
            return;
        }
        panic!("install failed: {stderr}");
    }

    for name in ["berlivo-app.exe", "berlivo.exe", "berlivo-setup.exe"] {
        let path = install_dir.join(name);
        assert!(path.is_file(), "{} was not installed", path.display());
        assert!(
            std::fs::metadata(&path).expect("metadata").len() > 0,
            "{} is empty",
            path.display()
        );
    }
    assert_eq!(
        std::fs::read(install_dir.join("berlivo-app.exe")).expect("app"),
        berlivo_setup::payload::APP_BYTES
    );
    assert_eq!(
        std::fs::read(install_dir.join("berlivo.exe")).expect("cli"),
        berlivo_setup::payload::CLI_BYTES
    );

    let uninstall = Command::new(setup_exe())
        .args([
            "--uninstall",
            "--dir",
            install_dir_arg,
            "--dry-run",
            "--silent",
            "--purge",
        ])
        .output()
        .expect("run the uninstaller");
    assert!(
        uninstall.status.success(),
        "uninstall failed: {}",
        String::from_utf8_lossy(&uninstall.stderr)
    );
    assert!(
        !install_dir.exists(),
        "the emptied install directory should be removed"
    );
}

#[test]
fn version_flag_reports_the_crate_version() {
    let output = Command::new(setup_exe())
        .arg("--version")
        .output()
        .expect("run the installer");
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(env!("CARGO_PKG_VERSION")),
        "unexpected version output: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}
