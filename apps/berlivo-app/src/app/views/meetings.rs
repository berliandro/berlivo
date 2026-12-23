//! Meetings pane: record, list, transcript detail and defaults.
//!
//! Signal Studio rules: one orange CTA, one detail card whose Notes, Chapters
//! and Transcript are hairline sections, and speaker turns drawn with a 2px
//! accent line instead of a bordered well.

use berlivo_core::history::format_local;
use berlivo_core::meetings::{format_clock, to_markdown, Meeting, MeetingStatus};
use berlivo_core::settings::SummariesMode;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Pos2, Response, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};

use super::super::icons::{self, Icon};
use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

/// Meeting list column width (design range 290-330).
const LIST_W: f32 = 310.0;
/// Meeting list row height.
const ROW_H: f32 = 82.0;

pub(super) fn pane_meetings(app: &mut BerlivoApp, ui: &mut Ui) {
    if !app.settings.meetings.enabled {
        empty_state(
            ui,
            "Meetings is off",
            "Turn on Meetings to record calls from your microphone, transcribe them with speaker labels and keep notes, chapters, tags and exports locally.",
        );
        ui.add_space(theme::S16);
        ui.vertical_centered(|ui| {
            if primary_button(ui, "Turn on Meetings").clicked() {
                app.settings.meetings.enabled = true;
                app.save_settings();
            }
        });
        return;
    }

    action_row(app, ui);
    if app.meeting_recorder.is_none() && app.meeting_transcribing.is_none() {
        ui.add_space(theme::S4);
        label(
            ui,
            "You (microphone) + Them (WASAPI system audio).",
            11.0,
            theme::TEXT_SECONDARY,
            false,
        );
    }
    if let Some(message) = &app.ui.meeting_msg {
        ui.add_space(theme::S4);
        label(ui, message, 12.0, theme::STATUS_WARN, false);
    }
    if app.meeting_recorder.is_some() && !app.meeting_live_text.is_empty() {
        ui.add_space(theme::S6);
        let tail: String = {
            let chars: Vec<char> = app.meeting_live_text.chars().collect();
            chars[chars.len().saturating_sub(240)..].iter().collect()
        };
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(40.0, 0.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(40.0);
                mono_label(ui, "LIVE", 9.5, theme::TEXT_MUTED);
            });
            ui.vertical(|ui| {
                clamp_width(ui, TRANSCRIPT_MEASURE);
                label(ui, tail, 12.0, theme::TEXT_SECONDARY, false);
            });
        });
    }
    ui.add_space(theme::S16);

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
        ui.allocate_ui_with_layout(
            Vec2::new(LIST_W, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(LIST_W);
                labeled_search(
                    ui,
                    "meetings-search",
                    "Search",
                    &mut app.ui.meeting_search,
                    "Search meetings…",
                    LIST_W - 12.0,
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
                        ui.add_space(theme::S8);
                        field_label(ui, "Tags");
                        let active = app.ui.meeting_search.trim().to_owned();
                        ui.horizontal_wrapped(|ui| {
                            for tag in tags.into_iter().take(8) {
                                let selected = active.eq_ignore_ascii_case(&tag);
                                if chip(ui, &tag, selected).clicked() {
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
                ui.add_space(theme::S8);
                meeting_list(app, ui, &meetings);
            },
        );
        ui.add_space(theme::S12);
        let detail_w = ui.available_width();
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
                    Some(meeting) => meeting_detail(app, ui, &meeting),
                    None => meeting_options(app, ui),
                }
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Top action row

fn action_row(app: &mut BerlivoApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if app.meeting_recorder.is_some() {
            if danger_button(ui, "Stop & transcribe").clicked() {
                let _ = app.stop_meeting_recording();
            }
            if ghost_button(ui, "Discard").clicked() {
                app.cancel_meeting_recording();
            }
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            if ui.is_rect_visible(rect) {
                icons::draw(ui.painter(), rect, Icon::Record, theme::STATUS_DANGER);
            }
            let elapsed = app.meeting_started.map(|t| t.elapsed()).unwrap_or_default();
            mono_label(
                ui,
                format!("REC {}", format_duration(elapsed)),
                11.5,
                theme::TEXT_PRIMARY,
            );
            waveform(ui, theme::WaveState::Recording, app.meeting_level);
        } else if app.meeting_transcribing.is_some() {
            status_dot(ui, theme::STATUS_WARN);
            label(
                ui,
                "Transcribing meeting…",
                12.0,
                theme::TEXT_SECONDARY,
                false,
            );
            waveform(ui, theme::WaveState::Processing, app.meeting_level);
        } else {
            if primary_button(ui, "Record meeting").clicked() {
                if let Err(error) = app.start_meeting_recording() {
                    app.ui.meeting_msg = Some(error);
                }
            }
            if secondary_button(ui, "Import audio…").clicked() {
                app.import_audio_as_meeting();
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let selected = usize::from(app.ui.meeting_selected.is_some());
            if let Some(index) = segmented(ui, 160.0, &["Options", "Meeting"], selected).clicked {
                if index == 0 {
                    app.ui.meeting_selected = None;
                    app.ui.meeting_msg = None;
                }
            }
        });
    });
}

// ---------------------------------------------------------------------------
// List

fn meeting_list(app: &mut BerlivoApp, ui: &mut Ui, meetings: &[Meeting]) {
    ScrollArea::vertical()
        .id_salt("meetings-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if meetings.is_empty() {
                ui.add_space(theme::S8);
                label(ui, "No meetings yet.", 13.0, theme::TEXT_PRIMARY, true);
                ui.add_space(theme::S4);
                label(
                    ui,
                    "Record one with Record meeting, or set the defaults in Options →.",
                    12.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            }
            for meeting in meetings {
                meeting_row(app, ui, meeting);
            }
            ui.add_space(theme::S24);
        });
}

fn meeting_row(app: &mut BerlivoApp, ui: &mut Ui, meeting: &Meeting) {
    let selected = app.ui.meeting_selected.as_deref() == Some(meeting.id.as_str());
    let width = ui.available_width().max(120.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::click());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());

    let content = if selected {
        theme::nav_active(&painter, rect, theme::RADIUS_CONTROL)
    } else {
        if response.hovered() {
            painter.rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS_CONTROL),
                theme::BG_SURFACE_HOVER,
            );
        }
        rect
    };
    theme::hairline(
        &painter,
        rect.left(),
        rect.right(),
        rect.bottom() - theme::HAIRLINE,
    );

    let failed = meeting.status == MeetingStatus::Failed;
    let text_x = content.left().max(rect.left() + theme::S12);
    let right = rect.right() - theme::S12 - if failed { 12.0 } else { 0.0 };

    let title = ellipsize(
        ui,
        &meeting.title,
        &theme::sans(13.0),
        (right - text_x).max(40.0),
    );
    painter.text(
        Pos2::new(text_x, rect.top() + 16.0),
        Align2::LEFT_CENTER,
        title,
        theme::sans(13.0),
        theme::TEXT_PRIMARY,
    );

    let date = format_local(meeting.started_at_ms);
    let meta = ellipsize(
        ui,
        &format!("{date} · {}", meeting.duration_label()),
        &theme::mono(10.5),
        (right - text_x).max(40.0),
    );
    painter.text(
        Pos2::new(text_x, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        meta,
        theme::mono(10.5),
        theme::TEXT_SECONDARY,
    );

    let preview: String = meeting.preview(80);
    let preview = if preview.is_empty() {
        status_label(meeting.status).to_owned()
    } else {
        preview
    };
    let preview = ellipsize(ui, &preview, &theme::sans(11.5), (right - text_x).max(40.0));
    painter.text(
        Pos2::new(text_x, rect.top() + 55.0),
        Align2::LEFT_CENTER,
        preview,
        theme::sans(11.5),
        theme::TEXT_SECONDARY,
    );

    if !meeting.tags.is_empty() {
        let tags = meeting
            .tags
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
        let tags = ellipsize(ui, &tags, &theme::sans(10.5), (right - text_x).max(40.0));
        painter.text(
            Pos2::new(text_x, rect.bottom() - 11.0),
            Align2::LEFT_CENTER,
            tags,
            theme::sans(10.5),
            theme::TEXT_SECONDARY,
        );
    }
    if failed {
        painter.circle_filled(
            Pos2::new(rect.right() - 14.0, rect.top() + 16.0),
            3.5,
            theme::STATUS_DANGER,
        );
    }

    if response.clicked() {
        app.ui.meeting_selected = Some(meeting.id.clone());
        app.ui.confirm_delete_meeting = None;
        app.ui.meeting_msg = None;
    }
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

// ---------------------------------------------------------------------------
// Options panel

fn meeting_options(app: &mut BerlivoApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .id_salt("meeting-options")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                label(ui, "Meeting options", 15.0, theme::TEXT_PRIMARY, true);
                ui.add_space(theme::S4);
                prose(
                    ui,
                    "Pick a meeting on the left to read its transcript, notes and chapters. These defaults apply to new recordings.",
                    12.0,
                    theme::TEXT_SECONDARY,
                );
                ui.add_space(theme::S8);

                let mut summaries = app.settings.meetings.summaries;
                let mut changed = false;
                setting_row(
                    ui,
                    "Summaries & titles",
                    "Gemini writes a title, two-sentence notes and chapters.",
                    |ui| {
                        let options = vec![
                            (SummariesMode::Cloud, "Cloud (Gemini)".to_owned()),
                            (SummariesMode::Off, "Off".to_owned()),
                        ];
                        let text = if summaries == SummariesMode::Cloud {
                            "Cloud (Gemini)"
                        } else {
                            "Off"
                        };
                        if let Some(v) =
                            combo_box(ui, "meeting-summaries", text, &options, &summaries, 160.0)
                        {
                            if v != summaries {
                                summaries = v;
                                changed = true;
                            }
                        }
                    },
                );
                if changed {
                    app.settings.meetings.summaries = summaries;
                    app.save_settings();
                }

                let mut diarization = app.settings.meetings.diarization;
                if setting_toggle(
                    ui,
                    "Speaker diarization",
                    "Gemini labels Speaker 1..8 (recordings up to 15 minutes). Off labels everything as You.",
                    &mut diarization,
                ) {
                    app.settings.meetings.diarization = diarization;
                    app.save_settings();
                }

                let mut speaker_names = app.settings.meetings.speaker_names;
                if setting_toggle(
                    ui,
                    "Speaker names",
                    "Use speaker labels from call apps when available.",
                    &mut speaker_names,
                ) {
                    app.settings.meetings.speaker_names = speaker_names;
                    app.save_settings();
                }

                let mut live_chapters = app.settings.meetings.live_chapters;
                if setting_toggle(
                    ui,
                    "Chapters",
                    "Heuristic chapters are built locally; Cloud summaries refine them.",
                    &mut live_chapters,
                ) {
                    app.settings.meetings.live_chapters = live_chapters;
                    app.save_settings();
                }

                let mut retention = app.settings.meetings.retention;
                setting_row(
                    ui,
                    "Keep finished meetings",
                    "Expired meetings move off disk; exported Markdown is never touched.",
                    |ui| {
                        let options = retention_options(true);
                        let text = retention_text(retention);
                        if let Some(v) =
                            combo_box(ui, "meeting-retention", text, &options, &retention, 130.0)
                        {
                            retention = v;
                        }
                    },
                );
                if retention != app.settings.meetings.retention {
                    app.settings.meetings.retention = retention;
                    app.save_settings();
                }

                let mut audio_retention = app.settings.meetings.audio_retention;
                setting_row(
                    ui,
                    "Keep meeting audio",
                    "Transcripts, notes and exports stay even when audio expires.",
                    |ui| {
                        let options = audio_retention_options();
                        let text = audio_retention.map(retention_text).unwrap_or("Follow meetings");
                        if let Some(v) = combo_box(
                            ui,
                            "meeting-audio-retention",
                            text,
                            &options,
                            &audio_retention,
                            150.0,
                        ) {
                            audio_retention = v;
                        }
                    },
                );
                if audio_retention != app.settings.meetings.audio_retention {
                    app.settings.meetings.audio_retention = audio_retention;
                    app.save_settings();
                }

                let mut notes_file = app.settings.meetings.export_notes_file;
                if setting_toggle(
                    ui,
                    "Notes as their own file",
                    "Exports write a linked notes file beside the transcript.",
                    &mut notes_file,
                ) {
                    app.settings.meetings.export_notes_file = notes_file;
                    app.save_settings();
                }

                let mut descriptive = app.settings.meetings.export_descriptive_filenames;
                if setting_toggle(
                    ui,
                    "Descriptive export filenames",
                    "Include the meeting title in exported Markdown filenames.",
                    &mut descriptive,
                ) {
                    app.settings.meetings.export_descriptive_filenames = descriptive;
                    app.save_settings();
                }

                let mut tags_on = app.settings.meetings.tags_enabled;
                if setting_toggle(
                    ui,
                    "Meeting tags",
                    "Tag meetings, search by tag and export YAML frontmatter.",
                    &mut tags_on,
                ) {
                    app.settings.meetings.tags_enabled = tags_on;
                    app.settings.labs.meeting_tags = tags_on;
                    app.save_settings();
                }

                let mut retranscribe = app.settings.meetings.retranscribe_enabled;
                if setting_toggle(
                    ui,
                    "Transcribe again",
                    "Re-run kept audio through Gemini in another language; the previous transcript can be restored.",
                    &mut retranscribe,
                ) {
                    app.settings.meetings.retranscribe_enabled = retranscribe;
                    app.settings.labs.meeting_retranscribe = retranscribe;
                    app.save_settings();
                }

                let mut live_transcription = app.settings.meetings.live_transcription;
                if setting_toggle(
                    ui,
                    "Live transcription",
                    "Transcribe short chunks during the call and show the running text above the list.",
                    &mut live_transcription,
                ) {
                    app.settings.meetings.live_transcription = live_transcription;
                    app.save_settings();
                }

                let mut stop_on_end = app.settings.meetings.stop_when_call_ends;
                if setting_toggle(
                    ui,
                    "Stop when the call ends",
                    "Detect when the call window closes and stop recording automatically.",
                    &mut stop_on_end,
                ) {
                    app.settings.meetings.stop_when_call_ends = stop_on_end;
                    app.save_settings();
                }

                let mut source_choice = app.settings.labs.meeting_audio_source_choice.clone();
                setting_row(
                    ui,
                    "Meeting audio source",
                    "Loopback captures Them (what your speakers play); the microphone captures You.",
                    |ui| {
                        let options = vec![
                            ("all".to_owned(), "Microphone + system".to_owned()),
                            ("microphone".to_owned(), "Microphone only".to_owned()),
                            ("system".to_owned(), "System audio only".to_owned()),
                        ];
                        let text = options
                            .iter()
                            .find(|(v, _)| v == &source_choice)
                            .map(|(_, l)| l.clone())
                            .unwrap_or_else(|| "Microphone + system".into());
                        if let Some(v) =
                            combo_box(ui, "meeting-source", &text, &options, &source_choice, 170.0)
                        {
                            source_choice = v;
                        }
                    },
                );
                if source_choice != app.settings.labs.meeting_audio_source_choice {
                    app.settings.labs.meeting_audio_source_choice = source_choice;
                    app.settings.labs.meeting_audio_source = true;
                    app.save_settings();
                }

                let mut default_policy = app.settings.meetings.default_policy.clone();
                setting_row(
                    ui,
                    "When a call is detected",
                    "Ask shows a banner in Dictate; Always record starts a meeting; Never offer ignores the call.",
                    |ui| {
                        let options = vec![
                            ("ask".to_owned(), "Ask".to_owned()),
                            ("always_record".to_owned(), "Always record".to_owned()),
                            ("never_offer".to_owned(), "Never offer".to_owned()),
                        ];
                        let text = options
                            .iter()
                            .find(|(v, _)| v == &default_policy)
                            .map(|(_, l)| l.clone())
                            .unwrap_or_else(|| "Ask".into());
                        if let Some(v) =
                            combo_box(ui, "meeting-policy", &text, &options, &default_policy, 150.0)
                        {
                            default_policy = v;
                        }
                    },
                );
                if default_policy != app.settings.meetings.default_policy {
                    app.settings.meetings.default_policy = default_policy;
                    app.save_settings();
                }

                let mut radar = app.settings.labs.meeting_radar;
                if setting_toggle(
                    ui,
                    "Meeting radar",
                    "Toast a heads-up when a radar term or vocabulary word is heard live.",
                    &mut radar,
                ) {
                    app.settings.labs.meeting_radar = radar;
                    app.save_settings();
                }
                if app.settings.labs.meeting_radar {
                    ui.add_space(theme::S8);
                    let mut terms = app.settings.labs.meeting_radar_terms.join(", ");
                    let resp = labeled_text(
                        ui,
                        "Radar terms",
                        &mut terms,
                        "comma-separated (empty = vocabulary)",
                        260.0,
                    );
                    if resp.changed() {
                        app.settings.labs.meeting_radar_terms = terms
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .collect();
                    }
                    if resp.lost_focus() {
                        app.save_settings();
                    }
                    ui.add_space(theme::S8);
                    hairline(ui);
                }

                let mut mute_meeting = app.settings.labs.meeting_microphone_mute;
                if setting_toggle(
                    ui,
                    "Mute meeting microphone while dictating",
                    "Keeps your dictation out of the recording (the meeting track pauses while you dictate).",
                    &mut mute_meeting,
                ) {
                    app.settings.labs.meeting_microphone_mute = mute_meeting;
                    app.save_settings();
                }

                let mut exclude = app.settings.labs.meeting_exclude_dictation;
                if setting_toggle(
                    ui,
                    "Leave dictation out of meetings",
                    "Same mute behaviour, grouped under Hex's meeting-exclude-dictation lab.",
                    &mut exclude,
                ) {
                    app.settings.labs.meeting_exclude_dictation = exclude;
                    app.save_settings();
                }

                ui.add_space(theme::S12);
                label(
                    ui,
                    "Sources: microphone → You, system loopback → Them, merged by time. Call detection is heuristic (process names + call window titles).",
                    11.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
            ui.add_space(theme::S24);
        });
}

