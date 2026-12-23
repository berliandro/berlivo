//! Berlivo Hardware UI Kit - native egui implementation.
//!
//! The kit intentionally exposes the full reusable component surface (vertical
//! deck sliders, panel helpers, typography paints, unused palette tokens from
//! the tokens JSON) even where a given screen does not exercise every entry.
#![allow(dead_code)]
//!
//! Machine-readable source: `deliverables/berlivo-ui-kit/berlivo-ui-tokens.json`.
//! Implementation guide: `deliverables/berlivo-ui-kit/README.md`.
//!
//! Module map (mirrors the kit's Rust component plan):
//! - [`tokens`]: color, radius, spacing, typography and control tokens
//! - [`paint`]: gradient / polygon / arc / grain math
//! - [`materials`]: studio backdrop, bead-blasted aluminum, wells, shadows, seams
//! - [`typography`]: faces, engraved labels, mono readouts
//! - [`title`]: BERLIVO wordmark in the brand face (brand title only)
//! - [`eyelet`]: brushed brass eyelet / socket
//! - [`lamp`]: indicator lamp + halo
//! - [`oled`]: glossy jet-black OLED glass + display content
//! - [`bar`]: clean Berlivo bar surface (no controls)
//! - [`key`]: graphite / record-red hardware keys
//! - [`slider`]: recessed sliders with graphite pill thumbs
//! - [`knob`]: large matte-aluminum knob + radial dial, small matte trim knob
//! - [`panel`]: aluminum panels, recessed modules, seams

pub mod bar;
pub mod eyelet;
pub mod key;
pub mod knob;
pub mod lamp;
pub mod materials;
pub mod oled;
pub mod paint;
pub mod panel;
pub mod slider;
pub mod title;
pub mod tokens;
pub mod typography;

