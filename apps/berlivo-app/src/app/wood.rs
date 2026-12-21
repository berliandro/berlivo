//! Berlivo's carved dark-walnut UI kit drawn in egui.
//!
//! Three seamless walnut textures (one calm cabinet-plank wall and two
//! un-planked slabs) are generated once from pure math at startup and cached
//! as GPU textures; every frame only tiles the cached handle. Raised parts get
//! a 1px chamfer highlight plus a drop shadow, sunken parts a dark inner
//! top/left shadow plus a light bottom/right rim. Brass trim is a three-stop
//! gradient with a bright top glint. All of it is vector shapes and procedural
//! pixels: zero image assets.

use std::ops::RangeInclusive;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::time::Duration;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Key, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureId, TextureOptions, TextureWrapMode,
    Ui, Vec2,
};

use super::radio::{draw_seven_seg, fit_tail, HudModel, KeyTone, RadioArt};
use crate::messages::{AppCommand, HudAction};

// --- Design tokens ----------------------------------------------------------

pub const VOID_DEEP: Color32 = Color32::from_rgb(0x07, 0x04, 0x03);
pub const PLANK_SEAM: Color32 = Color32::from_rgb(0x0D, 0x07, 0x05);
pub const WELL_BG: Color32 = Color32::from_rgb(0x11, 0x0B, 0x07);
pub const SIDEBAR_DARK: Color32 = Color32::from_rgb(0x18, 0x10, 0x0B);
pub const WALNUT_DARK: Color32 = Color32::from_rgb(0x20, 0x14, 0x0D);
pub const WALNUT_MID: Color32 = Color32::from_rgb(0x34, 0x21, 0x16);
pub const WALNUT_WARM: Color32 = Color32::from_rgb(0x4C, 0x31, 0x20);
pub const WALNUT_HI: Color32 = Color32::from_rgb(0x6E, 0x4A, 0x32);
pub const WELL_RIM_HI: Color32 = Color32::from_rgb(0x5C, 0x3E, 0x2B);
pub const BRASS_HI: Color32 = Color32::from_rgb(0xE2, 0xBD, 0x74);
pub const BRASS_MID: Color32 = Color32::from_rgb(0xB5, 0x89, 0x42);
pub const BRASS_LO: Color32 = Color32::from_rgb(0x63, 0x46, 0x1D);
// Text contrast (WCAG 2.x, sRGB):
//   INK_PRIMARY  #F5E9D6  12.73:1 on WALNUT_MID · 15.00:1 on WALNUT_DARK
//   INK_MUTED    #CCB69B   7.80:1 · 9.19:1
//   INK_DISABLED #B8A086   6.12:1 · 7.21:1
//   INK_HINT     #A89176   5.07:1 · 5.98:1
//   INK_ON_BRASS #1B1007   5.89:1 on BRASS_MID · 10.47:1 on BRASS_HI
// Every ink used for body text clears the 4.5:1 floor on the walnut it sits
// on. INK_HINT is a placeholder/hint ink for MID/DARK surfaces only (3.95:1
// on the lighter WALNUT_WARM); never set text in BRASS_LO (2.16:1 against
// INK_ON_BRASS).
pub const INK_PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xE9, 0xD6);
pub const INK_MUTED: Color32 = Color32::from_rgb(0xCC, 0xB6, 0x9B);
pub const INK_HINT: Color32 = Color32::from_rgb(0xA8, 0x91, 0x76);
// Kept at or above #B8A086 so sidebar metadata and hint lines stay readable
// on dark walnut instead of dissolving into the grain.
pub const INK_DISABLED: Color32 = Color32::from_rgb(0xB8, 0xA0, 0x86);
pub const INK_SHADOW: Color32 = Color32::from_rgb(0x0A, 0x05, 0x03);
pub const INK_ON_BRASS: Color32 = Color32::from_rgb(0x1B, 0x10, 0x07);
// Muted parchment rose for oxblood destructive keys. The LED red stays a
// lamp color (it only reaches 4.06:1 on walnut and is not body text).
pub const DANGER_INK: Color32 = Color32::from_rgb(0xEC, 0xC4, 0xB7);
pub const LED_AMBER: Color32 = Color32::from_rgb(0xF5, 0xA6, 0x23);
pub const LED_GREEN: Color32 = Color32::from_rgb(0x6F, 0xCF, 0x67);
pub const LED_RED: Color32 = Color32::from_rgb(0xE0, 0x56, 0x42);

// Compatibility names still referenced across the app.
pub const INK: Color32 = INK_PRIMARY;
pub const INK_SOFT: Color32 = INK_MUTED;
pub const HILITE: Color32 = Color32::from_rgb(0xFF, 0xF1, 0xCC);

#[inline]
fn rgba(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

#[inline]
fn black(alpha: f32) -> Color32 {
    rgba(Color32::BLACK, alpha)
}

// --- Procedural walnut ------------------------------------------------

#[inline]
fn hash2i(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n as f32) / (u32::MAX as f32)
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    lerp(a as f32, b as f32, t.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8
}

/// Strictly periodic value noise so tiled textures never show wrap seams.
fn noise_tile(u: f32, v: f32, px: i32, py: i32, seed: u32) -> f32 {
    let x = u * (px as f32);
    let y = v * (py as f32);
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = smoothstep(x - x.floor());
    let yf = smoothstep(y - y.floor());

    let x0 = xi.rem_euclid(px);
    let x1 = (xi + 1).rem_euclid(px);
    let y0 = yi.rem_euclid(py);
    let y1 = (yi + 1).rem_euclid(py);

    let n00 = hash2i(x0, y0, seed);
    let n10 = hash2i(x1, y0, seed);
    let n01 = hash2i(x0, y1, seed);
    let n11 = hash2i(x1, y1, seed);

    let nx0 = lerp(n00, n10, xf);
    let nx1 = lerp(n01, n11, xf);
    lerp(nx0, nx1, yf)
}

fn fbm_tile(u: f32, v: f32, base_px: i32, base_py: i32, octaves: usize, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut norm = 0.0;
    let mut amp = 0.5;
    let mut px = base_px;
    let mut py = base_py;
    for i in 0..octaves {
        sum += amp * noise_tile(u, v, px, py, seed.wrapping_add((i as u32) * 31));
        norm += amp;
        px *= 2;
        py *= 2;
        amp *= 0.5;
    }
    if norm > 0.0 {
        sum / norm
    } else {
        0.5
    }
}

/// Generates an RGBA8 buffer (`width * height * 4`).
///
/// `with_planks = true` paints a calm cabinet wall: low-contrast horizontal
/// seams, staggered butt-joints, a shallow convex board cup, tight plank tint
/// harmony, warped cathedral grain, knots and pores. `with_planks = false`
/// yields a seamless un-planked veneer slab (no seams at all) for cards,
/// rails, modals and control faces.
pub fn generate_walnut_tile_rgba(
    width: usize,
    height: usize,
    plank_height: usize,
    brightness: f32,
    seed: u32,
    with_planks: bool,
) -> Vec<u8> {
    use std::f32::consts::TAU;
    let mut buf = Vec::with_capacity(width * height * 4);
    // Marquetry veneer palette: tight tonal harmony, never grey or orange.
    let dark: [u8; 3] = [27, 16, 10]; // #1B100A
    let mid: [u8; 3] = [45, 27, 17]; // #2D1B11
    let warm: [u8; 3] = [68, 42, 26]; // #442A1A

    for y in 0..height {
        let plank_idx = if with_planks { y / plank_height } else { 0 };
        let local_y = if with_planks { y % plank_height } else { y };
        // Slab/dark tiles span the whole tile vertically. Wrapping by
        // plank_height here used to repeat the grain (and its pale top row)
        // every 64 px across every card.
        let local_v = if with_planks {
            (local_y as f32) / (plank_height.max(1) as f32)
        } else {
            (y as f32) / (height.max(1) as f32)
        };
        let plank_seed = seed.wrapping_add((plank_idx as u32) * 97);

        // Two staggered butt-joints inside (0, width) so x=0 and x=width-1 share segment 0 (no wrap seam)
        let has_joints = with_planks && width >= 256 && plank_idx % 2 == 1;
        let joint_a = ((hash2i(plank_idx as i32, 3, seed) * 0.28 + 0.14) * width as f32) as usize;
        let joint_b = ((hash2i(plank_idx as i32, 7, seed) * 0.25 + 0.62) * width as f32) as usize;

        // One elliptical knot per alternating plank, softer and rarer.
        let has_knot = hash2i(plank_idx as i32, 19, seed) > 0.58;
        let ku = hash2i(plank_idx as i32, 23, seed);
        let kv = 0.32 + hash2i(plank_idx as i32, 29, seed) * 0.36;

        // Directional board relief, lit from top-left: a 1px warm catch on the
        // upper edge, a 2px shadow under the lower edge, plus a very shallow
        // convex cup. Kept low-contrast so the wall reads as one calm panel
        // and never as zebra stripes behind the content.
        let board_relief = if !with_planks {
            0.0
        } else {
            let top = if local_y == 0 {
                0.012
            } else if local_y == 1 {
                0.004
            } else {
                0.0
            };
            let bottom = if local_y + 1 == plank_height {
                -0.020
            } else if local_y + 2 == plank_height {
                -0.007
            } else {
                0.0
            };
            let cup = (1.0 - (local_v - 0.5).abs() * 2.0).max(0.0) * 0.006;
            top + bottom + cup
        };

        // Veneer harmony: adjacent boards stay inside a narrow brightness band.
        let plank_tint = (hash2i(plank_idx as i32, 11, seed) - 0.5) * 0.018;
        // Alternating grain phase and a gentle, periodic angle drift per board.
        let plank_slope = (hash2i(plank_idx as i32, 37, seed) - 0.5) * 1.8;
        let plank_phase = hash2i(plank_idx as i32, 43, seed) * 0.7;

        for x in 0..width {
            let u = (x as f32) / (width as f32);

            // Butt-joint: 1px dark hairline plus a 1px warm catch, never a bar.
            let (seg_id, v_joint) = if has_joints {
                let seg = if x >= joint_a && x < joint_b { 1 } else { 0 };
                let d_a = x as i32 - joint_a as i32;
                let d_b = x as i32 - joint_b as i32;
                let jb = if d_a == 0 || d_b == 0 {
                    -0.020
                } else if d_a == 1 || d_b == 1 {
                    0.006
                } else {
                    0.0
                };
                (seg, jb)
            } else {
                (0, 0.0)
            };

            let board_seed = plank_seed.wrapping_add((seg_id as u32) * 53);
            let seg_tint = (hash2i(plank_idx as i32, seg_id + 41, seed) - 0.5) * 0.012;

            // Optional wood knot distortion (wrapped seamlessly in U)
            let mut knot_warp = 0.0;
            let mut knot_darken = 0.0;
            if has_knot {
                let du = ((u - ku + 0.5).rem_euclid(1.0)) - 0.5;
                let dv = local_v - kv;
                let dist = ((du * 3.8).powi(2) + (dv * 2.2).powi(2)).sqrt();
                if dist < 0.34 {
                    let k = 1.0 - dist / 0.34;
                    knot_warp = k * k * 0.30;
                    knot_darken = k * k * 0.10;
                }
            }

            // Long fiber grain. The sine drift is periodic in U, so the tile
            // still wraps seamlessly while each board reads at its own angle.
            let drift = (u * TAU + plank_phase).sin() * 0.018 * plank_slope;
            let grain_v = local_v + drift;
            let macro_warp = fbm_tile(u, grain_v, 3, 2, 4, board_seed) * 1.10;
            let ring_phase = (grain_v * 4.0 + macro_warp + knot_warp + plank_phase) * TAU;
            let rings = (ring_phase.sin() * 0.5 + 0.5).powf(1.55);

            // Three fiber scales: long cathedral fibre, a finer satin line and
            // a microscopic pore-fibre layer so the slab never looks smeared.
            let fibers = fbm_tile(u, grain_v, 6, 34, 3, board_seed + 13);
            let fine = fbm_tile(u, grain_v, 14, 128, 2, board_seed + 29);
            let micro = fbm_tile(u, grain_v, 28, 240, 2, board_seed + 61);

            // Sparse, shallow walnut pores; micro pits, not smeared streaks.
            let pore_noise = fbm_tile(u, grain_v, 36, 180, 2, board_seed + 79);
            let pores = ((0.30 - pore_noise).max(0.0) * 0.50).min(0.060);

            // Satin micro-sheen: fine grit plus rare bright fibre catches.
            let grit = (hash2i(x as i32, y as i32, board_seed + 131) - 0.5) * 0.022;
            let satin = {
                let h = hash2i(x as i32, y as i32, board_seed + 151);
                if h > 0.9965 {
                    (h - 0.9965) * 30.0
                } else {
                    0.0
                }
            };

            // Compress the grain range (marquetry tone harmony) while keeping
            // long-fibre variation and a warm directional key-light bias.
            let grain = rings * 0.38 + fibers * 0.32 + fine * 0.20 + micro * 0.10;
            let tone = (0.5 + (grain - 0.5) * 0.74 - pores + satin - knot_darken
                + plank_tint
                + seg_tint
                + board_relief
                + v_joint
                + grit)
                .clamp(0.0, 1.0);

            let (r, g, b) = if tone < 0.5 {
                let k = tone * 2.0;
                (
                    lerp_u8(dark[0], mid[0], k),
                    lerp_u8(dark[1], mid[1], k),
                    lerp_u8(dark[2], mid[2], k),
                )
            } else {
                let k = (tone - 0.5) * 2.0;
                (
                    lerp_u8(mid[0], warm[0], k),
                    lerp_u8(mid[1], warm[1], k),
                    lerp_u8(mid[2], warm[2], k),
                )
            };

            // Apply brightness multiplier (used for darker sidebar/recessed walnut tile)
            let rr = ((r as f32) * brightness).clamp(0.0, 255.0) as u8;
            let gg = ((g as f32) * brightness).clamp(0.0, 255.0) as u8;
            let bb = ((b as f32) * brightness).clamp(0.0, 255.0) as u8;

            buf.extend_from_slice(&[rr, gg, bb, 255]);
        }
    }
    buf
}

// --- Cached texture handles -------------------------------------------------

/// The three walnut tiles, uploaded once and reused for every frame.
///
/// `main` is the planked cabinet wall for the window backdrop, `dark` is a
/// seamless darker slab for rails/sidebar, and `slab` is the seamless fine
/// grain slab used by every card, modal and control face (never planked).
pub struct WalnutTiles {
    pub main: TextureHandle,
    pub dark: TextureHandle,
    pub slab: TextureHandle,
}

static WALNUT_TILES: OnceLock<WalnutTiles> = OnceLock::new();

fn repeat_options() -> TextureOptions {
    TextureOptions {
        wrap_mode: TextureWrapMode::Repeat,
        ..TextureOptions::LINEAR
    }
}

impl WalnutTiles {
    fn build(ctx: &egui::Context) -> Self {
        let main = ctx.load_texture(
            "berlivo-walnut-main",
            egui::ColorImage::from_rgba_unmultiplied(
                [512, 512],
                &generate_walnut_tile_rgba(512, 512, 64, 0.76, 17, true),
            ),
            repeat_options(),
        );
        let dark = ctx.load_texture(
            "berlivo-walnut-dark",
            egui::ColorImage::from_rgba_unmultiplied(
                [256, 256],
                &generate_walnut_tile_rgba(256, 256, 64, 0.56, 43, false),
            ),
            repeat_options(),
        );
        let slab = ctx.load_texture(
            "berlivo-walnut-slab",
            egui::ColorImage::from_rgba_unmultiplied(
                [512, 256],
                &generate_walnut_tile_rgba(512, 256, 64, 0.98, 71, false),
            ),
            repeat_options(),
        );
        Self { main, dark, slab }
    }
}

/// Cached walnut handles. The buffers are generated exactly once per process.
pub fn walnut_for(ctx: &egui::Context) -> &'static WalnutTiles {
    WALNUT_TILES.get_or_init(|| WalnutTiles::build(ctx))
}

