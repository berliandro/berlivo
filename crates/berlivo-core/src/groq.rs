//! Groq speech-to-text provider (OpenAI-compatible audio transcriptions).
//!
//! Docs: `POST {base}/audio/transcriptions` with multipart form. Groq returns
//! `x-ratelimit-*` headers for audio seconds and requests, which the harness
//! records for the Quota view.

use std::time::{Duration, Instant};

use reqwest::blocking::{multipart, Client};
use reqwest::header::{HeaderMap, AUTHORIZATION};
use serde_json::Value;

use crate::provider::{
    error_message, now_ms, quota_from_headers, retry_after_from_headers, ProviderError, ProviderId,
    ProviderTranscription, ProviderUsage, QuotaSnapshot, RemoteModel, SttProvider, SttRequest,
    TranscriptSegment, WordTiming,
};

/// Default Groq API base (OpenAI-compatible).
pub const DEFAULT_BASE_URL: &str = "https://api.groq.com/openai/v1";

/// Groq STT provider.
#[derive(Clone, Debug, Default)]
pub struct GroqProvider;

impl GroqProvider {
    fn client(timeout: Duration) -> Result<Client, ProviderError> {
        Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(10))
            // Prefer IPv4: on several Windows networks an unroutable IPv6
            // route stalls before falling back, and curl -4 succeeds at once.
            .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
            .user_agent(concat!("Berlivo/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| ProviderError::Network {
                provider: ProviderId::Groq,
                message: format!("{e:#}"),
            })
    }

    fn classify(
        provider: &ProviderId,
        status: u16,
        headers: &HeaderMap,
        body: &str,
    ) -> ProviderError {
        let message = error_message(body);
        match status {
            401 | 403 => ProviderError::Auth {
                provider: provider.clone(),
                status,
                message,
            },
            429 => ProviderError::RateLimited {
                provider: provider.clone(),
                retry_after_secs: retry_after_from_headers(headers),
                message,
                quota: quota_from_headers(provider, headers),
            },
            500..=599 => ProviderError::Server {
                provider: provider.clone(),
                status,
                message,
            },
            _ => ProviderError::BadRequest {
                provider: provider.clone(),
                status,
                message,
            },
        }
    }
}

/// Build the prompt sent to Whisper's decoder for vocabulary biasing.
pub fn groq_prompt(request: &SttRequest) -> Option<String> {
    let mut parts = Vec::new();
    if !request.vocabulary.is_empty() {
        let terms: Vec<&str> = request
            .vocabulary
            .iter()
            .map(String::as_str)
            .take(180)
            .collect();
        parts.push(format!("Vocabulary: {}.", terms.join(", ")));
    }
    if let Some(prompt) = request
        .prompt
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        parts.push(prompt.to_owned());
    }
    if parts.is_empty() {
        None
    } else {
        // Whisper's prompt window is about 224 tokens; keep it compact.
        Some(parts.join(" ").chars().take(900).collect())
    }
}

/// Normalize a BCP-47-ish language tag to the ISO-639-1 code Whisper expects.
pub fn whisper_language(language: &str) -> Option<String> {
    let trimmed = language.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("auto")
        || trimmed.eq_ignore_ascii_case("multi")
    {
        return None;
    }
    let primary = trimmed
        .split(['-', '_', ','])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if primary.len() == 2 && primary.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(primary)
    } else if primary.len() == 3 && primary.chars().all(|c| c.is_ascii_alphabetic()) {
        // Whisper's Indonesian code is "id" (2 letters); a 3-letter tag would
        // be rejected, so let Whisper auto-detect instead.
        None
    } else {
        None
    }
}

