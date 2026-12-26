//! Modes pane: Global plus per-app/website Output modes (Signal Studio).

use berlivo_core::postprocess::BUILTIN_TRANSFORMATIONS;
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, Frame, Label, Layout, Margin, Pos2, Response,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

/// Left rail width and row width (leaves room for the thin scrollbar).
const RAIL_W: f32 = 246.0;
const RAIL_ROW_W: f32 = 238.0;
const ROW_H: f32 = 46.0;
/// The one editor surface never grows wider than this.
const EDITOR_MAX_W: f32 = 880.0;

// ---------------------------------------------------------------------------
// Local primitives

fn section_heading(ui: &mut Ui, text: &str) {
    label(ui, text, 14.5, theme::TEXT_PRIMARY, true);
}

/// Hairline between sections inside the single editor card.
fn section_rule(ui: &mut Ui) {
    ui.add_space(theme::S20);
    hairline(ui);
    ui.add_space(theme::S16);
}

fn helper(ui: &mut Ui, text: &str) {
    ui.add_space(theme::S4);
    prose(ui, text, 12.0, theme::TEXT_SECONDARY);
}

/// Matte secondary chip for multi-select options. Selected is an orange wash
/// plus a 1px signal rim, never a solid orange slab.
fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    hardware_chip(ui, text, selected)
}

/// 46px rail row: selected gets the 2px orange bar + 14% wash + primary text.
fn mode_row(ui: &mut Ui, title: &str, meta: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(RAIL_ROW_W, ROW_H), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        if selected {
            theme::nav_active(ui.painter(), rect, theme::RADIUS_CONTROL);
        } else if response.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS_CONTROL),
                theme::BG_SURFACE_HOVER,
            );
        }

        let text_left = rect.left() + if selected { 18.0 } else { 12.0 };
        let text_w = (rect.right() - text_left - 10.0).max(40.0);

        let title_font = theme::sans(13.5);
        let title_ink = if selected || response.hovered() {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        };
        let title = ellipsize(ui, title, &title_font, text_w);
        ui.painter().text(
            Pos2::new(text_left, rect.top() + 16.0),
            Align2::LEFT_CENTER,
            title,
            title_font,
            title_ink,
        );

        let meta_font = theme::sans(11.5);
        let meta = ellipsize(ui, meta, &meta_font, text_w);
        ui.painter().text(
            Pos2::new(text_left, rect.top() + 32.0),
            Align2::LEFT_CENTER,
            meta,
            meta_font,
            theme::TEXT_SECONDARY,
        );
    }
    response
}

/// One custom transform row: mono micro badge, ellipsized value, fixed rail
/// `Remove` ghost. Returns true when Remove was clicked.
fn custom_transform_row(ui: &mut Ui, value: &str) -> bool {
    let mut removed = false;
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(width, 26.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::new(theme::S8, 0.0);
            let remove_w = 60.0;
            let badge_w = 52.0;
            let text_w = (width - badge_w - remove_w - theme::S8 * 3.0).max(40.0);

            let (badge, _) = ui.allocate_exact_size(Vec2::new(badge_w, 18.0), Sense::hover());
            theme::matte_panel(
                ui.painter(),
                badge,
                theme::RADIUS_CONTROL,
                theme::BG_WELL,
                Some(theme::BORDER_SUBTLE),
            );
            ui.painter().text(
                badge.center(),
                Align2::CENTER_CENTER,
                "CUSTOM",
                theme::mono(9.0),
                theme::TEXT_SECONDARY,
            );

            let font = theme::mono(11.5);
            let shown = ellipsize(ui, value, &font, text_w);
            ui.add(
                Label::new(RichText::new(shown).font(font).color(theme::TEXT_SECONDARY))
                    .selectable(false)
                    .truncate(),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Remove").clicked() {
                    removed = true;
                }
            });
        },
    );
    removed
}

/// Recessed result well inside the Try it section.
fn result_well(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(theme::BG_WELL)
        .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
        .inner_margin(Margin::same(theme::S12 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S4);
            field_label(ui, "Result");
            ui.add(
                Label::new(
                    RichText::new(text)
                        .font(theme::sans(13.5))
                        .color(theme::TEXT_PRIMARY),
                )
                .selectable(true)
                .wrap(),
            );
        });
}

// ---------------------------------------------------------------------------
// Pane

