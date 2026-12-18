//! Application state, event handling and platform wiring for Berlivo.
//! All UI drawing lives in the child `ui` module.

mod ui;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::time::{Duration, Instant};

use berlivo_core::autostart;
use berlivo_core::harness::{Harness, ModelSelection};
use berlivo_core::history::{load_pruned, HistoryEntry, HistoryStore};
use berlivo_core::meetings::{
    close_chapters, export_markdown, finish_transcription, heuristic_chapters,
    segments_from_provider, to_markdown, Meeting, MeetingStatus, MeetingStore, TranscriptSnapshot,
};
use berlivo_core::paths::AppPaths;
use berlivo_core::postprocess::{self, ProcessOptions};
use berlivo_core::provider::{
    catalog_model, now_ms, ProviderId, QuotaSnapshot, RemoteModel, SttRequest, TranscriptionMode,
};
use berlivo_core::secrets::{SecretStore, Secrets};
use berlivo_core::settings::{DictationMode, Settings, ShortcutMode, SummariesMode};
use berlivo_core::updates::{self, StagedUpdate, UpdateInfo};
use berlivo_core::{vocab, VERSION};
use eframe::egui;
use serde_json::{json, Value};

use crate::api::{self, LocalApiInfo};
use crate::audio_capture::{MicRecorder, RecordedAudio};
use crate::engine::{self, DictationDone, DictationJob, MeetingFinished, PasteMode, WorkerEvent};
use crate::hotkeys::{self, HookConfig};
use crate::messages::{AppCommand, HotkeyAction, HotkeyKind, TrayAction};
use crate::platform::{self, ForegroundInfo, PasteOptions};
use crate::tray::{self, TrayHandle};

/// Sidebar panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Dictate,
    History,
    Vocabulary,
    Modes,
    Meetings,
    Capture,
    Models,
    Labs,
    Settings,
    About,
}

/// Dictation engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineState {
    Idle,
    Recording,
    Transcribing,
}

/// What the shortcut recorder is capturing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    Dictation,
    PasteLast,
    Cancel,
    Raw,
    Second,
    Terminal,
    ModelSwitch,
    Meeting,
    Capture,
}

/// UI state for the Models & APIs pane.
#[derive(Clone, Debug, Default)]
pub struct ProvidersUi {
    pub key_inputs: HashMap<String, String>,
    pub show_key: HashMap<String, bool>,
    pub remote_models: HashMap<String, Vec<RemoteModel>>,
    pub refreshing: bool,
    pub message: Option<String>,
    pub key_message: Option<String>,
}

/// UI state for the updates card.
#[derive(Clone, Debug, Default)]
pub struct UpdateUi {
    pub checking: bool,
    pub info: Option<UpdateInfo>,
    pub error: Option<String>,
    pub downloading: bool,
    pub progress: (u64, u64, String),
    pub staged: Option<StagedUpdate>,
    pub installing: bool,
}

/// Editable buffers for the currently selected Output mode.
#[derive(Clone, Debug, Default)]
pub struct ModeEditor {
    pub index: Option<usize>,
    pub name: String,
    pub apps: String,
    pub hosts: String,
    pub replacements: String,
    pub prompt: String,
    pub model: String,
    pub rewrite_enabled: bool,
    pub skip_under: u32,
    pub transformations: Vec<String>,
    pub neutral_voice: bool,
    pub prompt_rewrite: bool,
    pub test_input: String,
    pub test_output: String,
    pub dirty: bool,
}

/// All transient UI-only state.
#[derive(Clone, Debug)]
pub struct UiState {
    pub pane: Pane,
    pub capture_target: Option<CaptureTarget>,
    pub toast: Option<(String, Instant)>,
    pub scratchpad: String,
    pub raw_next: bool,
    pub history_search: String,
    pub history_show_raw: bool,
    pub history_oldest_first: bool,
    pub selected_history: Option<u64>,
    pub history_show_stats: bool,
    pub history_rewrite: Option<String>,
    pub last_show_raw: bool,
    pub confirm_clear_history: bool,
    pub confirm_delete_meeting: Option<String>,
    pub launch_at_login: bool,
    pub vocab_term: String,
    pub vocab_sounds: String,
    pub vocab_msg: Option<String>,
    pub modes_selected: Option<usize>,
    pub mode_editor: ModeEditor,
    pub new_mode_name: String,
    pub meeting_selected: Option<String>,
    pub meeting_search: String,
    pub meeting_tag_input: String,
    pub meeting_retranscribe_lang: String,
    pub meeting_msg: Option<String>,
    pub screenshot_latest: Option<String>,
    pub capture_msg: Option<String>,
    pub providers: ProvidersUi,
    pub quota_snapshots: Vec<QuotaSnapshot>,
    pub quota_detail: Vec<berlivo_core::harness::QuotaReport>,
    pub lab_search: String,
    pub labs_show_na: bool,
    pub lab_category: Option<String>,
    pub update: UpdateUi,
    pub onboarding_step: Option<usize>,
    pub settings_mic_list: Vec<String>,
    pub settings_mic_default: Option<String>,
    pub history_retranscribing: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            pane: Pane::Dictate,
            capture_target: None,
            toast: None,
            scratchpad: String::new(),
            raw_next: false,
            history_search: String::new(),
            history_show_raw: false,
            history_oldest_first: false,
            selected_history: None,
            history_show_stats: false,
            history_rewrite: None,
            last_show_raw: false,
            confirm_clear_history: false,
            confirm_delete_meeting: None,
            launch_at_login: autostart::is_enabled(),
            vocab_term: String::new(),
            vocab_sounds: String::new(),
            vocab_msg: None,
            modes_selected: None,
            mode_editor: ModeEditor::default(),
            new_mode_name: String::new(),
            meeting_selected: None,
            meeting_search: String::new(),
            meeting_tag_input: String::new(),
            meeting_retranscribe_lang: String::new(),
            meeting_msg: None,
            screenshot_latest: None,
            capture_msg: None,
            providers: ProvidersUi::default(),
            quota_snapshots: Vec::new(),
            quota_detail: Vec::new(),
            lab_search: String::new(),
            labs_show_na: false,
            lab_category: None,
            update: UpdateUi::default(),
            onboarding_step: None,
            settings_mic_list: Vec::new(),
            settings_mic_default: None,
            history_retranscribing: false,
        }
    }
}

/// Runtime metadata for the dictation currently recording.
#[derive(Clone, Debug)]
pub struct RecordingMeta {
    pub raw_mode: bool,
    pub paste_mode: PasteMode,
    pub target: ForegroundInfo,
    pub scratchpad: bool,
    pub locked: bool,
    pub from_toggle: bool,
    pub print_only: bool,
    pub language_override: Option<String>,
    pub model_override: Option<String>,
    pub started_ms: i64,
    pub browser_host: Option<String>,
    pub reply: Option<SyncSender<Result<Value, String>>>,
    pub active_source: HotkeyAction,
}

/// Last finished dictation shown in the Dictate pane.
#[derive(Clone, Debug, Default)]
pub struct LastResult {
    pub history_id: u64,
    pub raw_text: String,
    pub final_text: String,
    pub provider: String,
    pub model: String,
    pub latency_ms: u64,
    pub duration_ms: u64,
    pub mode: String,
    pub ai_error: Option<String>,
    pub rewrite_used: bool,
    pub cleanup_used: bool,
    pub application: String,
    pub pasted: bool,
}

/// The desktop application.
pub struct BerlivoApp {
    pub paths: AppPaths,
    pub settings: Settings,
    pub secrets_store: SecretStore,
    pub harness: Harness,
    pub history: HistoryStore,
    pub meetings: MeetingStore,
    pub ui: UiState,
    pub dark: bool,
    theme_initialized: bool,
    pub cmd_rx: Receiver<AppCommand>,
    pub worker_rx: Receiver<WorkerEvent>,
    pub worker_tx: Sender<WorkerEvent>,
    hook_cfg: Sender<HookConfig>,
    pub state: EngineState,
    pub recorder: Option<MicRecorder>,
    /// Developer self-test audio substituted for the microphone.
    dev_audio: Option<RecordedAudio>,
    pub rec_started: Option<Instant>,
    pub rec_meta: Option<RecordingMeta>,
    pub busy_label: String,
    pub last_result: Option<LastResult>,
    pub last_error: Option<String>,
    pub live_words: String,
    live_inflight: bool,
    live_seq: u64,
    live_last_spawn: Instant,
    pub level: f32,
    pub meeting_recorder: Option<MicRecorder>,
    pub active_meeting: Option<Meeting>,
    pub meeting_started: Option<Instant>,
    pub meeting_transcribing: Option<String>,
    pub meeting_level: f32,
    pub model_switched: bool,
    pub window_hidden: bool,
    pub quitting: bool,
    pub api_info: Option<LocalApiInfo>,
    _tray: Option<TrayHandle>,
    _single_instance: Option<()>,
    pub recent_events: Vec<(i64, String, String)>,
    hud_geometry: Option<(f32, f32, f32, f32)>,
}

