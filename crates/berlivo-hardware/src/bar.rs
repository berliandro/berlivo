//! The clean Berlivo bar surface (symmetric hardware slab).
//!
//! Allowed content ONLY: bead-blasted aluminum slab + frame + grain, a brass
//! audio jack on **both** ends (symmetric lockup), centered OLED glass with
//! soft gloss, waveform + centre line, record dot + glow, mono readout and one
//! soft cast shadow from the whole silhouette. This component exposes **no**
//! button, icon, knob or slider slots: it is a pure display object.
//! Interaction belongs to the app around it (global hotkeys, keyboard
//! transport, click-to-focus on the floating HUD).

use egui::{Color32, Context, CornerRadius, Painter, Pos2, Rect, Shape, Vec2};

use super::paint::{
    clip_halfplane, fill_gradient_poly, fill_grid, gradient_mesh, grain_mesh, round_rect_poly,
    with_alpha,
};
use super::tokens::*;
use super::{eyelet, oled};

/// Body aspect (width / height) of the symmetric slab: left jack cap +
/// centered OLED + right jack cap.
pub const BAR_ASPECT: f32 = BAR_BODY_W / BAR_BODY_H;

/// The floating HUD shares the symmetric slab geometry.
pub const HUD_ASPECT: f32 = BAR_ASPECT;

/// Body size for a given height, keeping the reference aspect.
pub fn body_size(height: f32) -> Vec2 {
    Vec2::new(height * BAR_ASPECT, height)
}

/// HUD slab size for a given height (same symmetric aspect).
pub fn hud_body_size(height: f32) -> Vec2 {
    Vec2::new(height * HUD_ASPECT, height)
}

// Single-shape shadow parameters in reference units (`s = body_h / 421.4`).
// The shadow is one rounded-box distance field, offset slightly down-left to
// follow the upper-right key light. It feathers across `SHADOW_BLUR` and
// reaches zero before the body's shadow margins.
const SHADOW_BLUR: f32 = 170.0;
const SHADOW_DX: f32 = -6.0;
const SHADOW_DY: f32 = 16.0;
/// Peak alpha at the silhouette edge (scaled by the caller's strength).
const SHADOW_PEAK: f32 = 0.44;
/// In-page hero bar (Dictate deck): lighter than the floating HUD so the
/// shadow reads as a soft contact shadow over the light studio panels instead
/// of a heavy dark halo. Effective peak alpha = 0.44 × 0.30 ≈ 0.13.
const HERO_SHADOW_STRENGTH: f32 = 0.30;
/// Floating desktop HUD strength: still deeper than the in-page hero so the
/// floating bar separates from white documents, but softened from 0.54 after
/// compositing the HUD bitmap over light/dark/mixed backgrounds showed a dense
/// dark halo around the slab. Effective peak alpha = 0.44 × 0.44 ≈ 0.19.
const HUD_SHADOW_STRENGTH: f32 = 0.44;

/// Extra shadow reach (logical px) a caller must reserve around the bar body:
/// `(left, top, right, bottom)`.
pub fn shadow_extents(body_h: f32) -> (f32, f32, f32, f32) {
    let s = body_h / BAR_BODY_H;
    let blur = SHADOW_BLUR * s;
    let dx = SHADOW_DX * s;
    let dy = SHADOW_DY * s;
    (blur - dx, blur - dy, blur + dx, blur + dy)
}

