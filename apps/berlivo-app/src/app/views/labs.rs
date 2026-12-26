//! Labs pane — Signal Studio.
//!
//! Header card (search + category chips), a small HUD Lab card, then the lab
//! registry grouped once per category as flat hairline lists in wells.
use eframe::egui::{
    self, Align, CornerRadius, Layout, Margin, Response, RichText, ScrollArea, Sense, Stroke, Ui,
    Vec2,
};

use berlivo_core::labs;
use berlivo_core::labs::{LabSupport, LABS};
use berlivo_core::settings::{DictationStyle, IndicatorPosition};

use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

/// Registry column width (`DESIGN.md` §10 Labs: max 840).
const REGISTRY_MAX_W: f32 = 840.0;
/// Fixed right rail for row toggles / availability text.
const RAIL_W: f32 = 148.0;
/// Measure for 11.5 px row descriptions (≈ 68 ch, matching `PROSE_MEASURE`).
const DESC_MEASURE: f32 = 520.0;
/// Category order, matching the filter chips.
const CATEGORIES: [&str; 12] = [
    "All",
    "Dictation",
    "Output",
    "Models",
    "Audio",
    "History",
    "Meetings",
    "Capture",
    "Vocabulary",
    "API",
    "Files",
    "App",
];

/// Quiet support state: a small lamp dot and a muted mono word, never a badge.
fn support_status(ui: &mut Ui, support: LabSupport) {
    let (color, word) = match support {
        LabSupport::Implemented => (theme::STATUS_READY, "Done"),
        LabSupport::CloudAdapted => (theme::TEXT_SECONDARY, "Cloud"),
        LabSupport::Partial => (theme::STATUS_WARN, "Partial"),
        LabSupport::Missing => (theme::TEXT_MUTED, "Todo"),
        LabSupport::NotApplicable => (theme::TEXT_MUTED, "N/A"),
    };
    let (dot, _) = ui.allocate_exact_size(Vec2::splat(theme::S6), Sense::hover());
    ui.painter().circle_filled(dot.center(), 2.5, color);
    ui.add(
        egui::Label::new(
            RichText::new(word.to_uppercase())
                .font(theme::mono(9.5))
                .color(theme::TEXT_SECONDARY),
        )
        .selectable(false)
        .wrap(),
    );
}

