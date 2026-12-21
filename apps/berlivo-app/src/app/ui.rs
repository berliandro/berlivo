//! Custom egui interface for Berlivo: vintage field-recorder identity. Dark
//! oak cabinet, brass trim, smoked faceplates, aged paper labels and custom
//! transport-style controls shared with the floating tape-deck HUD.

use std::time::Duration;

use berlivo_core::autostart;
use berlivo_core::history::{format_local, load_pruned, HistoryQuery};
use berlivo_core::labs::{LabSupport, LABS};
use berlivo_core::llm::{DEFAULT_GEMINI_LLM, DEFAULT_GROQ_LLM};
use berlivo_core::meetings::{format_clock, to_markdown, Meeting, MeetingStatus};
use berlivo_core::postprocess::BUILTIN_TRANSFORMATIONS;
use berlivo_core::provider::{
    catalog_model, speech_catalog, ProviderId, QuotaSource, SpeechModelInfo,
};
use berlivo_core::secrets::Secrets;
use berlivo_core::settings::{
    DictationStyle, IndicatorPosition, Retention, ShortcutMode, SummariesMode, ThemeChoice,
    UpdateChannel, VocabularyBoost,
};
use berlivo_core::{labs, VERSION};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextStyle, Ui, Vec2,
};

use super::radio;
use super::wood;
use super::{BerlivoApp, CaptureTarget, EngineState, LastResult, Pane};

// ---------------------------------------------------------------------------
// Palette and style

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub input: Color32,
    pub border: Color32,
    pub border_soft: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub success_bg: Color32,
    pub danger: Color32,
    pub danger_bg: Color32,
    pub info: Color32,
    pub info_bg: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub track: Color32,
    pub amber: Color32,
    pub dark: bool,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: radio::OAK_950,
            sidebar: radio::OAK_900,
            panel: Color32::from_rgb(0x1B, 0x15, 0x10),
            card: Color32::from_rgb(0x22, 0x1A, 0x12),
            card_hover: radio::OAK_700,
            input: Color32::from_rgb(0x12, 0x0E, 0x0A),
            border: Color32::from_rgb(0x3B, 0x2C, 0x1D),
            border_soft: Color32::from_rgb(0x2C, 0x22, 0x17),
            text: radio::IVORY_100,
            muted: radio::IVORY_400,
            faint: radio::IVORY_600,
            accent: radio::BRASS_500,
            accent_soft: Color32::from_rgb(0x36, 0x28, 0x16),
            on_accent: Color32::from_rgb(0x17, 0x12, 0x0C),
            success: Color32::from_rgb(0x7C, 0x9C, 0x8B),
            success_bg: Color32::from_rgb(0x1E, 0x2A, 0x24),
            danger: radio::DANGER_300,
            danger_bg: Color32::from_rgb(0x3A, 0x17, 0x14),
            info: radio::AMBER_500,
            info_bg: radio::AMBER_900,
            warn: radio::AMBER_500,
            warn_bg: radio::AMBER_900,
            track: Color32::from_rgb(0x12, 0x0E, 0x0A),
            amber: radio::AMBER_500,
            dark: true,
        }
    } else {
        // Carved dark-walnut & brushed-brass wood kit: deep walnut planks,
        // parchment lettering and brass accents.
        Palette {
            bg: wood::WALNUT_DARK,
            sidebar: wood::SIDEBAR_DARK,
            panel: wood::WALNUT_MID,
            card: wood::WALNUT_MID,
            card_hover: wood::WALNUT_WARM,
            input: wood::WELL_BG,
            border: wood::WALNUT_HI,
            border_soft: wood::WELL_RIM_HI,
            text: wood::INK_PRIMARY,
            muted: wood::INK_MUTED,
            faint: wood::INK_DISABLED,
            accent: wood::BRASS_MID,
            accent_soft: wood::BRASS_LO,
            on_accent: wood::INK_ON_BRASS,
            success: wood::LED_GREEN,
            success_bg: wood::WELL_BG,
            danger: wood::LED_RED,
            danger_bg: wood::WELL_BG,
            info: wood::BRASS_HI,
            info_bg: wood::WELL_BG,
            warn: wood::LED_AMBER,
            warn_bg: wood::WELL_BG,
            track: wood::WELL_BG,
            amber: wood::LED_AMBER,
            dark: false,
        }
    }
}
fn load_font(fonts: &mut FontDefinitions, name: &str, path: &str) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => {
            fonts
                .font_data
                .insert(name.to_owned(), FontData::from_owned(bytes).into());
            true
        }
        Err(_) => false,
    }
}

pub fn apply_style(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut fonts = FontDefinitions::default();
    // Installed Windows faces, probed at startup; zero TTFs are bundled.
    // Rockwell Bold is the reference's chunky slab-serif for burnt-in lettering.
    let body_ok = load_font(&mut fonts, "lv-body", r"C:\Windows\Fonts\bahnschrift.ttf")
        || load_font(&mut fonts, "lv-body", r"C:\Windows\Fonts\georgia.ttf");
    let slab_ok = load_font(&mut fonts, "lv-slab", r"C:\Windows\Fonts\ROCKB.TTF")
        || load_font(&mut fonts, "lv-slab", r"C:\Windows\Fonts\BOOKOSB.TTF")
        || load_font(&mut fonts, "lv-slab", r"C:\Windows\Fonts\georgiab.ttf");
    let serif_ok = load_font(&mut fonts, "lv-serif", r"C:\Windows\Fonts\georgia.ttf")
        || load_font(&mut fonts, "lv-serif", r"C:\Windows\Fonts\cambria.ttc");
    let mono_ok = load_font(&mut fonts, "lv-mono", r"C:\Windows\Fonts\consola.ttf");
    let fallback = "Ubuntu-Light".to_owned();
    let mono_fallback = "Hack".to_owned();
    let mut register = |family: FontFamily, loaded: bool, name: &str, fallback_name: &str| {
        let list = fonts.families.entry(family).or_default();
        let mut insert_at = 0;
        if loaded {
            list.insert(0, name.to_owned());
            insert_at = 1;
        }
        if !list.iter().any(|f| f == fallback_name) {
            list.insert(insert_at, fallback_name.to_owned());
        }
    };
    if body_ok {
        register(FontFamily::Proportional, true, "lv-body", &fallback);
    }
    register(
        FontFamily::Name("semibold".into()),
        slab_ok,
        "lv-slab",
        &fallback,
    );
    register(
        FontFamily::Name("label".into()),
        slab_ok,
        "lv-slab",
        &fallback,
    );
    register(
        FontFamily::Name("display".into()),
        slab_ok,
        "lv-slab",
        &fallback,
    );
    register(
        FontFamily::Name("slab".into()),
        slab_ok,
        "lv-slab",
        &fallback,
    );
    register(
        FontFamily::Name("serif".into()),
        serif_ok,
        "lv-serif",
        &fallback,
    );
    if mono_ok {
        register(FontFamily::Monospace, true, "lv-mono", &mono_fallback);
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(26.0, FontFamily::Name("slab".into())),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.0, FontFamily::Name("slab".into())),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size = Vec2::new(36.0, 30.0);
    style.animation_time = 0.08;

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.input;
    visuals.faint_bg_color = p.card_hover;
    visuals.code_bg_color = p.input;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.menu_corner_radius = CornerRadius::same(4);
    visuals.selection.bg_fill = wood::BRASS_LO;
    visuals.selection.stroke = Stroke::new(1.0_f32, wood::BRASS_HI);
    visuals.hyperlink_color = if dark {
        radio::AMBER_500
    } else {
        wood::BRASS_HI
    };
    let radius = 4;
    let inactive_bg = p.card;
    let hover_bg = p.card_hover;
    let active_bg = p.accent_soft;
    let stroke_color = p.border;
    let hover_stroke = p.accent;

    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.weak_bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(radius);

    visuals.widgets.inactive.bg_fill = inactive_bg;
    visuals.widgets.inactive.weak_bg_fill = inactive_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, stroke_color);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(radius);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = hover_bg;
    visuals.widgets.hovered.weak_bg_fill = hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, hover_stroke);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(radius);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = active_bg;
    visuals.widgets.active.weak_bg_fill = active_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, hover_stroke);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(radius);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = hover_bg;
    visuals.widgets.open.weak_bg_fill = hover_bg;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, stroke_color);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(radius);

    style.visuals = visuals;
    ctx.set_style(style);
}
// ---------------------------------------------------------------------------
// Small widget helpers

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn label_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("label".into()))
}

fn label(
    ui: &mut Ui,
    text: impl Into<String>,
    size: f32,
    color: Color32,
    strong: bool,
) -> egui::Response {
    let text = text.into();
    let font = if strong {
        semibold(size)
    } else {
        FontId::new(size, FontFamily::Proportional)
    };
    let rich = RichText::new(text).font(font).color(color);
    ui.add(egui::Label::new(rich).selectable(false).wrap())
}

/// Reading measure for prose (DESIGN.md: 60-75ch, ~560-660 px at 13.5 px).
/// Containers clamp to this instead of stretching text across the window.
const PROSE_MEASURE: f32 = 600.0;
/// Transcript measure (65-72ch).
const TRANSCRIPT_MEASURE: f32 = 620.0;

/// Clamp the current column to a readable measure without ever widening it
/// past the space it already has (egui's `set_max_width` can expand a child).
fn clamp_width(ui: &mut Ui, max: f32) {
    ui.set_max_width(max.min(ui.available_width()));
}

/// A paragraph at the reading measure, never the full card width.
fn prose(ui: &mut Ui, text: impl Into<String>, size: f32, color: Color32) {
    ui.scope(|ui| {
        ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
        label(ui, text, size, color, false);
    });
}

/// Longest prefix of `text` that fits `max_width`, cut at a word boundary and
/// closed with `…`. Returns `text` unchanged when it already fits. Shared by
/// every row that paints text into a fixed-width rail.
fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let painter = ui.painter();
    if max_width <= 1.0
        || painter
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_width
    {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_width
        {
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
fn middle_ellipsize(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let painter = ui.painter();
    if max_width <= 1.0
        || painter
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_width
    {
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
        if painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_width
        {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let tail: String = chars[chars.len().saturating_sub(lo)..].iter().collect();
    format!("{head}…{tail}")
}

/// Labeled search / text field on the real input well: the visible label sits
/// above the field and long values stay clipped inside the carved rim.
fn well_text_input(
    ui: &mut Ui,
    p: &Palette,
    id: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    if p.dark {
        return text_input(ui, p, value, hint, width);
    }
    let id = ui.id().with(id);
    // Tall enough for the 7px well padding plus a full text row.
    let height = 34.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let focused = ui.memory(|m| m.has_focus(id));
    let hovered = ui.rect_contains_pointer(rect);
    let content = wood::draw_input_well(ui.painter(), rect, 4, hovered, focused);
    let inner = egui::TextEdit::singleline(value)
        .id(id)
        .hint_text(RichText::new(hint).color(wood::INK_HINT))
        .frame(false)
        .text_color(wood::INK_PRIMARY)
        .desired_width(content.width())
        .font(FontId::new(13.0, FontFamily::Proportional));
    ui.put(content, inner)
}

/// Flat/grouped section container: crisp bevel, no screws. This is the
/// default for every card in a view; only the one focal hardware deck wears
/// screws (see [`set_focal_deck`]).
fn set_section_panel(ui: &Ui, idx: egui::layers::ShapeIdx, rect: Rect) {
    let shapes = wood::carved_section_shapes(ui.painter(), rect, 4);
    ui.painter().set(idx, egui::Shape::Vec(shapes));
}

/// The one focal hardware deck per screen (Dictate recorder plate).
fn set_focal_deck(ui: &Ui, idx: egui::layers::ShapeIdx, rect: Rect) {
    let shapes = wood::carved_deck_shapes(ui.painter(), rect, 4);
    ui.painter().set(idx, egui::Shape::Vec(shapes));
}

fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(egui::Shape::Noop);
    let _ = p;
    let frame = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(4)
        .inner_margin(Margin::same(16));
    let result = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui)
    });
    set_section_panel(ui, bg, result.response.rect);
    result.inner
}

fn tinted_card<R>(
    ui: &mut Ui,
    p: &Palette,
    _fill: Color32,
    stroke: Color32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let bg = ui.painter().add(egui::Shape::Noop);
    let frame = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(4)
        .inner_margin(Margin::same(16));
    let result = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui)
    });
    let rect = result.response.rect;
    set_section_panel(ui, bg, rect);
    // Callout plates are marked by a full 1px tinted rim, never a bar down
    // one side.
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, stroke.gamma_multiply(0.9)),
        egui::StrokeKind::Inside,
    );
    let _ = p;
    result.inner
}

fn hairline(ui: &mut Ui, _p: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 3.0), Sense::hover());
    wood::draw_brass_divider(
        ui.painter(),
        rect.left() + 1.0,
        rect.right() - 1.0,
        rect.center().y,
    );
}

fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    let font = label_font(9.5);
    let label_text = text.to_uppercase();
    let galley = ui.painter().layout_no_wrap(label_text.clone(), font, fg);
    let size = Vec2::new(galley.size().x + 18.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    let radius = if fg == Color32::from_rgb(0x40, 0x2A, 0x12) || !matches!(bg, Color32::TRANSPARENT)
    {
        CornerRadius::same(6)
    } else {
        CornerRadius::same(2)
    };
    painter.rect_filled(rect, radius, bg);
    if bg.r() > 60 && bg.g() > 40 {
        let gloss = Rect::from_min_size(
            Pos2::new(rect.left() + 5.0, rect.top() + 1.5),
            Vec2::new((rect.width() - 10.0).max(2.0), 1.4),
        );
        painter.rect_filled(
            gloss,
            CornerRadius::same(1),
            Color32::from_rgba_premultiplied(30, 24, 16, 0),
        );
    }
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, fg.gamma_multiply(0.42)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(rect.left() + 9.0, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    resp
}

/// The single global engine indicator for the header: an honest lamp plus
/// its state word, in a recessed brass-rimmed plate. Unlike [`pill`], the lamp
/// is part of the widget for every state, never injected because of the text.
fn status_pill(ui: &mut Ui, p: &Palette, text: &str, color: Color32) -> egui::Response {
    let font = label_font(9.5);
    let text = text.to_uppercase();
    let galley = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), p.text);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 34.0, 24.0), Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(rect, CornerRadius::same(6), wood::WELL_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, wood::BRASS_LO.gamma_multiply(0.85)),
        egui::StrokeKind::Inside,
    );
    let dot = Pos2::new(rect.left() + 12.0, rect.center().y);
    if p.dark {
        painter.circle_filled(dot, 2.6, color);
    } else {
        wood::draw_led_indicator(&painter, dot, 3.0, color, true);
    }
    painter.text(
        Pos2::new(rect.left() + 23.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        p.text,
    );
    resp
}

/// Wooden transport-style button used for every action key. In the light
/// "Got Wood?" theme this is the reference's raised pale-wood key; the dark
/// oak theme keeps its bakelite keys.
fn transport_button(
    ui: &mut Ui,
    p: &Palette,
    text: &str,
    enabled: bool,
    tone: ButtonTone,
) -> egui::Response {
    let font = label_font(if p.dark { 11.5 } else { 12.0 });
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), p.text);
    let primary_wood = !p.dark && tone == ButtonTone::Primary;
    let width =
        (galley.size().x + if p.dark { 30.0 } else { 38.0 }).max(if p.dark { 64.0 } else { 88.0 })
            + if primary_wood { 4.0 } else { 0.0 };
    let height = if p.dark { 34.0 } else { 36.0 } + if primary_wood { 2.0 } else { 0.0 };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let pressed = resp.is_pointer_button_down_on() && enabled;
    let hovered = resp.hovered() && enabled;
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(4.0));
    if !p.dark {
        let state = wood::button_state(&resp, enabled);
        match tone {
            ButtonTone::Primary => wood::draw_brass_button(&painter, rect, state),
            ButtonTone::Secondary => wood::draw_secondary_button(&painter, rect, state),
            ButtonTone::Danger => wood::draw_danger_button(&painter, rect, state),
            ButtonTone::Ghost => {}
        }
        let ink = if !enabled {
            wood::INK_DISABLED
        } else {
            match tone {
                ButtonTone::Primary => p.on_accent,
                ButtonTone::Danger => wood::DANGER_INK,
                ButtonTone::Ghost => {
                    if hovered {
                        wood::INK_PRIMARY
                    } else {
                        wood::INK_MUTED
                    }
                }
                ButtonTone::Secondary => wood::INK_PRIMARY,
            }
        };
        let ty = if pressed { 1.0 } else { 0.0 };
        if matches!(tone, ButtonTone::Ghost | ButtonTone::Primary) {
            painter.text(
                rect.center() + Vec2::new(0.0, ty),
                Align2::CENTER_CENTER,
                text,
                font,
                ink,
            );
        } else {
            wood::text_engraved(
                &painter,
                rect.center() + Vec2::new(0.0, ty),
                Align2::CENTER_CENTER,
                text,
                font,
                ink,
            );
        }
        return resp;
    }
    let (face, rim, ink) = match tone {
        ButtonTone::Primary => (
            Color32::from_rgb(0x2A, 0x21, 0x17),
            radio::BRASS_500,
            radio::IVORY_100,
        ),
        ButtonTone::Secondary => (
            Color32::from_rgb(0x1E, 0x17, 0x10),
            radio::BRASS_700,
            p.text,
        ),
        ButtonTone::Danger => (
            radio::OXBLOOD_700,
            radio::OXBLOOD_300,
            Color32::from_rgb(0xF3, 0xD9, 0xC8),
        ),
        ButtonTone::Ghost => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.muted),
    };
    let dim = if enabled { 1.0 } else { 0.45 };
    let shift = if pressed { 1.0 } else { 0.0 };
    let shadow = if pressed { 1.0 } else { 2.0 };
    if tone != ButtonTone::Ghost {
        painter.rect_filled(
            rect,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(0, 0, 0, (150.0 * dim) as u8),
        );
        let face_rect = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + shift),
            Pos2::new(rect.right(), rect.bottom() - shadow),
        );
        painter.rect_filled(
            face_rect,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(face.r(), face.g(), face.b(), (255.0 * dim) as u8),
        );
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
                Stroke::new(1.0_f32, radio::BRASS_300),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_stroke(
                face_rect,
                CornerRadius::same(2),
                Stroke::new(1.0_f32, rim.gamma_multiply(0.7 * dim)),
                egui::StrokeKind::Inside,
            );
        }
        let ink = Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), (255.0 * dim) as u8);
        painter.text(face_rect.center(), Align2::CENTER_CENTER, text, font, ink);
    } else {
        let color = Color32::from_rgba_unmultiplied(
            p.muted.r(),
            p.muted.g(),
            p.muted.b(),
            (255.0 * dim) as u8,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font,
            if hovered { p.text } else { color },
        );
    }
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonTone {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

fn primary_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    transport_button(ui, p, text, true, ButtonTone::Primary)
}

fn primary_enabled(ui: &mut Ui, p: &Palette, text: &str, enabled: bool) -> egui::Response {
    transport_button(ui, p, text, enabled, ButtonTone::Primary)
}

fn secondary_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    transport_button(ui, p, text, true, ButtonTone::Secondary)
}

fn danger_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    transport_button(ui, p, text, true, ButtonTone::Danger)
}

fn ghost_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    transport_button(ui, p, text, true, ButtonTone::Ghost).on_hover_text(text)
}

/// Compact wooden action key for card headers (Paste last here, Clear, Copy, ...).
fn card_action_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    if p.dark {
        return ghost_button(ui, p, text);
    }
    let font = label_font(10.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), wood::INK_PRIMARY);
    let size = Vec2::new((galley.size().x + 22.0).max(46.0), 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let pressed = resp.is_pointer_button_down_on();
    let state = wood::BtnState::from_flags(resp.hovered(), pressed, true);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(4.0));
    wood::draw_wood_button(&painter, rect, state);
    let ty = if pressed { 1.0 } else { 0.0 };
    painter.text(
        rect.center() + Vec2::new(0.0, ty),
        Align2::CENTER_CENTER,
        text,
        font,
        wood::INK_PRIMARY,
    );
    resp.on_hover_text(text)
}

/// Frame whose background is a carved-in walnut well (behind its content).
fn recessed_frame<R>(ui: &mut Ui, radius: u8, margin: Margin, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(egui::Shape::Noop);
    let result = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(radius)
        .inner_margin(margin)
        .show(ui, add);
    let shapes = wood::recessed_well_shapes(result.response.rect, radius);
    ui.painter().set(bg, egui::Shape::Vec(shapes));
    result.inner
}

/// [`recessed_frame`] for editable fields: same well, plus a quiet rim on
/// hover and a 1px brass ring while the field owns keyboard focus, so the
/// caret is never the only focus cue.
fn input_frame(
    ui: &mut Ui,
    p: &Palette,
    radius: u8,
    margin: Margin,
    add: impl FnOnce(&mut Ui) -> egui::Response,
) -> egui::Response {
    let bg = ui.painter().add(egui::Shape::Noop);
    let result = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(radius)
        .inner_margin(margin)
        .show(ui, add);
    let rect = result.response.rect;
    let focused = result.inner.has_focus();
    let hovered = ui.rect_contains_pointer(rect);
    let painter = ui.painter();
    painter.set(
        bg,
        egui::Shape::Vec(wood::recessed_well_shapes(rect, radius)),
    );
    if focused {
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(radius),
            Stroke::new(1.0_f32, p.info.gamma_multiply(0.85)),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(radius),
            Stroke::new(1.0_f32, p.border_soft.gamma_multiply(0.9)),
            egui::StrokeKind::Inside,
        );
    }
    result.inner
}

fn text_input(
    ui: &mut Ui,
    p: &Palette,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let inner = egui::TextEdit::singleline(value)
        .hint_text(RichText::new(hint).color(p.faint))
        .frame(false)
        .text_color(p.text)
        .desired_width(width)
        .font(FontId::new(13.0, FontFamily::Proportional));
    input_frame(ui, p, 4, Margin::symmetric(10, 7), |ui| ui.add(inner))
}

fn password_input(
    ui: &mut Ui,
    p: &Palette,
    value: &mut String,
    hint: &str,
    width: f32,
    show: bool,
) -> egui::Response {
    let inner = egui::TextEdit::singleline(value)
        .hint_text(RichText::new(hint).color(p.faint))
        .frame(false)
        .text_color(p.text)
        .password(!show)
        .desired_width(width)
        .font(FontId::new(12.5, FontFamily::Monospace));
    input_frame(ui, p, 4, Margin::symmetric(10, 7), |ui| ui.add(inner))
}

fn multiline_input(
    ui: &mut Ui,
    p: &Palette,
    value: &mut String,
    hint: &str,
    rows: usize,
    width: f32,
) -> egui::Response {
    let inner = egui::TextEdit::multiline(value)
        .hint_text(RichText::new(hint).color(p.faint))
        .frame(false)
        .text_color(p.text)
        .desired_rows(rows)
        .desired_width(width)
        .font(FontId::new(13.0, FontFamily::Proportional));
    input_frame(ui, p, 4, Margin::same(10), |ui| ui.add(inner))
}

fn toggle(ui: &mut Ui, p: &Palette, value: &mut bool) -> egui::Response {
    if p.dark {
        radio::brass_toggle(ui, value)
    } else {
        wood::toggle_switch(ui, value)
    }
}

fn keycap(ui: &mut Ui, p: &Palette, text: &str) {
    if p.dark {
        Frame::new()
            .fill(p.input)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(2)
            .inner_margin(Margin::symmetric(7, 3))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(FontId::new(11.0, FontFamily::Monospace))
                            .color(p.muted),
                    )
                    .selectable(false),
                );
            });
        return;
    }
    // Beveled dark-walnut cap with a #CCB69B legend, clipped to its own body.
    wood::draw_keycap(ui, text);
}

fn section_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            RichText::new(text.to_uppercase())
                .font(label_font(10.5))
                .color(if p.dark { p.faint } else { p.muted }),
        )
        .selectable(false),
    );
    ui.add_space(2.0);
}

fn setting_row(ui: &mut Ui, p: &Palette, title: &str, desc: &str, add: impl FnOnce(&mut Ui)) {
    let full_width = ui.available_width();
    let text_width = (full_width - 320.0).max(180.0);
    ui.horizontal(|ui| {
        ui.set_min_height(42.0);
        ui.allocate_ui_with_layout(
            Vec2::new(text_width, 40.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(text_width);
                ui.set_max_width(text_width);
                ui.add_space(2.0);
                label(ui, title, 13.0, p.text, !p.dark);
                if !desc.is_empty() {
                    ui.add_space(-4.0);
                    label(ui, desc, 11.5, p.muted, false);
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add(ui);
        });
    });
    ui.add_space(2.0);
    // Every settings-style row is separated from the next by a 1px brass
    // hairline; callers never have to remember to add one.
    wood::hairline_row(ui);
}

fn chip(ui: &mut Ui, p: &Palette, text: &str, selected: bool) -> egui::Response {
    if p.dark {
        let (fill, stroke, color) = if selected {
            (p.accent_soft, p.accent, p.text)
        } else {
            (p.input, p.border, p.muted)
        };
        return ui.add(
            egui::Button::new(RichText::new(text).font(label_font(10.5)).color(color))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, stroke))
                .corner_radius(2),
        );
    }
    let font = label_font(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), p.text);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 28.0, 30.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(4.0));
    if selected {
        // Selected filters are not CTAs: recessed brass rim + amber tint.
        wood::draw_recessed_well(&painter, rect, 4);
        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, 18),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, wood::BRASS_MID.gamma_multiply(0.75)),
            egui::StrokeKind::Inside,
        );
    } else {
        wood::draw_secondary_button(&painter, rect, wood::button_state(&resp, true));
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        if selected || resp.hovered() {
            wood::INK_PRIMARY
        } else {
            wood::INK_MUTED
        },
    );
    resp
}

fn combo_box<T: PartialEq + Clone>(
    ui: &mut Ui,
    p: &Palette,
    id: &str,
    selected_text: &str,
    options: &[(T, String)],
    current: &T,
    width: f32,
) -> Option<T> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(
            RichText::new(selected_text.to_owned())
                .font(if p.dark {
                    FontId::new(12.5, FontFamily::Proportional)
                } else {
                    FontId::new(11.5, FontFamily::Name("slab".into()))
                })
                .color(p.text),
        )
        .width(width)
        .show_ui(ui, |ui| {
            for (value, label_text) in options {
                if ui.selectable_label(value == current, label_text).clicked() {
                    chosen = Some(value.clone());
                }
            }
        });
    chosen
}

