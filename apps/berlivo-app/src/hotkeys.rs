//! Global shortcut listener using a Windows low-level keyboard hook.
//!
//! Supports modifier chords ("ctrl+shift+space"), single keys ("f9"), and
//! modifier-only hold shortcuts ("right-alt"). Hold, toggle, double-tap lock
//! (short press releases wait 280 ms so a second press can lock instead),
//! cancel, paste-last and meeting shortcuts all share this hook.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use crate::messages::{AppCommand, HotkeyAction, HotkeyKind};

/// Set by the app so the hook can take Escape only while a toggled/locked
/// recording is active.
static RECORDING_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Developer/testing escape hatch: when `BERLIVO_DEV_INJECTED=1`, the hook
/// also reacts to synthetic SendInput events so an end-to-end test can drive
/// the shortcut. Off by default (our own paste keystrokes are ignored).
fn dev_accept_injected() -> bool {
    static ACCEPT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ACCEPT.get_or_init(|| std::env::var("BERLIVO_DEV_INJECTED").is_ok_and(|v| v == "1"))
}

/// Tell the hook whether a recording is active (for cancel suppression).
pub fn set_recording_active(active: bool) {
    RECORDING_ACTIVE.store(active, Ordering::Relaxed);
}

const MOD_CTRL: u8 = 1;
const MOD_ALT: u8 = 2;
const MOD_SHIFT: u8 = 4;
const MOD_WIN: u8 = 8;

const VK_ESCAPE: u16 = 0x1B;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LALT: u16 = 0xA4;
const VK_RALT: u16 = 0xA5;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;

/// A parsed shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    /// Required generic modifier mask.
    pub mods: u8,
    /// Optional specific modifier side requirement, e.g. right Alt.
    pub side: Option<(u8, bool)>,
    /// Trigger key, or `None` for a modifier-only shortcut.
    pub key: Option<u16>,
    /// Whether this shortcut is a pure modifier chord.
    pub modifier_only: bool,
    pub display: String,
}

/// Parse settings/Hex-style shortcut strings.
pub fn parse_binding(text: &str) -> Option<Binding> {
    let raw = text.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("null") || raw.eq_ignore_ascii_case("none") {
        return None;
    }
    let tokens: Vec<String> = raw
        .split('+')
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let mut mods = 0u8;
    let mut side: Option<(u8, bool)> = None;
    let mut key: Option<u16> = None;
    let mut labels: Vec<String> = Vec::new();
    for token in &tokens {
        let normalized = token.replace(['-', '_', ' '], " ");
        let t = normalized.as_str();
        let (flag, specify_side): (u8, Option<bool>) = match t {
            "ctrl" | "control" | "ctl" => (MOD_CTRL, None),
            "left ctrl" | "left control" | "lctrl" => (MOD_CTRL, Some(false)),
            "right ctrl" | "right control" | "rctrl" => (MOD_CTRL, Some(true)),
            "alt" | "option" | "opt" => (MOD_ALT, None),
            "left alt" | "left option" | "lalt" => (MOD_ALT, Some(false)),
            "right alt" | "right option" | "ralt" | "altgr" => (MOD_ALT, Some(true)),
            "shift" => (MOD_SHIFT, None),
            "left shift" | "lshift" => (MOD_SHIFT, Some(false)),
            "right shift" | "rshift" => (MOD_SHIFT, Some(true)),
            "win" | "windows" | "super" | "meta" | "cmd" | "command" => (MOD_WIN, None),
            "left win" | "lwin" => (MOD_WIN, Some(false)),
            "right win" | "rwin" => (MOD_WIN, Some(true)),
            _ => (0, None),
        };
        if flag != 0 {
            mods |= flag;
            if let Some(right) = specify_side {
                side = Some((flag, right));
            }
            labels.push(pretty_mod(flag, specify_side));
            continue;
        }
        if key.is_some() {
            return None; // two non-modifier keys
        }
        let parsed = parse_key(t).or_else(|| token_to_vk(token))?;
        key = Some(parsed);
        labels.push(pretty_key(parsed));
    }
    let modifier_only = key.is_none();
    if modifier_only && mods == 0 {
        return None;
    }
    Some(Binding {
        mods,
        side,
        key,
        modifier_only,
        display: labels.join(" + "),
    })
}

