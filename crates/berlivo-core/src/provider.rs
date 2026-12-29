//! Provider-agnostic speech-to-text types, model catalog and quota parsing.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A speech/LLM API vendor. Groq and Gemini are built in; `Custom` reserves
/// the shape for future OpenAI-compatible providers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum ProviderId {
    #[default]
    Groq,
    Gemini,
    #[serde(untagged)]
    Custom(String),
}

impl ProviderId {
    pub const BUILTIN: [ProviderId; 2] = [ProviderId::Groq, ProviderId::Gemini];

    pub fn as_str(&self) -> &str {
        match self {
            ProviderId::Groq => "groq",
            ProviderId::Gemini => "gemini",
            ProviderId::Custom(name) => name.as_str(),
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            ProviderId::Groq => "Groq",
            ProviderId::Gemini => "Google Gemini",
            ProviderId::Custom(name) => name.as_str(),
        }
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProviderId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "groq" => Ok(ProviderId::Groq),
            "gemini" | "google" => Ok(ProviderId::Gemini),
            "" => Err("provider name is empty".to_owned()),
            other => Ok(ProviderId::Custom(other.to_owned())),
        }
    }
}

/// Static facts about a speech model available through an API.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SpeechModelInfo {
    pub provider: ProviderId,
    pub id: String,
    pub name: String,
    pub description: String,
    pub context_note: String,
    pub supports_vocabulary: bool,
    pub supports_timestamps: bool,
    pub supports_diarization: bool,
    pub supports_language_hint: bool,
    pub supports_code_switching: bool,
    pub speed_label: String,
    pub quality_label: String,
}

/// Longest audio slice Berlivo sends to a provider in one call. The harness
/// splits longer recordings at pauses and stitches the text back together.
///
/// - Gemini: 5 minutes (~9.6 MB of 16 kHz mono WAV, ~12.8 MB once base64-encoded
///   into the JSON body) keeps a comfortable margin under the inline request
///   limit; diarization is supported up to 15 minutes.
/// - Groq: 10 minutes (~19.2 MB), under the 25 MB free-tier upload cap.
///
/// `None` means the provider is not chunked (custom providers are unknown).
pub fn chunk_limit_ms(provider: &ProviderId) -> Option<u64> {
    match provider {
        ProviderId::Gemini => Some(5 * 60 * 1000),
        ProviderId::Groq => Some(10 * 60 * 1000),
        ProviderId::Custom(_) => None,
    }
}

impl SpeechModelInfo {
    /// Stable key `provider/model`.
    pub fn key(&self) -> String {
        format!("{}/{}", self.provider.as_str(), self.id)
    }
}

/// The built-in speech-model catalog. Remote model listing is separate so a
/// key can discover what its account actually has access to.
pub fn speech_catalog() -> Vec<SpeechModelInfo> {
    vec![
        SpeechModelInfo {
            provider: ProviderId::Groq,
            id: "whisper-large-v3-turbo".into(),
            name: "Whisper large-v3-turbo".into(),
            description: "Fastest option on Groq. Best for clear single-language dictation, especially English.".into(),
            context_note: "Multipart upload, verbose_json word timestamps, prompt biasing".into(),
            supports_vocabulary: true,
            supports_timestamps: true,
            supports_diarization: false,
            supports_language_hint: true,
            supports_code_switching: false,
            speed_label: "Fastest".into(),
            quality_label: "Good (single language)".into(),
        },
        SpeechModelInfo {
            provider: ProviderId::Groq,
            id: "whisper-large-v3".into(),
            name: "Whisper large-v3".into(),
            description: "Slightly slower Groq Whisper with stronger accuracy on difficult audio.".into(),
            context_note: "Multipart upload, verbose_json word timestamps, prompt biasing".into(),
            supports_vocabulary: true,
            supports_timestamps: true,
            supports_diarization: false,
            supports_language_hint: true,
            supports_code_switching: false,
            speed_label: "Fast".into(),
            quality_label: "Better (single language)".into(),
        },
        SpeechModelInfo {
            provider: ProviderId::Gemini,
            id: "gemini-transcribe-1".into(),
            name: "Gemini Transcribe 1".into(),
            description: "Best for mixed Indonesian/English and other code-switching. Automatic language detection, up to 1,000 vocabulary terms, word timestamps and 8-speaker diarization.".into(),
            context_note: "Interactions API; audio up to 8 hours, 15 minutes with speaker diarization".into(),
            supports_vocabulary: true,
            supports_timestamps: true,
            supports_diarization: true,
            supports_language_hint: true,
            supports_code_switching: true,
            speed_label: "Fast".into(),
            quality_label: "Best (code-switching)".into(),
        },
        SpeechModelInfo {
            provider: ProviderId::Gemini,
            id: "gemini-3.5-transcribe".into(),
            name: "Gemini 3.5 Transcribe".into(),
            description: "Previous-generation Gemini transcription model with utterance language detection and vocabulary biasing.".into(),
            context_note: "Interactions API".into(),
            supports_vocabulary: true,
            supports_timestamps: true,
            supports_diarization: true,
            supports_language_hint: true,
            supports_code_switching: true,
            speed_label: "Fast".into(),
            quality_label: "Very good".into(),
        },
    ]
}

