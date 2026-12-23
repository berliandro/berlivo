//! Modern-minimalist icon set: **Lucide** (https://lucide.dev, ISC License).
//!
//! The original 24×24 SVG files ship in `apps/berlivo-app/assets/icons/lucide/`
//! together with their `LICENSE`. At runtime each icon is parsed once into
//! flattened vector polylines on the 24-unit Lucide grid and stroked with
//! `egui::Shape` paths (round joins/caps approximation, 2.15-unit stroke) —
//! still pure vector rendering, no raster assets, no extra crates.

use std::collections::HashMap;
use std::sync::OnceLock;

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2,
};

use crate::app::Pane;

/// Every icon the interface can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Mic,
    History,
    Book,
    Sliders,
    Users,
    Camera,
    Cpu,
    Flask,
    Gear,
    Info,
    Copy,
    Trash,
    ChevronDown,
    Record,
    ArrowUp,
    ArrowDown,
    Refresh,
}

/// Nominal icon box, in points.
pub const ICON_SIZE: f32 = 16.0;

/// Lucide's design grid is 24×24 with a 2-unit stroke.
const LUCIDE_GRID: f32 = 24.0;
const LUCIDE_STROKE: f32 = 2.15;

// --- Lucide SVG source (ISC License, see assets/icons/lucide/LICENSE) --------
const SVG_MIC: &str = include_str!("../../assets/icons/lucide/mic.svg");
const SVG_HISTORY: &str = include_str!("../../assets/icons/lucide/rotate-ccw-clock.svg");
const SVG_BOOK: &str = include_str!("../../assets/icons/lucide/book-open.svg");
const SVG_SLIDERS: &str = include_str!("../../assets/icons/lucide/sliders-horizontal.svg");
const SVG_USERS: &str = include_str!("../../assets/icons/lucide/users.svg");
const SVG_CAMERA: &str = include_str!("../../assets/icons/lucide/camera.svg");
const SVG_CPU: &str = include_str!("../../assets/icons/lucide/cpu.svg");
const SVG_FLASK: &str = include_str!("../../assets/icons/lucide/flask-conical.svg");
const SVG_GEAR: &str = include_str!("../../assets/icons/lucide/settings.svg");
const SVG_INFO: &str = include_str!("../../assets/icons/lucide/info.svg");
const SVG_COPY: &str = include_str!("../../assets/icons/lucide/copy.svg");
const SVG_TRASH: &str = include_str!("../../assets/icons/lucide/trash.svg");
const SVG_CHEVRON_DOWN: &str = include_str!("../../assets/icons/lucide/chevron-down.svg");
const SVG_ARROW_UP: &str = include_str!("../../assets/icons/lucide/arrow-up.svg");
const SVG_ARROW_DOWN: &str = include_str!("../../assets/icons/lucide/arrow-down.svg");
const SVG_REFRESH: &str = include_str!("../../assets/icons/lucide/refresh-cw.svg");

fn svg_source(icon: Icon) -> Option<&'static str> {
    Some(match icon {
        Icon::Mic => SVG_MIC,
        Icon::History => SVG_HISTORY,
        Icon::Book => SVG_BOOK,
        Icon::Sliders => SVG_SLIDERS,
        Icon::Users => SVG_USERS,
        Icon::Camera => SVG_CAMERA,
        Icon::Cpu => SVG_CPU,
        Icon::Flask => SVG_FLASK,
        Icon::Gear => SVG_GEAR,
        Icon::Info => SVG_INFO,
        Icon::Copy => SVG_COPY,
        Icon::Trash => SVG_TRASH,
        Icon::ChevronDown => SVG_CHEVRON_DOWN,
        Icon::Record => return None, // drawn as a solid record dot
        Icon::ArrowUp => SVG_ARROW_UP,
        Icon::ArrowDown => SVG_ARROW_DOWN,
        Icon::Refresh => SVG_REFRESH,
    })
}

/// One stroked polyline in Lucide grid units (0..24).
struct GridPath {
    points: Vec<Pos2>,
    closed: bool,
}

struct IconGeometry {
    paths: Vec<GridPath>,
}

fn geometry(icon: Icon) -> &'static IconGeometry {
    static CACHE: OnceLock<HashMap<Icon, IconGeometry>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut map = HashMap::new();
        for icon in [
            Icon::Mic,
            Icon::History,
            Icon::Book,
            Icon::Sliders,
            Icon::Users,
            Icon::Camera,
            Icon::Cpu,
            Icon::Flask,
            Icon::Gear,
            Icon::Info,
            Icon::Copy,
            Icon::Trash,
            Icon::ChevronDown,
            Icon::ArrowUp,
            Icon::ArrowDown,
            Icon::Refresh,
        ] {
            if let Some(svg) = svg_source(icon) {
                map.insert(icon, parse_svg(svg));
            }
        }
        map
    });
    map.get(&icon).expect("icon geometry cached")
}

