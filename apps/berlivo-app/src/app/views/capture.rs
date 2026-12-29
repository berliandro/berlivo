//! Capture pane — Signal Studio.
//!
//! One settings card of 820 px hairline rows, a single orange CTA, a flat
//! recent-captures list and a quiet collapsed parity note.
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, Layout, Margin, Pos2, Response, RichText,
    ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
};

use super::super::theme;
use super::super::{BerlivoApp, CaptureTarget};
use super::common::*;

/// Row height of a recent-captures entry.
const SHOT_ROW_H: f32 = 34.0;
/// Width reserved for the `Open` ghost action on the right of a capture row.
const OPEN_W: f32 = 66.0;

pub(super) fn pane_capture(app: &mut BerlivoApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .id_salt("capture-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            prose(
                ui,
                "Full-screen stills with an optional countdown, clipboard copy and history — start from the shortcut in any app or take one right here.",
                13.5,
                theme::TEXT_SECONDARY,
            );
            ui.add_space(theme::S24);

            // Settings: one matte card, max 820 px, a hairline under every row.
            ui.scope(|ui| {
                clamp_width(ui, ROW_MAX_W);
                card(ui, |ui| {
                    let mut enabled = app.settings.capture.enabled;
                    if setting_toggle(
                        ui,
                        "Enable screenshots",
                        "Save a PNG and copy it to the clipboard from any app.",
                        &mut enabled,
                    ) {
                        app.settings.capture.enabled = enabled;
                        app.save_settings();
                    }

                    setting_row(
                        ui,
                        "Capture shortcut",
                        &format!(
                            "Also F9 by default. Current: {}",
                            app.settings.capture.hotkey
                        ),
                        |ui| {
                            let capturing =
                                app.ui.capture_target == Some(CaptureTarget::Capture);
                            let resp = secondary_button(
                                ui,
                                if capturing { "Press keys…" } else { "Change" },
                            );
                            let resp = if capturing {
                                resp.on_hover_text("Press keys or a modifier… (Esc cancels)")
                            } else {
                                resp
                            };
                            if resp.clicked() {
                                app.ui.capture_target = Some(CaptureTarget::Capture);
                                app.begin_shortcut_capture(ui.ctx());
                            }
                        },
                    );

                    let mut copy = app.settings.capture.copy_to_clipboard;
                    if setting_toggle(
                        ui,
                        "Copy to clipboard",
                        "Place the captured image on the clipboard.",
                        &mut copy,
                    ) {
                        app.settings.capture.copy_to_clipboard = copy;
                        app.save_settings();
                    }

                    let mut copy_only = app.settings.capture.copy_only;
                    if setting_toggle(
                        ui,
                        "Copy only (no file)",
                        "Skip the PNG and history entry; clipboard only.",
                        &mut copy_only,
                    ) {
                        app.settings.capture.copy_only = copy_only;
                        app.save_settings();
                    }

                    let mut timer = app.settings.capture.timer_seconds;
                    setting_row(
                        ui,
                        "Countdown timer",
                        "Wait before capturing so you can arrange windows.",
                        |ui| {
                            let options = vec![
                                (0u64, "No delay".to_owned()),
                                (2, "2 seconds".to_owned()),
                                (3, "3 seconds".to_owned()),
                                (5, "5 seconds".to_owned()),
                                (10, "10 seconds".to_owned()),
                            ];
                            let text = options
                                .iter()
                                .find(|(v, _)| *v == timer)
                                .map(|(_, l)| l.clone())
                                .unwrap_or_else(|| "No delay".into());
                            if let Some(v) = combo_box(
                                ui,
                                "capture-timer",
                                &text,
                                &options,
                                &timer,
                                130.0,
                            ) {
                                timer = v;
                            }
                        },
                    );
                    if timer != app.settings.capture.timer_seconds {
                        app.settings.capture.timer_seconds = timer;
                        app.save_settings();
                    }

                    let mut history_on = app.settings.capture.history_enabled;
                    if setting_toggle(
                        ui,
                        "Screenshot history",
                        "List recent captures below for quick access.",
                        &mut history_on,
                    ) {
                        app.settings.capture.history_enabled = history_on;
                        app.save_settings();
                    }

                    // Save folder: labeled row, path well opposite the label.
                    let row_w = ui.available_width().min(ROW_MAX_W);
                    ui.scope(|ui| {
                        ui.set_width(row_w);
                        ui.set_max_width(row_w);
                        ui.add_space(theme::S12);
                        ui.horizontal(|ui| {
                            ui.set_min_height(30.0);
                            ui.spacing_mut().item_spacing.x = theme::S8;
                            let text_w = (row_w - 360.0).clamp(180.0, 560.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(text_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(text_w);
                                    ui.set_max_width(text_w);
                                    label(ui, "Save folder", 13.0, theme::TEXT_PRIMARY, true);
                                    label(
                                        ui,
                                        "PNGs are written here. Blank uses the default folder.",
                                        11.5,
                                        theme::TEXT_SECONDARY,
                                        false,
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mut folder =
                                    app.settings.capture.folder.clone().unwrap_or_default();
                                let hint =
                                    default_capture_folder(app).to_string_lossy().into_owned();
                                if well_text(
                                    ui,
                                    "capture-folder",
                                    &mut folder,
                                    &hint,
                                    320.0,
                                    theme::mono(11.5),
                                )
                                .changed()
                                {
                                    app.settings.capture.folder = if folder.trim().is_empty() {
                                        None
                                    } else {
                                        Some(folder.trim().to_owned())
                                    };
                                    app.save_settings();
                                }
                            });
                        });
                        ui.add_space(theme::S12);
                        hairline(ui);
                    });
                });
            });

            ui.add_space(theme::S16);

            // Actions: the single orange CTA, then secondary / ghost openers.
            ui.scope(|ui| {
                clamp_width(ui, ROW_MAX_W);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S8;
                    if primary_button(ui, "Take screenshot now").clicked() {
                        app.take_screenshot();
                    }
                    if secondary_button(ui, "Open folder").clicked() {
                        let _ = std::fs::create_dir_all(default_capture_folder(app));
                        let _ = open::that(default_capture_folder(app));
                    }
                    if let Some(latest) = &app.ui.screenshot_latest {
                        if ghost_button(ui, "Open latest").clicked() {
                            let _ = open::that(latest);
                        }
                    }
                });
            });
            if let Some(message) = &app.ui.capture_msg {
                ui.add_space(theme::S8);
                ui.scope(|ui| {
                    clamp_width(ui, ROW_MAX_W);
                    label(ui, message, 12.0, theme::TEXT_SECONDARY, false);
                });
            }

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

                ui.add_space(theme::S24);
                ui.scope(|ui| {
                    clamp_width(ui, ROW_MAX_W);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S8;
                        label(ui, "Recent captures", 14.0, theme::TEXT_PRIMARY, true);
                        label(
                            ui,
                            format!("{} kept", shots.len()),
                            11.5,
                            theme::TEXT_SECONDARY,
                            false,
                        );
                    });
                    ui.add_space(theme::S8);
                    if shots.is_empty() {
                        label(
                            ui,
                            "No captures yet. Press F9 or use Take screenshot now.",
                            12.0,
                            theme::TEXT_SECONDARY,
                            false,
                        );
                    } else {
                        // Flat well list: rows split by full-width hairlines.
                        egui::Frame::new()
                            .fill(theme::BG_WELL)
                            .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                            .inner_margin(Margin::same(0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                for (idx, (path, _)) in shots.iter().take(8).enumerate() {
                                    if idx > 0 {
                                        hairline(ui);
                                    }
                                    let name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_default();
                                    if capture_row(ui, &name) {
                                        let _ = open::that(path);
                                    }
                                }
                            });
                    }
                });
            }

            ui.add_space(theme::S24);
            // Parity detail is reference material: a quiet disclosure, closed by
            // default, one line of summary instead of a DONE/TODO card.
            egui::CollapsingHeader::new(
                RichText::new(
                    "What Capture covers — stills, clipboard, countdown and history; no area picker or recording.",
                )
                .font(theme::sans(12.0))
                .color(theme::TEXT_SECONDARY),
            )
            .default_open(false)
            .show(ui, |ui| {
                ui.add_space(theme::S4);
                ui.scope(|ui| {
                    ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
                    label(
                        ui,
                        "Full-screen stills, clipboard copy, countdown, copy-only and recent history work. Area/window picking, screen recording and annotation do not yet.",
                        12.5,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                    ui.add_space(theme::S8);
                    for line in [
                        "Working: global shortcut (F9 by default, configurable), PNG saved to the save folder, clipboard copy, countdown timer, copy-only mode, screenshot history and quick access.",
                        "Not yet: area or window picker, screen recording with video and microphone, annotation drawing, narration and contact sheets.",
                        "Not planned: routing captures to OpenCode sessions — Berlivo has no OpenCode dependency.",
                    ] {
                        label(ui, line, 11.5, theme::TEXT_SECONDARY, false);
                        ui.add_space(theme::S4);
                    }
                });
            });
            ui.add_space(theme::S24);
        });
}

/// One recent-capture row: mono filename with middle ellipsis and Open in a
/// fixed right column. Returns true when the row asks to open the file.
fn capture_row(ui: &mut Ui, name: &str) -> bool {
    let row_w = ui.available_width();
    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, SHOT_ROW_H), Sense::hover());
    if ui.rect_contains_pointer(row_rect) {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(0), theme::BG_SURFACE_HOVER);
    }
    let inner = row_rect.shrink2(Vec2::new(theme::S12, 0.0));
    let mut open = false;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.set_clip_rect(row_rect.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing.x = theme::S8;
            let name_w = (inner.width() - OPEN_W - theme::S8).max(60.0);
            let font = theme::mono(12.0);
            let (name_rect, resp) =
                ui.allocate_exact_size(Vec2::new(name_w, SHOT_ROW_H), Sense::click());
            let shown = middle_ellipsize(ui, name, &font, name_w);
            ui.painter().text(
                Pos2::new(name_rect.left(), name_rect.center().y),
                Align2::LEFT_CENTER,
                shown,
                font,
                theme::TEXT_PRIMARY,
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                open = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Open").clicked() {
                    open = true;
                }
            });
        },
    );
    open
}

/// Recessed single-line field used for the save folder path.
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
