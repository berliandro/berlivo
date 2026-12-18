//! Current-user registry entries: user PATH, Run and Add/Remove Programs.
//!
//! Everything is written under `HKCU`, so no administrator rights (and no UAC
//! prompt) are ever needed. Machine-wide keys are intentionally never touched.

use std::path::Path;

pub const ENVIRONMENT_KEY: &str = "Environment";
pub const PATH_VALUE: &str = "Path";
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "Berlivo";
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Berlivo";
pub const PUBLISHER: &str = "Patrick";

/// One registry value we write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegValue {
    Sz(String),
    Dword(u32),
}

/// The Add/Remove Programs entry for Berlivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UninstallEntry {
    pub display_name: String,
    pub display_version: String,
    pub publisher: String,
    pub install_location: String,
    pub display_icon: String,
    pub uninstall_string: String,
    pub quiet_uninstall_string: String,
    pub estimated_size_kb: Option<u32>,
}

impl UninstallEntry {
    pub fn new(install_dir: &Path, version: &str, estimated_size_kb: Option<u32>) -> Self {
        let setup = install_dir.join(crate::SETUP_EXE);
        let setup = setup.to_string_lossy();
        Self {
            display_name: "Berlivo".to_owned(),
            display_version: version.to_owned(),
            publisher: PUBLISHER.to_owned(),
            install_location: install_dir.to_string_lossy().into_owned(),
            display_icon: install_dir
                .join(crate::APP_EXE)
                .to_string_lossy()
                .into_owned(),
            uninstall_string: format!("\"{setup}\" --uninstall"),
            quiet_uninstall_string: format!("\"{setup}\" --uninstall --silent"),
            estimated_size_kb,
        }
    }

    /// Value names and data written under `UNINSTALL_KEY`.
    pub fn values(&self) -> Vec<(&'static str, RegValue)> {
        let mut values = vec![
            ("DisplayName", RegValue::Sz(self.display_name.clone())),
            ("DisplayVersion", RegValue::Sz(self.display_version.clone())),
            ("Publisher", RegValue::Sz(self.publisher.clone())),
            (
                "InstallLocation",
                RegValue::Sz(self.install_location.clone()),
            ),
            ("DisplayIcon", RegValue::Sz(self.display_icon.clone())),
            (
                "UninstallString",
                RegValue::Sz(self.uninstall_string.clone()),
            ),
            (
                "QuietUninstallString",
                RegValue::Sz(self.quiet_uninstall_string.clone()),
            ),
            ("NoModify", RegValue::Dword(1)),
            ("NoRepair", RegValue::Dword(1)),
        ];
        if let Some(kb) = self.estimated_size_kb {
            values.push(("EstimatedSize", RegValue::Dword(kb)));
        }
        values
    }
}

/// Sum file sizes into the KB figure Add/Remove Programs shows.
pub fn estimate_size_kb(sizes: impl IntoIterator<Item = u64>) -> u32 {
    let total: u64 = sizes.into_iter().sum();
    u32::try_from(total.div_ceil(1024)).unwrap_or(u32::MAX)
}

#[cfg(windows)]
mod win {
    use std::path::Path;

