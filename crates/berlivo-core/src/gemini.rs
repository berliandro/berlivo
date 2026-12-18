//! Google Gemini speech-to-text provider using the Interactions API.
//!
//! Verified December 2026 against `gemini-transcribe-1`:
//! `POST {base}/interactions` with inline base64 audio, optional
//! `transcription_config` for language hints, custom vocabulary, smart mode,
//! word timestamps and speaker diarization. The response's `steps` carry text
//! and `word_info` annotations.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::{json, Value};

use crate::provider::{
    error_message, now_ms, ProviderError, ProviderId, ProviderTranscription, ProviderUsage,
    QuotaSnapshot, RemoteModel, SttProvider, SttRequest, TranscriptSegment, TranscriptionMode,
    WordTiming,
};

/// Default Gemini API base.
pub const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

/// Gemini transcription provider.
#[derive(Clone, Debug, Default)]
pub struct GeminiProvider;

impl GeminiProvider {
    fn client(timeout: Duration) -> Result<Client, ProviderError> {
        Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(10))
            .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
            .user_agent(concat!("Berlivo/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| ProviderError::Network {
                provider: ProviderId::Gemini,
                message: format!("{e:#}"),
            })
    }

    fn classify(status: u16, headers: &HeaderMap, body: &str) -> ProviderError {
        let provider = ProviderId::Gemini;
        let message = error_message(body);
        match status {
            401 | 403 => ProviderError::Auth {
                provider,
                status,
                message,
            },
            429 => ProviderError::RateLimited {
                provider,
                retry_after_secs: headers
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok()),
                message,
                quota: None,
            },
            500..=599 => ProviderError::Server {
                provider,
                status,
                message,
            },
            _ => ProviderError::BadRequest {
                provider,
                status,
                message,
            },
        }
    }
}

/// Map a short language tag to the BCP-47 form Gemini documents.
pub fn gemini_language_code(language: &str) -> Option<String> {
    let trimmed = language.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("auto")
        || trimmed.eq_ignore_ascii_case("multi")
    {
        return None;
    }
    let primary = trimmed
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    Some(match primary.as_str() {
        "en" => "en-US".into(),
        "id" => "id-ID".into(),
        "ja" => "ja-JP".into(),
        "ko" => "ko-KR".into(),
        "zh" => "cmn-Hans-CN".into(),
        "yue" => "yue-Hant-HK".into(),
        "ms" => "ms-MY".into(),
        "vi" => "vi-VN".into(),
        "th" => "th-TH".into(),
        "hi" => "hi-IN".into(),
        "ar" => "ar-EG".into(),
        "fr" => "fr-FR".into(),
        "de" => "de-DE".into(),
        "es" => "es-ES".into(),
        "pt" => "pt-BR".into(),
        "it" => "it-IT".into(),
        "ru" => "ru-RU".into(),
        "nl" => "nl-NL".into(),
        "pl" => "pl-PL".into(),
        "tr" => "tr-TR".into(),
        "uk" => "uk-UA".into(),
        "fil" | "tl" => "fil-PH".into(),
        "jv" => "jv-ID".into(),
        "sv" => "sv-SE".into(),
        "da" => "da-DK".into(),
        "fi" => "fi-FI".into(),
        "no" | "nb" => "nb-NO".into(),
        "cs" => "cs-CZ".into(),
        "ro" => "ro-RO".into(),
        "hu" => "hu-HU".into(),
        "el" => "el-GR".into(),
        "he" => "he-IL".into(),
        _ => {
            if trimmed.contains('-') {
                return Some(trimmed.to_owned());
            }
            return None;
        }
    })
}

