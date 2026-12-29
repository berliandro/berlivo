//! Settings view: Signal Studio single-column instrument panel.
//!
//! One bounded column (max 820 px) of flat matte cards. Every row is split by
//! a 1 px hairline and ends at a fixed control rail so switches, combos,
//! sliders and shortcut keys line up across the whole page.
use std::ops::RangeInclusive;

use berlivo_core::autostart;
use berlivo_core::history::load_pruned;
use berlivo_core::settings::{IndicatorPosition, ShortcutMode, ThemeChoice, UpdateChannel};
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, Layout, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};

use super::super::icons::{self, Icon};
use super::super::theme;
use super::super::{BerlivoApp, CaptureTarget, EngineState};
use super::common::*;

pub(super) fn pane_settings(app: &mut BerlivoApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .id_salt("settings-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // One bounded column: rows never stretch across the whole window.
            clamp_width(ui, ROW_MAX_W);

            // -----------------------------------------------------------------
            // Dictation shortcuts
            // -----------------------------------------------------------------
            settings_card(ui, "Dictation shortcuts", |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
                    label(
                        ui,
                        "Click Change and press the new key combination — Esc cancels. To require one physical modifier, press and release it alone: right Alt records `right-alt`, left Alt `left-alt`. Combinations such as Ctrl+Shift use the generic modifier names. Optional shortcuts can be cleared.",
                        12.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                });
                let current = app.settings.general.dictation_hotkey.clone();
                shortcut_row(app, ui, "Dictation shortcut", &current, CaptureTarget::Dictation, false);
                let current = app.settings.general.paste_last_hotkey.clone().unwrap_or_else(|| "Not set".into());
                shortcut_row(app, ui, "Paste last dictation", &current, CaptureTarget::PasteLast, true);
                let current = app.settings.general.cancel_hotkey.clone();
                shortcut_row(app, ui, "Cancel recording", &current, CaptureTarget::Cancel, false);
                let current = app.settings.general.raw_dictation_hotkey.clone().unwrap_or_else(|| "Not set".into());
                shortcut_row(app, ui, "Raw dictation (skip Output)", &current, CaptureTarget::Raw, true);
                if app.settings.labs.second_dictation_shortcut {
                    let current = app.settings.general.second_dictation_hotkey.clone().unwrap_or_else(|| "Not set".into());
                    shortcut_row(app, ui, "Second dictation shortcut", &current, CaptureTarget::Second, true);
                }
                if app.settings.labs.terminal_paste_shortcut {
                    let current = app.settings.general.terminal_paste_hotkey.clone().unwrap_or_else(|| "Not set".into());
                    shortcut_row(app, ui, "Terminal paste shortcut", &current, CaptureTarget::Terminal, true);
                }
                if app.settings.labs.model_switch_shortcut {
                    let current = app.settings.general.model_switch_hotkey.clone().unwrap_or_else(|| "Not set".into());
                    shortcut_row(app, ui, "Model switch shortcut", &current, CaptureTarget::ModelSwitch, true);
                }
                if app.settings.labs.meeting_shortcut {
                    let current = app.settings.meetings.hotkey.clone().unwrap_or_else(|| "Not set".into());
                    shortcut_row(app, ui, "Meeting shortcut", &current, CaptureTarget::Meeting, true);
                }

                let mut mode = app.settings.general.shortcut_mode;
                row(
                    ui,
                    "Shortcut mode",
                    "Hold while speaking, or press once to start and again to finish.",
                    180.0,
                    |ui| {
                        let selected = if mode == ShortcutMode::Hold { 0 } else { 1 };
                        let tabs = segmented(ui, 180.0, &["Hold", "Toggle"], selected);
                        tabs.response.on_hover_text(
                            "Hold: speak while holding the key. Toggle: press once to start, again to stop.",
                        );
                        if let Some(index) = tabs.clicked {
                            let next = if index == 0 { ShortcutMode::Hold } else { ShortcutMode::Toggle };
                            if mode != next {
                                mode = next;
                            }
                        }
                    },
                );
                if mode != app.settings.general.shortcut_mode {
                    app.settings.general.shortcut_mode = mode;
                    app.save_settings();
                }

                let mut change = false;
                let mut dt = app.settings.general.double_tap_lock;
                if toggle_row(
                    ui,
                    "Double-tap for hands-free",
                    "Quickly press the dictation shortcut twice to keep recording until you press it again (or click Stop).",
                    &mut dt,
                ) {
                    app.settings.general.double_tap_lock = dt;
                    change = true;
                }
                let mut dt_only = app.settings.general.double_tap_only;
                if toggle_row(
                    ui,
                    "Double-tap only",
                    "Only a double tap starts dictation (needs Double-tap for hands-free and a key chord).",
                    &mut dt_only,
                ) {
                    app.settings.general.double_tap_only = dt_only;
                    change = true;
                }
                let mut hold_keys = app.settings.labs.hold_through_keys;
                if toggle_row(
                    ui,
                    "Hold through keys",
                    "Modifier-only shortcut: pressing another key after the first second no longer ends dictation.",
                    &mut hold_keys,
                ) {
                    app.settings.labs.hold_through_keys = hold_keys;
                    change = true;
                }
                if change {
                    app.save_settings();
                }
            });
            ui.add_space(theme::S24);

            // -----------------------------------------------------------------
            // Audio & microphone
            // -----------------------------------------------------------------
            settings_card(ui, "Audio & microphone", |ui| {
                let mut mic_choice: Option<String> = app.settings.audio.microphone.clone();
                let mic_default = app
                    .ui
                    .settings_mic_default
                    .clone()
                    .unwrap_or_else(|| "none found".into());
                row(
                    ui,
                    "Microphone",
                    &format!("System default: {mic_default}"),
                    COMBO_MIC_RAIL_W,
                    |ui| {
                        if ghost_button(ui, "Refresh").clicked() {
                            app.sync_mics();
                        }
                        let mut options: Vec<(Option<String>, String)> = vec![(None, "System default".into())];
                        for name in &app.ui.settings_mic_list {
                            options.push((Some(name.clone()), name.clone()));
                        }
                        let current_key = app.settings.audio.microphone.clone();
                        let text = mic_choice.clone().unwrap_or_else(|| "System default".into());
                        if let Some(v) = combo_field(ui, "Input", "settings-mic", &text, &options, &current_key, 230.0) {
                            mic_choice = v;
                        }
                    },
                );
                if mic_choice != app.settings.audio.microphone {
                    app.settings.audio.microphone = mic_choice;
                    app.save_settings();
                }

                let mut change = false;
                let mut avoid_bt = app.settings.audio.avoid_bluetooth_microphone;
                if toggle_row(
                    ui,
                    "Prefer wired / built-in microphone",
                    "Avoid Bluetooth headsets for capture when another input exists (better quality, faster start).",
                    &mut avoid_bt,
                ) {
                    app.settings.audio.avoid_bluetooth_microphone = avoid_bt;
                    change = true;
                }
                let mut release = app.settings.audio.release_microphone_while_idle;
                if toggle_row(
                    ui,
                    "Release microphone between dictations",
                    "Close the input stream when idle and reopen it when a shortcut is pressed.",
                    &mut release,
                ) {
                    app.settings.audio.release_microphone_while_idle = release;
                    change = true;
                }
                let mut keep_open = app.settings.labs.keep_microphone_open;
                if toggle_row(
                    ui,
                    "Keep microphone open after dictating (Labs)",
                    "With Release microphone between dictations on, keep the stream warm for the configured number of seconds.",
                    &mut keep_open,
                ) {
                    app.settings.labs.keep_microphone_open = keep_open;
                    change = true;
                }
                if change {
                    app.save_settings();
                }

                let mut change = false;
                let mut sfx = app.settings.audio.sound_effects;
                if toggle_row(
                    ui,
                    "Sound effects",
                    "Play short tones when recording starts and stops and on errors.",
                    &mut sfx,
                ) {
                    app.settings.audio.sound_effects = sfx;
                    change = true;
                }

                let mut volume = app.settings.audio.sound_effect_volume;
                row(ui, "Tone volume", "0 turns tones off; 1 is full volume.", SLIDER_RAIL_W, |ui| {
                    if slider_field(ui, &mut volume) {
                        app.settings.audio.sound_effect_volume = volume;
                        change = true;
                    }
                });

                let mut sensitivity = app.settings.audio.sensitivity.clamp(0.0, 1.0);
                row(
                    ui,
                    "Input sensitivity",
                    "Drives the VU meter and waveform display.",
                    SLIDER_RAIL_W,
                    |ui| {
                        if slider_field(ui, &mut sensitivity) {
                            app.settings.audio.sensitivity = sensitivity;
                            change = true;
                        }
                    },
                );

                let mut tail_ms = app.settings.audio.release_tail_ms as i64;
                row(
                    ui,
                    "Release tail",
                    "Extra audio kept after releasing the shortcut (pre-roll of 320 ms is always captured).",
                    NUMBER_RAIL_W,
                    |ui| {
                        if number_field(ui, &mut tail_ms, 0..=1500, " ms", NUMBER_RAIL_W) {
                            app.settings.audio.release_tail_ms = tail_ms.max(0) as u64;
                            change = true;
                        }
                    },
                );

                let themes = ["classic", "soft", "rise_and_fall", "wood", "analog", "thock", "click", "signature"];
                let current_theme = app.settings.audio.sound_theme.clone();
                let mut chosen_theme: Option<String> = None;
                row(
                    ui,
                    "Sound set",
                    "Rise and fall needs Labs › Rise and fall sounds on; otherwise it falls back to Classic.",
                    140.0,
                    |ui| {
                        let options: Vec<(String, String)> =
                            themes.iter().map(|t| (t.to_string(), t.replace('_', " "))).collect();
                        let label_text = current_theme.replace('_', " ");
                        chosen_theme = combo_field(ui, "Sound set", "sound-theme", &label_text, &options, &current_theme, 140.0);
                    },
                );
                if let Some(v) = chosen_theme {
                    app.settings.audio.sound_theme = v;
                    change = true;
                }

                let current_behavior = app.settings.audio.recording_audio_behavior;
                let behaviors = [
                    (berlivo_core::settings::AudioBehavior::Duck, "Lower other audio"),
                    (berlivo_core::settings::AudioBehavior::Mute, "Mute other audio"),
                    (berlivo_core::settings::AudioBehavior::PauseMedia, "Pause media"),
                    (berlivo_core::settings::AudioBehavior::DoNothing, "Do nothing"),
                ];
                let behavior_label = behaviors
                    .iter()
                    .find(|(b, _)| *b == current_behavior)
                    .map(|(_, l)| *l)
                    .unwrap_or("Lower other audio");
                let mut chosen_behavior = None;
                row(
                    ui,
                    "While dictating",
                    "Uses WASAPI endpoint volume (duck/mute) or the media Play/Pause key; restored when dictation ends.",
                    190.0,
                    |ui| {
                        let options: Vec<_> = behaviors
                            .iter()
                            .map(|(b, l)| (*b, (*l).to_owned()))
                            .collect();
                        chosen_behavior = combo_field(
                            ui,
                            "Other audio",
                            "audio-behavior",
                            behavior_label,
                            &options,
                            &current_behavior,
                            190.0,
                        );
                    },
                );
                if let Some(v) = chosen_behavior {
                    app.settings.audio.recording_audio_behavior = v;
                    change = true;
                }

                // Microphone level meter test: a quiet inline meter under the rows.
                ui.add_space(theme::S12);
                field_label(ui, "Microphone level meter test");
                let recording = app.state == EngineState::Recording;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S12;
                    let floor = if app.settings.audio.sound_effects { 0.08 } else { 0.04 };
                    let wave_state = if recording {
                        theme::WaveState::Recording
                    } else {
                        theme::WaveState::Idle
                    };
                    mini_waveform_oled(ui, 260.0, 40.0, wave_state, app.level.max(floor));
                    label(
                        ui,
                        if recording { "live" } else { "idle — record to see live level" },
                        11.5,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                });
                ui.add_space(theme::S12);
                if change {
                    app.save_settings();
                }
            });
            ui.add_space(theme::S24);

            // -----------------------------------------------------------------
            // Output & cleanup
            // -----------------------------------------------------------------
            settings_card(ui, "Output & cleanup", |ui| {
                let mut change = false;
                let mut clean = app.settings.output.clean_up_what_i_say;
                if toggle_row(
                    ui,
                    "Clean up what I say",
                    "Fix spacing/punctuation, spoken emails and links, duplicate words and English casing locally. English dictations strip fillers; Auto leaves other languages alone.",
                    &mut clean,
                ) {
                    app.settings.output.clean_up_what_i_say = clean;
                    change = true;
                }
                let mut cloud = app.settings.output.cloud_cleanup;
                if toggle_row(
                    ui,
                    "Also clean up with a cloud model",
                    "Sends the transcript to the cleanup text model (default Gemini 3.5 Flash-Lite) for disfluency and self-correction cleanup.",
                    &mut cloud,
                ) {
                    app.settings.output.cloud_cleanup = cloud;
                    change = true;
                }
                let mut shift = app.settings.general.paste_with_shift;
                if toggle_row(
                    ui,
                    "Paste with Ctrl+Shift+V",
                    "For terminals and apps that ignore Ctrl+V (same as Labs › Paste in terminals).",
                    &mut shift,
                ) {
                    app.settings.general.paste_with_shift = shift;
                    change = true;
                }
                let mut restore = app.settings.output.restore_clipboard;
                if toggle_row(
                    ui,
                    "Restore clipboard after pasting",
                    "Puts back your previous clipboard text a moment after the paste.",
                    &mut restore,
                ) {
                    app.settings.output.restore_clipboard = restore;
                    change = true;
                }
                let mut delay = app.settings.output.paste_delay_ms as i64;
                row(
                    ui,
                    "Paste delay",
                    "Wait after setting the clipboard before simulating Ctrl+V.",
                    NUMBER_RAIL_W,
                    |ui| {
                        if number_field(ui, &mut delay, 20..=600, " ms", NUMBER_RAIL_W) {
                            app.settings.output.paste_delay_ms = delay.max(20) as u64;
                            change = true;
                        }
                    },
                );

                let mut script = app.settings.output.chinese_script.clone();
                let mut chosen_script: Option<String> = None;
                row(
                    ui,
                    "Chinese script",
                    "Convert Chinese transcripts to Simplified, Traditional (Taiwan) or Traditional (Hong Kong).",
                    190.0,
                    |ui| {
                        let options = vec![
                            ("none".to_owned(), "Leave as spoken".to_owned()),
                            ("simplified".to_owned(), "Simplified".to_owned()),
                            ("traditional_tw".to_owned(), "Traditional (Taiwan)".to_owned()),
                            ("traditional_hk".to_owned(), "Traditional (Hong Kong)".to_owned()),
                        ];
                        let text = options
                            .iter()
                            .find(|(v, _)| v == &script)
                            .map(|(_, l)| l.clone())
                            .unwrap_or_else(|| "Leave as spoken".into());
                        chosen_script = combo_field(ui, "Script", "chinese-script", &text, &options, &script, 190.0);
                    },
                );
                if let Some(v) = chosen_script {
                    script = v;
                }
                if script != app.settings.output.chinese_script {
                    app.settings.output.chinese_script = script;
                    change = true;
                }

                let mut smart_spacing = app.settings.output.smart_spacing;
                if toggle_row(
                    ui,
                    "Smart spacing",
                    "Scratchpad inserts get a leading space after an existing word. External apps rely on their own caret context.",
                    &mut smart_spacing,
                ) {
                    app.settings.output.smart_spacing = smart_spacing;
                    change = true;
                }
                if change {
                    app.save_settings();
                }
            });
            ui.add_space(theme::S24);

            // -----------------------------------------------------------------
            // History
            // -----------------------------------------------------------------
            settings_card(ui, "History", |ui| {
                let mut retention = app.settings.history.retention;
                let mut chosen_retention = None;
                row(
                    ui,
                    "Keep dictation history",
                    "Off stores nothing. Older entries and their kept recordings are removed after this period.",
                    140.0,
                    |ui| {
                        let options = retention_options(true);
                        let text = retention_text(retention);
                        chosen_retention = combo_field(
                            ui,
                            "Retention",
                            "settings-history-retention",
                            text,
                            &options,
                            &retention,
                            140.0,
                        );
                    },
                );
                if let Some(v) = chosen_retention {
                    retention = v;
                }
                if retention != app.settings.history.retention {
                    app.settings.history.retention = retention;
                    app.save_settings();
                    app.history = load_pruned(
                        &app.paths,
                        retention,
                        app.settings.history.max_entries,
                        app.settings.history.max_bytes,
                    );
                }
                let mut wpm = app.settings.general.typing_wpm as i64;
                row(
                    ui,
                    "Typing speed",
                    "Words per minute you type, used to estimate time saved in stats.",
                    NUMBER_RAIL_W,
                    |ui| {
                        if number_field(ui, &mut wpm, 10..=200, " wpm", NUMBER_RAIL_W) {
                            app.settings.general.typing_wpm = wpm as u32;
                            app.save_settings();
                        }
                    },
                );
                ui.add_space(theme::S12);
                label(
                    ui,
                    "History is capped at 10,000 entries and 16 MiB. Keep recordings and History stats are Labs toggles.",
                    11.5,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
            ui.add_space(theme::S24);

            // -----------------------------------------------------------------
            // Startup & appearance
            // -----------------------------------------------------------------
            settings_card(ui, "Startup & appearance", |ui| {
                let mut launch = app.ui.launch_at_login;
                let mut launch_changed = false;
                row(
                    ui,
                    "Launch at login",
                    "Starts Berlivo when you sign in to Windows (current-user Run key, no admin rights).",
                    TOGGLE_RAIL_W,
                    |ui| {
                        if theme::toggle_labeled(ui, &mut launch, "Launch at login").changed() {
                            launch_changed = true;
                        }
                    },
                );
                if launch_changed {
                    let exe = std::env::current_exe()
                        .unwrap_or_else(|_| std::path::PathBuf::from("berlivo-app.exe"));
                    match autostart::set_enabled(launch, &exe) {
                        Ok(()) => {
                            app.ui.launch_at_login = launch;
                            app.settings.general.enable_on_launch = launch;
                            app.save_settings();
                            app.toast(if launch {
                                "Launch at login enabled."
                            } else {
                                "Launch at login disabled."
                            });
                        }
                        Err(error) => app.toast(format!("Could not update launch at login: {error}")),
                    }
                }

                let mut enable_listen = app.settings.general.enable_on_launch;
                if toggle_row(
                    ui,
                    "Listen when Berlivo opens",
                    "Keeps the global shortcut listener active from launch (Berlivo always listens while running).",
                    &mut enable_listen,
                ) {
                    app.settings.general.enable_on_launch = enable_listen;
                    app.save_settings();
                }

                let mut indicator = app.settings.general.indicator_position;
                let mut chosen_indicator = None;
                row(
                    ui,
                    "Dictation HUD position",
                    "Where the floating recording HUD appears on screen. Click its stop/cancel keys freely; focus returns before paste.",
                    120.0,
                    |ui| {
                        let options = vec![
                            (IndicatorPosition::Top, "Top".to_owned()),
                            (IndicatorPosition::Bottom, "Bottom".to_owned()),
                            (IndicatorPosition::Hidden, "Hidden".to_owned()),
                        ];
                        let text = match indicator {
                            IndicatorPosition::Top => "Top",
                            IndicatorPosition::Bottom => "Bottom",
                            IndicatorPosition::Hidden => "Hidden",
                        };
                        chosen_indicator = combo_field(
                            ui,
                            "Position",
                            "indicator-position",
                            text,
                            &options,
                            &indicator,
                            120.0,
                        );
                    },
                );
                if let Some(v) = chosen_indicator {
                    indicator = v;
                }
                if indicator != app.settings.general.indicator_position {
                    app.settings.general.indicator_position = indicator;
                    app.save_settings();
                }

                let mut theme_choice = app.settings.general.theme;
                let mut chosen_theme = None;
                row(
                    ui,
                    "Appearance",
                    "Signal Studio currently always uses the dark interface; this preference is saved for a future light theme.",
                    140.0,
                    |ui| {
                        let options = vec![
                            (ThemeChoice::System, "Follow system".to_owned()),
                            (ThemeChoice::Dark, "Dark".to_owned()),
                            (ThemeChoice::Light, "Light".to_owned()),
                        ];
                        let text = match theme_choice {
                            ThemeChoice::System => "Follow system",
                            ThemeChoice::Dark => "Dark",
                            ThemeChoice::Light => "Light",
                        };
                        chosen_theme = combo_field(
                            ui,
                            "Theme",
                            "theme-choice",
                            text,
                            &options,
                            &theme_choice,
                            140.0,
                        );
                    },
                );
                if let Some(v) = chosen_theme {
                    theme_choice = v;
                }
                if theme_choice != app.settings.general.theme {
                    app.settings.general.theme = theme_choice;
                    app.settings.labs.appearance = false;
                    app.save_settings();
                }

                let mut language_hint = app.settings.general.language.clone();
                let mut chosen_language = None;
                row(
                    ui,
                    "Default dictation language",
                    "Auto handles mixed Indonesian/English with Gemini first. Explicit languages go to your selected model first.",
                    180.0,
                    |ui| {
                        let options = language_options();
                        let text = options
                            .iter()
                            .find(|(v, _)| v == &language_hint)
                            .map(|(_, l)| l.clone())
                            .unwrap_or_else(|| language_hint.clone());
                        chosen_language = combo_field(
                            ui,
                            "Language",
                            "settings-language",
                            &text,
                            &options,
                            &language_hint,
                            180.0,
                        );
                    },
                );
                if let Some(v) = chosen_language {
                    language_hint = v;
                }
                if language_hint != app.settings.general.language {
                    app.settings.general.language = language_hint;
                    app.save_settings();
                }
            });
            ui.add_space(theme::S24);

            // -----------------------------------------------------------------
            // Updates & Local API
            // -----------------------------------------------------------------
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                label(ui, "Updates", 15.0, theme::TEXT_PRIMARY, true);

                let mut channel = app.settings.updates.channel;
                let mut chosen_channel = None;
                row(
                    ui,
                    "Update channel",
                    "Stable uses the latest GitHub Release; Dev also considers prereleases.",
                    110.0,
                    |ui| {
                        let options = vec![
                            (UpdateChannel::Stable, "Stable".to_owned()),
                            (UpdateChannel::Dev, "Dev".to_owned()),
                        ];
                        let text = match channel {
                            UpdateChannel::Stable => "Stable",
                            UpdateChannel::Dev => "Dev",
                        };
                        chosen_channel = combo_field(
                            ui,
                            "Channel",
                            "update-channel",
                            text,
                            &options,
                            &channel,
                            110.0,
                        );
                    },
                );
                if let Some(v) = chosen_channel {
                    channel = v;
                }
                if channel != app.settings.updates.channel {
                    app.settings.updates.channel = channel;
                    app.save_settings();
                }

                ui.add_space(theme::S12);
                let mut repo = app.settings.updates.repo.clone();
                if labeled_text(ui, "GitHub repository", &mut repo, "owner/name", 360.0).changed() {
                    app.settings.updates.repo = repo;
                    app.save_settings();
                }
                ui.add_space(theme::S12);
                hairline(ui);

                let mut check = app.settings.updates.check_on_start;
                if toggle_row(
                    ui,
                    "Check for updates on launch",
                    "Reads the latest GitHub Release quietly in the background.",
                    &mut check,
                ) {
                    app.settings.updates.check_on_start = check;
                    app.save_settings();
                }

                // Local API has its own heading below the Updates rows.
                ui.add_space(theme::S16);
                label(ui, "Local API", 14.5, theme::TEXT_PRIMARY, true);
                ui.add_space(theme::S6);
                ui.scope(|ui| {
                    ui.set_max_width(PROSE_MEASURE.min(ui.available_width()));
                    label(
                        ui,
                        "Berlivo serves the CLI on 127.0.0.1 with an owner-only bearer token.",
                        12.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                });
                ui.add_space(theme::S8);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S8;
                    match &app.api_info {
                        Some(info) => {
                            status_dot(ui, theme::STATUS_READY);
                            label(ui, "Listening on", 12.5, theme::TEXT_SECONDARY, false);
                            mono_text(ui, &format!("127.0.0.1:{}", info.port), 12.5, theme::TEXT_PRIMARY);
                        }
                        None => {
                            status_dot(ui, theme::STATUS_WARN);
                            label(ui, "Disabled or unavailable.", 12.5, theme::TEXT_SECONDARY, false);
                        }
                    }
                });

                let mut api_enabled = app.settings.local_api.enabled;
                if toggle_row(
                    ui,
                    "Enable local API",
                    "Changing this takes effect the next time Berlivo starts.",
                    &mut api_enabled,
                ) {
                    app.settings.local_api.enabled = api_enabled;
                    app.save_settings();
                }
            });
            // Bottom padding: the scroll area always ends with 24 px.
            ui.add_space(theme::S24);
        });
}

