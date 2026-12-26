//! Windows platform glue: clipboard + paste simulation, foreground app
//! detection, tones, single-instance mutex and screenshots.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Foreground window information captured when a dictation starts.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ForegroundInfo {
    pub hwnd: isize,
    pub exe_name: String,
    pub title: String,
    pub is_self: bool,
}

/// Options for inserting a transcript.
#[derive(Clone, Debug)]
pub struct PasteOptions {
    pub terminal: bool,
    pub send_return: bool,
    pub copy_only: bool,
    pub keep_on_clipboard: bool,
    pub restore_clipboard: bool,
    pub paste_delay_ms: u64,
    pub target_hwnd: Option<isize>,
}

impl Default for PasteOptions {
    fn default() -> Self {
        Self {
            terminal: false,
            send_return: false,
            copy_only: false,
            keep_on_clipboard: false,
            restore_clipboard: true,
            paste_delay_ms: 90,
            target_hwnd: None,
        }
    }
}

/// Copy plain text to the clipboard.
pub fn set_clipboard_text(text: &str) -> Result<()> {
    let mut clipboard = arboard::Clipboard::new().context("opening clipboard")?;
    clipboard
        .set_text(text.to_owned())
        .context("writing clipboard")?;
    Ok(())
}

/// Read plain text from the clipboard.
pub fn get_clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// Copy one or more files to the clipboard as a file drop (used by Copy
/// dictation audio). Uses CF_HDROP via Windows clipboard APIs.
#[cfg(windows)]
pub fn set_clipboard_files(paths: &[PathBuf]) -> Result<()> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows::Win32::System::Ole::CF_HDROP;
    use windows::Win32::UI::Shell::DROPFILES;

    if paths.is_empty() {
        anyhow::bail!("no files to copy");
    }
    let mut wide: Vec<u16> = Vec::new();
    for path in paths {
        wide.extend(path.as_os_str().encode_wide());
        wide.push(0);
    }
    wide.push(0);
    let header_size = std::mem::size_of::<DROPFILES>();
    let bytes_len = header_size + wide.len() * 2;
    // SAFETY: clipboard and global memory handles are validated and closed;
    // the buffer is copied into GMEM_MOVEABLE memory before handing to Windows.
    unsafe {
        OpenClipboard(None).context("opening clipboard")?;
        let _ = EmptyClipboard();
        let handle = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes_len)?;
        let ptr = GlobalLock(handle);
        if ptr.is_null() {
            let _ = CloseClipboard();
            anyhow::bail!("GlobalLock failed");
        }
        let header = ptr as *mut DROPFILES;
        (*header).pFiles = header_size as u32;
        (*header).fWide = true.into();
        let data = (ptr as *mut u8).add(header_size) as *mut u16;
        std::ptr::copy_nonoverlapping(wide.as_ptr(), data, wide.len());
        let _ = GlobalUnlock(handle);
        SetClipboardData(CF_HDROP.0 as u32, HANDLE(handle.0))
            .context("SetClipboardData(CF_HDROP)")?;
        let _ = CloseClipboard();
    }
    Ok(())
}

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(not(windows))]
pub fn set_clipboard_files(_paths: &[PathBuf]) -> Result<()> {
    anyhow::bail!("file clipboard is implemented on Windows only")
}

/// Insert text into the foreground app: clipboard + simulated Ctrl+V (or
/// Ctrl+Shift+V). Runs synchronously; callers on the UI thread should spawn a
/// worker thread. Returns the previous clipboard text if it was captured.
pub fn paste_text(text: &str, options: &PasteOptions) -> Result<()> {
    if options.copy_only {
        return set_clipboard_text(text);
    }
    let previous = if options.restore_clipboard && !options.keep_on_clipboard {
        get_clipboard_text()
    } else {
        None
    };
    {
        let mut clipboard = arboard::Clipboard::new().context("opening clipboard")?;
        clipboard
            .set_text(text.to_owned())
            .context("writing clipboard")?;
    }
    std::thread::sleep(Duration::from_millis(
        options.paste_delay_ms.clamp(20, 1000),
    ));
    // If the floating HUD was clicked it took foreground; give it back to the
    // original target window before sending the paste chord.
    if let Some(hwnd) = options.target_hwnd {
        if hwnd != 0 && foreground_window().hwnd != hwnd {
            focus_window(hwnd);
            std::thread::sleep(Duration::from_millis(70));
        }
    }
    if options.terminal {
        send_combo(&[0x11, 0x10], 0x56); // Ctrl+Shift+V
    } else {
        send_combo(&[0x11], 0x56); // Ctrl+V
    }
    std::thread::sleep(Duration::from_millis(140));
    if options.send_return {
        // Only press Return if the intended window is still in front.
        let foreground = foreground_window().hwnd;
        let same = options
            .target_hwnd
            .map(|target| target == 0 || target == foreground)
            .unwrap_or(true);
        if same {
            tap_key(0x0D);
        }
    }
    if let Some(previous) = previous {
        std::thread::sleep(Duration::from_millis(180));
        let _ = set_clipboard_text(&previous);
    }
    Ok(())
}

