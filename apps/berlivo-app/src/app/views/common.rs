//! Shared view widgets for the Berlivo Hardware UI.
//!
//! A thin, stable layer over [`theme`] / [`super::super::hardware`]: flat
//! shadowless aluminum cards, graphite and record-red hardware keys (lit from
//! the upper-right), recessed aluminum wells, engraved uppercase field labels
//! and lamp status plates.
//! Every view composes its screen from these primitives so materials, radii
//! and type stay consistent across panes.

use std::ops::RangeInclusive;
use std::time::Duration;

use berlivo_core::settings::Retention;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontId, Frame, Key, Layout, Margin, Modifiers,
    Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2,
};

use super::super::hardware::key::{paint_key, KeyState, KeyTone};
use super::super::hardware::{materials, paint as hw_paint, tokens as hw, typography};
use super::super::icons::{self, Icon};
use super::super::theme;

// ---------------------------------------------------------------------------
// Measures

/// Reading measure for prose (~62ch at 13.5 px).
pub const PROSE_MEASURE: f32 = 620.0;
/// Transcript reading measure (~65ch at 13.5 px).
pub const TRANSCRIPT_MEASURE: f32 = 640.0;
/// Maximum width of a settings, labs, vocabulary or capture row.
pub const ROW_MAX_W: f32 = theme::ROW_MAX_W;

/// Primary / secondary hardware key height.
const CONTROL_H: f32 = 34.0;
/// Ghost key height.
const GHOST_H: f32 = 28.0;
/// Status plate height.
const PILL_H: f32 = 28.0;

// ---------------------------------------------------------------------------
// Structure

/// In-page section heading (bold body face, `TEXT_PRIMARY`).
pub fn section_heading(ui: &mut Ui, text: &str) {
    label(ui, text, 15.0, theme::TEXT_PRIMARY, true);
}

/// Micro uppercase group label (mono 9.5, `TEXT_SECONDARY`).
pub fn section_label(ui: &mut Ui, text: &str) {
    micro_text(ui, text, theme::TEXT_SECONDARY);
}

/// Bead-blasted aluminum card: radius.lg (24), 16 px inner margin, flat body
/// (no cast shadow; shadows are reserved for floating overlays, the hero bar
/// display, the HUD and the rail slab), diagonal face gradient, grain, lit
/// top/right bevels. Never nest a card inside a card.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let slot = ui.painter().add(egui::Shape::Noop);
    let out = Frame::new()
        .fill(Color32::TRANSPARENT)
        .inner_margin(Margin::same(theme::S16 as i8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        });
    let rect = out.response.rect;
    if ui.is_rect_visible(rect) {
        let shapes = materials::module_panel_shapes(ui.ctx(), rect, theme::RADIUS_CARD);
        ui.painter().set(slot, egui::Shape::Vec(shapes));
    }
    out.inner
}

/// Full-width recessed panel seam: 1 px dark core `#4a4d51` at 88% + 1 px
/// light line `#e6e8ea` at 62% below it (2 px allocated).
pub fn hairline(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 2.0), Sense::hover());
    materials::seam_h(ui.painter(), rect.left(), rect.right(), rect.top());
}

/// Centered quiet empty state: title (15) over body copy at [`PROSE_MEASURE`].
pub fn empty_state(ui: &mut Ui, title: &str, body: &str) {
    ui.add_space(theme::S40);
    ui.vertical_centered(|ui| {
        label(ui, title, 15.0, theme::TEXT_PRIMARY, true);
        ui.add_space(theme::S6);
        ui.scope(|ui| {
            ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
            label(ui, body, 12.5, theme::TEXT_SECONDARY, false);
        });
    });
}

/// Clamp the current column to `max` without ever widening it past the space
/// it already has (`set_max_width` can expand a child).
pub fn clamp_width(ui: &mut Ui, max: f32) {
    ui.set_max_width(max.min(ui.available_width()));
}

// ---------------------------------------------------------------------------
// Text

/// Body text at `size` and `color`; `strong` switches to the bold face.
pub fn label(
    ui: &mut Ui,
    text: impl Into<String>,
    size: f32,
    color: Color32,
    strong: bool,
) -> Response {
    let font = if strong {
        theme::sans_bold(size)
    } else {
        theme::sans(size)
    };
    let rich = RichText::new(text.into()).font(font).color(color);
    ui.add(egui::Label::new(rich).selectable(false).wrap())
}

