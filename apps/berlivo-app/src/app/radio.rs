//! Berlivo's vintage field-recorder visual system: procedural dark-oak wood,
//! brass trim, bakelite transport keys, VU glass, 7-segment amber counter and
//! the interactive floating tape-deck HUD.
//!
//! Everything here is drawn from code with egui's painter. Textures are
//! generated once at startup (seamless oak tile, noise, grunge) and reused.

use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Margin, Pos2, Rect, Sense,
    Stroke, TextureHandle, TextureOptions, TextureWrapMode, Ui, Vec2,
};

use crate::messages::{AppCommand, HudAction};

// --- Palette tokens (dark theme primary) ------------------------------------
pub const OAK_950: Color32 = Color32::from_rgb(0x0F, 0x0C, 0x08);
pub const OAK_900: Color32 = Color32::from_rgb(0x17, 0x12, 0x0C);
pub const OAK_700: Color32 = Color32::from_rgb(0x2C, 0x22, 0x17);
pub const OAK_600: Color32 = Color32::from_rgb(0x3B, 0x2C, 0x1D);
pub const GRAIN_SHADOW: Color32 = Color32::from_rgb(0x0B, 0x08, 0x06);
pub const GRAIN_LIGHT: Color32 = Color32::from_rgb(0x4E, 0x38, 0x23);
pub const BRASS_700: Color32 = Color32::from_rgb(0x6B, 0x53, 0x27);
pub const BRASS_500: Color32 = Color32::from_rgb(0xB0, 0x8C, 0x4A);
pub const BRASS_300: Color32 = Color32::from_rgb(0xD9, 0xBC, 0x7A);
pub const IVORY_100: Color32 = Color32::from_rgb(0xED, 0xE4, 0xCE);
pub const IVORY_400: Color32 = Color32::from_rgb(0xB3, 0xA6, 0x8B);
pub const IVORY_600: Color32 = Color32::from_rgb(0x7E, 0x73, 0x5F);
pub const OXBLOOD_700: Color32 = Color32::from_rgb(0x4E, 0x1D, 0x1A);
pub const OXBLOOD_500: Color32 = Color32::from_rgb(0x7A, 0x2E, 0x28);
pub const OXBLOOD_300: Color32 = Color32::from_rgb(0xA8, 0x4A, 0x3C);
pub const AMBER_500: Color32 = Color32::from_rgb(0xF2, 0xA3, 0x3C);
pub const AMBER_300: Color32 = Color32::from_rgb(0xFF, 0xC9, 0x6B);
pub const AMBER_900: Color32 = Color32::from_rgb(0x3A, 0x24, 0x08);
pub const PATINA_500: Color32 = Color32::from_rgb(0x4E, 0x6A, 0x5C);
pub const PAPER_200: Color32 = Color32::from_rgb(0xE3, 0xD5, 0xB2);
pub const DANGER_300: Color32 = Color32::from_rgb(0xD2, 0x55, 0x40);
pub const INK_900: Color32 = Color32::from_rgb(0x24, 0x1B, 0x12);

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

/// Seamless value noise: lattice coordinates wrap at `px` × `py` cells.
fn periodic_noise(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let wrap = |v: i32, p: i32| ((v % p) + p) % p;
    let ix0 = x0 as i32;
    let iy0 = y0 as i32;
    let a = hash2(wrap(ix0, px), wrap(iy0, py), seed);
    let b = hash2(wrap(ix0 + 1, px), wrap(iy0, py), seed);
    let c = hash2(wrap(ix0, px), wrap(iy0 + 1, py), seed);
    let d = hash2(wrap(ix0 + 1, px), wrap(iy0 + 1, py), seed);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        lerp_f(a.r() as f32, b.r() as f32, t) as u8,
        lerp_f(a.g() as f32, b.g() as f32, t) as u8,
        lerp_f(a.b() as f32, b.b() as f32, t) as u8,
    )
}

/// Precomputed procedural textures shared by the HUD and the main window.
pub struct RadioArt {
    pub wood: TextureHandle,
    /// "Got Wood?"-style light birch/pine plank background (seamless 512 tile).
    pub planks: TextureHandle,
    /// Soft additive warm light used to brighten the center of wood panels.
    pub glow: TextureHandle,
    pub grunge: TextureHandle,
}