impl SttProvider for GroqProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Groq
    }

    fn transcribe(
        &self,
        request: &SttRequest,
        api_key: &str,
        base_url: &str,
        timeout: Duration,
    ) -> Result<ProviderTranscription, ProviderError> {
        let provider = ProviderId::Groq;
        if api_key.trim().is_empty() {
            return Err(ProviderError::MissingKey(provider));
        }
        let client = Self::client(timeout)?;
        let url = format!("{}/audio/transcriptions", base_url.trim_end_matches('/'));
        let filename = if request.filename.is_empty() {
            "audio.wav".to_owned()
        } else {
            request.filename.clone()
        };
        let file_part = multipart::Part::bytes(request.audio.clone())
            .file_name(filename)
            .mime_str("audio/wav")
            .map_err(|e| ProviderError::BadRequest {
                provider: provider.clone(),
                status: 0,
                message: e.to_string(),
            })?;
        let mut form = multipart::Form::new()
            .part("file", file_part)
            .text("model", request.model.clone())
            .text("temperature", "0");
        if request.timestamps {
            form = form
                .text("response_format", "verbose_json")
                .text("timestamp_granularities[]", "word");
        } else {
            form = form.text("response_format", "json");
        }
        if request.mode == crate::provider::TranscriptionMode::Smart {
            // Whisper has no smart mode; keep verbatim transcription.
        }
        if let Some(language) = request.language.as_deref().and_then(whisper_language) {
            form = form.text("language", language);
        }
        if let Some(prompt) = groq_prompt(request) {
            form = form.text("prompt", prompt);
        }
        let started = Instant::now();
        let response = client
            .post(&url)
            .header(AUTHORIZATION, format!("Bearer {}", api_key.trim()))
            .multipart(form)
            .send()
            .map_err(|e| ProviderError::Network {
                provider: provider.clone(),
                message: e.to_string(),
            })?;
        let status = response.status();
        let headers = response.headers().clone();
        let request_id = headers
            .get("x-request-id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let quota = quota_from_headers(&provider, &headers);
        let body = response.text().map_err(|e| ProviderError::Network {
            provider: provider.clone(),
            message: e.to_string(),
        })?;
        if !status.is_success() {
            return Err(Self::classify(&provider, status.as_u16(), &headers, &body));
        }
        let latency_ms = started.elapsed().as_millis() as u64;
        let json: Value = serde_json::from_str(&body).map_err(|e| ProviderError::Parse {
            provider: provider.clone(),
            message: format!("invalid JSON: {e}"),
        })?;
        let text = json
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| ProviderError::Parse {
                provider: provider.clone(),
                message: "response has no text field".into(),
            })?
            .trim()
            .to_owned();
        let language = json
            .get("language")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let words: Vec<WordTiming> = json
            .get("words")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|w| {
                        Some(WordTiming {
                            word: w.get("word")?.as_str()?.to_owned(),
                            start_ms: secs_to_ms(w.get("start").and_then(Value::as_f64)),
                            end_ms: secs_to_ms(w.get("end").and_then(Value::as_f64)),
                            language: None,
                            speaker: None,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut segments: Vec<TranscriptSegment> = json
            .get("segments")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|s| {
                        Some(TranscriptSegment {
                            speaker: None,
                            start_ms: secs_to_ms(s.get("start").and_then(Value::as_f64)),
                            end_ms: secs_to_ms(s.get("end").and_then(Value::as_f64)),
                            text: s.get("text")?.as_str()?.trim().to_owned(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if segments.is_empty() && !text.is_empty() {
            segments.push(TranscriptSegment {
                speaker: None,
                start_ms: 0,
                end_ms: request.duration_ms,
                text: text.clone(),
            });
        }
        let gid = json
            .pointer("/x_groq/id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(ProviderTranscription {
            provider,
            model: request.model.clone(),
            text,
            language,
            latency_ms,
            words,
            segments,
            usage: ProviderUsage {
                audio_ms: request.duration_ms,
                ..Default::default()
            },
            quota: Some(quota.unwrap_or_else(|| QuotaSnapshot {
                provider: ProviderId::Groq,
                observed_at_ms: now_ms(),
                ..Default::default()
            })),
            request_id: gid.or(request_id),
        })
    }

    fn list_models(
        &self,
        api_key: &str,
        base_url: &str,
        timeout: Duration,
    ) -> Result<Vec<RemoteModel>, ProviderError> {
        let provider = ProviderId::Groq;
        if api_key.trim().is_empty() {
            return Err(ProviderError::MissingKey(provider));
        }
        let client = Self::client(timeout)?;
        let url = format!("{}/models", base_url.trim_end_matches('/'));
        let response = client
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {}", api_key.trim()))
            .send()
            .map_err(|e| ProviderError::Network {
                provider: provider.clone(),
                message: e.to_string(),
            })?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(Self::classify(&provider, status.as_u16(), &headers, &body));
        }
        let json: Value = serde_json::from_str(&body).map_err(|e| ProviderError::Parse {
            provider: provider.clone(),
            message: format!("invalid JSON: {e}"),
        })?;
        let models = json
            .get("data")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|m| {
                        let id = m.get("id")?.as_str()?.to_owned();
                        let kind = classify_groq_model(&id);
                        Some(RemoteModel {
                            display_name: id.clone(),
                            id,
                            provider: ProviderId::Groq,
                            methods: Vec::new(),
                            kind,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(models)
    }
}

fn classify_groq_model(id: &str) -> String {
    if id.contains("whisper") {
        "speech".into()
    } else if id.contains("orpheus") || id.contains("tts") {
        "other".into()
    } else {
        "llm".into()
    }
}

fn secs_to_ms(value: Option<f64>) -> u64 {
    value
        .map(|v| (v.max(0.0) * 1000.0).round() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_normalization_omits_auto_and_three_letter_codes() {
        assert_eq!(whisper_language("auto"), None);
        assert_eq!(whisper_language("multi"), None);
        assert_eq!(whisper_language("en-US"), Some("en".into()));
        assert_eq!(whisper_language("id_ID"), Some("id".into()));
        assert_eq!(whisper_language("yue"), None);
    }

    #[test]
    fn prompt_includes_vocabulary_and_stays_bounded() {
        let req = SttRequest {
            vocabulary: vec!["OpenCode".into(), "Jarimatika".into(), "Alfagift".into()],
            prompt: Some("Keep code-switching.".into()),
            ..Default::default()
        };
        let prompt = groq_prompt(&req).expect("prompt");
        assert!(prompt.contains("OpenCode"));
        assert!(prompt.ends_with("Keep code-switching."));
        let req = SttRequest {
            vocabulary: (0..500).map(|i| format!("term{i}")).collect(),
            ..Default::default()
        };
        assert!(groq_prompt(&req).expect("prompt").chars().count() <= 900);
    }
}
