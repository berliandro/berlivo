//! Glossy jet-black OLED glass module + display content.
//!
//! Extracted from the accepted Berlivo bar artwork: r 74 outer bezel
//! (`#030405`), r 45 inner glass (`#0b0c0e`), single bright rim arc on the lit
//! right corners, and a soft diagonal gloss wash (max ~13% white, ~120 px soft
//! edge) built from clipped gradient bands - never a hard triangle, never a
//! blur filter.

use eframe::egui::{
    Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};

use super::paint::{
    clip_halfplane, fill_gradient_poly, fill_radial, mix, round_rect_poly, stroke_arc, with_alpha,
};
use super::tokens::*;

// ---------------------------------------------------------------------------
// Shell

/// Outer housing radius and inner glass radius from the reference bar.
pub fn bar_glass_geom(outer: Rect) -> (Rect, f32, f32) {
    let s = outer.height() / BAR_SCREEN_H;
    let glass = Rect::from_min_max(
        Pos2::new(
            outer.left() + BAR_GLASS_INSET_LEFT * s,
            outer.top() + BAR_GLASS_INSET_TOP * s,
        ),
        Pos2::new(
            outer.right() - BAR_GLASS_INSET_RIGHT * s,
            outer.bottom() - BAR_GLASS_INSET_BOTTOM * s,
        ),
    );
    (glass, 74.0 * s, 45.0 * s)
}

fn corner_radius_u8(r: f32) -> CornerRadius {
    CornerRadius::same((r.round() as u8).max(1))
}