fn draw_logo(ui: &mut Ui, p: &Palette, size: f32, square: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let radius = if square { (size * 0.2) as u8 } else { 0 };
    if square {
        if p.dark {
            painter.rect_filled(rect, CornerRadius::same(radius), radio::OXBLOOD_700);
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius),
                Stroke::new(1.0_f32, radio::BRASS_500),
                egui::StrokeKind::Inside,
            );
        } else {
            wood::draw_face(
                painter,
                rect,
                radius.max(8),
                false,
                false,
                true,
                wood::Tone::Raised,
            );
        }
    }
    let color = if p.dark { radio::AMBER_500 } else { wood::INK };
    let bars = [(0.30, 0.26), (0.50, 0.40), (0.70, 0.30)];
    let bar_w = size * 0.095;
    for (bx, bh) in bars {
        let center_x = rect.left() + size * bx;
        let top = rect.center().y - size * bh;
        let bottom = rect.center().y + size * bh;
        let bar_rect = Rect::from_min_max(
            Pos2::new(center_x - bar_w / 2.0, top),
            Pos2::new(center_x + bar_w / 2.0, bottom),
        );
        if p.dark {
            painter.rect_filled(bar_rect, CornerRadius::same(1), color);
            painter.rect_filled(
                Rect::from_min_size(bar_rect.min, Vec2::new(bar_w * 0.35, bar_rect.height())),
                CornerRadius::same(1),
                radio::AMBER_300,
            );
        } else {
            // Burnt-in bars with a light catch below.
            painter.rect_filled(
                bar_rect.translate(Vec2::new(0.0, 1.0)),
                CornerRadius::same(2),
                Color32::from_rgba_premultiplied(40, 30, 18, 0),
            );
            painter.rect_filled(bar_rect, CornerRadius::same(2), color);
        }
    }
}
/// Convert an egui key + modifiers into a Berlivo shortcut string.
pub fn binding_from_egui(key: egui::Key, mods: egui::Modifiers) -> Option<String> {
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

// ---------------------------------------------------------------------------
// Top-level render

pub fn render(app: &mut BerlivoApp, ctx: &egui::Context) {
    let p = palette(app.dark);
    egui::SidePanel::left("berlivo-sidebar")
        .exact_width(232.0)
        .resizable(false)
        .frame(Frame::new().fill(p.sidebar).inner_margin(Margin {
            left: 16,
            right: 16,
            top: 18,
            bottom: 14,
        }))
        .show(ctx, |ui| sidebar(app, ui, &p));

    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.bg).inner_margin(if app.dark {
            Margin {
                left: 0,
                right: 14,
                top: 14,
                bottom: 14,
            }
        } else {
            Margin::same(0)
        }))
        .show(ctx, |ui| {
            if app.dark {
                Frame::new()
                    .fill(p.panel)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(4)
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        top_bar(app, ui, &p, ctx);
                        hairline(ui, &p);
                        Frame::new()
                            .inner_margin(Margin {
                                left: 24,
                                right: 24,
                                top: 16,
                                bottom: 20,
                            })
                            .show(ui, |ui| {
                                let size = Vec2::new(
                                    ui.available_width(),
                                    (ui.available_height() - 2.0).max(100.0),
                                );
                                ui.allocate_ui_with_layout(
                                    size,
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        let pane = app.ui.pane;
                                        render_pane(app, pane, ui, &p, ctx);
                                    },
                                );
                            });
                    });
            } else {
                // The whole content area is the reference's warm wood plank
                // surface; controls and cards sit on top like glued wood parts.
                let bg = ui.clip_rect();
                let painter = ui.painter().with_clip_rect(bg);
                wood::draw_wood_backdrop(&painter, bg);
                top_bar(app, ui, &p, ctx);
                Frame::new()
                    .inner_margin(Margin {
                        left: 28,
                        right: 28,
                        top: 4,
                        bottom: 22,
                    })
                    .show(ui, |ui| {
                        let size = Vec2::new(
                            ui.available_width(),
                            (ui.available_height() - 2.0).max(100.0),
                        );
                        ui.allocate_ui_with_layout(size, Layout::top_down(Align::LEFT), |ui| {
                            let pane = app.ui.pane;
                            render_pane(app, pane, ui, &p, ctx);
                        });
                    });
            }
        });

    if let Some((message, _)) = &app.ui.toast {
        let message = message.clone();
        egui::Area::new(egui::Id::new("berlivo-toast"))
            .anchor(Align2::RIGHT_BOTTOM, [-26.0, -24.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let toast_bg = ui.painter().add(egui::Shape::Noop);
                let frame = Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(4)
                    .inner_margin(Margin::symmetric(16, 11));
                let toast_resp = frame.show(ui, |ui| {
                    ui.set_max_width(440.0);
                    ui.horizontal(|ui| {
                        let (tick, _) =
                            ui.allocate_exact_size(Vec2::new(3.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(tick, 1, p.amber);
                        label(ui, message, 12.5, p.text, false);
                    });
                });
                set_section_panel(ui, toast_bg, toast_resp.response.rect);
            });
    }
    if app.ui.onboarding_step.is_some() {
        onboarding_overlay(app, ctx, &p);
    }
    command_palette(app, ctx, &p);
}

/// Ctrl+K settings/pane search palette.
fn command_palette(app: &mut BerlivoApp, ctx: &egui::Context, p: &Palette) {
    let ctrl_k = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K));
    if ctrl_k {
        app.ui.palette_open = !app.ui.palette_open;
    }
    if !app.ui.palette_open {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.ui.palette_open = false;
        return;
    }
    let targets: Vec<(&str, Pane, &str)> = vec![
        (
            "Dictate",
            Pane::Dictate,
            "deck vu rec sensitivity shortcut scratchpad live text",
        ),
        (
            "History",
            Pane::History,
            "transcripts stats recordings re-transcribe playback fix output",
        ),
        (
            "Vocabulary",
            Pane::Vocabulary,
            "terms sounds like spellings boost csv",
        ),
        (
            "Modes",
            Pane::Modes,
            "global apps websites replacements transformations speech model prompt",
        ),
        (
            "Meetings",
            Pane::Meetings,
            "calls loopback diarization notes chapters tags summaries import audio",
        ),
        (
            "Capture",
            Pane::Capture,
            "screenshots countdown copy only history capture shortcut",
        ),
        (
            "Models & APIs",
            Pane::Models,
            "groq gemini keys quota fallback routing smart code switching filter sort",
        ),
        (
            "Labs",
            Pane::Labs,
            "experimental labs hud lab custom transforms sounds hide naive status",
        ),
        (
            "Settings",
            Pane::Settings,
            "shortcuts audio microphone output chinese script history theme startup updates API",
        ),
        (
            "About",
            Pane::About,
            "version update whats new changelog activity credits data paths logs",
        ),
    ];
    let mut jump: Option<Pane> = None;
    let opened_now = ctrl_k;
    egui::Area::new(egui::Id::new("berlivo-palette"))
        .anchor(Align2::CENTER_TOP, [0.0, 74.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let pal_bg = ui.painter().add(egui::Shape::Noop);
            let frame = Frame::new()
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(4)
                .inner_margin(Margin::same(14));
            let pal_resp = frame.show(ui, |ui| {
                ui.set_width(470.0);
                ui.horizontal(|ui| {
                    label(ui, "SEARCH", 9.0, p.faint, true);
                    let resp = text_input(
                        ui,
                        p,
                        &mut app.ui.settings_search,
                        "Jump to a pane or setting... (Esc closes)",
                        400.0,
                    );
                    if opened_now {
                        resp.request_focus();
                    }
                });
                ui.add_space(6.0);
                let q = app.ui.settings_search.trim().to_lowercase();
                let mut any = false;
                for (name, pane, keywords) in &targets {
                    if !q.is_empty()
                        && !name.to_lowercase().contains(&q)
                        && !keywords
                            .split_whitespace()
                            .any(|k| k.contains(&q) || q.contains(k))
                    {
                        continue;
                    }
                    any = true;
                    let (rect, resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(5), p.card_hover);
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter().text(
                        Pos2::new(rect.left() + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        *name,
                        semibold(12.5),
                        p.text,
                    );
                    ui.painter().text(
                        Pos2::new(rect.right() - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        format!("{:?}", pane).to_lowercase(),
                        FontId::new(10.0, FontFamily::Monospace),
                        p.faint,
                    );
                    if resp.clicked() {
                        jump = Some(*pane);
                    }
                }
                if !any {
                    label(
                        ui,
                        "No matching pane. Try: audio, meetings, capture, history, labs.",
                        12.0,
                        p.muted,
                        false,
                    );
                }
            });
            let pr = pal_resp.response.rect;
            set_section_panel(ui, pal_bg, pr);
        });
    if let Some(pane) = jump {
        app.ui.pane = pane;
        app.ui.palette_open = false;
        app.ui.settings_search.clear();
    }
}

fn top_bar(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
    let pane = app.ui.pane;
    let (title, subtitle) = pane_title(pane);
    Frame::new()
        .inner_margin(Margin {
            left: if p.dark { 20 } else { 30 },
            right: 24,
            top: if p.dark { 14 } else { 16 },
            bottom: if p.dark { 12 } else { 14 },
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    if p.dark {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (strip, _) =
                                ui.allocate_exact_size(Vec2::new(4.0, 26.0), Sense::hover());
                            ui.painter().rect_filled(strip, 0.0, radio::OXBLOOD_500);
                            let text = title.to_uppercase();
                            let galley =
                                ui.painter()
                                    .layout_no_wrap(text, label_font(11.5), radio::INK_900);
                            let (paper_rect, _) = ui.allocate_exact_size(
                                Vec2::new(galley.size().x + 24.0, 26.0),
                                Sense::hover(),
                            );
                            let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
                            painter.rect_filled(
                                paper_rect,
                                CornerRadius::same(1),
                                radio::PAPER_200,
                            );
                            for i in 0..3 {
                                let y = paper_rect.top() + 5.0 + i as f32 * 7.0;
                                painter.line_segment(
                                    [
                                        Pos2::new(paper_rect.left() + 4.0, y),
                                        Pos2::new(paper_rect.right() - 4.0, y),
                                    ],
                                    Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(0xA9, 0x9B, 0x79, 40),
                                    ),
                                );
                            }
                            painter.rect_stroke(
                                paper_rect,
                                CornerRadius::same(1),
                                Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(0x7E, 0x6F, 0x50, 160),
                                ),
                                egui::StrokeKind::Inside,
                            );
                            painter.galley(
                                Pos2::new(
                                    paper_rect.left() + 12.0,
                                    paper_rect.center().y - galley.size().y / 2.0,
                                ),
                                galley,
                                radio::INK_900,
                            );
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(subtitle)
                                    .font(FontId::new(12.0, FontFamily::Name("serif".into())))
                                    .color(p.muted),
                            )
                            .selectable(false),
                        );
                    } else {
                        // Burnt-in slab title: current scale is 26-28, not 35.
                        let font = FontId::new(26.0, FontFamily::Name("slab".into()));
                        let galley =
                            ui.painter()
                                .layout_no_wrap(title.to_owned(), font.clone(), p.text);
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(galley.size().x + 6.0, galley.size().y + 10.0),
                            Sense::hover(),
                        );
                        wood::text_embossed(
                            &ui.painter().with_clip_rect(ui.clip_rect().expand(4.0)),
                            Pos2::new(rect.left() + 2.5, rect.center().y),
                            Align2::LEFT_CENTER,
                            title,
                            font,
                            wood::INK,
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(subtitle)
                                    .font(FontId::new(13.0, FontFamily::Proportional))
                                    .color(wood::INK_SOFT),
                            )
                            .selectable(false),
                        );
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (text, color) = match app.state {
                        EngineState::Idle => ("READY", p.success),
                        EngineState::Recording => ("RECORDING", p.danger),
                        EngineState::Transcribing => ("TRANSCRIBING", p.info),
                    };
                    status_pill(ui, p, text, color);
                    if app.meeting_recorder.is_some() {
                        pill(ui, "MEETING LIVE", wood::DANGER_INK, p.danger_bg);
                    } else if app.meeting_transcribing.is_some() {
                        pill(ui, "MEETING → TEXT", p.info, p.info_bg);
                    }
                    if app
                        .ui
                        .update
                        .info
                        .as_ref()
                        .is_some_and(|u| u.update_available)
                    {
                        let link = ui.add(
                            egui::Label::new(
                                RichText::new("Update available →")
                                    .font(label_font(10.5))
                                    .color(p.info),
                            )
                            .selectable(false)
                            .sense(Sense::click()),
                        );
                        if link
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            app.ui.pane = Pane::About;
                        }
                    }
                    let _ = ctx;
                });
            });
        });
}

fn pane_title(pane: Pane) -> (&'static str, &'static str) {
    match pane {
        Pane::Dictate => (
            "Dictate",
            "Speak once. Berlivo routes it to the best cloud model and inserts clean text.",
        ),
        Pane::History => (
            "History",
            "Every dictation, raw and final, with optional audio and local stats.",
        ),
        Pane::Vocabulary => (
            "Vocabulary",
            "Names and terms your speech models should get right.",
        ),
        Pane::Modes => (
            "Modes",
            "App- and website-specific corrections, rewrites and transformations.",
        ),
        Pane::Meetings => (
            "Meetings",
            "No-bot meeting recording with speaker-attributed transcripts and notes.",
        ),
        Pane::Capture => (
            "Capture",
            "Screenshots with a global shortcut, saved locally.",
        ),
        Pane::Models => (
            "Models & APIs",
            "Connect providers, pick speech models, watch quota and fallback.",
        ),
        Pane::Labs => (
            "Labs",
            "Experimental features from Hex, and how Berlivo covers each one.",
        ),
        Pane::Settings => ("Settings", "Shortcuts, audio, output, startup and updates."),
        Pane::About => (
            "About",
            "Updates, credits, and how Berlivo is put together.",
        ),
    }
}

fn sidebar(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    let sp = palette(true);
    let light = !p.dark;
    let rail = ui.clip_rect();
    let painter = ui.painter().with_clip_rect(rail);
    if p.dark {
        radio::paint_wood(&painter, &app.radio, rail, Color32::from_rgb(232, 222, 205));
        painter.image(
            app.radio.grunge.id(),
            rail,
            Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(rail.width() / 160.0, rail.height() / 160.0),
            ),
            Color32::from_white_alpha(36),
        );
        painter.line_segment(
            [
                Pos2::new(rail.right() - 1.0, rail.top()),
                Pos2::new(rail.right() - 1.0, rail.bottom()),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 190)),
        );
        painter.line_segment(
            [
                Pos2::new(rail.left() + 2.0, rail.top()),
                Pos2::new(rail.left() + 2.0, rail.bottom()),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0xD9, 0xBC, 0x7A, 24),
            ),
        );
    } else {
        // Dark walnut rail: the 256px shadowed tile with a carved inner edge.
        app.radio.paint_planks_dark(&painter, rail, Color32::WHITE);
        painter.line_segment(
            [
                Pos2::new(rail.right() - 1.0, rail.top()),
                Pos2::new(rail.right() - 1.0, rail.bottom()),
            ],
            Stroke::new(2.0_f32, Color32::from_rgb(0x2A, 0x1A, 0x10)),
        );
        painter.line_segment(
            [
                Pos2::new(rail.right() - 3.0, rail.top()),
                Pos2::new(rail.right() - 3.0, rail.bottom()),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0x6E, 0x4A, 0x32, 110),
            ),
        );
        painter.line_segment(
            [
                Pos2::new(rail.left() + 1.0, rail.top()),
                Pos2::new(rail.left() + 1.0, rail.bottom()),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0x6E, 0x4A, 0x32, 70),
            ),
        );
    }

    if p.dark {
        let (plate_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
        radio::draw_brass_plate(ui, plate_rect, "BERLIVO", 16.0, true);
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new("CLOUD VOICE HARNESS")
                    .font(label_font(8.0))
                    .color(Color32::from_rgb(0xC8, 0xA8, 0x6E)),
            )
            .selectable(false),
        );
        ui.add_space(12.0);
    } else {
        // Engraved burnt-in wordmark, like the reference heading.
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
        wood::text_embossed(
            &ui.painter().with_clip_rect(ui.clip_rect().expand(4.0)),
            Pos2::new(rect.left() + 2.0, rect.center().y - 2.0),
            Align2::LEFT_CENTER,
            "Berlivo",
            FontId::new(36.0, FontFamily::Name("slab".into())),
            wood::INK,
        );
        ui.add(
            egui::Label::new(
                RichText::new("CLOUD VOICE HARNESS")
                    .font(label_font(9.0))
                    .color(wood::INK_MUTED),
            )
            .selectable(false),
        );
        ui.add_space(12.0);
    }

    // Route plate: model context and the shortcut only. The one READY lamp
    // lives in the top-right header, so this card never repeats it.
    let state = app.state;
    let sp_use = if light { *p } else { sp };
    let (title, sub, color) = match state {
        EngineState::Idle => {
            let route = if app.settings.routing.smart_code_switch
                && app.effective_language().eq_ignore_ascii_case("auto")
                && app.effective_model().provider == ProviderId::Groq
            {
                "AUTO · GEMINI FIRST".to_owned()
            } else {
                format!(
                    "{} · {}",
                    app.effective_model().provider.display_name(),
                    app.effective_model().model
                )
            };
            (route, String::new(), sp_use.success)
        }
        EngineState::Recording => (
            if app.rec_meta.as_ref().is_some_and(|m| m.locked) {
                "RECORDING · FREE".to_owned()
            } else {
                "RECORDING".to_owned()
            },
            "Release or press again to finish".to_owned(),
            sp_use.danger,
        ),
        EngineState::Transcribing => (
            "TRANSCRIBING".to_owned(),
            app.busy_label.chars().take(40).collect(),
            sp_use.info,
        ),
    };
    let status_bg = ui.painter().add(egui::Shape::Noop);
    let status_frame = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(4)
        .inner_margin(Margin::symmetric(11, 9));
    let card_resp = status_frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                if state != EngineState::Idle {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                    if light {
                        wood::draw_led_indicator(ui.painter(), dot_rect.center(), 3.0, color, true);
                    } else {
                        ui.painter().circle_filled(dot_rect.center(), 3.6, color);
                    }
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .font(label_font(9.8))
                            .color(sp_use.text),
                    )
                    .selectable(false),
                );
            });
            if !sub.is_empty() {
                label(ui, sub, 10.5, sp_use.muted, false);
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                keycap(ui, &sp_use, &app.settings.general.dictation_hotkey);
                label(ui, "Dictate", 10.0, sp_use.muted, false);
            });
        })
        .response;
    set_section_panel(ui, status_bg, card_resp.rect);
    let card_resp = card_resp.interact(Sense::click());
    if card_resp.clicked() {
        app.ui.pane = Pane::Dictate;
    }
    ui.add_space(12.0);

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        rail_section_label(ui, &sp_use, "Workspace");
        for pane in [
            Pane::Dictate,
            Pane::History,
            Pane::Vocabulary,
            Pane::Modes,
            Pane::Meetings,
        ] {
            nav_item(app, ui, &sp_use, pane);
        }
        ui.add_space(8.0);
        rail_section_label(ui, &sp_use, "Configure");
        for pane in [
            Pane::Capture,
            Pane::Models,
            Pane::Labs,
            Pane::Settings,
            Pane::About,
        ] {
            nav_item(app, ui, &sp_use, pane);
        }
    });

    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            label(ui, format!("Berlivo v{VERSION}"), 10.0, sp_use.muted, false);
            label(ui, "· Hex 3.9 parity", 10.0, sp_use.muted, false);
        });
        hairline(ui, &sp_use);
        let entries = app.history.entries.len();
        let words_today: usize = app
            .history
            .entries
            .iter()
            .filter(|e| berlivo_core::provider::now_ms() - e.timestamp_ms < 86_400_000)
            .map(|e| e.words())
            .sum();
        label(
            ui,
            format!("Today {words_today} words  ·  {entries} saved"),
            10.0,
            sp_use.muted,
            false,
        );
        ui.add_space(2.0);
    });
}

