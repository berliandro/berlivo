//! Dictate pane: the Signal Studio command deck.
//!
//! One column (max 1040) with a centered hero deck and a hairline-separated
//! route column that sits to the right at >= 860 content width and drops
//! below otherwise. Every transport/route/scratchpad/history callback and
//! state write is preserved verbatim from the wooden-radio build; only the
//! layout, drawing and copy are new.
use std::time::Duration;

use berlivo_core::history::format_local;
use berlivo_core::provider::{catalog_model, ProviderId};
use berlivo_core::settings::VocabularyBoost;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect,
    Response, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

use super::super::hardware::{bar, fader, knob, materials, oled, tokens as hw, typography};
use super::super::icons::{self, Icon};
use super::super::theme;
use super::super::{BerlivoApp, EngineState, LastResult, Pane};
use super::common::*;

// ---------------------------------------------------------------------------
// Small type / measure helpers

fn micro(ui: &mut Ui, text: &str, color: Color32) -> Response {
    ui.add(
        egui::Label::new(
            RichText::new(text.to_uppercase())
                .font(theme::mono(9.5))
                .color(color),
        )
        .selectable(false)
        .wrap(),
    )
}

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

/// Single-line sans text, ellipsized to `max_width` so it can never wrap or
/// clip its neighbour.
fn one_line(ui: &mut Ui, text: &str, size: f32, color: Color32, max_width: f32) -> Response {
    let fitted = ellipsize(ui, text, &theme::sans(size), max_width.max(1.0));
    label(ui, fitted, size, color, false)
}

fn mono_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), theme::mono(size), theme::TEXT_PRIMARY)
        .size()
        .x
}

/// Mirrors `common::button` so centered action rows can be measured before
/// they are laid out.
fn btn_width(ui: &Ui, text: &str, ghost: bool) -> f32 {
    key_width(ui, text, ghost)
}

/// A row of exactly `inner_w` content, centered inside `outer_w`.
fn centered_fixed(ui: &mut Ui, outer_w: f32, inner_w: f32, height: f32, add: impl FnOnce(&mut Ui)) {
    let inner = (inner_w + 2.0).min(outer_w);
    let pad = ((outer_w - inner) * 0.5).max(0.0);
    // `horizontal_top` grows to its content height (no 30px interact floor),
    // so centered rows keep the exact spacing rhythm.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);
        ui.allocate_ui_with_layout(
            Vec2::new(inner, height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.set_width(inner);
                ui.set_max_width(inner);
                add(ui);
            },
        );
    });
}

/// Centered text block up to `max_w` wide (used for the hero copy and timer).
fn centered_text(ui: &mut Ui, outer_w: f32, max_w: f32, add: impl FnOnce(&mut Ui)) {
    let w = outer_w.min(max_w).max(60.0);
    let pad = ((outer_w - w) * 0.5).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(w);
            ui.set_max_width(w);
            add(ui);
        });
    });
}

// ---------------------------------------------------------------------------
// Dictate pane