/// Cached walnut handles for a painter's context.
pub fn walnut(painter: &Painter) -> &'static WalnutTiles {
    walnut_for(painter.ctx())
}

// --- Shape builders ---------------------------------------------------------

fn push_texture_at(
    out: &mut Vec<Shape>,
    tex: TextureId,
    rect: Rect,
    tile: Vec2,
    tint: Color32,
    uv_origin: Vec2,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let uv = Rect::from_min_size(
        Pos2::new(uv_origin.x, uv_origin.y),
        Vec2::new(rect.width() / tile.x, rect.height() / tile.y),
    );
    let mut mesh = Mesh {
        texture_id: tex,
        ..Default::default()
    };
    mesh.vertices.push(Vertex {
        pos: rect.left_top(),
        uv: uv.left_top(),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rect.right_top(),
        uv: uv.right_top(),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rect.right_bottom(),
        uv: uv.right_bottom(),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rect.left_bottom(),
        uv: uv.left_bottom(),
        color: tint,
    });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    out.push(Shape::mesh(mesh));
}

fn push_texture(out: &mut Vec<Shape>, tex: TextureId, rect: Rect, tile: Vec2, tint: Color32) {
    push_texture_at(out, tex, rect, tile, tint, Vec2::ZERO);
}

/// Offset each slab crop by the panel position so no two cards repeat the
/// same 64 px grain crop under their title row.
fn slab_uv_origin(rect: Rect) -> Vec2 {
    Vec2::new(
        rect.left().rem_euclid(512.0) / 512.0,
        rect.top().rem_euclid(256.0) / 256.0,
    )
}

fn push_vgrad(out: &mut Vec<Shape>, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    out.push(Shape::mesh(mesh));
}

fn push_hgrad(out: &mut Vec<Shape>, rect: Rect, left: Color32, right: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    out.push(Shape::mesh(mesh));
}

fn push_rect(out: &mut Vec<Shape>, rect: Rect, radius: u8, fill: Color32) {
    out.push(Shape::rect_filled(rect, CornerRadius::same(radius), fill));
}

fn push_stroke(out: &mut Vec<Shape>, rect: Rect, radius: u8, stroke: Stroke) {
    out.push(Shape::rect_stroke(
        rect,
        CornerRadius::same(radius),
        stroke,
        StrokeKind::Inside,
    ));
}

/// Brass slotted screw: recessed seat, bevel, face, specular dot and slot.
fn push_screw(out: &mut Vec<Shape>, center: Pos2, radius: f32) {
    // Grounded seat: a tight contact shadow biased bottom-right.
    out.push(Shape::circle_filled(
        center + Vec2::new(0.6, 0.8),
        radius + 1.1,
        rgba(VOID_DEEP, 0.92),
    ));
    out.push(Shape::circle_filled(center, radius, BRASS_LO));
    // Lit face shifted toward the top-left key light.
    out.push(Shape::circle_filled(
        center + Vec2::new(-0.3, -0.3),
        radius - 0.8,
        BRASS_MID,
    ));
    // Bottom-right shade crescent keeps the head reading as a dome.
    out.push(Shape::circle_filled(
        center + Vec2::new(0.35, 0.45),
        radius * 0.30,
        rgba(BRASS_LO, 0.45),
    ));
    out.push(Shape::circle_filled(
        center + Vec2::new(-radius * 0.35, -radius * 0.35),
        radius * 0.28,
        BRASS_HI,
    ));
    // Slot at ~35 degrees.
    let angle = 35.0f32.to_radians();
    let dir = Vec2::new(angle.cos(), -angle.sin()) * (radius * 0.78);
    out.push(Shape::line_segment(
        [center - dir, center + dir],
        Stroke::new(1.0_f32, Color32::from_rgb(0x1A, 0x10, 0x06)),
    ));
    out.push(Shape::line_segment(
        [
            center - dir + Vec2::new(0.0, 1.0),
            center + dir + Vec2::new(0.0, 1.0),
        ],
        Stroke::new(1.0_f32, rgba(HILITE, 0.30)),
    ));
}

/// What a carved panel represents. Screws are hardware, not decoration, so
/// only focal hardware decks earn them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelRole {
    /// Flat/grouped section container: settings cards, lists, modals and
    /// sub-sections. Crisp 1px bevel, no screws.
    Section,
    /// Focal hardware deck: the one recorder/transport surface per screen.
    FocalDeck,
}

impl PanelRole {
    /// Whether this role wears corner brass screws.
    #[inline]
    pub fn with_screws(self) -> bool {
        matches!(self, Self::FocalDeck)
    }
}

/// Every shape of a carved, raised walnut panel, in strict bottom-to-top order.
///
/// `with_screws` is an explicit hardware request kept for existing callers:
/// pass `true` only for a focal hardware deck. Flat/grouped section containers
/// should pass `false` or use [`carved_section_shapes`].
pub fn carved_panel_shapes(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    with_screws: bool,
) -> Vec<Shape> {
    carved_panel_role_shapes(
        painter,
        rect,
        radius,
        if with_screws {
            PanelRole::FocalDeck
        } else {
            PanelRole::Section
        },
    )
}

