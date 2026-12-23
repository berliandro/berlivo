//! Rotary hardware controls (kit assets `knob-silver.svg` / `knob-trim-dark.svg`).
//!
//! - **Large knob**: matte bead-blasted aluminum (never glossy chrome), thin
//!   dark hairline rim, one raised ridge bar across the diameter shaded with a
//!   soft matte trough (`#95979a`) and a +10 lum far flank (never white), plus
//!   the radial dial scale: 9 numerals 1..40 over 318 degrees, major + minor
//!   ticks in `#5d6064`.
//! - **Trim knob**: small matte dark cap: outer satin rim crescents, dark
//!   bevel ring, 60-tooth low-contrast knurl band with a lit sector, mid ring,
//!   chrome hairline crescent, matte cap disc, 18-dot ring and spiral arc.

use eframe::egui::{
    Color32, Context, CornerRadius, CursorIcon, Key, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, Ui, Vec2,
};

use super::paint::{
    clip_convex, fill_gradient_poly, fill_radial, grain_mesh, mix, polar, round_rect_poly,
    stroke_arc, stroke_round_rect, with_alpha,
};
use super::tokens::*;
use super::typography;

fn rot(v: Vec2, deg: f32) -> Vec2 {
    let r = deg.to_radians();
    Vec2::new(v.x * r.cos() - v.y * r.sin(), v.x * r.sin() + v.y * r.cos())
}

fn circle_poly(center: Pos2, radius: f32, segs: usize) -> Vec<Pos2> {
    (0..segs)
        .map(|i| polar(center, radius, 360.0 * i as f32 / segs as f32))
        .collect()
}

// ---------------------------------------------------------------------------
// Large matte-aluminum knob

/// Dial angle (degrees, 0 = right, clockwise) for a dial value 1..=40.
pub fn dial_angle(value: f32) -> f32 {
    -86.0 + ((value - 1.0) / 39.0).clamp(-0.25, 1.25) * 318.0
}

/// Paint the radial dial scale around `center` for a knob of `radius`.
pub fn paint_dial(painter: &Painter, center: Pos2, radius: f32) {
    let tick_inner = radius * 1.095;
    let major_len = radius * 0.127;
    let minor_len = radius * 0.076;
    let tick_w = (radius * 0.0165).clamp(1.0, 2.6);
    let tick_ink = with_alpha(Color32::from_rgb(0x5d, 0x60, 0x64), 0.78);
    let labels = [1.0_f32, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0];
    let font_size = (radius * 0.23).clamp(8.0, 40.0);
    for v in 1..=40 {
        let value = v as f32;
        let angle = dial_angle(value);
        let is_major = labels.iter().any(|l| (*l - value).abs() < 0.01);
        let len = if is_major { major_len } else { minor_len };
        let a = polar(center, tick_inner, angle);
        let b = polar(center, tick_inner + len, angle);
        super::paint::line(painter, a, b, tick_w, tick_ink);
        let r = tick_w * 0.5;
        painter.circle_filled(a, r, tick_ink);
        painter.circle_filled(b, r, tick_ink);
    }
    let numeral_r = radius * 1.345;
    for l in labels {
        let angle = dial_angle(l);
        let pos = polar(center, numeral_r, angle);
        let text = format!("{}", l as i32);
        let galley = painter.layout_no_wrap(text, typography::label(font_size), LABEL_INK);
        painter.galley(pos - galley.size() * 0.5, galley, LABEL_INK);
    }
}