pub(super) fn pane_dictate(app: &mut BerlivoApp, ui: &mut Ui) {
    let selection = app.effective_model();
    let language = app.effective_language();
    let policy = app.effective_policy();
    let has_any_key = {
        let secrets = app.secrets_store.load();
        secrets.key(ProviderId::Groq).is_some() || secrets.key(ProviderId::Gemini).is_some()
    };

    ScrollArea::vertical()
        .id_salt("dictate-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let avail = ui.available_width();
            let col_w = avail.min(1040.0);
            let pad = ((avail - col_w) * 0.5).max(0.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    ui.spacing_mut().item_spacing.y = 0.0;

                    // First-run setup callout. With no provider key this card
                    // owns the view's one orange action; the hero CTA is
                    // demoted to secondary. While recording/processing it
                    // yields so the live signal is the only orange element.
                    if !has_any_key && app.state == EngineState::Idle {
                        card(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let w = ui.available_width();
                            let action_w = btn_width(ui, "Set up APIs", false);
                            let text_w = (w - action_w - theme::S16 - 4.0).max(180.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.vertical(|ui| {
                                    ui.set_width(text_w);
                                    ui.set_max_width(text_w);
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = theme::S8;
                                        let (dot, _) = ui.allocate_exact_size(
                                            Vec2::new(6.0, 18.0),
                                            Sense::hover(),
                                        );
                                        theme::led_dot(
                                            ui.painter(),
                                            dot.center(),
                                            theme::STATUS_WARN,
                                            false,
                                        );
                                        label(
                                            ui,
                                            "Connect a speech provider to start dictating",
                                            14.0,
                                            theme::TEXT_PRIMARY,
                                            true,
                                        );
                                    });
                                    ui.add_space(theme::S4);
                                    ui.scope(|ui| {
                                        ui.set_max_width(
                                            PROSE_MEASURE.min(ui.available_width()),
                                        );
                                        label(
                                            ui,
                                            "Add a Groq or Gemini API key. Keys stay on this PC, encrypted for your Windows account.",
                                            12.5,
                                            theme::TEXT_SECONDARY,
                                            false,
                                        );
                                    });
                                });
                                ui.add_space(theme::S16);
                                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                    if primary_button(ui, "Set up APIs").clicked() {
                                        app.ui.pane = Pane::Models;
                                    }
                                });
                            });
                        });
                        ui.add_space(theme::S16);
                    }

                    // Hero deck + route column, one matte surface split by a
                    // hairline (vertical side-by-side, horizontal stacked).
                    card(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let inner_w = ui.available_width();
                        let side_by_side = inner_w >= 840.0;
                        let route_w = if side_by_side {
                            (inner_w * 0.30).clamp(260.0, 300.0)
                        } else {
                            inner_w
                        };
                        if side_by_side {
                            let gap = theme::S20;
                            let left_w =
                                (inner_w - route_w - gap * 2.0 - theme::HAIRLINE).max(260.0);
                            let row = ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.vertical(|ui| {
                                    ui.set_width(left_w);
                                    ui.set_max_width(left_w);
                                    hero_column(app, ui, left_w, has_any_key, &selection);
                                });
                                ui.add_space(gap + theme::HAIRLINE + gap);
                                ui.vertical(|ui| {
                                    ui.set_width(route_w);
                                    ui.set_max_width(route_w);
                                    dictate_route_column(
                                        app, ui, route_w, &language, &policy, &selection,
                                    );
                                });
                            });
                            let rect = row.response.rect;
                            let sep_x = (rect.left() + left_w + gap).round();
                            materials::seam_v(
                                ui.painter(),
                                sep_x,
                                rect.top() + 4.0,
                                rect.bottom() - 4.0,
                            );
                        } else {
                            hero_column(app, ui, inner_w, has_any_key, &selection);
                            ui.add_space(theme::S16);
                            hairline(ui);
                            ui.add_space(theme::S16);
                            ui.vertical(|ui| {
                                ui.set_width(inner_w);
                                ui.set_max_width(inner_w);
                                dictate_route_column(
                                    app, ui, inner_w, &language, &policy, &selection,
                                );
                            });
                        }
                    });

                    // Call detection banner (ask policy).
                    if let Some((_key, label_text)) = app.ui.call_prompt.clone() {
                        if app.active_meeting.is_none() && app.meeting_recorder.is_none() {
                            ui.add_space(theme::S24);
                            card(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let w = ui.available_width();
                                let record_w = btn_width(ui, "Record call", false);
                                let not_now_w = btn_width(ui, "Not now", true);
                                let actions_w =
                                    record_w + not_now_w + theme::S8 + theme::S16 + 4.0;
                                let text_w = (w - actions_w).max(180.0);
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.vertical(|ui| {
                                        ui.set_width(16.0);
                                        ui.add_space(6.0);
                                        status_dot(ui, theme::STATUS_WARN);
                                    });
                                    ui.add_space(theme::S4);
                                    ui.vertical(|ui| {
                                        ui.set_width(text_w);
                                        ui.set_max_width(text_w);
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        label(
                                            ui,
                                            format!("{label_text} call detected"),
                                            14.0,
                                            theme::TEXT_PRIMARY,
                                            true,
                                        );
                                        ui.add_space(theme::S4);
                                        label(
                                            ui,
                                            "Start recording this call in Berlivo? Captions and notes are saved as a meeting.",
                                            12.5,
                                            theme::TEXT_SECONDARY,
                                            false,
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                        ui.spacing_mut().item_spacing.x = theme::S8;
                                        if ghost_button(ui, "Not now").clicked() {
                                            app.ui.call_prompt = None;
                                        }
                                        if secondary_button(ui, "Record call").clicked() {
                                            app.ui.call_prompt = None;
                                            if let Err(error) = app.start_meeting_recording() {
                                                app.toast(error);
                                            }
                                        }
                                    });
                                });
                            });
                        }
                    }

                    // Stats strip (History stats labs).
                    if app.settings.labs.history_stats && app.settings.labs.history_stats_strip
                    {
                        let now = berlivo_core::provider::now_ms();
                        let stats = app.stats_for_period(now - 30 * 86_400_000);
                        ui.add_space(theme::S24);
                        stat_strip(ui, &stats);
                    }

                    // Scratchpad card.
                    ui.add_space(theme::S24);
                    scratchpad_card(app, ui);

                    // Recent dictations (hairline rows in a well, max 5).
                    if !app.history.entries.is_empty() {
                        ui.add_space(theme::S24);
                        recent_card(app, ui);
                    }

                    // Last transcript card.
                    if let Some(result) = app.last_result.clone() {
                        ui.add_space(theme::S24);
                        result_card(app, ui, &result);
                    }

                    // Bottom padding: every ScrollArea ends with exactly 24px.
                    ui.add_space(theme::S24);
                });
            });
        });
}

// ---------------------------------------------------------------------------
// Hero deck (control deck: clean bar + hardware keys + graphite selector)

/// The clean Berlivo bar: aluminum slab, symmetric brass audio jacks and a
/// centered OLED glass with live waveform + rec dot + mono readout. No
/// buttons, icons, knobs, sliders or wordmark live on it.
fn bar_display(app: &BerlivoApp, ui: &mut Ui, width: f32) {
    // Body height so that the slab + its single soft shadow fit the column.
    let body_h = ((width - 4.0) / (bar::BAR_ASPECT + 0.74)).clamp(56.0, 150.0);
    let body_w = body_h * bar::BAR_ASPECT;
    let (shadow_l, shadow_t, shadow_r, shadow_b) = bar::shadow_extents(body_h);
    let side_pad = shadow_l.max(shadow_r) + 3.0;
    let total_w = body_w + side_pad * 2.0;
    let top_pad = shadow_t + 3.0;
    let reserve_h = top_pad + body_h + shadow_b + 3.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, reserve_h), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let left = rect.left() + ((width - total_w) * 0.5).max(0.0);
    let body = Rect::from_min_size(
        Pos2::new(left + side_pad, rect.top() + top_pad),
        Vec2::new(body_w, body_h),
    );

    let time = ui.input(|i| i.time) as f32;
    let (lamp, wave) = match app.state {
        EngineState::Idle => (
            oled::ScreenLamp::Off,
            if app.last_result.is_some() {
                oled::BarWave::Done
            } else {
                oled::BarWave::Idle
            },
        ),
        EngineState::Recording => {
            let phase = 0.5 + 0.5 * (time * std::f32::consts::TAU / 1.6).sin();
            (
                oled::ScreenLamp::On(0.74 + 0.26 * phase),
                oled::BarWave::Recording { level: app.level },
            )
        }
        EngineState::Transcribing => {
            let phase = 0.5 + 0.5 * (time * 2.4).sin();
            (
                oled::ScreenLamp::Busy(0.45 + 0.45 * phase),
                oled::BarWave::Processing,
            )
        }
    };
    let elapsed = match app.state {
        EngineState::Recording => app.rec_started.map(|t| t.elapsed()).unwrap_or_default(),
        _ => Duration::from_millis(app.last_result.as_ref().map(|r| r.duration_ms).unwrap_or(0)),
    };
    let secs = elapsed.as_secs();
    let readout = if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
    } else {
        format!("{:02}:{:02}", (secs / 60) % 60, secs % 60)
    };
    let content = oled::BarContent {
        readout: &readout,
        lamp,
        wave,
        time,
        strip: false,
        show_line: true,
    };
    let clip = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom()));
    let painter = ui.painter().with_clip_rect(clip);
    bar::paint(ui.ctx(), &painter, body, &content);
}

