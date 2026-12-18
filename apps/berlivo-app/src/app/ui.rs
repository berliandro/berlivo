//! Custom egui interface for Berlivo: warm charcoal / ember palette, rounded
//! cards, vector-drawn brand mark and ten panes.

use std::time::Duration;

use berlivo_core::autostart;
use berlivo_core::history::{format_local, load_pruned, HistoryQuery};
use berlivo_core::labs::{LabSupport, LABS};
use berlivo_core::llm::{DEFAULT_GEMINI_LLM, DEFAULT_GROQ_LLM};
use berlivo_core::meetings::{format_clock, to_markdown, Meeting, MeetingStatus};
use berlivo_core::postprocess::BUILTIN_TRANSFORMATIONS;
use berlivo_core::provider::{catalog_model, speech_catalog, ProviderId, QuotaSource};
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
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(11, 12, 16),
            sidebar: Color32::from_rgb(15, 17, 23),
            panel: Color32::from_rgb(21, 24, 31),
            card: Color32::from_rgb(27, 31, 40),
            card_hover: Color32::from_rgb(35, 40, 51),
            input: Color32::from_rgb(17, 20, 26),
            border: Color32::from_rgb(43, 48, 61),
            border_soft: Color32::from_rgb(34, 38, 49),
            text: Color32::from_rgb(243, 239, 231),
            muted: Color32::from_rgb(158, 165, 180),
            faint: Color32::from_rgb(107, 114, 131),
            accent: Color32::from_rgb(255, 122, 69),
            accent_soft: Color32::from_rgb(54, 32, 24),
            on_accent: Color32::from_rgb(24, 13, 8),
            success: Color32::from_rgb(94, 234, 212),
            success_bg: Color32::from_rgb(17, 45, 42),
            danger: Color32::from_rgb(255, 108, 130),
            danger_bg: Color32::from_rgb(58, 24, 34),
            info: Color32::from_rgb(142, 178, 255),
            info_bg: Color32::from_rgb(25, 36, 64),
            warn: Color32::from_rgb(251, 191, 36),
            warn_bg: Color32::from_rgb(54, 43, 17),
            track: Color32::from_rgb(42, 47, 60),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(242, 238, 230),
            sidebar: Color32::from_rgb(234, 228, 217),
            panel: Color32::from_rgb(251, 249, 245),
            card: Color32::from_rgb(255, 255, 255),
            card_hover: Color32::from_rgb(247, 243, 236),
            input: Color32::from_rgb(247, 244, 238),
            border: Color32::from_rgb(221, 214, 201),
            border_soft: Color32::from_rgb(233, 227, 216),
            text: Color32::from_rgb(28, 30, 36),
            muted: Color32::from_rgb(95, 102, 115),
            faint: Color32::from_rgb(140, 145, 155),
            accent: Color32::from_rgb(228, 88, 38),
            accent_soft: Color32::from_rgb(252, 231, 221),
            on_accent: Color32::from_rgb(255, 252, 248),
            success: Color32::from_rgb(13, 118, 110),
            success_bg: Color32::from_rgb(221, 245, 239),
            danger: Color32::from_rgb(196, 48, 78),
            danger_bg: Color32::from_rgb(251, 228, 233),
            info: Color32::from_rgb(48, 86, 190),
            info_bg: Color32::from_rgb(227, 235, 252),
            warn: Color32::from_rgb(161, 98, 7),
            warn_bg: Color32::from_rgb(253, 239, 205),
            track: Color32::from_rgb(226, 220, 209),
        }
    }
}

pub fn apply_style(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut fonts = FontDefinitions::default();
    for (name, path) in [
        ("vox-sans", r"C:\Windows\Fonts\segoeui.ttf"),
        ("vox-sans-semibold", r"C:\Windows\Fonts\seguisb.ttf"),
        ("vox-mono", r"C:\Windows\Fonts\consola.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), FontData::from_owned(bytes).into());
        }
    }
    if fonts.font_data.contains_key("vox-sans") {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "vox-sans".to_owned());
    }
    if fonts.font_data.contains_key("vox-sans-semibold") {
        fonts
            .families
            .entry(FontFamily::Name("semibold".into()))
            .or_default()
            .insert(0, "vox-sans-semibold".to_owned());
    }
    if fonts.font_data.contains_key("vox-mono") {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "vox-mono".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(23.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size = Vec2::new(36.0, 32.0);
    style.animation_time = 0.1;

    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.input;
    visuals.faint_bg_color = p.card_hover;
    visuals.code_bg_color = p.input;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.on_accent);
    visuals.hyperlink_color = p.accent;
    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.weak_bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.card;
    visuals.widgets.inactive.weak_bg_fill = p.card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = p.card_hover;
    visuals.widgets.hovered.weak_bg_fill = p.card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent.gamma_multiply(0.75));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = p.card_hover;
    visuals.widgets.open.weak_bg_fill = p.card_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    style.visuals = visuals;
    ctx.set_style(style);
}

// ---------------------------------------------------------------------------
// Small widget helpers

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn label(
    ui: &mut Ui,
    text: impl Into<String>,
    size: f32,
    color: Color32,
    strong: bool,
) -> egui::Response {
    let text = text.into();
    let mut rich = RichText::new(text).size(size).color(color);
    if strong {
        rich = rich.strong();
    }
    ui.add(egui::Label::new(rich).selectable(false).wrap())
}

fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(14)
        .inner_margin(Margin::same(18))
        .show(ui, add)
        .inner
}

fn tinted_card<R>(
    ui: &mut Ui,
    p: &Palette,
    fill: Color32,
    stroke: Color32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(14)
        .inner_margin(Margin::same(18))
        .show(ui, add)
        .inner
        .pipe(|inner| {
            let _ = p;
            inner
        })
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}

fn hairline(ui: &mut Ui, p: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.border_soft);
}

fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::new(11.0, FontFamily::Proportional),
        fg,
    );
    let size = Vec2::new(galley.size().x + 18.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.galley(
        Pos2::new(rect.left() + 9.0, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    resp
}

fn primary_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(13.5).color(p.on_accent).strong())
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .corner_radius(10)
        .min_size(Vec2::new(0.0, 36.0));
    ui.add(button)
}

fn primary_enabled(ui: &mut Ui, p: &Palette, text: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(
        RichText::new(text)
            .size(13.5)
            .color(if enabled { p.on_accent } else { p.faint })
            .strong(),
    )
    .fill(if enabled { p.accent } else { p.track })
    .stroke(Stroke::NONE)
    .corner_radius(10)
    .min_size(Vec2::new(0.0, 36.0));
    ui.add_enabled(enabled, button)
}

fn secondary_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(13.0).color(p.text))
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10)
        .min_size(Vec2::new(0.0, 34.0));
    ui.add(button)
}

fn danger_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(13.0).color(p.danger).strong())
        .fill(p.danger_bg)
        .stroke(Stroke::new(1.0_f32, p.danger.gamma_multiply(0.6)))
        .corner_radius(10)
        .min_size(Vec2::new(0.0, 34.0));
    ui.add(button)
}

fn ghost_button(ui: &mut Ui, p: &Palette, text: &str) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(12.5).color(p.muted))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(8);
    ui.add(button).on_hover_text(text).pipe(|r| {
        let _ = p;
        r
    })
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
        .font(FontId::new(13.5, FontFamily::Proportional));
    Frame::new()
        .fill(p.input)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| ui.add(inner))
        .inner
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
        .font(FontId::new(13.0, FontFamily::Monospace));
    Frame::new()
        .fill(p.input)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| ui.add(inner))
        .inner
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
        .font(FontId::new(13.5, FontFamily::Proportional));
    Frame::new()
        .fill(p.input)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| ui.add(inner))
        .inner
}

fn toggle(ui: &mut Ui, p: &Palette, value: &mut bool) -> egui::Response {
    let desired = Vec2::new(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *value);
    let track = if *value { p.accent } else { p.track };
    let paintable = ui.painter().with_clip_rect(rect.expand(2.0));
    paintable.rect_filled(rect, CornerRadius::same(11), track);
    let radius = 8.0;
    let center_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    paintable.circle_filled(
        Pos2::new(center_x, rect.center().y),
        radius,
        Color32::from_rgb(250, 248, 244),
    );
    resp
}

fn keycap(ui: &mut Ui, p: &Palette, text: &str) {
    Frame::new()
        .fill(p.input)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).size(11.5).color(p.muted).monospace())
                    .selectable(false),
            );
        });
}

fn section_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(4.0);
    label(ui, text.to_uppercase(), 11.0, p.faint, true);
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
                label(ui, title, 13.5, p.text, false);
                if !desc.is_empty() {
                    ui.add_space(-4.0);
                    label(ui, desc, 12.0, p.muted, false);
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add(ui);
        });
    });
    ui.add_space(2.0);
}

