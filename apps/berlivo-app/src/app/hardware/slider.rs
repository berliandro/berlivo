//! Recessed hardware sliders with pill thumbs (kit asset `assets/slider.svg`).
//!
//! Vertical deck slider (52.5 x 164 track, 52 x 82 graphite pill thumb,
//! engraved 9-row tick ladders) and a horizontal settings variant built from
//! the same materials. Values are 0..=1 or mapped from a range; drag, click
//! and keyboard (arrows / Home / End) all work through the egui `Response`.

use std::ops::RangeInclusive;

use eframe::egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, Key, Painter, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use super::paint::{
    fill_gradient_round_rect, grain_mesh, line, round_rect_poly, stroke_round_rect, with_alpha,
};
use super::tokens::*;
use eframe::egui::Shape;

// ---------------------------------------------------------------------------
// Shared thumb material

/// Graphite pill thumb (shell + inset matte face + top bevel + left shadow).
fn paint_thumb(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    radius: f32,
    hovered: bool,
    pressed: bool,
) {
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    let r = radius.round().max(1.0) as u8;
    let radii = CornerRadius::same(r);
    let body = round_rect_poly(rect, radii, 6);
    // Flat graphite thumb: solid fill + subtle right light reflection.
    let fill = if pressed {
        KEY_GRAPHITE_PRESSED
    } else if hovered {
        KEY_GRAPHITE_HOVER
    } else {
        KEY_GRAPHITE_FILL
    };
    painter.rect_filled(rect, radii, fill);
    super::materials::key_reflections(
        painter,
        &body,
        rect,
        if pressed {
            0.05
        } else if hovered {
            0.18
        } else {
            0.12
        },
        0.0,
    );
    painter.add(Shape::mesh(grain_mesh(ctx, &body)));
    painter.rect_stroke(
        rect,
        radii,
        Stroke::new(
            1.0_f32,
            with_alpha(Color32::from_rgb(0x0d, 0x0f, 0x12), 0.72),
        ),
        StrokeKind::Inside,
    );
}

// ---------------------------------------------------------------------------
// Vertical deck slider (kit reference 150 x 270 box, track 52.5 x 164)

struct VerticalGeometry {
    /// Rect of the 150-wide kit box (ticks + track), height 270 units.
    box_rect: Rect,
    k: f32,
}

impl VerticalGeometry {
    fn track(&self) -> Rect {
        let k = self.k;
        Rect::from_min_size(
            self.box_rect.min + Vec2::new(48.75 * k, 24.0 * k),
            Vec2::new(52.5 * k, 164.0 * k),
        )
    }
    fn thumb_center_y(&self, t: f32) -> f32 {
        let track = self.track();
        let thumb_h = 82.0 * self.k;
        let top_c = track.top() + thumb_h * 0.5;
        let bottom_c = track.bottom() - thumb_h * 0.5;
        bottom_c - t.clamp(0.0, 1.0) * (bottom_c - top_c)
    }
}

