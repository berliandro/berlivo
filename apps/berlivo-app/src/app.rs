//! Application state, event handling and platform wiring for Berlivo.
//! All UI drawing lives in the child `ui` module.

pub use berlivo_hardware as hardware;
mod icons;
mod theme;
mod ui;
mod views;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::time::{Duration, Instant};

use berlivo_core::autostart;
use berlivo_core::harness::{Harness, ModelSelection};
use berlivo_core::history::{load_pruned, HistoryEntry, HistoryStore, UsageRollup};
use berlivo_core::meetings::{
    close_chapters, export_markdown, finish_transcription, heuristic_chapters,
    segments_from_provider, to_markdown, Meeting, MeetingStatus, MeetingStore, TranscriptSnapshot,
};
use berlivo_core::paths::AppPaths;
use berlivo_core::postprocess::{self, ProcessOptions};
use berlivo_core::provider::{
    catalog_model, now_ms, speech_catalog, ProviderId, QuotaSnapshot, RemoteModel, SttRequest,
    TranscriptionMode,
};
use berlivo_core::secrets::{SecretStore, Secrets};
use berlivo_core::settings::{
    DictationMode, Settings, ShortcutMode, SummariesMode, WindowPlacement,
};
use berlivo_core::updates::{self, StagedUpdate, UpdateInfo};
use berlivo_core::{vocab, VERSION};
use eframe::egui;
use serde_json::{json, Value};