fn chip(ui: &mut Ui, p: &Palette, text: &str, selected: bool) -> egui::Response {
    let (fill, stroke, color) = if selected {
        (p.accent_soft, p.accent, p.text)
    } else {
        (p.input, p.border, p.muted)
    };
    ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(color))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .corner_radius(9),
    )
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
                .size(13.0)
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
    if square {
        painter.rect_filled(rect, CornerRadius::same((size * 0.28) as u8), p.card);
        painter.rect_stroke(
            rect,
            CornerRadius::same((size * 0.28) as u8),
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
    }
    let color = p.accent;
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
        painter.rect_filled(
            bar_rect,
            CornerRadius::same((bar_w / 2.0).max(1.0) as u8),
            color,
        );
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
        .exact_width(238.0)
        .resizable(false)
        .frame(Frame::new().fill(p.sidebar).inner_margin(Margin {
            left: 16,
            right: 16,
            top: 18,
            bottom: 14,
        }))
        .show(ctx, |ui| sidebar(app, ui, &p));

    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.bg).inner_margin(Margin {
            left: 0,
            right: 16,
            top: 16,
            bottom: 16,
        }))
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(18)
                .inner_margin(Margin::same(0))
                .show(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    top_bar(app, ui, &p, ctx);
                    hairline(ui, &p);
                    Frame::new()
                        .inner_margin(Margin {
                            left: 24,
                            right: 24,
                            top: 18,
                            bottom: 20,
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
                });
        });

    if let Some((message, _)) = &app.ui.toast {
        let message = message.clone();
        egui::Area::new(egui::Id::new("berlivo-toast"))
            .anchor(Align2::RIGHT_BOTTOM, [-26.0, -24.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.accent))
                    .corner_radius(12)
                    .inner_margin(Margin::symmetric(16, 11))
                    .show(ui, |ui| {
                        ui.set_max_width(440.0);
                        label(ui, message, 13.0, p.text, false);
                    });
            });
    }
    if app.ui.onboarding_step.is_some() {
        onboarding_overlay(app, ctx, &p);
    }
}

fn top_bar(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
    let pane = app.ui.pane;
    let (title, subtitle) = pane_title(pane);
    Frame::new()
        .inner_margin(Margin {
            left: 4,
            right: 4,
            top: 14,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    label(ui, title, 22.0, p.text, true);
                    label(ui, subtitle, 12.5, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(16.0);
                    // State pill
                    let (text, color, bg) = match app.state {
                        EngineState::Idle => ("Ready", p.success, p.success_bg),
                        EngineState::Recording => ("Recording", p.danger, p.danger_bg),
                        EngineState::Transcribing => ("Transcribing", p.info, p.info_bg),
                    };
                    pill(ui, text, color, bg);
                    if app.meeting_recorder.is_some() {
                        pill(ui, "Meeting live", p.danger, p.danger_bg);
                    } else if app.meeting_transcribing.is_some() {
                        pill(ui, "Meeting → text", p.info, p.info_bg);
                    }
                    if app
                        .ui
                        .update
                        .info
                        .as_ref()
                        .is_some_and(|u| u.update_available)
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Update available")
                                        .size(12.0)
                                        .color(p.accent)
                                        .strong(),
                                )
                                .fill(p.accent_soft)
                                .stroke(Stroke::NONE)
                                .corner_radius(9),
                            )
                            .clicked()
                    {
                        app.ui.pane = Pane::About;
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
        Pane::About => ("About", "Updates, credits and how Berlivo is put together."),
    }
}

fn sidebar(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    // Brand
    ui.horizontal(|ui| {
        draw_logo(ui, p, 32.0, true);
        ui.vertical(|ui| {
            ui.add_space(1.0);
            label(ui, "BERLIVO", 16.0, p.text, true);
            ui.add_space(-6.0);
            label(ui, "cloud voice harness", 10.5, p.faint, false);
        });
    });
    ui.add_space(12.0);

    // Status card
    let state = app.state;
    let (title, sub, color) = match state {
        EngineState::Idle => {
            let route = if app.settings.routing.smart_code_switch
                && app.effective_language().eq_ignore_ascii_case("auto")
                && app.effective_model().provider == ProviderId::Groq
            {
                "Auto → Gemini first, Groq fallback".to_owned()
            } else {
                format!(
                    "{} · {}",
                    app.effective_model().provider.display_name(),
                    app.effective_model().model
                )
            };
            ("Ready to listen".to_owned(), route, p.success)
        }
        EngineState::Recording => (
            if app.rec_meta.as_ref().is_some_and(|m| m.locked) {
                "Recording · hands-free".to_owned()
            } else {
                "Recording".to_owned()
            },
            "Release or press the shortcut to finish".to_owned(),
            p.danger,
        ),
        EngineState::Transcribing => ("Transcribing".to_owned(), app.busy_label.clone(), p.info),
    };
    let card_resp = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(12)
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 4.0, color);
                label(ui, title, 13.0, p.text, true);
            });
            label(ui, sub, 11.0, p.muted, false);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                label(ui, "Shortcut", 10.5, p.faint, false);
                keycap(ui, p, &app.settings.general.dictation_hotkey);
            });
        })
        .response
        .interact(Sense::click());
    if card_resp.clicked() {
        app.ui.pane = Pane::Dictate;
    }
    ui.add_space(10.0);

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        section_label(ui, p, "Workspace");
        for pane in [
            Pane::Dictate,
            Pane::History,
            Pane::Vocabulary,
            Pane::Modes,
            Pane::Meetings,
        ] {
            nav_item(app, ui, p, pane);
        }
        ui.add_space(8.0);
        section_label(ui, p, "Configure");
        for pane in [
            Pane::Capture,
            Pane::Models,
            Pane::Labs,
            Pane::Settings,
            Pane::About,
        ] {
            nav_item(app, ui, p, pane);
        }
    });

    // Footer pinned to the bottom of the sidebar.
    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            label(ui, format!("Berlivo v{VERSION}"), 10.5, p.faint, false);
            label(ui, "· Hex 3.9 parity", 10.5, p.faint, false);
        });
        hairline(ui, p);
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
            10.5,
            p.muted,
            false,
        );
        ui.add_space(2.0);
    });
}