fn hero_column(
    app: &mut BerlivoApp,
    ui: &mut Ui,
    width: f32,
    has_key: bool,
    selection: &berlivo_core::harness::ModelSelection,
) {
    ui.spacing_mut().item_spacing.y = 0.0;

    // Deck header line: state lamp + engraved state, route model caption.
    let (state_text, state_color, state_glow) = match app.state {
        EngineState::Idle => ("READY", theme::STATUS_READY, false),
        EngineState::Recording => ("RECORDING", theme::SIGNAL_ORANGE, true),
        EngineState::Transcribing => ("TRANSCRIBING", theme::TEXT_SECONDARY, false),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S6;
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
        theme::led_dot(ui.painter(), dot.center(), state_color, state_glow);
        let galley = typography::engraved_galley(ui.painter(), state_text, 10.0, hw::LABEL_INK);
        let (grect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(grect.min, galley, hw::LABEL_INK);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let route = format!(
                "{} / {}",
                selection.provider.display_name(),
                selection.model
            );
            let fitted = ellipsize(ui, &route, &theme::mono(10.0), (width - 130.0).max(60.0));
            mono_label(ui, fitted, 10.0, theme::TEXT_SECONDARY);
        });
    });

    let (headline, subline) = match app.state {
        EngineState::Idle => (
            "Speak once. We handle the rest.".to_owned(),
            format!(
                "Hold {} to dictate — double-tap for hands-free, or start below.",
                app.settings.general.dictation_hotkey
            ),
        ),
        EngineState::Recording => (
            if app.rec_meta.as_ref().is_some_and(|m| m.locked) {
                "Listening — hands-free".to_owned()
            } else {
                "Listening…".to_owned()
            },
            "Speak naturally, then press the shortcut again or Stop when you're done.".to_owned(),
        ),
        EngineState::Transcribing => (
            "Turning speech into text…".to_owned(),
            app.busy_label.clone(),
        ),
    };
    ui.add_space(theme::S8);
    label(ui, headline, 18.0, theme::TEXT_PRIMARY, true);
    ui.add_space(theme::S2);
    ui.scope(|ui| {
        ui.set_max_width(width.min(PROSE_MEASURE));
        label(ui, subline, 12.0, theme::TEXT_SECONDARY, false);
    });

    // The clean hero bar (display object only).
    ui.add_space(theme::S4);
    bar_display(app, ui, width);
    ui.add_space(theme::S4);

    // Hardware transport keys (the one record-red key while idle/ready).
    hero_actions(app, ui, width, has_key);

    // RAW / Clean selector: hardware segmented switch.
    ui.add_space(theme::S12);
    let out_label = "OUTPUT";
    let seg_w = 148.0;
    let out_w = typography::engraved_galley(ui.painter(), out_label, 9.5, hw::LABEL_INK)
        .size()
        .x;
    let out_total = out_w + theme::S8 + seg_w;
    let out_total = ((out_total * 2.0).ceil() * 0.5).max(out_total);
    centered_fixed(ui, width, out_total.min(width), 28.0, |ui| {
        let galley = typography::engraved_galley(ui.painter(), out_label, 9.5, hw::LABEL_INK);
        let (grect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(grect.min, galley, hw::LABEL_INK);
        ui.add_space(theme::S8);
        let selected = if app.ui.raw_next { 1 } else { 0 };
        let seg = theme::segmented(ui, seg_w, &["Clean", "RAW"], selected);
        if let Some(index) = seg.clicked {
            app.ui.raw_next = index == 1;
        }
    });

    // Shortcut keycaps.
    ui.add_space(theme::S12);
    let mut legend: Vec<(String, &'static str)> =
        vec![(app.settings.general.dictation_hotkey.clone(), "Dictate")];
    if let Some(paste) = &app.settings.general.paste_last_hotkey {
        legend.push((paste.clone(), "Paste last"));
    }
    legend.push((app.settings.general.cancel_hotkey.clone(), "Cancel"));
    keycap_legend(ui, width, &legend);

    // Small matte dark trim knob: tone (time-of-day / SFX) cue volume.
    ui.add_space(theme::S20);
    let mut tone = app.settings.audio.sound_effect_volume.clamp(0.0, 1.0);
    let mut tone_changed = false;
    centered_fixed(ui, width, 224.0, 62.0, |ui| {
        let tone_resp = knob::trim(ui, &mut tone, 21.0);
        // Name the rotary trim for screen readers (slider role + 0..1 value).
        tone_resp.widget_info(|| egui::WidgetInfo::slider(true, tone as f64, "Tone volume"));
        if tone_resp.changed() {
            tone_changed = true;
        }
        ui.add_space(theme::S12);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = theme::S2;
            let galley =
                typography::engraved_galley(ui.painter(), "TONE VOLUME", 9.5, hw::LABEL_INK);
            let (grect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter().galley(grect.min, galley, hw::LABEL_INK);
            mono_label(
                ui,
                format!("{:>3.0}%", tone * 100.0),
                12.5,
                theme::TEXT_PRIMARY,
            );
            let hint = if !app.settings.audio.sound_effects || tone <= 0.005 {
                "Start / stop cues are silent"
            } else {
                "Start / stop cue level"
            };
            label(ui, hint, 10.5, theme::TEXT_SECONDARY, false);
        });
    });
    if tone_changed {
        app.settings.audio.sound_effect_volume = tone;
        app.save_settings();
    }

    // Live words preview (labs), in a quiet well at prose measure.
    if (app.settings.labs.live_text
        || app.settings.labs.faster_live_text
        || app.settings.labs.stop_phrase)
        && app.state == EngineState::Recording
        && !app.live_words.is_empty()
    {
        ui.add_space(theme::S12);
        let tail: String = {
            let chars: Vec<char> = app.live_words.chars().collect();
            chars[chars.len().saturating_sub(150)..].iter().collect()
        };
        let well_w = width.min(PROSE_MEASURE);
        let well_pad = ((width - well_w) * 0.5).max(0.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(well_pad);
            ui.allocate_ui_with_layout(
                Vec2::new(well_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(well_w);
                    ui.set_max_width(well_w);
                    let slot = ui.painter().add(egui::Shape::Noop);
                    let out = Frame::new()
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("live — {tail}"))
                                        .font(theme::sans(12.5))
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .selectable(false)
                                .wrap(),
                            );
                        });
                    let r = out.response.rect;
                    let shapes =
                        materials::well_shapes(Some(ui.ctx()), r, theme::RADIUS_SM, false, false);
                    ui.painter().set(slot, egui::Shape::Vec(shapes));
                },
            );
        });
    }
}

