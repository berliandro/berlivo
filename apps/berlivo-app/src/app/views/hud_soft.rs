//! Same-frame software renderer for the floating HUD bar.
//!
//! eframe's screenshot readback only returns a viewport framebuffer on the
//! *next* pass, which put an extra frame (~33 ms) between a state change and
//! the layered desktop window. Instead the HUD runs its own private
//! [`egui::Context`] directly inside the GUI frame, tessellates the clean bar
//! and rasterises the resulting meshes (gradients, grain, gloss, text) into a
//! premultiplied sRGB RGBA bitmap that is uploaded to the Win32 layered window
//! immediately — no off-screen viewport, no readback pass, no added latency.
//!
//! The rasteriser mirrors `egui_glow`: gamma-space vertex × texture multiply,
//! premultiplied-alpha blending (`rgb = src + dst·(1−srcA)`,
//! `a = srcA·(1−dstA) + dstA`), linear texture filtering with clamp/repeat
//! wrap, and the same pixel-rounded scissor rectangles.

use std::collections::HashMap;

use eframe::egui::{self, Context, ImageData, Pos2, Rect, TextureId};

use super::super::hardware::typography;

/// One managed texture (font atlas or procedural grain) kept on the CPU.
struct SoftTexture {
    w: usize,
    h: usize,
    /// Row-major premultiplied sRGB RGBA.
    pixels: Vec<[u8; 4]>,
    repeat: bool,
}

pub struct SoftHud {
    ctx: Context,
    textures: HashMap<TextureId, SoftTexture>,
    pixels: Vec<u8>,
}

impl SoftHud {
    pub fn new() -> Self {
        let ctx = Context::default();
        typography::install(&ctx);
        Self {
            ctx,
            textures: HashMap::new(),
            pixels: Vec::new(),
        }
    }