fn pretty_mod(flag: u8, right: Option<bool>) -> String {
    let name = match flag {
        MOD_CTRL => "Ctrl",
        MOD_ALT => "Alt",
        MOD_SHIFT => "Shift",
        _ => "Win",
    };
    match right {
        Some(true) => format!("Right {name}"),
        Some(false) => format!("Left {name}"),
        None => name.to_owned(),
    }
}

fn pretty_key(vk: u16) -> String {
    match vk {
        0x20 => "Space".into(),
        0x0D => "Enter".into(),
        0x1B => "Escape".into(),
        0x09 => "Tab".into(),
        0x08 => "Backspace".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => format!("Key {vk:#x}"),
    }
}

fn parse_key(t: &str) -> Option<u16> {
    Some(match t {
        "space" | "spacebar" => 0x20,
        "enter" | "return" => 0x0D,
        "escape" | "esc" => VK_ESCAPE,
        "tab" => 0x09,
        "backspace" => 0x08,
        "insert" | "ins" => 0x2D,
        "delete" | "del" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "page up" | "pgup" => 0x21,
        "pagedown" | "page down" | "pgdn" => 0x22,
        "left" | "left arrow" => 0x25,
        "up" | "up arrow" => 0x26,
        "right" | "right arrow" => 0x27,
        "down" | "down arrow" => 0x28,
        "`" | "backtick" | "grave" => 0xC0,
        "-" | "minus" => 0xBD,
        "=" | "equals" => 0xBB,
        "[" | "left bracket" | "bracketleft" => 0xDB,
        "]" | "right bracket" | "bracketright" => 0xDD,
        "\\" | "backslash" => 0xDC,
        ";" | "semicolon" => 0xBA,
        "'" | "quote" | "apostrophe" => 0xDE,
        "," | "comma" => 0xBC,
        "." | "period" | "dot" => 0xBE,
        "/" | "slash" => 0xBF,
        _ => {
            if let Some(rest) = t.strip_prefix('f') {
                if let Ok(n) = rest.parse::<u16>() {
                    if (1..=24).contains(&n) {
                        return Some(0x70 + n - 1);
                    }
                }
            }
            if t.len() == 1 {
                let c = t.chars().next()?;
                if c.is_ascii_alphabetic() {
                    return Some(c.to_ascii_uppercase() as u16);
                }
                if c.is_ascii_digit() {
                    return Some(c as u16);
                }
            }
            return None;
        }
    })
}

fn token_to_vk(token: &str) -> Option<u16> {
    let c = token.chars().next()?;
    if token.chars().count() == 1 && c.is_ascii_alphanumeric() {
        return Some(c.to_ascii_uppercase() as u16);
    }
    None
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        VK_LCONTROL | VK_RCONTROL | VK_LALT | VK_RALT | VK_LSHIFT | VK_RSHIFT | VK_LWIN | VK_RWIN
    )
}

fn vk_mod_flag(vk: u16) -> u8 {
    match vk {
        VK_LCONTROL | VK_RCONTROL => MOD_CTRL,
        VK_LALT | VK_RALT => MOD_ALT,
        VK_LSHIFT | VK_RSHIFT => MOD_SHIFT,
        VK_LWIN | VK_RWIN => MOD_WIN,
        _ => 0,
    }
}

#[derive(Clone)]
struct BindingState {
    action: HotkeyAction,
    binding: Binding,
    active: bool,
    press_started: Option<Instant>,
    pending_release: Option<Instant>,
    released_timestamp: Option<Instant>,
    double_tap_active: bool,
}