// ---------------------------------------------------------------------------
// Detail

fn meeting_detail(app: &mut BerlivoApp, ui: &mut Ui, meeting: &Meeting) {
    ScrollArea::vertical()
        .id_salt("meeting-detail")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            card(ui, |ui| {
                ui.set_width(ui.available_width());

                ui.horizontal_top(|ui| {
                    let text_w = (ui.available_width() - 96.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(text_w);
                            label(ui, &meeting.title, 19.0, theme::TEXT_PRIMARY, true);
                            ui.add_space(theme::S2);
                            label(
                                ui,
                                format!(
                                    "{} · {} · {} turns",
                                    format_local(meeting.started_at_ms),
                                    meeting.duration_label(),
                                    meeting.segments.len()
                                ),
                                11.5,
                                theme::TEXT_SECONDARY,
                                false,
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if danger_button(ui, "Delete…").clicked() {
                            app.ui.confirm_delete_meeting = Some(meeting.id.clone());
                        }
                    });
                });

                ui.add_space(theme::S6);
                ui.horizontal_wrapped(|ui| {
                    if let Some(provider) = &meeting.provider {
                        label(ui, provider, 11.0, theme::TEXT_SECONDARY, false);
                        if let Some(model) = &meeting.model {
                            label(ui, format!("/ {model}"), 11.0, theme::TEXT_MUTED, false);
                        }
                        label(ui, "·", 11.0, theme::TEXT_MUTED, false);
                    }
                    let status_color = match meeting.status {
                        MeetingStatus::Failed => theme::STATUS_DANGER,
                        MeetingStatus::Finished => theme::STATUS_READY,
                        _ => theme::STATUS_WARN,
                    };
                    status_dot(ui, status_color);
                    label(
                        ui,
                        status_label(meeting.status),
                        11.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                    if meeting.audio_retained {
                        label(ui, "· audio kept", 11.0, theme::TEXT_SECONDARY, false);
                    }
                    if !meeting.tags.is_empty() {
                        label(
                            ui,
                            format!("· {} tags", meeting.tags.len()),
                            11.0,
                            theme::TEXT_SECONDARY,
                            false,
                        );
                    }
                });
                if let Some(error) = &meeting.error {
                    ui.add_space(theme::S4);
                    label(
                        ui,
                        format!("Last attempt failed: {error}"),
                        12.0,
                        theme::STATUS_DANGER,
                        false,
                    );
                }

                hairline(ui);

                if app.settings.meetings.tags_enabled {
                    ui.add_space(theme::S8);
                    field_label(ui, "Tags");
                    if meeting.tags.is_empty() {
                        label(ui, "No tags yet.", 12.0, theme::TEXT_MUTED, false);
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            let mut remove_tag: Option<String> = None;
                            for tag in &meeting.tags {
                                if chip(ui, &format!("{tag}  ×"), false).clicked() {
                                    remove_tag = Some(tag.clone());
                                }
                            }
                            if let Some(tag) = remove_tag {
                                let mut updated = meeting.clone();
                                updated.tags.retain(|t| t != &tag);
                                let _ = app.meetings.upsert(updated);
                            }
                        });
                    }
                    ui.add_space(theme::S8);
                    field_label(ui, "Add tag");
                    ui.horizontal(|ui| {
                        well_text(
                            ui,
                            "meeting-tag",
                            &mut app.ui.meeting_tag_input,
                            "Tag name",
                            170.0,
                        );
                        if ghost_button(ui, "Add").clicked() {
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
                    ui.add_space(theme::S4);
                }

                ui.add_space(theme::S8);
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, "Export Markdown").clicked() {
                        app.export_meeting(&meeting.id);
                    }
                    if secondary_button(ui, "Copy Markdown").clicked() {
                        let md = to_markdown(meeting, app.settings.meetings.tags_enabled, None);
                        let _ = crate::platform::set_clipboard_text(&md);
                        app.toast("Meeting Markdown copied.");
                    }
                    if meeting.audio_path(&app.meetings.dir).is_some()
                        && app.settings.meetings.retranscribe_enabled
                    {
                        let options = language_options();
                        let current = app.ui.meeting_retranscribe_lang.clone();
                        let selected_text = if current.is_empty() {
                            "Language (auto)".to_owned()
                        } else {
                            options
                                .iter()
                                .find(|(v, _)| v.eq_ignore_ascii_case(&current))
                                .map(|(_, l)| l.clone())
                                .unwrap_or_else(|| current.clone())
                        };
                        if let Some(chosen) = combo_box(
                            ui,
                            "meeting-retranscribe-lang",
                            &selected_text,
                            &options,
                            &current,
                            150.0,
                        ) {
                            app.ui.meeting_retranscribe_lang = chosen;
                        }
                        if secondary_button(ui, "Transcribe again").clicked() {
                            app.retranscribe_meeting(
                                &meeting.id,
                                app.ui.meeting_retranscribe_lang.clone(),
                            );
                        }
                    }
                    if meeting.previous.is_some()
                        && secondary_button(ui, "Restore previous").clicked()
                    {
                        app.restore_meeting_transcript(&meeting.id);
                    }
                });

                if app.ui.confirm_delete_meeting.as_deref() == Some(meeting.id.as_str()) {
                    ui.add_space(theme::S8);
                    hairline(ui);
                    ui.add_space(theme::S8);
                    ui.horizontal_top(|ui| {
                        let text_w = (ui.available_width() - 156.0).max(120.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(text_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(text_w);
                                label(ui, "Delete this meeting?", 13.0, theme::TEXT_PRIMARY, true);
                                label(
                                    ui,
                                    "Its folder, audio and exported Markdown are removed. This cannot be undone.",
                                    11.5,
                                    theme::TEXT_SECONDARY,
                                    false,
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, "Delete").clicked() {
                                match app.meetings.delete(&meeting.id) {
                                    Ok(_) => {
                                        app.ui.meeting_selected =
                                            app.meetings.meetings.first().map(|m| m.id.clone());
                                        app.ui.meeting_msg = Some("Meeting deleted.".into());
                                    }
                                    Err(error) => {
                                        app.ui.meeting_msg = Some(format!("Delete failed: {error}"))
                                    }
                                }
                                app.ui.confirm_delete_meeting = None;
                            }
                            if secondary_button(ui, "Keep").clicked() {
                                app.ui.confirm_delete_meeting = None;
                            }
                        });
                    });
                }

                if meeting.status == MeetingStatus::Transcribing
                    || meeting.status == MeetingStatus::Recording
                {
                    ui.add_space(theme::S8);
                    label(
                        ui,
                        if meeting.status == MeetingStatus::Recording {
                            "Recording in progress — stop it from the top bar when the call ends."
                        } else {
                            "Transcribing with Gemini… the transcript and notes will appear here when ready."
                        },
                        12.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                }

                if meeting.notes.is_some() || meeting.summary.is_some() {
                    hairline(ui);
                    ui.add_space(theme::S8);
                    label(ui, "Notes", 14.0, theme::TEXT_PRIMARY, true);
                    ui.add_space(theme::S4);
                    let notes = meeting
                        .notes
                        .clone()
                        .or_else(|| meeting.summary.clone())
                        .unwrap_or_default();
                    ui.scope(|ui| {
                        clamp_width(ui, TRANSCRIPT_MEASURE);
                        ui.add(
                            egui::Label::new(
                                RichText::new(notes)
                                    .size(13.5)
                                    .line_height(Some(20.0))
                                    .color(theme::TEXT_PRIMARY),
                            )
                            .wrap()
                            .selectable(true),
                        );
                    });
                }

                if !meeting.chapters.is_empty() {
                    hairline(ui);
                    ui.add_space(theme::S8);
                    label(ui, "Chapters", 14.0, theme::TEXT_PRIMARY, true);
                    ui.add_space(theme::S4);
                    for chapter in &meeting.chapters {
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(52.0, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(52.0);
                                    mono_label(
                                        ui,
                                        format_clock(chapter.start_ms),
                                        10.5,
                                        theme::TEXT_SECONDARY,
                                    );
                                },
                            );
                            ui.vertical(|ui| {
                                clamp_width(ui, TRANSCRIPT_MEASURE);
                                label(ui, &chapter.title, 13.0, theme::TEXT_PRIMARY, true);
                                if !chapter.summary.is_empty() {
                                    label(
                                        ui,
                                        &chapter.summary,
                                        11.5,
                                        theme::TEXT_SECONDARY,
                                        false,
                                    );
                                }
                            });
                        });
                        ui.add_space(theme::S8);
                    }
                }

                hairline(ui);
                ui.add_space(theme::S8);
                ui.horizontal(|ui| {
                    label(ui, "Transcript", 14.0, theme::TEXT_PRIMARY, true);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        mono_label(
                            ui,
                            format!("{} turns", meeting.segments.len()),
                            10.5,
                            theme::TEXT_SECONDARY,
                        );
                    });
                });
                ui.add_space(theme::S8);
                if meeting.segments.is_empty() {
                    label(
                        ui,
                        "No transcript turns yet.",
                        12.0,
                        theme::TEXT_SECONDARY,
                        false,
                    );
                }
                for segment in &meeting.segments {
                    speaker_turn(
                        ui,
                        &segment.speaker,
                        &format_clock(segment.start_ms),
                        &segment.text,
                    );
                    ui.add_space(theme::S12);
                }
            });
            ui.add_space(theme::S24);
        });
}