/// Paint `icon` centred inside `rect`, clipped to it, in `color`.
pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let painter = painter.with_clip_rect(rect);
    let size = rect.width().min(rect.height());
    if icon == Icon::Record {
        painter.circle_filled(rect.center(), size * 0.27, color);
        return;
    }
    let scale = size / LUCIDE_GRID;
    let origin = rect.center() - Vec2::splat(LUCIDE_GRID * 0.5 * scale);
    let width = (LUCIDE_STROKE * scale).clamp(1.15, 2.4);
    let stroke = Stroke::new(width, color);
    for path in &geometry(icon).paths {
        if path.points.len() < 2 {
            continue;
        }
        let pts: Vec<Pos2> = path
            .points
            .iter()
            .map(|p| origin + Vec2::new(p.x * scale, p.y * scale))
            .collect();
        if path.closed {
            painter.add(Shape::closed_line(pts, stroke));
        } else {
            painter.add(Shape::line(pts, stroke));
        }
    }
}

/// Allocate a `size` x `size` square and draw `icon` in it.
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw(ui.painter(), rect, icon, color);
    response
}

/// The icon that represents a sidebar pane.
pub fn pane_icon(pane: Pane) -> Icon {
    match pane {
        Pane::Dictate => Icon::Mic,
        Pane::History => Icon::History,
        Pane::Vocabulary => Icon::Book,
        Pane::Modes => Icon::Sliders,
        Pane::Meetings => Icon::Users,
        Pane::Capture => Icon::Camera,
        Pane::Models => Icon::Cpu,
        Pane::Labs => Icon::Flask,
        Pane::Settings => Icon::Gear,
        Pane::About => Icon::Info,
    }
}

// ---------------------------------------------------------------------------
// Minimal SVG parser (only the subset Lucide uses: path / circle / rect)

fn parse_svg(svg: &str) -> IconGeometry {
    let mut paths = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        let tag = tag.trim();
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let name_end = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
        let name = &tag[..name_end];
        let attrs = parse_attrs(&tag[name_end..]);
        match name {
            "path" => {
                if let Some(d) = attrs.get("d") {
                    parse_path(d, &mut paths);
                }
            }
            "circle" => {
                let cx = attr_f(&attrs, "cx");
                let cy = attr_f(&attrs, "cy");
                let r = attr_f(&attrs, "r");
                if r > 0.0 {
                    let pts: Vec<Pos2> = (0..40)
                        .map(|i| {
                            let a = i as f32 * std::f32::consts::TAU / 40.0;
                            Pos2::new(cx + r * a.cos(), cy + r * a.sin())
                        })
                        .collect();
                    paths.push(GridPath {
                        points: pts,
                        closed: true,
                    });
                }
            }
            "rect" => {
                let x = attr_f(&attrs, "x");
                let y = attr_f(&attrs, "y");
                let w = attr_f(&attrs, "width");
                let h = attr_f(&attrs, "height");
                if w > 0.0 && h > 0.0 {
                    let rx = attrs
                        .get("rx")
                        .map(|v| v.parse::<f32>().unwrap_or(0.0))
                        .unwrap_or(0.0);
                    let r = rx.round().clamp(0.0, 255.0) as u8;
                    let pts = super::hardware::paint::round_rect_poly(
                        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)),
                        CornerRadius::same(r),
                        5,
                    );
                    paths.push(GridPath {
                        points: pts,
                        closed: true,
                    });
                }
            }
            "line" => {
                let p0 = Pos2::new(attr_f(&attrs, "x1"), attr_f(&attrs, "y1"));
                let p1 = Pos2::new(attr_f(&attrs, "x2"), attr_f(&attrs, "y2"));
                paths.push(GridPath {
                    points: vec![p0, p1],
                    closed: false,
                });
            }
            "polyline" | "polygon" => {
                if let Some(points) = attrs.get("points") {
                    let mut nums = NumberReader::new(points);
                    let mut pts = Vec::new();
                    while let Some(x) = nums.next_number() {
                        if let Some(y) = nums.next_number() {
                            pts.push(Pos2::new(x, y));
                        }
                    }
                    if pts.len() >= 2 {
                        paths.push(GridPath {
                            points: pts,
                            closed: name == "polygon",
                        });
                    }
                }
            }
            _ => {}
        }
    }
    IconGeometry { paths }
}