/// Carved panel with an explicit [`PanelRole`].
pub fn carved_panel_role_shapes(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    role: PanelRole,
) -> Vec<Shape> {
    let tiles = walnut(painter);
    let mut out = Vec::with_capacity(20);
    let cr = CornerRadius::same(radius);

    // 1. Tight contact shadow under the lip, then a softer directional cast
    //    shadow to the bottom-right (key light from top-left).
    out.push(Shape::rect_filled(
        rect.translate(Vec2::new(0.0, 1.5)).expand(0.5),
        cr,
        rgba(VOID_DEEP, 0.62),
    ));
    out.push(Shape::rect_filled(
        rect.translate(Vec2::new(1.5, 3.0)).expand(1.0),
        cr,
        rgba(VOID_DEEP, 0.42),
    ));
    out.push(Shape::rect_filled(
        rect.translate(Vec2::new(3.0, 6.0)).expand(3.0),
        cr,
        rgba(VOID_DEEP, 0.18),
    ));

    // 2. Seamless un-planked walnut slab face, offset per panel so no two
    //    headers share the same grain crop. No plank seams inside a card.
    push_texture_at(
        &mut out,
        tiles.slab.id(),
        rect,
        Vec2::new(512.0, 256.0),
        Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xFF),
        slab_uv_origin(rect),
    );

    // 3. Subtle bottom darkening and a right-side falloff so the panel reads
    //    lit from the top-left. No sheen band across the header row.
    push_vgrad(
        &mut out,
        Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + rect.height() * 0.70),
            Vec2::new(rect.width(), rect.height() * 0.30),
        ),
        Color32::TRANSPARENT,
        black(0.20),
    );
    let right_w = 10.0f32.min(rect.width() * 0.15);
    push_hgrad(
        &mut out,
        Rect::from_min_size(
            Pos2::new(rect.right() - right_w, rect.top() + radius as f32),
            Vec2::new(right_w, (rect.height() - radius as f32 * 2.0).max(0.0)),
        ),
        Color32::TRANSPARENT,
        black(0.07),
    );

    // 4. Crisp 1px inner top chamfer and a softer left light catch. One pixel
    //    only: a wider catch turns into the pale header band.
    out.push(Shape::line_segment(
        [
            Pos2::new(rect.left() + radius as f32, rect.top() + 0.5),
            Pos2::new(rect.right() - radius as f32, rect.top() + 0.5),
        ],
        Stroke::new(1.0_f32, rgba(WALNUT_HI, 0.55)),
    ));
    out.push(Shape::line_segment(
        [
            Pos2::new(rect.left() + 0.5, rect.top() + radius as f32),
            Pos2::new(rect.left() + 0.5, rect.bottom() - radius as f32),
        ],
        Stroke::new(1.0_f32, rgba(WALNUT_HI, 0.30)),
    ));

    // 5. Inner bottom/right dark lip (shadow side).
    let lip = rgba(VOID_DEEP, 0.78);
    out.push(Shape::line_segment(
        [
            Pos2::new(rect.left() + radius as f32, rect.bottom() - 0.5),
            Pos2::new(rect.right() - radius as f32, rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, lip),
    ));
    out.push(Shape::line_segment(
        [
            Pos2::new(rect.right() - 0.5, rect.top() + radius as f32),
            Pos2::new(rect.right() - 0.5, rect.bottom() - radius as f32),
        ],
        Stroke::new(1.0_f32, lip),
    ));

    // 6. Outer border.
    push_stroke(
        &mut out,
        rect,
        radius,
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.92)),
    );

    // 7. Brass screws only when the panel is explicitly a focal hardware deck.
    if role.with_screws() && rect.width() > 120.0 && rect.height() > 80.0 {
        for corner in [
            Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
            Pos2::new(rect.right() - 10.0, rect.top() + 10.0),
            Pos2::new(rect.left() + 10.0, rect.bottom() - 10.0),
            Pos2::new(rect.right() - 10.0, rect.bottom() - 10.0),
        ] {
            push_screw(&mut out, corner, 4.5);
        }
    }
    out
}

/// Flat/grouped section container: crisp bevel, no screws. Pair stacked rows
/// with [`draw_hairline_row_divider`].
pub fn carved_section_shapes(painter: &Painter, rect: Rect, radius: u8) -> Vec<Shape> {
    carved_panel_role_shapes(painter, rect, radius, PanelRole::Section)
}

/// Focal hardware deck: the same carve plus corner brass screws.
pub fn carved_deck_shapes(painter: &Painter, rect: Rect, radius: u8) -> Vec<Shape> {
    carved_panel_role_shapes(painter, rect, radius, PanelRole::FocalDeck)
}

/// Main-window cards, frames and modal dialogs.
pub fn draw_carved_panel(painter: &Painter, rect: Rect, radius: u8, with_screws: bool) {
    painter.extend(carved_panel_shapes(painter, rect, radius, with_screws));
}

/// Carved panel with an explicit [`PanelRole`].
pub fn draw_panel(painter: &Painter, rect: Rect, radius: u8, role: PanelRole) {
    draw_carved_panel(painter, rect, radius, role.with_screws());
}

/// Flat/grouped section container: crisp bevel, no screws.
pub fn draw_section_panel(painter: &Painter, rect: Rect, radius: u8) {
    draw_panel(painter, rect, radius, PanelRole::Section);
}

/// Focal hardware deck: corner brass screws.
pub fn draw_focal_deck(painter: &Painter, rect: Rect, radius: u8) {
    draw_panel(painter, rect, radius, PanelRole::FocalDeck);
}

/// Every shape of a sunken walnut well (inputs, transcripts, lists, tracks).
pub fn recessed_well_shapes(rect: Rect, radius: u8) -> Vec<Shape> {
    let mut out = Vec::with_capacity(20);
    // 1. Well floor.
    push_rect(&mut out, rect, radius, WELL_BG);

    let inner = rect.shrink(1.0);
    let r = radius as f32;

    // 2. Inner top shadow, three alpha steps.
    let top_h = 3.0f32.min(inner.height());
    let top = Rect::from_min_size(inner.min, Vec2::new(inner.width(), top_h));
    push_vgrad(&mut out, top, black(0.65), black(0.28));
    if top_h >= 3.0 {
        push_vgrad(
            &mut out,
            Rect::from_min_size(
                Pos2::new(inner.left(), inner.top() + 2.0),
                Vec2::new(inner.width(), 1.0),
            ),
            black(0.28),
            black(0.08),
        );
    }

    // 3. Inner left shadow.
    let left_w = 2.0f32.min(inner.width());
    push_hgrad(
        &mut out,
        Rect::from_min_size(inner.min, Vec2::new(left_w, inner.height())),
        black(0.45),
        black(0.15),
    );

    // 4. Bottom/right rim highlight: the inverted bevel that carves it in.
    let rim = rgba(WELL_RIM_HI, 0.65);
    out.push(Shape::line_segment(
        [
            Pos2::new(inner.left() + r, inner.bottom() - 0.5),
            Pos2::new(inner.right() - r, inner.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, rim),
    ));
    out.push(Shape::line_segment(
        [
            Pos2::new(inner.right() - 0.5, inner.top() + r),
            Pos2::new(inner.right() - 0.5, inner.bottom() - r),
        ],
        Stroke::new(1.0_f32, rim),
    ));

    // 5. Outer dark seam.
    push_stroke(
        &mut out,
        rect,
        radius,
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.95)),
    );
    out
}

pub fn draw_recessed_well(painter: &Painter, rect: Rect, radius: u8) {
    painter.extend(recessed_well_shapes(rect, radius));
}

/// Interaction state for the raised keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnState {
    Idle,
    Hover,
    Pressed,
    Disabled,
}

impl BtnState {
    pub fn from_flags(hovered: bool, pressed: bool, enabled: bool) -> Self {
        if !enabled {
            Self::Disabled
        } else if pressed {
            Self::Pressed
        } else if hovered {
            Self::Hover
        } else {
            Self::Idle
        }
    }

    fn is_pressed(self) -> bool {
        matches!(self, Self::Pressed)
    }

    fn is_disabled(self) -> bool {
        matches!(self, Self::Disabled)
    }
}

/// Interaction state for a response plus whether the control is enabled.
pub fn button_state(response: &egui::Response, enabled: bool) -> BtnState {
    BtnState::from_flags(
        response.hovered(),
        response.is_pointer_button_down_on(),
        enabled,
    )
}

fn raised_key_common(out: &mut Vec<Shape>, rect: Rect, state: BtnState, radius: u8) -> Rect {
    let pressed = state.is_pressed();
    let face = if pressed {
        rect.translate(Vec2::new(0.0, 1.0))
    } else {
        rect
    };
    // Drop shadow (removed while pressed so the key reads as sunk).
    if !pressed {
        out.push(Shape::rect_filled(
            rect.translate(Vec2::new(0.0, 2.0)),
            CornerRadius::same(radius),
            black(0.55),
        ));
    }
    // Two-pixel dark underside lip, or a top inner shadow when pressed.
    if pressed {
        push_vgrad(
            out,
            Rect::from_min_size(face.min, Vec2::new(face.width(), 2.0)),
            black(0.50),
            Color32::TRANSPARENT,
        );
    } else {
        let lip = Rect::from_min_size(
            Pos2::new(face.left(), face.bottom() - 2.0),
            Vec2::new(face.width(), 2.0),
        );
        push_rect(out, lip, radius.min(2), rgba(PLANK_SEAM, 0.95));
    }
    face
}

/// Secondary/standard key: fine walnut slab with a satin sheen.
pub fn draw_wood_button(painter: &Painter, rect: Rect, state: BtnState) {
    painter.extend(wood_button_shapes(painter, rect, state));
}

/// Restrained secondary key for Clear / Change / Copy-style actions.
///
/// Same carved walnut as [`draw_wood_button`], named for intent so call sites
/// stay readable next to [`draw_brass_button`] and [`draw_danger_button`].
pub fn draw_secondary_button(painter: &Painter, rect: Rect, state: BtnState) {
    painter.extend(wood_button_shapes(painter, rect, state));
}

fn wood_button_shapes(painter: &Painter, rect: Rect, state: BtnState) -> Vec<Shape> {
    let tiles = walnut(painter);
    let radius = 4u8;
    let mut out = Vec::with_capacity(18);
    let face = raised_key_common(&mut out, rect, state, radius);
    let tint = if state.is_disabled() {
        rgba(Color32::from_rgb(150, 140, 130), 0.85)
    } else {
        Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xFF)
    };
    push_texture_at(
        &mut out,
        tiles.slab.id(),
        face,
        Vec2::new(512.0, 256.0),
        tint,
        slab_uv_origin(face),
    );
    push_vgrad(
        &mut out,
        Rect::from_min_size(
            Pos2::new(face.left(), face.bottom() - face.height() * 0.45),
            Vec2::new(face.width(), face.height() * 0.45),
        ),
        Color32::TRANSPARENT,
        black(0.22),
    );
    if matches!(state, BtnState::Hover | BtnState::Pressed) {
        push_rect(&mut out, face, radius, rgba(BRASS_HI, 0.09));
    }
    if !state.is_disabled() {
        out.push(Shape::line_segment(
            [
                Pos2::new(face.left() + radius as f32, face.top() + 0.5),
                Pos2::new(face.right() - radius as f32, face.top() + 0.5),
            ],
            Stroke::new(1.0_f32, rgba(WALNUT_HI, 0.55)),
        ));
    }
    push_stroke(
        &mut out,
        face,
        radius,
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.95)),
    );
    if state.is_disabled() {
        push_rect(&mut out, face, radius, rgba(VOID_DEEP, 0.40));
    }
    out
}

/// Primary CTA / active tab: brushed brass, same slab geometry.
pub fn draw_brass_button(painter: &Painter, rect: Rect, state: BtnState) {
    painter.extend(brass_button_shapes(rect, state));
}

