//! The app and CLI executables embedded into the installer at compile time.
//!
//! `build.rs` copies `berlivo-app.exe` and `berlivo.exe` from the Cargo target
//! directory into `OUT_DIR`. When they have not been built yet it writes empty
//! placeholder files and prints a warning, so `cargo check` still works; the
//! installer then refuses to run instead of writing empty executables.

use anyhow::{bail, Result};

pub const APP_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/berlivo-app.exe"));
pub const CLI_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/berlivo.exe"));

pub const MISSING_PAYLOAD_MESSAGE: &str =
    "release binaries were not embedded; build berlivo-app and berlivo first";

/// A matched pair of executable payloads.
#[derive(Clone, Copy, Debug)]
pub struct Payloads<'a> {
    pub app: &'a [u8],
    pub cli: &'a [u8],
}

impl<'a> Payloads<'a> {
    /// The payloads compiled into this installer (possibly placeholders).
    pub fn embedded() -> Self {
        Self {
            app: APP_BYTES,
            cli: CLI_BYTES,
        }
    }

    /// Fail with a helpful message when either payload is a placeholder.
    pub fn validate(&self) -> Result<()> {
        select(self.app, self.cli).map(|_| ())
    }
}

/// Check that both executables were embedded. Kept separate from the constants
/// so it can be unit tested with fabricated payloads.
pub fn select<'a>(app: &'a [u8], cli: &'a [u8]) -> Result<Payloads<'a>> {
    if app.is_empty() || cli.is_empty() {
        bail!(MISSING_PAYLOAD_MESSAGE);
    }
    Ok(Payloads { app, cli })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_placeholder_payloads() {
        let error = select(b"", b"cli").expect_err("empty app");
        assert_eq!(error.to_string(), MISSING_PAYLOAD_MESSAGE);
        let error = select(b"app", b"").expect_err("empty cli");
        assert!(error
            .to_string()
            .contains("build berlivo-app and berlivo first"));
    }

    #[test]
    fn accepts_complete_payloads() {
        let payloads = select(b"app-bytes", b"cli-bytes").expect("payloads");
        assert_eq!(payloads.app, b"app-bytes");
        assert_eq!(payloads.cli, b"cli-bytes");
    }

    #[test]
    fn embedded_payloads_validate_when_the_release_binaries_exist() {
        let embedded = Payloads::embedded();
        if embedded.app.is_empty() || embedded.cli.is_empty() {
            eprintln!("skipping: release binaries were not embedded for this build");
            return;
        }
        embedded.validate().expect("embedded payloads");
    }
}
