//! "Got Wood?" light wood UI kit drawn in egui: raised pale-wood buttons with
//! soft shadows and glossy bevels, burnt-in slab-serif lettering, inset wells,
//! wooden toggle switches, the VU/7-seg deck parts and the light floating HUD.
//!
//! Colors are sampled by eye from the reference kit (warm honey birch planks,
//! pale wooden controls, dark-brown engraved text). Everything is vector /
//! procedural: no photos or external assets.

use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke,
    Ui, Vec2,
};

use super::radio::{draw_seven_seg, fit_tail, HudModel, KeyTone, RadioArt};
use crate::messages::{AppCommand, HudAction};

pub const INK: Color32 = Color32::from_rgb(0x40, 0x2A, 0x12);
pub const INK_SOFT: Color32 = Color32::from_rgb(0x6B, 0x4A, 0x28);
pub const INK_FAINT: Color32 = Color32::from_rgb(0x8C, 0x6B, 0x45);
pub const HILITE: Color32 = Color32::from_rgb(0xFA, 0xEB, 0xD4);

pub const FACE_TOP: Color32 = Color32::from_rgb(0xEF, 0xCF, 0xA9);
pub const FACE_MID: Color32 = Color32::from_rgb(0xDD, 0xBA, 0x90);
pub const FACE_BOTTOM: Color32 = Color32::from_rgb(0xC6, 0x9C, 0x6E);
pub const LIP: Color32 = Color32::from_rgb(0x96, 0x6B, 0x3F);
pub const BORDER: Color32 = Color32::from_rgb(0x8C, 0x62, 0x39);
pub const INSET: Color32 = Color32::from_rgb(0xCF, 0xA6, 0x78);
pub const INSET_DARK: Color32 = Color32::from_rgb(0xB2, 0x86, 0x58);
pub const GOLD: Color32 = Color32::from_rgb(0xE0, 0x9F, 0x4C);
pub const GOLD_DEEP: Color32 = Color32::from_rgb(0xC3, 0x78, 0x2C);
pub const RUST: Color32 = Color32::from_rgb(0xA8, 0x54, 0x2A);

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

