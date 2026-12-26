//! System tray icon and menu.

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::messages::{AppCommand, TrayAction, UiSender};

/// What the tray should show right now. The app derives it from the engine,
/// meeting recorder and tray visibility each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayStatus {
    Idle,
    Recording,
    MeetingRecording,
    Transcribing,
}

impl TrayStatus {
    /// Hover tooltip for the notification-area icon.
    pub fn tooltip(self) -> &'static str {
        match self {
            Self::Idle => "Berlivo — cloud voice-to-text",
            Self::Recording => "Berlivo — recording dictation",
            Self::MeetingRecording => "Berlivo — recording meeting",
            Self::Transcribing => "Berlivo — transcribing…",
        }
    }

    /// Label and enabled state of the dictation toggle in the tray menu.
    pub fn dictation_item(self) -> (&'static str, bool) {
        match self {
            Self::Idle | Self::MeetingRecording => ("Start dictation", true),
            Self::Recording => ("Stop dictation", true),
            Self::Transcribing => ("Transcribing…", false),
        }
    }

    /// Whether the tray icon should show the record-red status badge.
    pub fn has_recording_icon(self) -> bool {
        matches!(self, Self::Recording | Self::MeetingRecording)
    }
}

/// Keeps the tray icon alive for the app's lifetime and lets the UI thread
/// update its tooltip, icon and menu labels.
pub struct TrayHandle {
    tray: TrayIcon,
    dictation: MenuItem,
    idle_icon: Icon,
    recording_icon: Icon,
    current: Option<TrayStatus>,
}

impl TrayHandle {
    /// Sync tooltip, icon and the dictation menu item with `status`.
    /// No-op when the status has not changed since the last call.
    pub fn sync(&mut self, status: TrayStatus) {
        if self.current == Some(status) {
            return;
        }
        let icon = if status.has_recording_icon() {
            &self.recording_icon
        } else {
            &self.idle_icon
        };
        let _ = self.tray.set_icon(Some(icon.clone()));
        let _ = self.tray.set_tooltip(Some(status.tooltip()));
        let (label, enabled) = status.dictation_item();
        self.dictation.set_text(label);
        self.dictation.set_enabled(enabled);
        self.current = Some(status);
    }
}

/// Build the Berlivo tray icon with its menu and forward actions to the UI.
pub fn start_tray(cmd_tx: UiSender) -> Option<TrayHandle> {
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "Show Berlivo", true, None);
    let dictation = MenuItem::with_id("dictation", "Start dictation", true, None);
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
    let idle_icon = Icon::from_rgba(icon_rgba(32), 32, 32).ok()?;
    let recording_icon = Icon::from_rgba(recording_icon_rgba(32), 32, 32).ok()?;
    // Standard Windows tray behaviour: left click opens the window, right click
    // opens the menu. Without this tray-icon would also pop the menu on left
    // click, so a left click would both show the menu and restore the window.
    let tray = TrayIconBuilder::new()
        .with_menu(menu)
        .with_menu_on_left_click(false)
        .with_tooltip(TrayStatus::Idle.tooltip())
        .with_icon(idle_icon.clone())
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
                let show = match event {
                    // Left click shows the window; double click is still
                    // accepted for muscle memory.
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => true,
                    TrayIconEvent::DoubleClick { .. } => true,
                    _ => false,
                };
                if show {
                    let _ = tx_click.send(AppCommand::Tray(TrayAction::Show));
                }
            }
        })
        .ok()?;
    Some(TrayHandle {
        tray,
        dictation,
        idle_icon,
        recording_icon,
        current: None,
    })
}

/// Draw the Berlivo app icon at `size` px: a light bead-blasted aluminum
/// rounded tile with the title-bar acoustic mark (graphite, record-red,
/// graphite bars). Matches `assets/berlivo.ico` embedded into the exe.
pub fn icon_rgba(size: usize) -> Vec<u8> {
    draw_icon_rgba(size, false)
}