/// Crisp vector icons drawn with the painter so they never depend on glyphs
/// missing from the system font.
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
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    if selected {
        painter.rect_filled(rect, CornerRadius::same(10), p.accent_soft);
        let bar = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + 9.0),
            Vec2::new(3.0, rect.height() - 18.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(10), p.card);
    }
    let fg = if selected { p.text } else { p.muted };
    draw_pane_icon(
        &painter,
        Pos2::new(rect.left() + 20.0, rect.center().y),
        pane,
        if selected { p.accent } else { p.muted },
    );
    painter.text(
        Pos2::new(rect.left() + 40.0, rect.center().y),
        Align2::LEFT_CENTER,
        pane_name(pane),
        if selected {
            semibold(13.5)
        } else {
            FontId::new(13.5, FontFamily::Proportional)
        },
        fg,
    );
    match pane {
        Pane::History => {
            let count = app.history.entries.len();
            if count > 0 {
                painter.text(
                    Pos2::new(rect.right() - 10.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    FontId::new(11.0, FontFamily::Proportional),
                    p.faint,
                );
            }
        }
        Pane::Meetings if app.meeting_recorder.is_some() => {
            painter.circle_filled(
                Pos2::new(rect.right() - 14.0, rect.center().y),
                4.0,
                p.danger,
            );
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

        // Hero card: recording stage + route column.
        let hero = Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(
                if app.state == EngineState::Recording { 1.5_f32 } else { 1.0_f32 },
                if app.state == EngineState::Recording { p.danger } else { p.border },
            ))
            .corner_radius(16)
            .inner_margin(Margin::same(20));
        hero.show(ui, |ui| {
            let full_width = ui.available_width();
            ui.horizontal(|ui| {
                let route_width = 300.0;
                let left_width = (full_width - route_width - 16.0).max(360.0);
                ui.allocate_ui_with_layout(Vec2::new(left_width, 250.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(left_width);
                    ui.set_max_width(left_width);
                    let (chip_text, chip_fg, chip_bg, headline, subline) = match app.state {
                        EngineState::Idle => (
                            "READY",
                            p.success,
                            p.success_bg,
                            "Speak once. We handle the rest.".to_owned(),
                            format!(
                                "Hold {} to dictate, or start below. {}",
                                app.settings.general.dictation_hotkey,
                                if app.rec_meta.as_ref().is_some_and(|m| m.locked) { "" } else { "Double-tap for hands-free." }
                            ),
                        ),
                        EngineState::Recording => (
                            "RECORDING",
                            p.danger,
                            p.danger_bg,
                            if app.rec_meta.as_ref().is_some_and(|m| m.locked) { "Listening — hands-free".to_owned() } else { "Listening…".to_owned() },
                            "Speak naturally. Press the shortcut again or Stop when you're done.".to_owned(),
                        ),
                        EngineState::Transcribing => (
                            "TRANSCRIBING",
                            p.info,
                            p.info_bg,
                            "Turning speech into text…".to_owned(),
                            app.busy_label.clone(),
                        ),
                    };
                    ui.horizontal(|ui| {
                        pill(ui, chip_text, chip_fg, chip_bg);
                        label(ui, format!("{} / {}", selection.provider.display_name(), selection.model), 11.5, p.faint, false);
                    });
                    ui.add_space(4.0);
                    label(ui, headline, 24.0, p.text, true);
                    ui.add_space(-2.0);
                    label(ui, subline, 12.5, p.muted, false);
                    ui.add_space(10.0);
                    // Waveform + timer
                    let wave_width = (left_width - 108.0).clamp(140.0, 440.0);
                    ui.horizontal(|ui| {
                        waveform(ui, p, app, wave_width, 50.0);
                        let timer = match app.state {
                            EngineState::Recording => format_duration(app.rec_started.map(|t| t.elapsed()).unwrap_or_default()),
                            _ => format_duration(Duration::from_millis(app.last_result.as_ref().map(|r| r.duration_ms).unwrap_or(0))),
                        };
                        let caption = match app.state {
                            EngineState::Idle => "last take",
                            EngineState::Recording => "elapsed",
                            EngineState::Transcribing => "uploading",
                        };
                        let (t_rect, _) = ui.allocate_exact_size(Vec2::new(76.0, 44.0), Sense::hover());
                        let painter = ui.painter().with_clip_rect(ui.clip_rect());
                        painter.text(
                            Pos2::new(t_rect.left() + 6.0, t_rect.top() + 14.0),
                            Align2::LEFT_CENTER,
                            timer,
                            FontId::new(21.0, FontFamily::Proportional),
                            if app.state == EngineState::Recording { p.danger } else { p.text },
                        );
                        painter.text(
                            Pos2::new(t_rect.left() + 6.0, t_rect.top() + 34.0),
                            Align2::LEFT_CENTER,
                            caption,
                            FontId::new(10.5, FontFamily::Proportional),
                            p.faint,
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        match app.state {
                            EngineState::Idle => {
                                let raw_label = if app.ui.raw_next { "Start raw dictation" } else { "Start dictation" };
                                if primary_button(ui, p, raw_label).clicked() {
                                    let raw = app.ui.raw_next;
                                    if let Err(error) = app.start_recording(raw, true, false, None, None, None, None, crate::messages::HotkeyAction::Main) {
                                        app.last_error = Some(error);
                                    }
                                }
                                let raw_sel = app.ui.raw_next;
                                if chip(ui, p, "Raw (skip Output)", raw_sel).clicked() {
                                    app.ui.raw_next = !raw_sel;
                                }
                                if !app.settings.audio.sound_effects {
                                    label(ui, "Tones off", 11.5, p.faint, false);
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
                                primary_enabled(ui, p, "Transcribing…", false);
                            }
                        }
                        if app.last_result.is_some()
                            && app.state == EngineState::Idle
                            && ghost_button(ui, p, "Paste last").clicked()
                        {
                            let _ = app.paste_last();
                        }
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
                        Frame::new().fill(p.input).corner_radius(8).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(egui::Label::new(RichText::new(format!("live · {tail}")).size(12.0).color(p.info)).selectable(false));
                        });
                    }
                });
                ui.add_space(14.0);
                // Route column (fixed-width allocation so text wraps inside the card)
                ui.allocate_ui_with_layout(Vec2::new(route_width, 250.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(route_width);
                ui.set_max_width(route_width);
                Frame::new()
                    .fill(p.input)
                    .stroke(Stroke::new(1.0_f32, p.border_soft))
                    .corner_radius(12)
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        let route_inner = route_width - 28.0;
                        ui.set_width(route_inner);
                        ui.set_max_width(route_inner);
                        label(ui, "ROUTE FOR THIS DICTATION", 10.5, p.faint, true);
                        ui.add_space(4.0);
                        let language_auto = language.is_empty() || language.eq_ignore_ascii_case("auto") || language.eq_ignore_ascii_case("multi");
                        let gemini_first = policy.smart_code_switch && language_auto && selection.provider == ProviderId::Groq;
                        let (primary_provider, primary_model) = if gemini_first {
                            (ProviderId::Gemini, policy.models.get(&ProviderId::Gemini).cloned().unwrap_or_else(|| "gemini-transcribe-1".into()))
                        } else {
                            (selection.provider.clone(), selection.model.clone())
                        };
                        let primary_name = catalog_model(primary_provider.clone(), &primary_model)
                            .map(|m| m.name)
                            .unwrap_or_else(|| primary_model.clone());
                        ui.horizontal(|ui| {
                            pill(ui, "PRIMARY", p.on_accent, p.accent);
                            label(ui, primary_provider.display_name(), 11.5, p.faint, false);
                        });
                        ui.add_space(2.0);
                        label(ui, primary_name, 17.0, p.text, true);
                        label(
                            ui,
                            if gemini_first { "Auto language: Gemini first for mixed Indonesian/English" } else { "Your selected speech model" },
                            11.5,
                            p.muted,
                            false,
                        );
                        ui.add_space(8.0);
                        label(ui, "Fallback chain", 11.0, p.faint, true);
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
                            label(ui, "None — single provider", 11.5, p.muted, false);
                        }
                        for (index, (provider, model)) in fallbacks.iter().enumerate() {
                            let model_name = catalog_model(provider.clone(), model).map(|m| m.name).unwrap_or_else(|| model.clone());
                            ui.horizontal(|ui| {
                                label(ui, format!("{}", index + 1), 11.0, p.faint, false);
                                label(ui, format!("{} · {}", provider.display_name(), model_name), 11.5, p.muted, false);
                            });
                        }
                        ui.add_space(8.0);
                        hairline(ui, p);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            label(ui, "Language", 12.0, p.muted, false);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let options = language_options();
                                let current = language.clone();
                                let selected_text = options.iter().find(|(v, _)| v.eq_ignore_ascii_case(&current) || (current.eq_ignore_ascii_case("auto") && v == "auto")).map(|(_, l)| l.clone()).unwrap_or_else(|| current.clone());
                                if let Some(chosen) = combo_box(ui, p, "dictate-language", &selected_text, &options, &current, 150.0) {
                                    app.settings.general.language = chosen;
                                    app.save_settings();
                                }
                            });
                        });
                        ui.add_space(2.0);
                        let mut smart = policy.smart_code_switch;
                        setting_row(ui, p, "Smart code-switching", "Auto → Gemini first, fallback to Groq", |ui| {
                            if toggle(ui, p, &mut smart).changed() {
                                app.settings.routing.smart_code_switch = smart;
                                app.save_settings();
                            }
                        });
                        ui.add_space(2.0);
                        let mut boost = app.settings.output.vocabulary_boost;
                        if boost != VocabularyBoost::Off {
                            label(ui, format!("Vocabulary: {} terms boost recognition", app.settings.vocabulary.len()), 11.5, p.faint, false);
                        } else {
                            label(ui, "Vocabulary boost is off", 11.5, p.faint, false);
                        }
                        let _ = &mut boost;
                    });
                });
            });
        });
        ui.add_space(14.0);

        // Stats strip (History stats labs)
        if app.settings.labs.history_stats && app.settings.labs.history_stats_strip {
            let stats = app.history.stats(berlivo_core::provider::now_ms() - 30 * 86_400_000, berlivo_core::provider::now_ms(), app.settings.general.typing_wpm);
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
                    if ghost_button(ui, p, "Copy").clicked() {
                        let _ = crate::platform::set_clipboard_text(&app.ui.scratchpad);
                        app.toast("Scratchpad copied.");
                    }
                    if ghost_button(ui, p, "Clear").clicked() {
                        app.ui.scratchpad.clear();
                    }
                    if ghost_button(ui, p, "Paste last here").clicked() {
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
            multiline_input(ui, p, &mut app.ui.scratchpad, "Your dictated text appears here when Berlivo has focus…", 4, ui.available_width() - 4.0);
        });
        ui.add_space(14.0);

        // Recent dictations
        if !app.history.entries.is_empty() {
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    label(ui, "Recent dictations", 15.0, p.text, true);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, p, "Open history →").clicked() {
                            app.ui.pane = Pane::History;
                        }
                    });
                });
                ui.add_space(4.0);
                let entries: Vec<_> = app.history.entries.iter().take(5).cloned().collect();
                for entry in entries {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), p.card_hover);
                    }
                    let preview: String = entry.final_text.chars().take(110).collect();
                    ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y - 7.0), Align2::LEFT_CENTER, preview, FontId::new(13.0, FontFamily::Proportional), p.text);
                    let meta = format!("{} · {} · {} words", entry.application, format_local(entry.timestamp_ms), entry.words());
                    ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y + 10.0), Align2::LEFT_CENTER, meta, FontId::new(11.0, FontFamily::Proportional), p.faint);
                    if let Some(provider) = &entry.provider {
                        ui.painter().text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, provider, FontId::new(11.0, FontFamily::Proportional), p.muted);
                    }
                    if resp.clicked() {
                        app.ui.selected_history = Some(entry.id);
                        app.ui.pane = Pane::History;
                    }
                }
            });
        }
        let _ = ctx;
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

