//! Embeds the release app and CLI into the installer.
//!
//! The installer is meant to be built after
//! `cargo build --release -p berlivo-app -p berlivo`, so the two executables are
//! copied from the target directory into `OUT_DIR` and embedded with
//! `include_bytes!`. When they do not exist yet (a plain `cargo check`), empty
//! placeholder files are written instead: the crate still compiles, and the
//! installer refuses to run with a helpful message rather than writing empty
//! executables.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const BINARIES: [&str; 2] = ["berlivo-app.exe", "berlivo.exe"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for name in BINARIES {
        if let Some(variable) = override_env(name) {
            println!("cargo:rerun-if-env-changed={variable}");
        }
    }
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| manifest_dir.clone());
    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace_root.join("target"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));

    for name in BINARIES {
        let overridden = override_env(name)
            .and_then(env::var_os)
            .map(PathBuf::from)
            .filter(|path| path.is_file());
        let source = overridden.or_else(|| find_binary(&target_dir, name));
        let destination = out_dir.join(name);
        match source {
            Some(source) => {
                fs::copy(&source, &destination).unwrap_or_else(|error| {
                    panic!(
                        "copying {} to {}: {error}",
                        source.display(),
                        destination.display()
                    )
                });
                println!("cargo:rerun-if-changed={}", source.display());
            }
            None => {
                fs::write(&destination, b"").expect("writing placeholder payload");
                println!(
                    "cargo:warning={name} was not found under {}; \
                     the installer will refuse to run until you build it",
                    target_dir.display()
                );
                println!(
                    "cargo:rerun-if-changed={}",
                    target_dir.join("release").join(name).display()
                );
            }
        }
    }
}

fn override_env(name: &str) -> Option<&'static str> {
    match name {
        "berlivo-app.exe" => Some("BERLIVO_SETUP_APP_EXE"),
        "berlivo.exe" => Some("BERLIVO_SETUP_CLI_EXE"),
        _ => None,
    }
}

/// Release binaries are the install payload. Overrides
/// (`BERLIVO_SETUP_APP_EXE`, `BERLIVO_SETUP_CLI_EXE`) exist for unusual build
/// layouts and tests.
fn find_binary(target_dir: &Path, name: &str) -> Option<PathBuf> {
    let path = target_dir.join("release").join(name);
    path.is_file().then_some(path)
}