/// Build the JSON body for `POST /interactions`.
pub fn interaction_body(request: &SttRequest) -> Value {
    let b64 = BASE64.encode(&request.audio);
    let mut codes: Vec<String> = Vec::new();
    if let Some(language) = request.language.as_deref().and_then(gemini_language_code) {
        codes.push(language);
    }
    for hint in request
        .language_hints
        .iter()
        .filter_map(|h| gemini_language_code(h))
    {
        if !codes.contains(&hint) {
            codes.push(hint);
        }
    }
    let mut transcription = serde_json::Map::new();
    transcription.insert("language_codes".into(), json!(codes));

    let mut seen = std::collections::BTreeSet::new();
    let vocabulary: Vec<String> = request
        .vocabulary
        .iter()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty() && seen.insert(t.to_lowercase()))
        .take(1000)
        .collect();
    if !vocabulary.is_empty() {
        transcription.insert("custom_vocabulary".into(), json!(vocabulary));
    }

    if request.diarize || request.timestamps {
        let mut mode = serde_json::Map::new();
        mode.insert("type".into(), json!("verbatim"));
        if request.timestamps || request.diarize {
            mode.insert("timestamp_granularities".into(), json!(["word"]));
        }
        if request.diarize {
            mode.insert("diarization_mode".into(), json!("speaker"));
        }
        transcription.insert("mode".into(), Value::Object(mode));
    } else {
        let mode = match request.mode {
            TranscriptionMode::Smart => json!("smart"),
            TranscriptionMode::Verbatim => json!({"type": "verbatim"}),
        };
        transcription.insert("mode".into(), mode);
    }

    json!({
        "model": request.model,
        "input": [{
            "type": "audio",
            "data": b64,
            "mime_type": "audio/wav"
        }],
        "generation_config": {
            "transcription_config": Value::Object(transcription)
        },
        "store": false
    })
}

/// Parse the response of `POST /interactions` into our provider-neutral shape.
fn parse_interaction(
    json: &Value,
    request: &SttRequest,
    latency_ms: u64,
) -> Result<ProviderTranscription, ProviderError> {
    let provider = ProviderId::Gemini;
    let status = json.get("status").and_then(Value::as_str).unwrap_or("");
    if matches!(status, "failed" | "cancelled") {
        let message = json
            .get("errors")
            .and_then(Value::as_array)
            .and_then(|e| e.first())
            .and_then(|e| e.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("interaction failed")
            .to_owned();
        return Err(ProviderError::Server {
            provider,
            status: 0,
            message,
        });
    }

    let mut output_text: Option<String> = json
        .get("output_text")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut words: Vec<WordTiming> = Vec::new();
    let mut text_parts: Vec<String> = Vec::new();

    if let Some(steps) = json.get("steps").and_then(Value::as_array) {
        for step in steps {
            let step_type = step
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("model_output");
            if step_type != "model_output" {
                continue;
            }
            let Some(contents) = step.get("content").and_then(Value::as_array) else {
                continue;
            };
            for content in contents {
                if content.get("type").and_then(Value::as_str) != Some("text") {
                    continue;
                }
                if let Some(text) = content.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        text_parts.push(text.to_owned());
                    }
                }
                if let Some(annotations) = content.get("annotations").and_then(Value::as_array) {
                    for a in annotations {
                        if a.get("type").and_then(Value::as_str) != Some("word_info") {
                            continue;
                        }
                        let Some(word) = a.get("text").and_then(Value::as_str) else {
                            continue;
                        };
                        words.push(WordTiming {
                            word: word.to_owned(),
                            start_ms: parse_offset_ms(a.get("start_offset")),
                            end_ms: parse_offset_ms(a.get("end_offset")),
                            language: a
                                .get("language_code")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                            speaker: a.get("speaker").and_then(Value::as_str).map(str::to_owned),
                        });
                    }
                }
            }
        }
    }
    let text_from_parts = text_parts.join("");
    let text = match output_text.take() {
        Some(t) if !t.trim().is_empty() => t,
        _ => text_from_parts,
    };
    let text = text.trim().to_owned();

    // Most common language_code across annotations.
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for w in &words {
        if let Some(lang) = &w.language {
            *counts.entry(lang.clone()).or_default() += 1;
        }
    }
    let language = counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(lang, _)| lang);

    let segments = segments_from_words(&words, &text, request.duration_ms);
    let usage = json.get("usage");
    let input_tokens = usage
        .and_then(|u| u.get("total_input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = usage
        .and_then(|u| u.get("total_output_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let id = json.get("id").and_then(Value::as_str).map(str::to_owned);

    Ok(ProviderTranscription {
        provider,
        model: json
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| request.model.clone()),
        text,
        language,
        latency_ms,
        words,
        segments,
        usage: ProviderUsage {
            input_tokens,
            output_tokens,
            audio_ms: request.duration_ms,
        },
        quota: None,
        request_id: id,
    })
}

fn parse_offset_ms(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::String(s)) => {
            let s = s.trim().trim_end_matches('s');
            s.parse::<f64>()
                .map(|v| (v.max(0.0) * 1000.0).round() as u64)
                .unwrap_or(0)
        }
        Some(Value::Number(n)) => n
            .as_f64()
            .map(|v| (v.max(0.0) * 1000.0).round() as u64)
            .unwrap_or(0),
        _ => 0,
    }
}