/// One speaker turn: 2px accent line in the speaker color, name/time header
/// and body text at a transcript measure. No bordered well per turn.
fn speaker_turn(ui: &mut Ui, speaker: &str, time: &str, text: &str) {
    let color = speaker_color(speaker);
    let start = ui.cursor().min;
    ui.horizontal_top(|ui| {
        ui.add_space(theme::S12);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                label(ui, speaker, 11.5, theme::TEXT_PRIMARY, true);
                mono_label(ui, time, 10.5, theme::TEXT_MUTED);
            });
            clamp_width(ui, TRANSCRIPT_MEASURE);
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .size(13.5)
                        .line_height(Some(20.0))
                        .color(theme::TEXT_PRIMARY),
                )
                .wrap()
                .selectable(true),
            );
        });
    });
    let end = ui.cursor().min;
    let bottom = (end.y - 4.0).max(start.y + 1.0);
    ui.painter().line_segment(
        [
            Pos2::new(start.x + 1.0, start.y + 1.0),
            Pos2::new(start.x + 1.0, bottom),
        ],
        Stroke::new(2.0_f32, color),
    );
}

/// Restrained speaker accents: orange, then quiet greys and one warm tone.
fn speaker_color(speaker: &str) -> Color32 {
    let n: u32 = speaker
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    const ACCENTS: [Color32; 5] = [
        theme::SIGNAL_ORANGE,
        theme::TEXT_SECONDARY,
        theme::TEXT_PRIMARY,
        theme::STATUS_WARN,
        theme::TEXT_MUTED,
    ];
    ACCENTS[((n + speaker.len() as u32) % 5) as usize]
}

