//! Persisted Berlivo settings with Hex-compatible dotted keys where practical.

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::harness::{HarnessPolicy, ModelSelection};
use crate::paths::AppPaths;
use crate::provider::ProviderId;

/// Hold the shortcut while speaking, or press once to start and again to stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutMode {
    #[default]
    Hold,
    Toggle,
}

/// What other audio does while dictating.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBehavior {
    Mute,
    PauseMedia,
    DoNothing,
    #[default]
    Duck,
}

/// How readily vocabulary spellings are preferred.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VocabularyBoost {
    Off,
    Light,
    #[default]
    Normal,
    Strong,
}

impl VocabularyBoost {
    pub fn prompt_enabled(&self) -> bool {
        !matches!(self, VocabularyBoost::Off)
    }
}

/// The four dictation writing styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationStyle {
    #[default]
    Polished,
    Casual,
    Notes,
    Verbatim,
}

/// Retention period for history or meetings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Retention {
    Off,
    Day,
    Week,
    #[default]
    Month,
    Forever,
}

impl Retention {
    pub fn duration_ms(&self) -> Option<i64> {
        match self {
            Retention::Off | Retention::Forever => None,
            Retention::Day => Some(86_400_000),
            Retention::Week => Some(7 * 86_400_000),
            Retention::Month => Some(30 * 86_400_000),
        }
    }
}

/// Main window theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Resolves to the primary light "Got Wood?" theme.
    #[default]
    System,
    /// Secondary dark oak theme with the same embossed wood craft.
    Dark,
    /// Primary warm light-wood theme.
    Light,
}

/// Meeting note generation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummariesMode {
    #[default]
    #[serde(alias = "opencode")]
    Cloud,
    Off,
}

/// Update channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Dev,
}

/// Where the dictation indicator appears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorPosition {
    #[default]
    Top,
    Bottom,
    Hidden,
}

/// A vocabulary term and its "misheard as" spellings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VocabularyEntry {
    pub term: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds_like: Vec<String>,
}

impl VocabularyEntry {
    pub fn new(term: impl Into<String>) -> Self {
        Self {
            term: term.into().trim().to_owned(),
            sounds_like: Vec::new(),
        }
    }
}

/// One Output phrase replacement.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextReplacement {
    pub matched_phrase: String,
    pub output: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    /// `auto` lets the provider detect and code-switch.
    pub language: String,
    /// Selected speech model as `provider/model`.
    pub speech_model: String,
    pub shortcut_mode: ShortcutMode,
    pub double_tap_lock: bool,
    pub double_tap_only: bool,
    pub dictation_hotkey: String,
    pub paste_last_hotkey: Option<String>,
    pub cancel_hotkey: String,
    pub raw_dictation_hotkey: Option<String>,
    pub second_dictation_hotkey: Option<String>,
    pub model_switch_hotkey: Option<String>,
    pub model_switch_other: Option<ModelSwitchOther>,
    pub terminal_paste_hotkey: Option<String>,
    pub paste_with_shift: bool,
    pub hold_through_keys: bool,
    pub standalone_special_keys: bool,
    pub enable_on_launch: bool,
    pub onboarding_complete: bool,
    pub ui_language: Option<String>,
    pub theme: ThemeChoice,
    pub indicator_position: IndicatorPosition,
    pub typing_wpm: u32,
    /// Set after the first close-to-tray so the restore toast is shown once.
    pub tray_hint_shown: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            speech_model: "groq/whisper-large-v3-turbo".into(),
            shortcut_mode: ShortcutMode::Hold,
            double_tap_lock: true,
            double_tap_only: false,
            dictation_hotkey: "ctrl+shift+space".into(),
            paste_last_hotkey: Some("ctrl+alt+v".into()),
            cancel_hotkey: "escape".into(),
            raw_dictation_hotkey: None,
            second_dictation_hotkey: None,
            model_switch_hotkey: None,
            model_switch_other: None,
            terminal_paste_hotkey: None,
            paste_with_shift: false,
            hold_through_keys: false,
            standalone_special_keys: false,
            enable_on_launch: true,
            onboarding_complete: false,
            ui_language: Some("en".into()),
            theme: ThemeChoice::System,
            indicator_position: IndicatorPosition::Top,
            typing_wpm: 40,
            tray_hint_shown: false,
        }
    }
}

/// Last main-window placement in physical pixels (per-monitor DPI aware).
///
/// `x`/`y`/`width`/`height` describe the *normal* (restored) window rectangle,
/// so un-maximizing after a restart returns to the previous size even when
/// `maximized` is true. The app clamps it to a visible monitor work area on
/// launch before applying it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub maximized: bool,
}