/// Paint the large matte-aluminum knob at `center`/`radius`.
///
/// `value` in 0..=1 rotates the raised ridge (and pointer feel); pass 0.5 for
/// the reference pose. `show_dial` draws the radial 1..40 scale around it.
pub fn paint_large(
    ctx: &Context,
    painter: &Painter,
    center: Pos2,
    radius: f32,
    value: f32,
    show_dial: bool,
) {
    if radius <= 4.0 {
        return;
    }
    let k = radius / 157.0;
    if show_dial {
        paint_dial(painter, center, radius);
    }

    // Soft contact shadow toward the lower-left.
    let shadow_c = center + Vec2::new(-radius * 0.03, radius * 0.12);
    fill_radial(
        painter,
        shadow_c,
        radius * 1.12,
        &[
            (0.0, with_alpha(Color32::from_rgb(0x1c, 0x1e, 0x21), 0.22)),
            (0.72, with_alpha(Color32::from_rgb(0x1c, 0x1e, 0x21), 0.20)),
            (0.88, with_alpha(Color32::from_rgb(0x1c, 0x1e, 0x21), 0.08)),
            (1.0, with_alpha(Color32::from_rgb(0x1c, 0x1e, 0x21), 0.0)),
        ],
        Vec2::ZERO,
    );

    let disc = circle_poly(center, radius, 64);
    // Matte bead-blasted face plane (matches the aluminum panel).
    fill_gradient_poly(
        painter,
        &disc,
        Pos2::new(center.x - radius * 0.8, center.y + radius * 0.8),
        Pos2::new(center.x + radius * 0.8, center.y - radius * 0.8),
        &[
            (0.0, Color32::from_rgb(0xb0, 0xb2, 0xb5)),
            (0.35, Color32::from_rgb(0xbb, 0xbd, 0xc0)),
            (0.65, Color32::from_rgb(0xc6, 0xc8, 0xcb)),
            (1.0, Color32::from_rgb(0xd6, 0xd8, 0xda)),
        ],
        16,
    );
    painter.add(Shape::mesh(grain_mesh(ctx, &disc)));

    // Thin dark hairline rim + inner light ring.
    painter.add(Shape::circle_stroke(
        center,
        radius - 0.9 * k,
        Stroke::new((1.8 * k).max(1.0), Color32::from_rgb(0x45, 0x48, 0x4c)),
    ));
    painter.add(Shape::circle_stroke(
        center,
        radius - 2.6 * k,
        Stroke::new(
            (1.0 * k).max(0.6),
            with_alpha(Color32::from_rgb(0xf2, 0xf3, 0xf4), 0.35),
        ),
    ));

    // Raised ridge bar across the diameter (clipped to the knob circle).
    // The ridge aligns with the radial dial scale (value 0 -> dial 1 at -86
    // degrees, value 1 -> dial 40 at +232 degrees).
    let ridge_angle = dial_angle(1.0 + value.clamp(0.0, 1.0) * 39.0);
    let dir = Vec2::new(
        ridge_angle.to_radians().cos(),
        ridge_angle.to_radians().sin(),
    );
    let normal = Vec2::new(-dir.y, dir.x); // screen-down side of the bar
    let half_len = radius * 1.06;
    let half_w = radius * 0.165; // 48 px on r 157 => 0.153, slightly fuller bar
    let corners = [
        center + dir * half_len - normal * half_w,
        center + dir * half_len + normal * half_w,
        center - dir * half_len + normal * half_w,
        center - dir * half_len - normal * half_w,
    ];
    let ridge_poly = clip_convex(&corners, &disc);
    if ridge_poly.len() >= 3 {
        // Soft trough shadow on the upper flank of the ridge.
        let shade_corners = [
            center + dir * half_len - normal * half_w * 2.2,
            center + dir * half_len - normal * half_w * 0.7,
            center - dir * half_len - normal * half_w * 0.7,
            center - dir * half_len - normal * half_w * 2.2,
        ];
        let trough = clip_convex(&shade_corners, &disc);
        if trough.len() >= 3 {
            fill_gradient_poly(
                painter,
                &trough,
                center - normal * half_w * 2.2,
                center - normal * half_w * 0.7,
                &[
                    (0.0, with_alpha(Color32::from_rgb(0x7c, 0x7e, 0x81), 0.0)),
                    (1.0, with_alpha(Color32::from_rgb(0x7c, 0x7e, 0x81), 0.34)),
                ],
                5,
            );
        }
        // Ridge gradient: trough -> matte face -> soft far-flank highlight.
        fill_gradient_poly(
            painter,
            &ridge_poly,
            center - normal * half_w,
            center + normal * half_w,
            &[
                (0.00, Color32::from_rgb(0xb4, 0xb6, 0xb9)),
                (0.12, Color32::from_rgb(0xac, 0xae, 0xb1)),
                (0.34, Color32::from_rgb(0x97, 0x99, 0x9c)),
                (0.48, Color32::from_rgb(0xa6, 0xa8, 0xab)),
                (0.58, Color32::from_rgb(0xb4, 0xb7, 0xba)),
                (0.78, Color32::from_rgb(0xbb, 0xbe, 0xc0)),
                (0.92, Color32::from_rgb(0xc4, 0xc7, 0xc9)),
                (1.00, Color32::from_rgb(0xbd, 0xc1, 0xc3)),
            ],
            16,
        );
        // Subtle ridge edges (no white outline): thin darker line on the
        // trough side and soft light line on the far flank.
        let mut edge_a = Vec::new();
        let mut edge_b = Vec::new();
        for t in [-1.0_f32, -0.5, 0.0, 0.5, 1.0] {
            let p = center + dir * half_len * t;
            edge_a.push(p - normal * half_w);
            edge_b.push(p + normal * half_w);
        }
        let clip_line = |pts: Vec<Pos2>| -> Vec<Pos2> {
            pts.into_iter()
                .filter(|p| p.distance(center) <= radius - 1.5 * k)
                .collect()
        };
        let ea = clip_line(edge_a);
        if ea.len() >= 2 {
            painter.add(Shape::line(
                ea,
                Stroke::new(
                    (1.2 * k).max(0.6),
                    with_alpha(Color32::from_rgb(0x6a, 0x6d, 0x70), 0.35),
                ),
            ));
        }
        let eb = clip_line(edge_b);
        if eb.len() >= 2 {
            painter.add(Shape::line(
                eb,
                Stroke::new((1.1 * k).max(0.6), with_alpha(Color32::WHITE, 0.22)),
            ));
        }
    }
}

