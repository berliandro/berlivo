//! History view: master/detail over the saved dictations (Signal Studio).
//!
//! Layout: a labeled `Search` well and `Sort` segment beside the restrained
//! danger `Clear history…` action, an optional stats panel, then a 320 px list
//! rail next to a detail card that owns the remaining height. Both panes
//! scroll independently, the detail card fills its rail, and every scroll area
//! ends with 24 px of breathing room.

use berlivo_core::history::{format_local, HistoryEntry, HistoryQuery, HistoryStats};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

use super::super::icons::{self, Icon};
use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

/// Width of the master list rail (design: 290–330 px).
const LIST_W: f32 = 320.0;
/// Height of one history row.
const ROW_H: f32 = 76.0;
/// Width reserved to the right of the detail title for `Delete…`.
const DELETE_RAIL: f32 = 132.0;

pub(super) fn pane_history(app: &mut BerlivoApp, ui: &mut Ui) {
    let query = HistoryQuery {
        search: (!app.ui.history_search.trim().is_empty())
            .then(|| app.ui.history_search.trim().to_owned()),
        limit: Some(400),
        oldest_first: app.ui.history_oldest_first,
        ..Default::default()
    };
    let rows = app.history.query(&query);

    history_toolbar(app, ui);
    ui.add_space(theme::S12);

    if app.ui.confirm_clear_history {
        history_clear_confirm(app, ui);
        ui.add_space(theme::S12);
    }

    if app.settings.labs.history_stats && app.ui.history_show_stats {
        let now = berlivo_core::provider::now_ms();
        let stats = app.stats_for_period(now - 30 * 86_400_000);
        history_stats_panel(ui, &stats);
        ui.add_space(theme::S12);
    }

    if app.history.entries.is_empty() {
        history_empty(
            ui,
            "No dictations yet",
            "Hold your shortcut or press Start dictation. Your transcripts will appear here — raw and cleaned — unless retention is off.",
        );
        return;
    }
    if rows.is_empty() {
        history_empty(
            ui,
            "No matches",
            "Try another search term, or clear the search box.",
        );
        return;
    }

    // The highlight follows what the detail actually shows: a selection that
    // the search filtered out falls back to the first visible row, so the list
    // and the detail never disagree.
    let selected = app
        .ui
        .selected_history
        .filter(|id| rows.iter().any(|entry| entry.id == *id))
        .unwrap_or(rows[0].id);

    let split_h = ui.available_height().max(1.0);
    ui.horizontal_top(|ui| {
        let list_w = LIST_W.min((ui.available_width() - 260.0).max(220.0));
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, split_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(list_w);
                ui.set_max_width(list_w);
                ScrollArea::vertical()
                    .id_salt("history-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let last = rows.len().saturating_sub(1);
                        for (index, entry) in rows.iter().enumerate() {
                            if history_row(ui, entry, entry.id == selected, app.ui.history_show_raw)
                            {
                                app.ui.selected_history = Some(entry.id);
                                app.ui.history_rewrite = None;
                            }
                            if index < last {
                                hairline(ui);
                            }
                        }
                        ui.add_space(theme::S24);
                    });
            },
        );
        ui.add_space(theme::S12);
        let detail_w = ui.available_width().max(160.0);
        ui.allocate_ui_with_layout(
            Vec2::new(detail_w, split_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(detail_w);
                ui.set_max_width(detail_w);
                history_detail(app, ui, selected);
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Top row

/// Height of the visible field label line (`field_label` + its 4 px gap), so
/// controls without a label of their own still sit on the control line.
fn label_line(ui: &Ui) -> f32 {
    ui.painter()
        .layout_no_wrap("SEARCH".to_owned(), theme::micro(), theme::TEXT_SECONDARY)
        .size()
        .y
        + theme::S4
}

fn history_toolbar(app: &mut BerlivoApp, ui: &mut Ui) {
    let label_h = label_line(ui);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            labeled_search(
                ui,
                "history-search",
                "Search",
                &mut app.ui.history_search,
                "Search transcripts…",
                300.0,
            );
        });
        ui.add_space(theme::S12);
        ui.vertical(|ui| {
            field_label(ui, "Sort");
            ui.add_space(theme::S4);
            let selected = usize::from(app.ui.history_oldest_first);
            if let Some(index) = segmented(ui, 150.0, &["Newest", "Oldest"], selected).clicked {
                app.ui.history_oldest_first = index == 1;
            }
        });

        // Right cluster: optional stats toggle, then the restrained danger
        // action pinned to the far right edge of the row.
        let stats_label = if app.ui.history_show_stats {
            "Hide stats"
        } else {
            "Stats"
        };
        let mut cluster_w = 0.0;
        if app.settings.labs.history_stats {
            cluster_w += natural_width(ui, stats_label, ActionTone::Ghost) + 8.0;
        }
        if !app.history.entries.is_empty() {
            cluster_w += natural_width(ui, "Clear history…", ActionTone::Danger);
        }
        let pad = (ui.available_width() - cluster_w).max(theme::S12);
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.add_space(label_h);
            ui.horizontal(|ui| {
                if app.settings.labs.history_stats && ghost_button(ui, stats_label).clicked() {
                    app.ui.history_show_stats = !app.ui.history_show_stats;
                }
                if !app.history.entries.is_empty() && danger_button(ui, "Clear history…").clicked()
                {
                    app.ui.confirm_clear_history = true;
                }
            });
        });
    });
}