/// The alternate model/language pair for the model-switch shortcut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSwitchOther {
    /// `provider/model`.
    pub model: String,
    pub language: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub microphone: Option<String>,
    pub avoid_bluetooth_microphone: bool,
    pub release_microphone_while_idle: bool,
    pub keep_microphone_open_seconds: u64,
    pub sound_effects: bool,
    pub sound_effect_volume: f32,
    pub sound_theme: String,
    pub recording_audio_behavior: AudioBehavior,
    pub recording_duck_volume: f32,
    /// Extra silence in milliseconds captured after releasing the shortcut.
    pub release_tail_ms: u64,
    /// Input sensitivity 0..1 for the VU meter / waveform display.
    pub sensitivity: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            microphone: None,
            avoid_bluetooth_microphone: true,
            release_microphone_while_idle: false,
            keep_microphone_open_seconds: 60,
            sound_effects: true,
            sound_effect_volume: 0.5,
            sound_theme: "classic".into(),
            recording_audio_behavior: AudioBehavior::Duck,
            recording_duck_volume: 0.2,
            release_tail_ms: 180,
            sensitivity: 0.5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputSettings {
    pub clean_up_what_i_say: bool,
    pub cloud_cleanup: bool,
    pub cleanup_model: Option<String>,
    pub rewrite_model: Option<String>,
    pub rewrite_deadline_seconds: u64,
    pub vocabulary_boost: VocabularyBoost,
    pub smart_spacing: bool,
    pub paste_delay_ms: u64,
    pub restore_clipboard: bool,
    /// Chinese script output: `none`, `simplified`, `traditional_tw`, `traditional_hk`.
    pub chinese_script: String,
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            clean_up_what_i_say: true,
            cloud_cleanup: false,
            cleanup_model: None,
            rewrite_model: None,
            rewrite_deadline_seconds: 30,
            vocabulary_boost: VocabularyBoost::Normal,
            smart_spacing: false,
            paste_delay_ms: 90,
            restore_clipboard: true,
            chinese_script: "none".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingSettings {
    /// Fallback order tried after the selected provider.
    pub chain: Vec<ProviderId>,
    /// Route Auto-language dictation to Gemini first when Groq is selected.
    pub smart_code_switch: bool,
    pub request_timeout_secs: u64,
    pub transient_retries: u32,
}

impl Default for RoutingSettings {
    fn default() -> Self {
        Self {
            chain: vec![ProviderId::Groq, ProviderId::Gemini],
            smart_code_switch: true,
            request_timeout_secs: 90,
            transient_retries: 1,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderSettings {
    pub enabled: bool,
    pub base_url: String,
    pub default_speech_model: String,
    pub default_llm_model: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProvidersSettings {
    pub groq: ProviderSettings,
    pub gemini: ProviderSettings,
}

impl Default for ProvidersSettings {
    fn default() -> Self {
        Self {
            groq: ProviderSettings {
                enabled: true,
                base_url: crate::groq::DEFAULT_BASE_URL.into(),
                default_speech_model: "whisper-large-v3-turbo".into(),
                default_llm_model: crate::llm::DEFAULT_GROQ_LLM.into(),
            },
            gemini: ProviderSettings {
                enabled: true,
                base_url: crate::gemini::DEFAULT_BASE_URL.into(),
                default_speech_model: "gemini-transcribe-1".into(),
                default_llm_model: crate::llm::DEFAULT_GEMINI_LLM.into(),
            },
        }
    }
}

/// AI rewrite settings for one mode.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DictationPostProcessing {
    pub enabled: bool,
    pub prompt: String,
    pub model: Option<String>,
    pub variant: Option<String>,
    pub deadline_seconds: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skip_under_words: u32,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

impl Default for DictationPostProcessing {
    fn default() -> Self {
        Self {
            enabled: false,
            prompt: "Rewrite the transcript into clear, natural text while preserving the speaker's intended meaning.".into(),
            model: None,
            variant: None,
            deadline_seconds: 30,
            skip_under_words: 0,
        }
    }
}

/// A processing mode (Global or scoped to applications/browser hosts).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DictationMode {
    pub name: String,
    pub applications: Vec<String>,
    pub browser_hosts: Vec<String>,
    pub replacements: Vec<TextReplacement>,
    pub transformations: Vec<String>,
    pub post_processing: DictationPostProcessing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<ModelSwitchOther>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vocabulary: Vec<VocabularyEntry>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub neutral_voice: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prompt_rewrite: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DictationProcessingSettings {
    pub default_mode: DictationMode,
    pub modes: Vec<DictationMode>,
}

impl Default for DictationProcessingSettings {
    fn default() -> Self {
        Self {
            default_mode: DictationMode {
                name: "Global".into(),
                ..Default::default()
            },
            modes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    pub retention: Retention,
    pub typing_wpm: u32,
    pub max_entries: usize,
    pub max_bytes: u64,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            retention: Retention::Month,
            typing_wpm: 40,
            max_entries: 10_000,
            max_bytes: 16 * 1024 * 1024,
        }
    }
}

/// Per-app call policy for meeting detection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeetingProvider {
    pub key: String,
    pub label: String,
    /// `ask`, `always_record` or `never_offer`.
    pub policy: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MeetingsSettings {
    pub enabled: bool,
    pub providers: Vec<MeetingProvider>,
    pub stop_when_call_ends: bool,
    pub live_transcription: bool,
    pub hotkey: Option<String>,
    pub output_folder: Option<String>,
    pub summaries: SummariesMode,
    pub summary_model: Option<String>,
    pub show_recording_indicator: bool,
    pub recording_indicator_corner: String,
    pub retention: Retention,
    pub audio_retention: Option<Retention>,
    pub speaker_names: bool,
    pub live_chapters: bool,
    pub tags_enabled: bool,
    pub retranscribe_enabled: bool,
    pub diarization: bool,
    pub default_policy: String,
    pub export_descriptive_filenames: bool,
    pub export_notes_file: bool,
}

impl Default for MeetingsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            providers: Vec::new(),
            stop_when_call_ends: false,
            live_transcription: true,
            hotkey: None,
            output_folder: None,
            summaries: SummariesMode::Cloud,
            summary_model: None,
            show_recording_indicator: true,
            recording_indicator_corner: "top_right".into(),
            retention: Retention::Month,
            audio_retention: None,
            speaker_names: true,
            live_chapters: true,
            tags_enabled: true,
            retranscribe_enabled: true,
            diarization: true,
            default_policy: "ask".into(),
            export_descriptive_filenames: false,
            export_notes_file: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureSettings {
    pub enabled: bool,
    pub hotkey: String,
    pub folder: Option<String>,
    pub copy_to_clipboard: bool,
    pub format: String,
    pub media_days: u32,
    pub bundle_days: u32,
    /// Which capture to take when the shortcut fires: `area`, `window`, `screen` or `pick`.
    pub kind: String,
    /// Picker countdown in seconds (0, 2, 3, 5 or 10).
    pub timer_seconds: u64,
    /// Save stills in Capture history / quick-access cards.
    pub history_enabled: bool,
    pub history_days: u64,
    /// Target for a finished still: `none`, `markup` or `pin`.
    pub destination: String,
    /// Copy without writing a file/history entry.
    pub copy_only: bool,
    /// Video screen recording (Labs › Screen recording): fps and max long edge.
    pub record_hotkey: Option<String>,
    pub record_fps: u32,
    pub record_mic: String,
    pub record_system_audio: bool,
    /// Annotate/OpenCode delivery endpoint (optional HTTP URL, empty = local only).
    pub delivery_url: Option<String>,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: "f9".into(),
            folder: None,
            copy_to_clipboard: true,
            format: "png".into(),
            media_days: 7,
            bundle_days: 30,
            kind: "area".into(),
            timer_seconds: 0,
            history_enabled: true,
            history_days: 7,
            destination: "none".into(),
            copy_only: false,
            record_hotkey: Some("ctrl+shift+5".into()),
            record_fps: 12,
            record_mic: "default".into(),
            record_system_audio: false,
            delivery_url: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalApiSettings {
    pub enabled: bool,
    pub allow_processing: bool,
    pub timestamps: bool,
}

impl Default for LocalApiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_processing: false,
            timestamps: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    pub channel: UpdateChannel,
    /// GitHub repository `owner/name` whose Releases publish Berlivo assets.
    pub repo: String,
    pub check_on_start: bool,
    pub auto_download: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::Stable,
            repo: "berliandro/berlivo".into(),
            check_on_start: true,
            auto_download: false,
        }
    }
}

/// Labs (experimental) switches. Windows-applicable Hex labs live here; the
/// full registry with platform-only entries is in `labs.rs`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Labs {
    pub live_text: bool,
    pub faster_live_text: bool,
    pub keyboard_model_switching_enabled: bool,
    pub keyboard_model_switching_mappings: BTreeMap<String, ModelSwitchOther>,
    pub app_model_switching: bool,
    pub model_switch_shortcut: bool,
    pub share_shortcut: bool,
    pub unload_idle: bool,
    pub unload_idle_minutes: String,
    pub keep_microphone_open: bool,
    pub keep_on_clipboard: bool,
    pub copy_only: bool,
    pub spoken_formatting: bool,
    pub filler_words: bool,
    pub tech_words: bool,
    pub italian_cleanup: bool,
    pub second_dictation_shortcut: bool,
    pub terminal_paste_shortcut: bool,
    pub spoken_symbols: bool,
    pub picker_sort_filter: bool,
    pub benchmark_details: bool,
    pub standalone_special_keys: bool,
    pub history_stats: bool,
    pub history_stats_strip: bool,
    pub skip_pauses: bool,
    pub output_fixes: bool,
    pub keep_recordings: bool,
    pub appearance: bool,
    pub appearance_theme: String,
    pub history_actions: bool,
    pub vocabulary_spellings: bool,
    pub sound_alike_vocabulary: bool,
    pub cancel_any_mode: bool,
    pub only_my_languages: bool,
    pub auto_languages: Vec<String>,
    pub new_settings_window: bool,
    pub new_settings_window_icons: String,
    pub skip_short_rewrites: bool,
    pub modes_editor: bool,
    pub drop_transcribe: bool,
    pub vocabulary_files: bool,
    pub signature: bool,
    pub signature_text: String,
    pub signature_same_line: bool,
    pub clipboard_phrase: bool,
    pub clipboard_phrase_text: String,
    pub dictation_style: bool,
    pub dictation_style_choice: DictationStyle,
    pub stop_phrase: bool,
    pub stop_phrase_text: String,
    pub hold_through_keys: bool,
    pub yolo_mode: bool,
    pub yolo_mode_apps: Vec<String>,
    pub classic_indicator: bool,
    pub rise_and_fall_sounds: bool,
    pub voice_prompt: bool,
    pub voice_prompt_phrase: String,
    pub copy_dictation_audio: bool,
    pub speaker_diarization: bool,
    pub meeting_retranscribe: bool,
    pub meeting_tags: bool,
    pub meeting_shortcut: bool,
    pub meeting_api_status: bool,
    pub meeting_lifecycle_events: bool,
    pub api_processing: bool,
    pub api_timestamps: bool,
    pub windows_proxy_sign_in: bool,
    pub keep_cancelled_words: bool,
    pub meeting_microphone_mute: bool,
    pub meeting_radar: bool,
    pub meeting_radar_terms: Vec<String>,
    pub meeting_audio_source: bool,
    pub meeting_audio_source_choice: String,
    pub meeting_exclude_dictation: bool,
    pub screenshots: bool,
    pub screen_recording: bool,
    pub unified_capture: bool,
    pub annotate_last_session: bool,
    pub annotate_repeat_send: bool,
    pub annotate_agent_tools: bool,
    pub copy_capture_zip: bool,
    pub stop_any_call_recording: bool,
    pub meet_app_speaker_names: bool,
    /// Allow `js:`/`ts:`/`cmd:` mode transformations to run external programs.
    pub custom_transforms: bool,
}

impl Default for Labs {
    fn default() -> Self {
        Self {
            live_text: false,
            faster_live_text: false,
            keyboard_model_switching_enabled: false,
            keyboard_model_switching_mappings: BTreeMap::new(),
            app_model_switching: false,
            model_switch_shortcut: false,
            share_shortcut: false,
            unload_idle: true,
            unload_idle_minutes: "5".into(),
            keep_microphone_open: false,
            keep_on_clipboard: false,
            copy_only: false,
            spoken_formatting: false,
            filler_words: true,
            tech_words: true,
            italian_cleanup: false,
            second_dictation_shortcut: false,
            terminal_paste_shortcut: false,
            spoken_symbols: false,
            picker_sort_filter: false,
            benchmark_details: false,
            standalone_special_keys: false,
            history_stats: false,
            history_stats_strip: false,
            skip_pauses: true,
            output_fixes: true,
            keep_recordings: true,
            appearance: false,
            appearance_theme: "system".into(),
            history_actions: false,
            vocabulary_spellings: false,
            sound_alike_vocabulary: false,
            cancel_any_mode: false,
            only_my_languages: false,
            auto_languages: Vec::new(),
            new_settings_window: false,
            new_settings_window_icons: "all".into(),
            skip_short_rewrites: false,
            modes_editor: false,
            drop_transcribe: false,
            vocabulary_files: false,
            signature: false,
            signature_text: "Sent from Berlivo".into(),
            signature_same_line: false,
            clipboard_phrase: false,
            clipboard_phrase_text: "my clipboard".into(),
            dictation_style: false,
            dictation_style_choice: DictationStyle::Polished,
            stop_phrase: false,
            stop_phrase_text: "stop dictation".into(),
            hold_through_keys: false,
            yolo_mode: false,
            yolo_mode_apps: Vec::new(),
            classic_indicator: false,
            rise_and_fall_sounds: false,
            voice_prompt: false,
            voice_prompt_phrase: "rewrite this".into(),
            copy_dictation_audio: false,
            speaker_diarization: true,
            meeting_retranscribe: true,
            meeting_tags: true,
            meeting_shortcut: false,
            meeting_api_status: false,
            meeting_lifecycle_events: false,
            api_processing: false,
            api_timestamps: true,
            windows_proxy_sign_in: false,
            keep_cancelled_words: false,
            meeting_microphone_mute: false,
            meeting_radar: false,
            meeting_radar_terms: Vec::new(),
            meeting_audio_source: false,
            meeting_audio_source_choice: "all".into(),
            meeting_exclude_dictation: false,
            screenshots: false,
            screen_recording: false,
            unified_capture: false,
            annotate_last_session: false,
            annotate_repeat_send: false,
            annotate_agent_tools: false,
            copy_capture_zip: false,
            stop_any_call_recording: false,
            meet_app_speaker_names: false,
            custom_transforms: false,
        }
    }
}

/// All persisted settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub general: GeneralSettings,
    pub audio: AudioSettings,
    pub output: OutputSettings,
    pub routing: RoutingSettings,
    pub providers: ProvidersSettings,
    pub dictation_processing: DictationProcessingSettings,
    pub history: HistorySettings,
    pub vocabulary: Vec<VocabularyEntry>,
    pub meetings: MeetingsSettings,
    pub capture: CaptureSettings,
    pub local_api: LocalApiSettings,
    pub updates: UpdateSettings,
    pub labs: Labs,
    /// Last main-window size/position/maximized state; `None` centers the
    /// default 1200×760 window on the primary work area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_placement: Option<WindowPlacement>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            general: GeneralSettings::default(),
            audio: AudioSettings::default(),
            output: OutputSettings::default(),
            routing: RoutingSettings::default(),
            providers: ProvidersSettings::default(),
            dictation_processing: DictationProcessingSettings::default(),
            history: HistorySettings::default(),
            vocabulary: Vec::new(),
            meetings: MeetingsSettings::default(),
            capture: CaptureSettings::default(),
            local_api: LocalApiSettings::default(),
            updates: UpdateSettings::default(),
            labs: Labs::default(),
            window_placement: None,
        }
    }
}

