//! About view: one seamless Signal Studio surface divided by hairlines.
//!
//! Brand, updates, shortcuts, data paths + harness summary, what's new,
//! activity and credits/parity all live on one matte panel. No nested cards,
//! no screws; prose is clamped to the reading measure.
use berlivo_core::history::format_local;
use berlivo_core::{labs, VERSION};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, RichText, ScrollArea, Sense,
    Ui, Vec2,
};

use super::super::icons::Icon;
use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

pub(super) fn pane_about(app: &mut BerlivoApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .id_salt("about-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // ONE seamless surface; every section is separated by a hairline.
            card(ui, |ui| {
                ui.set_width(ui.available_width());

                brand_section(app, ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                updates_section(app, ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                shortcuts_section(app, ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                data_columns_section(app, ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                whats_new_section(ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                activity_section(app, ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                diagnostics_section(app, ui);
                ui.add_space(theme::S20);
                hairline(ui);

                ui.add_space(theme::S20);
                credits_section(app, ui);
            });
            // Bottom padding: the scroll area always ends with 24 px.
            ui.add_space(theme::S24);
        });
}

// ---------------------------------------------------------------------------
// Shared bits

fn heading(ui: &mut Ui, text: &str) {
    label(ui, text, 14.5, theme::TEXT_PRIMARY, true);
}

fn mono_text(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.add(
        egui::Label::new(RichText::new(text).font(theme::mono(size)).color(color))
            .selectable(false)
            .wrap(),
    );
}

fn status_line(ui: &mut Ui, dot_color: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S8;
        status_dot(ui, dot_color);
        label(ui, text, 12.5, theme::TEXT_PRIMARY, false);
    });
}

// ---------------------------------------------------------------------------
// Brand row

fn brand_section(app: &mut BerlivoApp, ui: &mut Ui) {
    let width = ui.available_width();
    let action_w = 200.0_f32;
    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::hover());

    // Hollow-outline BERLIVO logotype: the only outlined lettering in the app.
    let logo_rect = Rect::from_min_size(
        Pos2::new(row_rect.left(), row_rect.top() + 3.0),
        Vec2::new(168.0, 50.0),
    );
    super::super::hardware::title::paint_title(
        ui.painter(),
        logo_rect,
        super::super::hardware::tokens::LOGO_OUTLINE,
    );

    // Version + tagline, clamped so the update key never collides with it.
    let text_left = logo_rect.right() + theme::S20;
    let text_right = (row_rect.right() - action_w - theme::S8).max(text_left + 120.0);
    let text_rect = Rect::from_min_max(
        Pos2::new(text_left, row_rect.top()),
        Pos2::new(text_right, row_rect.bottom()),
    );
    {
        let mut text_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        text_ui.spacing_mut().item_spacing.y = theme::S2;
        // Vertically centre the two text lines against the logotype.
        text_ui.add_space(8.0);
        text_ui.add(
            egui::Label::new(
                RichText::new(format!("Version {VERSION}"))
                    .font(theme::sans_bold(17.0))
                    .color(theme::TEXT_PRIMARY),
            )
            .selectable(false),
        );
        let version_line = "Pure Rust · cloud speech-to-text harness";
        let font = theme::sans(12.0);
        let shown = ellipsize(&text_ui, version_line, &font, text_rect.width());
        text_ui
            .add(
                egui::Label::new(RichText::new(shown).font(font).color(theme::TEXT_SECONDARY))
                    .selectable(false)
                    .wrap(),
            )
            .on_hover_text(version_line);
    }

    // Update action rail: right-aligned and vertically centered.
    let action_rect = Rect::from_min_max(
        Pos2::new(text_rect.right() + theme::S8, row_rect.top()),
        Pos2::new(row_rect.right(), row_rect.bottom()),
    );
    let mut action_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(action_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    brand_update_action(app, &mut action_ui);

    ui.add_space(theme::S12);
    prose(
        ui,
        "A lightweight desktop voice-to-text harness with Hex's dictation workflow, powered by Groq Whisper and Google Gemini Transcribe instead of a local model.",
        12.5,
        theme::TEXT_SECONDARY,
    );
}

/// One primary update control at most: `Check for updates` when nothing is
/// pending, `Install & restart` when an update is ready to install.
fn brand_update_action(app: &mut BerlivoApp, ui: &mut Ui) {
    let update_ready = app
        .ui
        .update
        .info
        .as_ref()
        .is_some_and(|u| u.update_available);
    let busy = app.ui.update.downloading || app.ui.update.installing;
    if update_ready {
        if !busy && primary_button(ui, "Install & restart").clicked() {
            app.spawn_update_download();
        }
        // Quiet re-check stays reachable while an update is staged or pending.
        if icon_button(ui, Icon::Refresh, "Check for updates again").clicked()
            && !app.ui.update.checking
        {
            app.spawn_update_check();
        }
    } else if app.ui.update.checking {
        primary_enabled(ui, "Checking…", false);
    } else if primary_button(ui, "Check for updates").clicked() {
        app.spawn_update_check();
    }
}

// ---------------------------------------------------------------------------
// Updates

fn updates_section(app: &mut BerlivoApp, ui: &mut Ui) {
    heading(ui, "Updates");
    ui.add_space(theme::S8);

    if app.ui.update.checking {
        status_line(ui, theme::TEXT_SECONDARY, "Checking GitHub Releases…");
    } else if let Some(error) = app.ui.update.error.clone() {
        status_line(ui, theme::STATUS_DANGER, "Update check failed");
        ui.add_space(theme::S4);
        prose(ui, error, 12.0, theme::TEXT_SECONDARY);
    } else if let Some(info) = app.ui.update.info.clone() {
        if info.update_available {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::S8;
                status_dot(ui, theme::STATUS_WARN);
                label(ui, "Update available", 12.5, theme::TEXT_PRIMARY, true);
                mono_text(
                    ui,
                    &format!("v{} → v{}", info.current_version, info.latest_version),
                    12.0,
                    theme::TEXT_SECONDARY,
                );
            });
            ui.add_space(theme::S4);
            label(
                ui,
                format!(
                    "You have {}. Installs per-user — no UAC prompt, restarts in seconds.",
                    info.current_version
                ),
                11.5,
                theme::TEXT_SECONDARY,
                false,
            );

            if let Some(note) = info.cache_note.clone() {
                ui.add_space(theme::S6);
                prose(ui, note, 11.5, theme::STATUS_WARN);
            }

            if app.ui.update.downloading {
                let (done, total, asset) = app.ui.update.progress.clone();
                let frac = if total > 0 {
                    done as f32 / total as f32
                } else {
                    0.0
                };
                ui.add_space(theme::S12);
                ui.scope(|ui| {
                    ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
                    progress_bar(ui, frac, theme::SIGNAL_ORANGE);
                    ui.add_space(theme::S6);
                    let font = theme::mono(10.5);
                    let line = format!(
                        "{:.1} / {:.1} MB · {asset}",
                        done as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0
                    );
                    let max_w = ui.available_width();
                    let shown = ellipsize(ui, &line, &font, max_w);
                    ui.add(
                        egui::Label::new(
                            RichText::new(shown).font(font).color(theme::TEXT_SECONDARY),
                        )
                        .selectable(false)
                        .wrap(),
                    )
                    .on_hover_text(line);
                });
            }
            if app.ui.update.installing {
                ui.add_space(theme::S8);
                label(
                    ui,
                    "Restarting into the new version…",
                    12.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            }

            let notes: String = info.release.notes.chars().take(700).collect();
            if !notes.trim().is_empty() {
                ui.add_space(theme::S12);
                prose(ui, notes.trim(), 12.0, theme::TEXT_SECONDARY);
            }
        } else {
            status_line(
                ui,
                theme::STATUS_READY,
                &format!(
                    "You're up to date (latest release: {}).",
                    info.latest_version
                ),
            );
        }
        ui.add_space(theme::S12);
        prose(
            ui,
            format!(
                "Repository {} · channel {:?} · checked just now",
                app.settings.updates.repo, app.settings.updates.channel
            ),
            11.0,
            theme::TEXT_SECONDARY,
        );
    } else {
        status_line(ui, theme::TEXT_SECONDARY, "No update check has run yet.");
        ui.add_space(theme::S4);
        prose(
            ui,
            "GitHub repository is configured in Settings.",
            11.5,
            theme::TEXT_SECONDARY,
        );
    }
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts

fn shortcuts_section(app: &BerlivoApp, ui: &mut Ui) {
    heading(ui, "Keyboard shortcuts");
    ui.add_space(theme::S8);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S8);
        shortcut_pair(
            ui,
            &app.settings.general.dictation_hotkey,
            "Dictate (hold or toggle)",
        );
        if let Some(paste) = &app.settings.general.paste_last_hotkey {
            shortcut_pair(ui, paste, "Paste last");
        }
        shortcut_pair(ui, &app.settings.general.cancel_hotkey, "Cancel recording");
        shortcut_pair(ui, &app.settings.capture.hotkey, "Screenshot");
    });
    ui.add_space(theme::S12);
    prose(
        ui,
        "CLI: `berlivo status`, `berlivo transcribe file.wav`, `berlivo quota`, `berlivo history --since 7d --json`, `berlivo meetings show latest --md`, `berlivo mcp`.",
        11.0,
        theme::TEXT_SECONDARY,
    );
}