fn history_clear_confirm(app: &mut BerlivoApp, ui: &mut Ui) {
    Frame::new()
        .fill(theme::STATUS_DANGER_SOFT)
        .stroke(Stroke::new(
            theme::HAIRLINE,
            theme::STATUS_DANGER.gamma_multiply(0.5),
        ))
        .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            let width = (ROW_MAX_W - 32.0).min(ui.available_width());
            ui.set_max_width(width);
            let row_w = ui.available_width();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((row_w - 200.0).max(160.0));
                    label(
                        ui,
                        format!("Delete all {} dictations?", app.history.entries.len()),
                        14.0,
                        theme::TEXT_PRIMARY,
                        true,
                    );
                    ui.add_space(theme::S2);
                    label(
                        ui,
                        "This permanently removes history and kept recordings. It cannot be undone.",
                        12.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_button(ui, "Delete all").clicked() {
                        app.history.clear();
                        let _ = app.history.save(app.settings.history.retention);
                        app.last_result = None;
                        app.ui.selected_history = None;
                        app.ui.confirm_clear_history = false;
                        app.toast("History cleared.");
                    }
                    if secondary_button(ui, "Cancel").clicked() {
                        app.ui.confirm_clear_history = false;
                    }
                });
            });
        });
}

// ---------------------------------------------------------------------------
// Stats

fn history_stats_panel(ui: &mut Ui, stats: &HistoryStats) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            section_heading(ui, "Dictation stats");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                label(ui, "last 30 days", 11.0, theme::TEXT_SECONDARY, false);
            });
        });
        ui.add_space(theme::S12);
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
                mono_label(col, value, 18.0, theme::TEXT_PRIMARY);
                col.add_space(theme::S2);
                label(col, caption, 11.0, theme::TEXT_SECONDARY, false);
            }
        });
        ui.add_space(theme::S12);
        hairline(ui);
        ui.add_space(theme::S12);
        ui.horizontal_top(|ui| {
            heatmap(ui, stats);
            ui.add_space(theme::S16);
            ui.vertical(|ui| {
                section_label(ui, "16 weeks");
                ui.add_space(theme::S8);
                heat_legend(ui);
            });
        });
        ui.add_space(theme::S12);
        let mut bits: Vec<String> = Vec::new();
        if let Some((app_name, count)) = stats.top_apps.first() {
            bits.push(format!("top app {app_name} ({count})"));
        }
        if let Some(hour) = stats.peak_hour {
            bits.push(format!("peak hour {hour:02}:00"));
        }
        bits.push(format!("avg latency {} ms", stats.avg_latency_ms));
        bits.push(format!("current streak {} days", stats.current_streak));
        bits.push(format!("longest streak {} days", stats.longest_streak));
        label(ui, bits.join("  ·  "), 11.0, theme::TEXT_SECONDARY, false);
    });
}