/// Paint the glass housing: bezel, glass, gloss wash, inner border, rim arcs
/// and the recess line around the module.
pub fn paint_shell(
    painter: &Painter,
    outer: Rect,
    outer_radius: f32,
    glass: Rect,
    glass_radius: f32,
) {
    if outer.width() <= 2.0
        || outer.height() <= 2.0
        || glass.width() <= 2.0
        || glass.height() <= 2.0
    {
        return;
    }
    let k = (glass.height() / 271.0).max(0.06);
    let outer_poly = round_rect_poly(outer, corner_radius_u8(outer_radius), 8);
    let glass_poly = round_rect_poly(glass, corner_radius_u8(glass_radius), 8);

    // Outer bezel (jet black, diagonal light).
    fill_gradient_poly(
        painter,
        &outer_poly,
        outer.left_top(),
        outer.right_bottom(),
        &[
            (0.0, Color32::from_rgb(0x06, 0x07, 0x08)),
            (0.5, GLASS_BEZEL),
            (1.0, Color32::from_rgb(0x02, 0x03, 0x04)),
        ],
        8,
    );

    // Inner glass.
    fill_gradient_poly(
        painter,
        &glass_poly,
        glass.left_top(),
        glass.right_bottom(),
        &[
            (0.0, Color32::from_rgb(0x10, 0x12, 0x14)),
            (0.45, GLASS_DARK),
            (1.0, Color32::from_rgb(0x08, 0x09, 0x0b)),
        ],
        8,
    );

    // Thin inner border only on the non-glossy side (left/top/bottom):
    // stroke the glass then overdraw the lit right side with gloss.
    painter.rect_stroke(
        glass,
        corner_radius_u8(glass_radius),
        Stroke::new(1.1_f32, with_alpha(GLASS_INNER_BORDER, 0.9)),
        StrokeKind::Inside,
    );

    // Soft diagonal gloss wash: lit region right of x = x0 + 0.604 * (y - y0).
    // Boundary anchored at 62% of the glass width, 8% from the top.
    let x0 = glass.left() + glass.width() * 0.62;
    let y0 = glass.top() + glass.height() * 0.08;
    let slope = 0.604;
    let soft = (glass.height() * 0.42).max(22.0);
    let plateau = 0.11;
    let bands = 12usize;
    for b in 0..bands {
        // Band b covers signed distance +soft*(1 - (b+1)/bands) .. +soft*(1 - b/bands)
        let d_far = soft * (1.0 - b as f32 / bands as f32);
        let d_near = soft * (1.0 - (b + 1) as f32 / bands as f32);
        let ts = (d_far + d_near) * 0.5; // 0 (edge) .. soft (plateau)
        let t = ts / soft; // 0 at edge .. 1 at plateau
        let s = t * t * (3.0 - 2.0 * t);
        let alpha = plateau * s / bands as f32 * 1.0;
        // Region between the two parallel lines x - slope*y >= C.
        // Line for offset d: x >= x0 + d + slope*(y - y0) => x - slope*y >= x0 + d - slope*y0.
        let near_c = x0 + d_near - slope * y0;
        let far_c = x0 + d_far - slope * y0;
        let band = clip_halfplane(&glass_poly, 1.0, -slope, -near_c);
        let band = clip_halfplane(&band, -1.0, slope, far_c);
        if band.len() >= 3 {
            // Slightly dimmer toward the top and right edge (kit modulation).
            let dim = if ts < soft * 0.5 { 0.78 } else { 1.0 };
            painter.add(Shape::mesh(super::paint::gradient_mesh(
                &band,
                Pos2::new(glass.left(), glass.top()),
                Pos2::new(glass.right(), glass.bottom()),
                &[
                    (0.0, with_alpha(Color32::WHITE, alpha * dim)),
                    (1.0, with_alpha(Color32::WHITE, alpha * dim * 0.82)),
                ],
                3,
            )));
        }
    }

    // Faint darkening at the very top and right edge.
    let top_dark = clip_halfplane(
        &clip_halfplane(&glass_poly, 0.0, 1.0, -glass.top()),
        0.0,
        -1.0,
        glass.top() + glass.height() * 0.14,
    );
    if top_dark.len() >= 3 {
        painter.add(Shape::mesh(super::paint::gradient_mesh(
            &top_dark,
            Pos2::new(0.0, glass.top()),
            Pos2::new(0.0, glass.top() + glass.height() * 0.14),
            &[
                (0.0, with_alpha(Color32::BLACK, 0.16)),
                (1.0, with_alpha(Color32::BLACK, 0.0)),
            ],
            4,
        )));
    }

    // Clean light reflection: a single soft rim highlight on the glass's lit
    // right corners only. No bright arcs on the outer housing, no stacked
    // white outlines — the soft gloss wash above carries the reflection.
    let gr = glass_radius
        .min(glass.width() * 0.5)
        .min(glass.height() * 0.5);
    let rim_w = (1.0 * k).clamp(0.7, 1.4);
    if gr > 1.0 {
        let c_tr = Pos2::new(glass.right() - gr, glass.top() + gr);
        let c_br = Pos2::new(glass.right() - gr, glass.bottom() - gr);
        stroke_arc(
            painter,
            c_tr,
            gr - 0.6,
            -86.0,
            -4.0,
            rim_w,
            with_alpha(GLASS_RIM_ARC, 0.42),
            false,
        );
        stroke_arc(
            painter,
            c_br,
            gr - 0.6,
            4.0,
            86.0,
            rim_w,
            with_alpha(GLASS_RIM_ARC, 0.20),
            false,
        );
    }

    // Quiet recess hairline around the housing.
    painter.rect_stroke(
        outer.expand(0.5),
        corner_radius_u8(outer_radius + 0.5),
        Stroke::new(
            (1.0 * k).clamp(0.8, 1.2),
            with_alpha(GLASS_RECESS_LINE, 0.34),
        ),
        StrokeKind::Outside,
    );
}

