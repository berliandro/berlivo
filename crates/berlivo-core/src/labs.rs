//! Registry of Hex's Labs features and how Berlivo covers each one.
//!
//! The first 71 entries are the Labs `hex labs list` reports on Windows
//! (Hex 3.9.0, observed 2026-12-18). Platform-only entries from Hex's settings
//! follow so the checklist is complete; they are marked not applicable.

use serde::{Deserialize, Serialize};

/// How Berlivo covers a Hex lab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabSupport {
    /// Works end-to-end in Berlivo.
    Implemented,
    /// Same user-facing feature, implemented differently because STT is cloud.
    CloudAdapted,
    /// Some behaviour works; see note for the gap.
    Partial,
    /// Not implemented yet.
    Missing,
    /// OS-specific in Hex or tied to local models/OpenCode; not applicable to
    /// Berlivo's cloud Windows scope.
    NotApplicable,
}

impl LabSupport {
    pub fn label(&self) -> &'static str {
        match self {
            LabSupport::Implemented => "Done",
            LabSupport::CloudAdapted => "Cloud",
            LabSupport::Partial => "Partial",
            LabSupport::Missing => "Todo",
            LabSupport::NotApplicable => "N/A",
        }
    }
}

/// One Labs feature.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub default_on: bool,
    pub support: LabSupport,
    pub note: &'static str,
}

const fn lab(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    default_on: bool,
    description: &'static str,
    support: LabSupport,
    note: &'static str,
) -> LabDef {
    LabDef {
        id,
        name,
        description,
        category,
        default_on,
        support,
        note,
    }
}

