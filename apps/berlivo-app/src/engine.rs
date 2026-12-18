//! Background transcription workers and their result messages.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, SyncSender};

use berlivo_core::harness::{Harness, ModelSelection};
use berlivo_core::llm::{
    generate_text, rewrite_prompt, CLEANUP_SYSTEM_PROMPT, REWRITE_SYSTEM_PROMPT,
};
use berlivo_core::postprocess::{self, AiAction, ProcessOptions};
use berlivo_core::provider::{ProviderTranscription, SttRequest, TranscriptionMode};
use berlivo_core::secrets::Secrets;
use berlivo_core::settings::Settings;
use serde_json::Value;

use crate::audio_capture::RecordedAudio;
use crate::platform::ForegroundInfo;

/// How the finished transcript should be delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteMode {
    Normal,
    Terminal,
    CopyOnly,
    /// Used by `--print`, internal scratchpad inserts and API callers.
    NoPaste,
}

/// A finished dictation ready for the UI thread to store and paste.
pub struct DictationDone {
    pub raw_text: String,
    pub final_text: String,
    pub transcription: ProviderTranscription,
    pub wav: Vec<u8>,
    pub duration_ms: u64,
    pub trimmed_ms: u64,
    pub rewrite_used: bool,
    pub cleanup_used: bool,
    pub ai_error: Option<String>,
    pub mode_name: String,
    pub application: String,
    pub browser_host: Option<String>,
    pub target: ForegroundInfo,
    pub paste_mode: PasteMode,
    pub scratchpad: bool,
    pub started_at_ms: i64,
    pub duration_total_ms: u64,
    pub reply: Option<SyncSender<Result<Value, String>>>,
    pub print_only: bool,
    pub error: Option<String>,
    pub no_speech: bool,
}

/// Everything a dictation worker needs (owned, `Send`).
pub struct DictationJob {
    pub audio: RecordedAudio,
    pub settings: Settings,
    pub secrets: Secrets,
    pub options: ProcessOptions,
    pub language: Option<String>,
    pub paste_mode: PasteMode,
    pub target: ForegroundInfo,
    pub scratchpad: bool,
    pub print_only: bool,
    pub skip_pauses: bool,
    pub started_at_ms: i64,
    pub duration_ms: u64,
    pub reply: Option<SyncSender<Result<Value, String>>>,
    pub stop_phrase: Option<String>,
    pub mode_name: String,
    pub browser_host: Option<String>,
    pub rewrite_model: ModelSelection,
    pub cleanup_model: ModelSelection,
    pub provider_vocabulary: Vec<String>,
    pub quota_path: PathBuf,
}

/// Messages sent from background workers back to the GUI thread.
pub enum WorkerEvent {
    DictationFinished(Box<DictationDone>),
    LiveText {
        seq: u64,
        text: String,
        error: Option<String>,
    },
    MeetingFinished(Box<MeetingFinished>),
    UpdateProgress {
        done: u64,
        total: u64,
        asset: String,
    },
    UpdateStaged(Result<berlivo_core::updates::StagedUpdate, String>),
    UpdateChecked(Result<berlivo_core::updates::UpdateInfo, String>),
    QuotaRefreshed(Vec<berlivo_core::harness::QuotaReport>),
    ModelsRefreshed(Vec<(String, Result<usize, String>)>),
    CaptureDone(Result<std::path::PathBuf, String>),
    MeetingRetranscribed(Result<String, String>),
}

/// A processed meeting transcription from the background worker.
pub struct MeetingFinished {
    pub meeting_id: String,
    pub transcription: Option<ProviderTranscription>,
    pub wav: Vec<u8>,
    pub notes: Option<berlivo_core::meetings::MeetingNotes>,
    pub summary_provider: Option<String>,
    pub error: Option<String>,
}

fn provider_language(language: Option<&str>) -> Option<String> {
    let value = language?.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("auto") || value.eq_ignore_ascii_case("multi")
    {
        None
    } else {
        Some(value.to_owned())
    }
}

