//! Flat modern-minimal foundation surfaces: studio backdrop, bead-blasted
//! aluminum cards (tone + grain + 1px hairline, no bevels), flat wells,
//! single-line seams, flat graphite controls with a subtle right-side light
//! reflection, and feathered cast shadows reserved for floating objects.
//!
//! The surface texture stays: every aluminum surface is filled with the
//! procedural grain texture. Depth comes from tone and hairline borders only —
//! no embossed bands, inner shadows or stacked bevel rings.

use eframe::egui::epaint::RectShape;
use eframe::egui::{
    Color32, Context, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};

use super::paint::{
    fill_gradient_rect, fill_grid, fill_radial, gradient_mesh, grain_mesh, round_rect_poly,
    with_alpha,
};
use super::tokens::*;

// ---------------------------------------------------------------------------
// Studio backdrop

/// Quiet studio gradient: horizontal #c5c8cb -> #cfd1d4 -> #d2d4d7 with a
/// subtle bottom darkening and corner vignettes. Never pure white or colored.
pub fn studio_background(painter: &Painter, rect: Rect) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    fill_gradient_rect(
        painter,
        rect,
        0,
        rect.left_center(),
        rect.right_center(),
        &STUDIO_STOPS,
        16,
    );
    // Top light / bottom shade.
    let wash = fill_grid(rect, 1, 12, |_u, v| {
        if v < 0.45 {
            let a = 0.016 * (1.0 - v / 0.45);
            with_alpha(Color32::WHITE, a)
        } else {
            let t = (v - 0.45) / 0.55;
            with_alpha(Color32::BLACK, 0.055 * t * t)
        }
    });
    painter.add(Shape::mesh(wash));
    // Bottom-left vignette + top-right glint (light from upper-right).
    let bl_r = rect.height() * 0.62;
    fill_radial(
        painter,
        Pos2::new(rect.left(), rect.bottom()),
        bl_r,
        &[
            (0.0, with_alpha(Color32::BLACK, 0.05)),
            (0.6, with_alpha(Color32::BLACK, 0.018)),
            (1.0, with_alpha(Color32::BLACK, 0.0)),
        ],
        Vec2::ZERO,
    );
    fill_radial(
        painter,
        Pos2::new(rect.right() - 12.0, rect.top() + 6.0),
        rect.width().min(rect.height() * 0.5).max(220.0),
        &[
            (0.0, with_alpha(Color32::WHITE, 0.03)),
            (0.6, with_alpha(Color32::WHITE, 0.01)),
            (1.0, with_alpha(Color32::WHITE, 0.0)),
        ],
        Vec2::ZERO,
    );
}

// ---------------------------------------------------------------------------
// Feathered cast shadow (no rectangular edges, no blur filters)

/// Soft cast shadow built from stacked, feathered rounded-rect fields.
/// `offset` is the full spread offset of the shadow (light upper-right means
/// shadows lean down-left). Outer layers fade to alpha 0.
pub fn cast_shadow_stack_with(
    rect: Rect,
    radius: f32,
    peak: f32,
    spread: f32,
    offset: Vec2,
) -> Vec<Shape> {
    let layers = 12usize;
    let mut out = Vec::with_capacity(layers);
    for k in (1..=layers).rev() {
        let t = k as f32 / layers as f32;
        let expand = spread * t;
        let field = rect.expand(expand).translate(offset * t);
        let r = ((radius + expand).round() as u8).max(1);
        let alpha = peak * (1.0 - t).powf(1.9);
        out.push(Shape::rect_filled(
            field,
            CornerRadius::same(r),
            with_alpha(SHADOW_INK, alpha),
        ));
    }
    out
}

/// Standard floating-object cast shadow (leans lower-left).
pub fn cast_shadow_stack(rect: Rect, radius: f32, peak: f32, spread: f32) -> Vec<Shape> {
    cast_shadow_stack_with(
        rect,
        radius,
        peak,
        spread,
        Vec2::new(-spread * 0.10, spread * 0.22),
    )
}

// ---------------------------------------------------------------------------
// Flat bead-blasted aluminum panels (solid tone + grain + 1px hairline)

