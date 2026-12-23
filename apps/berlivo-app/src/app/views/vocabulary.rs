//! Vocabulary pane — Signal Studio rebuild.
use berlivo_core::settings::VocabularyBoost;
use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, Pos2, Rect, ScrollArea, Sense,
    Stroke, Ui, UiBuilder, Vec2,
};

use super::super::icons::Icon;
use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

/// Fixed right-hand column for the row-level Remove ghost.
const REMOVE_COL_W: f32 = 36.0;
/// Height of one vocabulary row, before its closing hairline.
const ROW_H: f32 = 36.0;

pub(super) fn pane_vocabulary(app: &mut BerlivoApp, ui: &mut Ui) {
    // Search is a view-only filter kept in egui memory, so it never touches
    // the saved vocabulary list. The id is anchored to the pane ui so it stays
    // stable across layout changes in the cards below.
    let filter_id = ui.make_persistent_id("vocab-filter-memory");
    ScrollArea::vertical()
        .id_salt("vocab-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            add_term_card(app, ui);
            ui.add_space(theme::S16);
            terms_card(app, ui, filter_id);
            ui.add_space(theme::S16);
            explanation_card(ui);
            ui.add_space(theme::S24);
        });
}

// ---------------------------------------------------------------------------
// Card 1 — Add a term + Boost

fn add_term_card(app: &mut BerlivoApp, ui: &mut Ui) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        label(ui, "Add a term", 15.0, theme::TEXT_PRIMARY, true);
        ui.add_space(theme::S6);
        prose(
            ui,
            "Berlivo sends these terms to Gemini as custom vocabulary (up to 1,000) and to Groq as a Whisper prompt. Misheard spellings are also corrected locally after transcription.",
            13.5,
            theme::TEXT_SECONDARY,
        );
        ui.add_space(theme::S16);
        ui.horizontal_top(|ui| {
            let total_w = ui.available_width();
            let add_w = key_width(ui, "Add term", false);
            let gaps = theme::S12 * 2.0;
            let usable = (total_w - add_w - gaps - 6.0).max(300.0);
            let term_w = (usable * 0.36).clamp(150.0, 230.0);
            let sounds_w = (usable - term_w).clamp(150.0, 520.0);
            let mut submit = false;
            ui.allocate_ui_with_layout(
                Vec2::new(term_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(term_w);
                    ui.set_max_width(term_w);
                    let term_resp = labeled_text(
                        ui,
                        "Term",
                        &mut app.ui.vocab_term,
                        "e.g. Jarimatika",
                        term_w,
                    );
                    if term_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                },
            );
            ui.add_space(theme::S12);
            ui.allocate_ui_with_layout(
                Vec2::new(sounds_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(sounds_w);
                    ui.set_max_width(sounds_w);
                    labeled_text(
                        ui,
                        "Misheard spellings (optional)",
                        &mut app.ui.vocab_sounds,
                        "comma-separated, e.g. jari matika",
                        sounds_w,
                    );
                },
            );
            ui.add_space(theme::S12);
            ui.vertical(|ui| {
                // Line the record-red key up with the two recessed wells.
                ui.add_space(20.0);
                if primary_button(ui, "Add term").clicked() {
                    submit = true;
                }
            });
            if submit {
                app.add_vocab_entry();
            }
        });
        if let Some(message) = &app.ui.vocab_msg {
            ui.add_space(theme::S8);
            label(ui, message.as_str(), 12.0, theme::TEXT_SECONDARY, false);
        }
        ui.add_space(theme::S12);
        hairline(ui);
        ui.add_space(theme::S12);
        ui.horizontal(|ui| {
            label(ui, "Boost", 13.0, theme::TEXT_PRIMARY, false);
            ui.add_space(theme::S8);
            let selected = match app.settings.output.vocabulary_boost {
                VocabularyBoost::Off => 0,
                VocabularyBoost::Light => 1,
                VocabularyBoost::Normal => 2,
                VocabularyBoost::Strong => 3,
            };
            let tabs = segmented(ui, 264.0, &["Off", "Light", "Normal", "Strong"], selected);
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
    });
}

// ---------------------------------------------------------------------------
// Card 2 — Terms list