fn rail_section_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(5.0);
    if p.dark {
        ui.add(
            egui::Label::new(
                RichText::new(text.to_uppercase())
                    .font(label_font(9.0))
                    .color(Color32::from_rgb(0xB0, 0x8C, 0x4A)),
            )
            .selectable(false),
        );
    } else {
        // Engraved small-caps with light catch below.
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 15.0), Sense::hover());
        wood::text_embossed(
            &ui.painter().with_clip_rect(ui.clip_rect().expand(4.0)),
            Pos2::new(rect.left() + 4.0, rect.center().y),
            Align2::LEFT_CENTER,
            &text.to_uppercase(),
            label_font(9.5),
            wood::INK_MUTED,
        );
    }
    ui.add_space(2.0);
}
fn draw_pane_icon(painter: &egui::Painter, center: Pos2, pane: Pane, color: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    match pane {
        Pane::Dictate => {
            // Microphone: capsule + arc + stem.
            painter.rect_stroke(
                Rect::from_center_size(center + Vec2::new(0.0, -2.0), Vec2::new(7.0, 11.0)),
                CornerRadius::same(4),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.circle_stroke(center + Vec2::new(0.0, -1.0), 5.5, stroke);
            painter.line_segment(
                [center + Vec2::new(0.0, 4.5), center + Vec2::new(0.0, 7.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-3.0, 7.5), center + Vec2::new(3.0, 7.5)],
                stroke,
            );
        }
        Pane::History => {
            painter.circle_stroke(center, 7.0, stroke);
            painter.line_segment([center, center + Vec2::new(0.0, -4.2)], stroke);
            painter.line_segment([center, center + Vec2::new(3.0, 1.6)], stroke);
        }
        Pane::Vocabulary => {
            painter.line_segment(
                [center + Vec2::new(-4.5, 4.5), center + Vec2::new(2.5, -2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(2.5, -2.5), center + Vec2::new(5.0, -5.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-4.5, 4.5), center + Vec2::new(-1.8, 3.8)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-1.8, 3.8), center + Vec2::new(5.0, -5.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-5.5, 7.0), center + Vec2::new(-1.0, 7.0)],
                stroke,
            );
        }
        Pane::Modes => {
            painter.line_segment(
                [
                    center + Vec2::new(-6.0, -2.5),
                    center + Vec2::new(6.0, -2.5),
                ],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(3.2, -5.2), center + Vec2::new(6.0, -2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(3.2, 0.2), center + Vec2::new(6.0, -2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-6.0, 3.0), center + Vec2::new(6.0, 3.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-3.2, 0.3), center + Vec2::new(-6.0, 3.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-3.2, 5.7), center + Vec2::new(-6.0, 3.0)],
                stroke,
            );
        }
        Pane::Meetings => {
            painter.circle_stroke(center + Vec2::new(-3.5, -3.0), 2.6, stroke);
            painter.circle_stroke(center + Vec2::new(3.5, -3.0), 2.6, stroke);
            painter.line_segment(
                [center + Vec2::new(-6.8, 4.5), center + Vec2::new(-6.8, 2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-0.2, 4.5), center + Vec2::new(-0.2, 2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-6.8, 2.5), center + Vec2::new(-0.2, 2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(0.2, 4.5), center + Vec2::new(0.2, 2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(6.8, 4.5), center + Vec2::new(6.8, 2.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(0.2, 2.5), center + Vec2::new(6.8, 2.5)],
                stroke,
            );
        }
        Pane::Capture => {
            painter.rect_stroke(
                Rect::from_center_size(center, Vec2::new(15.0, 11.0)),
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.circle_stroke(center, 3.0, stroke);
            painter.rect_filled(
                Rect::from_center_size(center + Vec2::new(-4.2, -5.5), Vec2::new(4.0, 2.4)),
                CornerRadius::same(1),
                color,
            );
        }
        Pane::Models => {
            // Lightning bolt.
            let pts = vec![
                center + Vec2::new(0.5, -7.0),
                center + Vec2::new(-4.2, 1.0),
                center + Vec2::new(-0.4, 1.0),
                center + Vec2::new(-1.0, 7.0),
                center + Vec2::new(4.4, -1.6),
                center + Vec2::new(0.5, -1.6),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Pane::Labs => {
            // Flask.
            painter.line_segment(
                [
                    center + Vec2::new(-2.2, -6.0),
                    center + Vec2::new(2.2, -6.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + Vec2::new(-1.5, -6.0),
                    center + Vec2::new(-1.5, -1.5),
                ],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(1.5, -6.0), center + Vec2::new(1.5, -1.5)],
                stroke,
            );
            painter.line_segment(
                [
                    center + Vec2::new(-1.5, -1.5),
                    center + Vec2::new(-5.0, 5.5),
                ],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(1.5, -1.5), center + Vec2::new(5.0, 5.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-5.0, 5.5), center + Vec2::new(5.0, 5.5)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(-3.3, 2.2), center + Vec2::new(3.3, 2.2)],
                stroke,
            );
        }
        Pane::Settings => {
            painter.circle_stroke(center, 3.2, stroke);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let dir = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment([center + dir * 5.0, center + dir * 7.0], stroke);
            }
        }
        Pane::About => {
            painter.circle_stroke(center, 7.0, stroke);
            painter.circle_filled(center + Vec2::new(0.0, -3.2), 1.1, color);
            painter.line_segment(
                [center + Vec2::new(0.0, -0.5), center + Vec2::new(0.0, 4.2)],
                stroke,
            );
        }
    }
}

fn pane_name(pane: Pane) -> &'static str {
    match pane {
        Pane::Dictate => "Dictate",
        Pane::History => "History",
        Pane::Vocabulary => "Vocabulary",
        Pane::Modes => "Modes",
        Pane::Meetings => "Meetings",
        Pane::Capture => "Capture",
        Pane::Models => "Models & APIs",
        Pane::Labs => "Labs",
        Pane::Settings => "Settings",
        Pane::About => "About",
    }
}

fn nav_item(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, pane: Pane) {
    let selected = app.ui.pane == pane;
    let width = ui.available_width();
    let height = if p.dark { 32.0 } else { 34.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(4.0));
    let (fg, icon_color, icon_x, text_x) = if p.dark {
        if selected {
            painter.rect_filled(
                rect,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(0x0F, 0x0C, 0x08, 150),
            );
            let bar = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + 5.0),
                Vec2::new(2.0, rect.height() - 10.0),
            );
            painter.rect_filled(bar, CornerRadius::same(1), radio::OXBLOOD_300);
        } else if hovered {
            painter.rect_filled(
                rect,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(0x0F, 0x0C, 0x08, 90),
            );
        }
        let fg = if selected {
            p.text
        } else if hovered {
            radio::IVORY_100
        } else {
            p.muted
        };
        let icon = if selected {
            radio::BRASS_300
        } else if hovered {
            radio::BRASS_500
        } else {
            p.muted
        };
        (fg, icon, rect.left() + 20.0, rect.left() + 40.0)
    } else if selected {
        // Subtle active row: 3px brass bar + low-alpha amber tint, not a slab.
        let content = wood::draw_subtle_nav_active(&painter, rect, 4);
        (
            wood::INK_PRIMARY,
            wood::BRASS_HI,
            content.left() + 8.0,
            content.left() + 28.0,
        )
    } else if hovered {
        wood::draw_secondary_button(&painter, rect, wood::button_state(&resp, true));
        (
            wood::INK_PRIMARY,
            wood::INK_PRIMARY,
            rect.left() + 20.0,
            rect.left() + 40.0,
        )
    } else {
        (
            wood::INK_MUTED,
            wood::INK_MUTED,
            rect.left() + 20.0,
            rect.left() + 40.0,
        )
    };
    draw_pane_icon(
        &painter,
        Pos2::new(icon_x, rect.center().y),
        pane,
        icon_color,
    );
    let font = if selected {
        semibold(if p.dark { 12.5 } else { 13.0 })
    } else {
        FontId::new(if p.dark { 12.5 } else { 13.0 }, FontFamily::Proportional)
    };
    painter.text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        pane_name(pane),
        font,
        fg,
    );
    match pane {
        Pane::History => {
            let count = app.history.entries.len();
            if count > 0 {
                painter.text(
                    Pos2::new(rect.right() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    FontId::new(10.0, FontFamily::Monospace),
                    if p.dark { p.faint } else { wood::INK_SOFT },
                );
            }
        }
        Pane::Meetings if app.meeting_recorder.is_some() => {
            let dot_center = Pos2::new(rect.right() - 14.0, rect.center().y);
            if p.dark {
                painter.circle_filled(dot_center, 4.0, radio::AMBER_500);
            } else {
                wood::draw_led_indicator(&painter, dot_center, 3.0, wood::LED_AMBER, true);
            }
        }
        _ => {}
    }
    if resp.clicked() {
        app.ui.pane = pane;
    }
}
fn render_pane(app: &mut BerlivoApp, pane: Pane, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
    match pane {
        Pane::Dictate => pane_dictate(app, ui, p, ctx),
        Pane::History => pane_history(app, ui, p),
        Pane::Vocabulary => pane_vocabulary(app, ui, p),
        Pane::Modes => pane_modes(app, ui, p),
        Pane::Meetings => pane_meetings(app, ui, p),
        Pane::Capture => pane_capture(app, ui, p),
        Pane::Models => pane_models(app, ui, p),
        Pane::Labs => pane_labs(app, ui, p),
        Pane::Settings => pane_settings(app, ui, p),
        Pane::About => pane_about(app, ui, p),
    }
}

// ---------------------------------------------------------------------------
// Dictate pane

fn pane_dictate(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
    let selection = app.effective_model();
    let language = app.effective_language();
    let policy = app.effective_policy();
    let has_any_key = {
        let secrets = app.secrets_store.load();
        secrets.key(ProviderId::Groq).is_some() || secrets.key(ProviderId::Gemini).is_some()
    };

    ScrollArea::vertical().id_salt("dictate-scroll").auto_shrink([false, false]).show(ui, |ui| {
        // First-run setup card when no key is configured.
        if !has_any_key {
            tinted_card(ui, p, p.warn_bg, p.warn.gamma_multiply(0.5), |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        label(ui, "Connect a speech provider to start dictating", 15.0, p.text, true);
                        label(ui, "Add a Groq or Gemini API key. Keys stay on this PC, encrypted for your Windows account.", 12.5, p.muted, false);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(ui, p, "Set up APIs →").clicked() {
                            app.ui.pane = Pane::Models;
                        }
                    });
                });
            });
            ui.add_space(12.0);
        }

        // Hero: smoked-glass deck + route column, framed like an instrument plate.
        let hero_bg = ui.painter().add(egui::Shape::Noop);
        let hero_resp = Frame::new()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(4)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let full_width = ui.available_width();
                // Below ~860px of content width the route column drops under
                // the deck, so the hardware cluster can never clip.
                let side_by_side = full_width >= 860.0;
                let route_width = if side_by_side {
                    (full_width * 0.28).clamp(240.0, 300.0)
                } else {
                    full_width
                };
                ui.horizontal_top(|ui| {
                    let left_width = if side_by_side {
                        full_width - route_width - 19.0
                    } else {
                        full_width
                    };
                    ui.allocate_ui_with_layout(Vec2::new(left_width, 236.0), Layout::top_down(Align::LEFT), |ui| {
                        ui.set_width(left_width);
                        ui.set_max_width(left_width);
                        let (headline, subline) = match app.state {
                            EngineState::Idle => (
                                "Speak once. We handle the rest.".to_owned(),
                                format!(
                                    "Hold {} to dictate, or press REC. Double-tap for hands-free.",
                                    app.settings.general.dictation_hotkey
                                ),
                            ),
                            EngineState::Recording => (
                                if app.rec_meta.as_ref().is_some_and(|m| m.locked) {
                                    "Listening - hands-free".to_owned()
                                } else {
                                    "Listening...".to_owned()
                                },
                                "Speak naturally. Press the shortcut again or Stop when you're done.".to_owned(),
                            ),
                            EngineState::Transcribing => (
                                "Turning speech into text...".to_owned(),
                                app.busy_label.clone(),
                            ),
                        };
                        // The header owns the one READY lamp; this line is
                        // route context (idle) or the live transport state.
                        ui.horizontal(|ui| {
                            match app.state {
                                EngineState::Idle => {
                                    label(ui, format!("{} / {}", selection.provider.display_name(), selection.model), 11.0, p.faint, false);
                                }
                                EngineState::Recording => {
                                    let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 3.0, p.danger);
                                    label(ui, "RECORDING", 10.5, wood::DANGER_INK, true);
                                }
                                EngineState::Transcribing => {
                                    let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 3.0, p.info);
                                    label(ui, "TRANSCRIBING", 10.5, p.info, true);
                                }
                            }
                        });
                        ui.add_space(2.0);
                        label(ui, headline, 21.0, p.text, true);
                        label(ui, subline, 11.5, p.muted, false);
                        ui.add_space(10.0);
                        // Transport deck: VU glass + sensitivity knob + REC key + counter.
                        ui.horizontal(|ui| {
                            let (vu_rect, _) = ui.allocate_exact_size(Vec2::new(180.0, 92.0), Sense::hover());
                            let active = app.state == EngineState::Recording;
                            let level = if active {
                                app.level
                            } else if app.state == EngineState::Transcribing {
                                0.03
                            } else {
                                0.06
                            };
                            let t = ui.input(|i| i.time) as f32;
                            if p.dark {
                                let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
                                radio::paint_faceplate(&painter, vu_rect, 3, Color32::from_rgb(0x12, 0x0E, 0x0A));
                                for (sx, sy) in [(8.0, 8.0), (172.0, 8.0), (8.0, 84.0), (172.0, 84.0)] {
                                    radio::draw_screw(&painter, vu_rect.left_top() + Vec2::new(sx, sy), 2.0);
                                }
                                let glass = vu_rect.shrink2(Vec2::new(13.0, 12.0));
                                radio::draw_vu(&painter, glass, level, active, t, false);
                            } else {
                                // Carved wooden VU housing with a cream meter face.
                                let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(4.0));
                                wood::draw_face(&painter, vu_rect, 8, false, false, true, wood::Tone::Inset);
                                wood::draw_vu_light(&painter, vu_rect.shrink(5.0), level, active, t);
                            }
                            ui.add_space(8.0);
                            let mut sense = app.settings.audio.sensitivity.clamp(0.0, 1.0);
                            let knob_changed = if p.dark {
                                radio::brass_knob(ui, 56.0, &mut sense, "SENS").changed()
                            } else {
                                wood::wood_knob(ui, 62.0, &mut sense, "SENS").changed()
                            };
                            if knob_changed {
                                app.settings.audio.sensitivity = sense;
                                app.save_settings();
                            }
                            ui.add_space(6.0);
                            let recording = app.state == EngineState::Recording;
                            let rec_clicked = if p.dark {
                                radio::record_key(ui, 68.0, recording).clicked()
                            } else {
                                wood::record_key_light(ui, 74.0, recording).clicked()
                            };
                            if rec_clicked {
                                match app.state {
                                    EngineState::Idle => {
                                        let raw = app.ui.raw_next;
                                        if let Err(error) = app.start_recording(
                                            raw, true, false, None, None, None, None,
                                            crate::messages::HotkeyAction::Main,
                                        ) {
                                            app.last_error = Some(error);
                                        }
                                    }
                                    EngineState::Recording => {
                                        let _ = app.stop_recording(false, false);
                                    }
                                    EngineState::Transcribing => {}
                                }
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.add_space(8.0);
                                let (counter_rect, _) = ui.allocate_exact_size(Vec2::new(116.0, 28.0), Sense::hover());
                                let painter = ui.painter().with_clip_rect(ui.clip_rect().expand(2.0));
                                let elapsed = match app.state {
                                    EngineState::Recording => app.rec_started.map(|t| t.elapsed()).unwrap_or_default(),
                                    _ => Duration::from_millis(app.last_result.as_ref().map(|r| r.duration_ms).unwrap_or(0)),
                                };
                                if p.dark {
                                    radio::draw_time_counter(&painter, counter_rect.left_top() + Vec2::new(0.0, 3.0), elapsed, false, 14.0, 20.0, 1.0);
                                } else {
                                    // Carved wooden counter well with burnt 7-seg digits.
                                    wood::draw_well(&painter, counter_rect, 6);
                                    wood::draw_time_counter_light(
                                        &painter,
                                        counter_rect.left_top() + Vec2::new(7.0, 4.0),
                                        elapsed,
                                        false,
                                        14.0,
                                        20.0,
                                        1.0,
                                    );
                                }
                                ui.add_space(2.0);
                                label(
                                    ui,
                                    match app.state {
                                        EngineState::Idle => "LAST TAKE",
                                        EngineState::Recording => "ELAPSED",
                                        EngineState::Transcribing => "UPLOADING",
                                    },
                                    8.5,
                                    p.faint,
                                    true,
                                );
                                ui.add_space(4.0);
                                let raw_sel = app.ui.raw_next;
                                if chip(ui, p, if raw_sel { "RAW ON" } else { "RAW OFF" }, raw_sel).clicked() {
                                    app.ui.raw_next = !raw_sel;
                                }
                            });
                            // On a wide deck the transport actions fill the
                            // space beside the counter instead of leaving a
                            // dead horizontal void.
                            // The deck cluster is ~480px plus a ~150px action
                            // key: only place the actions beside it when they
                            // provably fit, or the CTA clips at the edge.
                            if left_width >= 700.0 {
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.add_space(14.0);
                                    dictate_transport_actions(app, ui, p, has_any_key);
                                });
                            }
                        });
                        if left_width < 700.0 {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| dictate_transport_actions(app, ui, p, has_any_key));
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            keycap(ui, p, &app.settings.general.dictation_hotkey);
                            label(ui, "Dictate", 11.0, p.muted, false);
                            if let Some(paste) = &app.settings.general.paste_last_hotkey {
                                keycap(ui, p, paste);
                                label(ui, "Paste last", 11.0, p.muted, false);
                            }
                            keycap(ui, p, &app.settings.general.cancel_hotkey);
                            label(ui, "Cancel", 11.0, p.muted, false);
                        });
                        if (app.settings.labs.live_text || app.settings.labs.faster_live_text || app.settings.labs.stop_phrase)
                            && app.state == EngineState::Recording
                            && !app.live_words.is_empty()
                        {
                            ui.add_space(4.0);
                            let tail: String = {
                                let chars: Vec<char> = app.live_words.chars().collect();
                                chars[chars.len().saturating_sub(150)..].iter().collect()
                            };
                            recessed_frame(ui, 4, Margin::symmetric(10, 6), |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("live - {tail}"))
                                            .font(FontId::new(12.0, FontFamily::Name("serif".into())))
                                            .color(p.info),
                                    )
                                    .selectable(false),
                                );
                            });
                        }
                    });
                    if side_by_side {
                        // 1px brass seam instead of a nested slab.
                        let (seam, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 236.0), Sense::hover());
                        ui.painter().line_segment(
                            [seam.center_top(), seam.center_bottom()],
                            Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(0xB5, 0x89, 0x42, 46),
                            ),
                        );
                        ui.add_space(14.0);
                        dictate_route_column(app, ui, p, route_width, &language, &policy, &selection);
                    }
                });
            if !side_by_side {
                wood::hairline_row(ui);
                ui.add_space(6.0);
                dictate_route_column(app, ui, p, route_width, &language, &policy, &selection);
            }
        });
        set_focal_deck(ui, hero_bg, hero_resp.response.rect);
        if app.state == EngineState::Recording {
            ui.painter().rect_stroke(
                hero_resp.response.rect,
                CornerRadius::same(4),
                Stroke::new(2.0_f32, p.danger),
                egui::StrokeKind::Inside,
            );
        }
        ui.add_space(14.0);

        // Call detection banner (ask policy).
        if let Some((_key, label_text)) = app.ui.call_prompt.clone() {
            if app.active_meeting.is_none() && app.meeting_recorder.is_none() {
                tinted_card(ui, p, p.warn_bg, p.amber, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            label(ui, format!("{label_text} call detected"), 14.0, p.text, true);
                            label(ui, "Start recording this call in Berlivo? Captions and notes are saved as a meeting.", 11.5, p.muted, false);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_button(ui, p, "Not now").clicked() {
                                app.ui.call_prompt = None;
                            }
                            if primary_button(ui, p, "Record call").clicked() {
                                app.ui.call_prompt = None;
                                if let Err(error) = app.start_meeting_recording() {
                                    app.toast(error);
                                }
                            }
                        });
                    });
                });
                ui.add_space(12.0);
            }
        }

        // Stats strip (History stats labs)
        if app.settings.labs.history_stats && app.settings.labs.history_stats_strip {
            let now = berlivo_core::provider::now_ms();
            let stats = app.stats_for_period(now - 30 * 86_400_000);
            stat_strip(ui, p, &stats);
            ui.add_space(14.0);
        }
        // Last result card
        if let Some(result) = app.last_result.clone() {
            result_card(app, ui, p, &result);
            ui.add_space(14.0);
        }

        // Scratchpad card
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, "Scratchpad", 15.0, p.text, true);
                    label(ui, "Dictate while Berlivo is focused and the text lands here — an easy way to try things without switching apps.", 12.0, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if card_action_button(ui, p, "Copy").clicked() {
                        let _ = crate::platform::set_clipboard_text(&app.ui.scratchpad);
                        app.toast("Scratchpad copied.");
                    }
                    if card_action_button(ui, p, "Clear").clicked() {
                        app.ui.scratchpad.clear();
                    }
                    if card_action_button(ui, p, "Paste last here").clicked() {
                        if let Some(text) = app.last_result.as_ref().map(|r| r.final_text.clone()).or_else(|| app.history.entries.first().map(|e| e.final_text.clone())) {
                            if !app.ui.scratchpad.is_empty() && !app.ui.scratchpad.ends_with([' ', '\n']) {
                                app.ui.scratchpad.push(' ');
                            }
                            app.ui.scratchpad.push_str(&text);
                        }
                    }
                });
            });
            ui.add_space(6.0);
            // Three rows is ~76px: compact when empty, grows with content.
            multiline_input(ui, p, &mut app.ui.scratchpad, "Your dictated text appears here when Berlivo has focus…", 3, ui.available_width() - 4.0);
        });
        ui.add_space(14.0);

        // Recent dictations
        if !app.history.entries.is_empty() {
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    label(ui, "Recent dictations", 15.0, p.text, true);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if card_action_button(ui, p, "Open history →").clicked() {
                            app.ui.pane = Pane::History;
                        }
                    });
                });
                ui.add_space(4.0);
                let entries: Vec<_> = app.history.entries.iter().take(5).cloned().collect();
                let row_count = entries.len();
                recessed_frame(ui, 4, Margin::symmetric(4, 4), |ui| {
                    ui.set_width(ui.available_width());
                    for (index, entry) in entries.into_iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(4), p.card_hover);
                        }
                        let pad = 12.0;
                        let provider_font = FontId::new(10.5, FontFamily::Proportional);
                        let provider = entry.provider.clone().unwrap_or_default();
                        let provider_text = ellipsize(ui, &provider, &provider_font, 84.0);
                        let provider_w = if provider.is_empty() {
                            0.0
                        } else {
                            ui.painter()
                                .layout_no_wrap(provider_text.clone(), provider_font.clone(), Color32::WHITE)
                                .size()
                                .x
                                + 10.0
                        };
                        let text_w = (rect.width() - pad * 2.0 - provider_w).max(40.0);
                        let preview = ellipsize(
                            ui,
                            &entry.final_text.replace('\n', " "),
                            &FontId::new(13.0, FontFamily::Proportional),
                            text_w,
                        );
                        ui.painter().text(Pos2::new(rect.left() + pad, rect.center().y - 7.0), Align2::LEFT_CENTER, preview, FontId::new(13.0, FontFamily::Proportional), p.text);
                        let meta = ellipsize(
                            ui,
                            &format!("{} · {} · {} words", entry.application, format_local(entry.timestamp_ms), entry.words()),
                            &FontId::new(11.0, FontFamily::Proportional),
                            rect.width() - pad * 2.0,
                        );
                        ui.painter().text(Pos2::new(rect.left() + pad, rect.center().y + 10.0), Align2::LEFT_CENTER, meta, FontId::new(11.0, FontFamily::Proportional), p.muted);
                        if !provider.is_empty() {
                            ui.painter().text(Pos2::new(rect.right() - pad, rect.center().y), Align2::RIGHT_CENTER, provider_text, provider_font, p.faint);
                        }
                        if index + 1 < row_count {
                            wood::draw_hairline_row_divider(
                                ui.painter(),
                                rect.left() + 10.0,
                                rect.right() - 10.0,
                                rect.bottom(),
                            );
                        }
                        if resp.clicked() {
                            app.ui.selected_history = Some(entry.id);
                            app.ui.pane = Pane::History;
                        }
                    }
                });
            });
        }
        let _ = ctx;
        ui.add_space(24.0);
    });
}

/// Transport actions shared by the deck row (wide) and the row below it
/// (narrow). Preserves every original callback. With no provider key yet the
/// start key is a secondary wood key: the first-run setup card owns the
/// view's one brass CTA.
fn dictate_transport_actions(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, has_key: bool) {
    match app.state {
        EngineState::Idle => {
            let raw_label = if app.ui.raw_next {
                "Start raw dictation"
            } else {
                "Start dictation"
            };
            let clicked = if has_key {
                primary_button(ui, p, raw_label).clicked()
            } else {
                secondary_button(ui, p, raw_label).clicked()
            };
            if clicked {
                let raw = app.ui.raw_next;
                if let Err(error) = app.start_recording(
                    raw,
                    true,
                    false,
                    None,
                    None,
                    None,
                    None,
                    crate::messages::HotkeyAction::Main,
                ) {
                    app.last_error = Some(error);
                }
            }
            if !app.settings.audio.sound_effects {
                label(ui, "Tones off", 11.0, p.faint, false);
            }
        }
        EngineState::Recording => {
            if danger_button(ui, p, "Stop & transcribe").clicked() {
                let _ = app.stop_recording(false, false);
            }
            let locked = app.rec_meta.as_ref().is_some_and(|m| m.locked);
            if chip(ui, p, if locked { "Hands-free" } else { "Hold" }, locked).clicked() {
                if let Some(meta) = &mut app.rec_meta {
                    meta.locked = !meta.locked;
                }
            }
            if ghost_button(ui, p, "Cancel (Esc)").clicked() {
                let _ = app.stop_recording(true, false);
            }
        }
        EngineState::Transcribing => {
            primary_enabled(ui, p, "Transcribing...", false);
        }
    }
    if app.last_result.is_some()
        && app.state == EngineState::Idle
        && ghost_button(ui, p, "Paste last").clicked()
    {
        let _ = app.paste_last();
    }
}

/// Route summary beside (or below) the recorder deck: one column, hairline
/// sections, no nested slab and no amber PRIMARY pill.
fn dictate_route_column(
    app: &mut BerlivoApp,
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    language: &str,
    policy: &berlivo_core::harness::HarnessPolicy,
    selection: &berlivo_core::harness::ModelSelection,
) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = 3.0;
        label(ui, "ROUTE FOR THIS DICTATION", 9.0, p.faint, true);
        ui.add_space(4.0);
        let language_auto = language.is_empty()
            || language.eq_ignore_ascii_case("auto")
            || language.eq_ignore_ascii_case("multi");
        let gemini_first =
            policy.smart_code_switch && language_auto && selection.provider == ProviderId::Groq;
        let (primary_provider, primary_model) = if gemini_first {
            (
                ProviderId::Gemini,
                policy
                    .models
                    .get(&ProviderId::Gemini)
                    .cloned()
                    .unwrap_or_else(|| "gemini-transcribe-1".into()),
            )
        } else {
            (selection.provider.clone(), selection.model.clone())
        };
        let primary_name = catalog_model(primary_provider.clone(), &primary_model)
            .map(|m| m.name)
            .unwrap_or_else(|| primary_model.clone());
        ui.horizontal(|ui| {
            label(ui, "PRIMARY", 9.5, wood::BRASS_HI, true);
            label(ui, primary_provider.display_name(), 11.5, p.text, false);
        });
        ui.add_space(2.0);
        label(ui, primary_name, 16.5, p.text, true);
        label(
            ui,
            if gemini_first {
                "Auto language: Gemini first for mixed Indonesian/English"
            } else {
                "Your selected speech model"
            },
            10.5,
            p.muted,
            false,
        );
        ui.add_space(6.0);
        label(ui, "FALLBACK CHAIN", 9.0, p.faint, true);
        let mut fallbacks: Vec<(ProviderId, String)> = Vec::new();
        let mut consider = |provider: &ProviderId| {
            if *provider == primary_provider || fallbacks.iter().any(|(p, _)| p == provider) {
                return;
            }
            let model = if gemini_first && *provider == ProviderId::Groq {
                selection.model.clone()
            } else {
                policy.model_for(provider)
            };
            fallbacks.push((provider.clone(), model));
        };
        if gemini_first {
            consider(&ProviderId::Groq);
        }
        for provider in &policy.fallback_chain {
            consider(provider);
        }
        if fallbacks.is_empty() {
            label(ui, "None - single provider", 11.0, p.muted, false);
        }
        for (index, (provider, model)) in fallbacks.iter().enumerate() {
            let model_name = catalog_model(provider.clone(), model)
                .map(|m| m.name)
                .unwrap_or_else(|| model.clone());
            ui.horizontal(|ui| {
                label(ui, format!("{}", index + 1), 10.5, p.faint, false);
                label(
                    ui,
                    format!("{} / {}", provider.display_name(), model_name),
                    11.0,
                    p.muted,
                    false,
                );
            });
        }
        wood::hairline_row(ui);
        ui.horizontal(|ui| {
            label(ui, "Language", 11.5, p.muted, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let options = language_options();
                let current = language.to_owned();
                let selected_text = options
                    .iter()
                    .find(|(v, _)| {
                        v.eq_ignore_ascii_case(&current)
                            || (current.eq_ignore_ascii_case("auto") && v == "auto")
                    })
                    .map(|(_, l)| l.clone())
                    .unwrap_or_else(|| current.clone());
                let combo_w = (width - 78.0).clamp(96.0, 150.0);
                if let Some(chosen) = combo_box(
                    ui,
                    p,
                    "dictate-language",
                    &selected_text,
                    &options,
                    &current,
                    combo_w,
                ) {
                    app.settings.general.language = chosen;
                    app.save_settings();
                }
            });
        });
        ui.horizontal(|ui| {
            label(ui, "Smart code-switching", 11.5, p.muted, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut smart = policy.smart_code_switch;
                if toggle(ui, p, &mut smart).changed() {
                    app.settings.routing.smart_code_switch = smart;
                    app.save_settings();
                }
            });
        });
        if app.settings.output.vocabulary_boost != VocabularyBoost::Off {
            label(
                ui,
                format!(
                    "Vocabulary: {} terms boost recognition",
                    app.settings.vocabulary.len()
                ),
                10.5,
                p.muted,
                false,
            );
        } else {
            label(ui, "Vocabulary boost is off", 10.5, p.muted, false);
        }
    });
}

fn language_options() -> Vec<(String, String)> {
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

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn stat_strip(ui: &mut Ui, p: &Palette, stats: &berlivo_core::history::HistoryStats) {
    let items = [
        (stats.total_dictations.to_string(), "dictations"),
        (stats.total_words.to_string(), "words"),
        (format!("{:.0} min", stats.time_saved_minutes), "time saved"),
        (format!("{:.0} wpm", stats.speaking_wpm), "speaking"),
        (format!("{} d", stats.current_streak), "streak"),
        (format!("{:.1}", stats.avg_words), "avg words"),
    ];
    ui.columns(6, |cols| {
        for (col, (value, label_text)) in cols.iter_mut().zip(items) {
            let col_width = col.available_width();
            recessed_frame(col, 4, Margin::symmetric(14, 10), |ui| {
                ui.set_width(col_width);
                label(ui, value, 18.0, p.text, true);
                label(ui, label_text, 11.0, p.faint, false);
            });
        }
    });
}

fn result_card(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, result: &LastResult) {
    card(ui, p, |ui| {
        ui.horizontal(|ui| {
            label(ui, "Last transcript", 15.0, p.text, true);
            pill(
                ui,
                &format!("{} / {}", result.provider, result.model),
                p.info,
                p.info_bg,
            );
            if result.rewrite_used {
                pill(ui, "AI rewrite", p.accent, p.accent_soft);
            } else if result.cleanup_used {
                pill(ui, "Cloud cleanup", p.accent, p.accent_soft);
            }
            if !result.raw_text.is_empty() && result.raw_text != result.final_text {
                if chip(ui, p, "Final", !app.ui.last_show_raw).clicked() {
                    app.ui.last_show_raw = false;
                }
                if chip(ui, p, "Raw", app.ui.last_show_raw).clicked() {
                    app.ui.last_show_raw = true;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, p, "Paste again").clicked() {
                    let _ = app.paste_last();
                }
                if card_action_button(ui, p, "Copy").clicked() {
                    let _ = crate::platform::set_clipboard_text(if app.ui.last_show_raw {
                        &result.raw_text
                    } else {
                        &result.final_text
                    });
                    app.toast("Copied transcript.");
                }
            });
        });
        ui.add_space(6.0);
        let text = if app.ui.last_show_raw {
            &result.raw_text
        } else {
            &result.final_text
        };
        recessed_frame(ui, 4, Margin::same(14), |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(RichText::new(text).size(15.0).color(p.text))
                    .selectable(true)
                    .wrap(),
            );
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            label(
                ui,
                format!("{} chars", result.final_text.chars().count()),
                11.5,
                p.muted,
                false,
            );
            label(ui, "·", 11.5, p.muted, false);
            label(
                ui,
                format!("{} words", result.final_text.split_whitespace().count()),
                11.5,
                p.muted,
                false,
            );
            label(ui, "·", 11.5, p.muted, false);
            label(
                ui,
                format!("{} ms cloud latency", result.latency_ms),
                11.5,
                p.muted,
                false,
            );
            label(ui, "·", 11.5, p.muted, false);
            label(ui, format!("mode: {}", result.mode), 11.5, p.muted, false);
            if !result.application.is_empty() {
                label(ui, "·", 11.5, p.muted, false);
                label(
                    ui,
                    format!("from {}", result.application),
                    11.5,
                    p.muted,
                    false,
                );
            }
            if !result.pasted {
                label(
                    ui,
                    "· not inserted (printed or copy only)",
                    11.5,
                    p.warn,
                    false,
                );
            }
        });
        if let Some(error) = &result.ai_error {
            ui.add_space(4.0);
            label(ui, format!("AI step: {error}"), 11.5, p.warn, false);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, p, "Open in History →").clicked() {
                app.ui.selected_history = Some(result.history_id);
                app.ui.pane = Pane::History;
            }
            if ghost_button(ui, p, "Save a missing word to Vocabulary →").clicked() {
                app.ui.pane = Pane::Vocabulary;
            }
        });
    });
}

// ---------------------------------------------------------------------------
// History pane

fn pane_history(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    let query = HistoryQuery {
        search: (!app.ui.history_search.trim().is_empty())
            .then(|| app.ui.history_search.trim().to_owned()),
        limit: Some(400),
        oldest_first: app.ui.history_oldest_first,
        ..Default::default()
    };
    let rows = app.history.query(&query);
    // Header controls: labeled search, segmented sort, danger kept at the far right.
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            wood::field_label(ui, "Search");
            well_text_input(
                ui,
                p,
                "history-search",
                &mut app.ui.history_search,
                "Search history…",
                300.0,
            );
        });
        ui.add_space(10.0);
        ui.vertical(|ui| {
            wood::field_label(ui, "Sort");
            let selected = usize::from(app.ui.history_oldest_first);
            if let Some(index) =
                wood::draw_segmented_tab_bar(ui, 150.0, &["Newest", "Oldest"], selected).clicked
            {
                app.ui.history_oldest_first = index == 1;
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !app.history.entries.is_empty() && danger_button(ui, p, "Clear history…").clicked()
            {
                app.ui.confirm_clear_history = true;
            }
            let show_stats = app.settings.labs.history_stats;
            if show_stats
                && chip(
                    ui,
                    p,
                    if app.ui.history_show_stats {
                        "Hide stats"
                    } else {
                        "Stats"
                    },
                    app.ui.history_show_stats,
                )
                .clicked()
            {
                app.ui.history_show_stats = !app.ui.history_show_stats;
            }
        });
    });
    ui.add_space(10.0);

    if app.ui.confirm_clear_history {
        tinted_card(ui, p, p.danger_bg, p.danger.gamma_multiply(0.6), |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, format!("Delete all {} dictations?", app.history.entries.len()), 14.5, p.text, true);
                    label(ui, "This permanently removes history and kept recordings. It cannot be undone.", 12.0, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_button(ui, p, "Delete all").clicked() {
                        app.history.clear();
                        let _ = app.history.save(app.settings.history.retention);
                        app.last_result = None;
                        app.ui.selected_history = None;
                        app.ui.confirm_clear_history = false;
                        app.toast("History cleared.");
                    }
                    if secondary_button(ui, p, "Cancel").clicked() {
                        app.ui.confirm_clear_history = false;
                    }
                });
            });
        });
        ui.add_space(10.0);
    }

    if app.settings.labs.history_stats && app.ui.history_show_stats {
        let now = berlivo_core::provider::now_ms();
        let stats = app.stats_for_period(now - 30 * 86_400_000);
        history_stats_panel(ui, p, &stats);
        ui.add_space(12.0);
    }

    if app.history.entries.is_empty() {
        empty_state(ui, p, "◷", "No dictations yet", "Hold your shortcut or press Start dictation. Your transcripts will appear here — raw and cleaned — unless retention is off.");
        return;
    }
    if rows.is_empty() {
        empty_state(
            ui,
            p,
            "◷",
            "No matches",
            "Try another search term, or clear the search box.",
        );
        return;
    }
    let avail_h = ui.available_height().max(200.0);
    ui.horizontal_top(|ui| {
        let list_w = 330.0;
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(list_w);
                ScrollArea::vertical()
                    .id_salt("history-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entry in &rows {
                            let selected = app.ui.selected_history == Some(entry.id);
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(list_w - 12.0, 76.0),
                                Sense::click(),
                            );
                            let painter = ui.painter().with_clip_rect(ui.clip_rect());
                            // Selected rows get the same 3px brass bar + amber
                            // tint as the active nav item, not a filled card.
                            let content = if selected {
                                wood::draw_subtle_nav_active(&painter, rect, 4)
                            } else {
                                if resp.hovered() {
                                    painter.rect_filled(rect, CornerRadius::same(4), p.card_hover);
                                }
                                rect
                            };
                            let pad = 12.0;
                            let text_x = content.left().max(rect.left() + pad);
                            let right = rect.right() - pad;
                            let top_y = rect.top() + 15.0;
                            let app_name = if entry.application.is_empty() {
                                "unknown"
                            } else {
                                &entry.application
                            };
                            let time = format_local(entry.timestamp_ms);
                            let time_font = FontId::new(10.5, FontFamily::Proportional);
                            let time_w = painter
                                .layout_no_wrap(time.clone(), time_font.clone(), Color32::WHITE)
                                .size()
                                .x;
                            let name = ellipsize(
                                ui,
                                app_name,
                                &semibold(12.0),
                                (right - text_x - time_w - 8.0).max(30.0),
                            );
                            painter.text(
                                Pos2::new(text_x, top_y),
                                Align2::LEFT_CENTER,
                                name,
                                semibold(12.0),
                                if selected { p.text } else { p.muted },
                            );
                            painter.text(
                                Pos2::new(right, top_y),
                                Align2::RIGHT_CENTER,
                                time,
                                time_font,
                                p.faint,
                            );
                            let full = if app.ui.history_show_raw {
                                entry.raw_text.as_deref().unwrap_or(&entry.final_text)
                            } else {
                                &entry.final_text
                            };
                            let preview = ellipsize(
                                ui,
                                &full.replace('\n', " "),
                                &FontId::new(12.5, FontFamily::Proportional),
                                right - text_x,
                            );
                            painter.text(
                                Pos2::new(text_x, rect.top() + 38.0),
                                Align2::LEFT_CENTER,
                                preview,
                                FontId::new(12.5, FontFamily::Proportional),
                                p.text,
                            );
                            let meta_font = FontId::new(10.5, FontFamily::Proportional);
                            let meta = ellipsize(
                                ui,
                                &format!("{} words · {}", entry.words(), entry.mode),
                                &meta_font,
                                right - text_x,
                            );
                            painter.text(
                                Pos2::new(text_x, rect.bottom() - 14.0),
                                Align2::LEFT_CENTER,
                                meta,
                                meta_font,
                                p.faint,
                            );
                            if resp.clicked() {
                                app.ui.selected_history = Some(entry.id);
                                app.ui.history_rewrite = None;
                            }
                        }
                        ui.add_space(24.0);
                    });
            },
        );
        ui.add_space(10.0);
        let detail_w = ui.available_width() - 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(detail_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(detail_w);
                ui.allocate_ui_with_layout(
                    Vec2::new(detail_w, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        let selected = app.ui.selected_history.unwrap_or(rows[0].id);
                        history_detail(app, ui, p, selected);
                    },
                );
            },
        );
    });
}