// ---------------------------------------------------------------------------
// Layout constants

const TOGGLE_RAIL_W: f32 = 34.0;
const NUMBER_RAIL_W: f32 = 104.0;
/// 240 px slider + 8 px gap + fixed 56 px mono readout column.
const SLIDER_RAIL_W: f32 = 240.0 + 8.0 + 56.0;
const COMBO_MIC_RAIL_W: f32 = 320.0;

// Fixed rails keep every shortcut row on the same columns:
// Label | Clear 68 | Change 78 | Keycap 156.
const SHORTCUT_KEYCAP_W: f32 = 156.0;
const SHORTCUT_CHANGE_W: f32 = 78.0;
const SHORTCUT_CLEAR_W: f32 = 68.0;
const SHORTCUT_ROW_H: f32 = 26.0;

// ---------------------------------------------------------------------------
// Card + row primitives

fn settings_card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        label(ui, title, 15.0, theme::TEXT_PRIMARY, true);
        add(ui);
    });
}

/// Settings row: title + description in the flexible left column, a
/// right-aligned control rail of exactly `rail_w` px, 12 px vertical padding
/// and a 1 px hairline underneath. The rail width reserves the control's
/// space so a wide control can never run into the label column.
fn row(ui: &mut Ui, title: &str, desc: &str, rail_w: f32, control: impl FnOnce(&mut Ui)) {
    let width = ui.available_width().min(ROW_MAX_W);
    ui.scope(|ui| {
        ui.set_width(width);
        ui.set_max_width(width);
        ui.add_space(theme::S12);
        ui.horizontal(|ui| {
            let gap = theme::S12;
            ui.spacing_mut().item_spacing.x = gap;
            ui.set_min_height(30.0);
            let text_w = (width - rail_w - gap).max(140.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 30.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(text_w);
                    ui.set_max_width(text_w);
                    ui.spacing_mut().item_spacing.y = theme::S4;
                    label(ui, title, 13.0, theme::TEXT_PRIMARY, true);
                    if !desc.is_empty() {
                        label(ui, desc, 11.5, theme::TEXT_SECONDARY, false);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(rail_w, 30.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(rail_w);
                    ui.set_max_width(rail_w);
                    ui.spacing_mut().item_spacing.x = theme::S8;
                    control(ui);
                },
            );
        });
        ui.add_space(theme::S12);
        hairline(ui);
    });
}

/// Settings row with a toggle. Returns true when the value changed.
fn toggle_row(ui: &mut Ui, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    row(ui, title, desc, TOGGLE_RAIL_W, |ui| {
        if theme::toggle_labeled(ui, value, title).changed() {
            changed = true;
        }
    });
    changed
}

fn mono_text(ui: &mut Ui, text: &str, size: f32, color: eframe::egui::Color32) {
    ui.add(
        egui::Label::new(RichText::new(text).font(theme::mono(size)).color(color))
            .selectable(false)
            .wrap(),
    );
}

// ---------------------------------------------------------------------------
// Fixed-rail shortcut rows

fn shortcut_row(
    app: &mut BerlivoApp,
    ui: &mut Ui,
    title: &str,
    current: &str,
    target: CaptureTarget,
    optional: bool,
) {
    let width = ui.available_width().min(ROW_MAX_W);
    let displayed = crate::hotkeys::display_binding(current);
    ui.scope(|ui| {
        ui.set_width(width);
        ui.set_max_width(width);
        ui.add_space(theme::S12);
        let (row_rect, _) =
            ui.allocate_exact_size(Vec2::new(width, SHORTCUT_ROW_H), Sense::hover());
        let gap = theme::S8;
        let keycap_rect = Rect::from_min_size(
            Pos2::new(row_rect.right() - SHORTCUT_KEYCAP_W, row_rect.top()),
            Vec2::new(SHORTCUT_KEYCAP_W, SHORTCUT_ROW_H),
        );
        let change_rect = Rect::from_min_size(
            Pos2::new(keycap_rect.left() - gap - SHORTCUT_CHANGE_W, row_rect.top()),
            Vec2::new(SHORTCUT_CHANGE_W, SHORTCUT_ROW_H),
        );
        let clear_rect = Rect::from_min_size(
            Pos2::new(change_rect.left() - gap - SHORTCUT_CLEAR_W, row_rect.top()),
            Vec2::new(SHORTCUT_CLEAR_W, SHORTCUT_ROW_H),
        );
        let label_w = (clear_rect.left() - gap - row_rect.left()).max(40.0);

        // Label column (flexible).
        {
            let mut label_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        row_rect.min,
                        Vec2::new(label_w, SHORTCUT_ROW_H),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            let font = theme::sans(13.0);
            let shown = ellipsize(&label_ui, title, &font, label_w);
            label(&mut label_ui, shown, 13.0, theme::TEXT_PRIMARY, true).on_hover_text(title);
        }

        // Clear rail (68 px): only optional shortcuts can be cleared, the rail
        // stays reserved on every row so Change and the keycap never shift.
        if optional {
            let clear_id = ui.make_persistent_id(("shortcut-clear", title));
            if rail_button(ui, clear_rect, clear_id, "Clear").clicked() {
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
        }

        // Change rail (78 px).
        let change_id = ui.make_persistent_id(("shortcut-change", title));
        if rail_button(ui, change_rect, change_id, "Change").clicked() {
            app.ui.capture_target = Some(target.clone());
            app.begin_shortcut_capture(ui.ctx());
        }

        // Keycap rail (156 px): capturing replaces the keycap with the prompt.
        let capturing = app.ui.capture_target == Some(target.clone());
        let keycap_id = ui.make_persistent_id(("shortcut-key", title));
        let key_resp = ui.interact(keycap_rect, keycap_id, Sense::hover());
        if capturing {
            if ui.is_rect_visible(keycap_rect) {
                theme::focus_ring(ui.painter(), keycap_rect, theme::RADIUS_CONTROL);
                ui.painter()
                    .with_clip_rect(keycap_rect.shrink2(Vec2::new(3.0, 0.0)))
                    .text(
                        keycap_rect.center(),
                        Align2::CENTER_CENTER,
                        "Press keys or modifier… (Esc cancels)",
                        theme::sans(10.5),
                        theme::TEXT_PRIMARY,
                    );
            }
        } else {
            let font = theme::mono(10.5);
            let shown = ellipsize(ui, &displayed, &font, SHORTCUT_KEYCAP_W - 12.0);
            if ui.is_rect_visible(keycap_rect) {
                theme::keycap(ui.painter(), keycap_rect, &shown);
            }
        }
        key_resp.on_hover_text(&displayed);

        ui.add_space(theme::S12);
        hairline(ui);
    });
}

/// Compact 26 px secondary key painted with Signal Studio tokens so the
/// shortcut rail keeps an exact 26 px row height and fixed columns.
fn rail_button(ui: &mut Ui, rect: Rect, id: egui::Id, text: &str) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    if response.hovered() || response.clicked() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (fill, ink) = if pressed {
        (theme::BG_WELL, theme::TEXT_PRIMARY)
    } else if hovered {
        (theme::BG_SURFACE_HOVER, theme::TEXT_PRIMARY)
    } else {
        (theme::BG_SURFACE, theme::TEXT_PRIMARY)
    };
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        theme::matte_panel(
            painter,
            rect,
            theme::RADIUS_CONTROL,
            fill,
            Some(theme::BORDER_STRONG),
        );
        if response.has_focus() {
            theme::focus_ring(painter, rect.shrink(1.0), theme::RADIUS_CONTROL);
        }
        painter
            .with_clip_rect(rect.shrink2(Vec2::new(3.0, 0.0)))
            .text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                theme::sans(12.0),
                ink,
            );
    }
    response
}