/// Find one static catalog entry by provider and model id (or `provider/model`).
pub fn catalog_model(provider: ProviderId, model: &str) -> Option<SpeechModelInfo> {
    speech_catalog()
        .into_iter()
        .find(|m| m.provider == provider && m.id == model)
}

/// How the text was transcribed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranscriptionMode {
    #[default]
    Verbatim,
    Smart,
}

impl TranscriptionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            TranscriptionMode::Verbatim => "verbatim",
            TranscriptionMode::Smart => "smart",
        }
    }
}

/// One transcription request.
#[derive(Clone, Debug, Default)]
pub struct SttRequest {
    /// WAV audio (PCM 16-bit mono 16 kHz for dictation).
    pub audio: Vec<u8>,
    pub filename: String,
    /// Provider-specific model id, e.g. `whisper-large-v3-turbo`.
    pub model: String,
    /// `None`/`auto` lets the provider detect and code-switch.
    pub language: Option<String>,
    /// Additional language hints (Only my languages lab).
    pub language_hints: Vec<String>,
    pub prompt: Option<String>,
    pub vocabulary: Vec<String>,
    pub timestamps: bool,
    pub diarize: bool,
    pub mode: TranscriptionMode,
    pub duration_ms: u64,
}

/// A timed word from a provider.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WordTiming {
    pub word: String,
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

/// A contiguous stretch of speech attributed to one speaker.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TranscriptSegment {
    pub speaker: Option<String>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Token/audio usage reported by the provider.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProviderUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub audio_ms: u64,
}

/// One provider's successful transcription.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProviderTranscription {
    pub provider: ProviderId,
    pub model: String,
    pub text: String,
    #[serde(default)]
    pub language: Option<String>,
    pub latency_ms: u64,
    #[serde(default)]
    pub words: Vec<WordTiming>,
    #[serde(default)]
    pub segments: Vec<TranscriptSegment>,
    #[serde(default)]
    pub usage: ProviderUsage,
    #[serde(default)]
    pub quota: Option<QuotaSnapshot>,
    #[serde(default)]
    pub request_id: Option<String>,
}

/// Where a quota snapshot came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    /// Parsed from x-ratelimit-* response headers.
    Headers,
    /// Provider publishes no headers; published free-tier limits compared with
    /// Berlivo's locally counted requests.
    LocalEstimate,
    /// Response headers included a retry hint after a 429.
    RateLimited,
    #[default]
    Unavailable,
}

/// One rolling quota window.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct QuotaWindow {
    pub name: String,
    pub unit: String,
    #[serde(default)]
    pub limit: Option<f64>,
    #[serde(default)]
    pub remaining: Option<f64>,
    #[serde(default)]
    pub reset: Option<String>,
    #[serde(default)]
    pub estimated: bool,
}

