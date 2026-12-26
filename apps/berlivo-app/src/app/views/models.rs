//! Models & APIs pane — Signal Studio rebuild.
use berlivo_core::llm::{DEFAULT_GEMINI_LLM, DEFAULT_GROQ_LLM};
use berlivo_core::provider::{
    catalog_model, speech_catalog, ProviderId, QuotaSource, SpeechModelInfo,
};
use berlivo_core::secrets::Secrets;
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

use super::super::hardware::materials;
use super::super::icons::Icon;
use super::super::theme;
use super::super::BerlivoApp;
use super::common::*;

pub(super) fn pane_models(app: &mut BerlivoApp, ui: &mut Ui) {
    if app.ui.providers.remote_models.is_empty() {
        app.load_remote_models_cache();
    }
    ScrollArea::vertical()
        .id_salt("models-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let secrets = app.secrets_store.load();
            ui.columns(2, |cols| {
                provider_card(app, &mut cols[0], ProviderId::Groq, &secrets);
                provider_card(app, &mut cols[1], ProviderId::Gemini, &secrets);
            });
            ui.add_space(theme::S16);
            routing_card(app, ui);
            ui.add_space(theme::S16);
            quota_card(app, ui);
            ui.add_space(28.0);
        });
}

// ---------------------------------------------------------------------------
// Speech model & routing

