//! The clean Berlivo bar surface (Reference #2).
//!
//! Allowed content ONLY: bead-blasted aluminum slab + frame + grain, brass
//! eyelet, Space Grotesk BERLIVO wordmark (full bar only), OLED glass with
//! soft gloss, waveform + centre line, record dot + glow, mono readout, cast
//! shadow. This component exposes **no** button, icon, knob or slider slots:
//! it is a pure display object. Interaction belongs to the app around it
//! (global hotkeys, keyboard transport).

use eframe::egui::{Color32, Context, CornerRadius, Painter, Pos2, Rect, Shape, Vec2};

use super::paint::{
    clip_halfplane, fill_gradient_poly, fill_grid, gradient_mesh, grain_mesh, round_rect_poly,
    smoothstep, with_alpha,
};
use super::tokens::*;
use super::{eyelet, oled, title};

/// Body aspect (width / height) of the reference slab: 2409 x 421.4.
pub const BAR_ASPECT: f32 = BAR_BODY_W / BAR_BODY_H;

/// Body aspect of the wordmark-free floating HUD slab (2052.5 x 421.4).
pub const HUD_ASPECT: f32 = HUD_BODY_W / BAR_BODY_H;

/// Body size for a given height, keeping the reference aspect.
pub fn body_size(height: f32) -> Vec2 {
    Vec2::new(height * BAR_ASPECT, height)
}

/// HUD slab size for a given height (eyelet cap + OLED + right rim, no logo).
pub fn hud_body_size(height: f32) -> Vec2 {
    Vec2::new(height * HUD_ASPECT, height)
}