impl Settings {
    /// Load settings, returning defaults when the file does not exist.
    pub fn load(paths: &AppPaths) -> Result<Self> {
        let path = &paths.settings_file;
        if !path.exists() {
            return Ok(Self::default());
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let settings: Settings =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        Ok(settings)
    }

    /// Persist settings atomically.
    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        paths.write_json(&paths.settings_file, self)
    }

    /// Selected speech model parsed from `general.speech_model`.
    pub fn model_selection(&self) -> ModelSelection {
        parse_model_key(&self.general.speech_model)
            .unwrap_or_else(|| ModelSelection::new(ProviderId::Groq, "whisper-large-v3-turbo"))
    }

    /// Selected text model for cleanup/rewrite, or the fast Gemini default.
    pub fn text_selection(&self, cleanup: bool) -> ModelSelection {
        let raw = if cleanup {
            &self.output.cleanup_model
        } else {
            &self.output.rewrite_model
        };
        raw.as_deref().and_then(parse_model_key).unwrap_or_else(|| {
            ModelSelection::new(ProviderId::Gemini, crate::llm::DEFAULT_GEMINI_LLM)
        })
    }

    /// Build the harness policy from settings.
    pub fn harness_policy(&self) -> HarnessPolicy {
        let mut models = BTreeMap::new();
        models.insert(
            ProviderId::Groq,
            self.providers.groq.default_speech_model.clone(),
        );
        models.insert(
            ProviderId::Gemini,
            self.providers.gemini.default_speech_model.clone(),
        );
        let mut base_urls = BTreeMap::new();
        base_urls.insert(ProviderId::Groq, self.providers.groq.base_url.clone());
        base_urls.insert(ProviderId::Gemini, self.providers.gemini.base_url.clone());
        let mut enabled = BTreeMap::new();
        enabled.insert(ProviderId::Groq, self.providers.groq.enabled);
        enabled.insert(ProviderId::Gemini, self.providers.gemini.enabled);
        HarnessPolicy {
            selected: self.model_selection(),
            fallback_chain: self.routing.chain.clone(),
            smart_code_switch: self.routing.smart_code_switch,
            models,
            base_urls,
            enabled,
            timeout: std::time::Duration::from_secs(self.routing.request_timeout_secs.max(5)),
            transient_retries: self.routing.transient_retries.min(3),
            only_my_languages: self.labs.only_my_languages,
            language_hints: self.labs.auto_languages.clone(),
        }
    }

