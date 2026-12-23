//! Low-level vector paint helpers: gradients, polygons, arcs, grain.
//!
//! Everything here is pure [`egui`] geometry (`Mesh`, `Shape`) - no raster
//! assets, no blur filters and no extra crates. Gradients are built from
//! clipped convex strips (linear) or triangle rings (radial) so colour
//! interpolation stays faithful in the glow renderer.

use eframe::egui::epaint::Vertex;
use eframe::egui::{
    self, Color32, Context, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle,
    TextureId, TextureOptions, Vec2,
};

use super::tokens;

/// 128 px grain tile (logical points) shared by every aluminum surface.
pub const GRAIN_TILE: f32 = 128.0;

// ---------------------------------------------------------------------------
// Color helpers

/// Scale an (assumed opaque) token colour by `alpha` (0..=1) into egui's
/// gamma-space premultiplied [`Color32`]. `Color32::from_rgba_unmultiplied`
/// premultiplies in linear light, which egui's gamma-space shader blend then
/// over-brightens; doing it directly in sRGB bytes keeps soft washes, shadows
/// and speculars at their intended opacity.
pub fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    let [r, g, b, ca] = color.to_srgba_unmultiplied();
    let scale = |c: u8| ((c as u32 * a as u32) / 255) as u8;
    // Respect a source alpha if the input was already translucent.
    let eff = ((a as u32 * ca as u32) / 255) as u8;
    Color32::from_rgba_premultiplied(scale(r), scale(g), scale(b), eff)
}

/// Replace the alpha of an already premultiplied-friendly color.
pub fn tinted(color: Color32, alpha: f32) -> Color32 {
    with_alpha(color, alpha)
}

/// Blend two (gamma-space premultiplied) colors channel-wise.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// Sample a multi-stop gradient (stops sorted by offset ascending).
pub fn sample_stops(stops: &[(f32, Color32)], t: f32) -> Color32 {
    if stops.is_empty() {
        return Color32::TRANSPARENT;
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let (o0, c0) = pair[0];
        let (o1, c1) = pair[1];
        if t <= o1 {
            let span = (o1 - o0).max(f32::EPSILON);
            return mix(c0, c1, (t - o0) / span);
        }
    }
    stops[stops.len() - 1].1
}

/// Brightness shift for bevel highlights (delta in -1..=1).
pub fn shade(color: Color32, delta: f32) -> Color32 {
    let target = if delta >= 0.0 {
        Color32::from_rgb(255, 255, 255)
    } else {
        Color32::from_rgb(0, 0, 0)
    };
    mix(color, target, delta.abs())
}

// ---------------------------------------------------------------------------
// Scalar helpers

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < f32::EPSILON {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Point on a circle; degrees, 0 = right, positive clockwise on screen.
pub fn polar(center: Pos2, radius: f32, deg: f32) -> Pos2 {
    let rad = deg.to_radians();
    center + Vec2::new(radius * rad.cos(), radius * rad.sin())
}

/// Shrink a rect toward its center (negative = expand).
pub fn rect_shrunk(rect: Rect, dx: f32, dy: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.left() + dx, rect.top() + dy),
        Pos2::new(rect.right() - dx, rect.bottom() - dy),
    )
}

// ---------------------------------------------------------------------------
// Polygons

/// Boundary of a rounded rectangle (clockwise on screen, y down).
pub fn round_rect_poly(rect: Rect, radii: CornerRadius, segs: usize) -> Vec<Pos2> {
    let segs = segs.max(2);
    let max_r = rect.width().min(rect.height()) * 0.5;
    let nw = (radii.nw as f32).clamp(0.0, max_r);
    let ne = (radii.ne as f32).clamp(0.0, max_r);
    let sw = (radii.sw as f32).clamp(0.0, max_r);
    let se = (radii.se as f32).clamp(0.0, max_r);
    let mut pts = Vec::with_capacity(4 * (segs + 1));
    let arc = |center: Pos2, r: f32, start: f32, out: &mut Vec<Pos2>| {
        if r <= 0.05 {
            out.push(center);
            return;
        }
        for i in 0..=segs {
            let a = start + 90.0 * i as f32 / segs as f32;
            out.push(polar(center, r, a));
        }
    };
    arc(
        Pos2::new(rect.left() + nw, rect.top() + nw),
        nw,
        180.0,
        &mut pts,
    );
    arc(
        Pos2::new(rect.right() - ne, rect.top() + ne),
        ne,
        270.0,
        &mut pts,
    );
    arc(
        Pos2::new(rect.right() - se, rect.bottom() - se),
        se,
        0.0,
        &mut pts,
    );
    arc(
        Pos2::new(rect.left() + sw, rect.bottom() - sw),
        sw,
        90.0,
        &mut pts,
    );
    // Drop consecutive duplicates (zero-radius corners).
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_none_or(|q: &Pos2| q.distance(p) > 0.01) {
            out.push(p);
        }
    }
    if out.len() > 1 && out[0].distance(*out.last().unwrap()) <= 0.01 {
        out.pop();
    }
    out
}