impl RadioArt {
    pub fn new(ctx: &egui::Context) -> Self {
        let repeat = TextureOptions {
            wrap_mode: TextureWrapMode::Repeat,
            ..TextureOptions::LINEAR
        };

        // 512×512 seamless vertical-plank light wood (the reference look):
        // four 128px planks with seams, fine vertical grain, and warm honey
        // shading from cream center to tan edges.
        let psize = 512usize;
        let mut planks = Vec::with_capacity(psize * psize * 4);
        let plank_w = 128i32;
        for y in 0..psize {
            for x in 0..psize {
                let fx = x as f32;
                let fy = y as f32;
                let plank = x as i32 / plank_w;
                let local_x = (x as i32 % plank_w) as f32;
                // Per-plank base variation (warmth + slight brightness).
                let plank_tone = hash2(plank, 17, 5) * 0.6 + 0.2;
                // Vertical grain: thin vertical noise with gentle waviness.
                let wav =
                    (fy / 512.0 * std::f32::consts::TAU * 2.0 + plank as f32 * 1.7).sin() * 3.5;
                let gx = fx + wav;
                let n1 = periodic_noise(gx / 2.0, fy / 64.0, 256, 8, 23);
                let n2 = periodic_noise(gx / 7.0, fy / 32.0, 73, 16, 41);
                let n3 = periodic_noise(gx / 1.35, fy / 96.0, 379, 5, 67);
                let grain = n1 * 0.42 + n2 * 0.30 + n3 * 0.28;
                // Fine dark grain lines every so often.
                let line = ((n1 * 7.0 + n2 * 3.0).sin() * 0.5 + 0.5).powf(6.0);
                // Base honey-birch gradient across the plank.
                let mut col = lerp_color(
                    Color32::from_rgb(0xC9, 0x9C, 0x6A),
                    Color32::from_rgb(0xE6, 0xC6, 0x9D),
                    (grain * 0.72 + plank_tone * 0.28).clamp(0.0, 1.0),
                );
                // Bright cream streaks where the grain is light.
                if grain > 0.66 {
                    let k = ((grain - 0.66) / 0.34).clamp(0.0, 1.0) * 0.45;
                    col = lerp_color(col, Color32::from_rgb(0xF1, 0xD9, 0xB6), k);
                }
                // Dark grain lines.
                col = lerp_color(
                    col,
                    Color32::from_rgb(0xA8, 0x79, 0x4A),
                    (line * 0.42).clamp(0.0, 1.0),
                );
                // Plank seams: 2px dark groove + 2px light chamfer.
                let seam_edge = local_x.min((plank_w - 1) as f32 - local_x);
                if seam_edge < 1.2 {
                    col = lerp_color(col, Color32::from_rgb(0x92, 0x67, 0x3E), 0.62);
                } else if seam_edge < 2.8 && local_x > (plank_w as f32) * 0.5 {
                    col = lerp_color(col, Color32::from_rgb(0xF4, 0xE0, 0xC0), 0.30);
                }
                // Sparse tiny knots/pores.
                let pore = hash2(x as i32, y as i32, 211);
                if pore > 0.996 {
                    col = lerp_color(col, Color32::from_rgb(0x9B, 0x6F, 0x42), 0.35);
                }
                planks.extend_from_slice(&[col.r(), col.g(), col.b(), 255]);
            }
        }
        let planks = ctx.load_texture(
            "berlivo-wood-planks",
            egui::ColorImage::from_rgba_unmultiplied([psize, psize], &planks),
            repeat,
        );

        // Soft additive warm light: premultiplied (rgb, a=0) adds light without
        // darkening the edges, mimicking the reference's bright center.
        let gsize = 128usize;
        let mut glow = Vec::with_capacity(gsize * gsize * 4);
        for y in 0..gsize {
            for x in 0..gsize {
                let nx = (x as f32 + 0.5) / gsize as f32 * 2.0 - 1.0;
                let ny = (y as f32 + 0.5) / gsize as f32 * 2.0 - 1.0;
                let d = ((nx * 0.85).powi(2) + (ny * 0.95).powi(2)).sqrt().min(1.4);
                let f = (1.0 - d / 1.35).clamp(0.0, 1.0).powf(1.6);
                let r = (58.0 * f) as u8;
                let g = (50.0 * f) as u8;
                let b = (36.0 * f) as u8;
                glow.extend_from_slice(&[r, g, b, 0]);
            }
        }
        let glow = ctx.load_texture(
            "berlivo-wood-glow",
            egui::ColorImage::from_rgba_premultiplied([gsize, gsize], &glow),
            TextureOptions::LINEAR,
        );

        // 256×256 seamless dark-oak tile: anisotropic grain bands + pores.
        let size = 256usize;
        let mut wood = Vec::with_capacity(size * size * 4);
        for y in 0..size {
            for x in 0..size {
                let fx = x as f32;
                let fy = y as f32;
                let n1 = periodic_noise(fx / 8.0, fy / 64.0, 32, 4, 7);
                let n2 = periodic_noise(fx / 3.0, fy / 24.0, 86, 11, 19);
                let n = n1 * 0.68 + n2 * 0.32;
                // Grain rings run mostly along Y (vertical boards) with waviness.
                let rings =
                    (n * 9.0 + FY_WRAP(fy) * 0.16 + (fx / 256.0) * std::f32::consts::TAU * 2.0)
                        .sin()
                        * 0.5
                        + 0.5;
                let mut base = lerp_color(OAK_900, OAK_700, 0.30 + n * 0.32 + rings * 0.28);
                if rings > 0.86 {
                    let k = ((rings - 0.86) / 0.14).clamp(0.0, 1.0) * 0.30;
                    base = lerp_color(base, GRAIN_SHADOW, k);
                } else if n > 0.90 {
                    let k = ((n - 0.90) / 0.10).clamp(0.0, 1.0) * 0.16;
                    base = lerp_color(base, GRAIN_LIGHT, k);
                }
                // Fine vertical pores.
                let pore = hash2(x as i32, y as i32, 71);
                if pore > 0.992 {
                    base = lerp_color(base, GRAIN_SHADOW, 0.25);
                } else if pore > 0.986 {
                    base = lerp_color(base, GRAIN_LIGHT, 0.10);
                }
                // Subtle brightness drift across boards for depth.
                let board = ((x as f32 / 64.0).sin().abs() * 0.06).clamp(0.0, 1.0);
                base = lerp_color(base, OAK_600, board * 0.22);
                wood.extend_from_slice(&[base.r(), base.g(), base.b(), 255]);
            }
        }
        let wood = ctx.load_texture(
            "berlivo-oak-tile",
            egui::ColorImage::from_rgba_unmultiplied([size, size], &wood),
            repeat,
        );

        // 128×128 grunge/scratch alpha tile (drawn with a low-alpha tint).
        let gsize = 128usize;
        let mut grunge = Vec::with_capacity(gsize * gsize * 4);
        for y in 0..gsize {
            for x in 0..gsize {
                let speck = hash2(x as i32, y as i32, 301);
                let streak = periodic_noise(x as f32 / 2.0, y as f32 / 28.0, 64, 4, 11);
                let alpha = ((speck * 0.35 + streak * 0.65 - 0.58).max(0.0) * 2.0 * 110.0) as u8;
                let (r, g, b) = if speck > 0.5 {
                    (237, 228, 206)
                } else {
                    (11, 8, 6)
                };
                grunge.extend_from_slice(&[r, g, b, alpha.min(70)]);
            }
        }
        let grunge = ctx.load_texture(
            "berlivo-grunge",
            egui::ColorImage::from_rgba_unmultiplied([gsize, gsize], &grunge),
            repeat,
        );

        Self {
            wood,
            planks,
            glow,
            grunge,
        }
    }

    /// Paint the reference-style light wood plank background across `rect`,
    /// with the soft center highlight.
    pub fn paint_planks(&self, painter: &egui::Painter, rect: Rect) {
        let uv = Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(rect.width() / 512.0, rect.height() / 512.0),
        );
        painter.image(self.planks.id(), rect, uv, Color32::WHITE);
        let centered = Rect::from_center_size(rect.center(), rect.size() * 0.92);
        painter.image(
            self.glow.id(),
            centered,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// Wobbly vertical coordinate used in the wood ring formula (keeps seams soft).
#[allow(non_snake_case)]
fn FY_WRAP(y: f32) -> f32 {
    y
}

fn tile_uv(rect: Rect, tile: f32) -> Rect {
    Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(rect.width() / tile, rect.height() / tile),
    )
}

/// Draw the dark-oak wood texture over `rect`, with a quiet bevel and a few
/// hairline scratches. `tint` can dim it (for hover/disabled states).
pub fn paint_wood(painter: &egui::Painter, art: &RadioArt, rect: Rect, tint: Color32) {
    painter.image(art.wood.id(), rect, tile_uv(rect, 256.0), tint);
}

/// Flat dark faceplate with a 1px top-left light bevel and bottom dark bevel.
pub fn paint_faceplate(painter: &egui::Painter, rect: Rect, radius: u8, fill: Color32) {
    let r = CornerRadius::same(radius);
    painter.rect_filled(rect, r, fill);
    painter.rect_stroke(
        rect,
        r,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 170)),
        egui::StrokeKind::Inside,
    );
    // Top/left inner highlight.
    let top = Rect::from_min_size(
        rect.min + Vec2::new(2.0, 1.0),
        Vec2::new(rect.width() - 4.0, 1.0),
    );
    painter.rect_filled(
        top,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(217, 188, 122, 28),
    );
    let bottom = Rect::from_min_size(
        Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
        Vec2::new(rect.width() - 4.0, 1.0),
    );
    painter.rect_filled(
        bottom,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(59, 44, 29, 140),
    );
}

/// Brass slotted screw, radius 3.
pub fn draw_screw(painter: &egui::Painter, center: Pos2, radius: f32) {
    painter.circle_filled(
        center + Vec2::new(0.0, 0.8),
        radius + 0.6,
        Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    );
    painter.circle_filled(center, radius, BRASS_500);
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, BRASS_700));
    let dot = center + Vec2::new(-radius * 0.35, -radius * 0.35);
    painter.circle_filled(dot, radius * 0.22, BRASS_300);
    let angle = 0.52f32;
    let dir = Vec2::new(angle.cos(), angle.sin()) * (radius * 0.72);
    painter.line_segment([center - dir, center + dir], Stroke::new(1.1_f32, OAK_950));
}