fn parse_attrs(text: &str) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && !bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let ks = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
            i += 1;
        }
        if ks == i {
            break;
        }
        let key = text[ks..i].to_string();
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b' ' {
            i += 1;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        i += 1;
        let vs = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        attrs.insert(key, text[vs..i].to_string());
        i += 1;
    }
    attrs
}

fn attr_f(attrs: &HashMap<String, String>, key: &str) -> f32 {
    attrs
        .get(key)
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(0.0)
}

struct NumberReader<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> NumberReader<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    fn peek_command(&mut self) -> Option<char> {
        while self.pos < self.text.len() {
            let c = self.text.as_bytes()[self.pos] as char;
            if c.is_ascii_alphabetic() {
                return Some(c);
            }
            if c == '-' || c == '+' || c == '.' || c.is_ascii_digit() {
                return None;
            }
            self.pos += 1;
        }
        None
    }

    fn take_command(&mut self) -> Option<char> {
        if let Some(c) = self.peek_command() {
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }

    fn next_number(&mut self) -> Option<f32> {
        let bytes = self.text.as_bytes();
        while self.pos < bytes.len() {
            let c = bytes[self.pos] as char;
            if c.is_ascii_whitespace() || c == ',' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos >= bytes.len() {
            return None;
        }
        let start = self.pos;
        let mut seen_dot = false;
        let mut seen_digit = false;
        while self.pos < bytes.len() {
            let c = bytes[self.pos] as char;
            if c == '-' || c == '+' {
                if self.pos == start {
                    self.pos += 1;
                    continue;
                }
                break;
            }
            if c == '.' {
                if seen_dot {
                    break;
                }
                seen_dot = true;
                self.pos += 1;
                continue;
            }
            if c.is_ascii_digit() {
                seen_digit = true;
                self.pos += 1;
                continue;
            }
            break;
        }
        if !seen_digit {
            return None;
        }
        self.text[start..self.pos].parse::<f32>().ok()
    }
}

fn parse_path(d: &str, out: &mut Vec<GridPath>) {
    let mut reader = NumberReader::new(d);
    let mut current = Pos2::ZERO;
    let mut subpath_start = Pos2::ZERO;
    let mut points: Vec<Pos2> = Vec::new();
    let mut closed = false;
    let mut command = ' ';

    let flush = |points: &mut Vec<Pos2>, closed: bool, out: &mut Vec<GridPath>| {
        if points.len() >= 2 {
            out.push(GridPath {
                points: std::mem::take(points),
                closed,
            });
        } else {
            points.clear();
        }
    };

    loop {
        let next = reader.peek_command();
        if next.is_some() {
            command = reader.take_command().unwrap_or(command);
        } else if command == ' ' {
            break;
        }
        let rel = command.is_ascii_lowercase();
        let base = if rel { current } else { Pos2::ZERO };
        match command.to_ascii_uppercase() {
            'M' => {
                if !points.is_empty() {
                    flush(&mut points, closed, out);
                }
                let Some(x) = reader.next_number() else {
                    break;
                };
                let Some(y) = reader.next_number() else {
                    break;
                };
                current = Pos2::new(base.x + x, base.y + y);
                subpath_start = current;
                points = vec![current];
                closed = false;
                // Subsequent coordinate pairs after M are implicit line-to.
                command = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let Some(x) = reader.next_number() else {
                    break;
                };
                let Some(y) = reader.next_number() else {
                    break;
                };
                current = Pos2::new(base.x + x, base.y + y);
                points.push(current);
            }
            'H' => {
                let Some(x) = reader.next_number() else {
                    break;
                };
                current = Pos2::new(base.x + x, current.y);
                points.push(current);
            }
            'V' => {
                let Some(y) = reader.next_number() else {
                    break;
                };
                current = Pos2::new(current.x, base.y + y);
                points.push(current);
            }
            'C' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                ) else {
                    break;
                };
                let c1 = Pos2::new(base.x + x1, base.y + y1);
                let c2 = Pos2::new(base.x + x2, base.y + y2);
                let end = Pos2::new(base.x + x, base.y + y);
                flatten_cubic(&mut points, current, c1, c2, end);
                current = end;
            }
            'S' => {
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                ) else {
                    break;
                };
                let c1 = current + (current - last_control(&points, current));
                let c2 = Pos2::new(base.x + x2, base.y + y2);
                let end = Pos2::new(base.x + x, base.y + y);
                flatten_cubic(&mut points, current, c1, c2, end);
                current = end;
            }
            'Q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) = (
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                ) else {
                    break;
                };
                let c = Pos2::new(base.x + x1, base.y + y1);
                let end = Pos2::new(base.x + x, base.y + y);
                flatten_quad(&mut points, current, c, end);
                current = end;
            }
            'A' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                    reader.next_number(),
                ) else {
                    break;
                };
                let end = Pos2::new(base.x + x, base.y + y);
                flatten_arc(
                    &mut points,
                    current,
                    end,
                    rx,
                    ry,
                    rot,
                    large != 0.0,
                    sweep != 0.0,
                );
                current = end;
            }
            'Z' => {
                closed = true;
                flush(&mut points, closed, out);
                current = subpath_start;
                closed = false;
                command = ' ';
            }
            _ => break,
        }
    }
    if !points.is_empty() {
        flush(&mut points, closed, out);
    }
}

