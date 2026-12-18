//! Launch at login via the current user's Windows Run key (no elevation).

use anyhow::Result;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Berlivo";

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether Berlivo is registered to start at login.
pub fn is_enabled() -> bool {
    enabled_impl().unwrap_or(false)
}

/// Enable or disable launch at login for the given app executable path.
pub fn set_enabled(enabled: bool, app_exe: &std::path::Path) -> Result<()> {
    set_enabled_impl(enabled, app_exe)
}

#[cfg(windows)]
fn enabled_impl() -> Result<bool> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let subkey = wide(RUN_KEY);
    let value = wide(VALUE_NAME);
    let mut size = 0u32;
    // SAFETY: pointers are NUL-terminated wide strings we own; a null data
    // buffer with size 0 queries the required size.
    unsafe {
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            windows::core::PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        );
        Ok(status.is_ok() && size > 0)
    }
}

#[cfg(windows)]
fn set_enabled_impl(enabled: bool, app_exe: &std::path::Path) -> Result<()> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    let subkey = wide(RUN_KEY);
    let value = wide(VALUE_NAME);
    // SAFETY: registry handles are closed in this block; UTF-16 buffers are
    // NUL-terminated and live for the calls that read them.
    unsafe {
        if !enabled {
            let mut key = windows::Win32::System::Registry::HKEY::default();
            let open = reg_open_key_for_delete(&subkey, &mut key);
            if open.is_ok() {
                let _ = RegDeleteValueW(key, windows::core::PCWSTR(value.as_ptr()));
                let _ = RegCloseKey(key);
            }
            return Ok(());
        }
        let mut key = windows::Win32::System::Registry::HKEY::default();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        );
        if status != ERROR_SUCCESS {
            anyhow::bail!(
                "could not open the Run registry key: {}",
                windows::core::Error::from(status)
            );
        }
        let command = format!("\"{}\"", app_exe.display());
        let data = wide(&command);
        let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
        let status = RegSetValueExW(
            key,
            windows::core::PCWSTR(value.as_ptr()),
            0,
            REG_SZ,
            Some(bytes),
        );
        let _ = RegCloseKey(key);
        if status != ERROR_SUCCESS {
            anyhow::bail!(
                "could not set Run registry value: {}",
                windows::core::Error::from(status)
            );
        }
        Ok(())
    }
}

#[cfg(windows)]
unsafe fn reg_open_key_for_delete(
    subkey: &[u16],
    key: &mut windows::Win32::System::Registry::HKEY,
) -> windows::core::Result<()> {
    use windows::Win32::System::Registry::{RegOpenKeyExW, HKEY_CURRENT_USER, KEY_SET_VALUE};
    // SAFETY: caller supplies a valid out-pointer and NUL-terminated subkey.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            key,
        )
    };
    if status.0 == 0 {
        Ok(())
    } else {
        Err(windows::core::Error::from(status))
    }
}

#[cfg(not(windows))]
fn enabled_impl() -> Result<bool> {
    Ok(false)
}

#[cfg(not(windows))]
fn set_enabled_impl(_enabled: bool, _app_exe: &std::path::Path) -> Result<()> {
    anyhow::bail!("launch at login is implemented for Windows only")
}