pub(super) fn pane_labs(app: &mut BerlivoApp, ui: &mut Ui) {
    let counts = labs::support_counts();
    let summary = counts
        .iter()
        .map(|(k, v)| format!("{v} {k}"))
        .collect::<Vec<_>>()
        .join(" · ");
    ScrollArea::vertical()
        .id_salt("labs-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Header card: title, registry summary, labeled search, filters.
            ui.scope(|ui| {
                clamp_width(ui, REGISTRY_MAX_W);
                card(ui, |ui| {
                    label(ui, "Lab registry", 14.5, theme::TEXT_PRIMARY, true);
                    ui.add_space(theme::S4);
                    prose(
                        ui,
                        format!("{} labs in the registry: {}.", LABS.len(), summary),
                        12.0,
                        theme::TEXT_SECONDARY,
                    );
                    ui.add_space(theme::S12);
                    field_label(ui, "Search labs");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S8;
                        well_text(
                            ui,
                            "labs-search",
                            &mut app.ui.lab_search,
                            "name, id or description",
                            300.0,
                            theme::sans(13.0),
                        );
                        let mut show_na = app.ui.labs_show_na;
                        if chip(ui, "Show N/A", show_na).clicked() {
                            show_na = !show_na;
                            app.ui.labs_show_na = show_na;
                        }
                    });
                    ui.add_space(theme::S12);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                        for cat in CATEGORIES {
                            let value = if cat == "All" { None } else { Some(cat) };
                            let selected = app.ui.lab_category.as_deref() == value;
                            if chip(ui, cat, selected).clicked() {
                                app.ui.lab_category = value.map(str::to_owned);
                            }
                        }
                    });
                });
            });

            ui.add_space(theme::S24);
            // HUD Lab: position + sound feedback only. Per-lab toggles live in
            // the registry below, which stays the single source of truth.
            ui.scope(|ui| {
                clamp_width(ui, REGISTRY_MAX_W);
                card(ui, |ui| {
                    label(ui, "HUD Lab", 14.5, theme::TEXT_PRIMARY, true);
                    ui.add_space(theme::S4);
                    prose(
                        ui,
                        "Tune the floating recording HUD here. Position applies immediately; the remaining HUD labs are in the list below.",
                        12.0,
                        theme::TEXT_SECONDARY,
                    );
                    ui.add_space(theme::S8);
                    let mut position = app.settings.general.indicator_position;
                    setting_row(
                        ui,
                        "HUD position",
                        "Top or bottom of the primary work area, or hidden.",
                        |ui| {
                            // Right-to-left rail: emit reverse order so the chips read
                            // Top · Bottom · Hidden left to right.
                            for (value, text) in [
                                (IndicatorPosition::Hidden, "Hidden"),
                                (IndicatorPosition::Bottom, "Bottom"),
                                (IndicatorPosition::Top, "Top"),
                            ] {
                                if chip(ui, text, position == value).clicked() {
                                    position = value;
                                }
                            }
                        },
                    );
                    if position != app.settings.general.indicator_position {
                        app.settings.general.indicator_position = position;
                        app.save_settings();
                    }
                    let mut sfx = app.settings.audio.sound_effects;
                    if setting_toggle(
                        ui,
                        "Sound feedback",
                        "Synthesized clicks for start, stop, cancel and errors.",
                        &mut sfx,
                    ) {
                        app.settings.audio.sound_effects = sfx;
                        app.save_settings();
                    }
                });
            });

            let search = app.ui.lab_search.trim().to_lowercase();
            let show_na = app.ui.labs_show_na;
            // Categories in first-appearance order, one heading per category.
            let mut categories: Vec<&str> = Vec::new();
            for lab in LABS {
                let known = categories
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(lab.category));
                if !known {
                    categories.push(lab.category);
                }
            }
            ui.scope(|ui| {
                clamp_width(ui, REGISTRY_MAX_W);
                let mut shown_any = false;
                for category in categories {
                    if let Some(filter) = &app.ui.lab_category {
                        if !category.eq_ignore_ascii_case(filter) {
                            continue;
                        }
                    }
                    let rows: Vec<&berlivo_core::labs::LabDef> = LABS
                        .iter()
                        .filter(|lab| {
                            lab.category.eq_ignore_ascii_case(category)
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
                    shown_any = true;
                    ui.add_space(theme::S24);
                    section_label(ui, category);
                    ui.add_space(theme::S8);
                    // One flat well per category; rows split by full-width hairlines.
                    egui::Frame::new()
                        .fill(theme::BG_WELL)
                        .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                        .inner_margin(Margin::same(0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let last = rows.len() - 1;
                            for (idx, lab) in rows.iter().enumerate() {
                                let toggleable = app.settings.lab_enabled(lab.id);
                                let has_options = toggleable == Some(true);
                                egui::Frame::new()
                                    .inner_margin(Margin {
                                        left: 12,
                                        right: 12,
                                        top: 12,
                                        bottom: if has_options { 6 } else { 12 },
                                    })
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = theme::S8;
                                            let avail = ui.available_width();
                                            let content_w =
                                                (avail - RAIL_W - theme::S8).max(160.0);
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(content_w, 0.0),
                                                Layout::top_down(Align::LEFT),
                                                |ui| {
                                                    ui.set_width(content_w);
                                                    ui.set_max_width(content_w);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = theme::S6;
                                                        label(
                                                            ui,
                                                            lab.name,
                                                            13.0,
                                                            theme::TEXT_PRIMARY,
                                                            true,
                                                        )
                                                        .on_hover_text(format!(
                                                            "Lab id: {}",
                                                            lab.id
                                                        ));
                                                        support_status(ui, lab.support);
                                                    });
                                                    ui.add_space(theme::S2);
                                                    let desc_w = DESC_MEASURE.min(content_w);
                                                    ui.scope(|ui| {
                                                        ui.set_max_width(desc_w);
                                                        label(
                                                            ui,
                                                            lab.description,
                                                            11.5,
                                                            theme::TEXT_SECONDARY,
                                                            false,
                                                        );
                                                    });
                                                    if matches!(
                                                        lab.support,
                                                        LabSupport::Partial
                                                            | LabSupport::CloudAdapted
                                                            | LabSupport::Missing
                                                            | LabSupport::NotApplicable
                                                    ) && !lab.note.is_empty()
                                                    {
                                                        ui.add_space(theme::S4);
                                                        ui.scope(|ui| {
                                                            ui.set_max_width(desc_w);
                                                            label(
                                                                ui,
                                                                lab.note,
                                                                11.0,
                                                                theme::TEXT_SECONDARY,
                                                                false,
                                                            );
                                                        });
                                                    }
                                                },
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Min),
                                                |ui| {
                                                    if let Some(mut value) = toggleable {
                                                        if theme::toggle_labeled(ui, &mut value, lab.name)
                                                            .changed()
                                                        {
                                                            let _ =
                                                                app.settings.set_lab(lab.id, value);
                                                            if lab.id == "meeting-tags" {
                                                                app.settings.meetings.tags_enabled =
                                                                    value;
                                                            }
                                                            if lab.id == "meeting-retranscribe" {
                                                                app.settings
                                                                    .meetings
                                                                    .retranscribe_enabled = value;
                                                            }
                                                            app.save_settings();
                                                        }
                                                    } else {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(
                                                                    "Not available on Windows",
                                                                )
                                                                .font(theme::sans(10.5))
                                                                .color(theme::TEXT_SECONDARY),
                                                            )
                                                            .selectable(false)
                                                            .wrap(),
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                    });
                                if has_options {
                                    // Inline options indent under their row.
                                    egui::Frame::new()
                                        .inner_margin(Margin {
                                            left: 24,
                                            right: 12,
                                            top: 0,
                                            bottom: 12,
                                        })
                                        .show(ui, |ui| {
                                            let w = ui.available_width();
                                            ui.vertical(|ui| {
                                                ui.set_width(w);
                                                ui.set_max_width(w);
                                                lab_inline_options(app, ui, lab.id);
                                            });
                                        });
                                }
                                if idx < last {
                                    hairline(ui);
                                }
                            }
                        });
                }
                if !shown_any {
                    ui.add_space(theme::S24);
                    label(
                        ui,
                        "No labs match the current search and filters.",
                        12.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                }
            });
            ui.add_space(theme::S24);
        });
}

