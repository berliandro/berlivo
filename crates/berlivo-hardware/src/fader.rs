//! Fully adjustable vertical fader (hardware channel-strip style).
//!
//! One reusable egui widget: set the travel length, track width, thumb height,
//! value range, step, number of major/minor ticks and whether numeric tick
//! labels are shown. Tick marks and labels are derived from the same scale, so
//! resizing the fader or changing the range rearranges everything
//! proportionally.
//!
//! ```ignore
//! use berlivo_hardware::fader::{vertical, FaderConfig};
//! let cfg = FaderConfig {
//!     height: 190.0,
//!     track_width: 34.0,
//!     min: 0.0,
//!     max: 100.0,
//!     step: 1.0,
//!     major_ticks: 5,
//!     minor_per_major: 4,
//!     show_tick_labels: true,
//!     label_suffix: "%".into(),
//!     ..FaderConfig::default()
//! };
//! let response = vertical(ui, &mut sensitivity, &cfg);
//! ```
//!
//! Interaction: drag or click anywhere on the track, arrow keys (and
//! PageUp/PageDown) while focused, Home/End jump to the ends.

use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, Key, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2,
};

use super::paint::{grain_mesh, line, round_rect_poly, stroke_round_rect, with_alpha};
use super::tokens::*;
use super::typography;

/// Configuration for one vertical fader. All metrics are logical pixels and
/// independent of the surrounding layout.
#[derive(Clone, Debug)]
pub struct FaderConfig {
    /// Full vertical length of the aluminum track capsule.
    pub height: f32,
    /// Width of the track capsule; the thumb matches this width.
    pub track_width: f32,
    /// Height of the graphite thumb capsule.
    pub thumb_height: f32,
    /// Lowest value (thumb at the bottom).
    pub min: f32,
    /// Highest value (thumb at the top).
    pub max: f32,
    /// Quantisation step; `0.0` keeps the value continuous.
    pub step: f32,
    /// Number of major tick positions including both ends (>= 2).
    pub major_ticks: usize,
    /// Number of minor ticks between two neighbouring major ticks.
    pub minor_per_major: usize,
    /// Gap between the track edge and the start of the tick marks.
    pub tick_gap: f32,
    /// Length of a major tick mark.
    pub tick_len_major: f32,
    /// Length of a minor tick mark.
    pub tick_len_minor: f32,
    /// Draw numeric labels beside the major ticks (left side).
    pub show_tick_labels: bool,
    /// Decimal places used in the tick labels and readout formatting.
    pub decimals: usize,
    /// Suffix appended to labels (for example `%`).
    pub label_suffix: String,
    /// Accessible name announced by screen readers (for example
    /// `"Input sensitivity"`). The value is exposed as a numeric slider value.
    pub accessible_label: String,
}

impl Default for FaderConfig {
    fn default() -> Self {
        Self {
            height: 190.0,
            track_width: 34.0,
            thumb_height: 58.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            major_ticks: 5,
            minor_per_major: 4,
            tick_gap: 6.0,
            tick_len_major: 18.0,
            tick_len_minor: 9.0,
            show_tick_labels: true,
            decimals: 0,
            label_suffix: "%".into(),
            accessible_label: "Fader".into(),
        }
    }
}

impl FaderConfig {
    /// Format a value using the configured decimals and suffix.
    pub fn format_value(&self, value: f32) -> String {
        format!("{:.*}{}", self.decimals, value, self.label_suffix)
    }

    /// Clamp + quantise `value` into the configured range/step.
    pub fn sanitize(&self, value: f32) -> f32 {
        let lo = self.min.min(self.max);
        let hi = self.min.max(self.max);
        let mut v = value.clamp(lo, hi);
        if self.step > f32::EPSILON {
            v = ((v - self.min) / self.step).round() * self.step + self.min;
            v = v.clamp(lo, hi);
        }
        v
    }

    /// Normalised 0..=1 position of `value` (0 = bottom, 1 = top).
    pub fn fraction(&self, value: f32) -> f32 {
        let span = self.max - self.min;
        if span.abs() <= f32::EPSILON {
            0.0
        } else {
            ((value - self.min) / span).clamp(0.0, 1.0)
        }
    }

    fn last_value(&self) -> f32 {
        self.sanitize(self.max)
    }

    fn label_width(&self) -> f32 {
        if !self.show_tick_labels {
            return 0.0;
        }
        let last = self.format_value(self.last_value());
        // Approximate from character count without a painter; exact enough for
        // layout and deterministic inside tests.
        (last.chars().count() as f32 * 5.8 + 2.0).max(18.0)
    }