/// Interactive large knob. `diameter` is the knob face diameter; `value` runs
/// 0..=1. Drag vertically (or horizontally) or use arrow keys / Home / End.
pub fn large(ui: &mut Ui, value: &mut f32, diameter: f32, show_dial: bool) -> Response {
    let radius = diameter * 0.5;
    let extent = if show_dial {
        diameter * 1.62
    } else {
        diameter * 1.12
    };
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(extent), sense);
    let center = rect.center();
    let mut v = value.clamp(0.0, 1.0);
    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        if response.dragged() {
            let delta = response.drag_delta();
            // Up / right increases; 220 px full travel.
            let dv = (-delta.y + delta.x * 0.35) / 220.0;
            if dv.abs() > f32::EPSILON {
                let nv = (v + dv).clamp(0.0, 1.0);
                if (nv - v).abs() > f32::EPSILON {
                    v = nv;
                    response.mark_changed();
                }
            }
        }
        if response.has_focus() {
            let (dec, inc, home, end) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::Home),
                    i.key_pressed(Key::End),
                )
            });
            let old = v;
            if dec {
                v = (v - 0.01).max(0.0);
            }
            if inc {
                v = (v + 0.01).min(1.0);
            }
            if home {
                v = 0.0;
            }
            if end {
                v = 1.0;
            }
            if (v - old).abs() > f32::EPSILON {
                response.mark_changed();
            }
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }
    if (v - *value).abs() > f32::EPSILON {
        *value = v;
    }
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx().clone();
        paint_large(&ctx, ui.painter(), center, radius, v, show_dial);
        if enabled && response.hovered() {
            painter_hover_ring(ui.painter(), center, radius);
        }
        if response.has_focus() {
            stroke_round_rect(
                ui.painter(),
                Rect::from_center_size(center, Vec2::splat(radius * 2.0 + 3.0)),
                (radius + 1.5).min(255.0) as u8,
                1.2,
                with_alpha(BRASS_GOLD_SPEC, 0.75),
            );
        }
        if !enabled {
            painter_disabled(ui.painter(), center, radius);
        }
    }
    response.widget_info(|| eframe::egui::WidgetInfo::slider(enabled, v as f64, ""));
    response
}

fn painter_hover_ring(painter: &Painter, center: Pos2, radius: f32) {
    painter.add(Shape::circle_stroke(
        center,
        radius + 2.0,
        Stroke::new(
            1.3_f32,
            with_alpha(Color32::from_rgb(0xf2, 0xf3, 0xf4), 0.38),
        ),
    ));
}

fn painter_disabled(painter: &Painter, center: Pos2, radius: f32) {
    painter.circle_filled(
        center,
        radius + 1.0,
        with_alpha(Color32::from_rgb(0xc9, 0xcb, 0xce), 0.45),
    );
}

// ---------------------------------------------------------------------------
// Small matte dark trim knob

