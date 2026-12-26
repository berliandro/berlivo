//! Berlivo core: cloud speech-to-text harness, post-processing, history,
//! meetings, updates, MCP and settings.
//!
//! Design notes:
//! - All network providers are behind the blocking [`provider::SttProvider`]
//!   trait so the harness, CLI and GUI share one code path and tests can use
//!   fake providers.
//! - API keys live only in [`secrets::SecretStore`] (DPAPI on Windows).
//! - History and meetings are plain JSON + WAV files in the user's app data.

pub mod audio;
pub mod autostart;
pub mod chinese;
pub mod cleanup;
pub mod diagnostics;
pub mod gemini;
pub mod groq;
pub mod harness;
pub mod history;
pub mod labs;
pub mod llm;
pub mod mcp;
pub mod meetings;
pub mod paths;
pub mod postprocess;
pub mod provider;
pub mod secrets;
pub mod settings;
pub mod sounds;
pub mod updates;
pub mod vocab;

pub use paths::AppPaths;
pub use provider::ProviderId;
pub use settings::Settings;

/// Version reported by the app, CLI and updater.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