fn routing_card(app: &mut BerlivoApp, ui: &mut Ui) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());

        // Title + one-line explanation + refresh action.
        ui.horizontal(|ui| {
            label(
                ui,
                "Speech model & routing",
                15.0,
                theme::TEXT_PRIMARY,
                true,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if app.ui.providers.refreshing {
                    label(ui, "Working…", 12.0, theme::TEXT_SECONDARY, false);
                } else if secondary_button(ui, "Refresh live model lists").clicked() {
                    app.spawn_models_refresh();
                }
            });
        });
        ui.add_space(theme::S4);
        ui.scope(|ui| {
            clamp_width(ui, PROSE_MEASURE);
            label(
                ui,
                "The model Berlivo tries first. Fallbacks cover failures, rate limits and missing keys.",
                12.0,
                theme::TEXT_SECONDARY,
                false,
            );
        });
        if let Some(message) = &app.ui.providers.message {
            ui.add_space(theme::S4);
            label(ui, message.as_str(), 12.0, theme::TEXT_SECONDARY, false);
        }

        // Optional filter + sort lab.
        let selected = app.effective_model();
        let selected_label = catalog_model(selected.provider.clone(), &selected.model)
            .map(|m| m.name)
            .unwrap_or_else(|| format!("{}/{}", selected.provider.as_str(), selected.model));
        let mut catalog = speech_catalog();
        if app.settings.labs.picker_sort_filter {
            let query = app.ui.models_query.trim().to_lowercase();
            if !query.is_empty() {
                catalog.retain(|m| {
                    m.name.to_lowercase().contains(&query)
                        || m.id.to_lowercase().contains(&query)
                        || m.description.to_lowercase().contains(&query)
                        || m.provider.as_str().contains(&query)
                        || m.speed_label.to_lowercase().contains(&query)
                        || m.quality_label.to_lowercase().contains(&query)
                });
            }
            if app.ui.models_sort_az {
                catalog.sort_by_key(|m| m.name.to_lowercase());
            }
            ui.add_space(theme::S12);
            section_label(ui, "Filter models");
            ui.add_space(theme::S4);
            ui.horizontal(|ui| {
                let well_w = (ui.available_width() - 230.0).clamp(160.0, 280.0);
                well_input(
                    ui,
                    "models-filter",
                    &mut app.ui.models_query,
                    "Filter by name, provider or trait…",
                    well_w,
                    false,
                    false,
                );
                let sort_text = if app.ui.models_sort_az {
                    "Sort: A-Z"
                } else {
                    "Sort: Recommended"
                };
                if chip_button(ui, sort_text, app.ui.models_sort_az).clicked() {
                    app.ui.models_sort_az = !app.ui.models_sort_az;
                }
                if !app.ui.models_query.is_empty() && ghost_button(ui, "Clear").clicked() {
                    app.ui.models_query.clear();
                }
            });
            if catalog.is_empty() {
                ui.add_space(theme::S8);
                label(
                    ui,
                    "No models match this filter.",
                    12.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            }
        }

        // 2-column equal-width content-sized model picker.
        ui.add_space(theme::S12);
        ui.scope(|ui| {
            clamp_width(ui, 880.0);
            let gap = theme::S8;
            let grid_w = ui.available_width();
            let card_w = ((grid_w - gap) / 2.0).floor().max(160.0);
            for pair in catalog.chunks(2) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for model in pair {
                        let active =
                            selected.provider == model.provider && selected.model == model.id;
                        speech_model_card(ui, app, model, active, card_w);
                    }
                });
                ui.add_space(gap);
            }
        });

        // Smart code-switch row.
        ui.add_space(theme::S4);
        hairline(ui);
        ui.add_space(theme::S12);
        let mut smart = app.settings.routing.smart_code_switch;
        ui.horizontal_top(|ui| {
            let text_w = (ui.available_width() - 50.0).clamp(160.0, 540.0);
            ui.vertical(|ui| {
                ui.set_width(text_w);
                ui.set_max_width(text_w);
                label(
                    ui,
                    "Smart code-switching (recommended)",
                    13.0,
                    theme::TEXT_PRIMARY,
                    true,
                );
                ui.add_space(theme::S4);
                label(
                    ui,
                    format!(
                        "Your pick: {}. With Language = Auto, Berlivo tries Gemini Transcribe 1 first (A/B testing on mixed Indonesian/English showed it far more accurate than Whisper), then falls back to your pick. Explicit languages and English go to your pick first; the other provider is the fallback either way.",
                        selected_label
                    ),
                    12.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if theme::toggle_labeled(ui, &mut smart, "Smart code-switching").changed() {
                    app.settings.routing.smart_code_switch = smart;
                    app.save_settings();
                }
            });
        });

        // Fallback chain.
        ui.add_space(theme::S12);
        section_label(ui, "Fallback chain (after the first provider)");
        ui.add_space(theme::S4);
        let chain = app.settings.routing.chain.clone();
        let row_count = chain.len();
        let rail_w = 60.0;
        for (index, provider) in chain.iter().enumerate() {
            let model = app.settings.harness_policy().model_for(provider);
            let name = catalog_model(provider.clone(), &model)
                .map(|m| m.name)
                .unwrap_or(model);
            let full = format!("{} · {}", provider.display_name(), name);
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                index_badge(ui, index + 1);
                let label_w = (ui.available_width() - rail_w - 8.0).max(40.0);
                let font = theme::sans(13.0);
                let shown = ellipsize(ui, &full, &font, label_w);
                label(ui, shown, 13.0, theme::TEXT_PRIMARY, false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if index + 1 < row_count {
                        if icon_button(ui, Icon::ArrowDown, "Move down").clicked() {
                            app.settings.routing.chain.swap(index, index + 1);
                            app.save_settings();
                        }
                    } else {
                        ui.add_space(26.0);
                    }
                    if index > 0 {
                        if icon_button(ui, Icon::ArrowUp, "Move up").clicked() {
                            app.settings.routing.chain.swap(index, index - 1);
                            app.save_settings();
                        }
                    } else {
                        ui.add_space(26.0);
                    }
                });
            });
            if index + 1 < row_count {
                hairline(ui);
            }
        }

        // Cleanup / rewrite model fields.
        ui.add_space(theme::S12);
        ui.scope(|ui| {
            clamp_width(ui, 880.0);
            let mut cleanup = app
                .settings
                .output
                .cleanup_model
                .clone()
                .unwrap_or_default();
            let mut rewrite = app
                .settings
                .output
                .rewrite_model
                .clone()
                .unwrap_or_default();
            ui.columns(2, |cols| {
                let w0 = cols[0].available_width();
                cols[0].push_id("cleanup-model", |ui| {
                    let hint = format!("gemini/{DEFAULT_GEMINI_LLM}");
                    if labeled_text(
                        ui,
                        "Cleanup model (cloud cleanup lab)",
                        &mut cleanup,
                        &hint,
                        w0,
                    )
                    .changed()
                    {
                        app.settings.output.cleanup_model = if cleanup.trim().is_empty() {
                            None
                        } else {
                            Some(cleanup.trim().to_owned())
                        };
                        app.save_settings();
                    }
                });
                let w1 = cols[1].available_width();
                cols[1].push_id("rewrite-model", |ui| {
                    let hint = format!("gemini/{DEFAULT_GEMINI_LLM}");
                    if labeled_text(ui, "Rewrite model (Modes default)", &mut rewrite, &hint, w1)
                        .changed()
                    {
                        app.settings.output.rewrite_model = if rewrite.trim().is_empty() {
                            None
                        } else {
                            Some(rewrite.trim().to_owned())
                        };
                        app.save_settings();
                    }
                });
            });
        });
        ui.add_space(theme::S8);
        label(
            ui,
            format!(
                "Fallback text model: Groq {} · Gemini {}",
                DEFAULT_GROQ_LLM, DEFAULT_GEMINI_LLM
            ),
            11.5,
            theme::TEXT_SECONDARY,
            false,
        );
    });
}