/// One wrapped shortcut unit: keycap + caption kept on the same line.
fn shortcut_pair(ui: &mut Ui, keys: &str, caption: &str) {
    ui.scope(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S8;
            keycap_chip(ui, keys);
            label(ui, caption, 12.0, theme::TEXT_SECONDARY, false);
        });
    });
}

fn keycap_chip(ui: &mut Ui, legend: &str) {
    let font = theme::mono(10.5);
    let galley =
        ui.painter()
            .layout_no_wrap(legend.to_owned(), font.clone(), theme::TEXT_SECONDARY);
    let width = (galley.size().x + 12.0).max(24.0);
    let height = (galley.size().y + 4.0).max(18.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        theme::keycap(ui.painter(), rect, legend);
    }
}

// ---------------------------------------------------------------------------
// Two equal-height columns: data paths | harness summary

fn data_columns_section(app: &BerlivoApp, ui: &mut Ui) {
    let gap = theme::S16;
    let width = ui.available_width();
    let col_w = ((width - gap) / 2.0).max(200.0);
    let mut left_rect = Rect::NOTHING;
    let mut right_rect = Rect::NOTHING;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, theme::S4);
        let left = ui.allocate_ui_with_layout(
            Vec2::new(col_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(col_w);
                ui.set_max_width(col_w);
                data_paths_column(app, ui, col_w);
            },
        );
        left_rect = left.response.rect;
        let measured_h = left_rect.height();
        let right = ui.allocate_ui_with_layout(
            Vec2::new(col_w, measured_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(col_w);
                ui.set_max_width(col_w);
                ui.set_min_height(measured_h);
                harness_column(app, ui, col_w);
            },
        );
        right_rect = right.response.rect;
    });

    // Vertical hairline between the two columns, spanning the equal height.
    let x = ((left_rect.right() + right_rect.left()) * 0.5).round();
    let top = left_rect.top().min(right_rect.top()) + theme::S2;
    let bottom = left_rect.bottom().max(right_rect.bottom()) - theme::S2;
    if bottom > top {
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + theme::HAIRLINE, bottom)),
            CornerRadius::same(0),
            theme::BORDER_SUBTLE,
        );
    }
}