fn short_error(error: impl std::fmt::Display) -> String {
    let text = error.to_string();
    text.chars().take(500).collect()
}

/// Strip a trailing stop phrase (case-insensitive, allowing trailing
/// punctuation) from a transcript. Returns the trimmed text and whether the
/// phrase was found.
pub fn strip_stop_phrase(text: &str, phrase: &str) -> (String, bool) {
    let phrase = phrase.trim();
    if phrase.is_empty() {
        return (text.to_owned(), false);
    }
    let trimmed = text.trim_end();
    let stripped = trimmed.trim_end_matches(&['.', ',', '!', '?', ' ', '\t', '\n'][..]);
    let lower_text = stripped.to_lowercase();
    let lower_phrase = phrase.to_lowercase();
    if lower_text.ends_with(&lower_phrase) {
        let cut = stripped.len().saturating_sub(phrase.len());
        let before_ok = stripped[..cut]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok {
            let mut result = stripped[..cut].trim_end().to_owned();
            if let Some(pos) = result.rfind(&['.', '!', '?'][..]) {
                result.truncate(pos + 1);
            }
            return (result, true);
        }
    }
    (text.trim().to_owned(), false)
}

/// Run one dictation (blocking; call on a worker thread).
pub fn run_dictation(job: DictationJob, tx: Sender<WorkerEvent>) {
    let started = std::time::Instant::now();
    let DictationJob {
        audio,
        settings,
        secrets,
        mut options,
        language,
        paste_mode,
        target,
        scratchpad,
        print_only,
        skip_pauses,
        started_at_ms,
        duration_ms,
        reply,
        stop_phrase,
        mode_name,
        browser_host,
        rewrite_model,
        cleanup_model,
        provider_vocabulary,
        quota_path,
    } = job;
    let base = DictationDone {
        raw_text: String::new(),
        final_text: String::new(),
        transcription: ProviderTranscription::default(),
        wav: Vec::new(),
        duration_ms,
        trimmed_ms: 0,
        rewrite_used: false,
        cleanup_used: false,
        ai_error: None,
        mode_name,
        application: target.exe_name.clone(),
        browser_host,
        target,
        paste_mode,
        scratchpad,
        started_at_ms,
        duration_total_ms: 0,
        reply: reply.clone(),
        print_only,
        error: None,
        no_speech: false,
    };
    let (wav, effective_ms, trimmed_ms) = match audio.to_wav_16k(skip_pauses) {
        Ok(v) => v,
        Err(error) => {
            let mut done = base;
            done.error = Some(short_error(error));
            done.duration_total_ms = started.elapsed().as_millis() as u64;
            let _ = tx.send(WorkerEvent::DictationFinished(Box::new(done)));
            return;
        }
    };
    let harness = Harness::new(settings.harness_policy(), secrets.clone(), Some(quota_path));
    let request = SttRequest {
        audio: wav.clone(),
        filename: "dictation.wav".into(),
        model: String::new(),
        language: provider_language(language.as_deref()),
        language_hints: Vec::new(),
        prompt: None,
        vocabulary: provider_vocabulary,
        timestamps: false,
        diarize: false,
        mode: TranscriptionMode::Verbatim,
        duration_ms: effective_ms,
    };
    let outcome = match harness.transcribe(request) {
        Ok(outcome) => outcome,
        Err(error) => {
            let mut done = base;
            done.wav = wav;
            done.duration_ms = effective_ms;
            done.trimmed_ms = trimmed_ms;
            done.error = Some(short_error(error));
            done.duration_total_ms = started.elapsed().as_millis() as u64;
            let _ = tx.send(WorkerEvent::DictationFinished(Box::new(done)));
            return;
        }
    };

    let mut raw_text = outcome.result.text.trim().to_owned();
    if let Some(phrase) = stop_phrase.as_deref() {
        let (stripped, _) = strip_stop_phrase(&raw_text, phrase);
        raw_text = stripped;
    }
    let raw_text = raw_text.trim().to_owned();
    if raw_text.is_empty() {
        let mut done = base;
        done.wav = wav;
        done.duration_ms = effective_ms;
        done.trimmed_ms = trimmed_ms;
        done.transcription = outcome.result;
        done.no_speech = true;
        done.duration_total_ms = started.elapsed().as_millis() as u64;
        let _ = tx.send(WorkerEvent::DictationFinished(Box::new(done)));
        return;
    }

    options.language = language.unwrap_or_else(|| {
        outcome
            .result
            .language
            .clone()
            .unwrap_or_else(|| "auto".into())
    });
    let plan = postprocess::plan(&raw_text, &options);
    let mut text_after_ai = plan.core_text.clone();
    let mut rewrite_used = false;
    let mut cleanup_used = false;
    let mut ai_error = None;
    let policy = settings.harness_policy();
    if let Some(action) = plan.action {
        match action {
            AiAction::Rewrite { instruction, input } => {
                let prompt = rewrite_prompt(&instruction, &input);
                match generate_text(
                    &policy,
                    &secrets,
                    &rewrite_model,
                    Some(REWRITE_SYSTEM_PROMPT),
                    &prompt,
                    0.2,
                    1600,
                ) {
                    Ok(out) if !out.text.trim().is_empty() => {
                        text_after_ai = out.text.trim().to_owned();
                        rewrite_used = true;
                    }
                    Ok(_) => {
                        ai_error =
                            Some("rewrite model returned no text; kept the transcript".into())
                    }
                    Err(error) => {
                        ai_error = Some(format!(
                            "rewrite failed; kept the cleaned transcript ({error})"
                        ))
                    }
                }
            }
            AiAction::Cleanup { input } => match generate_text(
                &policy,
                &secrets,
                &cleanup_model,
                Some(CLEANUP_SYSTEM_PROMPT),
                &input,
                0.1,
                1600,
            ) {
                Ok(out) if !out.text.trim().is_empty() => {
                    text_after_ai = out.text.trim().to_owned();
                    cleanup_used = true;
                }
                Ok(_) => {}
                Err(error) => {
                    ai_error = Some(format!(
                        "cloud cleanup failed; kept local cleanup ({error})"
                    ))
                }
            },
        }
    }
    let final_text = postprocess::finalize(&text_after_ai, &options);
    let done = DictationDone {
        raw_text: plan.raw_text,
        final_text,
        transcription: outcome.result,
        wav,
        duration_ms: effective_ms,
        trimmed_ms,
        rewrite_used,
        cleanup_used,
        ai_error,
        mode_name: base.mode_name,
        application: base.application,
        browser_host: base.browser_host,
        target: base.target,
        paste_mode,
        scratchpad,
        started_at_ms,
        duration_total_ms: started.elapsed().as_millis() as u64,
        reply,
        print_only,
        error: None,
        no_speech: false,
    };
    let _ = tx.send(WorkerEvent::DictationFinished(Box::new(done)));
}