struct HookState {
    bindings: Vec<BindingState>,
    pressed: Vec<u16>,
    double_tap_lock: bool,
    hold_through_keys: bool,
    /// Share trigger chords with other apps instead of swallowing them.
    share_shortcut: bool,
    tx: Sender<AppCommand>,
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

fn emit(tx: &Sender<AppCommand>, action: HotkeyAction, kind: HotkeyKind) {
    let _ = tx.send(AppCommand::Hotkey(action, kind));
}

fn modifiers_satisfied(binding: &Binding, pressed: &[u16]) -> bool {
    let has = |vk: u16| pressed.contains(&vk);
    let generic = |flag: u8| match flag {
        MOD_CTRL => has(VK_LCONTROL) || has(VK_RCONTROL),
        MOD_ALT => has(VK_LALT) || has(VK_RALT),
        MOD_SHIFT => has(VK_LSHIFT) || has(VK_RSHIFT),
        MOD_WIN => has(VK_LWIN) || has(VK_RWIN),
        _ => false,
    };
    let flags = [MOD_CTRL, MOD_ALT, MOD_SHIFT, MOD_WIN];
    for flag in flags {
        if binding.mods & flag != 0 && !generic(flag) {
            return false;
        }
    }
    if let Some((flag, right)) = binding.side {
        let ok = match (flag, right) {
            (MOD_CTRL, true) => has(VK_RCONTROL),
            (MOD_CTRL, false) => has(VK_LCONTROL),
            (MOD_ALT, true) => has(VK_RALT),
            (MOD_ALT, false) => has(VK_LALT),
            (MOD_SHIFT, true) => has(VK_RSHIFT),
            (MOD_SHIFT, false) => has(VK_LSHIFT),
            (MOD_WIN, true) => has(VK_RWIN),
            (MOD_WIN, false) => has(VK_LWIN),
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

fn binding_active(binding: &Binding, pressed: &[u16]) -> bool {
    if !modifiers_satisfied(binding, pressed) {
        return false;
    }
    match binding.key {
        Some(key) => pressed.contains(&key),
        None => true,
    }
}

fn action_uses_double_tap(action: HotkeyAction) -> bool {
    matches!(action, HotkeyAction::Main | HotkeyAction::Second)
}

unsafe extern "system" fn keyboard_proc(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT};

    if code < 0 {
        // SAFETY: forwarding an unhandled hook callback.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    // SAFETY: lparam points to KBDLLHOOKSTRUCT for WH_KEYBOARD_LL callbacks.
    let info = unsafe { *(lparam.0 as *const KBDLLHOOKSTRUCT) };
    let vk = info.vkCode as u16;
    let injected = info.flags.0 & 0x10 != 0 && !dev_accept_injected(); // LLKHF_INJECTED
    let down = matches!(wparam.0 as u32, 0x0100 | 0x0104);
    let up = matches!(wparam.0 as u32, 0x0101 | 0x0105);
    if injected || (!down && !up) {
        // SAFETY: forwarding untouched.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    let swallow = STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return false;
        };
        let mut swallow = false;
        let snapshot: Vec<(HotkeyAction, Binding)> = state
            .bindings
            .iter()
            .map(|b| (b.action, b.binding.clone()))
            .collect();
        // Cancel shortcut takes Escape (or its configured key) while recording.
        if RECORDING_ACTIVE.load(Ordering::Relaxed) {
            for (action, binding) in &snapshot {
                if *action == HotkeyAction::Cancel
                    && binding.key == Some(vk)
                    && modifiers_satisfied(binding, &state.pressed)
                {
                    swallow = true;
                }
            }
        }
        if down {
            if !state.pressed.contains(&vk) {
                state.pressed.push(vk);
            }
            // A key belonging to a key-chord binding is swallowed when its
            // modifiers are held. Pure modifier chords swallow their modifiers
            // unless another key-chord binding shares them.
            for (action, binding) in &snapshot {
                if binding.key == Some(vk) && modifiers_satisfied(binding, &state.pressed) {
                    swallow = true;
                }
                let flag = vk_mod_flag(vk);
                if binding.modifier_only && flag != 0 && binding.mods & flag != 0 {
                    let shared_with_chord = snapshot.iter().any(|(other_action, other)| {
                        *other_action != *action && other.key.is_some() && other.mods & flag != 0
                    });
                    if !shared_with_chord {
                        swallow = true;
                    }
                }
            }
            let double_tap_lock = state.double_tap_lock;
            let tx = state.tx.clone();
            for index in 0..state.bindings.len() {
                let binding = snapshot[index].1.clone();
                let action = state.bindings[index].action;
                let now_active = binding_active(&binding, &state.pressed);
                if !now_active || state.bindings[index].active {
                    continue;
                }
                state.bindings[index].active = true;
                state.bindings[index].press_started = Some(Instant::now());
                state.bindings[index].double_tap_active = false;
                let was_pending = state.bindings[index].pending_release.take().is_some();
                let last_short = state.bindings[index]
                    .released_timestamp
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(450));
                if (was_pending || last_short)
                    && double_tap_lock
                    && action_uses_double_tap(action)
                    && !binding.modifier_only
                {
                    state.bindings[index].double_tap_active = true;
                    emit(&tx, action, HotkeyKind::DoubleTap);
                } else {
                    emit(&tx, action, HotkeyKind::Pressed);
                }
            }
            // Other key while a modifier-only hold is active: end before 1 s
            // unless Hold through keys is on and the hold has lasted 1 s.
            let hold_through = state.hold_through_keys;
            let mut releases: Vec<HotkeyAction> = Vec::new();
            for index in 0..state.bindings.len() {
                let bs = &mut state.bindings[index];
                if bs.binding.modifier_only && bs.active && !is_modifier_vk(vk) {
                    let held = bs.press_started.map(|t| t.elapsed()).unwrap_or_default();
                    if !hold_through || held < Duration::from_millis(1000) {
                        bs.active = false;
                        releases.push(bs.action);
                    }
                }
            }
            for action in releases {
                emit(&tx, action, HotkeyKind::Released);
            }
        } else if up {
            // Suppress key ups of trigger keys and pure-modifier shortcuts
            // before removing the key from the pressed set.
            for (_, binding) in &snapshot {
                if binding.key == Some(vk) && modifiers_satisfied(binding, &state.pressed) {
                    swallow = true;
                }
                let flag = vk_mod_flag(vk);
                if binding.modifier_only && flag != 0 && binding.mods & flag != 0 {
                    swallow = true;
                }
            }
            if state.pressed.contains(&vk) {
                state.pressed.retain(|k| *k != vk);
            }
            let now = Instant::now();
            let double_tap_lock = state.double_tap_lock;
            let tx = state.tx.clone();
            for index in 0..state.bindings.len() {
                let binding = snapshot[index].1.clone();
                let action = state.bindings[index].action;
                if !state.bindings[index].active {
                    continue;
                }
                if binding_active(&binding, &state.pressed) {
                    continue;
                }
                state.bindings[index].active = false;
                let held = state.bindings[index]
                    .press_started
                    .take()
                    .map(|t| t.elapsed())
                    .unwrap_or_default();
                if state.bindings[index].double_tap_active {
                    state.bindings[index].double_tap_active = false;
                    continue;
                }
                if binding.modifier_only {
                    emit(&tx, action, HotkeyKind::Released);
                } else if double_tap_lock
                    && action_uses_double_tap(action)
                    && held < Duration::from_millis(320)
                {
                    // Short press: wait briefly to see whether a second press locks.
                    state.bindings[index].pending_release = Some(now + Duration::from_millis(280));
                    state.bindings[index].released_timestamp = Some(now);
                } else {
                    state.bindings[index].released_timestamp = Some(now);
                    emit(&tx, action, HotkeyKind::Released);
                }
            }
        }
        // Share shortcut lab: let trigger chords reach other applications
        // (the cancel key stays swallowed while a recording is active).
        if state.share_shortcut && !RECORDING_ACTIVE.load(Ordering::Relaxed) {
            false
        } else {
            swallow
        }
    });
    if swallow {
        LRESULT(1)
    } else {
        // SAFETY: forwarding untouched.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

/// Spawn the dedicated hook thread. Returns a channel for live binding updates.
pub fn spawn_hook(
    cmd_tx: Sender<AppCommand>,
    initial_bindings: Vec<(HotkeyAction, String)>,
    double_tap_lock: bool,
    hold_through_keys: bool,
    share_shortcut: bool,
) -> (Sender<HookConfig>, std::thread::JoinHandle<()>) {
    let (config_tx, config_rx) = std::sync::mpsc::channel::<HookConfig>();
    let handle = std::thread::Builder::new()
        .name("berlivo-hotkeys".into())
        .spawn(move || {
            STATE.with(|cell| {
                *cell.borrow_mut() = Some(HookState {
                    bindings: make_bindings(&initial_bindings),
                    pressed: Vec::new(),
                    double_tap_lock,
                    hold_through_keys,
                    share_shortcut,
                    tx: cmd_tx,
                });
            });
            run_hook_loop(config_rx);
            STATE.with(|cell| {
                *cell.borrow_mut() = None;
            });
        })
        .expect("spawning keyboard hook thread");
    (config_tx, handle)
}

/// Live hook configuration updates.
#[derive(Debug)]
pub enum HookConfig {
    Bindings(Vec<(HotkeyAction, String)>),
    DoubleTapLock(bool),
    HoldThroughKeys(bool),
    ShareShortcut(bool),
}

fn make_bindings(list: &[(HotkeyAction, String)]) -> Vec<BindingState> {
    list.iter()
        .filter_map(|(action, text)| {
            parse_binding(text).map(|binding| BindingState {
                action: *action,
                binding,
                active: false,
                press_started: None,
                pending_release: None,
                released_timestamp: None,
                double_tap_active: false,
            })
        })
        .collect()
}

#[cfg(windows)]
fn run_hook_loop(config_rx: Receiver<HookConfig>) {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        MSG, PM_REMOVE, WH_KEYBOARD_LL,
    };

    // SAFETY: installing a thread-local low-level keyboard hook with a static
    // callback; the hook is removed when the loop exits.
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0) };
    let _hook = match hook {
        Ok(hook) => hook,
        Err(error) => {
            log_line(&format!("keyboard hook failed: {error}"));
            return;
        }
    };
    let mut msg = MSG::default();
    loop {
        while let Ok(update) = config_rx.try_recv() {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    match update {
                        HookConfig::Bindings(list) => {
                            // Preserve active state for unchanged bindings.
                            let old = std::mem::take(&mut state.bindings);
                            let mut next = make_bindings(&list);
                            for b in &mut next {
                                if let Some(prev) = old
                                    .iter()
                                    .find(|o| o.action == b.action && o.binding == b.binding)
                                {
                                    b.active = prev.active;
                                    b.press_started = prev.press_started;
                                    b.pending_release = prev.pending_release;
                                    b.released_timestamp = prev.released_timestamp;
                                }
                            }
                            state.bindings = next;
                        }
                        HookConfig::DoubleTapLock(value) => state.double_tap_lock = value,
                        HookConfig::HoldThroughKeys(value) => state.hold_through_keys = value,
                        HookConfig::ShareShortcut(value) => state.share_shortcut = value,
                    }
                }
            });
        }
        // SAFETY: standard Win32 message pump; PeekMessage writes into msg.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // Flush delayed releases (double-tap detection window).
        let mut due: Vec<(HotkeyAction, Sender<AppCommand>)> = Vec::new();
        STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                let now = Instant::now();
                for bs in &mut state.bindings {
                    if let Some(deadline) = bs.pending_release {
                        if now >= deadline {
                            bs.pending_release = None;
                            due.push((bs.action, state.tx.clone()));
                        }
                    }
                }
            }
        });
        for (action, tx) in due {
            emit(&tx, action, HotkeyKind::Released);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    #[allow(unreachable_code)]
    {
        // SAFETY: unhook before thread exit (kept for clarity; loop returns on process exit).
        unsafe {
            let _ = UnhookWindowsHookEx(_hook);
        }
    }
}