    /// Run one egui pass (`build`) at logical `width` × `height` and rasterise
    /// it into a premultiplied sRGB RGBA bitmap at `round(size × ppp)`.
    pub fn paint(
        &mut self,
        width: f32,
        height: f32,
        ppp: f32,
        time: f64,
        build: impl FnOnce(&Context),
    ) -> (&[u8], usize, usize) {
        let px_w = ((width * ppp).round() as usize).max(1);
        let px_h = ((height * ppp).round() as usize).max(1);
        self.pixels.clear();
        self.pixels.resize(px_w * px_h * 4, 0);

        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height))),
            time: Some(time),
            ..Default::default()
        };
        if let Some(viewport) = raw.viewports.get_mut(&egui::ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(ppp);
        }
        let mut build = Some(build);
        let output = self.ctx.run(raw, |ctx| {
            if let Some(build) = build.take() {
                build(ctx);
            }
        });
        let primitives = self.ctx.tessellate(output.shapes, ppp);
        for (id, delta) in &output.textures_delta.set {
            self.apply_delta(*id, delta);
        }
        for id in &output.textures_delta.free {
            self.textures.remove(id);
        }
        let Self {
            textures, pixels, ..
        } = self;
        rasterize(pixels, px_w, px_h, ppp, &primitives, textures);
        (&self.pixels, px_w, px_h)
    }

    fn apply_delta(&mut self, id: TextureId, delta: &egui::epaint::ImageDelta) {
        let (iw, ih, data): (usize, usize, Vec<[u8; 4]>) = match &delta.image {
            ImageData::Color(image) => (
                image.size[0],
                image.size[1],
                image.pixels.iter().map(|p| p.to_array()).collect(),
            ),
            ImageData::Font(image) => (
                image.size[0],
                image.size[1],
                image.srgba_pixels(None).map(|p| p.to_array()).collect(),
            ),
        };
        if iw == 0 || ih == 0 {
            return;
        }
        let repeat = matches!(delta.options.wrap_mode, egui::TextureWrapMode::Repeat);
        if let Some([x, y]) = delta.pos {
            let Some(tex) = self.textures.get_mut(&id) else {
                // No base image seen yet: allocate a canvas big enough for the
                // patch (guards against an unexpected partial-only delta).
                let w = x + iw;
                let h = y + ih;
                let mut pixels = vec![[0u8; 4]; w * h];
                for row in 0..ih {
                    let dst = (y + row) * w + x;
                    pixels[dst..dst + iw].copy_from_slice(&data[row * iw..(row + 1) * iw]);
                }
                self.textures.insert(
                    id,
                    SoftTexture {
                        w,
                        h,
                        pixels,
                        repeat,
                    },
                );
                return;
            };
            if x + iw > tex.w || y + ih > tex.h {
                return;
            }
            for row in 0..ih {
                let dst = (y + row) * tex.w + x;
                tex.pixels[dst..dst + iw].copy_from_slice(&data[row * iw..(row + 1) * iw]);
            }
            tex.repeat = repeat;
        } else {
            self.textures.insert(
                id,
                SoftTexture {
                    w: iw,
                    h: ih,
                    pixels: data,
                    repeat,
                },
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Triangle rasteriser

fn edge(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// Bilinear texture sample with clamp / repeat wrap, premultiplied RGBA in
/// gamma space (matching GL_LINEAR on the uploaded sRGB bytes).
fn sample(tex: &SoftTexture, u: f32, v: f32) -> [f32; 4] {
    if tex.w == 0 || tex.h == 0 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let x = u * tex.w as f32 - 0.5;
    let y = v * tex.h as f32 - 0.5;
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let x0 = x0 as i32;
    let y0 = y0 as i32;
    let idx = |i: i32, n: i32| -> usize {
        if tex.repeat {
            i.rem_euclid(n) as usize
        } else {
            i.clamp(0, n - 1) as usize
        }
    };
    let w = tex.w as i32;
    let h = tex.h as i32;
    let xa = idx(x0, w);
    let xb = idx(x0 + 1, w);
    let ya = idx(y0, h);
    let yb = idx(y0 + 1, h);
    let p00 = tex.pixels[ya * tex.w + xa];
    let p10 = tex.pixels[ya * tex.w + xb];
    let p01 = tex.pixels[yb * tex.w + xa];
    let p11 = tex.pixels[yb * tex.w + xb];
    let mut out = [0.0_f32; 4];
    for c in 0..4 {
        let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
        let bot = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
        out[c] = (top * (1.0 - fy) + bot * fy) / 255.0;
    }
    out
}

fn rasterize(
    dst: &mut [u8],
    px_w: usize,
    px_h: usize,
    ppp: f32,
    primitives: &[egui::ClippedPrimitive],
    textures: &HashMap<TextureId, SoftTexture>,
) {
    for cp in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &cp.primitive else {
            continue;
        };
        let Some(tex) = textures.get(&mesh.texture_id) else {
            continue;
        };
        // Same pixel-rounded scissor as egui_glow::set_clip_rect.
        let cr = cp.clip_rect;
        let cl = |v: f32| (v * ppp).round();
        let min_x = cl(cr.min.x).clamp(0.0, px_w as f32) as i32;
        let min_y = cl(cr.min.y).clamp(0.0, px_h as f32) as i32;
        let max_x = cl(cr.max.x).clamp(min_x as f32, px_w as f32) as i32;
        let max_y = cl(cr.max.y).clamp(min_y as f32, px_h as f32) as i32;
        if min_x >= max_x || min_y >= max_y {
            continue;
        }
        for tri in mesh.indices.as_chunks::<3>().0 {
            let (Some(a), Some(b), Some(c)) = (
                mesh.vertices.get(tri[0] as usize),
                mesh.vertices.get(tri[1] as usize),
                mesh.vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            let pa = [a.pos.x * ppp, a.pos.y * ppp];
            let pb = [b.pos.x * ppp, b.pos.y * ppp];
            let pc = [c.pos.x * ppp, c.pos.y * ppp];
            let signed = edge(pa, pb, pc);
            if signed.abs() < 1e-6 {
                continue;
            }
            // Normalise winding so the edge tests below are all >= 0 inside.
            let (pb, pc, b, c, area) = if signed < 0.0 {
                (pc, pb, c, b, -signed)
            } else {
                (pb, pc, b, c, signed)
            };
            let xs = [pa[0], pb[0], pc[0]];
            let ys = [pa[1], pb[1], pc[1]];
            let tx0 = (xs[0].min(xs[1]).min(xs[2]).floor() as i32).max(min_x);
            let tx1 = (xs[0].max(xs[1]).max(xs[2]).ceil() as i32).min(max_x);
            let ty0 = (ys[0].min(ys[1]).min(ys[2]).floor() as i32).max(min_y);
            let ty1 = (ys[0].max(ys[1]).max(ys[2]).ceil() as i32).min(max_y);
            if tx0 >= tx1 || ty0 >= ty1 {
                continue;
            }
            let ca = a.color.to_array();
            let cb = b.color.to_array();
            let cc = c.color.to_array();
            let cf = |v: u8| v as f32 / 255.0;
            let (ra, ga, ba, aa) = (cf(ca[0]), cf(ca[1]), cf(ca[2]), cf(ca[3]));
            let (rb, gb, bb, ab) = (cf(cb[0]), cf(cb[1]), cf(cb[2]), cf(cb[3]));
            let (rc, gc, bc, ac) = (cf(cc[0]), cf(cc[1]), cf(cc[2]), cf(cc[3]));
            for y in ty0..ty1 {
                let py = y as f32 + 0.5;
                for x in tx0..tx1 {
                    let px = x as f32 + 0.5;
                    // Half-open coverage: sample the edge tests a hair to the
                    // lower-right so shared mesh edges never double-blend the
                    // same pixel (top-left fill rule equivalent).
                    let sx = px + 1e-4;
                    let sy = py + 1e-4;
                    if edge(pb, pc, [sx, sy]) < 0.0
                        || edge(pc, pa, [sx, sy]) < 0.0
                        || edge(pa, pb, [sx, sy]) < 0.0
                    {
                        continue;
                    }
                    let p = [px, py];
                    let l0 = edge(pb, pc, p) / area;
                    let l1 = edge(pc, pa, p) / area;
                    let l2 = 1.0 - l0 - l1;
                    let cr = ra * l0 + rb * l1 + rc * l2;
                    let cg = ga * l0 + gb * l1 + gc * l2;
                    let cbv = ba * l0 + bb * l1 + bc * l2;
                    let calpha = aa * l0 + ab * l1 + ac * l2;
                    if calpha <= 0.0 && cr <= 0.0 && cg <= 0.0 && cbv <= 0.0 {
                        continue;
                    }
                    let u = a.uv.x * l0 + b.uv.x * l1 + c.uv.x * l2;
                    let v = a.uv.y * l0 + b.uv.y * l1 + c.uv.y * l2;
                    let t = sample(tex, u, v);
                    let src = [cr * t[0], cg * t[1], cbv * t[2], calpha * t[3]];
                    if src[3] <= 1.0 / 1024.0 {
                        continue;
                    }
                    let o = (y as usize * px_w + x as usize) * 4;
                    let inv = 1.0 - src[3];
                    // RGB: ONE, ONE_MINUS_SRC_ALPHA (premultiplied over).
                    for c in 0..3 {
                        let d = dst[o + c] as f32 / 255.0;
                        dst[o + c] = ((src[c] + d * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    }
                    // Alpha: ONE_MINUS_DST_ALPHA, ONE (matches egui_glow).
                    let da = dst[o + 3] as f32 / 255.0;
                    dst[o + 3] = ((src[3] * (1.0 - da) + da).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
    }
}