/// Periodic provisional transcription for Live text and Stop phrase.
pub fn run_live_chunk(
    seq: u64,
    snapshot: RecordedAudio,
    settings: Settings,
    secrets: Secrets,
    language: Option<String>,
    vocabulary: Vec<String>,
    quota_path: PathBuf,
    tx: Sender<WorkerEvent>,
) {
    let Ok((wav, duration_ms, _)) = snapshot.to_wav_16k(false) else {
        let _ = tx.send(WorkerEvent::LiveText {
            seq,
            text: String::new(),
            error: Some("could not encode live audio".into()),
        });
        return;
    };
    let harness = Harness::new(settings.harness_policy(), secrets, Some(quota_path));
    let request = SttRequest {
        audio: wav,
        filename: "live.wav".into(),
        model: String::new(),
        language: provider_language(language.as_deref()),
        language_hints: Vec::new(),
        prompt: None,
        vocabulary,
        timestamps: false,
        diarize: false,
        mode: TranscriptionMode::Verbatim,
        duration_ms,
    };
    match harness.transcribe(request) {
        Ok(outcome) => {
            let _ = tx.send(WorkerEvent::LiveText {
                seq,
                text: outcome.result.text.trim().to_owned(),
                error: None,
            });
        }
        Err(error) => {
            let _ = tx.send(WorkerEvent::LiveText {
                seq,
                text: String::new(),
                error: Some(short_error(error)),
            });
        }
    }
}