/// Paint the recessed track + engraved tick ladders + groove for a vertical
/// slider occupying `box_rect` (width = height * 150/270).
pub fn paint_vertical_track(ctx: &Context, painter: &Painter, box_rect: Rect) {
    let k = box_rect.height() / 270.0;
    if k <= 0.02 {
        return;
    }
    let geo = VerticalGeometry { box_rect, k };
    let track = geo.track();
    let origin = box_rect.min;

    // Engraved tick ladders, 9 rows at asset pitch 14.72, major rows 0/4/8.
    for row in 0..9 {
        let y = origin.y + (46.3 + 14.72 * row as f32) * k;
        let major = row == 0 || row == 4 || row == 8;
        let len = if major { 22.5 } else { 16.2 } * k;
        let thickness = (2.5 * k).max(1.0);
        let (color, alpha) = if major {
            (Color32::from_rgb(0x1d, 0x20, 0x23), 0.93)
        } else if row == 6 {
            (Color32::from_rgb(0x22, 0x25, 0x28), 0.66)
        } else {
            (Color32::from_rgb(0x22, 0x25, 0x28), 0.88)
        };
        let ink = with_alpha(color, alpha);
        let lx1 = origin.x + 40.75 * k;
        let rx0 = origin.x + 109.25 * k;
        for (a, b) in [(lx1 - len, lx1), (rx0, rx0 + len)] {
            line(painter, Pos2::new(a, y), Pos2::new(b, y), thickness, ink);
            let r = thickness * 0.5;
            painter.circle_filled(Pos2::new(a, y), r, ink);
            painter.circle_filled(Pos2::new(b, y), r, ink);
        }
    }

    // Track face (recessed plane).
    let radii = CornerRadius::same((26.25 * k).round().max(2.0) as u8);
    fill_gradient_round_rect(
        painter,
        track,
        radii,
        Pos2::new(0.0, track.top()),
        Pos2::new(0.0, track.bottom()),
        &[
            (0.0, Color32::from_rgb(0xb7, 0xb9, 0xbb)),
            (0.20, ALU_RECESS),
            (0.55, ALU_RECESS_FACE),
            (1.0, Color32::from_rgb(0xd3, 0xd4, 0xd6)),
        ],
        12,
    );
    let body = round_rect_poly(track, radii, 8);
    painter.add(Shape::mesh(grain_mesh(ctx, &body)));
    // Top inner shadow (first 30 asset px).
    let top_band = clip_band(&body, track.top(), track.top() + 30.0 * k, true);
    if top_band.len() >= 3 {
        painter.add(Shape::mesh(super::paint::gradient_mesh(
            &top_band,
            Pos2::new(0.0, track.top()),
            Pos2::new(0.0, track.top() + 30.0 * k),
            &[
                (0.0, with_alpha(Color32::from_rgb(0x3a, 0x3d, 0x41), 0.42)),
                (0.55, with_alpha(Color32::from_rgb(0x3a, 0x3d, 0x41), 0.12)),
                (1.0, with_alpha(Color32::from_rgb(0x3a, 0x3d, 0x41), 0.0)),
            ],
            6,
        )));
    }
    // Right inner ramp.
    let right_x = track.left() + 30.25 * k;
    let right_band = clip_band(&body, right_x, track.right(), false);
    if right_band.len() >= 3 {
        painter.add(Shape::mesh(super::paint::gradient_mesh(
            &right_band,
            Pos2::new(right_x, 0.0),
            Pos2::new(track.right(), 0.0),
            &[
                (0.0, with_alpha(Color32::from_rgb(0x3a, 0x3d, 0x41), 0.0)),
                (0.55, with_alpha(Color32::from_rgb(0x3a, 0x3d, 0x41), 0.14)),
                (1.0, with_alpha(Color32::from_rgb(0x3a, 0x3d, 0x41), 0.24)),
            ],
            6,
        )));
    }
    // Rims: inner light line + bright bottom arc + outer hairline.
    let inner = track.shrink((1.2 * k).max(0.8));
    painter.rect_stroke(
        inner,
        CornerRadius::same((25.05 * k).round().max(2.0) as u8),
        Stroke::new(
            (1.6 * k).clamp(1.0, 1.6),
            with_alpha(Color32::from_rgb(0xf0, 0xf1, 0xf1), 0.80),
        ),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        track,
        radii,
        Stroke::new(1.0_f32, with_alpha(ALU_EDGE_HAIRLINE, 0.38)),
        StrokeKind::Inside,
    );

    // Groove: 14 px wide rounded capsule from asset y 43..167.
    let groove = Rect::from_min_max(
        Pos2::new(track.center().x - 7.0 * k, track.top() + 19.0 * k),
        Pos2::new(track.center().x + 7.0 * k, track.bottom() - 21.0 * k),
    );
    let groove_r = (7.0 * k).round().max(2.0) as u8;
    fill_gradient_round_rect(
        painter,
        groove,
        CornerRadius::same(groove_r),
        Pos2::new(0.0, groove.top()),
        Pos2::new(0.0, groove.bottom()),
        &[
            (0.0, Color32::from_rgb(0x14, 0x16, 0x19)),
            (0.25, Color32::from_rgb(0x1f, 0x21, 0x24)),
            (0.75, Color32::from_rgb(0x24, 0x26, 0x2a)),
            (1.0, Color32::from_rgb(0x1a, 0x1c, 0x1f)),
        ],
        8,
    );
    painter.rect_stroke(
        groove,
        CornerRadius::same(groove_r),
        Stroke::new(1.0_f32, with_alpha(SHADOW_INK, 0.65)),
        StrokeKind::Inside,
    );
    // Soft inner top shading of the groove.
    let g_top = clip_band(
        &round_rect_poly(groove, CornerRadius::same(groove_r), 6),
        groove.top(),
        groove.top() + 9.0 * k,
        true,
    );
    if g_top.len() >= 3 {
        painter.add(Shape::mesh(super::paint::gradient_mesh(
            &g_top,
            Pos2::new(0.0, groove.top()),
            Pos2::new(0.0, groove.top() + 9.0 * k),
            &[
                (0.0, with_alpha(SHADOW_INK, 0.75)),
                (1.0, with_alpha(SHADOW_INK, 0.0)),
            ],
            4,
        )));
    }
}