/// Signed distance from `(x, y)` to a rounded rectangle centred at `(cx, cy)`.
fn rounded_box_sdf(x: f32, y: f32, cx: f32, cy: f32, half_w: f32, half_h: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (half_w - r).max(0.0);
    let qy = (y - cy).abs() - (half_h - r).max(0.0);
    let outside = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

/// Paint one soft cast shadow for the whole slab silhouette as a single
/// feathered rounded-box field (no separate left band, corner cavity or bottom
/// drop — so no seams or square corners can appear).
fn paint_shadow(painter: &Painter, body: Rect, s: f32, strength: f32) {
    if body.width() <= 0.0 || body.height() <= 0.0 {
        return;
    }
    let blur = SHADOW_BLUR * s;
    let center = body.center() + Vec2::new(SHADOW_DX * s, SHADOW_DY * s);
    let radius = 97.0 * s;
    let half_w = body.width() * 0.5;
    let half_h = body.height() * 0.5;
    let field = Rect::from_center_size(center, body.size() + Vec2::splat(blur * 2.0));
    // A dense grid keeps the falloff smooth at 1x through 2x DPI; vertex alpha
    // interpolates linearly across each quad.
    let nx = 56;
    let ny = 30;
    let mesh = fill_grid(field, nx, ny, |u, v| {
        let x = field.left() + field.width() * u;
        let y = field.top() + field.height() * v;
        let d = rounded_box_sdf(x, y, center.x, center.y, half_w, half_h, radius);
        let t = (d / blur).clamp(0.0, 1.0);
        // Gaussian-like bell falloff, normalised to exactly 0 at the feather
        // limit: a wide, soft penumbra instead of a dense dark core.
        let k = 3.2_f32;
        let falloff = ((-k * t * t).exp() - (-k).exp()) / (1.0 - (-k).exp());
        with_alpha(SHADOW_INK, SHADOW_PEAK * strength * falloff)
    });
    painter.add(Shape::mesh(mesh));
}

/// Paint the complete clean bar with its single soft cast shadow. `body` is
/// the slab rect (use [`body_size`] to keep the 5.56:1 aspect); the shadow
/// feathers outside `body`, so leave room around it.
pub fn paint(ctx: &Context, painter: &Painter, body: Rect, content: &oled::BarContent) {
    // Soft contact shadow for the in-page hero bar: same SDF/blur geometry as
    // the HUD, but much lower peak alpha so it reads gently over the light
    // studio panels instead of forming a dark halo.
    paint_inner(ctx, painter, body, content, true, HERO_SHADOW_STRENGTH);
}

/// Paint the symmetric floating HUD bar: same slab, two brass jacks and
/// centered OLED, with one soft cast shadow tuned for desktop compositing.
pub fn paint_hud(ctx: &Context, painter: &Painter, body: Rect, content: &oled::BarContent) {
    paint_inner(ctx, painter, body, content, true, HUD_SHADOW_STRENGTH);
}

/// Paint the bar body only (no surrounding cast shadow): used when a window
/// is shaped to the bar's rounded silhouette. A slightly expanded base fill
/// bleeds under the region edge so anti-aliasing never reveals the window
/// background.
pub fn paint_shaped(ctx: &Context, painter: &Painter, body: Rect, content: &oled::BarContent) {
    paint_inner(ctx, painter, body, content, false, 1.0);
}

fn paint_inner(
    ctx: &Context,
    painter: &Painter,
    body: Rect,
    content: &oled::BarContent,
    cast_shadow: bool,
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

    // 1. Single soft cast shadow behind the slab (or an edge bleed for the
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

    // 7. OLED glass housing, centered between the two symmetric jack caps.
    let screen_left_pad = BAR_SCREEN_X * s;
    let screen = Rect::from_min_max(
        Pos2::new(body.left() + screen_left_pad, body.top() + BAR_SCREEN_Y * s),
        Pos2::new(
            body.left() + screen_left_pad + BAR_SCREEN_W * s,
            body.top() + (BAR_SCREEN_Y + BAR_SCREEN_H) * s,
        ),
    );
    let (glass, outer_r, glass_r) = oled::bar_glass_geom(screen);
    oled::paint_shell(painter, screen, outer_r, glass, glass_r);
    oled::paint_bar_content(painter, glass, content);

    // 8. Brass audio jacks on both caps, mirrored around the OLED.
    // Left jack centre in the left cap; right jack mirrors it in the right cap.
    let cap = BAR_SCREEN_X;
    let jack_x = cap * 0.5;
    let jack_y = BAR_EYELET_Y;
    eyelet::paint(
        painter,
        Pos2::new(body.left() + jack_x * s, body.top() + jack_y * s),
        BAR_EYELET_R * s,
    );
    eyelet::paint(
        painter,
        Pos2::new(body.right() - jack_x * s, body.top() + jack_y * s),
        BAR_EYELET_R * s,
    );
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

fn _keep_gradient_mesh(poly: &[Pos2], p0: Pos2, p1: Pos2) -> Shape {
    Shape::mesh(gradient_mesh(poly, p0, p1, &ALUMINUM_FACE_STOPS, 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effective_peak(strength: f32) -> f32 {
        SHADOW_PEAK * strength
    }

    #[test]
    fn hero_shadow_is_softer_than_the_hud_shadow() {
        // Main-tab (hero) peak alpha is ~0.13 (was 0.46 × 0.44 ≈ 0.20).
        let hero = effective_peak(HERO_SHADOW_STRENGTH);
        let hud = effective_peak(HUD_SHADOW_STRENGTH);
        assert!((hero - 0.132).abs() < 1e-4, "hero peak {hero}");
        assert!(hero < 0.16, "hero peak {hero}");
        assert!((hud - 0.1936).abs() < 1e-4, "hud peak {hud}");
        assert!(
            hud < 0.21,
            "hud peak {hud} should be softer than 0.54 × 0.44 ≈ 0.24"
        );
        assert!(hero < hud, "hero {hero} should be softer than HUD {hud}");
        // Shadow reach used for layout stays positive and symmetric in blur.
        let (left, top, right, bottom) = shadow_extents(115.0);
        assert!(left > 0.0 && top > 0.0 && right > 0.0 && bottom > 0.0);
    }
}