/// Transport hardware keys shared by all three engine states, centered under
/// the bar. Preserves every callback: start (raw/clean), stop, hands-free lock
/// toggle, cancel, paste last, and the idle "Tones off" hint.
fn hero_actions(app: &mut BerlivoApp, ui: &mut Ui, width: f32, has_key: bool) {
    match app.state {
        EngineState::Idle => {
            let cta = "Start dictation";
            let has_paste = app.last_result.is_some();
            let cta_w = btn_width(ui, cta, false);
            let paste_w = if has_paste {
                btn_width(ui, "Paste last", true)
            } else {
                0.0
            };
            let gap = theme::S12;
            let total = cta_w + if has_paste { gap + paste_w } else { 0.0 };
            centered_fixed(ui, width, total, 34.0, |ui| {
                let clicked = if has_key {
                    primary_button(ui, cta).clicked()
                } else {
                    secondary_button(ui, cta).clicked()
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
                if has_paste {
                    ui.add_space(gap);
                    if ghost_button(ui, "Paste last").clicked() {
                        let _ = app.paste_last();
                    }
                }
            });
            if !app.settings.audio.sound_effects {
                ui.add_space(theme::S4);
                centered_text(ui, width, 320.0, |ui| {
                    micro(ui, "Tones off", theme::TEXT_SECONDARY);
                });
            }
        }
        EngineState::Recording => {
            let stop_w = btn_width(ui, "Stop & transcribe", false);
            let cancel_w = btn_width(ui, "Cancel (Esc)", true);
            let seg_w = 178.0;
            let gap = theme::S12;
            let total = stop_w + gap + seg_w + gap + cancel_w;
            centered_fixed(ui, width, total, 34.0, |ui| {
                if danger_button(ui, "Stop & transcribe").clicked() {
                    let _ = app.stop_recording(false, false);
                }
                ui.add_space(gap);
                let locked = app.rec_meta.as_ref().is_some_and(|m| m.locked);
                let seg = theme::segmented(
                    ui,
                    seg_w,
                    &["Hold", "Hands-free"],
                    if locked { 1 } else { 0 },
                );
                if let Some(index) = seg.clicked {
                    if let Some(meta) = &mut app.rec_meta {
                        meta.locked = index == 1;
                    }
                }
                ui.add_space(gap);
                if ghost_button(ui, "Cancel (Esc)").clicked() {
                    let _ = app.stop_recording(true, false);
                }
            });
        }
        EngineState::Transcribing => {
            let cta = "Transcribing…";
            let w = btn_width(ui, cta, false);
            centered_fixed(ui, width, w, 34.0, |ui| {
                primary_enabled(ui, cta, false);
            });
        }
    }
}

fn draw_keycaps(ui: &mut Ui, items: &[(String, f32, &'static str)]) {
    for (index, (fitted, kw, text)) in items.iter().enumerate() {
        if index > 0 {
            ui.add_space(theme::S16);
        }
        let (rect, _) = ui.allocate_exact_size(Vec2::new(*kw, 20.0), Sense::hover());
        theme::keycap(ui.painter(), rect, fitted);
        ui.add_space(theme::S6);
        label(ui, *text, 11.5, theme::TEXT_SECONDARY, false);
    }
}

fn keycap_legend(ui: &mut Ui, outer_w: f32, entries: &[(String, &'static str)]) {
    if entries.is_empty() {
        return;
    }
    let key_font = theme::mono(10.5);
    let label_font = theme::sans(11.5);
    let mut items: Vec<(String, f32, &'static str)> = Vec::with_capacity(entries.len());
    let mut total = 0.0_f32;
    for (index, (key, text)) in entries.iter().enumerate() {
        let fitted = ellipsize(ui, key, &key_font, 160.0);
        let kw = (ui
            .painter()
            .layout_no_wrap(fitted.clone(), key_font.clone(), theme::TEXT_SECONDARY)
            .size()
            .x
            + 14.0)
            .max(26.0);
        let lw = ui
            .painter()
            .layout_no_wrap(
                (*text).to_owned(),
                label_font.clone(),
                theme::TEXT_SECONDARY,
            )
            .size()
            .x;
        total += kw + theme::S6 + lw;
        if index + 1 < entries.len() {
            total += theme::S16;
        }
        items.push((fitted, kw, *text));
    }
    if total <= outer_w {
        centered_fixed(ui, outer_w, total, 20.0, |ui| draw_keycaps(ui, &items));
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().item_spacing.y = theme::S4;
            draw_keycaps(ui, &items);
        });
    }
}

// ---------------------------------------------------------------------------
// Route column

fn route_combo(
    ui: &mut Ui,
    id: &str,
    selected_text: &str,
    options: &[(String, String)],
    current: &str,
    width: f32,
) -> Option<String> {
    let mut chosen = None;
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = hw::ALU_RECESS;
        v.widgets.inactive.bg_fill = hw::ALU_RECESS;
        v.widgets.hovered.weak_bg_fill = hw::ALU_FACE_80;
        v.widgets.hovered.bg_fill = hw::ALU_FACE_80;
        v.widgets.active.weak_bg_fill = hw::ALU_RECESS_FACE;
        v.widgets.active.bg_fill = hw::ALU_RECESS_FACE;
        v.widgets.open.weak_bg_fill = hw::ALU_FACE_80;
        v.widgets.open.bg_fill = hw::ALU_FACE_80;
        ui.spacing_mut().interact_size = Vec2::new(32.0, 30.0);
        ui.spacing_mut().button_padding = Vec2::new(8.0, 6.0);
        egui::ComboBox::from_id_salt(id)
            .selected_text(
                RichText::new(selected_text.to_owned())
                    .font(theme::sans(12.5))
                    .color(theme::TEXT_PRIMARY),
            )
            .width(width)
            .truncate()
            .icon(|ui, rect, _visuals, _open, _above| {
                icons::draw(ui.painter(), rect, Icon::ChevronDown, theme::TEXT_SECONDARY);
            })
            .show_ui(ui, |ui| {
                ui.spacing_mut().item_spacing.y = theme::S4;
                for (value, display) in options {
                    let text = RichText::new(display.clone())
                        .font(theme::sans(12.5))
                        .color(theme::TEXT_PRIMARY);
                    if ui.selectable_label(value == current, text).clicked() {
                        chosen = Some(value.clone());
                    }
                }
            });
    });
    chosen
}

/// Route column beside (or below) the deck: route summary, fallback chain,
/// etched legends, language selector, smart code-switch toggle, the large
/// matte-aluminum input-sensitivity knob and vocabulary note.
fn dictate_route_column(
    app: &mut BerlivoApp,
    ui: &mut Ui,
    width: f32,
    language: &str,
    policy: &berlivo_core::harness::HarnessPolicy,
    selection: &berlivo_core::harness::ModelSelection,
) {
    ui.spacing_mut().item_spacing.y = 0.0;

    micro(ui, "Route", theme::TEXT_SECONDARY);
    ui.add_space(theme::S8);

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

    let tag = "PRIMARY";
    let tag_w = typography::engraved_galley(ui.painter(), tag, 9.0, hw::LABEL_INK)
        .size()
        .x;
    let provider_w = (width - tag_w - theme::S8 - 4.0).max(60.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let provider_name = primary_provider.display_name();
        one_line(ui, provider_name, 13.0, theme::TEXT_PRIMARY, provider_w);
        ui.add_space(theme::S8);
        let galley = typography::engraved_galley(ui.painter(), tag, 9.0, hw::LABEL_INK);
        let (grect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(grect.min, galley, hw::LABEL_INK);
    });
    ui.add_space(theme::S4);
    label(ui, primary_name, 14.5, theme::TEXT_PRIMARY, true);
    ui.add_space(theme::S2);
    label(
        ui,
        if gemini_first {
            "Auto language: Gemini first for mixed Indonesian/English"
        } else {
            "Your selected speech model"
        },
        11.5,
        theme::TEXT_SECONDARY,
        false,
    );

    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S12);

    // Vertical hardware fader: Input sensitivity (0..100%, 1% steps). All
    // metrics (length, track width, ticks, labels) come from the library's
    // FaderConfig, so the same component can be resized or re-scaled elsewhere.
    let mut sense_pct = (app.settings.audio.sensitivity.clamp(0.0, 1.0) * 100.0).round();
    let fader_cfg = fader::FaderConfig {
        height: 168.0,
        track_width: 34.0,
        thumb_height: 54.0,
        min: 0.0,
        max: 100.0,
        step: 1.0,
        major_ticks: 5,
        minor_per_major: 4,
        show_tick_labels: true,
        decimals: 0,
        label_suffix: "%".into(),
        accessible_label: "Input sensitivity".into(),
        ..fader::FaderConfig::default()
    };
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let resp = fader::vertical(ui, &mut sense_pct, &fader_cfg);
        if resp.changed() {
            app.settings.audio.sensitivity = (sense_pct / 100.0).clamp(0.0, 1.0);
            app.save_settings();
        }
        ui.add_space(theme::S8);
        let caption = "INPUT SENSITIVITY";
        let galley = typography::engraved_galley(ui.painter(), caption, 9.5, hw::LABEL_INK);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S6;
            let total = galley.size().x + theme::S12 + 40.0;
            ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
            let (grect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter()
                .galley(grect.min, galley.clone(), hw::LABEL_INK);
            let readout = format!("{:>3.0}%", sense_pct);
            mono_label(ui, readout, 12.5, theme::TEXT_PRIMARY);
        });
        ui.add_space(theme::S4);
        ui.scope(|ui| {
            ui.set_max_width(width.min(260.0));
            label(
                ui,
                "Drives the VU meter and waveform display.",
                11.0,
                theme::TEXT_SECONDARY,
                false,
            );
        });
    });

    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S12);

    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S12);

    micro(ui, "Fallback chain", theme::TEXT_SECONDARY);
    ui.add_space(theme::S6);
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
        label(
            ui,
            "None — single provider",
            11.5,
            theme::TEXT_SECONDARY,
            false,
        );
        ui.add_space(theme::S12);
        hairline(ui);
        ui.add_space(theme::S12);
    } else {
        let row_count = fallbacks.len();
        for (index, (provider, model)) in fallbacks.iter().enumerate() {
            let model_name = catalog_model(provider.clone(), model)
                .map(|m| m.name)
                .unwrap_or_else(|| model.clone());
            let index_text = format!("{:02}", index + 1);
            let index_w = mono_width(ui, &index_text, 10.5);
            let row_text = format!("{} / {}", provider.display_name(), model_name);
            let text_w = (width - index_w - theme::S8 - 4.0).max(40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                mono_label(ui, &index_text, 10.5, theme::TEXT_SECONDARY);
                ui.add_space(theme::S8);
                one_line(ui, &row_text, 12.5, theme::TEXT_PRIMARY, text_w);
            });
            ui.add_space(theme::S6);
            hairline(ui);
            ui.add_space(if index + 1 < row_count {
                theme::S6
            } else {
                theme::S12
            });
        }
    }

    field_label(ui, "Language");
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
    let combo_w = width.clamp(120.0, 320.0);
    if let Some(chosen) = route_combo(
        ui,
        "dictate-language",
        &selected_text,
        &options,
        &current,
        combo_w,
    ) {
        app.settings.general.language = chosen;
        app.save_settings();
    }

    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S12);

    let mut smart = policy.smart_code_switch;
    let toggled = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S12;
            let text_w = (width - 38.0 - theme::S12 - 4.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(text_w);
                    ui.set_max_width(text_w);
                    label(ui, "Smart code-switching", 13.0, theme::TEXT_PRIMARY, true);
                    ui.add_space(theme::S2);
                    label(
                        ui,
                        "Gemini first when the language is Auto.",
                        11.5,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::toggle_labeled(ui, &mut smart, "Gemini first when the language is Auto")
                    .changed()
            })
            .inner
        })
        .inner;
    if toggled {
        app.settings.routing.smart_code_switch = smart;
        app.save_settings();
    }

    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S8);

    if app.settings.output.vocabulary_boost != VocabularyBoost::Off {
        label(
            ui,
            format!(
                "Vocabulary: {} terms boost recognition",
                app.settings.vocabulary.len()
            ),
            11.5,
            theme::TEXT_SECONDARY,
            false,
        );
    } else {
        label(
            ui,
            "Vocabulary boost is off",
            11.5,
            theme::TEXT_SECONDARY,
            false,
        );
    }
}

