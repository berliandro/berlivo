//! Berlivo's silent, per-user Windows installer.
//!
//! No prompts, no elevation: everything is written under the current user's
//! profile and `HKCU`. See `docs/installer.md` for the build order.

// Release builds use the windowed subsystem so double-clicking setup never
// flashes a console window. When launched from cmd/PowerShell we attach to
// the parent console so --version/--help and error output stay visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clap::Parser;

use berlivo_setup::cli::Cli;

#[cfg(windows)]
fn attach_parent_console() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE,
    };
    // SAFETY: attaching to the parent console is the standard GUI-app opt-in;
    // it fails harmlessly when setup was launched from Explorer/Start Menu.
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            return false;
        }
        // A GUI-subsystem process launched from cmd/PowerShell has no usable
        // stdout/stderr handles even after AttachConsole; bind them to
        // CONOUT$ unless the parent already supplied redirected pipes.
        let valid = |h: HANDLE| !h.0.is_null() && h.0 as isize != -1;
        let out = GetStdHandle(STD_OUTPUT_HANDLE).ok().filter(|h| valid(*h));
        if out.is_none() {
            let path: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
            if let Ok(handle) = CreateFileW(
                PCWSTR(path.as_ptr()),
                FILE_GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            ) {
                let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
                let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
            }
        }
        true
    }
}

#[cfg(not(windows))]
fn attach_parent_console() -> bool {
    false
}

#[cfg(windows)]
fn show_error_dialog(message: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };
    let title: Vec<u16> = "Berlivo Setup\0".encode_utf16().collect();
    let message: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: both strings are NUL-terminated; the call is synchronous.
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(message.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

#[cfg(not(windows))]
fn show_error_dialog(message: &str) {
    eprintln!("berlivo-setup: {message}");
}

fn main() {
    let has_console = attach_parent_console();
    let cli = Cli::parse();
    let quiet = cli.silent;
    if let Err(error) = berlivo_setup::run(cli) {
        let message = format!("berlivo-setup: {error:#}");
        eprintln!("{message}");
        if !has_console && !quiet {
            show_error_dialog(&message);
        }
        std::process::exit(1);
    }
}
