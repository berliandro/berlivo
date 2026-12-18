//! Text-model calls used by Modes (AI rewrite), optional cloud cleanup and
//! meeting summaries. Uses the same provider keys and base URLs as the speech
//! harness; Gemini is preferred for text, Groq's chat models are a fallback.

use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Value};
use thiserror::Error;

use crate::harness::{HarnessPolicy, ModelSelection};
use crate::provider::{error_message, ProviderId};
use crate::secrets::Secrets;

/// Default text models per provider.
pub const DEFAULT_GEMINI_LLM: &str = "gemini-3.5-flash-lite";
/// Default Groq chat model.
pub const DEFAULT_GROQ_LLM: &str = "openai/gpt-oss-20b";

/// A finished text generation.
#[derive(Clone, Debug)]
pub struct LlmOutcome {
    pub provider: ProviderId,
    pub model: String,
    pub text: String,
    pub latency_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub used_fallback: bool,
}

/// Text generation failure across all providers.
#[derive(Debug, Error)]
#[error("text generation failed: {0}")]
pub struct LlmError(pub String);

fn client(timeout: Duration) -> Result<Client, LlmError> {
    Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(10))
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .user_agent(concat!("Berlivo/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| LlmError(format!("{e:#}")))
}

fn default_llm(provider: &ProviderId) -> &'static str {
    match provider {
        ProviderId::Groq => DEFAULT_GROQ_LLM,
        ProviderId::Gemini => DEFAULT_GEMINI_LLM,
        ProviderId::Custom(_) => "",
    }
}

fn gemini_generate(
    client: &Client,
    base_url: &str,
    api_key: &str,
    model: &str,
    system: Option<&str>,
    prompt: &str,
    temperature: f32,
    max_tokens: u32,
) -> Result<(String, u64, u64), String> {
    let url = format!(
        "{}/models/{}:generateContent",
        base_url.trim_end_matches('/'),
        model
    );
    let mut body = json!({
        "contents": [{"role": "user", "parts": [{"text": prompt}]}],
        "generationConfig": {"temperature": temperature, "maxOutputTokens": max_tokens}
    });
    if let Some(system) = system {
        body["system_instruction"] = json!({"parts": [{"text": system}]});
    }
    let response = client
        .post(url)
        .header("x-goog-api-key", api_key)
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
        .json(&body)
        .send()
        .map_err(|e| format!("network: {e}"))?;
    let status = response.status();
    let text = response.text().map_err(|e| format!("body: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            error_message(&text)
        ));
    }
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("parse: {e}"))?;
    let parts = json
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("no candidates in response: {}", error_message(&text)))?;
    let mut output = String::new();
    for part in parts {
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(t) = part.get("text").and_then(Value::as_str) {
            output.push_str(t);
        }
    }
    let input_tokens = json
        .pointer("/usageMetadata/promptTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = json
        .pointer("/usageMetadata/candidatesTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok((output.trim().to_owned(), input_tokens, output_tokens))
}

fn groq_chat(
    client: &Client,
    base_url: &str,
    api_key: &str,
    model: &str,
    system: Option<&str>,
    prompt: &str,
    temperature: f32,
    max_tokens: u32,
) -> Result<(String, u64, u64), String> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut messages = Vec::new();
    if let Some(system) = system {
        messages.push(json!({"role": "system", "content": system}));
    }
    messages.push(json!({"role": "user", "content": prompt}));
    let body = json!({
        "model": model,
        "messages": messages,
        "temperature": temperature,
        "max_completion_tokens": max_tokens
    });
    let response = client
        .post(url)
        .header(AUTHORIZATION, format!("Bearer {api_key}"))
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
        .json(&body)
        .send()
        .map_err(|e| format!("network: {e}"))?;
    let status = response.status();
    let text = response.text().map_err(|e| format!("body: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            error_message(&text)
        ));
    }
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("parse: {e}"))?;
    let output = json
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("no message content: {}", error_message(&text)))?
        .trim()
        .to_owned();
    let input_tokens = json
        .pointer("/usage/prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = json
        .pointer("/usage/completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok((output, input_tokens, output_tokens))
}

/// Generate text using the selected text model, then the other provider as
/// fallback. `selected` uses `provider/model` semantics (model may be empty to
/// use the provider's default text model).
pub fn generate_text(
    policy: &HarnessPolicy,
    secrets: &Secrets,
    selected: &ModelSelection,
    system: Option<&str>,
    prompt: &str,
    temperature: f32,
    max_tokens: u32,
) -> Result<LlmOutcome, LlmError> {
    let client = client(policy.timeout.min(Duration::from_secs(60)))?;
    let mut order: Vec<(ProviderId, String)> = Vec::new();
    let first_model = if selected.model.trim().is_empty() {
        default_llm(&selected.provider).to_owned()
    } else {
        selected.model.clone()
    };
    order.push((selected.provider.clone(), first_model));
    for provider in ProviderId::BUILTIN {
        if provider != selected.provider && policy.enabled.get(&provider).copied().unwrap_or(false)
        {
            order.push((provider.clone(), default_llm(&provider).to_owned()));
        }
    }
    let mut errors = Vec::new();
    let mut first = true;
    for (provider, model) in order {
        if !policy.enabled.get(&provider).copied().unwrap_or(true) && first {
            // Even if "enabled" is false for the harness, an explicit text
            // model choice still gets one try; fallbacks honor enabled.
        }
        let Some(key) = secrets.key(provider.clone()) else {
            errors.push(format!("{provider}: no API key"));
            first = false;
            continue;
        };
        let base_url = policy
            .base_urls
            .get(&provider)
            .map(String::as_str)
            .unwrap_or(match provider {
                ProviderId::Groq => crate::groq::DEFAULT_BASE_URL,
                ProviderId::Gemini => crate::gemini::DEFAULT_BASE_URL,
                ProviderId::Custom(_) => "",
            });
        let started = Instant::now();
        let result = match provider {
            ProviderId::Groq => groq_chat(
                &client,
                base_url,
                key,
                &model,
                system,
                prompt,
                temperature,
                max_tokens,
            ),
            ProviderId::Gemini => gemini_generate(
                &client,
                base_url,
                key,
                &model,
                system,
                prompt,
                temperature,
                max_tokens,
            ),
            ProviderId::Custom(_) => Err("custom text providers are not implemented".into()),
        };
        match result {
            Ok((text, input_tokens, output_tokens)) => {
                return Ok(LlmOutcome {
                    provider,
                    model,
                    text,
                    latency_ms: started.elapsed().as_millis() as u64,
                    input_tokens,
                    output_tokens,
                    used_fallback: !first,
                });
            }
            Err(error) => {
                errors.push(format!("{provider}/{model}: {error}"));
                first = false;
            }
        }
    }
    Err(LlmError(errors.join("; ")))
}

/// System prompt for the AI rewrite modes.
pub const REWRITE_SYSTEM_PROMPT: &str = "You rewrite dictated transcripts for the user. Follow the user's rewrite instruction exactly. Preserve the speaker's meaning, names, technical terms, and the language(s) they actually used (including code-switching between Indonesian and English). Never translate unless asked. Never add commentary, quotes, or markdown fences: output only the final text to insert.";

/// System prompt for optional cloud cleanup.
pub const CLEANUP_SYSTEM_PROMPT: &str = "You clean up dictated text. Remove filler words, stutters, repetitions, and spoken self-corrections; fix punctuation, capitalization, and obviously misheard words. Preserve the speaker's language(s), including Indonesian/English code-switching, their vocabulary, and their meaning. Do not summarize or add content. Output only the cleaned text.";

/// Build the prompt for a mode's AI rewrite.
pub fn rewrite_prompt(instruction: &str, transcript: &str) -> String {
    format!(
        "Rewrite instruction: {}\n\nTranscript:\n{}",
        instruction.trim(),
        transcript.trim()
    )
}

/// Prompt for meeting title/notes/summary.
pub fn summary_prompt(transcript: &str) -> String {
    format!(
        "Read this meeting transcript and respond in exactly three lines:\nTITLE: <short descriptive title, max 8 words>\nSUMMARY: <at most two sentences>\nCHAPTERS: <optional; a ';' separated list of mm:ss Topic — one line description, or NONE>\n\nTranscript:\n{}",
        transcript.chars().take(60_000).collect::<String>()
    )
}