/// In-window aluminum card / tab: flat, shadowless, texture only.
pub fn module_panel_shapes(ctx: &Context, rect: Rect, radius: u8) -> Vec<Shape> {
    panel_body_shapes(ctx, rect, radius, SURFACE_CARD, 0.15)
}

/// Floating overlay surface (palette, modal, toast): soft cast shadow + flat
/// aluminum body.
pub fn floating_panel_shapes(ctx: &Context, rect: Rect, radius: u8) -> Vec<Shape> {
    let mut shapes = cast_shadow_stack(rect, radius as f32, 0.060, 18.0);
    shapes.extend(panel_body_shapes(ctx, rect, radius, SURFACE_FLOATING, 0.16));
    shapes
}

/// Sidebar rail slab: flat aluminum body with a small contained shadow that
/// fades to zero before every window edge.
pub fn rail_panel_shapes(ctx: &Context, rect: Rect, radius: u8) -> Vec<Shape> {
    let mut shapes = cast_shadow_stack_with(rect, radius as f32, 0.060, 8.0, Vec2::new(-0.4, 2.2));
    shapes.extend(panel_body_shapes(ctx, rect, radius, SURFACE_CARD, 0.15));
    shapes
}

fn panel_body_shapes(
    ctx: &Context,
    rect: Rect,
    radius: u8,
    fill: Color32,
    border_alpha: f32,
) -> Vec<Shape> {
    let mut shapes = Vec::new();
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return shapes;
    }
    let radii = CornerRadius::same(radius);
    let body = round_rect_poly(rect, radii, 8);
    // Flat fill + bead-blasted grain texture.
    shapes.push(Shape::rect_filled(rect, radii, fill));
    shapes.push(Shape::mesh(grain_mesh(ctx, &body)));
    // Single crisp hairline border (no bevels, no inner shadows).
    shapes.push(Shape::Rect(RectShape::new(
        rect,
        radii,
        Color32::TRANSPARENT,
        Stroke::new(1.0_f32, with_alpha(SURFACE_BORDER_INK, border_alpha)),
        StrokeKind::Inside,
    )));
    shapes
}

/// Paint the module aluminum panel body directly (flat, no cast shadow).
pub fn paint_module_panel(ctx: &Context, painter: &Painter, rect: Rect, radius: u8) {
    painter.add(Shape::Vec(module_panel_shapes(ctx, rect, radius)));
}

// ---------------------------------------------------------------------------
// Flat wells (inputs, segmented tracks, recessed plates)

/// Flat recessed well: solid darker aluminum tone + grain + 1px hairline.
/// Focus uses a crisp record-red border; hover darkens the hairline.
pub fn well_shapes(
    ctx: Option<&Context>,
    rect: Rect,
    radius: u8,
    hovered: bool,
    focused: bool,
) -> Vec<Shape> {
    let mut shapes = Vec::new();
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return shapes;
    }
    let radii = CornerRadius::same(radius);
    let body = round_rect_poly(rect, radii, 6);
    let fill = if hovered && !focused {
        SURFACE_WELL_HOVER
    } else {
        SURFACE_WELL
    };
    shapes.push(Shape::rect_filled(rect, radii, fill));
    if let Some(ctx) = ctx {
        shapes.push(Shape::mesh(grain_mesh(ctx, &body)));
    }
    let (stroke, width) = if focused {
        (with_alpha(ACCENT, 0.92), 1.6_f32)
    } else if hovered {
        (with_alpha(SURFACE_BORDER_INK, 0.30), 1.0_f32)
    } else {
        (with_alpha(SURFACE_BORDER_INK, 0.17), 1.0_f32)
    };
    shapes.push(Shape::Rect(RectShape::new(
        rect,
        radii,
        Color32::TRANSPARENT,
        Stroke::new(width, stroke),
        StrokeKind::Inside,
    )));
    shapes
}

pub fn paint_well(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    focused: bool,
) {
    painter.add(Shape::Vec(well_shapes(
        Some(ctx),
        rect,
        radius,
        hovered,
        focused,
    )));
}

// ---------------------------------------------------------------------------
// Seams: single flat 1px hairline (no embossed dark + light pair)