fn dim(c: Color32, enabled: bool) -> Color32 {
    if enabled {
        c
    } else {
        mix(c, Color32::from_rgb(0xC9, 0xAE, 0x8C), 0.55)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Raised,
    Gold,
    Danger,
    Inset,
    Ghost,
}

/// Burnt/debossed lettering: a light catch line one pixel below and the dark
/// brown glyphs on top.
pub fn text_embossed(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    painter.text(
        pos + Vec2::new(0.0, 1.2),
        align,
        text,
        font.clone(),
        Color32::from_rgba_premultiplied(250, 236, 214, 0),
    );
    painter.text(pos, align, text, font, color);
}

/// Draw a raised (or inset/ghost) wooden control face. Returns the face rect
/// (shifted down 1px when pressed). `painter` must be clipped by the caller.
pub fn draw_face(
    painter: &egui::Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    pressed: bool,
    enabled: bool,
    tone: Tone,
) -> Rect {
    let r = CornerRadius::same(radius);
    if tone == Tone::Ghost {
        return rect;
    }
    if tone == Tone::Inset {
        painter.rect_filled(rect, r, dim(INSET, enabled));
        // Inner shadow at top/left and a light catch at the bottom.
        let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0));
        painter.rect_filled(
            top,
            CornerRadius {
                nw: radius,
                ne: radius,
                sw: 0,
                se: 0,
            },
            dim(INSET_DARK, enabled),
        );
        let left = Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height()));
        painter.rect_filled(
            left,
            CornerRadius {
                nw: radius,
                ne: 0,
                sw: radius,
                se: 0,
            },
            dim(INSET_DARK, enabled),
        );
        let bottom = Rect::from_min_size(
            Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
            Vec2::new(rect.width() - 4.0, 2.0),
        );
        painter.rect_filled(
            bottom,
            CornerRadius::same(1),
            Color32::from_rgba_premultiplied(30, 22, 12, 0),
        );
        painter.rect_stroke(
            rect,
            r,
            Stroke::new(1.0_f32, dim(BORDER, enabled)),
            egui::StrokeKind::Inside,
        );
        return rect;
    }
    let (base_mid, base_top, base_bottom, lip) = match tone {
        Tone::Gold => (
            Color32::from_rgb(0xE5, 0xB4, 0x74),
            Color32::from_rgb(0xF5, 0xD2, 0x9E),
            Color32::from_rgb(0xCC, 0x98, 0x5D),
            Color32::from_rgb(0x9B, 0x6B, 0x39),
        ),
        Tone::Danger => (
            Color32::from_rgb(0xC6, 0x8B, 0x63),
            Color32::from_rgb(0xDA, 0xA3, 0x79),
            Color32::from_rgb(0xA9, 0x70, 0x4C),
            Color32::from_rgb(0x79, 0x47, 0x2B),
        ),
        _ => (FACE_MID, FACE_TOP, FACE_BOTTOM, LIP),
    };
    let mut top = base_top;
    let mut mid = base_mid;
    let mut bottom = base_bottom;
    if hovered && enabled {
        top = mix(top, Color32::from_rgb(0xFF, 0xEB, 0xCD), 0.40);
        mid = mix(mid, Color32::from_rgb(0xF3, 0xD6, 0xAF), 0.32);
        bottom = mix(bottom, Color32::from_rgb(0xD8, 0xB0, 0x82), 0.25);
    }
    if pressed {
        top = mix(top, INSET_DARK, 0.38);
        mid = mix(mid, INSET, 0.45);
        bottom = mix(bottom, INSET_DARK, 0.30);
    }
    let lip_h = if pressed { 1.0 } else { 3.0 };
    let shadow_shift = if pressed { 1.0 } else { 2.0 };
    let face = if pressed {
        rect.translate(Vec2::new(0.0, 1.5))
    } else {
        rect
    };
    // Soft drop shadow and thick wooden underside.
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, lip_h + shadow_shift)),
        r,
        Color32::from_rgba_premultiplied(64, 44, 22, if enabled { 112 } else { 60 }),
    );
    painter.rect_filled(rect.translate(Vec2::new(0.0, lip_h)), r, dim(lip, enabled));
    // Face with vertical 3-stop gradient bands.
    painter.rect_filled(face, r, dim(mid, enabled));
    let h = face.height();
    let top_band = Rect::from_min_size(face.min, Vec2::new(face.width(), h * 0.48));
    painter.rect_filled(
        top_band,
        CornerRadius {
            nw: radius,
            ne: radius,
            sw: 0,
            se: 0,
        },
        dim(top, enabled),
    );
    let bot_band = Rect::from_min_size(
        Pos2::new(face.left(), face.bottom() - h * 0.24),
        Vec2::new(face.width(), h * 0.24),
    );
    painter.rect_filled(
        bot_band,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius,
            se: radius,
        },
        dim(bottom, enabled),
    );
    // Faint vertical wood grain on larger faces (additive, very low contrast).
    if face.width() > 46.0 && face.height() > 22.0 {
        for k in 0..3 {
            let t = (k as f32 + 0.5) / 3.0;
            let seed = radio_hash(k, (face.left() as i32) ^ (face.top() as i32), 19);
            let x = face.left() + 6.0 + t * (face.width() - 12.0) + (seed - 0.5) * 6.0;
            let drift = (seed - 0.5) * 3.0;
            painter.line_segment(
                [
                    Pos2::new(x, face.top() + 4.0),
                    Pos2::new(x + drift, face.bottom() - 5.0),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(8, 6, 4, 0)),
            );
        }
    }
    // Gloss strip near the top (pure additive light) and inner bottom shade.
    if !pressed && face.height() > 14.0 {
        let gloss = Rect::from_min_size(
            Pos2::new(face.left() + 6.0, face.top() + 2.2),
            Vec2::new((face.width() - 12.0).max(2.0), 2.0),
        );
        painter.rect_filled(
            gloss,
            CornerRadius::same(1),
            Color32::from_rgba_premultiplied(34, 28, 20, 0),
        );
    }
    let shade = Rect::from_min_size(
        Pos2::new(face.left() + 5.0, face.bottom() - 3.0),
        Vec2::new((face.width() - 10.0).max(2.0), 1.0),
    );
    painter.rect_filled(
        shade,
        CornerRadius::ZERO,
        Color32::from_rgba_premultiplied(90, 62, 32, 70),
    );
    painter.rect_stroke(
        face,
        r,
        Stroke::new(1.0_f32, dim(BORDER, enabled)),
        egui::StrokeKind::Inside,
    );
    face
}