/// Quota/rate-limit state observed for one provider.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct QuotaSnapshot {
    pub provider: ProviderId,
    pub observed_at_ms: i64,
    pub source: QuotaSource,
    pub windows: Vec<QuotaWindow>,
    #[serde(default)]
    pub note: String,
}

impl QuotaSnapshot {
    /// Whether this snapshot is newer than `other`.
    pub fn is_newer_than(&self, other: Option<&QuotaSnapshot>) -> bool {
        other.is_none_or(|o| self.observed_at_ms >= o.observed_at_ms)
    }
}

/// Current wall-clock milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// Parse Groq-style `x-ratelimit-{limit,remaining,reset}-{bucket}` headers.
///
/// Also understands `retry-after` and `x-ratelimit-*` numeric headers from
/// other OpenAI-compatible vendors, grouping unknown buckets generically.
pub fn quota_from_headers(provider: &ProviderId, headers: &HeaderMap) -> Option<QuotaSnapshot> {
    let mut buckets: BTreeMap<String, (Option<f64>, Option<f64>, Option<String>, Option<String>)> =
        BTreeMap::new();
    for (name, value) in headers {
        let name = name.as_str().to_ascii_lowercase();
        let Ok(text) = value.to_str() else {
            continue;
        };
        let Some(rest) = name.strip_prefix("x-ratelimit-") else {
            continue;
        };
        let Some((kind, bucket)) = rest.split_once('-') else {
            // e.g. x-ratelimit-reset: seconds
            if rest == "reset" || rest == "limit" || rest == "remaining" {
                let entry = buckets.entry("default".to_owned()).or_default();
                set_quota_field(entry, rest, text);
            }
            continue;
        };
        let entry = buckets.entry(bucket.to_owned()).or_default();
        set_quota_field(entry, kind, text);
    }
    if buckets.is_empty() {
        if let Some(retry) = headers.get("retry-after").and_then(|v| v.to_str().ok()) {
            return Some(QuotaSnapshot {
                provider: provider.clone(),
                observed_at_ms: now_ms(),
                source: QuotaSource::RateLimited,
                windows: vec![QuotaWindow {
                    name: "Retry after".into(),
                    unit: "s".into(),
                    limit: None,
                    remaining: None,
                    reset: Some(retry.to_owned()),
                    estimated: false,
                }],
                note: "Provider asked us to wait before the next request.".into(),
            });
        }
        return None;
    }
    let windows = buckets
        .into_iter()
        .map(|(bucket, (limit, remaining, reset, reset_alt))| {
            let (name, unit) = pretty_quota_name(&bucket);
            QuotaWindow {
                name,
                unit,
                limit,
                remaining,
                reset: reset.or(reset_alt),
                estimated: false,
            }
        })
        .collect();
    Some(QuotaSnapshot {
        provider: provider.clone(),
        observed_at_ms: now_ms(),
        source: QuotaSource::Headers,
        windows,
        note: "Live values from the provider's x-ratelimit response headers.".into(),
    })
}

fn set_quota_field(
    entry: &mut (Option<f64>, Option<f64>, Option<String>, Option<String>),
    kind: &str,
    text: &str,
) {
    match kind {
        "limit" => entry.0 = text.trim().parse::<f64>().ok(),
        "remaining" => entry.1 = text.trim().parse::<f64>().ok(),
        "reset" => entry.2 = Some(text.trim().to_owned()),
        _ => {}
    }
}

fn pretty_quota_name(bucket: &str) -> (String, String) {
    let unit = if bucket.contains("audio-seconds") {
        "audio seconds"
    } else if bucket.contains("tokens") {
        "tokens"
    } else if bucket.contains("requests") {
        "requests"
    } else {
        ""
    };
    let base = match bucket {
        "audio-seconds" => "Audio seconds".to_owned(),
        "requests" => "Requests".to_owned(),
        "tokens" => "Tokens".to_owned(),
        "default" => "Rate limit".to_owned(),
        other => {
            let mut chars = other.replace(['-', '_'], " ");
            if let Some(first) = chars.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            chars
        }
    };
    (base, unit.to_owned())
}