fn brass_button_shapes(rect: Rect, state: BtnState) -> Vec<Shape> {
    let radius = 4u8;
    let mut out = Vec::with_capacity(16);
    let face = raised_key_common(&mut out, rect, state, radius);

    // Rich brass gradient: #E8C47B (top) -> #B88A3F (mid) -> #6B4A1E (bottom).
    let top_band = Rect::from_min_size(face.min, Vec2::new(face.width(), face.height() * 0.15));
    push_vgrad(
        &mut out,
        top_band,
        Color32::from_rgb(0xE8, 0xC4, 0x7B),
        Color32::from_rgb(0xB8, 0x8A, 0x3F),
    );
    let body = Rect::from_min_max(Pos2::new(face.left(), top_band.bottom()), face.max);
    push_vgrad(
        &mut out,
        body,
        Color32::from_rgb(0xB8, 0x8A, 0x3F),
        Color32::from_rgb(0x6B, 0x4A, 0x1E),
    );

    // 1px warm glint along the top inner edge.
    out.push(Shape::line_segment(
        [
            Pos2::new(face.left() + radius as f32, face.top() + 0.5),
            Pos2::new(face.right() - radius as f32, face.top() + 0.5),
        ],
        Stroke::new(1.0_f32, rgba(Color32::from_rgb(0xF8, 0xE3, 0xB0), 0.55)),
    ));
    if state == BtnState::Hover {
        push_rect(&mut out, face, radius, rgba(HILITE, 0.10));
    }
    push_stroke(
        &mut out,
        face,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgb(0x14, 0x0B, 0x04)),
    );
    if state.is_disabled() {
        push_rect(&mut out, face, radius, rgba(VOID_DEEP, 0.48));
    }
    out
}

/// Destructive key: restrained oxblood gradient on the same carved slab.
///
/// Muted on purpose: it reads as dangerous by hue and by the thin oxblood
/// glint, not by shouting. Pair the label with [`DANGER_INK`].
pub fn draw_danger_button(painter: &Painter, rect: Rect, state: BtnState) {
    let radius = 4u8;
    let mut out = Vec::with_capacity(14);
    let face = raised_key_common(&mut out, rect, state, radius);
    push_vgrad(
        &mut out,
        face,
        Color32::from_rgb(0x4A, 0x1E, 0x18),
        Color32::from_rgb(0x28, 0x0D, 0x0A),
    );
    if matches!(state, BtnState::Hover | BtnState::Pressed) {
        push_vgrad(&mut out, face, rgba(LED_RED, 0.10), Color32::TRANSPARENT);
    }
    if !state.is_disabled() {
        out.push(Shape::line_segment(
            [
                Pos2::new(face.left() + radius as f32, face.top() + 0.5),
                Pos2::new(face.right() - radius as f32, face.top() + 0.5),
            ],
            Stroke::new(1.0_f32, rgba(LED_RED, 0.30)),
        ));
    }
    push_stroke(
        &mut out,
        face,
        radius,
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.95)),
    );
    if state.is_disabled() {
        push_rect(&mut out, face, radius, rgba(VOID_DEEP, 0.45));
    }
    painter.extend(out);
}

/// Three-row brass inlay divider.
pub fn draw_brass_divider(painter: &Painter, x0: f32, x1: f32, y: f32) {
    painter.line_segment(
        [Pos2::new(x0, y - 1.0), Pos2::new(x1, y - 1.0)],
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.85)),
    );
    painter.line_segment(
        [Pos2::new(x0, y), Pos2::new(x1, y)],
        Stroke::new(1.0_f32, rgba(BRASS_MID, 0.55)),
    );
    painter.line_segment(
        [Pos2::new(x0, y + 1.0), Pos2::new(x1, y + 1.0)],
        Stroke::new(1.0_f32, rgba(WALNUT_HI, 0.45)),
    );
}

/// Panel lamp with brass bezel and optional glow.
pub fn draw_led_indicator(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    is_on: bool,
) {
    let mut out = Vec::with_capacity(9);
    out.push(Shape::circle_filled(
        center,
        radius + 2.0,
        rgba(VOID_DEEP, 0.98),
    ));
    out.push(Shape::circle_filled(center, radius + 1.0, BRASS_LO));
    if is_on {
        for (expand, alpha) in [(6.0, 0.08), (4.0, 0.16), (2.0, 0.28)] {
            out.push(Shape::circle_filled(
                center,
                radius + expand,
                rgba(color, alpha),
            ));
        }
        out.push(Shape::circle_filled(center, radius, color));
        out.push(Shape::circle_filled(
            center + Vec2::new(-radius * 0.3, -radius * 0.3),
            radius * 0.36,
            rgba(Color32::WHITE, 0.72),
        ));
    } else {
        let core = Color32::from_rgb(
            (color.r() as f32 * 0.22) as u8,
            (color.g() as f32 * 0.22) as u8,
            (color.b() as f32 * 0.22) as u8,
        );
        out.push(Shape::circle_filled(center, radius, core));
        out.push(Shape::circle_filled(
            center + Vec2::new(-radius * 0.3, -radius * 0.3),
            radius * 0.28,
            rgba(Color32::WHITE, 0.18),
        ));
    }
    painter.extend(out);
}

/// Engraved parchment lettering: 1px dark drop shadow then the glyphs.
pub fn text_engraved(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    painter.text(
        pos + Vec2::new(0.0, 1.0),
        align,
        text,
        font.clone(),
        rgba(INK_SHADOW, 0.75),
    );
    painter.text(pos, align, text, font, color);
}

/// Backwards-compatible name for the engraved lettering helper.
pub fn text_embossed(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    text_engraved(painter, pos, align, text, font, color);
}

// --- Backdrop ---------------------------------------------------------------

/// Full-window walnut planks at a 1:1 pixel ratio, plus four edge vignettes.
pub fn draw_wood_backdrop(painter: &Painter, rect: Rect) {
    let tiles = walnut(painter);
    let mut out = Vec::with_capacity(8);
    push_texture(
        &mut out,
        tiles.main.id(),
        rect,
        Vec2::splat(512.0),
        Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xFF),
    );
    // Broad directional key light from the top-left (warm, very low alpha)
    // fading into shadow toward the bottom-right, so the boards read as one
    // lit walnut wall rather than independent stripes.
    let key = Color32::from_rgb(0xE0, 0xB0, 0x7A);
    push_hgrad(&mut out, rect, rgba(key, 0.030), black(0.12));
    push_vgrad(&mut out, rect, rgba(key, 0.022), black(0.07));
    // Top (24px), bottom (40px), left/right (36px) fades.
    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 24.0));
    push_vgrad(&mut out, top, black(0.42), Color32::TRANSPARENT);
    let bottom = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - 40.0),
        Vec2::new(rect.width(), 40.0),
    );
    push_vgrad(&mut out, bottom, Color32::TRANSPARENT, black(0.42));
    let left = Rect::from_min_size(rect.min, Vec2::new(36.0, rect.height()));
    push_hgrad(&mut out, left, black(0.42), Color32::TRANSPARENT);
    let right = Rect::from_min_size(
        Pos2::new(rect.right() - 36.0, rect.top()),
        Vec2::new(36.0, rect.height()),
    );
    push_hgrad(&mut out, right, Color32::TRANSPARENT, black(0.42));
    painter.extend(out);
}

// --- Controls used across the app ------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Raised,
    Gold,
    Danger,
    Inset,
    Ghost,
}

/// Draw a raised (or inset/ghost) wooden control face. Returns the face rect
/// (shifted down 1px when pressed). `painter` must be clipped by the caller.
pub fn draw_face(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    pressed: bool,
    enabled: bool,
    tone: Tone,
) -> Rect {
    if tone == Tone::Ghost {
        return rect;
    }
    let state = BtnState::from_flags(hovered, pressed, enabled);
    let shifted = if state.is_pressed() {
        rect.translate(Vec2::new(0.0, 1.0))
    } else {
        rect
    };
    match tone {
        Tone::Inset => {
            draw_recessed_well(painter, rect, radius);
            rect
        }
        Tone::Gold => {
            painter.extend(brass_button_shapes(rect, state));
            shifted
        }
        Tone::Danger => {
            draw_danger_button(painter, rect, state);
            shifted
        }
        Tone::Raised => {
            painter.extend(wood_button_shapes(painter, rect, state));
            shifted
        }
        Tone::Ghost => rect,
    }
}

/// Inset well used for text inputs, VU glass, progress tracks and counters.
pub fn draw_well(painter: &Painter, rect: Rect, radius: u8) {
    draw_recessed_well(painter, rect, radius);
}

/// Wooden toggle switch: recessed track, brass fill when on, walnut knob.
pub fn toggle_switch(ui: &mut Ui, value: &mut bool) -> egui::Response {
    let desired = Vec2::new(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *value);
    let painter = ui.painter().with_clip_rect(rect.expand(4.0));
    let track = rect.shrink2(Vec2::new(0.0, 1.0));
    draw_recessed_well(&painter, track, 11);
    let fill_w = (track.width() - 5.0) * t;
    if fill_w > 2.0 {
        let fill = Rect::from_min_size(
            Pos2::new(track.left() + 2.5, track.top() + 2.5),
            Vec2::new(fill_w, track.height() - 5.0),
        );
        let mut out = Vec::new();
        push_rect(&mut out, fill, 9, BRASS_MID);
        push_vgrad(&mut out, fill, rgba(BRASS_HI, 0.55), Color32::TRANSPARENT);
        painter.extend(out);
    }
    let knob_d = track.height() - 4.0;
    let cx = egui::lerp(
        (track.left() + 2.0 + knob_d * 0.5)..=(track.right() - 2.0 - knob_d * 0.5),
        t,
    );
    let knob = Rect::from_center_size(Pos2::new(cx, track.center().y), Vec2::splat(knob_d));
    draw_wood_button(
        &painter,
        knob,
        BtnState::from_flags(resp.hovered(), false, true),
    );
    for dx in [-2.5f32, 0.0, 2.5] {
        painter.line_segment(
            [
                Pos2::new(knob.center().x + dx, knob.center().y - knob_d * 0.22),
                Pos2::new(knob.center().x + dx, knob.center().y + knob_d * 0.22),
            ],
            Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.65)),
        );
    }
    resp
}

