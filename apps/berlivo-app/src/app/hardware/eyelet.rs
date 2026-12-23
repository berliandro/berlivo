//! Brushed brass eyelet / socket (kit asset `assets/eyelet.svg`, 120x120).
//!
//! Geometry is authored in the asset's 120-unit canvas centred on (60, 60);
//! callers pass the outer bezel radius they want and everything scales from
//! the kit tokens (silver bezel #dfe1ea -> #8f929c, brass body #a2864c ->
//! #dcc488, cream specular, black bore).

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};

use super::paint::{radial_mesh_full, stroke_arc, with_alpha};
use super::tokens::*;

fn arc_angles(center: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let da = (a.y - center.y).atan2(a.x - center.x).to_degrees();
    let db = (b.y - center.y).atan2(b.x - center.x).to_degrees();
    (da, db)
}

/// Paint the eyelet centred at `center` with outer radius `outer_radius`.
pub fn paint(painter: &Painter, center: Pos2, outer_radius: f32) {
    if outer_radius <= 1.0 {
        return;
    }
    let k = outer_radius / 52.0;
    let c = center;
    let u = |x: f32, y: f32| -> Pos2 { c + Vec2::new((x - 60.0) * k, (y - 60.0) * k) };
    let r = |v: f32| v * k;

    // 1. Silver bezel r 52, gradient focus at (0.40, 0.62), r 0.66.
    let silver_stops = [
        (0.0, BRASS_SILVER_HI),
        (0.55, BRASS_SILVER_MID),
        (0.85, Color32::from_rgb(0xa9, 0xab, 0xb7)),
        (1.0, BRASS_SILVER_LO),
    ];
    let silver_offset = Vec2::new(
        (0.40 - 0.5) * 2.0 * outer_radius,
        (0.62 - 0.5) * 2.0 * outer_radius,
    );
    painter.add(Shape::mesh(radial_mesh_full(
        c,
        outer_radius,
        r(0.66 * 104.0),
        &silver_stops,
        silver_offset,
        48,
        9,
    )));

    // Bright bezel hairline ring r 50.8.
    painter.add(Shape::circle_stroke(
        c,
        r(50.8),
        Stroke::new(
            r(1.8),
            with_alpha(Color32::from_rgb(0xf0, 0xf1, 0xf6), 0.55),
        ),
    ));

    // 2. Recess rings.
    painter.circle_filled(c, r(47.0), Color32::from_rgb(0x5d, 0x4f, 0x32));
    painter.circle_filled(c, r(45.8), BRASS_RECESS);

    // 3. Brass body r 44.5, gradient focus (0.44, 0.42), r 0.62.
    let gold_stops = [
        (0.0, BRASS_GOLD_HI),
        (0.40, BRASS_GOLD_MID),
        (0.72, BRASS_GOLD_LO),
        (0.88, Color32::from_rgb(0x9a, 0x7f, 0x44)),
        (0.96, BRASS_GOLD_LIP),
        (1.0, Color32::from_rgb(0xdc, 0xc4, 0x88)),
    ];
    let gold_offset = Vec2::new((0.44 - 0.5) * 2.0 * r(44.5), (0.42 - 0.5) * 2.0 * r(44.5));
    painter.add(Shape::mesh(radial_mesh_full(
        c,
        r(44.5),
        r(0.62 * 89.0),
        &gold_stops,
        gold_offset,
        44,
        8,
    )));

    // 4. Specular arcs (asset coordinates mapped through `u`).
    let arc = |a: (f32, f32),
               b: (f32, f32),
               radius: f32,
               sweep_cw: bool,
               width: f32,
               color: Color32,
               alpha: f32| {
        let (da, mut db) = arc_angles(c, u(a.0, a.1), u(b.0, b.1));
        if sweep_cw {
            while db < da {
                db += 360.0;
            }
        } else {
            while db > da {
                db -= 360.0;
            }
        }
        stroke_arc(
            painter,
            c,
            r(radius),
            da,
            db,
            r(width),
            with_alpha(color, alpha),
            true,
        );
    };

    // Cream specular arc top-right (#f6e8b6).
    arc(
        (47.8, 43.6),
        (72.5, 24.5),
        38.0,
        true,
        4.4,
        BRASS_GOLD_SPEC,
        0.95,
    );
    // Secondary warm arc continuing to the right.
    arc(
        (72.5, 25.5),
        (90.5, 48.2),
        38.0,
        true,
        2.2,
        Color32::from_rgb(0xdc, 0xc2, 0x82),
        0.50,
    );
    // Lower-left outer soft arc.
    arc(
        (33.4, 74.2),
        (49.5, 94.6),
        39.0,
        false,
        2.2,
        Color32::from_rgb(0xea, 0xd7, 0xa2),
        0.38,
    );
    // Cream crescent on the inner cone (lower-left) + white core line.
    arc(
        (49.4, 70.7),
        (64.4, 75.9),
        16.8,
        false,
        5.2,
        BRASS_CREAM,
        0.98,
    );
    arc(
        (48.4, 69.4),
        (62.8, 76.0),
        17.4,
        false,
        1.6,
        Color32::WHITE,
        0.65,
    );
    // Inner cone top shadow.
    arc(
        (44.6, 50.6),
        (71.0, 47.4),
        19.0,
        true,
        4.0,
        Color32::from_rgb(0x3a, 0x2c, 0x13),
        0.50,
    );

    // 5. Black bore + rim.
    painter.circle_filled(c, r(17.3), BRASS_BORE);
    painter.add(Shape::circle_stroke(
        c,
        r(18.6),
        Stroke::new(
            r(1.8),
            with_alpha(Color32::from_rgb(0x3c, 0x2e, 0x15), 0.80),
        ),
    ));
}
