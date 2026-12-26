//! Adjustable flat hardware toggle switch.
//!
//! The track is a monochrome capsule: OFF = aluminum well + graphite thumb,
//! ON = graphite track + light aluminum thumb. Size is driven entirely by
//! [`ToggleConfig`], so the same widget works as a 38×22 settings toggle or a
//! larger deck switch.

use egui::{
    Color32, CornerRadius, CursorIcon, Key, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use super::materials::key_reflections;
use super::paint::{round_rect_poly, with_alpha};
use super::tokens::*;

/// Visual + hit-area configuration for a toggle switch.
#[derive(Clone, Debug)]
pub struct ToggleConfig {
    /// Capsule width.
    pub width: f32,
    /// Capsule height.
    pub height: f32,
    /// Padding between the capsule edge and the thumb.
    pub thumb_inset: f32,
    /// Accessible name announced by screen readers (for example the setting
    /// row title). Exposed as a checkbox role with on/off state.
    pub accessible_label: String,
}

impl Default for ToggleConfig {
    fn default() -> Self {
        Self {
            width: 38.0,
            height: 22.0,
            thumb_inset: 2.0,
            accessible_label: "Toggle".into(),
        }
    }
}

/// Hardware toggle with an explicit screen-reader label.
pub fn toggle_with_label(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let cfg = ToggleConfig {
        accessible_label: if label.trim().is_empty() {
            "Toggle".into()
        } else {
            label.to_owned()
        },
        ..ToggleConfig::default()
    };
    toggle(ui, value, &cfg)
}

/// Paint a toggle at `t` (0 = off, 1 = on).
pub fn paint(painter: &Painter, rect: Rect, t: f32, hovered: bool, cfg: &ToggleConfig) {
    let t = t.clamp(0.0, 1.0);
    let on = t > 0.5;
    let radius = (rect.height() * 0.5).round().clamp(1.0, 255.0) as u8;
    let corner = CornerRadius::same(radius);
    let track_fill = if on {
        if hovered {
            KEY_GRAPHITE_HOVER
        } else {
            KEY_GRAPHITE_FILL
        }
    } else if hovered {
        SURFACE_WELL_HOVER
    } else {
        SURFACE_WELL
    };
    painter.rect_filled(rect, corner, track_fill);
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(
            1.0_f32,
            with_alpha(
                if on {
                    Color32::from_rgb(0x0f, 0x11, 0x14)
                } else {
                    SURFACE_BORDER_INK
                },
                0.45,
            ),
        ),
        StrokeKind::Inside,
    );

    let inset = cfg.thumb_inset.clamp(0.0, rect.height() * 0.35);
    let d = (rect.height() - inset * 2.0).max(4.0);
    let r = d * 0.5;
    let start = rect.left() + inset + r;
    let end = rect.right() - inset - r;
    let cx = start + t * (end - start).max(0.0);
    let thumb = Rect::from_center_size(Pos2::new(cx, rect.center().y), Vec2::splat(d));
    let tr = ((d * 0.5).round().clamp(1.0, 255.0)) as u8;
    let radii = CornerRadius::same(tr);
    if on {
        painter.rect_filled(thumb, radii, THUMB_LIGHT);
        painter.rect_stroke(
            thumb,
            radii,
            Stroke::new(1.0_f32, with_alpha(Color32::BLACK, 0.18)),
            StrokeKind::Inside,
        );
    } else {
        painter.rect_filled(thumb, radii, KEY_GRAPHITE_FILL);
        let body = round_rect_poly(thumb, radii, 6);
        key_reflections(painter, &body, thumb, 0.16, 0.0);
        painter.rect_stroke(
            thumb,
            radii,
            Stroke::new(
                1.0_f32,
                with_alpha(Color32::from_rgb(0x0d, 0x0f, 0x12), 0.70),
            ),
            StrokeKind::Inside,
        );
    }
}

/// Interactive toggle. Click anywhere on the capsule, or press Space/Enter
/// while focused, to flip the bound boolean.
pub fn toggle(ui: &mut Ui, value: &mut bool, cfg: &ToggleConfig) -> Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(cfg.width.max(20.0), cfg.height.max(14.0)), sense);

    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        let keyboard = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
        if response.clicked() || keyboard {
            *value = !*value;
            response.mark_changed();
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    if ui.is_rect_visible(rect) {
        let t = if *value { 1.0 } else { 0.0 };
        paint(ui.painter(), rect, t, enabled && response.hovered(), cfg);
        if response.has_focus() {
            let r = ((rect.height() * 0.5).round() as u8).saturating_add(2);
            painter_focus(ui.painter(), rect.expand(2.0), r);
        }
        if !enabled {
            let r = ((rect.height() * 0.5).round().clamp(1.0, 255.0)) as u8;
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(r),
                Color32::from_rgba_premultiplied(150, 152, 155, 150),
            );
        }
    }

    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            enabled,
            *value,
            cfg.accessible_label.as_str(),
        )
    });
    response
}

fn painter_focus(painter: &Painter, rect: Rect, radius: u8) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.6_f32, with_alpha(ACCENT, 0.92)),
        StrokeKind::Inside,
    );
}