fn waveform(ui: &mut Ui, p: &Palette, app: &BerlivoApp, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(width.min(ui.available_width()), height),
        Sense::hover(),
    );
    let painter = ui.painter().with_clip_rect(rect);
    let bars = 46usize;
    let gap = 4.0;
    let bar_w = ((rect.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);
    let phase = app
        .rec_started
        .map(|t| t.elapsed().as_secs_f32())
        .unwrap_or(0.0);
    for i in 0..bars {
        let x = rect.left() + i as f32 * (bar_w + gap);
        let base = if app.state == EngineState::Recording {
            let wave = ((i as f32 * 0.55 + phase * 7.0).sin() * 0.5 + 0.5).abs();
            (0.12 + app.level * 3.2 * wave).clamp(0.08, 1.0)
        } else if app.state == EngineState::Transcribing {
            ((i as f32 * 0.4 + phase * 5.0).sin().abs() * 0.5 + 0.15).clamp(0.1, 0.7)
        } else {
            0.12 + ((i as f32 * 0.7).sin().abs() * 0.1)
        };
        let h = (height - 6.0) * base;
        let center_y = rect.center().y;
        let bar = Rect::from_min_max(
            Pos2::new(x, center_y - h / 2.0),
            Pos2::new(x + bar_w, center_y + h / 2.0),
        );
        let color = match app.state {
            EngineState::Recording => p.accent,
            EngineState::Transcribing => p.info,
            EngineState::Idle => p.border,
        };
        painter.rect_filled(bar, CornerRadius::same((bar_w / 2.0) as u8), color);
    }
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
            Frame::new()
                .fill(p.card)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(12)
                .inner_margin(Margin::symmetric(14, 10))
                .show(col, |ui| {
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
                if ghost_button(ui, p, "Copy").clicked() {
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
        Frame::new()
            .fill(p.input)
            .stroke(Stroke::new(1.0_f32, p.border_soft))
            .corner_radius(10)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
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
                p.faint,
                false,
            );
            label(ui, "·", 11.5, p.faint, false);
            label(
                ui,
                format!("{} words", result.final_text.split_whitespace().count()),
                11.5,
                p.faint,
                false,
            );
            label(ui, "·", 11.5, p.faint, false);
            label(
                ui,
                format!("{} ms cloud latency", result.latency_ms),
                11.5,
                p.faint,
                false,
            );
            label(ui, "·", 11.5, p.faint, false);
            label(ui, format!("mode: {}", result.mode), 11.5, p.faint, false);
            if !result.application.is_empty() {
                label(ui, "·", 11.5, p.faint, false);
                label(
                    ui,
                    format!("from {}", result.application),
                    11.5,
                    p.faint,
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
    // Header controls
    ui.horizontal(|ui| {
        let resp = text_input(ui, p, &mut app.ui.history_search, "Search history…", 300.0);
        let _ = resp;
        if chip(
            ui,
            p,
            if app.ui.history_oldest_first {
                "Oldest first"
            } else {
                "Newest first"
            },
            false,
        )
        .clicked()
        {
            app.ui.history_oldest_first = !app.ui.history_oldest_first;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
            if !app.history.entries.is_empty() && danger_button(ui, p, "Clear history…").clicked()
            {
                app.ui.confirm_clear_history = true;
            }
        });
    });
    ui.add_space(8.0);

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
        let stats = app
            .history
            .stats(now - 30 * 86_400_000, now, app.settings.general.typing_wpm);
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
                                Vec2::new(list_w - 10.0, 76.0),
                                Sense::click(),
                            );
                            let painter = ui.painter().with_clip_rect(ui.clip_rect());
                            if selected {
                                painter.rect_filled(rect, CornerRadius::same(10), p.accent_soft);
                                painter.rect_stroke(
                                    rect,
                                    CornerRadius::same(10),
                                    Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6)),
                                    egui::StrokeKind::Inside,
                                );
                            } else if resp.hovered() {
                                painter.rect_filled(rect, CornerRadius::same(10), p.card_hover);
                            }
                            let text_x = rect.left() + 12.0;
                            let top_y = rect.top() + 15.0;
                            let app_name = if entry.application.is_empty() {
                                "unknown"
                            } else {
                                &entry.application
                            };
                            painter.text(
                                Pos2::new(text_x, top_y),
                                Align2::LEFT_CENTER,
                                app_name,
                                semibold(12.0),
                                if selected { p.accent } else { p.muted },
                            );
                            let time = format_local(entry.timestamp_ms);
                            painter.text(
                                Pos2::new(rect.right() - 10.0, top_y),
                                Align2::RIGHT_CENTER,
                                time,
                                FontId::new(10.5, FontFamily::Proportional),
                                p.faint,
                            );
                            let preview: String = {
                                let full = if app.ui.history_show_raw {
                                    entry.raw_text.as_deref().unwrap_or(&entry.final_text)
                                } else {
                                    &entry.final_text
                                };
                                let mut s: String = full.chars().take(68).collect();
                                if full.chars().count() > 68 {
                                    s.push('…');
                                }
                                s
                            };
                            painter.text(
                                Pos2::new(text_x, rect.top() + 38.0),
                                Align2::LEFT_CENTER,
                                preview,
                                FontId::new(12.5, FontFamily::Proportional),
                                p.text,
                            );
                            let meta = format!(
                                "{} words · {} ms · {}",
                                entry.words(),
                                entry.latency_ms,
                                entry.mode
                            );
                            painter.text(
                                Pos2::new(text_x, rect.bottom() - 14.0),
                                Align2::LEFT_CENTER,
                                meta,
                                FontId::new(10.5, FontFamily::Proportional),
                                p.faint,
                            );
                            if entry.has_recording() {
                                painter.circle_filled(
                                    Pos2::new(rect.right() - 14.0, rect.bottom() - 14.0),
                                    3.0,
                                    p.success,
                                );
                            }
                            if resp.clicked() {
                                app.ui.selected_history = Some(entry.id);
                                app.ui.history_rewrite = None;
                            }
                        }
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
    ScrollArea::vertical()
        .id_salt("history-detail")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            card(ui, p, |ui| {
                ui.set_width(ui.available_width());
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
                            12.0,
                            p.muted,
                            false,
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, p, "Delete")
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
                        if chip(ui, p, "Final text", !app.ui.history_show_raw).clicked() {
                            app.ui.history_show_raw = false;
                        }
                        if chip(ui, p, "Raw transcript", app.ui.history_show_raw).clicked() {
                            app.ui.history_show_raw = true;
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
                Frame::new()
                    .fill(p.input)
                    .stroke(Stroke::new(1.0_f32, p.border_soft))
                    .corner_radius(10)
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(RichText::new(text).size(14.5).color(p.text))
                                .selectable(true)
                                .wrap(),
                        );
                    });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, p, "Copy").clicked() {
                        let _ = crate::platform::set_clipboard_text(text);
                        app.toast("Copied transcript.");
                    }
                    if secondary_button(ui, p, "Paste").clicked() {
                        app.paste_specific(text);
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
                        pill(
                            ui,
                            &format!(
                                "{}{}",
                                provider,
                                entry
                                    .model
                                    .as_deref()
                                    .map(|m| format!(" / {m}"))
                                    .unwrap_or_default()
                            ),
                            p.info,
                            p.info_bg,
                        );
                    }
                    if let Some(language) = &entry.language {
                        pill(ui, language, p.muted, p.input);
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
                        11.5,
                        p.faint,
                        false,
                    );
                });
                if entry.has_recording() {
                    ui.add_space(4.0);
                    label(
                        ui,
                        format!(
                            "Recording kept: {}",
                            entry.recording.clone().unwrap_or_default()
                        ),
                        11.0,
                        p.faint,
                        false,
                    );
                } else if app.settings.labs.keep_recordings {
                    label(ui, "No kept audio for this entry.", 11.0, p.faint, false);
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
            if !app.settings.labs.history_actions {
                ui.add_space(4.0);
                label(
                    ui,
                    "Tip: Labs › History actions adds compare/rewrite buttons here.",
                    11.5,
                    p.faint,
                    false,
                );
            }
        });
}

// ---------------------------------------------------------------------------
// Vocabulary pane

