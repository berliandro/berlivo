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

use eframe::egui;

use crate::messages::{AppCommand, HotkeyAction, HotkeyKind, UiSender};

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
    /// Specific modifier side requirements, e.g. `(MOD_ALT, true)` for right
    /// Alt. Multiple families can each require a side.
    pub sides: Vec<(u8, bool)>,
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
    let mut sides: Vec<(u8, bool)> = Vec::new();
    let mut key: Option<u16> = None;
    let mut labels: Vec<String> = Vec::new();
    for token in &tokens {
        // Multi-word modifier names may be written with dashes or underscores
        // ("right-alt"). A single punctuation token must stay literal, though:
        // the minus key itself is "-", not an empty word separator.
        let normalized = if token.chars().count() == 1 {
            token.clone()
        } else {
            token.replace(['-', '_', ' '], " ")
        };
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
                if let Some((_, existing)) = sides.iter().find(|(family, _)| *family == flag) {
                    if *existing != right {
                        return None; // e.g. left-ctrl+right-ctrl is impossible
                    }
                } else {
                    sides.push((flag, right));
                }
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
        sides,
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
        0x60..=0x69 => format!("Numpad {}", vk - 0x60),
        0x6A => "Numpad *".into(),
        0x6B => "Numpad +".into(),
        0x6D => "Numpad -".into(),
        0x6E => "Numpad .".into(),
        0x6F => "Numpad /".into(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => format!("Key {vk:#x}"),
    }
}