/// One inline option row: visible label beside its recessed well.
fn inline_text(ui: &mut Ui, salt: &str, value: &mut String, hint: &str, width: f32) -> Response {
    let width = (width + 20.0).min(ui.available_width()).max(80.0);
    let id = egui::Id::new(("berlivo-field", salt));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let hovered = ui.rect_contains_pointer(rect);
    let focused = ui.memory(|m| m.has_focus(id));
    let content = theme::well(ui.painter(), rect, theme::RADIUS_CONTROL, hovered, focused);
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
        .frame(false)
        .text_color(theme::TEXT_PRIMARY)
        .desired_width(content.width())
        .font(theme::sans(13.0));
    ui.put(content, edit)
}

/// Quiet explanatory note, wrapped at the 11 px reading measure.
fn quiet_note(ui: &mut Ui, text: impl Into<String>) {
    let max_w = DESC_MEASURE.min(ui.available_width());
    ui.scope(|ui| {
        ui.set_max_width(max_w);
        label(ui, text, 11.0, theme::TEXT_SECONDARY, false);
    });
}

fn lab_inline_options(app: &mut BerlivoApp, ui: &mut Ui, id: &str) {
    let mut changed = false;
    ui.add_space(theme::S4);
    match id {
        "signature" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Signature text", 11.5, theme::TEXT_SECONDARY, false);
                if inline_text(
                    ui,
                    "sig-text",
                    &mut app.settings.labs.signature_text,
                    "Sent from Berlivo",
                    230.0,
                )
                .changed()
                {
                    changed = true;
                }
                let mut same_line = app.settings.labs.signature_same_line;
                if chip(ui, "Same line", same_line).clicked() {
                    same_line = !same_line;
                    app.settings.labs.signature_same_line = same_line;
                    changed = true;
                }
            });
        }
        "clipboard-phrase" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Spoken phrase", 11.5, theme::TEXT_SECONDARY, false);
                if inline_text(
                    ui,
                    "clipboard-phrase",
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
                    label(
                        ui,
                        "Use at least two words",
                        11.0,
                        theme::STATUS_WARN,
                        false,
                    );
                }
            });
        }
        "stop-phrase" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Spoken phrase", 11.5, theme::TEXT_SECONDARY, false);
                if inline_text(
                    ui,
                    "stop-phrase",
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
                    "Detected from periodic cloud snapshots while recording.",
                    11.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
        }
        "voice-prompt" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Trigger phrase", 11.5, theme::TEXT_SECONDARY, false);
                if inline_text(
                    ui,
                    "voice-prompt",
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
                    "Then a colon or sentence break before the instruction.",
                    11.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
        }
        "dictation-style" => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::S8;
                label(ui, "Style", 11.5, theme::TEXT_SECONDARY, false);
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
                if let Some(v) = combo_box(ui, "lab-style-combo", &text, &options, &cur, 140.0) {
                    app.settings.labs.dictation_style_choice = v;
                    changed = true;
                }
            });
        }
        "appearance" => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::S8;
                label(ui, "Theme", 11.5, theme::TEXT_SECONDARY, false);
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
                if let Some(v) =
                    combo_box(ui, "lab-appearance-combo", &text, &options, &cur_key, 140.0)
                {
                    app.settings.labs.appearance_theme = v;
                    changed = true;
                }
            });
            label(
                ui,
                "Signal Studio currently always uses the dark interface; this preference is saved for a future light theme.",
                11.0,
                theme::TEXT_SECONDARY,
                false,
            );
        }
        "only-my-languages" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Languages", 11.5, theme::TEXT_SECONDARY, false);
                let mut text = app.settings.labs.auto_languages.join(", ");
                if inline_text(ui, "only-languages", &mut text, "en, id, ja", 200.0).changed() {
                    app.settings.labs.auto_languages = text
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    changed = true;
                }
                label(
                    ui,
                    "Applies when Language is Auto.",
                    11.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
        }
        "yolo-mode" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Only in these apps", 11.5, theme::TEXT_SECONDARY, false);
                let mut text = app.settings.labs.yolo_mode_apps.join(", ");
                if inline_text(ui, "yolo-apps", &mut text, "empty = every app", 240.0).changed() {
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
                ui.spacing_mut().item_spacing.x = theme::S8;
                label(
                    ui,
                    "Seconds to keep mic open",
                    11.5,
                    theme::TEXT_SECONDARY,
                    false,
                );
                let mut seconds = app.settings.audio.keep_microphone_open_seconds as i64;
                let resp = ui.scope(|ui| {
                    let mut style = (**ui.style()).clone();
                    style.visuals.widgets.inactive.weak_bg_fill = theme::BG_WELL;
                    style.visuals.widgets.inactive.bg_fill = theme::BG_WELL;
                    style.visuals.widgets.inactive.bg_stroke =
                        Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE);
                    style.visuals.widgets.inactive.fg_stroke =
                        Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
                    style.visuals.widgets.hovered.weak_bg_fill = theme::BG_SURFACE_HOVER;
                    style.visuals.widgets.hovered.bg_fill = theme::BG_SURFACE_HOVER;
                    style.spacing.button_padding = Vec2::new(theme::S8, theme::S4);
                    ui.set_style(style);
                    ui.add(egui::DragValue::new(&mut seconds).range(10..=3600))
                });
                if resp.inner.changed() {
                    app.settings.audio.keep_microphone_open_seconds = seconds.max(10) as u64;
                    changed = true;
                }
            });
        }
        "model-switch-shortcut" => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S6);
                label(ui, "Alternate model", 11.5, theme::TEXT_SECONDARY, false);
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
                if inline_text(
                    ui,
                    "switch-model",
                    &mut model,
                    "gemini/gemini-transcribe-1",
                    200.0,
                )
                .changed()
                {
                    app.settings.general.model_switch_other =
                        Some(berlivo_core::settings::ModelSwitchOther {
                            model,
                            language: language.clone(),
                        });
                    changed = true;
                }
                label(ui, "Language", 11.5, theme::TEXT_SECONDARY, false);
                if inline_text(ui, "switch-language", &mut language, "auto", 80.0).changed() {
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
            quiet_note(
                ui,
                "Cloud live text sends periodic chunk snapshots to your speech provider; expect a few seconds of lag and extra quota use.",
            );
        }
        "keyboard-model-switching" => {
            let current = crate::platform::foreground_keyboard_layout()
                .unwrap_or_else(|| "unavailable".into());
            quiet_note(
                ui,
                format!(
                    "Foreground keyboard layout now: {current}. Format the layout as hex, e.g. 0x0409 (en-US) or 0x0411 (ja-JP)."
                ),
            );
            let mappings: Vec<(String, berlivo_core::settings::ModelSwitchOther)> = app
                .settings
                .labs
                .keyboard_model_switching_mappings
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !mappings.is_empty() {
                ui.add_space(theme::S4);
            }
            for (layout, mapping) in mappings {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S8;
                    ui.add(
                        egui::Label::new(
                            RichText::new(&layout)
                                .font(theme::mono(10.5))
                                .color(theme::TEXT_PRIMARY),
                        )
                        .selectable(false),
                    );
                    label(ui, &mapping.model, 11.5, theme::TEXT_PRIMARY, false);
                    label(
                        ui,
                        format!("/ {}", mapping.language),
                        11.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, "Remove").clicked() {
                            app.settings
                                .labs
                                .keyboard_model_switching_mappings
                                .remove(&layout);
                            changed = true;
                        }
                    });
                });
            }
            ui.add_space(theme::S4);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::S12, theme::S8);
                ui.vertical(|ui| {
                    field_label(ui, "Layout");
                    inline_text(
                        ui,
                        "kbd-layout",
                        &mut app.ui.keyboard_layout_input,
                        "0x0409",
                        70.0,
                    );
                });
                ui.vertical(|ui| {
                    field_label(ui, "Model");
                    inline_text(
                        ui,
                        "kbd-model",
                        &mut app.ui.keyboard_model_input,
                        "gemini/gemini-transcribe-1",
                        190.0,
                    );
                });
                ui.vertical(|ui| {
                    field_label(ui, "Language");
                    inline_text(
                        ui,
                        "kbd-language",
                        &mut app.ui.keyboard_language_input,
                        "id",
                        50.0,
                    );
                });
            });
            ui.add_space(theme::S6);
            if secondary_button(ui, "Add mapping").clicked() {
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
        }
        "custom-transforms" => {
            quiet_note(
                ui,
                "Add js:<file>, ts:<file> or cmd:<program> transforms in Modes › Transformations › Custom JS/TS transform. Each receives the text on stdin and returns the new text on stdout (5 s timeout, fails open).",
            );
        }
        "keep-cancelled-words" => {
            quiet_note(
                ui,
                "Cancelled recordings are transcribed in the background, saved in History with kind cancelled (never pasted), and counted in stats.",
            );
        }
        "output-fixes" => {
            quiet_note(
                ui,
                "Open a dictation in History and choose Fix output… to edit the text and learn the differing words as a Global replacement.",
            );
        }
        "share-shortcut" => {
            quiet_note(
                ui,
                "Trigger chords still activate Berlivo but pass through to the focused app while no recording is active. The cancel key stays swallowed while recording.",
            );
        }
        "windows-proxy-sign-in" => {}
        _ => {}
    }
    if changed {
        app.save_settings();
    }
}