/// One speech-model choice in the 2-column picker: equal width, content
/// height, clipped to its own column. The active card wears a 1px orange
/// border and 14% orange wash (a state, never a CTA).
fn speech_model_card(
    ui: &mut Ui,
    app: &mut BerlivoApp,
    model: &SpeechModelInfo,
    active: bool,
    card_w: f32,
) {
    let inner_w = (card_w - 24.0).max(80.0);
    // Recessed aluminum module; the active (selected) model gets the record-red
    // focus hairline from the well material instead of a flat accent wash.
    let frame = Frame::new()
        .fill(eframe::egui::Color32::TRANSPARENT)
        .inner_margin(Margin::same(12));
    let resp = ui
        .scope(|ui| {
            ui.set_min_width(card_w);
            ui.set_max_width(card_w);
            let slot = ui.painter().add(egui::Shape::Noop);
            let out = frame.show(ui, |ui| {
                // The parent row is horizontal; stack card content vertically.
                ui.vertical(|ui| {
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);
                    // Anti-bleed: clip all painting to this card's own column.
                    let left = ui.max_rect().left();
                    let column = Rect::from_min_max(
                        Pos2::new(left, ui.clip_rect().top()),
                        Pos2::new(left + inner_w, ui.clip_rect().bottom()),
                    );
                    ui.set_clip_rect(ui.clip_rect().intersect(column));

                    ui.horizontal_wrapped(|ui| {
                        section_label(ui, model.provider.display_name());
                        label(ui, &model.quality_label, 11.0, theme::TEXT_SECONDARY, false);
                        if app.settings.labs.benchmark_details {
                            label(ui, "·", 11.0, theme::TEXT_MUTED, false);
                            label(ui, &model.speed_label, 11.0, theme::TEXT_SECONDARY, false);
                        }
                    });
                    ui.add_space(theme::S4);
                    label(ui, &model.name, 13.5, theme::TEXT_PRIMARY, true);
                    ui.add_space(theme::S2);
                    label(ui, &model.description, 11.5, theme::TEXT_SECONDARY, false);

                    let mut capabilities: Vec<&str> = Vec::new();
                    if model.supports_code_switching {
                        capabilities.push("Code-switching");
                    }
                    if model.supports_diarization {
                        capabilities.push("Diarization");
                    }
                    if model.supports_vocabulary {
                        capabilities.push("Vocabulary");
                    }
                    if !capabilities.is_empty() {
                        ui.add_space(theme::S8);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(theme::S4, theme::S4);
                            for capability in capabilities {
                                tag(ui, capability);
                            }
                        });
                    }
                    if app.settings.labs.benchmark_details {
                        ui.add_space(theme::S6);
                        label(ui, &model.context_note, 10.5, theme::TEXT_SECONDARY, false);
                    }
                });
            });
            let card_rect = out.response.rect;
            let shapes =
                materials::well_shapes(Some(ui.ctx()), card_rect, theme::RADIUS_MD, false, active);
            ui.painter().set(slot, egui::Shape::Vec(shapes));
            out.response.interact(Sense::click())
        })
        .inner;
    if resp.clicked() && !active {
        app.settings.general.speech_model = model.key();
        app.model_switched = false;
        app.save_settings();
        app.toast(format!("Speech model set to {}", model.name));
    }
}

// ---------------------------------------------------------------------------
// Quota & rate limits