/// Inset well used for text inputs, VU glass, progress tracks and counters.
pub fn draw_well(painter: &egui::Painter, rect: Rect, radius: u8) {
    draw_face(painter, rect, radius, false, false, true, Tone::Inset);
}

/// Reference-style wooden toggle switch: a rounded slide track with an
/// engraved gold fill when on and a raised pale-wood ball knob.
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
    // Inset track.
    let track = rect.shrink2(Vec2::new(0.0, 1.0));
    draw_well(&painter, track, 11);
    // Gold fill grows from the left when on.
    let fill_w = (track.width() - 5.0) * t;
    if fill_w > 2.0 {
        let fill = Rect::from_min_size(
            Pos2::new(track.left() + 2.5, track.top() + 2.5),
            Vec2::new(fill_w, track.height() - 5.0),
        );
        painter.rect_filled(fill, CornerRadius::same(9), GOLD);
        let gloss = Rect::from_min_size(
            Pos2::new(fill.left() + 3.0, fill.top() + 1.0),
            Vec2::new((fill.width() - 6.0).max(1.0), 1.5),
        );
        painter.rect_filled(
            gloss,
            CornerRadius::same(1),
            Color32::from_rgba_premultiplied(36, 28, 16, 0),
        );
    }
    // Raised knob.
    let knob_d = track.height() - 4.0;
    let cx = egui::lerp(
        (track.left() + 2.0 + knob_d * 0.5)..=(track.right() - 2.0 - knob_d * 0.5),
        t,
    );
    let knob = Rect::from_center_size(Pos2::new(cx, track.center().y), Vec2::splat(knob_d));
    draw_face(
        &painter,
        knob,
        (knob_d * 0.5) as u8,
        resp.hovered(),
        false,
        true,
        Tone::Raised,
    );
    // Tiny engraved grip marks.
    for dx in [-2.5f32, 0.0, 2.5] {
        painter.line_segment(
            [
                Pos2::new(knob.center().x + dx, knob.center().y - knob_d * 0.22),
                Pos2::new(knob.center().x + dx, knob.center().y + knob_d * 0.22),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(70, 48, 26, 110)),
        );
    }
    resp
}

/// Wooden knob (270° sweep, drag vertically) for sensitivity / processing values.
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
            Stroke::new(1.0_f32, if major { INK_SOFT } else { INK_FAINT }),
        );
    }
    let body = Rect::from_center_size(center, Vec2::splat(r * 2.0));
    draw_face(
        &painter,
        body,
        (r * 0.5).min(255.0) as u8,
        resp.hovered(),
        resp.dragged(),
        true,
        Tone::Raised,
    );
    painter.circle_filled(center, r * 0.24, mix(FACE_MID, GOLD, 0.35));
    painter.circle_stroke(center, r * 0.24, Stroke::new(1.0_f32, BORDER));
    let angle = (-135.0 + value.clamp(0.0, 1.0) * 270.0).to_radians();
    let dir = Vec2::new(angle.sin(), -angle.cos());
    painter.line_segment(
        [center + dir * (r * 0.12), center + dir * (r * 0.78)],
        Stroke::new(2.4_f32, INK),
    );
    text_embossed(
        &painter,
        Pos2::new(center.x, rect.bottom() - 1.0),
        Align2::CENTER_BOTTOM,
        label,
        FontId::new(8.0, FontFamily::Name("slab".into())),
        INK,
    );
    resp
}