/// Heat cell fill for one day: zero, then orange at 14 / 55 / 100 %.
fn heat_color(count: usize) -> Color32 {
    match count {
        0 => theme::BG_WELL,
        1..=2 => theme::SIGNAL_ORANGE_SOFT,
        3..=6 => theme::SIGNAL_ORANGE.gamma_multiply(0.55),
        _ => theme::SIGNAL_ORANGE,
    }
}

fn heatmap(ui: &mut Ui, stats: &HistoryStats) {
    const CELL: f32 = 11.0;
    const GAP: f32 = 3.0;
    const WEEKS: i64 = 16;
    let grid = Vec2::new(
        WEEKS as f32 * CELL + (WEEKS as f32 - 1.0) * GAP,
        7.0 * CELL + 6.0 * GAP,
    );
    let (rect, _) = ui.allocate_exact_size(grid, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    let today = chrono::Local::now().date_naive();
    let counts: std::collections::HashMap<&str, usize> = stats
        .heatmap
        .iter()
        .map(|d| (d.date.as_str(), d.dictations))
        .collect();
    for week in 0..WEEKS {
        for day in 0..7 {
            let offset_days = (WEEKS - 1 - week) * 7 + (6 - day);
            let date = today - chrono::Duration::days(offset_days);
            let key = date.format("%Y-%m-%d").to_string();
            let count = counts.get(key.as_str()).copied().unwrap_or(0);
            let pos = Pos2::new(
                rect.left() + week as f32 * (CELL + GAP),
                rect.top() + day as f32 * (CELL + GAP),
            );
            painter.rect_filled(
                Rect::from_min_size(pos, Vec2::splat(CELL)),
                CornerRadius::same(theme::RADIUS_KEY),
                heat_color(count),
            );
        }
    }
}

fn heat_legend(ui: &mut Ui) {
    ui.horizontal(|ui| {
        section_label(ui, "less");
        for color in [
            theme::SIGNAL_ORANGE_SOFT,
            theme::SIGNAL_ORANGE.gamma_multiply(0.55),
            theme::SIGNAL_ORANGE,
        ] {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(theme::RADIUS_KEY), color);
        }
        section_label(ui, "more");
    });
}

// ---------------------------------------------------------------------------
// List rail