// ---------------------------------------------------------------------------
// Stats strip (History stats labs)

fn stat_strip(ui: &mut Ui, stats: &berlivo_core::history::HistoryStats) {
    let items = [
        (stats.total_dictations.to_string(), "dictations"),
        (stats.total_words.to_string(), "words"),
        (format!("{:.0} min", stats.time_saved_minutes), "time saved"),
        (format!("{:.0} wpm", stats.speaking_wpm), "speaking"),
        (format!("{} d", stats.current_streak), "streak"),
        (format!("{:.1}", stats.avg_words), "avg words"),
    ];
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        let col_w = (w / items.len() as f32).max(60.0);
        let left = ui.cursor().left();
        let top = ui.cursor().top();
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, (value, label_text)) in items.iter().enumerate() {
                let pad_l = if index == 0 { 0.0 } else { theme::S12 };
                ui.add_space(pad_l);
                let col_inner = col_w - pad_l;
                let cw = (col_inner - 4.0).max(40.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(col_inner, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        // Full column width keeps the cursor aligned with the
                        // separators; text is fitted to `cw`.
                        ui.set_width(col_inner);
                        ui.set_max_width(col_inner);
                        mono_label(ui, value.clone(), 16.0, theme::TEXT_PRIMARY);
                        ui.add_space(theme::S2);
                        let fitted = ellipsize(ui, label_text, &theme::sans(11.0), cw);
                        label(ui, fitted, 11.0, theme::TEXT_SECONDARY, false);
                    },
                );
            }
        });
        let bottom = row.response.rect.bottom();
        for index in 1..items.len() {
            let x = (left + col_w * index as f32).round();
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(x, top + 2.0),
                    Pos2::new(x + theme::HAIRLINE, bottom - 2.0),
                ),
                CornerRadius::same(0),
                theme::BORDER_SUBTLE,
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Scratchpad