// ---------------------------------------------------------------------------
// Theme-styled fields

/// Apply Signal Studio well visuals to the current scope so egui's own
/// combo / drag widgets match the matte, hairline world.
fn style_control_visuals(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(theme::TEXT_PRIMARY);
    v.extreme_bg_color = theme::BG_WELL;
    v.selection.bg_fill = theme::SIGNAL_ORANGE_SOFT;
    v.selection.stroke = Stroke::new(theme::HAIRLINE, theme::SIGNAL_ORANGE);
    v.text_cursor.stroke = Stroke::new(2.0_f32, theme::SIGNAL_ORANGE);

    let radius = CornerRadius::same(theme::RADIUS_CONTROL);

    v.widgets.inactive.weak_bg_fill = theme::BG_WELL;
    v.widgets.inactive.bg_fill = theme::BG_WELL;
    v.widgets.inactive.bg_stroke = Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE);
    v.widgets.inactive.fg_stroke = Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
    v.widgets.inactive.corner_radius = radius;

    v.widgets.hovered.weak_bg_fill = theme::BG_WELL;
    v.widgets.hovered.bg_fill = theme::BG_WELL;
    v.widgets.hovered.bg_stroke = Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
    v.widgets.hovered.fg_stroke = Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
    v.widgets.hovered.corner_radius = radius;

    v.widgets.active.weak_bg_fill = theme::BG_WELL;
    v.widgets.active.bg_fill = theme::BG_WELL;
    v.widgets.active.bg_stroke = Stroke::new(theme::HAIRLINE, theme::SIGNAL_ORANGE);
    v.widgets.active.fg_stroke = Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
    v.widgets.active.corner_radius = radius;

    v.widgets.open.weak_bg_fill = theme::BG_SURFACE_HOVER;
    v.widgets.open.bg_fill = theme::BG_SURFACE_HOVER;
    v.widgets.open.bg_stroke = Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
    v.widgets.open.fg_stroke = Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
    v.widgets.open.corner_radius = radius;

    v.window_fill = theme::BG_SURFACE;
    v.window_stroke = Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
    v.window_corner_radius = CornerRadius::same(theme::RADIUS_CARD);
    v.menu_corner_radius = CornerRadius::same(theme::RADIUS_CARD);
}