fn data_paths_column(app: &BerlivoApp, ui: &mut Ui, col_w: f32) {
    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme::S4);
    heading(ui, "Where your data lives");
    ui.add_space(theme::S4);

    let path_font = theme::mono(10.5);
    for (caption, path) in [
        (
            "Settings & history",
            app.paths.data_dir.display().to_string(),
        ),
        (
            "Encrypted keys, logs, local API token",
            app.paths.local_dir.display().to_string(),
        ),
        (
            "Meetings",
            app.settings.meetings_dir(&app.paths).display().to_string(),
        ),
    ] {
        label(ui, caption, 11.0, theme::TEXT_SECONDARY, false);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(col_w, 30.0), Sense::hover());
        let content = theme::well(ui.painter(), rect, theme::RADIUS_CONTROL, false, false);
        let shown = middle_ellipsize(ui, &path, &path_font, (content.width() - 2.0).max(20.0));
        if ui.is_rect_visible(rect) {
            ui.painter().with_clip_rect(content).text(
                Pos2::new(content.left(), content.center().y),
                Align2::LEFT_CENTER,
                shown,
                path_font.clone(),
                theme::TEXT_PRIMARY,
            );
        }
        resp.on_hover_text(path);
        ui.add_space(theme::S4);
    }

    ui.add_space(theme::S4);
    prose(
        ui,
        "API keys are encrypted with Windows DPAPI for your account. Audio goes only to the providers you call.",
        11.5,
        theme::TEXT_SECONDARY,
    );
}