pub fn circle_poly(center: Pos2, radius: f32, segs: usize) -> Vec<Pos2> {
    let segs = segs.max(8);
    (0..segs)
        .map(|i| polar(center, radius, 360.0 * i as f32 / segs as f32))
        .collect()
}

/// Keep the part of `poly` where `a*x + b*y + c >= 0`.
pub fn clip_halfplane(poly: &[Pos2], a: f32, b: f32, c: f32) -> Vec<Pos2> {
    if poly.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(poly.len() + 2);
    let eval = |p: Pos2| a * p.x + b * p.y + c;
    let mut prev = *poly.last().unwrap();
    let mut prev_d = eval(prev);
    for &cur in poly {
        let cur_d = eval(cur);
        let prev_in = prev_d >= 0.0;
        let cur_in = cur_d >= 0.0;
        if prev_in != cur_in {
            let denom = prev_d - cur_d;
            if denom.abs() > f32::EPSILON {
                let t = (prev_d / denom).clamp(0.0, 1.0);
                out.push(Pos2::new(
                    prev.x + (cur.x - prev.x) * t,
                    prev.y + (cur.y - prev.y) * t,
                ));
            }
        }
        if cur_in {
            out.push(cur);
        }
        prev = cur;
        prev_d = cur_d;
    }
    out
}

/// Intersect convex polygon `subject` with convex polygon `clip`.
pub fn clip_convex(subject: &[Pos2], clip: &[Pos2]) -> Vec<Pos2> {
    if subject.is_empty() || clip.len() < 3 {
        return Vec::new();
    }
    let mut out = subject.to_vec();
    for i in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        let (nx, ny) = (-(b.y - a.y), b.x - a.x);
        // For clockwise screen polygons, interior normal is (-dy, dx) with
        // y down? Evaluate a known interior point (the centroid) to pick sign.
        let cx: f32 = clip.iter().map(|p| p.x).sum::<f32>() / clip.len() as f32;
        let cy: f32 = clip.iter().map(|p| p.y).sum::<f32>() / clip.len() as f32;
        let sign = if nx * (cx - a.x) + ny * (cy - a.y) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let c = -(nx * a.x + ny * a.y);
        out = clip_halfplane(&out, nx * sign, ny * sign, c * sign);
    }
    out
}

