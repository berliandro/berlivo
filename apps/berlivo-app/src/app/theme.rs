//! Berlivo Hardware UI facade: tokens + painted controls.
//!
//! The real design system lives in [`super::hardware`] (Berlivo Hardware UI
//! Kit v1.0: bead-blasted aluminum, glossy jet-black OLED glass, matte
//! graphite hardware, one record-red accent). This module re-exports the
//! tokens under the names the views already use and implements the shared
//! painted controls (wells, keycaps, segmented selector, toggle, slider, lamps
//! and the studio style). Views must not hard-code palette values.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Key, Painter, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, Visuals,
};

use super::hardware::materials::{graphite_key_cap, paint_well, well_shapes};
use super::hardware::paint::with_alpha;
use super::hardware::tokens as hw;
use super::hardware::typography;

#[allow(unused_imports)]
pub use super::hardware::tokens::{
    HAIRLINE, RADIUS_2XL, RADIUS_3XL, RADIUS_LG, RADIUS_MD, RADIUS_SM, RADIUS_XL, RADIUS_XS, S12,
    S16, S2, S20, S24, S32, S4, S40, S6, S8,
};

// ---------------------------------------------------------------------------
// Color tokens (light studio world: ink on aluminum, OLED ink on glass)

/// Studio base behind all panels (the gradient is painted in the shell).
pub const BG_VOID: Color32 = hw::STUDIO_BG_1;
/// Primary aluminum panel fill.
pub const BG_SURFACE: Color32 = hw::ALU_FACE_MID;
/// Hovered aluminum panel / row fill.
pub const BG_SURFACE_HOVER: Color32 = hw::ALU_FACE_80;
/// Recessed well base.
pub const BG_WELL: Color32 = hw::ALU_RECESS;

/// Ink hairline at ~24% (premultiplied).
pub const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(14, 15, 17, 61);
/// Ink hairline at ~48% for interactive boundaries (premultiplied).
pub const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(23, 25, 29, 122);

/// Headings, active labels, body copy on aluminum (`#23272c`).
pub const TEXT_PRIMARY: Color32 = hw::TEXT_BODY;
/// Descriptions, timestamps, readable hints (`#2f353c`).
pub const TEXT_SECONDARY: Color32 = hw::TEXT_SECONDARY_INK;
/// Quiet captions, disabled, decorative micro text (`#3a4047`).
pub const TEXT_MUTED: Color32 = hw::TEXT_CAPTION_INK;

/// The single accent: record red `#fa4635`.
pub const SIGNAL_ORANGE: Color32 = hw::ACCENT;
/// Record red at 13% (premultiplied wash).
pub const SIGNAL_ORANGE_SOFT: Color32 = Color32::from_rgba_premultiplied(33, 9, 7, 33);
/// Ink on a solid record-red key.
#[allow(dead_code)]
pub const ON_SIGNAL: Color32 = hw::RECORD_KEY_INK;

/// Status inks tuned for legibility on light aluminum (`#1f6642`).
pub const STATUS_READY: Color32 = hw::STATUS_READY_INK;
/// Warning ink (`#84580c`).
pub const STATUS_WARN: Color32 = hw::STATUS_WARN_INK;
/// Danger ink (`#a82a1f`).
pub const STATUS_DANGER: Color32 = hw::STATUS_DANGER_INK;
/// Danger wash (premultiplied).
pub const STATUS_DANGER_SOFT: Color32 = Color32::from_rgba_premultiplied(24, 6, 4, 36);

/// Bright lamp colors (used by [`led_dot`] halos).
pub const LAMP_GREEN: Color32 = hw::SIGNAL_OK;
pub const LAMP_AMBER: Color32 = hw::STRIP_AMBER;
pub const LAMP_RED: Color32 = hw::REC_DOT;

// ---------------------------------------------------------------------------
// Shape / spacing tokens

/// Small keycap / chip radius (`radius.xs` = 4).
pub const RADIUS_KEY: u8 = RADIUS_XS;
/// Nested control radius inside cards (`radius.sm` = 8): 24 - 16 px inset.
pub const RADIUS_CONTROL: u8 = RADIUS_SM;
/// Panel / card radius (`radius.lg` = 24).
pub const RADIUS_CARD: u8 = RADIUS_LG;
/// Popover / window radius (`radius.lg` = 24).
pub const RADIUS_PANEL: u8 = RADIUS_LG;
/// Pill radius.
pub const RADIUS_PILL: u8 = 255;