fn harness_column(app: &BerlivoApp, ui: &mut Ui, col_w: f32) {
    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme::S4);
    heading(ui, "Cloud harness at a glance");
    ui.add_space(theme::S4);

    let policy = app.effective_policy();
    let rows = [
        ("Selected model", policy.selected.key().to_owned()),
        (
            "Smart code-switching",
            if policy.smart_code_switch {
                "On — Auto goes to Gemini first"
            } else {
                "Off"
            }
            .to_owned(),
        ),
        (
            "Fallback chain",
            policy
                .fallback_chain
                .iter()
                .map(|p| p.display_name().to_owned())
                .collect::<Vec<_>>()
                .join(" → "),
        ),
        (
            "Groq",
            format!(
                "{} · {}",
                app.settings.providers.groq.default_speech_model,
                app.settings.providers.groq.base_url
            ),
        ),
        (
            "Gemini",
            format!(
                "{} · {}",
                app.settings.providers.gemini.default_speech_model,
                app.settings.providers.gemini.base_url
            ),
        ),
        (
            "Local API",
            app.api_info
                .as_ref()
                .map(|a| format!("127.0.0.1:{}", a.port))
                .unwrap_or_else(|| "off".into()),
        ),
    ];

    let key_w = 118.0_f32;
    let value_x = key_w + theme::S8;
    // 4 px inner margin keeps values off the column edge and its hairline.
    let value_w = (col_w - value_x - theme::S4).max(40.0);
    let key_font = theme::micro();
    let value_font = theme::sans(11.5);
    for (key, value) in &rows {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(col_w, 20.0), Sense::hover());
        let key_shown = ellipsize(ui, &key.to_uppercase(), &key_font, key_w - theme::S4);
        let value_shown = ellipsize(ui, value, &value_font, value_w);
        if ui.is_rect_visible(rect) {
            let painter = ui.painter().with_clip_rect(rect);
            painter.text(
                Pos2::new(rect.left(), rect.center().y),
                Align2::LEFT_CENTER,
                key_shown,
                key_font.clone(),
                theme::TEXT_SECONDARY,
            );
            painter.text(
                Pos2::new(rect.left() + value_x, rect.center().y),
                Align2::LEFT_CENTER,
                value_shown,
                value_font.clone(),
                theme::TEXT_PRIMARY,
            );
        }
        resp.on_hover_text(format!("{key}: {value}"));
    }
}

// ---------------------------------------------------------------------------
// What's new

fn whats_new_section(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S8;
        heading(ui, "What's new");
        version_pill(ui, &format!("v{VERSION}"));
    });
    ui.add_space(theme::S12);

    let items = [
        (
            "Berlivo Hardware UI",
            "Bead-blasted aluminum panels, glossy jet-black OLED glass, matte graphite hardware keys and one record-red accent, drawn as pure vectors with no raster assets. Corners follow the kit radius scale and nest concentrically.",
        ),
        (
            "Clean Berlivo bar HUD",
            "The floating HUD is the clean wordmark-free Berlivo bar: aluminum slab, brass eyelet and an OLED display with live waveform, record dot and Space Mono timer - zero buttons or icons on the bar itself. Flat textured surfaces, Space Grotesk / Space Mono type and Lucide icons carry the rest of the app.",
        ),
        (
            "Control deck: Dictate",
            "The Dictate deck pairs the clean bar with graphite transport keys, a hard-wired output selector, a large matte-aluminum Input Sensitivity knob with radial dial and a small graphite Tone Volume trim knob.",
        ),
        (
            "Meetings: You/Them + live text",
            "WASAPI loopback captures system audio for the other side of a call, merged with your microphone into You/Them turns. Live transcription chunks, call detection with policies, call-ended auto-stop, radar terms, audio-source choice, audio import and live mic muting.",
        ),
        (
            "Dictation runtime",
            "Warm microphone pre-roll and release tail, WASAPI duck/mute/pause audio, double-tap-only, shared shortcut pass-through, keyboard-layout and per-app model switching, synthesized sound sets, keep cancelled words, History playback + re-transcription + learned Output fixes, Chinese script conversion, JS/TS transforms.",
        ),
        (
            "API and capture",
            "Local API adds /dictations, /transcriptions, /models, /streams and /control. Capture adds countdown, copy-only, and a recent-captures list.",
        ),
    ];
    for (index, (item_heading, body)) in items.iter().enumerate() {
        if index > 0 {
            ui.add_space(theme::S8);
        }
        label(ui, *item_heading, 13.0, theme::TEXT_PRIMARY, true);
        ui.add_space(theme::S2);
        prose(ui, *body, 12.0, theme::TEXT_SECONDARY);
    }
    ui.add_space(theme::S12);
    prose(
        ui,
        "Still tracked honestly on docs/parity-checklist.md: area/window capture picker, video recording and the Annotate editor, streaming SSE events, and some macOS-only Hex labs.",
        11.5,
        theme::TEXT_SECONDARY,
    );
}