/// Canonical, parseable token for a virtual-key code (the inverse of
/// [`parse_key`] for the keys the recorder can capture).
fn vk_token(vk: u16) -> Option<String> {
    Some(match vk {
        0x20 => "space".into(),
        0x0D => "enter".into(),
        VK_ESCAPE => "escape".into(),
        0x09 => "tab".into(),
        0x08 => "backspace".into(),
        0x2D => "insert".into(),
        0x2E => "delete".into(),
        0x24 => "home".into(),
        0x23 => "end".into(),
        0x21 => "pageup".into(),
        0x22 => "pagedown".into(),
        0x25 => "left".into(),
        0x26 => "up".into(),
        0x27 => "right".into(),
        0x28 => "down".into(),
        0x70..=0x87 => format!("f{}", vk - 0x6F),
        0x60..=0x69 => format!("numpad{}", vk - 0x60),
        0x6A => "multiply".into(),
        0x6B => "add".into(),
        0x6D => "subtract".into(),
        0x6E => "decimal".into(),
        0x6F => "divide".into(),
        0xC0 => "`".into(),
        0xBD => "-".into(),
        0xBB => "=".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        0xDC => "\\".into(),
        0xBA => ";".into(),
        0xDE => "'".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_ascii_lowercase().to_string(),
        _ => return None,
    })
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
        "multiply" | "numpad multiply" => 0x6A,
        "add" | "numpad add" => 0x6B,
        "subtract" | "numpad subtract" => 0x6D,
        "decimal" | "numpad decimal" => 0x6E,
        "divide" | "numpad divide" => 0x6F,
        _ => {
            if let Some(rest) = t.strip_prefix("numpad") {
                if let Ok(n) = rest.parse::<u16>() {
                    if n <= 9 {
                        return Some(0x60 + n);
                    }
                }
            }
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
    /// Keys whose key-down we consumed. Their auto-repeats and key-up stay
    /// consumed even if the chord's modifiers were released first, so the
    /// shortcut key can never leak into the focused app.
    suppressed: Vec<u16>,
    double_tap_lock: bool,
    hold_through_keys: bool,
    /// Share trigger chords with other apps instead of swallowing them.
    share_shortcut: bool,
    /// Raw key sink while the Settings shortcut recorder is active.
    capture: Option<CaptureSink>,
    tx: UiSender,
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

fn emit(tx: &UiSender, action: HotkeyAction, kind: HotkeyKind) {
    let _ = tx.send(AppCommand::Hotkey(action, kind));
}

fn side_vk(flag: u8, right: bool) -> Option<u16> {
    Some(match (flag, right) {
        (MOD_CTRL, true) => VK_RCONTROL,
        (MOD_CTRL, false) => VK_LCONTROL,
        (MOD_ALT, true) => VK_RALT,
        (MOD_ALT, false) => VK_LALT,
        (MOD_SHIFT, true) => VK_RSHIFT,
        (MOD_SHIFT, false) => VK_LSHIFT,
        (MOD_WIN, true) => VK_RWIN,
        (MOD_WIN, false) => VK_LWIN,
        _ => return None,
    })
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
    for (flag, right) in &binding.sides {
        match side_vk(*flag, *right) {
            Some(vk) if has(vk) => {}
            _ => return false,
        }
    }
    true
}

/// Whether a modifier key-down/up belongs to this modifier-only binding.
/// Generic bindings take both sides; side-specific bindings take only the
/// requested physical key (so a right-Alt shortcut leaves left-Alt alone).
fn modifier_event_matches(binding: &Binding, vk: u16) -> bool {
    let flag = vk_mod_flag(vk);
    if flag == 0 || binding.mods & flag == 0 {
        return false;
    }
    match binding.sides.iter().find(|(family, _)| *family == flag) {
        Some((family, right)) => side_vk(*family, *right) == Some(vk),
        None => true,
    }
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

/// Human-readable label for a stored shortcut string.
pub fn display_binding(text: &str) -> String {
    parse_binding(text)
        .map(|binding| binding.display)
        .unwrap_or_else(|| text.to_owned())
}

/// Exact key edge forwarded by the low-level hook while the shortcut recorder
/// is listening. Virtual-key codes preserve left/right modifier sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawKeyEvent {
    pub vk: u16,
    pub down: bool,
}

/// Wakes egui for every captured key edge so the recorder runs while the app
/// would otherwise have no winit key events (the hook consumes them).
#[derive(Clone)]
pub struct CaptureSink {
    tx: Sender<RawKeyEvent>,
    ctx: egui::Context,
}

impl CaptureSink {
    pub fn new(tx: Sender<RawKeyEvent>, ctx: egui::Context) -> Self {
        Self { tx, ctx }
    }

    fn send(&self, event: RawKeyEvent) -> bool {
        let sent = self.tx.send(event).is_ok();
        self.ctx.request_repaint();
        sent
    }
}

/// Result of feeding one raw key edge to [`ShortcutCapture`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureStep {
    Pending,
    Complete(String),
    Cancelled,
    Unsupported,
}

/// Builds a shortcut string from the exact modifier keys held around a
/// trigger key. A lone modifier keeps its physical side (pressing right Alt
/// alone records `right-alt`); modifier combinations and chords use generic
/// names (`ctrl+shift`, `ctrl+shift+space`) so either side works later.
#[derive(Debug, Default)]
pub struct ShortcutCapture {
    pressed: Vec<u16>,
    modifiers: Vec<u16>,
    had_other_key: bool,
    done: bool,
}

impl ShortcutCapture {
    /// Feed one key edge. `escape_is_binding` lets the Cancel row record
    /// Escape instead of treating it as "cancel the recorder".
    pub fn feed(&mut self, event: RawKeyEvent, escape_is_binding: bool) -> CaptureStep {
        if self.done {
            return CaptureStep::Pending;
        }
        if event.down {
            if event.vk == VK_ESCAPE && !escape_is_binding {
                self.done = true;
                return CaptureStep::Cancelled;
            }
            if !self.pressed.contains(&event.vk) {
                self.pressed.push(event.vk);
            }
            if is_modifier_vk(event.vk) {
                if !self.modifiers.contains(&event.vk) {
                    self.modifiers.push(event.vk);
                }
                return CaptureStep::Pending;
            }
            if let Some(binding) = chord_from_vks(&self.pressed) {
                self.done = true;
                return CaptureStep::Complete(binding);
            }
            self.had_other_key = true;
            self.done = true;
            return CaptureStep::Unsupported;
        }

        let was_pressed = self.pressed.contains(&event.vk);
        self.pressed.retain(|vk| *vk != event.vk);
        if self.pressed.is_empty() && was_pressed {
            // Releasing the last key completes a modifier-only shortcut. This
            // is what makes "just right Alt" bindable even though the recorder
            // never sees a letter key from a pure modifier press.
            self.done = true;
            if !self.had_other_key {
                if let Some(binding) = modifier_binding_from_vks(&self.modifiers) {
                    return CaptureStep::Complete(binding);
                }
            }
        }
        CaptureStep::Pending
    }
}

fn modifier_tokens(vks: &[u16], exact_sides: bool) -> Vec<String> {
    let mut tokens = Vec::new();
    let families = [
        (MOD_CTRL, "ctrl", VK_LCONTROL, VK_RCONTROL),
        (MOD_ALT, "alt", VK_LALT, VK_RALT),
        (MOD_SHIFT, "shift", VK_LSHIFT, VK_RSHIFT),
        (MOD_WIN, "win", VK_LWIN, VK_RWIN),
    ]
    .into_iter()
    .filter(|(_, _, left, right)| vks.contains(left) || vks.contains(right))
    .collect::<Vec<_>>();
    // A single modifier held alone keeps its physical side, so "right Alt"
    // really means right Alt. Once the shortcut is a combination, use the
    // generic Ctrl/Alt/Shift names so either side works as expected.
    let keep_sides = exact_sides && families.len() == 1;
    for (_, generic, left, right) in families {
        let left_down = vks.contains(&left);
        let right_down = vks.contains(&right);
        let token = match (keep_sides, left_down, right_down) {
            (true, true, false) => format!("left-{generic}"),
            (true, false, true) => format!("right-{generic}"),
            _ => generic.to_owned(),
        };
        tokens.push(token);
    }
    tokens
}

fn chord_from_vks(pressed: &[u16]) -> Option<String> {
    let trigger = pressed.iter().copied().find(|vk| !is_modifier_vk(*vk))?;
    let mut tokens = modifier_tokens(pressed, false);
    tokens.push(vk_token(trigger)?);
    Some(tokens.join("+"))
}

fn modifier_binding_from_vks(modifiers: &[u16]) -> Option<String> {
    let tokens = modifier_tokens(modifiers, true);
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join("+"))
    }
}