/// Recording variant of the tray icon: the same tile with a record-red badge
/// (ringed in tile aluminum so it reads on both light and dark taskbars) in
/// the bottom-right corner.
pub fn recording_icon_rgba(size: usize) -> Vec<u8> {
    draw_icon_rgba(size, true)
}

fn draw_icon_rgba(size: usize, recording: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let s = (size.max(1)) as f32;
    let center = s / 2.0;
    let margin = (s * 0.035).max(0.6);
    let half = center - margin;
    let corner = s * 0.225;
    let border_w = (s * 0.026).max(1.0);
    let border = [69.0_f32, 77.0, 86.0];
    let top = [237.0_f32, 239.0, 241.0];
    let bottom = [196.0_f32, 200.0, 204.0];
    // width, height fraction, colour: the three-bar acoustic mark.
    let bars = [
        (0.118_f32, 0.34_f32, [52.0_f32, 56.0, 61.0]),
        (0.118, 0.64, [250.0, 70.0, 53.0]),
        (0.118, 0.46, [52.0, 56.0, 61.0]),
    ];
    let bar_w = s * 0.118;
    let gap = s * 0.068;
    let total_w = bar_w * 3.0 + gap * 2.0;
    let x0 = (s - total_w) * 0.5;
    // Recording badge geometry (bottom-right corner, fully inside the bitmap).
    let badge_x = s * 0.75;
    let badge_y = s * 0.75;
    let badge_r = s * 0.24;
    let badge_ring = (s * 0.055).max(0.7);
    let badge_ring_color = [242.0_f32, 244.0, 246.0];
    let badge_dot_color = [250.0_f32, 70.0, 53.0];
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let d_tile = sdf_round_box(fx - center, fy - center, half, half, corner);
            // One-pixel anti-aliased silhouette.
            let coverage = (0.5 - d_tile).clamp(0.0, 1.0);
            if coverage <= 0.0 && !recording {
                continue;
            }
            // Light from the upper-right: brighter toward the top-right.
            let t = (fx / s) * 0.45 + (1.0 - fy / s) * 0.55;
            let mut color = [
                bottom[0] + (top[0] - bottom[0]) * t,
                bottom[1] + (top[1] - bottom[1]) * t,
                bottom[2] + (top[2] - bottom[2]) * t,
            ];
            if d_tile > -border_w {
                color = border;
            }
            for (i, (_, h_frac, bar_color)) in bars.iter().enumerate() {
                let bh = s * h_frac;
                let bx = x0 + i as f32 * (bar_w + gap) + bar_w * 0.5;
                let d_bar = sdf_round_box(fx - bx, fy - center, bar_w * 0.5, bh * 0.5, bar_w * 0.5);
                let c = (0.5 - d_bar).clamp(0.0, 1.0);
                if c > 0.0 {
                    color = [
                        color[0] + (bar_color[0] - color[0]) * c,
                        color[1] + (bar_color[1] - color[1]) * c,
                        color[2] + (bar_color[2] - color[2]) * c,
                    ];
                }
            }
            let mut alpha = coverage;
            if recording {
                let d = ((fx - badge_x).powi(2) + (fy - badge_y).powi(2)).sqrt();
                let ring_cov = (0.5 + badge_r - d).clamp(0.0, 1.0);
                if ring_cov > 0.0 {
                    color = [
                        color[0] + (badge_ring_color[0] - color[0]) * ring_cov,
                        color[1] + (badge_ring_color[1] - color[1]) * ring_cov,
                        color[2] + (badge_ring_color[2] - color[2]) * ring_cov,
                    ];
                    alpha = alpha.max(ring_cov);
                }
                let dot_cov = (0.5 + (badge_r - badge_ring) - d).clamp(0.0, 1.0);
                if dot_cov > 0.0 {
                    color = [
                        color[0] + (badge_dot_color[0] - color[0]) * dot_cov,
                        color[1] + (badge_dot_color[1] - color[1]) * dot_cov,
                        color[2] + (badge_dot_color[2] - color[2]) * dot_cov,
                    ];
                    alpha = alpha.max(dot_cov);
                }
            }
            if alpha <= 0.0 {
                continue;
            }
            let idx = (y * size + x) * 4;
            rgba[idx] = color[0].round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = color[1].round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = color[2].round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    rgba
}