fn clip_band(poly: &[Pos2], a0: f32, a1: f32, horizontal_cut: bool) -> Vec<Pos2> {
    if horizontal_cut {
        let p = super::paint::clip_halfplane(poly, 0.0, 1.0, -a0);
        super::paint::clip_halfplane(&p, 0.0, -1.0, a1)
    } else {
        let p = super::paint::clip_halfplane(poly, 1.0, 0.0, -a0);
        super::paint::clip_halfplane(&p, -1.0, 0.0, a1)
    }
}

/// Paint the graphite pill thumb for the vertical slider at value `t`.
pub fn paint_vertical_thumb(
    ctx: &Context,
    painter: &Painter,
    box_rect: Rect,
    t: f32,
    hovered: bool,
    pressed: bool,
) {
    let k = box_rect.height() / 270.0;
    if k <= 0.02 {
        return;
    }
    let geo = VerticalGeometry { box_rect, k };
    let track = geo.track();
    let center = Pos2::new(track.center().x, geo.thumb_center_y(t));
    let thumb = Rect::from_center_size(center, Vec2::new(52.0 * k, 82.0 * k));
    // Contact shadow inside groove under the thumb.
    painter.rect_filled(
        thumb.translate(Vec2::new(0.0, 2.5 * k)),
        CornerRadius::same((26.0 * k).round().max(2.0) as u8),
        with_alpha(Color32::from_rgb(0x03, 0x04, 0x05), 0.52),
    );
    paint_thumb(ctx, painter, thumb, 26.0 * k, hovered, pressed);
}

