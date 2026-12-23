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
//! - [`fader`]: fully adjustable vertical fader (length, width, range, ticks, labels)
//! - [`toggle`]: adjustable flat capsule toggle switch
//! - [`segmented`]: adjustable segmented selector / binary toggle
//! - [`panel`]: aluminum panels, recessed modules, seams
//!
//! Every widget is a plain egui function that takes a rect or allocates its
//! own size, so the consuming app (or another crate) can reuse, resize and
//! re-theme these components without touching app state. See `README.md` in
//! the crate root for a short component tour.

pub mod bar;
pub mod eyelet;
pub mod fader;
pub mod key;
pub mod knob;
pub mod lamp;
pub mod materials;
pub mod oled;
pub mod paint;
pub mod panel;
pub mod segmented;
pub mod slider;
pub mod title;
pub mod toggle;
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
    use egui::{Color32, CornerRadius, Pos2, Rect, Vec2};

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
    fn bar_keeps_symmetric_aspect_at_hero_and_hud_sizes() {
        // Symmetric slab: 2341.5 x 421.4 reference units = 5.556:1.
        let size = bar::body_size(84.0);
        assert!((size.x / size.y - 5.5565).abs() < 0.01);
        assert!((size.x - 466.75).abs() < 0.5);
        let classic = bar::body_size(60.0);
        assert!((classic.x - 333.4).abs() < 0.5);
        // Left/right silhouette radii scale with height (86 / 108 at 421.4).
        let s = 84.0 / tokens::BAR_BODY_H;
        assert!((86.0 * s - 17.14).abs() < 0.1);
        assert!((108.0 * s - 21.53).abs() < 0.1);
        // The HUD and hero bar are the same symmetric geometry.
        let hud = bar::hud_body_size(72.0);
        assert!((hud.x / hud.y - bar::BAR_ASPECT).abs() < 1e-4);
        assert!((hud.x - 400.07).abs() < 0.5);
    }

    #[test]
    fn hud_bar_and_hud_surface_contain_the_single_soft_shadow() {
        // Default: 400.07 x 72 body at (40, 28) inside a 480 x 146 surface.
        let size = bar::hud_body_size(72.0);
        assert!((size.x - 400.07).abs() < 0.5);
        assert!((size.y - 72.0).abs() < 0.01);
        let (left, top, surface_w, surface_h) = (40.0_f32, 28.0_f32, 480.0_f32, 146.0_f32);
        let (sl, st, sr, sb) = bar::shadow_extents(size.y);
        assert!(left > sl + 1.0, "left {left} vs shadow {sl}");
        assert!(surface_w - left - size.x > sr + 1.0, "right");
        assert!(top > st + 1.0, "top {top} vs shadow {st}");
        assert!(surface_h - top - size.y > sb + 1.0, "bottom");
        // The body is horizontally centered in the surface.
        assert!((left + size.x * 0.5 - surface_w * 0.5).abs() < 0.2);
        // Classic compact variant keeps the same aspect and containment rules.
        let classic = bar::hud_body_size(52.0);
        assert!((classic.x / classic.y - bar::BAR_ASPECT).abs() < 1e-4);
        let (cl, ct, cw, ch) = (32.0_f32, 20.0_f32, 352.0_f32, 108.0_f32);
        let (csl, cst, csr, csb) = bar::shadow_extents(classic.y);
        assert!(cl > csl + 1.0);
        assert!(cw - cl - classic.x > csr + 1.0);
        assert!(ct > cst + 1.0);
        assert!(ch - ct - classic.y > csb + 1.0);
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
            egui::FontFamily::Name("hw-label".into())
        );
    }

    #[test]
    fn title_is_the_berlivo_wordmark() {
        assert_eq!(title::text_for_tests(), "BERLIVO");
        // The brand face is our own Space Grotesk Bold family.
        let face = typography::brand(12.0);
        assert_eq!(
            face.family,
            egui::FontFamily::Name(typography::FAMILY_BOLD.into())
        );
        // Labels use Space Grotesk Medium, mono uses Space Mono.
        assert_eq!(
            typography::label(10.0).family,
            egui::FontFamily::Name(typography::FAMILY_LABEL.into())
        );
        assert_eq!(typography::mono(10.0).family, egui::FontFamily::Monospace);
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