// ---------------------------------------------------------------------------
// Bar screen content

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarWave {
    Idle,
    Recording { level: f32 },
    Processing,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScreenLamp {
    Off,
    On(f32),
    Busy(f32),
    Done,
}

/// Waveform amplitudes for the 48 reference bars (multiplier around 1.0).
pub fn bar_wave_amplitudes(wave: BarWave, time: f32) -> [f32; BAR_WAVE_COUNT] {
    let mut out = [1.0_f32; BAR_WAVE_COUNT];
    let time = if time.is_finite() { time } else { 0.0 };
    match wave {
        BarWave::Idle | BarWave::Done => {
            out.fill(1.0);
        }
        BarWave::Recording { level } => {
            let level = if level.is_finite() {
                level.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let level = (level * 2.2).clamp(0.0, 1.0);
            let count = BAR_WAVE_COUNT as f32;
            for (i, slot) in out.iter_mut().enumerate() {
                let fi = i as f32;
                let env = (std::f32::consts::PI * (fi + 0.5) / count).sin().powf(0.6);
                // Deterministic twin-sine shimmer: each bar breathes with the
                // mic level, taller toward the centre.
                let live =
                    0.5 + 0.5 * (fi * 0.55 + time * 9.2).sin() * (fi * 0.21 - time * 3.7).cos();
                let gain = 0.34 + 0.66 * level;
                *slot =
                    (0.24 + 0.90 * live * env * 1.25) * (0.55 + 0.45 * gain) * (0.55 + 0.55 * gain);
                *slot = slot.clamp(0.16, 1.12);
            }
        }
        BarWave::Processing => {
            let count = BAR_WAVE_COUNT as f32;
            for (i, slot) in out.iter_mut().enumerate() {
                let fi = i as f32;
                let env = (std::f32::consts::PI * (fi + 0.5) / count).sin().powf(0.7);
                let wave_a = 0.5 + 0.5 * (fi * 0.42 - time * 4.6).sin();
                let wave_b = 0.5 + 0.5 * (fi * 0.17 + time * 2.3).cos();
                *slot = (0.22 + 0.42 * wave_a * wave_b) * (0.55 + 0.45 * env);
                *slot = slot.clamp(0.16, 0.85);
            }
        }
    }
    out
}

/// Content painted inside the bar's OLED glass.
pub struct BarContent<'a> {
    pub readout: &'a str,
    pub lamp: ScreenLamp,
    pub wave: BarWave,
    pub time: f32,
    pub strip: bool,
    pub show_line: bool,
}

/// Paint the reference bar display content inside `glass`.
pub fn paint_bar_content(painter: &Painter, glass: Rect, content: &BarContent) {
    if glass.width() <= 8.0 || glass.height() <= 8.0 {
        return;
    }
    // Scale with the glass (no floor that would overflow the OLED on short,
    // wordmark-free HUD bars: 72 px body -> k ~ 0.171).
    let k = (glass.height() / 271.0).max(0.06);
    let cy = glass.top() + 136.4 * k;
    let left = glass.left();

    // --- Record dot + radial glow -------------------------------------
    let dot = Pos2::new(left + 55.0 * k, cy + 0.2 * k);
    let (lit, intensity, color) = match content.lamp {
        ScreenLamp::Off => (false, 0.0_f32, REC_DOT),
        ScreenLamp::On(i) => (true, i.clamp(0.0, 1.0), REC_DOT),
        ScreenLamp::Busy(i) => (true, i.clamp(0.0, 1.0) * 0.9, INK_READOUT),
        ScreenLamp::Done => (true, 1.0, REC_DOT),
    };
    let core_r = 16.8 * k;
    if lit {
        let glow_r = 52.0 * k;
        // Glow modulated by the lamp intensity (pulsing with the record state).
        let glow = [
            (0.0, with_alpha(REC_GLOW, 0.42 * intensity)),
            (0.2, with_alpha(REC_GLOW, 0.30 * intensity)),
            (
                0.45,
                with_alpha(Color32::from_rgb(0xf5, 0x42, 0x2e), 0.14 * intensity),
            ),
            (
                0.75,
                with_alpha(Color32::from_rgb(0xe0, 0x3a, 0x28), 0.04 * intensity),
            ),
            (1.0, with_alpha(Color32::from_rgb(0xe0, 0x3a, 0x28), 0.0)),
        ];
        fill_radial(painter, dot, glow_r, &glow, Vec2::ZERO);
        let core = if color == REC_DOT {
            vec![
                (
                    0.0,
                    mix(
                        Color32::from_rgb(0xff, 0x5a, 0x43),
                        Color32::WHITE,
                        (1.0 - intensity) * 0.0,
                    ),
                ),
                (0.65, REC_DOT),
                (1.0, Color32::from_rgb(0xf4, 0x3a, 0x2b)),
            ]
        } else {
            vec![
                (0.0, Color32::WHITE),
                (0.65, INK_READOUT),
                (1.0, Color32::from_rgb(0xc8, 0xcc, 0xd0)),
            ]
        };
        // Glowing core: intensity also modulates the alpha for pulsing.
        let glow_core = core
            .iter()
            .map(|(o, c)| {
                (
                    *o,
                    with_alpha(*c, (0.45 + 0.55 * intensity).clamp(0.0, 1.0)),
                )
            })
            .collect::<Vec<_>>();
        painter.add(Shape::mesh(super::paint::radial_mesh_full(
            dot,
            core_r,
            core_r * 1.4,
            &glow_core,
            Vec2::new(-core_r * 0.16, -core_r * 0.24),
            24,
            5,
        )));
    } else {
        // Off lens: matte graphite disc with a faint rim.
        painter.circle_filled(dot, core_r, Color32::from_rgb(0x2c, 0x2f, 0x33));
        painter.add(Shape::circle_stroke(
            dot,
            core_r,
            Stroke::new(
                (1.2 * k).max(0.6),
                with_alpha(Color32::from_rgb(0x4a, 0x4e, 0x53), 0.55),
            ),
        ));
    }

    // --- Monospace readout (Space Mono, dotted zero) --------------------
    let readout_x = left + 94.0 * k;
    let max_readout_w = 148.0 * k;
    let font_size = 38.0 * k;
    let font = FontId::new(font_size, FontFamily::Monospace);
    let galley = painter.layout_no_wrap(content.readout.to_owned(), font.clone(), INK_READOUT);
    if galley.size().x <= max_readout_w {
        painter.galley(
            Pos2::new(readout_x, cy - galley.size().y * 0.5),
            galley,
            INK_READOUT,
        );
    } else {
        let scaled = (font_size * max_readout_w / galley.size().x).max(6.0);
        let galley = painter.layout_no_wrap(
            content.readout.to_owned(),
            FontId::new(scaled, FontFamily::Monospace),
            INK_READOUT,
        );
        painter.galley(
            Pos2::new(readout_x, cy - galley.size().y * 0.5),
            galley,
            INK_READOUT,
        );
    }

    // --- Center line ---------------------------------------------------
    // Without the retired colour strip the line and waveform use the full
    // glass width, leaving a calm right margin.
    let line_x0 = left + 253.0 * k;
    let line_x1 = if content.strip {
        left + 1515.0 * k
    } else {
        glass.right() - 38.0 * k
    };
    if content.show_line && line_x1 > line_x0 {
        let under = Rect::from_min_max(
            Pos2::new(line_x0, cy - 1.5 * k),
            Pos2::new(line_x1, cy + 1.5 * k),
        );
        painter.rect_filled(
            under,
            CornerRadius::same((1.5 * k).clamp(1.0, 6.0) as u8),
            with_alpha(Color32::WHITE, 0.055),
        );
        let core = Rect::from_min_max(
            Pos2::new(line_x0, cy - 1.3 * k),
            Pos2::new(line_x1, cy + 1.3 * k),
        );
        let rr = (1.3 * k).clamp(0.8, 5.0) as u8;
        painter.rect_filled(
            core,
            CornerRadius::same(rr),
            with_alpha(INK_CENTER_LINE, 0.27),
        );
    }

    // --- Waveform: 48 rounded bars + soft glow -------------------------
    let amps = bar_wave_amplitudes(content.wave, content.time);
    let first_cx = left + 297.5 * k;
    let pitch = 24.65 * k;
    let bar_w = BAR_WAVE_W * k;
    // With the strip removed the 48 bars breathe across the full glass width
    // (up to 28 k pitch); on narrow displays they still compress to fit.
    let right_reserve = if content.strip {
        BAR_STRIP_W * k + 26.0 * k
    } else {
        38.0 * k + 8.0 * k
    };
    let avail = (glass.right() - right_reserve) - first_cx;
    let pitch_fit = if BAR_WAVE_COUNT > 1 {
        (avail - bar_w) / (BAR_WAVE_COUNT - 1) as f32
    } else {
        pitch
    };
    let pitch = if content.strip {
        pitch.min(pitch_fit)
    } else {
        pitch_fit.min(28.0 * k)
    }
    .max(bar_w * 1.05);
    let pulse = match content.wave {
        BarWave::Idle | BarWave::Done => 1.0,
        BarWave::Recording { .. } => 0.82 + 0.18 * (content.time * 5.2).sin().abs(),
        BarWave::Processing => 0.78 + 0.22 * (content.time * 3.4).sin().abs(),
    };
    let rr = ((bar_w * 0.5).max(1.0)).round() as u8;
    for (i, base) in BAR_WAVE_HEIGHTS.iter().enumerate() {
        let h = (base * k * amps[i] * pulse).max(bar_w * 0.9);
        let cx = first_cx + i as f32 * pitch;
        let top = cy - h * 0.5;
        let bottom = cy + h * 0.5;
        // Soft glow stack (<= 3% each).
        for (grow, alpha) in [(14.0 * k, 0.010), (9.0 * k, 0.018), (5.0 * k, 0.030)] {
            let gr = Rect::from_min_max(
                Pos2::new(cx - bar_w * 0.5 - grow, top - grow),
                Pos2::new(cx + bar_w * 0.5 + grow, bottom + grow),
            );
            painter.rect_filled(
                gr,
                CornerRadius::same((((bar_w + grow * 2.0) * 0.5).round() as u8).max(1)),
                with_alpha(Color32::WHITE, alpha),
            );
        }
        let bar = Rect::from_min_max(
            Pos2::new(cx - bar_w * 0.5, top),
            Pos2::new(cx + bar_w * 0.5, bottom),
        );
        painter.rect_filled(bar, CornerRadius::same(rr), INK_WAVEFORM);
    }

    // --- Mini color strip ----------------------------------------------
    if content.strip {
        paint_color_strip(painter, glass, k);
    }
}

/// Jewel-like five-band color strip at the right end of the glass.
pub fn paint_color_strip(painter: &Painter, glass: Rect, k: f32) {
    let strip = Rect::from_min_max(
        Pos2::new(glass.left() + 1560.0 * k, glass.top() + 1.3 * k),
        Pos2::new(glass.left() + 1616.4 * k, glass.top() + 271.0 * k),
    );
    if strip.width() < 2.0 || strip.height() < 4.0 {
        return;
    }
    let radii = CornerRadius {
        nw: (3.0 * k).max(1.0).round() as u8,
        sw: (3.0 * k).max(1.0).round() as u8,
        ne: (32.0 * k).max(2.0).round() as u8,
        se: (32.0 * k).max(2.0).round() as u8,
    };
    let poly = round_rect_poly(strip, radii, 6);
    let y = |units: f32| strip.top() + units * k;

    // Bands, clipped to the strip silhouette by half-planes.
    let bands: [(f32, f32, Color32); 7] = [
        (0.0, 42.0, Color32::from_rgb(0xe6, 0xd0, 0x1a)),
        (42.0, 55.5, STRIP_GOLD),
        (55.5, 64.5, STRIP_AMBER),
        (64.5, 167.5, Color32::from_rgb(0xd4, 0x33, 0x30)),
        (167.5, 218.0, STRIP_TEAL),
        (218.0, 256.0, STRIP_NAVY),
        (256.0, 280.0, Color32::from_rgb(0x25, 0x2a, 0x44)),
    ];
    for (top_u, bot_u, color) in bands {
        let part = clip_halfplane(&poly, 0.0, 1.0, -y(top_u));
        let part = clip_halfplane(&part, 0.0, -1.0, y(bot_u));
        if part.len() >= 3 {
            painter.add(Shape::convex_polygon(part, color, Stroke::NONE));
        }
    }

    // Yellow top highlight (0..7).
    let part = clip_halfplane(&clip_halfplane(&poly, 0.0, 1.0, -y(0.0)), 0.0, -1.0, y(7.0));
    if part.len() >= 3 {
        painter.add(Shape::convex_polygon(
            part,
            with_alpha(Color32::from_rgb(0xf3, 0xde, 0x34), 0.55),
            Stroke::NONE,
        ));
    }
    // Bright gold divider line.
    let part = clip_halfplane(
        &clip_halfplane(&poly, 0.0, 1.0, -y(42.5)),
        0.0,
        -1.0,
        y(44.7),
    );
    if part.len() >= 3 {
        painter.add(Shape::convex_polygon(
            part,
            with_alpha(Color32::from_rgb(0xf4, 0xc9, 0x5d), 0.80),
            Stroke::NONE,
        ));
    }
    // Dark divider under amber.
    let part = clip_halfplane(
        &clip_halfplane(&poly, 0.0, 1.0, -y(55.2)),
        0.0,
        -1.0,
        y(57.0),
    );
    if part.len() >= 3 {
        painter.add(Shape::convex_polygon(
            part,
            with_alpha(Color32::from_rgb(0xb5, 0x47, 0x3a), 0.85),
            Stroke::NONE,
        ));
    }

    // Magenta wash over the upper red band (52.5..92.5), clipped to the strip.
    let wash = clip_halfplane(
        &clip_halfplane(&poly, 0.0, 1.0, -y(53.0)),
        0.0,
        -1.0,
        y(93.0),
    );
    if wash.len() >= 3 {
        if let Some(b_left) = wash.iter().map(|p| p.x).reduce(f32::min) {
            // Warm gradient across the upper red band.
            let x0 = b_left;
            painter.add(Shape::mesh(super::paint::gradient_mesh(
                &wash,
                Pos2::new(x0, 0.0),
                Pos2::new(x0 + strip.width(), 0.0),
                &[
                    (0.0, with_alpha(STRIP_RED_WASH, 0.46)),
                    (1.0, with_alpha(STRIP_RED_WASH, 0.30)),
                ],
                4,
            )));
        }
        // Radial magenta bloom on the left of the wash.
        if let Some(b_left) = wash.iter().map(|p| p.x).reduce(f32::min) {
            let center = Pos2::new(b_left + 18.0 * k, y(71.5));
            fill_radial(
                painter,
                center,
                34.0 * k,
                &[
                    (0.0, with_alpha(STRIP_MAGENTA, 0.42)),
                    (0.55, with_alpha(STRIP_MAGENTA, 0.22)),
                    (1.0, with_alpha(STRIP_MAGENTA, 0.0)),
                ],
                Vec2::ZERO,
            );
        }
    }

    // Dark ragged ridges across the red band (jagged hairline strokes).
    let ridge_y = y(150.0);
    let mut pts = Vec::new();
    let steps = 9;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let jitter = ((i as f32 * 2.3).sin() * 1.6 + (i as f32 * 5.1).cos() * 0.9) * k;
        pts.push(Pos2::new(
            strip.left() + strip.width() * t,
            ridge_y + jitter,
        ));
    }
    painter.add(Shape::line(
        pts,
        Stroke::new((1.6 * k).max(0.7), with_alpha(STRIP_RIDGE_INK, 0.55)),
    ));
    let ridge2_y = y(203.0);
    let mut pts = Vec::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let jitter = ((i as f32 * 1.9 + 1.0).sin() * 1.3) * k;
        pts.push(Pos2::new(
            strip.left() + strip.width() * t,
            ridge2_y + jitter,
        ));
    }
    painter.add(Shape::line(
        pts,
        Stroke::new(
            (1.5 * k).max(0.7),
            with_alpha(Color32::from_rgb(0x1d, 0x30, 0x3f), 0.50),
        ),
    ));

    // Teal speckles on the teal/navy boundary.
    for (dx, dy, r) in [
        (14.0, 190.0, 0.9),
        (26.0, 196.0, 0.7),
        (38.0, 188.0, 0.8),
        (20.0, 204.0, 0.6),
        (43.0, 200.0, 0.7),
    ] {
        painter.circle_filled(
            Pos2::new(strip.left() + dx * k, y(dy)),
            (r * k).max(0.5),
            with_alpha(Color32::from_rgb(0x3c, 0x8b, 0x8b), 0.55),
        );
    }

    // Soft gloss over the strip right side + inner edge definition.
    let shade = clip_halfplane(&poly, 1.0, 0.0, -(strip.right() - 6.0 * k));
    if shade.len() >= 3 {
        painter.add(Shape::convex_polygon(
            shade,
            with_alpha(Color32::BLACK, 0.10),
            Stroke::NONE,
        ));
    }
    painter.rect_stroke(
        strip,
        radii,
        Stroke::new(1.0_f32, with_alpha(Color32::BLACK, 0.55)),
        StrokeKind::Inside,
    );
    // Slight top-left highlight.
    stroke_arc(
        painter,
        Pos2::new(strip.left() + 3.0 * k, strip.top() + 3.0 * k),
        2.0 * k,
        180.0,
        270.0,
        (1.0 * k).max(0.6),
        with_alpha(Color32::WHITE, 0.20),
        false,
    );
}