/// Prose paragraph clamped to [`PROSE_MEASURE`], never the full card width.
pub fn prose(ui: &mut Ui, text: impl Into<String>, size: f32, color: Color32) {
    let rich = RichText::new(text.into())
        .font(theme::sans(size))
        .color(color);
    ui.scope(|ui| {
        ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
        ui.add(egui::Label::new(rich).selectable(false).wrap());
    });
}

fn micro_text(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let rich = RichText::new(text.to_uppercase())
        .font(theme::micro())
        .color(color);
    ui.add(egui::Label::new(rich).selectable(false).wrap())
}

/// Uppercase hardware label (Space Grotesk Medium, tracking +8%) as a widget.
pub fn engraved_label(ui: &mut Ui, text: &str, size: f32, color: Color32) -> Response {
    let rich = RichText::new(text.to_uppercase())
        .font(theme::label_font(size))
        .color(color)
        .extra_letter_spacing(size * hw::TRACKING_CAPS);
    ui.add(egui::Label::new(rich).selectable(false).wrap())
}

fn fits(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> bool {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), theme::TEXT_PRIMARY)
        .size()
        .x
        <= max_width
}

/// Longest prefix of `text` that fits `max_width`, cut at a word boundary and
/// closed with `…`. Returns `text` unchanged when it already fits.
pub fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    if max_width <= 1.0 || fits(ui, text, font, max_width) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if fits(ui, &candidate, font, max_width) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    // Prefer a word boundary; fall back to the hard cut for one long token.
    let mut cut = lo;
    while cut > 0 && !chars[cut - 1].is_whitespace() {
        cut -= 1;
    }
    if cut == 0 {
        cut = lo;
    }
    let mut out: String = chars[..cut].iter().collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

/// Middle ellipsis for long paths and URLs: keeps the root and the tail.
pub fn middle_ellipsize(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    if max_width <= 1.0 || fits(ui, text, font, max_width) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let head: String = chars.iter().take(12).collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let tail: String = chars[chars.len() - mid..].iter().collect();
        let candidate = format!("{head}…{tail}");
        if fits(ui, &candidate, font, max_width) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let tail: String = chars[chars.len().saturating_sub(lo)..].iter().collect();
    format!("{head}…{tail}")
}

// ---------------------------------------------------------------------------
// Buttons (hardware keys)

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

fn tone_key(tone: Tone) -> KeyTone {
    match tone {
        Tone::Primary => KeyTone::Record,
        Tone::Secondary => KeyTone::Graphite,
        Tone::Danger => KeyTone::Danger,
        Tone::Ghost => KeyTone::Graphite,
    }
}

/// Width a hardware key needs for `text` at the standard sizes.
pub fn key_width(ui: &Ui, text: &str, tone_is_ghost: bool) -> f32 {
    if tone_is_ghost {
        let galley = typography::engraved_galley(ui.painter(), text, 10.5, theme::TEXT_PRIMARY);
        (galley.size().x + 20.0).max(40.0)
    } else {
        let galley = typography::engraved_galley(ui.painter(), text, 11.5, Color32::WHITE);
        (galley.size().x + 32.0).max(72.0)
    }
}

/// Hardware key button: graphite cap (secondary / danger) or the single
/// record-red key (primary). Ghost actions are quiet engraved text keys.
fn button(ui: &mut Ui, text: &str, tone: Tone, enabled: bool) -> Response {
    let ghost = tone == Tone::Ghost;
    let height = if ghost { GHOST_H } else { CONTROL_H };
    let size = if ghost { 10.5 } else { 11.5 };
    let galley = typography::engraved_galley(
        ui.painter(),
        text,
        size,
        if ghost {
            theme::TEXT_PRIMARY
        } else {
            Color32::WHITE
        },
    );
    let (pad, min_w) = if ghost { (20.0, 40.0) } else { (32.0, 72.0) };
    let desired = (galley.size().x + pad).max(min_w);
    let width = desired.min(ui.available_width().max(min_w));

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);

    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        if response.hovered() || response.clicked() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if ghost {
            if pressed {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(theme::RADIUS_CONTROL),
                    with_alpha(hw::SURFACE_BORDER_INK, 0.12),
                );
            } else if hovered {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(theme::RADIUS_CONTROL),
                    with_alpha(hw::SURFACE_BORDER_INK, 0.07),
                );
            }
            let ink = if !enabled {
                with_alpha(theme::TEXT_SECONDARY, 0.45)
            } else if hovered {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            };
            let galley = typography::engraved_galley(painter, text, size, ink);
            let pos = rect.center() - galley.size() * 0.5;
            painter.galley(pos, galley, ink);
            if response.has_focus() {
                theme::focus_ring(painter, rect.shrink(1.0), theme::RADIUS_CONTROL);
            }
        } else {
            let state = KeyState {
                hovered,
                pressed,
                enabled,
                focused: response.has_focus(),
            };
            paint_key(ui.ctx(), painter, rect, tone_key(tone), state, text);
        }
    }

    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, text));
    response
}