fn last_control(points: &[Pos2], current: Pos2) -> Pos2 {
    // Best-effort smooth-control reflection; Lucide rarely uses S.
    points.last().copied().unwrap_or(current)
}

fn mix_pt(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn flatten_cubic(out: &mut Vec<Pos2>, p0: Pos2, c1: Pos2, c2: Pos2, p1: Pos2) {
    let steps = 12;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let a = mix_pt(p0, c1, t);
        let b = mix_pt(c1, c2, t);
        let c = mix_pt(c2, p1, t);
        let d = mix_pt(a, b, t);
        let e = mix_pt(b, c, t);
        out.push(mix_pt(d, e, t));
    }
}

fn flatten_quad(out: &mut Vec<Pos2>, p0: Pos2, c: Pos2, p1: Pos2) {
    let steps = 9;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let a = mix_pt(p0, c, t);
        let b = mix_pt(c, p1, t);
        out.push(mix_pt(a, b, t));
    }
}

/// SVG endpoint-to-center elliptical arc conversion, flattened to a polyline.
#[allow(clippy::too_many_arguments)]
fn flatten_arc(
    out: &mut Vec<Pos2>,
    p0: Pos2,
    p1: Pos2,
    rx: f32,
    ry: f32,
    x_rot_deg: f32,
    large_arc: bool,
    sweep: bool,
) {
    if (p0 - p1).length_sq() < 1e-8 {
        return;
    }
    let mut rx = rx.abs();
    let mut ry = ry.abs();
    if rx < 1e-6 || ry < 1e-6 {
        out.push(p1);
        return;
    }
    let phi = x_rot_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (p0.x - p1.x) * 0.5;
    let dy = (p0.y - p1.y) * 0.5;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let num = (rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p).max(0.0);
    let den = rx2 * y1p * y1p + ry2 * x1p * x1p;
    let coef = if den > 1e-9 {
        ((num / den).sqrt()) * if large_arc == sweep { -1.0 } else { 1.0 }
    } else {
        0.0
    };
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (p0.x + p1.x) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (p0.y + p1.y) * 0.5;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let ang = if len > 1e-9 {
            (dot / len).clamp(-1.0, 1.0).acos()
        } else {
            0.0
        };
        if ux * vy - uy * vx < 0.0 {
            -ang
        } else {
            ang
        }
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let steps = ((delta.abs() / (std::f32::consts::PI / 12.0)).ceil() as usize).clamp(4, 40);
    let point = |t: f32| -> Pos2 {
        let ct = t.cos();
        let st = t.sin();
        let x = rx * ct;
        let y = ry * st;
        Pos2::new(
            cx + cos_phi * x - sin_phi * y,
            cy + sin_phi * x + cos_phi * y,
        )
    };
    for i in 1..steps {
        let t = theta1 + delta * i as f32 / steps as f32;
        out.push(point(t));
    }
    out.push(p1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lucide_svgs_parse_to_vector_strokes_inside_the_grid() {
        for icon in [
            Icon::Mic,
            Icon::History,
            Icon::Book,
            Icon::Sliders,
            Icon::Users,
            Icon::Camera,
            Icon::Cpu,
            Icon::Flask,
            Icon::Gear,
            Icon::Info,
            Icon::Copy,
            Icon::Trash,
            Icon::ChevronDown,
            Icon::ArrowUp,
            Icon::ArrowDown,
            Icon::Refresh,
        ] {
            let geo = geometry(icon);
            assert!(!geo.paths.is_empty(), "{icon:?} produced no paths");
            for path in &geo.paths {
                assert!(
                    path.points.len() >= 2,
                    "{icon:?} path has fewer than 2 points"
                );
                for p in &path.points {
                    assert!(
                        p.x > -0.5 && p.x < 24.5 && p.y > -0.5 && p.y < 24.5,
                        "{icon:?} point outside 24x24 grid: {p:?}"
                    );
                }
            }
        }
    }
}