    use anyhow::Result;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ,
        REG_OPTION_NON_VOLATILE, REG_ROUTINE_FLAGS, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_EXPAND_SZ,
        RRF_RT_REG_SZ,
    };

    use super::{
        RegValue, UninstallEntry, ENVIRONMENT_KEY, PATH_VALUE, RUN_KEY, RUN_VALUE, UNINSTALL_KEY,
    };
    use crate::path_env;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn registry_error(status: WIN32_ERROR, action: &str) -> anyhow::Error {
        anyhow::anyhow!("{action}: {}", windows::core::Error::from(status))
    }

    fn path_read_flags() -> REG_ROUTINE_FLAGS {
        // REG_ROUTINE_FLAGS has no BitOr in windows 0.58; combine the raw bits.
        REG_ROUTINE_FLAGS(RRF_RT_REG_SZ.0 | RRF_RT_REG_EXPAND_SZ.0)
    }

    fn open_or_create(subkey: &str) -> Result<HKEY> {
        let subkey = wide(subkey);
        let mut key = HKEY::default();
        // SAFETY: the subkey is NUL-terminated and lives for the call; `key` is
        // a valid out-pointer that we close on every path below.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(registry_error(status, "opening the registry key"));
        }
        Ok(key)
    }

    fn set_bytes(key: HKEY, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
        let name = wide(name);
        // SAFETY: `key` is open, the name is NUL-terminated and `data` is a live
        // slice for the duration of the call.
        let status = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), 0, kind, Some(data)) };
        if status != ERROR_SUCCESS {
            return Err(registry_error(status, "writing a registry value"));
        }
        Ok(())
    }

    fn string_bytes(value: &str) -> Vec<u8> {
        wide(value).into_iter().flat_map(u16::to_le_bytes).collect()
    }

    fn set_string(subkey: &str, name: &str, value: &str, kind: REG_VALUE_TYPE) -> Result<()> {
        let key = open_or_create(subkey)?;
        let result = set_bytes(key, name, kind, &string_bytes(value));
        // SAFETY: `key` came from open_or_create and is closed exactly once.
        let _ = unsafe { RegCloseKey(key) };
        result
    }

    fn set_dword(subkey: &str, name: &str, value: u32) -> Result<()> {
        let key = open_or_create(subkey)?;
        let result = set_bytes(key, name, REG_DWORD, &value.to_le_bytes());
        let _ = unsafe { RegCloseKey(key) };
        result
    }

    /// Raw user `Path` plus whether it is `REG_EXPAND_SZ`.
    pub fn read_user_path() -> Result<Option<(String, bool)>> {
        let subkey = wide(ENVIRONMENT_KEY);
        let name = wide(PATH_VALUE);
        let mut size = 0u32;
        // SAFETY: NUL-terminated buffers we own; a null data pointer with a
        // size out-pointer only asks how many bytes the value needs.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(name.as_ptr()),
                path_read_flags(),
                None,
                None,
                Some(&mut size),
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(registry_error(status, "reading the user PATH"));
        }
        if size == 0 {
            return Ok(Some((String::new(), false)));
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2).max(1)];
        let mut kind = REG_SZ;
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: the buffer is sized from the previous query and the API
        // writes at most `size` bytes into it.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(name.as_ptr()),
                path_read_flags(),
                Some(&mut kind),
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(registry_error(status, "reading the user PATH"));
        }
        let units = (size as usize / 2).min(buffer.len());
        let text = String::from_utf16_lossy(&buffer[..units]);
        Ok(Some((
            text.trim_end_matches('\0').to_owned(),
            kind == REG_EXPAND_SZ,
        )))
    }

    /// Write the user `Path`, preserving its original value type.
    pub fn write_user_path(value: &str, expand: bool) -> Result<()> {
        set_string(
            ENVIRONMENT_KEY,
            PATH_VALUE,
            value,
            if expand { REG_EXPAND_SZ } else { REG_SZ },
        )
    }

    pub fn add_to_user_path(dir: &Path) -> Result<bool> {
        let (value, expand) = read_user_path()?.unwrap_or_else(|| (String::new(), true));
        match path_env::append_path_entry(&value, dir) {
            Some(updated) => {
                write_user_path(&updated, expand)?;
                broadcast_environment_change();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn remove_from_user_path(dir: &Path) -> Result<bool> {
        let Some((value, expand)) = read_user_path()? else {
            return Ok(false);
        };
        match path_env::remove_path_entry(&value, dir) {
            Some(updated) => {
                write_user_path(&updated, expand)?;
                broadcast_environment_change();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Tell Explorer and other listeners that the environment changed. Best
    /// effort: a missing window or timeout must not fail the install.
    pub fn broadcast_environment_change() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
        };
        let environment = wide("Environment");
        let mut result = 0usize;
        // SAFETY: the string outlives the call; the API only reads it.
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(environment.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                1000,
                Some(&mut result),
            );
        }
    }

    pub fn write_uninstall_entry(entry: &UninstallEntry) -> Result<()> {
        for (name, value) in entry.values() {
            match value {
                RegValue::Sz(text) => set_string(UNINSTALL_KEY, name, &text, REG_SZ)?,
                RegValue::Dword(number) => set_dword(UNINSTALL_KEY, name, number)?,
            }
        }
        Ok(())
    }

    pub fn remove_uninstall_entry() -> Result<()> {
        delete_key(UNINSTALL_KEY)
    }

    pub fn remove_run_value() -> Result<()> {
        delete_value(RUN_KEY, RUN_VALUE)
    }

    fn delete_value(subkey: &str, name: &str) -> Result<()> {
        let subkey = wide(subkey);
        let mut key = HKEY::default();
        // SAFETY: NUL-terminated subkey; `key` is a valid out-pointer closed below.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut key,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if status != ERROR_SUCCESS {
            return Err(registry_error(status, "opening the registry key"));
        }
        let name = wide(name);
        // SAFETY: `key` is open and the name is NUL-terminated.
        let status = unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) };
        // SAFETY: closes the handle opened above exactly once.
        let _ = unsafe { RegCloseKey(key) };
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(registry_error(status, "deleting a registry value"));
        }
        Ok(())
    }

    fn delete_key(subkey: &str) -> Result<()> {
        let subkey = wide(subkey);
        // SAFETY: NUL-terminated subkey; HKCU is a predefined root.
        let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr())) };
        if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(registry_error(
                status,
                "deleting the uninstall registry key",
            ))
        }
    }
}

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod other {
    use std::path::Path;

    use anyhow::{bail, Result};

    use super::UninstallEntry;

    fn unsupported<T>() -> Result<T> {
        bail!("Berlivo installs on Windows only")
    }

    pub fn read_user_path() -> Result<Option<(String, bool)>> {
        unsupported()
    }
    pub fn write_user_path(_value: &str, _expand: bool) -> Result<()> {
        unsupported()
    }
    pub fn add_to_user_path(_dir: &Path) -> Result<bool> {
        unsupported()
    }
    pub fn remove_from_user_path(_dir: &Path) -> Result<bool> {
        unsupported()
    }
    pub fn broadcast_environment_change() {}
    pub fn write_uninstall_entry(_entry: &UninstallEntry) -> Result<()> {
        unsupported()
    }
    pub fn remove_uninstall_entry() -> Result<()> {
        unsupported()
    }
    pub fn remove_run_value() -> Result<()> {
        unsupported()
    }
}