#[cfg(windows)]
fn key_input(vk: u16, up: bool) -> windows::Win32::UI::Input::KeyboardAndMouse::INPUT {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn send_inputs(inputs: &[windows::Win32::UI::Input::KeyboardAndMouse::INPUT]) {
    use windows::Win32::UI::Input::KeyboardAndMouse::SendInput;
    // SAFETY: INPUT is a plain-old-data struct accepted by SendInput; slice is
    // valid for the duration of the call.
    unsafe {
        SendInput(
            inputs,
            std::mem::size_of::<windows::Win32::UI::Input::KeyboardAndMouse::INPUT>() as i32,
        );
    }
}

/// Press modifiers + key (for example Ctrl+V), then release in reverse order.
#[cfg(windows)]
pub fn send_combo(modifiers: &[u16], key: u16) {
    let mut inputs = Vec::with_capacity((modifiers.len() + 1) * 2);
    for m in modifiers {
        inputs.push(key_input(*m, false));
    }
    inputs.push(key_input(key, false));
    inputs.push(key_input(key, true));
    for m in modifiers.iter().rev() {
        inputs.push(key_input(*m, true));
    }
    send_inputs(&inputs);
}

#[cfg(not(windows))]
pub fn send_combo(_modifiers: &[u16], _key: u16) {}

#[cfg(windows)]
pub fn tap_key(vk: u16) {
    send_inputs(&[key_input(vk, false), key_input(vk, true)]);
}

#[cfg(not(windows))]
pub fn tap_key(_vk: u16) {}

/// Current foreground window info (exe name without extension, title, hwnd).
#[cfg(windows)]
pub fn foreground_window() -> ForegroundInfo {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    let mut info = ForegroundInfo::default();
    // SAFETY: standard Win32 queries on the foreground window; handles closed.
    unsafe {
        let hwnd = GetForegroundWindow();
        info.hwnd = hwnd.0 as isize;
        if hwnd.0.is_null() {
            return info;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 520];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    process,
                    PROCESS_NAME_FORMAT(0),
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                {
                    let full = String::from_utf16_lossy(&buf[..len as usize]);
                    let exe = std::path::Path::new(&full)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    info.is_self = exe == "berlivo-app";
                    info.exe_name = exe;
                }
                let _ = CloseHandle(process);
            }
        }
        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        if title_len > 0 {
            info.title = String::from_utf16_lossy(&title_buf[..title_len as usize]);
        }
    }
    info
}

#[cfg(not(windows))]
pub fn foreground_window() -> ForegroundInfo {
    ForegroundInfo::default()
}

/// Logical (egui-point) primary work area as (left, top, width, height), for
/// placing the floating dictation HUD over other apps.
#[cfg(windows)]
pub fn work_area_logical() -> Option<(f32, f32, f32, f32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    let mut rect = RECT::default();
    // SAFETY: standard work-area query into a stack RECT.
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut core::ffi::c_void),
            Default::default(),
        )
        .ok()?;
        // Physical pixels; the caller converts to egui points with the live
        // pixels_per_point (GetDeviceCaps can report 96 under DPI virtualization).
        Some((
            rect.left as f32,
            rect.top as f32,
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        ))
    }
}

#[cfg(not(windows))]
pub fn work_area_logical() -> Option<(f32, f32, f32, f32)> {
    None
}

// ---------------------------------------------------------------------------
// Layered clean-bar HUD window (per-pixel alpha: feathered cast shadow over
// any desktop content). It never steals focus on appearance, but clicking the
// bar focuses it so Enter/Space finish a recording and Esc cancels it.

#[cfg(windows)]
static HUD_LAYER_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static HUD_LAYER_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static HUD_KEY_TX: std::sync::Mutex<Option<crate::messages::UiSender>> =
    std::sync::Mutex::new(None);

/// Register the GUI command channel so the focused HUD window can emit
/// Enter/Space (finish) and Esc (cancel) transport actions.
#[cfg(windows)]
pub fn set_hud_key_sender(tx: crate::messages::UiSender) {
    if let Ok(mut slot) = HUD_KEY_TX.lock() {
        *slot = Some(tx);
    }
}

#[cfg(not(windows))]
pub fn set_hud_key_sender(_tx: crate::messages::UiSender) {}