/// One 76 px history row. Selected rows are a 2 px orange left bar plus a 14 %
/// wash inside a 4 px radius with `TEXT_PRIMARY` ink — never a filled card;
/// hover is a quiet surface lift. Returns true when the row was clicked.
fn history_row(ui: &mut Ui, entry: &HistoryEntry, selected: bool, show_raw: bool) -> bool {
    let width = ui.available_width().max(120.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let app_name = if entry.application.is_empty() {
        "Unknown app"
    } else {
        entry.application.as_str()
    };
    let time = format_local(entry.timestamp_ms);
    let full = if show_raw {
        entry.raw_text.as_deref().unwrap_or(&entry.final_text)
    } else {
        &entry.final_text
    };
    let preview = full.replace('\n', " ");
    let meta = format!("{} words · {}", entry.words(), entry.mode);

    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, app_name)
    });

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(ui.clip_rect());
        if selected {
            theme::nav_active(&painter, rect, theme::RADIUS_CONTROL);
        } else if response.hovered() {
            painter.rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS_CONTROL),
                theme::BG_SURFACE_HOVER,
            );
        }

        let pad = 14.0;
        let left = rect.left() + pad;
        let right = rect.right() - pad;
        let text_w = (right - left).max(24.0);

        let name_font = theme::sans(13.0);
        let time_font = theme::mono(10.5);
        let time_w = painter
            .layout_no_wrap(time.clone(), time_font.clone(), theme::TEXT_SECONDARY)
            .size()
            .x;
        let name = ellipsize(ui, app_name, &name_font, (text_w - time_w - 8.0).max(24.0));
        // Selected rows carry the primary ink; quiet rows stay secondary.
        let name_ink = if selected {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        };
        painter.text(
            Pos2::new(left, rect.top() + 15.0),
            Align2::LEFT_CENTER,
            name,
            name_font,
            name_ink,
        );
        painter.text(
            Pos2::new(right, rect.top() + 15.0),
            Align2::RIGHT_CENTER,
            time,
            time_font,
            theme::TEXT_SECONDARY,
        );

        let preview_font = theme::sans(13.0);
        let preview = ellipsize(ui, &preview, &preview_font, text_w);
        painter.text(
            Pos2::new(left, rect.top() + 38.0),
            Align2::LEFT_CENTER,
            preview,
            preview_font,
            theme::TEXT_SECONDARY,
        );

        let meta_font = theme::mono(10.0);
        let meta = ellipsize(ui, &meta, &meta_font, text_w);
        painter.text(
            Pos2::new(left, rect.bottom() - 14.0),
            Align2::LEFT_CENTER,
            meta,
            meta_font,
            theme::TEXT_SECONDARY,
        );
    }

    response.clicked()
}

// ---------------------------------------------------------------------------
// Detail pane

fn history_detail(app: &mut BerlivoApp, ui: &mut Ui, id: u64) {
    let Some(entry) = app.history.entries.iter().find(|e| e.id == id).cloned() else {
        history_empty(
            ui,
            "Select a dictation",
            "Pick an entry on the left to see its full text, metadata and actions.",
        );
        return;
    };
    // The detail rail owns the remaining height; 32 px of card margins, the
    // 24 px scroll tail and 2 px slack keep a short entry from forcing a
    // scrollbar while the card still fills the rail.
    let viewport = ui.available_height();
    ScrollArea::vertical()
        .id_salt("history-detail")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let min_h = (viewport - 58.0).max(160.0);
            card(ui, |ui| {
                ui.set_min_height(min_h);
                detail_header(app, ui, &entry);
                ui.add_space(theme::S12);
                hairline(ui);
                ui.add_space(theme::S12);
                detail_body(app, ui, &entry);
            });
            ui.add_space(theme::S24);
        });
}

fn detail_header(app: &mut BerlivoApp, ui: &mut Ui, entry: &HistoryEntry) {
    let row_w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((row_w - DELETE_RAIL).max(160.0));
            let title = if entry.application.is_empty() {
                "Unknown app".to_owned()
            } else {
                entry.application.clone()
            };
            label(ui, title, 17.0, theme::TEXT_PRIMARY, true);
            ui.add_space(theme::S6);
            let mut meta = format_local(entry.timestamp_ms);
            if let Some(host) = &entry.browser_host {
                meta.push_str(&format!("  ·  web {host}"));
            }
            meta.push_str(&format!("  ·  {}", entry.mode));
            mono_label(ui, meta, 10.5, theme::TEXT_SECONDARY);
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if danger_button(ui, "Delete…")
                .on_hover_text("Delete this history entry and its kept recording")
                .clicked()
            {
                app.history.remove(entry.id);
                let _ = app.history.save(app.settings.history.retention);
                app.ui.selected_history = app.history.entries.first().map(|e| e.id);
            }
        });
    });
}