fn sdf_round_box(dx: f32, dy: f32, half_w: f32, half_h: f32, r: f32) -> f32 {
    let qx = dx.abs() - (half_w - r).max(0.0);
    let qy = dy.abs() - (half_h - r).max(0.0);
    let outside = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt();
    qx.max(qy).min(0.0) + outside - r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_has_transparent_corners_and_a_red_centre_bar() {
        let size = 32;
        let rgba = icon_rgba(size);
        assert_eq!(rgba.len(), size * size * 4);
        // Corners are transparent; the middle pixel sits on the record-red bar.
        assert_eq!(rgba[3], 0, "top-left alpha");
        assert_eq!(rgba[(size * size - 1) * 4 + 3], 0, "bottom-right alpha");
        let mid = (size / 2 * size + size / 2) * 4;
        assert!(rgba[mid] > 220, "red bar red channel: {}", rgba[mid]);
        assert!(
            rgba[mid + 1] < 120,
            "red bar green channel: {}",
            rgba[mid + 1]
        );
        assert_eq!(rgba[mid + 3], 255);
    }

    #[test]
    fn recording_icon_adds_a_record_red_corner_badge() {
        let size = 32;
        let idle = icon_rgba(size);
        let recording = recording_icon_rgba(size);
        assert_eq!(idle.len(), recording.len());
        // Top-left stays transparent in both variants.
        assert_eq!(recording[3], 0);
        // Badge centre around (0.75 * 32, 0.75 * 32) is record red with full alpha.
        let bx = (size as f32 * 0.75) as usize;
        let by = (size as f32 * 0.75) as usize;
        let idx = (by * size + bx) * 4;
        assert!(recording[idx] > 220, "badge red: {}", recording[idx]);
        assert!(
            recording[idx + 1] < 120,
            "badge green: {}",
            recording[idx + 1]
        );
        assert_eq!(recording[idx + 3], 255);
        assert_ne!(&recording[idx..idx + 4], &idle[idx..idx + 4]);
        // The acoustic mark in the middle is untouched.
        let mid = (size / 2 * size + size / 2) * 4;
        assert_eq!(&recording[mid..mid + 4], &idle[mid..mid + 4]);
        // The badge may only add coverage (never removes icon pixels).
        for i in (3..recording.len()).step_by(4) {
            assert!(recording[i] >= idle[i]);
        }
    }

    #[test]
    fn tray_status_labels_and_icon_state_are_dynamic() {
        assert_eq!(TrayStatus::Idle.dictation_item(), ("Start dictation", true));
        assert_eq!(
            TrayStatus::Recording.dictation_item(),
            ("Stop dictation", true)
        );
        assert_eq!(
            TrayStatus::MeetingRecording.dictation_item(),
            ("Start dictation", true)
        );
        assert_eq!(TrayStatus::Transcribing.dictation_item().0, "Transcribing…");
        assert!(!TrayStatus::Transcribing.dictation_item().1);
        assert!(TrayStatus::Recording.tooltip().contains("recording"));
        assert!(TrayStatus::MeetingRecording.tooltip().contains("meeting"));
        assert!(TrayStatus::Transcribing.tooltip().contains("transcribing"));
        assert!(TrayStatus::Recording.has_recording_icon());
        assert!(TrayStatus::MeetingRecording.has_recording_icon());
        assert!(!TrayStatus::Idle.has_recording_icon());
        assert!(!TrayStatus::Transcribing.has_recording_icon());
    }
}