/// Merge word annotations into speaker/utterance segments.
pub fn segments_from_words(
    words: &[WordTiming],
    fallback_text: &str,
    duration_ms: u64,
) -> Vec<TranscriptSegment> {
    if words.is_empty() {
        if fallback_text.trim().is_empty() {
            return Vec::new();
        }
        return vec![TranscriptSegment {
            speaker: None,
            start_ms: 0,
            end_ms: duration_ms,
            text: fallback_text.trim().to_owned(),
        }];
    }
    let mut segments: Vec<TranscriptSegment> = Vec::new();
    for word in words {
        let speaker = word.speaker.clone();
        let extend = segments.last().is_some_and(|last| last.speaker == speaker);
        if extend {
            if let Some(last) = segments.last_mut() {
                last.text.push(' ');
                last.text.push_str(word.word.trim());
                last.end_ms = word.end_ms.max(last.end_ms);
            }
        } else {
            segments.push(TranscriptSegment {
                speaker,
                start_ms: word.start_ms,
                end_ms: word.end_ms,
                text: word.word.trim().to_owned(),
            });
        }
    }
    for segment in &mut segments {
        segment.text = segment.text.trim().to_owned();
    }
    segments
}

impl SttProvider for GeminiProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Gemini
    }

    fn transcribe(
        &self,
        request: &SttRequest,
        api_key: &str,
        base_url: &str,
        timeout: Duration,
    ) -> Result<ProviderTranscription, ProviderError> {
        let provider = ProviderId::Gemini;
        if api_key.trim().is_empty() {
            return Err(ProviderError::MissingKey(provider));
        }
        // Inline requests over ~14 MB raw become slow and risk proxy limits.
        if request.audio.len() > 14 * 1024 * 1024 {
            return Err(ProviderError::Unsupported {
                provider,
                message: "audio is larger than the 14 MB inline limit; split long recordings or use Gemini Files API".into(),
            });
        }
        let client = Self::client(timeout)?;
        let url = format!("{}/interactions", base_url.trim_end_matches('/'));
        let body = interaction_body(request);
        let started = Instant::now();
        let response = client
            .post(&url)
            .header("x-goog-api-key", api_key.trim())
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
            .json(&body)
            .send()
            .map_err(|e| ProviderError::Network {
                provider: provider.clone(),
                message: e.to_string(),
            })?;
        let status = response.status();
        let headers = response.headers().clone();
        let body_text = response.text().map_err(|e| ProviderError::Network {
            provider: provider.clone(),
            message: e.to_string(),
        })?;
        if !status.is_success() {
            return Err(Self::classify(status.as_u16(), &headers, &body_text));
        }
        let latency_ms = started.elapsed().as_millis() as u64;
        let json: Value = serde_json::from_str(&body_text).map_err(|e| ProviderError::Parse {
            provider: provider.clone(),
            message: format!("invalid JSON: {e}"),
        })?;
        let mut parsed = parse_interaction(&json, request, latency_ms)?;
        parsed.quota = Some(QuotaSnapshot {
            provider: ProviderId::Gemini,
            observed_at_ms: now_ms(),
            source: crate::provider::QuotaSource::LocalEstimate,
            windows: Vec::new(),
            note: format!(
                "Gemini returned no rate-limit headers; this call used {} input and {} output tokens.",
                parsed.usage.input_tokens, parsed.usage.output_tokens
            ),
        });
        Ok(parsed)
    }

    fn list_models(
        &self,
        api_key: &str,
        base_url: &str,
        timeout: Duration,
    ) -> Result<Vec<RemoteModel>, ProviderError> {
        let provider = ProviderId::Gemini;
        if api_key.trim().is_empty() {
            return Err(ProviderError::MissingKey(provider.clone()));
        }
        let client = Self::client(timeout)?;
        let url = format!("{}/models?pageSize=200", base_url.trim_end_matches('/'));
        let response = client
            .get(&url)
            .header("x-goog-api-key", api_key.trim())
            .send()
            .map_err(|e| ProviderError::Network {
                provider: provider.clone(),
                message: e.to_string(),
            })?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(Self::classify(status.as_u16(), &headers, &body));
        }
        let json: Value = serde_json::from_str(&body).map_err(|e| ProviderError::Parse {
            provider: provider.clone(),
            message: format!("invalid JSON: {e}"),
        })?;
        let models = json
            .get("models")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|m| {
                        let id = m
                            .get("name")?
                            .as_str()?
                            .trim_start_matches("models/")
                            .to_owned();
                        let methods: Vec<String> = m
                            .get("supportedGenerationMethods")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(|v| v.as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let kind = if id.contains("transcribe") && !id.contains("live") {
                            "speech"
                        } else if methods.iter().any(|m| m == "generateContent")
                            && id.starts_with("gemini")
                        {
                            "llm"
                        } else {
                            "other"
                        };
                        Some(RemoteModel {
                            display_name: m
                                .get("displayName")
                                .and_then(Value::as_str)
                                .unwrap_or(&id)
                                .to_owned(),
                            id,
                            provider: ProviderId::Gemini,
                            methods,
                            kind: kind.into(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_language_tags_to_documented_bcp47_forms() {
        assert_eq!(gemini_language_code("en"), Some("en-US".into()));
        assert_eq!(gemini_language_code("id-ID"), Some("id-ID".into()));
        assert_eq!(gemini_language_code("auto"), None);
        assert_eq!(gemini_language_code("multi"), None);
    }

    #[test]
    fn diarization_request_uses_verbatim_word_mode() {
        let req = SttRequest {
            audio: vec![1, 2, 3],
            model: "gemini-transcribe-1".into(),
            language: None,
            vocabulary: vec!["OpenCode".into(), "opencode".into()],
            timestamps: true,
            diarize: true,
            ..Default::default()
        };
        let body = interaction_body(&req);
        assert_eq!(body["model"], "gemini-transcribe-1");
        assert_eq!(
            body["generation_config"]["transcription_config"]["mode"]["type"],
            "verbatim"
        );
        assert_eq!(
            body["generation_config"]["transcription_config"]["mode"]["diarization_mode"],
            "speaker"
        );
        assert_eq!(
            body["generation_config"]["transcription_config"]["custom_vocabulary"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );
        assert_eq!(body["store"], false);
    }

    #[test]
    fn parses_verified_interaction_shape_with_word_annotations() {
        let json: Value = serde_json::from_str(
            r#"{
              "id":"interactions/abc","model":"gemini-transcribe-1","status":"completed",
              "steps":[{"type":"model_output","content":[{"type":"text","text":"Halo OpenCode",
                "annotations":[
                  {"type":"word_info","text":"Halo","start_offset":"0.200s","end_offset":"0.500s","language_code":"id"},
                  {"type":"word_info","text":"OpenCode","start_offset":"0.500s","end_offset":"1.100s","language_code":"en"}
                ]}]}],
              "usage":{"total_input_tokens":20,"total_output_tokens":3}
            }"#,
        )
        .expect("json");
        let req = SttRequest {
            model: "gemini-transcribe-1".into(),
            duration_ms: 1500,
            ..Default::default()
        };
        let parsed = parse_interaction(&json, &req, 42).expect("parsed");
        assert_eq!(parsed.text, "Halo OpenCode");
        assert_eq!(parsed.words.len(), 2);
        assert_eq!(parsed.words[0].start_ms, 200);
        assert_eq!(parsed.language.as_deref(), Some("id"));
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.usage.input_tokens, 20);
    }

    #[test]
    fn splits_segments_when_speaker_changes() {
        let words = vec![
            WordTiming {
                word: "Hi".into(),
                start_ms: 0,
                end_ms: 100,
                language: None,
                speaker: Some("spk:0".into()),
            },
            WordTiming {
                word: "there".into(),
                start_ms: 100,
                end_ms: 300,
                language: None,
                speaker: Some("spk:0".into()),
            },
            WordTiming {
                word: "Hello".into(),
                start_ms: 400,
                end_ms: 600,
                language: None,
                speaker: Some("spk:1".into()),
            },
        ];
        let segments = segments_from_words(&words, "", 700);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].text, "Hi there");
        assert_eq!(segments[1].speaker.as_deref(), Some("spk:1"));
    }
}
