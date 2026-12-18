//! Runtime API-key storage, encrypted to the current Windows user with DPAPI.
//!
//! Keys are never written to the repository or logs. The encrypted blob lives
//! in `%LOCALAPPDATA%\Berlivo\secrets.dat`; only the same Windows account can
//! decrypt it. Non-Windows development builds fall back to a plain file with
//! owner-only advice (tests run on Windows with real DPAPI).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::provider::ProviderId;

/// Masked secret summary safe for logs and UIs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretStatus {
    pub configured: bool,
    pub masked: String,
    pub length: usize,
}

/// API keys and optional provider settings that must stay local.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    pub groq_api_key: Option<String>,
    pub gemini_api_key: Option<String>,
    /// Extra key/value secrets for future providers.
    pub extra: BTreeMap<String, String>,
}

impl Secrets {
    /// Look up the key for one provider.
    pub fn key(&self, provider: ProviderId) -> Option<&str> {
        let raw = match provider {
            ProviderId::Groq => self.groq_api_key.as_deref(),
            ProviderId::Gemini => self.gemini_api_key.as_deref(),
            ProviderId::Custom(_) => None,
        };
        raw.map(str::trim).filter(|k| !k.is_empty())
    }

    /// Set or clear one provider's key. An empty string removes it.
    pub fn set_key(&mut self, provider: ProviderId, value: Option<&str>) {
        let cleaned = value
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        match provider {
            ProviderId::Groq => self.groq_api_key = cleaned,
            ProviderId::Gemini => self.gemini_api_key = cleaned,
            ProviderId::Custom(name) => match cleaned {
                Some(v) => {
                    self.extra.insert(name, v);
                }
                None => {
                    self.extra.remove(&name);
                }
            },
        }
    }

    /// Masked description for a provider key.
    pub fn status(&self, provider: ProviderId) -> SecretStatus {
        match self.key(provider) {
            None => SecretStatus::default(),
            Some(key) => SecretStatus {
                configured: true,
                masked: mask_secret(key),
                length: key.chars().count(),
            },
        }
    }
}

/// Mask a key as `gsk_…abcd` while revealing only enough to identify it.
pub fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return "••••".to_owned();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}…{suffix}")
}

/// Reads and writes the encrypted secrets blob.
#[derive(Clone, Debug)]
pub struct SecretStore {
    path: PathBuf,
}

impl SecretStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load secrets; a missing or unreadable file yields empty secrets.
    pub fn load(&self) -> Secrets {
        let Ok(bytes) = std::fs::read(&self.path) else {
            return Secrets::default();
        };
        let Some(json) = unprotect(&bytes) else {
            return Secrets::default();
        };
        serde_json::from_slice(&json).unwrap_or_default()
    }

    /// Encrypt and store the secrets atomically.
    pub fn save(&self, secrets: &Secrets) -> Result<()> {
        let json = serde_json::to_vec(secrets)?;
        let blob = protect(&json)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("dat.tmp");
        std::fs::write(&tmp, blob)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Import `GROQ_API_KEY` and `GEMINI_API_KEY` from a dotenv file without
    /// modifying the source file. Returns which providers were imported.
    pub fn import_dotenv(&self, path: &Path) -> Result<Vec<ProviderId>> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut secrets = self.load();
        let mut imported = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"').trim_matches('\'');
            match key.trim() {
                "GROQ_API_KEY" if !value.is_empty() => {
                    secrets.set_key(ProviderId::Groq, Some(value));
                    imported.push(ProviderId::Groq);
                }
                "GEMINI_API_KEY" if !value.is_empty() => {
                    secrets.set_key(ProviderId::Gemini, Some(value));
                    imported.push(ProviderId::Gemini);
                }
                _ => {}
            }
        }
        if imported.is_empty() {
            bail!(
                "no GROQ_API_KEY or GEMINI_API_KEY found in {}",
                path.display()
            );
        }
        self.save(&secrets)?;
        Ok(imported)
    }

    /// Import keys from the current process environment.
    pub fn import_env(&self) -> Result<Vec<ProviderId>> {
        let mut secrets = self.load();
        let mut imported = Vec::new();
        for (name, provider) in [
            ("GROQ_API_KEY", ProviderId::Groq),
            ("GEMINI_API_KEY", ProviderId::Gemini),
        ] {
            if let Ok(value) = std::env::var(name) {
                if !value.trim().is_empty() {
                    secrets.set_key(provider.clone(), Some(&value));
                    imported.push(provider);
                }
            }
        }
        if imported.is_empty() {
            bail!("GROQ_API_KEY and GEMINI_API_KEY are not set in this environment");
        }
        self.save(&secrets)?;
        Ok(imported)
    }
}

#[cfg(windows)]
fn protect(plain: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: input points to `plain` for its whole length; output is a valid
    // out-parameter freed below with LocalFree.
    unsafe {
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .context("DPAPI CryptProtectData failed")?;
        let encrypted = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(output.pbData as *mut core::ffi::c_void));
        Ok(encrypted)
    }
}

#[cfg(windows)]
fn unprotect(encrypted: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: encrypted.len() as u32,
        pbData: encrypted.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: pointers come from the encrypted slice and the OS fills output.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .ok()?;
        let plain = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(output.pbData as *mut core::ffi::c_void));
        Some(plain)
    }
}

#[cfg(not(windows))]
fn protect(plain: &[u8]) -> Result<Vec<u8>> {
    // Development-only fallback; Windows production builds always use DPAPI.
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn unprotect(encrypted: &[u8]) -> Option<Vec<u8>> {
    Some(encrypted.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_secrets_without_revealing_them() {
        assert_eq!(mask_secret("gsk_1234567890abcdef"), "gsk_…cdef");
        assert_eq!(mask_secret("short"), "••••");
        assert!(!mask_secret("gsk_1234567890abcdef").contains("567890"));
    }

    #[test]
    fn secrets_round_trip_encrypted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SecretStore::new(dir.path().join("secrets.dat"));
        let mut secrets = Secrets::default();
        secrets.set_key(ProviderId::Groq, Some("gsk_test_secret_value_1234"));
        store.save(&secrets).expect("save");
        let raw = std::fs::read(store.path()).expect("read blob");
        assert!(
            !raw.windows(4).any(|w| w == b"gsk_"),
            "plaintext key must not appear in the stored blob"
        );
        let loaded = store.load();
        assert_eq!(
            loaded.key(ProviderId::Groq),
            Some("gsk_test_secret_value_1234")
        );
        assert!(loaded.key(ProviderId::Gemini).is_none());
    }

    #[test]
    fn dotenv_import_reads_only_known_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let env = dir.path().join(".env");
        std::fs::write(
            &env,
            "TELEGRAM_BOT_TOKEN=abc\nGROQ_API_KEY=\"gsk_demo_12345678\"\nGEMINI_API_KEY='AIza-demo-12345678'\n",
        )
        .expect("write");
        let store = SecretStore::new(dir.path().join("secrets.dat"));
        let imported = store.import_dotenv(&env).expect("import");
        assert_eq!(imported, vec![ProviderId::Groq, ProviderId::Gemini]);
        let loaded = store.load();
        assert_eq!(loaded.key(ProviderId::Groq), Some("gsk_demo_12345678"));
        assert_eq!(loaded.key(ProviderId::Gemini), Some("AIza-demo-12345678"));
        assert!(loaded.extra.is_empty());
    }
}