/// Maximum width of a settings / labs / vocabulary / capture row.
pub const ROW_MAX_W: f32 = 820.0;

// ---------------------------------------------------------------------------
// Type

/// Body / language face (Space Grotesk Regular).
pub fn sans(size: f32) -> FontId {
    typography::body(size)
}

/// Strong (bold) body face.
pub fn sans_bold(size: f32) -> FontId {
    typography::bold(size)
}

/// Uppercase hardware label face (Space Grotesk Medium, +8% tracking).
pub fn label_font(size: f32) -> FontId {
    typography::label(size)
}

/// Readout/mono face (Space Mono, dotted zero).
pub fn mono(size: f32) -> FontId {
    typography::mono(size)
}

/// Bold measurement face.
pub fn mono_bold(size: f32) -> FontId {
    typography::mono_bold(size)
}

/// Micro uppercase monospace caption.
pub fn micro() -> FontId {
    mono(9.5)
}

// ---------------------------------------------------------------------------
// Painting primitives

/// Flat rounded panel: fill plus optional 1px inside stroke. Callers should
/// prefer [`super::hardware::panel`] aluminum materials for large surfaces.
pub fn matte_panel(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    fill: Color32,
    stroke: Option<Color32>,
) {
    let corner = CornerRadius::same(radius);
    painter.rect_filled(rect, corner, fill);
    if let Some(color) = stroke {
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(HAIRLINE, color),
            StrokeKind::Inside,
        );
    }
}

/// Recessed aluminum well (painted without grain; callers with a `Context`
/// should use [`well_in`]). Returns the padded content rect (10x7 inset).
pub fn well(painter: &Painter, rect: Rect, radius: u8, hovered: bool, focused: bool) -> Rect {
    painter.add(egui::Shape::Vec(well_shapes(
        None, rect, radius, hovered, focused,
    )));
    let inset = Vec2::new(
        10.0_f32.min(rect.width() * 0.5),
        7.0_f32.min(rect.height() * 0.5),
    );
    rect.shrink2(inset)
}

/// Recessed aluminum well with bead-blasted grain.
pub fn well_in(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    focused: bool,
) -> Rect {
    paint_well(ctx, painter, rect, radius, hovered, focused);
    let inset = Vec2::new(
        10.0_f32.min(rect.width() * 0.5),
        7.0_f32.min(rect.height() * 0.5),
    );
    rect.shrink2(inset)
}

/// Recessed panel seam line (1px dark core + 1px light line below).
pub fn hairline(painter: &Painter, x0: f32, x1: f32, y: f32) {
    super::hardware::materials::seam_h(painter, x0, x1, y);
}

/// Small graphite keycap with a light monospace legend.
pub fn keycap(painter: &Painter, rect: Rect, legend: &str) {
    let corner = CornerRadius::same(RADIUS_XS);
    if rect.width() > 1.0 && rect.height() > 1.0 {
        // Flat graphite keycap: solid fill + subtle right light + hairline.
        painter.rect_filled(rect, corner, hw::KEY_GRAPHITE_FILL);
        let body = super::hardware::paint::round_rect_poly(rect, corner, 5);
        super::hardware::materials::key_reflections(painter, &body, rect, 0.10, 0.0);
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0_f32, with_alpha(hw::GRAPHITE_BOTTOM_LIP, 0.80)),
            StrokeKind::Inside,
        );
    }
    let font = mono(10.0);
    painter
        .with_clip_rect(rect.shrink2(Vec2::new(1.0, 0.0)))
        .text(
            rect.center(),
            Align2::CENTER_CENTER,
            legend,
            font,
            hw::GRAPHITE_LABEL,
        );
}