/// Brass-faced walnut knob (270° sweep, drag vertically).
pub fn wood_knob(ui: &mut Ui, diameter: f32, value: &mut f32, label: &str) -> egui::Response {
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
    let r = diameter * 0.5 - 7.0;
    let painter = ui.painter().with_clip_rect(rect.expand(4.0));
    for i in 0..=30 {
        let angle = (-135.0 + i as f32 * 9.0).to_radians();
        let dir = Vec2::new(angle.sin(), -angle.cos());
        let major = i % 3 == 0;
        let inner = r + if major { 1.5 } else { 3.0 };
        let outer = r + 4.5;
        painter.line_segment(
            [center + dir * inner, center + dir * outer],
            Stroke::new(
                1.0_f32,
                rgba(if major { BRASS_MID } else { WALNUT_HI }, 0.85),
            ),
        );
    }
    let state = BtnState::from_flags(resp.hovered(), resp.dragged(), true);
    // Circular walnut body with a brass rim.
    painter.circle_filled(center + Vec2::new(0.0, 2.0), r + 1.0, black(0.55));
    painter.circle_filled(center, r, WALNUT_WARM);
    painter.circle_filled(
        center + Vec2::new(-r * 0.15, -r * 0.15),
        r * 0.72,
        WALNUT_HI,
    );
    if state == BtnState::Hover {
        painter.circle_filled(center, r, rgba(BRASS_HI, 0.10));
    }
    painter.circle_stroke(center, r, Stroke::new(2.0_f32, BRASS_LO));
    painter.circle_stroke(center, r - 1.2, Stroke::new(1.0_f32, rgba(BRASS_HI, 0.45)));
    painter.circle_filled(center, r * 0.24, BRASS_MID);
    painter.circle_stroke(center, r * 0.24, Stroke::new(1.0_f32, BRASS_LO));
    let angle = (-135.0 + value.clamp(0.0, 1.0) * 270.0).to_radians();
    let dir = Vec2::new(angle.sin(), -angle.cos());
    painter.line_segment(
        [center + dir * (r * 0.12), center + dir * (r * 0.78)],
        Stroke::new(2.4_f32, INK_PRIMARY),
    );
    text_engraved(
        &painter,
        Pos2::new(center.x, rect.bottom() - 1.0),
        Align2::CENTER_BOTTOM,
        label,
        FontId::new(8.0, FontFamily::Name("slab".into())),
        INK_MUTED,
    );
    resp
}

/// Smoked-glass VU meter in a brass-trimmed walnut housing.
pub fn draw_vu_light(painter: &Painter, rect: Rect, level: f32, active: bool, time: f32) {
    let radius = CornerRadius::same((rect.height() * 0.22).min(6.0) as u8);
    painter.rect_filled(rect, radius, Color32::from_rgb(0x1B, 0x13, 0x0B));
    // Amber backlight: nested soft rects, no blur.
    painter.rect_filled(
        rect.shrink(2.0),
        radius,
        Color32::from_rgb(0x2A, 0x1B, 0x0C),
    );
    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() * 0.42));
    painter.rect_filled(
        top,
        CornerRadius {
            nw: radius.nw,
            ne: radius.ne,
            sw: 0,
            se: 0,
        },
        Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, if active { 26 } else { 12 }),
    );
    // Inner shadow from the carved housing.
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0)),
        CornerRadius {
            nw: radius.nw,
            ne: radius.ne,
            sw: 0,
            se: 0,
        },
        black(0.55),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.6_f32, BRASS_LO),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect.shrink(1.0),
        radius,
        Stroke::new(1.0_f32, rgba(BRASS_HI, 0.35)),
        StrokeKind::Inside,
    );
    let pivot = Pos2::new(rect.center().x, rect.bottom() - rect.height() * 0.12);
    let needle_len = (rect.height() * 0.66).min(rect.width() * 0.42);
    let tick_r = needle_len * 0.96;
    for i in 0..=16 {
        let deg = -48.0 + i as f32 * 6.0;
        let rad = deg.to_radians();
        let dir = Vec2::new(rad.sin(), -rad.cos());
        let major = i % 3 == 0;
        let inner = tick_r - if major { 5.0 } else { 3.0 };
        painter.line_segment(
            [pivot + dir * inner, pivot + dir * tick_r],
            Stroke::new(
                if major { 1.4_f32 } else { 1.0_f32 },
                if major { INK_PRIMARY } else { INK_DISABLED },
            ),
        );
    }
    // Red zone (recording range) in oxblood.
    let red_start = 33.0f32.to_radians();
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
    painter.add(Shape::convex_polygon(pts, LED_RED, Stroke::NONE));
    // Needle.
    let wobble = if active {
        (time * 21.0).sin() * 0.015 + (time * 13.0).cos() * 0.01
    } else {
        0.0
    };
    let normalized = (level.clamp(0.0, 1.0) * 0.92 + 0.04 + wobble).clamp(0.0, 1.0);
    let rad = (-48.0 + normalized * 96.0).to_radians();
    let dir = Vec2::new(rad.sin(), -rad.cos());
    let tip = pivot + dir * (tick_r - 2.0);
    painter.line_segment(
        [pivot + Vec2::new(0.8, 0.8), tip + Vec2::new(0.8, 0.8)],
        Stroke::new(1.6_f32, black(0.55)),
    );
    painter.line_segment([pivot, tip], Stroke::new(1.8_f32, LED_AMBER));
    painter.circle_filled(pivot, 2.6, BRASS_LO);
    painter.circle_filled(pivot + Vec2::new(-0.5, -0.6), 0.9, BRASS_HI);
    painter.text(
        Pos2::new(rect.left() + 5.0, rect.bottom() - 4.0),
        Align2::LEFT_BOTTOM,
        "VU",
        FontId::new(8.0, FontFamily::Name("slab".into())),
        INK_MUTED,
    );
}

/// Round brass REC/STOP key for the Dictate hero.
pub fn record_key_light(ui: &mut Ui, diameter: f32, recording: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(rect.expand(6.0));
    let state = BtnState::from_flags(resp.hovered(), resp.is_pointer_button_down_on(), true);
    let center = rect.center()
        + if state == BtnState::Pressed {
            Vec2::new(0.0, 1.0)
        } else {
            Vec2::ZERO
        };
    let r = diameter * 0.5 - 2.0;
    painter.circle_filled(rect.center() + Vec2::new(0.0, 3.0), r + 1.0, black(0.55));
    if recording {
        painter.circle_filled(center, r, Color32::from_rgb(0x4A, 0x1B, 0x15));
        painter.circle_filled(center + Vec2::new(0.0, -r * 0.2), r * 0.86, LED_RED);
        painter.rect_filled(
            Rect::from_center_size(center, Vec2::splat(diameter * 0.22)),
            CornerRadius::same(2),
            INK_ON_BRASS,
        );
    } else {
        painter.circle_filled(center, r, BRASS_MID);
        painter.circle_filled(center + Vec2::new(0.0, -r * 0.16), r * 0.82, BRASS_HI);
        painter.circle_filled(center, r * 0.30, Color32::from_rgb(0x8E, 0x2A, 0x1E));
        painter.circle_filled(
            center + Vec2::new(-r * 0.12, -r * 0.12),
            r * 0.10,
            rgba(INK_PRIMARY, 0.65),
        );
    }
    painter.circle_stroke(center, r, Stroke::new(2.0_f32, BRASS_LO));
    painter.circle_stroke(center, r - 1.2, Stroke::new(1.0_f32, rgba(HILITE, 0.35)));
    let ink = if recording { INK_PRIMARY } else { INK_ON_BRASS };
    text_engraved(
        &painter,
        Pos2::new(center.x, center.y + r + 1.0),
        Align2::CENTER_TOP,
        if recording { "STOP" } else { "REC" },
        FontId::new(9.0, FontFamily::Name("slab".into())),
        ink,
    );
    resp
}

/// Small wooden checkbox used in the HUD RAW key and the UI.
pub fn draw_checkbox(painter: &Painter, rect: Rect, checked: bool) {
    draw_recessed_well(painter, rect, 3);
    if checked {
        let c = rect.center();
        let stroke = Stroke::new(1.8_f32, BRASS_HI);
        painter.line_segment([c + Vec2::new(-3.2, 0.2), c + Vec2::new(-0.8, 2.8)], stroke);
        painter.line_segment([c + Vec2::new(-0.8, 2.8), c + Vec2::new(3.6, -2.8)], stroke);
    }
}

// --- Hardware widgets -------------------------------------------------------

/// WCAG-conscious hairline between stacked rows in Settings, Labs,
/// Vocabulary and Capture: a 1px brass inlay over a dark groove.
///
/// Visible enough to group, quiet enough to never compete with the row.
pub fn draw_hairline_row_divider(painter: &Painter, x0: f32, x1: f32, y: f32) {
    if x1 <= x0 {
        return;
    }
    painter.line_segment(
        [Pos2::new(x0, y + 0.5), Pos2::new(x1, y + 0.5)],
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.60)),
    );
    painter.line_segment(
        [Pos2::new(x0, y), Pos2::new(x1, y)],
        Stroke::new(1.0_f32, rgba(BRASS_MID, 0.18)),
    );
}

/// [`draw_hairline_row_divider`] across the available width, allocating 6px
/// of vertical space (1px rule plus breathing room).
pub fn hairline_row(ui: &mut Ui) {
    let width = ui.available_width();
    if width <= 0.0 {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    draw_hairline_row_divider(ui.painter(), rect.left(), rect.right(), rect.center().y);
}

/// Height of a segmented tab strip.
pub const SEGMENTED_TAB_HEIGHT: f32 = 26.0;

/// Result of [`draw_segmented_tab_bar`].
#[must_use]
pub struct SegmentedTabResponse {
    /// Response of the whole strip (hover, focus, tooltip anchor).
    pub response: egui::Response,
    /// Segment activated this frame by click or keyboard.
    pub clicked: Option<usize>,
}

/// Segmented view tabs (`Final text` / `Raw transcript`, Boost levels,
/// Toggle / Hold) drawn as a recessed channel.
///
/// The selected segment gets a warm recessed brass rim and a faint amber
/// tint, never the solid gold of a primary CTA. Returns the activated index
/// so callers update their own state. Labels are clipped per segment, so long
/// localized strings cannot bleed into their neighbours.
pub fn draw_segmented_tab_bar(
    ui: &mut Ui,
    width: f32,
    labels: &[&str],
    selected: usize,
) -> SegmentedTabResponse {
    let width = width.max(48.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SEGMENTED_TAB_HEIGHT), Sense::hover());
    let clicked = draw_segmented_tabs_impl(ui, rect, response.id, labels, selected);
    SegmentedTabResponse { response, clicked }
}