fn scratch_editor(ui: &mut Ui, value: &mut String, hint: &str, outer_w: f32) {
    let id = ui.make_persistent_id("dictate-scratchpad-editor");
    let focused = ui.memory(|m| m.has_focus(id));
    let inner_w = (outer_w - 24.0).max(40.0);
    let frame = Frame::new()
        .fill(theme::BG_WELL)
        .stroke(Stroke::new(
            theme::HAIRLINE,
            if focused {
                theme::SIGNAL_ORANGE
            } else {
                theme::BORDER_SUBTLE
            },
        ))
        .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(12, 12))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.add(
                egui::TextEdit::multiline(value)
                    .id(id)
                    .hint_text(
                        RichText::new(hint)
                            .font(theme::sans(13.5))
                            .color(theme::TEXT_SECONDARY),
                    )
                    .frame(false)
                    .margin(Margin::same(0))
                    .text_color(theme::TEXT_PRIMARY)
                    .desired_rows(3)
                    .desired_width(inner_w)
                    .font(theme::sans(13.5)),
            );
        });
    let rect = frame.response.rect;
    if !focused && frame.response.hovered() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS_CONTROL),
            Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG),
            egui::StrokeKind::Inside,
        );
    }
}

fn scratchpad_card(app: &mut BerlivoApp, ui: &mut Ui) {
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        let actions_w = 26.0 * 3.0 + theme::S4 * 2.0;
        let title_w = (w - actions_w - theme::S12 - 4.0).max(120.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(title_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(title_w);
                    ui.set_max_width(title_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S8;
                        ui.add(
                            egui::Label::new(
                                RichText::new("Scratchpad")
                                    .font(theme::sans(15.0))
                                    .color(theme::TEXT_PRIMARY)
                                    .strong(),
                            )
                            .selectable(false),
                        );
                        let words = app.ui.scratchpad.split_whitespace().count();
                        mono_label(ui, format!("{words} words"), 11.0, theme::TEXT_SECONDARY);
                    });
                    ui.add_space(theme::S4);
                    label(
                        ui,
                        "Dictate while Berlivo is focused and the text lands here.",
                        11.5,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                },
            );
            ui.add_space(theme::S12);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = theme::S4;
                if icon_button(ui, Icon::ArrowDown, "Paste last dictation here").clicked() {
                    if let Some(text) = app
                        .last_result
                        .as_ref()
                        .map(|r| r.final_text.clone())
                        .or_else(|| app.history.entries.first().map(|e| e.final_text.clone()))
                    {
                        if !app.ui.scratchpad.is_empty()
                            && !app.ui.scratchpad.ends_with([' ', '\n'])
                        {
                            app.ui.scratchpad.push(' ');
                        }
                        app.ui.scratchpad.push_str(&text);
                    }
                }
                if icon_button(ui, Icon::Trash, "Clear scratchpad").clicked() {
                    app.ui.scratchpad.clear();
                }
                if icon_button(ui, Icon::Copy, "Copy scratchpad").clicked() {
                    let _ = crate::platform::set_clipboard_text(&app.ui.scratchpad);
                    app.toast("Scratchpad copied.");
                }
            });
        });
        ui.add_space(theme::S12);
        field_label(ui, "Scratchpad text");
        scratch_editor(
            ui,
            &mut app.ui.scratchpad,
            "Your dictated text appears here when Berlivo has focus…",
            w,
        );
    });
}