/// Interactive vertical deck slider. `height` is the full kit box height
/// (ticks included); width is derived (150/270).
pub fn vertical(ui: &mut Ui, value: &mut f32, height: f32) -> Response {
    let height = height.max(90.0);
    let width = height * (150.0 / 270.0);
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let mut t = value.clamp(0.0, 1.0);
    let geo = VerticalGeometry {
        box_rect: rect,
        k: height / 270.0,
    };
    let track = geo.track();
    let hit = Rect::from_min_max(
        Pos2::new(track.left() - 14.0, track.top()),
        Pos2::new(track.right() + 14.0, track.bottom()),
    );

    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        if let Some(pos) = response.interact_pointer_pos() {
            if response.dragged() || (response.clicked() && hit.contains(pos)) {
                let thumb_h = 82.0 * geo.k;
                let top_c = track.top() + thumb_h * 0.5;
                let bottom_c = track.bottom() - thumb_h * 0.5;
                let nt = ((bottom_c - pos.y) / (bottom_c - top_c).max(1.0)).clamp(0.0, 1.0);
                if (nt - t).abs() > f32::EPSILON {
                    t = nt;
                    response.mark_changed();
                }
            }
        }
        if response.has_focus() {
            let (dec, inc) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowRight),
                )
            });
            let home = ui.input(|i| i.key_pressed(Key::Home));
            let end = ui.input(|i| i.key_pressed(Key::End));
            let old = t;
            if dec {
                t = (t - 0.01).max(0.0);
            }
            if inc {
                t = (t + 0.01).min(1.0);
            }
            if home {
                t = 0.0;
            }
            if end {
                t = 1.0;
            }
            if (t - old).abs() > f32::EPSILON {
                response.mark_changed();
            }
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }
    if (t - *value).abs() > f32::EPSILON {
        *value = t;
    }

    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        paint_vertical_track(&ctx, painter, rect);
        paint_vertical_thumb(
            &ctx,
            painter,
            rect,
            t,
            enabled && response.hovered(),
            enabled && response.is_pointer_button_down_on(),
        );
        if response.has_focus() {
            stroke_round_rect(
                painter,
                track.expand(3.0),
                16,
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
    response.widget_info(|| eframe::egui::WidgetInfo::slider(enabled, t as f64, ""));
    response
}

// ---------------------------------------------------------------------------
// Horizontal settings slider (same recessed track + graphite pill materials)

fn slider_fraction(value: f32, lo: f32, hi: f32) -> f32 {
    if hi - lo <= f32::EPSILON {
        0.0
    } else {
        ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
    }
}

fn horizontal_track_rect(rect: Rect) -> Rect {
    let h = 28.0_f32.min(rect.height()).max(18.0);
    let inset = 12.0_f32.min(rect.width() * 0.25);
    Rect::from_min_max(
        Pos2::new(rect.left() + inset, rect.center().y - h * 0.5),
        Pos2::new(rect.right() - inset, rect.center().y + h * 0.5),
    )
}

/// Paint a horizontal recessed slider track and pill thumb at `t` (0..1).
pub fn paint_horizontal(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    t: f32,
    hovered: bool,
    pressed: bool,
) {
    let track = horizontal_track_rect(rect);
    if track.width() <= 8.0 || track.height() <= 4.0 {
        return;
    }
    let r = (track.height() * 0.5).round().min(255.0) as u8;
    // Flat recessed track: solid well tone + grain + hairline.
    painter.add(Shape::Vec(super::materials::well_shapes(
        Some(ctx),
        track,
        r,
        false,
        hovered,
    )));
    // Thin flat centre line so the travel reads as a track (no groove/bevels).
    let groove = Rect::from_min_max(
        Pos2::new(track.left() + 14.0, track.center().y - 1.5),
        Pos2::new(track.right() - 14.0, track.center().y + 1.5),
    );
    painter.rect_filled(
        groove,
        CornerRadius::same(2),
        with_alpha(SURFACE_BORDER_INK, 0.20),
    );
    // Thumb: flat graphite pill (22 x track + 8).
    let travel = (track.width() - 32.0).max(0.0);
    let cx = track.left() + 16.0 + t.clamp(0.0, 1.0) * travel;
    let thumb = Rect::from_center_size(
        Pos2::new(cx, track.center().y),
        Vec2::new(22.0, track.height() + 8.0),
    );
    paint_thumb(ctx, painter, thumb, 11.0, hovered, pressed);
}

/// Horizontal hardware slider with optional right-aligned mono readout,
/// mirroring the legacy `theme::slider` interaction contract.
pub fn horizontal(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    width: f32,
    readout: Option<&str>,
) -> Response {
    let lo = range.start().min(*range.end());
    let hi = range.start().max(*range.end());
    let span = (hi - lo).max(f32::EPSILON);
    *value = value.clamp(lo, hi);
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let width = width.max(96.0);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, 30.0), sense);

    let readout_w = readout
        .map(|text| {
            ui.painter()
                .layout_no_wrap(
                    text.to_owned(),
                    super::typography::mono(11.0),
                    TEXT_SECONDARY_INK,
                )
                .size()
                .x
                + 10.0
        })
        .unwrap_or(0.0);
    let slider_rect = Rect::from_min_max(
        rect.min,
        Pos2::new(
            (rect.right() - readout_w).max(rect.left() + 48.0),
            rect.bottom(),
        ),
    );
    let track = horizontal_track_rect(slider_rect);

    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        if let Some(pos) = response.interact_pointer_pos() {
            let on_track = pos.x >= track.left() - 8.0 && pos.x <= track.right() + 8.0;
            if response.dragged() || (response.clicked() && on_track) {
                let travel = (track.width() - 32.0).max(1.0);
                let t = ((pos.x - track.left() - 16.0) / travel).clamp(0.0, 1.0);
                let new = lo + t * (hi - lo);
                if (new - *value).abs() > f32::EPSILON {
                    *value = new;
                    response.mark_changed();
                }
            }
        }
        if response.has_focus() {
            let (left, right, home, end) = ui.input(|input| {
                (
                    input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowDown),
                    input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowUp),
                    input.key_pressed(Key::Home),
                    input.key_pressed(Key::End),
                )
            });
            let old = *value;
            let step = span / 100.0;
            if left {
                *value = (*value - step).max(lo);
            }
            if right {
                *value = (*value + step).min(hi);
            }
            if home {
                *value = lo;
            }
            if end {
                *value = hi;
            }
            if (*value - old).abs() > f32::EPSILON {
                response.mark_changed();
            }
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
    }

    response.widget_info(|| {
        eframe::egui::WidgetInfo::slider(enabled, *value as f64, readout.unwrap_or(""))
    });

    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        let t = slider_fraction(*value, lo, hi);
        paint_horizontal(
            &ctx,
            painter,
            slider_rect,
            t,
            enabled && response.hovered(),
            enabled && response.is_pointer_button_down_on(),
        );
        if response.has_focus() {
            stroke_round_rect(
                painter,
                track.expand(3.0),
                ((track.height() * 0.5) + 3.0).round() as u8,
                1.2,
                with_alpha(BRASS_GOLD_SPEC, 0.85),
            );
        }
        if !enabled {
            painter.rect_filled(
                slider_rect,
                CornerRadius::same(RADIUS_SM),
                with_alpha(Color32::from_rgb(0xc9, 0xcb, 0xce), 0.45),
            );
        }
        if let Some(text) = readout {
            let ink = if enabled {
                TEXT_SECONDARY_INK
            } else {
                TEXT_MUTED_INK
            };
            painter.text(
                Pos2::new(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
                text,
                super::typography::mono(11.0),
                ink,
            );
        }
    }

    response
}

/// Dimmed caption ink for disabled readouts.
const TEXT_MUTED_INK: Color32 = TEXT_CAPTION_INK;