    /// Resolve a Hex CLI lab id or `labs.*` key to a canonical settings path.
    pub fn lab_setting_path(id_or_key: &str) -> Option<String> {
        let key = normalize_lab_key(id_or_key);
        let special = match key.as_str() {
            "terminal_paste" => Some("general.paste_with_shift"),
            "keyboard_model_switching" => Some("labs.keyboard_model_switching_enabled"),
            "special_keys" => Some("labs.standalone_special_keys"),
            _ => None,
        };
        if let Some(path) = special {
            return Some(path.to_owned());
        }
        // Known non-toggleable registry entries return None; labs struct fields win.
        let root = serde_json::to_value(Labs::default()).ok()?;
        let obj = root.as_object()?;
        obj.keys()
            .find(|k| normalize_lab_key(k) == key)
            .map(|k| format!("labs.{k}"))
    }

    /// Whether a lab switch is on; supports Hex CLI lab ids and setting names.
    pub fn lab_enabled(&self, id_or_key: &str) -> Option<bool> {
        let path = Self::lab_setting_path(id_or_key)?;
        self.get_path(&path).ok()?.as_bool()
    }

    /// Turn a lab on/off by Hex CLI lab id (e.g. `copy-only`) or setting key.
    pub fn set_lab(&mut self, id_or_key: &str, enabled: bool) -> Result<()> {
        let Some(path) = Self::lab_setting_path(id_or_key) else {
            bail!("unknown or unavailable lab: {id_or_key}");
        };
        self.set_path(&path, Value::Bool(enabled))
    }