fn with_alpha(color: Color32, a: f32) -> Color32 {
    hw_paint::with_alpha(color, a)
}

/// Record-red primary hardware key (one per view).
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Tone::Primary, true)
}

/// Primary key that can be disabled (45% opacity, not clickable).
pub fn primary_enabled(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, text, Tone::Primary, enabled)
}

/// Graphite secondary hardware key with engraved light label.
pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Tone::Secondary, true)
}

/// Danger action: graphite key with red engraving and hairline.
pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Tone::Danger, true)
}

/// Borderless quiet engraved action.
pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Tone::Ghost, true)
}

/// Small filter/option hardware key (radius.sm = 8): selected renders as a
/// raised graphite cap with a light engraved label; unselected is a recessed
/// aluminum plate with dark engraving. Used for tag filters and multi-select
/// chips across Labs, Modes, Meetings and Models.
pub fn hardware_chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let size = 10.0;
    let galley = typography::engraved_galley(ui.painter(), text, size, theme::TEXT_PRIMARY);
    let width = (galley.size().x + 24.0)
        .max(44.0)
        .min(ui.available_width().max(44.0));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let painter = ui.painter();
        if selected {
            materials::graphite_key_cap(ui.ctx(), painter, rect, theme::RADIUS_SM, hovered, false);
            let ink = hw::GRAPHITE_LABEL;
            let galley = typography::engraved_galley(painter, text, size, ink);
            let pos = rect.center() - galley.size() * 0.5;
            painter
                .with_clip_rect(rect.shrink2(Vec2::new(3.0, 0.0)))
                .galley(pos, galley, ink);
        } else {
            painter.add(egui::Shape::Vec(materials::well_shapes(
                Some(ui.ctx()),
                rect,
                theme::RADIUS_SM,
                hovered,
                false,
            )));
            let ink = if hovered {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            };
            let galley = typography::engraved_galley(painter, text, size, ink);
            let pos = rect.center() - galley.size() * 0.5;
            painter
                .with_clip_rect(rect.shrink2(Vec2::new(3.0, 0.0)))
                .galley(pos, galley, ink);
        }
        if response.has_focus() {
            theme::focus_ring(painter, rect.shrink(1.0), theme::RADIUS_SM);
        }
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, text)
    });
    response
}

/// Mini OLED glass plate carrying the white reference waveform (embedded
/// level meters on aluminum surfaces).
pub fn mini_waveform_oled(
    ui: &mut Ui,
    width: f32,
    height: f32,
    state: theme::WaveState,
    level: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let time = ui.input(|i| i.time) as f32;
        let wave = match state {
            theme::WaveState::Idle => super::super::hardware::oled::BarWave::Idle,
            theme::WaveState::Recording => {
                super::super::hardware::oled::BarWave::Recording { level }
            }
            theme::WaveState::Processing => super::super::hardware::oled::BarWave::Processing,
        };
        let painter = ui.painter();
        let glass = super::super::hardware::oled::paint_mini_glass(painter, rect);
        let area = glass.shrink2(Vec2::new(8.0, 4.0));
        super::super::hardware::oled::paint_wave_bars(painter, area, wave, time, true);
    }
    response
}