/// Recessed single-line text well with a stable id (search field).
fn well_text(
    ui: &mut Ui,
    salt: &str,
    value: &mut String,
    hint: &str,
    width: f32,
    font: egui::FontId,
) -> Response {
    let width = width.min(ui.available_width()).max(80.0);
    let id = egui::Id::new(("berlivo-field", salt));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let hovered = ui.rect_contains_pointer(rect);
    let focused = ui.memory(|m| m.has_focus(id));
    let content = theme::well(ui.painter(), rect, theme::RADIUS_CONTROL, hovered, focused);
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
        .frame(false)
        .text_color(theme::TEXT_PRIMARY)
        .desired_width(content.width())
        .font(font);
    ui.put(content, edit)
}

/// Signal Studio chip: a small selector control, never a CTA. Selected uses
/// the raised `BG_SURFACE_HOVER` + `BORDER_STRONG` treatment; no orange fill.
fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    hardware_chip(ui, text, selected)
}

/// Signal Studio select-style combo: recessed well trigger, hairline popup,
/// selected option raised in `BG_SURFACE_HOVER`. Selector only, never a CTA.
fn combo_box<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: &str,
    selected_text: &str,
    options: &[(T, String)],
    current: &T,
    width: f32,
) -> Option<T> {
    let mut chosen = None;
    ui.scope(|ui| {
        let mut style = (**ui.style()).clone();
        let subtle = Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE);
        let strong = Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
        style.visuals.widgets.inactive.weak_bg_fill = theme::BG_WELL;
        style.visuals.widgets.inactive.bg_fill = theme::BG_WELL;
        style.visuals.widgets.inactive.bg_stroke = subtle;
        style.visuals.widgets.inactive.fg_stroke =
            Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
        style.visuals.widgets.hovered.weak_bg_fill = theme::BG_SURFACE_HOVER;
        style.visuals.widgets.hovered.bg_fill = theme::BG_SURFACE_HOVER;
        style.visuals.widgets.hovered.bg_stroke = strong;
        style.visuals.widgets.open.weak_bg_fill = theme::BG_WELL;
        style.visuals.widgets.open.bg_fill = theme::BG_WELL;
        style.visuals.widgets.open.bg_stroke = strong;
        style.spacing.button_padding = Vec2::new(theme::S8, theme::S4);
        ui.set_style(style);
        egui::ComboBox::from_id_salt(id)
            .selected_text(
                RichText::new(selected_text.to_owned())
                    .font(theme::sans(12.5))
                    .color(theme::TEXT_PRIMARY),
            )
            .width(width)
            .show_ui(ui, |ui| {
                for (value, text) in options {
                    let label_text = RichText::new(text.clone())
                        .font(theme::sans(12.5))
                        .color(theme::TEXT_PRIMARY);
                    if ui.selectable_label(value == current, label_text).clicked() {
                        chosen = Some(value.clone());
                    }
                }
            });
    });
    chosen
}