    /// Get a setting by canonical or Hex-compatible dotted key.
    pub fn get_path(&self, key: &str) -> Result<Value> {
        let path = canonical_path(key)?;
        let root = serde_json::to_value(self)?;
        let value = root
            .pointer(&format!("/{}", path.replace('.', "/")))
            .cloned()
            .with_context(|| format!("unknown setting: {key}"))?;
        Ok(value)
    }

    /// Set a setting by canonical or Hex-compatible dotted key.
    pub fn set_path(&mut self, key: &str, input: Value) -> Result<()> {
        let path = canonical_path(key)?;
        let mut root = serde_json::to_value(&*self)?;
        let parts: Vec<&str> = path.split('.').collect();
        let (leaf, parents) = parts.split_last().context("empty setting path")?;
        let mut cursor = &mut root;
        for part in parents {
            cursor = cursor
                .get_mut(*part)
                .with_context(|| format!("unknown setting: {key}"))?;
        }
        let obj = cursor
            .as_object_mut()
            .with_context(|| format!("setting parent is not an object: {key}"))?;
        if !obj.contains_key(*leaf) {
            bail!("unknown setting: {key}");
        }
        let existing = obj.get(*leaf).cloned().unwrap_or(Value::Null);
        let value = coerce_value(&existing, input, key)?;
        obj.insert((*leaf).to_owned(), value);
        *self = serde_json::from_value(root)
            .with_context(|| format!("invalid value for setting {key}"))?;
        Ok(())
    }

    /// Resolve relative paths for meetings / captures.
    pub fn meetings_dir(&self, paths: &AppPaths) -> std::path::PathBuf {
        self.meetings
            .output_folder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| paths.meetings_dir.clone())
    }

    /// Add or merge a vocabulary term; returns true when something changed.
    pub fn add_vocabulary(&mut self, term: &str, sounds_like: &[String]) -> bool {
        let term = term.trim();
        if term.is_empty() {
            return false;
        }
        let mut changed = false;
        let entry = if let Some(existing) = self
            .vocabulary
            .iter_mut()
            .find(|v| v.term.eq_ignore_ascii_case(term))
        {
            existing
        } else {
            self.vocabulary.push(VocabularyEntry::new(term));
            changed = true;
            self.vocabulary.last_mut().expect("just pushed")
        };
        for spelling in sounds_like {
            let spelling = spelling.trim();
            if spelling.is_empty() || spelling.eq_ignore_ascii_case(&entry.term) {
                continue;
            }
            if !entry
                .sounds_like
                .iter()
                .any(|s| s.eq_ignore_ascii_case(spelling))
            {
                entry.sounds_like.push(spelling.to_owned());
                changed = true;
            }
        }
        changed
    }

    /// Remove a term by case-insensitive name; returns true when removed.
    pub fn remove_vocabulary(&mut self, term: &str) -> bool {
        let before = self.vocabulary.len();
        self.vocabulary
            .retain(|v| !v.term.eq_ignore_ascii_case(term.trim()));
        self.vocabulary.len() != before
    }
}

/// Normalize a lab id/key for matching (`copy-only` == `copy_only`).
pub fn normalize_lab_key(key: &str) -> String {
    key.trim()
        .trim_start_matches("labs.")
        .replace('-', "_")
        .to_ascii_lowercase()
}

/// Parse `provider/model`; returns `None` for malformed or unsupported names.
pub fn parse_model_key(raw: &str) -> Option<ModelSelection> {
    let (provider, model) = raw.trim().split_once('/')?;
    let provider: ProviderId = provider.parse().ok()?;
    let model = model.trim();
    if model.is_empty() {
        return None;
    }
    Some(ModelSelection::new(provider, model))
}