fn history_stats_panel(ui: &mut Ui, p: &Palette, stats: &berlivo_core::history::HistoryStats) {
    card(ui, p, |ui| {
        ui.horizontal(|ui| {
            label(ui, "Dictation stats · last 30 days", 15.0, p.text, true);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                label(
                    ui,
                    format!("longest streak {} days", stats.longest_streak),
                    11.5,
                    p.faint,
                    false,
                );
            });
        });
        ui.add_space(8.0);
        ui.columns(4, |cols| {
            let items = [
                (stats.total_dictations.to_string(), "dictations".to_owned()),
                (stats.total_words.to_string(), "words".to_owned()),
                (
                    format!("{:.1} min", stats.time_saved_minutes),
                    format!("saved at {} wpm typing", stats.typing_wpm),
                ),
                (
                    format!("{:.0} wpm", stats.speaking_wpm),
                    "speaking speed".to_owned(),
                ),
            ];
            for (col, (value, caption)) in cols.iter_mut().zip(items) {
                label(col, value, 20.0, p.text, true);
                label(col, caption, 11.5, p.muted, false);
            }
        });
        ui.add_space(10.0);
        // Heatmap of the last 16 weeks.
        let now = chrono::Local::now().date_naive();
        let counts: std::collections::HashMap<&str, usize> = stats
            .heatmap
            .iter()
            .map(|d| (d.date.as_str(), d.dictations))
            .collect();
        let weeks = 16i64;
        let cell = 13.0;
        let gap = 4.0;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(weeks as f32 * (cell + gap), 7.0 * (cell + gap)),
            Sense::hover(),
        );
        let painter = ui.painter().with_clip_rect(ui.clip_rect());
        for week in 0..weeks {
            for day in 0..7 {
                let offset_days = (weeks - 1 - week) * 7 + (6 - day);
                let date = now - chrono::Duration::days(offset_days);
                let key = date.format("%Y-%m-%d").to_string();
                let count = counts.get(key.as_str()).copied().unwrap_or(0);
                let color = match count {
                    0 => p.input,
                    1..=2 => p.accent_soft,
                    3..=6 => p.accent.gamma_multiply(0.55),
                    _ => p.accent,
                };
                let pos = Pos2::new(
                    rect.left() + week as f32 * (cell + gap),
                    rect.top() + day as f32 * (cell + gap),
                );
                painter.rect_filled(
                    Rect::from_min_size(pos, Vec2::splat(cell)),
                    CornerRadius::same(3),
                    color,
                );
            }
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if let Some((app_name, count)) = stats.top_apps.first() {
                label(
                    ui,
                    format!("Top app: {app_name} ({count})"),
                    12.0,
                    p.muted,
                    false,
                );
            }
            if let Some(hour) = stats.peak_hour {
                label(
                    ui,
                    format!("· peak hour {hour:02}:00"),
                    12.0,
                    p.muted,
                    false,
                );
            }
            label(
                ui,
                format!("· avg latency {} ms", stats.avg_latency_ms),
                12.0,
                p.muted,
                false,
            );
            label(
                ui,
                format!("· current streak {} days", stats.current_streak),
                12.0,
                p.muted,
                false,
            );
        });
    });
}

fn history_detail(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, id: u64) {
    let Some(entry) = app.history.entries.iter().find(|e| e.id == id).cloned() else {
        empty_state(
            ui,
            p,
            "◷",
            "Select a dictation",
            "Pick an entry on the left to see its full text, metadata and actions.",
        );
        return;
    };
    // Leave room for the card's own margins so a short entry does not force
    // a scrollbar, while the panel still fills the rail.
    let min_height = (ui.available_height() - 44.0).max(200.0);
    ScrollArea::vertical()
        .id_salt("history-detail")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            card(ui, p, |ui| {
                ui.set_width(ui.available_width());
                // The detail column fills its rail instead of stopping halfway.
                ui.set_min_height(min_height);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        label(
                            ui,
                            format!(
                                "{}{}",
                                if entry.application.is_empty() {
                                    "Unknown app".to_owned()
                                } else {
                                    entry.application.clone()
                                },
                                if entry.browser_host.is_some() {
                                    " · web"
                                } else {
                                    ""
                                }
                            ),
                            17.0,
                            p.text,
                            true,
                        );
                        label(
                            ui,
                            format!(
                                "{}  ·  mode: {}  ·  #{}",
                                format_local(entry.timestamp_ms),
                                entry.mode,
                                entry.id
                            ),
                            11.5,
                            p.muted,
                            false,
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if danger_button(ui, p, "Delete")
                            .on_hover_text("Delete this history entry and its kept recording")
                            .clicked()
                        {
                            app.history.remove(id);
                            let _ = app.history.save(app.settings.history.retention);
                            app.ui.selected_history = app.history.entries.first().map(|e| e.id);
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if entry.raw_text.is_some()
                        && (app.settings.labs.history_actions
                            || entry.raw_text.as_deref() != Some(entry.final_text.as_str()))
                    {
                        let selected = usize::from(app.ui.history_show_raw);
                        if let Some(index) = wood::draw_segmented_tab_bar(
                            ui,
                            260.0,
                            &["Final text", "Raw transcript"],
                            selected,
                        )
                        .clicked
                        {
                            app.ui.history_show_raw = index == 1;
                        }
                    }
                    if entry.kind == "cancelled" {
                        pill(ui, "cancelled", p.warn, p.warn_bg);
                    }
                });
                ui.add_space(8.0);
                let text = if app.ui.history_show_raw {
                    entry.raw_text.as_deref().unwrap_or(&entry.final_text)
                } else {
                    &entry.final_text
                };
                recessed_frame(ui, 4, Margin::same(14), |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_max_width(TRANSCRIPT_MEASURE.min(ui.available_width()));
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .size(14.0)
                                .line_height(Some(21.0))
                                .color(p.text),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                });
                if app.ui.history_fix_id == Some(entry.id) {
                    ui.add_space(8.0);
                    // Flat editor section, not a card inside the card.
                    wood::hairline_row(ui);
                    label(ui, "Fix output (Output fixes lab)", 13.0, p.text, true);
                    prose(
                        ui,
                        "Edit the text to what you meant. The differing words are learned as a replacement rule for Global mode.",
                        11.5,
                        p.muted,
                    );
                    ui.add_space(4.0);
                    let mut fix = app.ui.history_fix_text.clone();
                    multiline_input(ui, p, &mut fix, "Corrected text", 3, ui.available_width() - 4.0);
                    app.ui.history_fix_text = fix;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, p, "Save & learn").clicked() {
                            app.apply_history_correction(entry.id);
                        }
                        if ghost_button(ui, p, "Cancel").clicked() {
                            app.ui.history_fix_id = None;
                        }
                    });
                }
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    // Copy is the view's one brass CTA; everything else is a
                    // wood key or ghost text in the same rail.
                    if primary_button(ui, p, "Copy").clicked() {
                        let _ = crate::platform::set_clipboard_text(text);
                        app.toast("Copied transcript.");
                    }
                    if secondary_button(ui, p, "Paste").clicked() {
                        app.paste_specific(text);
                    }
                    if entry.has_recording() {
                        // UI-only playback window so Stop is contextual
                        // without adding app state.
                        let playing_key = egui::Id::new(("history-audio", entry.id));
                        let started: Option<f64> = ui.data(|d| d.get_temp(playing_key));
                        let playing = started.is_some_and(|t| {
                            ui.input(|i| i.time) - t
                                < (entry.duration_ms as f64 / 1000.0).max(1.0)
                        });
                        if playing {
                            if secondary_button(ui, p, "Stop audio").clicked() {
                                ui.data_mut(|d| d.remove::<f64>(playing_key));
                                app.stop_history_audio();
                            }
                        } else if secondary_button(ui, p, "Play").clicked() {
                            match app.play_history_audio(entry.id) {
                                Ok(()) => {
                                    let now = ui.input(|i| i.time);
                                    ui.data_mut(|d| d.insert_temp(playing_key, now));
                                }
                                Err(error) => app.toast(error),
                            }
                        }
                        if secondary_button(ui, p, "Re-transcribe").clicked()
                            && !app.ui.history_retranscribing
                        {
                            app.retranscribe_history(entry.id);
                        }
                    }
                    if app.settings.labs.output_fixes
                        && secondary_button(ui, p, "Fix output...").clicked()
                    {
                        app.ui.history_fix_id = if app.ui.history_fix_id == Some(entry.id) {
                            None
                        } else {
                            Some(entry.id)
                        };
                        app.ui.history_fix_text = entry.final_text.clone();
                    }
                    if entry.has_recording()
                        && app.settings.labs.copy_dictation_audio
                        && secondary_button(ui, p, "Copy audio file").clicked()
                    {
                        if let Err(error) = app.copy_history_audio(entry.id) {
                            app.toast(error);
                        }
                    }
                    if app.settings.labs.history_actions
                        && entry.raw_text.is_some()
                        && secondary_button(ui, p, "Rewrite with current mode & copy").clicked()
                    {
                        let _ = app.rewrite_history_entry(entry.id);
                    }
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(provider) = &entry.provider {
                        label(ui, provider, 11.0, p.muted, false);
                        if let Some(model) = &entry.model {
                            label(ui, format!("/ {model}"), 11.0, p.faint, false);
                        }
                        label(ui, "·", 11.0, p.faint, false);
                    }
                    if let Some(language) = &entry.language {
                        label(ui, format!("language {language}"), 11.0, p.faint, false);
                        label(ui, "·", 11.0, p.faint, false);
                    }
                    label(
                        ui,
                        format!(
                            "{} words · {} chars · audio {} ms · cloud {} ms",
                            entry.words(),
                            entry.final_text.chars().count(),
                            entry.duration_ms,
                            entry.latency_ms
                        ),
                        11.0,
                        p.faint,
                        false,
                    );
                });
                if entry.has_recording() {
                    ui.add_space(6.0);
                    let path = entry.recording.clone().unwrap_or_default();
                    let font = FontId::new(10.5, FontFamily::Monospace);
                    let path = middle_ellipsize(
                        ui,
                        &path,
                        &font,
                        (ui.available_width() - 96.0).max(80.0),
                    );
                    ui.horizontal(|ui| {
                        label(ui, "Recording kept", 10.5, p.faint, false);
                        ui.add(
                            egui::Label::new(RichText::new(path).font(font).color(p.faint))
                                .selectable(false),
                        );
                    });
                } else if app.settings.labs.keep_recordings {
                    label(ui, "No kept audio for this entry.", 10.5, p.faint, false);
                }
            });
            ui.add_space(12.0);
            if let Some(rewritten) = app.ui.history_rewrite.clone() {
                tinted_card(ui, p, p.accent_soft, p.accent.gamma_multiply(0.5), |ui| {
                    ui.horizontal(|ui| {
                        label(
                            ui,
                            "Rewritten copy (current mode · history unchanged)",
                            13.5,
                            p.text,
                            true,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_button(ui, p, "Copy").clicked() {
                                let _ = crate::platform::set_clipboard_text(&rewritten);
                                app.toast("Copied rewritten text.");
                            }
                            if ghost_button(ui, p, "Dismiss").clicked() {
                                app.ui.history_rewrite = None;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    label(ui, rewritten, 13.5, p.text, false);
                });
            }
            ui.add_space(24.0);
        });
}

// ---------------------------------------------------------------------------
// Vocabulary pane

fn pane_vocabulary(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("vocab-scroll").auto_shrink([false, false]).show(ui, |ui| {
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Add a term", 15.0, p.text, true);
            prose(ui, "Berlivo sends these to Gemini as custom vocabulary (up to 1,000 terms) and Groq as a Whisper prompt. “Sounds like” spellings are also replaced locally after transcription.", 12.0, p.muted);
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    wood::field_label(ui, "Term");
                    let term_resp = text_input(ui, p, &mut app.ui.vocab_term, "e.g. Jarimatika", 220.0);
                    if term_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        app.add_vocab_entry();
                    }
                });
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    wood::field_label(ui, "Misheard spellings (optional)");
                    text_input(ui, p, &mut app.ui.vocab_sounds, "comma-separated, e.g. jari matika", 320.0);
                });
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    // Align the key with the input row, below its label.
                    ui.add_space(16.0);
                    if primary_button(ui, p, "Add term").clicked() {
                        app.add_vocab_entry();
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                label(ui, "Boost", 12.0, p.muted, false);
                let selected = match app.settings.output.vocabulary_boost {
                    VocabularyBoost::Off => 0,
                    VocabularyBoost::Light => 1,
                    VocabularyBoost::Normal => 2,
                    VocabularyBoost::Strong => 3,
                };
                let tabs = wood::draw_segmented_tab_bar(
                    ui,
                    264.0,
                    &["Off", "Light", "Normal", "Strong"],
                    selected,
                );
                if let Some(index) = tabs.clicked {
                    let boost = [
                        VocabularyBoost::Off,
                        VocabularyBoost::Light,
                        VocabularyBoost::Normal,
                        VocabularyBoost::Strong,
                    ][index];
                    if app.settings.output.vocabulary_boost != boost {
                        app.settings.output.vocabulary_boost = boost;
                        app.save_settings();
                    }
                }
            });
            if let Some(message) = &app.ui.vocab_msg {
                ui.add_space(4.0);
                label(ui, message, 12.0, p.info, false);
            }
        });
        ui.add_space(12.0);
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                label(ui, "Terms", 15.0, p.text, true);
                pill(ui, &app.settings.vocabulary.len().to_string(), p.muted, p.input);
                ui.add_space(6.0);
                if app.settings.labs.vocabulary_files {
                    if secondary_button(ui, p, "Import CSV").clicked() {
                        app.import_vocab_csv();
                    }
                    if secondary_button(ui, p, "Export CSV").clicked() {
                        app.export_vocab_csv();
                    }
                } else {
                    label(ui, "Enable Labs › Vocabulary CSV to import or export", 11.0, p.muted, false);
                }
            });
            ui.add_space(8.0);
            // Search is a view-only filter kept in egui memory, so it never
            // touches the saved vocabulary list.
            let filter_id = ui.id().with("vocab-filter");
            let mut filter: String = ui.data(|data| data.get_temp(filter_id).unwrap_or_default());
            if !app.settings.vocabulary.is_empty() {
                wood::field_label(ui, "Search");
                if text_input(ui, p, &mut filter, "Filter by term or misheard spelling", 280.0).changed() {
                    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
                }
                ui.add_space(4.0);
            }
            if app.settings.vocabulary.is_empty() {
                label(ui, "No terms yet. Add the people, products and projects you say often.", 13.0, p.muted, false);
                if !filter.is_empty() {
                    // Drop a stale filter so a new term is never hidden.
                    filter.clear();
                    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
                }
            }
            let query = filter.trim().to_lowercase();
            let mut remove: Option<String> = None;
            let mut shown = 0usize;
            ui.scope(|ui| {
                clamp_width(ui, 840.0);
                for entry in &app.settings.vocabulary {
                    let matches = query.is_empty()
                        || entry.term.to_lowercase().contains(&query)
                        || entry
                            .sounds_like
                            .iter()
                            .any(|spelling| spelling.to_lowercase().contains(&query));
                    if !matches {
                        continue;
                    }
                    shown += 1;
                    ui.horizontal(|ui| {
                        ui.set_min_height(30.0);
                        let (term_rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 22.0), Sense::hover());
                        let term_text = ellipsize(ui, &entry.term, &semibold(13.5), 216.0);
                        ui.painter().text(
                            term_rect.left_center(),
                            Align2::LEFT_CENTER,
                            term_text,
                            semibold(13.5),
                            p.text,
                        );
                        let alias_text = entry.sounds_like.join(" · ");
                        let alias_w = (ui.available_width() - 96.0).max(80.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(alias_w, 22.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if !alias_text.is_empty() {
                                    let font = FontId::new(11.5, FontFamily::Proportional);
                                    let text = ellipsize(ui, &alias_text, &font, alias_w);
                                    label(ui, text, 11.5, p.muted, false);
                                }
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_button(ui, p, "Remove").clicked() {
                                remove = Some(entry.term.clone());
                            }
                        });
                    });
                    wood::hairline_row(ui);
                }
            });
            if shown == 0 && !app.settings.vocabulary.is_empty() {
                label(ui, "No terms match this search.", 12.0, p.muted, false);
            }
            if let Some(term) = remove {
                app.settings.remove_vocabulary(&term);
                app.save_settings();
                app.ui.vocab_msg = Some(format!("Removed {term}."));
            }
        });
        ui.add_space(12.0);
        tinted_card(ui, p, p.info_bg, p.info.gamma_multiply(0.35), |ui| {
            label(ui, "How mixed Indonesian/English stays accurate", 13.5, p.text, true);
            ui.add_space(2.0);
            prose(ui, "Gemini Transcribe 1 accepts Indonesian (id-ID) and English (en-US) together and handles code-switching in one utterance. Keep Language on Auto and Smart code-switching on in Models & APIs; vocabulary is passed directly to the model instead of being guessed.", 12.0, p.muted);
        });
        ui.add_space(24.0);
    });
}

// ---------------------------------------------------------------------------
// Modes pane

fn pane_modes(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    let avail_h = ui.available_height().max(300.0);
    ui.horizontal_top(|ui| {
        let list_w = 246.0;
        ui.allocate_ui_with_layout(Vec2::new(list_w, avail_h), Layout::top_down(Align::LEFT), |ui| {
            ui.set_width(list_w);
            label(ui, "MODES", 11.0, p.faint, true);
            ui.add_space(4.0);
            // Global row
            let selected_global = app.ui.modes_selected.is_none();
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(list_w - 8.0, 46.0), Sense::click());
            if selected_global {
                wood::draw_subtle_nav_active(ui.painter(), rect, 4);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(4), p.card_hover);
            }
            ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 16.0), Align2::LEFT_CENTER, "Global", semibold(13.5), p.text);
            ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 32.0), Align2::LEFT_CENTER, "Every app and website", FontId::new(11.0, FontFamily::Proportional), p.faint);
            if resp.clicked() && app.ui.modes_selected.is_some() {
                app.ui.modes_selected = None;
                app.sync_mode_editor();
            }
            let custom_modes = app.settings.dictation_processing.modes.clone();
            for (index, mode) in custom_modes.iter().enumerate() {
                let selected = app.ui.modes_selected == Some(index);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(list_w - 8.0, 46.0), Sense::click());
                if selected {
                    wood::draw_subtle_nav_active(ui.painter(), rect, 4);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(4), p.card_hover);
                }
                let title = if mode.name.trim().is_empty() { "Unnamed mode".to_owned() } else { mode.name.clone() };
                let title = ellipsize(ui, &title, &semibold(13.5), rect.width() - 24.0);
                ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 16.0), Align2::LEFT_CENTER, title, semibold(13.5), p.text);
                let mut scope: Vec<String> = mode.applications.iter().take(2).cloned().collect();
                scope.extend(mode.browser_hosts.iter().take(2).cloned());
                let meta = if scope.is_empty() { "No apps or sites yet".to_owned() } else { scope.join(", ") };
                let meta = ellipsize(ui, &meta, &FontId::new(11.0, FontFamily::Proportional), rect.width() - 24.0);
                ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 32.0), Align2::LEFT_CENTER, meta, FontId::new(11.0, FontFamily::Proportional), p.faint);
                if resp.clicked() && app.ui.modes_selected != Some(index) {
                    app.ui.modes_selected = Some(index);
                    app.sync_mode_editor();
                }
            }
            ui.add_space(10.0);
            wood::field_label(ui, "New mode name");
            text_input(ui, p, &mut app.ui.new_mode_name, "e.g. Email at work", list_w - 20.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, p, "Add mode").clicked() {
                    app.add_mode();
                }
                if app.ui.modes_selected.is_some() && danger_button(ui, p, "Delete").clicked() {
                    app.delete_selected_mode();
                }
            });
            ui.add_space(8.0);
            label(ui, "Modes override Global when the focused app or website host matches. The first matching mode wins.", 11.5, p.faint, false);
        });
        ui.add_space(12.0);
        let detail_w = ui.available_width() - 4.0;
        ui.allocate_ui_with_layout(Vec2::new(detail_w, avail_h), Layout::top_down(Align::LEFT), |ui| {
            ui.set_width(detail_w);
            ScrollArea::vertical().id_salt("modes-editor").auto_shrink([false, false]).show(ui, |ui| {
                let is_global = app.ui.mode_editor.index.is_none();
                // One primary surface: every mode section is a heading plus a
                // hairline inside it, never a card in a card.
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.scope(|ui| {
                        clamp_width(ui, 880.0);

                        // Header and action bar.
                        label(ui, if is_global { "Global mode" } else { "Custom mode" }, 15.5, p.text, true);
                        label(ui, if is_global { "Applies everywhere unless a custom mode matches." } else { "Applies when the focused app or website matches." }, 12.0, p.muted, false);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if primary_enabled(ui, p, "Save mode", app.ui.mode_editor.dirty).clicked() {
                                app.commit_mode_editor();
                            }
                            if secondary_button(ui, p, "Try it (deterministic steps)").clicked() {
                                app.test_mode();
                            }
                            if app.ui.mode_editor.dirty {
                                label(ui, "Unsaved changes", 11.5, p.warn, false);
                            }
                        });
                        wood::hairline_row(ui);

                        // Scope (custom modes only).
                        if !is_global {
                            label(ui, "Scope", 14.0, p.text, true);
                            ui.add_space(4.0);
                            wood::field_label(ui, "Name");
                            if text_input(ui, p, &mut app.ui.mode_editor.name, "Mode name", ui.available_width() - 24.0).changed() {
                                app.ui.mode_editor.dirty = true;
                            }
                            ui.add_space(6.0);
                            ui.columns(2, |cols| {
                                let w0 = cols[0].available_width() - 4.0;
                                cols[0].vertical(|ui| {
                                    wood::field_label(ui, "Applications (one per line: slack.exe)");
                                    if multiline_input(ui, p, &mut app.ui.mode_editor.apps, "slack.exe\nopencode-desktop", 3, w0).changed() {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                });
                                let w1 = cols[1].available_width() - 4.0;
                                cols[1].vertical(|ui| {
                                    wood::field_label(ui, "Website hosts (one per line)");
                                    if multiline_input(ui, p, &mut app.ui.mode_editor.hosts, "docs.google.com\nmail.google.com", 3, w1).changed() {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                });
                            });
                            wood::hairline_row(ui);
                        }

                        // Corrections.
                        label(ui, "Corrections", 14.0, p.text, true);
                        label(ui, "One replacement per line as `heard => wanted`. Whole words, case-insensitive, longest match wins.", 12.0, p.muted, false);
                        ui.add_space(6.0);
                        if multiline_input(ui, p, &mut app.ui.mode_editor.replacements, "thank you => cheers\nopen coat => OpenCode", 4, ui.available_width() - 4.0).changed() {
                            app.ui.mode_editor.dirty = true;
                        }
                        wood::hairline_row(ui);

                        // Transformations.
                        label(ui, "Transformations", 14.0, p.text, true);
                        label(ui, "Deterministic text passes applied after corrections and before AI rewriting.", 12.0, p.muted, false);
                        ui.add_space(6.0);
                        // 9 built-ins in two balanced chip rows (5 + 4).
                        let half = BUILTIN_TRANSFORMATIONS.len().div_ceil(2).max(1);
                        for chunk in BUILTIN_TRANSFORMATIONS.chunks(half) {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                for (id, display) in chunk {
                                    let mut on = app.ui.mode_editor.transformations.iter().any(|t| t == *id);
                                    if chip(ui, p, display, on).clicked() {
                                        on = !on;
                                        if on {
                                            app.ui.mode_editor.transformations.push((*id).to_owned());
                                        } else {
                                            app.ui.mode_editor.transformations.retain(|t| t != *id);
                                        }
                                        app.ui.mode_editor.dirty = true;
                                    }
                                }
                            });
                        }
                        ui.add_space(10.0);
                        wood::field_label(ui, "Custom JS/TS transform (Labs › Custom transforms)");
                        ui.horizontal(|ui| {
                            let width = (ui.available_width() - 124.0).max(200.0);
                            text_input(ui, p, &mut app.ui.custom_transform, "js:C:\\scripts\\tidy.js  or  cmd:tool --flag", width);
                            if secondary_button(ui, p, "Add transform").clicked() {
                                let t = app.ui.custom_transform.trim().to_owned();
                                if !t.is_empty() && !app.ui.mode_editor.transformations.contains(&t) {
                                    app.ui.mode_editor.transformations.push(t);
                                    app.ui.mode_editor.dirty = true;
                                    app.ui.custom_transform.clear();
                                }
                            }
                        });
                        let custom: Vec<String> = app
                            .ui
                            .mode_editor
                            .transformations
                            .iter()
                            .filter(|t| {
                                t.starts_with("js:") || t.starts_with("ts:") || t.starts_with("cmd:")
                            })
                            .cloned()
                            .collect();
                        for t in custom {
                            ui.horizontal(|ui| {
                                pill(ui, "custom", p.amber, p.input);
                                label(ui, &t, 11.5, p.text, false);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ghost_button(ui, p, "Remove").clicked() {
                                        app.ui.mode_editor.transformations.retain(|x| x != &t);
                                        app.ui.mode_editor.dirty = true;
                                    }
                                });
                            });
                        }
                        wood::hairline_row(ui);

                        // Speech model for this mode.
                        label(ui, "Speech model", 14.0, p.text, true);
                        label(ui, "Used when Labs › App model switching is on: dictation in this app/website uses the model and language below.", 12.0, p.muted, false);
                        ui.add_space(6.0);
                        wood::field_label(ui, "Model");
                        if text_input(ui, p, &mut app.ui.mode_editor.speech_model, "gemini/gemini-transcribe-1 (empty = default)", ui.available_width() - 24.0).changed() {
                            app.ui.mode_editor.dirty = true;
                        }
                        ui.add_space(6.0);
                        wood::field_label(ui, "Language");
                        if text_input(ui, p, &mut app.ui.mode_editor.speech_language, "auto", ui.available_width() - 24.0).changed() {
                            app.ui.mode_editor.dirty = true;
                        }
                        wood::hairline_row(ui);

                        // AI rewrite.
                        label(ui, "AI rewrite", 14.0, p.text, true);
                        let mut enabled = app.ui.mode_editor.rewrite_enabled;
                        setting_row(ui, p, "Rewrite with a cloud text model", "Uses Gemini 3.5 Flash-Lite by default; falls back to Groq's chat model.", |ui| {
                            if toggle(ui, p, &mut enabled).changed() {
                                app.ui.mode_editor.rewrite_enabled = enabled;
                                app.ui.mode_editor.dirty = true;
                            }
                        });
                        if app.ui.mode_editor.rewrite_enabled {
                            ui.add_space(4.0);
                            wood::field_label(ui, "Instruction");
                            if multiline_input(ui, p, &mut app.ui.mode_editor.prompt, "Rewrite the transcript into clear, natural text…", 3, ui.available_width() - 4.0).changed() {
                                app.ui.mode_editor.dirty = true;
                            }
                            ui.add_space(6.0);
                            wood::field_label(ui, "Rewrite model");
                            if text_input(ui, p, &mut app.ui.mode_editor.model, "gemini/gemini-3.5-flash-lite (default)", ui.available_width() - 24.0).changed() {
                                app.ui.mode_editor.dirty = true;
                            }
                            label(ui, "Deadline 30 s", 11.0, p.faint, false);
                            ui.add_space(4.0);
                            let mut skip = app.ui.mode_editor.skip_under;
                            let mut skip_changed = false;
                            let labs_skip = app.settings.labs.skip_short_rewrites;
                            setting_row(ui, p, "Skip short dictations under… words", if labs_skip { "Needs Labs › Skip short rewrites (on)." } else { "Turn on Labs › Skip short rewrites to use this cutoff." }, |ui| {
                                ui.add_enabled(labs_skip, egui::DragValue::new(&mut skip).range(0..=200));
                                if skip != app.ui.mode_editor.skip_under {
                                    skip_changed = true;
                                }
                            });
                            if skip_changed {
                                app.ui.mode_editor.skip_under = skip;
                                app.ui.mode_editor.dirty = true;
                            }
                            let mut neutral = app.ui.mode_editor.neutral_voice;
                            let mut prompt_rewrite = app.ui.mode_editor.prompt_rewrite;
                            ui.horizontal(|ui| {
                                if chip(ui, p, "Neutral voice", neutral).clicked() {
                                    neutral = !neutral;
                                    app.ui.mode_editor.neutral_voice = neutral;
                                    app.ui.mode_editor.dirty = true;
                                }
                                if chip(ui, p, "Rewrite as coding prompt", prompt_rewrite).clicked() {
                                    prompt_rewrite = !prompt_rewrite;
                                    app.ui.mode_editor.prompt_rewrite = prompt_rewrite;
                                    app.ui.mode_editor.dirty = true;
                                }
                            });
                        }
                        wood::hairline_row(ui);

                        // Try it preview, a well inside the same surface.
                        label(ui, "Try it", 14.0, p.text, true);
                        label(ui, "Paste a raw sample; Try runs local cleanup, vocabulary, corrections and transformations instantly. AI rewriting is skipped in this preview.", 12.0, p.muted, false);
                        ui.add_space(6.0);
                        wood::field_label(ui, "Sample text");
                        if multiline_input(ui, p, &mut app.ui.mode_editor.test_input, "um, push the api to github and thank you", 3, ui.available_width() - 4.0).changed() {
                            // no dirty flag; preview only
                        }
                        if !app.ui.mode_editor.test_output.is_empty() {
                            ui.add_space(8.0);
                            recessed_frame(ui, 4, Margin::same(12), |ui| {
                                ui.set_width(ui.available_width());
                                label(ui, "Result", 11.0, p.muted, true);
                                ui.add(egui::Label::new(RichText::new(&app.ui.mode_editor.test_output).size(13.5).color(p.text)).selectable(true).wrap());
                            });
                        }
                    });
                });
                ui.add_space(24.0);
            });
        });
    });
}