fn terms_card(app: &mut BerlivoApp, ui: &mut Ui, filter_id: egui::Id) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let lab_on = app.settings.labs.vocabulary_files;
        ui.horizontal(|ui| {
            label(ui, "Terms", 15.0, theme::TEXT_PRIMARY, true);
            count_pill(ui, app.settings.vocabulary.len());
            if lab_on {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, "Export CSV").clicked() {
                        app.export_vocab_csv();
                    }
                    if secondary_button(ui, "Import CSV").clicked() {
                        app.import_vocab_csv();
                    }
                });
            }
        });
        if !lab_on {
            ui.add_space(theme::S6);
            label(
                ui,
                "Enable Labs › Vocabulary CSV to import or export.",
                11.5,
                theme::TEXT_SECONDARY,
                false,
            );
        }
        ui.add_space(theme::S12);
        ui.scope(|ui| {
            clamp_width(ui, ROW_MAX_W);
            let mut filter: String = ui.data(|data| data.get_temp(filter_id).unwrap_or_default());
            if app.settings.vocabulary.is_empty() {
                if !filter.is_empty() {
                    // Drop a stale filter so a new term is never hidden.
                    filter.clear();
                    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
                }
                prose(
                    ui,
                    "No terms yet. Add the people, products and projects you say often.",
                    13.0,
                    theme::TEXT_SECONDARY,
                );
            } else {
                let search = labeled_search(
                    ui,
                    "vocab-filter",
                    "Search",
                    &mut filter,
                    "Filter by term or misheard spelling",
                    300.0,
                );
                if search.changed() {
                    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
                }
                ui.add_space(theme::S12);
            }
            let query = filter.trim().to_lowercase();
            let mut remove: Option<String> = None;
            let mut shown = 0usize;
            ui.scope(|ui| {
                clamp_width(ui, ROW_MAX_W);
                ui.spacing_mut().item_spacing.y = 0.0;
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
                    let term_font = theme::sans(13.5);
                    let alias_font = theme::sans(11.5);
                    let row_w = ui.available_width();
                    // Fixed three-column grid: term | aliases | remove action.
                    // Every row shares the same column edges, so the trailing
                    // action lines up regardless of alias length or presence.
                    let row_left = ui.cursor().left();
                    let term_w = 240.0_f32.min((row_w * 0.42).max(160.0));
                    let alias_x = row_left + term_w + theme::S16;
                    let action_w = REMOVE_COL_W;
                    let action_right = row_left + row_w;
                    let action_left = action_right - action_w;
                    let alias_w = (action_left - theme::S12 - alias_x).max(40.0);
                    let (row_rect, _) =
                        ui.allocate_exact_size(Vec2::new(row_w, ROW_H), Sense::hover());
                    let term_rect = Rect::from_min_max(
                        Pos2::new(row_rect.left(), row_rect.top()),
                        Pos2::new(row_rect.left() + term_w, row_rect.bottom()),
                    );
                    let term_text =
                        ellipsize(ui, &entry.term, &term_font, (term_w - 2.0).max(24.0));
                    ui.painter().text(
                        term_rect.left_center(),
                        Align2::LEFT_CENTER,
                        term_text,
                        term_font.clone(),
                        theme::TEXT_PRIMARY,
                    );
                    let alias_text = entry.sounds_like.join(" · ");
                    if !alias_text.is_empty() {
                        let shown = ellipsize(ui, &alias_text, &alias_font, alias_w);
                        ui.painter().text(
                            Pos2::new(alias_x, row_rect.center().y),
                            Align2::LEFT_CENTER,
                            shown,
                            alias_font.clone(),
                            theme::TEXT_SECONDARY,
                        );
                    }
                    let action_rect = Rect::from_min_max(
                        Pos2::new(action_left, row_rect.top()),
                        Pos2::new(action_right, row_rect.bottom()),
                    );
                    let tip = format!("Remove {}", entry.term);
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(action_rect)
                            .layout(Layout::right_to_left(Align::Center)),
                        |ui| {
                            ui.set_clip_rect(row_rect.intersect(ui.clip_rect()));
                            if ghost_icon_button(ui, Icon::Trash, &tip).clicked() {
                                remove = Some(entry.term.clone());
                            }
                        },
                    );
                    hairline(ui);
                }
            });
            if shown == 0 && !app.settings.vocabulary.is_empty() {
                ui.add_space(theme::S4);
                label(
                    ui,
                    "No terms match this search.",
                    12.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            }
            if let Some(term) = remove {
                app.settings.remove_vocabulary(&term);
                app.save_settings();
                app.ui.vocab_msg = Some(format!("Removed {term}."));
            }
        });
    });
}

/// Small count pill beside the `Terms` title: mono digits on a quiet well.
fn count_pill(ui: &mut Ui, count: usize) {
    let text = count.to_string();
    let font = theme::micro();
    let text_w = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), theme::TEXT_SECONDARY)
        .size()
        .x;
    let width = (text_w + theme::S16).max(theme::S24);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        theme::matte_panel(
            painter,
            rect,
            theme::RADIUS_PILL,
            theme::BG_WELL,
            Some(theme::BORDER_SUBTLE),
        );
        painter
            .with_clip_rect(rect.shrink2(Vec2::new(2.0, 0.0)))
            .text(
                rect.center(),
                Align2::CENTER_CENTER,
                &text,
                font,
                theme::TEXT_SECONDARY,
            );
    }
}

// ---------------------------------------------------------------------------
// Card 3 — quiet explanation well

fn explanation_card(ui: &mut Ui) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let max_well = (PROSE_MEASURE + theme::S32).min(ui.available_width());
        ui.scope(|ui| {
            ui.set_width(max_well);
            ui.set_max_width(max_well);
            Frame::new()
                .fill(theme::BG_WELL)
                .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                .inner_margin(Margin::same(theme::S16 as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    label(
                        ui,
                        "How mixed Indonesian/English stays accurate",
                        13.5,
                        theme::TEXT_PRIMARY,
                        true,
                    );
                    ui.add_space(theme::S6);
                    prose(
                        ui,
                        "Gemini accepts Indonesian and English together and handles code-switching in one utterance. Keep Language on Auto and Smart code-switching on in Models & APIs; vocabulary is passed directly to the model instead of being guessed.",
                        12.5,
                        theme::TEXT_SECONDARY,
                    );
                });
        });
    });
}