/// Horizontal brass brand plate with engraved small-caps text.
pub fn draw_brass_plate(ui: &mut Ui, rect: Rect, text: &str, size: f32, dark_ink: bool) {
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
    painter.rect_filled(rect, CornerRadius::same(3), BRASS_500);
    // 3-stop vertical gradient faked with bands.
    let h = rect.height();
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), h * 0.34)),
        CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(0xC2, 0x9F, 0x5C),
    );
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left(), rect.bottom() - h * 0.32),
            Vec2::new(rect.width(), h * 0.32),
        ),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 3,
            se: 3,
        },
        BRASS_700,
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 1.0)),
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(255, 230, 170, 90),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, Color32::from_rgb(0x4A, 0x38, 0x1A)),
        egui::StrokeKind::Inside,
    );
    let font = FontId::new(size, FontFamily::Name("display".into()));
    let center = rect.center() + Vec2::new(0.0, -0.5);
    painter.text(
        center + Vec2::new(0.0, 1.0),
        Align2::CENTER_CENTER,
        text,
        font.clone(),
        Color32::from_rgba_unmultiplied(245, 225, 175, 90),
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        text,
        font,
        if dark_ink { OAK_950 } else { BRASS_700 },
    );
    // Corner screws.
    draw_screw(&painter, Pos2::new(rect.left() + 9.0, rect.center().y), 2.6);
    draw_screw(
        &painter,
        Pos2::new(rect.right() - 9.0, rect.center().y),
        2.6,
    );
}

/// A VU meter with amber backlight, ivory ticks and an oxblood needle.
/// `level` is 0..1; `active` animates a small live jitter.
pub fn draw_vu(
    painter: &egui::Painter,
    rect: Rect,
    level: f32,
    active: bool,
    time: f32,
    shimmer: bool,
) {
    let _ = shimmer;
    let radius = CornerRadius::same(3);
    painter.rect_filled(rect, radius, Color32::from_rgb(0x1B, 0x14, 0x0C));
    // Backlight glow: opaque warm bands (egui color spaces make low-alpha
    // amber composite far too bright, so layer solid dark ambers instead).
    for (inset, color) in [
        (1.0, Color32::from_rgb(0x20, 0x17, 0x0B)),
        (4.0, Color32::from_rgb(0x27, 0x1B, 0x0D)),
        (8.0, Color32::from_rgb(0x30, 0x21, 0x0F)),
    ] {
        let r = rect.shrink(inset);
        if r.width() > 2.0 && r.height() > 2.0 {
            painter.rect_filled(r, radius, color);
        }
    }
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 190)),
        egui::StrokeKind::Inside,
    );
    let pivot = Pos2::new(rect.center().x, rect.bottom() - 4.0);
    let needle_len = (rect.height() - 10.0).min(rect.width() * 0.42);
    let tick_r = needle_len * 0.9;
    // Scale ticks from -48° to +48° (0 = straight up).
    for i in 0..=16 {
        let deg = -48.0 + i as f32 * 6.0;
        let rad = deg.to_radians();
        let dir = Vec2::new(rad.sin(), -rad.cos());
        let major = i % 3 == 0;
        let inner = tick_r - if major { 5.0 } else { 3.0 };
        let color = if major {
            Color32::from_rgba_unmultiplied(0xED, 0xE4, 0xCE, 190)
        } else {
            Color32::from_rgba_unmultiplied(0xED, 0xE4, 0xCE, 105)
        };
        painter.line_segment(
            [pivot + dir * inner, pivot + dir * tick_r],
            Stroke::new(1.0_f32, color),
        );
    }
    // Red zone (last 3 ticks on the right).
    let red_start = 34.0f32.to_radians();
    let red_end = 48.0f32.to_radians();
    let mut pts = Vec::new();
    for step in 0..=6 {
        let t = step as f32 / 6.0;
        let rad = red_start + (red_end - red_start) * t;
        pts.push(pivot + Vec2::new(rad.sin(), -rad.cos()) * (tick_r - 5.5));
    }
    for step in (0..=6).rev() {
        let t = step as f32 / 6.0;
        let rad = red_start + (red_end - red_start) * t;
        pts.push(pivot + Vec2::new(rad.sin(), -rad.cos()) * (tick_r - 3.0));
    }
    painter.add(egui::Shape::convex_polygon(
        pts,
        Color32::from_rgba_unmultiplied(0xB2, 0x3A, 0x2C, 170),
        Stroke::NONE,
    ));
    // Needle.
    let wobble = if active {
        (time * 21.0).sin() * 0.015 + (time * 13.0).cos() * 0.01
    } else {
        0.0
    };
    let normalized = (level.clamp(0.0, 1.0) * 0.92 + 0.04 + wobble).clamp(0.0, 1.0);
    let deg = -48.0 + normalized * 96.0;
    let rad = deg.to_radians();
    let dir = Vec2::new(rad.sin(), -rad.cos());
    let tip = pivot + dir * (tick_r - 1.5);
    painter.line_segment(
        [pivot + Vec2::new(0.8, 0.8), tip + Vec2::new(0.8, 0.8)],
        Stroke::new(1.6_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 150)),
    );
    painter.line_segment([pivot, tip], Stroke::new(1.5_f32, OXBLOOD_500));
    painter.circle_filled(pivot, 2.3, BRASS_500);
    painter.circle_filled(pivot + Vec2::new(-0.4, -0.4), 0.9, BRASS_300);
    // Glass sheen: a single low-contrast diagonal highlight (premultiplied so
    // it stays subtle in egui's linear color space).
    let sheen = vec![
        rect.left_top() + Vec2::new(4.0, 2.0),
        rect.left_top() + Vec2::new(rect.width() * 0.34, 2.0),
        rect.left_top() + Vec2::new(rect.width() * 0.16, rect.height() * 0.55),
        rect.left_top() + Vec2::new(4.0, rect.height() * 0.55),
    ];
    painter.add(egui::Shape::convex_polygon(
        sheen,
        Color32::from_rgba_premultiplied(9, 9, 8, 0),
        Stroke::NONE,
    ));
    painter.text(
        Pos2::new(rect.left() + 5.0, rect.bottom() - 4.0),
        Align2::LEFT_BOTTOM,
        "VU",
        FontId::new(7.0, FontFamily::Name("label".into())),
        Color32::from_rgba_unmultiplied(0xB3, 0xA6, 0x8B, 150),
    );
}