/// Present one premultiplied sRGB RGBA frame (row-major, top-down, `width` x
/// `height` physical pixels) on the HUD's layered window at physical `(x, y)`.
/// Creates the window on first use. Returns true when the frame was uploaded.
#[cfg(windows)]
pub fn present_hud_layer(rgba: &[u8], width: usize, height: usize, x: i32, y: i32) -> bool {
    use std::sync::atomic::Ordering;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, RegisterClassW, ShowWindow, UpdateLayeredWindow,
        SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };

    unsafe extern "system" fn hud_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_LBUTTONDOWN};
        // Keyboard transport while the HUD window has focus: Enter/Space
        // finish a recording, Esc cancels it. The bar itself has no buttons.
        if msg == WM_KEYDOWN {
            let action = match wparam.0 as u32 {
                0x0D | 0x20 => Some(crate::messages::HudAction::Stop),
                0x1B => Some(crate::messages::HudAction::Cancel),
                _ => None,
            };
            if let Some(action) = action {
                if let Ok(slot) = HUD_KEY_TX.lock() {
                    if let Some(tx) = slot.as_ref() {
                        let _ = tx.send(crate::messages::AppCommand::Hud(action));
                    }
                }
                return LRESULT(0);
            }
        } else if msg == WM_LBUTTONDOWN {
            // Clicking the bar focuses the HUD so Enter/Space/Esc reach it.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
            }
        }
        // SAFETY: forwarding every other message to the default procedure.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return false;
    }
    // SAFETY: all handles are created and released in this scope; the DIB bits
    // pointer is valid until the bitmap is deleted at the end of the function.
    unsafe {
        let mut hwnd = HWND(HUD_LAYER_HWND.load(Ordering::Relaxed) as *mut core::ffi::c_void);
        if hwnd.0.is_null() {
            let class: Vec<u16> = "BerlivoHudLayer\0".encode_utf16().collect();
            let title: Vec<u16> = "Berlivo HUD\0".encode_utf16().collect();
            let Ok(module) = GetModuleHandleW(None) else {
                return false;
            };
            let hinstance = HINSTANCE(module.0);
            let wc = WNDCLASSW {
                lpfnWndProc: Some(hud_wnd_proc),
                hInstance: hinstance,
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc); // harmless if already registered
            let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            match CreateWindowExW(
                ex,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                -32000,
                -32000,
                1,
                1,
                HWND(std::ptr::null_mut()),
                None,
                hinstance,
                None,
            ) {
                Ok(h) => {
                    hwnd = h;
                    HUD_LAYER_HWND.store(h.0 as isize, Ordering::Relaxed);
                }
                Err(_) => return false,
            }
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let desktop = HWND(std::ptr::null_mut());
        let screen_dc = GetDC(desktop);
        let mem_dc = CreateCompatibleDC(screen_dc);
        let Ok(bitmap) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(desktop, screen_dc);
            return false;
        };
        if bits.is_null() {
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(mem_dc);
            ReleaseDC(desktop, screen_dc);
            return false;
        }
        // Framebuffer RGBA (premultiplied sRGB) -> DIB BGRA (premultiplied).
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, width * height * 4);
        for (i, px) in rgba
            .as_chunks::<4>()
            .0
            .iter()
            .take(width * height)
            .enumerate()
        {
            let o = i * 4;
            dst[o] = px[2];
            dst[o + 1] = px[1];
            dst[o + 2] = px[0];
            dst[o + 3] = px[3];
        }
        let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
        let pos = POINT { x, y };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let ok = UpdateLayeredWindow(
            hwnd,
            screen_dc,
            Some(&pos as *const POINT),
            Some(&size as *const SIZE),
            mem_dc,
            Some(&src as *const POINT),
            COLORREF(0),
            Some(&blend as *const BLENDFUNCTION),
            ULW_ALPHA,
        )
        .is_ok();
        if ok && !HUD_LAYER_SHOWN.swap(true, Ordering::Relaxed) {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(desktop, screen_dc);
        ok
    }
}

#[cfg(not(windows))]
pub fn present_hud_layer(_rgba: &[u8], _width: usize, _height: usize, _x: i32, _y: i32) -> bool {
    false
}

/// Hide the layered HUD window (kept alive for the next recording).
#[cfg(windows)]
pub fn hide_hud_layer() {
    use std::sync::atomic::Ordering;
    if !HUD_LAYER_SHOWN.swap(false, Ordering::Relaxed) {
        return;
    }
    let raw = HUD_LAYER_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // SAFETY: HWND was created by present_hud_layer on this UI thread.
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(windows))]
pub fn hide_hud_layer() {}

/// Ask DWM for rounded window corners on the frameless main window (Windows 11
/// `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND`). Loaded dynamically from
/// `dwmapi.dll`, so no extra crate feature is needed; no-op on Windows 10.
/// Returns true when the attribute was applied.
#[cfg(windows)]
pub fn round_window_corners(title: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{FreeLibrary, HWND};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    type DwmSetWindowAttributeFn =
        unsafe extern "system" fn(HWND, u32, *const core::ffi::c_void, u32) -> i32;

    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let lib: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
    // SAFETY: Resolve DwmSetWindowAttribute at runtime; pointers are valid for
    // the duration of the calls and the library handle is freed afterwards.
    unsafe {
        let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else {
            return false;
        };
        if hwnd.0.is_null() {
            return false;
        }
        let Ok(module) = LoadLibraryW(PCWSTR(lib.as_ptr())) else {
            return false;
        };
        let Some(proc) = GetProcAddress(module, windows::core::s!("DwmSetWindowAttribute")) else {
            let _ = FreeLibrary(module);
            return false;
        };
        let set: DwmSetWindowAttributeFn = std::mem::transmute(proc);
        // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2.
        let round: u32 = 2;
        let ok = set(
            hwnd,
            33,
            &round as *const u32 as *const core::ffi::c_void,
            4,
        ) == 0;
        let _ = FreeLibrary(module);
        ok
    }
}