// ---------------------------------------------------------------------------
// Local widgets

/// Sans label in the measurement face (mono, tabular by construction).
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

/// 150x30 mini OLED glass plate carrying the white reference waveform.
fn waveform(ui: &mut Ui, state: theme::WaveState, level: f32) {
    mini_waveform_oled(ui, 150.0, 30.0, state, level);
}

/// 22px chip used for tag filters and the tag editor.
fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    hardware_chip(ui, text, selected)
}

/// Recessed well input without a label; callers draw `field_label` above it.
fn well_text(ui: &mut Ui, salt: &str, value: &mut String, hint: &str, width: f32) -> Response {
    let width = width.min(ui.available_width()).max(80.0);
    let id = ui.id().with(salt);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let hovered = ui.rect_contains_pointer(rect);
    let focused = ui.memory(|m| m.has_focus(id));
    let content = theme::well(ui.painter(), rect, theme::RADIUS_CONTROL, hovered, focused);
    ui.put(
        content,
        egui::TextEdit::singleline(value)
            .id(id)
            .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
            .frame(false)
            .text_color(theme::TEXT_PRIMARY)
            .desired_width(content.width())
            .font(theme::sans(13.0)),
    )
}

/// Real dropdown: recessed well, caret from egui, surface popup. Distinct from
/// action buttons, which are surface-filled with a strong rim.
fn combo_box<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: &str,
    selected_text: &str,
    options: &[(T, String)],
    current: &T,
    width: f32,
) -> Option<T> {
    let mut chosen = None;
    let width = width.min(ui.available_width()).max(96.0);
    ui.scope(|ui| {
        let style = ui.style_mut();
        style.spacing.button_padding = Vec2::new(theme::S8, theme::S4);
        style.visuals.widgets.inactive.bg_fill = theme::BG_WELL;
        style.visuals.widgets.inactive.weak_bg_fill = theme::BG_WELL;
        style.visuals.widgets.inactive.bg_stroke =
            Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE);
        style.visuals.widgets.inactive.fg_stroke =
            Stroke::new(theme::HAIRLINE, theme::TEXT_PRIMARY);
        style.visuals.widgets.hovered.bg_fill = theme::BG_SURFACE_HOVER;
        style.visuals.widgets.hovered.weak_bg_fill = theme::BG_SURFACE_HOVER;
        style.visuals.widgets.hovered.bg_stroke =
            Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
        style.visuals.widgets.active.bg_fill = theme::BG_WELL;
        style.visuals.widgets.active.bg_stroke = Stroke::new(theme::HAIRLINE, theme::SIGNAL_ORANGE);
        style.visuals.widgets.open.bg_fill = theme::BG_SURFACE_HOVER;
        style.visuals.widgets.open.weak_bg_fill = theme::BG_SURFACE_HOVER;
        style.visuals.widgets.open.bg_stroke = Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG);
        style.visuals.selection.bg_fill = theme::SIGNAL_ORANGE_SOFT;
        style.visuals.selection.stroke = Stroke::new(theme::HAIRLINE, theme::SIGNAL_ORANGE);

        egui::ComboBox::from_id_salt(id)
            .selected_text(
                RichText::new(selected_text.to_owned())
                    .font(theme::sans(12.0))
                    .color(theme::TEXT_PRIMARY),
            )
            .width(width)
            .show_ui(ui, |ui| {
                ui.set_min_width(width);
                for (value, text) in options {
                    let selected = value == current;
                    let ink = if selected {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    if ui
                        .selectable_label(
                            selected,
                            RichText::new(text.clone())
                                .font(theme::sans(12.5))
                                .color(ink),
                        )
                        .clicked()
                    {
                        chosen = Some(value.clone());
                    }
                }
            });
    });
    chosen
}