    /// Total widget width: track + both tick ladders + optional label column.
    pub fn total_width(&self) -> f32 {
        let ladder = self.tick_gap + self.tick_len_major.max(self.tick_len_minor);
        self.track_width
            + 2.0 * ladder
            + if self.show_tick_labels {
                self.label_width() + 6.0
            } else {
                0.0
            }
    }
}

/// Integer positions of all ticks: `(index, major)`.
fn tick_indices(cfg: &FaderConfig) -> Vec<(usize, bool)> {
    let majors = cfg.major_ticks.max(2);
    let minors = cfg.minor_per_major;
    let stride = minors + 1;
    let total = (majors - 1) * stride + 1;
    (0..total).map(|i| (i, i % stride == 0)).collect()
}

fn track_geometry(rect: Rect, cfg: &FaderConfig) -> (Rect, Rect) {
    let total_w = cfg.total_width();
    let batch_left = rect.left() + ((rect.width() - total_w) * 0.5).max(0.0);
    // Put the track after the label column + left tick ladder.
    let ladder = cfg.tick_gap + cfg.tick_len_major.max(cfg.tick_len_minor);
    let labels = if cfg.show_tick_labels {
        cfg.label_width() + 6.0
    } else {
        0.0
    };
    let track = Rect::from_min_size(
        Pos2::new(
            batch_left + labels + ladder,
            rect.center().y - cfg.height * 0.5,
        ),
        Vec2::new(cfg.track_width, cfg.height),
    );
    (track, rect)
}

fn thumb_center_y(track: Rect, cfg: &FaderConfig, fraction: f32) -> f32 {
    let half = (cfg.thumb_height * 0.5).min(track.height() * 0.5);
    let top_c = track.top() + half;
    let bottom_c = track.bottom() - half;
    bottom_c - fraction.clamp(0.0, 1.0) * (bottom_c - top_c)
}