pub(super) fn pane_modes(app: &mut BerlivoApp, ui: &mut Ui) {
    let avail_h = ui.available_height().max(300.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);

        // ---- Left rail: mode list + create/delete -------------------------
        ui.allocate_ui_with_layout(
            Vec2::new(RAIL_W, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(RAIL_W);
                ui.set_max_width(RAIL_W);
                ScrollArea::vertical()
                    .id_salt("modes-rail")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        ui.scope(|ui| {
                            ui.set_width(RAIL_ROW_W);
                            ui.set_max_width(RAIL_ROW_W);

                            section_label(ui, "MODES");
                            ui.add_space(theme::S8);

                            // Global row.
                            let selected_global = app.ui.modes_selected.is_none();
                            if mode_row(
                                ui,
                                "Global",
                                "Every app and website",
                                selected_global,
                            )
                            .clicked()
                                && app.ui.modes_selected.is_some()
                            {
                                app.ui.modes_selected = None;
                                app.sync_mode_editor();
                            }
                            ui.add_space(theme::S2);

                            // Custom rows.
                            let custom_modes =
                                app.settings.dictation_processing.modes.clone();
                            for (index, mode) in custom_modes.iter().enumerate() {
                                let selected = app.ui.modes_selected == Some(index);
                                let title = if mode.name.trim().is_empty() {
                                    "Unnamed mode".to_owned()
                                } else {
                                    mode.name.clone()
                                };
                                let mut scope: Vec<String> =
                                    mode.applications.iter().take(2).cloned().collect();
                                scope.extend(mode.browser_hosts.iter().take(2).cloned());
                                let meta = if scope.is_empty() {
                                    "No apps or sites yet".to_owned()
                                } else {
                                    scope.join(", ")
                                };
                                if mode_row(ui, &title, &meta, selected).clicked()
                                    && app.ui.modes_selected != Some(index)
                                {
                                    app.ui.modes_selected = Some(index);
                                    app.sync_mode_editor();
                                }
                                ui.add_space(theme::S2);
                            }

                            ui.add_space(theme::S12);
                            labeled_text(
                                ui,
                                "New mode name",
                                &mut app.ui.new_mode_name,
                                "e.g. Email at work",
                                RAIL_ROW_W,
                            );
                            ui.add_space(theme::S8);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(theme::S8, 0.0);
                                if secondary_button(ui, "Add mode").clicked() {
                                    app.add_mode();
                                }
                                if app.ui.modes_selected.is_some()
                                    && danger_button(ui, "Delete").clicked()
                                {
                                    app.delete_selected_mode();
                                }
                            });
                            ui.add_space(theme::S12);
                            prose(
                                ui,
                                "Custom modes override Global when the focused app or website host matches; the first match wins.",
                                11.5,
                                theme::TEXT_SECONDARY,
                            );
                        });
                        ui.add_space(theme::S24);
                    });
            },
        );

        ui.add_space(theme::S12);

        // ---- Right editor: ONE card, max 880 ------------------------------
        let detail_w = ui.available_width().max(0.0);
        ui.allocate_ui_with_layout(
            Vec2::new(detail_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(detail_w);
                ui.set_max_width(detail_w);
                ScrollArea::vertical()
                    .id_salt("modes-editor")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(detail_w);
                        ui.scope(|ui| {
                            clamp_width(ui, EDITOR_MAX_W);
                            card(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                                let width = ui.available_width();

                                // Header + action bar.
                                let is_global = app.ui.mode_editor.index.is_none();
                                label(
                                    ui,
                                    if is_global { "Global mode" } else { "Custom mode" },
                                    15.5,
                                    theme::TEXT_PRIMARY,
                                    true,
                                );
                                ui.add_space(theme::S4);
                                prose(
                                    ui,
                                    if is_global {
                                        "Applies everywhere unless a custom mode matches."
                                    } else {
                                        "Applies when the focused app or website matches."
                                    },
                                    12.0,
                                    theme::TEXT_SECONDARY,
                                );
                                ui.add_space(theme::S12);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing =
                                        Vec2::new(theme::S8, 0.0);
                                    if primary_enabled(
                                        ui,
                                        "Save mode",
                                        app.ui.mode_editor.dirty,
                                    )
                                    .clicked()
                                    {
                                        app.commit_mode_editor();
                                    }
                                    if secondary_button(ui, "Try it").clicked() {
                                        app.test_mode();
                                    }
                                    if app.ui.mode_editor.dirty {
                                        label(
                                            ui,
                                            "Unsaved changes",
                                            11.5,
                                            theme::STATUS_WARN,
                                            false,
                                        );
                                    }
                                });
                                ui.add_space(theme::S12);
                                hairline(ui);
                                ui.add_space(theme::S16);

                                // ---- Scope (custom modes only) ----------------
                                if !is_global {
                                    section_heading(ui, "Scope");
                                    ui.add_space(theme::S12);
                                    if labeled_text(
                                        ui,
                                        "Name",
                                        &mut app.ui.mode_editor.name,
                                        "Mode name",
                                        width,
                                    )
                                    .changed()
                                    {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                    ui.add_space(theme::S12);
                                    if labeled_multiline(
                                        ui,
                                        "Applications (one per line)",
                                        &mut app.ui.mode_editor.apps,
                                        "slack.exe\nopencode-desktop",
                                        3,
                                        width,
                                    )
                                    .changed()
                                    {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                    ui.add_space(theme::S12);
                                    if labeled_multiline(
                                        ui,
                                        "Website hosts (one per line)",
                                        &mut app.ui.mode_editor.hosts,
                                        "docs.google.com\nmail.google.com",
                                        3,
                                        width,
                                    )
                                    .changed()
                                    {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                    section_rule(ui);
                                }

                                // ---- Corrections ------------------------------
                                section_heading(ui, "Corrections");
                                helper(
                                    ui,
                                    "One replacement per line as heard => wanted. Whole words, case-insensitive, longest match wins.",
                                );
                                ui.add_space(theme::S12);
                                if labeled_multiline(
                                    ui,
                                    "Replacements",
                                    &mut app.ui.mode_editor.replacements,
                                    "thank you => cheers\nopen coat => OpenCode",
                                    4,
                                    width,
                                )
                                .changed()
                                {
                                    app.ui.mode_editor.dirty = true;
                                }
                                section_rule(ui);

                                // ---- Transformations --------------------------
                                section_heading(ui, "Transformations");
                                helper(
                                    ui,
                                    "Deterministic text passes applied after corrections and before AI rewriting.",
                                );
                                ui.add_space(theme::S12);
                                // 9 built-ins in two balanced rows (5 + 4); each
                                // row wraps further only when the editor is narrow.
                                let half = BUILTIN_TRANSFORMATIONS.len().div_ceil(2).max(1);
                                for chunk in BUILTIN_TRANSFORMATIONS.chunks(half) {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            Vec2::new(theme::S8, theme::S6);
                                        for (id, display) in chunk {
                                            let mut on = app
                                                .ui
                                                .mode_editor
                                                .transformations
                                                .iter()
                                                .any(|t| t == *id);
                                            if chip(ui, display, on).clicked() {
                                                on = !on;
                                                if on {
                                                    app.ui
                                                        .mode_editor
                                                        .transformations
                                                        .push((*id).to_owned());
                                                } else {
                                                    app.ui
                                                        .mode_editor
                                                        .transformations
                                                        .retain(|t| t != *id);
                                                }
                                                app.ui.mode_editor.dirty = true;
                                            }
                                        }
                                    });
                                }
                                ui.add_space(theme::S12);
                                labeled_text(
                                    ui,
                                    "Custom JS/TS transform",
                                    &mut app.ui.custom_transform,
                                    "js:C:\\scripts\\tidy.js  or  cmd:tool --flag",
                                    width,
                                );
                                ui.add_space(theme::S8);
                                if secondary_button(ui, "Add transform").clicked() {
                                    let t = app.ui.custom_transform.trim().to_owned();
                                    if !t.is_empty()
                                        && !app.ui.mode_editor.transformations.contains(&t)
                                    {
                                        app.ui.mode_editor.transformations.push(t);
                                        app.ui.mode_editor.dirty = true;
                                        app.ui.custom_transform.clear();
                                    }
                                }
                                let custom: Vec<String> = app
                                    .ui
                                    .mode_editor
                                    .transformations
                                    .iter()
                                    .filter(|t| {
                                        t.starts_with("js:")
                                            || t.starts_with("ts:")
                                            || t.starts_with("cmd:")
                                    })
                                    .cloned()
                                    .collect();
                                if !custom.is_empty() {
                                    ui.add_space(theme::S8);
                                    for t in custom {
                                        if custom_transform_row(ui, &t) {
                                            app.ui
                                                .mode_editor
                                                .transformations
                                                .retain(|x| x != &t);
                                            app.ui.mode_editor.dirty = true;
                                        }
                                        ui.add_space(theme::S6);
                                    }
                                }
                                section_rule(ui);

                                // ---- Speech model -----------------------------
                                section_heading(ui, "Speech model");
                                helper(
                                    ui,
                                    "Used when Labs › App model switching is on: dictation in this app or website uses the model and language below.",
                                );
                                ui.add_space(theme::S12);
                                if labeled_text(
                                    ui,
                                    "Model",
                                    &mut app.ui.mode_editor.speech_model,
                                    "gemini/gemini-transcribe-1 (empty = default)",
                                    width,
                                )
                                .changed()
                                {
                                    app.ui.mode_editor.dirty = true;
                                }
                                ui.add_space(theme::S12);
                                if labeled_text(
                                    ui,
                                    "Language",
                                    &mut app.ui.mode_editor.speech_language,
                                    "auto",
                                    width,
                                )
                                .changed()
                                {
                                    app.ui.mode_editor.dirty = true;
                                }
                                section_rule(ui);

                                // ---- AI rewrite -------------------------------
                                section_heading(ui, "AI rewrite");
                                ui.add_space(theme::S4);
                                let mut enabled = app.ui.mode_editor.rewrite_enabled;
                                setting_row(
                                    ui,
                                    "Rewrite with a cloud text model",
                                    "Uses Gemini 3.5 Flash-Lite by default; falls back to Groq's chat model.",
                                    |ui| {
                                        if theme::toggle_labeled(
                                            ui,
                                            &mut enabled,
                                            "Rewrite with a cloud text model",
                                        )
                                        .changed()
                                        {
                                            app.ui.mode_editor.rewrite_enabled = enabled;
                                            app.ui.mode_editor.dirty = true;
                                        }
                                    },
                                );
                                if app.ui.mode_editor.rewrite_enabled {
                                    ui.add_space(theme::S12);
                                    if labeled_multiline(
                                        ui,
                                        "Instruction",
                                        &mut app.ui.mode_editor.prompt,
                                        "Rewrite the transcript into clear, natural text…",
                                        3,
                                        width,
                                    )
                                    .changed()
                                    {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                    ui.add_space(theme::S12);
                                    if labeled_text(
                                        ui,
                                        "Rewrite model",
                                        &mut app.ui.mode_editor.model,
                                        "gemini/gemini-3.5-flash-lite (default)",
                                        width,
                                    )
                                    .changed()
                                    {
                                        app.ui.mode_editor.dirty = true;
                                    }
                                    ui.add_space(theme::S6);
                                    label(
                                        ui,
                                        "Deadline 30 s",
                                        11.0,
                                        theme::TEXT_SECONDARY,
                                        false,
                                    );
                                    ui.add_space(theme::S12);

                                    let mut skip = app.ui.mode_editor.skip_under;
                                    let mut skip_changed = false;
                                    let labs_skip = app.settings.labs.skip_short_rewrites;
                                    setting_row(
                                        ui,
                                        "Skip short dictations under… words",
                                        if labs_skip {
                                            "Needs Labs › Skip short rewrites (on)."
                                        } else {
                                            "Turn on Labs › Skip short rewrites to use this cutoff."
                                        },
                                        |ui| {
                                            ui.add_enabled(
                                                labs_skip,
                                                egui::DragValue::new(&mut skip).range(0..=200),
                                            );
                                            if skip != app.ui.mode_editor.skip_under {
                                                skip_changed = true;
                                            }
                                        },
                                    );
                                    if skip_changed {
                                        app.ui.mode_editor.skip_under = skip;
                                        app.ui.mode_editor.dirty = true;
                                    }

                                    ui.add_space(theme::S12);
                                    let mut neutral = app.ui.mode_editor.neutral_voice;
                                    let mut prompt_rewrite =
                                        app.ui.mode_editor.prompt_rewrite;
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            Vec2::new(theme::S8, theme::S6);
                                        if chip(ui, "Neutral voice", neutral).clicked() {
                                            neutral = !neutral;
                                            app.ui.mode_editor.neutral_voice = neutral;
                                            app.ui.mode_editor.dirty = true;
                                        }
                                        if chip(ui, "Rewrite as coding prompt", prompt_rewrite)
                                            .clicked()
                                        {
                                            prompt_rewrite = !prompt_rewrite;
                                            app.ui.mode_editor.prompt_rewrite = prompt_rewrite;
                                            app.ui.mode_editor.dirty = true;
                                        }
                                    });
                                }
                                section_rule(ui);

                                // ---- Try it -----------------------------------
                                section_heading(ui, "Try it");
                                helper(
                                    ui,
                                    "Paste a raw sample; Try runs local cleanup, vocabulary, corrections and transformations instantly. AI rewriting is skipped in this preview.",
                                );
                                ui.add_space(theme::S12);
                                // Preview only: edits here never mark the mode dirty.
                                labeled_multiline(
                                    ui,
                                    "Sample text",
                                    &mut app.ui.mode_editor.test_input,
                                    "um, push the api to github and thank you",
                                    3,
                                    width,
                                );
                                if !app.ui.mode_editor.test_output.is_empty() {
                                    ui.add_space(theme::S12);
                                    result_well(ui, &app.ui.mode_editor.test_output);
                                }
                            });
                        });
                        ui.add_space(theme::S24);
                    });
            },
        );
    });
}