fn action_uses_double_tap(action: HotkeyAction) -> bool {
    matches!(action, HotkeyAction::Main | HotkeyAction::Second)
}

/// Apply one key edge to the hook state and return whether to swallow it.
/// Extracted from the Win32 callback so the suppression and release-order
/// rules can be unit-tested.
fn handle_key_event(state: &mut HookState, vk: u16, down: bool) -> bool {
    // The Settings recorder takes every key (including its key-up) so it can
    // see sides and modifier-only gestures without leaking input to the UI.
    // Mirror the edge into pressed/suppressed so a key still held when capture
    // closes cannot auto-repeat into the app or re-fire the new binding.
    if let Some(sink) = state.capture.as_ref() {
        if down {
            if !state.pressed.contains(&vk) {
                state.pressed.push(vk);
            }
            if !state.suppressed.contains(&vk) {
                state.suppressed.push(vk);
            }
        } else {
            state.pressed.retain(|key| *key != vk);
            state.suppressed.retain(|key| *key != vk);
        }
        if !sink.send(RawKeyEvent { vk, down }) {
            state.capture = None;
        }
        return true;
    }

    // Once a key-down was consumed, keep consuming its auto-repeats and key-up
    // even if the chord's modifiers are released first. The old logic re-checked
    // modifiers on key-up, so Ctrl+Shift+D released as Ctrl, Shift, D leaked a
    // D (and its repeats) into the focused app.
    let mut forced_swallow = false;
    if let Some(index) = state.suppressed.iter().position(|key| *key == vk) {
        if down {
            // Auto-repeat of an already consumed press.
            return true;
        }
        state.suppressed.swap_remove(index);
        forced_swallow = true;
    }

    let snapshot: Vec<(HotkeyAction, Binding)> = state
        .bindings
        .iter()
        .map(|b| (b.action, b.binding.clone()))
        .collect();
    let mut swallow = forced_swallow;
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
                if !modifier_event_matches(binding, vk) {
                    continue;
                }
                let shared_with_chord = snapshot.iter().any(|(other_action, other)| {
                    *other_action != *action
                        && other.key.is_some()
                        && modifier_event_matches(other, vk)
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
        // unless Hold through keys is on and the hold has lasted 1 s. The key
        // that ends the hold is consumed too; otherwise it types into the app
        // just because the user pressed a letter while holding push-to-talk.
        let hold_through = state.hold_through_keys;
        let mut releases: Vec<HotkeyAction> = Vec::new();
        let mut ended_hold = false;
        let mut key_passes_through_hold = false;
        for index in 0..state.bindings.len() {
            let bs = &mut state.bindings[index];
            if bs.binding.modifier_only && bs.active && !is_modifier_vk(vk) {
                let held = bs.press_started.map(|t| t.elapsed()).unwrap_or_default();
                if !hold_through || held < Duration::from_millis(1000) {
                    bs.active = false;
                    releases.push(bs.action);
                    ended_hold = true;
                } else {
                    key_passes_through_hold = true;
                }
            }
        }
        for action in releases {
            emit(&tx, action, HotkeyKind::Released);
        }
        if ended_hold && !key_passes_through_hold {
            swallow = true;
        }
    } else {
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
    let consuming = !state.share_shortcut || RECORDING_ACTIVE.load(Ordering::Relaxed);
    if down && swallow && consuming && !state.suppressed.contains(&vk) {
        state.suppressed.push(vk);
    }
    forced_swallow || (consuming && swallow)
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
        handle_key_event(state, vk, down)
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
    cmd_tx: UiSender,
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
                    suppressed: Vec::new(),
                    double_tap_lock,
                    hold_through_keys,
                    share_shortcut,
                    capture: None,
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
pub enum HookConfig {
    Bindings(Vec<(HotkeyAction, String)>),
    DoubleTapLock(bool),
    HoldThroughKeys(bool),
    ShareShortcut(bool),
    /// `Some` switches the hook into shortcut-recorder mode; it forwards every
    /// key edge to the sink and swallows it. `None` resumes normal shortcuts.
    Capture(Option<CaptureSink>),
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
                        HookConfig::Capture(sink) => {
                            let starting = sink.is_some();
                            state.capture = sink;
                            if starting {
                                state.pressed.clear();
                                state.suppressed.clear();
                                for binding in &mut state.bindings {
                                    binding.active = false;
                                    binding.press_started = None;
                                    binding.pending_release = None;
                                    binding.double_tap_active = false;
                                }
                            }
                        }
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
        let mut due: Vec<(HotkeyAction, UiSender)> = Vec::new();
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
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        // Redacts credentials and rotates process.log once it exceeds 1 MiB.
        berlivo_core::diagnostics::append_log_line(
            &paths.logs_dir,
            "process.log",
            &format!("{stamp} {line}"),
        );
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
        assert_eq!(right_alt.sides, vec![(MOD_ALT, true)]);
        let esc = parse_binding("escape").expect("escape");
        assert_eq!(esc.key, Some(VK_ESCAPE));
        assert!(parse_binding("").is_none());
        assert!(parse_binding("nonsense-key").is_none());
        assert!(parse_binding("left-ctrl+right-ctrl").is_none());
        assert_eq!(display_binding("right-alt"), "Right Alt");
        // Single-character keys must survive token normalization.
        assert_eq!(parse_binding("-").expect("minus").key, Some(0xBD));
        assert_eq!(parse_binding("ctrl+-").expect("ctrl minus").key, Some(0xBD));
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
        let mixed = parse_binding("left-ctrl+right-shift+a").expect("mixed sides");
        assert_eq!(mixed.sides, vec![(MOD_CTRL, false), (MOD_SHIFT, true)]);
        assert!(modifiers_satisfied(&mixed, &[VK_LCONTROL, VK_RSHIFT]));
        assert!(!modifiers_satisfied(&mixed, &[VK_RCONTROL, VK_RSHIFT]));
    }

    fn capture(events: &[(u16, bool)], escape_is_binding: bool) -> CaptureStep {
        let mut capture = ShortcutCapture::default();
        let mut result = CaptureStep::Pending;
        for (vk, down) in events {
            result = capture.feed(
                RawKeyEvent {
                    vk: *vk,
                    down: *down,
                },
                escape_is_binding,
            );
        }
        result
    }

    #[test]
    fn recorder_captures_right_alt_alone_with_its_side() {
        assert_eq!(
            capture(&[(VK_RALT, true), (VK_RALT, false)], false),
            CaptureStep::Complete("right-alt".into())
        );
        assert_eq!(
            capture(&[(VK_LALT, true), (VK_LALT, false)], false),
            CaptureStep::Complete("left-alt".into())
        );
        // Combinations stay generic so either physical side works later.
        assert_eq!(
            capture(
                &[
                    (VK_LCONTROL, true),
                    (VK_LSHIFT, true),
                    (VK_LSHIFT, false),
                    (VK_LCONTROL, false)
                ],
                false
            ),
            CaptureStep::Complete("ctrl+shift".into())
        );
    }

    #[test]
    fn captured_key_tokens_round_trip_through_the_parser() {
        for vk in [
            0x31,      // digit 1
            0x41,      // A
            0xBD,      // minus
            0xBB,      // equals
            0x60,      // numpad 0
            0x6B,      // numpad +
            0x70,      // F1
            VK_ESCAPE, // Escape
        ] {
            let token = vk_token(vk).expect("capture token");
            let parsed = parse_binding(&token).expect("captured token parses");
            assert_eq!(parsed.key, Some(vk), "token {token:?}");
        }
    }

    #[test]
    fn recorder_captures_chords_single_keys_and_cancels() {
        assert_eq!(
            capture(
                &[(VK_LCONTROL, true), (VK_LSHIFT, true), (b'D' as u16, true)],
                false
            ),
            CaptureStep::Complete("ctrl+shift+d".into())
        );
        assert_eq!(
            capture(&[(0x31, true)], false),
            CaptureStep::Complete("1".into())
        );
        assert_eq!(
            capture(&[(0x78, true)], false),
            CaptureStep::Complete("f9".into())
        );
        assert_eq!(
            capture(&[(0xBD, true)], false),
            CaptureStep::Complete("-".into())
        );
        assert_eq!(capture(&[(VK_ESCAPE, true)], false), CaptureStep::Cancelled);
        assert_eq!(
            capture(&[(VK_ESCAPE, true)], true),
            CaptureStep::Complete("escape".into())
        );
        // A key-up for something pressed before the recorder opened must not
        // complete an empty gesture (and leave the hook swallowing forever).
        assert_eq!(capture(&[(VK_RALT, false)], false), CaptureStep::Pending);
        assert_eq!(capture(&[(VK_RALT, false)], true), CaptureStep::Pending);
    }

    fn test_hook(bindings: &[(HotkeyAction, &str)]) -> (HookState, Receiver<AppCommand>) {
        let bindings: Vec<(HotkeyAction, String)> = bindings
            .iter()
            .map(|(action, text)| (*action, (*text).to_owned()))
            .collect();
        let (tx, rx) = std::sync::mpsc::channel();
        let state = HookState {
            bindings: make_bindings(&bindings),
            pressed: Vec::new(),
            suppressed: Vec::new(),
            double_tap_lock: false,
            hold_through_keys: false,
            share_shortcut: false,
            capture: None,
            tx: UiSender::new(tx, egui::Context::default()),
        };
        (state, rx)
    }

    fn press(state: &mut HookState, vk: u16, down: bool) -> bool {
        handle_key_event(state, vk, down)
    }

    #[test]
    fn consumed_chord_key_stays_consumed_after_modifiers_release_first() {
        let (mut state, rx) = test_hook(&[(HotkeyAction::Main, "ctrl+shift+d")]);
        assert!(!press(&mut state, VK_LCONTROL, true));
        assert!(!press(&mut state, VK_LSHIFT, true));
        assert!(press(&mut state, b'D' as u16, true));
        assert!(!press(&mut state, VK_LCONTROL, false));
        assert!(!press(&mut state, VK_LSHIFT, false));
        // Auto-repeat and the final key-up after releasing the modifiers must
        // still be swallowed, otherwise the letter lands in the focused app.
        assert!(press(&mut state, b'D' as u16, true));
        assert!(press(&mut state, b'D' as u16, false));
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| matches!(
            e,
            AppCommand::Hotkey(HotkeyAction::Main, HotkeyKind::Pressed)
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            AppCommand::Hotkey(HotkeyAction::Main, HotkeyKind::Released)
        )));
        assert!(state.suppressed.is_empty());
        assert!(state.pressed.is_empty());
    }

    #[test]
    fn right_alt_binding_ignores_left_alt_but_swallows_its_own_key() {
        let (mut state, rx) = test_hook(&[(HotkeyAction::Main, "right-alt")]);
        assert!(!press(&mut state, VK_LALT, true));
        assert!(!press(&mut state, VK_LALT, false));
        assert!(press(&mut state, VK_RALT, true));
        assert!(press(&mut state, VK_RALT, false));
        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, AppCommand::Hotkey(HotkeyAction::Main, _)))
                .count(),
            2
        );
    }

    #[test]
    fn letter_that_ends_a_modifier_hold_is_consumed() {
        let (mut state, rx) = test_hook(&[(HotkeyAction::Main, "right-alt")]);
        assert!(press(&mut state, VK_RALT, true));
        assert!(press(&mut state, b'Z' as u16, true));
        assert!(press(&mut state, b'Z' as u16, false));
        assert!(press(&mut state, VK_RALT, false));
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| matches!(
            e,
            AppCommand::Hotkey(HotkeyAction::Main, HotkeyKind::Released)
        )));
    }

    #[test]
    fn keys_held_when_capture_closes_do_not_repeat_or_refire() {
        let (mut state, rx) = test_hook(&[(HotkeyAction::Main, "ctrl+shift+d")]);
        let (raw_tx, _raw_rx) = std::sync::mpsc::channel();
        state.capture = Some(CaptureSink::new(raw_tx, egui::Context::default()));
        assert!(press(&mut state, VK_LCONTROL, true));
        assert!(press(&mut state, VK_LSHIFT, true));
        assert!(press(&mut state, b'D' as u16, true));
        // The recorder closes after the chord's key-down; the physical keys
        // are still held. Their auto-repeat must not fire the just-saved
        // shortcut a second time or type the letter.
        state.capture = None;
        assert!(press(&mut state, b'D' as u16, true));
        assert!(press(&mut state, b'D' as u16, false));
        assert!(press(&mut state, VK_LSHIFT, false));
        assert!(press(&mut state, VK_LCONTROL, false));
        assert!(rx.try_iter().next().is_none());
        assert!(state.suppressed.is_empty());
        assert!(state.pressed.is_empty());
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