#[cfg(not(windows))]
fn run_hook_loop(_config_rx: Receiver<HookConfig>) {
    // Development fallback: no global hook.
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

pub fn log_line(line: &str) {
    if let Ok(paths) = berlivo_core::AppPaths::discover() {
        let _ = std::fs::create_dir_all(&paths.logs_dir);
        let file = paths.logs_dir.join("process.log");
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
        {
            use std::io::Write;
            let _ = writeln!(f, "{stamp} {line}");
        }
    }
}

/// Convenience table of default shortcut strings.
pub fn default_bindings(settings: &berlivo_core::Settings) -> Vec<(HotkeyAction, String)> {
    let mut list = vec![(
        HotkeyAction::Main,
        settings.general.dictation_hotkey.clone(),
    )];
    if settings.general.double_tap_lock {
        // double-tap is part of Main's hold handling
    }
    if settings.labs.second_dictation_shortcut {
        if let Some(h) = &settings.general.second_dictation_hotkey {
            list.push((HotkeyAction::Second, h.clone()));
        }
    }
    if let Some(h) = &settings.general.raw_dictation_hotkey {
        list.push((HotkeyAction::Raw, h.clone()));
    }
    if settings.labs.terminal_paste_shortcut {
        if let Some(h) = &settings.general.terminal_paste_hotkey {
            list.push((HotkeyAction::TerminalPaste, h.clone()));
        }
    }
    if let Some(h) = &settings.general.paste_last_hotkey {
        list.push((HotkeyAction::PasteLast, h.clone()));
    }
    if !settings.general.cancel_hotkey.trim().is_empty() {
        list.push((HotkeyAction::Cancel, settings.general.cancel_hotkey.clone()));
    }
    if settings.labs.model_switch_shortcut {
        if let Some(h) = &settings.general.model_switch_hotkey {
            list.push((HotkeyAction::ModelSwitch, h.clone()));
        }
    }
    if settings.labs.meeting_shortcut || settings.meetings.hotkey.is_some() {
        if let Some(h) = &settings.meetings.hotkey {
            list.push((HotkeyAction::Meeting, h.clone()));
        }
    }
    if settings.capture.enabled && !settings.capture.hotkey.trim().is_empty() {
        list.push((HotkeyAction::Capture, settings.capture.hotkey.clone()));
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chords_single_keys_and_modifier_only() {
        let chord = parse_binding("ctrl+shift+space").expect("chord");
        assert_eq!(chord.mods, MOD_CTRL | MOD_SHIFT);
        assert_eq!(chord.key, Some(0x20));
        assert!(!chord.modifier_only);
        let f9 = parse_binding("f9").expect("f9");
        assert_eq!(f9.key, Some(0x78));
        assert_eq!(f9.mods, 0);
        let right_alt = parse_binding("right-option").expect("right option (Hex macOS name)");
        assert!(right_alt.modifier_only);
        assert_eq!(right_alt.side, Some((MOD_ALT, true)));
        let esc = parse_binding("escape").expect("escape");
        assert_eq!(esc.key, Some(VK_ESCAPE));
        assert!(parse_binding("").is_none());
        assert!(parse_binding("nonsense-key").is_none());
    }

    #[test]
    fn modifiers_require_exact_side_when_specified() {
        let binding = parse_binding("right-alt").expect("binding");
        assert!(modifiers_satisfied(&binding, &[VK_RALT]));
        assert!(!modifiers_satisfied(&binding, &[VK_LALT]));
        let generic = parse_binding("alt+space").expect("binding");
        assert!(modifiers_satisfied(&generic, &[VK_LALT]));
        assert!(modifiers_satisfied(&generic, &[VK_RALT]));
        assert!(!modifiers_satisfied(&generic, &[]));
    }

    #[test]
    fn default_bindings_follow_settings() {
        let mut settings = berlivo_core::Settings::default();
        let list = default_bindings(&settings);
        assert!(list
            .iter()
            .any(|(a, h)| *a == HotkeyAction::Main && h == "ctrl+shift+space"));
        assert!(list.iter().any(|(a, _)| *a == HotkeyAction::PasteLast));
        settings.general.paste_last_hotkey = None;
        assert!(!default_bindings(&settings)
            .iter()
            .any(|(a, _)| *a == HotkeyAction::PasteLast));
    }
}
