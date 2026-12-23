//! Messages passed between the UI thread, the keyboard hook, tray and the
//! local API server.

use std::sync::mpsc::{SendError, Sender, SyncSender};

use eframe::egui;
use serde_json::Value;

/// Command channel to the GUI thread that also wakes egui.
///
/// When the main window is hidden to the tray, winit stops delivering redraw
/// events; without an explicit `request_repaint()` a command sent from the
/// tray/menu thread, the global keyboard hook, the local API thread or the
/// floating HUD's WndProc would sit in the channel until the window happened
/// to be shown. Every producer therefore sends through this handle so hidden
/// recording starts, stops and API calls take effect immediately.
#[derive(Clone)]
pub struct UiSender {
    tx: Sender<AppCommand>,
    ctx: egui::Context,
}

impl UiSender {
    pub fn new(tx: Sender<AppCommand>, ctx: egui::Context) -> Self {
        Self { tx, ctx }
    }

    pub fn send(&self, command: AppCommand) -> Result<(), SendError<AppCommand>> {
        let result = self.tx.send(command);
        self.ctx.request_repaint();
        result
    }
}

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
