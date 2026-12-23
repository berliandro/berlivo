//! Floating Berlivo bar HUD: the wordmark-free clean bar (Reference #2,
//! shortened) floating over the desktop with real per-pixel transparency and
//! a soft feathered cast shadow.
//!
//! Clean-bar rule: ZERO buttons, ZERO icons, ZERO knobs, ZERO sliders. The
//! bar shows only the aluminum slab + brass eyelet + OLED glass (waveform,
//! centre line, record dot + glow, mono readout) + soft gloss + the feathered
//! `#050607` cast shadow. The logotype bay is removed, so the OLED slides
//! left to fill the slab and the box is shorter.
//!
//! Rendering — same-frame, no readback lag:
//! 1. On every root frame while the HUD is live, the clean bar is painted in
//!    a private egui [`Context`] and rasterised on the CPU by
//!    [`hud_soft::SoftHud`] directly from the GUI frame (see that module).
//! 2. The resulting premultiplied sRGB RGBA bitmap is uploaded to the Win32
//!    layered window (`platform::present_hud_layer`, `UpdateLayeredWindow`)
//!    in the very same call, so the bar and its shadow composite per-pixel
//!    over any desktop content with **zero** extra frame latency.
//! 3. The layered window never steals focus when it appears, but clicking the
//!    bar focuses it: while focused, Enter/Space finish a recording and Esc
//!    cancels it (handled in the layered window's WndProc).
//! 4. While the HUD is not active the layered window is hidden (`hide`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Duration;

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

use super::super::hardware::bar;
use super::super::hardware::oled::{BarContent, BarWave, ScreenLamp};
use super::hud_soft::SoftHud;
use crate::messages::AppCommand;
use crate::platform;

// ---------------------------------------------------------------------------
// Frozen geometry (logical points): symmetric bar body + margins for the
// single soft cast shadow. Default: body 400.1 x 72 at (40, 28) inside a
// 480 x 146 surface; classic: body 289 x 52 at (32, 20) inside a 352 x 108
// surface. Margins contain the full shadow extents (blur 130s with a slight
// lower-left offset: ~24s left, 19s top, 21s right, 26s bottom) so the feather
// always fades to zero inside the bitmap.

/// Default HUD surface width (bar body + shadow margins).
pub const HUD_W: f32 = 480.0;
/// Default HUD surface height.
pub const HUD_H: f32 = 146.0;
/// Classic compact surface width.
pub const CLASSIC_W: f32 = 352.0;
/// Classic compact surface height.
pub const CLASSIC_H: f32 = 108.0;

/// Default HUD body height (shorter than the reference 84 px hero bar).
const HUD_BODY_H: f32 = 72.0;
/// Classic compact body height.
const CLASSIC_BODY_H: f32 = 52.0;
/// Left margin (shadow room) of the default surface.
const HUD_BODY_X: f32 = 40.0;
/// Top margin of the default surface.
const HUD_BODY_Y: f32 = 28.0;
/// Left margin of the classic surface.
const CLASSIC_BODY_X: f32 = 32.0;
/// Top margin of the classic surface.
const CLASSIC_BODY_Y: f32 = 20.0;

/// Recording pulse period in seconds.
const PULSE_PERIOD: f32 = 1.6;

// ---------------------------------------------------------------------------
// Model

/// What the HUD is showing right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudState {
    Idle,
    Recording,
    Processing,
    Done,
}

/// Snapshot of everything the HUD needs.
#[derive(Clone)]
pub struct HudModel {
    pub state: HudState,
    pub elapsed: Duration,
    pub level: f32,
    pub classic: bool,
    pub position: berlivo_core::settings::IndicatorPosition,
    pub geometry: Option<(f32, f32, f32, f32)>,
}

/// Persistent software renderer (private egui context, font atlas + grain
/// texture cached between frames).
static HUD_SOFT: Mutex<Option<SoftHud>> = Mutex::new(None);

/// Register the GUI command channel so the focused HUD window can emit
/// Enter/Space (finish) and Esc (cancel) transport actions.
pub fn set_command_sender(tx: Sender<AppCommand>) {
    platform::set_hud_key_sender(tx);
}

// ---------------------------------------------------------------------------
// Entry point