/// One 7-segment digit inside `rect`.
#[allow(clippy::too_many_arguments)]
pub fn draw_seven_seg(
    painter: &egui::Painter,
    rect: Rect,
    digit: u8,
    lit: Color32,
    core: Color32,
    unlit: Color32,
    alpha: f32,
) {
    let segments: [bool; 7] = match digit {
        0 => [true, true, true, true, true, true, false],
        1 => [false, true, true, false, false, false, false],
        2 => [true, true, false, true, true, false, true],
        3 => [true, true, true, true, false, false, true],
        4 => [false, true, true, false, false, true, true],
        5 => [true, false, true, true, false, true, true],
        6 => [true, false, true, true, true, true, true],
        7 => [true, true, true, false, false, false, false],
        8 => [true; 7],
        9 => [true, true, true, true, false, true, true],
        _ => [false; 7],
    };
    let w = rect.width();
    let h = rect.height();
    let t = (w * 0.2).clamp(1.6, 3.0);
    let gap = t * 0.35;
    let seg_rects = [
        // a top horizontal
        Rect::from_min_max(
            Pos2::new(rect.left() + t * 0.55, rect.top()),
            Pos2::new(rect.right() - t * 0.55, rect.top() + t),
        ),
        // b top-right vertical
        Rect::from_min_max(
            Pos2::new(rect.right() - t, rect.top() + t * 0.5 + gap * 0.5),
            Pos2::new(rect.right(), rect.center().y - gap * 0.5),
        ),
        // c bottom-right vertical
        Rect::from_min_max(
            Pos2::new(rect.right() - t, rect.center().y + gap * 0.5),
            Pos2::new(rect.right(), rect.bottom() - t * 0.5 - gap * 0.5),
        ),
        // d bottom horizontal
        Rect::from_min_max(
            Pos2::new(rect.left() + t * 0.55, rect.bottom() - t),
            Pos2::new(rect.right() - t * 0.55, rect.bottom()),
        ),
        // e bottom-left vertical
        Rect::from_min_max(
            Pos2::new(rect.left(), rect.center().y + gap * 0.5),
            Pos2::new(rect.left() + t, rect.bottom() - t * 0.5 - gap * 0.5),
        ),
        // f top-left vertical
        Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + t * 0.5 + gap * 0.5),
            Pos2::new(rect.left() + t, rect.center().y - gap * 0.5),
        ),
        // g middle horizontal
        Rect::from_min_max(
            Pos2::new(rect.left() + t * 0.55, rect.center().y - t * 0.5),
            Pos2::new(rect.right() - t * 0.55, rect.center().y + t * 0.5),
        ),
    ];
    let _ = h;
    for (index, seg) in seg_rects.iter().enumerate() {
        let base = if segments[index] {
            Color32::from_rgba_unmultiplied(lit.r(), lit.g(), lit.b(), (alpha * 255.0) as u8)
        } else {
            unlit
        };
        painter.rect_filled(*seg, CornerRadius::same(1), base);
        if segments[index] {
            let core_color = Color32::from_rgba_unmultiplied(
                core.r(),
                core.g(),
                core.b(),
                (alpha * 200.0) as u8,
            );
            if index == 0 || index == 3 || index == 6 {
                let stripe = Rect::from_center_size(
                    seg.center(),
                    Vec2::new((seg.width() - 3.0).max(1.0), 1.0),
                );
                painter.rect_filled(stripe, CornerRadius::ZERO, core_color);
            } else {
                let stripe = Rect::from_center_size(
                    seg.center(),
                    Vec2::new(1.0, (seg.height() - 2.0).max(1.0)),
                );
                painter.rect_filled(stripe, CornerRadius::ZERO, core_color);
            }
        }
    }
}

/// Draw the tape counter (`MM:SS` or `HH:MM:SS` with `show_hours`) starting at
/// `origin`; returns the total width used.
pub fn draw_time_counter(
    painter: &egui::Painter,
    origin: Pos2,
    elapsed: Duration,
    show_hours: bool,
    digit_w: f32,
    digit_h: f32,
    alpha: f32,
) -> f32 {
    let total_secs = elapsed.as_secs();
    let (hours, minutes, seconds) = if show_hours {
        (total_secs / 3600, (total_secs / 60) % 60, total_secs % 60)
    } else {
        (0, (total_secs / 60) % 100, total_secs % 60)
    };
    let groups: Vec<(u8, u8)> = if show_hours {
        vec![
            ((hours / 10) as u8, (hours % 10) as u8),
            ((minutes / 10) as u8, (minutes % 10) as u8),
            ((seconds / 10) as u8, (seconds % 10) as u8),
        ]
    } else {
        vec![
            ((minutes / 10) as u8, (minutes % 10) as u8),
            ((seconds / 10) as u8, (seconds % 10) as u8),
        ]
    };
    let gap = 1.5;
    let colon_w = 5.0;
    let mut x = origin.x;
    let unlit = Color32::from_rgba_unmultiplied(0x3A, 0x24, 0x08, 150);
    for (gi, (a, b)) in groups.iter().enumerate() {
        if gi > 0 {
            // Colon dots.
            let cx = x + colon_w * 0.5 - 1.0;
            painter.circle_filled(
                Pos2::new(cx, origin.y + digit_h * 0.32),
                1.1,
                Color32::from_rgba_unmultiplied(0xF2, 0xA3, 0x3C, (alpha * 220.0) as u8),
            );
            painter.circle_filled(
                Pos2::new(cx, origin.y + digit_h * 0.7),
                1.1,
                Color32::from_rgba_unmultiplied(0xF2, 0xA3, 0x3C, (alpha * 220.0) as u8),
            );
            x += colon_w;
        }
        for digit in [*a, *b] {
            let rect = Rect::from_min_size(Pos2::new(x, origin.y), Vec2::new(digit_w, digit_h));
            draw_seven_seg(painter, rect, digit, AMBER_500, AMBER_300, unlit, alpha);
            x += digit_w + gap;
        }
    }
    x - origin.x - gap
}

/// Bakelite transport key with hover brass rim and 1px press travel.
/// `glyph`: "stop", "cancel", "rec", or a text label.
pub fn transport_key(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    glyph: &str,
    caption: &str,
    tone: KeyTone,
    enabled: bool,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered() && enabled;
    let pressed = resp.is_pointer_button_down_on() && enabled;
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
    let (face, rim, glyph_color) = match tone {
        KeyTone::Danger => (
            OXBLOOD_700,
            OXBLOOD_300,
            Color32::from_rgb(0xF3, 0xD9, 0xC8),
        ),
        KeyTone::Stop => (Color32::from_rgb(0x24, 0x1C, 0x15), BRASS_300, IVORY_100),
    };
    let dim = if enabled { 1.0 } else { 0.45 };
    let move_y = if pressed { 1.0 } else { 0.0 };
    // Bottom shadow thickness shrinks when pressed.
    let shadow = if pressed { 1.0 } else { 2.0 };
    painter.rect_filled(
        rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(10, 7, 5, (255.0 * dim) as u8),
    );
    let face_rect = Rect::from_min_max(
        Pos2::new(rect.left() + move_y * 0.0, rect.top() + move_y - (0.0)),
        Pos2::new(rect.right(), rect.bottom() - shadow + move_y * 0.0),
    );
    let face_rect = face_rect.translate(Vec2::new(0.0, 0.0));
    let face_fill =
        Color32::from_rgba_unmultiplied(face.r(), face.g(), face.b(), (255.0 * dim) as u8);
    painter.rect_filled(face_rect, CornerRadius::same(2), face_fill);
    // Top highlight / bottom dark bevel.
    painter.line_segment(
        [
            Pos2::new(face_rect.left() + 2.0, face_rect.top() + 1.0),
            Pos2::new(face_rect.right() - 2.0, face_rect.top() + 1.0),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(0x4C, 0x3A, 0x2A, (255.0 * dim) as u8),
        ),
    );
    if hovered {
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, BRASS_300),
            egui::StrokeKind::Inside,
        );
    } else if !pressed {
        painter.rect_stroke(
            face_rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, rim.gamma_multiply(0.55 * dim)),
            egui::StrokeKind::Inside,
        );
    }
    let center = face_rect.center() + Vec2::new(0.0, -1.5 + if pressed { 1.0 } else { 0.0 });
    let glyph_color = Color32::from_rgba_unmultiplied(
        glyph_color.r(),
        glyph_color.g(),
        glyph_color.b(),
        (255.0 * dim) as u8,
    );
    match glyph {
        "stop" => {
            // Square = stop/confirm. Larger when no caption.
            let size = if caption.is_empty() { 10.0 } else { 8.0 };
            let y = if caption.is_empty() {
                center.y
            } else {
                center.y - 4.0
            };
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(center.x, y), Vec2::splat(size)),
                CornerRadius::same(1),
                glyph_color,
            );
        }
        "cancel" => {
            let size = if caption.is_empty() { 5.2 } else { 4.2 };
            let y = if caption.is_empty() {
                center.y
            } else {
                center.y - 4.0
            };
            let c = Pos2::new(center.x, y);
            let stroke = Stroke::new(1.8_f32, glyph_color);
            painter.line_segment(
                [c + Vec2::new(-size, -size), c + Vec2::new(size, size)],
                stroke,
            );
            painter.line_segment(
                [c + Vec2::new(-size, size), c + Vec2::new(size, -size)],
                stroke,
            );
        }
        other => {
            let font = FontId::new(
                if caption.is_empty() { 10.0 } else { 11.0 },
                FontFamily::Name("label".into()),
            );
            painter.text(
                Pos2::new(
                    center.x,
                    center.y - if caption.is_empty() { 0.0 } else { 3.0 },
                ),
                Align2::CENTER_CENTER,
                other,
                font,
                glyph_color,
            );
        }
    }
    if !caption.is_empty() {
        painter.text(
            Pos2::new(center.x, face_rect.bottom() - 5.5),
            Align2::CENTER_CENTER,
            caption,
            FontId::new(6.0, FontFamily::Name("label".into())),
            Color32::from_rgba_unmultiplied(0xB3, 0xA6, 0x8B, (230.0 * dim) as u8),
        );
    }
    resp
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyTone {
    Danger,
    Stop,
}