fn quota_card(app: &mut BerlivoApp, ui: &mut Ui) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());

        ui.horizontal(|ui| {
            label(ui, "Quota & rate limits", 15.0, theme::TEXT_PRIMARY, true);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, "Refresh quota").clicked() {
                    app.spawn_quota_refresh();
                }
            });
        });
        ui.add_space(theme::S4);
        ui.scope(|ui| {
            clamp_width(ui, PROSE_MEASURE);
            label(
                ui,
                "Groq returns live x-ratelimit headers. Gemini publishes no per-key quota headers, so Berlivo estimates from its free-tier table and locally logged requests.",
                12.0,
                theme::TEXT_SECONDARY,
                false,
            );
        });
        if app.ui.providers.refreshing {
            ui.add_space(theme::S8);
            ui.horizontal(|ui| {
                status_dot(ui, theme::STATUS_WARN);
                label(
                    ui,
                    "Checking providers…",
                    12.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
        }
        if app.ui.quota_detail.is_empty() && app.ui.quota_snapshots.is_empty() {
            ui.add_space(theme::S8);
            ui.scope(|ui| {
                clamp_width(ui, PROSE_MEASURE);
                label(
                    ui,
                    "No quota data yet. Press Refresh quota. Groq uses a quiet 1.2 s tone probe (one request, about 1.2 audio seconds) to read live headers; Gemini validates the key through the models endpoint.",
                    12.5,
                    theme::TEXT_SECONDARY,
                    false,
                );
            });
        }
        for report in &app.ui.quota_detail {
            if !report.detail.is_empty() {
                ui.add_space(theme::S4);
                ui.scope(|ui| {
                    clamp_width(ui, PROSE_MEASURE);
                    label(
                        ui,
                        format!("{}: {}", report.provider.display_name(), report.detail),
                        11.5,
                        if report.key_ok {
                            theme::TEXT_SECONDARY
                        } else {
                            theme::STATUS_DANGER
                        },
                        false,
                    );
                });
            }
        }

        ui.add_space(theme::S12);
        let gap = ui.spacing().item_spacing.x;
        let origin = ui.cursor().min;
        let total_w = ui.available_width();
        let col_w = (total_w - gap) / 2.0;
        let seam_x = (origin.x + col_w + gap * 0.5).floor();
        let mut span: Option<(f32, f32)> = None;
        ui.columns(2, |cols| {
            for (col_index, provider) in ProviderId::BUILTIN.iter().enumerate() {
                let col = &mut cols[col_index];
                let snapshot = app.harness.snapshot_for(provider);
                label(
                    col,
                    provider.display_name(),
                    14.0,
                    theme::TEXT_PRIMARY,
                    true,
                );
                match snapshot {
                    Some(snapshot) => {
                        let (source_text, color) = match snapshot.source {
                            QuotaSource::Headers => ("Live headers", theme::STATUS_READY),
                            QuotaSource::LocalEstimate => {
                                ("Estimated from free tier + local log", theme::STATUS_WARN)
                            }
                            QuotaSource::RateLimited => ("Rate limited", theme::STATUS_DANGER),
                            QuotaSource::Unavailable => ("Unavailable", theme::TEXT_MUTED),
                        };
                        col.add_space(theme::S4);
                        col.horizontal(|ui| {
                            status_dot(ui, color);
                            let w = (ui.available_width() - 4.0).max(40.0);
                            let font = theme::sans(12.0);
                            let shown = ellipsize(ui, source_text, &font, w);
                            label(ui, shown, 12.0, theme::TEXT_SECONDARY, false);
                        });
                        for window in &snapshot.windows {
                            let limit = window.limit.unwrap_or(0.0);
                            let remaining = window.remaining.unwrap_or(0.0);
                            let frac = if limit > 0.0 {
                                (remaining / limit).clamp(0.0, 1.0) as f32
                            } else {
                                0.0
                            };
                            col.add_space(theme::S8);
                            quota_window_row(
                                col,
                                &window.name,
                                &format!("{:.0} / {:.0}", remaining, limit),
                                &window.unit,
                            );
                            col.add_space(theme::S4);
                            progress_bar(
                                col,
                                frac,
                                if frac < 0.2 {
                                    theme::STATUS_DANGER
                                } else if window.estimated {
                                    theme::STATUS_WARN
                                } else {
                                    theme::STATUS_READY
                                },
                            );
                            if let Some(reset) = &window.reset {
                                col.add_space(theme::S4);
                                let text = format!("reset {reset}");
                                let font = theme::sans(11.0);
                                let w = col.available_width();
                                let shown = ellipsize(col, &text, &font, w);
                                label(col, shown, 11.0, theme::TEXT_SECONDARY, false);
                            }
                        }
                        if !snapshot.note.is_empty() {
                            col.add_space(theme::S8);
                            label(col, &snapshot.note, 11.5, theme::TEXT_SECONDARY, false);
                        }
                    }
                    None => {
                        label(
                            col,
                            "No snapshot yet. Press Refresh quota.",
                            12.0,
                            theme::TEXT_SECONDARY,
                            false,
                        );
                    }
                }
                let r = col.min_rect();
                span = Some(match span {
                    Some((top, bottom)) => (top.min(r.top()), bottom.max(r.bottom())),
                    None => (r.top(), r.bottom()),
                });
            }
        });
        if let Some((top, bottom)) = span {
            // 1px hairline between the provider columns.
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(seam_x, top + 2.0),
                    Pos2::new(seam_x + 1.0, (bottom - 2.0).max(top + 2.0)),
                ),
                CornerRadius::same(0),
                theme::BORDER_SUBTLE,
            );
        }
    });
}