/// Cream-faced VU meter for the light wood deck: brown ticks, rust needle and
/// a warm amber zone on the right.
pub fn draw_vu_light(painter: &egui::Painter, rect: Rect, level: f32, active: bool, time: f32) {
    let radius = CornerRadius::same((rect.height() * 0.22).min(6.0) as u8);
    // Warm cream glass face with soft top-to-bottom shading.
    painter.rect_filled(rect, radius, Color32::from_rgb(0xF4, 0xE4, 0xC6));
    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() * 0.42));
    painter.rect_filled(
        top,
        CornerRadius {
            nw: radius.nw,
            ne: radius.ne,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(0xFA, 0xEE, 0xD8),
    );
    let bottom = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - rect.height() * 0.22),
        Vec2::new(rect.width(), rect.height() * 0.22),
    );
    painter.rect_filled(
        bottom,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius.sw,
            se: radius.se,
        },
        Color32::from_rgb(0xE4, 0xCE, 0xA9),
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
        Color32::from_rgba_premultiplied(84, 58, 32, 90),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.6_f32, BORDER),
        egui::StrokeKind::Inside,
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
                if major { INK } else { INK_FAINT },
            ),
        );
    }
    // Red zone.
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
    painter.add(egui::Shape::convex_polygon(
        pts,
        Color32::from_rgb(0xB2, 0x4A, 0x26),
        Stroke::NONE,
    ));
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
        Stroke::new(1.6_f32, Color32::from_rgba_premultiplied(60, 36, 16, 90)),
    );
    painter.line_segment([pivot, tip], Stroke::new(1.8_f32, RUST));
    painter.circle_filled(pivot, 2.6, INK);
    painter.circle_filled(pivot + Vec2::new(-0.5, -0.6), 0.9, GOLD);
    painter.text(
        Pos2::new(rect.left() + 5.0, rect.bottom() - 4.0),
        Align2::LEFT_BOTTOM,
        "VU",
        FontId::new(8.0, FontFamily::Name("slab".into())),
        INK_SOFT,
    );
}

/// Round raised wooden REC/STOP key for the Dictate hero.
pub fn record_key_light(ui: &mut Ui, diameter: f32, recording: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(rect.expand(6.0));
    let tone = if recording {
        Tone::Danger
    } else {
        Tone::Raised
    };
    let face = draw_face(
        &painter,
        rect,
        (diameter * 0.5 - 2.0) as u8,
        resp.hovered(),
        resp.is_pointer_button_down_on(),
        true,
        tone,
    );
    let center = face.center();
    if recording {
        // STOP square carved into a reddish stained disc.
        painter.rect_filled(
            Rect::from_center_size(center, Vec2::splat(diameter * 0.22)),
            CornerRadius::same(2),
            INK,
        );
        painter.rect_filled(
            Rect::from_center_size(center + Vec2::new(0.0, 1.2), Vec2::splat(diameter * 0.22)),
            CornerRadius::same(2),
            Color32::from_rgba_premultiplied(220, 160, 100, 0),
        );
    } else {
        // Burnt orange REC dot.
        painter.circle_filled(
            center + Vec2::new(0.0, 1.4),
            diameter * 0.16,
            Color32::from_rgba_premultiplied(70, 42, 16, 80),
        );
        painter.circle_filled(center, diameter * 0.16, GOLD_DEEP);
        painter.circle_filled(
            center + Vec2::new(-diameter * 0.045, -diameter * 0.045),
            diameter * 0.055,
            Color32::from_rgb(0xF2, 0xC4, 0x86),
        );
    }
    text_embossed(
        &painter,
        Pos2::new(center.x, face.bottom() - 7.0),
        Align2::CENTER_BOTTOM,
        if recording { "STOP" } else { "REC" },
        FontId::new(9.0, FontFamily::Name("slab".into())),
        INK,
    );
    resp
}

/// Small wooden checkbox (reference-style) used in the HUD RAW key and UI.
pub fn draw_checkbox(painter: &egui::Painter, rect: Rect, checked: bool) {
    draw_well(painter, rect, 3);
    if checked {
        let inner = rect.shrink(2.5);
        painter.rect_filled(inner, CornerRadius::same(2), GOLD_DEEP);
        let c = rect.center();
        let stroke = Stroke::new(1.8_f32, Color32::from_rgb(0x33, 0x20, 0x0D));
        painter.line_segment([c + Vec2::new(-3.2, 0.2), c + Vec2::new(-0.8, 2.8)], stroke);
        painter.line_segment([c + Vec2::new(-0.8, 2.8), c + Vec2::new(3.6, -2.8)], stroke);
    }
}

// --- Light "Got Wood?" floating HUD -----------------------------------------