/// Small toggle key (RAW) drawn as a recessed bakelite switch.
pub fn small_toggle_key(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    label: &str,
    on: bool,
    enabled: bool,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
    let dim = if enabled { 1.0 } else { 0.45 };
    painter.rect_filled(
        rect,
        CornerRadius::same(2),
        Color32::from_rgb(0x0D, 0x0A, 0x07),
    );
    if on {
        painter.rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(0xF2, 0xA3, 0x3C, 46),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(
            1.0_f32,
            if on {
                AMBER_500
            } else if resp.hovered() {
                BRASS_500
            } else {
                BRASS_700
            },
        ),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(7.0, FontFamily::Name("label".into())),
        Color32::from_rgba_unmultiplied(
            if on { 0xFF } else { 0xB3 },
            if on { 0xC9 } else { 0xA6 },
            if on { 0x6B } else { 0x8B },
            (255.0 * dim) as u8,
        ),
    );
    resp
}

/// Hands-free rocker: a recessed slot with a sliding brass thumb.
pub fn hands_free_rocker(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    locked: bool,
    enabled: bool,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
    let dim = if enabled { 1.0 } else { 0.45 };
    painter.rect_filled(
        rect,
        CornerRadius::same(2),
        Color32::from_rgb(0x0D, 0x0A, 0x07),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, if resp.hovered() { BRASS_500 } else { BRASS_700 }),
        egui::StrokeKind::Inside,
    );
    let thumb_w = 20.0;
    let thumb_x = if locked {
        rect.right() - thumb_w - 2.0
    } else {
        rect.left() + 2.0
    };
    let thumb = Rect::from_min_size(
        Pos2::new(thumb_x, rect.top() + 2.0),
        Vec2::new(thumb_w, rect.height() - 4.0),
    );
    painter.rect_filled(
        thumb,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(
            if locked { 0xF2 } else { 0x6B },
            if locked { 0xA3 } else { 0x53 },
            if locked { 0x3C } else { 0x27 },
            (255.0 * dim) as u8,
        ),
    );
    for i in 0..3 {
        let x = thumb.left() + 5.0 + i as f32 * 4.0;
        painter.line_segment(
            [
                Pos2::new(x, thumb.top() + 3.0),
                Pos2::new(x, thumb.bottom() - 3.0),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0x0D, 0x0A, 0x07, 150),
            ),
        );
    }
    let base_x = if locked {
        rect.left() + 22.0
    } else {
        rect.right() - 22.0
    };
    painter.text(
        Pos2::new(base_x, rect.center().y),
        Align2::CENTER_CENTER,
        "FREE",
        FontId::new(6.5, FontFamily::Name("label".into())),
        Color32::from_rgba_unmultiplied(
            if locked { 0xFF } else { 0x7E },
            if locked { 0xC9 } else { 0x73 },
            if locked { 0x6B } else { 0x5F },
            (255.0 * dim) as u8,
        ),
    );
    resp
}

/// Fit text into `max_width` keeping the tail (newest words) and adding a
/// leading ellipsis when it overflows.
pub fn fit_tail(
    painter: &egui::Painter,
    font: &FontId,
    color: Color32,
    text: &str,
    max_width: f32,
) -> String {
    let _ = (painter, color);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let full_w = painter
        .layout_no_wrap(trimmed.to_owned(), font.clone(), color)
        .size()
        .x;
    if full_w <= max_width {
        return trimmed.to_owned();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        let candidate: String = std::iter::once('…')
            .chain(chars[mid..].iter().copied())
            .collect();
        let w = painter
            .layout_no_wrap(candidate.clone(), font.clone(), color)
            .size()
            .x;
        if w <= max_width {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    std::iter::once('…')
        .chain(chars[lo.min(chars.len())..].iter().copied())
        .collect()
}

/// Brass toggle switch used across Settings/Labs (34×16, thumb with knurls).
pub fn brass_toggle(ui: &mut Ui, value: &mut bool) -> egui::Response {
    let desired = Vec2::new(34.0, 16.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *value);
    let painter = ui.painter().with_clip_rect(rect.expand(2.0));
    painter.rect_filled(
        rect,
        CornerRadius::same(3),
        Color32::from_rgb(0x0D, 0x0A, 0x07),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, if resp.hovered() { BRASS_500 } else { BRASS_700 }),
        egui::StrokeKind::Inside,
    );
    let thumb_w = 15.0;
    let x = egui::lerp((rect.left() + 1.0)..=(rect.right() - thumb_w - 1.0), t);
    let thumb = Rect::from_min_size(
        Pos2::new(x, rect.top() + 1.0),
        Vec2::new(thumb_w, rect.height() - 2.0),
    );
    painter.rect_filled(
        thumb,
        CornerRadius::same(2),
        if *value {
            BRASS_500
        } else {
            Color32::from_rgb(0x5E, 0x4B, 0x2A)
        },
    );
    for i in 0..3 {
        let lx = thumb.left() + 4.0 + i as f32 * 3.5;
        painter.line_segment(
            [
                Pos2::new(lx, thumb.top() + 2.5),
                Pos2::new(lx, thumb.bottom() - 2.5),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 110)),
        );
    }
    if *value {
        let underline = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.bottom() + 1.5),
            Vec2::new(rect.width() - 2.0, 1.0),
        );
        painter.rect_filled(underline, CornerRadius::ZERO, AMBER_500);
    }
    resp
}