/// One quota window: ellipsized name at left, tabular mono numbers at right,
/// both clipped to this row so nothing bleeds across the column hairline.
fn quota_window_row(ui: &mut Ui, name: &str, numbers: &str, unit: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 18.0), Sense::hover());
    if !ui.is_rect_visible(rect) || rect.width() <= 1.0 {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect);
    let num_font = theme::mono(11.5);
    let unit_font = theme::sans(10.5);
    let num_w = painter
        .layout_no_wrap(numbers.to_owned(), num_font.clone(), theme::TEXT_PRIMARY)
        .size()
        .x;
    let unit_text = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    let unit_w = if unit_text.is_empty() {
        0.0
    } else {
        painter
            .layout_no_wrap(unit_text.clone(), unit_font.clone(), theme::TEXT_SECONDARY)
            .size()
            .x
    };
    let show_unit = num_w + unit_w <= width - 48.0;
    let used_right = num_w + if show_unit { unit_w } else { 0.0 };
    let num_x = (rect.right() - used_right).max(rect.left());
    let num_galley = painter.layout_no_wrap(numbers.to_owned(), num_font, theme::TEXT_PRIMARY);
    let num_h = num_galley.size().y;
    painter.galley(
        Pos2::new(num_x, rect.center().y - num_h / 2.0),
        num_galley,
        theme::TEXT_PRIMARY,
    );
    if show_unit {
        let galley = painter.layout_no_wrap(unit_text, unit_font, theme::TEXT_SECONDARY);
        let h = galley.size().y;
        painter.galley(
            Pos2::new(
                rect.right() - galley.size().x,
                rect.center().y - h / 2.0 + 0.5,
            ),
            galley,
            theme::TEXT_SECONDARY,
        );
    }
    let name_w = num_x - rect.left() - 12.0;
    if name_w > 12.0 {
        let name_font = theme::sans(12.0);
        let shown = ellipsize(ui, name, &name_font, name_w);
        painter.text(
            Pos2::new(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            shown,
            name_font,
            theme::TEXT_SECONDARY,
        );
    }
}

// ---------------------------------------------------------------------------
// Provider cards

