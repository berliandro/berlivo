//! Berlivo Hardware UI Kit tokens (v1.0), mirrored from
//! `deliverables/berlivo-ui-kit/berlivo-ui-tokens.json`.
//!
//! This module is the single source of truth for every color, radius, spacing,
//! type and hardware control metric in the app. Widgets must not hard-code
//! palette values; they compose these tokens through [`super::materials`].

use egui::Color32;

// ---------------------------------------------------------------------------
// Color - studio (app chrome backdrop)

pub const STUDIO_BG_0: Color32 = Color32::from_rgb(0xc5, 0xc8, 0xcb);
pub const STUDIO_BG_1: Color32 = Color32::from_rgb(0xcf, 0xd1, 0xd4);
pub const STUDIO_BG_2: Color32 = Color32::from_rgb(0xd2, 0xd4, 0xd7);
pub const SHADOW_INK: Color32 = Color32::from_rgb(0x05, 0x06, 0x07);

// ---------------------------------------------------------------------------
// Color - bead-blasted aluminum

pub const ALU_FACE_LO: Color32 = Color32::from_rgb(0xaa, 0xac, 0xaf);
pub const ALU_FACE_MID: Color32 = Color32::from_rgb(0xc4, 0xc5, 0xc8);
pub const ALU_FACE_HI: Color32 = Color32::from_rgb(0xd8, 0xd9, 0xdc);
pub const ALU_FACE_20: Color32 = Color32::from_rgb(0xb8, 0xb9, 0xbc);
pub const ALU_FACE_80: Color32 = Color32::from_rgb(0xd0, 0xd1, 0xd4);
pub const ALU_FRAME_LEFT: Color32 = Color32::from_rgb(0x77, 0x79, 0x7d);
pub const ALU_FRAME_TOP_LO: Color32 = Color32::from_rgb(0xb0, 0xb2, 0xb5);
pub const ALU_FRAME_TOP_HI: Color32 = Color32::from_rgb(0xdb, 0xdd, 0xdf);
pub const ALU_FRAME_RIGHT: Color32 = Color32::from_rgb(0xd0, 0xd2, 0xd4);
pub const ALU_LIP: Color32 = Color32::from_rgb(0x7c, 0x7f, 0x82);
pub const ALU_SPECULAR: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const ALU_EDGE_HAIRLINE: Color32 = Color32::from_rgb(0x5e, 0x61, 0x65);
pub const ALU_ENGRAVING: Color32 = Color32::from_rgb(0x3a, 0x40, 0x47);
pub const ALU_GRAIN_DARK: Color32 = Color32::from_rgb(0x2c, 0x2e, 0x32);
pub const ALU_RECESS: Color32 = Color32::from_rgb(0xb9, 0xbb, 0xbe);
pub const ALU_RECESS_FACE: Color32 = Color32::from_rgb(0xcb, 0xcc, 0xce);

// ---------------------------------------------------------------------------
// Color - glossy jet-black OLED glass

pub const GLASS_BEZEL: Color32 = Color32::from_rgb(0x03, 0x04, 0x05);
pub const GLASS_DARK: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0e);
pub const GLASS_INNER_BORDER: Color32 = Color32::from_rgb(0x1c, 0x1e, 0x22);
pub const GLASS_EDGE_RIM: Color32 = Color32::from_rgb(0x8f, 0x93, 0x98);
pub const GLASS_RECESS_LINE: Color32 = Color32::from_rgb(0x4d, 0x51, 0x55);
pub const GLASS_RIM_ARC: Color32 = Color32::from_rgb(0xfb, 0xfc, 0xfc);

// ---------------------------------------------------------------------------
// Color - ink on glass / engraving on hardware

pub const INK_WAVEFORM: Color32 = Color32::from_rgb(0xf6, 0xf7, 0xf8);
pub const INK_READOUT: Color32 = Color32::from_rgb(0xf2, 0xf3, 0xf4);
pub const INK_CENTER_LINE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const REC_DOT: Color32 = Color32::from_rgb(0xfa, 0x46, 0x35);
pub const REC_GLOW: Color32 = Color32::from_rgb(0xff, 0x4a, 0x36);
pub const LOGO_OUTLINE: Color32 = Color32::from_rgb(0x3a, 0x40, 0x47);
pub const LABEL_INK: Color32 = Color32::from_rgb(0x3e, 0x44, 0x4c);
pub const GRAPHITE_LABEL: Color32 = Color32::from_rgb(0xcf, 0xd3, 0xd7);
pub const RECORD_KEY_TOP: Color32 = Color32::from_rgb(0xfa, 0x46, 0x35);
pub const RECORD_KEY_BOTTOM: Color32 = Color32::from_rgb(0xd9, 0x36, 0x26);
pub const RECORD_KEY_BEVEL: Color32 = Color32::from_rgb(0xff, 0x9a, 0x8c);
pub const RECORD_KEY_INK: Color32 = Color32::from_rgb(0x16, 0x08, 0x06);

