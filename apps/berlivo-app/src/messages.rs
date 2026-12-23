//! Messages passed between the UI thread, the keyboard hook, tray and the
//! local API server.

use std::sync::mpsc::SyncSender;

use serde_json::Value;

/// Logical shortcut actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    Main,
    Second,
    Raw,
    TerminalPaste,
    PasteLast,
    Cancel,
    ModelSwitch,
    Meeting,
    Capture,
}

/// Edge reported by the keyboard hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyKind {
    Pressed,
    Released,
    DoubleTap,
}

/// Transport actions emitted by the floating HUD window: the clean bar has no
/// buttons, but while focused it accepts Enter/Space to finish and Esc to
/// cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudAction {
    Stop,
    Cancel,
}

/// Commands consumed by the GUI thread on every frame.
#[derive(Debug)]
pub enum AppCommand {
    Hotkey(HotkeyAction, HotkeyKind),
    Hud(HudAction),
    Tray(TrayAction),
    Api {
        method: String,
        path: String,
        query: Option<String>,
        body: Value,
        reply: SyncSender<Result<Value, String>>,
    },
}

/// Tray menu actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    ToggleDictation,
    PasteLast,
    Quit,
}