fn detail_body(app: &mut BerlivoApp, ui: &mut Ui, entry: &HistoryEntry) {
    let raw_differs = entry.raw_text.is_some()
        && (app.settings.labs.history_actions
            || entry.raw_text.as_deref() != Some(entry.final_text.as_str()));
    if raw_differs || entry.kind == "cancelled" {
        ui.horizontal(|ui| {
            if raw_differs {
                let selected = usize::from(app.ui.history_show_raw);
                let width = 260.0_f32.min(ui.available_width());
                if let Some(index) =
                    segmented(ui, width, &["Final text", "Raw transcript"], selected).clicked
                {
                    app.ui.history_show_raw = index == 1;
                }
            }
            if entry.kind == "cancelled" {
                status_pill(ui, "cancelled", theme::STATUS_WARN);
            }
        });
        ui.add_space(theme::S12);
    }

    let text = if app.ui.history_show_raw {
        entry.raw_text.as_deref().unwrap_or(&entry.final_text)
    } else {
        &entry.final_text
    };

    // Transcript well: one recessed BG_WELL holding the 65–72 ch measure
    // (640 px + 2 × 14 px pad), 14 px on a 21 px line. It never widens past
    // that measure, so a wide window does not leave a half-empty well.
    let well_w = (TRANSCRIPT_MEASURE + 28.0).min(ui.available_width());
    ui.scope(|ui| {
        ui.set_max_width(well_w);
        Frame::new()
            .fill(theme::BG_WELL)
            .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                reading_text(ui, text, 14.0, 21.0, theme::TEXT_PRIMARY, true);
            });
    });

    if app.ui.history_fix_id == Some(entry.id) {
        ui.add_space(theme::S16);
        hairline(ui);
        ui.add_space(theme::S12);
        section_heading(ui, "Fix output");
        ui.add_space(theme::S4);
        prose(
            ui,
            "Edit the text to what you meant. The differing words are learned as a replacement rule for Global mode.",
            12.5,
            theme::TEXT_SECONDARY,
        );
        ui.add_space(theme::S8);
        let mut fix = app.ui.history_fix_text.clone();
        labeled_multiline(
            ui,
            "Corrected text",
            &mut fix,
            "What you meant",
            3,
            ui.available_width(),
        );
        app.ui.history_fix_text = fix;
        ui.add_space(theme::S8);
        ui.horizontal(|ui| {
            if secondary_button(ui, "Save & learn").clicked() {
                app.apply_history_correction(entry.id);
            }
            if ghost_button(ui, "Cancel").clicked() {
                app.ui.history_fix_id = None;
            }
        });
    }

    ui.add_space(theme::S16);
    history_actions(app, ui, entry, text);
    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S12);

    // Footer metadata: mono tabular readouts, then the kept recording path.
    let mut meta = String::new();
    if let Some(provider) = &entry.provider {
        meta.push_str(provider);
        if let Some(model) = &entry.model {
            meta.push_str(&format!(" / {model}"));
        }
        meta.push_str("  ·  ");
    }
    if let Some(language) = &entry.language {
        meta.push_str(&format!("language {language}  ·  "));
    }
    meta.push_str(&format!(
        "{} words  ·  {} chars  ·  audio {} ms  ·  cloud {} ms",
        entry.words(),
        entry.final_text.chars().count(),
        entry.duration_ms,
        entry.latency_ms
    ));
    mono_label(ui, meta, 10.5, theme::TEXT_SECONDARY);

    if entry.has_recording() {
        ui.add_space(theme::S8);
        ui.horizontal(|ui| {
            section_label(ui, "Recording kept");
            ui.add_space(theme::S8);
            let path = entry.recording.clone().unwrap_or_default();
            let font = theme::mono(10.5);
            let room = (ui.available_width() - 4.0).max(80.0);
            let path = middle_ellipsize(ui, &path, &font, room);
            ui.add(
                egui::Label::new(RichText::new(path).font(font).color(theme::TEXT_SECONDARY))
                    .selectable(false)
                    .truncate(),
            )
            .on_hover_text("Kept recording");
        });
    } else if app.settings.labs.keep_recordings {
        ui.add_space(theme::S8);
        label(
            ui,
            "No kept audio for this entry.",
            11.0,
            theme::TEXT_SECONDARY,
            false,
        );
    }

    if let Some(rewritten) = app.ui.history_rewrite.clone() {
        ui.add_space(theme::S16);
        hairline(ui);
        ui.add_space(theme::S12);
        let row_w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width((row_w - 170.0).max(140.0));
                section_heading(ui, "Rewritten copy");
                ui.add_space(theme::S2);
                mono_label(
                    ui,
                    "current mode · history unchanged",
                    10.0,
                    theme::TEXT_SECONDARY,
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ghost_button(ui, "Dismiss").clicked() {
                    app.ui.history_rewrite = None;
                }
                if ghost_button(ui, "Copy").clicked() {
                    let _ = crate::platform::set_clipboard_text(&rewritten);
                    app.toast("Copied rewritten text.");
                }
            });
        });
        ui.add_space(theme::S8);
        reading_text(ui, &rewritten, 13.5, 21.0, theme::TEXT_PRIMARY, false);
    }
}