// ---------------------------------------------------------------------------
// Meetings pane

fn pane_meetings(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    if !app.settings.meetings.enabled {
        empty_state(ui, p, "☰", "Meetings is off", "Turn on Meetings to record calls from your microphone, transcribe them with speaker labels and keep notes, chapters, tags and exports locally.");
        ui.vertical_centered(|ui| {
            if primary_button(ui, p, "Turn on Meetings").clicked() {
                app.settings.meetings.enabled = true;
                app.save_settings();
            }
        });
        return;
    }
    // Top controls
    ui.horizontal(|ui| {
        if app.meeting_recorder.is_some() {
            if danger_button(ui, p, "Stop & transcribe").clicked() {
                let _ = app.stop_meeting_recording();
            }
            if ghost_button(ui, p, "Discard").clicked() {
                app.cancel_meeting_recording();
            }
            let elapsed = app.meeting_started.map(|t| t.elapsed()).unwrap_or_default();
            pill(
                ui,
                &format!("REC {}", format_duration(elapsed)),
                wood::DANGER_INK,
                p.danger_bg,
            );
            waveform_static(ui, p, app.meeting_level, 150.0, 22.0, true);
        } else if app.meeting_transcribing.is_some() {
            pill(ui, "Transcribing meeting…", p.info, p.info_bg);
        } else {
            if primary_button(ui, p, "Record meeting").clicked() {
                if let Err(error) = app.start_meeting_recording() {
                    app.ui.meeting_msg = Some(error);
                }
            }
            if secondary_button(ui, p, "Import audio...").clicked() {
                app.import_audio_as_meeting();
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let selected = usize::from(app.ui.meeting_selected.is_some());
            if let Some(index) =
                wood::draw_segmented_tab_bar(ui, 160.0, &["Options", "Meeting"], selected).clicked
            {
                if index == 0 {
                    app.ui.meeting_selected = None;
                    app.ui.meeting_msg = None;
                }
            }
        });
    });
    if app.meeting_recorder.is_none() && app.meeting_transcribing.is_none() {
        label(
            ui,
            "You (microphone) + Them (WASAPI system audio).",
            11.0,
            p.faint,
            false,
        );
    }
    if let Some(message) = &app.ui.meeting_msg {
        ui.add_space(4.0);
        label(ui, message, 12.0, p.info, false);
    }
    if app.meeting_recorder.is_some() && !app.meeting_live_text.is_empty() {
        ui.add_space(4.0);
        let tail: String = {
            let chars: Vec<char> = app.meeting_live_text.chars().collect();
            chars[chars.len().saturating_sub(240)..].iter().collect()
        };
        recessed_frame(ui, 4, Margin::symmetric(10, 6), |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(format!("LIVE · {tail}"))
                        .font(FontId::new(12.0, FontFamily::Name("serif".into())))
                        .color(p.info),
                )
                .selectable(false)
                .wrap(),
            );
        });
    }
    ui.add_space(8.0);

    // List
    let meetings: Vec<_> = app
        .meetings
        .meetings
        .iter()
        .filter(|m| {
            let q = app.ui.meeting_search.trim().to_lowercase();
            q.is_empty()
                || m.title.to_lowercase().contains(&q)
                || m.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || m.plain_text().to_lowercase().contains(&q)
        })
        .cloned()
        .collect();
    let avail_h = ui.available_height().max(250.0);
    ui.horizontal_top(|ui| {
        let list_w = 290.0;
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(list_w);
                wood::field_label(ui, "Search");
                well_text_input(
                    ui,
                    p,
                    "meetings-search",
                    &mut app.ui.meeting_search,
                    "Search meetings…",
                    list_w - 12.0,
                );
                if app.settings.meetings.tags_enabled {
                    let mut tags: Vec<String> = app
                        .meetings
                        .meetings
                        .iter()
                        .flat_map(|m| m.tags.iter().cloned())
                        .collect();
                    tags.sort_unstable();
                    tags.dedup();
                    if !tags.is_empty() {
                        ui.add_space(4.0);
                        wood::field_label(ui, "Tags");
                        let active = app.ui.meeting_search.trim().to_owned();
                        ui.horizontal_wrapped(|ui| {
                            for tag in tags.into_iter().take(8) {
                                let selected = active.eq_ignore_ascii_case(&tag);
                                if chip(ui, p, &tag, selected).clicked() {
                                    if selected {
                                        app.ui.meeting_search.clear();
                                    } else {
                                        app.ui.meeting_search = tag.clone();
                                    }
                                }
                            }
                        });
                    }
                }
                ui.add_space(8.0);
                ScrollArea::vertical()
                    .id_salt("meetings-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if meetings.is_empty() {
                            label(
                                ui,
                                "No meetings yet. Record one, or read the options on the right.",
                                12.5,
                                p.muted,
                                false,
                            );
                        }
                        for meeting in &meetings {
                            let selected =
                                app.ui.meeting_selected.as_deref() == Some(meeting.id.as_str());
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(list_w - 12.0, 82.0),
                                Sense::click(),
                            );
                            let painter = ui.painter().with_clip_rect(ui.clip_rect());
                            let content = if selected {
                                wood::draw_subtle_nav_active(&painter, rect, 4)
                            } else {
                                if resp.hovered() {
                                    painter.rect_filled(rect, CornerRadius::same(4), p.card_hover);
                                }
                                rect
                            };
                            let pad = 12.0;
                            let text_x = content.left().max(rect.left() + pad);
                            let right = rect.right() - pad;
                            let title = ellipsize(
                                ui,
                                &meeting.title,
                                &semibold(13.0),
                                (right - text_x - 10.0).max(40.0),
                            );
                            painter.text(
                                Pos2::new(text_x, rect.top() + 16.0),
                                Align2::LEFT_CENTER,
                                title,
                                semibold(13.0),
                                p.text,
                            );
                            let date = format_local(meeting.started_at_ms);
                            painter.text(
                                Pos2::new(text_x, rect.top() + 36.0),
                                Align2::LEFT_CENTER,
                                format!("{date} · {}", meeting.duration_label()),
                                FontId::new(11.0, FontFamily::Proportional),
                                p.faint,
                            );
                            let preview: String = meeting.preview(80);
                            let preview = if preview.is_empty() {
                                status_label(meeting.status).to_owned()
                            } else {
                                preview
                            };
                            let preview = ellipsize(
                                ui,
                                &preview,
                                &FontId::new(11.5, FontFamily::Proportional),
                                right - text_x,
                            );
                            painter.text(
                                Pos2::new(text_x, rect.top() + 55.0),
                                Align2::LEFT_CENTER,
                                preview,
                                FontId::new(11.5, FontFamily::Proportional),
                                p.muted,
                            );
                            if !meeting.tags.is_empty() {
                                let tags = meeting
                                    .tags
                                    .iter()
                                    .take(3)
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(" · ");
                                let tags = ellipsize(
                                    ui,
                                    &tags,
                                    &FontId::new(10.5, FontFamily::Proportional),
                                    right - text_x,
                                );
                                painter.text(
                                    Pos2::new(text_x, rect.bottom() - 11.0),
                                    Align2::LEFT_CENTER,
                                    tags,
                                    FontId::new(10.5, FontFamily::Proportional),
                                    p.muted,
                                );
                            }
                            if meeting.status == MeetingStatus::Failed {
                                painter.circle_filled(
                                    Pos2::new(rect.right() - 14.0, rect.top() + 16.0),
                                    3.5,
                                    p.danger,
                                );
                            }
                            if resp.clicked() {
                                app.ui.meeting_selected = Some(meeting.id.clone());
                                app.ui.confirm_delete_meeting = None;
                                app.ui.meeting_msg = None;
                            }
                        }
                        ui.add_space(24.0);
                    });
            },
        );
        ui.add_space(12.0);
        let detail_w = ui.available_width() - 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(detail_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(detail_w);
                match app
                    .ui
                    .meeting_selected
                    .clone()
                    .and_then(|id| app.meetings.get(&id).cloned())
                {
                    Some(meeting) => meeting_detail(app, ui, p, &meeting),
                    None => meeting_options(app, ui, p),
                }
            },
        );
    });
}

fn status_label(status: MeetingStatus) -> &'static str {
    match status {
        MeetingStatus::Recording => "Recording…",
        MeetingStatus::Stopping => "Stopping…",
        MeetingStatus::Transcribing => "Transcribing…",
        MeetingStatus::Finished => "Finished",
        MeetingStatus::Failed => "Transcription failed",
    }
}

fn meeting_options(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("meeting-options").auto_shrink([false, false]).show(ui, |ui| {
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Meeting options", 15.5, p.text, true);
            label(ui, "Pick a meeting on the left to read its transcript, notes and chapters. These defaults apply to new recordings.", 12.0, p.muted, false);
            ui.add_space(8.0);
            let mut changed = false;
            let mut summaries = app.settings.meetings.summaries;
            setting_row(ui, p, "Summaries & titles", "Cloud uses Gemini Flash-Lite to write a title, two-sentence notes and chapters.", |ui| {
                let options = vec![
                    (SummariesMode::Cloud, "Cloud (Gemini)".to_owned()),
                    (SummariesMode::Off, "Off".to_owned()),
                ];
                let text = if summaries == SummariesMode::Cloud { "Cloud (Gemini)" } else { "Off" };
                if let Some(v) = combo_box(ui, p, "meeting-summaries", text, &options, &summaries, 160.0) {
                    if v != summaries {
                        summaries = v;
                        changed = true;
                    }
                }
            });
            if changed {
                app.settings.meetings.summaries = summaries;
                app.save_settings();
            }
            let mut diarization = app.settings.meetings.diarization;
            if setting_toggle(ui, p, "Speaker diarization", "Gemini labels speakers Speaker 1..N (up to 8 speakers, recordings up to 15 minutes). Off labels everything you say as You.", &mut diarization) {
                app.settings.meetings.diarization = diarization;
                app.save_settings();
            }
            let mut speaker_names = app.settings.meetings.speaker_names;
            if setting_toggle(ui, p, "Speaker names", "Use speaker labels from call apps when available (Gemini diarization covers voice labels here).", &mut speaker_names) {
                app.settings.meetings.speaker_names = speaker_names;
                app.save_settings();
            }
            let mut live_chapters = app.settings.meetings.live_chapters;
            if setting_toggle(ui, p, "Chapters", "Heuristic chapters are created locally; Cloud summaries refine them.", &mut live_chapters) {
                app.settings.meetings.live_chapters = live_chapters;
                app.save_settings();
            }
            let mut retention = app.settings.meetings.retention;
            setting_row(ui, p, "Keep finished meetings", "Expired meetings move off disk; exported Markdown is never touched.", |ui| {
                let options = retention_options(true);
                let text = retention_text(retention);
                if let Some(v) = combo_box(ui, p, "meeting-retention", text, &options, &retention, 130.0) {
                    retention = v;
                }
            });
            if retention != app.settings.meetings.retention {
                app.settings.meetings.retention = retention;
                app.save_settings();
            }
            let mut audio_retention = app.settings.meetings.audio_retention;
            setting_row(ui, p, "Keep meeting audio", "Transcripts, notes and Markdown stay even when audio expires.", |ui| {
                let options = audio_retention_options();
                let text = audio_retention.map(retention_text).unwrap_or("Follow meetings");
                if let Some(v) = combo_box(ui, p, "meeting-audio-retention", text, &options, &audio_retention, 150.0) {
                    audio_retention = v;
                }
            });
            if audio_retention != app.settings.meetings.audio_retention {
                app.settings.meetings.audio_retention = audio_retention;
                app.save_settings();
            }
            let mut notes_file = app.settings.meetings.export_notes_file;
            if setting_toggle(ui, p, "Notes as their own file", "Exports write a linked notes file beside the transcript.", &mut notes_file) {
                app.settings.meetings.export_notes_file = notes_file;
                app.save_settings();
            }
            let mut descriptive = app.settings.meetings.export_descriptive_filenames;
            if setting_toggle(ui, p, "Descriptive export filenames", "Include the meeting title in exported Markdown filenames.", &mut descriptive) {
                app.settings.meetings.export_descriptive_filenames = descriptive;
                app.save_settings();
            }
            let mut tags_on = app.settings.meetings.tags_enabled;
            if setting_toggle(ui, p, "Meeting tags", "Add tags to meetings, search by tag, and export them as YAML frontmatter.", &mut tags_on) {
                app.settings.meetings.tags_enabled = tags_on;
                app.settings.labs.meeting_tags = tags_on;
                app.save_settings();
            }
            let mut retranscribe = app.settings.meetings.retranscribe_enabled;
            if setting_toggle(ui, p, "Transcribe again", "Re-run kept meeting audio through Gemini in another language; the previous transcript can be restored.", &mut retranscribe) {
                app.settings.meetings.retranscribe_enabled = retranscribe;
                app.settings.labs.meeting_retranscribe = retranscribe;
                app.save_settings();
            }
            let mut live_transcription = app.settings.meetings.live_transcription;
            if setting_toggle(ui, p, "Live transcription", "Transcribe short chunks during the call and show the running text above the list.", &mut live_transcription) {
                app.settings.meetings.live_transcription = live_transcription;
                app.save_settings();
            }
            let mut stop_on_end = app.settings.meetings.stop_when_call_ends;
            if setting_toggle(ui, p, "Stop when the call ends", "Detect when the call window closes and stop the meeting recording automatically.", &mut stop_on_end) {
                app.settings.meetings.stop_when_call_ends = stop_on_end;
                app.save_settings();
            }
            let mut source_choice = app.settings.labs.meeting_audio_source_choice.clone();
            setting_row(ui, p, "Meeting audio source", "WASAPI loopback captures what your speakers play (Them); the microphone captures You.", |ui| {
                let options = vec![
                    ("all".to_owned(), "Microphone + system".to_owned()),
                    ("microphone".to_owned(), "Microphone only".to_owned()),
                    ("system".to_owned(), "System audio only".to_owned()),
                ];
                let text = options.iter().find(|(v, _)| v == &source_choice).map(|(_, l)| l.clone()).unwrap_or_else(|| "Microphone + system".into());
                if let Some(v) = combo_box(ui, p, "meeting-source", &text, &options, &source_choice, 170.0) {
                    source_choice = v;
                }
            });
            if source_choice != app.settings.labs.meeting_audio_source_choice {
                app.settings.labs.meeting_audio_source_choice = source_choice;
                app.settings.labs.meeting_audio_source = true;
                app.save_settings();
            }
            let mut default_policy = app.settings.meetings.default_policy.clone();
            setting_row(ui, p, "When a call is detected", "Ask shows a banner in Dictate; Always record starts a meeting automatically; Never offer ignores the call.", |ui| {
                let options = vec![
                    ("ask".to_owned(), "Ask".to_owned()),
                    ("always_record".to_owned(), "Always record".to_owned()),
                    ("never_offer".to_owned(), "Never offer".to_owned()),
                ];
                let text = options.iter().find(|(v, _)| v == &default_policy).map(|(_, l)| l.clone()).unwrap_or_else(|| "Ask".into());
                if let Some(v) = combo_box(ui, p, "meeting-policy", &text, &options, &default_policy, 150.0) {
                    default_policy = v;
                }
            });
            if default_policy != app.settings.meetings.default_policy {
                app.settings.meetings.default_policy = default_policy;
                app.save_settings();
            }
            let mut radar = app.settings.labs.meeting_radar;
            if setting_toggle(ui, p, "Meeting radar", "Toast a heads-up when a radar term or vocabulary word is heard in the live transcript.", &mut radar) {
                app.settings.labs.meeting_radar = radar;
                app.save_settings();
            }
            if app.settings.labs.meeting_radar {
                wood::field_label(ui, "Radar terms");
                let mut terms = app.settings.labs.meeting_radar_terms.join(", ");
                let resp = text_input(ui, p, &mut terms, "comma-separated (empty = vocabulary)", ui.available_width() - 220.0);
                if resp.changed() {
                    app.settings.labs.meeting_radar_terms = terms.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
                }
                if resp.lost_focus() {
                    app.save_settings();
                }
            }
            let mut mute_meeting = app.settings.labs.meeting_microphone_mute;
            if setting_toggle(ui, p, "Mute meeting microphone while dictating", "Keeps your dictation out of the meeting recording (the meeting track pauses while you dictate).", &mut mute_meeting) {
                app.settings.labs.meeting_microphone_mute = mute_meeting;
                app.save_settings();
            }
            let mut exclude = app.settings.labs.meeting_exclude_dictation;
            if setting_toggle(ui, p, "Leave dictation out of meetings", "Same mute behaviour, grouped under Hex's meeting-exclude-dictation lab.", &mut exclude) {
                app.settings.labs.meeting_exclude_dictation = exclude;
                app.save_settings();
            }
            ui.add_space(6.0);
            label(ui, "Sources: microphone -> You, system loopback -> Them, merged by time. Call detection is heuristic (process names + call window titles).", 11.0, p.faint, false);
        });
        ui.add_space(24.0);
    });
}

fn setting_toggle(ui: &mut Ui, p: &Palette, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    setting_row(ui, p, title, desc, |ui| {
        if toggle(ui, p, value).changed() {
            changed = true;
        }
    });
    changed
}

fn retention_text(r: Retention) -> &'static str {
    match r {
        Retention::Off => "Off",
        Retention::Day => "24 hours",
        Retention::Week => "7 days",
        Retention::Month => "30 days",
        Retention::Forever => "Forever",
    }
}

fn retention_options(include_off: bool) -> Vec<(Retention, String)> {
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

fn audio_retention_options() -> Vec<(Option<Retention>, String)> {
    let mut out = vec![(None, "Follow meetings".into())];
    out.extend(
        retention_options(false)
            .into_iter()
            .map(|(r, l)| (Some(r), l)),
    );
    out
}

fn meeting_detail(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, meeting: &Meeting) {
    ScrollArea::vertical().id_salt("meeting-detail").auto_shrink([false, false]).show(ui, |ui| {
        // One slab for the whole detail column; Notes, Chapters and Transcript
        // are hairline sections inside it, not cards in cards.
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, &meeting.title, 19.0, p.text, true);
                    label(ui, format!("{}  ·  {}  ·  {} turns", format_local(meeting.started_at_ms), meeting.duration_label(), meeting.segments.len()), 11.5, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_button(ui, p, "Delete…").clicked() {
                        app.ui.confirm_delete_meeting = Some(meeting.id.clone());
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(provider) = &meeting.provider {
                    label(ui, provider, 11.0, p.muted, false);
                    if let Some(model) = &meeting.model {
                        label(ui, format!("/ {model}"), 11.0, p.faint, false);
                    }
                    label(ui, "·", 11.0, p.faint, false);
                }
                let status_color = match meeting.status {
                    MeetingStatus::Failed => p.danger,
                    MeetingStatus::Finished => p.success,
                    _ => p.info,
                };
                // The dot stays a lamp; failed-status words use readable rose.
                let status_ink = if meeting.status == MeetingStatus::Failed {
                    wood::DANGER_INK
                } else {
                    status_color
                };
                let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.0, status_color);
                label(ui, status_label(meeting.status), 11.0, status_ink, false);
                if meeting.audio_retained {
                    label(ui, "· audio kept", 11.0, p.faint, false);
                }
                if !meeting.tags.is_empty() {
                    label(ui, format!("· {} tags", meeting.tags.len()), 11.0, p.faint, false);
                }
            });
            if let Some(error) = &meeting.error {
                ui.add_space(4.0);
                label(ui, format!("Last attempt failed: {error}"), 12.0, wood::DANGER_INK, false);
            }
            ui.add_space(4.0);
            wood::hairline_row(ui);

            // Tags editor with a visible label for the input.
            if app.settings.meetings.tags_enabled {
                wood::field_label(ui, "Tags");
                ui.horizontal_wrapped(|ui| {
                    let mut remove_tag: Option<String> = None;
                    for tag in &meeting.tags {
                        let text = format!("{tag}  x");
                        if pill(ui, &text, p.info, p.info_bg).interact(Sense::click()).clicked() {
                            remove_tag = Some(tag.clone());
                        }
                    }
                    if let Some(tag) = remove_tag {
                        let mut updated = meeting.clone();
                        updated.tags.retain(|t| t != &tag);
                        let _ = app.meetings.upsert(updated);
                    }
                    well_text_input(ui, p, "meeting-tag", &mut app.ui.meeting_tag_input, "Add a tag…", 150.0);
                    if ghost_button(ui, p, "Add").clicked() {
                        let tag = app.ui.meeting_tag_input.trim().to_owned();
                        if !tag.is_empty() {
                            let mut updated = meeting.clone();
                            if !updated.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                                updated.tags.push(tag);
                            }
                            let _ = app.meetings.upsert(updated);
                            app.ui.meeting_tag_input.clear();
                        }
                    }
                });
                ui.add_space(4.0);
            }

            // Actions: wood keys; the language control reads as a dropdown.
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, p, "Export Markdown").clicked() {
                    app.export_meeting(&meeting.id);
                }
                if secondary_button(ui, p, "Copy Markdown").clicked() {
                    let md = to_markdown(meeting, app.settings.meetings.tags_enabled, None);
                    let _ = crate::platform::set_clipboard_text(&md);
                    app.toast("Meeting Markdown copied.");
                }
                if meeting.audio_path(&app.meetings.dir).is_some() && app.settings.meetings.retranscribe_enabled {
                    ui.add_space(8.0);
                    let options = language_options();
                    let current = app.ui.meeting_retranscribe_lang.clone();
                    let selected_text = if current.is_empty() {
                        "Language (auto)".to_owned()
                    } else {
                        options.iter().find(|(v, _)| v.eq_ignore_ascii_case(&current)).map(|(_, l)| l.clone()).unwrap_or_else(|| current.clone())
                    };
                    if let Some(chosen) = combo_box(ui, p, "meeting-retranscribe-lang", &selected_text, &options, &current, 150.0) {
                        app.ui.meeting_retranscribe_lang = chosen;
                    }
                    if secondary_button(ui, p, "Transcribe again").clicked() {
                        app.retranscribe_meeting(&meeting.id, app.ui.meeting_retranscribe_lang.clone());
                    }
                }
                if meeting.previous.is_some()
                    && secondary_button(ui, p, "Restore previous").clicked()
                {
                    app.restore_meeting_transcript(&meeting.id);
                }
            });
            if let Some(confirm) = app.ui.confirm_delete_meeting.clone() {
                if confirm == meeting.id {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            label(ui, "Delete this meeting?", 13.5, p.text, true);
                            label(ui, "Its folder, audio and exported Markdown are removed. This cannot be undone.", 11.5, p.muted, false);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, p, "Delete").clicked() {
                                match app.meetings.delete(&meeting.id) {
                                    Ok(_) => {
                                        app.ui.meeting_selected = app.meetings.meetings.first().map(|m| m.id.clone());
                                        app.ui.meeting_msg = Some("Meeting deleted.".into());
                                    }
                                    Err(error) => app.ui.meeting_msg = Some(format!("Delete failed: {error}")),
                                }
                                app.ui.confirm_delete_meeting = None;
                            }
                            if secondary_button(ui, p, "Keep").clicked() {
                                app.ui.confirm_delete_meeting = None;
                            }
                        });
                    });
                }
            }
            if meeting.status == MeetingStatus::Transcribing || meeting.status == MeetingStatus::Recording {
                ui.add_space(6.0);
                label(ui, if meeting.status == MeetingStatus::Recording { "Recording in progress — stop it from the top bar when the call ends." } else { "Transcribing with Gemini… the transcript and notes will appear here when ready." }, 12.0, p.info, false);
            }

            if meeting.notes.is_some() || meeting.summary.is_some() {
                wood::hairline_row(ui);
                label(ui, "Notes", 15.0, p.text, true);
                ui.add_space(2.0);
                let notes = meeting.notes.clone().or_else(|| meeting.summary.clone()).unwrap_or_default();
                ui.scope(|ui| {
                    ui.set_max_width(TRANSCRIPT_MEASURE.min(ui.available_width()));
                    ui.add(
                        egui::Label::new(
                            RichText::new(notes)
                                .size(13.5)
                                .line_height(Some(20.0))
                                .color(p.text),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
            }
            if !meeting.chapters.is_empty() {
                wood::hairline_row(ui);
                label(ui, "Chapters", 15.0, p.text, true);
                ui.add_space(2.0);
                for chapter in &meeting.chapters {
                    ui.horizontal(|ui| {
                        keycap(ui, p, &format_clock(chapter.start_ms));
                        ui.vertical(|ui| {
                            ui.set_max_width(TRANSCRIPT_MEASURE.min(ui.available_width()));
                            label(ui, &chapter.title, 13.0, p.text, true);
                            if !chapter.summary.is_empty() {
                                label(ui, &chapter.summary, 11.5, p.muted, false);
                            }
                        });
                    });
                    ui.add_space(2.0);
                }
            }
            wood::hairline_row(ui);
            ui.horizontal(|ui| {
                label(ui, "Transcript", 15.0, p.text, true);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label(ui, format!("{} turns", meeting.segments.len()), 11.0, p.faint, false);
                });
            });
            ui.add_space(4.0);
            if meeting.segments.is_empty() {
                label(ui, "No transcript turns yet.", 12.5, p.muted, false);
            }
            for segment in &meeting.segments {
                speaker_turn(
                    ui,
                    p,
                    &segment.speaker,
                    &format_clock(segment.start_ms),
                    &segment.text,
                );
                ui.add_space(8.0);
            }
        });
        ui.add_space(24.0);
    });
}

/// One speaker turn: 2px speaker-coloured accent line, name/time header and
/// body text at a transcript measure. No bordered well per turn.
fn speaker_turn(ui: &mut Ui, p: &Palette, speaker: &str, time: &str, text: &str) {
    let start = ui.cursor().min;
    let color = speaker_color(p, speaker);
    ui.horizontal_top(|ui| {
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                label(ui, speaker, 11.5, color, true);
                label(ui, time, 10.5, p.faint, false);
            });
            ui.set_max_width(TRANSCRIPT_MEASURE.min(ui.available_width()));
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .size(13.5)
                        .line_height(Some(20.0))
                        .color(p.text),
                )
                .wrap()
                .selectable(true),
            );
        });
    });
    let end = ui.cursor().min;
    let bottom = (end.y - 7.0).max(start.y + 1.0);
    ui.painter().line_segment(
        [
            Pos2::new(start.x + 1.0, start.y + 1.0),
            Pos2::new(start.x + 1.0, bottom),
        ],
        Stroke::new(2.0_f32, color.gamma_multiply(0.7)),
    );
}

