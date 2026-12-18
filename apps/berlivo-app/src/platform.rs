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

/// Move a top-level window by title to physical pixel (x, y), keeping it
/// topmost without changing size or activation. Used to pin the floating HUD
/// after egui creates its viewport (avoids DPI-point conversion ambiguity).
#[cfg(windows)]
pub fn move_window_by_title(title: &str, x: i32, y: i32) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
    };
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: title is NUL-terminated; SetWindowPos only repositions the found HWND.
    unsafe {
        match FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) {
            Ok(hwnd) if !hwnd.0.is_null() => {
                SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE).is_ok()
            }
            _ => false,
        }
    }
}

#[cfg(not(windows))]
pub fn move_window_by_title(_title: &str, _x: i32, _y: i32) -> bool {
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