fn draw_segmented_tabs_impl(
    ui: &mut Ui,
    rect: Rect,
    base_id: egui::Id,
    labels: &[&str],
    selected: usize,
) -> Option<usize> {
    if labels.is_empty() || rect.width() <= 1.0 || rect.height() <= 1.0 {
        return None;
    }
    let enabled = ui.is_enabled();
    let painter = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(rect.expand(2.0)));
    draw_recessed_well(&painter, rect, 5);
    let inner = rect.shrink2(Vec2::new(2.0, 2.0));
    if inner.width() <= 1.0 || inner.height() <= 1.0 {
        return None;
    }
    let seg_w = inner.width() / labels.len() as f32;
    let selected = selected.min(labels.len() - 1);
    let font = FontId::new(11.0, FontFamily::Proportional);
    let mut clicked = None;

    for (i, text) in labels.iter().enumerate() {
        let seg = Rect::from_min_size(
            Pos2::new(inner.left() + seg_w * i as f32, inner.top()),
            Vec2::new(seg_w, inner.height()),
        );
        let resp = ui.interact(seg, base_id.with(i), Sense::click());
        if resp.clicked() {
            clicked = Some(i);
            resp.request_focus();
        }
        if resp.has_focus() {
            let (left, right, activate) = ui.input(|input| {
                (
                    input.key_pressed(Key::ArrowLeft),
                    input.key_pressed(Key::ArrowRight),
                    input.key_pressed(Key::Enter) || input.key_pressed(Key::Space),
                )
            });
            if left && i > 0 {
                clicked = Some(i - 1);
            }
            if right && i + 1 < labels.len() {
                clicked = Some(i + 1);
            }
            if activate {
                clicked = Some(i);
            }
        }
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                enabled,
                i == selected,
                *text,
            )
        });

        let face = seg.shrink(1.0);
        let cr = CornerRadius::same(3);
        if i == selected {
            // Warm recessed brass rim + faint amber tint: clearly a tab,
            // clearly not the primary CTA.
            painter.rect_filled(face, cr, rgba(BRASS_MID, 0.10));
            painter.rect_filled(
                Rect::from_min_size(face.min, Vec2::new(face.width(), 2.0)),
                CornerRadius {
                    nw: 3,
                    ne: 3,
                    sw: 0,
                    se: 0,
                },
                black(0.30),
            );
            painter.rect_stroke(
                face,
                cr,
                Stroke::new(1.0_f32, rgba(BRASS_HI, 0.48)),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(face.left() + 3.0, face.bottom() - 0.5),
                    Pos2::new(face.right() - 3.0, face.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, rgba(WELL_RIM_HI, 0.60)),
            );
        } else if resp.hovered() {
            painter.rect_filled(face, cr, rgba(BRASS_HI, 0.05));
            painter.rect_stroke(
                face,
                cr,
                Stroke::new(1.0_f32, rgba(BRASS_MID, 0.20)),
                StrokeKind::Inside,
            );
        }
        let ink = if i == selected || resp.hovered() {
            INK_PRIMARY
        } else {
            INK_MUTED
        };
        let text_clip = seg.shrink2(Vec2::new(3.0, 0.0));
        if text_clip.width() > 1.0 {
            painter.with_clip_rect(text_clip).text(
                seg.center(),
                Align2::CENTER_CENTER,
                *text,
                font.clone(),
                ink,
            );
        }
        // Hairline between unselected neighbours only.
        if i > 0 && i != selected && i - 1 != selected {
            painter.line_segment(
                [
                    Pos2::new(seg.left(), seg.top() + 5.0),
                    Pos2::new(seg.left(), seg.bottom() - 5.0),
                ],
                Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.55)),
            );
        }
    }
    clicked
}

/// Height of a brass slider row.
pub const BRASS_SLIDER_HEIGHT: f32 = 22.0;

#[inline]
fn slider_fraction(value: f32, lo: f32, hi: f32) -> f32 {
    if hi - lo <= f32::EPSILON {
        0.0
    } else {
        ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
    }
}

#[inline]
fn slider_value_at(t: f32, lo: f32, hi: f32) -> f32 {
    lo + t.clamp(0.0, 1.0) * (hi - lo)
}

/// Machined horizontal brass slider.
///
/// `value` is expressed in `range`'s units (for example `0.0..=1.0` for gain
/// or `0.0..=100.0` for percent); the normalised fraction is only used for
/// painting. Dragging or clicking the groove sets the value, and arrow keys
/// move it by 1% of the span while the widget is focused. The returned
/// [`egui::Response`] reports `changed()` whenever the value moved.
///
/// `width` includes the optional right-aligned `readout` text.
pub fn draw_brass_slider(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    width: f32,
    readout: Option<&str>,
) -> egui::Response {
    let lo = range.start().min(*range.end());
    let hi = range.start().max(*range.end());
    let span = (hi - lo).max(f32::EPSILON);
    *value = (*value).clamp(lo, hi);

    let width = width.max(96.0);
    let enabled = ui.is_enabled();
    let font = FontId::new(11.0, FontFamily::Proportional);
    let readout_w = readout
        .map(|text| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), INK_MUTED)
                .size()
                .x
                + 10.0
        })
        .unwrap_or(0.0);
    let (rect, mut response) = ui.allocate_exact_size(
        Vec2::new(width, BRASS_SLIDER_HEIGHT),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let track = Rect::from_min_max(
        Pos2::new(rect.left(), rect.center().y - 4.0),
        Pos2::new(
            (rect.right() - readout_w).max(rect.left() + 40.0),
            rect.center().y + 4.0,
        ),
    );

    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        let mut moved = false;
        if let Some(pos) = response.interact_pointer_pos() {
            // A click on the readout stays inert; a drag past the end clamps.
            let on_track = pos.x >= track.left() - 4.0 && pos.x <= track.right() + 4.0;
            if response.dragged() || (response.clicked() && on_track) {
                let new = slider_value_at(
                    ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0),
                    lo,
                    hi,
                );
                if (new - *value).abs() > f32::EPSILON {
                    *value = new;
                    moved = true;
                }
            }
        }
        if moved {
            response.mark_changed();
        }
        if response.has_focus() {
            let (left, right, home, end) = ui.input(|input| {
                (
                    input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowDown),
                    input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowUp),
                    input.key_pressed(Key::Home),
                    input.key_pressed(Key::End),
                )
            });
            let step = span / 100.0;
            let mut moved = false;
            if left {
                *value = (*value - step).max(lo);
                moved = true;
            }
            if right {
                *value = (*value + step).min(hi);
                moved = true;
            }
            if home {
                *value = lo;
                moved = true;
            }
            if end {
                *value = hi;
                moved = true;
            }
            if moved {
                response.mark_changed();
            }
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
    }
    response
        .widget_info(|| egui::WidgetInfo::slider(enabled, *value as f64, readout.unwrap_or("")));

    let painter = ui.painter().with_clip_rect(rect.expand(2.0));
    draw_recessed_well(&painter, track, 4);
    let t = slider_fraction(*value, lo, hi);
    let thumb_r = 6.0;
    let travel = (track.width() - thumb_r * 2.0).max(1.0);
    let thumb_cx = track.left() + thumb_r + t * travel;

    // Warm amber active span inside the groove.
    let active = Rect::from_min_max(
        Pos2::new(track.left() + 1.5, track.top() + 1.5),
        Pos2::new(thumb_cx.max(track.left() + 2.0), track.bottom() - 1.5),
    );
    if active.width() > 1.0 {
        let mut out = Vec::new();
        push_rect(&mut out, active, 3, rgba(BRASS_MID, 0.85));
        push_vgrad(
            &mut out,
            Rect::from_min_size(active.min, Vec2::new(active.width(), active.height() * 0.5)),
            rgba(BRASS_HI, 0.55),
            Color32::TRANSPARENT,
        );
        push_rect(&mut out, active, 3, rgba(LED_AMBER, 0.10));
        painter.extend(out);
    }

    // Machined ticks on the inactive side.
    for k in 1..10 {
        let x = track.left() + track.width() * k as f32 / 10.0;
        if x > thumb_cx + thumb_r + 1.0 {
            painter.line_segment(
                [
                    Pos2::new(x, track.center().y - 2.0),
                    Pos2::new(x, track.center().y + 2.0),
                ],
                Stroke::new(1.0_f32, rgba(BRASS_HI, 0.14)),
            );
        }
    }

    // Knurled brass thumb.
    let c = Pos2::new(thumb_cx, track.center().y);
    painter.circle_filled(c + Vec2::new(0.0, 1.5), thumb_r + 0.8, black(0.55));
    painter.circle_filled(c, thumb_r + 0.6, BRASS_LO);
    painter.circle_filled(c, thumb_r - 0.4, BRASS_MID);
    painter.circle_filled(c + Vec2::new(-1.0, -1.2), thumb_r * 0.62, BRASS_HI);
    for k in 0..12 {
        let angle = std::f32::consts::TAU * k as f32 / 12.0;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [c + dir * (thumb_r - 2.3), c + dir * (thumb_r - 0.2)],
            Stroke::new(1.0_f32, rgba(BRASS_LO, 0.55)),
        );
    }
    painter.circle_filled(c, 1.6, rgba(VOID_DEEP, 0.55));
    painter.circle_filled(c + Vec2::new(-0.4, -0.4), 0.7, rgba(BRASS_HI, 0.90));
    if response.hovered() {
        painter.circle_stroke(c, thumb_r + 2.0, Stroke::new(1.0_f32, rgba(BRASS_HI, 0.35)));
    }
    if response.has_focus() {
        painter.circle_stroke(c, thumb_r + 3.0, Stroke::new(1.0_f32, rgba(BRASS_HI, 0.75)));
    }

    if let Some(text) = readout {
        painter
            .with_clip_rect(Rect::from_min_max(
                Pos2::new(track.right() + 4.0, rect.top()),
                rect.max,
            ))
            .text(
                Pos2::new(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
                text,
                font,
                if enabled { INK_MUTED } else { INK_DISABLED },
            );
    }
    if !enabled {
        painter.rect_filled(rect, CornerRadius::same(4), black(0.30));
    }
    response
}

/// Leading brass accent width on an active nav row.
pub const NAV_ACCENT_WIDTH: f32 = 3.0;

/// Active sidebar row: recessed walnut fill, a crisp 3px brass accent bar on
/// the leading edge, and warm parchment label ink ([`INK_PRIMARY`]).
///
/// Returns the content rect (inset past the accent bar) so callers place
/// their icon and label without re-deriving the geometry.
pub fn draw_subtle_nav_active(painter: &Painter, rect: Rect, radius: u8) -> Rect {
    let cr = CornerRadius::same(radius);
    painter.rect_filled(rect, cr, rgba(WELL_BG, 0.78));
    let mut out = Vec::with_capacity(4);
    push_vgrad(
        &mut out,
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0)),
        black(0.42),
        Color32::TRANSPARENT,
    );
    painter.extend(out);
    painter.rect_filled(rect, cr, rgba(BRASS_MID, 0.05));
    painter.line_segment(
        [
            Pos2::new(rect.left() + radius as f32, rect.bottom() - 0.5),
            Pos2::new(rect.right() - radius as f32, rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, rgba(WELL_RIM_HI, 0.35)),
    );
    let bar_h = (rect.height() - 10.0).max(0.0);
    if bar_h > 1.0 {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.top() + 5.0),
            Vec2::new(NAV_ACCENT_WIDTH, bar_h),
        );
        painter.rect_filled(bar, CornerRadius::same(1), BRASS_MID);
        painter.line_segment(
            [
                Pos2::new(bar.left() + 0.5, bar.top() + 1.0),
                Pos2::new(bar.left() + 0.5, bar.bottom() - 1.0),
            ],
            Stroke::new(1.0_f32, rgba(BRASS_HI, 0.70)),
        );
    }
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, rgba(VOID_DEEP, 0.55)),
        StrokeKind::Inside,
    );
    Rect::from_min_max(
        Pos2::new(rect.left() + NAV_ACCENT_WIDTH + 9.0, rect.top()),
        rect.max,
    )
}

/// Height of a standard shortcut keycap.
pub const KEYCAP_HEIGHT: f32 = 22.0;