const LIGHT_HUD_W: f32 = 460.0;
const LIGHT_HUD_H: f32 = 92.0;

/// Tape-deck HUD in the reference's light wood kit.
pub fn draw_tape_hud_light(
    ui: &mut Ui,
    painter: &egui::Painter,
    art: &RadioArt,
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

    // Soft shadow, thick wooden lip, plank shell.
    painter.rect_filled(
        shell.translate(Vec2::new(0.0, 5.0)),
        CornerRadius::same(12),
        Color32::from_rgba_premultiplied(60, 40, 20, 120),
    );
    painter.rect_filled(
        shell.translate(Vec2::new(0.0, 3.0)),
        CornerRadius::same(11),
        LIP,
    );
    painter.rect_filled(shell, CornerRadius::same(11), BORDER);
    let wood_rect = shell.shrink(2.5);
    art.paint_planks(painter, wood_rect);
    painter.rect_stroke(
        shell,
        CornerRadius::same(11),
        Stroke::new(1.2_f32, BORDER),
        egui::StrokeKind::Inside,
    );
    let gloss = Rect::from_min_size(
        Pos2::new(shell.left() + 14.0, shell.top() + 2.2),
        Vec2::new(shell.width() - 28.0, 1.6),
    );
    painter.rect_filled(
        gloss,
        CornerRadius::same(1),
        Color32::from_rgba_premultiplied(36, 30, 20, 0),
    );

    // Raised pale-wood faceplate (8,8,444,74) with warm gradient.
    let face = Rect::from_min_size(origin + Vec2::new(8.0, 8.0), Vec2::new(444.0, 74.0));
    let fr = CornerRadius::same(8);
    painter.rect_filled(
        face.translate(Vec2::new(0.0, 2.0)),
        fr,
        Color32::from_rgba_premultiplied(70, 48, 24, 80),
    );
    painter.rect_filled(face, fr, FACE_MID);
    let face_top = Rect::from_min_size(face.min, Vec2::new(face.width(), face.height() * 0.48));
    painter.rect_filled(
        face_top,
        CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        FACE_TOP,
    );
    let face_bot = Rect::from_min_size(
        Pos2::new(face.left(), face.bottom() - face.height() * 0.22),
        Vec2::new(face.width(), face.height() * 0.22),
    );
    painter.rect_filled(
        face_bot,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 8,
            se: 8,
        },
        FACE_BOTTOM,
    );
    let face_gloss = Rect::from_min_size(
        Pos2::new(face.left() + 10.0, face.top() + 2.0),
        Vec2::new(face.width() - 20.0, 2.0),
    );
    painter.rect_filled(
        face_gloss,
        CornerRadius::same(1),
        Color32::from_rgba_premultiplied(34, 28, 20, 0),
    );
    painter.rect_stroke(
        face,
        fr,
        Stroke::new(1.0_f32, BORDER),
        egui::StrokeKind::Inside,
    );

    // Recording edge: warm orange inlay line around the shell.
    if recording {
        let pulse = 0.45 + 0.35 * (time * 5.2).sin().abs();
        painter.rect_stroke(
            shell.shrink(1.0),
            CornerRadius::same(10),
            Stroke::new(1.4_f32, mix(BORDER, GOLD, pulse)),
            egui::StrokeKind::Inside,
        );
    }

    // VU glass in an inset well (14,14,96,36).
    let vu_rect = Rect::from_min_size(origin + Vec2::new(14.0, 14.0), Vec2::new(96.0, 38.0));
    draw_well(painter, vu_rect, 5);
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
        INK_FAINT,
    );

    // REC lamp + counter.
    let lamp = origin + Vec2::new(126.0, 22.0);
    let (lamp_color, pulse) = if processing {
        (Color32::from_rgb(0x6E, 0x73, 0x3E), 1.0)
    } else if meeting || recording {
        let p = 0.70 + 0.30 * (time * 5.2).sin().abs();
        (if meeting { RUST } else { GOLD_DEEP }, p)
    } else {
        (INK_FAINT, 0.5)
    };
    if active {
        painter.circle_filled(
            lamp,
            9.0,
            Color32::from_rgba_premultiplied(
                (lamp_color.r() as f32 * 0.16) as u8,
                (lamp_color.g() as f32 * 0.16) as u8,
                (lamp_color.b() as f32 * 0.16) as u8,
                0,
            ),
        );
        painter.circle_filled(
            lamp,
            6.5,
            Color32::from_rgba_premultiplied(
                (lamp_color.r() as f32 * 0.3) as u8,
                (lamp_color.g() as f32 * 0.3) as u8,
                (lamp_color.b() as f32 * 0.3) as u8,
                0,
            ),
        );
    }
    painter.circle_filled(
        lamp + Vec2::new(0.0, 1.0),
        4.2,
        Color32::from_rgba_premultiplied(70, 44, 18, 110),
    );
    painter.circle_filled(lamp, 4.0, mix(lamp_color, FACE_MID, 1.0 - pulse));
    painter.circle_stroke(lamp, 4.0, Stroke::new(1.0_f32, BORDER));
    if active {
        painter.circle_filled(lamp - Vec2::new(1.2, 1.2), 1.2, HILITE);
    }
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
        ("MEET", RUST)
    } else if processing {
        ("PROC", Color32::from_rgb(0x5E, 0x63, 0x33))
    } else if recording && model.locked {
        ("FREE", GOLD_DEEP)
    } else if recording {
        ("REC", GOLD_DEEP)
    } else {
        ("IDLE", INK_FAINT)
    };
    let state_pos = origin + Vec2::new(124.0, 36.5);
    text_embossed(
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
                mix(FACE_MID, INK_SOFT, a),
            );
        }
    }

    // Waveform: burnt brown bars on the pale face.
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
            mix(FACE_MID, INK_FAINT, 0.45)
        } else if active {
            mix(FACE_MID, INK, 0.82)
        } else {
            mix(FACE_MID, INK_FAINT, 0.45)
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
            let cap = mix(FACE_MID, GOLD_DEEP, 0.8);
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

    // Live transcript tail (124,53,204,17).
    let live_rect = Rect::from_min_size(origin + Vec2::new(124.0, 53.0), Vec2::new(204.0, 18.0));
    let live_font = FontId::new(12.5, FontFamily::Name("serif".into()));
    let live_color = if active {
        INK
    } else if processing {
        mix(INK, FACE_MID, 0.22)
    } else {
        INK_FAINT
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
                RUST,
            );
        }
    }

    // Transport keys: raised wooden STOP and Cancel keys.
    let stop_rect = Rect::from_min_size(origin + Vec2::new(368.0, 14.0), Vec2::new(32.0, 30.0));
    let cancel_rect = Rect::from_min_size(origin + Vec2::new(404.0, 14.0), Vec2::new(32.0, 30.0));
    let stop_resp = wood_key_button(
        ui,
        stop_rect,
        ui.id().with("hud-stop"),
        "stop",
        "STOP",
        Tone::Raised,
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

    // Hands-free toggle (reference-style slide switch) + RAW checkbox.
    let rocker_rect = Rect::from_min_size(origin + Vec2::new(368.0, 51.0), Vec2::new(68.0, 16.0));
    let rocker = ui.interact(rocker_rect, ui.id().with("hud-rocker"), Sense::click());
    if rocker.hovered() && recording {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let track = Rect::from_min_size(rocker_rect.min, Vec2::new(30.0, 15.0));
    let t = ui.ctx().animate_bool_responsive(rocker.id, model.locked);
    draw_well(painter, track, 7);
    if model.locked {
        let fill = Rect::from_min_size(
            Pos2::new(track.left() + 2.0, track.top() + 2.0),
            Vec2::new((track.width() - 4.0) * 0.58, track.height() - 4.0),
        );
        painter.rect_filled(fill, CornerRadius::same(5), GOLD);
    }
    let knob_d = track.height() - 4.0;
    let cx = egui::lerp(
        (track.left() + 2.0 + knob_d * 0.5)..=(track.right() - 2.0 - knob_d * 0.5),
        t,
    );
    let knob = Rect::from_center_size(Pos2::new(cx, track.center().y), Vec2::splat(knob_d));
    draw_face(
        painter,
        knob,
        5,
        rocker.hovered(),
        false,
        true,
        Tone::Raised,
    );
    painter.text(
        Pos2::new(track.right() + 5.0, rocker_rect.center().y),
        Align2::LEFT_CENTER,
        "FREE",
        FontId::new(7.0, FontFamily::Name("slab".into())),
        if model.locked { INK } else { INK_FAINT },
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
        if model.raw_mode { INK } else { INK_FAINT },
    );
    if raw.clicked() && recording {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::ToggleRaw));
    }

    // Processing progress pill (reference-style inset track + gold fill).
    if processing {
        let track = Rect::from_min_size(origin + Vec2::new(124.0, 77.0), Vec2::new(206.0, 6.0));
        draw_well(painter, track, 3);
        let w = 56.0;
        let travel = (track.width() - w - 4.0).max(1.0);
        let p = (time * 0.65).fract();
        let bar = Rect::from_min_size(
            Pos2::new(track.left() + 2.0 + travel * p, track.top() + 1.5),
            Vec2::new(w, track.height() - 3.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), GOLD_DEEP);
        let gloss = Rect::from_min_size(
            Pos2::new(bar.left() + 3.0, bar.top() + 0.4),
            Vec2::new((bar.width() - 6.0).max(1.0), 1.0),
        );
        painter.rect_filled(
            gloss,
            CornerRadius::same(1),
            Color32::from_rgba_premultiplied(40, 30, 16, 0),
        );
    }
}