/// Render and present the HUD synchronously from the root `update` while the
/// HUD should be visible. Rasterisation + upload happen in this same call, so
/// the layered bar always reflects the current frame with no readback delay.
pub fn render_hud(ctx: &egui::Context, model: HudModel) {
    let ppp = ctx.pixels_per_point().max(0.5);
    let (width, height) = if model.classic {
        (CLASSIC_W, CLASSIC_H)
    } else {
        (HUD_W, HUD_H)
    };
    let time = ctx.input(|i| i.time);
    let mut guard = match HUD_SOFT.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    let soft = guard.get_or_insert_with(SoftHud::new);
    let (rgba, pw, ph) = soft.paint(width, height, ppp, time, |hud_ctx| {
        paint_bar(hud_ctx, &model, time as f32);
    });
    // Developer aid: dump the first rasterised HUD frame (premultiplied RGBA)
    // to %TEMP%\berlivo-hud-dump.png for pixel/transparency inspection.
    if std::env::var("BERLIVO_HUD_DUMP").is_ok() {
        static DUMPED: AtomicBool = AtomicBool::new(false);
        if !DUMPED.swap(true, Ordering::SeqCst) {
            let path = std::env::temp_dir().join("berlivo-hud-dump.png");
            let _ = image::save_buffer(&path, rgba, pw as u32, ph as u32, image::ColorType::Rgba8);
        }
    }
    let (x, y) = target_position(&model, pw as f32, ph as f32, ppp);
    let _ = platform::present_hud_layer(rgba, pw, ph, x, y);
}

/// Hide the layered HUD window (the renderer stays warm for the next show).
pub fn hide(_ctx: &egui::Context) {
    platform::hide_hud_layer();
}

/// Physical top-left for the layered window (shadow-inclusive bitmap).
fn target_position(model: &HudModel, img_w: f32, img_h: f32, ppp: f32) -> (i32, i32) {
    let (left, top, work_w, work_h) =
        model
            .geometry
            .unwrap_or((0.0, 0.0, 1920.0 * ppp, 1040.0 * ppp));
    let x = left + ((work_w - img_w) * 0.5).max(0.0);
    let y = match model.position {
        berlivo_core::settings::IndicatorPosition::Bottom => {
            top + (work_h - img_h - 6.0 * ppp).max(0.0)
        }
        _ => top + 2.0 * ppp,
    };
    (x.round() as i32, y.round() as i32)
}

/// Slab rect inside the shadow-inclusive HUD surface.
fn body_rect(shell: Rect, classic: bool) -> Rect {
    let (body_h, x, y) = if classic {
        (CLASSIC_BODY_H, CLASSIC_BODY_X, CLASSIC_BODY_Y)
    } else {
        (HUD_BODY_H, HUD_BODY_X, HUD_BODY_Y)
    };
    let size = bar::hud_body_size(body_h);
    Rect::from_min_size(
        Pos2::new(shell.left() + x, shell.top() + y),
        Vec2::new(size.x.min(shell.width() - x), size.y),
    )
}

fn paint_bar(ctx: &egui::Context, model: &HudModel, time: f32) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin::same(0)),
        )
        .show(ctx, |ui| {
            let shell = ui.max_rect();
            let body = body_rect(shell, model.classic);
            let (lamp, wave) = match model.state {
                HudState::Idle => (ScreenLamp::Off, BarWave::Idle),
                HudState::Recording => {
                    let phase = 0.5 + 0.5 * (time * std::f32::consts::TAU / PULSE_PERIOD).sin();
                    (
                        ScreenLamp::On(0.74 + 0.26 * phase),
                        BarWave::Recording { level: model.level },
                    )
                }
                HudState::Processing => {
                    let phase = 0.5 + 0.5 * (time * 2.4).sin();
                    (ScreenLamp::Busy(0.45 + 0.45 * phase), BarWave::Processing)
                }
                HudState::Done => (ScreenLamp::Done, BarWave::Done),
            };
            let readout = format_clock(timer_elapsed(model));
            let content = BarContent {
                readout: &readout,
                lamp,
                wave,
                time,
                strip: false,
                show_line: true,
            };
            let painter = ui.painter().with_clip_rect(shell);
            // Full presentation: wordmark-free bar + feathered cast shadow.
            // The transparent clear lets the shadow alpha composite over the
            // desktop through the layered window.
            bar::paint_hud(ctx, &painter, body, &content);
        });
}

// ---------------------------------------------------------------------------
// State mapping

fn timer_elapsed(model: &HudModel) -> Duration {
    match model.state {
        HudState::Idle => Duration::ZERO,
        _ => model.elapsed,
    }
}

/// `MM:SS` below one hour (reference readout style), `H:MM:SS` from one hour.
fn format_clock(elapsed: Duration) -> String {
    let total = elapsed.as_secs();
    if total >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            total / 3600,
            (total / 60) % 60,
            total % 60
        )
    } else {
        format!("{:02}:{:02}", (total / 60) % 60, total % 60)
    }
}