#[cfg(not(windows))]
pub fn round_window_corners(_title: &str) -> bool {
    false
}

/// Short tone kinds.
#[derive(Clone, Copy, Debug)]
pub enum Tone {
    Start,
    Stop,
    Cancel,
    Error,
}

/// Play a synthesized feedback sound for the chosen theme. The WAV is written
/// to a temp file and played asynchronously through PlaySound, which replaces
/// any previous tone and honours the volume setting.
pub fn play_tone(kind: Tone, theme: &str, volume: f32) {
    if volume <= 0.01 {
        return;
    }
    let theme = theme.to_owned();
    std::thread::spawn(move || {
        let core_kind = match kind {
            Tone::Start => berlivo_core::sounds::ToneKind::Start,
            Tone::Stop => berlivo_core::sounds::ToneKind::Stop,
            Tone::Cancel => berlivo_core::sounds::ToneKind::Cancel,
            Tone::Error => berlivo_core::sounds::ToneKind::Error,
        };
        let wav = berlivo_core::sounds::pattern(&theme, core_kind, volume);
        if wav.is_empty() {
            return;
        }
        let dir = std::env::temp_dir().join("Berlivo Sounds");
        let _ = std::fs::create_dir_all(&dir);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!("{theme}-{kind:?}-{stamp}.wav").to_lowercase());
        if std::fs::write(&path, wav).is_ok() {
            crate::windows_audio::play_wav_async(&path);
            // Best-effort cleanup of old temp sound files; PlaySound keeps its
            // own handle to the file while playing.
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    if entry.path() != path {
                        if let Ok(meta) = entry.metadata() {
                            if let Ok(modified) = meta.modified() {
                                if modified
                                    .elapsed()
                                    .map(|d| d.as_secs() > 300)
                                    .unwrap_or(false)
                                {
                                    let _ = std::fs::remove_file(entry.path());
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}

/// Press the media Play/Pause key (used for "Pause media while dictating").
pub fn send_media_key() {
    tap_key(0xB3);
}

/// Bring a window to the foreground (used before pasting when the floating
/// HUD was clicked and took focus).
#[cfg(windows)]
pub fn focus_window(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
        ShowWindow, SW_RESTORE,
    };
    if hwnd == 0 {
        return;
    }
    // SAFETY: all handles are Win32 window/thread handles; AttachThreadInput
    // pairs are detached before returning.
    unsafe {
        let target = HWND(hwnd as *mut core::ffi::c_void);
        let foreground = GetForegroundWindow();
        let current_thread = GetCurrentThreadId();
        let foreground_thread = if foreground.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, None)
        };
        let target_thread = GetWindowThreadProcessId(target, None);
        let attach_foreground = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, true).as_bool();
        let attach_target = target_thread != 0
            && target_thread != current_thread
            && AttachThreadInput(current_thread, target_thread, true).as_bool();
        let _ = ShowWindow(target, SW_RESTORE);
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        if attach_target {
            let _ = AttachThreadInput(current_thread, target_thread, false);
        }
        if attach_foreground {
            let _ = AttachThreadInput(current_thread, foreground_thread, false);
        }
    }
}

#[cfg(not(windows))]
pub fn focus_window(_hwnd: isize) {}

#[cfg(windows)]
struct ParkedWindow {
    hwnd: isize,
    ex_style: isize,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    maximized: bool,
}

#[cfg(windows)]
static PARKED_WINDOW: std::sync::Mutex<Option<ParkedWindow>> = std::sync::Mutex::new(None);

/// Hide the main window to the tray while keeping it *visible* to winit.
///
/// winit/eframe only delivers `RedrawRequested` (and therefore runs `update`)
/// for a shown window; `ShowWindow(SW_HIDE)` stops the update loop, so tray
/// menu items, global shortcuts and local-API calls would not be processed
/// until the window is restored. Instead the window is parked far off-screen
/// without a taskbar/Alt-Tab button (`WS_EX_TOOLWINDOW`) but stays shown, so
/// redraw requests keep waking the UI thread immediately.
#[cfg(windows)]
pub fn park_window(title: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, GetWindowRect, IsZoomed, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE,
        SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Win32 window style/position calls on the live main window; all
    // structs are initialized and the title is NUL-terminated.
    unsafe {
        let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else {
            return false;
        };
        if hwnd.0.is_null() {
            return false;
        }
        let mut guard = match PARKED_WINDOW.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        if guard.is_some() {
            return true;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let maximized = IsZoomed(hwnd).as_bool();
        let width = (rect.right - rect.left).max(640);
        let height = (rect.bottom - rect.top).max(480);
        let parked_style = (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, parked_style);
        let _ = SetWindowPos(
            hwnd,
            HWND(std::ptr::null_mut()),
            -32000,
            -32000,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        *guard = Some(ParkedWindow {
            hwnd: hwnd.0 as isize,
            ex_style,
            left: rect.left,
            top: rect.top,
            width,
            height,
            maximized,
        });
        true
    }
}

#[cfg(not(windows))]
pub fn park_window(_title: &str) -> bool {
    false
}

/// Re-assert the parked tray state on a hidden launch window.
///
/// When the window is first created with `visible = false`, winit/eframe may
/// re-apply its own stored window flags and visibility *after* the first-frame
/// `park_window` call, which restores `WS_EX_APPWINDOW` and winit's own
/// off-screen position. Called every frame while hidden; cheap (three Win32
/// queries) and a no-op once the window is parked correctly. Returns `true`
/// when the window is (still) parked or not found yet.
#[cfg(windows)]
pub fn ensure_parked(title: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos,
        GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Win32 style/position calls on the live main window.
    unsafe {
        let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else {
            return true;
        };
        if hwnd.0.is_null() {
            return true;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return true;
        }
        let toolwindow = (ex_style & WS_EX_TOOLWINDOW.0 as isize) != 0
            && (ex_style & WS_EX_APPWINDOW.0 as isize) == 0;
        let offscreen = rect.left <= -10000 && rect.top <= -10000;
        if toolwindow && offscreen {
            return true;
        }
        if !toolwindow {
            let parked_style =
                (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, parked_style);
        }
        let width = (rect.right - rect.left).max(640);
        let height = (rect.bottom - rect.top).max(480);
        let _ = SetWindowPos(
            hwnd,
            HWND(std::ptr::null_mut()),
            -32000,
            -32000,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        true
    }
}

#[cfg(not(windows))]
pub fn ensure_parked(_title: &str) -> bool {
    true
}

/// Restore the main window from its parked tray state.
#[cfg(windows)]
pub fn restore_window(_title: &str) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, SW_SHOWMAXIMIZED,
    };
    let parked = match PARKED_WINDOW.lock() {
        Ok(mut guard) => guard.take(),
        Err(_) => None,
    };
    let Some(p) = parked else {
        return false;
    };
    // SAFETY: p.hwnd was captured from the live main window while parking.
    unsafe {
        let hwnd = HWND(p.hwnd as *mut core::ffi::c_void);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, p.ex_style);
        let _ = SetWindowPos(
            hwnd,
            HWND(std::ptr::null_mut()),
            p.left,
            p.top,
            p.width,
            p.height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
        focus_window(p.hwnd);
        // focus_window uses SW_RESTORE; re-apply maximize afterwards so a
        // window hidden from a maximized state comes back maximized.
        if p.maximized {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    true
}

#[cfg(not(windows))]
pub fn restore_window(_title: &str) -> bool {
    false
}

// ---------------------------------------------------------------------------
// Main-window placement persistence (size, position, maximized)

use berlivo_core::settings::WindowPlacement;

/// Minimum main-window size in logical points (matches `.with_min_inner_size`).
pub const MIN_WINDOW_LOGICAL: (f32, f32) = (1000.0, 600.0);

/// Initial main-window geometry passed to eframe (`ViewportBuilder`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaunchGeometry {
    pub size: [f32; 2],
    pub position: Option<[f32; 2]>,
    pub maximized: bool,
}

/// Clamp a desired window rectangle (physical pixels) into a monitor work
/// area while preserving the minimum 1000×600 logical window size whenever the
/// work area is large enough. When `center` is true the result is centered in
/// the work area instead of keeping the desired x/y (used when the saved
/// monitor is gone).
pub fn clamp_window_rect(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    work_left: i32,
    work_top: i32,
    work_width: i32,
    work_height: i32,
    scale: f32,
    center: bool,
) -> (i32, i32, i32, i32) {
    let scale = if scale.is_finite() {
        scale.max(0.75)
    } else {
        1.0
    };
    let work_w = work_width.max(1);
    let work_h = work_height.max(1);
    let min_w = ((MIN_WINDOW_LOGICAL.0 * scale).round() as i32).clamp(1, work_w);
    let min_h = ((MIN_WINDOW_LOGICAL.1 * scale).round() as i32).clamp(1, work_h);
    let w = width.max(1).clamp(min_w, work_w);
    let h = height.max(1).clamp(min_h, work_h);
    let max_x = work_left + (work_w - w).max(0);
    let max_y = work_top + (work_h - h).max(0);
    let cx = if center {
        work_left + (work_w - w) / 2
    } else {
        x.clamp(work_left, max_x)
    };
    let cy = if center {
        work_top + (work_h - h) / 2
    } else {
        y.clamp(work_top, max_y)
    };
    (cx, cy, w, h)
}

#[cfg(windows)]
fn ensure_dpi_awareness() {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // SAFETY: process-wide DPI awareness opt-in; harmless when already set
    // (winit keeps the same per-monitor v2 awareness).
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Work area (physical px), scale factor and whether `rect` intersects any
/// monitor. Falls back to the primary monitor when the saved monitor is gone.
#[cfg(windows)]
fn monitor_work_area_for(
    rect: &windows::Win32::Foundation::RECT,
) -> Option<(windows::Win32::Foundation::RECT, f32, bool)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI};
    // SAFETY: monitor queries use initialized RECT/POINT/MONITORINFO values.
    unsafe {
        let monitor = MonitorFromRect(rect, MONITOR_DEFAULTTONULL);
        let (monitor, intersects) = if monitor.0.is_null() {
            let center = POINT {
                x: rect.left + (rect.right - rect.left) / 2,
                y: rect.top + (rect.bottom - rect.top) / 2,
            };
            let fallback = MonitorFromPoint(center, MONITOR_DEFAULTTOPRIMARY);
            let fallback = if fallback.0.is_null() {
                MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONEAREST)
            } else {
                fallback
            };
            (fallback, false)
        } else {
            (monitor, true)
        };
        if monitor.0.is_null() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let mut dx = 0u32;
        let mut dy = 0u32;
        let dpi =
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0 {
                dx
            } else {
                GetDpiForSystem().max(96)
            };
        Some((info.rcWork, (dpi as f32 / 96.0).max(0.75), intersects))
    }
}

/// Compute the initial viewport geometry from the saved placement (clamped to
/// a visible monitor work area), or the default centered 1200×760 window.
#[cfg(windows)]
pub fn launch_geometry(
    saved: Option<&WindowPlacement>,
    desired_w: f32,
    desired_h: f32,
) -> LaunchGeometry {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    ensure_dpi_awareness();
    if let Some(saved) = saved {
        let rect = RECT {
            left: saved.x,
            top: saved.y,
            right: saved.x.saturating_add(saved.width.max(1)),
            bottom: saved.y.saturating_add(saved.height.max(1)),
        };
        if let Some((work, scale, intersects)) = monitor_work_area_for(&rect) {
            let (x, y, w, h) = clamp_window_rect(
                saved.x,
                saved.y,
                saved.width,
                saved.height,
                work.left,
                work.top,
                work.right - work.left,
                work.bottom - work.top,
                scale,
                !intersects,
            );
            return LaunchGeometry {
                size: [w as f32 / scale, h as f32 / scale],
                position: Some([x as f32 / scale, y as f32 / scale]),
                maximized: saved.maximized,
            };
        }
    }
    let mut rect = RECT::default();
    // SAFETY: SystemParametersInfoW writes into a live RECT for SPI_GETWORKAREA.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut core::ffi::c_void),
            Default::default(),
        )
        .is_ok()
    };
    if ok {
        // Screen DC DPI reflects the actual display scale under per-monitor awareness.
        let dpi = unsafe {
            let dc = GetDC(None);
            let value = if dc.is_invalid() {
                96
            } else {
                GetDeviceCaps(dc, LOGPIXELSX)
            };
            ReleaseDC(None, dc);
            value
        };
        let scale = (dpi as f32 / 96.0).max(0.75);
        let work_w = (rect.right - rect.left) as f32 / scale;
        let work_h = (rect.bottom - rect.top) as f32 / scale;
        let w = desired_w.min((work_w - 24.0).max(800.0));
        let h = desired_h.min((work_h - 24.0).max(560.0));
        let x = rect.left as f32 / scale + ((work_w - w) * 0.5).max(0.0);
        let y = rect.top as f32 / scale + ((work_h - h) * 0.5).max(0.0);
        return LaunchGeometry {
            size: [w, h],
            position: Some([x, y]),
            maximized: false,
        };
    }
    LaunchGeometry {
        size: [desired_w, desired_h],
        position: None,
        maximized: false,
    }
}