// ---------------------------------------------------------------------------
// Generic (non-bar) OLED module: uniform bezel around a glass readout

/// Paint a compact OLED module with a uniform bezel; returns the glass rect.
pub fn paint_module(
    painter: &Painter,
    outer: Rect,
    outer_radius: f32,
    bezel: f32,
    glass_radius: f32,
) -> Rect {
    let glass = outer.shrink(bezel.max(2.0));
    paint_shell(painter, outer, outer_radius, glass, glass_radius);
    glass
}

/// Paint a single-line monospace readout on glass with a leading lamp dot.
/// Returns the width used by the dot + text block.
pub fn paint_glass_readout(
    painter: &Painter,
    glass: Rect,
    lamp: Option<(Color32, bool, f32)>,
    text: &str,
    font_size: f32,
    align_left_x: f32,
) -> f32 {
    let cy = glass.center().y;
    let mut x = align_left_x;
    if let Some((color, lit, intensity)) = lamp {
        let r = (font_size * 0.24).max(2.4);
        super::lamp::paint(
            painter,
            Pos2::new(x + r + 2.0, cy),
            r,
            color,
            lit,
            intensity,
        );
        x += r * 2.0 + font_size * 0.5;
    }
    let font = FontId::new(font_size, FontFamily::Monospace);
    let galley = painter.layout_no_wrap(text.to_owned(), font, INK_READOUT);
    let w = galley.size().x;
    painter.galley(
        Pos2::new(x, cy - galley.size().y * 0.5),
        galley,
        INK_READOUT,
    );
    x - align_left_x + w
}