/// Large brass knob (270° sweep). Drag vertically to change `value` (0..1).
pub fn brass_knob(ui: &mut Ui, diameter: f32, value: &mut f32, label: &str) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    if resp.dragged() {
        let delta = -resp.drag_delta().y / 140.0;
        *value = (*value + delta).clamp(0.0, 1.0);
        resp.mark_changed();
    }
    let center = rect.center();
    let r = diameter * 0.5 - 6.0;
    let painter = ui.painter().with_clip_rect(rect.expand(4.0));
    // Tick ring every 9° over a 270° sweep (-135°..+135° from top).
    for i in 0..=30 {
        let angle = (-135.0 + i as f32 * 9.0).to_radians();
        let dir = Vec2::new(angle.sin(), -angle.cos());
        let major = i % 3 == 0;
        let inner = r + if major { 1.5 } else { 3.0 };
        let outer = r + 5.0;
        painter.line_segment(
            [center + dir * inner, center + dir * outer],
            Stroke::new(
                1.0_f32,
                if major {
                    IVORY_400
                } else {
                    Color32::from_rgba_unmultiplied(0x7E, 0x73, 0x5F, 170)
                },
            ),
        );
    }
    // Knob body.
    painter.circle_filled(
        center + Vec2::new(0.0, 2.0),
        r + 1.5,
        Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    );
    painter.circle_filled(center, r, BRASS_700);
    painter.circle_filled(center, r * 0.92, BRASS_500);
    painter.circle_stroke(
        center,
        r * 0.92,
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(0x4A, 0x38, 0x1A, 200),
        ),
    );
    painter.circle_filled(
        center + Vec2::new(-r * 0.25, -r * 0.28),
        r * 0.48,
        Color32::from_rgba_unmultiplied(0xD9, 0xBC, 0x7A, 60),
    );
    painter.circle_filled(center, r * 0.2, BRASS_300);
    let angle = (-135.0 + value.clamp(0.0, 1.0) * 270.0).to_radians();
    let dir = Vec2::new(angle.sin(), -angle.cos());
    painter.line_segment(
        [center + dir * (r * 0.25), center + dir * (r * 0.86)],
        Stroke::new(2.2_f32, OAK_950),
    );
    let label_pos = Pos2::new(center.x, rect.bottom() - 1.0);
    painter.text(
        label_pos,
        Align2::CENTER_BOTTOM,
        label,
        FontId::new(7.5, FontFamily::Name("label".into())),
        IVORY_600,
    );
    resp
}

/// Large oxblood REC key for the Dictate hero (64px circle).
pub fn record_key(ui: &mut Ui, diameter: f32, recording: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(rect.expand(6.0));
    let center = rect.center();
    let r = diameter * 0.5 - 5.0;
    painter.circle_filled(
        center + Vec2::new(0.0, 3.0),
        r + 1.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 160),
    );
    painter.circle_filled(center, r, OXBLOOD_700);
    painter.circle_filled(
        center,
        r * 0.9,
        if resp.hovered() {
            OXBLOOD_300
        } else {
            OXBLOOD_500
        },
    );
    painter.circle_stroke(center, r * 0.9, Stroke::new(1.5_f32, BRASS_500));
    painter.circle_stroke(
        center,
        r * 0.74,
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(0xF5, 0xCE, 0x7A, 60),
        ),
    );
    if recording {
        painter.rect_filled(
            Rect::from_center_size(center, Vec2::splat(r * 0.62)),
            CornerRadius::same(1),
            IVORY_100,
        );
    } else {
        painter.circle_filled(center, r * 0.38, Color32::from_rgb(0xE8, 0xB4, 0x8F));
        painter.circle_filled(
            center + Vec2::new(-r * 0.1, -r * 0.12),
            r * 0.14,
            Color32::from_rgba_unmultiplied(255, 240, 220, 130),
        );
    }
    painter.text(
        Pos2::new(center.x, rect.bottom() - 1.0),
        Align2::CENTER_BOTTOM,
        if recording { "STOP" } else { "REC" },
        FontId::new(7.5, FontFamily::Name("label".into())),
        IVORY_400,
    );
    resp
}

// --- Floating HUD -----------------------------------------------------------

/// Snapshot of everything the HUD needs (avoids borrowing the app inside the
/// immediate viewport closure).
pub struct HudModel {
    pub recording: bool,
    pub transcribing: bool,
    pub meeting: bool,
    pub locked: bool,
    pub raw_mode: bool,
    pub elapsed: Duration,
    pub level: f32,
    pub live_tail: String,
    pub busy: String,
    pub classic: bool,
    pub position: berlivo_core::settings::IndicatorPosition,
    pub geometry: Option<(f32, f32, f32, f32)>,
    /// Dark oak theme (secondary); false = light "Got Wood?" wood kit.
    pub dark: bool,
}

const HUD_W: f32 = 460.0;
const HUD_H: f32 = 92.0;
const CLASSIC_W: f32 = 300.0;
const CLASSIC_H: f32 = 44.0;

/// Render the floating tape-deck HUD in its own transparent instant viewport.
pub fn render_hud(
    ctx: &egui::Context,
    art: &RadioArt,
    model: HudModel,
    cmd_tx: &Sender<AppCommand>,
) {
    let width = if model.classic { CLASSIC_W } else { HUD_W };
    let height = if model.classic { CLASSIC_H } else { HUD_H };
    let mut builder = egui::ViewportBuilder::default()
        .with_title("Berlivo HUD")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_mouse_passthrough(false)
        .with_active(false)
        .with_inner_size([width, height]);
    if let Some((left, top, work_w, work_h)) = model.geometry {
        let x = left + ((work_w - width) * 0.5).max(0.0);
        let y = match model.position {
            berlivo_core::settings::IndicatorPosition::Bottom => top + work_h - height - 34.0,
            _ => top + 14.0,
        };
        builder = builder.with_position([x, y]);
    }
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("berlivo-hud"),
        builder,
        |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                return;
            }
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
            if focused {
                let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
                let confirm = ctx
                    .input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
                if esc {
                    let _ = cmd_tx.send(AppCommand::Hud(HudAction::Cancel));
                } else if confirm {
                    let _ = cmd_tx.send(AppCommand::Hud(HudAction::Stop));
                }
            }
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(Margin::same(0)),
                )
                .show(ctx, |ui| {
                    let screen = ui.max_rect();
                    let shell = Rect::from_min_size(screen.min, Vec2::new(width, height));
                    let painter = ui.painter().with_clip_rect(shell.expand(2.0));
                    let time = ctx.input(|i| i.time) as f32;
                    if model.classic {
                        if model.dark {
                            draw_classic_hud(ui, &painter, art, shell, &model, cmd_tx, time);
                        } else {
                            super::wood::draw_classic_hud_light(
                                ui, &painter, art, shell, &model, cmd_tx, time,
                            );
                        }
                    } else if model.dark {
                        draw_tape_hud(ui, &painter, art, shell, &model, cmd_tx, time);
                    } else {
                        super::wood::draw_tape_hud_light(
                            ui, &painter, art, shell, &model, cmd_tx, time,
                        );
                    }
                });
            ctx.request_repaint_after(Duration::from_millis(33));
        },
    );
}