/// Map Hex-style setting keys onto Berlivo's canonical dotted paths. Paths that
/// already start with a top-level Berlivo group pass through unchanged.
pub fn canonical_path(key: &str) -> Result<String> {
    let key = key.trim();
    if key.is_empty() {
        bail!("setting key is empty");
    }
    let direct_groups = [
        "general.",
        "audio.",
        "output.",
        "routing.",
        "providers.",
        "dictation_processing.",
        "history.",
        "vocabulary",
        "meetings.",
        "capture.",
        "local_api.",
        "updates.",
        "labs.",
        "version",
    ];
    if direct_groups
        .iter()
        .any(|g| key == g.trim_end_matches('.') || key.starts_with(g))
    {
        // Normalize the few nested Hex-style paths stored flat in our structs.
        let special = [
            (
                "meetings.export.descriptive_filenames",
                "meetings.export_descriptive_filenames",
            ),
            ("meetings.export.notes_file", "meetings.export_notes_file"),
            (
                "keyboard_model_switching.enabled",
                "labs.keyboard_model_switching_enabled",
            ),
            (
                "keyboard_model_switching.mappings",
                "labs.keyboard_model_switching_mappings",
            ),
            ("capture.routing", "capture.folder"),
        ];
        for (from, to) in special {
            if key == from {
                return Ok(to.to_owned());
            }
        }
        return Ok(key.to_owned());
    }
    let alias = match key {
        "dictation_hotkey" => "general.dictation_hotkey",
        "shortcut_mode" => "general.shortcut_mode",
        "double_tap_lock" => "general.double_tap_lock",
        "double_tap_only" => "general.double_tap_only",
        "paste_last_hotkey" => "general.paste_last_hotkey",
        "cancel_hotkey" => "general.cancel_hotkey",
        "raw_dictation_hotkey" => "general.raw_dictation_hotkey",
        "second_dictation_hotkey" => "general.second_dictation_hotkey",
        "model_switch_hotkey" => "general.model_switch_hotkey",
        "model_switch_other" => "general.model_switch_other",
        "terminal_paste_hotkey" => "general.terminal_paste_hotkey",
        "paste_with_shift" => "general.paste_with_shift",
        "hold_through_keys" => "general.hold_through_keys",
        "standalone_special_keys" => "general.standalone_special_keys",
        "enable_on_launch" => "general.enable_on_launch",
        "ui_language" => "general.ui_language",
        "indicator_position" => "general.indicator_position",
        "typing_wpm" => "general.typing_wpm",
        "transcription.model" => "general.speech_model",
        "transcription.language" => "general.language",
        "microphone" => "audio.microphone",
        "avoid_bluetooth_microphone" => "audio.avoid_bluetooth_microphone",
        "release_microphone_while_idle" => "audio.release_microphone_while_idle",
        "sound_effects" => "audio.sound_effects",
        "sound_effect_volume" => "audio.sound_effect_volume",
        "sound_theme" => "audio.sound_theme",
        "recording_audio_behavior" => "audio.recording_audio_behavior",
        "recording_duck_volume" => "audio.recording_duck_volume",
        "sensitivity" => "audio.sensitivity",
        "microphone_sensitivity" => "audio.sensitivity",
        "release_tail_ms" => "audio.release_tail_ms",
        "keep_microphone_open_seconds" => "audio.keep_microphone_open_seconds",
        "clean_up_what_i_say" => "output.clean_up_what_i_say",
        "vocabulary_boost" => "output.vocabulary_boost",
        "chinese_script" => "output.chinese_script",
        "transcription.chinese_script" => "output.chinese_script",
        "smart_spacing" => "output.smart_spacing",
        "history_retention" => "history.retention",
        "pause_browser_media" => "audio.recording_audio_behavior",
        "share_dictation_shortcut" => "labs.share_shortcut",
        "updates.channel" => "updates.channel",
        "labs.terminal_paste" => "general.paste_with_shift",
        "labs.special_keys" => "labs.standalone_special_keys",
        "labs.keyboard_model_switching" => "labs.keyboard_model_switching_enabled",
        other => {
            // Direct Berlivo top-level keys like `general.dictation_hotkey`
            // were handled above; unknown bare names are errors.
            return Err(anyhow::anyhow!(
                "unknown setting: {other} (try `berlivo settings list`)"
            ));
        }
    };
    Ok(alias.to_owned())
}

/// Convert CLI/JSON input to the type of the existing value.
fn coerce_value(existing: &Value, input: Value, key: &str) -> Result<Value> {
    match input {
        Value::String(text) => {
            if existing.is_null() {
                let trimmed = text.trim();
                if trimmed.eq_ignore_ascii_case("null") || trimmed.is_empty() {
                    return Ok(Value::Null);
                }
                if let Ok(json) = serde_json::from_str::<Value>(trimmed) {
                    if json.is_object() || json.is_array() {
                        return Ok(json);
                    }
                }
                return Ok(Value::String(text));
            }
            match existing {
                Value::Bool(_) => match text.trim().to_ascii_lowercase().as_str() {
                    "true" | "on" | "yes" | "1" => Ok(Value::Bool(true)),
                    "false" | "off" | "no" | "0" => Ok(Value::Bool(false)),
                    _ => bail!("setting {key} expects true or false, got {text:?}"),
                },
                Value::Number(n) => {
                    if n.is_i64() || n.is_u64() {
                        let parsed: i64 = text.trim().parse().with_context(|| {
                            format!("setting {key} expects an integer, got {text:?}")
                        })?;
                        Ok(Value::from(parsed))
                    } else {
                        let parsed: f64 = text.trim().parse().with_context(|| {
                            format!("setting {key} expects a number, got {text:?}")
                        })?;
                        Ok(Value::from(parsed))
                    }
                }
                Value::Array(_) | Value::Object(_) => serde_json::from_str(&text)
                    .with_context(|| format!("setting {key} expects JSON, got {text:?}")),
                _ => {
                    if text.trim() == "null" {
                        Ok(Value::Null)
                    } else {
                        Ok(Value::String(text))
                    }
                }
            }
        }
        Value::Number(_) if existing.is_null() => Ok(input),
        other => Ok(other),
    }
}