// ---------------------------------------------------------------------------
// Flat foundation surfaces (modern-minimal layer: tone + texture + hairline)

/// Flat bead-blasted aluminum card / slab fill.
pub const SURFACE_CARD: Color32 = Color32::from_rgb(0xd7, 0xd9, 0xdb);
/// Floating overlay surface (palette, modal, toast).
pub const SURFACE_FLOATING: Color32 = Color32::from_rgb(0xdc, 0xde, 0xe0);
/// Flat recessed well / field / track fill.
pub const SURFACE_WELL: Color32 = Color32::from_rgb(0xbf, 0xc2, 0xc5);
/// Flat well fill on hover.
pub const SURFACE_WELL_HOVER: Color32 = Color32::from_rgb(0xb8, 0xbb, 0xbe);
/// Ink used for flat hairline borders and single-line seams.
pub const SURFACE_BORDER_INK: Color32 = Color32::from_rgb(0x2f, 0x35, 0x3c);
/// Flat graphite key / pill / thumb fill and interaction states.
pub const KEY_GRAPHITE_FILL: Color32 = Color32::from_rgb(0x34, 0x38, 0x3d);
pub const KEY_GRAPHITE_HOVER: Color32 = Color32::from_rgb(0x3e, 0x43, 0x49);
pub const KEY_GRAPHITE_PRESSED: Color32 = Color32::from_rgb(0x27, 0x2b, 0x30);
/// Flat record-red key fill and interaction states.
pub const KEY_RECORD_FILL: Color32 = Color32::from_rgb(0xfa, 0x46, 0x35);
pub const KEY_RECORD_HOVER: Color32 = Color32::from_rgb(0xff, 0x55, 0x44);
pub const KEY_RECORD_PRESSED: Color32 = Color32::from_rgb(0xe4, 0x3c, 0x2b);
/// Flat toggle / light thumb fill.
pub const THUMB_LIGHT: Color32 = Color32::from_rgb(0xee, 0xf0, 0xf1);

// ---------------------------------------------------------------------------
// Color - OLED color strip (the only multi-color element)

pub const STRIP_YELLOW: Color32 = Color32::from_rgb(0xeb, 0xd5, 0x1b);
pub const STRIP_GOLD: Color32 = Color32::from_rgb(0xe7, 0xb8, 0x45);
pub const STRIP_AMBER: Color32 = Color32::from_rgb(0xd9, 0x9f, 0x4e);
pub const STRIP_RED: Color32 = Color32::from_rgb(0xdc, 0x32, 0x30);
pub const STRIP_RED_WASH: Color32 = Color32::from_rgb(0xa8, 0x34, 0x55);
pub const STRIP_MAGENTA: Color32 = Color32::from_rgb(0xb6, 0x3a, 0x8a);
pub const STRIP_TEAL: Color32 = Color32::from_rgb(0x25, 0x61, 0x62);
pub const STRIP_NAVY: Color32 = Color32::from_rgb(0x2c, 0x30, 0x4f);
pub const STRIP_RIDGE_INK: Color32 = Color32::from_rgb(0x18, 0x2a, 0x3a);

// ---------------------------------------------------------------------------
// Color - brushed brass eyelet

pub const BRASS_SILVER_HI: Color32 = Color32::from_rgb(0xdf, 0xe1, 0xea);
pub const BRASS_SILVER_MID: Color32 = Color32::from_rgb(0xc6, 0xc8, 0xd2);
pub const BRASS_SILVER_LO: Color32 = Color32::from_rgb(0x8f, 0x92, 0x9c);
pub const BRASS_GOLD_LO: Color32 = Color32::from_rgb(0x87, 0x6d, 0x3c);
pub const BRASS_GOLD_MID: Color32 = Color32::from_rgb(0x95, 0x7a, 0x44);
pub const BRASS_GOLD_HI: Color32 = Color32::from_rgb(0xa2, 0x86, 0x4c);
pub const BRASS_GOLD_LIP: Color32 = Color32::from_rgb(0xc4, 0xa6, 0x66);
pub const BRASS_GOLD_SPEC: Color32 = Color32::from_rgb(0xf6, 0xe8, 0xb6);
pub const BRASS_CREAM: Color32 = Color32::from_rgb(0xfb, 0xf1, 0xca);
pub const BRASS_RECESS: Color32 = Color32::from_rgb(0x4a, 0x3d, 0x25);
pub const BRASS_BORE: Color32 = Color32::from_rgb(0x05, 0x05, 0x05);