#[cfg(not(windows))]
pub fn launch_geometry(
    saved: Option<&WindowPlacement>,
    desired_w: f32,
    desired_h: f32,
) -> LaunchGeometry {
    LaunchGeometry {
        size: [desired_w, desired_h],
        position: None,
        maximized: saved.is_some_and(|s| s.maximized),
    }
}

/// Apply a saved placement to the live main window in physical pixels:
/// clamp to the nearest monitor work area and re-maximize when needed.
/// Returns the placement actually applied (may differ from `saved` after
/// clamping), or `None` when the window was not found. Used on the first frame
/// so multi-monitor/DPI setups land pixel-exactly regardless of logical coords.
#[cfg(windows)]
pub fn apply_saved_window_placement(
    title: &str,
    saved: &WindowPlacement,
) -> Option<WindowPlacement> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsZoomed, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE,
        SW_SHOWMAXIMIZED,
    };
    ensure_dpi_awareness();
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Win32 window calls on the live main window; title is NUL-terminated.
    unsafe {
        let hwnd = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())).ok()?;
        if hwnd.0.is_null() {
            return None;
        }
        let rect = RECT {
            left: saved.x,
            top: saved.y,
            right: saved.x.saturating_add(saved.width.max(1)),
            bottom: saved.y.saturating_add(saved.height.max(1)),
        };
        let (work, scale, intersects) = monitor_work_area_for(&rect)?;
        let (x, y, w, h) = clamp_window_rect(
            saved.x,
            saved.y,
            saved.width,
            saved.height,
            work.left,
            work.top,
            work.right - work.left,
            work.bottom - work.top,
            scale,
            !intersects,
        );
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetWindowPos(
            hwnd,
            HWND(std::ptr::null_mut()),
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if saved.maximized {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        }
        Some(WindowPlacement {
            x,
            y,
            width: w,
            height: h,
            maximized: saved.maximized,
        })
    }
}