/// Themed combo box with a visible micro label above the field. Returns the
/// newly chosen value when the user picks an option.
fn combo_field<T: PartialEq + Clone>(
    ui: &mut Ui,
    field: &str,
    id: &str,
    selected_text: &str,
    options: &[(T, String)],
    current: &T,
    width: f32,
) -> Option<T> {
    let mut chosen = None;
    ui.allocate_ui_with_layout(
        Vec2::new(width, 48.0),
        Layout::top_down(Align::LEFT),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
            field_label(ui, field);
            ui.scope(|ui| {
                style_control_visuals(ui);
                ui.spacing_mut().button_padding = Vec2::new(8.0, 5.0);
                ui.spacing_mut().interact_size = Vec2::new(32.0, 30.0);
                ui.spacing_mut().icon_width = 14.0;
                ui.spacing_mut().icon_spacing = 4.0;
                ui.spacing_mut().menu_margin = egui::Margin::same(6);
                egui::ComboBox::from_id_salt(id)
                    .selected_text(
                        RichText::new(selected_text.to_owned())
                            .font(theme::sans(12.5))
                            .color(theme::TEXT_PRIMARY),
                    )
                    .width(width)
                    .height(260.0)
                    .truncate()
                    .icon(|ui, rect, _visuals, _open, _above| {
                        icons::draw(ui.painter(), rect, Icon::ChevronDown, theme::TEXT_SECONDARY);
                    })
                    .show_ui(ui, |ui| {
                        let visuals = ui.visuals_mut();
                        visuals.widgets.inactive.weak_bg_fill = theme::BG_SURFACE;
                        visuals.widgets.inactive.bg_fill = theme::BG_SURFACE;
                        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                        visuals.widgets.inactive.fg_stroke =
                            Stroke::new(theme::HAIRLINE, theme::TEXT_SECONDARY);
                        visuals.widgets.inactive.corner_radius =
                            CornerRadius::same(theme::RADIUS_CONTROL);
                        visuals.widgets.hovered.weak_bg_fill = theme::BG_SURFACE_HOVER;
                        visuals.widgets.hovered.bg_fill = theme::BG_SURFACE_HOVER;
                        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                        visuals.widgets.hovered.fg_stroke =
                            Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
                        visuals.widgets.hovered.corner_radius =
                            CornerRadius::same(theme::RADIUS_CONTROL);
                        visuals.selection.bg_fill = theme::BG_WELL;
                        visuals.selection.stroke =
                            Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        for (value, text) in options {
                            let selected = value == current;
                            let ink = if selected {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_SECONDARY
                            };
                            let resp = ui.selectable_label(
                                selected,
                                RichText::new(text.clone())
                                    .font(theme::sans(12.5))
                                    .color(ink),
                            );
                            if resp.clicked() {
                                chosen = Some(value.clone());
                            }
                        }
                    });
            });
        },
    );
    chosen
}

/// Themed integer drag field in a well. Returns true when the value changed.
fn number_field(
    ui: &mut Ui,
    value: &mut i64,
    range: RangeInclusive<i64>,
    suffix: &str,
    width: f32,
) -> bool {
    ui.scope(|ui| {
        style_control_visuals(ui);
        ui.spacing_mut().interact_size = Vec2::new(width, 30.0);
        ui.add_sized(
            [width, 30.0],
            egui::DragValue::new(value)
                .range(range)
                .suffix(suffix)
                .speed(1.0),
        )
    })
    .inner
    .changed()
}

/// Theme slider followed by a mono percentage readout in a fixed 56 px column.
fn slider_field(ui: &mut Ui, value: &mut f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S8;
        if slider(ui, value, 0.0..=1.0, 240.0, None).changed() {
            changed = true;
        }
        let readout = format!("{:.0}%", *value * 100.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 22.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().with_clip_rect(rect).text(
                Pos2::new(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
                readout,
                theme::mono(10.5),
                theme::TEXT_SECONDARY,
            );
        }
    });
    changed
}