fn speaker_color(p: &Palette, speaker: &str) -> Color32 {
    let n: u32 = speaker
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    match (n + speaker.len() as u32) % 5 {
        0 => p.accent,
        1 => p.info,
        2 => p.success,
        3 => p.warn,
        _ => wood::INK_MUTED,
    }
}

// ---------------------------------------------------------------------------
// Capture pane

fn pane_capture(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("capture-scroll").auto_shrink([false, false]).show(ui, |ui| {
        tinted_card(ui, p, p.info_bg, p.info.gamma_multiply(0.35), |ui| {
            label(ui, "Screenshots on Windows", 14.0, p.text, true);
            ui.add_space(2.0);
            prose(ui, "Full-screen stills with an optional countdown, clipboard copy, copy-only mode and a local history. Press the shortcut from any app, or use Take screenshot now.", 12.0, p.muted);
        });
        ui.add_space(12.0);
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Screenshot", 15.0, p.text, true);
            ui.add_space(6.0);
            ui.scope(|ui| {
                clamp_width(ui, 840.0);
                let mut enabled = app.settings.capture.enabled;
                if setting_toggle(ui, p, "Enable screenshots", "Press the Capture shortcut from any app to save a PNG and copy it to the clipboard.", &mut enabled) {
                    app.settings.capture.enabled = enabled;
                    app.save_settings();
                }
                setting_row(ui, p, "Capture shortcut", &format!("Also F9 by default. Current: {}", app.settings.capture.hotkey), |ui| {
                    let capturing = app.ui.capture_target == Some(CaptureTarget::Capture);
                    if secondary_button(ui, p, if capturing { "Press keys… (Esc cancels)" } else { "Change shortcut" }).clicked() {
                        app.ui.capture_target = Some(CaptureTarget::Capture);
                    }
                });
                let mut copy = app.settings.capture.copy_to_clipboard;
                if setting_toggle(ui, p, "Copy to clipboard", "Places the captured image on the clipboard as PNG-compatible bitmap data.", &mut copy) {
                    app.settings.capture.copy_to_clipboard = copy;
                    app.save_settings();
                }
                let mut copy_only = app.settings.capture.copy_only;
                if setting_toggle(ui, p, "Copy only (no file)", "Put the screenshot straight on the clipboard without writing a PNG or adding it to history.", &mut copy_only) {
                    app.settings.capture.copy_only = copy_only;
                    app.save_settings();
                }
                let mut timer = app.settings.capture.timer_seconds;
                setting_row(ui, p, "Countdown timer", "Wait before capturing so you can arrange windows or open a menu.", |ui| {
                    let options = vec![
                        (0u64, "No delay".to_owned()),
                        (2, "2 seconds".to_owned()),
                        (3, "3 seconds".to_owned()),
                        (5, "5 seconds".to_owned()),
                        (10, "10 seconds".to_owned()),
                    ];
                    let text = options.iter().find(|(v, _)| *v == timer).map(|(_, l)| l.clone()).unwrap_or_else(|| "No delay".into());
                    if let Some(v) = combo_box(ui, p, "capture-timer", &text, &options, &timer, 130.0) {
                        timer = v;
                    }
                });
                if timer != app.settings.capture.timer_seconds {
                    app.settings.capture.timer_seconds = timer;
                    app.save_settings();
                }
                let mut history_on = app.settings.capture.history_enabled;
                if setting_toggle(ui, p, "Screenshot history", "List recent captures in Capture for quick access.", &mut history_on) {
                    app.settings.capture.history_enabled = history_on;
                    app.save_settings();
                }
                label(ui, "Save folder", 12.5, p.text, true);
                let mut folder = app.settings.capture.folder.clone().unwrap_or_default();
                if text_input(ui, p, &mut folder, default_capture_folder(app).to_string_lossy().as_ref(), ui.available_width() - 24.0).changed() {
                    app.settings.capture.folder = if folder.trim().is_empty() { None } else { Some(folder.trim().to_owned()) };
                    app.save_settings();
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, p, "Take screenshot now").clicked() {
                        app.take_screenshot();
                    }
                    if secondary_button(ui, p, "Open folder").clicked() {
                        let _ = std::fs::create_dir_all(default_capture_folder(app));
                        let _ = open::that(default_capture_folder(app));
                    }
                    if let Some(latest) = &app.ui.screenshot_latest {
                        if ghost_button(ui, p, "Open latest").clicked() {
                            let _ = open::that(latest);
                        }
                    }
                });
            });
            if let Some(message) = &app.ui.capture_msg {
                ui.add_space(6.0);
                label(ui, message, 12.0, p.info, false);
            }
        });
        if app.settings.capture.history_enabled {
            let folder = default_capture_folder(app);
            let mut shots: Vec<(std::path::PathBuf, u64)> = std::fs::read_dir(&folder)
                .map(|entries| {
                    entries
                        .flatten()
                        .filter_map(|e| {
                            let path = e.path();
                            let is_png = path
                                .extension()
                                .map(|x| x.to_string_lossy().eq_ignore_ascii_case("png"))
                                .unwrap_or(false);
                            if !is_png {
                                return None;
                            }
                            let modified = e
                                .metadata()
                                .ok()
                                .and_then(|m| m.modified().ok())
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            Some((path, modified))
                        })
                        .collect()
                })
                .unwrap_or_default();
            shots.sort_by_key(|b| std::cmp::Reverse(b.1));
            ui.add_space(12.0);
            card(ui, p, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    label(ui, "Recent captures", 15.0, p.text, true);
                    pill(ui, &format!("{} kept", shots.len()), p.muted, p.input);
                });
                ui.add_space(4.0);
                if shots.is_empty() {
                    label(ui, "No captures yet. Press F9 or Take screenshot now.", 12.0, p.muted, false);
                }
                ui.scope(|ui| {
                    clamp_width(ui, 840.0);
                    for (path, _) in shots.iter().take(8) {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        ui.horizontal(|ui| {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 90.0, 28.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(2), p.card_hover);
                            }
                            let name_font = FontId::new(12.0, FontFamily::Monospace);
                            let name = ellipsize(ui, &name, &name_font, (rect.width() - 16.0).max(30.0));
                            ui.painter().text(
                                Pos2::new(rect.left() + 8.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                name,
                                name_font,
                                p.text,
                            );
                            if resp.clicked() {
                                let _ = open::that(path);
                            }
                            if ghost_button(ui, p, "Open").clicked() {
                                let _ = open::that(path);
                            }
                        });
                        wood::hairline_row(ui);
                    }
                });
            });
        }
        ui.add_space(12.0);
        // Parity detail is reference material: a quiet disclosure, closed by
        // default, instead of a DONE/TODO card in the workspace.
        egui::CollapsingHeader::new(RichText::new("What Capture covers").size(12.5).color(p.muted))
            .default_open(false)
            .show(ui, |ui| {
                ui.scope(|ui| {
                    clamp_width(ui, 720.0);
                    label(ui, "Full-screen stills, clipboard copy, countdown, copy-only and recent history work. Area/window picking, screen recording and annotation do not yet.", 11.5, p.muted, false);
                    ui.add_space(4.0);
                    for (title, state) in [
                        ("Global shortcut opens a capture", "Done · F9 (configurable)"),
                        ("Still screenshot saved to folder", "Done · Windows GDI, PNG"),
                        ("Screenshot copied to clipboard", "Done · toggled above"),
                        ("Countdown timer + copy-only", "Done · see above"),
                        ("Screenshot history / quick access", "Done · recent captures"),
                        ("Area / window picker", "Todo"),
                        ("Screen recording with video + mic", "Todo"),
                        ("Annotate drawing, narration & contact sheet", "Todo"),
                        ("Route captures to OpenCode sessions", "N/A — no OpenCode dependency"),
                    ] {
                        label(ui, format!("{title} — {state}"), 11.0, p.faint, false);
                    }
                });
            });
        ui.add_space(24.0);
    });
}

fn default_capture_folder(app: &BerlivoApp) -> std::path::PathBuf {
    app.settings
        .capture
        .folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| app.paths.captures_dir.join("screenshots"))
}

// ---------------------------------------------------------------------------
// Models & APIs pane

fn pane_models(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    if app.ui.providers.remote_models.is_empty() {
        app.load_remote_models_cache();
    }
    ScrollArea::vertical().id_salt("models-scroll").auto_shrink([false, false]).show(ui, |ui| {
        let secrets = app.secrets_store.load();
        // Provider cards
        ui.columns(2, |cols| {
            provider_card(app, &mut cols[0], p, ProviderId::Groq, &secrets);
            provider_card(app, &mut cols[1], p, ProviderId::Gemini, &secrets);
        });
        ui.add_space(12.0);

        // Speech model & routing
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, "Speech model & routing", 15.5, p.text, true);
                    label(ui, "Pick the model Berlivo tries first. The fallback chain is used when a provider fails, is rate-limited, or lacks a key.", 12.0, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.ui.providers.refreshing {
                        label(ui, "Working…", 12.0, p.info, false);
                    } else if secondary_button(ui, p, "Refresh live model lists").clicked() {
                        app.spawn_models_refresh();
                    }
                });
            });
            if let Some(message) = &app.ui.providers.message {
                ui.add_space(2.0);
                label(ui, message, 12.0, p.info, false);
            }
            ui.add_space(8.0);
            let selected = app.effective_model();
            let selected_label = catalog_model(selected.provider.clone(), &selected.model)
                .map(|m| m.name)
                .unwrap_or_else(|| {
                    format!("{}/{}", selected.provider.as_str(), selected.model)
                });
            let mut catalog = speech_catalog();
            if app.settings.labs.picker_sort_filter {
                let query = app.ui.models_query.trim().to_lowercase();
                if !query.is_empty() {
                    catalog.retain(|m| {
                        m.name.to_lowercase().contains(&query)
                            || m.id.to_lowercase().contains(&query)
                            || m.description.to_lowercase().contains(&query)
                            || m.provider.as_str().contains(&query)
                            || m.speed_label.to_lowercase().contains(&query)
                            || m.quality_label.to_lowercase().contains(&query)
                    });
                }
                if app.ui.models_sort_az {
                    catalog.sort_by_key(|m| m.name.to_lowercase());
                }
                ui.add_space(6.0);
                wood::field_label(ui, "Filter models");
                ui.horizontal(|ui| {
                    text_input(ui, p, &mut app.ui.models_query, "Filter models by name, provider or trait...", 260.0);
                    let sort_text = if app.ui.models_sort_az { "Sort: A-Z" } else { "Sort: Recommended" };
                    if chip(ui, p, sort_text, app.ui.models_sort_az).clicked() {
                        app.ui.models_sort_az = !app.ui.models_sort_az;
                    }
                    if !app.ui.models_query.is_empty() && ghost_button(ui, p, "Clear").clicked() {
                        app.ui.models_query.clear();
                    }
                });
                if catalog.is_empty() {
                    label(ui, "No models match this filter.", 12.0, p.muted, false);
                }
            }
            ui.scope(|ui| {
                clamp_width(ui, 880.0);
                let gap = 10.0;
                let card_w = ((ui.available_width() - gap) / 2.0).max(180.0);
                for pair in catalog.chunks(2) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for model in pair {
                            let active =
                                selected.provider == model.provider && selected.model == model.id;
                            ui.scope(|ui| {
                                ui.set_min_width(card_w);
                                ui.set_max_width(card_w);
                                speech_model_card(ui, p, app, model, active, card_w);
                            });
                        }
                    });
                    ui.add_space(8.0);
                }
            });
            ui.add_space(4.0);
            let mut smart = app.settings.routing.smart_code_switch;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, "Smart code-switching (recommended)", 13.0, p.text, false);
                    ui.add_space(2.0);
                    ui.scope(|ui| {
                        // ~60-72ch at 11.5px, matching the DESIGN measure.
                        clamp_width(ui, 520.0);
                        label(
                            ui,
                            format!(
                                "Your pick: {}. With Language = Auto, Berlivo tries Gemini Transcribe 1 first (A/B testing on mixed Indonesian/English showed it far more accurate than Whisper), then falls back to your pick. Explicit languages and English go to your pick first; the other provider is the fallback either way.",
                                selected_label
                            ),
                            11.5,
                            wood::INK_MUTED,
                            false,
                        );
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if toggle(ui, p, &mut smart).changed() {
                        app.settings.routing.smart_code_switch = smart;
                        app.save_settings();
                    }
                });
            });
            ui.add_space(8.0);
            label(ui, "Fallback chain (after the first provider)", 12.0, p.muted, false);
            ui.add_space(2.0);
            let chain = app.settings.routing.chain.clone();
            let row_count = chain.len();
            for (index, provider) in chain.iter().enumerate() {
                ui.horizontal(|ui| {
                    pill(ui, &format!("{}", index + 1), p.muted, p.input);
                    let model = app.settings.harness_policy().model_for(provider);
                    let name = catalog_model(provider.clone(), &model).map(|m| m.name).unwrap_or(model);
                    label(ui, format!("{} · {}", provider.display_name(), name), 13.0, p.text, false);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if index + 1 < row_count && ghost_button(ui, p, "↓").clicked() {
                            app.settings.routing.chain.swap(index, index + 1);
                            app.save_settings();
                        }
                        if index > 0 && ghost_button(ui, p, "↑").clicked() {
                            app.settings.routing.chain.swap(index, index - 1);
                            app.save_settings();
                        }
                    });
                });
            }
            ui.add_space(6.0);
            let mut cleanup = app.settings.output.cleanup_model.clone().unwrap_or_default();
            let mut rewrite = app.settings.output.rewrite_model.clone().unwrap_or_default();
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    label(ui, "Cleanup model (cloud cleanup lab)", 12.0, p.muted, false);
                    let width = ui.available_width() - 16.0;
                    if text_input(ui, p, &mut cleanup, &format!("gemini/{DEFAULT_GEMINI_LLM}"), width).changed() {
                        app.settings.output.cleanup_model = if cleanup.trim().is_empty() { None } else { Some(cleanup.trim().to_owned()) };
                        app.save_settings();
                    }
                });
                cols[1].vertical(|ui| {
                    label(ui, "Rewrite model (Modes default)", 12.0, p.muted, false);
                    let width = ui.available_width() - 16.0;
                    if text_input(ui, p, &mut rewrite, &format!("gemini/{DEFAULT_GEMINI_LLM}"), width).changed() {
                        app.settings.output.rewrite_model = if rewrite.trim().is_empty() { None } else { Some(rewrite.trim().to_owned()) };
                        app.save_settings();
                    }
                });
            });
            let _ = rewrite;
            label(ui, format!("Fallback text model: Groq {} · Gemini {}", DEFAULT_GROQ_LLM, DEFAULT_GEMINI_LLM), 11.0, p.faint, false);
        });
        ui.add_space(12.0);

        // Quota
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, "Quota & rate limits", 15.5, p.text, true);
                    label(ui, "Groq returns live x-ratelimit headers. Gemini publishes no per-key quota headers, so Berlivo estimates from its free-tier table and locally logged requests.", 12.0, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Secondary: the speech-model picker owns this view's
                    // primary action context.
                    if secondary_button(ui, p, "Refresh quota").clicked() {
                        app.spawn_quota_refresh();
                    }
                });
            });
            if app.ui.providers.refreshing {
                ui.add_space(4.0);
                label(ui, "Checking providers…", 12.0, p.info, false);
            }
            ui.add_space(8.0);
            if app.ui.quota_detail.is_empty() && app.ui.quota_snapshots.is_empty() {
                label(ui, "No quota data yet. Press Refresh quota. Groq uses a quiet 1.2 s tone probe (one request, about 1.2 audio seconds) to read live headers; Gemini validates the key through the models endpoint.", 12.0, p.muted, false);
            }
            for report in &app.ui.quota_detail {
                if !report.detail.is_empty() {
                    label(ui, format!("{}: {}", report.provider.display_name(), report.detail), 11.5, if report.key_ok { p.muted } else { wood::DANGER_INK }, false);
                }
            }
            let mut quota_seam: Option<Rect> = None;
            ui.columns(2, |cols| {
                for (col_index, provider) in ProviderId::BUILTIN.iter().enumerate() {
                    let col = &mut cols[col_index];
                    let snapshot = app.harness.snapshot_for(provider);
                    let heading = provider.display_name();
                    label(col, heading, 14.0, p.text, true);
                    match snapshot {
                        Some(snapshot) => {
                            let (source_text, color) = match snapshot.source {
                                QuotaSource::Headers => ("live headers", p.success),
                                QuotaSource::LocalEstimate => ("estimated from published free tier + local log", p.info),
                                QuotaSource::RateLimited => ("rate limited", p.danger),
                                QuotaSource::Unavailable => ("unavailable", p.faint),
                            };
                            col.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.0, color);
                                label(ui, source_text, 10.5, p.muted, false);
                            });
                            for window in &snapshot.windows {
                                let limit = window.limit.unwrap_or(0.0);
                                let remaining = window.remaining.unwrap_or(0.0);
                                let frac = if limit > 0.0 { (remaining / limit).clamp(0.0, 1.0) as f32 } else { 0.0 };
                                col.add_space(2.0);
                                col.horizontal(|ui| {
                                    label(ui, &window.name, 12.0, p.muted, false);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        label(ui, format!("{:.0} / {:.0} {}", remaining, limit, window.unit), 12.0, p.text, true);
                                    });
                                });
                                progress_bar(col, p, frac, if frac < 0.2 { p.danger } else if window.estimated { p.info } else { p.success });
                                if let Some(reset) = &window.reset {
                                    label(col, format!("reset {reset}"), 10.5, p.faint, false);
                                }
                                col.add_space(4.0);
                            }
                            label(col, &snapshot.note, 11.0, p.faint, false);
                        }
                        None => {
                            label(col, "No snapshot yet. Press Refresh quota.", 11.5, p.faint, false);
                        }
                    }
                    col.add_space(8.0);
                    if col_index == 0 {
                        quota_seam = Some(col.min_rect());
                    }
                }
            });
            if let Some(rect) = quota_seam {
                // Hairline between the provider columns, per DESIGN.md §8.
                let x = rect.right() + 5.0;
                ui.painter().line_segment(
                    [
                        Pos2::new(x, rect.top() + 2.0),
                        Pos2::new(x, rect.bottom() - 2.0),
                    ],
                    Stroke::new(1.0_f32, wood::BRASS_MID.gamma_multiply(0.18)),
                );
            }
        });
        ui.add_space(28.0);
    });
}

/// One speech-model choice in the 2-column picker: content-sized, clipped to
/// its own column, and only the active card wears the warm brass rim.
fn speech_model_card(
    ui: &mut Ui,
    p: &Palette,
    app: &mut BerlivoApp,
    model: &SpeechModelInfo,
    active: bool,
    width: f32,
) {
    let inner_w = (width - 24.0).max(80.0);
    let frame = Frame::new()
        .fill(if active { p.accent_soft } else { p.input })
        .stroke(Stroke::new(
            if active { 2.0_f32 } else { 1.0_f32 },
            if active { p.accent } else { p.border_soft },
        ))
        .corner_radius(4)
        .inner_margin(Margin::same(12));
    let resp = frame
        .show(ui, |ui| {
            ui.set_max_width(inner_w);
            ui.set_min_width(inner_w);
            // Clipping is the guarantee: a long provider description wraps
            // inside this card and can never paint over the next column.
            let clip = ui.clip_rect().intersect(ui.max_rect());
            ui.set_clip_rect(clip);
            ui.horizontal(|ui| {
                label(
                    ui,
                    model.provider.display_name(),
                    10.5,
                    if active { p.accent } else { p.muted },
                    true,
                );
                label(ui, &model.quality_label, 10.5, p.faint, false);
                if app.settings.labs.benchmark_details {
                    label(ui, "·", 10.5, p.faint, false);
                    label(ui, &model.speed_label, 10.5, p.faint, false);
                }
            });
            ui.add_space(2.0);
            label(ui, &model.name, 14.0, p.text, true);
            ui.add_space(1.0);
            label(ui, &model.description, 11.5, p.muted, false);
            ui.add_space(6.0);
            let mut capabilities: Vec<&str> = Vec::new();
            if model.supports_code_switching {
                capabilities.push("Code-switching");
            }
            if model.supports_diarization {
                capabilities.push("Diarization");
            }
            if model.supports_vocabulary {
                capabilities.push("Vocabulary");
            }
            if !capabilities.is_empty() {
                // Quiet inline marks, not a colored pill wall.
                label(ui, capabilities.join(" · "), 10.5, p.faint, false);
            }
            if app.settings.labs.benchmark_details {
                ui.add_space(2.0);
                label(ui, &model.context_note, 10.5, p.faint, false);
            }
        })
        .response
        .interact(Sense::click());
    if resp.clicked() && !active {
        app.settings.general.speech_model = model.key();
        app.model_switched = false;
        app.save_settings();
        app.toast(format!("Speech model set to {}", model.name));
    }
}

/// Quiet provider key state: an outlined tag with a lamp dot and readable
/// copy, never a filled green pill.
fn key_status(ui: &mut Ui, p: &Palette, configured: bool, masked: &str, max_w: f32) {
    let max_w = max_w.min(ui.available_width());
    let font = FontId::new(10.5, FontFamily::Proportional);
    let full = if configured {
        format!("Key set · {masked}")
    } else {
        "No key".to_owned()
    };
    let text = ellipsize(ui, &full, &font, (max_w - 24.0).max(30.0));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(max_w, 20.0), Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(rect, CornerRadius::same(4), p.input);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, p.border_soft),
        egui::StrokeKind::Inside,
    );
    let dot = Pos2::new(rect.left() + 9.0, rect.center().y);
    if configured {
        painter.circle_filled(dot, 5.0, p.success_bg);
    }
    painter.circle_filled(dot, 2.8, if configured { p.success } else { p.warn });
    painter.text(
        Pos2::new(rect.left() + 16.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        p.muted,
    );
}

fn provider_card(
    app: &mut BerlivoApp,
    ui: &mut Ui,
    p: &Palette,
    provider: ProviderId,
    secrets: &Secrets,
) {
    let key = provider.as_str().to_owned();
    let status = secrets.status(provider.clone());
    let title = provider.display_name();
    let settings_enabled = match provider {
        ProviderId::Groq => app.settings.providers.groq.enabled,
        ProviderId::Gemini => app.settings.providers.gemini.enabled,
        ProviderId::Custom(_) => false,
    };
    let (base_url, speech_model, llm_model) = match provider {
        ProviderId::Groq => (
            app.settings.providers.groq.base_url.clone(),
            app.settings.providers.groq.default_speech_model.clone(),
            app.settings.providers.groq.default_llm_model.clone(),
        ),
        ProviderId::Gemini => (
            app.settings.providers.gemini.base_url.clone(),
            app.settings.providers.gemini.default_speech_model.clone(),
            app.settings.providers.gemini.default_llm_model.clone(),
        ),
        ProviderId::Custom(_) => (String::new(), String::new(), String::new()),
    };
    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        // Header: provider name, quiet key state, enable switch.
        ui.horizontal(|ui| {
            label(ui, title, 15.0, p.text, true);
            let badge_w = (ui.available_width() - 56.0).max(70.0);
            key_status(ui, p, status.configured, &status.masked, badge_w);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut enabled = settings_enabled;
                let response = toggle(ui, p, &mut enabled).on_hover_text(if settings_enabled {
                    "Enabled"
                } else {
                    "Disabled"
                });
                if response.changed() {
                    match provider {
                        ProviderId::Groq => app.settings.providers.groq.enabled = enabled,
                        ProviderId::Gemini => app.settings.providers.gemini.enabled = enabled,
                        ProviderId::Custom(_) => {}
                    }
                    app.save_settings();
                }
            });
        });
        ui.add_space(8.0);
        // Key first: Save/Remove stay with the field they act on.
        wood::field_label(ui, "API key");
        ui.horizontal(|ui| {
            // The input well adds 20px of horizontal padding, plus Show.
            let input_w = (ui.available_width() - 80.0).max(120.0);
            let input = app.ui.providers.key_inputs.entry(key.clone()).or_default();
            let show = app
                .ui
                .providers
                .show_key
                .get(&key)
                .copied()
                .unwrap_or(false);
            password_input(
                ui,
                p,
                input,
                if provider == ProviderId::Groq {
                    "gsk_…"
                } else {
                    "AIza…"
                },
                input_w,
                show,
            );
            if ghost_button(ui, p, if show { "Hide" } else { "Show" }).clicked() {
                let entry = app
                    .ui
                    .providers
                    .show_key
                    .entry(key.clone())
                    .or_insert(false);
                *entry = !*entry;
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let value = app
                .ui
                .providers
                .key_inputs
                .get(&key)
                .cloned()
                .unwrap_or_default();
            let save_enabled = !value.trim().is_empty();
            // One solid-brass CTA per view: Gemini (the primary / Auto-first
            // provider) keeps the brass Save key; every other provider saves
            // with a secondary wood key, keeping the same disabled-on-empty
            // behavior and click semantics.
            let save_clicked = if provider == ProviderId::Gemini {
                primary_enabled(ui, p, "Save key", save_enabled).clicked()
            } else {
                transport_button(ui, p, "Save key", save_enabled, ButtonTone::Secondary).clicked()
            };
            if save_clicked {
                let mut updated = app.secrets_store.load();
                updated.set_key(provider.clone(), Some(value.trim()));
                app.save_secrets(&updated);
                app.ui
                    .providers
                    .key_inputs
                    .insert(key.clone(), String::new());
                app.ui.providers.key_message = Some(format!(
                    "{title} key saved encrypted for this Windows user."
                ));
            }
            if status.configured && ghost_button(ui, p, "Remove key").clicked() {
                let mut updated = app.secrets_store.load();
                updated.set_key(provider.clone(), None);
                app.save_secrets(&updated);
                app.ui.providers.key_message = Some(format!("{title} key removed."));
            }
        });
        if let Some(message) = &app.ui.providers.key_message {
            ui.add_space(2.0);
            label(ui, message, 11.5, p.info, false);
        }
        ui.add_space(6.0);
        wood::hairline_row(ui);
        // Endpoint and models below the key, saved together.
        wood::field_label(ui, "Base URL");
        let mut base = base_url;
        let mut speech = speech_model;
        let mut llm = llm_model;
        if text_input(ui, p, &mut base, "https://…", ui.available_width() - 24.0).changed() {
            match provider {
                ProviderId::Groq => app.settings.providers.groq.base_url = base,
                ProviderId::Gemini => app.settings.providers.gemini.base_url = base,
                ProviderId::Custom(_) => {}
            }
        }
        ui.add_space(6.0);
        wood::field_label(ui, "Fallback speech model");
        if text_input(ui, p, &mut speech, "model id", ui.available_width() - 24.0).changed() {
            match provider {
                ProviderId::Groq => app.settings.providers.groq.default_speech_model = speech,
                ProviderId::Gemini => app.settings.providers.gemini.default_speech_model = speech,
                ProviderId::Custom(_) => {}
            }
        }
        ui.add_space(6.0);
        wood::field_label(ui, "Text model");
        if text_input(ui, p, &mut llm, "model id", ui.available_width() - 24.0).changed() {
            match provider {
                ProviderId::Groq => app.settings.providers.groq.default_llm_model = llm,
                ProviderId::Gemini => app.settings.providers.gemini.default_llm_model = llm,
                ProviderId::Custom(_) => {}
            }
        }
        ui.add_space(8.0);
        if secondary_button(ui, p, "Save endpoint & models").clicked() {
            app.save_settings();
            app.ui.providers.key_message = Some("Provider settings saved.".into());
        }
        if let Some(models) = app.ui.providers.remote_models.get(&key).cloned() {
            ui.add_space(8.0);
            wood::hairline_row(ui);
            label(
                ui,
                format!("Live models visible to this key ({})", models.len()),
                11.5,
                p.muted,
                false,
            );
            ui.horizontal_wrapped(|ui| {
                for model in models.iter().filter(|m| m.kind == "speech").take(8) {
                    let key_full = format!("{}/{}", provider.as_str(), model.id);
                    let selected = app.settings.general.speech_model == key_full;
                    if chip(ui, p, &model.display_name, selected).clicked() && !selected {
                        app.settings.general.speech_model = key_full;
                        app.model_switched = false;
                        app.save_settings();
                    }
                }
            });
        } else {
            ui.add_space(6.0);
            label(
                ui,
                "Press Refresh live model lists to see what this key can call.",
                11.0,
                p.faint,
                false,
            );
        }
    });
}

fn progress_bar(ui: &mut Ui, p: &Palette, fraction: f32, color: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(rect, CornerRadius::same(3), p.track);
    let filled = Rect::from_min_size(
        rect.min,
        Vec2::new(
            (rect.width() * fraction.clamp(0.0, 1.0)).max(2.0),
            rect.height(),
        ),
    );
    painter.rect_filled(filled, CornerRadius::same(3), color);
}