fn version_pill(ui: &mut Ui, text: &str) {
    let font = theme::micro();
    let upper = text.to_uppercase();
    let galley = ui
        .painter()
        .layout_no_wrap(upper.clone(), font.clone(), theme::TEXT_SECONDARY);
    let width = galley.size().x + 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        theme::matte_panel(
            ui.painter(),
            rect,
            theme::RADIUS_PILL,
            theme::BG_WELL,
            Some(theme::BORDER_SUBTLE),
        );
        ui.painter()
            .with_clip_rect(rect.shrink2(Vec2::new(2.0, 0.0)))
            .text(
                rect.center(),
                Align2::CENTER_CENTER,
                upper,
                font,
                theme::TEXT_SECONDARY,
            );
    }
}

// ---------------------------------------------------------------------------
// Activity

fn activity_section(app: &mut BerlivoApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S8;
        heading(ui, "Activity");
        mono_text(
            ui,
            &format!("{} events", app.recent_events.len()),
            11.0,
            theme::TEXT_SECONDARY,
        );
    });
    ui.add_space(theme::S8);
    labeled_search(
        ui,
        "activity-filter",
        "Filter activity",
        &mut app.ui.activity_filter,
        "meeting, dictation, capture…",
        280.0,
    );
    ui.add_space(theme::S12);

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
        label(ui, "No activity yet.", 12.0, theme::TEXT_SECONDARY, false);
    }
    for (ts, kind, message) in events {
        activity_row(ui, ts, &kind, &message);
        hairline(ui);
    }

    ui.add_space(theme::S12);
    let log_path = app.paths.logs_dir.join("berlivo.ndjson");
    micro_log_path(ui, "Full log", &log_path.display().to_string());
}

// ---------------------------------------------------------------------------
// Diagnostics

fn diagnostics_section(app: &mut BerlivoApp, ui: &mut Ui) {
    heading(ui, "Diagnostics");
    ui.add_space(theme::S8);
    prose(
        ui,
        "Support bundle with version, OS, data paths, log sizes, state summary and recent activity. API keys, local-API tokens and settings contents are never included; log lines are redacted.",
        12.0,
        theme::TEXT_SECONDARY,
    );
    ui.add_space(theme::S12);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S8;
        if secondary_button(ui, "Copy diagnostics").clicked() {
            app.copy_diagnostics();
        }
        if secondary_button(ui, "Save support bundle").clicked() {
            app.save_support_bundle();
        }
    });
    if let Some(message) = app.ui.diagnostics_msg.clone() {
        ui.add_space(theme::S8);
        prose(ui, message, 11.5, theme::TEXT_SECONDARY);
    }
}