/// Description + kind for `berlivo settings list`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SettingInfo {
    pub key: String,
    pub value: Value,
    pub kind: String,
    pub about: String,
}

/// Enumerate the commonly used settings with human descriptions.
pub fn setting_catalog(settings: &Settings) -> Vec<SettingInfo> {
    let root = serde_json::to_value(settings).unwrap_or(Value::Null);
    let entries: &[(&str, &str)] = &[
        (
            "general.dictation_hotkey",
            "Hold or toggle while speaking (Hex: dictation_hotkey)",
        ),
        ("general.shortcut_mode", "hold or toggle"),
        (
            "general.double_tap_lock",
            "Double-tap the shortcut to keep recording hands-free",
        ),
        (
            "general.double_tap_only",
            "Only a double tap starts dictation",
        ),
        ("general.paste_last_hotkey", "Re-paste the last dictation"),
        ("general.cancel_hotkey", "Discard a recording in progress"),
        (
            "general.raw_dictation_hotkey",
            "Dictate without Output processing",
        ),
        (
            "general.second_dictation_hotkey",
            "Second dictation shortcut",
        ),
        (
            "general.terminal_paste_hotkey",
            "Dictate and paste with Ctrl+Shift+V",
        ),
        (
            "general.model_switch_hotkey",
            "Swap to the alternate speech model and back",
        ),
        (
            "general.model_switch_other",
            "Alternate speech model and language",
        ),
        (
            "general.language",
            "Dictation language hint; auto handles code-switching",
        ),
        (
            "general.speech_model",
            "Selected speech model as provider/model",
        ),
        ("general.paste_with_shift", "Paste with Ctrl+Shift+V"),
        (
            "general.enable_on_launch",
            "Start listening when the app opens",
        ),
        (
            "general.indicator_position",
            "top, bottom or hidden HUD position",
        ),
        ("general.theme", "system, dark or light"),
        (
            "audio.microphone",
            "Microphone name; empty follows the system default",
        ),
        (
            "audio.avoid_bluetooth_microphone",
            "Prefer a wired or built-in microphone over Bluetooth",
        ),
        (
            "audio.release_microphone_while_idle",
            "Release the microphone between dictations",
        ),
        ("audio.sound_effects", "Play recording and error tones"),
        ("audio.sound_effect_volume", "Tone volume 0 to 1"),
        ("audio.sound_theme", "Tone set"),
        (
            "audio.recording_audio_behavior",
            "mute, duck, pause_media or do_nothing",
        ),
        (
            "output.clean_up_what_i_say",
            "Clean up English dictations without a model",
        ),
        (
            "output.cloud_cleanup",
            "Also send text to the cleanup model",
        ),
        (
            "output.cleanup_model",
            "Text model for cleanup as provider/model",
        ),
        (
            "output.rewrite_model",
            "Text model for Modes rewrites as provider/model",
        ),
        ("output.vocabulary_boost", "off, light, normal or strong"),
        (
            "output.restore_clipboard",
            "Restore the previous clipboard after pasting",
        ),
        ("routing.chain", "Fallback provider order"),
        (
            "routing.smart_code_switch",
            "Send Auto-language dictation to Gemini first (best for mixed Indonesian/English)",
        ),
        (
            "routing.request_timeout_secs",
            "HTTP timeout per provider call",
        ),
        ("providers.groq.enabled", "Use Groq as a speech provider"),
        (
            "providers.groq.default_speech_model",
            "Fallback Groq speech model",
        ),
        ("providers.groq.base_url", "Groq OpenAI-compatible base URL"),
        (
            "providers.groq.default_llm_model",
            "Groq fallback text model",
        ),
        (
            "providers.gemini.enabled",
            "Use Gemini as a speech provider",
        ),
        (
            "providers.gemini.default_speech_model",
            "Fallback Gemini speech model",
        ),
        ("providers.gemini.base_url", "Gemini API base URL"),
        ("providers.gemini.default_llm_model", "Gemini text model"),
        ("history.retention", "off, day, week, month or forever"),
        (
            "history.typing_wpm",
            "Typing speed used to estimate time saved",
        ),
        ("meetings.enabled", "Meeting recording and transcripts"),
        (
            "meetings.hotkey",
            "Shortcut to start or stop a meeting recording",
        ),
        (
            "meetings.output_folder",
            "Folder for meeting Markdown; empty uses Documents/Berlivo Meetings",
        ),
        ("meetings.summaries", "cloud or off"),
        ("meetings.retention", "day, week, month or forever"),
        (
            "meetings.diarization",
            "Separate remote speakers with Gemini diarization",
        ),
        (
            "meetings.tags_enabled",
            "Add tags to meetings and export them as YAML frontmatter",
        ),
        (
            "meetings.retranscribe_enabled",
            "Transcribe a finished meeting again in another language",
        ),
        ("capture.enabled", "Screenshots with F9"),
        ("capture.hotkey", "Screenshot shortcut"),
        ("capture.folder", "Where screenshots are saved"),
        (
            "capture.copy_to_clipboard",
            "Copy screenshots to the clipboard",
        ),
        ("updates.channel", "stable or dev"),
        (
            "updates.repo",
            "GitHub repository for release updates (owner/name)",
        ),
        ("updates.check_on_start", "Check GitHub Releases on launch"),
        ("local_api.enabled", "Local API for the berlivo CLI"),
        ("version", "Settings schema version"),
    ];
    entries
        .iter()
        .filter_map(|(key, about)| {
            let value = root
                .pointer(&format!("/{}", key.replace('.', "/")))?
                .clone();
            let kind = match &value {
                Value::Bool(_) => "bool",
                Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
                Value::Number(_) => "number",
                Value::String(_) => "text",
                Value::Array(_) => "json",
                Value::Object(_) => "json",
                Value::Null => "text",
            };
            Some(SettingInfo {
                key: (*key).to_owned(),
                value,
                kind: kind.into(),
                about: (*about).to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_route_auto_to_gemini_and_explicit_english_to_groq() {
        let settings = Settings::default();
        let policy = settings.harness_policy();
        assert_eq!(policy.selected.provider, ProviderId::Groq);
        assert_eq!(policy.selected.model, "whisper-large-v3-turbo");
        assert!(policy.smart_code_switch);
        assert_eq!(
            policy.fallback_chain,
            vec![ProviderId::Groq, ProviderId::Gemini]
        );
        assert_eq!(policy.model_for(&ProviderId::Gemini), "gemini-transcribe-1");
        assert_eq!(settings.general.language, "auto");
    }

    #[test]
    fn hex_style_aliases_get_and_set() {
        let mut settings = Settings::default();
        assert_eq!(
            settings.get_path("dictation_hotkey").expect("get"),
            Value::String("ctrl+shift+space".into())
        );
        settings
            .set_path("dictation_hotkey", Value::String("ctrl+alt+d".into()))
            .expect("set");
        assert_eq!(settings.general.dictation_hotkey, "ctrl+alt+d");
        settings
            .set_path("shortcut_mode", Value::String("toggle".into()))
            .expect("mode");
        assert_eq!(settings.general.shortcut_mode, ShortcutMode::Toggle);
        settings
            .set_path("labs.copy_only", Value::String("true".into()))
            .expect("lab");
        assert!(settings.labs.copy_only);
        settings
            .set_path("history_retention", Value::String("week".into()))
            .expect("retention");
        assert_eq!(settings.history.retention, Retention::Week);
        settings
            .set_path("meetings.export.notes_file", Value::Bool(true))
            .expect("alias");
        assert!(settings.meetings.export_notes_file);
        settings
            .set_path("routing.smart_code_switch", Value::String("false".into()))
            .expect("routing");
        assert!(!settings.routing.smart_code_switch);
        assert!(settings
            .set_path("labs.not_a_lab", Value::Bool(true))
            .is_err());
        assert!(settings
            .set_path("shortcut_mode", Value::String("sideways".into()))
            .is_err());
    }

    #[test]
    fn optional_hotkeys_accept_text_and_null() {
        let mut settings = Settings::default();
        settings
            .set_path("paste_last_hotkey", Value::String("ctrl+alt+v".into()))
            .expect("set");
        assert_eq!(
            settings.general.paste_last_hotkey.as_deref(),
            Some("ctrl+alt+v")
        );
        settings
            .set_path("paste_last_hotkey", Value::String("null".into()))
            .expect("clear");
        assert_eq!(settings.general.paste_last_hotkey, None);
    }

    #[test]
    fn labs_can_be_toggled_by_cli_id() {
        let mut settings = Settings::default();
        assert_eq!(settings.lab_enabled("copy-only"), Some(false));
        settings.set_lab("copy-only", true).expect("enable");
        assert_eq!(settings.lab_enabled("labs.copy_only"), Some(true));
        assert!(settings.set_lab("nope", true).is_err());
    }

    #[test]
    fn vocabulary_add_merges_and_dedupes() {
        let mut settings = Settings::default();
        assert!(settings.add_vocabulary("OpenCode", &["open code".into()]));
        assert!(settings.add_vocabulary("opencode", &["OpenCode".into(), "opencoat".into()]));
        assert!(!settings.add_vocabulary("OpenCode", &["opencoat".into()]));
        let entry = settings
            .vocabulary
            .iter()
            .find(|v| v.term == "OpenCode")
            .expect("entry");
        assert_eq!(entry.sounds_like, vec!["open code", "opencoat"]);
        assert!(settings.remove_vocabulary("OPENCODE"));
        assert!(settings.vocabulary.is_empty());
    }

    #[test]
    fn settings_round_trip_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_roots(dir.path().join("data"), dir.path().join("local"));
        paths.ensure_dirs().expect("dirs");
        let mut settings = Settings::default();
        settings.add_vocabulary("Jarimatika", &[]);
        settings.save(&paths).expect("save");
        let loaded = Settings::load(&paths).expect("load");
        assert_eq!(loaded.vocabulary[0].term, "Jarimatika");
        assert_eq!(loaded.labs.signature_text, "Sent from Berlivo");
    }

    #[test]
    fn window_placement_roundtrips_and_old_settings_stay_compatible() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = AppPaths::from_roots(dir.path().join("data"), dir.path().join("local"));
        paths.ensure_dirs().expect("dirs");
        let mut settings = Settings::default();
        assert!(settings.window_placement.is_none());
        assert!(!settings.general.tray_hint_shown);
        settings.window_placement = Some(WindowPlacement {
            x: 360,
            y: 220,
            width: 1560,
            height: 980,
            maximized: true,
        });
        settings.save(&paths).expect("save");
        let loaded = Settings::load(&paths).expect("load");
        assert_eq!(
            loaded.window_placement,
            Some(WindowPlacement {
                x: 360,
                y: 220,
                width: 1560,
                height: 980,
                maximized: true,
            })
        );
        // A settings.json written before these fields existed still parses.
        let legacy = r#"{"version":1,"general":{"language":"auto"},"audio":{},"output":{},"routing":{},"providers":{},"dictation_processing":{},"history":{},"vocabulary":[],"meetings":{},"capture":{},"local_api":{},"updates":{},"labs":{}}"#;
        let parsed: Settings = serde_json::from_str(legacy).expect("legacy settings");
        assert!(parsed.window_placement.is_none());
        assert!(!parsed.general.tray_hint_shown);
    }
}