/// 26x26 square graphite micro-key with a hover tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let enabled = ui.is_enabled();
    let response = theme::icon_button(ui, 26.0, theme::IconTone::Quiet, |painter, rect, ink| {
        icons::draw(painter, rect, icon, ink)
    })
    .on_hover_text(tooltip);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tooltip));
    response
}

/// Boxless low-emphasis icon action for repeated row-level actions.
pub fn ghost_icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let enabled = ui.is_enabled();
    let response = theme::icon_button(ui, 26.0, theme::IconTone::Ghost, |painter, rect, ink| {
        icons::draw(painter, rect, icon, ink)
    })
    .on_hover_text(tooltip);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tooltip));
    response
}

// ---------------------------------------------------------------------------
// Inputs

/// Visible engraved field label: uppercase bold hardware label, +8%
/// tracking, `LABEL_INK` (`#3e444c`), 4 px above the control.
pub fn field_label(ui: &mut Ui, text: &str) {
    engraved_label(ui, text, 10.0, hw::LABEL_INK);
    ui.add_space(theme::S4);
}

fn field_id(ui: &Ui, salt: Option<&str>, label: &str) -> egui::Id {
    match salt {
        Some(salt) => ui.id().with(salt),
        None => ui.make_persistent_id(("field", label)),
    }
}

/// Label above a recessed aluminum input well. Returns the text edit response.
fn labeled_input(
    ui: &mut Ui,
    salt: Option<&str>,
    label: &str,
    width: f32,
    height: f32,
    add: impl FnOnce(&mut Ui, Rect, egui::Id) -> Response,
) -> Response {
    field_label(ui, label);
    let width = width.min(ui.available_width()).max(48.0);
    let id = field_id(ui, salt, label);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let hovered = ui.rect_contains_pointer(rect);
    let focused = ui.memory(|m| m.has_focus(id));
    let content = theme::well_in(
        ui.ctx(),
        ui.painter(),
        rect,
        theme::RADIUS_CONTROL,
        hovered,
        focused,
    );
    add(ui, content, id)
}

/// Labeled single-line text field.
pub fn labeled_text(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    labeled_input(ui, None, label, width, CONTROL_H, |ui, content, id| {
        let edit = egui::TextEdit::singleline(value)
            .id(id)
            .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
            .frame(false)
            .text_color(theme::TEXT_PRIMARY)
            .desired_width(content.width())
            .font(theme::sans(13.0));
        ui.put(content, edit)
    })
}

/// Labeled search field with a stable id salt (so focus survives list churn).
pub fn labeled_search(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    labeled_input(ui, Some(id), label, width, CONTROL_H, |ui, content, id| {
        let edit = egui::TextEdit::singleline(value)
            .id(id)
            .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
            .frame(false)
            .text_color(theme::TEXT_PRIMARY)
            .desired_width(content.width())
            .font(theme::sans(13.0));
        ui.put(content, edit)
    })
}

/// Labeled multi-line text area (`rows` visible lines).
pub fn labeled_multiline(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    hint: &str,
    rows: usize,
    width: f32,
) -> Response {
    let rows = rows.max(1);
    let height = 18.0 + rows as f32 * 18.0;
    labeled_input(ui, None, label, width, height, |ui, content, id| {
        let edit = egui::TextEdit::multiline(value)
            .id(id)
            .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
            .frame(false)
            .text_color(theme::TEXT_PRIMARY)
            .desired_rows(rows)
            .desired_width(content.width())
            .font(theme::sans(13.0));
        ui.put(content, edit)
    })
}

/// Hardware toggle (recessed aluminum capsule + graphite thumb).
pub fn toggle(ui: &mut Ui, value: &mut bool) -> Response {
    theme::toggle(ui, value)
}

/// Settings row: title + description on the left (≤560 px), control
/// right-aligned, clamped to [`ROW_MAX_W`], 12 px vertical padding, recessed
/// seam below. No nested card.
pub fn setting_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    control: impl FnOnce(&mut Ui),
) -> Response {
    let width = ui.available_width().min(ROW_MAX_W);
    ui.scope(|ui| {
        ui.set_width(width);
        ui.set_max_width(width);
        ui.add_space(theme::S12);
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            let text_w = (width - 210.0).clamp(180.0, 560.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, CONTROL_H),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(text_w);
                    ui.set_max_width(text_w);
                    label(ui, title, 13.0, theme::TEXT_PRIMARY, true);
                    if !desc.is_empty() {
                        label(ui, desc, 11.5, theme::TEXT_SECONDARY, false);
                    }
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                control(ui);
            });
        });
        ui.add_space(theme::S12);
        hairline(ui);
    })
    .response
}