fn pane_vocabulary(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("vocab-scroll").auto_shrink([false, false]).show(ui, |ui| {
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Add a term", 15.0, p.text, true);
            label(ui, "Berlivo sends these to Gemini as custom vocabulary (up to 1,000 terms) and Groq as a Whisper prompt. “Sounds like” spellings are also replaced locally after transcription.", 12.0, p.muted, false);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let term_resp = text_input(ui, p, &mut app.ui.vocab_term, "Term, e.g. Jarimatika", 200.0);
                if term_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    app.add_vocab_entry();
                }
                text_input(ui, p, &mut app.ui.vocab_sounds, "Misheard spellings, comma-separated (optional)", 300.0);
                if primary_button(ui, p, "Add term").clicked() {
                    app.add_vocab_entry();
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                label(ui, "Boost", 12.0, p.muted, false);
                for (boost, label_text) in [
                    (VocabularyBoost::Off, "Off"),
                    (VocabularyBoost::Light, "Light"),
                    (VocabularyBoost::Normal, "Normal"),
                    (VocabularyBoost::Strong, "Strong"),
                ] {
                    let selected = app.settings.output.vocabulary_boost == boost;
                    if chip(ui, p, label_text, selected).clicked() {
                        app.settings.output.vocabulary_boost = boost;
                        app.save_settings();
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.settings.labs.vocabulary_files {
                        if secondary_button(ui, p, "Import CSV").clicked() {
                            app.import_vocab_csv();
                        }
                        if secondary_button(ui, p, "Export CSV").clicked() {
                            app.export_vocab_csv();
                        }
                    } else {
                        label(ui, "Enable Labs › Vocabulary CSV for import/export", 11.0, p.faint, false);
                    }
                });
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
            });
            ui.add_space(6.0);
            if app.settings.vocabulary.is_empty() {
                label(ui, "No terms yet. Add the people, products and projects you say often.", 13.0, p.muted, false);
            }
            let mut remove: Option<String> = None;
            for entry in &app.settings.vocabulary {
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    label(ui, &entry.term, 14.0, p.text, true);
                    if entry.sounds_like.is_empty() {
                        label(ui, "no alternate spellings", 11.5, p.faint, false);
                    } else {
                        for spelling in &entry.sounds_like {
                            pill(ui, spelling, p.muted, p.input);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, p, "Remove").clicked() {
                            remove = Some(entry.term.clone());
                        }
                    });
                });
                hairline(ui, p);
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
            label(ui, "Gemini Transcribe 1 accepts Indonesian (id-ID) and English (en-US) together and handles code-switching in one utterance. Keep Language on Auto and Smart code-switching on in Models & APIs; vocabulary is passed directly to the model instead of being guessed.", 12.0, p.muted, false);
        });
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
                ui.painter().rect_filled(rect, CornerRadius::same(10), p.accent_soft);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(10), p.card_hover);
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
                    ui.painter().rect_filled(rect, CornerRadius::same(10), p.accent_soft);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(10), p.card_hover);
                }
                let title = if mode.name.trim().is_empty() { "Unnamed mode".to_owned() } else { mode.name.clone() };
                ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 16.0), Align2::LEFT_CENTER, title, semibold(13.5), p.text);
                let mut scope: Vec<String> = mode.applications.iter().take(2).cloned().collect();
                scope.extend(mode.browser_hosts.iter().take(2).cloned());
                let meta = if scope.is_empty() { "No apps or sites yet".to_owned() } else { scope.join(", ") };
                ui.painter().text(Pos2::new(rect.left() + 12.0, rect.top() + 32.0), Align2::LEFT_CENTER, meta, FontId::new(11.0, FontFamily::Proportional), p.faint);
                if resp.clicked() && app.ui.modes_selected != Some(index) {
                    app.ui.modes_selected = Some(index);
                    app.sync_mode_editor();
                }
            }
            ui.add_space(10.0);
            text_input(ui, p, &mut app.ui.new_mode_name, "New mode name…", list_w - 20.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, p, "Add mode").clicked() {
                    app.add_mode();
                }
                if app.ui.modes_selected.is_some() && ghost_button(ui, p, "Delete").clicked() {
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
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            label(ui, if is_global { "Global mode" } else { "Custom mode" }, 15.5, p.text, true);
                            label(ui, if is_global { "Applies everywhere unless a custom mode matches." } else { "Applies when the focused app or website matches." }, 12.0, p.muted, false);
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        label(ui, "Name", 12.0, p.muted, false);
                        if !is_global {
                            if text_input(ui, p, &mut app.ui.mode_editor.name, "Mode name", 220.0).changed() {
                                app.ui.mode_editor.dirty = true;
                            }
                        } else {
                            label(ui, "Global", 13.5, p.text, true);
                        }
                    });
                    if !is_global {
                        ui.add_space(6.0);
                        ui.columns(2, |cols| {
                            let w0 = cols[0].available_width() - 4.0;
                            cols[0].vertical(|ui| {
                                label(ui, "Applications (one per line: slack.exe)", 12.0, p.muted, false);
                                if multiline_input(ui, p, &mut app.ui.mode_editor.apps, "slack.exe\nopencode-desktop", 3, w0).changed() {
                                    app.ui.mode_editor.dirty = true;
                                }
                            });
                            let w1 = cols[1].available_width() - 4.0;
                            cols[1].vertical(|ui| {
                                label(ui, "Website hosts (one per line)", 12.0, p.muted, false);
                                if multiline_input(ui, p, &mut app.ui.mode_editor.hosts, "docs.google.com\nmail.google.com", 3, w1).changed() {
                                    app.ui.mode_editor.dirty = true;
                                }
                            });
                        });
                    }
                });
                ui.add_space(10.0);
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    label(ui, "Corrections", 15.0, p.text, true);
                    label(ui, "One replacement per line as `heard => wanted`. Whole words, case-insensitive, longest match wins.", 12.0, p.muted, false);
                    ui.add_space(6.0);
                    if multiline_input(ui, p, &mut app.ui.mode_editor.replacements, "thank you => cheers\nopen coat => OpenCode", 4, ui.available_width() - 4.0).changed() {
                        app.ui.mode_editor.dirty = true;
                    }
                });
                ui.add_space(10.0);
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    label(ui, "Transformations", 15.0, p.text, true);
                    label(ui, "Deterministic text passes applied after corrections and before AI rewriting.", 12.0, p.muted, false);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (id, display) in BUILTIN_TRANSFORMATIONS {
                            let mut on = app.ui.mode_editor.transformations.iter().any(|t| t == id);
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
                });
                ui.add_space(10.0);
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    label(ui, "AI rewrite", 15.0, p.text, true);
                    let mut enabled = app.ui.mode_editor.rewrite_enabled;
                    setting_row(ui, p, "Rewrite with a cloud text model", "Uses Gemini 3.5 Flash-Lite by default; falls back to Groq's chat model.", |ui| {
                        if toggle(ui, p, &mut enabled).changed() {
                            app.ui.mode_editor.rewrite_enabled = enabled;
                            app.ui.mode_editor.dirty = true;
                        }
                    });
                    if app.ui.mode_editor.rewrite_enabled {
                        label(ui, "Instruction", 12.0, p.muted, false);
                        if multiline_input(ui, p, &mut app.ui.mode_editor.prompt, "Rewrite the transcript into clear, natural text…", 3, ui.available_width() - 4.0).changed() {
                            app.ui.mode_editor.dirty = true;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            label(ui, "Model", 12.0, p.muted, false);
                            if text_input(ui, p, &mut app.ui.mode_editor.model, "gemini/gemini-3.5-flash-lite (default)", 240.0).changed() {
                                app.ui.mode_editor.dirty = true;
                            }
                            label(ui, "Deadline", 12.0, p.muted, false);
                            label(ui, "30 s", 12.0, p.text, false);
                        });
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
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_enabled(ui, p, "Save mode", app.ui.mode_editor.dirty).clicked() {
                        app.commit_mode_editor();
                    }
                    if secondary_button(ui, p, "Try it (deterministic steps)").clicked() {
                        app.test_mode();
                    }
                    if app.ui.mode_editor.dirty {
                        label(ui, "Unsaved changes", 12.0, p.warn, false);
                    }
                });
                ui.add_space(10.0);
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    label(ui, "Try it", 15.0, p.text, true);
                    label(ui, "Paste a raw sample; Try runs local cleanup, vocabulary, corrections and transformations instantly. AI rewriting is skipped in this preview.", 12.0, p.muted, false);
                    ui.add_space(6.0);
                    if multiline_input(ui, p, &mut app.ui.mode_editor.test_input, "um, push the api to github and thank you", 3, ui.available_width() - 4.0).changed() {
                        // no dirty flag; preview only
                    }
                    if !app.ui.mode_editor.test_output.is_empty() {
                        ui.add_space(6.0);
                        Frame::new().fill(p.success_bg).corner_radius(10).inner_margin(Margin::same(12)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            label(ui, "Result", 11.0, p.success, true);
                            ui.add(egui::Label::new(RichText::new(&app.ui.mode_editor.test_output).size(13.5).color(p.text)).selectable(true).wrap());
                        });
                    }
                });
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
            pill(ui, &format!("REC {}", format_duration(elapsed)), p.danger, p.danger_bg);
            waveform_static(ui, p, app.meeting_level, 150.0, 22.0, true);
        } else if app.meeting_transcribing.is_some() {
            pill(ui, "Transcribing meeting…", p.info, p.info_bg);
        } else {
            if primary_button(ui, p, "Record meeting").clicked() {
                if let Err(error) = app.start_meeting_recording() {
                    app.ui.meeting_msg = Some(error);
                }
            }
            label(ui, "Records your microphone. Gemini Transcribe 1 labels speakers and handles mixed Indonesian/English.", 12.0, p.muted, false);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if chip(ui, p, "Options", app.ui.meeting_selected.is_none()).clicked() {
                app.ui.meeting_selected = None;
                app.ui.meeting_msg = None;
            }
        });
    });
    if let Some(message) = &app.ui.meeting_msg {
        ui.add_space(4.0);
        label(ui, message, 12.0, p.info, false);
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
                text_input(
                    ui,
                    p,
                    &mut app.ui.meeting_search,
                    "Search meetings…",
                    list_w - 10.0,
                );
                ui.add_space(6.0);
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
                                Vec2::new(list_w - 10.0, 82.0),
                                Sense::click(),
                            );
                            let painter = ui.painter().with_clip_rect(ui.clip_rect());
                            if selected {
                                painter.rect_filled(rect, CornerRadius::same(10), p.accent_soft);
                                painter.rect_stroke(
                                    rect,
                                    CornerRadius::same(10),
                                    Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6)),
                                    egui::StrokeKind::Inside,
                                );
                            } else if resp.hovered() {
                                painter.rect_filled(rect, CornerRadius::same(10), p.card_hover);
                            }
                            let title: String = meeting.title.chars().take(34).collect();
                            painter.text(
                                Pos2::new(rect.left() + 12.0, rect.top() + 16.0),
                                Align2::LEFT_CENTER,
                                title,
                                semibold(13.0),
                                p.text,
                            );
                            let date = format_local(meeting.started_at_ms);
                            painter.text(
                                Pos2::new(rect.left() + 12.0, rect.top() + 36.0),
                                Align2::LEFT_CENTER,
                                format!("{date} · {}", meeting.duration_label()),
                                FontId::new(11.0, FontFamily::Proportional),
                                p.faint,
                            );
                            let preview: String = meeting.preview(54);
                            let preview = if preview.is_empty() {
                                status_label(meeting.status).to_owned()
                            } else {
                                preview
                            };
                            painter.text(
                                Pos2::new(rect.left() + 12.0, rect.top() + 55.0),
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
                                painter.text(
                                    Pos2::new(rect.left() + 12.0, rect.bottom() - 11.0),
                                    Align2::LEFT_CENTER,
                                    tags,
                                    FontId::new(10.5, FontFamily::Proportional),
                                    p.info,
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
            ui.add_space(6.0);
            label(ui, "System audio capture (WASAPI loopback for the other side of a call) is on the parity checklist as remaining work; mic-only transcripts still label speakers with Gemini diarization.", 11.5, p.faint, false);
        });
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
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, &meeting.title, 19.0, p.text, true);
                    label(ui, format!("{}  ·  {}  ·  {} turns", format_local(meeting.started_at_ms), meeting.duration_label(), meeting.segments.len()), 12.0, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_button(ui, p, "Delete…").clicked() {
                        app.ui.confirm_delete_meeting = Some(meeting.id.clone());
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(provider) = &meeting.provider {
                    pill(ui, &format!("{}{}", provider, meeting.model.as_deref().map(|m| format!(" / {m}")).unwrap_or_default()), p.info, p.info_bg);
                }
                pill(ui, status_label(meeting.status), if meeting.status == MeetingStatus::Failed { p.danger } else { p.success }, if meeting.status == MeetingStatus::Failed { p.danger_bg } else { p.success_bg });
                if meeting.audio_retained {
                    pill(ui, "audio kept", p.muted, p.input);
                }
                if let Some(tags) = meeting.tags.first() {
                    let _ = tags;
                    pill(ui, &format!("{} tags", meeting.tags.len()), p.info, p.input);
                }
            });
            ui.add_space(8.0);
            if let Some(error) = &meeting.error {
                tinted_card(ui, p, p.danger_bg, p.danger.gamma_multiply(0.5), |ui| {
                    label(ui, format!("Last attempt failed: {error}"), 12.0, p.danger, false);
                });
                ui.add_space(6.0);
            }
            // Tags editor
            if app.settings.meetings.tags_enabled {
                ui.horizontal_wrapped(|ui| {
                    label(ui, "Tags", 12.0, p.muted, false);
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
                    text_input(ui, p, &mut app.ui.meeting_tag_input, "add tag…", 110.0);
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
                ui.add_space(6.0);
            }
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
                    text_input(ui, p, &mut app.ui.meeting_retranscribe_lang, "language (auto)", 110.0);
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
                    tinted_card(ui, p, p.danger_bg, p.danger.gamma_multiply(0.6), |ui| {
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
                    });
                }
            }
        });
        ui.add_space(10.0);
        if meeting.status == MeetingStatus::Transcribing || meeting.status == MeetingStatus::Recording {
            tinted_card(ui, p, p.info_bg, p.info.gamma_multiply(0.4), |ui| {
                label(ui, if meeting.status == MeetingStatus::Recording { "Recording in progress — stop it from the top bar when the call ends." } else { "Transcribing with Gemini… the transcript and notes will appear here when ready." }, 13.0, p.text, false);
            });
            ui.add_space(10.0);
        }
        if meeting.notes.is_some() || meeting.summary.is_some() {
            card(ui, p, |ui| {
                ui.set_width(ui.available_width());
                label(ui, "Notes", 15.0, p.text, true);
                ui.add_space(3.0);
                let notes = meeting.notes.clone().or_else(|| meeting.summary.clone()).unwrap_or_default();
                ui.add(egui::Label::new(RichText::new(notes).size(13.5).color(p.text)).wrap().selectable(true));
            });
            ui.add_space(10.0);
        }
        if !meeting.chapters.is_empty() {
            card(ui, p, |ui| {
                ui.set_width(ui.available_width());
                label(ui, "Chapters", 15.0, p.text, true);
                ui.add_space(4.0);
                for chapter in &meeting.chapters {
                    ui.horizontal(|ui| {
                        keycap(ui, p, &format_clock(chapter.start_ms));
                        ui.vertical(|ui| {
                            label(ui, &chapter.title, 13.0, p.text, true);
                            if !chapter.summary.is_empty() {
                                label(ui, &chapter.summary, 11.5, p.muted, false);
                            }
                        });
                    });
                }
            });
            ui.add_space(10.0);
        }
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                label(ui, "Transcript", 15.0, p.text, true);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label(ui, format!("{} turns", meeting.segments.len()), 11.5, p.faint, false);
                });
            });
            ui.add_space(6.0);
            if meeting.segments.is_empty() {
                label(ui, "No transcript turns yet.", 12.5, p.muted, false);
            }
            for segment in &meeting.segments {
                Frame::new()
                    .fill(p.input)
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let color = speaker_color(p, &segment.speaker);
                            Frame::new().fill(color.gamma_multiply(0.18)).corner_radius(7).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
                                label(ui, &segment.speaker, 11.5, color, true);
                            });
                            label(ui, format_clock(segment.start_ms), 11.0, p.faint, false);
                        });
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(RichText::new(&segment.text).size(13.5).color(p.text)).wrap().selectable(true));
                    });
                ui.add_space(4.0);
            }
        });
    });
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
        _ => Color32::from_rgb(196, 155, 255),
    }
}