// ---------------------------------------------------------------------------
// Recent dictations

fn recent_card(app: &mut BerlivoApp, ui: &mut Ui) {
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S8;
            ui.add(
                egui::Label::new(
                    RichText::new("Recent dictations")
                        .font(theme::sans(15.0))
                        .color(theme::TEXT_PRIMARY)
                        .strong(),
                )
                .selectable(false),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Open history").clicked() {
                    app.ui.pane = Pane::History;
                }
            });
        });
        ui.add_space(theme::S12);

        let entries: Vec<_> = app.history.entries.iter().take(5).cloned().collect();
        let row_count = entries.len();
        let mut clicked: Option<u64> = None;
        Frame::new()
            .fill(theme::BG_WELL)
            .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, entry) in entries.iter().enumerate() {
                    let row_w = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 48.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(theme::RADIUS_CONTROL),
                            theme::BG_SURFACE_HOVER,
                        );
                    }
                    let pad = theme::S8;
                    let preview_font = theme::sans(13.0);
                    let meta_font = theme::mono(11.0);
                    let provider_font = theme::mono(10.5);
                    let provider = entry.provider.clone().unwrap_or_default();
                    let provider_text = if provider.is_empty() {
                        String::new()
                    } else {
                        ellipsize(ui, &provider, &provider_font, 96.0)
                    };
                    let provider_w = if provider_text.is_empty() {
                        0.0
                    } else {
                        ui.painter()
                            .layout_no_wrap(
                                provider_text.clone(),
                                provider_font.clone(),
                                theme::TEXT_SECONDARY,
                            )
                            .size()
                            .x
                    };
                    let text_w = (row_w
                        - pad * 2.0
                        - if provider_w > 0.0 {
                            provider_w + theme::S12
                        } else {
                            0.0
                        })
                    .max(40.0);
                    let preview = ellipsize(
                        ui,
                        &entry.final_text.replace('\n', " "),
                        &preview_font,
                        text_w,
                    );
                    ui.painter().with_clip_rect(rect).text(
                        Pos2::new(rect.left() + pad, rect.center().y - 8.0),
                        Align2::LEFT_CENTER,
                        preview,
                        preview_font,
                        theme::TEXT_PRIMARY,
                    );
                    let meta_raw = format!(
                        "{} · {} · {} words",
                        entry.application,
                        format_local(entry.timestamp_ms),
                        entry.words()
                    );
                    let meta = ellipsize(ui, &meta_raw, &meta_font, text_w);
                    ui.painter().with_clip_rect(rect).text(
                        Pos2::new(rect.left() + pad, rect.center().y + 9.0),
                        Align2::LEFT_CENTER,
                        meta,
                        meta_font,
                        theme::TEXT_SECONDARY,
                    );
                    if !provider_text.is_empty() {
                        ui.painter().with_clip_rect(rect).text(
                            Pos2::new(rect.right() - pad, rect.center().y),
                            Align2::RIGHT_CENTER,
                            provider_text,
                            provider_font,
                            theme::TEXT_SECONDARY,
                        );
                    }
                    if index + 1 < row_count {
                        theme::hairline(
                            ui.painter(),
                            rect.left() + pad,
                            rect.right() - pad,
                            rect.bottom(),
                        );
                    }
                    if resp.clicked() {
                        clicked = Some(entry.id);
                    }
                }
            });
        if let Some(id) = clicked {
            app.ui.selected_history = Some(id);
            app.ui.pane = Pane::History;
        }
    });
}