/// Paint the fader without interaction handling (useful for previews/tests).
pub fn paint(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    fraction: f32,
    hovered: bool,
    pressed: bool,
    cfg: &FaderConfig,
) {
    let (track, _) = track_geometry(rect, cfg);
    if track.width() <= 2.0 || track.height() <= 4.0 {
        return;
    }
    let t = fraction.clamp(0.0, 1.0);
    let radius = (track.width() * 0.5).round().clamp(1.0, 255.0) as u8;
    let radii = CornerRadius::same(radius);
    let body = round_rect_poly(track, radii, 8);
    let thumb_h = cfg.thumb_height.clamp(track.width() * 1.1, track.height());
    let center_y = thumb_center_y(track, cfg, t);

    // 1. Tick ladders on both sides, derived from the configurable scale.
    let ticks = tick_indices(cfg);
    let total_steps = ticks.len().saturating_sub(1).max(1) as f32;
    let ladder_gap = cfg.tick_gap;
    let mut label_values: Vec<(f32, String)> = Vec::new();
    for (index, major) in ticks {
        let f = index as f32 / total_steps;
        let y = track.bottom() - f * track.height();
        let len = if major {
            cfg.tick_len_major
        } else {
            cfg.tick_len_minor
        };
        let thickness = if major { 1.8 } else { 1.2 };
        let alpha = if major { 0.86 } else { 0.62 };
        let ink = with_alpha(Color32::from_rgb(0x1d, 0x20, 0x23), alpha);
        let lx1 = track.left() - ladder_gap;
        let rx0 = track.right() + ladder_gap;
        for (a, b) in [(lx1 - len, lx1), (rx0, rx0 + len)] {
            line(painter, Pos2::new(a, y), Pos2::new(b, y), thickness, ink);
            let r = thickness * 0.5;
            painter.circle_filled(Pos2::new(a, y), r, ink);
            painter.circle_filled(Pos2::new(b, y), r, ink);
        }
        if major && cfg.show_tick_labels {
            let value = cfg.min + f * (cfg.max - cfg.min);
            label_values.push((y, cfg.format_value(cfg.sanitize(value))));
        }
    }
    if cfg.show_tick_labels {
        let font = typography::mono(9.5);
        let labels_right =
            track.left() - ladder_gap - cfg.tick_len_major.max(cfg.tick_len_minor) - 6.0;
        for (y, text) in label_values {
            painter.text(
                Pos2::new(labels_right, y),
                Align2::RIGHT_CENTER,
                text,
                font.clone(),
                hw_label_ink(),
            );
        }
    }

    // 2. Brushed aluminum track capsule.
    painter.rect_filled(
        track.translate(Vec2::new(0.0, 1.5)),
        radii,
        with_alpha(Color32::from_rgb(0x0a, 0x0b, 0x0d), 0.18),
    );
    let track_stops = [
        (0.0, Color32::from_rgb(0xde, 0xe0, 0xe2)),
        (0.35, Color32::from_rgb(0xcf, 0xd1, 0xd3)),
        (0.72, Color32::from_rgb(0xbd, 0xbf, 0xc2)),
        (1.0, Color32::from_rgb(0xb2, 0xb5, 0xb8)),
    ];
    super::paint::fill_gradient_poly(
        painter,
        &body,
        Pos2::new(track.left(), track.top()),
        Pos2::new(track.right(), track.bottom()),
        &track_stops,
        14,
    );
    painter.add(Shape::mesh(grain_mesh(ctx, &body)));
    painter.rect_stroke(
        track,
        radii,
        Stroke::new(1.0_f32, with_alpha(SURFACE_BORDER_INK, 0.32)),
        StrokeKind::Inside,
    );

    // 3. Recessed dark slot running the travel length.
    let slot_pad_x = (track.width() * 0.30).max(5.0);
    let slot_top = track.top() + (thumb_h * 0.5).min(track.height() * 0.25);
    let slot = Rect::from_min_max(
        Pos2::new(track.left() + slot_pad_x, slot_top),
        Pos2::new(track.right() - slot_pad_x, track.bottom() - 6.0),
    );
    if slot.height() > 4.0 {
        let slot_r = ((slot.width() * 0.5).round() as u8).max(1);
        painter.rect_filled(
            slot,
            CornerRadius::same(slot_r),
            Color32::from_rgb(0x1b, 0x1d, 0x20),
        );
        // Subtle dark lip and inner shade so the slot reads as recessed.
        painter.rect_stroke(
            slot,
            CornerRadius::same(slot_r),
            Stroke::new(
                1.0_f32,
                with_alpha(Color32::from_rgb(0x05, 0x06, 0x08), 0.75),
            ),
            StrokeKind::Inside,
        );
        let inner = slot.shrink2(Vec2::new(2.0, 0.0));
        if inner.width() > 1.0 {
            painter.rect_filled(
                inner,
                CornerRadius::same(slot_r.saturating_sub(2)),
                with_alpha(Color32::from_rgb(0x2c, 0x2f, 0x33), 0.55),
            );
        }
    }

    // 4. Graphite thumb: flat capsule with a quiet right-edge sheen.
    let thumb = Rect::from_center_size(
        Pos2::new(track.center().x, center_y),
        Vec2::new(cfg.track_width, thumb_h),
    );
    let thumb_r = ((thumb.width() * 0.5).round().clamp(1.0, 255.0)) as u8;
    let thumb_radii = CornerRadius::same(thumb_r);
    let thumb_poly = round_rect_poly(thumb, thumb_radii, 8);
    // Soft contact shadow under the thumb.
    painter.rect_filled(
        thumb.translate(Vec2::new(0.0, 2.0)),
        thumb_radii,
        with_alpha(Color32::from_rgb(0x05, 0x06, 0x08), 0.26),
    );
    let fill = if pressed {
        KEY_GRAPHITE_PRESSED
    } else if hovered {
        KEY_GRAPHITE_HOVER
    } else {
        KEY_GRAPHITE_FILL
    };
    let thumb_stops = [
        (0.0, Color32::from_rgb(0x45, 0x49, 0x4e)),
        (0.45, fill),
        (1.0, Color32::from_rgb(0x29, 0x2c, 0x30)),
    ];
    super::paint::fill_gradient_poly(
        painter,
        &thumb_poly,
        Pos2::new(0.0, thumb.top()),
        Pos2::new(0.0, thumb.bottom()),
        &thumb_stops,
        10,
    );
    super::materials::key_reflections(
        painter,
        &thumb_poly,
        thumb,
        if hovered { 0.17 } else { 0.11 },
        0.0,
    );
    painter.rect_stroke(
        thumb,
        thumb_radii,
        Stroke::new(
            1.0_f32,
            with_alpha(Color32::from_rgb(0x0c, 0x0e, 0x11), 0.80),
        ),
        StrokeKind::Inside,
    );
    // Engraved grip lines (three short ticks) make the thumb easy to read.
    if thumb.height() > 38.0 {
        let ink = with_alpha(Color32::from_rgb(0x8f, 0x95, 0x9b), 0.45);
        for offset in [-5.0_f32, 0.0, 5.0] {
            let y = thumb.center().y + offset;
            line(
                painter,
                Pos2::new(thumb.center().x - 5.0, y),
                Pos2::new(thumb.center().x + 5.0, y),
                1.0,
                ink,
            );
        }
    }
}