/// Indicator lamp: 4px jewel dot with the kit halo when `glow` is set.
/// Bright kit lamp colors replace the darker status inks used for text.
pub fn led_dot(painter: &Painter, center: Pos2, color: Color32, glow: bool) {
    let lamp_color = if color == STATUS_READY {
        LAMP_GREEN
    } else if color == STATUS_WARN {
        LAMP_AMBER
    } else if color == STATUS_DANGER || color == SIGNAL_ORANGE {
        LAMP_RED
    } else {
        color
    };
    let lit = glow || lamp_color != color || color == STATUS_READY || color == SIGNAL_ORANGE;
    let _ = lit;
    // Non-accent neutral dots render as a matte lens; colored dots glow.
    let is_neutral = color == TEXT_MUTED || color == TEXT_SECONDARY || color == TEXT_PRIMARY;
    if is_neutral {
        super::hardware::lamp::paint(painter, center, 4.0, color, false, 0.0);
    } else {
        super::hardware::lamp::paint(
            painter,
            center,
            4.0,
            lamp_color,
            true,
            if glow { 1.0 } else { 0.72 },
        );
    }
}

/// Record-red focus ring drawn inside `rect` (light aluminum surfaces).
pub fn focus_ring(painter: &Painter, rect: Rect, radius: u8) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.6_f32, with_alpha(hw::ACCENT, 0.92)),
        StrokeKind::Inside,
    );
}

/// Selected nav / list row: recessed aluminum plate with a 3px record-red
/// indicator bar. Returns the content rect after the bar plus 8px.
pub fn nav_active(painter: &Painter, rect: Rect, radius: u8) -> Rect {
    let corner = CornerRadius::same(radius);
    // Flat selected plate: solid well tone + one hairline border.
    painter.rect_filled(rect, corner, hw::SURFACE_WELL);
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(1.0_f32, with_alpha(hw::SURFACE_BORDER_INK, 0.12)),
        StrokeKind::Inside,
    );
    // Crisp 3px record-red indicator bar (no halo).
    let bar_h = (rect.height() - 14.0).clamp(8.0, 16.0);
    let bar = Rect::from_min_size(
        Pos2::new(rect.left() + 7.0, rect.center().y - bar_h * 0.5),
        Vec2::new(3.0, bar_h),
    );
    painter.rect_filled(bar, CornerRadius::same(1), hw::REC_DOT);
    // Content starts 16 px in: 7 bar + 3 bar + 6 gap.
    Rect::from_min_max(Pos2::new(rect.left() + 16.0, rect.top()), rect.max)
}

// ---------------------------------------------------------------------------
// Waveform (for embedded meters on aluminum; OLED content lives in hardware::oled)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveState {
    Idle,
    Recording,
    Processing,
}

// ---------------------------------------------------------------------------
// Painted controls

/// Recessed segmented selector: aluminum track, selected segment as a raised
/// graphite key pill. Returns each segment's rect.
pub fn paint_segmented(
    painter: &Painter,
    rect: Rect,
    labels: &[&str],
    selected: usize,
) -> Vec<Rect> {
    let mut segments = Vec::with_capacity(labels.len());
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return segments;
    }
    let radius = (rect.height() * 0.5).round().min(255.0) as u8;
    // Flat recessed track + hairline.
    painter.add(egui::Shape::Vec(well_shapes(
        None, rect, radius, false, false,
    )));
    if labels.is_empty() {
        return segments;
    }
    let inner = rect.shrink(3.0);
    let seg_w = inner.width() / labels.len() as f32;
    let seg_r = ((inner.height() * 0.5).round() as u8).max(1);
    for (i, label) in labels.iter().enumerate() {
        let seg = Rect::from_min_size(
            Pos2::new(inner.left() + i as f32 * seg_w, inner.top()),
            Vec2::new(seg_w, inner.height()),
        );
        segments.push(seg);
        if i == selected {
            // Flat graphite pill: solid fill + soft right light + hairline.
            let pill_radii = CornerRadius::same(seg_r);
            let body = super::hardware::paint::round_rect_poly(seg, pill_radii, 6);
            painter.rect_filled(seg, pill_radii, hw::KEY_GRAPHITE_FILL);
            super::hardware::materials::key_reflections(painter, &body, seg, 0.14, 0.0);
            painter.rect_stroke(
                seg,
                pill_radii,
                Stroke::new(1.0_f32, with_alpha(hw::GRAPHITE_BOTTOM_LIP, 0.80)),
                StrokeKind::Inside,
            );
        }
        let ink = if i == selected {
            hw::GRAPHITE_LABEL
        } else {
            hw::LABEL_INK
        };
        let galley = painter.layout_no_wrap(label.to_uppercase(), typography::label(11.0), ink);
        let pos = seg.center() - galley.size() * 0.5;
        painter
            .with_clip_rect(seg.shrink2(Vec2::new(2.0, 0.0)))
            .galley(pos, galley, ink);
    }
    segments
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconTone {
    Quiet,
}