// ---------------------------------------------------------------------------
// Color - matte graphite hardware

pub const GRAPHITE_DARK: Color32 = Color32::from_rgb(0x17, 0x19, 0x1c);
pub const GRAPHITE_MID: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x33);
pub const GRAPHITE_HI: Color32 = Color32::from_rgb(0x45, 0x4d, 0x54);
pub const GRAPHITE_TOP_BEVEL: Color32 = Color32::from_rgb(0x6a, 0x6f, 0x74);
pub const GRAPHITE_TOP_BEVEL_DIM: Color32 = Color32::from_rgb(0x5a, 0x5f, 0x64);
pub const GRAPHITE_BOTTOM_LIP: Color32 = Color32::from_rgb(0x0e, 0x10, 0x12);
pub const GRAPHITE_SLOT: Color32 = Color32::from_rgb(0x13, 0x14, 0x17);
pub const GRAPHITE_GROOVE: Color32 = Color32::from_rgb(0x24, 0x26, 0x2a);
pub const GRAPHITE_KNURL: Color32 = Color32::from_rgb(0x8c, 0x93, 0x9b);
pub const THUMB_FACE_TOP: Color32 = Color32::from_rgb(0x3f, 0x42, 0x46);
pub const THUMB_FACE_BOTTOM: Color32 = Color32::from_rgb(0x4f, 0x51, 0x55);
pub const THUMB_SHELL_LEFT: Color32 = Color32::from_rgb(0x06, 0x07, 0x09);
pub const THUMB_SHELL_MID: Color32 = Color32::from_rgb(0x33, 0x36, 0x3a);
pub const THUMB_BEVEL_RIGHT: Color32 = Color32::from_rgb(0x7b, 0x7f, 0x84);

// ---------------------------------------------------------------------------
// Color - signal / status

pub const LAMP_ON: Color32 = Color32::from_rgb(0xff, 0x5a, 0x43);
pub const LAMP_CORE: Color32 = Color32::from_rgb(0xfb, 0x46, 0x35);
pub const LAMP_OFF: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x33);
pub const SIGNAL_OK: Color32 = Color32::from_rgb(0x5f, 0xa3, 0x7a);

/// Single accent of the whole system: record red.
pub const ACCENT: Color32 = REC_DOT;

/// Key light direction (screen space: +x right, -y up): a large studio softbox
/// from the upper-right. Every bevel, sheen, well and cast shadow follows it.
pub const LIGHT_DIR: egui::Vec2 = egui::Vec2::new(1.0, -1.0);

// ---------------------------------------------------------------------------
// Color - ink on aluminum / studio paper (legible on #aaacaf..#d8d9dc)

pub const TEXT_STRONG: Color32 = Color32::from_rgb(0x1e, 0x22, 0x26);
pub const TEXT_BODY: Color32 = Color32::from_rgb(0x23, 0x27, 0x2c);
pub const TEXT_SECONDARY_INK: Color32 = Color32::from_rgb(0x2f, 0x35, 0x3c);
pub const TEXT_CAPTION_INK: Color32 = Color32::from_rgb(0x3a, 0x40, 0x47);
pub const TEXT_CAPTION_SOFT: Color32 = Color32::from_rgb(0x4c, 0x50, 0x54);
/// Status inks tuned for light aluminum. Lamps still use the kit lamp colors.
// Status inks are darkened enough to pass WCAG AA (4.5:1) for normal-size
// text on every aluminum surface, including the darkest recess well.
pub const STATUS_READY_INK: Color32 = Color32::from_rgb(0x18, 0x55, 0x36);
pub const STATUS_WARN_INK: Color32 = Color32::from_rgb(0x66, 0x3f, 0x00);
pub const STATUS_DANGER_INK: Color32 = Color32::from_rgb(0x8c, 0x21, 0x18);
pub const TEXT_ON_RECORD: Color32 = RECORD_KEY_INK;

// ---------------------------------------------------------------------------
// Radius tokens (px at reference scale; token scale only on new surfaces)