/// Axis-aligned rectangle polygon (clockwise on screen).
pub fn rect_poly(rect: Rect) -> [Pos2; 4] {
    [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

// ---------------------------------------------------------------------------
// Gradient meshes

fn fan_into(mesh: &mut Mesh, poly: &[Pos2], color_at: &impl Fn(Pos2) -> Color32) {
    if poly.len() < 3 {
        return;
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in poly {
        cx += p.x;
        cy += p.y;
    }
    let n = poly.len() as f32;
    let centroid = Pos2::new(cx / n, cy / n);
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(centroid, color_at(centroid));
    for p in poly {
        mesh.colored_vertex(*p, color_at(*p));
    }
    for i in 0..poly.len() {
        let a = base + 1 + i as u32;
        let b = base + 1 + ((i + 1) % poly.len()) as u32;
        mesh.add_triangle(base, a, b);
    }
}

/// Build a multi-stop linear gradient over a convex polygon.
///
/// The polygon is sliced into `bands` parallel strips perpendicular to the
/// gradient axis; each strip is fan-triangulated with per-vertex sampled
/// colours, so multi-stop gradients stay faithful without shaders.
pub fn gradient_mesh(
    poly: &[Pos2],
    p0: Pos2,
    p1: Pos2,
    stops: &[(f32, Color32)],
    bands: usize,
) -> Mesh {
    let mut mesh = Mesh::default();
    if poly.len() < 3 {
        return mesh;
    }
    let dir = p1 - p0;
    let len2 = dir.length_sq();
    if len2 < 1e-6 {
        fan_into(&mut mesh, poly, &|_| sample_stops(stops, 0.5));
        return mesh;
    }
    let proj = |p: Pos2| (p.x - p0.x) * dir.x + (p.y - p0.y) * dir.y;
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for p in poly {
        let v = proj(*p);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if hi - lo < 1e-4 {
        fan_into(&mut mesh, poly, &|_| {
            sample_stops(stops, proj(poly[0]) / len2)
        });
        return mesh;
    }
    let bands = bands.max(1);
    let color_at = |p: Pos2| sample_stops(stops, proj(p) / len2);
    // proj(p) = dot(p, dir) - base; half-planes work in absolute dot space.
    let base = p0.x * dir.x + p0.y * dir.y;
    for i in 0..bands {
        let t0 = lo + (hi - lo) * i as f32 / bands as f32;
        let t1 = lo + (hi - lo) * (i + 1) as f32 / bands as f32;
        let strip = clip_halfplane(poly, dir.x, dir.y, -(base + t0 + 0.0001));
        let strip = clip_halfplane(&strip, -dir.x, -dir.y, base + t1 - 0.0001);
        fan_into(&mut mesh, &strip, &color_at);
    }
    mesh
}

/// Paint a multi-stop linear gradient over a convex polygon.
pub fn fill_gradient_poly(
    painter: &Painter,
    poly: &[Pos2],
    p0: Pos2,
    p1: Pos2,
    stops: &[(f32, Color32)],
    bands: usize,
) {
    if poly.len() < 3 {
        return;
    }
    let mesh = gradient_mesh(poly, p0, p1, stops, bands);
    if !mesh.is_empty() {
        painter.add(Shape::mesh(mesh));
    }
}

/// Convenience: gradient inside a rounded rectangle (`radii` per corner).
pub fn fill_gradient_round_rect(
    painter: &Painter,
    rect: Rect,
    radii: CornerRadius,
    p0: Pos2,
    p1: Pos2,
    stops: &[(f32, Color32)],
    bands: usize,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let poly = round_rect_poly(rect, radii, 6);
    fill_gradient_poly(painter, &poly, p0, p1, stops, bands);
}

/// Convenience: gradient inside a uniform-radius rounded rectangle.
pub fn fill_gradient_rect(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    p0: Pos2,
    p1: Pos2,
    stops: &[(f32, Color32)],
    bands: usize,
) {
    fill_gradient_round_rect(
        painter,
        rect,
        CornerRadius::same(radius),
        p0,
        p1,
        stops,
        bands,
    );
}

/// Build a radial gradient disc.
///
/// `stops` offsets are fractions of `radius` measured from `center + offset`
/// (so `(0.0, ..)` sits at the gradient focus). The disc itself is centred on
/// `center` with the given radius.
pub fn radial_mesh(
    center: Pos2,
    radius: f32,
    stops: &[(f32, Color32)],
    offset: Vec2,
    segments: usize,
    rings: usize,
) -> Mesh {
    radial_mesh_full(center, radius, radius, stops, offset, segments, rings)
}

/// Radial gradient disc with a separate gradient radius (SVG `r` in
/// objectBoundingBox units): the disc covers `draw_radius`, while the colour
/// stops are evaluated over `grad_radius` from `center + offset`.
pub fn radial_mesh_full(
    center: Pos2,
    draw_radius: f32,
    grad_radius: f32,
    stops: &[(f32, Color32)],
    offset: Vec2,
    segments: usize,
    rings: usize,
) -> Mesh {
    let mut mesh = Mesh::default();
    if draw_radius <= 0.0 || grad_radius <= 0.0 {
        return mesh;
    }
    let segments = segments.max(12);
    let rings = rings.max(2);
    let focus = center + offset;
    let color_at = |p: Pos2| sample_stops(stops, (p.distance(focus) / grad_radius).clamp(0.0, 1.0));
    let radius = draw_radius;
    // Centre vertex.
    mesh.colored_vertex(center, color_at(center));
    for ring in 1..=rings {
        let r = radius * ring as f32 / rings as f32;
        for s in 0..segments {
            let p = polar(center, r, 360.0 * s as f32 / segments as f32);
            mesh.colored_vertex(p, color_at(p));
        }
    }
    // Fan from centre to first ring.
    for s in 0..segments {
        let a = 1 + s as u32;
        let b = 1 + ((s + 1) % segments) as u32;
        mesh.add_triangle(0, a, b);
    }
    // Quads between rings.
    for ring in 1..rings {
        let base = 1 + ((ring - 1) * segments) as u32;
        let next = 1 + (ring * segments) as u32;
        for s in 0..segments {
            let s1 = (s + 1) % segments;
            let a = base + s as u32;
            let b = base + s1 as u32;
            let c = next + s as u32;
            let d = next + s1 as u32;
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }
    mesh
}

pub fn fill_radial(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    stops: &[(f32, Color32)],
    offset: Vec2,
) {
    if radius <= 0.0 {
        return;
    }
    let segments = (radius * 1.6).clamp(24.0, 72.0) as usize;
    let rings = 10;
    let mesh = radial_mesh(center, radius, stops, offset, segments, rings);
    if !mesh.is_empty() {
        painter.add(Shape::mesh(mesh));
    }
}

/// Build a bilinear color grid over `rect` (for feathered shadows / washes).
pub fn grid_mesh(
    rect: Rect,
    nx: usize,
    ny: usize,
    color_at: &impl Fn(f32, f32) -> Color32,
) -> Mesh {
    let mut mesh = Mesh::default();
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return mesh;
    }
    let nx = nx.max(1);
    let ny = ny.max(1);
    for j in 0..=ny {
        let v = j as f32 / ny as f32;
        let y = lerp(rect.top(), rect.bottom(), v);
        for i in 0..=nx {
            let u = i as f32 / nx as f32;
            let x = lerp(rect.left(), rect.right(), u);
            mesh.colored_vertex(Pos2::new(x, y), color_at(u, v));
        }
    }
    let row = (nx + 1) as u32;
    for j in 0..ny {
        for i in 0..nx {
            let tl = j as u32 * row + i as u32;
            let tr = tl + 1;
            let bl = tl + row;
            let br = bl + 1;
            mesh.add_triangle(tl, tr, bl);
            mesh.add_triangle(tr, br, bl);
        }
    }
    mesh
}

/// Paint a bilinear feathered field.
pub fn fill_grid(rect: Rect, nx: usize, ny: usize, color_at: impl Fn(f32, f32) -> Color32) -> Mesh {
    grid_mesh(rect, nx, ny, &color_at)
}

// ---------------------------------------------------------------------------
// Strokes & arcs

/// Stroke an arc (degrees, 0 = right, clockwise) with optional round caps.
pub fn stroke_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    width: f32,
    color: Color32,
    round_caps: bool,
) {
    if width <= 0.0 || radius <= 0.0 {
        return;
    }
    let sweep = end_deg - start_deg;
    let steps = ((sweep.abs() / 5.0).ceil() as usize).max(2);
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| polar(center, radius, start_deg + sweep * i as f32 / steps as f32))
        .collect();
    if round_caps {
        painter.circle_filled(pts[0], width * 0.5, color);
        painter.circle_filled(*pts.last().unwrap(), width * 0.5, color);
    }
    painter.add(Shape::line(pts, Stroke::new(width, color)));
}

/// Stroke a rounded rectangle outline inside `rect`.
pub fn stroke_round_rect(painter: &Painter, rect: Rect, radius: u8, width: f32, color: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(width, color),
        eframe::egui::StrokeKind::Inside,
    );
}

/// Single hairline segment.
pub fn line(painter: &Painter, a: Pos2, b: Pos2, width: f32, color: Color32) {
    painter.add(Shape::line_segment([a, b], Stroke::new(width, color)));
}

/// Paint a thin bevel ring inside `rect` whose opacity follows the key light:
/// brightest where the ring's outward normal faces `light_dir` (upper-right by
/// default -> top and right edges catch the light), dimmest on the opposite
/// (bottom-left) edges. Used on every hardware key, pill and knob face so the
/// right-side reflection is consistent across the whole UI.
pub fn paint_directional_ring(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    width: f32,
    color: Color32,
    min_alpha: f32,
    max_alpha: f32,
    light_dir: Vec2,
) {
    if rect.width() <= 2.0 || rect.height() <= 2.0 || width <= 0.0 {
        return;
    }
    let max_r = rect.width().min(rect.height()) * 0.5;
    let r = radius.clamp(1.0, max_r.max(1.0));
    let inset = width.min(rect.width() * 0.45).min(rect.height() * 0.45);
    let outer = round_rect_poly(rect, CornerRadius::same(r.round() as u8), 6);
    let inner_rect = rect.shrink(inset);
    let inner_r = (r - inset).max(1.0);
    let inner = round_rect_poly(inner_rect, CornerRadius::same(inner_r.round() as u8), 6);
    if outer.len() != inner.len() || outer.len() < 4 {
        // Fallback: uniform stroke.
        painter.add(Shape::circle_stroke(
            rect.center(),
            r,
            Stroke::new(width, with_alpha(color, (min_alpha + max_alpha) * 0.5)),
        ));
        return;
    }
    let light = if light_dir.length_sq() > 1e-6 {
        light_dir.normalized()
    } else {
        Vec2::new(1.0, -1.0).normalized()
    };
    let center = rect.center();
    let alpha_at = |p: Pos2| -> f32 {
        let d = p - center;
        let len = d.length();
        let n = if len > 1e-3 {
            d / len
        } else {
            Vec2::new(0.0, -1.0)
        };
        let lit = 0.5 + 0.5 * (n.x * light.x + n.y * light.y);
        min_alpha + (max_alpha - min_alpha) * lit.clamp(0.0, 1.0)
    };
    let mut mesh = Mesh::default();
    let n = outer.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let base = mesh.vertices.len() as u32;
        let pts = [
            (outer[i], with_alpha(color, alpha_at(outer[i]))),
            (outer[j], with_alpha(color, alpha_at(outer[j]))),
            (inner[j], with_alpha(color, alpha_at(inner[j]))),
            (inner[i], with_alpha(color, alpha_at(inner[i]))),
        ];
        for (p, c) in pts {
            mesh.colored_vertex(p, c);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(Shape::mesh(mesh));
}

// ---------------------------------------------------------------------------
// Grain texture (procedural, generated once per egui Context)

fn grain_image() -> eframe::egui::ColorImage {
    let size = 128usize;
    let mut image = eframe::egui::ColorImage::new([size, size], Color32::TRANSPARENT);
    let mut state: u32 = 0x9e37_79b9;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 0x00ff_ffff as f32
    };
    // Opaque speckles: white grains and `#2c2e32` dark grains. The final
    // opacity comes from the mesh's vertex tint (see [`grain_mesh`]), which
    // keeps the grain identical across GL backends (sRGB texture decode
    // differences do not affect opaque texels).
    for _ in 0..150 {
        let x = (next() * size as f32) as usize % size;
        let y = (next() * size as f32) as usize % size;
        let bright = next() > 0.45;
        let _jitter = next();
        let pixel = if bright {
            Color32::WHITE
        } else {
            tokens::ALU_GRAIN_DARK
        };
        image.pixels[y * size + x] = pixel;
    }
    // A few 2 px clusters for depth.
    for _ in 0..22 {
        let x = (next() * (size - 1) as f32) as usize;
        let y = (next() * (size - 1) as f32) as usize;
        let bright = next() > 0.55;
        let pixel = if bright {
            Color32::WHITE
        } else {
            tokens::ALU_GRAIN_DARK
        };
        for dy in 0..2 {
            for dx in 0..2 {
                image.pixels[(y + dy) * size + (x + dx)] = pixel;
            }
        }
    }
    image
}

/// Grain strength: vertex tint alpha (premultiplied gray). Tuned so white
/// grains lift the face by ~4-6 levels and dark grains lower it by ~4-6.
const GRAIN_TINT: f32 = 0.065;

/// Lazily create (or fetch) the tiled grain texture for this egui context.
pub fn grain_texture(ctx: &Context) -> TextureId {
    let id = egui::Id::new("berlivo-hardware-grain-texture");
    if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return handle.id();
    }
    let handle = ctx.load_texture(
        "berlivo-hardware-grain",
        grain_image(),
        TextureOptions::LINEAR_REPEAT,
    );
    let tex_id = handle.id();
    ctx.data_mut(|d| d.insert_temp(id, handle));
    tex_id
}

/// Textured fan mesh that tiles the grain inside a convex polygon.
pub fn grain_mesh(ctx: &Context, poly: &[Pos2]) -> Mesh {
    let mut mesh = Mesh::with_texture(grain_texture(ctx));
    if poly.len() < 3 {
        return mesh;
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in poly {
        cx += p.x;
        cy += p.y;
    }
    let n = poly.len() as f32;
    let centroid = Pos2::new(cx / n, cy / n);
    let tile = 1.0 / GRAIN_TILE;
    let g = (GRAIN_TINT * 255.0).round() as u8;
    let tint = Color32::from_rgba_premultiplied(g, g, g, g);
    let push = |mesh: &mut Mesh, p: Pos2| {
        mesh.vertices.push(Vertex {
            pos: p,
            uv: Pos2::new(p.x * tile, p.y * tile),
            color: tint,
        });
    };
    push(&mut mesh, centroid);
    for p in poly {
        push(&mut mesh, *p);
    }
    for i in 0..poly.len() {
        mesh.add_triangle(0, 1 + i as u32, 1 + ((i + 1) % poly.len()) as u32);
    }
    mesh
}