/// What [`segmented`] reports back.
pub struct SegmentedResponse {
    pub response: Response,
    pub clicked: Option<usize>,
}

/// Segmented selector widget (hardware style: see [`paint_segmented`]).
pub fn segmented(ui: &mut Ui, width: f32, labels: &[&str], selected: usize) -> SegmentedResponse {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), sense);

    let mut clicked = None;
    if ui.is_rect_visible(rect) {
        let segments = paint_segmented(ui.painter(), rect, labels, selected);
        if enabled {
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                response.request_focus();
                clicked = response
                    .interact_pointer_pos()
                    .and_then(|pos| segments.iter().position(|seg| seg.contains(pos)));
            }
        }
        if response.has_focus() {
            let r = ((rect.height() * 0.5).round() as u8).max(1);
            focus_ring(ui.painter(), rect.expand(1.0), r + 1);
        }
        if !enabled {
            quilt(ui.painter(), rect, ((rect.height() * 0.5) as u8).max(1));
        }
    }

    SegmentedResponse { response, clicked }
}

/// Horizontal hardware slider with optional right-aligned mono readout.
pub fn slider(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    width: f32,
    readout: Option<&str>,
) -> Response {
    super::hardware::slider::horizontal(ui, value, range, width, readout)
}

fn quilt(painter: &Painter, rect: Rect, radius: u8) {
    painter.rect_filled(
        rect,
        CornerRadius::same(radius),
        Color32::from_rgba_premultiplied(150, 152, 155, 150),
    );
}

#[inline]
fn toggle_fraction(value: bool) -> f32 {
    if value {
        1.0
    } else {
        0.0
    }
}

/// Hardware toggle: recessed aluminum capsule with a dark groove and a
/// graphite pill thumb. ON lights a small record-red lamp in the groove (the
/// track itself is never filled with accent color).
pub fn paint_toggle(painter: &Painter, rect: Rect, t: f32, hovered: bool) {
    let t = t.clamp(0.0, 1.0);
    let on = t > 0.5;
    let radius = ((rect.height() * 0.5).round() as u8).max(1);
    let corner = CornerRadius::same(radius);
    let track = rect;
    // Flat monochrome capsule track: well tone off, graphite on.
    let track_fill = if on {
        if hovered {
            hw::KEY_GRAPHITE_HOVER
        } else {
            hw::KEY_GRAPHITE_FILL
        }
    } else if hovered {
        hw::SURFACE_WELL_HOVER
    } else {
        hw::SURFACE_WELL
    };
    painter.rect_filled(track, corner, track_fill);
    painter.rect_stroke(
        track,
        corner,
        Stroke::new(
            1.0_f32,
            with_alpha(
                if on {
                    Color32::from_rgb(0x0f, 0x11, 0x14)
                } else {
                    hw::SURFACE_BORDER_INK
                },
                0.45,
            ),
        ),
        StrokeKind::Inside,
    );
    // Flat thumb: light aluminum when on, graphite when off.
    let travel = (rect.width() - 22.0).max(0.0);
    let cx = rect.left() + 11.0 + t * travel;
    let thumb = Rect::from_center_size(Pos2::new(cx, rect.center().y), Vec2::new(18.0, 18.0));
    let tr = 9u8;
    let thumb_radii = CornerRadius::same(tr);
    let body = super::hardware::paint::round_rect_poly(thumb, thumb_radii, 6);
    if on {
        painter.rect_filled(thumb, thumb_radii, hw::THUMB_LIGHT);
        painter.rect_stroke(
            thumb,
            thumb_radii,
            Stroke::new(1.0_f32, with_alpha(Color32::BLACK, 0.18)),
            StrokeKind::Inside,
        );
    } else {
        painter.rect_filled(thumb, thumb_radii, hw::KEY_GRAPHITE_FILL);
        super::hardware::materials::key_reflections(painter, &body, thumb, 0.16, 0.0);
        painter.rect_stroke(
            thumb,
            thumb_radii,
            Stroke::new(
                1.0_f32,
                with_alpha(Color32::from_rgb(0x0d, 0x0f, 0x12), 0.70),
            ),
            StrokeKind::Inside,
        );
    }
}

