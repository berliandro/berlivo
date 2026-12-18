//! System tray icon and menu.

use std::sync::mpsc::Sender;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::messages::{AppCommand, TrayAction};

/// Keeps the tray icon alive for the app's lifetime.
pub struct TrayHandle {
    _tray: TrayIcon,
}

/// Build the Berlivo tray icon with its menu and forward actions to the UI.
pub fn start_tray(cmd_tx: Sender<AppCommand>) -> Option<TrayHandle> {
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "Show Berlivo", true, None);
    let dictation = MenuItem::with_id("dictation", "Start / stop dictation", true, None);
    let paste_last = MenuItem::with_id("paste-last", "Paste last dictation", true, None);
    let sep = PredefinedMenuItem::separator();
    let quit = MenuItem::with_id("quit", "Quit Berlivo", true, None);
    if menu.append(&show).is_err()
        || menu.append(&dictation).is_err()
        || menu.append(&paste_last).is_err()
        || menu.append(&sep).is_err()
        || menu.append(&quit).is_err()
    {
        return None;
    }
    let menu = Box::new(menu);
    let icon = Icon::from_rgba(icon_rgba(32), 32, 32).ok()?;
    let tray = TrayIconBuilder::new()
        .with_menu(menu)
        .with_tooltip("Berlivo — cloud voice-to-text")
        .with_icon(icon)
        .build()
        .ok()?;

    let tx_menu = cmd_tx.clone();
    std::thread::Builder::new()
        .name("berlivo-tray-menu".into())
        .spawn(move || {
            while let Ok(event) = MenuEvent::receiver().recv() {
                let action = match event.id().0.as_str() {
                    "show" => Some(TrayAction::Show),
                    "dictation" => Some(TrayAction::ToggleDictation),
                    "paste-last" => Some(TrayAction::PasteLast),
                    "quit" => Some(TrayAction::Quit),
                    _ => None,
                };
                if let Some(action) = action {
                    let _ = tx_menu.send(AppCommand::Tray(action));
                }
            }
        })
        .ok()?;
    let tx_click = cmd_tx;
    std::thread::Builder::new()
        .name("berlivo-tray-click".into())
        .spawn(move || {
            while let Ok(event) = TrayIconEvent::receiver().recv() {
                if let TrayIconEvent::DoubleClick { .. } = event {
                    let _ = tx_click.send(AppCommand::Tray(TrayAction::Show));
                }
            }
        })
        .ok()?;
    Some(TrayHandle { _tray: tray })
}

/// Draw the Berlivo icon: charcoal rounded tile with three ember waveform bars.
pub fn icon_rgba(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let s = size as f32;
    let center = s / 2.0;
    let radius = s * 0.46;
    let corner = s * 0.22;
    let bars = [(0.30f32, 0.26f32), (0.50, 0.40), (0.70, 0.30)]; // x center, half height (fraction)
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded square coverage (simple signed distance).
            let dx = (fx - center).abs() - (radius - corner);
            let dy = (fy - center).abs() - (radius - corner);
            let outside =
                (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - corner;
            if outside > 0.0 {
                continue;
            }
            let mut color = [18u8, 20, 27, 255];
            for (bx, bh) in bars {
                let half_w = s * 0.055;
                let cx = s * bx;
                let top = center - s * bh;
                let bottom = center + s * bh;
                let inside_x = (fx - cx).abs() <= half_w;
                let inside_y = fy >= top && fy <= bottom;
                if inside_x && inside_y {
                    // Rounded caps approximated by ignoring the tiny corner pixels.
                    color = [255, 122, 69, 255];
                }
            }
            let idx = (y * size + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&color);
        }
    }
    rgba
}