fn draw_tape_hud(
    ui: &mut Ui,
    painter: &egui::Painter,
    art: &RadioArt,
    shell: Rect,
    model: &HudModel,
    cmd_tx: &Sender<AppCommand>,
    time: f32,
) {
    let recording = model.recording;
    let processing = model.transcribing;
    let meeting = model.meeting;
    let active = recording || meeting;

    // Outer shadow line + dark oak frame.
    painter.rect_filled(shell, CornerRadius::same(6), OAK_950);
    let wood_rect = shell.shrink(2.0);
    paint_wood(painter, art, wood_rect, Color32::WHITE);
    painter.image(
        art.grunge.id(),
        wood_rect,
        tile_uv(wood_rect, 160.0),
        Color32::from_white_alpha(26),
    );
    painter.rect_stroke(
        shell,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 220)),
        egui::StrokeKind::Inside,
    );
    // Inner bezel highlight.
    painter.rect_stroke(
        wood_rect,
        CornerRadius::same(4),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(0xD9, 0xBC, 0x7A, 34),
        ),
        egui::StrokeKind::Inside,
    );

    // Faceplate inset (6,6,448,80).
    let origin = shell.min;
    let face = Rect::from_min_size(origin + Vec2::new(6.0, 6.0), Vec2::new(448.0, 80.0));
    paint_faceplate(painter, face, 4, Color32::from_rgb(0x17, 0x13, 0x10));
    if recording {
        let pulse = 0.10 + 0.05 * (time * 5.2).sin().abs();
        painter.rect_stroke(
            shell,
            CornerRadius::same(6),
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0xF2, 0xA3, 0x3C, (pulse * 255.0) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }
    // A few faint scratches on the faceplate chrome (never behind body text).
    for (index, (y, x0, len)) in [
        (6.0f32, 180.0f32, 48.0f32),
        (74.0, 220.0, 70.0),
        (40.0, 330.0, 34.0),
    ]
    .into_iter()
    .enumerate()
    {
        let shade = if index % 2 == 0 { 22u8 } else { 14u8 };
        painter.line_segment(
            [
                origin + Vec2::new(x0, y),
                origin + Vec2::new(x0 + len, y + if index == 1 { -1.0 } else { 0.5 }),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_premultiplied(shade + 14, shade + 8, shade, 255),
            ),
        );
    }
    // Screws r=3 at (12,12) (448,12) (12,80) (448,80).
    for (sx, sy) in [(12.0, 12.0), (448.0, 12.0), (12.0, 80.0), (448.0, 80.0)] {
        draw_screw(painter, origin + Vec2::new(sx, sy), 3.0);
    }

    // VU glass (14,14,96,38) + LEVEL label at (14,54).
    let vu_rect = Rect::from_min_size(origin + Vec2::new(14.0, 14.0), Vec2::new(96.0, 38.0));
    let vu_level = if active {
        model.level.clamp(0.0, 1.0)
    } else if processing {
        0.02
    } else {
        0.04
    };
    draw_vu(painter, vu_rect, vu_level, active, time, false);
    painter.text(
        origin + Vec2::new(14.0, 54.0),
        Align2::LEFT_TOP,
        "LEVEL",
        FontId::new(7.0, FontFamily::Name("label".into())),
        IVORY_600,
    );

    // REC lamp at (126,22) r=4 + halo, then the counter at x=136.
    let lamp = origin + Vec2::new(126.0, 22.0);
    let (lamp_color, pulse) = if processing {
        (PATINA_500, 1.0)
    } else if recording || meeting {
        let p = 0.72 + 0.28 * (time * 5.2).sin().abs();
        (if meeting { OXBLOOD_300 } else { AMBER_500 }, p)
    } else {
        (IVORY_600, 0.5)
    };
    if active {
        painter.circle_filled(
            lamp,
            8.0,
            Color32::from_rgba_unmultiplied(
                lamp_color.r(),
                lamp_color.g(),
                lamp_color.b(),
                (18.0 * pulse) as u8,
            ),
        );
        painter.circle_filled(
            lamp,
            6.0,
            Color32::from_rgba_unmultiplied(
                lamp_color.r(),
                lamp_color.g(),
                lamp_color.b(),
                (32.0 * pulse) as u8,
            ),
        );
    }
    painter.circle_filled(
        lamp,
        4.0,
        Color32::from_rgba_unmultiplied(
            lamp_color.r(),
            lamp_color.g(),
            lamp_color.b(),
            (255.0 * pulse) as u8,
        ),
    );
    let digits_alpha = if active || processing { 1.0 } else { 0.55 };
    let (digit_w, digit_h) = if meeting { (9.0, 19.0) } else { (11.0, 20.0) };
    draw_time_counter(
        painter,
        origin + Vec2::new(136.0, 12.0),
        model.elapsed,
        meeting,
        digit_w,
        digit_h,
        digits_alpha,
    );

    // State line at (124,36): REC / FREE / PROC / MEET + ellipsis.
    let (state_text, state_color) = if meeting {
        ("MEET", OXBLOOD_300)
    } else if processing {
        ("PROC", PATINA_500)
    } else if recording && model.locked {
        ("FREE", AMBER_500)
    } else if recording {
        ("REC", AMBER_500)
    } else {
        ("IDLE", IVORY_600)
    };
    let state_pos = origin + Vec2::new(124.0, 36.0);
    painter.text(
        state_pos,
        Align2::LEFT_TOP,
        state_text,
        FontId::new(9.0, FontFamily::Name("label".into())),
        state_color,
    );
    let state_w = 9.0 * state_text.len() as f32 * 0.72 + 6.0;
    if processing {
        for i in 0..3 {
            let phase = ((time * 2.5) - i as f32 * 0.22).rem_euclid(1.0);
            let a = (1.0 - (phase * 2.0 - 1.0).abs()).clamp(0.2, 1.0);
            painter.circle_filled(
                Pos2::new(
                    state_pos.x + state_w + 2.0 + i as f32 * 6.0,
                    state_pos.y + 4.5,
                ),
                1.6,
                Color32::from_rgba_unmultiplied(0x4E, 0x6A, 0x5C, (255.0 * a) as u8),
            );
        }
    }

    // Waveform (212,20,120,18): 24 mirrored bars, 3px wide, 2px gap.
    let wave_origin = origin + Vec2::new(212.0, 20.0);
    let wave_center_y = wave_origin.y + 9.0;
    let level_gain = if active {
        (0.28 + model.level * 1.5).clamp(0.3, 1.6)
    } else {
        0.12
    };
    for i in 0..24usize {
        let phase = i as f32 * 0.73;
        let n = hash2(i as i32, (time * 6.0) as i32, 41);
        let n2 = hash2(i as i32, ((time * 6.0).floor() - 1.0) as i32, 43);
        let shape = 0.35
            + 0.65
                * ((phase + time * (if processing { 1.3 } else { 2.2 }))
                    .sin()
                    .abs());
        let env = 0.55 + 0.45 * ((i as f32 / 23.0) * std::f32::consts::PI).sin();
        let amp = if processing {
            1.2 + 1.3 * shape
        } else if active {
            (1.5 + 16.0 * level_gain * shape * (0.45 + 0.55 * n)) * env
        } else {
            1.0 + n2 * 1.5
        }
        .clamp(1.0, 18.0)
            * 0.5;
        let x = wave_origin.x + i as f32 * 5.0 + 1.5;
        let alpha = if processing {
            0.35
        } else if active {
            0.85
        } else {
            0.35
        };
        let color = Color32::from_rgba_unmultiplied(
            AMBER_500.r(),
            AMBER_500.g(),
            AMBER_500.b(),
            (alpha * 255.0) as u8,
        );
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x - 1.5, wave_center_y - amp),
                Pos2::new(x + 1.5, wave_center_y + amp),
            ),
            CornerRadius::same(1),
            color,
        );
        if active {
            // Ivory peak cap at the top and bottom.
            let cap = Color32::from_rgba_unmultiplied(0xED, 0xE4, 0xCE, 130);
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x - 1.5, wave_center_y - amp), Vec2::new(3.0, 1.0)),
                CornerRadius::ZERO,
                cap,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x - 1.5, wave_center_y + amp - 1.0),
                    Vec2::new(3.0, 1.0),
                ),
                CornerRadius::ZERO,
                cap,
            );
        }
    }

    // Live transcript tail (124,54,204,17).
    let live_rect = Rect::from_min_size(origin + Vec2::new(124.0, 53.0), Vec2::new(204.0, 18.0));
    let live_font = FontId::new(12.5, FontFamily::Name("serif".into()));
    let live_color = if processing {
        Color32::from_rgba_unmultiplied(0xED, 0xE4, 0xCE, 200)
    } else if active {
        Color32::from_rgba_unmultiplied(0xED, 0xE4, 0xCE, 235)
    } else {
        Color32::from_rgba_unmultiplied(0xB3, 0xA6, 0x8B, 200)
    };
    let text_source = if model.live_tail.trim().is_empty() {
        if processing {
            model.busy.as_str()
        } else if active {
            "listening…"
        } else {
            ""
        }
    } else {
        model.live_tail.trim()
    };
    let fitted = fit_tail(
        painter,
        &live_font,
        live_color,
        text_source,
        live_rect.width() - 8.0,
    );
    painter.text(
        Pos2::new(live_rect.left(), live_rect.center().y),
        Align2::LEFT_CENTER,
        &fitted,
        live_font.clone(),
        live_color,
    );
    if recording {
        // Blinking caret after the text.
        let blink = (time * 2.0).fract() < 0.53;
        if blink {
            let text_w = painter
                .layout_no_wrap(fitted.clone(), live_font, live_color)
                .size()
                .x;
            let caret_x = (live_rect.left() + text_w + 2.0).min(live_rect.right() - 1.0);
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(caret_x, live_rect.top() + 2.0),
                    Vec2::new(2.0, 14.0),
                ),
                CornerRadius::ZERO,
                OXBLOOD_300,
            );
        }
    }

    // Transport keys: Stop 32×30 at (368,14), Cancel 32×30 at (404,14).
    let stop_rect = Rect::from_min_size(origin + Vec2::new(368.0, 14.0), Vec2::new(32.0, 30.0));
    let cancel_rect = Rect::from_min_size(origin + Vec2::new(404.0, 14.0), Vec2::new(32.0, 30.0));
    let stop_enabled = !processing;
    let stop_resp = transport_key(
        ui,
        stop_rect,
        ui.id().with("hud-stop"),
        "stop",
        "STOP",
        KeyTone::Stop,
        stop_enabled,
    );
    if stop_resp.clicked() && stop_enabled {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Stop));
    }
    let cancel_resp = transport_key(
        ui,
        cancel_rect,
        ui.id().with("hud-cancel"),
        "cancel",
        "CANCEL",
        KeyTone::Danger,
        true,
    );
    if cancel_resp.clicked() {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Cancel));
    }

    // Hands-free rocker 68×14 at (368,52) and RAW key at (334,51,28,15).
    let rocker_rect = Rect::from_min_size(origin + Vec2::new(368.0, 51.0), Vec2::new(68.0, 15.0));
    let rocker = hands_free_rocker(
        ui,
        rocker_rect,
        ui.id().with("hud-rocker"),
        model.locked,
        recording,
    );
    if rocker.clicked() && recording {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::ToggleLock));
    }
    let raw_rect = Rect::from_min_size(origin + Vec2::new(334.0, 51.0), Vec2::new(28.0, 15.0));
    let raw = small_toggle_key(
        ui,
        raw_rect,
        ui.id().with("hud-raw"),
        "RAW",
        model.raw_mode,
        recording,
    );
    if raw.clicked() && recording {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::ToggleRaw));
    }

    // Processing bar: indeterminate amber line near the bottom of the faceplate.
    if processing {
        let track = Rect::from_min_size(origin + Vec2::new(120.0, 82.0), Vec2::new(220.0, 2.0));
        painter.rect_filled(
            track,
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(0x3A, 0x24, 0x08, 170),
        );
        let w = 54.0;
        let travel = (track.width() - w).max(1.0);
        let t = (time * 0.65).fract();
        let bar = Rect::from_min_size(
            Pos2::new(track.left() + travel * t, track.top()),
            Vec2::new(w, 2.0),
        );
        painter.rect_filled(bar, CornerRadius::same(1), AMBER_500);
    }
}