pub const RADIUS_XS: u8 = 4;
pub const RADIUS_SM: u8 = 8;
pub const RADIUS_MD: u8 = 14;
pub const RADIUS_LG: u8 = 24;
pub const RADIUS_XL: u8 = 45;
pub const RADIUS_2XL: u8 = 74;
pub const RADIUS_3XL: u8 = 86;
pub const RADIUS_STRIP: u8 = 32;
/// Right end of the bar: 108 at reference scale (concentric with screen r 74).
pub const RADIUS_BAR_RIGHT: u8 = 108;

/// Nested rounding rule: `inner = max(min_radius, outer - inset)`.
pub fn nested_radius(outer: f32, inset: f32) -> f32 {
    (outer - inset).max(RADIUS_XS as f32)
}

// ---------------------------------------------------------------------------
// Spacing (4 px base)

pub const S2: f32 = 2.0;
pub const S4: f32 = 4.0;
pub const S6: f32 = 6.0;
pub const S8: f32 = 8.0;
pub const S12: f32 = 12.0;
pub const S16: f32 = 16.0;
pub const S20: f32 = 20.0;
pub const S24: f32 = 24.0;
pub const S32: f32 = 32.0;
pub const S40: f32 = 40.0;
pub const HAIRLINE: f32 = 1.0;

// ---------------------------------------------------------------------------
// Typography scale (kit type roles + app scale)

pub const TYPE_DISPLAY: f32 = 28.0;
pub const TYPE_TITLE: f32 = 22.0;
pub const TYPE_HEADING: f32 = 16.0;
pub const TYPE_BODY: f32 = 14.0;
pub const TYPE_CAPTION: f32 = 12.0;
pub const TRACKING_CAPS: f32 = 0.08;
pub const TRACKING_BODY: f32 = 0.01;

// ---------------------------------------------------------------------------
// Bar geometry at reference scale (symmetric slab: left jack cap + centered
// OLED + right jack cap; no wordmark bay).

pub const BAR_BODY_W: f32 = 2341.5;
pub const BAR_BODY_H: f32 = 421.4;
pub const BAR_FRAME_LEFT: f32 = 10.0;
pub const BAR_FRAME_TOP: f32 = 10.5;
pub const BAR_FRAME_LIP: f32 = 10.5;
pub const BAR_RIGHT_RIM: f32 = 29.0;
/// Distance from either slab edge to the centered OLED glass housing.
pub const BAR_SCREEN_X: f32 = 318.0;
pub const BAR_SCREEN_Y: f32 = 30.5;
pub const BAR_SCREEN_W: f32 = 1705.5;
pub const BAR_SCREEN_H: f32 = 359.5;
pub const BAR_GLASS_INSET_LEFT: f32 = 43.0;
pub const BAR_GLASS_INSET_TOP: f32 = 44.0;
pub const BAR_GLASS_INSET_RIGHT: f32 = 7.5;
pub const BAR_GLASS_INSET_BOTTOM: f32 = 44.5;
/// Brass jack horizontal centre: halfway between the slab edge and the screen.
pub const BAR_EYELET_X: f32 = BAR_SCREEN_X * 0.5;
pub const BAR_EYELET_Y: f32 = 210.5;
pub const BAR_EYELET_R: f32 = 39.7;
/// Retired logotype-bay tokens, kept for token-file compatibility.
pub const BAR_LOGO_X: f32 = 281.5;
pub const BAR_LOGO_Y: f32 = 182.5;
pub const BAR_LOGO_W: f32 = 299.0;
pub const BAR_LOGO_H: f32 = 55.0;
/// Floating HUD shares the symmetric slab geometry.
pub const HUD_BODY_W: f32 = BAR_BODY_W;
pub const HUD_EYELET_X: f32 = BAR_EYELET_X;
pub const HUD_EYELET_Y: f32 = BAR_EYELET_Y;
pub const BAR_WAVE_PITCH: f32 = 24.7;
pub const BAR_WAVE_W: f32 = 11.0;
pub const BAR_WAVE_COUNT: usize = 48;
pub const BAR_WAVE_CENTER_Y: f32 = 210.5;
pub const BAR_STRIP_W: f32 = 56.4;
pub const BAR_STRIP_H: f32 = 269.7;
pub const BAR_STRIP_RADIUS: f32 = 32.0;

/// Reference waveform heights (px on the 2986x1280 bar, 48 bars).
pub const BAR_WAVE_HEIGHTS: [f32; BAR_WAVE_COUNT] = [
    31.0, 42.0, 63.0, 46.0, 80.0, 119.0, 170.0, 113.0, 56.0, 49.0, 46.0, 91.0, 157.0, 223.0, 156.0,
    80.0, 46.0, 90.0, 150.0, 94.0, 53.0, 39.0, 30.0, 32.0, 45.0, 68.0, 118.0, 63.0, 150.0, 224.0,
    183.0, 149.0, 89.0, 46.0, 45.0, 57.0, 114.0, 170.0, 107.0, 53.0, 85.0, 135.0, 95.0, 51.0, 74.0,
    47.0, 34.0, 30.0,
];