pub fn seam_h(painter: &Painter, x0: f32, x1: f32, y: f32) {
    let (left, right) = (x0.min(x1).round(), x0.max(x1).round());
    if right <= left {
        return;
    }
    let y = y.round();
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(left, y), Pos2::new(right, y + 1.0)),
        CornerRadius::ZERO,
        with_alpha(SURFACE_BORDER_INK, 0.13),
    );
}

pub fn seam_v(painter: &Painter, x: f32, y0: f32, y1: f32) {
    let (top, bottom) = (y0.min(y1).round(), y0.max(y1).round());
    if bottom <= top {
        return;
    }
    let x = x.round();
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + 1.0, bottom)),
        CornerRadius::ZERO,
        with_alpha(SURFACE_BORDER_INK, 0.13),
    );
}

// ---------------------------------------------------------------------------
// Flat graphite keys with a subtle right-side light reflection

/// Soft right-side light reflection (and optional tiny left shade) clipped to
/// a convex body. Flat sheen only — no bevel rings.
pub fn key_reflections(
    painter: &Painter,
    body_poly: &[Pos2],
    rect: Rect,
    right_alpha: f32,
    left_shade: f32,
) {
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return;
    }
    let clip_band = |from_right: bool, frac: f32| -> Vec<Pos2> {
        let w = (rect.width() * frac).clamp(2.0, rect.width() * 0.6);
        if from_right {
            let a = super::paint::clip_halfplane(body_poly, 1.0, 0.0, -(rect.right() - w));
            super::paint::clip_halfplane(&a, -1.0, 0.0, rect.right())
        } else {
            let a = super::paint::clip_halfplane(body_poly, -1.0, 0.0, rect.left() + w);
            super::paint::clip_halfplane(&a, 1.0, 0.0, -rect.left())
        }
    };
    if right_alpha > 0.001 {
        let band = clip_band(true, 0.38);
        if band.len() >= 3 {
            painter.add(Shape::mesh(gradient_mesh(
                &band,
                Pos2::new(rect.right() - rect.width() * 0.38, 0.0),
                Pos2::new(rect.right(), 0.0),
                &[
                    (0.0, with_alpha(Color32::WHITE, 0.0)),
                    (0.6, with_alpha(Color32::WHITE, right_alpha * 0.35)),
                    (1.0, with_alpha(Color32::WHITE, right_alpha)),
                ],
                6,
            )));
        }
    }
    if left_shade > 0.001 {
        let band = clip_band(false, 0.22);
        if band.len() >= 3 {
            painter.add(Shape::mesh(gradient_mesh(
                &band,
                Pos2::new(rect.left(), 0.0),
                Pos2::new(rect.left() + rect.width() * 0.22, 0.0),
                &[
                    (0.0, with_alpha(SHADOW_INK, left_shade)),
                    (1.0, with_alpha(SHADOW_INK, 0.0)),
                ],
                5,
            )));
        }
    }
}

/// Flat graphite cap gradient helper (kept for kit compatibility).
pub fn graphite_cap(painter: &Painter, rect: Rect, radius: u8, hover: f32, pressed: bool) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let hover = hover.clamp(0.0, 1.0);
    let fill = if pressed {
        KEY_GRAPHITE_PRESSED
    } else {
        super::paint::mix(KEY_GRAPHITE_FILL, KEY_GRAPHITE_HOVER, hover)
    };
    painter.rect_filled(rect, CornerRadius::same(radius), fill);
}

/// Paint a flat graphite key/pill face: solid graphite fill (hover lighter,
/// pressed darker), grain, a soft right-side light reflection, and one crisp
/// hairline border. No cast shadows, bevel bands or stacked rings.
pub fn graphite_key_cap(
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
        KEY_GRAPHITE_PRESSED
    } else if hovered {
        KEY_GRAPHITE_HOVER
    } else {
        KEY_GRAPHITE_FILL
    };
    painter.rect_filled(rect, radii, fill);
    key_reflections(
        painter,
        &body,
        rect,
        if pressed {
            0.05
        } else if hovered {
            0.17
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
// Scrim for modal overlays

pub fn scrim(painter: &Painter, rect: Rect) {
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        with_alpha(Color32::from_rgb(0x14, 0x16, 0x18), 0.52),
    );
}

pub fn subtle_shadow(rect: Rect, radius: u8) -> Vec<Shape> {
    cast_shadow_stack(rect, radius as f32, 0.05, 14.0)
}