#[cfg(not(windows))]
pub fn apply_saved_window_placement(
    _title: &str,
    _saved: &WindowPlacement,
) -> Option<WindowPlacement> {
    None
}

/// Current main-window placement in physical pixels. While maximized this
/// reports the restored (normal) rectangle via `GetWindowPlacement` so the
/// size survives a maximized session. Returns `None` when the window is not
/// found, parked off-screen or minimized.
#[cfg(windows)]
pub fn window_placement(title: &str) -> Option<WindowPlacement> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowPlacement, GetWindowRect, IsZoomed, WINDOWPLACEMENT,
    };
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: window queries on the live main window; values are initialized.
    unsafe {
        let hwnd = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())).ok()?;
        if hwnd.0.is_null() {
            return None;
        }
        let maximized = IsZoomed(hwnd).as_bool();
        let mut rect = RECT::default();
        let mut have_normal = false;
        if maximized {
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut placement).is_ok() {
                let normal = placement.rcNormalPosition;
                let w = normal.right - normal.left;
                let h = normal.bottom - normal.top;
                if w >= 100 && h >= 100 && normal.left > -10000 && normal.top > -10000 {
                    rect = normal;
                    have_normal = true;
                }
            }
        }
        if !have_normal && GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        // Parked (-32000,-32000) and minimized windows are not worth saving.
        if width < 100 || height < 100 || rect.left <= -10000 || rect.top <= -10000 {
            return None;
        }
        Some(WindowPlacement {
            x: rect.left,
            y: rect.top,
            width,
            height,
            maximized,
        })
    }
}