/// Painter-level keycap: beveled dark-walnut chip with a high-contrast legend.
///
/// `rect` is the full cap including its 2px bottom rim. The legend is clipped
/// to the cap so oversized shortcuts never bleed into neighbouring content.
pub fn draw_keycap_at(painter: &Painter, rect: Rect, legend: &str, font: FontId) {
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    let radius = CornerRadius::same(3);
    painter.rect_filled(rect.translate(Vec2::new(0.0, 2.0)), radius, black(0.55));
    let body = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - 2.0));
    let mut out = Vec::new();
    push_vgrad(
        &mut out,
        body,
        Color32::from_rgb(0x2A, 0x1A, 0x10),
        Color32::from_rgb(0x14, 0x0C, 0x07),
    );
    painter.extend(out);
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left(), rect.bottom() - 2.0),
            Vec2::new(rect.width(), 2.0),
        ),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 3,
            se: 3,
        },
        Color32::from_rgb(0x07, 0x04, 0x03),
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + 3.0, rect.top() + 0.5),
            Pos2::new(rect.right() - 3.0, rect.top() + 0.5),
        ],
        Stroke::new(1.0_f32, rgba(WALNUT_HI, 0.70)),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgb(0x07, 0x04, 0x03)),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(Vec2::new(5.0, 1.0));
    if inner.width() > 1.0 {
        painter.with_clip_rect(inner).text(
            inner.center() + Vec2::new(0.0, -1.0),
            Align2::CENTER_CENTER,
            legend,
            font,
            INK_MUTED,
        );
    }
}

/// Allocate and draw a shortcut keycap sized to its legend.
pub fn draw_keycap(ui: &mut Ui, legend: &str) -> egui::Response {
    let font = FontId::new(11.0, FontFamily::Monospace);
    let galley = ui
        .painter()
        .layout_no_wrap(legend.to_owned(), font.clone(), INK_MUTED);
    let size = Vec2::new((galley.size().x + 16.0).max(24.0), KEYCAP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    draw_keycap_at(ui.painter(), rect, legend, font);
    response
}

/// Inner padding of an input well: text never touches the carved rim.
pub const INPUT_WELL_PADDING: Vec2 = Vec2::new(10.0, 7.0);

/// Recessed `#110B07` input well with hover and focus states.
///
/// Draws the sunken floor, inner shadows and bottom/right rim, then a 1px
/// brass focus ring (`BRASS_HI`). Returns the padded content rect: paint text
/// inside it (and clip to it) so long values never collide with the well
/// walls.
pub fn draw_input_well(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    focused: bool,
) -> Rect {
    draw_recessed_well(painter, rect, radius);
    if hovered && !focused {
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(radius),
            Stroke::new(1.0_f32, rgba(WELL_RIM_HI, 0.55)),
            StrokeKind::Inside,
        );
    }
    if focused {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(radius.saturating_add(1)),
            Stroke::new(2.0_f32, rgba(BRASS_HI, 0.14)),
            StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(radius),
            Stroke::new(1.0_f32, rgba(BRASS_HI, 0.85)),
            StrokeKind::Inside,
        );
    }
    let pad_x = INPUT_WELL_PADDING
        .x
        .min(((rect.width() - 2.0).max(0.0)) * 0.5);
    let pad_y = INPUT_WELL_PADDING
        .y
        .min(((rect.height() - 2.0).max(0.0)) * 0.5);
    Rect::from_min_max(
        rect.min + Vec2::new(pad_x, pad_y),
        rect.max - Vec2::new(pad_x, pad_y),
    )
}

/// Visible field label above an input: [`INK_MUTED`] with a 1px engraved
/// shadow so it stays crisp over walnut grain. Returns the drawn rect.
pub fn draw_field_label(painter: &Painter, pos: Pos2, text: &str, font_id: FontId) -> Rect {
    painter.text(
        pos + Vec2::new(0.0, 1.0),
        Align2::LEFT_BOTTOM,
        text,
        font_id.clone(),
        rgba(INK_SHADOW, 0.75),
    );
    painter.text(pos, Align2::LEFT_BOTTOM, text, font_id, INK_MUTED)
}

/// [`draw_field_label`] as a normal Ui row, with 2px breathing room below.
pub fn field_label(ui: &mut Ui, text: &str) -> egui::Response {
    let font = FontId::new(11.0, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), INK_MUTED);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(galley.size().x, galley.size().y + 2.0),
        Sense::hover(),
    );
    draw_field_label(
        ui.painter(),
        Pos2::new(rect.left(), rect.top() + galley.size().y),
        text,
        font,
    );
    response
}

// --- Floating HUD -----------------------------------------------------------

const LIGHT_HUD_W: f32 = 460.0;
const LIGHT_HUD_H: f32 = 92.0;

/// Tape-deck HUD carved in dark walnut with brass trim.
pub fn draw_tape_hud_light(
    ui: &mut Ui,
    painter: &Painter,
    _art: &RadioArt,
    shell: Rect,
    model: &HudModel,
    cmd_tx: &Sender<AppCommand>,
    time: f32,
) {
    let _ = (LIGHT_HUD_W, LIGHT_HUD_H);
    let recording = model.recording;
    let processing = model.transcribing;
    let meeting = model.meeting;
    let active = recording || meeting;
    let origin = shell.min;

    draw_focal_deck(painter, shell, 8);

    // Brass inlay separation between the deck and its controls.
    draw_brass_divider(
        painter,
        shell.left() + 8.0,
        shell.right() - 8.0,
        shell.bottom() - 3.5,
    );

    // Recording edge: warm amber inlay line around the shell.
    if recording {
        let pulse = 0.45 + 0.35 * (time * 5.2).sin().abs();
        painter.rect_stroke(
            shell.shrink(2.0),
            CornerRadius::same(8),
            Stroke::new(1.4_f32, rgba(LED_AMBER, pulse)),
            StrokeKind::Inside,
        );
    }

    // VU glass in a recessed well (14,14,96,38).
    let vu_rect = Rect::from_min_size(origin + Vec2::new(14.0, 14.0), Vec2::new(96.0, 38.0));
    draw_recessed_well(painter, vu_rect, 5);
    let glass = vu_rect.shrink(2.6);
    let vu_level = if active {
        model.level.clamp(0.0, 1.0)
    } else if processing {
        0.02
    } else {
        0.05
    };
    draw_vu_light(painter, glass, vu_level, active, time);
    painter.text(
        origin + Vec2::new(14.5, 54.5),
        Align2::LEFT_TOP,
        "LEVEL",
        FontId::new(7.5, FontFamily::Name("slab".into())),
        INK_MUTED,
    );

    // REC lamp + counter.
    let lamp = origin + Vec2::new(126.0, 22.0);
    let (lamp_color, is_on) = if processing {
        (LED_GREEN, true)
    } else if meeting {
        (LED_RED, true)
    } else if recording {
        (LED_AMBER, true)
    } else {
        (LED_AMBER, false)
    };
    draw_led_indicator(painter, lamp, 3.6, lamp_color, is_on);
    let (digit_w, digit_h) = if meeting { (9.0, 19.0) } else { (11.0, 20.0) };
    draw_time_counter_light(
        painter,
        origin + Vec2::new(136.0, 12.0),
        model.elapsed,
        meeting,
        digit_w,
        digit_h,
        if active || processing { 1.0 } else { 0.62 },
    );

    // State line.
    let (state_text, state_color) = if meeting {
        ("MEET", LED_RED)
    } else if processing {
        ("PROC", LED_GREEN)
    } else if recording && model.locked {
        ("FREE", LED_AMBER)
    } else if recording {
        ("REC", LED_AMBER)
    } else {
        ("IDLE", INK_DISABLED)
    };
    let state_pos = origin + Vec2::new(124.0, 36.5);
    text_engraved(
        painter,
        state_pos,
        Align2::LEFT_TOP,
        state_text,
        FontId::new(9.5, FontFamily::Name("slab".into())),
        state_color,
    );
    if processing {
        for i in 0..3 {
            let phase = ((time * 2.5) - i as f32 * 0.22).rem_euclid(1.0);
            let a = (1.0 - (phase * 2.0 - 1.0).abs()).clamp(0.2, 1.0);
            painter.circle_filled(
                Pos2::new(state_pos.x + 42.0 + i as f32 * 6.0, state_pos.y + 4.5),
                1.7,
                rgba(LED_GREEN, a),
            );
        }
    }

    // Waveform: amber bars on the walnut face.
    let wave_origin = origin + Vec2::new(212.0, 20.0);
    let wave_center_y = wave_origin.y + 9.0;
    let level_gain = if active {
        (0.28 + model.level * 1.5).clamp(0.3, 1.6)
    } else {
        0.12
    };
    for i in 0..24usize {
        let phase = i as f32 * 0.73;
        let n = radio_hash(i as i32, (time * 6.0) as i32, 41);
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
            1.0 + n * 1.4
        }
        .clamp(1.0, 18.0)
            * 0.5;
        let x = wave_origin.x + i as f32 * 5.0 + 1.5;
        let bar_color = if processing {
            rgba(LED_GREEN, 0.35)
        } else if active {
            rgba(LED_AMBER, 0.85)
        } else {
            rgba(INK_DISABLED, 0.45)
        };
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x - 1.5, wave_center_y - amp),
                Pos2::new(x + 1.5, wave_center_y + amp),
            ),
            CornerRadius::same(1),
            bar_color,
        );
        if active {
            let cap = rgba(HILITE, 0.55);
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x - 1.5, wave_center_y - amp), Vec2::new(3.0, 1.2)),
                CornerRadius::ZERO,
                cap,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x - 1.5, wave_center_y + amp - 1.2),
                    Vec2::new(3.0, 1.2),
                ),
                CornerRadius::ZERO,
                cap,
            );
        }
    }

    // Live transcript tail (124,53,204,18) in a shallow recessed well.
    let live_rect = Rect::from_min_size(origin + Vec2::new(124.0, 53.0), Vec2::new(204.0, 18.0));
    draw_recessed_well(painter, live_rect, 3);
    let live_font = FontId::new(12.5, FontFamily::Name("serif".into()));
    let live_color = if active {
        INK_PRIMARY
    } else if processing {
        INK_MUTED
    } else {
        INK_DISABLED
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
        Pos2::new(live_rect.left() + 3.0, live_rect.center().y),
        Align2::LEFT_CENTER,
        &fitted,
        live_font.clone(),
        live_color,
    );
    if recording {
        let blink = (time * 2.0).fract() < 0.53;
        if blink {
            let text_w = painter
                .layout_no_wrap(fitted.clone(), live_font, live_color)
                .size()
                .x;
            let caret_x = (live_rect.left() + 3.0 + text_w + 2.0).min(live_rect.right() - 1.0);
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(caret_x, live_rect.top() + 2.0),
                    Vec2::new(2.0, 14.0),
                ),
                CornerRadius::ZERO,
                LED_AMBER,
            );
        }
    }

    // Transport keys: brass STOP and oxblood CANCEL.
    let stop_rect = Rect::from_min_size(origin + Vec2::new(368.0, 14.0), Vec2::new(32.0, 30.0));
    let cancel_rect = Rect::from_min_size(origin + Vec2::new(404.0, 14.0), Vec2::new(32.0, 30.0));
    let stop_resp = wood_key_button(
        ui,
        stop_rect,
        ui.id().with("hud-stop"),
        "stop",
        "STOP",
        Tone::Gold,
        !processing,
    );
    if stop_resp.clicked() && !processing {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Stop));
    }
    let cancel_resp = wood_key_button(
        ui,
        cancel_rect,
        ui.id().with("hud-cancel"),
        "cancel",
        "CANCEL",
        Tone::Danger,
        true,
    );
    if cancel_resp.clicked() {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Cancel));
    }

    // Hands-free toggle (recessed track, walnut knob) + RAW checkbox.
    let rocker_rect = Rect::from_min_size(origin + Vec2::new(368.0, 51.0), Vec2::new(68.0, 16.0));
    let rocker = ui.interact(rocker_rect, ui.id().with("hud-rocker"), Sense::click());
    if rocker.hovered() && recording {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let track = Rect::from_min_size(rocker_rect.min, Vec2::new(30.0, 15.0));
    let t = ui.ctx().animate_bool_responsive(rocker.id, model.locked);
    draw_recessed_well(painter, track, 7);
    if model.locked {
        let fill = Rect::from_min_size(
            Pos2::new(track.left() + 2.0, track.top() + 2.0),
            Vec2::new((track.width() - 4.0) * 0.58, track.height() - 4.0),
        );
        painter.rect_filled(fill, CornerRadius::same(5), BRASS_MID);
    }
    let knob_d = track.height() - 4.0;
    let cx = egui::lerp(
        (track.left() + 2.0 + knob_d * 0.5)..=(track.right() - 2.0 - knob_d * 0.5),
        t,
    );
    let knob = Rect::from_center_size(Pos2::new(cx, track.center().y), Vec2::splat(knob_d));
    draw_wood_button(
        painter,
        knob,
        BtnState::from_flags(rocker.hovered(), false, true),
    );
    painter.text(
        Pos2::new(track.right() + 5.0, rocker_rect.center().y),
        Align2::LEFT_CENTER,
        "FREE",
        FontId::new(7.0, FontFamily::Name("slab".into())),
        if model.locked {
            INK_PRIMARY
        } else {
            INK_DISABLED
        },
    );
    if rocker.clicked() && recording {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::ToggleLock));
    }
    let raw_rect = Rect::from_min_size(origin + Vec2::new(334.0, 51.5), Vec2::new(28.0, 15.0));
    let raw = ui.interact(raw_rect, ui.id().with("hud-raw"), Sense::click());
    if raw.hovered() && recording {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let cb = Rect::from_min_size(raw_rect.min, Vec2::splat(13.0));
    draw_checkbox(painter, cb, model.raw_mode);
    painter.text(
        Pos2::new(cb.right() + 3.0, raw_rect.center().y),
        Align2::LEFT_CENTER,
        "RAW",
        FontId::new(7.0, FontFamily::Name("slab".into())),
        if model.raw_mode {
            INK_PRIMARY
        } else {
            INK_DISABLED
        },
    );
    if raw.clicked() && recording {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::ToggleRaw));
    }

    // Processing progress pill: recessed track with a brass fill.
    if processing {
        let track = Rect::from_min_size(origin + Vec2::new(124.0, 77.0), Vec2::new(206.0, 6.0));
        draw_recessed_well(painter, track, 3);
        let w = 56.0;
        let travel = (track.width() - w - 4.0).max(1.0);
        let p = (time * 0.65).fract();
        let bar = Rect::from_min_size(
            Pos2::new(track.left() + 2.0 + travel * p, track.top() + 1.5),
            Vec2::new(w, track.height() - 3.0),
        );
        let mut out = Vec::new();
        push_rect(&mut out, bar, 2, BRASS_MID);
        push_vgrad(&mut out, bar, rgba(BRASS_HI, 0.6), Color32::TRANSPARENT);
        painter.extend(out);
    }
}