/// 38x22 hardware toggle. Toggles on click (or Space/Enter while focused).
pub fn toggle(ui: &mut Ui, value: &mut bool) -> Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(38.0, 22.0), sense);

    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        let keyboard = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
        if response.clicked() || keyboard {
            *value = !*value;
            response.mark_changed();
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    if ui.is_rect_visible(rect) {
        let t = toggle_fraction(*value);
        paint_toggle(ui.painter(), rect, t, enabled && response.hovered());
        if response.has_focus() {
            focus_ring(
                ui.painter(),
                rect.expand(2.0),
                ((rect.height() * 0.5) as u8) + 2,
            );
        }
        if !enabled {
            quilt(ui.painter(), rect, ((rect.height() * 0.5) as u8).max(1));
        }
    }

    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *value, "")
    });

    response
}

/// Square graphite micro-key with a centered 16px engraved icon.
pub fn icon_button(
    ui: &mut Ui,
    size: f32,
    _tone: IconTone,
    paint: impl FnOnce(&Painter, Rect, Color32),
) -> Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let size = size.max(24.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);

    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let cap = if pressed {
            rect.translate(Vec2::new(0.0, 1.5))
        } else {
            rect
        };
        graphite_key_cap(&ctx, painter, cap, RADIUS_SM, hovered, pressed);
        if response.has_focus() {
            painter.rect_stroke(
                rect.shrink(2.5),
                CornerRadius::same(RADIUS_XS),
                Stroke::new(1.2_f32, with_alpha(hw::BRASS_GOLD_SPEC, 0.65)),
                StrokeKind::Inside,
            );
        }
        let ink = if enabled {
            if hovered {
                Color32::from_rgb(0xf2, 0xf3, 0xf4)
            } else {
                hw::GRAPHITE_LABEL
            }
        } else {
            with_alpha(hw::GRAPHITE_LABEL, 0.45)
        };
        let icon = Rect::from_center_size(cap.center(), Vec2::splat(16.0));
        paint(painter, icon, ink);
        if !enabled {
            painter.rect_filled(
                rect,
                CornerRadius::same(RADIUS_SM),
                with_alpha(Color32::from_rgb(0xc9, 0xcb, 0xce), 0.5),
            );
        }
        if enabled && hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    response
}

// ---------------------------------------------------------------------------
// Global style