/// Paint the trim knob centered at `center` with outer radius `radius`
/// (kit reference: 59.2). `value` 0..=1 sets the face pointer.
pub fn paint_trim(_ctx: &Context, painter: &Painter, center: Pos2, radius: f32, value: f32) {
    if radius <= 3.0 {
        return;
    }
    let k = radius / 59.2; // scale from reference units (asset coords / 1 = px at radius 59.2)
    let r = |v: f32| v * k;
    let angle_of = |x: f32, y: f32| -> f32 { (y - 150.0).atan2(x - 150.0).to_degrees() };
    let rot_arc = |a: (f32, f32), b: (f32, f32)| -> (f32, f32) {
        let da = angle_of(a.0, a.1);
        let mut db = angle_of(b.0, b.1);
        while db < da {
            db += 360.0;
        }
        (da, db)
    };

    // Dot ring: 18 dots at r 73.8 (engraved surface marks around the knob).
    for i in 0..TRIM_KNOB_DOTS {
        let a = -90.0 + 20.0 * i as f32;
        let p = polar(center, r(73.8), a);
        painter.circle_filled(
            p,
            r(2.0).max(0.9),
            with_alpha(Color32::from_rgb(0x3a, 0x40, 0x46), 0.85),
        );
    }
    // Spiral arc (top -> right) at r 65.4.
    stroke_arc(
        painter,
        center,
        r(65.4),
        -90.0,
        6.0,
        r(3.0).max(1.0),
        with_alpha(Color32::from_rgb(0x2b, 0x30, 0x35), 0.9),
        true,
    );

    // Soft contact shadow.
    painter.add(Shape::mesh(super::paint::radial_mesh_full(
        center + Vec2::new(0.01 * radius, 0.07 * radius),
        radius * 1.12,
        radius * 1.12,
        &[
            (0.0, with_alpha(Color32::from_rgb(0x0e, 0x10, 0x12), 0.0)),
            (0.80, with_alpha(Color32::from_rgb(0x0e, 0x10, 0x12), 0.0)),
            (0.90, with_alpha(Color32::from_rgb(0x0e, 0x10, 0x12), 0.10)),
            (1.0, with_alpha(Color32::from_rgb(0x0e, 0x10, 0x12), 0.0)),
        ],
        Vec2::ZERO,
        36,
        6,
    )));

    // 1. Outer dark body r 59.2 (lit from upper-right).
    fill_radial(
        painter,
        center,
        radius,
        &[
            (0.0, Color32::from_rgb(0x3b, 0x3f, 0x44)),
            (0.55, Color32::from_rgb(0x2e, 0x31, 0x35)),
            (1.0, Color32::from_rgb(0x23, 0x26, 0x29)),
        ],
        Vec2::new(radius * 0.22, -radius * 0.25),
    );

    // 2. Outer satin rim arcs (scale from asset strokes; 59.2 -> asset px 1:1).
    let mut a = rot_arc((96.27, 171.71), (132.09, 94.89));
    stroke_arc(
        painter,
        center,
        r(57.95),
        a.0,
        a.1,
        r(2.8).max(1.0),
        with_alpha(Color32::from_rgb(0xc4, 0xc9, 0xce), 0.68),
        true,
    );
    a = rot_arc((174.66, 97.12), (189.04, 193.36));
    stroke_arc(
        painter,
        center,
        r(58.35),
        a.0,
        a.1,
        r(2.3).max(0.9),
        with_alpha(Color32::from_rgb(0xb6, 0xbb, 0xc1), 0.55),
        true,
    );
    a = rot_arc((95.56, 172.0), (131.85, 94.15));
    stroke_arc(
        painter,
        center,
        r(58.72),
        a.0,
        a.1,
        r(1.4).max(0.8),
        with_alpha(Color32::from_rgb(0xf0, 0xf2, 0xf4), 0.72),
        true,
    );
    a = rot_arc((177.53, 98.22), (190.74, 192.19));
    stroke_arc(
        painter,
        center,
        r(58.65),
        a.0,
        a.1,
        r(1.3).max(0.8),
        with_alpha(Color32::from_rgb(0xcf, 0xd3, 0xd7), 0.58),
        true,
    );
    // Satin boundary hairline.
    painter.add(Shape::circle_stroke(
        center,
        r(58.4),
        Stroke::new(
            r(0.9).max(0.6),
            with_alpha(Color32::from_rgb(0x7a, 0x7f, 0x85), 0.40),
        ),
    ));

    // 3. Dark surround + knurl band (r 35.4..52.4).
    // Outer dark groove ring.
    painter.add(Shape::circle_stroke(
        center,
        r(54.35),
        Stroke::new(r(3.9).max(1.4), Color32::from_rgb(0x3d, 0x41, 0x45)),
    ));
    a = rot_arc((159.45, 203.57), (96.13, 157.57));
    stroke_arc(
        painter,
        center,
        r(54.4),
        a.0,
        a.1,
        r(3.0).max(1.0),
        with_alpha(Color32::from_rgb(0x25, 0x28, 0x2c), 0.55),
        true,
    );
    // Knurl base band.
    painter.add(Shape::circle_stroke(
        center,
        r(43.9),
        Stroke::new(r(17.0).max(4.0), Color32::from_rgb(0x18, 0x1a, 0x1d)),
    ));
    // 60 fine teeth, low contrast, lit sector 290..45 degrees.
    let teeth = 60usize;
    for i in 0..teeth {
        let a_deg = 360.0 * i as f32 / teeth as f32;
        // Lit sector 290..45: intensity peaks around 0..10 degrees (top-right).
        let wrapped = ((a_deg + 67.5) % 360.0) - 67.5; // -67.5 .. 292.5 -> centre at 0
        let lit = if a_deg >= 290.0 || a_deg <= 45.0 {
            let dist = if a_deg >= 290.0 { 360.0 - a_deg } else { a_deg };
            (1.0 - dist / 80.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let _ = wrapped;
        let p0 = polar(center, r(36.4), a_deg);
        let p1 = polar(center, r(51.6), a_deg);
        let ink = if lit > 0.02 {
            with_alpha(
                mix(
                    Color32::from_rgb(0x20, 0x24, 0x28),
                    Color32::from_rgb(0x6c, 0x73, 0x7c),
                    lit,
                ),
                0.55 + 0.35 * lit,
            )
        } else {
            // Dim sector: dark valleys between teeth.
            with_alpha(Color32::from_rgb(0x07, 0x08, 0x0a), 0.55)
        };
        super::paint::line(painter, p0, p1, r(1.7).max(0.8), ink);
    }
    // Shade lower half of knurl band slightly (matte, no chrome).
    let lower = rot_arc((150.0, 200.0), (90.0, 160.0));
    let _ = lower;
    stroke_arc(
        painter,
        center,
        r(43.9),
        165.0,
        330.0,
        r(17.0).max(4.0) * 0.98,
        with_alpha(Color32::from_rgb(0x06, 0x07, 0x09), 0.20),
        false,
    );
    // Inner dark edge of the knurl band.
    painter.add(Shape::circle_stroke(
        center,
        r(35.6),
        Stroke::new(
            r(1.4).max(0.7),
            with_alpha(Color32::from_rgb(0x05, 0x06, 0x07), 0.72),
        ),
    ));

    // 4. Mid ring r 29.4..35.4 (#3a3e42) + dark bevel segments.
    painter.add(Shape::circle_stroke(
        center,
        r(32.4),
        Stroke::new(r(6.0).max(2.0), Color32::from_rgb(0x3a, 0x3e, 0x42)),
    ));
    stroke_arc(
        painter,
        center,
        r(32.6),
        20.0,
        120.0,
        r(2.6).max(1.0),
        with_alpha(Color32::from_rgb(0x15, 0x17, 0x1a), 0.70),
        false,
    );

    // 5. Chrome hairline crescent bottom-left + dark crescent top.
    stroke_arc(
        painter,
        center,
        r(28.0),
        108.0,
        190.0,
        r(3.2).max(1.0),
        with_alpha(Color32::from_rgb(0x0c, 0x0e, 0x10), 0.85),
        true,
    );
    stroke_arc(
        painter,
        center,
        r(27.0),
        106.0,
        188.0,
        r(1.7).max(0.8),
        with_alpha(Color32::from_rgb(0xd4, 0xda, 0xde), 0.72),
        true,
    );
    stroke_arc(
        painter,
        center,
        r(27.6),
        -130.0,
        -60.0,
        r(1.6).max(0.8),
        with_alpha(Color32::from_rgb(0x7f, 0x86, 0x8e), 0.45),
        true,
    );

    // 6. Face disc r 25.2 (#454d54 -> #4f575d) with faint machined swirl.
    fill_radial(
        painter,
        center,
        r(25.2),
        &[
            (0.0, Color32::from_rgb(0x52, 0x5a, 0x61)),
            (0.65, Color32::from_rgb(0x4a, 0x51, 0x58)),
            (1.0, Color32::from_rgb(0x3d, 0x43, 0x49)),
        ],
        Vec2::new(r(6.0), -r(6.0)),
    );
    // Faint machined swirl arcs.
    for (rad, a0, a1, alpha) in [
        (r(19.0), 200.0, 300.0, 0.10),
        (r(13.5), 20.0, 140.0, 0.08),
        (r(8.5), 190.0, 320.0, 0.07),
    ] {
        stroke_arc(
            painter,
            center,
            rad,
            a0,
            a1,
            r(1.3).max(0.6),
            with_alpha(Color32::from_rgb(0x8c, 0x94, 0x9c), alpha),
            false,
        );
    }
    painter.add(Shape::circle_stroke(
        center,
        r(25.2),
        Stroke::new(
            r(1.0).max(0.6),
            with_alpha(Color32::from_rgb(0x1c, 0x1f, 0x22), 0.65),
        ),
    ));

    // 7. Pointer notch on the face: sweeps -135..+135 degrees from the top.
    let pointer = -135.0 + value.clamp(0.0, 1.0) * 270.0;
    let p_angle = -90.0 + pointer;
    let p0 = polar(center, r(9.5), p_angle);
    let p1 = polar(center, r(21.0), p_angle);
    let w = r(2.6).max(1.2);
    let ink = with_alpha(Color32::from_rgb(0xf2, 0xf3, 0xf4), 0.86);
    super::paint::line(painter, p0, p1, w, ink);
    painter.circle_filled(p0, w * 0.5, ink);
    painter.circle_filled(p1, w * 0.5, ink);
}

/// Interactive trim knob. `radius` is the outer cap radius (kit 59.2); the
/// hit area includes the dot ring. Value runs 0..=1; drag or use arrow keys.
pub fn trim(ui: &mut Ui, value: &mut f32, radius: f32) -> Response {
    let extent = radius * 2.62;
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(extent), sense);
    let center = rect.center();
    let mut v = value.clamp(0.0, 1.0);
    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        if response.dragged() {
            let delta = response.drag_delta();
            let dv = (-delta.y + delta.x * 0.35) / 140.0;
            if dv.abs() > f32::EPSILON {
                let nv = (v + dv).clamp(0.0, 1.0);
                if (nv - v).abs() > f32::EPSILON {
                    v = nv;
                    response.mark_changed();
                }
            }
        }
        if response.has_focus() {
            let (dec, inc, home, end) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::Home),
                    i.key_pressed(Key::End),
                )
            });
            let old = v;
            if dec {
                v = (v - 0.01).max(0.0);
            }
            if inc {
                v = (v + 0.01).min(1.0);
            }
            if home {
                v = 0.0;
            }
            if end {
                v = 1.0;
            }
            if (v - old).abs() > f32::EPSILON {
                response.mark_changed();
            }
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }
    if (v - *value).abs() > f32::EPSILON {
        *value = v;
    }
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        paint_trim(&ctx, painter, center, radius, v);
        if enabled && response.hovered() {
            painter.add(Shape::circle_stroke(
                center,
                radius + 2.0,
                Stroke::new(
                    1.2_f32,
                    with_alpha(Color32::from_rgb(0xf6, 0xe8, 0xb6), 0.38),
                ),
            ));
        }
        if response.has_focus() {
            painter.add(Shape::circle_stroke(
                center,
                radius + 2.5,
                Stroke::new(1.4_f32, with_alpha(BRASS_GOLD_SPEC, 0.80)),
            ));
        }
        if !enabled {
            painter_disabled(painter, center, radius);
        }
    }
    response.widget_info(|| eframe::egui::WidgetInfo::slider(enabled, v as f64, ""));
    response
}

/// Unused-import guard: keeps `CornerRadius` / `round_rect_poly` reachable for
/// future housings without warnings.
#[allow(dead_code)]
fn _keep(rect: Rect) -> Vec<Pos2> {
    round_rect_poly(rect, CornerRadius::same(RADIUS_MD), 4)
}