/// Transcribe a recorded meeting (and summarize it when configured).
pub fn run_meeting(
    meeting_id: String,
    audio: RecordedAudio,
    settings: Settings,
    secrets: Secrets,
    language: Option<String>,
    vocabulary: Vec<String>,
    quota_path: PathBuf,
    tx: Sender<WorkerEvent>,
) {
    let Ok((wav, duration_ms, _)) = audio.to_wav_16k(false) else {
        let _ = tx.send(WorkerEvent::MeetingFinished(Box::new(MeetingFinished {
            meeting_id,
            transcription: None,
            wav: Vec::new(),
            notes: None,
            summary_provider: None,
            error: Some("could not encode the meeting audio".into()),
        })));
        return;
    };
    let harness = Harness::new(settings.harness_policy(), secrets.clone(), Some(quota_path));
    let request = SttRequest {
        audio: wav.clone(),
        filename: "meeting.wav".into(),
        model: String::new(),
        language: provider_language(language.as_deref()),
        language_hints: Vec::new(),
        prompt: None,
        vocabulary,
        timestamps: settings.meetings.diarization,
        diarize: settings.meetings.diarization,
        mode: TranscriptionMode::Verbatim,
        duration_ms,
    };
    let outcome = match harness.transcribe(request) {
        Ok(outcome) => outcome.result,
        Err(error) => {
            let _ = tx.send(WorkerEvent::MeetingFinished(Box::new(MeetingFinished {
                meeting_id,
                transcription: None,
                wav,
                notes: None,
                summary_provider: None,
                error: Some(short_error(error)),
            })));
            return;
        }
    };
    let mut notes = None;
    let mut summary_provider = None;
    if settings.meetings.summaries == berlivo_core::settings::SummariesMode::Cloud
        && !outcome.text.trim().is_empty()
    {
        let temp = berlivo_core::meetings::Meeting {
            id: meeting_id.clone(),
            title: String::new(),
            duration_ms,
            segments: berlivo_core::meetings::segments_from_provider(
                &outcome,
                settings.meetings.diarization,
                "microphone",
            ),
            ..Default::default()
        };
        if let Ok((parsed, llm)) =
            berlivo_core::meetings::summarize_meeting(&temp, &settings, &secrets, None)
        {
            if parsed.title.is_some() || parsed.notes.is_some() || !parsed.chapters.is_empty() {
                notes = Some(parsed);
                summary_provider = Some(llm.provider.as_str().to_owned());
            }
        }
    }
    let _ = tx.send(WorkerEvent::MeetingFinished(Box::new(MeetingFinished {
        meeting_id,
        transcription: Some(outcome),
        wav,
        notes,
        summary_provider,
        error: None,
    })));
}

/// Helper: read a WAV file into a `RecordedAudio` for tests.
pub fn wav_to_recorded(wav: &[u8]) -> anyhow::Result<RecordedAudio> {
    let decoded = berlivo_core::audio::decode_wav(wav)?;
    Ok(RecordedAudio {
        samples: decoded.samples,
        sample_rate: decoded.sample_rate,
        channels: 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_phrase_is_trimmed_with_trailing_punctuation() {
        assert_eq!(
            strip_stop_phrase("Please send the report. Stop dictation.", "stop dictation"),
            ("Please send the report.".into(), true)
        );
        assert_eq!(
            strip_stop_phrase("stop dictation", "stop dictation"),
            (String::new(), true)
        );
        assert_eq!(
            strip_stop_phrase("do not stop dictations", "stop dictation"),
            ("do not stop dictations".into(), false)
        );
        assert_eq!(
            strip_stop_phrase("hello world", ""),
            ("hello world".into(), false)
        );
    }
}