/// Cast shadow fields (`#050607`): left band, bottom drop and corner cavity.
/// No blur filters, no rectangular edges. `strength` scales the whole field
/// (the in-app hero bar uses 0.48, the floating HUD a slightly lighter 0.56).
fn paint_shadow(painter: &Painter, body: Rect, s: f32, strength: f32) {
    let decay: [(f32, f32); 9] = [
        (0.00, 0.585),
        (0.03, 0.585),
        (0.08, 0.545),
        (0.16, 0.470),
        (0.30, 0.350),
        (0.50, 0.205),
        (0.70, 0.100),
        (0.86, 0.036),
        (1.00, 0.000),
    ];
    // Bottom drop decay at fraction vt of its 392s falloff (peak-relative).
    let decay_at = |vt: f32| -> f32 {
        let vt = vt.clamp(0.0, 1.0);
        let mut peak = 0.585;
        for pair in decay.windows(2) {
            if vt <= pair[1].0 {
                let f = (vt - pair[0].0) / (pair[1].0 - pair[0].0);
                peak = pair[0].1 + (pair[1].1 - pair[0].1) * f;
                break;
            }
            peak = pair[1].1;
        }
        peak / 0.585
    };

    // --- Left band (x = body.left - 288s .. body.left) -------------------
    // Above the lip it ramps in vertically; below the lip it follows the same
    // decay as the bottom drop so the two fields meet without a seam.
    let band = Rect::from_min_max(
        Pos2::new(body.left() - 288.0 * s, body.top() - 10.0 * s),
        Pos2::new(body.left(), body.bottom() + 392.0 * s),
    );
    let profile: [(f32, f32); 10] = [
        (0.00, 0.054),
        (0.11, 0.089),
        (0.22, 0.143),
        (0.34, 0.215),
        (0.47, 0.313),
        (0.62, 0.437),
        (0.77, 0.532),
        (0.88, 0.566),
        (0.95, 0.610),
        (1.00, 0.642),
    ];
    let mesh = fill_grid(band, 14, 24, |u, v| {
        let t = u.clamp(0.0, 1.0);
        let mut p = 0.054;
        for pair in profile.windows(2) {
            if t <= pair[1].0 {
                let f = (t - pair[0].0) / (pair[1].0 - pair[0].0);
                p = pair[0].1 + (pair[1].1 - pair[0].1) * f;
                break;
            }
            p = pair[1].1;
        }
        let y = band.top() + band.height() * v;
        let vertical = if y <= body.bottom() {
            smoothstep(body.top() - 6.0 * s, body.top() + 270.0 * s, y)
        } else {
            // 0.642 (band edge) / 0.585 (drop peak) scale keeps the alpha equal
            // to the drop field at x = body.left.
            let vt = (y - body.bottom()) / (392.0 * s);
            decay_at(vt) * (0.642 / 0.585)
        };
        with_alpha(
            SHADOW_INK,
            (p * vertical.min(1.10) * strength).clamp(0.0, 1.0),
        )
    });
    painter.add(Shape::mesh(mesh));

    // --- Corner cavity fill under the rounded bottom-left corner --------
    let cavity = Rect::from_min_max(
        Pos2::new(body.left(), body.bottom() - 86.0 * s),
        Pos2::new(body.left() + 110.0 * s, body.bottom() + 3.0 * s),
    );
    painter.rect_filled(
        cavity,
        CornerRadius::ZERO,
        with_alpha(SHADOW_INK, 0.56 * strength),
    );

    // --- Bottom drop (y = body.bottom - 4s .. body.bottom + 392s) --------
    let drop = Rect::from_min_max(
        Pos2::new(body.left(), body.bottom() - 4.0 * s),
        Pos2::new(body.right() + 40.0 * s, body.bottom() + 392.0 * s),
    );
    let mesh = fill_grid(drop, 22, 14, |u, v| {
        let x = drop.left() + drop.width() * u;
        let y = drop.top() + drop.height() * v;
        let vt = ((y - body.bottom()) / (392.0 * s)).clamp(0.0, 1.0);
        let peak = 0.585 * decay_at(vt);
        // Horizontal fade: 1.10 at the left edge (meets the left band), 1.0
        // by +562s, full until right-437s, then to zero at right-8s.
        let left_boost = 1.10 - 0.10 * smoothstep(body.left(), body.left() + 562.0 * s, x);
        let right_fade = 1.0 - smoothstep(body.right() - 437.0 * s, body.right() - 8.0 * s, x);
        with_alpha(
            SHADOW_INK,
            (peak * left_boost * right_fade * strength).clamp(0.0, 1.0),
        )
    });
    painter.add(Shape::mesh(mesh));
}

/// Paint the complete bar with its cast shadow. `body` is the slab rect
/// (use [`body_size`] to keep the 5.72:1 aspect); the shadow feathers outside
/// `body`, so leave room around it.
pub fn paint(ctx: &Context, painter: &Painter, body: Rect, content: &oled::BarContent) {
    // Slightly lighter than 1.0 so the in-page float reads clean on the light
    // studio panels instead of smearing over neighbouring content.
    paint_inner(ctx, painter, body, content, true, true, 0.48);
}

/// Paint the wordmark-free floating HUD bar: same bead-blasted slab, eyelet
/// and OLED, but the logotype bay is removed and the OLED is anchored to the
/// right rim. `body` uses [`hud_body_size`]. The cast shadow is a slightly
/// lighter 0.56 of the reference field so it sits softly over desktop content.
pub fn paint_hud(ctx: &Context, painter: &Painter, body: Rect, content: &oled::BarContent) {
    paint_inner(ctx, painter, body, content, true, false, 0.56);
}

/// Paint the bar body only (no surrounding cast shadow): used when a window
/// is shaped to the bar's rounded silhouette. A slightly expanded base fill
/// bleeds under the region edge so anti-aliasing never reveals the window
/// background.
pub fn paint_shaped(ctx: &Context, painter: &Painter, body: Rect, content: &oled::BarContent) {
    paint_inner(ctx, painter, body, content, false, true, 1.0);
}