#[cfg(not(windows))]
pub fn window_placement(_title: &str) -> Option<WindowPlacement> {
    None
}

/// Running process names (lower-case exe names with extension).
#[cfg(windows)]
pub fn running_process_names() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut names = Vec::new();
    // SAFETY: snapshot handle is closed before returning; entry struct is POD.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                if !name.is_empty() {
                    names.push(name);
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    names
}

#[cfg(not(windows))]
pub fn running_process_names() -> Vec<String> {
    Vec::new()
}

/// Titles of visible top-level windows.
#[cfg(windows)]
pub fn visible_window_titles() -> Vec<String> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };
    struct Collector {
        titles: Vec<String>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Collector passed from EnumWindows below.
        let collector = unsafe { &mut *(lparam.0 as *mut Collector) };
        // SAFETY: standard window queries on a valid HWND from EnumWindows.
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let len = GetWindowTextLengthW(hwnd);
                if len > 0 && len < 512 {
                    let mut buf = [0u16; 512];
                    let read = GetWindowTextW(hwnd, &mut buf);
                    if read > 0 {
                        collector
                            .titles
                            .push(String::from_utf16_lossy(&buf[..read as usize]));
                    }
                }
            }
        }
        BOOL(1)
    }
    let mut collector = Collector { titles: Vec::new() };
    // SAFETY: callback only accesses the collector for the duration of the call.
    unsafe {
        let _ = EnumWindows(
            Some(callback),
            LPARAM(&mut collector as *mut Collector as isize),
        );
    }
    collector.titles
}

#[cfg(not(windows))]
pub fn visible_window_titles() -> Vec<String> {
    Vec::new()
}

/// Heuristic active call detection: running processes + visible window titles.
pub fn detect_call_apps() -> Vec<(String, String)> {
    let processes = running_process_names();
    let titles = visible_window_titles();
    berlivo_core::meetings::detect_call_apps(&processes, &titles)
}

/// Keyboard layout id (e.g. `0x0409`) of the foreground window's thread.
#[cfg(windows)]
pub fn foreground_keyboard_layout() -> Option<String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: plain Win32 queries; no handles retained.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let tid = GetWindowThreadProcessId(hwnd, None);
        let hkl = GetKeyboardLayout(tid);
        let id = (hkl.0 as usize) & 0xFFFF;
        if id == 0 {
            None
        } else {
            Some(format!("0x{id:04X}"))
        }
    }
}

#[cfg(not(windows))]
pub fn foreground_keyboard_layout() -> Option<String> {
    None
}

/// Ask the foreground window to switch keyboard layout (`0x0409` style).
#[cfg(windows)]
pub fn switch_foreground_keyboard_layout(layout_id: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
    };
    let cleaned = layout_id
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    let Ok(id) = u32::from_str_radix(cleaned, 16) else {
        return false;
    };
    // SAFETY: PostMessage with WM_INPUTLANGCHANGEREQUEST takes the HKL in lParam.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        PostMessageW(
            hwnd,
            WM_INPUTLANGCHANGEREQUEST,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(id as isize),
        )
        .is_ok()
    }
}

#[cfg(not(windows))]
pub fn switch_foreground_keyboard_layout(_layout_id: &str) -> bool {
    false
}

/// Ensure only one Berlivo GUI runs per user session.
#[cfg(windows)]
pub fn acquire_single_instance() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "Local\\BerlivoAppInstance\0".encode_utf16().collect();
    // SAFETY: name is NUL-terminated; returned handle is held for process life.
    unsafe {
        let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(handle)
    }
}

#[cfg(not(windows))]
pub fn acquire_single_instance() -> Option<()> {
    Some(())
}