// ---------------------------------------------------------------------------
// Control-deck metrics (reference scale)

pub const KNOB_LARGE_RADIUS: f32 = 157.0;
pub const KNOB_LARGE_RIDGE_W: f32 = 48.0;
pub const KNOB_DIAL_TICK_INNER: f32 = 172.0;
pub const KNOB_DIAL_TICK_MINOR: f32 = 12.0;
pub const KNOB_DIAL_TICK_MAJOR: f32 = 20.0;
pub const TRIM_KNOB_RADIUS: f32 = 59.2;
pub const TRIM_KNOB_DOT_RING: f32 = 73.8;
pub const TRIM_KNOB_DOTS: usize = 18;
pub const SLIDER_TRACK_W: f32 = 52.5;
pub const SLIDER_TRACK_H: f32 = 164.0;
pub const SLIDER_TRACK_RADIUS: f32 = 26.25;
pub const SLIDER_THUMB_W: f32 = 52.0;
pub const SLIDER_THUMB_H: f32 = 82.0;
pub const SLIDER_GROOVE_W: f32 = 14.0;
pub const KEY_RADIUS_RATIO: f32 = 0.21;
pub const LAMP_GLOW_SCALE: f32 = 3.1;

// ---------------------------------------------------------------------------
// Studio backdrop gradient stops

pub const STUDIO_STOPS: [(f32, Color32); 3] =
    [(0.0, STUDIO_BG_0), (0.5, STUDIO_BG_1), (1.0, STUDIO_BG_2)];

/// Bead-blasted aluminum face plane, bottom-left -> top-right.
pub const ALUMINUM_FACE_STOPS: [(f32, Color32); 5] = [
    (0.0, ALU_FACE_LO),
    (0.25, ALU_FACE_20),
    (0.5, ALU_FACE_MID),
    (0.75, ALU_FACE_80),
    (1.0, ALU_FACE_HI),
];

#[cfg(test)]
mod contrast_tests {
    use super::*;

    fn linear(channel: u8) -> f64 {
        let v = channel as f64 / 255.0;
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }

    fn relative_luminance(color: Color32) -> f64 {
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }

    pub(super) fn contrast(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn text_and_status_inks_pass_wcag_aa_on_every_aluminum_surface() {
        let surfaces = [
            ("ALU_FACE_HI", ALU_FACE_HI),
            ("ALU_FACE_80", ALU_FACE_80),
            ("ALU_FACE_MID", ALU_FACE_MID),
            ("ALU_RECESS_FACE", ALU_RECESS_FACE),
            ("ALU_RECESS", ALU_RECESS),
        ];
        let inks = [
            ("TEXT_STRONG", TEXT_STRONG),
            ("TEXT_BODY", TEXT_BODY),
            ("TEXT_SECONDARY", TEXT_SECONDARY_INK),
            ("TEXT_CAPTION", TEXT_CAPTION_INK),
            ("LABEL_INK", LABEL_INK),
            ("STATUS_READY", STATUS_READY_INK),
            ("STATUS_WARN", STATUS_WARN_INK),
            ("STATUS_DANGER", STATUS_DANGER_INK),
        ];
        for (surface_name, surface) in surfaces {
            for (ink_name, ink) in inks {
                let ratio = contrast(ink, surface);
                assert!(
                    ratio >= 4.5,
                    "{ink_name} on {surface_name} is only {ratio:.2}:1"
                );
            }
        }
    }

    #[test]
    fn hardware_key_labels_pass_wcag_aa() {
        // Record-red primary key uses near-black ink; graphite keys use light labels.
        assert!(contrast(RECORD_KEY_INK, ACCENT) >= 4.5, "record key label");
        for fill in [KEY_GRAPHITE_FILL, KEY_GRAPHITE_HOVER, KEY_GRAPHITE_PRESSED] {
            let ratio = contrast(GRAPHITE_LABEL, fill);
            assert!(ratio >= 4.5, "graphite key label is only {ratio:.2}:1");
        }
        // Graphite ON-state segmented pill uses the same light label on the
        // darker graphite tone.
        assert!(contrast(GRAPHITE_LABEL, GRAPHITE_MID) >= 4.5);
    }
}