// ---------------------------------------------------------------------------
// Labs pane

/// Quiet support state: a lamp dot and plain words, never a colored pill.
fn support_text(ui: &mut Ui, p: &Palette, support: LabSupport) {
    let (color, text) = match support {
        LabSupport::Implemented => (p.success, "Done"),
        LabSupport::CloudAdapted => (p.info, "Cloud"),
        LabSupport::Partial => (p.warn, "Partial"),
        LabSupport::Missing => (p.muted, "Todo"),
        LabSupport::NotApplicable => (p.faint, "N/A"),
    };
    let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(dot.center(), 2.6, color);
    label(ui, text, 10.5, p.muted, false);
}

fn pane_labs(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    let counts = labs::support_counts();
    let summary = counts
        .iter()
        .map(|(k, v)| format!("{v} {k}"))
        .collect::<Vec<_>>()
        .join(" · ");
    ScrollArea::vertical().id_salt("labs-scroll").auto_shrink([false, false]).show(ui, |ui| {
        tinted_card(ui, p, p.input, p.border_soft, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Hex Labs, covered honestly", 14.0, p.text, true);
            prose(ui, format!("Hex 3.9.0 lists 71 Labs on Windows plus macOS/Linux-only ones. Berlivo's registry: {summary}."), 12.0, p.muted);
            ui.add_space(6.0);
            wood::field_label(ui, "Search labs");
            ui.horizontal(|ui| {
                text_input(ui, p, &mut app.ui.lab_search, "name, id or description", 240.0);
                let mut show_na = app.ui.labs_show_na;
                if chip(ui, p, "Show N/A & platform-only", show_na).clicked() {
                    show_na = !show_na;
                    app.ui.labs_show_na = show_na;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let categories = ["All", "Dictation", "Output", "Models", "Audio", "History", "Meetings", "Capture", "Vocabulary", "API", "Files", "App"];
                for cat in categories {
                    let value = if cat == "All" { None } else { Some(cat) };
                    let selected = app.ui.lab_category.as_deref() == value;
                    if chip(ui, p, cat, selected).clicked() {
                        app.ui.lab_category = value.map(str::to_owned);
                    }
                }
            });
        });
        ui.add_space(10.0);
        // HUD Lab: live tuning for the floating tape-deck HUD; the registry
        // below stays the single source for per-lab toggles.
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.scope(|ui| {
                clamp_width(ui, 840.0);
                label(ui, "HUD Lab", 14.0, p.text, true);
                label(ui, "Tune the floating tape-deck HUD without leaving the app. Position applies immediately; other HUD labs are in the list below.", 11.5, p.muted, false);
                ui.add_space(4.0);
                let mut position = app.settings.general.indicator_position;
                setting_row(ui, p, "HUD position", "Top or bottom of the primary work area, or hidden.", |ui| {
                    for (value, text) in [
                        (IndicatorPosition::Top, "Top"),
                        (IndicatorPosition::Bottom, "Bottom"),
                        (IndicatorPosition::Hidden, "Hidden"),
                    ] {
                        if chip(ui, p, text, position == value).clicked() {
                            position = value;
                        }
                    }
                });
                if position != app.settings.general.indicator_position {
                    app.settings.general.indicator_position = position;
                    app.save_settings();
                }
                section_label(ui, p, "Feedback");
                let mut sfx = app.settings.audio.sound_effects;
                if setting_toggle(ui, p, "Sound feedback", "Synthesized tape/wood clicks for start, stop, cancel and errors (Settings › Sound set).", &mut sfx) {
                    app.settings.audio.sound_effects = sfx;
                    app.save_settings();
                }
            });
        });
        ui.add_space(10.0);
        let search = app.ui.lab_search.trim().to_lowercase();
        let show_na = app.ui.labs_show_na;
        // Categories in first-appearance order; each renders exactly once.
        let mut categories: Vec<&str> = Vec::new();
        for lab in LABS {
            if !categories.contains(&lab.category) {
                categories.push(lab.category);
            }
        }
        ui.scope(|ui| {
            clamp_width(ui, 840.0);
            for category in categories {
                if let Some(filter) = &app.ui.lab_category {
                    if !category.eq_ignore_ascii_case(filter) {
                        continue;
                    }
                }
                let rows: Vec<&berlivo_core::labs::LabDef> = LABS
                    .iter()
                    .filter(|lab| {
                        lab.category == category
                            && (show_na || !matches!(lab.support, LabSupport::NotApplicable))
                            && (show_na
                                || !matches!(lab.support, LabSupport::Missing)
                                || app.settings.lab_enabled(lab.id).is_some())
                            && (search.is_empty()
                                || lab.id.to_lowercase().contains(&search)
                                || lab.name.to_lowercase().contains(&search)
                                || lab.description.to_lowercase().contains(&search))
                    })
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                ui.add_space(8.0);
                section_label(ui, p, category);
                // One surface per category, rows split by hairlines.
                recessed_frame(ui, 4, Margin::symmetric(14, 4), |ui| {
                    ui.set_width(ui.available_width());
                    for lab in rows {
                        let toggleable = app.settings.lab_enabled(lab.id);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                let row_text_w = (ui.available_width() - 72.0).max(120.0);
                                clamp_width(ui, row_text_w);
                                ui.horizontal(|ui| {
                                    label(ui, lab.name, 13.0, p.text, true)
                                        .on_hover_text(format!("Hex lab id: {}", lab.id));
                                    support_text(ui, p, lab.support);
                                });
                                label(ui, lab.description, 11.5, p.muted, false);
                                if matches!(lab.support, LabSupport::Partial | LabSupport::CloudAdapted | LabSupport::Missing | LabSupport::NotApplicable) {
                                    label(ui, format!("Berlivo note: {}", lab.note), 11.0, p.faint, false);
                                }
                            });
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                if let Some(mut value) = toggleable {
                                    if toggle(ui, p, &mut value).changed() {
                                        let _ = app.settings.set_lab(lab.id, value);
                                        if lab.id == "meeting-tags" {
                                            app.settings.meetings.tags_enabled = value;
                                        }
                                        if lab.id == "meeting-retranscribe" {
                                            app.settings.meetings.retranscribe_enabled = value;
                                        }
                                        app.save_settings();
                                    }
                                } else {
                                    label(ui, "not available on Windows", 10.5, p.faint, false);
                                }
                            });
                        });
                        if toggleable == Some(true) {
                            lab_inline_options(app, ui, p, lab.id);
                        }
                        wood::hairline_row(ui);
                    }
                });
            }
        });
        ui.add_space(24.0);
    });
}

fn lab_inline_options(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, id: &str) {
    let mut changed = false;
    ui.add_space(4.0);
    match id {
        "signature" => {
            ui.horizontal(|ui| {
                label(ui, "Signature text", 11.5, p.muted, false);
                if text_input(
                    ui,
                    p,
                    &mut app.settings.labs.signature_text,
                    "Sent from Berlivo",
                    230.0,
                )
                .changed()
                {
                    changed = true;
                }
                let mut same_line = app.settings.labs.signature_same_line;
                if chip(ui, p, "Same line", same_line).clicked() {
                    same_line = !same_line;
                    app.settings.labs.signature_same_line = same_line;
                    changed = true;
                }
            });
        }
        "clipboard-phrase" => {
            ui.horizontal(|ui| {
                label(ui, "Spoken phrase", 11.5, p.muted, false);
                if text_input(
                    ui,
                    p,
                    &mut app.settings.labs.clipboard_phrase_text,
                    "my clipboard",
                    230.0,
                )
                .changed()
                {
                    changed = true;
                }
                if app
                    .settings
                    .labs
                    .clipboard_phrase_text
                    .split_whitespace()
                    .count()
                    < 2
                {
                    label(ui, "use at least two words", 11.0, p.warn, false);
                }
            });
        }
        "stop-phrase" => {
            ui.horizontal(|ui| {
                label(ui, "Spoken phrase", 11.5, p.muted, false);
                if text_input(
                    ui,
                    p,
                    &mut app.settings.labs.stop_phrase_text,
                    "stop dictation",
                    230.0,
                )
                .changed()
                {
                    changed = true;
                }
                label(
                    ui,
                    "detected from periodic cloud snapshots while recording",
                    11.0,
                    p.faint,
                    false,
                );
            });
        }
        "voice-prompt" => {
            ui.horizontal(|ui| {
                label(ui, "Trigger phrase", 11.5, p.muted, false);
                if text_input(
                    ui,
                    p,
                    &mut app.settings.labs.voice_prompt_phrase,
                    "rewrite this",
                    200.0,
                )
                .changed()
                {
                    changed = true;
                }
                label(
                    ui,
                    "then a colon or sentence break before the instruction",
                    11.0,
                    p.faint,
                    false,
                );
            });
        }
        "dictation-style" => {
            ui.horizontal(|ui| {
                label(ui, "Style", 11.5, p.muted, false);
                let options = vec![
                    (DictationStyle::Polished, "Polished".to_owned()),
                    (DictationStyle::Casual, "Casual".to_owned()),
                    (DictationStyle::Notes, "Notes".to_owned()),
                    (DictationStyle::Verbatim, "Verbatim".to_owned()),
                ];
                let cur = app.settings.labs.dictation_style_choice;
                let text = options
                    .iter()
                    .find(|(v, _)| *v == cur)
                    .map(|(_, l)| l.clone())
                    .unwrap_or_default();
                if let Some(v) = combo_box(ui, p, "lab-style-combo", &text, &options, &cur, 140.0) {
                    app.settings.labs.dictation_style_choice = v;
                    changed = true;
                }
            });
        }
        "appearance" => {
            ui.horizontal(|ui| {
                label(ui, "Theme", 11.5, p.muted, false);
                let options: Vec<(String, String)> = vec![
                    ("system".to_owned(), "Follow system".to_owned()),
                    ("dark".to_owned(), "Dark".to_owned()),
                    ("light".to_owned(), "Light".to_owned()),
                ];
                let cur = app.settings.labs.appearance_theme.clone();
                let cur_key = if cur.is_empty() {
                    "system".to_owned()
                } else {
                    cur.clone()
                };
                let text = options
                    .iter()
                    .find(|(v, _)| v == &cur_key)
                    .map(|(_, l)| l.clone())
                    .unwrap_or_else(|| "Follow system".into());
                if let Some(v) = combo_box(
                    ui,
                    p,
                    "lab-appearance-combo",
                    &text,
                    &options,
                    &cur_key,
                    140.0,
                ) {
                    app.settings.labs.appearance_theme = v;
                    changed = true;
                }
            });
        }
        "only-my-languages" => {
            ui.horizontal(|ui| {
                label(ui, "Languages", 11.5, p.muted, false);
                let mut text = app.settings.labs.auto_languages.join(", ");
                if text_input(ui, p, &mut text, "en, id, ja", 200.0).changed() {
                    app.settings.labs.auto_languages = text
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    changed = true;
                }
                label(ui, "applies when Language is Auto", 11.0, p.faint, false);
            });
        }
        "yolo-mode" => {
            ui.horizontal(|ui| {
                label(ui, "Only in these apps", 11.5, p.muted, false);
                let mut text = app.settings.labs.yolo_mode_apps.join(", ");
                if text_input(ui, p, &mut text, "empty = every app", 240.0).changed() {
                    app.settings.labs.yolo_mode_apps = text
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    changed = true;
                }
            });
        }
        "keep-microphone-open" => {
            ui.horizontal(|ui| {
                label(ui, "Seconds to keep mic open", 11.5, p.muted, false);
                let mut seconds = app.settings.audio.keep_microphone_open_seconds as i64;
                if ui
                    .add(egui::DragValue::new(&mut seconds).range(10..=3600))
                    .changed()
                {
                    app.settings.audio.keep_microphone_open_seconds = seconds.max(10) as u64;
                    changed = true;
                }
            });
        }
        "model-switch-shortcut" => {
            ui.horizontal(|ui| {
                label(ui, "Alternate model", 11.5, p.muted, false);
                let mut model = app
                    .settings
                    .general
                    .model_switch_other
                    .as_ref()
                    .map(|o| o.model.clone())
                    .unwrap_or_else(|| "gemini/gemini-transcribe-1".into());
                let mut language = app
                    .settings
                    .general
                    .model_switch_other
                    .as_ref()
                    .map(|o| o.language.clone())
                    .unwrap_or_else(|| "auto".into());
                if text_input(ui, p, &mut model, "gemini/gemini-transcribe-1", 200.0).changed() {
                    app.settings.general.model_switch_other =
                        Some(berlivo_core::settings::ModelSwitchOther {
                            model,
                            language: language.clone(),
                        });
                    changed = true;
                }
                label(ui, "language", 11.5, p.muted, false);
                if text_input(ui, p, &mut language, "auto", 80.0).changed() {
                    let current_model = app
                        .settings
                        .general
                        .model_switch_other
                        .as_ref()
                        .map(|o| o.model.clone())
                        .unwrap_or_else(|| "gemini/gemini-transcribe-1".into());
                    app.settings.general.model_switch_other =
                        Some(berlivo_core::settings::ModelSwitchOther {
                            model: current_model,
                            language,
                        });
                    changed = true;
                }
            });
        }
        "live-text" | "faster-live-text" => {
            label(ui, "Cloud live text sends periodic chunk snapshots to your speech provider; expect a few seconds of lag and extra quota use.", 11.0, p.faint, false);
        }
        "keyboard-model-switching" => {
            let current = crate::platform::foreground_keyboard_layout()
                .unwrap_or_else(|| "unavailable".into());
            label(ui, format!("Foreground keyboard layout now: {current}. Format the layout as hex, e.g. 0x0409 (en-US) or 0x0411 (ja-JP)."), 11.0, p.muted, false);
            let mappings: Vec<(String, berlivo_core::settings::ModelSwitchOther)> = app
                .settings
                .labs
                .keyboard_model_switching_mappings
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (layout, mapping) in mappings {
                ui.horizontal(|ui| {
                    pill(ui, &layout, p.amber, p.input);
                    label(ui, &mapping.model, 11.5, p.text, false);
                    label(ui, format!("/ {}", mapping.language), 11.0, p.muted, false);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, p, "Remove").clicked() {
                            app.settings
                                .labs
                                .keyboard_model_switching_mappings
                                .remove(&layout);
                            changed = true;
                        }
                    });
                });
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    wood::field_label(ui, "Layout");
                    text_input(ui, p, &mut app.ui.keyboard_layout_input, "0x0409", 70.0);
                });
                ui.vertical(|ui| {
                    wood::field_label(ui, "Model");
                    text_input(
                        ui,
                        p,
                        &mut app.ui.keyboard_model_input,
                        "gemini/gemini-transcribe-1",
                        190.0,
                    );
                });
                ui.vertical(|ui| {
                    wood::field_label(ui, "Language");
                    text_input(ui, p, &mut app.ui.keyboard_language_input, "id", 50.0);
                });
                ui.vertical(|ui| {
                    // Align the key with the input row, below its label.
                    ui.add_space(15.0);
                    if secondary_button(ui, p, "Add mapping").clicked() {
                        let layout = app.ui.keyboard_layout_input.trim().to_owned();
                        let model = app.ui.keyboard_model_input.trim().to_owned();
                        if !layout.is_empty() && !model.is_empty() {
                            let language = if app.ui.keyboard_language_input.trim().is_empty() {
                                "auto".to_owned()
                            } else {
                                app.ui.keyboard_language_input.trim().to_owned()
                            };
                            app.settings.labs.keyboard_model_switching_mappings.insert(
                                layout,
                                berlivo_core::settings::ModelSwitchOther { model, language },
                            );
                            app.ui.keyboard_layout_input.clear();
                            app.ui.keyboard_model_input.clear();
                            app.ui.keyboard_language_input.clear();
                            changed = true;
                        }
                    }
                });
            });
        }
        "custom-transforms" => {
            label(ui, "Add js:<file>, ts:<file> or cmd:<program> transforms in Modes › Transformations › Custom JS/TS transform. Each receives the text on stdin and returns the new text on stdout (5 s timeout, fails open).", 11.0, p.faint, false);
        }
        "keep-cancelled-words" => {
            label(ui, "Cancelled recordings are transcribed in the background, saved in History with kind cancelled (never pasted), and counted in stats.", 11.0, p.faint, false);
        }
        "output-fixes" => {
            label(ui, "Open a dictation in History and choose Fix output... to edit the text and learn the differing words as a Global replacement.", 11.0, p.faint, false);
        }
        "share-shortcut" => {
            label(ui, "Trigger chords still activate Berlivo but pass through to the focused app while no recording is active. The cancel key stays swallowed while recording.", 11.0, p.faint, false);
        }
        "windows-proxy-sign-in" => {}
        _ => {}
    }
    if changed {
        app.save_settings();
    }
}

// ---------------------------------------------------------------------------
// Settings pane

fn pane_settings(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("settings-scroll").auto_shrink([false, false]).show(ui, |ui| {
        // One bounded column: rows never stretch across the whole window.
        clamp_width(ui, 860.0);
        // Dictation shortcuts
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Dictation shortcuts", 15.5, p.text, true);
            label(ui, "Click Change and press the new key combination. You can also type shortcuts like `right-alt` or `f9` on the Labs/model pages.", 12.0, p.muted, false);
            ui.add_space(6.0);
            shortcut_row(app, ui, p, "Dictation shortcut", &app.settings.general.dictation_hotkey.clone(), CaptureTarget::Dictation, false);
            shortcut_row(app, ui, p, "Paste last dictation", &app.settings.general.paste_last_hotkey.clone().unwrap_or_else(|| "Not set".into()), CaptureTarget::PasteLast, true);
            shortcut_row(app, ui, p, "Cancel recording", &app.settings.general.cancel_hotkey.clone(), CaptureTarget::Cancel, false);
            shortcut_row(app, ui, p, "Raw dictation (skip Output)", &app.settings.general.raw_dictation_hotkey.clone().unwrap_or_else(|| "Not set".into()), CaptureTarget::Raw, true);
            if app.settings.labs.second_dictation_shortcut {
                shortcut_row(app, ui, p, "Second dictation shortcut", &app.settings.general.second_dictation_hotkey.clone().unwrap_or_else(|| "Not set".into()), CaptureTarget::Second, true);
            }
            if app.settings.labs.terminal_paste_shortcut {
                shortcut_row(app, ui, p, "Terminal paste shortcut", &app.settings.general.terminal_paste_hotkey.clone().unwrap_or_else(|| "Not set".into()), CaptureTarget::Terminal, true);
            }
            if app.settings.labs.model_switch_shortcut {
                shortcut_row(app, ui, p, "Model switch shortcut", &app.settings.general.model_switch_hotkey.clone().unwrap_or_else(|| "Not set".into()), CaptureTarget::ModelSwitch, true);
            }
            if app.settings.labs.meeting_shortcut {
                shortcut_row(app, ui, p, "Meeting shortcut", &app.settings.meetings.hotkey.clone().unwrap_or_else(|| "Not set".into()), CaptureTarget::Meeting, true);
            }
            ui.add_space(4.0);
            let mut mode = app.settings.general.shortcut_mode;
            setting_row(ui, p, "Shortcut mode", "Hold while speaking, or press once to start and again to finish.", |ui| {
                let selected = if mode == ShortcutMode::Hold { 0 } else { 1 };
                let tabs = wood::draw_segmented_tab_bar(ui, 180.0, &["Hold", "Toggle"], selected);
                tabs.response
                    .on_hover_text("Hold: speak while holding the key. Toggle: press once to start, again to stop.");
                if let Some(index) = tabs.clicked {
                    let next = if index == 0 { ShortcutMode::Hold } else { ShortcutMode::Toggle };
                    if mode != next {
                        mode = next;
                    }
                }
            });
            if mode != app.settings.general.shortcut_mode {
                app.settings.general.shortcut_mode = mode;
                app.save_settings();
            }
            let mut change = false;
            let mut dt = app.settings.general.double_tap_lock;
            if setting_toggle(ui, p, "Double-tap for hands-free", "Quickly press the dictation shortcut twice to keep recording until you press it again (or click Stop).", &mut dt) {
                app.settings.general.double_tap_lock = dt;
                change = true;
            }
            let mut dt_only = app.settings.general.double_tap_only;
            if setting_toggle(ui, p, "Double-tap only", "Only a double tap starts dictation (needs Double-tap for hands-free and a key chord).", &mut dt_only) {
                app.settings.general.double_tap_only = dt_only;
                change = true;
            }
            let mut hold_keys = app.settings.labs.hold_through_keys;
            if setting_toggle(ui, p, "Hold through keys", "Modifier-only shortcut: pressing another key after the first second no longer ends dictation.", &mut hold_keys) {
                app.settings.labs.hold_through_keys = hold_keys;
                change = true;
            }
            if change {
                app.save_settings();
            }
        });
        ui.add_space(12.0);

        // Audio
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Audio & microphone", 15.5, p.text, true);
            ui.add_space(4.0);
            let mut mic_choice: Option<String> = app.settings.audio.microphone.clone();
            setting_row(ui, p, "Microphone", &format!("System default: {}", app.ui.settings_mic_default.clone().unwrap_or_else(|| "none found".into())), |ui| {
                if ghost_button(ui, p, "Refresh").clicked() {
                    app.sync_mics();
                }
                let mut options: Vec<(Option<String>, String)> = vec![(None, "System default".into())];
                for name in &app.ui.settings_mic_list {
                    options.push((Some(name.clone()), name.clone()));
                }
                let current_key = app.settings.audio.microphone.clone();
                let text = mic_choice.clone().unwrap_or_else(|| "System default".into());
                if let Some(v) = combo_box(ui, p, "settings-mic", &text, &options, &current_key, 230.0) {
                    mic_choice = v;
                }
            });
            if mic_choice != app.settings.audio.microphone {
                app.settings.audio.microphone = mic_choice;
                app.save_settings();
            }
            let mut change = false;
            let mut avoid_bt = app.settings.audio.avoid_bluetooth_microphone;
            if setting_toggle(ui, p, "Prefer wired / built-in microphone", "Avoid Bluetooth headsets for capture when another input exists (better quality, faster start).", &mut avoid_bt) {
                app.settings.audio.avoid_bluetooth_microphone = avoid_bt;
                change = true;
            }
            let mut release = app.settings.audio.release_microphone_while_idle;
            if setting_toggle(ui, p, "Release microphone between dictations", "Close the input stream when idle and reopen it when a shortcut is pressed.", &mut release) {
                app.settings.audio.release_microphone_while_idle = release;
                change = true;
            }
            let mut keep_open = app.settings.labs.keep_microphone_open;
            if setting_toggle(ui, p, "Keep microphone open after dictating (Labs)", "With Release microphone between dictations on, keep the stream warm for the configured number of seconds.", &mut keep_open) {
                app.settings.labs.keep_microphone_open = keep_open;
                change = true;
            }
            if change {
                app.save_settings();
            }
            let mut change = false;
            let mut sfx = app.settings.audio.sound_effects;
            if setting_toggle(ui, p, "Sound effects", "Play short tones when recording starts and stops and on errors.", &mut sfx) {
                app.settings.audio.sound_effects = sfx;
                change = true;
            }
            let mut volume = app.settings.audio.sound_effect_volume;
            let volume_readout = format!("{:.0}%", volume * 100.0);
            setting_row(ui, p, "Tone volume", "0 turns tones off; 1 is full volume.", |ui| {
                if wood::draw_brass_slider(ui, &mut volume, 0.0..=1.0, 260.0, Some(&volume_readout)).changed() {
                    app.settings.audio.sound_effect_volume = volume;
                    change = true;
                }
            });
            let mut sensitivity = app.settings.audio.sensitivity.clamp(0.0, 1.0);
            let sensitivity_readout = format!("{:.0}%", sensitivity * 100.0);
            setting_row(ui, p, "Input sensitivity", "Drives the VU meter and waveform display (same as the brass SENS knob).", |ui| {
                if wood::draw_brass_slider(ui, &mut sensitivity, 0.0..=1.0, 260.0, Some(&sensitivity_readout)).changed() {
                    app.settings.audio.sensitivity = sensitivity;
                    change = true;
                }
            });
            let mut tail_ms = app.settings.audio.release_tail_ms as i64;
            setting_row(ui, p, "Release tail", "Extra audio kept after releasing the shortcut (pre-roll of 320 ms is always captured).", |ui| {
                if ui.add(egui::DragValue::new(&mut tail_ms).range(0..=1500).suffix(" ms")).changed() {
                    app.settings.audio.release_tail_ms = tail_ms.max(0) as u64;
                    change = true;
                }
            });
            let themes = ["classic", "soft", "rise_and_fall", "wood", "analog", "thock", "click", "signature"];
            let current_theme = app.settings.audio.sound_theme.clone();
            setting_row(ui, p, "Sound set", "Rise and fall needs Labs › Rise and fall sounds on; otherwise it falls back to Classic.", |ui| {
                let options: Vec<(String, String)> = themes.iter().map(|t| (t.to_string(), t.replace('_', " "))).collect();
                let label_text = current_theme.replace('_', " ");
                if let Some(v) = combo_box(ui, p, "sound-theme", &label_text, &options, &current_theme, 140.0) {
                    app.settings.audio.sound_theme = v;
                    change = true;
                }
            });
            let current_behavior = app.settings.audio.recording_audio_behavior;
            let behaviors = [
                (berlivo_core::settings::AudioBehavior::Duck, "Lower other audio"),
                (berlivo_core::settings::AudioBehavior::Mute, "Mute other audio"),
                (berlivo_core::settings::AudioBehavior::PauseMedia, "Pause media"),
                (berlivo_core::settings::AudioBehavior::DoNothing, "Do nothing"),
            ];
            let behavior_label = behaviors.iter().find(|(b, _)| *b == current_behavior).map(|(_, l)| *l).unwrap_or("Lower other audio");
            label(ui, "While dictating", 12.0, p.muted, false);
            ui.horizontal(|ui| {
                let options: Vec<_> = behaviors.iter().map(|(b, l)| (*b, (*l).to_owned())).collect();
                if let Some(v) = combo_box(ui, p, "audio-behavior", behavior_label, &options, &current_behavior, 190.0) {
                    app.settings.audio.recording_audio_behavior = v;
                    change = true;
                }
                label(ui, "Uses WASAPI endpoint volume (duck/mute) or the media Play/Pause key; restored when dictation ends.", 11.0, p.faint, false);
            });
            wood::hairline_row(ui);
            ui.add_space(4.0);
            label(ui, "Microphone level meter test", 12.0, p.muted, false);
            ui.horizontal(|ui| {
                waveform_static(ui, p, app.level.max(if app.settings.audio.sound_effects { 0.08 } else { 0.04 }), 260.0, 26.0, app.state == EngineState::Recording);
                label(ui, if app.state == EngineState::Recording { "live" } else { "idle — record to see live level" }, 11.0, p.faint, false);
            });
            if change {
                app.save_settings();
            }
        });
        ui.add_space(12.0);

        // Output
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Output & cleanup", 15.5, p.text, true);
            let mut change = false;
            let mut clean = app.settings.output.clean_up_what_i_say;
            if setting_toggle(ui, p, "Clean up what I say", "Fix spacing/punctuation, spoken emails and links, duplicate words and English casing locally. English dictations strip fillers; Auto leaves other languages alone.", &mut clean) {
                app.settings.output.clean_up_what_i_say = clean;
                change = true;
            }
            let mut cloud = app.settings.output.cloud_cleanup;
            if setting_toggle(ui, p, "Also clean up with a cloud model", "Sends the transcript to the cleanup text model (default Gemini 3.5 Flash-Lite) for disfluency and self-correction cleanup.", &mut cloud) {
                app.settings.output.cloud_cleanup = cloud;
                change = true;
            }
            let mut shift = app.settings.general.paste_with_shift;
            if setting_toggle(ui, p, "Paste with Ctrl+Shift+V", "For terminals and apps that ignore Ctrl+V (same as Labs › Paste in terminals).", &mut shift) {
                app.settings.general.paste_with_shift = shift;
                change = true;
            }
            let mut restore = app.settings.output.restore_clipboard;
            if setting_toggle(ui, p, "Restore clipboard after pasting", "Puts back your previous clipboard text a moment after the paste.", &mut restore) {
                app.settings.output.restore_clipboard = restore;
                change = true;
            }
            let mut delay = app.settings.output.paste_delay_ms as i64;
            setting_row(ui, p, "Paste delay", "Wait after setting the clipboard before simulating Ctrl+V.", |ui| {
                if ui.add(egui::DragValue::new(&mut delay).range(20..=600).suffix(" ms")).changed() {
                    app.settings.output.paste_delay_ms = delay.max(20) as u64;
                    change = true;
                }
            });
            let mut script = app.settings.output.chinese_script.clone();
            setting_row(ui, p, "Chinese script", "Convert Chinese transcripts to Simplified, Traditional (Taiwan) or Traditional (Hong Kong).", |ui| {
                let options = vec![
                    ("none".to_owned(), "Leave as spoken".to_owned()),
                    ("simplified".to_owned(), "Simplified".to_owned()),
                    ("traditional_tw".to_owned(), "Traditional (Taiwan)".to_owned()),
                    ("traditional_hk".to_owned(), "Traditional (Hong Kong)".to_owned()),
                ];
                let text = options.iter().find(|(v, _)| v == &script).map(|(_, l)| l.clone()).unwrap_or_else(|| "Leave as spoken".into());
                if let Some(v) = combo_box(ui, p, "chinese-script", &text, &options, &script, 190.0) {
                    script = v;
                }
            });
            if script != app.settings.output.chinese_script {
                app.settings.output.chinese_script = script;
                change = true;
            }
            let mut smart_spacing = app.settings.output.smart_spacing;
            if setting_toggle(ui, p, "Smart spacing", "Scratchpad inserts get a leading space after an existing word. External apps rely on their own caret context.", &mut smart_spacing) {
                app.settings.output.smart_spacing = smart_spacing;
                change = true;
            }
            if change {
                app.save_settings();
            }
        });
        ui.add_space(12.0);

        // History
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "History", 15.5, p.text, true);
            let mut retention = app.settings.history.retention;
            setting_row(ui, p, "Keep dictation history", "Off stores nothing. Older entries and their kept recordings are removed after this period.", |ui| {
                let options = retention_options(true);
                let text = retention_text(retention);
                if let Some(v) = combo_box(ui, p, "settings-history-retention", text, &options, &retention, 140.0) {
                    retention = v;
                }
            });
            if retention != app.settings.history.retention {
                app.settings.history.retention = retention;
                app.save_settings();
                app.history = load_pruned(&app.paths, retention, app.settings.history.max_entries, app.settings.history.max_bytes);
            }
            let mut wpm = app.settings.general.typing_wpm as i64;
            setting_row(ui, p, "Typing speed", "Words per minute you type, used to estimate time saved in stats.", |ui| {
                if ui.add(egui::DragValue::new(&mut wpm).range(10..=200).suffix(" wpm")).changed() {
                    app.settings.general.typing_wpm = wpm as u32;
                    app.save_settings();
                }
            });
            label(ui, "History is capped at 10,000 entries and 16 MiB. Keep recordings and History stats are Labs toggles.", 11.0, p.faint, false);
        });
        ui.add_space(12.0);

        // Startup & appearance
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Startup & appearance", 15.5, p.text, true);
            let mut launch = app.ui.launch_at_login;
            let mut launch_changed = false;
            setting_row(ui, p, "Launch at login", "Starts Berlivo when you sign in to Windows (current-user Run key, no admin rights).", |ui| {
                if toggle(ui, p, &mut launch).changed() {
                    launch_changed = true;
                }
            });
            if launch_changed {
                let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("berlivo-app.exe"));
                match autostart::set_enabled(launch, &exe) {
                    Ok(()) => {
                        app.ui.launch_at_login = launch;
                        app.settings.general.enable_on_launch = launch;
                        app.save_settings();
                        app.toast(if launch { "Launch at login enabled." } else { "Launch at login disabled." });
                    }
                    Err(error) => app.toast(format!("Could not update launch at login: {error}")),
                }
            }
            let mut enable_listen = app.settings.general.enable_on_launch;
            if setting_toggle(ui, p, "Listen when Berlivo opens", "Keeps the global shortcut listener active from launch (Berlivo always listens while running).", &mut enable_listen) {
                app.settings.general.enable_on_launch = enable_listen;
                app.save_settings();
            }
            let mut indicator = app.settings.general.indicator_position;
            setting_row(ui, p, "Dictation HUD position", "Where the floating tape-deck HUD appears on screen. Click its stop/cancel keys freely; focus returns before paste.", |ui| {
                let options = vec![
                    (IndicatorPosition::Top, "Top".to_owned()),
                    (IndicatorPosition::Bottom, "Bottom".to_owned()),
                    (IndicatorPosition::Hidden, "Hidden".to_owned()),
                ];
                let text = match indicator { IndicatorPosition::Top => "Top", IndicatorPosition::Bottom => "Bottom", IndicatorPosition::Hidden => "Hidden" };
                if let Some(v) = combo_box(ui, p, "indicator-position", text, &options, &indicator, 120.0) {
                    indicator = v;
                }
            });
            if indicator != app.settings.general.indicator_position {
                app.settings.general.indicator_position = indicator;
                app.save_settings();
            }
            let mut theme = app.settings.general.theme;
            setting_row(ui, p, "Appearance", "Follow system and Light use the warm wood theme; Dark switches to the dark oak cabinet.", |ui| {
                let options = vec![
                    (ThemeChoice::System, "Follow system".to_owned()),
                    (ThemeChoice::Dark, "Dark".to_owned()),
                    (ThemeChoice::Light, "Light".to_owned()),
                ];
                let text = match theme { ThemeChoice::System => "Follow system", ThemeChoice::Dark => "Dark", ThemeChoice::Light => "Light" };
                if let Some(v) = combo_box(ui, p, "theme-choice", text, &options, &theme, 140.0) {
                    theme = v;
                }
            });
            if theme != app.settings.general.theme {
                app.settings.general.theme = theme;
                app.settings.labs.appearance = false;
                app.save_settings();
            }
            let mut language_hint = app.settings.general.language.clone();
            setting_row(ui, p, "Default dictation language", "Auto handles mixed Indonesian/English with Gemini first. Explicit languages go to your selected model first.", |ui| {
                let options = language_options();
                let text = options.iter().find(|(v, _)| v == &language_hint).map(|(_, l)| l.clone()).unwrap_or_else(|| language_hint.clone());
                if let Some(v) = combo_box(ui, p, "settings-language", &text, &options, &language_hint, 180.0) {
                    language_hint = v;
                }
            });
            if language_hint != app.settings.general.language {
                app.settings.general.language = language_hint;
                app.save_settings();
            }
        });
        ui.add_space(12.0);

        // Updates & local API
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Updates", 15.5, p.text, true);
            let mut channel = app.settings.updates.channel;
            setting_row(ui, p, "Update channel", "Stable uses the latest GitHub Release; Dev also considers prereleases.", |ui| {
                let options = vec![(UpdateChannel::Stable, "Stable".to_owned()), (UpdateChannel::Dev, "Dev".to_owned())];
                let text = match channel { UpdateChannel::Stable => "Stable", UpdateChannel::Dev => "Dev" };
                if let Some(v) = combo_box(ui, p, "update-channel", text, &options, &channel, 110.0) {
                    channel = v;
                }
            });
            if channel != app.settings.updates.channel {
                app.settings.updates.channel = channel;
                app.save_settings();
            }
            label(ui, "GitHub repository", 12.0, p.muted, false);
            let mut repo = app.settings.updates.repo.clone();
            if text_input(ui, p, &mut repo, "owner/name", ui.available_width() - 16.0).changed() {
                app.settings.updates.repo = repo;
                app.save_settings();
            }
            wood::hairline_row(ui);
            let mut check = app.settings.updates.check_on_start;
            if setting_toggle(ui, p, "Check for updates on launch", "Reads the latest GitHub Release quietly in the background.", &mut check) {
                app.settings.updates.check_on_start = check;
                app.save_settings();
            }
            ui.add_space(4.0);
            label(ui, "Local API", 15.5, p.text, true);
            label(ui, format!("Berlivo serves the CLI on 127.0.0.1 with an owner-only bearer token. {}", app.api_info.as_ref().map(|a| format!("Listening on port {}.", a.port)).unwrap_or_else(|| "Disabled or unavailable.".into())), 12.0, p.muted, false);
            let mut api_enabled = app.settings.local_api.enabled;
            if setting_toggle(ui, p, "Enable local API", "Changing this takes effect the next time Berlivo starts.", &mut api_enabled) {
                app.settings.local_api.enabled = api_enabled;
                app.save_settings();
            }
        });
        ui.add_space(24.0);
    });
}