/// Capture the primary screen to an RGBA buffer. Returns (width, height, rgba).
#[cfg(windows)]
pub fn capture_screen_rgba() -> Result<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HGDIOBJ, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    // SAFETY: GDI handles are released at the end of the function; buffer is
    // sized from the screen metrics and validated before copying.
    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN).max(1);
        let height = GetSystemMetrics(SM_CYSCREEN).max(1);
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            anyhow::bail!("GetDC failed");
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
        let _ = BitBlt(mem_dc, 0, 0, width, height, screen_dc, 0, 0, SRCCOPY);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            mem_dc,
            bitmap,
            0,
            height as u32,
            Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        if lines == 0 {
            anyhow::bail!("GetDIBits returned no rows");
        }
        // BGRA -> RGBA, alpha 255.
        let mut rgba = vec![0u8; bgra.len()];
        for i in (0..bgra.len()).step_by(4) {
            rgba[i] = bgra[i + 2];
            rgba[i + 1] = bgra[i + 1];
            rgba[i + 2] = bgra[i];
            rgba[i + 3] = 255;
        }
        Ok((width as u32, height as u32, rgba))
    }
}

#[cfg(not(windows))]
pub fn capture_screen_rgba() -> Result<(u32, u32, Vec<u8>)> {
    anyhow::bail!("screenshots are implemented on Windows only")
}

/// Capture the screen and put it on the clipboard as an image (Copy-only).
pub fn copy_screen_to_clipboard() -> Result<()> {
    let (width, height, rgba) = capture_screen_rgba()?;
    let mut clipboard = arboard::Clipboard::new().context("opening clipboard")?;
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Owned(rgba),
        })
        .context("copying screenshot")?;
    Ok(())
}

/// Capture the screen, save a PNG in `folder`, copy it to the clipboard, and
/// return the file path.
pub fn take_screenshot(folder: &std::path::Path, copy: bool) -> Result<PathBuf> {
    let (width, height, rgba) = capture_screen_rgba()?;
    std::fs::create_dir_all(folder)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    let path = folder.join(format!("Berlivo {stamp}.png"));
    let image = image::RgbaImage::from_raw(width, height, rgba.clone())
        .context("building screenshot image")?;
    image.save(&path).context("saving screenshot PNG")?;
    if copy {
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            let _ = clipboard.set_image(arboard::ImageData {
                width: width as usize,
                height: height as usize,
                bytes: std::borrow::Cow::Owned(rgba),
            });
        }
    }
    Ok(path)
}

/// Set the explicit Windows AppUserModelID for taskbar grouping/jump lists.
#[cfg(windows)]
pub fn set_app_user_model_id() {
    use windows::core::PCWSTR;
    let id: Vec<u16> = "Berliandro.Berlivo\0".encode_utf16().collect();
    // SAFETY: id is NUL-terminated and lives for the duration of the call.
    unsafe {
        let _ =
            windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr()));
    }
}

#[cfg(not(windows))]
pub fn set_app_user_model_id() {}

/// Show a native error dialog. A windowed release exe has no console, so this
/// is the only visible channel for fatal startup errors.
#[cfg(windows)]
pub fn show_error_dialog(title: &str, message: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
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
pub fn show_error_dialog(title: &str, message: &str) {
    eprintln!("{title}: {message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_window_rect_keeps_placement_inside_visible_work_area() {
        // Already valid on the primary monitor: unchanged.
        assert_eq!(
            clamp_window_rect(540, 330, 1800, 1140, 0, 0, 2880, 1680, 1.5, false),
            (540, 330, 1800, 1140)
        );
        // Moved off the right/bottom edge: clamped flush into the work area.
        assert_eq!(
            clamp_window_rect(2000, 1000, 1800, 1140, 0, 0, 2880, 1680, 1.5, false),
            (1080, 540, 1800, 1140)
        );
        // Negative coordinates on a monitor to the left are valid.
        assert_eq!(
            clamp_window_rect(-1850, 200, 1800, 1140, -1920, 0, 1920, 1040, 1.0, false),
            (-1850, 0, 1800, 1040)
        );
        // Partly past the right edge of a left-side monitor: pulled flush.
        assert_eq!(
            clamp_window_rect(-1700, 200, 1800, 1140, -1920, 0, 1920, 1040, 1.0, false),
            (-1800, 0, 1800, 1040)
        );
        // Disconnected monitor: centered in the work area, size clamped to it.
        assert_eq!(
            clamp_window_rect(5000, 4000, 2200, 1400, 0, 0, 1920, 1040, 1.0, true),
            (0, 0, 1920, 1040)
        );
        // Too small: bumped to the 1000×600 logical minimum (×1.5 at 150% DPI).
        assert_eq!(
            clamp_window_rect(100, 100, 800, 500, 0, 0, 2880, 1680, 1.5, false),
            (100, 100, 1500, 900)
        );
        // Work area smaller than the minimum: fills the work area instead.
        assert_eq!(
            clamp_window_rect(10, 10, 1500, 900, 0, 0, 1024, 700, 1.5, false),
            (0, 0, 1024, 700)
        );
    }
}