/// A model returned by a provider's live model-list endpoint.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RemoteModel {
    pub id: String,
    pub provider: ProviderId,
    pub display_name: String,
    pub methods: Vec<String>,
    /// `speech`, `llm` or `other`.
    pub kind: String,
}

/// Blocking speech-to-text provider implementation.
pub trait SttProvider: Send + Sync {
    /// Provider identity.
    fn id(&self) -> ProviderId;

    /// Transcribe WAV audio using the provider's API.
    fn transcribe(
        &self,
        request: &SttRequest,
        api_key: &str,
        base_url: &str,
        timeout: Duration,
    ) -> Result<ProviderTranscription, ProviderError>;

    /// List models visible to this API key.
    fn list_models(
        &self,
        api_key: &str,
        base_url: &str,
        timeout: Duration,
    ) -> Result<Vec<RemoteModel>, ProviderError>;
}

/// Classified provider failure; every variant may fall through to the next
/// provider in the chain.
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("no API key configured for {0}")]
    MissingKey(ProviderId),
    #[error("{provider} authentication failed ({status}): {message}")]
    Auth {
        provider: ProviderId,
        status: u16,
        message: String,
    },
    #[error("{provider} rate limit reached: {message}")]
    RateLimited {
        provider: ProviderId,
        retry_after_secs: Option<u64>,
        message: String,
        quota: Option<QuotaSnapshot>,
    },
    #[error("{provider} rejected the request ({status}): {message}")]
    BadRequest {
        provider: ProviderId,
        status: u16,
        message: String,
    },
    #[error("{provider} server error ({status}): {message}")]
    Server {
        provider: ProviderId,
        status: u16,
        message: String,
    },
    #[error("{provider} network error: {message}")]
    Network {
        provider: ProviderId,
        message: String,
    },
    #[error("{provider} response could not be parsed: {message}")]
    Parse {
        provider: ProviderId,
        message: String,
    },
    #[error("{provider} does not support this request: {message}")]
    Unsupported {
        provider: ProviderId,
        message: String,
    },
}

impl ProviderError {
    pub fn provider(&self) -> &ProviderId {
        match self {
            ProviderError::MissingKey(p)
            | ProviderError::Auth { provider: p, .. }
            | ProviderError::RateLimited { provider: p, .. }
            | ProviderError::BadRequest { provider: p, .. }
            | ProviderError::Server { provider: p, .. }
            | ProviderError::Network { provider: p, .. }
            | ProviderError::Parse { provider: p, .. }
            | ProviderError::Unsupported { provider: p, .. } => p,
        }
    }

    /// A short category used in fallback attempt logs.
    pub fn category(&self) -> &'static str {
        match self {
            ProviderError::MissingKey(_) => "missing_key",
            ProviderError::Auth { .. } => "auth",
            ProviderError::RateLimited { .. } => "rate_limited",
            ProviderError::BadRequest { .. } => "bad_request",
            ProviderError::Server { .. } => "server",
            ProviderError::Network { .. } => "network",
            ProviderError::Parse { .. } => "parse",
            ProviderError::Unsupported { .. } => "unsupported",
        }
    }

    /// Suggested wait before retrying, when the provider supplied one.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            ProviderError::RateLimited {
                retry_after_secs: Some(s),
                ..
            } => Some(Duration::from_secs(*s)),
            _ => None,
        }
    }
}

/// Extract a useful message from an API error body.
pub fn error_message(body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        for pointer in ["/error/message", "/error/status", "/message", "/error"] {
            if let Some(value) = json.pointer(pointer) {
                if let Some(s) = value.as_str() {
                    return s.chars().take(400).collect();
                }
                if pointer == "/error" {
                    if let Some(s) = value.get("message").and_then(|v| v.as_str()) {
                        return s.chars().take(400).collect();
                    }
                }
            }
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "empty error body".to_owned()
    } else {
        trimmed.chars().take(400).collect()
    }
}