/// Settings row with a toggle. Returns true when the value changed.
pub fn setting_toggle(ui: &mut Ui, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    setting_row(ui, title, desc, |ui| {
        if theme::toggle_labeled(ui, value, title).changed() {
            changed = true;
        }
    });
    changed
}

pub use super::super::theme::segmented;

/// Horizontal hardware slider with optional mono readout.
pub fn slider(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    width: f32,
    readout: Option<&str>,
) -> Response {
    theme::slider(ui, value, range, width, readout)
}

// ---------------------------------------------------------------------------
// Status

/// 8 px indicator lamp in `color` (kit halo; neutral colors render matte).
pub fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(theme::S8), Sense::hover());
    theme::led_dot(ui.painter(), rect.center(), color, false);
}

/// Flat status chip: well-tone capsule with a hairline border, a solid
/// status dot and an uppercase label (used for quiet inline states such as
/// "cancelled" or "no key").
pub fn status_pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let label = text.to_uppercase();
    let galley = typography::engraved_galley(ui.painter(), &label, 10.0, theme::TEXT_PRIMARY);
    let width = 12.0 + 8.0 + 6.0 + galley.size().x + 10.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, PILL_H), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = (PILL_H * 0.5).round() as u8;
        let corner = CornerRadius::same(radius);
        painter.rect_filled(rect, corner, hw::SURFACE_WELL);
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0_f32, with_alpha(hw::SURFACE_BORDER_INK, 0.16)),
            egui::StrokeKind::Inside,
        );
        let dot_color = if color == theme::STATUS_READY {
            theme::LAMP_GREEN
        } else if color == theme::STATUS_WARN {
            theme::LAMP_AMBER
        } else if color == theme::TEXT_SECONDARY {
            theme::TEXT_MUTED
        } else {
            hw::REC_DOT
        };
        painter.circle_filled(
            Pos2::new(rect.left() + 14.0, rect.center().y),
            3.0,
            dot_color,
        );
        let ink = theme::TEXT_PRIMARY;
        let galley = typography::engraved_galley(painter, &label, 10.0, ink);
        let pos = Pos2::new(rect.left() + 23.0, rect.center().y - galley.size().y * 0.5);
        painter
            .with_clip_rect(rect.shrink2(Vec2::new(2.0, 0.0)))
            .galley(pos, galley, ink);
    }
    response
}

// ---------------------------------------------------------------------------
// Data helpers (ported verbatim from the legacy layer)