fn radio_hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

/// 7-segment counter tuned for the pale wood face: dark burnt-brown lit
/// segments with a warm amber core.
pub fn draw_time_counter_light(
    painter: &egui::Painter,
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
    let lit = mix(FACE_MID, Color32::from_rgb(0x4C, 0x28, 0x0A), alpha);
    let core = mix(FACE_MID, Color32::from_rgb(0xAE, 0x60, 0x22), alpha * 0.9);
    let unlit = Color32::from_rgb(0xD8, 0xBF, 0x99);
    for (gi, (a, b)) in groups.iter().enumerate() {
        if gi > 0 {
            let cx = x + colon_w * 0.5 - 1.0;
            let col = mix(FACE_MID, Color32::from_rgb(0x6B, 0x3C, 0x14), alpha);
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

/// Wooden transport key with carved symbol and slab caption. Used on the HUD
/// and reused for the classic slim HUD.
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
    let dark = dim(INK, enabled);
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
            painter.rect_filled(
                Rect::from_center_size(glyph_center + Vec2::new(0.0, 1.0), Vec2::splat(s * 0.55)),
                CornerRadius::same(1),
                Color32::from_rgba_premultiplied(210, 160, 110, 0),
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
            mix(dark, FACE_MID, 0.25),
        );
    }
    resp
}

/// Classic slim HUD (300×44) in light wood.
pub fn draw_classic_hud_light(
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
    painter.rect_filled(
        shell.translate(Vec2::new(0.0, 3.0)),
        CornerRadius::same(9),
        Color32::from_rgba_premultiplied(60, 40, 20, 110),
    );
    painter.rect_filled(
        shell.translate(Vec2::new(0.0, 2.0)),
        CornerRadius::same(8),
        LIP,
    );
    painter.rect_filled(shell, CornerRadius::same(8), BORDER);
    art.paint_planks(painter, shell.shrink(2.0));
    let face = shell.shrink(5.0);
    draw_face(painter, face, 5, false, false, true, Tone::Raised);
    let state_color = if model.transcribing {
        Color32::from_rgb(0x5E, 0x63, 0x33)
    } else if model.recording || model.meeting {
        GOLD_DEEP
    } else {
        INK_FAINT
    };
    painter.circle_filled(origin + Vec2::new(16.0, 22.0), 4.0, state_color);
    painter.circle_stroke(
        origin + Vec2::new(16.0, 22.0),
        4.0,
        Stroke::new(1.0_f32, BORDER),
    );
    text_embossed(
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
        INK,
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
                mix(FACE_MID, INK, 0.8)
            } else {
                mix(FACE_MID, INK_FAINT, 0.5)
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
        Tone::Raised,
        !model.transcribing,
    );
    if stop.clicked() && !model.transcribing {
        let _ = cmd_tx.send(AppCommand::Hud(HudAction::Stop));
    }
    let _ = KeyTone::Stop;
}