// ---------------------------------------------------------------------------
// Capture pane

fn pane_capture(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("capture-scroll").auto_shrink([false, false]).show(ui, |ui| {
        tinted_card(ui, p, p.info_bg, p.info.gamma_multiply(0.35), |ui| {
            label(ui, "Screenshots on Windows — Capture", 14.0, p.text, true);
            ui.add_space(2.0);
            label(ui, "Hex's Annotate captures video, audio and OpenCode routing. Berlivo starts with fast full-screen still captures; area/window picking and screen recording are tracked on the parity checklist as remaining work.", 12.0, p.muted, false);
        });
        ui.add_space(12.0);
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Screenshot", 15.0, p.text, true);
            ui.add_space(6.0);
            let mut enabled = app.settings.capture.enabled;
            if setting_toggle(ui, p, "Enable screenshots", "Press the Capture shortcut from any app to save a PNG and copy it to the clipboard.", &mut enabled) {
                app.settings.capture.enabled = enabled;
                app.save_settings();
            }
            ui.add_space(4.0);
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
            ui.add_space(6.0);
            label(ui, "Save folder", 12.0, p.muted, false);
            let mut folder = app.settings.capture.folder.clone().unwrap_or_default();
            if text_input(ui, p, &mut folder, default_capture_folder(app).to_string_lossy().as_ref(), ui.available_width() - 16.0).changed() {
                app.settings.capture.folder = if folder.trim().is_empty() { None } else { Some(folder.trim().to_owned()) };
                app.save_settings();
            }
            ui.add_space(8.0);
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
            if let Some(message) = &app.ui.capture_msg {
                ui.add_space(6.0);
                label(ui, message, 12.0, p.info, false);
            }
        });
        ui.add_space(12.0);
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "What Hex's Capture does", 15.0, p.text, true);
            ui.add_space(4.0);
            for (title, state, color) in [
                ("Global shortcut opens a capture", "Done · F9 (configurable)", p.success),
                ("Still screenshot saved to folder", "Done · Windows GDI, PNG", p.success),
                ("Screenshot copied to clipboard", "Done · toggled above", p.success),
                ("Area / window picker", "Todo", p.warn),
                ("Screen recording with video + mic", "Todo", p.warn),
                ("Annotate drawing, narration & contact sheet", "Todo", p.warn),
                ("Route captures to OpenCode sessions", "N/A — no OpenCode dependency", p.faint),
            ] {
                ui.horizontal(|ui| {
                    pill(ui, state, color, p.input);
                    label(ui, title, 12.5, p.text, false);
                });
            }
        });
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
            let catalog = speech_catalog();
            ui.columns(2, |cols| {
                for (index, model) in catalog.iter().enumerate() {
                    let col = &mut cols[index % 2];
                    let active = selected.provider == model.provider && selected.model == model.id;
                    let frame = Frame::new()
                        .fill(if active { p.accent_soft } else { p.input })
                        .stroke(Stroke::new(1.0_f32, if active { p.accent } else { p.border_soft }))
                        .corner_radius(12)
                        .inner_margin(Margin::same(12));
                    let col_width = col.available_width() - 4.0;
                    let resp = frame
                        .show(col, |ui| {
                            ui.set_width(col_width);
                            ui.horizontal(|ui| {
                                pill(ui, model.provider.display_name(), if active { p.accent } else { p.muted }, p.card);
                                label(ui, &model.quality_label, 11.0, p.faint, false);
                                if app.settings.labs.benchmark_details {
                                    label(ui, "·", 11.0, p.faint, false);
                                    label(ui, &model.speed_label, 11.0, p.faint, false);
                                }
                            });
                            ui.add_space(2.0);
                            label(ui, &model.name, 14.5, p.text, true);
                            label(ui, &model.description, 11.5, p.muted, false);
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if model.supports_code_switching {
                                    pill(ui, "code-switching", p.success, p.success_bg);
                                }
                                if model.supports_diarization {
                                    pill(ui, "diarization", p.info, p.info_bg);
                                }
                                if model.supports_vocabulary {
                                    pill(ui, "vocabulary", p.muted, p.card);
                                }
                                if app.settings.labs.benchmark_details {
                                    label(ui, &model.context_note, 10.5, p.faint, false);
                                }
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if resp.clicked() && !active {
                        app.settings.general.speech_model = model.key();
                        app.model_switched = false;
                        app.save_settings();
                        app.toast(format!("Speech model set to {}", model.name));
                    }
                    col.add_space(8.0);
                }
            });
            ui.add_space(4.0);
            let mut smart = app.settings.routing.smart_code_switch;
            if setting_toggle(ui, p, "Smart code-switching (recommended)", "With Language = Auto and Groq selected, Gemini Transcribe 1 is tried first because A/B testing on mixed Indonesian/English showed it far more accurate than Whisper. Explicit languages and English go to your selected model first; either way the other provider is the fallback.", &mut smart) {
                app.settings.routing.smart_code_switch = smart;
                app.save_settings();
            }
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
                    if primary_button(ui, p, "Refresh quota").clicked() {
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
                    label(ui, format!("{}: {}", report.provider.display_name(), report.detail), 11.5, if report.key_ok { p.muted } else { p.danger }, false);
                }
            }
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
                            pill(col, source_text, color, p.input);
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
                }
            });
        });
    });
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
        ui.horizontal(|ui| {
            label(ui, title, 16.0, p.text, true);
            if status.configured {
                pill(
                    ui,
                    &format!("key {}", status.masked),
                    p.success,
                    p.success_bg,
                );
            } else {
                pill(ui, "no key", p.warn, p.warn_bg);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut enabled = settings_enabled;
                if toggle(ui, p, &mut enabled).changed() {
                    match provider {
                        ProviderId::Groq => app.settings.providers.groq.enabled = enabled,
                        ProviderId::Gemini => app.settings.providers.gemini.enabled = enabled,
                        ProviderId::Custom(_) => {}
                    }
                    app.save_settings();
                }
                label(
                    ui,
                    if settings_enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    },
                    11.5,
                    p.faint,
                    false,
                );
            });
        });
        ui.add_space(6.0);
        label(ui, "API key", 12.0, p.muted, false);
        ui.horizontal(|ui| {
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
                235.0,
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
            if primary_enabled(ui, p, "Save key", !value.trim().is_empty()).clicked() {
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
            if ghost_button(ui, p, "Save endpoint & models").clicked() {
                app.save_settings();
                app.ui.providers.key_message = Some("Provider settings saved.".into());
            }
        });
        if let Some(message) = &app.ui.providers.key_message {
            ui.add_space(2.0);
            label(ui, message, 11.5, p.info, false);
        }
        ui.add_space(8.0);
        label(ui, "Base URL", 11.0, p.muted, false);
        let mut base = base_url;
        let mut speech = speech_model;
        let mut llm = llm_model;
        if text_input(ui, p, &mut base, "https://…", ui.available_width() - 16.0).changed() {
            match provider {
                ProviderId::Groq => app.settings.providers.groq.base_url = base,
                ProviderId::Gemini => app.settings.providers.gemini.base_url = base,
                ProviderId::Custom(_) => {}
            }
        }
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                label(ui, "Fallback speech model", 11.0, p.muted, false);
                let width = ui.available_width() - 16.0;
                if text_input(ui, p, &mut speech, "model id", width).changed() {
                    match provider {
                        ProviderId::Groq => {
                            app.settings.providers.groq.default_speech_model = speech
                        }
                        ProviderId::Gemini => {
                            app.settings.providers.gemini.default_speech_model = speech
                        }
                        ProviderId::Custom(_) => {}
                    }
                }
            });
            cols[1].vertical(|ui| {
                label(ui, "Text model", 11.0, p.muted, false);
                let width = ui.available_width() - 16.0;
                if text_input(ui, p, &mut llm, "model id", width).changed() {
                    match provider {
                        ProviderId::Groq => app.settings.providers.groq.default_llm_model = llm,
                        ProviderId::Gemini => app.settings.providers.gemini.default_llm_model = llm,
                        ProviderId::Custom(_) => {}
                    }
                }
            });
        });
        if let Some(models) = app.ui.providers.remote_models.get(&key).cloned() {
            ui.add_space(8.0);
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

fn support_style(p: &Palette, support: LabSupport) -> (Color32, Color32) {
    match support {
        LabSupport::Implemented => (p.success, p.success_bg),
        LabSupport::CloudAdapted => (p.info, p.info_bg),
        LabSupport::Partial => (p.warn, p.warn_bg),
        LabSupport::Missing => (p.muted, p.input),
        LabSupport::NotApplicable => (p.faint, p.input),
    }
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
            label(ui, format!("Hex 3.9.0 lists 71 Labs on Windows plus macOS/Linux-only ones. Berlivo's registry: {summary}."), 12.0, p.muted, false);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                text_input(ui, p, &mut app.ui.lab_search, "Search labs…", 260.0);
                let mut show_na = app.ui.labs_show_na;
                if chip(ui, p, "Show N/A & platform-only", show_na).clicked() {
                    show_na = !show_na;
                    app.ui.labs_show_na = show_na;
                }
                let mut only_on: Option<&str> = app.ui.lab_category.as_deref();
                let _ = &mut only_on;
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
        let search = app.ui.lab_search.trim().to_lowercase();
        let mut current_category = String::new();
        for lab in LABS {
            let toggleable = app.settings.lab_enabled(lab.id);
            let show_na = app.ui.labs_show_na;
            if matches!(lab.support, LabSupport::NotApplicable | LabSupport::Missing) && !show_na && toggleable.is_none() {
                continue;
            }
            if matches!(lab.support, LabSupport::NotApplicable) && !show_na {
                continue;
            }
            if let Some(cat) = &app.ui.lab_category {
                if !lab.category.eq_ignore_ascii_case(cat) {
                    continue;
                }
            }
            if !search.is_empty()
                && !lab.id.to_lowercase().contains(&search)
                && !lab.name.to_lowercase().contains(&search)
                && !lab.description.to_lowercase().contains(&search)
            {
                continue;
            }
            if current_category != lab.category {
                current_category = lab.category.to_owned();
                ui.add_space(8.0);
                section_label(ui, p, &current_category);
            }
            let (fg, bg) = support_style(p, lab.support);
            Frame::new()
                .fill(p.card)
                .stroke(Stroke::new(1.0_f32, p.border_soft))
                .corner_radius(12)
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                label(ui, lab.name, 13.5, p.text, true);
                                pill(ui, lab.support.label(), fg, bg);
                                label(ui, lab.id, 10.5, p.faint, false);
                            });
                            ui.add_space(-4.0);
                            label(ui, lab.description, 12.0, p.muted, false);
                            if matches!(lab.support, LabSupport::Partial | LabSupport::CloudAdapted | LabSupport::Missing | LabSupport::NotApplicable) {
                                label(ui, format!("Berlivo note: {}", lab.note), 11.0, p.faint, false);
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(mut value) = toggleable {
                                if toggle(ui, p, &mut value).changed() {
                                    let _ = app.settings.set_lab(lab.id, value);
                                    if lab.id == "meeting-tags" {
                                        app.settings.meetings.tags_enabled = value;
                                    }
                                    if lab.id == "meeting-retranscribe" {
                                        app.settings.meetings.retranscribe_enabled = value;
                                    }
                                    if lab.id == "signature" {
                                        // text field is in labs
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
                });
            ui.add_space(4.0);
        }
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
                for (value, text) in [(ShortcutMode::Hold, "Hold"), (ShortcutMode::Toggle, "Toggle")] {
                    if chip(ui, p, text, mode == value).clicked() && mode != value {
                        mode = value;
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
            ui.add_space(4.0);
            hairline(ui, p);
            ui.add_space(6.0);
            let mut change = false;
            let mut sfx = app.settings.audio.sound_effects;
            if setting_toggle(ui, p, "Sound effects", "Play short tones when recording starts and stops and on errors.", &mut sfx) {
                app.settings.audio.sound_effects = sfx;
                change = true;
            }
            let mut volume = app.settings.audio.sound_effect_volume;
            setting_row(ui, p, "Tone volume", "0 turns tones off; 1 is full volume.", |ui| {
                if ui.add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false)).changed() {
                    app.settings.audio.sound_effect_volume = volume;
                    change = true;
                }
                label(ui, format!("{:.0}%", volume * 100.0), 12.0, p.muted, false);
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
                label(ui, "Audio ducking/muting is saved for the Windows audio integration; it does not change system volume yet.", 11.0, p.faint, false);
            });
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
            setting_row(ui, p, "Dictation HUD position", "Where the recording indicator appears on screen. Berlivo draws its HUD in the main window / tray status.", |ui| {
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
            setting_row(ui, p, "Appearance", "System follows Windows' light/dark app mode.", |ui| {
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
            ui.add_space(4.0);
            let mut check = app.settings.updates.check_on_start;
            if setting_toggle(ui, p, "Check for updates on launch", "Reads the latest GitHub Release quietly in the background.", &mut check) {
                app.settings.updates.check_on_start = check;
                app.save_settings();
            }
            ui.add_space(6.0);
            hairline(ui, p);
            ui.add_space(6.0);
            label(ui, "Local API", 15.5, p.text, true);
            label(ui, format!("Berlivo serves the CLI on 127.0.0.1 with an owner-only bearer token. {}", app.api_info.as_ref().map(|a| format!("Listening on port {}.", a.port)).unwrap_or_else(|| "Disabled or unavailable.".into())), 12.0, p.muted, false);
            let mut api_enabled = app.settings.local_api.enabled;
            if setting_toggle(ui, p, "Enable local API", "Changing this takes effect the next time Berlivo starts.", &mut api_enabled) {
                app.settings.local_api.enabled = api_enabled;
                app.save_settings();
            }
        });
    });
}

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
            if app.ui.capture_target == Some(target.clone()) {
                pill(ui, "Press keys… (Esc cancels)", p.accent, p.accent_soft);
                return;
            }
            keycap(ui, p, current);
            if secondary_button(ui, p, "Change").clicked() {
                app.ui.capture_target = Some(target.clone());
            }
            if optional && ghost_button(ui, p, "Clear").clicked() {
                match target {
                    CaptureTarget::PasteLast => app.settings.general.paste_last_hotkey = None,
                    CaptureTarget::Raw => app.settings.general.raw_dictation_hotkey = None,
                    CaptureTarget::Second => app.settings.general.second_dictation_hotkey = None,
                    CaptureTarget::Terminal => app.settings.general.terminal_paste_hotkey = None,
                    CaptureTarget::ModelSwitch => app.settings.general.model_switch_hotkey = None,
                    CaptureTarget::Meeting => app.settings.meetings.hotkey = None,
                    _ => {}
                }
                app.save_settings();
            }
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
            CornerRadius::same((bar_w / 2.0) as u8),
            if active { p.accent } else { p.border },
        );
    }
}