fn paint_inner(
    ctx: &Context,
    painter: &Painter,
    body: Rect,
    content: &oled::BarContent,
    cast_shadow: bool,
    with_logo: bool,
    shadow_strength: f32,
) {
    if body.width() <= 8.0 || body.height() <= 4.0 {
        return;
    }
    let s = body.height() / BAR_BODY_H;

    // 2. Slab silhouette: left r 86, right r 108 (concentric with screen r 74).
    let left_r = (86.0 * s).round().clamp(1.0, 255.0) as u8;
    let right_r = (108.0 * s).round().clamp(1.0, 255.0) as u8;
    let radii = CornerRadius {
        nw: left_r,
        ne: right_r,
        sw: left_r,
        se: right_r,
    };

    // 1. Feathered cast shadow behind the slab (or an edge bleed for the
    // shaped HUD window).
    if cast_shadow {
        paint_shadow(painter, body, s, shadow_strength);
    } else {
        painter.rect_filled(body.expand(0.8), radii, Color32::from_rgb(0xcf, 0xd1, 0xd4));
    }

    let body_poly = round_rect_poly(body, radii, 10);

    // Left dark frame base (vertical gradient).
    fill_gradient_poly(
        painter,
        &body_poly,
        Pos2::new(0.0, body.top()),
        Pos2::new(0.0, body.bottom()),
        &[
            (0.0, Color32::from_rgb(0x9a, 0x9c, 0x9f)),
            (0.08, Color32::from_rgb(0x86, 0x88, 0x8b)),
            (0.30, Color32::from_rgb(0x78, 0x7a, 0x7e)),
            (0.70, Color32::from_rgb(0x75, 0x77, 0x7b)),
            (0.93, Color32::from_rgb(0x7b, 0x7d, 0x80)),
            (1.0, Color32::from_rgb(0x92, 0x94, 0x97)),
        ],
        14,
    );

    // 3. Face plane (inset, nested radii: left 78 / right 98 at reference).
    let face = Rect::from_min_max(
        Pos2::new(body.left() + 9.5 * s, body.top() + 9.9 * s),
        Pos2::new(body.right() - 7.0 * s, body.bottom() - 10.2 * s),
    );
    let face_radii = CornerRadius {
        nw: (78.0 * s).round().clamp(1.0, 255.0) as u8,
        ne: (98.0 * s).round().clamp(1.0, 255.0) as u8,
        sw: (78.0 * s).round().clamp(1.0, 255.0) as u8,
        se: (98.0 * s).round().clamp(1.0, 255.0) as u8,
    };
    let face_poly = round_rect_poly(face, face_radii, 10);
    fill_gradient_poly(
        painter,
        &face_poly,
        Pos2::new(face.left(), face.bottom()),
        Pos2::new(face.right(), face.top()),
        &[
            (0.00, Color32::from_rgb(0xa8, 0xab, 0xae)),
            (0.20, Color32::from_rgb(0xb2, 0xb5, 0xb7)),
            (0.40, Color32::from_rgb(0xbb, 0xbe, 0xc1)),
            (0.55, Color32::from_rgb(0xc2, 0xc5, 0xc8)),
            (0.72, Color32::from_rgb(0xca, 0xcd, 0xd0)),
            (0.88, Color32::from_rgb(0xd1, 0xd5, 0xd7)),
            (1.00, Color32::from_rgb(0xd7, 0xda, 0xdd)),
        ],
        20,
    );
    // Bead-blasted grain over the face.
    let mut grain_poly = face_poly.clone();
    grain_poly.retain(|p| p.x >= body.left() && p.x <= body.right());
    painter.add(Shape::mesh(grain_mesh(ctx, &grain_poly)));

    // 4. Frame strips, clipped to the slab silhouette.
    // Top strip (#b0b2b5 -> #dbdddf).
    let top_strip = band(&body_poly, 0.0, body.top(), 0.0, body.top() + 11.4 * s);
    fill_gradient_poly(
        painter,
        &top_strip,
        Pos2::new(body.left(), 0.0),
        Pos2::new(body.right(), 0.0),
        &[
            (0.0, ALU_FRAME_TOP_LO),
            (0.25, Color32::from_rgb(0xb9, 0xbb, 0xbe)),
            (0.55, Color32::from_rgb(0xc5, 0xc7, 0xc9)),
            (0.80, Color32::from_rgb(0xd3, 0xd5, 0xd7)),
            (1.0, ALU_FRAME_TOP_HI),
        ],
        14,
    );
    // Left strip (10 px wide, vertical gradient).
    let left_strip = band(&body_poly, body.left(), 0.0, body.left() + 10.0 * s, 0.0);
    fill_gradient_poly(
        painter,
        &left_strip,
        Pos2::new(0.0, body.top()),
        Pos2::new(0.0, body.bottom()),
        &[
            (0.0, Color32::from_rgb(0x9a, 0x9c, 0x9f)),
            (0.10, Color32::from_rgb(0x82, 0x84, 0x87)),
            (0.35, ALU_FRAME_LEFT),
            (0.80, Color32::from_rgb(0x75, 0x77, 0x7b)),
            (1.0, Color32::from_rgb(0x8d, 0x8f, 0x92)),
        ],
        12,
    );
    // Bottom lip (#878a8d -> #787b7e).
    let lip = band(
        &body_poly,
        0.0,
        body.bottom() - 10.6 * s,
        0.0,
        body.bottom(),
    );
    fill_gradient_poly(
        painter,
        &lip,
        Pos2::new(0.0, body.bottom() - 10.6 * s),
        Pos2::new(0.0, body.bottom()),
        &[
            (0.0, Color32::from_rgb(0x87, 0x8a, 0x8d)),
            (0.35, Color32::from_rgb(0x7e, 0x81, 0x84)),
            (1.0, Color32::from_rgb(0x78, 0x7b, 0x7e)),
        ],
        6,
    );

    // 5. Right satin rim (29 px wide) with one soft sheen.
    let rim_x0 = body.right() - BAR_RIGHT_RIM * s;
    let rim = band(&body_poly, rim_x0, 0.0, body.right(), 0.0);
    fill_gradient_poly(
        painter,
        &rim,
        Pos2::new(rim_x0, body.top()),
        Pos2::new(body.right(), body.top()),
        &[
            (0.0, Color32::from_rgb(0xc6, 0xc8, 0xcb)),
            (0.45, ALU_FRAME_RIGHT),
            (1.0, Color32::from_rgb(0xe2, 0xe3, 0xe5)),
        ],
        10,
    );
    // Soft satin sheen toward the right edge: one gentle accumulation, no
    // hard white specular line or double outline.
    fill_gradient_poly(
        painter,
        &rim,
        Pos2::new(rim_x0, 0.0),
        Pos2::new(body.right(), 0.0),
        &[
            (0.00, with_alpha(Color32::WHITE, 0.0)),
            (0.45, with_alpha(Color32::WHITE, 0.03)),
            (0.75, with_alpha(Color32::WHITE, 0.09)),
            (0.90, with_alpha(Color32::WHITE, 0.16)),
            (1.00, with_alpha(Color32::WHITE, 0.24)),
        ],
        12,
    );

    // 6. Micro-chamfer edge sheen.
    // Top inner line (white, 0.08 -> 0.46 across the width).
    let top_line = band(
        &body_poly,
        face.left() + 20.0 * s,
        face.top() - 0.2 * s,
        face.right() - 60.0 * s,
        face.top() + 1.2 * s,
    );
    fill_gradient_poly(
        painter,
        &top_line,
        Pos2::new(body.left(), 0.0),
        Pos2::new(body.right(), 0.0),
        &[
            (0.0, with_alpha(Color32::WHITE, 0.05)),
            (0.35, with_alpha(Color32::WHITE, 0.20)),
            (0.80, with_alpha(Color32::WHITE, 0.30)),
            (1.0, with_alpha(Color32::WHITE, 0.20)),
        ],
        10,
    );
    // Bottom inner edge shadow line (#5e6165 at 45%).
    let bottom_line = band(
        &body_poly,
        face.left() + 60.0 * s,
        face.bottom() - 1.0 * s,
        face.right() - 70.0 * s,
        face.bottom() + 0.8 * s,
    );
    fill_gradient_poly(
        painter,
        &bottom_line,
        Pos2::new(body.left(), 0.0),
        Pos2::new(body.right(), 0.0),
        &[
            (0.0, with_alpha(ALU_EDGE_HAIRLINE, 0.0)),
            (0.25, with_alpha(ALU_EDGE_HAIRLINE, 0.42)),
            (0.85, with_alpha(ALU_EDGE_HAIRLINE, 0.34)),
            (1.0, with_alpha(ALU_EDGE_HAIRLINE, 0.0)),
        ],
        10,
    );

    // 7. OLED glass housing, anchored to the right rim (same 29-unit inset as
    // the reference). On the full bar this lands at BAR_SCREEN_X; on the
    // wordmark-free HUD slab it slides left to fill the freed bay.
    let screen_right_pad = (BAR_BODY_W - (BAR_SCREEN_X + BAR_SCREEN_W)) * s;
    let screen = Rect::from_min_max(
        Pos2::new(
            body.right() - screen_right_pad - BAR_SCREEN_W * s,
            body.top() + BAR_SCREEN_Y * s,
        ),
        Pos2::new(
            body.right() - screen_right_pad,
            body.top() + (BAR_SCREEN_Y + BAR_SCREEN_H) * s,
        ),
    );
    let (glass, outer_r, glass_r) = oled::bar_glass_geom(screen);
    oled::paint_shell(painter, screen, outer_r, glass, glass_r);
    oled::paint_bar_content(painter, glass, content);

    // 8. Brass eyelet (centred in the left cap on the HUD variant; at the
    // reference position before the logotype on the full bar).
    let (eyelet_x, eyelet_y) = if with_logo {
        (BAR_EYELET_X, BAR_EYELET_Y)
    } else {
        (HUD_EYELET_X, HUD_EYELET_Y)
    };
    eyelet::paint(
        painter,
        Pos2::new(body.left() + eyelet_x * s, body.top() + eyelet_y * s),
        BAR_EYELET_R * s,
    );

    // 9. Hollow-outline BERLIVO logotype (full bar only; the floating HUD is
    // wordmark-free).
    if with_logo {
        let logo = Rect::from_min_size(
            Pos2::new(body.left() + BAR_LOGO_X * s, body.top() + BAR_LOGO_Y * s),
            Vec2::new(BAR_LOGO_W * s, BAR_LOGO_H * s),
        );
        title::paint_title(painter, logo, LOGO_OUTLINE);
    }
}

/// Clip a band of the slab silhouette: optional x bounds and optional y bounds.
fn band(body_poly: &[Pos2], x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Pos2> {
    let mut poly = body_poly.to_vec();
    if x1 > x0 {
        poly = clip_halfplane(&poly, 1.0, 0.0, -x0);
        poly = clip_halfplane(&poly, -1.0, 0.0, x1);
    }
    if y1 > y0 {
        poly = clip_halfplane(&poly, 0.0, 1.0, -y0);
        poly = clip_halfplane(&poly, 0.0, -1.0, y1);
    }
    poly
}

/// Unused helper guard for gradient reuse.
#[allow(dead_code)]
fn _keep_gradient_mesh(poly: &[Pos2], p0: Pos2, p1: Pos2) -> Shape {
    Shape::mesh(gradient_mesh(poly, p0, p1, &ALUMINUM_FACE_STOPS, 8))
}