impl BerlivoApp {
    /// Build the app, load data and start the hook, tray and local API.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: AppPaths,
        hidden: bool,
    ) -> anyhow::Result<Self> {
        paths.ensure_dirs()?;
        let settings = Settings::load(&paths).unwrap_or_default();
        let secrets_store = SecretStore::new(paths.secrets_file.clone());
        let harness = Harness::new(
            settings.harness_policy(),
            secrets_store.load(),
            Some(paths.quota_file.clone()),
        );
        let history = load_pruned(
            &paths,
            settings.history.retention,
            settings.history.max_entries,
            settings.history.max_bytes,
        );
        let meetings_dir = settings.meetings_dir(&paths);
        let meetings = MeetingStore::load(&meetings_dir);
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
        let (worker_tx, worker_rx) = std::sync::mpsc::channel();
        let bindings = hotkeys::default_bindings(&settings);
        let (hook_cfg, _hook_handle) = hotkeys::spawn_hook(
            cmd_tx.clone(),
            bindings,
            settings.general.double_tap_lock,
            settings.labs.hold_through_keys,
        );
        let tray = tray::start_tray(cmd_tx.clone());
        let api_info = if settings.local_api.enabled {
            api::start_api(cmd_tx.clone(), &paths).unwrap_or(None)
        } else {
            None
        };
        let quota_snapshots = harness.all_snapshots();
        let onboarding_step = if settings.general.onboarding_complete {
            None
        } else {
            Some(0)
        };
        let ui = UiState {
            onboarding_step,
            quota_snapshots,
            ..Default::default()
        };
        if !settings.labs.new_settings_window {
            // Berlivo always uses the flat grouped settings layout; the lab is
            // kept as a parity toggle.
        }
        let mut app = Self {
            paths,
            settings,
            secrets_store,
            harness,
            history,
            meetings,
            ui,
            dark: true,
            theme_initialized: false,
            cmd_rx,
            worker_rx,
            worker_tx,
            hook_cfg,
            state: EngineState::Idle,
            recorder: None,
            dev_audio: None,
            rec_started: None,
            rec_meta: None,
            busy_label: String::new(),
            last_result: None,
            last_error: None,
            live_words: String::new(),
            live_inflight: false,
            live_seq: 0,
            live_last_spawn: Instant::now() - Duration::from_secs(10),
            level: 0.0,
            meeting_recorder: None,
            active_meeting: None,
            meeting_started: None,
            meeting_transcribing: None,
            meeting_level: 0.0,
            model_switched: false,
            window_hidden: hidden,
            quitting: false,
            api_info,
            _tray: tray,
            _single_instance: None,
            recent_events: Vec::new(),
            hud_geometry: platform::work_area_logical(),
        };
        app.ui.selected_history = app.history.entries.first().map(|e| e.id);
        app.ui.meeting_selected = app.meetings.meetings.first().map(|m| m.id.clone());
        app.sync_mics();
        app.sync_mode_editor();
        if std::env::var("BERLIVO_SKIP_ONBOARDING").is_ok() {
            app.ui.onboarding_step = None;
        }
        if let Ok(pane) = std::env::var("BERLIVO_START_PANE") {
            app.ui.pane = match pane.trim().to_ascii_lowercase().as_str() {
                "history" => Pane::History,
                "vocabulary" => Pane::Vocabulary,
                "modes" => Pane::Modes,
                "meetings" => Pane::Meetings,
                "capture" => Pane::Capture,
                "models" => Pane::Models,
                "labs" => Pane::Labs,
                "settings" => Pane::Settings,
                "about" => Pane::About,
                _ => Pane::Dictate,
            };
        }
        app.apply_theme(&cc.egui_ctx, true);
        if app.settings.updates.check_on_start {
            app.spawn_update_check();
        }
        app.log_event("app", "started");
        Ok(app)
    }

    fn sync_mics(&mut self) {
        self.ui.settings_mic_list = crate::audio_capture::input_devices();
        self.ui.settings_mic_default = crate::audio_capture::default_input_device();
    }

    pub fn log_event(&mut self, kind: &str, message: &str) {
        let stamp = now_ms();
        self.recent_events
            .push((stamp, kind.to_owned(), message.to_owned()));
        if self.recent_events.len() > 200 {
            self.recent_events.remove(0);
        }
        let line = json!({"ts": stamp, "event": kind, "message": message});
        let _ = std::fs::create_dir_all(&self.paths.logs_dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.paths.logs_dir.join("berlivo.ndjson"))
        {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.ui.toast = Some((message.into(), Instant::now()));
    }

    pub fn reload_settings(&mut self) {
        if let Ok(settings) = Settings::load(&self.paths) {
            self.settings = settings;
        }
        self.reload_runtime();
        self.sync_mode_editor();
        self.log_event("settings", "reloaded settings");
    }

    fn reload_runtime(&mut self) {
        self.harness = Harness::new(
            self.settings.harness_policy(),
            self.secrets_store.load(),
            Some(self.paths.quota_file.clone()),
        );
        self.history = load_pruned(
            &self.paths,
            self.settings.history.retention,
            self.settings.history.max_entries,
            self.settings.history.max_bytes,
        );
        let dir = self.settings.meetings_dir(&self.paths);
        self.meetings = MeetingStore::load(&dir);
        self.ui.quota_snapshots = self.harness.all_snapshots();
        let _ = self
            .hook_cfg
            .send(HookConfig::Bindings(hotkeys::default_bindings(
                &self.settings,
            )));
        let _ = self.hook_cfg.send(HookConfig::DoubleTapLock(
            self.settings.general.double_tap_lock,
        ));
        let _ = self.hook_cfg.send(HookConfig::HoldThroughKeys(
            self.settings.labs.hold_through_keys,
        ));
    }

    pub fn save_settings(&mut self) {
        if let Err(error) = self.settings.save(&self.paths) {
            self.toast(format!("Could not save settings: {error}"));
        }
        let _ = self
            .hook_cfg
            .send(HookConfig::Bindings(hotkeys::default_bindings(
                &self.settings,
            )));
        let _ = self.hook_cfg.send(HookConfig::DoubleTapLock(
            self.settings.general.double_tap_lock,
        ));
        let _ = self.hook_cfg.send(HookConfig::HoldThroughKeys(
            self.settings.labs.hold_through_keys,
        ));
        self.harness.set_policy(self.settings.harness_policy());
    }

    pub fn save_secrets(&mut self, secrets: &Secrets) {
        match self.secrets_store.save(secrets) {
            Ok(()) => {
                self.harness.set_secrets(secrets.clone());
                self.toast("API keys saved (DPAPI-encrypted, current user only).");
            }
            Err(error) => self.toast(format!("Could not save keys: {error}")),
        }
        self.log_event("secrets", "updated keys");
    }

    pub fn effective_model(&self) -> ModelSelection {
        if self.model_switched {
            if let Some(other) = &self.settings.general.model_switch_other {
                if let Some(sel) = berlivo_core::settings::parse_model_key(&other.model) {
                    return sel;
                }
            }
        }
        self.settings.model_selection()
    }

    pub fn effective_language(&self) -> String {
        if self.model_switched {
            if let Some(other) = &self.settings.general.model_switch_other {
                if !other.language.trim().is_empty() {
                    return other.language.clone();
                }
            }
        }
        self.settings.general.language.clone()
    }

    pub fn effective_policy(&self) -> berlivo_core::harness::HarnessPolicy {
        let mut policy = self.settings.harness_policy();
        policy.selected = self.effective_model();
        policy
    }

    // ------------------------------------------------------------------
    // Theme

    pub fn apply_theme(&mut self, ctx: &egui::Context, force: bool) {
        let system_dark = ctx.input(|i| {
            i.raw
                .system_theme
                .map(|t| t == egui::Theme::Dark)
                .unwrap_or(true)
        });
        let chosen = if self.settings.labs.appearance {
            match self.settings.labs.appearance_theme.as_str() {
                "light" => false,
                "dark" => true,
                _ => system_dark,
            }
        } else {
            match self.settings.general.theme {
                berlivo_core::settings::ThemeChoice::Dark => true,
                berlivo_core::settings::ThemeChoice::Light => false,
                berlivo_core::settings::ThemeChoice::System => system_dark,
            }
        };
        if force || !self.theme_initialized || self.dark != chosen {
            self.dark = chosen;
            self.theme_initialized = true;
            ui::apply_style(ctx, self.dark);
        }
    }

    // ------------------------------------------------------------------
    // Frame hooks

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window(ctx);
        }
    }

    pub fn show_window(&mut self, ctx: &egui::Context) {
        self.window_hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    pub fn hide_window(&mut self, ctx: &egui::Context) {
        self.window_hidden = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn tick_live_text(&mut self) {
        if self.state == EngineState::Recording {
            let elapsed = self.rec_started.map(|t| t.elapsed()).unwrap_or_default();
            let cadence = if self.settings.labs.faster_live_text {
                1.6
            } else {
                2.8
            };
            let wants_live = self.settings.labs.live_text
                || self.settings.labs.faster_live_text
                || self.settings.labs.stop_phrase;
            if wants_live
                && !self.live_inflight
                && elapsed > Duration::from_millis(1500)
                && self.live_last_spawn.elapsed().as_secs_f32() >= cadence
            {
                if let Some(recorder) = &self.recorder {
                    let snapshot = recorder.snapshot();
                    let duration_ms = snapshot.duration_ms();
                    if duration_ms >= 1400 {
                        self.live_inflight = true;
                        self.live_seq += 1;
                        self.live_last_spawn = Instant::now();
                        let seq = self.live_seq;
                        let settings = self.settings.clone();
                        let secrets = self.secrets_store.load();
                        let language = self
                            .rec_meta
                            .as_ref()
                            .and_then(|m| m.language_override.clone())
                            .or_else(|| Some(self.settings.general.language.clone()));
                        let vocabulary: Vec<String> = self
                            .settings
                            .vocabulary
                            .iter()
                            .map(|v| v.term.clone())
                            .collect();
                        let tx = self.worker_tx.clone();
                        let quota = self.paths.quota_file.clone();
                        std::thread::spawn(move || {
                            engine::run_live_chunk(
                                seq, snapshot, settings, secrets, language, vocabulary, quota, tx,
                            );
                        });
                    }
                }
            }
        } else {
            self.live_inflight = false;
        }
    }

    fn sync_capture_hotkey(&mut self) {
        let _ = self
            .hook_cfg
            .send(HookConfig::Bindings(hotkeys::default_bindings(
                &self.settings,
            )));
    }

    fn handle_commands(&mut self, ctx: &egui::Context) {
        while let Ok(command) = self.cmd_rx.try_recv() {
            match command {
                AppCommand::Hotkey(action, kind) => self.handle_hotkey(ctx, action, kind),
                AppCommand::Tray(action) => self.handle_tray(ctx, action),
                AppCommand::Api {
                    method,
                    path,
                    query,
                    body,
                    reply,
                } => self.handle_api(ctx, &method, &path, query.as_deref(), body, reply),
            }
        }
    }

    fn handle_worker_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.worker_rx.try_recv() {
            match event {
                WorkerEvent::DictationFinished(done) => self.handle_dictation_done(*done),
                WorkerEvent::LiveText { seq, text, error } => {
                    self.live_inflight = false;
                    if seq == self.live_seq {
                        if let Some(_error) = error {
                            if !text.is_empty() {
                                self.live_words = text.clone();
                            }
                        } else {
                            self.live_words = text.clone();
                        }
                        if self.state == EngineState::Recording && self.settings.labs.stop_phrase {
                            let (_, found) = engine::strip_stop_phrase(
                                &text,
                                &self.settings.labs.stop_phrase_text,
                            );
                            if found {
                                self.log_event("dictation", "stop phrase heard");
                                let _ = self.stop_recording(false, true);
                            }
                        }
                    }
                }
                WorkerEvent::MeetingFinished(finished) => self.handle_meeting_finished(*finished),
                WorkerEvent::UpdateProgress { done, total, asset } => {
                    self.ui.update.progress = (done, total, asset);
                }
                WorkerEvent::UpdateStaged(result) => {
                    self.ui.update.downloading = false;
                    match result {
                        Ok(staged) => {
                            self.ui.update.staged = Some(staged);
                            self.ui.update.error = None;
                            self.ui.update.installing = true;
                            self.install_and_restart(ctx);
                        }
                        Err(error) => {
                            self.ui.update.error = Some(error);
                        }
                    }
                }
                WorkerEvent::UpdateChecked(result) => {
                    self.ui.update.checking = false;
                    match result {
                        Ok(info) => {
                            if info.update_available {
                                self.log_event(
                                    "update",
                                    &format!("available {}", info.latest_version),
                                );
                            }
                            self.ui.update.info = Some(info);
                            self.ui.update.error = None;
                        }
                        Err(error) => {
                            self.ui.update.error = Some(error);
                        }
                    }
                }
                WorkerEvent::QuotaRefreshed(reports) => {
                    self.ui.providers.refreshing = false;
                    self.harness = Harness::new(
                        self.settings.harness_policy(),
                        self.secrets_store.load(),
                        Some(self.paths.quota_file.clone()),
                    );
                    self.ui.quota_snapshots = self.harness.all_snapshots();
                    self.ui.quota_detail = reports;
                }
                WorkerEvent::ModelsRefreshed(list) => {
                    self.ui.providers.refreshing = false;
                    let mut summary = String::new();
                    for (provider, result) in list {
                        match result {
                            Ok(count) => {
                                summary.push_str(&format!("{provider}: {count} models visible. "))
                            }
                            Err(error) => summary.push_str(&format!("{provider}: {error}. ")),
                        }
                    }
                    self.ui.providers.message = Some(summary.trim().to_owned());
                }
                WorkerEvent::CaptureDone(result) => match result {
                    Ok(path) => {
                        let text = path.to_string_lossy().into_owned();
                        self.ui.screenshot_latest = Some(text.clone());
                        self.ui.capture_msg = Some(format!("Saved screenshot to {text}"));
                        self.toast("Screenshot saved and copied.");
                    }
                    Err(error) => {
                        self.ui.capture_msg = Some(format!("Screenshot failed: {error}"));
                    }
                },
                WorkerEvent::MeetingRetranscribed(result) => {
                    self.ui.history_retranscribing = false;
                    match result {
                        Ok(id) => {
                            let dir = self.settings.meetings_dir(&self.paths);
                            self.meetings = MeetingStore::load(&dir);
                            self.ui.meeting_msg = Some(format!(
                                "Re-transcribed {id}. Previous transcript kept for restore."
                            ));
                        }
                        Err(error) => {
                            self.ui.meeting_msg = Some(format!("Re-transcribe failed: {error}"))
                        }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Hotkeys and tray

    fn handle_tray(&mut self, ctx: &egui::Context, action: TrayAction) {
        match action {
            TrayAction::Show => self.show_window(ctx),
            TrayAction::ToggleDictation => {
                if self.state == EngineState::Recording {
                    let _ = self.stop_recording(false, false);
                } else if self.state == EngineState::Idle {
                    let _ = self.start_recording(
                        false,
                        true,
                        true,
                        None,
                        None,
                        None,
                        None,
                        HotkeyAction::Main,
                    );
                }
            }
            TrayAction::PasteLast => {
                let _ = self.paste_last();
            }
            TrayAction::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn handle_hotkey(&mut self, _ctx: &egui::Context, action: HotkeyAction, kind: HotkeyKind) {
        match action {
            HotkeyAction::Main | HotkeyAction::Second => {
                self.handle_dictation_shortcut(action, false, kind)
            }
            HotkeyAction::Raw => self.handle_dictation_shortcut(action, true, kind),
            HotkeyAction::TerminalPaste => self.handle_dictation_shortcut(action, false, kind),
            HotkeyAction::PasteLast => {
                if kind == HotkeyKind::Pressed {
                    let _ = self.paste_last();
                }
            }
            HotkeyAction::Cancel => {
                if kind == HotkeyKind::Pressed && self.state == EngineState::Recording {
                    let meta = self.rec_meta.clone();
                    if let Some(meta) = meta {
                        let cancellable =
                            matches!(self.settings.general.shortcut_mode, ShortcutMode::Toggle)
                                || meta.locked
                                || self.settings.labs.cancel_any_mode;
                        if cancellable {
                            let _ = self.stop_recording(true, false);
                        }
                    }
                }
            }
            HotkeyAction::ModelSwitch => {
                if kind == HotkeyKind::Pressed {
                    if self.settings.general.model_switch_other.is_some() {
                        self.model_switched = !self.model_switched;
                        let selection = self.effective_model();
                        self.log_event("model", &format!("switched to {}", selection.key()));
                        self.toast(format!(
                            "Model switched to {} ({})",
                            selection.model,
                            self.effective_language()
                        ));
                    } else {
                        self.toast("Set Labs › Model switch shortcut's alternate model first.");
                    }
                }
            }
            HotkeyAction::Meeting => {
                if kind == HotkeyKind::Pressed {
                    if self.active_meeting.is_some() || self.meeting_recorder.is_some() {
                        let _ = self.stop_meeting_recording();
                    } else {
                        let _ = self.start_meeting_recording();
                    }
                }
            }
            HotkeyAction::Capture => {
                if kind == HotkeyKind::Pressed && self.settings.capture.enabled {
                    self.take_screenshot();
                }
            }
        }
    }

    fn handle_dictation_shortcut(&mut self, action: HotkeyAction, raw: bool, kind: HotkeyKind) {
        let toggle_mode = matches!(self.settings.general.shortcut_mode, ShortcutMode::Toggle);
        let terminal =
            action == HotkeyAction::TerminalPaste || self.settings.general.paste_with_shift;
        match kind {
            HotkeyKind::Pressed => {
                if self.state == EngineState::Recording {
                    let locked = self.rec_meta.as_ref().map(|m| m.locked).unwrap_or(false);
                    if toggle_mode || locked {
                        let _ = self.stop_recording(false, false);
                    }
                    // Holding an unlocked hold shortcut: ignore repeat press.
                } else if self.state == EngineState::Idle {
                    let paste_mode = if terminal {
                        Some(PasteMode::Terminal)
                    } else {
                        None
                    };
                    let _ = self.start_recording(
                        raw,
                        toggle_mode,
                        false,
                        paste_mode,
                        None,
                        None,
                        None,
                        action,
                    );
                }
            }
            HotkeyKind::Released => {
                if self.state == EngineState::Recording {
                    let stop = self.rec_meta.as_ref().is_some_and(|m| {
                        !m.locked && !m.from_toggle && m.active_source == action
                            || (!m.locked
                                && matches!(action, HotkeyAction::Main | HotkeyAction::Second)
                                && !m.from_toggle)
                    });
                    if stop {
                        let _ = self.stop_recording(false, false);
                    }
                }
            }
            HotkeyKind::DoubleTap => {
                if self.state == EngineState::Recording {
                    if let Some(meta) = &mut self.rec_meta {
                        meta.locked = true;
                        self.toast(
                            "Hands-free: press the shortcut again or click Stop when finished.",
                        );
                    }
                } else if self.state == EngineState::Idle {
                    let _ = self.start_recording(raw, false, true, None, None, None, None, action);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Dictation start / stop / finish

    /// Start a dictation. `locked` records hands-free until stopped.
    #[allow(clippy::too_many_arguments)]
    pub fn start_recording(
        &mut self,
        raw: bool,
        locked: bool,
        from_toggle: bool,
        paste_mode_override: Option<PasteMode>,
        language_override: Option<String>,
        model_override: Option<String>,
        reply: Option<SyncSender<Result<Value, String>>>,
        source: HotkeyAction,
    ) -> Result<(), String> {
        if self.state != EngineState::Idle {
            return Err("already recording or transcribing".into());
        }
        let target = platform::foreground_window();
        let scratchpad = target.is_self;
        let print_only = false;
        let paste_mode = if let Some(mode) = paste_mode_override {
            mode
        } else if self.settings.labs.copy_only {
            PasteMode::CopyOnly
        } else if scratchpad {
            PasteMode::NoPaste
        } else if self.settings.general.paste_with_shift {
            PasteMode::Terminal
        } else {
            PasteMode::Normal
        };
        if let Ok(path) = std::env::var("BERLIVO_DEV_WAV") {
            // Developer end-to-end test: feed a WAV file in place of the mic.
            let wav = berlivo_core::audio::file_to_wav_16k(std::path::Path::new(&path))
                .map_err(|e| e.to_string())?;
            let recorded = engine::wav_to_recorded(&wav).map_err(|e| e.to_string())?;
            self.dev_audio = Some(recorded);
            self.recorder = None;
        } else {
            let recorder = match MicRecorder::start(
                self.settings.audio.microphone.as_deref(),
                self.settings.audio.avoid_bluetooth_microphone,
            ) {
                Ok(recorder) => recorder,
                Err(error) => {
                    self.last_error = Some(format!("microphone: {error}"));
                    platform::play_tone(
                        platform::Tone::Error,
                        &self.settings.audio.sound_theme,
                        self.settings.audio.sound_effect_volume,
                    );
                    return Err(format!("microphone: {error}"));
                }
            };
            if self.settings.audio.microphone.is_none() {
                let name = recorder.device_name.clone();
                self.log_event("audio", &format!("recording on {name}"));
            }
            self.recorder = Some(recorder);
        }
        self.rec_started = Some(Instant::now());
        self.rec_meta = Some(RecordingMeta {
            raw_mode: raw,
            paste_mode,
            target,
            scratchpad,
            locked,
            from_toggle,
            print_only,
            language_override,
            model_override,
            started_ms: now_ms(),
            browser_host: None,
            reply,
            active_source: source,
        });
        self.state = EngineState::Recording;
        self.last_error = None;
        self.live_words.clear();
        self.live_inflight = false;
        hotkeys::set_recording_active(true);
        platform::play_tone(
            platform::Tone::Start,
            &self.settings.audio.sound_theme,
            self.settings.audio.sound_effect_volume,
        );
        self.log_event(
            "dictation",
            if raw { "recording (raw)" } else { "recording" },
        );
        Ok(())
    }

    /// Stop (or cancel) the active dictation. Returns Err when nothing records.
    pub fn stop_recording(&mut self, cancel: bool, auto: bool) -> Result<(), String> {
        if self.state != EngineState::Recording {
            return Err("not recording".into());
        }
        let Some(meta) = self.rec_meta.take() else {
            return Err("recording metadata missing".into());
        };
        let started = self.rec_started.take();
        let audio = if let Some(audio) = self.dev_audio.take() {
            audio
        } else if let Some(recorder) = self.recorder.take() {
            recorder.stop()
        } else {
            return Err("recorder missing".into());
        };
        let duration_ms = audio.duration_ms();
        hotkeys::set_recording_active(false);
        self.live_inflight = false;
        self.live_words.clear();
        self.rec_started = None;
        if cancel {
            self.state = EngineState::Idle;
            platform::play_tone(
                platform::Tone::Cancel,
                &self.settings.audio.sound_theme,
                self.settings.audio.sound_effect_volume,
            );
            self.log_event("dictation", "cancelled");
            if let Some(reply) = meta.reply {
                let _ = reply.send(Ok(
                    json!({"ok": true, "cancelled": true, "status": "cancelled"}),
                ));
            }
            return Ok(());
        }
        if duration_ms < 120 {
            self.state = EngineState::Idle;
            platform::play_tone(
                platform::Tone::Error,
                &self.settings.audio.sound_theme,
                self.settings.audio.sound_effect_volume,
            );
            if let Some(reply) = meta.reply {
                let _ = reply.send(Ok(
                    json!({"ok": true, "no_speech": true, "text": "", "exit_code": 4}),
                ));
            }
            return Ok(());
        }
        // Build a settings snapshot with runtime model/language overrides.
        let mut settings = self.settings.clone();
        let selection = self.effective_model();
        settings.general.speech_model = selection.key();
        let language = meta
            .language_override
            .clone()
            .unwrap_or_else(|| self.effective_language());
        settings.general.language = language.clone();
        if let Some(model) = &meta.model_override {
            if let Some(sel) = berlivo_core::settings::parse_model_key(model) {
                settings.general.speech_model = sel.key();
            } else if model.starts_with("gemini") {
                settings.general.speech_model = format!("gemini/{model}");
            } else {
                settings.general.speech_model = format!("groq/{model}");
            }
        }
        let mode = postprocess::select_mode(
            &settings,
            Some(&meta.target.exe_name),
            meta.browser_host.as_deref(),
        )
        .clone();
        let wants_clipboard = settings.labs.clipboard_phrase;
        let options = ProcessOptions {
            language: language.clone(),
            raw_mode: meta.raw_mode,
            labs: settings.labs.clone(),
            output: settings.output.clone(),
            mode: mode.clone(),
            vocabulary: settings.vocabulary.clone(),
            clipboard_text: if wants_clipboard {
                platform::get_clipboard_text()
            } else {
                None
            },
            cjk_spacing: true,
        };
        let provider_vocab = postprocess::provider_vocabulary(&options, 200);
        let rewrite_model = mode
            .post_processing
            .model
            .as_deref()
            .and_then(berlivo_core::settings::parse_model_key)
            .unwrap_or_else(|| settings.text_selection(false));
        let cleanup_model = settings.text_selection(true);
        let stop_phrase = if settings.labs.stop_phrase && !meta.raw_mode {
            Some(settings.labs.stop_phrase_text.clone())
        } else {
            None
        };
        let job = DictationJob {
            audio,
            secrets: self.secrets_store.load(),
            options,
            language: if language.eq_ignore_ascii_case("auto") {
                None
            } else {
                Some(language)
            },
            paste_mode: meta.paste_mode,
            target: meta.target.clone(),
            scratchpad: meta.scratchpad,
            print_only: meta.print_only,
            skip_pauses: settings.labs.skip_pauses,
            started_at_ms: meta.started_ms,
            duration_ms,
            reply: meta.reply.clone(),
            stop_phrase,
            mode_name: mode.name.clone(),
            browser_host: meta.browser_host.clone(),
            rewrite_model,
            cleanup_model,
            provider_vocabulary: provider_vocab,
            quota_path: self.paths.quota_file.clone(),
            settings,
        };
        self.state = EngineState::Transcribing;
        self.busy_label = if self.settings.routing.smart_code_switch
            && self.effective_language().eq_ignore_ascii_case("auto")
            && selection.provider == ProviderId::Groq
        {
            "Gemini Transcribe · code-switching…".into()
        } else {
            format!("{} · transcribing…", selection.model)
        };
        let tx = self.worker_tx.clone();
        std::thread::Builder::new()
            .name("berlivo-stt".into())
            .spawn(move || engine::run_dictation(job, tx))
            .map_err(|e| format!("spawning transcription worker: {e}"))?;
        platform::play_tone(
            platform::Tone::Stop,
            &self.settings.audio.sound_theme,
            self.settings.audio.sound_effect_volume,
        );
        let _ = (started, auto);
        self.log_event("dictation", "recording stopped; transcribing");
        Ok(())
    }

    fn handle_dictation_done(&mut self, done: DictationDone) {
        self.state = EngineState::Idle;
        self.recorder = None;
        self.rec_started = None;
        self.busy_label.clear();
        hotkeys::set_recording_active(false);
        let mut reply = done.reply.clone();
        if let Some(error) = &done.error {
            self.last_error = Some(error.clone());
            platform::play_tone(
                platform::Tone::Error,
                &self.settings.audio.sound_theme,
                self.settings.audio.sound_effect_volume,
            );
            self.log_event(
                "dictation",
                &format!("failed: {}", error.chars().take(160).collect::<String>()),
            );
            if let Some(reply) = reply.take() {
                let _ = reply.send(Ok(json!({"ok": false, "error": error, "exit_code": 1})));
            }
            return;
        }
        if done.no_speech {
            self.last_error = Some("No speech heard.".into());
            platform::play_tone(
                platform::Tone::Error,
                &self.settings.audio.sound_theme,
                self.settings.audio.sound_effect_volume,
            );
            self.log_event("dictation", "no speech heard");
            let value =
                json!({"ok": true, "no_speech": true, "text": "", "raw_text": "", "exit_code": 4});
            if let Some(reply) = reply.take() {
                let _ = reply.send(Ok(value));
            }
            return;
        }
        // History entry (+ kept recording).
        let keep_recording = self.settings.labs.keep_recordings;
        let entry = HistoryEntry {
            id: 0,
            timestamp_ms: done.started_at_ms,
            application: done.application.clone(),
            browser_host: done.browser_host.clone(),
            mode: done.mode_name.clone(),
            kind: "dictation".into(),
            final_text: done.final_text.clone(),
            raw_text: Some(done.raw_text.clone()),
            recording: None,
            provider: Some(done.transcription.provider.as_str().to_owned()),
            model: Some(done.transcription.model.clone()),
            language: done.transcription.language.clone(),
            duration_ms: done.duration_ms,
            latency_ms: done.transcription.latency_ms,
            used_fallback: false,
            error: None,
        };
        let id = self.history.add(entry);
        if keep_recording {
            match self.history.save_recording(id, &done.wav) {
                Ok(path) => {
                    if let Some(entry) = self.history.entries.iter_mut().find(|e| e.id == id) {
                        entry.recording = Some(path.to_string_lossy().into_owned());
                    }
                }
                Err(error) => {
                    self.log_event("history", &format!("could not save recording: {error}"))
                }
            }
        }
        let _ = self.history.prune(
            self.settings.history.retention,
            self.settings.history.max_entries,
            self.settings.history.max_bytes,
            now_ms(),
        );
        let _ = self.history.save(self.settings.history.retention);
        self.ui.selected_history = Some(id);

        let mut pasted = false;
        if done.scratchpad {
            if !self.ui.scratchpad.is_empty() && !self.ui.scratchpad.ends_with([' ', '\n']) {
                self.ui.scratchpad.push(' ');
            }
            self.ui.scratchpad.push_str(&done.final_text);
            pasted = true;
        } else if !done.print_only {
            let terminal = matches!(done.paste_mode, PasteMode::Terminal);
            let copy_only =
                matches!(done.paste_mode, PasteMode::CopyOnly) || self.settings.labs.copy_only;
            let yolo_allowed = self.settings.labs.yolo_mode
                && (self.settings.labs.yolo_mode_apps.is_empty()
                    || self
                        .settings
                        .labs
                        .yolo_mode_apps
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(&done.application)));
            let options = PasteOptions {
                terminal,
                send_return: yolo_allowed && !copy_only,
                copy_only,
                keep_on_clipboard: self.settings.labs.keep_on_clipboard,
                restore_clipboard: self.settings.output.restore_clipboard,
                paste_delay_ms: self.settings.output.paste_delay_ms,
                target_hwnd: Some(done.target.hwnd),
            };
            let text = done.final_text.clone();
            std::thread::spawn(move || {
                if let Err(error) = platform::paste_text(&text, &options) {
                    crate::hotkeys::log_line(&format!("paste failed: {error}"));
                }
            });
            pasted = true;
            let _ = done.target.hwnd;
        }
        self.last_result = Some(LastResult {
            history_id: id,
            raw_text: done.raw_text.clone(),
            final_text: done.final_text.clone(),
            provider: done.transcription.provider.as_str().to_owned(),
            model: done.transcription.model.clone(),
            latency_ms: done.transcription.latency_ms,
            duration_ms: done.duration_ms,
            mode: done.mode_name.clone(),
            ai_error: done.ai_error.clone(),
            rewrite_used: done.rewrite_used,
            cleanup_used: done.cleanup_used,
            application: done.application.clone(),
            pasted,
        });
        self.last_error = None;
        self.log_event(
            "dictation",
            &format!(
                "transcribed {} chars via {}/{} in {} ms",
                done.final_text.chars().count(),
                done.transcription.provider.as_str(),
                done.transcription.model,
                done.transcription.latency_ms
            ),
        );
        if let Some(reply) = reply.take() {
            let value = json!({
                "ok": true,
                "no_speech": false,
                "text": done.final_text,
                "raw_text": done.raw_text,
                "provider": done.transcription.provider,
                "model": done.transcription.model,
                "language": done.transcription.language,
                "latency_ms": done.transcription.latency_ms,
                "rewrite_used": done.rewrite_used,
                "cleanup_used": done.cleanup_used,
                "ai_error": done.ai_error,
                "duration_ms": done.duration_ms,
                "history_id": id,
                "exit_code": 0,
            });
            let _ = reply.send(Ok(value));
        }
    }

    /// Paste the most recent final transcript into the focused app.
    pub fn paste_last(&mut self) -> Result<(), String> {
        let text = self
            .last_result
            .as_ref()
            .map(|r| r.final_text.clone())
            .or_else(|| self.history.entries.first().map(|e| e.final_text.clone()));
        let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
            return Err("no dictation to paste yet".into());
        };
        let foreground = platform::foreground_window();
        if foreground.is_self {
            if !self.ui.scratchpad.is_empty() && !self.ui.scratchpad.ends_with([' ', '\n']) {
                self.ui.scratchpad.push(' ');
            }
            self.ui.scratchpad.push_str(&text);
            return Ok(());
        }
        let terminal = self.settings.general.paste_with_shift;
        let copy_only = self.settings.labs.copy_only;
        let yolo = self.settings.labs.yolo_mode && !copy_only;
        let options = PasteOptions {
            terminal,
            send_return: yolo,
            copy_only,
            keep_on_clipboard: self.settings.labs.keep_on_clipboard,
            restore_clipboard: self.settings.output.restore_clipboard,
            paste_delay_ms: self.settings.output.paste_delay_ms,
            target_hwnd: Some(foreground.hwnd),
        };
        std::thread::spawn(move || {
            if let Err(error) = platform::paste_text(&text, &options) {
                crate::hotkeys::log_line(&format!("paste last failed: {error}"));
            }
        });
        self.log_event("dictation", "pasted last dictation");
        Ok(())
    }

    /// Paste arbitrary text into the focused app (History detail button).
    pub fn paste_specific(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let foreground = platform::foreground_window();
        if foreground.is_self {
            if !self.ui.scratchpad.is_empty() && !self.ui.scratchpad.ends_with([' ', '\n']) {
                self.ui.scratchpad.push(' ');
            }
            self.ui.scratchpad.push_str(trimmed);
            self.toast("Inserted into the scratchpad.");
            return;
        }
        let options = PasteOptions {
            terminal: self.settings.general.paste_with_shift,
            send_return: false,
            copy_only: self.settings.labs.copy_only,
            keep_on_clipboard: self.settings.labs.keep_on_clipboard,
            restore_clipboard: self.settings.output.restore_clipboard,
            paste_delay_ms: self.settings.output.paste_delay_ms,
            target_hwnd: Some(foreground.hwnd),
        };
        let owned = trimmed.to_owned();
        std::thread::spawn(move || {
            let _ = platform::paste_text(&owned, &options);
        });
    }

    /// Copy a history entry's kept WAV to the clipboard as a file.
    pub fn copy_history_audio(&mut self, id: u64) -> Result<(), String> {
        let bytes = self
            .history
            .recording_bytes(id)
            .ok_or_else(|| "recording not kept for this entry".to_owned())?;
        let dir = std::env::temp_dir().join("Berlivo Audio");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("Berlivo {id}.wav"));
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        platform::set_clipboard_files(std::slice::from_ref(&path)).map_err(|e| e.to_string())?;
        self.toast(format!(
            "Copied {} to the clipboard as a file.",
            path.display()
        ));
        Ok(())
    }

    /// Re-run a history entry with the current Output pipeline (deterministic).
    pub fn rewrite_history_entry(&mut self, id: u64) -> Result<String, String> {
        let entry = self
            .history
            .entries
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| "entry not found".to_owned())?;
        let raw = entry
            .raw_text
            .clone()
            .unwrap_or_else(|| entry.final_text.clone());
        let mode = postprocess::select_mode(
            &self.settings,
            Some(&entry.application),
            entry.browser_host.as_deref(),
        )
        .clone();
        let options = ProcessOptions {
            language: entry
                .language
                .clone()
                .unwrap_or_else(|| self.settings.general.language.clone()),
            raw_mode: false,
            labs: self.settings.labs.clone(),
            output: self.settings.output.clone(),
            mode,
            vocabulary: self.settings.vocabulary.clone(),
            clipboard_text: if self.settings.labs.clipboard_phrase {
                platform::get_clipboard_text()
            } else {
                None
            },
            cjk_spacing: true,
        };
        let out = postprocess::process_deterministic(&raw, &options).final_text;
        self.ui.history_rewrite = Some(out.clone());
        let _ = platform::set_clipboard_text(&out);
        self.toast("Rewritten copy placed on the clipboard (history unchanged).");
        Ok(out)
    }

    // ------------------------------------------------------------------
    // Meetings

    pub fn start_meeting_recording(&mut self) -> Result<(), String> {
        if self.meeting_recorder.is_some() || self.meeting_transcribing.is_some() {
            return Err("a meeting is already recording or transcribing".into());
        }
        if !self.settings.meetings.enabled {
            return Err("Meetings is turned off in Settings".into());
        }
        let recorder = MicRecorder::start(
            self.settings.audio.microphone.as_deref(),
            self.settings.audio.avoid_bluetooth_microphone,
        )
        .map_err(|e| format!("microphone: {e}"))?;
        let dir = self.settings.meetings_dir(&self.paths);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            return Err(format!("creating meetings folder: {error}"));
        }
        self.meetings.dir = dir;
        let language = if self.settings.general.language.eq_ignore_ascii_case("auto") {
            "auto".to_owned()
        } else {
            self.settings.general.language.clone()
        };
        let meeting = self
            .meetings
            .create(&language, "microphone")
            .map_err(|e| e.to_string())?;
        self.ui.meeting_selected = Some(meeting.id.clone());
        self.active_meeting = Some(meeting);
        self.meeting_recorder = Some(recorder);
        self.meeting_started = Some(Instant::now());
        self.log_event("meeting", "recording started");
        Ok(())
    }

    pub fn stop_meeting_recording(&mut self) -> Result<(), String> {
        let Some(recorder) = self.meeting_recorder.take() else {
            return Err("no meeting is recording".into());
        };
        let audio = recorder.stop();
        let duration_ms = audio.duration_ms();
        self.meeting_started = None;
        let Some(mut meeting) = self.active_meeting.take() else {
            return Err("active meeting missing".into());
        };
        if duration_ms < 500 {
            meeting.status = MeetingStatus::Failed;
            meeting.error = Some("recording was too short".into());
            meeting.ended_at_ms = Some(now_ms());
            let _ = self.meetings.upsert(meeting);
            return Err("meeting recording was too short".into());
        }
        meeting.ended_at_ms = Some(now_ms());
        meeting.duration_ms = duration_ms;
        meeting.status = MeetingStatus::Transcribing;
        meeting.source = "microphone".into();
        let _ = self.meetings.upsert(meeting.clone());
        self.meeting_transcribing = Some(meeting.id.clone());
        let mut settings = self.settings.clone();
        // Meetings asking for diarization need Gemini; the harness already
        // forces Gemini for diarized requests. If diarization is off, still
        // prefer the best multilingual model for long mixed-language calls.
        if !settings.meetings.diarization {
            settings.general.language = meeting.language.clone();
        }
        let secrets = self.secrets_store.load();
        let vocabulary: Vec<String> = self
            .settings
            .vocabulary
            .iter()
            .map(|v| v.term.clone())
            .collect();
        let quota = self.paths.quota_file.clone();
        let tx = self.worker_tx.clone();
        let id = meeting.id.clone();
        let language = if meeting.language == "auto" {
            None
        } else {
            Some(meeting.language.clone())
        };
        std::thread::spawn(move || {
            engine::run_meeting(
                id, audio, settings, secrets, language, vocabulary, quota, tx,
            );
        });
        self.log_event(
            "meeting",
            &format!("recording stopped; transcribing {}", meeting.id),
        );
        Ok(())
    }

    pub fn cancel_meeting_recording(&mut self) {
        self.meeting_recorder = None;
        self.meeting_started = None;
        if let Some(meeting) = self.active_meeting.take() {
            let _ = self.meetings.delete(&meeting.id);
        }
        self.log_event("meeting", "recording discarded");
    }

    fn handle_meeting_finished(&mut self, finished: MeetingFinished) {
        self.meeting_transcribing = None;
        let dir = self.settings.meetings_dir(&self.paths);
        // Make sure we see the latest on-disk state.
        let mut store = MeetingStore::load(&dir);
        let Some(mut meeting) = store.get(&finished.meeting_id).cloned() else {
            return;
        };
        if let Some(error) = &finished.error {
            meeting.status = MeetingStatus::Failed;
            meeting.error = Some(error.clone());
            meeting.ended_at_ms.get_or_insert(now_ms());
            let _ = store.upsert(meeting);
            self.meetings = store;
            self.ui.meeting_msg = Some(format!("Transcription failed: {error}"));
            platform::play_tone(
                platform::Tone::Error,
                &self.settings.audio.sound_theme,
                self.settings.audio.sound_effect_volume,
            );
            return;
        }
        let Some(transcription) = finished.transcription.as_ref() else {
            return;
        };
        if let Err(error) = finish_transcription(
            &mut store,
            &mut meeting,
            transcription,
            &finished.wav,
            &self.settings,
        ) {
            meeting.status = MeetingStatus::Failed;
            meeting.error = Some(error.to_string());
            let _ = store.upsert(meeting);
            self.meetings = store;
            return;
        }
        if let Some(notes) = &finished.notes {
            if let Some(title) = &notes.title {
                meeting.title = title.clone();
            }
            if let Some(notes_text) = &notes.notes {
                meeting.notes = Some(notes_text.clone());
                meeting.summary = Some(notes_text.clone());
            }
            if !notes.chapters.is_empty() {
                let mut chapters = notes.chapters.clone();
                close_chapters(&mut chapters, meeting.duration_ms);
                meeting.chapters = chapters;
            }
            if let Some(provider) = &finished.summary_provider {
                meeting.summary = meeting.summary.clone().or_else(|| meeting.notes.clone());
                let _ = provider;
            }
        } else if self.settings.meetings.summaries == SummariesMode::Cloud
            && meeting.notes.is_none()
        {
            // Summarization failed or returned nothing; heuristic chapters stay.
            if meeting.chapters.is_empty() {
                let mut chapters = heuristic_chapters(&meeting.segments, 5 * 60_000);
                close_chapters(&mut chapters, meeting.duration_ms);
                meeting.chapters = chapters;
            }
        }
        if meeting.status != MeetingStatus::Finished {
            meeting.status = MeetingStatus::Finished;
        }
        let _ = store.upsert(meeting);
        self.meetings = store;
        self.ui.meeting_selected = Some(finished.meeting_id.clone());
        platform::play_tone(
            platform::Tone::Stop,
            &self.settings.audio.sound_theme,
            self.settings.audio.sound_effect_volume,
        );
        self.log_event("meeting", &format!("transcribed {}", finished.meeting_id));
    }

    pub fn retranscribe_meeting(&mut self, id: &str, language: String) {
        let Some(meeting) = self.meetings.get(id).cloned() else {
            return;
        };
        let Some(audio_path) = meeting.audio_path(&self.meetings.dir) else {
            self.ui.meeting_msg = Some("Meeting audio is no longer kept.".into());
            return;
        };
        let mut settings = self.settings.clone();
        settings.general.speech_model =
            format!("gemini/{}", settings.providers.gemini.default_speech_model);
        let secrets = self.secrets_store.load();
        let vocabulary: Vec<String> = self
            .settings
            .vocabulary
            .iter()
            .map(|v| v.term.clone())
            .collect();
        let quota = self.paths.quota_file.clone();
        let meetings_dir = self.meetings.dir.clone();
        let diarize = self.settings.meetings.diarization;
        let id = id.to_owned();
        let lang_opt = if language.trim().is_empty() || language.eq_ignore_ascii_case("auto") {
            None
        } else {
            Some(language)
        };
        let tx = self.worker_tx.clone();
        self.ui.history_retranscribing = true;
        self.ui.meeting_msg = Some("Re-transcribing with Gemini…".into());
        std::thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                let wav =
                    berlivo_core::audio::file_to_wav_16k(&audio_path).map_err(|e| e.to_string())?;
                let decoded = berlivo_core::audio::decode_wav(&wav).map_err(|e| e.to_string())?;
                let duration_ms = decoded.duration_ms();
                let harness = Harness::new(settings.harness_policy(), secrets.clone(), Some(quota));
                let mut policy = settings.harness_policy();
                policy.selected = ModelSelection::new(
                    ProviderId::Gemini,
                    settings.providers.gemini.default_speech_model.clone(),
                );
                policy.fallback_chain = vec![ProviderId::Gemini];
                harness.set_policy(policy);
                let request = SttRequest {
                    audio: wav.clone(),
                    filename: "meeting.wav".into(),
                    model: String::new(),
                    language: lang_opt.clone(),
                    language_hints: Vec::new(),
                    prompt: None,
                    vocabulary,
                    timestamps: true,
                    diarize,
                    mode: TranscriptionMode::Verbatim,
                    duration_ms,
                };
                let outcome = harness.transcribe(request).map_err(|e| e.to_string())?;
                let mut store = MeetingStore::load(&meetings_dir);
                let mut m = store
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| "meeting disappeared".to_owned())?;
                m.previous = Some(TranscriptSnapshot {
                    segments: m.segments.clone(),
                    language: m.language.clone(),
                    provider: m.provider.clone(),
                    model: m.model.clone(),
                    notes: m.notes.clone(),
                    summary: m.summary.clone(),
                    chapters: m.chapters.clone(),
                });
                m.segments = segments_from_provider(&outcome.result, diarize, &m.source);
                m.provider = Some(outcome.result.provider.as_str().to_owned());
                m.model = Some(outcome.result.model.clone());
                m.language = lang_opt
                    .or(outcome.result.language.clone())
                    .unwrap_or_else(|| m.language.clone());
                m.notes = None;
                m.summary = None;
                let mut chapters = heuristic_chapters(&m.segments, 5 * 60_000);
                close_chapters(&mut chapters, m.duration_ms.max(duration_ms));
                m.chapters = chapters;
                m.status = MeetingStatus::Finished;
                m.error = None;
                store.upsert(m).map_err(|e| e.to_string())?;
                Ok(id)
            })();
            let _ = tx.send(WorkerEvent::MeetingRetranscribed(result));
        });
    }

    pub fn restore_meeting_transcript(&mut self, id: &str) {
        let Some(mut meeting) = self.meetings.get(id).cloned() else {
            return;
        };
        let Some(previous) = meeting.previous.take() else {
            self.ui.meeting_msg = Some("No previous transcript to restore.".into());
            return;
        };
        let current = TranscriptSnapshot {
            segments: std::mem::take(&mut meeting.segments),
            language: std::mem::replace(&mut meeting.language, previous.language.clone()),
            provider: meeting
                .provider
                .replace(previous.provider.clone().unwrap_or_default()),
            model: meeting
                .model
                .replace(previous.model.clone().unwrap_or_default()),
            notes: meeting
                .notes
                .replace(previous.notes.clone().unwrap_or_default()),
            summary: meeting.summary.clone(),
            chapters: std::mem::take(&mut meeting.chapters),
        };
        meeting.segments = previous.segments;
        meeting.notes = previous.notes;
        meeting.summary = previous.summary;
        meeting.chapters = previous.chapters;
        meeting.previous = Some(current);
        let _ = self.meetings.upsert(meeting);
        self.ui.meeting_msg = Some("Restored the previous transcript.".into());
    }

    pub fn export_meeting(&mut self, id: &str) {
        let settings = self.settings.clone();
        // Reload first so exported paths from earlier exports are retained.
        let dir = self.settings.meetings_dir(&self.paths);
        let mut store = MeetingStore::load(&dir);
        match export_markdown(&mut store, id, &settings) {
            Ok(path) => {
                self.ui.meeting_msg = Some(format!("Exported Markdown to {}", path.display()));
                self.meetings = store;
            }
            Err(error) => self.ui.meeting_msg = Some(format!("Export failed: {error}")),
        }
    }

    // ------------------------------------------------------------------
    // Screenshot / capture

    pub fn take_screenshot(&mut self) {
        let folder = self
            .settings
            .capture
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.paths.captures_dir.join("screenshots"));
        let copy = self.settings.capture.copy_to_clipboard;
        let tx = self.worker_tx.clone();
        self.ui.capture_msg = Some("Capturing screen…".into());
        std::thread::spawn(move || {
            let result = platform::take_screenshot(&folder, copy).map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::CaptureDone(result));
        });
    }

    // ------------------------------------------------------------------
    // Updates

    pub fn spawn_update_check(&mut self) {
        if self.ui.update.checking {
            return;
        }
        self.ui.update.checking = true;
        self.ui.update.error = None;
        let settings = self.settings.updates.clone();
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            let result = updates::check_for_update(VERSION, &settings).map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::UpdateChecked(result));
        });
    }

    pub fn spawn_update_download(&mut self) {
        let Some(info) = self.ui.update.info.clone() else {
            return;
        };
        if !info.update_available || self.ui.update.downloading || self.ui.update.installing {
            return;
        }
        self.ui.update.downloading = true;
        self.ui.update.error = None;
        self.ui.update.progress = (0, 0, String::new());
        let release = info.release.clone();
        let dir = self.paths.update_dir.clone();
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            let tx_progress = tx.clone();
            let result = updates::stage_update(&release, &dir, move |asset, done, total| {
                let _ = tx_progress.send(WorkerEvent::UpdateProgress {
                    done,
                    total,
                    asset: asset.to_owned(),
                });
            })
            .map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::UpdateStaged(result));
        });
    }

    fn install_and_restart(&mut self, ctx: &egui::Context) {
        let Some(staged) = self.ui.update.staged.clone() else {
            return;
        };
        let Ok(app_exe) = std::env::current_exe() else {
            self.ui.update.error = Some("cannot find the running executable".into());
            self.ui.update.installing = false;
            return;
        };
        let default_dir = updates::default_install_dir();
        let cli_exe = {
            let sibling = app_exe.with_file_name("berlivo.exe");
            if sibling.exists() {
                sibling
            } else {
                default_dir.join("berlivo.exe")
            }
        };
        if !cli_exe.exists() {
            self.ui.update.error =
                Some("berlivo.exe helper not found next to the app; reinstall Berlivo".into());
            self.ui.update.installing = false;
            return;
        }
        let mut command = std::process::Command::new(&cli_exe);
        command
            .arg("__apply-update")
            .arg("--staged")
            .arg(&staged.dir)
            .arg("--app")
            .arg(&app_exe)
            .arg("--pid")
            .arg(std::process::id().to_string())
            .arg("--launch")
            .arg(&app_exe);
        if staged.cli_exe.is_some() {
            command.arg("--cli").arg(&cli_exe);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        match command.spawn() {
            Ok(_) => {
                self.log_event("update", &format!("restarting into {}", staged.version));
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => {
                self.ui.update.error = Some(format!("could not start update helper: {error}"));
                self.ui.update.installing = false;
            }
        }
    }

    // ------------------------------------------------------------------
    // Providers / quota background work

    pub fn spawn_quota_refresh(&mut self) {
        if self.ui.providers.refreshing {
            return;
        }
        self.ui.providers.refreshing = true;
        let settings = self.settings.clone();
        let secrets = self.secrets_store.load();
        let quota = self.paths.quota_file.clone();
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            let harness = Harness::new(settings.harness_policy(), secrets, Some(quota));
            let reports = harness.refresh_quota();
            let _ = tx.send(WorkerEvent::QuotaRefreshed(reports));
        });
    }

    pub fn spawn_models_refresh(&mut self) {
        if self.ui.providers.refreshing {
            return;
        }
        self.ui.providers.refreshing = true;
        self.ui.providers.message = Some("Querying providers…".into());
        let settings = self.settings.clone();
        let secrets = self.secrets_store.load();
        let quota = self.paths.quota_file.clone();
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            let harness = Harness::new(settings.harness_policy(), secrets, Some(quota.clone()));
            let mut results = Vec::new();
            let mut cache = std::collections::BTreeMap::new();
            for provider in ProviderId::BUILTIN {
                match harness.list_models(&provider) {
                    Ok(models) => {
                        cache.insert(provider.clone(), models.clone());
                        results.push((provider.as_str().to_owned(), Ok(models.len())));
                    }
                    Err(error) => {
                        results.push((provider.as_str().to_owned(), Err(error.to_string())))
                    }
                }
            }
            let cache_path = settings_path_from_quota(&quota);
            let _ = std::fs::write(cache_path, serde_json::to_vec(&cache).unwrap_or_default());
            let _ = tx.send(WorkerEvent::ModelsRefreshed(results));
        });
    }

    pub fn load_remote_models_cache(&mut self) {
        let path = self.paths.local_dir.join("models-cache.json");
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(cache) = serde_json::from_slice::<
                std::collections::BTreeMap<ProviderId, Vec<RemoteModel>>,
            >(&bytes)
            {
                for (provider, models) in cache {
                    self.ui
                        .providers
                        .remote_models
                        .insert(provider.as_str().to_owned(), models);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Mode editor

    pub fn sync_mode_editor(&mut self) {
        let selected = self.ui.modes_selected;
        let mode = match selected {
            None => &self.settings.dictation_processing.default_mode,
            Some(index) => match self.settings.dictation_processing.modes.get(index) {
                Some(mode) => mode,
                None => {
                    self.ui.modes_selected = None;
                    &self.settings.dictation_processing.default_mode
                }
            },
        };
        self.ui.mode_editor = ModeEditor {
            index: selected,
            name: mode.name.clone(),
            apps: mode.applications.join("\n"),
            hosts: mode.browser_hosts.join("\n"),
            replacements: mode
                .replacements
                .iter()
                .map(|r| format!("{} => {}", r.matched_phrase, r.output))
                .collect::<Vec<_>>()
                .join("\n"),
            prompt: mode.post_processing.prompt.clone(),
            model: mode.post_processing.model.clone().unwrap_or_default(),
            rewrite_enabled: mode.post_processing.enabled,
            skip_under: mode.post_processing.skip_under_words,
            transformations: mode.transformations.clone(),
            neutral_voice: mode.neutral_voice,
            prompt_rewrite: mode.prompt_rewrite,
            test_input: self.ui.mode_editor.test_input.clone(),
            test_output: self.ui.mode_editor.test_output.clone(),
            dirty: false,
        };
    }

    pub fn commit_mode_editor(&mut self) {
        let editor = self.ui.mode_editor.clone();
        let default_prompt = DictationMode::default().post_processing.prompt;
        let mode = match editor.index {
            None => &mut self.settings.dictation_processing.default_mode,
            Some(index) => match self.settings.dictation_processing.modes.get_mut(index) {
                Some(mode) => mode,
                None => return,
            },
        };
        if editor.index.is_some() {
            mode.name = editor.name.trim().to_owned();
        }
        mode.applications = editor
            .apps
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        mode.browser_hosts = editor
            .hosts
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        mode.replacements = editor
            .replacements
            .lines()
            .filter_map(|line| {
                let (from, to) = line.split_once("=>")?;
                let from = from.trim();
                (!from.is_empty()).then(|| berlivo_core::settings::TextReplacement {
                    matched_phrase: from.to_owned(),
                    output: to.trim().to_owned(),
                })
            })
            .collect();
        mode.post_processing.enabled = editor.rewrite_enabled;
        mode.post_processing.prompt = if editor.prompt.trim().is_empty() {
            default_prompt
        } else {
            editor.prompt.trim().to_owned()
        };
        mode.post_processing.model = {
            let m = editor.model.trim();
            if m.is_empty() || berlivo_core::settings::parse_model_key(m).is_none() {
                None
            } else {
                Some(m.to_owned())
            }
        };
        mode.post_processing.skip_under_words = editor.skip_under;
        mode.transformations = editor.transformations.clone();
        mode.neutral_voice = editor.neutral_voice;
        mode.prompt_rewrite = editor.prompt_rewrite;
        self.save_settings();
        self.ui.mode_editor.dirty = false;
        self.toast("Mode saved.");
    }

    pub fn add_mode(&mut self) {
        let name = self.ui.new_mode_name.trim();
        if name.is_empty() {
            self.toast("Name the new mode first.");
            return;
        }
        if self
            .settings
            .dictation_processing
            .modes
            .iter()
            .any(|m| m.name.eq_ignore_ascii_case(name))
        {
            self.toast("A mode with that name already exists.");
            return;
        }
        let mode = DictationMode {
            name: name.to_owned(),
            ..DictationMode::default()
        };
        self.settings.dictation_processing.modes.push(mode);
        let index = self.settings.dictation_processing.modes.len() - 1;
        self.ui.modes_selected = Some(index);
        self.ui.new_mode_name.clear();
        self.save_settings();
        self.sync_mode_editor();
    }

    pub fn delete_selected_mode(&mut self) {
        let Some(index) = self.ui.modes_selected else {
            self.toast("Global mode cannot be deleted.");
            return;
        };
        if index < self.settings.dictation_processing.modes.len() {
            self.settings.dictation_processing.modes.remove(index);
            self.ui.modes_selected = None;
            self.save_settings();
            self.sync_mode_editor();
            self.toast("Mode deleted.");
        }
    }

    pub fn test_mode(&mut self) {
        let editor = self.ui.mode_editor.clone();
        let mut mode = match editor.index {
            None => self.settings.dictation_processing.default_mode.clone(),
            Some(index) => self
                .settings
                .dictation_processing
                .modes
                .get(index)
                .cloned()
                .unwrap_or_default(),
        };
        mode.replacements = editor
            .replacements
            .lines()
            .filter_map(|line| {
                let (from, to) = line.split_once("=>")?;
                Some(berlivo_core::settings::TextReplacement {
                    matched_phrase: from.trim().to_owned(),
                    output: to.trim().to_owned(),
                })
            })
            .collect();
        mode.transformations = editor.transformations.clone();
        // Rewrite is intentionally not called in the instant Try preview.
        let mut mode_for_try = mode.clone();
        mode_for_try.post_processing.enabled = false;
        let options = ProcessOptions {
            language: "en".into(),
            raw_mode: false,
            labs: self.settings.labs.clone(),
            output: berlivo_core::settings::OutputSettings {
                cloud_cleanup: false,
                ..self.settings.output.clone()
            },
            mode: mode_for_try,
            vocabulary: self.settings.vocabulary.clone(),
            clipboard_text: None,
            cjk_spacing: true,
        };
        self.ui.mode_editor.test_output =
            postprocess::process_deterministic(&editor.test_input, &options).final_text;
    }

    // ------------------------------------------------------------------
    // Vocabulary helpers

    pub fn add_vocab_entry(&mut self) {
        let term = self.ui.vocab_term.trim().to_owned();
        if term.is_empty() {
            self.ui.vocab_msg = Some("Type a term to add.".into());
            return;
        }
        let sounds: Vec<String> = self
            .ui
            .vocab_sounds
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let changed = self.settings.add_vocabulary(&term, &sounds);
        if changed {
            self.save_settings();
            self.ui.vocab_msg = Some(format!(
                "Saved {term} ({} terms total).",
                self.settings.vocabulary.len()
            ));
        } else {
            self.ui.vocab_msg = Some("Already listed; nothing changed.".into());
        }
        self.ui.vocab_term.clear();
        self.ui.vocab_sounds.clear();
    }

    pub fn export_vocab_csv(&mut self) {
        let path = rfd::FileDialog::new()
            .set_file_name("berlivo-vocabulary.csv")
            .add_filter("CSV", &["csv"])
            .save_file();
        if let Some(path) = path {
            match std::fs::write(&path, vocab::export_csv(&self.settings.vocabulary)) {
                Ok(()) => {
                    self.ui.vocab_msg = Some(format!(
                        "Exported {} terms to {}",
                        self.settings.vocabulary.len(),
                        path.display()
                    ))
                }
                Err(error) => self.ui.vocab_msg = Some(format!("Export failed: {error}")),
            }
        }
    }

    pub fn import_vocab_csv(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .pick_file()
        else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let entries = vocab::parse_csv(&text);
                let mut changed = false;
                for entry in &entries {
                    changed |= self
                        .settings
                        .add_vocabulary(&entry.term, &entry.sounds_like);
                }
                if changed {
                    self.save_settings();
                }
                self.ui.vocab_msg = Some(format!(
                    "Imported {} terms ({} total).",
                    entries.len(),
                    self.settings.vocabulary.len()
                ));
            }
            Err(error) => self.ui.vocab_msg = Some(format!("Import failed: {error}")),
        }
    }

    // ------------------------------------------------------------------
    // Local API

    fn handle_api(
        &mut self,
        ctx: &egui::Context,
        method: &str,
        path: &str,
        _query: Option<&str>,
        body: Value,
        reply: SyncSender<Result<Value, String>>,
    ) {
        let send = |reply: SyncSender<Result<Value, String>>, value: Result<Value, String>| {
            let _ = reply.send(value);
        };
        match (method, path) {
            ("GET", "/status") => {
                send(reply, Ok(self.status_json()));
            }
            ("POST", "/dictation") => {
                let action = body
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("toggle")
                    .to_owned();
                let print = body.get("print").and_then(Value::as_bool).unwrap_or(false);
                let raw = body.get("raw").and_then(Value::as_bool).unwrap_or(false);
                let language = body
                    .get("language")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let model = body.get("model").and_then(Value::as_str).map(str::to_owned);
                match action.as_str() {
                    "start" => {
                        let result = self.start_recording(
                            raw,
                            true,
                            false,
                            None,
                            language,
                            model,
                            None,
                            HotkeyAction::Main,
                        );
                        match result {
                            Ok(()) => send(
                                reply,
                                Ok(
                                    json!({"ok": true, "status": "recording", "state": self.state_label()}),
                                ),
                            ),
                            Err(error) => send(reply, Err(error)),
                        }
                    }
                    "stop" => {
                        if self.state != EngineState::Recording {
                            if self.state == EngineState::Transcribing {
                                send(reply, Err("already transcribing".into()));
                            } else {
                                send(
                                    reply,
                                    Ok(json!({"ok": true, "status": "idle", "already": "idle"})),
                                );
                            }
                        } else if print {
                            // --print answers once transcription finishes; the GUI
                            // completion handler sends the value into this channel and
                            // the API thread forwards it to the waiting CLI.
                            let (proxy_tx, proxy_rx) =
                                std::sync::mpsc::sync_channel::<Result<Value, String>>(1);
                            if let Some(meta) = &mut self.rec_meta {
                                meta.reply = Some(proxy_tx);
                                meta.print_only = true;
                            }
                            let _ = self.stop_recording(false, false);
                            std::thread::spawn(move || {
                                match proxy_rx.recv_timeout(Duration::from_secs(290)) {
                                    Ok(value) => {
                                        let _ = reply.send(value);
                                    }
                                    Err(_) => {
                                        let _ = reply.send(Err("transcription timed out".into()));
                                    }
                                }
                            });
                        } else {
                            let _ = self.stop_recording(false, false);
                            send(
                                reply,
                                Ok(
                                    json!({"ok": true, "status": "stopping", "state": self.state_label()}),
                                ),
                            );
                        }
                    }
                    "toggle" => {
                        if self.state == EngineState::Recording {
                            let _ = self.stop_recording(false, false);
                            send(reply, Ok(json!({"ok": true, "status": "stopping"})));
                        } else if self.state == EngineState::Idle {
                            let result = self.start_recording(
                                raw,
                                true,
                                false,
                                None,
                                language,
                                model,
                                None,
                                HotkeyAction::Main,
                            );
                            match result {
                                Ok(()) => {
                                    send(reply, Ok(json!({"ok": true, "status": "recording"})))
                                }
                                Err(error) => send(reply, Err(error)),
                            }
                        } else {
                            send(reply, Err("busy transcribing".into()));
                        }
                    }
                    "cancel" => {
                        if self.state == EngineState::Recording {
                            let _ = self.stop_recording(true, false);
                            send(reply, Ok(json!({"ok": true, "cancelled": true})));
                        } else {
                            send(reply, Ok(json!({"ok": true, "cancelled": false})));
                        }
                    }
                    other => send(reply, Err(format!("unknown dictation action: {other}"))),
                }
            }
            ("POST", "/paste-last") => match self.paste_last() {
                Ok(()) => send(reply, Ok(json!({"ok": true}))),
                Err(error) => send(reply, Err(error)),
            },
            ("POST", "/settings/reload") => {
                self.reload_settings();
                send(reply, Ok(json!({"ok": true})));
            }
            ("POST", "/history/clear") => {
                let count = self.history.entries.len() as u64;
                self.history.clear();
                let _ = self.history.save(self.settings.history.retention);
                self.last_result = None;
                self.ui.selected_history = None;
                self.log_event("history", "cleared history");
                send(reply, Ok(json!({"ok": true, "cleared": count})));
            }
            ("POST", "/meeting") => {
                let action = body.get("action").and_then(Value::as_str).unwrap_or("");
                match action {
                    "record" => match self.start_meeting_recording() {
                        Ok(()) => send(reply, Ok(json!({"ok": true, "status": "recording"}))),
                        Err(error) => send(reply, Err(error)),
                    },
                    "stop" => {
                        if let Some(id) = self.meeting_transcribing.clone() {
                            send(
                                reply,
                                Ok(json!({"ok": true, "status": "transcribing", "meeting_id": id})),
                            );
                        } else {
                            match self.stop_meeting_recording() {
                                Ok(()) => {
                                    send(reply, Ok(json!({"ok": true, "status": "stopping"})))
                                }
                                Err(error) => send(reply, Err(error)),
                            }
                        }
                    }
                    "copy-last" => {
                        let Some(meeting) = self.meetings.list(None, false).into_iter().next()
                        else {
                            send(reply, Err("no finished meeting yet".into()));
                            return;
                        };
                        let text = to_markdown(&meeting, self.settings.meetings.tags_enabled, None);
                        match platform::set_clipboard_text(&text) {
                            Ok(()) => {
                                send(reply, Ok(json!({"ok": true, "meeting_id": meeting.id})))
                            }
                            Err(error) => send(reply, Err(error.to_string())),
                        }
                    }
                    "cancel" => {
                        self.cancel_meeting_recording();
                        send(reply, Ok(json!({"ok": true})));
                    }
                    other => send(reply, Err(format!("unknown meeting action: {other}"))),
                }
            }
            ("POST", "/window") => {
                match body.get("action").and_then(Value::as_str).unwrap_or("show") {
                    "hide" => self.hide_window(ctx),
                    _ => self.show_window(ctx),
                }
                send(reply, Ok(json!({"ok": true})));
            }
            ("POST", "/shutdown") => {
                send(reply, Ok(json!({"ok": true})));
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ("POST", "/onboarding") => {
                self.ui.onboarding_step = Some(0);
                self.show_window(ctx);
                send(reply, Ok(json!({"ok": true})));
            }
            ("POST", "/quota/refresh") => {
                self.spawn_quota_refresh();
                send(reply, Ok(json!({"ok": true, "refreshing": true})));
            }
            ("POST", "/processing") | ("POST", "/ai/processing") => {
                if !self.settings.labs.api_processing {
                    send(reply, Err("API processing is a Labs feature and is off (`berlivo labs on api-processing`)".into()));
                    return;
                }
                let text = body
                    .get("text")
                    .or_else(|| body.get("input"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mode = self.settings.dictation_processing.default_mode.clone();
                let options = ProcessOptions {
                    language: body
                        .get("language")
                        .and_then(Value::as_str)
                        .unwrap_or(&self.settings.general.language)
                        .to_owned(),
                    raw_mode: false,
                    labs: self.settings.labs.clone(),
                    output: berlivo_core::settings::OutputSettings {
                        cloud_cleanup: false,
                        ..self.settings.output.clone()
                    },
                    mode: mode.clone(),
                    vocabulary: self.settings.vocabulary.clone(),
                    clipboard_text: None,
                    cjk_spacing: true,
                };
                if mode.post_processing.enabled {
                    send(reply, Err("API processing with AI rewrite is not available yet; Global mode has AI rewrite enabled".into()));
                    return;
                }
                let out = postprocess::process_deterministic(&text, &options);
                send(
                    reply,
                    Ok(
                        json!({"ok": true, "text": out.final_text, "raw_text": out.raw_text, "mode": mode.name}),
                    ),
                );
            }
            ("GET", "/meetings/events") | ("POST", "/meetings/events") => {
                let events: Vec<Value> = self
                    .recent_events
                    .iter()
                    .filter(|(_, kind, _)| kind == "meeting")
                    .rev()
                    .take(50)
                    .map(|(ts, kind, message)| json!({"ts": ts, "event": kind, "message": message}))
                    .collect();
                send(
                    reply,
                    Ok(
                        json!({"meeting_id": self.meeting_transcribing.clone().or_else(|| self.active_meeting.as_ref().map(|m| m.id.clone())), "events": events}),
                    ),
                );
            }
            _ => send(reply, Err(format!("unknown endpoint: {method} {path}"))),
        }
    }

    pub fn state_label(&self) -> &'static str {
        match self.state {
            EngineState::Idle => "idle",
            EngineState::Recording => "recording",
            EngineState::Transcribing => "transcribing",
        }
    }

    pub fn status_json(&self) -> Value {
        let selection = self.effective_model();
        let catalog = catalog_model(selection.provider.clone(), &selection.model);
        let meeting = self
            .active_meeting
            .as_ref()
            .map(|m| {
                json!({
                    "state": "recording",
                    "id": m.id,
                    "title": m.title,
                    "elapsed_seconds": self.meeting_started.map(|t| t.elapsed().as_secs()).unwrap_or(0),
                })
            })
            .or_else(|| {
                self.meeting_transcribing.as_ref().map(|id| {
                    json!({"state": "transcribing", "id": id, "title": Value::Null, "elapsed_seconds": Value::Null})
                })
            })
            .unwrap_or_else(|| json!({"state": "idle", "id": Value::Null, "title": Value::Null, "elapsed_seconds": Value::Null}));
        let last = self
            .last_result
            .as_ref()
            .map(|r| json!({"words": r.final_text.split_whitespace().count(), "provider": r.provider, "model": r.model, "history_id": r.history_id, "latency_ms": r.latency_ms}));
        let policy = self.effective_policy();
        json!({
            "version": 1,
            "status": "status",
            "running": true,
            "app_version": VERSION,
            "pid": std::process::id(),
            "state": self.state_label(),
            "capture": {
                "state": self.state_label(),
                "recording": self.state == EngineState::Recording,
                "locked": self.rec_meta.as_ref().map(|m| m.locked).unwrap_or(false),
                "raw": self.rec_meta.as_ref().map(|m| m.raw_mode).unwrap_or(false),
                "elapsed_ms": self.rec_started.map(|t| t.elapsed().as_millis() as u64),
                "level": self.level,
            },
            "meeting": meeting,
            "model": {
                "id": selection.model,
                "provider": selection.provider,
                "key": selection.key(),
                "name": catalog.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| selection.model.clone()),
                "language": self.effective_language(),
                "smart_code_switch": policy.smart_code_switch,
                "fallback_chain": policy.fallback_chain,
                "models": policy.models,
                "model_switched": self.model_switched,
            },
            "features": {
                "meetings": self.settings.meetings.enabled,
                "history_retention": self.settings.history.retention,
                "providers": ["groq", "gemini"],
                "router": "berlivo",
            },
            "window": { "open": !self.window_hidden, "pane": format!("{:?}", self.ui.pane).to_lowercase() },
            "api": { "port": self.api_info.as_ref().map(|a| a.port) },
            "last_dictation": last,
            "usage": {
                "history_entries": self.history.entries.len(),
                "meetings": self.meetings.meetings.len(),
                "vocabulary_terms": self.settings.vocabulary.len(),
            }
        })
    }

    /// Called every frame after rendering for timers and background ticks.
    fn post_frame(&mut self, ctx: &egui::Context) {
        if self.state == EngineState::Recording {
            self.level = self.recorder.as_ref().map(|r| r.level()).unwrap_or(0.0);
        } else {
            self.level = 0.0;
        }
        self.meeting_level = self
            .meeting_recorder
            .as_ref()
            .map(|r| r.level())
            .unwrap_or(0.0);
        if let Some((_, at)) = &self.ui.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.ui.toast = None;
            }
        }
        if self.ui.history_rewrite.is_some() && self.ui.selected_history.is_some() {
            // keep until selection changes
        }
        let repaint = if self.state != EngineState::Idle
            || self.meeting_recorder.is_some()
            || self.meeting_transcribing.is_some()
            || self.ui.update.checking
            || self.ui.update.downloading
            || self.ui.providers.refreshing
            || self.ui.history_retranscribing
        {
            Duration::from_millis(33)
        } else {
            Duration::from_millis(250)
        };
        ctx.request_repaint_after(repaint);
    }

    /// Floating always-on-top dictation HUD rendered in its own transparent,
    /// click-through immediate viewport while recording or transcribing.
    fn render_hud(&mut self, ctx: &egui::Context) {
        let visible = self.state != EngineState::Idle || self.meeting_recorder.is_some();
        if !visible
            || matches!(
                self.settings.general.indicator_position,
                berlivo_core::settings::IndicatorPosition::Hidden
            )
        {
            return;
        }
        let classic = self.settings.labs.classic_indicator;
        let recording = self.state == EngineState::Recording;
        let transcribing = self.state == EngineState::Transcribing;
        let meeting_only = self.meeting_recorder.is_some() && self.state == EngineState::Idle;
        let width = if classic { 250.0 } else { 380.0 };
        let height = 44.0;
        let mut builder = egui::ViewportBuilder::default()
            .with_title("Berlivo HUD")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_mouse_passthrough(true)
            .with_active(false)
            .with_inner_size([width, height]);
        if let Some((left, top, work_w, work_h)) = self.hud_geometry {
            let x = left + ((work_w - width) * 0.5).max(0.0);
            let y = match self.settings.general.indicator_position {
                berlivo_core::settings::IndicatorPosition::Bottom => top + work_h - height - 34.0,
                _ => top + 14.0,
            };
            builder = builder.with_position([x, y]);
        }
        // Snapshot values used inside the viewport closure.
        let level = self.level;
        let elapsed = if recording {
            self.rec_started.map(|t| t.elapsed()).unwrap_or_default()
        } else if meeting_only {
            self.meeting_started
                .map(|t| t.elapsed())
                .unwrap_or_default()
        } else {
            Duration::ZERO
        };
        let live_tail: String = {
            let chars: Vec<char> = self.live_words.chars().collect();
            chars[chars.len().saturating_sub(46)..].iter().collect()
        };
        let busy = self.busy_label.clone();
        let locked = self.rec_meta.as_ref().is_some_and(|m| m.locked);
        let theme_rise_fall = self.settings.audio.sound_theme == "rise_and_fall";
        let _ = theme_rise_fall;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("berlivo-hud"),
            builder,
            move |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    return;
                }
                let accent = egui::Color32::from_rgb(255, 122, 69);
                let danger = egui::Color32::from_rgb(255, 92, 110);
                let info = egui::Color32::from_rgb(142, 178, 255);
                let text = egui::Color32::from_rgb(244, 240, 233);
                let muted = egui::Color32::from_rgb(160, 167, 182);
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(egui::Color32::TRANSPARENT))
                    .show(ctx, |ui| {
                        let rect = ui.max_rect();
                        let painter = ui.painter().with_clip_rect(rect);
                        let radius = egui::CornerRadius::same(14);
                        if classic {
                            if recording || meeting_only {
                                painter.rect_filled(
                                    rect,
                                    radius,
                                    egui::Color32::from_rgb(232, 72, 86),
                                );
                            } else {
                                painter.rect_filled(
                                    rect,
                                    radius,
                                    egui::Color32::from_rgb(90, 104, 220),
                                );
                            }
                            let cy = rect.center().y;
                            let phase = elapsed.as_secs_f32() * 7.0;
                            for i in 0..14 {
                                let h = 6.0
                                    + ((i as f32 * 0.7 + phase).sin().abs()) * (10.0 * level + 6.0);
                                let x = rect.left() + 18.0 + i as f32 * 7.0;
                                painter.rect_filled(
                                    egui::Rect::from_center_size(
                                        egui::Pos2::new(x, cy),
                                        egui::Vec2::new(3.0, h),
                                    ),
                                    egui::CornerRadius::same(2),
                                    egui::Color32::from_white_alpha(if recording || meeting_only {
                                        230
                                    } else {
                                        190
                                    }),
                                );
                            }
                            let timer = format!(
                                "{:02}:{:02}",
                                elapsed.as_secs() / 60,
                                elapsed.as_secs() % 60
                            );
                            painter.text(
                                egui::Pos2::new(rect.left() + 128.0, cy),
                                egui::Align2::LEFT_CENTER,
                                timer,
                                egui::FontId::proportional(14.0),
                                egui::Color32::WHITE,
                            );
                            let label_text = if meeting_only {
                                "Meeting"
                            } else if recording {
                                if locked {
                                    "Locked"
                                } else {
                                    "Listening"
                                }
                            } else {
                                "Writing"
                            };
                            painter.text(
                                egui::Pos2::new(rect.right() - 16.0, cy),
                                egui::Align2::RIGHT_CENTER,
                                label_text,
                                egui::FontId::proportional(12.0),
                                egui::Color32::from_white_alpha(220),
                            );
                        } else {
                            let bg = egui::Color32::from_rgb(21, 24, 31);
                            painter.rect_filled(rect, radius, bg);
                            painter.rect_stroke(
                                rect,
                                radius,
                                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 63, 79)),
                                egui::StrokeKind::Inside,
                            );
                            let cy = rect.center().y;
                            let dot_color = if meeting_only {
                                danger
                            } else if recording {
                                accent
                            } else if transcribing {
                                info
                            } else {
                                muted
                            };
                            let pulse = 0.55 + 0.45 * (elapsed.as_secs_f32() * 5.0).sin().abs();
                            painter.circle_filled(
                                egui::Pos2::new(rect.left() + 24.0, cy),
                                4.5,
                                dot_color.gamma_multiply(pulse.max(0.6)),
                            );
                            let title = if meeting_only {
                                "Recording meeting".to_owned()
                            } else if recording {
                                if locked {
                                    "Listening · hands-free".to_owned()
                                } else {
                                    "Listening".to_owned()
                                }
                            } else {
                                let short: String = busy.chars().take(26).collect();
                                if short.is_empty() {
                                    "Transcribing…".to_owned()
                                } else {
                                    short
                                }
                            };
                            painter.text(
                                egui::Pos2::new(rect.left() + 38.0, cy),
                                egui::Align2::LEFT_CENTER,
                                title,
                                egui::FontId::new(13.0, egui::FontFamily::Proportional),
                                text,
                            );
                            // Waveform on the right while recording; spinner dots while transcribing.
                            if recording || meeting_only {
                                let phase = elapsed.as_secs_f32() * 7.0;
                                for i in 0..18 {
                                    let h = 5.0
                                        + (((i as f32 * 0.8 + phase).sin() * 0.5 + 0.5)
                                            * (4.0 + 16.0 * level))
                                            .clamp(0.0, 22.0);
                                    let x = rect.right() - 78.0 + i as f32 * 4.0;
                                    painter.rect_filled(
                                        egui::Rect::from_center_size(
                                            egui::Pos2::new(x, cy),
                                            egui::Vec2::new(2.5, h),
                                        ),
                                        egui::CornerRadius::same(2),
                                        accent,
                                    );
                                }
                            } else {
                                for i in 0..3 {
                                    let t = (elapsed.as_secs_f32() * 2.6 + i as f32 * 0.35) % 1.0;
                                    let alpha = if transcribing {
                                        (1.0 - (t * 2.0 - 1.0).abs()).clamp(0.25, 1.0)
                                    } else {
                                        0.4
                                    };
                                    painter.circle_filled(
                                        egui::Pos2::new(rect.right() - 42.0 + i as f32 * 9.0, cy),
                                        3.0,
                                        info.gamma_multiply(alpha),
                                    );
                                }
                            }
                            if !live_tail.is_empty() && recording {
                                let timer = format!(
                                    "{:02}:{:02}",
                                    elapsed.as_secs() / 60,
                                    elapsed.as_secs() % 60
                                );
                                painter.text(
                                    egui::Pos2::new(rect.right() - 86.0, cy),
                                    egui::Align2::RIGHT_CENTER,
                                    format!("{timer}  {live_tail}"),
                                    egui::FontId::new(11.5, egui::FontFamily::Proportional),
                                    muted,
                                );
                            }
                        }
                    });
            },
        );
        ctx.request_repaint();
    }

    fn handle_key_capture(&mut self, ctx: &egui::Context) {
        let Some(target) = self.ui.capture_target.clone() else {
            return;
        };
        let event = ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    return Some((*key, *modifiers));
                }
            }
            None
        });
        let Some((key, mods)) = event else { return };
        if key == egui::Key::Escape && !matches!(target, CaptureTarget::Cancel) {
            self.ui.capture_target = None;
            return;
        }
        let binding = ui::binding_from_egui(key, mods);
        let Some(binding) = binding else { return };
        match target {
            CaptureTarget::Dictation => self.settings.general.dictation_hotkey = binding,
            CaptureTarget::PasteLast => self.settings.general.paste_last_hotkey = Some(binding),
            CaptureTarget::Cancel => self.settings.general.cancel_hotkey = binding,
            CaptureTarget::Raw => self.settings.general.raw_dictation_hotkey = Some(binding),
            CaptureTarget::Second => self.settings.general.second_dictation_hotkey = Some(binding),
            CaptureTarget::Terminal => self.settings.general.terminal_paste_hotkey = Some(binding),
            CaptureTarget::ModelSwitch => self.settings.general.model_switch_hotkey = Some(binding),
            CaptureTarget::Meeting => self.settings.meetings.hotkey = Some(binding),
            CaptureTarget::Capture => self.settings.capture.hotkey = binding,
        }
        self.save_settings();
        self.sync_capture_hotkey();
        self.ui.capture_target = None;
        self.toast("Shortcut saved.");
    }
}

fn settings_path_from_quota(quota_path: &std::path::Path) -> PathBuf {
    quota_path.with_file_name("models-cache.json")
}

impl eframe::App for BerlivoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_key_capture(ctx);
        self.handle_close_request(ctx);
        self.handle_commands(ctx);
        self.handle_worker_events(ctx);
        self.tick_live_text();
        self.apply_theme(ctx, false);
        ui::render(self, ctx);
        self.render_hud(ctx);
        self.post_frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = std::fs::remove_file(&self.paths.local_api_file);
    }
}
