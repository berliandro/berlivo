//! Filesystem locations used by Berlivo on this machine.
//!
//! Production layout on Windows:
//! - data: `%APPDATA%\Berlivo`
//! - local: `%LOCALAPPDATA%\Berlivo` (encrypted secrets, logs, local API token)
//! - meetings: `%USERPROFILE%\Documents\Berlivo Meetings` unless configured
//!
//! Set `BERLIVO_HOME` to keep everything inside one directory (tests, portable
//! runs). The path is never inside the source repository.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Every directory and file Berlivo reads or writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub local_dir: PathBuf,
    pub settings_file: PathBuf,
    pub secrets_file: PathBuf,
    pub history_file: PathBuf,
    pub history_audio_dir: PathBuf,
    pub meetings_dir: PathBuf,
    pub usage_file: PathBuf,
    pub quota_file: PathBuf,
    pub local_api_file: PathBuf,
    pub logs_dir: PathBuf,
    pub captures_dir: PathBuf,
    pub update_dir: PathBuf,
}

impl AppPaths {
    /// Resolve the production paths, or the overridden test/portable paths.
    pub fn discover() -> Result<Self> {
        if let Ok(home) = std::env::var("BERLIVO_HOME") {
            if !home.trim().is_empty() {
                let root = PathBuf::from(home);
                return Ok(Self::from_roots(root.join("data"), root.join("local")));
            }
        }
        let data = std::env::var_os("BERLIVO_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|b| b.data_dir().join("Berlivo")));
        let local = std::env::var_os("BERLIVO_LOCAL_DIR")
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|b| b.data_local_dir().join("Berlivo")));
        let data = data.context("cannot resolve the roaming data directory")?;
        let local = local.context("cannot resolve the local data directory")?;
        Ok(Self::from_roots(data, local))
    }

    /// Build paths from explicit data (roaming) and local directories.
    pub fn from_roots(data_dir: PathBuf, local_dir: PathBuf) -> Self {
        let documents = directories::UserDirs::new()
            .and_then(|u| u.document_dir().map(Path::to_path_buf))
            .unwrap_or_else(|| data_dir.clone());
        Self {
            settings_file: data_dir.join("settings.json"),
            secrets_file: local_dir.join("secrets.dat"),
            history_file: data_dir.join("history.json"),
            history_audio_dir: data_dir.join("history-audio"),
            meetings_dir: documents.join("Berlivo Meetings"),
            usage_file: data_dir.join("usage.json"),
            quota_file: local_dir.join("quota.json"),
            local_api_file: local_dir.join("local-api.json"),
            logs_dir: local_dir.join("logs"),
            captures_dir: data_dir.join("captures"),
            update_dir: local_dir.join("updates"),
            local_dir,
            data_dir,
        }
    }

    /// Create every directory Berlivo writes into.
    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.data_dir,
            &self.local_dir,
            &self.history_audio_dir,
            &self
                .usage_file
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.data_dir.clone()),
            &self
                .quota_file
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.local_dir.clone()),
            &self.logs_dir,
            &self.captures_dir,
            &self.update_dir,
        ] {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        Ok(())
    }

    /// Write JSON atomically (temporary sibling + rename).
    pub fn write_json<T: serde::Serialize>(&self, path: &Path, value: &T) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(value)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}