fn draw_classic_hud(
    ui: &mut Ui,
    painter: &egui::Painter,
    art: &RadioArt,
    shell: Rect,
    model: &HudModel,
    cmd_tx: &Sender<AppCommand>,
    time: f32,
) {
    let origin = shell.min;
    let active = model.recording || model.meeting;
    painter.rect_filled(shell, CornerRadius::same(5), OAK_950);
    let wood = shell.shrink(2.0);
    paint_wood(painter, art, wood, Color32::WHITE);
    painter.image(
        art.grunge.id(),
        wood,
        tile_uv(wood, 140.0),
        Color32::from_white_alpha(45),
    );
    let face = shell.shrink(5.0);
    paint_faceplate(painter, face, 3, Color32::from_rgb(0x17, 0x13, 0x10));
    // State dot.
    let color = if model.transcribing {
        PATINA_500
    } else if model.meeting {
        OXBLOOD_300
    } else if model.recording {
        AMBER_500
    } else {
        IVORY_600
    };
    let pulse = if active {
        0.72 + 0.28 * (time * 5.2).sin().abs()
    } else {
        0.6
    };
    painter.circle_filled(
        origin + Vec2::new(16.0, 22.0),
        4.0,
        color.gamma_multiply(pulse),
    );
    painter.text(
        origin + Vec2::new(28.0, 22.0),
        Align2::LEFT_CENTER,
        if model.meeting {
            "MEET"
        } else if model.transcribing {
            "PROC"
        } else if model.recording && model.locked {
            "FREE"
        } else if model.recording {
            "REC"
        } else {
            "IDLE"
        },
        FontId::new(9.0, FontFamily::Name("label".into())),
        if active { IVORY_100 } else { IVORY_400 },
    );
    draw_time_counter(
        painter,
        origin + Vec2::new(72.0, 12.0),
        model.elapsed,
        model.meeting,
        if model.meeting { 8.0 } else { 10.0 },
        20.0,
        if active || model.transcribing {
            1.0
        } else {
            0.55
        },
    );
    // Tiny waveform.
    for i in 0..12usize {
        let n = hash2(i as i32, (time * 6.0) as i32, 53);
        let amp = if active {
            (2.0 + 13.0 * (0.3 + model.level) * n).clamp(2.0, 16.0) * 0.5
        } else {
            1.5
        };
        let x = origin.x + 160.0 + i as f32 * 4.5;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x, 22.0 - amp), Pos2::new(x + 2.5, 22.0 + amp)),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(0xF2, 0xA3, 0x3C, if active { 210 } else { 90 }),
        );
    }
    let stop_rect = Rect::from_min_size(origin + Vec2::new(266.0, 10.0), Vec2::new(26.0, 24.0));
    let stop = transport_key(
        ui,
        stop_rect,
        ui.id().with("hud-classic-stop"),
        "stop",
        "",
        KeyTone::Stop,
        !model.transcribing,
    );
    if stop.clicked() && !model.transcribing {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Stop));
    }
}