fn hw_label_ink() -> Color32 {
    TEXT_CAPTION_INK
}

/// Vertical fader widget. Returns the egui response; inspect [`Response::changed`].
pub fn vertical(ui: &mut Ui, value: &mut f32, cfg: &FaderConfig) -> Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let total_w = cfg.total_width().max(cfg.track_width + 8.0);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(total_w, cfg.height.max(40.0)), sense);
    let (track, _) = track_geometry(rect, cfg);
    let mut sanitized = cfg.sanitize(*value);
    let span = cfg.max - cfg.min;
    let step = if cfg.step > f32::EPSILON {
        cfg.step
    } else {
        span / 100.0
    };

    if enabled {
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        if let Some(pos) = response.interact_pointer_pos() {
            if response.dragged() || response.clicked() || response.is_pointer_button_down_on() {
                let half = (cfg.thumb_height * 0.5).min(track.height() * 0.5);
                let top_c = track.top() + half;
                let bottom_c = track.bottom() - half;
                let f = ((bottom_c - pos.y) / (bottom_c - top_c).max(1.0)).clamp(0.0, 1.0);
                let new = cfg.sanitize(cfg.min + f * span);
                if new != sanitized {
                    sanitized = new;
                    response.mark_changed();
                }
            }
        }
        if response.has_focus() {
            let (down, up, page_down, page_up, home, end) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::PageDown),
                    i.key_pressed(Key::PageUp),
                    i.key_pressed(Key::Home),
                    i.key_pressed(Key::End),
                )
            });
            let old = sanitized;
            if down {
                sanitized = cfg.sanitize(sanitized - step);
            }
            if up {
                sanitized = cfg.sanitize(sanitized + step);
            }
            if page_down {
                sanitized = cfg.sanitize(sanitized - step * 5.0);
            }
            if page_up {
                sanitized = cfg.sanitize(sanitized + step * 5.0);
            }
            if home {
                sanitized = cfg.sanitize(cfg.min);
            }
            if end {
                sanitized = cfg.sanitize(cfg.max);
            }
            if sanitized != old {
                response.mark_changed();
            }
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }
    if sanitized != *value {
        *value = sanitized;
    }

    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        paint(
            &ctx,
            painter,
            rect,
            cfg.fraction(sanitized),
            enabled && response.hovered(),
            enabled && response.is_pointer_button_down_on(),
            cfg,
        );
        if response.has_focus() {
            stroke_round_rect(
                painter,
                track.expand(3.0),
                ((track.width() * 0.5).round() as u8).saturating_add(3),
                1.2,
                with_alpha(BRASS_GOLD_SPEC, 0.72),
            );
        }
        if !enabled {
            painter.rect_filled(
                rect,
                CornerRadius::same(8),
                with_alpha(Color32::from_rgb(0xc9, 0xcb, 0xce), 0.45),
            );
        }
    }

    response.widget_info(|| {
        egui::WidgetInfo::slider(enabled, sanitized as f64, cfg.accessible_label.as_str())
    });
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fader_ticks_and_geometry_scale_with_config() {
        let cfg = FaderConfig::default();
        let ticks = tick_indices(&cfg);
        // 5 major positions -> 4 intervals x (4 minor + 1) + 1 = 21 ticks.
        assert_eq!(ticks.len(), 21);
        assert_eq!(ticks.iter().filter(|(_, major)| *major).count(), 5);
        assert_eq!(cfg.format_value(25.0), "25%");
        assert!((cfg.fraction(50.0) - 0.5).abs() < 1e-6);
        assert_eq!(cfg.sanitize(50.6), 51.0);
        let narrow = FaderConfig {
            height: 120.0,
            track_width: 24.0,
            major_ticks: 3,
            minor_per_major: 2,
            show_tick_labels: false,
            ..FaderConfig::default()
        };
        assert_eq!(tick_indices(&narrow).len(), 7);
        assert!(narrow.total_width() < cfg.total_width());
    }
}