/// Every Lab from Hex 3.9.0 on Windows, plus platform-only Hex labs.
pub const LABS: &[LabDef] = &[
    lab("live-text", "Live text", "Dictation", false, "Show provisional words beside the HUD while dictating, before text is inserted.", LabSupport::Partial, "HUD shows live words from periodic cloud chunk snapshots; streaming latency is higher than local live text."),
    lab("faster-live-text", "Faster live text", "Dictation", false, "Show live words sooner with a shorter lookahead.", LabSupport::Partial, "Cloud live snapshots use a 1.8 s cadence instead of 3 s when on."),
    lab("terminal-paste", "Paste in terminals", "Dictation", false, "Paste with Ctrl+Shift+V for apps that ignore Ctrl+V.", LabSupport::Implemented, "Maps to general.paste_with_shift."),
    lab("keyboard-model-switching", "Keyboard model switching", "Models", false, "Changing the keyboard language switches to the speech model mapped to it.", LabSupport::Implemented, "Reads the foreground window layout (e.g. 0x0409) and applies labs.keyboard_model_switching_mappings on dictation."),
    lab("model-switch-shortcut", "Model switch shortcut", "Models", false, "One shortcut swaps dictation to another speech model and language, and back.", LabSupport::Implemented, "Uses general.model_switch_hotkey and model_switch_other."),
    lab("share-shortcut", "Share shortcut", "Dictation", false, "Let other apps see the dictation shortcut too.", LabSupport::Implemented, "Trigger chords still fire Berlivo but are no longer swallowed while the lab is on, so other apps receive them."),
    lab("unload-idle", "Free memory when idle", "Models", true, "Unload the speech model after a while unused.", LabSupport::NotApplicable, "No local speech model to unload; the HTTP client is idle between calls."),
    lab("keep-microphone-open", "Keep mic open after dictating", "Audio", false, "With Turn off the mic when not dictating, keep the microphone open for a while after each dictation.", LabSupport::Implemented, "Audio settings keep_microphone_open_seconds."),
    lab("keep-on-clipboard", "Keep on clipboard", "Output", false, "Leave the dictation on the clipboard after pasting instead of restoring it.", LabSupport::Implemented, "Paste controller leaves the transcript on the clipboard."),
    lab("copy-only", "Copy only", "Output", false, "Put the dictation on the clipboard instead of pasting it.", LabSupport::Implemented, "No Ctrl+V is sent; history still records the dictation."),
    lab("spoken-formatting", "Spoken formatting", "Output", false, "Turn spoken new line, new paragraph, open/close quote and quote…unquote into punctuation (English, Spanish, Italian).", LabSupport::Implemented, "Ported Hex rules in cleanup.rs."),
    lab("filler-words", "Remove filler words", "Output", true, "Remove English filler words such as um and uh without an AI model.", LabSupport::Implemented, "Ported Hex rules in cleanup.rs."),
    lab("tech-words", "Tech terms", "Output", true, "Write common tech terms the standard way in English: spoken letters a p i become API, github becomes GitHub.", LabSupport::Implemented, "Recasing, pairs and spelled-letter joining; code spans are skipped."),
    lab("italian-cleanup", "Clean up Italian", "Output", false, "Remove hesitations such as ehm and mmm from Italian dictations and fix accent/apostrophe slips.", LabSupport::Implemented, "Local deterministic rules for Italian dictations."),
    lab("second-dictation-shortcut", "Second dictation shortcut", "Dictation", false, "Another shortcut that dictates like the main one.", LabSupport::Implemented, "Runs in the low-level keyboard hook."),
    lab("terminal-paste-shortcut", "Terminal paste shortcut", "Dictation", false, "Another dictation shortcut that always pastes with Ctrl+Shift+V.", LabSupport::Implemented, "Runs in the low-level keyboard hook."),
    lab("spoken-symbols", "Spoken symbols", "Output", false, "Turn spoken comma, colon, hashtag, underscore and similar words into symbols joined to their words.", LabSupport::Implemented, "Ported Hex rules, including Spanish and Italian words."),
    lab("picker-sort-filter", "Sort and filter models", "Models", false, "Sort the speech model list by size or name and filter by language.", LabSupport::Implemented, "Models & APIs pane sorts/filters the catalog."),
    lab("benchmark-details", "Benchmark details", "Models", false, "Show each speech model's quality, speed and language notes in the model list.", LabSupport::Implemented, "Catalog shows speed/quality notes instead of local error rates."),
    lab("parakeet-ultra", "Parakeet Ultra", "Models", false, "Offer Parakeet Ultra in the speech model list.", LabSupport::NotApplicable, "Local GGUF model; Berlivo uses cloud STT."),
    lab("special-keys", "Standalone special keys", "Dictation", false, "Use Insert, Home, End, Page Up or Page Down as a shortcut by itself.", LabSupport::Implemented, "The low-level hook accepts standalone special keys."),
    lab("history-stats", "History stats", "History", false, "Add a Stats view to History: words, speaking speed, time saved, top apps, peak hour, streak and heatmap.", LabSupport::Implemented, "Computed from retained history; requires the lab like Hex."),
    lab("history-stats-strip", "History stats strip", "History", false, "Show the six headline stats as a compact strip above History.", LabSupport::Implemented, "Shown when both history-stats and this lab are on."),
    lab("skip-pauses", "Skip pauses", "Dictation", true, "Shorten long pauses before audio is sent to the cloud, so uploads and transcription finish sooner.", LabSupport::CloudAdapted, "Local silence compression before upload; speech samples are untouched."),
    lab("output-fixes", "Output fixes", "Output", true, "Offer Vocabulary and Fix this beside an Output Try result to correct a wrong result.", LabSupport::Implemented, "History detail Fix output edits the stored text and learns the differing words as a Global replacement rule."),
    lab("model-in-place", "Model in place", "Models", false, "Add a local speech model file in place.", LabSupport::NotApplicable, "No local models."),
    lab("k-quant-models", "K-quant models", "Models", false, "Add local GGUF speech model files.", LabSupport::NotApplicable, "No local models."),
    lab("picker-downloaded", "Downloaded models only", "Models", false, "Show only downloaded speech models in the picker.", LabSupport::NotApplicable, "Cloud models need no download; the picker can still filter by provider."),
    lab("keep-recordings", "Keep recordings", "History", true, "Keep dictation audio in History so it can be transcribed again with another model.", LabSupport::Implemented, "WAV files stored under history-audio."),
    lab("appearance", "Appearance", "App", false, "Use light or dark for the main window instead of the system's.", LabSupport::Implemented, "Theme switch in Settings and title bar."),
    lab("screen-recording", "Screen recording", "Capture", false, "Record the screen with its own shortcut, audio and delivery settings.", LabSupport::Missing, "Capture pane still does still screenshots; video recording is not implemented yet."),
    lab("opencode-in-wsl", "OpenCode in WSL", "Output", false, "Use an OpenCode running in WSL for Modes rewriting.", LabSupport::NotApplicable, "Berlivo uses cloud text models for rewriting."),
    lab("api-processing", "API processing", "API", false, "Let local API clients ask for text with Global mode's replacements, corrections, rewriting and transformations applied.", LabSupport::Implemented, "POST /processing?process=global when enabled."),
    lab("api-timestamps", "API timestamps", "API", true, "Let local API clients ask when each word starts and ends.", LabSupport::Implemented, "POST /transcribe with timestamps=true returns provider word timings."),
    lab("speakers-only", "Speakers only", "Audio", false, "Apply While dictating only when sound plays through speakers; headphones are left alone.", LabSupport::Partial, "Ducking/muting via WASAPI endpoint volume is implemented; detecting speakers vs headphones is not."),
    lab("voice-prompt", "Voice prompt", "Output", false, "Say 'rewrite this' and then what you want; the text is redone with the mode's AI model.", LabSupport::Implemented, "Detected after deterministic cleanup; instruction is split at a colon or sentence break."),
    lab("copy-capture-zip", "Copy capture zip", "Capture", false, "A finished Annotate capture copies as one zip without video or audio.", LabSupport::Missing, "Depends on full Annotate capture."),
    lab("yolo-mode", "YOLO mode", "Output", false, "Press Return after a dictation is pasted so the message sends itself.", LabSupport::Implemented, "Optional app allow-list; Return is sent only to the original foreground window."),
    lab("copy-dictation-audio", "Copy dictation audio", "History", false, "History entries with a kept recording gain Copy audio.", LabSupport::Implemented, "Writes the kept WAV file to the clipboard as a file drop."),
    lab("stop-phrase", "Stop phrase", "Dictation", false, "Say a phrase at the end of a hands-free dictation to finish it; the phrase never reaches the pasted text.", LabSupport::Implemented, "Cloud pass: trailing phrase is trimmed and recording stops automatically after transcription."),
    lab("hold-through-keys", "Hold through keys", "Dictation", false, "Modifier-only shortcut: pressing another key or clicking after the first second no longer ends dictation; let go to finish.", LabSupport::Implemented, "Hook ignores unrelated keys until the modifier is released after the first second."),
    lab("modes-editor", "Modes editor", "Output", false, "Edit each mode's apps, websites, corrections, AI rewrite and transformations in a Modes pane.", LabSupport::Implemented, "Modes pane is always editable in Berlivo."),
    lab("skip-short-rewrites", "Skip short rewrites", "Output", false, "Paste dictations shorter than a per-mode word cutoff without the AI rewrite.", LabSupport::Implemented, "Uses post_processing.skip_under_words."),
    lab("drop-transcribe", "Drop to transcribe", "Files", false, "Drop an audio or video file on the window to save its transcript as a text file next to it.", LabSupport::Missing, "Not wired in the app window yet; use `berlivo transcribe file` or Meetings import audio."),
    lab("vocabulary-files", "Vocabulary CSV", "Vocabulary", false, "Import vocabulary terms from a CSV file and export the list as CSV.", LabSupport::Implemented, "Import merges; export writes term,sounds_like."),
    lab("annotate-agent-tools", "Annotate agent tools", "Capture", false, "Let coding agents inspect captures closely.", LabSupport::Missing, "Depends on full Annotate capture."),
    lab("annotate-agent-install", "Annotate agent install", "Capture", false, "Install the annotate skill for coding agents.", LabSupport::Missing, "Depends on full Annotate capture."),
    lab("annotate-last-session", "Annotate last session", "Capture", false, "Remember the chosen OpenCode session for a capture.", LabSupport::NotApplicable, "OpenCode session routing is not part of the cloud harness."),
    lab("annotate-repeat-send", "Annotate repeat send", "Capture", false, "Reuse the last capture destination for five minutes.", LabSupport::NotApplicable, "OpenCode session routing is not part of the cloud harness."),
    lab("signature", "Signature", "Output", false, "Each normal dictation ends with your signature; Paste Last and History keep the same text.", LabSupport::Implemented, "Own line or same line; skipped when already signed."),
    lab("dictation-style", "Dictation style", "Output", false, "Write each dictation as Polished, Casual, Notes or Verbatim.", LabSupport::Implemented, "Local deterministic style pass."),
    lab("stop-any-call-recording", "Stop when call ends (any recording)", "Meetings", false, "A call recording stops on its own 30 s after its call app leaves the microphone.", LabSupport::Implemented, "Heuristic call detection (process names + call window titles) polls every 2 s and stops the meeting when the call ends."),
    lab("clipboard-phrase", "Clipboard phrase", "Output", false, "Say the phrase (default 'my clipboard') to insert the clipboard text in double quotes.", LabSupport::Implemented, "Whole-word, case-insensitive, applied after AI steps."),
    lab("meeting-audio-source", "Meeting audio source", "Meetings", false, "Record one app or output device instead of all computer audio.", LabSupport::Implemented, "Choice of microphone + WASAPI system loopback, microphone only, or system audio only."),
    lab("meeting-api-status", "Meeting API status", "Meetings", false, "Let local API clients read a recording meeting\x27s levels and start time and transcript progress.", LabSupport::Partial, "Status, /meetings/events and /streams expose meeting id, elapsed time, level and recent events; no live SSE stream yet."),
    lab("meeting-shortcut", "Meeting shortcut", "Meetings", false, "Start a meeting recording, or stop and transcribe it, with a keyboard shortcut.", LabSupport::Implemented, "Uses meetings.hotkey via the low-level hook."),
    lab("classic-indicator", "Classic indicator", "Dictation", false, "Draw the indicator as a slim recording bar while dictating, becoming a small orb while transcribing.", LabSupport::Implemented, "HUD style option."),
    lab("rise-and-fall-sounds", "Rise and fall sounds", "Audio", false, "Add the Rise and fall sound set: rising start, falling stop, classic cancel and error.", LabSupport::Implemented, "sound_theme rise_and_fall."),
    lab("meet-app-speaker-names", "Meet app speaker names", "Meetings", false, "Name remote speakers from the Google Meet app window via UI Automation.", LabSupport::Partial, "Gemini diarization labels remote voices Speaker 1..N; reading names from the Meet window is not implemented."),
    lab("meeting-lifecycle-events", "Meeting lifecycle events", "Meetings", false, "Local API status and /meetings/events include meeting lifecycle events.", LabSupport::Implemented, "GET /meetings/events streams lifecycle events."),
    lab("meeting-tags", "Meeting tags", "Meetings", false, "Add, change or remove tags on a finished meeting; search by tag; export tags as YAML frontmatter.", LabSupport::Implemented, "Tags stored in meeting.json and exported as YAML frontmatter."),
    lab("vocabulary-spellings", "Vocabulary spellings", "Vocabulary", false, "After whole-clip transcription, replace each misheard spelling with its term even for models that take no vocabulary.", LabSupport::CloudAdapted, "Deterministic spellings always apply for cloud models when boost is not Off; toggle kept for parity."),
    lab("sound-alike-vocabulary", "Sound-alike vocabulary", "Vocabulary", false, "Write a Vocabulary term where the transcript spelled it another way, or split a compound into words.", LabSupport::Partial, "Exact sounds-like spellings plus split-compound rejoining; accent/fuzzy phonetic matching is limited."),
    lab("cancel-any-mode", "Cancel in any mode", "Dictation", false, "Cancel discards a dictation in every trigger mode, including double-tap lock.", LabSupport::Implemented, "Cancel hotkey works while recording; otherwise only in Toggle mode."),
    lab("meeting-retranscribe", "Transcribe meetings again", "Meetings", false, "Run a meeting's saved audio through the speech model again in a language you pick; restore the previous transcript.", LabSupport::Implemented, "Keeps previous transcript snapshot for restore."),
    lab("history-actions", "History actions", "History", false, "Compare a dictation with its raw transcript and copy a history entry rewritten by a mode.", LabSupport::Implemented, "Compare raw/final, Rewrite with current mode, Re-transcribe kept audio and Fix output in History detail."),
    lab("speaker-diarization", "Speaker diarization", "Meetings", false, "Tell remote speakers apart as Speaker 1, Speaker 2 and so on.", LabSupport::CloudAdapted, "Uses Gemini Transcribe 1 speaker diarization (up to 8 speakers, recordings up to 15 minutes) instead of local voice clustering."),
    lab("only-my-languages", "Only my languages", "Dictation", false, "With Language on Auto, restrict dictation to the languages you speak.", LabSupport::Implemented, "Sent as Gemini language_codes hints; Groq Whisper has no multi-language hint so it still auto-detects."),
    lab("new-settings-window", "Flat settings layout", "App", false, "Flat groups, plainer names, roomier rows and optional icons.", LabSupport::Implemented, "Berlivo's Settings uses a flat grouped layout by default; toggle kept for parity."),
    lab("meeting-exclude-dictation", "Leave dictation out of meetings", "Meetings", false, "While a meeting records, dictation audio never enters the meeting transcript.", LabSupport::Implemented, "Mutes the meeting microphone stream while a dictation is recording and unmutes when it ends."),
    lab("windows-proxy-sign-in", "Windows proxy sign in", "App", false, "Sign in to authenticating HTTP proxies with the Windows user.", LabSupport::Missing, "Uses reqwest\x27s default system proxy handling without Negotiate/NTLM credentials."),
    // Platform-specific Hex labs not listed on Windows.
    lab("more-dictation-shortcuts", "More dictation shortcuts (macOS)", "Dictation", false, "Up to four more dictation shortcuts with their own modes.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("translate", "Translate (macOS 26+)", "Dictation", false, "Hold translate_hotkey to speak and translate into a target language.", LabSupport::NotApplicable, "macOS 26+ only in Hex."),
    lab("typed-text", "Transform typed text (Linux)", "Output", false, "Run Output steps on already typed text.", LabSupport::NotApplicable, "Linux-only in Hex."),
    lab("screenshots", "Screenshots toolbar (macOS)", "Capture", false, "Capture toolbar with area/window/screen selection, OCR and history.", LabSupport::NotApplicable, "macOS-only in Hex; Berlivo Capture offers Windows still screenshots."),
    lab("annotate-replay", "Annotate replay (macOS 27+)", "Capture", false, "Rolling 15-second replay buffer.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("unified-capture", "Unified capture", "Capture", false, "One capture bar for screenshots and recordings.", LabSupport::NotApplicable, "macOS-only capture UI in Hex."),
    lab("voice-isolation", "Voice isolation (macOS)", "Audio", false, "Capture through Apple's voice processing.", LabSupport::NotApplicable, "macOS-only."),
    lab("keep-bluetooth-mic-warm", "Keep Bluetooth mic warm (macOS)", "Audio", false, "Keep a Bluetooth headset microphone open between dictations.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("dictation-mic", "Dictation mic override (macOS)", "Audio", false, "Record one dictation from a named microphone without changing the saved one.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("backup-microphone", "Backup microphone (macOS)", "Audio", false, "Fall back to a backup mic when the saved mic delivers silence.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("airpods-direct-capture", "AirPods direct capture (Linux)", "Audio", false, "Capture AirPods over L2CAP without switching playback profile.", LabSupport::NotApplicable, "Linux-only in Hex."),
    lab("airpods-stereo", "AirPods stereo (macOS)", "Audio", false, "Keep supported AirPods in stereo while dictating.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("keep-cancelled-words", "Keep cancelled words", "History", false, "Keep what was said in History labelled Cancelled.", LabSupport::Implemented, "Cancelled recordings are transcribed, stored with kind cancelled, counted in stats, and never pasted."),
    lab("calendar-menu", "Calendar menu (macOS)", "Meetings", false, "List upcoming calendar meetings in the menu bar.", LabSupport::NotApplicable, "Calendar capability is unavailable on Windows Hex."),
    lab("hide-unanswered-invites", "Hide unanswered invites (macOS)", "Meetings", false, "Leave unanswered calendar invitations out of reminders.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("pause-menu", "Pause Hex (macOS)", "App", false, "Menu bar Pause makes capture shortcuts inert until Resume.", LabSupport::NotApplicable, "macOS menu-bar feature."),
    lab("dictation-menu", "Dictation menu (macOS)", "Dictation", false, "Menu bar Start/Stop Dictation item.", LabSupport::NotApplicable, "macOS menu-bar feature; Berlivo's tray has Start Dictation."),
    lab("notch-indicator", "Notch indicator (macOS)", "Dictation", false, "Recording indicator grows out of a MacBook notch.", LabSupport::NotApplicable, "macOS-only."),
    lab("hud-height", "HUD height (macOS)", "Dictation", false, "Adjust the bottom HUD's gap above the Dock.", LabSupport::NotApplicable, "macOS-only layout option."),
    lab("indicator-follows-mouse", "Indicator follows mouse (macOS)", "Dictation", false, "Recording indicator sits near the mouse pointer.", LabSupport::NotApplicable, "macOS-only."),
    lab("liquid-glass-hud", "Liquid Glass HUD (macOS)", "Dictation", false, "Smoked Liquid Glass shell for the HUD.", LabSupport::NotApplicable, "macOS-only visual effect."),
    lab("mouse-shortcuts", "Mouse shortcuts (macOS)", "Dictation", false, "Record mouse buttons as shortcuts.", LabSupport::NotApplicable, "macOS-only in Hex."),
    lab("cursor-context", "Cursor context (macOS)", "Output", false, "Read text around the cursor for OpenCode rewrite modes.", LabSupport::NotApplicable, "OpenCode/macOS-only."),
    lab("vocabulary-menu", "Vocabulary menu (macOS)", "Vocabulary", false, "Menu bar Vocabulary submenu.", LabSupport::NotApplicable, "macOS menu-bar feature."),
    lab("return-to-app", "Return to app (macOS)", "Output", false, "Switch back to the app a dictation started in before pasting.", LabSupport::NotApplicable, "macOS-only; Berlivo restores the foreground window best-effort on Windows."),
    lab("paste-dictation-audio", "Paste dictation audio (macOS)", "Output", false, "Paste the recording alongside words into OpenCode desktop.", LabSupport::NotApplicable, "OpenCode/macOS-only."),
    lab("horizon-typing", "Horizon typing (macOS)", "Output", false, "Type dictations key by key for Omnissa Horizon.", LabSupport::NotApplicable, "macOS-only."),
    lab("neutral-voice", "Neutral voice (macOS)", "Output", false, "Rewrite chosen modes into plain, neutral wording on-device.", LabSupport::CloudAdapted, "Available as a per-mode toggle in Berlivo using the cloud rewrite model."),
    lab("prompt-rewrite", "Rewrite as a prompt (macOS)", "Output", false, "Turn chosen modes into a short prompt for coding agents.", LabSupport::CloudAdapted, "Per-mode toggle uses the configured rewrite model."),
    lab("meeting-microphone-mute", "Mute meeting microphone", "Meetings", false, "Mute/unmute the microphone during a meeting recording.", LabSupport::Implemented, "Mutes the meeting capture stream while dictating (see also Leave dictation out of meetings)."),
    lab("meeting-radar", "Meeting radar", "Meetings", false, "Mute call playback locally while still recording and alert on watched terms.", LabSupport::Partial, "Watched terms or vocabulary words toast from the live transcript; muting call playback locally is not implemented."),
    lab("tailscale-remote", "Remote OpenCode routing", "Capture", false, "Route annotations to remote OpenCode sessions.", LabSupport::NotApplicable, "OpenCode integration feature."),
    lab("custom-transforms", "Custom JS/TS transforms", "Output", false, "Run JS/TS or command transforms from hex.config.ts-style mode hooks.", LabSupport::Implemented, "Mode transformations accept js:<file>, ts:<file> and cmd:<program> (stdin text, stdout result, 5 s timeout) when this lab is on."),
];

/// Look up a lab by its Hex CLI id.
pub fn lab_by_id(id: &str) -> Option<&'static LabDef> {
    let normalized = normalize(id);
    LABS.iter().find(|l| normalize(l.id) == normalized)
}

/// Look up a lab definition for a settings field name (e.g. `copy_only`).
pub fn lab_by_setting_key(key: &str) -> Option<&'static LabDef> {
    let normalized = normalize(key.trim_start_matches("labs."));
    LABS.iter().find(|l| {
        normalize(l.id) == normalized || normalize(l.id.replace('-', "_").as_str()) == normalized
    })
}

fn normalize(id: &str) -> String {
    id.trim().to_ascii_lowercase().replace('_', "-")
}

/// Count labs by support status (for the About / parity summary).
pub fn support_counts() -> std::collections::BTreeMap<&'static str, usize> {
    let mut counts = std::collections::BTreeMap::new();
    for lab in LABS {
        *counts.entry(lab.support.label()).or_insert(0) += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_labs_are_all_in_the_registry() {
        // 71 labs reported by `hex labs list` on Windows 3.9.0 plus platform-only entries.
        assert!(LABS.len() >= 71);
        for id in [
            "live-text",
            "copy-only",
            "spoken-formatting",
            "history-stats",
            "speaker-diarization",
            "windows-proxy-sign-in",
        ] {
            assert!(lab_by_id(id).is_some(), "missing lab {id}");
        }
    }

    #[test]
    fn no_duplicate_ids() {
        let mut ids: Vec<&str> = LABS.iter().map(|l| l.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len());
    }

    #[test]
    fn support_summary_is_nonempty() {
        let counts = support_counts();
        assert!(counts.values().sum::<usize>() == LABS.len());
        assert!(counts.get("Done").copied().unwrap_or(0) > 20);
    }
}