// ---------------------------------------------------------------------------
// Last transcript

fn result_meta_dot(ui: &mut Ui) {
    mono_label(ui, "·", 11.0, theme::TEXT_SECONDARY);
}

fn result_card(app: &mut BerlivoApp, ui: &mut Ui, result: &LastResult) {
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        // "Copy" leads the card's action pair (filled secondary). It is kept
        // non-orange so the hero transport CTA stays the view's one solid
        // orange element.
        let copy_w = btn_width(ui, "Copy", false);
        let paste_w = btn_width(ui, "Paste again", false);
        let actions_w = copy_w + paste_w + theme::S8;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left_w = (w - actions_w - theme::S16 - 4.0).max(160.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(left_w);
                    ui.set_max_width(left_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S8;
                        ui.add(
                            egui::Label::new(
                                RichText::new("Last transcript")
                                    .font(theme::sans(15.0))
                                    .color(theme::TEXT_PRIMARY)
                                    .strong(),
                            )
                            .selectable(false),
                        );
                        if result.rewrite_used {
                            mono_label(ui, "AI rewrite", 9.5, theme::TEXT_SECONDARY);
                        } else if result.cleanup_used {
                            mono_label(ui, "Cloud cleanup", 9.5, theme::TEXT_SECONDARY);
                        }
                    });
                    ui.add_space(theme::S4);
                    let route_text = format!("{} / {}", result.provider, result.model);
                    let fitted = ellipsize(ui, &route_text, &theme::mono(11.0), left_w);
                    mono_label(ui, fitted, 11.0, theme::TEXT_SECONDARY);
                },
            );
            ui.add_space(theme::S16);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = theme::S8;
                if secondary_button(ui, "Paste again").clicked() {
                    let _ = app.paste_last();
                }
                if secondary_button(ui, "Copy").clicked() {
                    let _ = crate::platform::set_clipboard_text(if app.ui.last_show_raw {
                        &result.raw_text
                    } else {
                        &result.final_text
                    });
                    app.toast("Copied transcript.");
                }
            });
        });

        if !result.raw_text.is_empty() && result.raw_text != result.final_text {
            ui.add_space(theme::S12);
            let seg_w = 168.0;
            let view_w = 40.0;
            ui.allocate_ui_with_layout(
                Vec2::new(view_w + theme::S8 + seg_w + 2.0, 26.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    micro(ui, "View", theme::TEXT_SECONDARY);
                    ui.add_space(theme::S8);
                    let seg = theme::segmented(
                        ui,
                        seg_w,
                        &["Final", "Raw"],
                        if app.ui.last_show_raw { 1 } else { 0 },
                    );
                    if let Some(index) = seg.clicked {
                        app.ui.last_show_raw = index == 1;
                    }
                },
            );
        }

        ui.add_space(theme::S12);
        let text = if app.ui.last_show_raw {
            &result.raw_text
        } else {
            &result.final_text
        };
        let well_w = TRANSCRIPT_MEASURE.min(ui.available_width());
        ui.allocate_ui_with_layout(
            Vec2::new(well_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(well_w);
                ui.set_max_width(well_w);
                Frame::new()
                    .fill(theme::BG_WELL)
                    .stroke(Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(text)
                                    .font(theme::sans(13.5))
                                    .line_height(Some(21.0))
                                    .color(theme::TEXT_PRIMARY),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                    });
            },
        );

        ui.add_space(theme::S12);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S8;
            ui.spacing_mut().item_spacing.y = theme::S4;
            mono_label(
                ui,
                format!("{} chars", result.final_text.chars().count()),
                11.0,
                theme::TEXT_SECONDARY,
            );
            result_meta_dot(ui);
            mono_label(
                ui,
                format!("{} words", result.final_text.split_whitespace().count()),
                11.0,
                theme::TEXT_SECONDARY,
            );
            result_meta_dot(ui);
            mono_label(
                ui,
                format!("{} ms cloud latency", result.latency_ms),
                11.0,
                theme::TEXT_SECONDARY,
            );
            result_meta_dot(ui);
            let mode = ellipsize(ui, &result.mode, &theme::mono(11.0), 140.0);
            mono_label(ui, format!("mode: {mode}"), 11.0, theme::TEXT_SECONDARY);
            if !result.application.is_empty() {
                result_meta_dot(ui);
                let application = ellipsize(ui, &result.application, &theme::mono(11.0), 220.0);
                mono_label(
                    ui,
                    format!("from {application}"),
                    11.0,
                    theme::TEXT_SECONDARY,
                );
            }
            if !result.pasted {
                result_meta_dot(ui);
                mono_label(ui, "not inserted (copy only)", 11.0, theme::STATUS_WARN);
            }
        });

        if let Some(error) = &result.ai_error {
            ui.add_space(theme::S8);
            ui.scope(|ui| {
                ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
                label(
                    ui,
                    format!("AI step: {error}"),
                    11.5,
                    theme::STATUS_WARN,
                    false,
                );
            });
        }

        ui.add_space(theme::S12);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S8;
            ui.spacing_mut().item_spacing.y = theme::S4;
            if ghost_button(ui, "Open in History").clicked() {
                app.ui.selected_history = Some(result.history_id);
                app.ui.pane = Pane::History;
            }
            if ghost_button(ui, "Save a missing word to Vocabulary").clicked() {
                app.ui.pane = Pane::Vocabulary;
            }
        });
    });
}