// ---------------------------------------------------------------------------
// About pane and onboarding

fn pane_about(app: &mut BerlivoApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical().id_salt("about-scroll").auto_shrink([false, false]).show(ui, |ui| {
        // Brand + update
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_logo(ui, p, 52.0, true);
                ui.vertical(|ui| {
                    label(ui, "Berlivo", 24.0, p.text, true);
                    label(ui, format!("Version {VERSION} · pure Rust · cloud speech-to-text harness"), 12.5, p.muted, false);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, p, if app.ui.update.checking { "Checking…" } else { "Check for updates" }).clicked() {
                        app.spawn_update_check();
                    }
                });
            });
            ui.add_space(8.0);
            label(ui, "A lightweight desktop voice-to-text harness with Hex's dictation workflow, powered by Groq Whisper and Google Gemini Transcribe instead of a local model.", 13.0, p.muted, false);
            ui.add_space(10.0);
            hairline(ui, p);
            ui.add_space(8.0);
            label(ui, "Updates", 14.0, p.text, true);
            if app.ui.update.checking {
                label(ui, "Checking GitHub Releases…", 12.5, p.info, false);
            } else if let Some(error) = &app.ui.update.error {
                label(ui, format!("Update check failed: {error}"), 12.5, p.warn, false);
            } else if let Some(info) = app.ui.update.info.clone() {
                if info.update_available {
                    tinted_card(ui, p, p.accent_soft, p.accent.gamma_multiply(0.5), |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                label(ui, format!("Berlivo {} is available", info.latest_version), 14.5, p.text, true);
                                label(ui, format!("You have {}. Installs per-user — no UAC prompt, restarts in seconds.", info.current_version), 12.0, p.muted, false);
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
                            label(ui, notes.trim(), 12.0, p.muted, false);
                        }
                    });
                } else {
                    label(ui, format!("You're up to date (latest release: {}).", info.latest_version), 12.5, p.success, false);
                }
                label(ui, format!("Repository {} · channel {:?} · checked just now", app.settings.updates.repo, app.settings.updates.channel), 11.0, p.faint, false);
            } else {
                label(ui, "No update check has run yet. GitHub repository is configured in Settings.", 12.5, p.muted, false);
            }
        });
        ui.add_space(12.0);

        // Parity / credits
        let counts = labs::support_counts();
        let summary = counts.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(" · ");
        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Hex 3.9 parity", 15.5, p.text, true);
            label(ui, format!("Labs registry: {summary}."), 12.5, p.muted, false);
            ui.add_space(4.0);
            label(ui, "Berlivo is a clean-room Rust application. Behaviour-compatible cleanup rules (filler words, spoken formatting, spoken symbols, signature, clipboard phrase, dictation style) are adapted from Hex, MIT licensed, and credited in THIRD_PARTY_NOTICES.md. The living checklist lives in docs/parity-checklist.md.", 12.0, p.muted, false);
            ui.add_space(6.0);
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
        ui.add_space(12.0);

        // Privacy & paths
        ui.columns(2, |cols| {
            let w0 = cols[0].available_width() - 16.0;
            card(&mut cols[0], p, |ui| {
                ui.set_width(w0);
                label(ui, "Where your data lives", 15.0, p.text, true);
                ui.add_space(4.0);
                label(ui, "Settings & history", 11.0, p.faint, true);
                label(ui, app.paths.data_dir.display().to_string(), 11.5, p.muted, false);
                label(ui, "Encrypted keys, logs, local API token", 11.0, p.faint, true);
                label(ui, app.paths.local_dir.display().to_string(), 11.5, p.muted, false);
                label(ui, "Meetings", 11.0, p.faint, true);
                label(ui, app.settings.meetings_dir(&app.paths).display().to_string(), 11.5, p.muted, false);
                ui.add_space(6.0);
                label(ui, "API keys are encrypted with Windows DPAPI (current user only) and never committed to the repository. Audio is sent only to the providers you call.", 11.5, p.muted, false);
            });
            let w1 = cols[1].available_width() - 16.0;
            card(&mut cols[1], p, |ui| {
                ui.set_width(w1);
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
                for (k, v) in rows {
                    label(ui, k, 11.0, p.faint, true);
                    label(ui, v, 11.5, p.muted, false);
                }
            });
        });
        ui.add_space(12.0);

        card(ui, p, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "Keyboard shortcuts", 15.0, p.text, true);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                keycap(ui, p, &app.settings.general.dictation_hotkey);
                label(ui, "Dictate (hold or toggle)", 12.0, p.muted, false);
                ui.add_space(10.0);
                if let Some(paste) = &app.settings.general.paste_last_hotkey {
                    keycap(ui, p, paste);
                    label(ui, "Paste last", 12.0, p.muted, false);
                }
                ui.add_space(10.0);
                keycap(ui, p, &app.settings.general.cancel_hotkey);
                label(ui, "Cancel recording", 12.0, p.muted, false);
                ui.add_space(10.0);
                keycap(ui, p, &app.settings.capture.hotkey);
                label(ui, "Screenshot", 12.0, p.muted, false);
            });
            ui.add_space(6.0);
            label(ui, "CLI: `berlivo status`, `berlivo transcribe file.wav`, `berlivo quota`, `berlivo history --since 7d --json`, `berlivo meetings show latest --md`, `berlivo mcp`.", 11.5, p.faint, false);
        });
    });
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
        .frame(Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(18).inner_margin(Margin::same(26)))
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
                            if status.configured {
                                pill(ui, "Ready", p.success, p.success_bg);
                            } else {
                                pill(ui, "Missing key", p.warn, p.warn_bg);
                            }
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
            .corner_radius(18)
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
