//! Flat graphite / record-red hardware keys (modern-minimal foundation).
//!
//! One solid fill + a soft right-side light reflection + one crisp hairline
//! border. No stacked bevel rings, bottom lips or contact shadows. States
//! change tone, not shape: hover lightens, pressed darkens and shifts 1 px
//! down, focus draws a 1 px inner cream ring, disabled dims the label.
//!
//! Tones: [`KeyTone::Graphite`] (matte graphite with light label),
//! [`KeyTone::Record`] (the single record-red key per view) and
//! [`KeyTone::Danger`] (graphite with red label and hairline).

use eframe::egui::{
    Color32, Context, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};

use super::materials::{graphite_key_cap, key_reflections, seam_h};
use super::paint::{mix, round_rect_poly, stroke_round_rect, with_alpha};
use super::tokens::*;
use super::typography;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyTone {
    Graphite,
    Record,
    Danger,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct KeyState {
    pub hovered: bool,
    pub pressed: bool,
    pub enabled: bool,
    pub focused: bool,
}

/// Standard radius for small/medium hardware keys (0.21 x height rounded to
/// the token scale: 30-40 px keys land on `radius.sm` = 8).
pub fn key_radius(height: f32) -> u8 {
    if height >= 52.0 {
        RADIUS_MD
    } else {
        RADIUS_SM
    }
}

/// Paint a flat hardware key with a centered uppercase label.
pub fn paint_key(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    tone: KeyTone,
    state: KeyState,
    label: &str,
) {
    let size = (rect.height() * 0.36).clamp(9.5, 14.0);
    let ink = match tone {
        KeyTone::Graphite => GRAPHITE_LABEL,
        KeyTone::Record => RECORD_KEY_INK,
        KeyTone::Danger => Color32::from_rgb(0xff, 0xa9, 0x9d),
    };
    let label_rect = paint_key_shell(ctx, painter, rect, tone, state);
    let galley = typography::engraved_galley(painter, label, size, ink);
    if state.enabled {
        painter.galley(label_rect.center() - galley.size() * 0.5, galley, ink);
    } else {
        let dim = with_alpha(GRAPHITE_LABEL, 0.45);
        let galley = typography::engraved_galley(painter, label, size, dim);
        painter.galley(label_rect.center() - galley.size() * 0.5, galley, dim);
    }
}

/// Paint only the key surface (no label). Returns the content rect (shifted
/// down 1 px while pressed).
pub fn paint_key_shell(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    tone: KeyTone,
    state: KeyState,
) -> Rect {
    let radius = key_radius(rect.height());
    let rect = if state.pressed {
        rect.translate(Vec2::new(0.0, 1.0))
    } else {
        rect
    };
    if tone == KeyTone::Record && state.enabled {
        paint_record_cap(ctx, painter, rect, radius, state.hovered, state.pressed);
    } else {
        graphite_key_cap(ctx, painter, rect, radius, state.hovered, state.pressed);
        if tone == KeyTone::Danger && state.enabled {
            stroke_round_rect(
                painter,
                rect.shrink(0.5),
                radius,
                1.0,
                with_alpha(
                    Color32::from_rgb(0xff, 0x7a, 0x6c),
                    if state.hovered { 0.78 } else { 0.5 },
                ),
            );
        }
    }

    if state.focused && state.enabled {
        stroke_round_rect(
            painter,
            rect.shrink(3.0),
            ((radius as f32 - 3.0).max(2.0)) as u8,
            1.2,
            with_alpha(BRASS_GOLD_SPEC, 0.72),
        );
    }
    if !state.enabled {
        painter.rect_filled(
            rect,
            CornerRadius::same(radius),
            with_alpha(SURFACE_WELL, 0.28),
        );
    }
    rect
}

fn paint_record_cap(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    pressed: bool,
) {
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    let radii = CornerRadius::same(radius);
    let body = round_rect_poly(rect, radii, 6);
    let fill = if pressed {
        KEY_RECORD_PRESSED
    } else if hovered {
        KEY_RECORD_HOVER
    } else {
        KEY_RECORD_FILL
    };
    painter.rect_filled(rect, radii, fill);
    key_reflections(
        painter,
        &body,
        rect,
        if pressed {
            0.05
        } else if hovered {
            0.20
        } else {
            0.15
        },
        0.0,
    );
    painter.add(Shape::mesh(super::paint::grain_mesh(ctx, &body)));
    painter.rect_stroke(
        rect,
        radii,
        Stroke::new(
            1.0_f32,
            with_alpha(mix(KEY_RECORD_PRESSED, Color32::BLACK, 0.35), 0.65),
        ),
        StrokeKind::Inside,
    );
}

/// Paint a small engraved caption centered at `center`.
pub fn engraved_caption(painter: &Painter, center: Pos2, text: &str, size: f32, color: Color32) {
    let galley = typography::engraved_galley(painter, text, size, color);
    painter.galley(center - galley.size() * 0.5, galley, color);
}

/// Horizontal seam under a key group.
pub fn key_group_seam(painter: &Painter, x0: f32, x1: f32, y: f32) {
    seam_h(painter, x0, x1, y);
}