#[allow(unused_imports)]
pub use bar::BAR_ASPECT;
#[allow(unused_imports)]
pub use key::{KeyState, KeyTone};
#[allow(unused_imports)]
pub use oled::{BarContent, BarWave, ScreenLamp};

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, CornerRadius, Pos2, Rect, Vec2};

    #[test]
    fn alpha_is_premultiplied_in_gamma_space() {
        // 3% white must stay a faint premultiplied wash: (8, 8, 8, 8), not the
        // linear-light premultiply (50, 50, 50, 8) that over-brightens egui.
        let c = paint::with_alpha(Color32::WHITE, 0.03);
        assert_eq!(c.a(), 8);
        assert!(c.r() <= 9, "premultiplied red was {}", c.r());
        let red = paint::with_alpha(tokens::REC_DOT, 0.5);
        assert!((red.a() as i32 - 128).abs() <= 1);
        assert!((red.r() as i32 - 125).abs() <= 2);
        assert_eq!(paint::with_alpha(tokens::REC_DOT, 0.0).a(), 0);
    }

    #[test]
    fn mix_and_stops_interpolate_monotonically() {
        let stops = [
            (0.0, Color32::from_rgb(0, 0, 0)),
            (0.5, Color32::from_rgb(100, 100, 100)),
            (1.0, Color32::from_rgb(200, 200, 200)),
        ];
        assert_eq!(paint::sample_stops(&stops, 0.0).r(), 0);
        assert_eq!(paint::sample_stops(&stops, 0.5).r(), 100);
        assert_eq!(paint::sample_stops(&stops, 1.5).r(), 200);
        assert!((paint::sample_stops(&stops, 0.25).r() as i32 - 50).abs() <= 1);
        let m = paint::mix(
            Color32::from_rgb(0, 0, 0),
            Color32::from_rgb(255, 255, 255),
            0.5,
        );
        assert!((m.r() as i32 - 128).abs() <= 1);
    }

    #[test]
    fn rounded_rect_polygons_stay_inside_the_rect() {
        let rect = Rect::from_min_size(Pos2::new(40.0, 20.0), Vec2::new(240.0, 90.0));
        let poly = paint::round_rect_poly(rect, CornerRadius::same(24), 8);
        assert!(poly.len() > 16);
        for p in &poly {
            assert!(p.x >= rect.left() - 0.01 && p.x <= rect.right() + 0.01);
            assert!(p.y >= rect.top() - 0.01 && p.y <= rect.bottom() + 0.01);
        }
    }

    #[test]
    fn gradient_mesh_covers_every_band() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 60.0));
        let poly = paint::round_rect_poly(rect, CornerRadius::same(8), 4);
        let mesh = paint::gradient_mesh(
            &poly,
            rect.left_bottom(),
            rect.right_top(),
            &tokens::ALUMINUM_FACE_STOPS,
            16,
        );
        assert!(!mesh.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        // 16 strips x (centroid + at least 3 vertices) -> a healthy vertex count.
        assert!(
            mesh.vertices.len() > 40,
            "vertices: {}",
            mesh.vertices.len()
        );
        // Colours must progress from the dark lower-left to the light upper-right.
        let low_x = mesh
            .vertices
            .iter()
            .fold(f32::INFINITY, |m, v| m.min(v.pos.x));
        let high_x = mesh
            .vertices
            .iter()
            .fold(f32::NEG_INFINITY, |m, v| m.max(v.pos.x));
        let low = mesh
            .vertices
            .iter()
            .find(|v| (v.pos.x - low_x).abs() < 1e-3)
            .map(|v| v.color.r())
            .unwrap();
        let high = mesh
            .vertices
            .iter()
            .find(|v| (v.pos.x - high_x).abs() < 1e-3)
            .map(|v| v.color.r())
            .unwrap();
        assert!(low < 190 && high > 200, "low {low} high {high}");
    }

    #[test]
    fn clipping_keeps_the_requested_half_plane() {
        let poly = paint::round_rect_poly(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0)),
            CornerRadius::ZERO,
            2,
        );
        let right = paint::clip_halfplane(&poly, 1.0, 0.0, -60.0);
        assert!(right.iter().all(|p| p.x >= 59.99));
        let top = paint::clip_halfplane(&poly, 0.0, 1.0, -25.0);
        assert!(top.iter().all(|p| p.y >= 24.99));
    }

    #[test]
    fn waveform_amplitudes_stay_in_range() {
        for (wave, time) in [
            (oled::BarWave::Idle, 0.0),
            (oled::BarWave::Done, 1.0),
            (oled::BarWave::Processing, 2.3),
            (oled::BarWave::Recording { level: 0.0 }, 0.4),
            (oled::BarWave::Recording { level: 0.62 }, 1.7),
            (oled::BarWave::Recording { level: 1.0 }, 9.9),
        ] {
            let amps = oled::bar_wave_amplitudes(wave, time);
            assert_eq!(amps.len(), tokens::BAR_WAVE_COUNT);
            for a in amps {
                assert!(a.is_finite());
                assert!(a > 0.05 && a <= 1.3, "amp {a} for {wave:?}");
            }
        }
        // Idle / Done are the static reference silhouette.
        let idle = oled::bar_wave_amplitudes(oled::BarWave::Idle, 0.0);
        assert!(idle.iter().all(|a| (*a - 1.0).abs() < 1e-6));
    }

    #[test]
    fn bar_keeps_reference_aspect_at_hud_and_classic_sizes() {
        let size = bar::body_size(84.0);
        assert!((size.x / size.y - 5.7166).abs() < 0.01);
        assert!((size.x - 480.2).abs() < 0.5);
        // HUD viewport is 480 x 84 (logical): the bar body fits it.
        assert!(size.x <= 480.5 && size.y <= 84.5);
        let classic = bar::body_size(60.0);
        assert!((classic.x - 343.0).abs() < 0.5);
        assert!(classic.x <= 344.5 && classic.y <= 60.5);
        // Left/right silhouette radii scale with height (86 / 108 at 421.4).
        let s = 84.0 / tokens::BAR_BODY_H;
        assert!((86.0 * s - 17.14).abs() < 0.1);
        assert!((108.0 * s - 21.53).abs() < 0.1);
    }

    #[test]
    fn hud_bar_is_shorter_wordmark_free_and_shadow_fits_the_surface() {
        let size = bar::hud_body_size(72.0);
        assert!((size.x - 350.7).abs() < 0.5);
        assert!((size.y - 72.0).abs() < 0.01);
        assert!((size.x / size.y - 4.8707).abs() < 0.01);
        // Shorter and narrower than the logotype bar (480 x 84 at 84 px height).
        let full = bar::body_size(84.0);
        assert!(size.x < full.x && size.y < 84.0);
        let s = 72.0 / tokens::BAR_BODY_H;
        // Shadow margins: left band 288s, bottom drop 392s, right 40s, top 10s
        // must fade out inside the 416 x 152 surface (with breathing room).
        let (left, top, surface_w, surface_h) = (54.0_f32, 6.0_f32, 416.0_f32, 152.0_f32);
        assert!(left > 288.0 * s + 4.0 - 0.01);
        assert!(surface_w - left - size.x > 40.0 * s + 4.0 - 0.01);
        assert!(surface_h - top - size.y > 392.0 * s + 4.0 - 0.01);
        assert!(top > 10.0 * s);
        // Classic compact variant keeps the same aspect and containment rules.
        let classic = bar::hud_body_size(52.0);
        assert!((classic.x / classic.y - 4.8707).abs() < 0.01);
        let cs = 52.0 / tokens::BAR_BODY_H;
        assert!(40.0 > 288.0 * cs + 2.0);
        assert!(304.0 - 40.0 - classic.x > 40.0 * cs + 2.0);
        assert!(108.0 - 4.0 - classic.y > 392.0 * cs + 2.0);
    }

    #[test]
    fn dial_scale_spans_the_reference_arc() {
        assert!((knob::dial_angle(1.0) + 86.0).abs() < 0.01);
        assert!((knob::dial_angle(40.0) - 232.0).abs() < 0.01);
        assert!((knob::dial_angle(20.5) - 73.0).abs() < 0.5);
    }

    #[test]
    fn engraved_labels_are_uppercase_and_tracked() {
        let job = typography::engraved_job("Headphones", 12.0, tokens::LABEL_INK);
        assert_eq!(job.text, "HEADPHONES");
        let section = &job.sections[0];
        assert!((section.format.extra_letter_spacing - 12.0 * tokens::TRACKING_CAPS).abs() < 1e-4);
        assert_eq!(
            section.format.font_id.family,
            eframe::egui::FontFamily::Name("hw-label".into())
        );
    }

    #[test]
    fn title_is_the_berlivo_wordmark() {
        assert_eq!(title::text_for_tests(), "BERLIVO");
        // The brand face is our own Space Grotesk Bold family.
        let face = typography::brand(12.0);
        assert_eq!(
            face.family,
            eframe::egui::FontFamily::Name(typography::FAMILY_BOLD.into())
        );
        // Labels use Space Grotesk Medium, mono uses Space Mono.
        assert_eq!(
            typography::label(10.0).family,
            eframe::egui::FontFamily::Name(typography::FAMILY_LABEL.into())
        );
        assert_eq!(
            typography::mono(10.0).family,
            eframe::egui::FontFamily::Monospace
        );
    }

    #[test]
    fn nested_radii_follow_the_concentric_rule() {
        assert_eq!(tokens::nested_radius(24.0, 16.0), 8.0);
        assert_eq!(tokens::nested_radius(74.0, 43.0), 31.0);
        assert_eq!(tokens::nested_radius(86.0, 10.0), 76.0);
        // Clamped to the minimum radius token.
        assert_eq!(tokens::nested_radius(10.0, 16.0), 4.0);
    }
}