fn radio_hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

/// 7-segment counter tuned for dark walnut: amber VFD segments on a dark well.
pub fn draw_time_counter_light(
    painter: &Painter,
    origin: Pos2,
    elapsed: Duration,
    show_hours: bool,
    digit_w: f32,
    digit_h: f32,
    alpha: f32,
) {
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
    let lit = rgba(LED_AMBER, alpha);
    let core = rgba(Color32::from_rgb(0xFF, 0xC9, 0x6B), alpha * 0.9);
    let unlit = Color32::from_rgb(0x3A, 0x24, 0x08);
    for (gi, (a, b)) in groups.iter().enumerate() {
        if gi > 0 {
            let cx = x + colon_w * 0.5 - 1.0;
            let col = rgba(LED_AMBER, alpha * 0.8);
            painter.circle_filled(Pos2::new(cx, origin.y + digit_h * 0.32), 1.2, col);
            painter.circle_filled(Pos2::new(cx, origin.y + digit_h * 0.70), 1.2, col);
            x += colon_w;
        }
        for digit in [*a, *b] {
            let rect = Rect::from_min_size(Pos2::new(x, origin.y), Vec2::new(digit_w, digit_h));
            draw_seven_seg(painter, rect, digit, lit, core, unlit, 1.0);
            x += digit_w + gap;
        }
    }
}

/// Carved walnut transport key with a brass face for primary actions.
pub fn wood_key_button(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    glyph: &str,
    caption: &str,
    tone: Tone,
    enabled: bool,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = resp.hovered() && enabled;
    let pressed = resp.is_pointer_button_down_on() && enabled;
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(3.0));
    let face = draw_face(&painter, rect, 5, hovered, pressed, enabled, tone);
    let center = face.center();
    let on_brass = tone == Tone::Gold;
    let dark = if !enabled {
        INK_DISABLED
    } else if on_brass {
        INK_ON_BRASS
    } else {
        INK_PRIMARY
    };
    let glyph_center = if caption.is_empty() {
        center
    } else {
        Pos2::new(center.x, center.y - 4.5)
    };
    match glyph {
        "stop" => {
            let s = if caption.is_empty() { 10.0 } else { 8.0 };
            painter.rect_filled(
                Rect::from_center_size(glyph_center, Vec2::splat(s)),
                CornerRadius::same(2),
                dark,
            );
        }
        "cancel" => {
            let s = if caption.is_empty() { 5.2 } else { 4.2 };
            let stroke = Stroke::new(2.0_f32, dark);
            painter.line_segment(
                [
                    glyph_center + Vec2::new(-s, -s),
                    glyph_center + Vec2::new(s, s),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    glyph_center + Vec2::new(-s, s),
                    glyph_center + Vec2::new(s, -s),
                ],
                stroke,
            );
        }
        other => {
            painter.text(
                glyph_center,
                Align2::CENTER_CENTER,
                other,
                FontId::new(11.0, FontFamily::Name("slab".into())),
                dark,
            );
        }
    }
    if !caption.is_empty() {
        painter.text(
            Pos2::new(center.x, face.bottom() - 5.5),
            Align2::CENTER_CENTER,
            caption,
            FontId::new(6.5, FontFamily::Name("slab".into())),
            if on_brass { INK_ON_BRASS } else { INK_MUTED },
        );
    }
    resp
}

/// Classic slim HUD (300×44) in dark walnut.
pub fn draw_classic_hud_light(
    ui: &mut Ui,
    painter: &Painter,
    _art: &RadioArt,
    shell: Rect,
    model: &HudModel,
    cmd_tx: &Sender<AppCommand>,
    time: f32,
) {
    let origin = shell.min;
    let active = model.recording || model.meeting;
    draw_section_panel(painter, shell, 6);
    let state_color = if model.transcribing {
        LED_GREEN
    } else {
        LED_AMBER
    };
    draw_led_indicator(
        painter,
        origin + Vec2::new(16.0, 22.0),
        3.4,
        state_color,
        model.recording || model.meeting || model.transcribing,
    );
    text_engraved(
        painter,
        origin + Vec2::new(27.0, 22.0),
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
        FontId::new(9.0, FontFamily::Name("slab".into())),
        INK_PRIMARY,
    );
    draw_time_counter_light(
        painter,
        origin + Vec2::new(72.0, 15.0),
        model.elapsed,
        model.meeting,
        if model.meeting { 8.0 } else { 9.5 },
        15.0,
        1.0,
    );
    for i in 0..12usize {
        let n = radio_hash(i as i32, (time * 6.0) as i32, 53);
        let amp = if active {
            (2.0 + 11.0 * (0.3 + model.level) * n).clamp(2.0, 12.0) * 0.5
        } else {
            1.5
        };
        let x = origin.x + 160.0 + i as f32 * 4.5;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x, 22.0 - amp), Pos2::new(x + 2.5, 22.0 + amp)),
            CornerRadius::same(1),
            if active {
                rgba(LED_AMBER, 0.85)
            } else {
                rgba(INK_DISABLED, 0.5)
            },
        );
    }
    let stop_rect = Rect::from_min_size(origin + Vec2::new(268.0, 11.0), Vec2::new(24.0, 22.0));
    let stop = wood_key_button(
        ui,
        stop_rect,
        ui.id().with("hud-classic-stop-light"),
        "stop",
        "",
        Tone::Gold,
        !model.transcribing,
    );
    if stop.clicked() && !model.transcribing {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Stop));
    }
    let _ = KeyTone::Stop;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walnut_tile_is_rgba_and_non_uniform() {
        let buf = generate_walnut_tile_rgba(64, 64, 32, 1.0, 17, true);
        assert_eq!(buf.len(), 64 * 64 * 4);
        let first = [buf[0], buf[1], buf[2], buf[3]];
        assert!(
            buf.as_chunks::<4>().0.iter().any(|px| px != &first),
            "procedural walnut must not be a flat fill"
        );
    }

    fn channel_luminance(c: u8) -> f32 {
        let c = c as f32 / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(c: Color32) -> f32 {
        0.2126 * channel_luminance(c.r())
            + 0.7152 * channel_luminance(c.g())
            + 0.0722 * channel_luminance(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn ink_contrast_meets_floor_on_walnut() {
        for surface in [WALNUT_MID, WALNUT_DARK] {
            for ink in [INK_PRIMARY, INK_MUTED, INK_HINT, INK_DISABLED] {
                assert!(
                    contrast(ink, surface) >= 4.5,
                    "{ink:?} on {surface:?} is {:.2}:1, below 4.5:1",
                    contrast(ink, surface)
                );
            }
        }
        assert!(contrast(INK_ON_BRASS, BRASS_MID) >= 4.5);
        assert!(contrast(INK_ON_BRASS, BRASS_HI) >= 4.5);
        assert!(contrast(DANGER_INK, Color32::from_rgb(0x4A, 0x1E, 0x18)) >= 4.5);
    }

    #[test]
    fn slider_maps_range_endpoints() {
        assert!((slider_value_at(0.0, 2.0, 6.0) - 2.0).abs() < 1e-6);
        assert!((slider_value_at(1.0, 2.0, 6.0) - 6.0).abs() < 1e-6);
        assert!((slider_fraction(4.0, 2.0, 6.0) - 0.5).abs() < 1e-6);
        assert_eq!(slider_fraction(9.0, 2.0, 6.0), 1.0);
        assert_eq!(slider_fraction(-1.0, 2.0, 6.0), 0.0);
    }
}