/// Small embedded glass plate for app chrome (route plate, mini status
/// readouts): r 45-style glass inside a thin dark bezel, no waveform.
pub fn paint_mini_glass(painter: &Painter, outer: Rect) -> Rect {
    let radius = (outer.height() * 0.28).clamp(8.0, 45.0);
    let bezel = (outer.height() * 0.085).clamp(3.0, 7.0);
    let glass = outer.shrink(bezel);
    paint_shell(
        painter,
        outer,
        radius,
        glass,
        (radius - bezel * 0.6).max(4.0),
    );
    glass
}

/// Paint the reference 48-bar waveform (with glow and optional centre line)
/// filling a glass area: used by embedded OLED meters (level meters, meeting
/// rows) outside the hero bar.
pub fn paint_wave_bars(painter: &Painter, area: Rect, wave: BarWave, time: f32, center_line: bool) {
    if area.width() < 10.0 || area.height() < 6.0 {
        return;
    }
    let amps = bar_wave_amplitudes(wave, time);
    let count = amps.len();
    let pitch = area.width() / count as f32;
    let bar_w = (pitch * 0.46).max(1.4);
    let cy = area.center().y;
    let max_h = area.height() * 0.88;
    let rr = ((bar_w * 0.5).round() as u8).max(1);
    if center_line {
        let line = Rect::from_min_max(
            Pos2::new(area.left(), cy - 0.8),
            Pos2::new(area.right(), cy + 0.8),
        );
        painter.rect_filled(
            line,
            CornerRadius::same(1),
            with_alpha(INK_CENTER_LINE, 0.24),
        );
    }
    for (i, amp) in amps.iter().enumerate() {
        let base = BAR_WAVE_HEIGHTS[i] / 224.0;
        let h = (max_h * base * amp).max(bar_w);
        let cx = area.left() + (i as f32 + 0.5) * pitch;
        let top = cy - h * 0.5;
        let bottom = cy + h * 0.5;
        let grow = bar_w * 0.55;
        let glow = Rect::from_min_max(
            Pos2::new(cx - bar_w * 0.5 - grow, top - grow),
            Pos2::new(cx + bar_w * 0.5 + grow, bottom + grow),
        );
        painter.rect_filled(
            glow,
            CornerRadius::same((((bar_w + grow * 2.0) * 0.5).round() as u8).max(1)),
            with_alpha(Color32::WHITE, 0.035),
        );
        let bar = Rect::from_min_max(
            Pos2::new(cx - bar_w * 0.5, top),
            Pos2::new(cx + bar_w * 0.5, bottom),
        );
        painter.rect_filled(bar, CornerRadius::same(rr), INK_WAVEFORM);
    }
}

/// Small helper so callers can tint text inside a glass module.
pub fn glass_ink(alpha: f32) -> Color32 {
    with_alpha(INK_READOUT, alpha)
}