use crate::api::{self, LocalApiInfo};
use crate::audio_capture::{MicCapture as MicRecorder, RecordedAudio};
use crate::engine::{self, DictationDone, DictationJob, MeetingFinished, PasteMode, WorkerEvent};
use crate::hotkeys::{self, CaptureStep, HookConfig, RawKeyEvent, ShortcutCapture};
use crate::messages::{AppCommand, HotkeyAction, HotkeyKind, HudAction, TrayAction, UiSender};
use crate::platform::{self, ForegroundInfo, PasteOptions};
use crate::tray::{self, TrayHandle, TrayStatus};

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
    pub speech_model: String,
    pub speech_language: String,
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
    pub call_prompt: Option<(String, String)>,
    pub history_fix_id: Option<u64>,
    pub history_fix_text: String,
    pub models_query: String,
    pub models_sort_az: bool,
    pub settings_search: String,
    pub palette_open: bool,
    pub custom_transform: String,
    pub activity_filter: String,
    pub diagnostics_msg: Option<String>,
    pub keyboard_layout_input: String,
    pub keyboard_model_input: String,
    pub keyboard_language_input: String,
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
            call_prompt: None,
            history_fix_id: None,
            history_fix_text: String::new(),
            models_query: String::new(),
            models_sort_az: false,
            settings_search: String::new(),
            palette_open: false,
            custom_transform: String::new(),
            activity_filter: String::new(),
            diagnostics_msg: None,
            keyboard_layout_input: String::new(),
            keyboard_model_input: String::new(),
            keyboard_language_input: String::new(),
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
    /// Raw key edges while the shortcut recorder owns the keyboard hook.
    capture_rx: Option<Receiver<RawKeyEvent>>,
    capture_state: ShortcutCapture,
    pub state: EngineState,
    pub recorder: Option<MicRecorder>,
    /// Warm microphone kept open between dictations for pre-roll.
    pub idle_mic: Option<MicRecorder>,
    idle_mic_since: Option<Instant>,
    audio_restore: Option<crate::windows_audio::AudioRestore>,
    /// Developer self-test audio substituted for the microphone.
    dev_audio: Option<RecordedAudio>,
    pub rec_started: Option<Instant>,
    last_recording_elapsed: Duration,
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
    pub meeting_system: Option<crate::windows_audio::LoopbackCapture>,
    pub active_meeting: Option<Meeting>,
    pub meeting_started: Option<Instant>,
    pub meeting_transcribing: Option<String>,
    pub meeting_level: f32,
    pub meeting_live_text: String,
    meeting_live_chunks: Vec<(u64, String)>,
    meeting_live_sent_ms: u64,
    meeting_live_inflight: bool,
    meeting_live_last: Instant,
    last_call_poll: Instant,
    pub detected_call: Option<(String, String)>,
    pub usage_rollup: UsageRollup,
    pub history_retranscribing_id: Option<u64>,
    pub model_switched: bool,
    pub window_hidden: bool,
    /// True while the main window is parked off-screen (tray mode).
    window_parked: bool,
    pub quitting: bool,
    pub api_info: Option<LocalApiInfo>,
    tray: Option<TrayHandle>,
    /// Set on the first close-to-tray; the hint toast shows on next restore.
    tray_hint_pending: bool,
    /// First frame applies the saved window placement in physical pixels.
    initial_placement_applied: bool,
    /// Debounce timer for writing a moved/resized window back to settings.
    window_placement_dirty_since: Option<Instant>,
    _single_instance: Option<()>,
    pub recent_events: Vec<(i64, String, String)>,
    hud_geometry: Option<(f32, f32, f32, f32)>,
    /// UI-only timestamp for the 900 ms HUD "Done" settle.
    hud_done_until: Option<Instant>,
    /// UI-only edge detector for the previous HUD active state.
    hud_prev_busy: bool,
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
        // Every background producer wakes egui after sending a command so a
        // window hidden to the tray still starts/stops dictation immediately.
        let cmd_tx = UiSender::new(cmd_tx, cc.egui_ctx.clone());
        views::hud::set_command_sender(cmd_tx.clone());
        let (worker_tx, worker_rx) = std::sync::mpsc::channel();
        let bindings = hotkeys::default_bindings(&settings);
        let (hook_cfg, _hook_handle) = hotkeys::spawn_hook(
            cmd_tx.clone(),
            bindings,
            settings.general.double_tap_lock || settings.general.double_tap_only,
            settings.labs.hold_through_keys,
            settings.labs.share_shortcut,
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
        let usage_rollup = UsageRollup::load(&paths.local_dir.join("usage.json"));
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
            capture_rx: None,
            capture_state: ShortcutCapture::default(),
            state: EngineState::Idle,
            recorder: None,
            idle_mic: None,
            idle_mic_since: None,
            audio_restore: None,
            dev_audio: None,
            rec_started: None,
            last_recording_elapsed: Duration::ZERO,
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
            meeting_system: None,
            active_meeting: None,
            meeting_started: None,
            meeting_transcribing: None,
            meeting_level: 0.0,
            meeting_live_text: String::new(),
            meeting_live_chunks: Vec::new(),
            meeting_live_sent_ms: 0,
            meeting_live_inflight: false,
            meeting_live_last: Instant::now() - Duration::from_secs(10),
            last_call_poll: Instant::now() - Duration::from_secs(10),
            detected_call: None,
            usage_rollup,
            history_retranscribing_id: None,
            model_switched: false,
            window_hidden: hidden,
            window_parked: false,
            quitting: false,
            api_info,
            tray,
            tray_hint_pending: false,
            initial_placement_applied: false,
            window_placement_dirty_since: None,
            _single_instance: None,
            recent_events: Vec::new(),
            hud_geometry: platform::work_area_logical(),
            hud_done_until: None,
            hud_prev_busy: false,
        };
        app.ui.selected_history = app.history.entries.first().map(|e| e.id);
        app.ui.meeting_selected = app.meetings.meetings.first().map(|m| m.id.clone());
        app.sync_mics();
        app.sync_mode_editor();
        app.load_remote_models_cache();
        app.warm_mic();
        if std::env::var("BERLIVO_SKIP_ONBOARDING").is_ok() {
            app.ui.onboarding_step = None;
        }
        // Developer-only: open the command palette for visual QA screenshots.
        if let Ok(query) = std::env::var("BERLIVO_OPEN_PALETTE") {
            app.ui.palette_open = true;
            app.ui.settings_search = if query == "1" { String::new() } else { query };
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
        // Redact credentials once, before the activity feed and the log file.
        let message = berlivo_core::diagnostics::redact_secrets(message);
        self.recent_events
            .push((stamp, kind.to_owned(), message.clone()));
        if self.recent_events.len() > 200 {
            self.recent_events.remove(0);
        }
        let line = json!({"ts": stamp, "event": kind, "message": message});
        // Redacts again defensively, rotates at 1 MiB, keeps two backups.
        berlivo_core::diagnostics::append_log_line(
            &self.paths.logs_dir,
            "berlivo.ndjson",
            &line.to_string(),
        );
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.ui.toast = Some((message.into(), Instant::now()));
    }

    /// Build the redacted support bundle: version, OS, paths, log metadata,
    /// state summary and recent activity. Never includes keys or API tokens.
    pub fn support_bundle_text(&self) -> String {
        let secrets = self.secrets_store.load();
        let providers: Vec<String> = ProviderId::BUILTIN
            .iter()
            .map(|provider| {
                format!(
                    "{}={}",
                    provider.display_name().to_lowercase(),
                    if secrets.status(provider.clone()).configured {
                        "configured"
                    } else {
                        "not set"
                    }
                )
            })
            .collect();
        let update_status = match &self.ui.update.info {
            Some(info) => format!(
                "available={} latest={} cached={}",
                info.update_available, info.latest_version, info.from_cache
            ),
            None => "not checked".to_owned(),
        };
        let extra = vec![
            format!("Engine state: {}", self.state_label()),
            format!(
                "Window hidden={} parked={}",
                self.window_hidden, self.window_parked
            ),
            format!("Tray status: {:?}", self.tray_status()),
            format!(
                "Onboarding complete={} tray_hint_shown={}",
                self.settings.general.onboarding_complete, self.settings.general.tray_hint_shown
            ),
            format!("Speech model: {}", self.settings.general.speech_model),
            format!("Language: {}", self.settings.general.language),
            format!("Providers (keys never included): {}", providers.join(", ")),
            format!(
                "Local API enabled={} (token is only in local-api.json and never included)",
                self.settings.local_api.enabled
            ),
            format!(
                "Updates repo={} channel={:?} check={update_status}",
                self.settings.updates.repo, self.settings.updates.channel
            ),
            format!(
                "History entries={} meetings={} vocabulary={}",
                self.history.entries.len(),
                self.meetings.meetings.len(),
                self.settings.vocabulary.len()
            ),
            format!(
                "Last error: {}",
                self.last_error.clone().unwrap_or_else(|| "(none)".into())
            ),
        ];
        berlivo_core::diagnostics::build_support_bundle(&self.paths, &extra, &self.recent_events)
    }

    pub fn copy_diagnostics(&mut self) {
        let bundle = self.support_bundle_text();
        match platform::set_clipboard_text(&bundle) {
            Ok(()) => {
                self.ui.diagnostics_msg = Some(
                    "Diagnostics copied to clipboard — no API keys or tokens included.".into(),
                );
                self.toast("Diagnostics copied to clipboard.");
                self.log_event("diagnostics", "copied support bundle to clipboard");
            }
            Err(error) => {
                self.ui.diagnostics_msg = Some(format!("Could not copy diagnostics: {error}"));
            }
        }
    }

    pub fn save_support_bundle(&mut self) {
        let bundle = self.support_bundle_text();
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let path = self
            .paths
            .logs_dir
            .join(format!("support-bundle-{stamp}.txt"));
        match std::fs::write(&path, bundle) {
            Ok(()) => {
                self.ui.diagnostics_msg = Some(format!(
                    "Saved support bundle: {} (no API keys or tokens).",
                    path.display()
                ));
                self.toast("Support bundle saved to the logs folder.");
                self.log_event(
                    "diagnostics",
                    &format!("saved support bundle {}", path.display()),
                );
            }
            Err(error) => {
                self.ui.diagnostics_msg = Some(format!("Could not save support bundle: {error}"));
            }
        }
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
        self.push_hook_config();
    }

    fn push_hook_config(&self) {
        let _ = self
            .hook_cfg
            .send(HookConfig::Bindings(hotkeys::default_bindings(
                &self.settings,
            )));
        let _ = self.hook_cfg.send(HookConfig::DoubleTapLock(
            self.settings.general.double_tap_lock || self.settings.general.double_tap_only,
        ));
        let _ = self.hook_cfg.send(HookConfig::HoldThroughKeys(
            self.settings.labs.hold_through_keys,
        ));
        let _ = self
            .hook_cfg
            .send(HookConfig::ShareShortcut(self.settings.labs.share_shortcut));
    }

    pub fn save_settings(&mut self) {
        if let Err(error) = self.settings.save(&self.paths) {
            self.toast(format!("Could not save settings: {error}"));
        }
        self.push_hook_config();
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
        // Signal Studio installs its dark palette regardless of this choice;
        // the setting is kept for compatibility with saved configuration.
        let chosen = if self.settings.labs.appearance {
            match self.settings.labs.appearance_theme.as_str() {
                "dark" => true,
                "light" => false,
                _ => false,
            }
        } else {
            match self.settings.general.theme {
                berlivo_core::settings::ThemeChoice::Dark => true,
                berlivo_core::settings::ThemeChoice::Light => false,
                berlivo_core::settings::ThemeChoice::System => false,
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
        if !platform::restore_window("Berlivo") {
            // Not parked (for example launched hidden and not yet parked):
            // make sure winit's visibility flag is on.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        if self.tray_hint_pending {
            self.tray_hint_pending = false;
            self.toast(
                "Berlivo keeps running in the tray — click the tray icon or press your shortcut anytime.",
            );
            self.log_event("tray", "first-run tray hint shown");
        }
        ctx.request_repaint();
    }

    pub fn hide_window(&mut self, ctx: &egui::Context) {
        // Persist the window size/position before parking moves it off-screen.
        self.capture_window_placement();
        self.flush_window_placement(true);
        if !self.settings.general.tray_hint_shown {
            self.settings.general.tray_hint_shown = true;
            self.tray_hint_pending = true;
            let _ = self.settings.save(&self.paths);
            self.log_event("tray", "first hide to tray; hint queued");
        }
        self.window_hidden = true;
        // Park off-screen with no taskbar button instead of winit Visible(false):
        // a hidden winit window stops receiving RedrawRequested, which froze
        // tray/shortcut/API commands until the window was shown again.
        if platform::park_window("Berlivo") {
            self.window_parked = true;
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        ctx.request_repaint();
    }

    /// Quit from any UI/API/tray path, saving the window placement first.
    fn request_quit(&mut self, ctx: &egui::Context) {
        self.capture_window_placement();
        self.flush_window_placement(true);
        self.quitting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn capture_window_placement(&mut self) -> bool {
        if self.window_hidden || self.window_parked {
            return false;
        }
        let Some(current) = platform::window_placement("Berlivo") else {
            return false;
        };
        if self.settings.window_placement == Some(current) {
            return false;
        }
        self.settings.window_placement = Some(current);
        self.window_placement_dirty_since = Some(Instant::now());
        true
    }

    /// Write the window placement once it has been stable for a moment (or
    /// immediately when `force` is set, e.g. before hiding or quitting).
    fn flush_window_placement(&mut self, force: bool) {
        let Some(since) = self.window_placement_dirty_since else {
            return;
        };
        if !force && since.elapsed() < Duration::from_millis(700) {
            return;
        }
        match self.settings.save(&self.paths) {
            Ok(()) => {
                self.window_placement_dirty_since = None;
                let saved: Option<WindowPlacement> = self.settings.window_placement;
                self.log_event("window", &format!("saved placement {saved:?}"));
            }
            Err(error) => {
                if force {
                    self.window_placement_dirty_since = None;
                    self.log_event("window", &format!("saving placement failed: {error}"));
                }
            }
        }
    }

    /// Current tray state derived from the dictation engine and meeting recorder.
    fn tray_status(&self) -> TrayStatus {
        if self.state == EngineState::Recording {
            TrayStatus::Recording
        } else if self.meeting_recorder.is_some() {
            TrayStatus::MeetingRecording
        } else if self.state == EngineState::Transcribing {
            TrayStatus::Transcribing
        } else {
            TrayStatus::Idle
        }
    }

    fn sync_tray(&mut self) {
        let status = self.tray_status();
        if let Some(tray) = self.tray.as_mut() {
            tray.sync(status);
        }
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
        self.push_hook_config();
    }

    /// Put the low-level hook into recorder mode. The hook forwards exact
    /// virtual keys (including left/right modifiers) and swallows them, so a
    /// modifier-only gesture such as right Alt can be captured without reaching
    /// other apps.
    fn begin_shortcut_capture(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.capture_rx = Some(rx);
        self.capture_state = ShortcutCapture::default();
        let _ = self
            .hook_cfg
            .send(HookConfig::Capture(Some(hotkeys::CaptureSink::new(
                tx,
                ctx.clone(),
            ))));
    }

    fn stop_shortcut_capture(&mut self) {
        if self.capture_rx.take().is_some() {
            let _ = self.hook_cfg.send(HookConfig::Capture(None));
        }
        self.capture_state = ShortcutCapture::default();
    }

    fn finish_shortcut_capture(&mut self, target: CaptureTarget, binding: String) {
        if hotkeys::parse_binding(&binding).is_none() {
            self.toast("That key combination can't be used as a shortcut.");
            self.ui.capture_target = None;
            self.stop_shortcut_capture();
            return;
        }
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
        self.stop_shortcut_capture();
        self.toast("Shortcut saved.");
    }

    #[cfg(windows)]
    fn pump_shortcut_capture(&mut self, ctx: &egui::Context, target: CaptureTarget) {
        if self.capture_rx.is_none() {
            self.begin_shortcut_capture(ctx);
        }
        // Never leave the global hook swallowing keys while another app is
        // focused; a click-away simply cancels the recording.
        if !ctx.input(|i| i.focused) {
            self.ui.capture_target = None;
            self.stop_shortcut_capture();
            return;
        }
        let mut step = None;
        if let Some(receiver) = self.capture_rx.as_ref() {
            while let Ok(event) = receiver.try_recv() {
                let outcome = self
                    .capture_state
                    .feed(event, matches!(target, CaptureTarget::Cancel));
                if outcome != CaptureStep::Pending {
                    step = Some(outcome);
                    break;
                }
            }
        }
        match step {
            Some(CaptureStep::Complete(binding)) => self.finish_shortcut_capture(target, binding),
            Some(CaptureStep::Cancelled) => {
                self.ui.capture_target = None;
                self.stop_shortcut_capture();
            }
            Some(CaptureStep::Unsupported) => {
                self.toast("That key can't be used as a shortcut.");
                self.ui.capture_target = None;
                self.stop_shortcut_capture();
            }
            _ => {}
        }
    }

    #[cfg(not(windows))]
    fn pump_shortcut_capture(&mut self, _ctx: &egui::Context, target: CaptureTarget) {
        // Without a low-level hook, fall back to egui's key events. egui does
        // not report bare modifiers or their physical side, so modifier-only
        // and left/right bindings can only be used from a settings file there.
        let event = _ctx.input(|i| {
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
        if let Some(binding) = ui::binding_from_egui(key, mods) {
            self.finish_shortcut_capture(target, binding);
        }
    }

    fn handle_commands(&mut self, ctx: &egui::Context) {
        while let Ok(command) = self.cmd_rx.try_recv() {
            match command {
                AppCommand::Hotkey(action, kind) => self.handle_hotkey(ctx, action, kind),
                AppCommand::Hud(action) => self.handle_hud(ctx, action),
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
                WorkerEvent::MeetingLive {
                    meeting_id,
                    start_ms,
                    text,
                    error,
                } => self.handle_meeting_live(meeting_id, start_ms, text, error),
                WorkerEvent::MeetingImported(result) => match result {
                    Ok(id) => {
                        self.meetings =
                            MeetingStore::load(&self.settings.meetings_dir(&self.paths));
                        self.ui.meeting_selected = Some(id.clone());
                        self.ui.meeting_msg = Some(format!("Imported audio as meeting {id}."));
                    }
                    Err(error) => self.ui.meeting_msg = Some(format!("Import failed: {error}")),
                },
                WorkerEvent::CaptureDone(result) => self.handle_capture_done(result),
                WorkerEvent::HistoryRetranscribed { id, result } => {
                    self.handle_history_retranscribed(id, result)
                }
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
                    match self.stop_recording(false, false) {
                        Ok(()) => self.log_event("tray", "stopped dictation"),
                        Err(error) => self.log_event("tray", &format!("stop failed: {error}")),
                    }
                } else if self.state == EngineState::Idle {
                    match self.start_recording(
                        false,
                        true,
                        true,
                        None,
                        None,
                        None,
                        None,
                        HotkeyAction::Main,
                    ) {
                        Ok(()) => self.log_event("tray", "started dictation"),
                        Err(error) => {
                            self.log_event("tray", &format!("start failed: {error}"));
                            self.toast(format!("Could not start dictation: {error}"));
                        }
                    }
                } else {
                    self.log_event("tray", "dictation busy; tray toggle ignored");
                }
            }
            TrayAction::PasteLast => {
                let _ = self.paste_last();
            }
            TrayAction::Quit => {
                self.request_quit(ctx);
            }
        }
    }

    // ------------------------------------------------------------------
    // Microphone lifecycle, HUD actions, call detection, meeting live text

    fn warm_mic(&mut self) {
        if self.idle_mic.is_some() || std::env::var("BERLIVO_DEV_WAV").is_ok() {
            return;
        }
        if self.settings.audio.release_microphone_while_idle
            || self.settings.audio.keep_microphone_open_seconds == 0
        {
            return;
        }
        match MicRecorder::open(
            self.settings.audio.microphone.as_deref(),
            self.settings.audio.avoid_bluetooth_microphone,
        ) {
            Ok(mic) => {
                self.idle_mic = Some(mic);
                self.idle_mic_since = Some(Instant::now());
            }
            Err(error) => crate::hotkeys::log_line(&format!("mic warm-up skipped: {error}")),
        }
    }

    fn retire_mic(&mut self, recorder: MicRecorder) {
        if self.settings.audio.release_microphone_while_idle
            || self.settings.audio.keep_microphone_open_seconds == 0
        {
            recorder.close();
        } else {
            recorder.set_muted(false);
            self.idle_mic = Some(recorder);
            self.idle_mic_since = Some(Instant::now());
        }
    }

    fn take_recorded_audio(&mut self, tail_ms: u64) -> Option<RecordedAudio> {
        if let Some(audio) = self.dev_audio.take() {
            return Some(audio);
        }
        let recorder = self.recorder.take()?;
        if tail_ms > 0 {
            std::thread::sleep(Duration::from_millis(tail_ms.min(2000)));
        }
        let audio = recorder.end_recording();
        self.retire_mic(recorder);
        Some(audio)
    }

    fn end_audio_behavior(&mut self) {
        crate::windows_audio::restore_audio_behavior(self.audio_restore.take());
        if let Some(recorder) = &self.meeting_recorder {
            recorder.set_muted(false);
        }
    }

    fn handle_hud(&mut self, _ctx: &egui::Context, action: HudAction) {
        match action {
            HudAction::Stop => {
                if self.state == EngineState::Recording {
                    let _ = self.stop_recording(false, false);
                }
            }
            HudAction::Cancel => {
                if self.state == EngineState::Recording {
                    let _ = self.stop_recording(true, false);
                }
            }
        }
    }

    fn tick_meeting_live(&mut self) {
        if !self.settings.meetings.live_transcription
            || self.meeting_live_inflight
            || self.meeting_recorder.is_none()
        {
            return;
        }
        if self.meeting_live_last.elapsed() < Duration::from_millis(2500) {
            return;
        }
        let Some((chunk, start_ms, total_ms, id, language)) = (|| {
            let recorder = self.meeting_recorder.as_ref()?;
            let snapshot = recorder.snapshot_active();
            let total_ms = snapshot.duration_ms();
            if total_ms < 2200 {
                return None;
            }
            if self.meeting_live_sent_ms > 0
                && total_ms.saturating_sub(self.meeting_live_sent_ms) < 1800
            {
                return None;
            }
            let start_ms = if self.meeting_live_sent_ms == 0 {
                0
            } else {
                self.meeting_live_sent_ms.saturating_sub(400)
            };
            let channels = usize::from(snapshot.channels.max(1));
            let start_sample = ((start_ms as usize * snapshot.sample_rate as usize / 1000)
                * channels)
                .min(snapshot.samples.len());
            let chunk = RecordedAudio {
                samples: snapshot.samples[start_sample..].to_vec(),
                sample_rate: snapshot.sample_rate,
                channels: snapshot.channels,
            };
            if chunk.duration_ms() < 500 {
                return None;
            }
            let meeting = self.active_meeting.as_ref()?;
            let language = if meeting.language == "auto" {
                None
            } else {
                Some(meeting.language.clone())
            };
            Some((chunk, start_ms, total_ms, meeting.id.clone(), language))
        })() else {
            return;
        };
        self.meeting_live_inflight = true;
        self.meeting_live_last = Instant::now();
        self.meeting_live_sent_ms = total_ms;
        let settings = self.settings.clone();
        let secrets = self.secrets_store.load();
        let quota = self.paths.quota_file.clone();
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            engine::run_meeting_live(id, start_ms, chunk, settings, secrets, language, quota, tx);
        });
    }

    fn handle_meeting_live(
        &mut self,
        meeting_id: String,
        start_ms: u64,
        text: String,
        error: Option<String>,
    ) {
        self.meeting_live_inflight = false;
        if let Some(error) = error {
            crate::hotkeys::log_line(&format!("meeting live chunk failed: {error}"));
            return;
        }
        if self.active_meeting.as_ref().map(|m| m.id.as_str()) != Some(meeting_id.as_str()) {
            return;
        }
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let before = self.meeting_live_text.clone();
        self.meeting_live_chunks
            .push((start_ms, trimmed.to_owned()));
        self.meeting_live_chunks.sort_by_key(|(start, _)| *start);
        // Deduplicate overlapping text from the 400 ms overlap.
        let mut merged = String::new();
        for (_, chunk) in &self.meeting_live_chunks {
            for word in chunk.split_whitespace() {
                if !merged.is_empty() {
                    merged.push(' ');
                }
                merged.push_str(word);
            }
        }
        self.meeting_live_text = merged;
        if self.settings.labs.meeting_radar {
            let terms: Vec<String> = if self.settings.labs.meeting_radar_terms.is_empty() {
                self.settings
                    .vocabulary
                    .iter()
                    .map(|v| v.term.clone())
                    .collect()
            } else {
                self.settings.labs.meeting_radar_terms.clone()
            };
            let lower_before = before.to_lowercase();
            let lower_now = self.meeting_live_text.to_lowercase();
            for term in terms {
                let t = term.trim().to_lowercase();
                if !t.is_empty() && !lower_before.contains(&t) && lower_now.contains(&t) {
                    self.toast(format!("Meeting radar: “{}” heard.", term.trim()));
                    self.log_event("meeting", &format!("radar term heard: {term}"));
                }
            }
        }
    }

    fn tick_call_detection(&mut self) {
        if !self.settings.meetings.enabled || self.last_call_poll.elapsed() < Duration::from_secs(2)
        {
            return;
        }
        self.last_call_poll = Instant::now();
        let detected = platform::detect_call_apps();
        self.handle_call_detected(detected);
    }

    fn handle_call_detected(&mut self, detected: Vec<(String, String)>) {
        let primary = detected.first().cloned();
        let previous = self.detected_call.clone();
        match &primary {
            Some((key, _label)) => {
                let changed = previous.as_ref().map(|(k, _)| k) != Some(key);
                let idle = self.active_meeting.is_none()
                    && self.meeting_recorder.is_none()
                    && self.meeting_transcribing.is_none();
                if changed && idle && self.settings.meetings.enabled {
                    let policy = berlivo_core::meetings::call_policy(&self.settings, key);
                    match policy.as_str() {
                        "always_record" => {
                            self.log_event(
                                "meeting",
                                &format!("call detected ({key}); auto-recording"),
                            );
                            self.ui.call_prompt = None;
                            let _ = self.start_meeting_recording();
                        }
                        "never_offer" => {
                            self.ui.call_prompt = None;
                        }
                        _ => {
                            self.log_event(
                                "meeting",
                                &format!("call detected ({key}); offering to record"),
                            );
                            self.ui.call_prompt = primary.clone();
                        }
                    }
                }
            }
            None => {
                self.ui.call_prompt = None;
                if previous.is_some()
                    && self.meeting_recorder.is_some()
                    && (self.settings.meetings.stop_when_call_ends
                        || self.settings.labs.stop_any_call_recording)
                {
                    self.log_event("meeting", "call ended; stopping meeting recording");
                    let _ = self.stop_meeting_recording();
                }
            }
        }
        self.detected_call = primary;
    }

    fn handle_capture_done(&mut self, result: Result<PathBuf, String>) {
        match result {
            Ok(path) if path.as_os_str().is_empty() => {
                self.ui.capture_msg = Some("Screenshot copied to the clipboard.".into());
                self.log_event("capture", "copied screenshot to clipboard");
            }
            Ok(path) => {
                let label = path.to_string_lossy().into_owned();
                self.ui.screenshot_latest = Some(label.clone());
                self.ui.capture_msg = Some(format!("Saved screenshot to {label}"));
                self.log_event("capture", &format!("saved screenshot {label}"));
            }
            Err(error) => {
                self.ui.capture_msg = Some(format!("Screenshot failed: {error}"));
            }
        }
    }

    fn push_mic_muted_for_dictation(&mut self) {
        if (self.settings.labs.meeting_microphone_mute
            || self.settings.labs.meeting_exclude_dictation)
            && self.meeting_recorder.is_some()
        {
            if let Some(recorder) = &self.meeting_recorder {
                recorder.set_muted(true);
            }
        }
    }

    // ------------------------------------------------------------------
    // History extras: playback, re-transcription, learned corrections

    pub fn play_history_audio(&mut self, id: u64) -> Result<(), String> {
        let path = self
            .history
            .entries
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.recording.clone())
            .ok_or_else(|| "recording not kept for this entry".to_owned())?;
        let path = PathBuf::from(path);
        if !path.exists() {
            return Err("kept recording file is missing".into());
        }
        crate::windows_audio::stop_sound();
        if crate::windows_audio::play_wav_async(&path) {
            self.toast("Playing kept recording.");
            Ok(())
        } else {
            Err("could not play recording".into())
        }
    }

    pub fn stop_history_audio(&mut self) {
        crate::windows_audio::stop_sound();
    }

    pub fn retranscribe_history(&mut self, id: u64) {
        let Some(entry) = self.history.entries.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        let Some(bytes) = self.history.recording_bytes(id) else {
            self.toast("Kept audio is missing for this entry.");
            return;
        };
        let settings = self.settings.clone();
        let secrets = self.secrets_store.load();
        let quota = self.paths.quota_file.clone();
        let tx = self.worker_tx.clone();
        self.history_retranscribing_id = Some(id);
        self.ui.history_retranscribing = true;
        self.toast("Re-transcribing kept audio with the current model…");
        std::thread::spawn(move || {
            let result =
                (|| -> Result<(String, String, String, String, Option<String>, u64), String> {
                    // Kept recordings are already 16 kHz mono WAV written by the app.
                    let decoded =
                        berlivo_core::audio::decode_wav(&bytes).map_err(|e| e.to_string())?;
                    let wav = bytes.clone();
                    let duration_ms = decoded.duration_ms();
                    let harness = Harness::new(settings.harness_policy(), secrets, Some(quota));
                    let language = entry.language.clone().filter(|l| {
                        !l.eq_ignore_ascii_case("auto") && !l.eq_ignore_ascii_case("multi")
                    });
                    let request = SttRequest {
                        audio: wav,
                        filename: "history-retranscribe.wav".into(),
                        model: String::new(),
                        language: language.clone(),
                        language_hints: Vec::new(),
                        prompt: None,
                        vocabulary: settings.vocabulary.iter().map(|v| v.term.clone()).collect(),
                        timestamps: false,
                        diarize: false,
                        mode: TranscriptionMode::Verbatim,
                        duration_ms,
                    };
                    let outcome = harness.transcribe(request).map_err(|e| e.to_string())?;
                    let mode = postprocess::select_mode(
                        &settings,
                        Some(&entry.application),
                        entry.browser_host.as_deref(),
                    )
                    .clone();
                    let options = ProcessOptions {
                        language: outcome.result.language.clone().unwrap_or_else(|| {
                            entry.language.clone().unwrap_or_else(|| "auto".into())
                        }),
                        raw_mode: false,
                        labs: settings.labs.clone(),
                        output: settings.output.clone(),
                        mode,
                        vocabulary: settings.vocabulary.clone(),
                        clipboard_text: None,
                        cjk_spacing: true,
                    };
                    let raw = outcome.result.text.trim().to_owned();
                    let final_text = postprocess::finalize(&raw, &options);
                    Ok((
                        final_text,
                        raw,
                        outcome.result.provider.as_str().to_owned(),
                        outcome.result.model.clone(),
                        outcome.result.language.clone(),
                        outcome.result.latency_ms,
                    ))
                })();
            let _ = tx.send(WorkerEvent::HistoryRetranscribed { id, result });
        });
    }

    fn handle_history_retranscribed(
        &mut self,
        id: u64,
        result: Result<(String, String, String, String, Option<String>, u64), String>,
    ) {
        self.history_retranscribing_id = None;
        self.ui.history_retranscribing = false;
        match result {
            Ok((final_text, raw, provider, model, language, latency_ms)) => {
                if let Some(entry) = self.history.entries.iter_mut().find(|e| e.id == id) {
                    entry.final_text = final_text;
                    entry.raw_text = Some(raw);
                    entry.provider = Some(provider);
                    entry.model = Some(model);
                    if language.is_some() {
                        entry.language = language;
                    }
                    entry.latency_ms = latency_ms;
                }
                let _ = self.history.save(self.settings.history.retention);
                self.toast("Re-transcribed kept audio.");
                self.log_event("history", &format!("re-transcribed entry {id}"));
            }
            Err(error) => {
                self.toast(format!("Re-transcribe failed: {error}"));
            }
        }
    }

    /// Apply the user's edited text for a History entry and learn a
    /// replacement rule from the differing words (Output fixes lab).
    pub fn apply_history_correction(&mut self, id: u64) {
        let Some(index) = self.history.entries.iter().position(|e| e.id == id) else {
            return;
        };
        let original = self.history.entries[index].final_text.clone();
        let corrected = self.ui.history_fix_text.trim().to_owned();
        if corrected.is_empty() {
            self.toast("Corrected text is empty.");
            return;
        }
        let mut learned = None;
        if self.settings.labs.output_fixes && corrected != original {
            if let Some(rule) = postprocess::correction_replacement(&original, &corrected) {
                let exists = self
                    .settings
                    .dictation_processing
                    .default_mode
                    .replacements
                    .iter()
                    .any(|r| {
                        r.matched_phrase.eq_ignore_ascii_case(&rule.matched_phrase)
                            && r.output == rule.output
                    });
                if !exists {
                    self.settings
                        .dictation_processing
                        .default_mode
                        .replacements
                        .push(rule.clone());
                    self.save_settings();
                    learned = Some(rule);
                }
            }
        }
        self.history.entries[index].final_text = corrected;
        let _ = self.history.save(self.settings.history.retention);
        self.ui.history_fix_id = None;
        self.ui.history_fix_text.clear();
        if let Some(rule) = learned {
            self.toast(format!(
                "Saved correction and learned “{}” → “{}”.",
                rule.matched_phrase, rule.output
            ));
        } else {
            self.toast("Corrected history entry saved.");
        }
    }

    /// Import an audio file as a finished meeting (diarized when enabled).
    pub fn import_audio_as_meeting(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Audio",
                &["wav", "mp3", "m4a", "ogg", "flac", "webm", "mp4"],
            )
            .pick_file()
        else {
            return;
        };
        self.ui.meeting_msg = Some("Importing and transcribing audio…".into());
        let settings = self.settings.clone();
        let secrets = self.secrets_store.load();
        let quota = self.paths.quota_file.clone();
        let dir = self.settings.meetings_dir(&self.paths);
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                let wav = berlivo_core::audio::file_to_wav_16k(&path).map_err(|e| e.to_string())?;
                let decoded = berlivo_core::audio::decode_wav(&wav).map_err(|e| e.to_string())?;
                let duration_ms = decoded.duration_ms();
                let mut store = MeetingStore::load(&dir);
                let mut meeting = store
                    .create("auto", "imported")
                    .map_err(|e| e.to_string())?;
                meeting.title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Imported audio".into());
                meeting.status = MeetingStatus::Transcribing;
                meeting.ended_at_ms = Some(now_ms());
                meeting.duration_ms = duration_ms;
                store.upsert(meeting.clone()).map_err(|e| e.to_string())?;
                let harness = Harness::new(settings.harness_policy(), secrets, Some(quota));
                let mut policy = settings.harness_policy();
                policy.selected = ModelSelection::new(
                    ProviderId::Gemini,
                    settings.providers.gemini.default_speech_model.clone(),
                );
                policy.fallback_chain = vec![ProviderId::Gemini, ProviderId::Groq];
                harness.set_policy(policy);
                let request = SttRequest {
                    audio: wav.clone(),
                    filename: "meeting-import.wav".into(),
                    model: String::new(),
                    language: None,
                    language_hints: Vec::new(),
                    prompt: None,
                    vocabulary: settings.vocabulary.iter().map(|v| v.term.clone()).collect(),
                    timestamps: true,
                    diarize: settings.meetings.diarization,
                    mode: TranscriptionMode::Verbatim,
                    duration_ms,
                };
                let outcome = harness.transcribe(request).map_err(|e| e.to_string())?;
                let mut speaker_segments = segments_from_provider(
                    &outcome.result,
                    settings.meetings.diarization,
                    "imported",
                );
                if settings.meetings.speaker_names {
                    berlivo_core::meetings::label_speakers(&mut speaker_segments, false);
                }
                finish_transcription(&mut store, &mut meeting, &outcome.result, &wav, &settings)
                    .map_err(|e| e.to_string())?;
                if !speaker_segments.is_empty() {
                    meeting.segments = speaker_segments;
                }
                meeting.title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| meeting.title.clone());
                store.upsert(meeting.clone()).map_err(|e| e.to_string())?;
                Ok(meeting.id)
            })();
            let _ = tx.send(WorkerEvent::MeetingImported(result));
        });
    }

    pub fn stats_for_period(&self, since_ms: i64) -> berlivo_core::history::HistoryStats {
        let now = now_ms();
        self.history.stats_with_rollup(
            since_ms,
            now,
            self.settings.general.typing_wpm,
            Some(&self.usage_rollup),
        )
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
        // Double-tap only applies to hold-style shortcuts: a single tap is
        // ignored; double-tapping starts hands-free and double-tapping again
        // stops.
        let double_tap_only = self.settings.general.double_tap_only
            && !toggle_mode
            && Self::action_uses_double_tap(action);
        match kind {
            HotkeyKind::Pressed => {
                if double_tap_only {
                    return;
                }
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
                if double_tap_only {
                    return;
                }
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
                if double_tap_only {
                    if self.state == EngineState::Recording {
                        let _ = self.stop_recording(false, false);
                    } else if self.state == EngineState::Idle {
                        let _ =
                            self.start_recording(raw, true, true, None, None, None, None, action);
                    }
                    return;
                }
                if self.state == EngineState::Recording {
                    if let Some(meta) = &mut self.rec_meta {
                        meta.locked = true;
                    }
                    self.toast("Hands-free: press the shortcut again or click Stop when finished.");
                } else if self.state == EngineState::Idle {
                    let _ = self.start_recording(raw, false, true, None, None, None, None, action);
                }
            }
        }
    }

    fn action_uses_double_tap(action: HotkeyAction) -> bool {
        matches!(action, HotkeyAction::Main | HotkeyAction::Second)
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
        mut language_override: Option<String>,
        mut model_override: Option<String>,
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
        // Per-app model switching (Modes › Speech) and Windows keyboard-layout
        // switching fill any override the caller did not set.
        if model_override.is_none() && language_override.is_none() {
            if self.settings.labs.app_model_switching {
                let mode = postprocess::select_mode(&self.settings, Some(&target.exe_name), None);
                if let Some(speech) = &mode.speech {
                    if !speech.model.trim().is_empty() {
                        model_override = Some(speech.model.clone());
                    }
                    if !speech.language.trim().is_empty()
                        && !speech.language.eq_ignore_ascii_case("auto")
                    {
                        language_override = Some(speech.language.clone());
                    }
                }
            }
            if model_override.is_none() && self.settings.labs.keyboard_model_switching_enabled {
                if let Some(layout) = platform::foreground_keyboard_layout() {
                    if let Some(mapping) = self
                        .settings
                        .labs
                        .keyboard_model_switching_mappings
                        .iter()
                        .find(|(key, _)| normalize_layout_id(key) == normalize_layout_id(&layout))
                        .map(|(_, value)| value.clone())
                    {
                        if !mapping.model.trim().is_empty() {
                            model_override = Some(mapping.model.clone());
                        }
                        if !mapping.language.trim().is_empty()
                            && !mapping.language.eq_ignore_ascii_case("auto")
                        {
                            language_override = Some(mapping.language.clone());
                        }
                    }
                }
            }
        }
        if let Ok(path) = std::env::var("BERLIVO_DEV_WAV") {
            // Developer end-to-end test: feed a WAV file in place of the mic.
            let wav = berlivo_core::audio::file_to_wav_16k(std::path::Path::new(&path))
                .map_err(|e| e.to_string())?;
            let recorded = engine::wav_to_recorded(&wav).map_err(|e| e.to_string())?;
            self.dev_audio = Some(recorded);
            self.recorder = None;
        } else {
            // Reuse the kept-open microphone (with its 320 ms pre-roll ring)
            // when it matches the configured device; otherwise open a fresh one.
            let desired = self
                .settings
                .audio
                .microphone
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let reusable = self.idle_mic.take().filter(|mic| match desired {
                Some(wanted) => mic
                    .device_name
                    .to_lowercase()
                    .contains(&wanted.to_lowercase()),
                None => true,
            });
            let recorder = if let Some(mic) = reusable {
                mic.set_muted(false);
                mic.begin_recording();
                mic
            } else {
                match MicRecorder::start(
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
                }
            };
            if self.settings.audio.microphone.is_none() {
                let name = recorder.device_name.clone();
                self.log_event("audio", &format!("recording on {name}"));
            }
            self.recorder = Some(recorder);
        }
        // What other audio does while dictating (duck/mute/pause).
        self.audio_restore = crate::windows_audio::apply_audio_behavior(
            self.settings.audio.recording_audio_behavior,
            self.settings.audio.recording_duck_volume,
        );
        self.push_mic_muted_for_dictation();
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
        let tail_ms = if cancel {
            0
        } else {
            self.settings.audio.release_tail_ms
        };
        let audio = self
            .take_recorded_audio(tail_ms)
            .ok_or_else(|| "recorder missing".to_string())?;
        self.end_audio_behavior();
        let duration_ms = audio.duration_ms();
        self.last_recording_elapsed = Duration::from_millis(duration_ms);
        hotkeys::set_recording_active(false);
        self.live_inflight = false;
        self.live_words.clear();
        self.rec_started = None;
        let keep_cancelled =
            cancel && self.settings.labs.keep_cancelled_words && duration_ms >= 120;
        if cancel && !keep_cancelled {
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
        if !keep_cancelled && duration_ms < 120 {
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
            cancelled: keep_cancelled,
        };
        self.state = EngineState::Transcribing;
        self.busy_label = if keep_cancelled {
            "Cancelled recording · transcribing…".into()
        } else if self.settings.routing.smart_code_switch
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
            if keep_cancelled {
                platform::Tone::Cancel
            } else {
                platform::Tone::Stop
            },
            &self.settings.audio.sound_theme,
            self.settings.audio.sound_effect_volume,
        );
        let _ = (started, auto);
        self.log_event(
            "dictation",
            if keep_cancelled {
                "cancelled recording kept; transcribing"
            } else {
                "recording stopped; transcribing"
            },
        );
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
        // History entry (+ kept recording). Cancelled recordings kept through
        // Labs › Keep cancelled words are stored with kind "cancelled" and are
        // never pasted.
        let keep_recording = self.settings.labs.keep_recordings;
        let entry = HistoryEntry {
            id: 0,
            timestamp_ms: done.started_at_ms,
            application: done.application.clone(),
            browser_host: done.browser_host.clone(),
            mode: done.mode_name.clone(),
            kind: if done.cancelled {
                "cancelled".into()
            } else {
                "dictation".into()
            },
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
        self.usage_rollup.record(
            done.started_at_ms,
            done.final_text.split_whitespace().count(),
            done.duration_ms,
        );
        let _ = self
            .usage_rollup
            .save(&self.paths.local_dir.join("usage.json"));
        if done.cancelled {
            self.last_error = None;
            self.log_event(
                "dictation",
                &format!(
                    "kept cancelled words ({} chars)",
                    done.final_text.chars().count()
                ),
            );
            if let Some(reply) = reply.take() {
                let _ = reply.send(Ok(json!({
                    "ok": true,
                    "cancelled": true,
                    "status": "cancelled",
                    "history_id": id,
                    "text": done.final_text,
                })));
            }
            return;
        }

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
        if self.meeting_recorder.is_some()
            || self.meeting_system.is_some()
            || self.meeting_transcribing.is_some()
        {
            return Err("a meeting is already recording or transcribing".into());
        }
        if !self.settings.meetings.enabled {
            return Err("Meetings is turned off in Settings".into());
        }
        // Audio source choice: microphone only, system loopback only, or both.
        let choice = self
            .settings
            .labs
            .meeting_audio_source_choice
            .trim()
            .to_ascii_lowercase();
        let choice = match choice.as_str() {
            "microphone" | "mic" => "microphone",
            "system" | "loopback" => "system",
            _ => "all",
        };
        let mut recorder = None;
        let mut system = None;
        let source = match choice {
            "system" => {
                let capture = crate::windows_audio::LoopbackCapture::start(None)
                    .map_err(|e| format!("system audio: {e}"))?;
                system = Some(capture);
                "system"
            }
            "microphone" => {
                let mic = MicRecorder::start(
                    self.settings.audio.microphone.as_deref(),
                    self.settings.audio.avoid_bluetooth_microphone,
                )
                .map_err(|e| format!("microphone: {e}"))?;
                recorder = Some(mic);
                "microphone"
            }
            _ => {
                let mic = MicRecorder::start(
                    self.settings.audio.microphone.as_deref(),
                    self.settings.audio.avoid_bluetooth_microphone,
                )
                .map_err(|e| format!("microphone: {e}"))?;
                recorder = Some(mic);
                match crate::windows_audio::LoopbackCapture::start(None) {
                    Ok(capture) => system = Some(capture),
                    Err(error) => self.log_event(
                        "meeting",
                        &format!("system audio unavailable; microphone only: {error}"),
                    ),
                }
                if system.is_some() {
                    "microphone+system"
                } else {
                    "microphone"
                }
            }
        };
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
            .create(&language, source)
            .map_err(|e| e.to_string())?;
        self.ui.meeting_selected = Some(meeting.id.clone());
        self.active_meeting = Some(meeting);
        self.meeting_recorder = recorder;
        self.meeting_system = system;
        self.meeting_started = Some(Instant::now());
        self.meeting_live_text.clear();
        self.meeting_live_chunks.clear();
        self.meeting_live_sent_ms = 0;
        self.meeting_live_inflight = false;
        self.meeting_live_last = Instant::now() - Duration::from_secs(10);
        self.log_event("meeting", &format!("recording started ({source})"));
        Ok(())
    }

    pub fn stop_meeting_recording(&mut self) -> Result<(), String> {
        let recorder = self.meeting_recorder.take();
        let system = self.meeting_system.take();
        if recorder.is_none() && system.is_none() {
            return Err("no meeting is recording".into());
        }
        let system_audio = system.map(|capture| capture.stop());
        let (audio, system_track) = match recorder {
            Some(recorder) => (recorder.end_recording(), system_audio),
            None => (
                system_audio.unwrap_or(RecordedAudio {
                    samples: Vec::new(),
                    sample_rate: 16_000,
                    channels: 1,
                }),
                None,
            ),
        };
        let duration_ms = audio
            .duration_ms()
            .max(system_track.as_ref().map(|s| s.duration_ms()).unwrap_or(0));
        self.meeting_started = None;
        self.meeting_live_inflight = false;
        let Some(mut meeting) = self.active_meeting.take() else {
            return Err("active meeting missing".into());
        };
        if duration_ms < 500 {
            meeting.status = MeetingStatus::Failed;
            meeting.error = Some("recording was too short".into());
            meeting.ended_at_ms = Some(now_ms());
            let _ = self.meetings.upsert(meeting);
            self.meeting_live_text.clear();
            return Err("meeting recording was too short".into());
        }
        meeting.ended_at_ms = Some(now_ms());
        meeting.duration_ms = duration_ms;
        meeting.status = MeetingStatus::Transcribing;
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
                id,
                audio,
                system_track,
                settings,
                secrets,
                language,
                vocabulary,
                quota,
                tx,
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
        self.meeting_system = None;
        self.meeting_started = None;
        self.meeting_live_inflight = false;
        self.meeting_live_text.clear();
        self.meeting_live_chunks.clear();
        if let Some(meeting) = self.active_meeting.take() {
            let _ = self.meetings.delete(&meeting.id);
        }
        self.log_event("meeting", "recording discarded");
    }

    fn handle_meeting_finished(&mut self, finished: MeetingFinished) {
        self.meeting_transcribing = None;
        self.meeting_live_inflight = false;
        self.meeting_live_text.clear();
        self.meeting_live_chunks.clear();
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
        // Merged You/Them turns from the microphone + system-audio tracks.
        if !finished.segments.is_empty() {
            meeting.segments = finished.segments.clone();
        }
        if let Some(system_wav) = &finished.system_wav {
            let folder = berlivo_core::meetings::meeting_dir(&store.dir, &meeting.id);
            if std::fs::create_dir_all(&folder).is_ok()
                && std::fs::write(folder.join("system.wav"), system_wav).is_ok()
            {
                meeting.system_file = Some("system.wav".into());
            }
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
        let timer = self.settings.capture.timer_seconds.min(10);
        let copy_only = self.settings.capture.copy_only;
        let tx = self.worker_tx.clone();
        self.ui.capture_msg = Some(if timer > 0 {
            format!("Capturing in {timer}s…")
        } else {
            "Capturing screen…".into()
        });
        std::thread::spawn(move || {
            if timer > 0 {
                std::thread::sleep(Duration::from_secs(timer));
            }
            let result = if copy_only {
                platform::copy_screen_to_clipboard()
                    .map(|_| PathBuf::new())
                    .map_err(|e| e.to_string())
            } else {
                platform::take_screenshot(&folder, copy).map_err(|e| e.to_string())
            };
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
        let cache_path = updates::check_cache_path(&self.paths.update_dir);
        let tx = self.worker_tx.clone();
        std::thread::spawn(move || {
            // Network first (API, then Atom feed). If both fail, a fresh cached
            // result from the last successful check is used with a cache note.
            let result = updates::check_for_update_cached(VERSION, &settings, &cache_path)
                .map_err(|e| e.to_string());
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
                self.request_quit(ctx);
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
            speech_model: mode
                .speech
                .as_ref()
                .map(|s| s.model.clone())
                .unwrap_or_default(),
            speech_language: mode
                .speech
                .as_ref()
                .map(|s| s.language.clone())
                .unwrap_or_default(),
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
        mode.speech =
            if editor.speech_model.trim().is_empty() && editor.speech_language.trim().is_empty() {
                None
            } else {
                Some(berlivo_core::settings::ModelSwitchOther {
                    model: editor.speech_model.trim().to_owned(),
                    language: if editor.speech_language.trim().is_empty() {
                        "auto".into()
                    } else {
                        editor.speech_language.trim().to_owned()
                    },
                })
            };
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
                self.request_quit(ctx);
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
            ("GET", "/dictations") | ("GET", "/transcriptions") | ("GET", "/history") => {
                let limit = _query
                    .and_then(|q| {
                        q.split('&')
                            .find_map(|pair| pair.strip_prefix("limit="))
                            .and_then(|v| v.parse::<usize>().ok())
                    })
                    .unwrap_or(50)
                    .min(500);
                let entries: Vec<Value> = self
                    .history
                    .entries
                    .iter()
                    .take(limit)
                    .map(|e| {
                        json!({
                            "id": e.id,
                            "timestamp_ms": e.timestamp_ms,
                            "application": e.application,
                            "browser_host": e.browser_host,
                            "mode": e.mode,
                            "kind": e.kind,
                            "final_text": e.final_text,
                            "raw_text": e.raw_text,
                            "provider": e.provider,
                            "model": e.model,
                            "language": e.language,
                            "duration_ms": e.duration_ms,
                            "latency_ms": e.latency_ms,
                            "has_recording": e.recording.is_some(),
                        })
                    })
                    .collect();
                send(
                    reply,
                    Ok(
                        json!({"ok": true, "version": 1, "count": entries.len(), "dictations": entries.clone(), "transcriptions": entries}),
                    ),
                );
            }
            ("GET", "/models") => {
                let selection = self.effective_model();
                let models: Vec<Value> = speech_catalog()
                    .into_iter()
                    .map(|m| {
                        let key = format!("{}/{}", m.provider.as_str(), m.id);
                        json!({
                            "key": key,
                            "provider": m.provider,
                            "id": m.id,
                            "name": m.name,
                            "description": m.description,
                            "speed": m.speed_label,
                            "quality": m.quality_label,
                            "supports_timestamps": m.supports_timestamps,
                            "supports_diarization": m.supports_diarization,
                            "supports_vocabulary": m.supports_vocabulary,
                            "selected": key == selection.key(),
                        })
                    })
                    .collect();
                send(
                    reply,
                    Ok(json!({
                        "ok": true,
                        "resolved": false,
                        "selected": selection.key(),
                        "language": self.effective_language(),
                        "speech": models,
                        "text": [
                            {"key": format!("gemini/{}", berlivo_core::llm::DEFAULT_GEMINI_LLM), "role": "rewrite/cleanup"},
                            {"key": format!("groq/{}", berlivo_core::llm::DEFAULT_GROQ_LLM), "role": "fallback"},
                        ],
                    })),
                );
            }
            ("GET", "/streams") | ("GET", "/events") => {
                let kind_filter = _query.and_then(|q| {
                    q.split('&')
                        .find_map(|pair| pair.strip_prefix("type="))
                        .map(str::to_owned)
                });
                let events: Vec<Value> = self
                    .recent_events
                    .iter()
                    .rev()
                    .filter(|(_, kind, _)| kind_filter.as_deref().is_none_or(|k| k == kind))
                    .take(100)
                    .map(|(ts, kind, message)| json!({"ts": ts, "type": kind, "message": message}))
                    .collect();
                send(
                    reply,
                    Ok(json!({
                        "ok": true,
                        "stream": "berlivo-events",
                        "version": 1,
                        "snapshot": true,
                        "state": self.state_label(),
                        "events": events,
                    })),
                );
            }
            ("POST", "/control") => {
                let action = body
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let params = body.get("params").cloned().unwrap_or_else(|| body.clone());
                let as_bool = |key: &str| params.get(key).and_then(Value::as_bool).unwrap_or(false);
                let as_str = |key: &str| params.get(key).and_then(Value::as_str).map(str::to_owned);
                let result: Result<Value, String> = match action.as_str() {
                    "status" | "get_status" => Ok(self.status_json()),
                    "dictation.start" | "dictation_start" | "start" => self
                        .start_recording(
                            as_bool("raw"),
                            true,
                            false,
                            None,
                            as_str("language"),
                            as_str("model"),
                            None,
                            HotkeyAction::Main,
                        )
                        .map(|_| json!({"ok": true, "state": self.state_label()})),
                    "dictation.stop" | "dictation_stop" | "stop" => {
                        if self.state == EngineState::Recording {
                            self.stop_recording(false, false)
                                .map(|_| json!({"ok": true, "state": self.state_label()}))
                        } else {
                            Ok(json!({"ok": true, "state": self.state_label()}))
                        }
                    }
                    "dictation.cancel" | "cancel" => {
                        if self.state == EngineState::Recording {
                            self.stop_recording(true, false)
                                .map(|_| json!({"ok": true, "cancelled": true}))
                        } else {
                            Ok(json!({"ok": true, "cancelled": false}))
                        }
                    }
                    "dictation.toggle" | "toggle" => {
                        if self.state == EngineState::Recording {
                            self.stop_recording(false, false)
                                .map(|_| json!({"ok": true, "state": self.state_label()}))
                        } else {
                            self.start_recording(
                                as_bool("raw"),
                                true,
                                false,
                                None,
                                as_str("language"),
                                as_str("model"),
                                None,
                                HotkeyAction::Main,
                            )
                            .map(|_| json!({"ok": true, "state": self.state_label()}))
                        }
                    }
                    "paste_last" | "paste-last" => self.paste_last().map(|_| json!({"ok": true})),
                    "meeting.record" | "meeting_record" => self
                        .start_meeting_recording()
                        .map(|_| json!({"ok": true, "status": "recording"})),
                    "meeting.stop" | "meeting_stop" => self
                        .stop_meeting_recording()
                        .map(|_| json!({"ok": true, "status": "stopping"})),
                    "meeting.cancel" => {
                        self.cancel_meeting_recording();
                        Ok(json!({"ok": true}))
                    }
                    "window.show" | "show_window" => {
                        self.show_window(ctx);
                        Ok(json!({"ok": true}))
                    }
                    "window.hide" | "hide_window" => {
                        self.hide_window(ctx);
                        Ok(json!({"ok": true}))
                    }
                    "pane" | "open_pane" => {
                        let pane = match as_str("pane").unwrap_or_default().to_ascii_lowercase().as_str() {
                            "history" => Some(Pane::History),
                            "vocabulary" => Some(Pane::Vocabulary),
                            "modes" => Some(Pane::Modes),
                            "meetings" => Some(Pane::Meetings),
                            "capture" => Some(Pane::Capture),
                            "models" => Some(Pane::Models),
                            "labs" => Some(Pane::Labs),
                            "settings" => Some(Pane::Settings),
                            "about" => Some(Pane::About),
                            "dictate" => Some(Pane::Dictate),
                            _ => None,
                        };
                        match pane {
                            Some(pane) => {
                                self.ui.pane = pane;
                                self.show_window(ctx);
                                Ok(json!({"ok": true, "pane": format!("{pane:?}").to_lowercase()}))
                            }
                            None => Err("unknown pane (use dictate, history, vocabulary, modes, meetings, capture, models, labs, settings, about)".into()),
                        }
                    }
                    "settings.reload" | "reload" => {
                        self.reload_settings();
                        Ok(json!({"ok": true}))
                    }
                    "history.clear" => {
                        let count = self.history.entries.len() as u64;
                        self.history.clear();
                        let _ = self.history.save(self.settings.history.retention);
                        self.last_result = None;
                        self.ui.selected_history = None;
                        Ok(json!({"ok": true, "cleared": count}))
                    }
                    "onboarding.replay" => {
                        self.ui.onboarding_step = Some(0);
                        self.show_window(ctx);
                        Ok(json!({"ok": true}))
                    }
                    "keyboard.layout" => Ok(json!({
                        "ok": true,
                        "layout": platform::foreground_keyboard_layout(),
                    })),
                    "keyboard.switch" => {
                        let layout = as_str("layout").unwrap_or_default();
                        if layout.trim().is_empty() {
                            Err("keyboard.switch needs params.layout, e.g. \"0x0409\"".into())
                        } else if platform::switch_foreground_keyboard_layout(&layout) {
                            Ok(json!({"ok": true, "layout": layout}))
                        } else {
                            Err("could not switch the foreground window's keyboard layout".into())
                        }
                    }
                    "quit" => {
                        self.request_quit(ctx);
                        Ok(json!({"ok": true}))
                    }
                    other => Err(format!(
                        "unknown control action: {other} (try status, dictation.start/stop/toggle/cancel, paste_last, meeting.record/stop/cancel, window.show/hide, pane, settings.reload, history.clear, onboarding.replay, quit)"
                    )),
                };
                send(reply, result);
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
        // Keep the tray tooltip/icon/menu and saved window placement in sync
        // with the live state (both are no-ops when nothing changed).
        self.sync_tray();
        self.capture_window_placement();
        self.flush_window_placement(false);
        let gain = 0.35 + self.settings.audio.sensitivity.clamp(0.0, 1.0) * 1.9;
        if self.state == EngineState::Recording {
            self.level = self
                .recorder
                .as_ref()
                .map(|r| (r.level() * gain).clamp(0.0, 1.0))
                .unwrap_or(0.0);
        } else {
            self.level = 0.0;
        }
        self.meeting_level = self
            .meeting_recorder
            .as_ref()
            .map(|r| (r.level() * gain).clamp(0.0, 1.0))
            .or_else(|| {
                self.meeting_system
                    .as_ref()
                    .map(|s| (s.level() * gain).clamp(0.0, 1.0))
            })
            .unwrap_or(0.0);
        // Drop an idle kept-open microphone after keep_microphone_open_seconds.
        if let (Some(since), Some(_)) = (self.idle_mic_since, self.idle_mic.as_ref()) {
            let keep = self.settings.audio.keep_microphone_open_seconds.max(1);
            if since.elapsed() > Duration::from_secs(keep) {
                if let Some(mic) = self.idle_mic.take() {
                    mic.close();
                }
                self.idle_mic_since = None;
            }
        }
        self.tick_meeting_live();
        self.tick_call_detection();
        if let Some((_, at)) = &self.ui.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.ui.toast = None;
            }
        }
        let busy = self.state != EngineState::Idle
            || self.meeting_recorder.is_some()
            || self.meeting_system.is_some()
            || self.meeting_transcribing.is_some()
            || self.ui.update.checking
            || self.ui.update.downloading
            || self.ui.providers.refreshing
            || self.ui.history_retranscribing;
        if busy {
            // Active recording/transcribing/background work keeps the 33 ms cadence.
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.window_parked {
            // Parked in the tray while idle: UiSender already wakes egui
            // immediately for tray, hotkey, local-API and HUD commands, so the
            // timer only serves call detection (every 2 s). Without meeting
            // detection no timer is scheduled at all.
            if self.settings.meetings.enabled {
                ctx.request_repaint_after(Duration::from_millis(2000));
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    /// Floating always-on-top Signal Studio HUD rendered in its own transparent
    /// immediate viewport while recording, transcribing or recording a meeting.
    fn render_hud(&mut self, ctx: &egui::Context) {
        use views::hud::{HudModel, HudState};

        // Developer-only preview of the clean bar (screenshots / visual QA):
        // `BERLIVO_HUD_PREVIEW=rec|proc|done|idle|classic-...`.
        let hud_preview = std::env::var("BERLIVO_HUD_PREVIEW").ok();
        let recording = self.state == EngineState::Recording;
        let transcribing = self.state == EngineState::Transcribing;
        let meeting_recording = self.meeting_recorder.is_some();
        let meeting_only = meeting_recording && self.state == EngineState::Idle;
        let busy = recording || transcribing || meeting_recording;

        // Start (and clear) a UI-only 900 ms "Done" settle after the engine
        // returns to idle; engine state and worker logic stay untouched.
        if self.hud_prev_busy && !busy {
            self.hud_done_until = Some(Instant::now() + Duration::from_millis(900));
        }
        self.hud_prev_busy = busy;
        let settling = match self.hud_done_until {
            Some(until) if Instant::now() < until => true,
            Some(_) => {
                self.hud_done_until = None;
                false
            }
            None => false,
        };

        if !(busy || settling || hud_preview.is_some())
            || (hud_preview.is_none()
                && matches!(
                    self.settings.general.indicator_position,
                    berlivo_core::settings::IndicatorPosition::Hidden
                ))
        {
            views::hud::hide(ctx);
            return;
        }

        let mut state = if recording || meeting_recording {
            HudState::Recording
        } else if transcribing {
            HudState::Processing
        } else if settling {
            HudState::Done
        } else {
            HudState::Idle
        };
        // Preview tokens: any of `rec`, `proc`, `done`, `idle`, `classic`, `bottom`
        // joined with `-` (e.g. `classic-rec`, `bottom-proc`, `classic-bottom-idle`).
        let preview_tokens: Vec<&str> = hud_preview
            .as_deref()
            .map(|p| {
                p.split(['-', ',', '+', ' '])
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let has = |token: &str| preview_tokens.contains(&token);
        if hud_preview.is_some() {
            if has("rec") {
                state = HudState::Recording;
            } else if has("proc") {
                state = HudState::Processing;
            } else if has("done") {
                state = HudState::Done;
            } else if has("idle") || has("classic") || has("bottom") {
                state = HudState::Idle;
            }
        }

        let elapsed = if hud_preview.is_some() {
            Duration::from_secs(14)
        } else if recording {
            self.rec_started.map(|t| t.elapsed()).unwrap_or_default()
        } else if meeting_only {
            self.meeting_started
                .map(|t| t.elapsed())
                .unwrap_or_default()
        } else {
            self.last_recording_elapsed
        };
        let classic = self.settings.labs.classic_indicator
            || hud_preview
                .as_deref()
                .is_some_and(|p| p.contains("classic"));
        let position = match hud_preview.as_deref() {
            Some(p) if p.contains("bottom") => berlivo_core::settings::IndicatorPosition::Bottom,
            Some(_) => berlivo_core::settings::IndicatorPosition::Top,
            None => self.settings.general.indicator_position,
        };
        let model = HudModel {
            state,
            elapsed,
            level: if hud_preview.is_some() {
                0.62
            } else if meeting_only {
                self.meeting_level
            } else {
                self.level
            },
            classic,
            position,
            geometry: self.hud_geometry,
        };
        // Same-frame HUD: the clean bar is painted in a private egui context,
        // rasterised on the CPU and uploaded straight to the layered desktop
        // window (per-pixel alpha shadow, zero readback latency, focusable
        // for Enter/Space/Esc).
        views::hud::render_hud(ctx, model);
    }

    fn handle_key_capture(&mut self, ctx: &egui::Context) {
        let Some(target) = self.ui.capture_target.clone() else {
            self.stop_shortcut_capture();
            return;
        };
        self.pump_shortcut_capture(ctx, target);
    }
}

fn settings_path_from_quota(quota_path: &std::path::Path) -> PathBuf {
    quota_path.with_file_name("models-cache.json")
}

/// Normalize Windows keyboard layout ids ("0x409", "00000409", "{0409}") to
/// a 4-digit uppercase hex string so mappings match regardless of input form.
fn normalize_layout_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    match u32::from_str_radix(&cleaned, 16) {
        Ok(value) => format!("{:04X}", value & 0xFFFF),
        Err(_) => cleaned.to_ascii_uppercase(),
    }
}

impl eframe::App for BerlivoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Launch-at-login / `berlivo start` starts with ViewportBuilder visible=false.
        // On the first frame park it off-screen as a shown tool window so the
        // update loop keeps running for tray, hotkey and local-API commands.
        if self.window_hidden {
            if !self.window_parked {
                if platform::park_window("Berlivo") {
                    self.window_parked = true;
                }
            } else {
                // Winit may re-apply its own flags/position after the first-frame
                // park on a `visible = false` launch; keep the tool window parked.
                platform::ensure_parked("Berlivo");
            }
        }
        // Re-apply the saved placement in exact physical pixels once the window
        // exists: clamps to the nearest monitor work area (multi-monitor/DPI)
        // and restores the maximized state.
        if !self.initial_placement_applied {
            self.initial_placement_applied = true;
            if !self.window_hidden {
                if let Some(saved) = self.settings.window_placement {
                    if let Some(applied) = platform::apply_saved_window_placement("Berlivo", &saved)
                    {
                        if applied != saved {
                            self.settings.window_placement = Some(applied);
                            self.window_placement_dirty_since = Some(Instant::now());
                        }
                    }
                }
            }
        }
        // Frameless main window: ask DWM for rounded corners once the window
        // exists (Windows 11; no-op on Windows 10, retried until it applies).
        let corner_id = egui::Id::new("berlivo-round-corners");
        if !ctx.data(|d| d.get_temp::<bool>(corner_id).unwrap_or(false))
            && platform::round_window_corners("Berlivo")
        {
            ctx.data_mut(|d| d.insert_temp(corner_id, true));
        }
        self.handle_key_capture(ctx);
        self.handle_close_request(ctx);
        self.handle_commands(ctx);
        self.handle_worker_events(ctx);
        self.tick_live_text();
        self.apply_theme(ctx, false);
        // While parked off-screen in the tray the main window is invisible, so
        // skip painting the full UI (the last presented frame stays parked).
        // Commands, timers, the tray sync and the floating HUD still run; the
        // next frame after show_window repaints the whole UI immediately.
        if !(self.window_hidden && self.window_parked) {
            ui::render(self, ctx);
        }
        self.render_hud(ctx);
        self.post_frame(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The main window's panels paint the studio backdrop across the whole
        // viewport themselves, so a transparent clear is safe and keeps the
        // frameless window corners composited cleanly.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_window_placement(true);
        let _ = std::fs::remove_file(&self.paths.local_api_file);
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_layout_id;

    #[test]
    fn normalizes_windows_keyboard_layout_ids() {
        assert_eq!(normalize_layout_id("0x0409"), "0409");
        assert_eq!(normalize_layout_id("0x409"), "0409");
        assert_eq!(normalize_layout_id("{00000409}"), "0409");
        assert_eq!(normalize_layout_id("00000411"), "0411");
        assert_eq!(normalize_layout_id("zz"), "");
    }
}
