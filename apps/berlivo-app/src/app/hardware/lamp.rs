//! Indicator lamp (kit asset `assets/indicator-lamp.svg`): glowing jewel dot
//! with a soft radial halo, or a matte off lens. Never a neon pill.

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};

use super::paint::{mix, radial_mesh_full, with_alpha};
use super::tokens::*;

/// Paint a status lamp. `lit` lamps get the kit halo (3.1x core radius,
/// peak 42% alpha); unlit lamps show the matte graphite lens.
pub fn paint(
    painter: &Painter,
    center: Pos2,
    core_radius: f32,
    color: Color32,
    lit: bool,
    intensity: f32,
) {
    if core_radius <= 0.0 {
        return;
    }
    let i = intensity.clamp(0.0, 1.0);
    if lit {
        let glow_r = core_radius * LAMP_GLOW_SCALE;
        let glow = [
            (0.0, with_alpha(color, 0.42 * i)),
            (0.20, with_alpha(color, 0.30 * i)),
            (
                0.45,
                with_alpha(
                    mix(color, Color32::from_rgb(0xe0, 0x3a, 0x28), 0.25),
                    0.14 * i,
                ),
            ),
            (0.75, with_alpha(color, 0.04 * i)),
            (1.0, with_alpha(color, 0.0)),
        ];
        painter.add(Shape::mesh(radial_mesh_full(
            center,
            glow_r,
            glow_r,
            &glow,
            Vec2::ZERO,
            40,
            8,
        )));
        let hi = mix(color, Color32::WHITE, 0.22);
        let lo = mix(color, Color32::from_rgb(0x40, 0x0c, 0x08), 0.28);
        let core = [(0.0, hi), (0.65, color), (1.0, lo)];
        let focus = Vec2::new(-core_radius * 0.16, -core_radius * 0.24);
        painter.add(Shape::mesh(radial_mesh_full(
            center,
            core_radius,
            core_radius * 1.4,
            &core,
            focus,
            28,
            6,
        )));
    } else {
        let lens = [
            (
                0.0,
                mix(LAMP_OFF, Color32::from_rgb(0x4a, 0x4e, 0x53), 0.55),
            ),
            (0.7, LAMP_OFF),
            (1.0, Color32::from_rgb(0x1d, 0x1f, 0x22)),
        ];
        painter.add(Shape::mesh(radial_mesh_full(
            center,
            core_radius,
            core_radius * 1.4,
            &lens,
            Vec2::new(-core_radius * 0.2, -core_radius * 0.25),
            24,
            5,
        )));
        painter.add(Shape::circle_stroke(
            center,
            core_radius,
            Stroke::new(
                1.0_f32,
                with_alpha(Color32::from_rgb(0x14, 0x16, 0x18), 0.8),
            ),
        ));
    }
}

/// Convenience: the record lamp in the kit's record red.
pub fn record(painter: &Painter, center: Pos2, core_radius: f32, lit: bool, intensity: f32) {
    paint(painter, center, core_radius, REC_DOT, lit, intensity);
}