#[cfg(not(windows))]
pub use other::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn entry() -> UninstallEntry {
        UninstallEntry::new(
            Path::new(r"C:\Users\me\AppData\Local\Programs\Berlivo"),
            "0.1.0",
            Some(2048),
        )
    }

    fn value_map(entry: &UninstallEntry) -> BTreeMap<&'static str, RegValue> {
        entry.values().into_iter().collect()
    }

    #[test]
    fn uninstall_entry_has_the_required_values() {
        let values = value_map(&entry());
        assert_eq!(
            values.get("DisplayName"),
            Some(&RegValue::Sz("Berlivo".into()))
        );
        assert_eq!(
            values.get("DisplayVersion"),
            Some(&RegValue::Sz("0.1.0".into()))
        );
        assert_eq!(
            values.get("Publisher"),
            Some(&RegValue::Sz("Patrick".into()))
        );
        assert_eq!(
            values.get("InstallLocation"),
            Some(&RegValue::Sz(
                r"C:\Users\me\AppData\Local\Programs\Berlivo".into()
            ))
        );
        assert_eq!(
            values.get("DisplayIcon"),
            Some(&RegValue::Sz(
                r"C:\Users\me\AppData\Local\Programs\Berlivo\berlivo-app.exe".into()
            ))
        );
        assert_eq!(
            values.get("UninstallString"),
            Some(&RegValue::Sz(
                r#""C:\Users\me\AppData\Local\Programs\Berlivo\berlivo-setup.exe" --uninstall"#
                    .into()
            ))
        );
        assert_eq!(
            values.get("QuietUninstallString"),
            Some(&RegValue::Sz(
                r#""C:\Users\me\AppData\Local\Programs\Berlivo\berlivo-setup.exe" --uninstall --silent"#
                    .into()
            ))
        );
        assert_eq!(values.get("NoModify"), Some(&RegValue::Dword(1)));
        assert_eq!(values.get("NoRepair"), Some(&RegValue::Dword(1)));
        assert_eq!(values.get("EstimatedSize"), Some(&RegValue::Dword(2048)));
    }

    #[test]
    fn uninstall_entry_omits_estimated_size_when_unknown() {
        let entry = UninstallEntry::new(Path::new(r"C:\Berlivo"), "0.1.0", None);
        assert!(!value_map(&entry).contains_key("EstimatedSize"));
    }

    #[test]
    fn estimated_size_rounds_up_to_kilobytes() {
        assert_eq!(estimate_size_kb([1024]), 1);
        assert_eq!(estimate_size_kb([1024, 1]), 2);
        assert_eq!(estimate_size_kb(Vec::<u64>::new()), 0);
    }
}