// ---------------------------------------------------------------------------
// Detail actions

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionTone {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HistoryAction {
    Copy,
    Paste,
    Play,
    Stop,
    Retranscribe,
    Fix,
    CopyAudio,
    Rewrite,
}

fn draw_action(ui: &mut Ui, label: &str, tone: ActionTone) -> Response {
    match tone {
        ActionTone::Primary => primary_button(ui, label),
        ActionTone::Secondary => secondary_button(ui, label),
        ActionTone::Ghost => ghost_button(ui, label),
        ActionTone::Danger => danger_button(ui, label),
    }
}

/// Natural width of a `common` button (text + side padding, floored at the
/// minimum width), plus 2 px of slack so the button never has to clamp.
fn natural_width(ui: &Ui, label: &str, tone: ActionTone) -> f32 {
    // Mirrors `common::key_width` (hardware keys measure their engraved label).
    key_width(ui, label, tone == ActionTone::Ghost) + 2.0
}

/// Flowing row of buttons: each button keeps its natural width and a button
/// that would not fit starts a new row instead of being squeezed (a squeezed
/// button clips its label, which the design forbids). Returns the action that
/// was clicked, if any.
fn action_flow(
    ui: &mut Ui,
    actions: &[(HistoryAction, &str, ActionTone)],
) -> Option<HistoryAction> {
    if actions.is_empty() {
        return None;
    }
    let spacing = ui.spacing().item_spacing.x;
    let width = ui.available_width().max(64.0);
    let widths: Vec<f32> = actions
        .iter()
        .map(|(_, label, tone)| natural_width(ui, label, *tone))
        .collect();

    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0.0;
    for (index, w) in widths.iter().copied().enumerate() {
        let current = rows.last_mut().expect("rows is never empty");
        if current.is_empty() {
            current.push(index);
            used = w;
        } else if used + spacing + w <= width {
            current.push(index);
            used += spacing + w;
        } else {
            rows.push(vec![index]);
            used = w;
        }
    }

    let mut clicked = None;
    for row in rows {
        ui.horizontal(|ui| {
            for index in row {
                let (action, label, tone) = actions[index];
                if draw_action(ui, label, tone).clicked() {
                    clicked = Some(action);
                }
            }
        });
    }
    clicked
}

fn history_actions(app: &mut BerlivoApp, ui: &mut Ui, entry: &HistoryEntry, text: &str) {
    // UI-only playback window so Stop is contextual without adding app state.
    let playing_key = egui::Id::new(("history-audio", entry.id));
    let started: Option<f64> = ui.data(|d| d.get_temp(playing_key));
    let playing = started
        .is_some_and(|t| ui.input(|i| i.time) - t < (entry.duration_ms as f64 / 1000.0).max(1.0));

    let mut actions: Vec<(HistoryAction, &str, ActionTone)> =
        vec![(HistoryAction::Copy, "Copy", ActionTone::Primary)];
    actions.push((HistoryAction::Paste, "Paste", ActionTone::Secondary));
    if entry.has_recording() {
        if playing {
            actions.push((HistoryAction::Stop, "Stop audio", ActionTone::Secondary));
        } else {
            actions.push((HistoryAction::Play, "Play", ActionTone::Secondary));
        }
        actions.push((
            HistoryAction::Retranscribe,
            "Re-transcribe",
            ActionTone::Secondary,
        ));
    }
    if app.settings.labs.output_fixes {
        actions.push((HistoryAction::Fix, "Fix output…", ActionTone::Secondary));
    }
    if entry.has_recording() && app.settings.labs.copy_dictation_audio {
        actions.push((
            HistoryAction::CopyAudio,
            "Copy audio file",
            ActionTone::Secondary,
        ));
    }
    if app.settings.labs.history_actions && entry.raw_text.is_some() {
        actions.push((
            HistoryAction::Rewrite,
            "Rewrite with current mode & copy",
            ActionTone::Secondary,
        ));
    }

    match action_flow(ui, &actions) {
        Some(HistoryAction::Copy) => {
            let _ = crate::platform::set_clipboard_text(text);
            app.toast("Copied transcript.");
        }
        Some(HistoryAction::Paste) => app.paste_specific(text),
        Some(HistoryAction::Play) => match app.play_history_audio(entry.id) {
            Ok(()) => {
                let now = ui.input(|i| i.time);
                ui.data_mut(|d| d.insert_temp(playing_key, now));
            }
            Err(error) => app.toast(error),
        },
        Some(HistoryAction::Stop) => {
            ui.data_mut(|d| d.remove::<f64>(playing_key));
            app.stop_history_audio();
        }
        Some(HistoryAction::Retranscribe) => {
            if !app.ui.history_retranscribing {
                app.retranscribe_history(entry.id);
            }
        }
        Some(HistoryAction::Fix) => {
            app.ui.history_fix_id = if app.ui.history_fix_id == Some(entry.id) {
                None
            } else {
                Some(entry.id)
            };
            app.ui.history_fix_text = entry.final_text.clone();
        }
        Some(HistoryAction::CopyAudio) => {
            if let Err(error) = app.copy_history_audio(entry.id) {
                app.toast(error);
            }
        }
        Some(HistoryAction::Rewrite) => {
            let _ = app.rewrite_history_entry(entry.id);
        }
        None => {}
    }
}

// ---------------------------------------------------------------------------
// Shared bits

/// Wrapped, non-selectable mono readout (values, timestamps, counts).
fn mono_label(ui: &mut Ui, text: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(
        egui::Label::new(
            RichText::new(text.into())
                .font(theme::mono(size))
                .color(color),
        )
        .selectable(false)
        .wrap(),
    )
}

/// Long-form reading copy clamped to the 65–72 ch transcript measure.
fn reading_text(ui: &mut Ui, text: &str, size: f32, line_h: f32, color: Color32, selectable: bool) {
    ui.scope(|ui| {
        ui.set_max_width(TRANSCRIPT_MEASURE.min(ui.available_width()));
        ui.add(
            egui::Label::new(
                RichText::new(text)
                    .font(theme::sans(size))
                    .line_height(Some(line_h))
                    .color(color),
            )
            .selectable(selectable)
            .wrap(),
        );
    });
}

/// Quiet centered empty state with a single history glyph.
fn history_empty(ui: &mut Ui, title: &str, body: &str) {
    ui.add_space(theme::S32);
    ui.vertical_centered(|ui| {
        icons::show(ui, Icon::History, 18.0, theme::TEXT_MUTED);
        ui.add_space(theme::S8);
        label(ui, title, 15.0, theme::TEXT_PRIMARY, true);
        ui.add_space(theme::S6);
        ui.scope(|ui| {
            ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
            label(ui, body, 12.5, theme::TEXT_SECONDARY, false);
        });
    });
}