/// Parse `retry-after` if expressed in whole seconds.
pub fn retry_after_from_headers(headers: &HeaderMap) -> Option<u64> {
    headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .or_else(|| {
            headers
                .get("x-ratelimit-reset-requests")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_duration_hint)
        })
}

/// Parse reset hints such as `5m28s`, `1h2m3s`, `120ms`, or `45s` into seconds.
pub fn parse_duration_hint(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(seconds) = text.parse::<f64>() {
        return Some(seconds.ceil() as u64);
    }
    let mut total = 0.0;
    let mut number = String::new();
    let mut unit = String::new();
    let mut any = false;
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if !unit.is_empty() {
                total += apply_unit(&number, &unit)?;
                number.clear();
                unit.clear();
            }
            number.push(ch);
        } else if ch.is_ascii_alphabetic() {
            unit.push(ch);
        }
    }
    if !number.is_empty() {
        let value = apply_unit(&number, &unit)?;
        total += value;
        any = true;
    }
    any.then_some(total.ceil() as u64)
}

fn apply_unit(number: &str, unit: &str) -> Option<f64> {
    let value: f64 = number.parse().ok()?;
    match unit.to_ascii_lowercase().as_str() {
        "d" => Some(value * 86_400.0),
        "h" => Some(value * 3_600.0),
        "m" => Some(value * 60.0),
        "s" => Some(value),
        "ms" => Some(value / 1000.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn parses_groq_audio_and_request_windows() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-ratelimit-limit-audio-seconds",
            HeaderValue::from_static("1800"),
        );
        headers.insert(
            "x-ratelimit-remaining-audio-seconds",
            HeaderValue::from_static("1641"),
        );
        headers.insert(
            "x-ratelimit-reset-audio-seconds",
            HeaderValue::from_static("5m18s"),
        );
        headers.insert(
            "x-ratelimit-limit-requests",
            HeaderValue::from_static("100"),
        );
        headers.insert(
            "x-ratelimit-remaining-requests",
            HeaderValue::from_static("72"),
        );
        headers.insert(
            "x-ratelimit-reset-requests",
            HeaderValue::from_static("6h43m12s"),
        );
        let snap = quota_from_headers(&ProviderId::Groq, &headers).expect("snapshot");
        assert_eq!(snap.source, QuotaSource::Headers);
        let audio = snap
            .windows
            .iter()
            .find(|w| w.name == "Audio seconds")
            .expect("audio");
        assert_eq!(audio.limit, Some(1800.0));
        assert_eq!(audio.remaining, Some(1641.0));
        assert_eq!(audio.reset.as_deref(), Some("5m18s"));
        let requests = snap
            .windows
            .iter()
            .find(|w| w.name == "Requests")
            .expect("requests");
        assert_eq!(requests.remaining, Some(72.0));
    }

    #[test]
    fn parses_retry_after_and_duration_hints() {
        assert_eq!(parse_duration_hint("5m18s"), Some(318));
        assert_eq!(parse_duration_hint("6h43m12s"), Some(24_192));
        assert_eq!(parse_duration_hint("30"), Some(30));
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-ratelimit-limit-audio-seconds",
            HeaderValue::from_static("1800"),
        );
        let snap = quota_from_headers(&ProviderId::Groq, &headers).expect("snapshot");
        assert_eq!(snap.windows.len(), 1);
    }

    #[test]
    fn error_message_handles_gemini_and_openai_shapes() {
        assert_eq!(
            error_message(
                r#"{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#
            ),
            "Quota exceeded"
        );
        assert_eq!(
            error_message(
                r#"{"error":{"message":"Invalid API Key","type":"invalid_request_error"}}"#
            ),
            "Invalid API Key"
        );
    }
}