/// Language choices as `(code, display name)`; `"auto"` first.
pub fn language_options() -> Vec<(String, String)> {
    [
        ("auto", "Auto (code-switching)"),
        ("en", "English"),
        ("id", "Bahasa Indonesia"),
        ("ms", "Bahasa Melayu"),
        ("zh", "中文"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("es", "Español"),
        ("fr", "Français"),
        ("de", "Deutsch"),
        ("pt", "Português"),
        ("it", "Italiano"),
        ("ar", "العربية"),
        ("hi", "हिन्दी"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

/// Display text for a retention setting.
pub fn retention_text(r: Retention) -> &'static str {
    match r {
        Retention::Off => "Off",
        Retention::Day => "24 hours",
        Retention::Week => "7 days",
        Retention::Month => "30 days",
        Retention::Forever => "Forever",
    }
}

/// Retention choices; `include_off` prepends "Off".
pub fn retention_options(include_off: bool) -> Vec<(Retention, String)> {
    let mut out = Vec::new();
    if include_off {
        out.push((Retention::Off, "Off".into()));
    }
    out.extend([
        (Retention::Day, "24 hours".into()),
        (Retention::Week, "7 days".into()),
        (Retention::Month, "30 days".into()),
        (Retention::Forever, "Forever".into()),
    ]);
    out
}

/// Audio retention choices: `None` follows the meetings retention.
pub fn audio_retention_options() -> Vec<(Option<Retention>, String)> {
    let mut out = vec![(None, "Follow meetings".into())];
    out.extend(
        retention_options(false)
            .into_iter()
            .map(|(r, l)| (Some(r), l)),
    );
    out
}

/// `MM:SS` duration.
pub fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// 8 px flat progress bar: solid well capsule + flat fill (no groove/bevels).
pub fn progress_bar(ui: &mut Ui, fraction: f32, color: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
    if !ui.is_rect_visible(rect) || rect.width() <= 0.0 {
        return;
    }
    let painter = ui.painter();
    let corner = CornerRadius::same(4);
    let track = Rect::from_min_max(
        Pos2::new(rect.left(), rect.center().y - 4.0),
        Pos2::new(rect.right(), rect.center().y + 4.0),
    );
    painter.rect_filled(track, corner, hw::SURFACE_WELL);
    painter.rect_stroke(
        track,
        corner,
        Stroke::new(1.0_f32, with_alpha(hw::SURFACE_BORDER_INK, 0.14)),
        egui::StrokeKind::Inside,
    );
    let inner = track.shrink(2.0);
    let filled_w = inner.width() * fraction.clamp(0.0, 1.0);
    if filled_w > 0.5 {
        let filled = Rect::from_min_size(inner.min, Vec2::new(filled_w, inner.height()));
        let ink = if color == theme::SIGNAL_ORANGE {
            hw::ACCENT
        } else {
            hw::KEY_GRAPHITE_FILL
        };
        painter.rect_filled(filled, CornerRadius::same(2), ink);
    }
}

/// Convert an egui key + modifiers into a Berlivo shortcut string.
pub(crate) fn binding_from_egui(key: Key, mods: Modifiers) -> Option<String> {
    let key_name = match key {
        egui::Key::Space => "space".to_owned(),
        egui::Key::Escape => "escape".to_owned(),
        egui::Key::Tab => "tab".to_owned(),
        egui::Key::Backspace => "backspace".to_owned(),
        egui::Key::Enter => "enter".to_owned(),
        egui::Key::Insert => "insert".to_owned(),
        egui::Key::Delete => "delete".to_owned(),
        egui::Key::Home => "home".to_owned(),
        egui::Key::End => "end".to_owned(),
        egui::Key::PageUp => "pageup".to_owned(),
        egui::Key::PageDown => "pagedown".to_owned(),
        egui::Key::ArrowUp => "up".to_owned(),
        egui::Key::ArrowDown => "down".to_owned(),
        egui::Key::ArrowLeft => "left".to_owned(),
        egui::Key::ArrowRight => "right".to_owned(),
        egui::Key::Comma => ",".to_owned(),
        egui::Key::Period => ".".to_owned(),
        egui::Key::Slash => "/".to_owned(),
        egui::Key::Backslash => "\\".to_owned(),
        egui::Key::Minus => "-".to_owned(),
        egui::Key::Plus | egui::Key::Equals => "=".to_owned(),
        egui::Key::Backtick => "`".to_owned(),
        egui::Key::Semicolon => ";".to_owned(),
        egui::Key::OpenBracket => "[".to_owned(),
        egui::Key::CloseBracket => "]".to_owned(),
        other => {
            let raw = format!("{other:?}");
            if let Some(rest) = raw.strip_prefix('F') {
                if rest.chars().all(|c| c.is_ascii_digit()) {
                    format!("f{rest}")
                } else if raw.len() == 1 && raw.chars().all(|c| c.is_ascii_alphanumeric()) {
                    raw.to_ascii_lowercase()
                } else {
                    return None;
                }
            } else if raw.len() == 1 && raw.chars().all(|c| c.is_ascii_alphanumeric()) {
                raw.to_ascii_lowercase()
            } else {
                return None;
            }
        }
    };
    // Ignore bare modifier presses (key events for modifiers themselves aren't emitted by egui).
    let mut parts: Vec<&str> = Vec::new();
    if mods.ctrl {
        parts.push("ctrl");
    }
    if mods.alt {
        parts.push("alt");
    }
    if mods.shift {
        parts.push("shift");
    }
    if mods.command && !mods.ctrl {
        parts.push("win");
    }
    if parts.is_empty() && matches!(key_name.as_str(), "escape") {
        return Some("escape".to_owned());
    }
    parts.push(&key_name);
    Some(parts.join("+"))
}