fn activity_row(ui: &mut Ui, ts: i64, kind: &str, message: &str) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    let kind_w = 64.0_f32;
    let time_w = 96.0_f32;
    let x_kind = rect.left() + 16.0;
    let x_time = x_kind + kind_w + theme::S8;
    let x_msg = x_time + time_w + theme::S8;
    let msg_w = (rect.right() - x_msg).max(40.0);

    let kind_font = theme::micro();
    let time_font = theme::mono(10.5);
    let msg_font = theme::sans(11.5);
    let kind_up = kind.to_uppercase();
    let kind_shown = ellipsize(ui, &kind_up, &kind_font, kind_w);
    let time_text = format_local(ts);
    let time_shown = ellipsize(ui, &time_text, &time_font, time_w);
    let msg_shown = ellipsize(ui, message, &msg_font, msg_w);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        // 6 px kind dot.
        painter.circle_filled(
            Pos2::new(rect.left() + 4.0, rect.center().y),
            3.0,
            activity_color(kind),
        );
        painter.text(
            Pos2::new(x_kind, rect.center().y),
            Align2::LEFT_CENTER,
            kind_shown,
            kind_font,
            theme::TEXT_SECONDARY,
        );
        painter.text(
            Pos2::new(x_time, rect.center().y),
            Align2::LEFT_CENTER,
            time_shown,
            time_font,
            theme::TEXT_SECONDARY,
        );
        painter.text(
            Pos2::new(x_msg, rect.center().y),
            Align2::LEFT_CENTER,
            msg_shown,
            msg_font,
            theme::TEXT_PRIMARY,
        );
    }
    resp.on_hover_text(format!("{} · {} · {}", kind_up, time_text, message));
}

fn activity_color(kind: &str) -> Color32 {
    let kind = kind.to_lowercase();
    if kind.contains("dict") {
        theme::TEXT_PRIMARY
    } else if kind.contains("meet") {
        theme::TEXT_SECONDARY
    } else if kind.contains("capt") {
        theme::STATUS_READY
    } else if kind.contains("update") {
        theme::STATUS_WARN
    } else if kind.contains("error") || kind.contains("fail") || kind.contains("secret") {
        theme::STATUS_DANGER
    } else {
        theme::TEXT_MUTED
    }
}

/// Micro monospace full log path with middle ellipsis and a hover tooltip.
fn micro_log_path(ui: &mut Ui, prefix: &str, path: &str) {
    let font = theme::mono(9.5);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let prefix_text = format!("{prefix}: ");
    let prefix_w = ui
        .painter()
        .layout_no_wrap(prefix_text.clone(), font.clone(), theme::TEXT_SECONDARY)
        .size()
        .x;
    let shown = middle_ellipsize(ui, path, &font, (width - prefix_w - 2.0).max(40.0));
    if ui.is_rect_visible(rect) {
        ui.painter().with_clip_rect(rect).text(
            Pos2::new(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            format!("{prefix_text}{shown}"),
            font,
            theme::TEXT_SECONDARY,
        );
    }
    resp.on_hover_text(format!("{prefix}: {path}"));
}

// ---------------------------------------------------------------------------
// Credits / parity (always last)

fn credits_section(app: &mut BerlivoApp, ui: &mut Ui) {
    heading(ui, "Hex 3.9 parity & credits");
    ui.add_space(theme::S8);

    let counts = labs::support_counts();
    let summary = counts
        .iter()
        .map(|(k, v)| format!("{v} {k}"))
        .collect::<Vec<_>>()
        .join(" · ");
    label(
        ui,
        format!("Labs registry: {summary}."),
        11.5,
        theme::TEXT_SECONDARY,
        false,
    );
    ui.add_space(theme::S8);
    prose(
        ui,
        "Berlivo is a clean-room Rust application. Behaviour-compatible cleanup rules (filler words, spoken formatting, spoken symbols, signature, clipboard phrase, dictation style) are adapted from Hex, MIT licensed, and credited in THIRD_PARTY_NOTICES.md. The living checklist lives in docs/parity-checklist.md.",
        12.0,
        theme::TEXT_SECONDARY,
    );
    ui.add_space(theme::S12);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(theme::S8, theme::S8);
        if secondary_button(ui, "Open checklist").clicked() {
            let path = std::path::Path::new("docs/parity-checklist.md");
            let _ = open::that(if path.exists() {
                path
            } else {
                std::path::Path::new("docs")
            });
        }
        if secondary_button(ui, "Replay onboarding").clicked() {
            app.ui.onboarding_step = Some(0);
        }
        if secondary_button(ui, "Open logs folder").clicked() {
            let _ = open::that(&app.paths.logs_dir);
        }
    });
}