// Fixed rails keep every shortcut row on the same columns:
// Label | Clear | Change | Keycap.
const SHORTCUT_KEYCAP_W: f32 = 156.0;
const SHORTCUT_CHANGE_W: f32 = 78.0;
const SHORTCUT_CLEAR_W: f32 = 68.0;
const SHORTCUT_ROW_H: f32 = 26.0;

fn shortcut_row(
    app: &mut BerlivoApp,
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    current: &str,
    target: CaptureTarget,
    optional: bool,
) {
    setting_row(
        ui,
        p,
        title,
        if optional {
            "Optional — click Change, or Clear to turn it off."
        } else {
            "Click Change and press the new combination."
        },
        |ui| {
            let capturing = app.ui.capture_target == Some(target.clone());
            // Added first in a right-to-left rail, so the keycap is the
            // rightmost column on every row.
            ui.allocate_ui_with_layout(
                Vec2::new(SHORTCUT_KEYCAP_W, SHORTCUT_ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if capturing {
                        label(ui, "Press keys… (Esc cancels)", 11.0, p.accent, false);
                    } else {
                        keycap(ui, p, current);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(SHORTCUT_CHANGE_W, SHORTCUT_ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if secondary_button(ui, p, "Change").clicked() {
                        app.ui.capture_target = Some(target.clone());
                    }
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(SHORTCUT_CLEAR_W, SHORTCUT_ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if optional && secondary_button(ui, p, "Clear").clicked() {
                        match target {
                            CaptureTarget::PasteLast => {
                                app.settings.general.paste_last_hotkey = None
                            }
                            CaptureTarget::Raw => app.settings.general.raw_dictation_hotkey = None,
                            CaptureTarget::Second => {
                                app.settings.general.second_dictation_hotkey = None
                            }
                            CaptureTarget::Terminal => {
                                app.settings.general.terminal_paste_hotkey = None
                            }
                            CaptureTarget::ModelSwitch => {
                                app.settings.general.model_switch_hotkey = None
                            }
                            CaptureTarget::Meeting => app.settings.meetings.hotkey = None,
                            _ => {}
                        }
                        app.save_settings();
                    }
                },
            );
        },
    );
}

fn waveform_static(ui: &mut Ui, p: &Palette, level: f32, width: f32, height: f32, active: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let bars = 32usize;
    let gap = 3.0;
    let bar_w = ((rect.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);
    for i in 0..bars {
        let x = rect.left() + i as f32 * (bar_w + gap);
        let h = ((height - 4.0)
            * (0.16 + level * 0.9 * ((i as f32 * 0.7).sin().abs() * 0.6 + 0.4)))
            .clamp(3.0, height);
        let bar = Rect::from_min_max(
            Pos2::new(x, rect.center().y - h / 2.0),
            Pos2::new(x + bar_w, rect.center().y + h / 2.0),
        );
        painter.rect_filled(
            bar,
            CornerRadius::same(1),
            if active { p.amber } else { p.border },
        );
    }
}

// ---------------------------------------------------------------------------
// About pane and onboarding

fn pane_about(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("about-scroll").auto_shrink([false, false]).show(ui, |ui| {
        // One seamless cabinet slab; every section is divided by a hairline.
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());

            // Brand row with the view's update control.
            ui.horizontal(|ui| {
                draw_logo(ui, p, 52.0, true);
                ui.vertical(|ui| {
                    label(ui, "Berlivo", 24.0, p.text, true);
                    label(ui, format!("Version {VERSION} · pure Rust · cloud speech-to-text harness"), 12.5, p.muted, false);
                });
                let update_ready = app.ui.update.info.as_ref().is_some_and(|u| u.update_available);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = if app.ui.update.checking { "Checking…" } else { "Check for updates" };
                    // Primary only when there is nothing to install.
                    let clicked = if update_ready {
                        secondary_button(ui, p, text).clicked()
                    } else {
                        primary_button(ui, p, text).clicked()
                    };
                    if clicked {
                        app.spawn_update_check();
                    }
                });
            });
            ui.add_space(8.0);
            prose(ui, "A lightweight desktop voice-to-text harness with Hex's dictation workflow, powered by Groq Whisper and Google Gemini Transcribe instead of a local model.", 12.5, p.muted);

            wood::hairline_row(ui);
            label(ui, "Updates", 14.0, p.text, true);
            if app.ui.update.checking {
                label(ui, "Checking GitHub Releases…", 12.5, p.info, false);
            } else if let Some(error) = &app.ui.update.error {
                label(ui, format!("Update check failed: {error}"), 12.5, p.warn, false);
            } else if let Some(info) = app.ui.update.info.clone() {
                if info.update_available {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            label(ui, format!("Berlivo {} is available", info.latest_version), 14.5, p.text, true);
                            ui.add_space(1.0);
                            label(ui, format!("You have {}. Installs per-user — no UAC prompt, restarts in seconds.", info.current_version), 11.5, p.muted, false);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if app.ui.update.downloading || app.ui.update.installing {
                                label(ui, if app.ui.update.installing { "Restarting into the new version…" } else { "Downloading & verifying…" }, 12.0, p.info, false);
                            } else if primary_button(ui, p, "Install & restart").clicked() {
                                app.spawn_update_download();
                            }
                        });
                    });
                    if app.ui.update.downloading {
                        let (done, total, asset) = &app.ui.update.progress;
                        let frac = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
                        ui.add_space(6.0);
                        progress_bar(ui, p, frac, p.accent);
                        label(ui, format!("{asset}: {:.1} / {:.1} MB", *done as f64 / 1_048_576.0, *total as f64 / 1_048_576.0), 11.0, p.faint, false);
                    }
                    let notes: String = info.release.notes.chars().take(700).collect();
                    if !notes.trim().is_empty() {
                        ui.add_space(6.0);
                        prose(ui, notes.trim(), 12.0, p.muted);
                    }
                } else {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, p.success);
                        label(ui, format!("You're up to date (latest release: {}).", info.latest_version), 12.5, p.text, false);
                    });
                }
                label(ui, format!("Repository {} · channel {:?} · checked just now", app.settings.updates.repo, app.settings.updates.channel), 10.5, p.faint, false);
            } else {
                label(ui, "No update check has run yet. GitHub repository is configured in Settings.", 12.0, p.muted, false);
            }

            wood::hairline_row(ui);
            label(ui, "Keyboard shortcuts", 15.0, p.text, true);
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                keycap(ui, p, &app.settings.general.dictation_hotkey);
                label(ui, "Dictate (hold or toggle)", 12.0, p.muted, false);
                ui.add_space(10.0);
                if let Some(paste) = &app.settings.general.paste_last_hotkey {
                    keycap(ui, p, paste);
                    label(ui, "Paste last", 12.0, p.muted, false);
                    ui.add_space(10.0);
                }
                keycap(ui, p, &app.settings.general.cancel_hotkey);
                label(ui, "Cancel recording", 12.0, p.muted, false);
                ui.add_space(10.0);
                keycap(ui, p, &app.settings.capture.hotkey);
                label(ui, "Screenshot", 12.0, p.muted, false);
            });
            ui.add_space(4.0);
            prose(ui, "CLI: `berlivo status`, `berlivo transcribe file.wav`, `berlivo quota`, `berlivo history --since 7d --json`, `berlivo meetings show latest --md`, `berlivo mcp`.", 11.0, p.faint);

            wood::hairline_row(ui);
            // 2-column equal-height summary grid: both columns reserve the
            // same height, so their bottom edges line up.
            let gap = 18.0;
            let col_w = ((ui.available_width() - gap) / 2.0).max(220.0);
            const SUMMARY_H: f32 = 230.0;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(col_w, SUMMARY_H), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label(ui, "Where your data lives", 15.0, p.text, true);
                    ui.add_space(4.0);
                    let path_font = FontId::new(10.5, FontFamily::Monospace);
                    for (caption, path) in [
                        ("Settings & history", app.paths.data_dir.display().to_string()),
                        ("Encrypted keys, logs, local API token", app.paths.local_dir.display().to_string()),
                        ("Meetings", app.settings.meetings_dir(&app.paths).display().to_string()),
                    ] {
                        label(ui, caption, 10.5, p.faint, true);
                        let shown = middle_ellipsize(ui, &path, &path_font, col_w - 12.0);
                        ui.add(egui::Label::new(RichText::new(shown).font(path_font.clone()).color(p.muted)).selectable(false));
                        ui.add_space(2.0);
                    }
                    ui.add_space(8.0);
                    prose(ui, "API keys are encrypted with Windows DPAPI for your account. Audio goes only to the providers you call.", 10.5, p.muted);
                });
                ui.add_space(gap);
                ui.allocate_ui_with_layout(Vec2::new(col_w, SUMMARY_H), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label(ui, "Cloud harness at a glance", 15.0, p.text, true);
                    ui.add_space(4.0);
                    let policy = app.effective_policy();
                    let rows = [
                        ("Selected model", policy.selected.key()),
                        ("Smart code-switching", if policy.smart_code_switch { "On — Auto goes to Gemini first" } else { "Off" }.to_owned()),
                        ("Fallback chain", policy.fallback_chain.iter().map(|p| p.display_name().to_owned()).collect::<Vec<_>>().join(" → ")),
                        ("Groq", format!("{} · {}", app.settings.providers.groq.default_speech_model, app.settings.providers.groq.base_url)),
                        ("Gemini", format!("{} · {}", app.settings.providers.gemini.default_speech_model, app.settings.providers.gemini.base_url)),
                        ("Local API", app.api_info.as_ref().map(|a| format!("127.0.0.1:{}", a.port)).unwrap_or_else(|| "off".into())),
                    ];
                    let row_font = FontId::new(11.0, FontFamily::Proportional);
                    for (k, v) in rows {
                        label(ui, k, 10.5, p.faint, true);
                        let shown = ellipsize(ui, &v, &row_font, col_w - 12.0);
                        ui.add(egui::Label::new(RichText::new(shown).font(row_font.clone()).color(p.muted)).selectable(false));
                    }
                });
            });

            wood::hairline_row(ui);
            ui.horizontal(|ui| {
                label(ui, "What's new", 15.0, p.text, true);
                pill(ui, &format!("v{VERSION}"), p.amber, p.input);
            });
            ui.add_space(2.0);
            for (heading, body) in [
                ("Vintage field-recorder redesign", "Dark-walnut cabinet rail, brass nameplate, aged-paper pane labels, smoked faceplates and custom-drawn transport keys, VU glass, 7-segment counters, brass knobs and switches."),
                ("Interactive tape-deck HUD", "The floating HUD is a clickable 460x92 tape deck: live VU, REC/FREE/PROC/MEET states, amber counter, waveform, live transcript tail, Stop/Cancel keys, hands-free rocker and RAW switch. Clicking it restores focus to your app before pasting."),
                ("Meetings: You/Them + live text", "WASAPI loopback captures system audio for the other side of a call, merged with your microphone into You/Them turns. Live transcription chunks, call detection with policies, call-ended auto-stop, radar terms, audio-source choice, audio import and live mic muting."),
                ("Dictation runtime", "Warm microphone pre-roll and release tail, WASAPI duck/mute/pause audio, double-tap-only, shared shortcut pass-through, keyboard-layout and per-app model switching, synthesized sound sets, keep cancelled words, History playback + re-transcription + learned Output fixes, Chinese script conversion, JS/TS transforms."),
                ("API and capture", "Local API adds /dictations, /transcriptions, /models, /streams and /control. Capture adds countdown, copy-only, and a recent-captures list."),
            ] {
                label(ui, heading, 13.0, p.text, true);
                prose(ui, body, 11.5, p.muted);
                ui.add_space(4.0);
            }
            prose(ui, "Still tracked honestly on docs/parity-checklist.md: area/window capture picker, video recording and the Annotate editor, streaming SSE events, and some macOS-only Hex labs.", 11.0, p.faint);

            wood::hairline_row(ui);
            ui.horizontal(|ui| {
                label(ui, "Activity", 15.0, p.text, true);
                label(ui, format!("{} events", app.recent_events.len()), 11.0, p.faint, false);
                ui.add_space(8.0);
                wood::field_label(ui, "Filter");
                well_text_input(ui, p, "activity-filter", &mut app.ui.activity_filter, "Filter activity (meeting, dictation, capture...)", 240.0);
            });
            ui.add_space(4.0);
            let filter = app.ui.activity_filter.trim().to_lowercase();
            let events: Vec<(i64, String, String)> = app
                .recent_events
                .iter()
                .rev()
                .filter(|(_, kind, message)| {
                    filter.is_empty()
                        || kind.to_lowercase().contains(&filter)
                        || message.to_lowercase().contains(&filter)
                })
                .take(18)
                .cloned()
                .collect();
            if events.is_empty() {
                label(ui, "No activity yet.", 12.0, p.muted, false);
            }
            let row_count = events.len();
            let kind_font = label_font(9.0);
            for (index, (ts, kind, message)) in events.into_iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
                let painter = ui.painter().with_clip_rect(ui.clip_rect());
                let color = activity_color(p, &kind);
                painter.circle_filled(Pos2::new(rect.left() + 4.0, rect.center().y), 2.5, color);
                let kind_text = kind.to_uppercase();
                let kind_w = painter.layout_no_wrap(kind_text.clone(), kind_font.clone(), p.muted).size().x;
                painter.text(Pos2::new(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, kind_text, kind_font.clone(), p.muted);
                let time_x = rect.left() + 14.0 + kind_w + 8.0;
                painter.text(Pos2::new(time_x, rect.center().y), Align2::LEFT_CENTER, format_local(ts), FontId::new(10.0, FontFamily::Proportional), p.faint);
                let msg_x = time_x + 92.0;
                let msg = ellipsize(ui, &message, &FontId::new(11.0, FontFamily::Proportional), (rect.right() - msg_x - 6.0).max(30.0));
                painter.text(Pos2::new(msg_x, rect.center().y), Align2::LEFT_CENTER, msg, FontId::new(11.0, FontFamily::Proportional), p.text);
                if index + 1 < row_count {
                    wood::draw_hairline_row_divider(&painter, rect.left(), rect.right(), rect.bottom());
                }
            }
            label(ui, "Full log: data\\logs\\berlivo.ndjson", 10.5, p.faint, false);

            wood::hairline_row(ui);
            label(ui, "Hex 3.9 parity", 15.0, p.text, true);
            let counts = labs::support_counts();
            let summary = counts.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(" · ");
            label(ui, format!("Labs registry: {summary}."), 11.5, p.muted, false);
            ui.add_space(2.0);
            prose(ui, "Berlivo is a clean-room Rust application. Behaviour-compatible cleanup rules (filler words, spoken formatting, spoken symbols, signature, clipboard phrase, dictation style) are adapted from Hex, MIT licensed, and credited in THIRD_PARTY_NOTICES.md. The living checklist lives in docs/parity-checklist.md.", 11.5, p.muted);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, p, "Open checklist").clicked() {
                    let path = std::path::Path::new("docs/parity-checklist.md");
                    let _ = open::that(if path.exists() { path } else { std::path::Path::new("docs") });
                }
                if secondary_button(ui, p, "Replay onboarding").clicked() {
                    app.ui.onboarding_step = Some(0);
                }
                if secondary_button(ui, p, "Open logs folder").clicked() {
                    let _ = open::that(&app.paths.logs_dir);
                }
            });
        });
        ui.add_space(24.0);
    });
}

fn activity_color(p: &Palette, kind: &str) -> Color32 {
    let kind = kind.to_lowercase();
    if kind.contains("dict") {
        p.amber
    } else if kind.contains("meet") {
        p.info
    } else if kind.contains("capt") {
        p.accent
    } else {
        p.faint
    }
}

fn onboarding_overlay(app: &mut BerlivoApp, ctx: &egui::Context, p: &Palette) {
    let Some(step) = app.ui.onboarding_step else {
        return;
    };
    // Dim the background.
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("onboarding-scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_black_alpha(if app.dark { 150 } else { 90 }),
            );
        });
    egui::Window::new("berlivo-onboarding")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(600.0)
        .frame(Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(Margin::same(26)))
        .show(ctx, |ui| {
            ui.set_width(540.0);
            ui.horizontal(|ui| {
                draw_logo(ui, p, 36.0, true);
                ui.vertical(|ui| {
                    label(ui, "Welcome to Berlivo", 20.0, p.text, true);
                    label(ui, format!("Step {} of 4", step + 1), 11.5, p.faint, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, p, "Skip").clicked() {
                        app.ui.onboarding_step = None;
                        app.settings.general.onboarding_complete = true;
                        app.save_settings();
                    }
                });
            });
            ui.add_space(12.0);
            match step {
                0 => {
                    label(ui, "Cloud dictation that feels instant.", 17.0, p.text, true);
                    ui.add_space(6.0);
                    for (number, (title, desc)) in [
                        ("Groq + Gemini harness", "Whisper large-v3-turbo for speed and Gemini Transcribe 1 for mixed Indonesian/English, with configurable fallback."),
                        ("Clean text, every time", "Filler removal, spoken punctuation, tech terms, vocabulary, modes and AI rewrites run before text lands at your cursor."),
                        ("Pure Rust, light and fast", "A small native desktop app with its own installer, silent per-user updates and a local CLI/MCP surface."),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.horizontal(|ui| {
                            pill(ui, &format!("{}", number + 1), p.accent, p.accent_soft);
                            ui.vertical(|ui| {
                                label(ui, title, 13.5, p.text, true);
                                label(ui, desc, 12.0, p.muted, false);
                            });
                        });
                        ui.add_space(2.0);
                    }
                }
                1 => {
                    label(ui, "Connect your speech providers", 17.0, p.text, true);
                    label(ui, "Your keys are stored locally with Windows DPAPI encryption. Nothing is committed to the repository.", 12.5, p.muted, false);
                    ui.add_space(8.0);
                    let secrets = app.secrets_store.load();
                    for provider in ProviderId::BUILTIN {
                        let status = secrets.status(provider.clone());
                        ui.horizontal(|ui| {
                            // Quiet key status, not a second READY badge.
                            let (dot, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), Sense::hover());
                            ui.painter().circle_filled(
                                dot.center(),
                                2.8,
                                if status.configured { p.success } else { p.warn },
                            );
                            label(ui, provider.display_name(), 13.5, p.text, true);
                            label(ui, if status.configured { status.masked } else { "Add a key in Models & APIs".into() }, 12.0, p.muted, false);
                        });
                    }
                    ui.add_space(8.0);
                    if secondary_button(ui, p, "Open Models & APIs to add keys").clicked() {
                        app.ui.pane = Pane::Models;
                        app.ui.onboarding_step = None;
                        app.settings.general.onboarding_complete = true;
                        app.save_settings();
                    }
                }
                2 => {
                    label(ui, "One shortcut does the talking", 17.0, p.text, true);
                    label(ui, "Hold the shortcut, speak, release. Double-tap quickly for hands-free, then press again to finish. Or switch to Toggle in Settings.", 12.5, p.muted, false);
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        keycap(ui, p, &app.settings.general.dictation_hotkey);
                        label(ui, "hold or toggle to dictate", 13.0, p.text, false);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        keycap(ui, p, &app.settings.general.cancel_hotkey);
                        label(ui, "cancel while recording", 13.0, p.text, false);
                    });
                    ui.add_space(6.0);
                    label(ui, "When Berlivo's own window is focused, dictation lands in the Scratchpad on the Dictate page — handy for trying things.", 12.0, p.muted, false);
                }
                _ => {
                    label(ui, "You're ready to dictate.", 17.0, p.text, true);
                    ui.add_space(6.0);
                    label(ui, "Press the shortcut anywhere, or click Start dictation. Every dictation is saved to History with its raw and final text; meet Meetings and Labs whenever you're curious.", 12.5, p.muted, false);
                    ui.add_space(8.0);
                    label(ui, "Replay this tour any time from About.", 11.5, p.faint, false);
                }
            }
            ui.add_space(16.0);
            hairline(ui, p);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if step > 0 && secondary_button(ui, p, "← Back").clicked() {
                    app.ui.onboarding_step = Some(step - 1);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if step < 3 {
                        if primary_button(ui, p, "Continue →").clicked() {
                            app.ui.onboarding_step = Some(step + 1);
                        }
                    } else if primary_button(ui, p, "Start using Berlivo").clicked() {
                        app.ui.onboarding_step = None;
                        app.settings.general.onboarding_complete = true;
                        app.save_settings();
                    }
                });
            });
        });
}

// ---------------------------------------------------------------------------
// Empty state

fn empty_state(ui: &mut Ui, p: &Palette, _glyph: &str, title: &str, body: &str) {
    ui.add_space(36.0);
    ui.vertical_centered(|ui| {
        Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(8)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                draw_logo(ui, p, 30.0, false);
            });
        ui.add_space(8.0);
        label(ui, title, 18.0, p.text, true);
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(body).size(13.0).color(p.muted)).wrap());
    });
}