/// Install the hardware faces, spacing and light studio visuals.
///
/// `_dark` is kept for signature compatibility; Berlivo is one light hardware
/// world built from bead-blasted aluminum + glossy OLED glass.
pub fn apply_style(ctx: &Context, _dark: bool) {
    typography::install(ctx);
    ctx.set_theme(egui::ThemePreference::Light);
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Heading, sans_bold(20.0)),
        (TextStyle::Body, sans(13.5)),
        (TextStyle::Button, sans_bold(12.0)),
        (TextStyle::Small, sans(11.0)),
        (TextStyle::Monospace, mono(12.0)),
    ]
    .into();

    style.spacing.item_spacing = Vec2::new(S8, S6);
    style.spacing.button_padding = Vec2::new(S12, S6);
    style.spacing.interact_size = Vec2::new(S32, 30.0);
    style.spacing.window_margin = egui::Margin::same(14);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.indent = S16;
    style.spacing.icon_width = 16.0;
    style.spacing.icon_width_inner = 10.0;
    style.spacing.icon_spacing = S8;
    style.spacing.slider_width = 200.0;
    style.spacing.text_edit_width = 280.0;
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    style.animation_time = 0.08;

    let mut visuals = Visuals::light();
    visuals.dark_mode = false;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_VOID;
    visuals.window_fill = hw::SURFACE_FLOATING;
    visuals.extreme_bg_color = BG_WELL;
    visuals.faint_bg_color = hw::SURFACE_WELL;
    visuals.code_bg_color = BG_WELL;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_PANEL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.window_highlight_topmost = false;
    visuals.selection.bg_fill = SIGNAL_ORANGE_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, SIGNAL_ORANGE);
    visuals.hyperlink_color = STATUS_DANGER;
    visuals.warn_fg_color = STATUS_WARN;
    visuals.error_fg_color = STATUS_DANGER;
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, TEXT_PRIMARY);
    visuals.striped = false;
    visuals.slider_trailing_fill = false;

    let radius = CornerRadius::same(RADIUS_SM);
    let subtle = Stroke::new(HAIRLINE, BORDER_SUBTLE);
    let strong = Stroke::new(HAIRLINE, BORDER_STRONG);

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = subtle;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(HAIRLINE, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = radius;
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = hw::SURFACE_WELL;
    visuals.widgets.inactive.weak_bg_fill = hw::SURFACE_WELL;
    visuals.widgets.inactive.bg_stroke = subtle;
    visuals.widgets.inactive.fg_stroke = Stroke::new(HAIRLINE, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = radius;
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = hw::SURFACE_CARD;
    visuals.widgets.hovered.weak_bg_fill = hw::SURFACE_CARD;
    visuals.widgets.hovered.bg_stroke = strong;
    visuals.widgets.hovered.fg_stroke = Stroke::new(HAIRLINE, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = radius;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = hw::SURFACE_WELL_HOVER;
    visuals.widgets.active.weak_bg_fill = hw::SURFACE_WELL_HOVER;
    visuals.widgets.active.bg_stroke = strong;
    visuals.widgets.active.fg_stroke = Stroke::new(HAIRLINE, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = radius;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = hw::SURFACE_CARD;
    visuals.widgets.open.weak_bg_fill = hw::SURFACE_CARD;
    visuals.widgets.open.bg_stroke = strong;
    visuals.widgets.open.fg_stroke = Stroke::new(HAIRLINE, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = radius;
    visuals.widgets.open.expansion = 0.0;

    style.visuals = visuals;
    ctx.set_style(style);
}

// ---------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    use super::*;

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
    fn text_contrast_meets_the_floor_on_aluminum() {
        let secondary = contrast(TEXT_SECONDARY, hw::ALU_FACE_LO);
        assert!(
            secondary >= 4.5,
            "TEXT_SECONDARY on the darkest aluminum is {secondary:.2}:1, below 4.5:1"
        );

        let on_record = contrast(ON_SIGNAL, SIGNAL_ORANGE);
        assert!(
            on_record >= 4.5,
            "ON_SIGNAL on record red is {on_record:.2}:1, below 4.5:1"
        );

        let primary = contrast(TEXT_PRIMARY, hw::ALU_FACE_MID);
        assert!(
            primary >= 7.0,
            "TEXT_PRIMARY on aluminum mid is {primary:.2}:1, below 7:1"
        );

        let on_glass = contrast(hw::INK_READOUT, hw::GLASS_DARK);
        assert!(
            on_glass >= 12.0,
            "OLED readout ink on glass is {on_glass:.2}:1"
        );

        let graphite_key = contrast(hw::GRAPHITE_LABEL, hw::GRAPHITE_MID);
        assert!(
            graphite_key >= 6.0,
            "graphite key label on graphite mid is {graphite_key:.2}:1, below 6:1"
        );
    }

    #[test]
    fn radius_tokens_are_the_kit_scale() {
        assert_eq!(RADIUS_XS, 4);
        assert_eq!(RADIUS_SM, 8);
        assert_eq!(RADIUS_MD, 14);
        assert_eq!(RADIUS_LG, 24);
        assert_eq!(RADIUS_XL, 45);
        assert_eq!(RADIUS_2XL, 74);
        assert_eq!(RADIUS_3XL, 86);
        assert_eq!(RADIUS_CARD, 24);
        assert_eq!(RADIUS_CONTROL, 8);
        // Nested rounding: 24 outer - 16 inset = 8 inner.
        assert_eq!(hw::nested_radius(24.0, 16.0), 8.0);
        // Never below the minimum radius token.
        assert_eq!(hw::nested_radius(20.0, 16.0), 4.0);
    }

    #[test]
    fn accent_is_record_red() {
        assert_eq!(SIGNAL_ORANGE, Color32::from_rgb(0xfa, 0x46, 0x35));
        assert_eq!(hw::ACCENT, SIGNAL_ORANGE);
    }
}