fn provider_card(app: &mut BerlivoApp, ui: &mut Ui, provider: ProviderId, secrets: &Secrets) {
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

    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.push_id(("provider", provider.as_str()), |ui| {
            // Header: name, quiet key status pill, enable toggle.
            ui.horizontal(|ui| {
                label(ui, title, 15.0, theme::TEXT_PRIMARY, true);
                status_pill(
                    ui,
                    if status.configured {
                        "Key set"
                    } else {
                        "No key"
                    },
                    if status.configured {
                        theme::STATUS_READY
                    } else {
                        theme::STATUS_WARN
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut enabled = settings_enabled;
                    let toggle_name = format!("Enable {title}");
                    let response = theme::toggle_labeled(ui, &mut enabled, &toggle_name)
                        .on_hover_text(if settings_enabled {
                            "Enabled"
                        } else {
                            "Disabled"
                        });
                    if response.changed() {
                        match provider {
                            ProviderId::Groq => app.settings.providers.groq.enabled = enabled,
                            ProviderId::Gemini => app.settings.providers.gemini.enabled = enabled,
                            ProviderId::Custom(_) => {}
                        }
                        app.save_settings();
                    }
                });
            });

            // Key label row with the stored (masked) key at right.
            ui.add_space(theme::S12);
            ui.horizontal(|ui| {
                section_label(ui, "API key");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if status.configured {
                        let full = format!("Stored: {}", status.masked);
                        let font = theme::mono(10.5);
                        let w = (ui.available_width() - 4.0).max(20.0);
                        let shown = ellipsize(ui, &full, &font, w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(shown).font(font).color(theme::TEXT_SECONDARY),
                            )
                            .selectable(false)
                            .wrap(),
                        );
                    }
                });
            });
            ui.add_space(theme::S4);

            // Key well + Show/Hide beside it.
            ui.horizontal(|ui| {
                let show = app
                    .ui
                    .providers
                    .show_key
                    .get(&key)
                    .copied()
                    .unwrap_or(false);
                let well_w = (ui.available_width() - 64.0).max(120.0);
                let input = app.ui.providers.key_inputs.entry(key.clone()).or_default();
                well_input(
                    ui,
                    &format!("key-{key}"),
                    input,
                    if provider == ProviderId::Groq {
                        "gsk_…"
                    } else {
                        "AIza…"
                    },
                    well_w,
                    !show,
                    true,
                );
                if ghost_button(ui, if show { "Hide" } else { "Show" }).clicked() {
                    let entry = app
                        .ui
                        .providers
                        .show_key
                        .entry(key.clone())
                        .or_insert(false);
                    *entry = !*entry;
                }
            });

            // Save / Remove under the key they act on.
            ui.add_space(theme::S8);
            ui.horizontal(|ui| {
                let value = app
                    .ui
                    .providers
                    .key_inputs
                    .get(&key)
                    .cloned()
                    .unwrap_or_default();
                let save_enabled = !value.trim().is_empty();
                if secondary_action(ui, "Save key", save_enabled).clicked() {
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
                if status.configured && ghost_button(ui, "Remove key").clicked() {
                    let mut updated = app.secrets_store.load();
                    updated.set_key(provider.clone(), None);
                    app.save_secrets(&updated);
                    app.ui.providers.key_message = Some(format!("{title} key removed."));
                }
            });
            if let Some(message) = &app.ui.providers.key_message {
                ui.add_space(theme::S4);
                label(ui, message.as_str(), 11.5, theme::TEXT_SECONDARY, false);
            }

            // Endpoint and models below the key, saved together.
            ui.add_space(theme::S12);
            hairline(ui);
            ui.add_space(theme::S12);
            let field_w = ui.available_width();
            let mut base = base_url;
            if labeled_text(ui, "Base URL", &mut base, "https://…", field_w).changed() {
                match provider {
                    ProviderId::Groq => app.settings.providers.groq.base_url = base,
                    ProviderId::Gemini => app.settings.providers.gemini.base_url = base,
                    ProviderId::Custom(_) => {}
                }
            }
            ui.add_space(theme::S8);
            let mut speech = speech_model;
            if labeled_text(
                ui,
                "Fallback speech model",
                &mut speech,
                "model id",
                field_w,
            )
            .changed()
            {
                match provider {
                    ProviderId::Groq => app.settings.providers.groq.default_speech_model = speech,
                    ProviderId::Gemini => {
                        app.settings.providers.gemini.default_speech_model = speech;
                    }
                    ProviderId::Custom(_) => {}
                }
            }
            ui.add_space(theme::S8);
            let mut llm = llm_model;
            if labeled_text(ui, "Text model", &mut llm, "model id", field_w).changed() {
                match provider {
                    ProviderId::Groq => app.settings.providers.groq.default_llm_model = llm,
                    ProviderId::Gemini => app.settings.providers.gemini.default_llm_model = llm,
                    ProviderId::Custom(_) => {}
                }
            }
            ui.add_space(theme::S12);
            if secondary_button(ui, "Save endpoint & models").clicked() {
                app.save_settings();
                app.ui.providers.key_message = Some("Provider settings saved.".into());
            }

            if let Some(models) = app.ui.providers.remote_models.get(&key).cloned() {
                ui.add_space(theme::S12);
                hairline(ui);
                ui.add_space(theme::S12);
                label(
                    ui,
                    format!("Live models visible to this key ({})", models.len()),
                    11.5,
                    theme::TEXT_SECONDARY,
                    false,
                );
                ui.add_space(theme::S4);
                ui.horizontal_wrapped(|ui| {
                    for model in models.iter().filter(|m| m.kind == "speech").take(8) {
                        let key_full = format!("{}/{}", provider.as_str(), model.id);
                        let selected = app.settings.general.speech_model == key_full;
                        if chip_button(ui, &model.display_name, selected).clicked() && !selected {
                            app.settings.general.speech_model = key_full;
                            app.model_switched = false;
                            app.save_settings();
                        }
                    }
                });
            } else {
                ui.add_space(theme::S8);
                label(
                    ui,
                    "Press Refresh live model lists to see what this key can call.",
                    11.0,
                    theme::TEXT_SECONDARY,
                    false,
                );
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Local primitives (theme-token only)

/// Secondary button with a disabled state; matches [`secondary_button`] when
/// enabled and dims to a non-clickable surface when not.
fn secondary_action(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    // Graphite hardware key (secondary action).
    let size = 10.5;
    let galley = super::super::hardware::typography::engraved_galley(
        ui.painter(),
        text,
        size,
        super::super::hardware::tokens::GRAPHITE_LABEL,
    );
    let width = (galley.size().x + 28.0)
        .max(64.0)
        .min(ui.available_width().max(64.0));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), sense);
    if enabled {
        if response.clicked() {
            response.request_focus();
        }
        if response.hovered() || response.clicked() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    if ui.is_rect_visible(rect) {
        let state = super::super::hardware::key::KeyState {
            hovered: enabled && response.hovered(),
            pressed: enabled && response.is_pointer_button_down_on(),
            enabled,
            focused: response.has_focus(),
        };
        super::super::hardware::key::paint_key(
            ui.ctx(),
            ui.painter(),
            rect,
            super::super::hardware::key::KeyTone::Graphite,
            state,
            text,
        );
    }
    response
}

/// Pill chip (sort chip, live-model chip). Neutral when active: never orange.
fn chip_button(ui: &mut Ui, text: &str, active: bool) -> Response {
    hardware_chip(ui, text, active)
}

/// Recessed `BG_WELL` text input without a built-in label (the caller draws a
/// visible label aligned beside or above it). Clamps `width` to the column.
fn well_input(
    ui: &mut Ui,
    salt: &str,
    value: &mut String,
    hint: &str,
    width: f32,
    masked: bool,
    mono: bool,
) -> Response {
    let width = width.min(ui.available_width()).max(80.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let id = ui.make_persistent_id(("well", salt));
    let hovered = ui.rect_contains_pointer(rect);
    let focused = ui.memory(|m| m.has_focus(id));
    let content = theme::well_in(
        ui.ctx(),
        ui.painter(),
        rect,
        theme::RADIUS_CONTROL,
        hovered,
        focused,
    );
    let mut edit = egui::TextEdit::singleline(value)
        .id(id)
        .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
        .frame(false)
        .text_color(theme::TEXT_PRIMARY)
        .desired_width(content.width())
        .font(if mono {
            theme::mono(12.5)
        } else {
            theme::sans(13.0)
        });
    if masked {
        edit = edit.password(true);
    }
    ui.put(content, edit)
}

/// Quiet outlined capability tag: 1px border, secondary ink, no fill.
fn tag(ui: &mut Ui, text: &str) {
    // Engraved micro plate: 1px hairline, uppercase label, radius.xs (4).
    let galley = super::super::hardware::typography::engraved_galley(
        ui.painter(),
        text,
        8.5,
        theme::TEXT_SECONDARY,
    );
    let w = galley.size().x + 12.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS_XS),
            Stroke::new(theme::HAIRLINE, theme::BORDER_STRONG),
            egui::StrokeKind::Inside,
        );
        let pos = rect.center() - galley.size() * 0.5;
        painter.galley(pos, galley, theme::TEXT_SECONDARY);
    }
}

/// Mono index badge for the fallback chain rail.
fn index_badge(ui: &mut Ui, n: usize) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(24.0, 18.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(theme::RADIUS_XS),
            super::super::hardware::tokens::ALU_RECESS,
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS_XS),
            Stroke::new(theme::HAIRLINE, theme::BORDER_SUBTLE),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{n:02}"),
            theme::mono(10.0),
            theme::TEXT_SECONDARY,
        );
    }
}
