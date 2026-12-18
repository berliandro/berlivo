//! Multi-provider transcription harness: model routing, fallback chain,
//! quota snapshots and local usage accounting.
//!
//! Default routing:
//! - selected speech model + fallback chain (Groq and Gemini built in);
//! - with smart code-switch routing on, an Auto-language dictation whose
//!   selected provider is Groq goes to Gemini first (verified in A/B testing:
//!   Gemini Transcribe 1 handles mixed Indonesian/English far better), then
//!   falls back to Groq if Gemini fails;
//! - explicit-language dictations use the selected model first;
//! - meetings that ask for diarization go to Gemini first because Groq Whisper
//!   has no speaker diarization.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::audio::tone_wav;
use crate::gemini::GeminiProvider;
use crate::groq::GroqProvider;
use crate::provider::{
    now_ms, parse_duration_hint, ProviderError, ProviderId, ProviderTranscription, QuotaSnapshot,
    QuotaSource, QuotaWindow, RemoteModel, SttProvider, SttRequest,
};

/// Selected speech model (`provider/model`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSelection {
    pub provider: ProviderId,
    pub model: String,
}

impl ModelSelection {
    pub fn new(provider: ProviderId, model: impl Into<String>) -> Self {
        Self {
            provider,
            model: model.into(),
        }
    }

    pub fn key(&self) -> String {
        format!("{}/{}", self.provider.as_str(), self.model)
    }
}

/// Everything the harness needs to choose and call providers.
#[derive(Clone, Debug)]
pub struct HarnessPolicy {
    /// The speech model chosen in Settings.
    pub selected: ModelSelection,
    /// Fallback order after the selected provider. Missing providers are skipped.
    pub fallback_chain: Vec<ProviderId>,
    /// Route Auto-language dictation to Gemini first when Groq is selected.
    pub smart_code_switch: bool,
    /// Model configured for each provider when it is tried as a fallback.
    pub models: BTreeMap<ProviderId, String>,
    pub base_urls: BTreeMap<ProviderId, String>,
    pub enabled: BTreeMap<ProviderId, bool>,
    pub timeout: Duration,
    /// Extra attempts for transient network/5xx errors (429 never retried here;
    /// the next provider in the chain handles it instead).
    pub transient_retries: u32,
    /// Only-my-languages restriction for Auto dictation.
    pub only_my_languages: bool,
    pub language_hints: Vec<String>,
}

impl Default for HarnessPolicy {
    fn default() -> Self {
        let mut models = BTreeMap::new();
        models.insert(ProviderId::Groq, "whisper-large-v3-turbo".to_owned());
        models.insert(ProviderId::Gemini, "gemini-transcribe-1".to_owned());
        let mut base_urls = BTreeMap::new();
        base_urls.insert(ProviderId::Groq, crate::groq::DEFAULT_BASE_URL.to_owned());
        base_urls.insert(
            ProviderId::Gemini,
            crate::gemini::DEFAULT_BASE_URL.to_owned(),
        );
        let mut enabled = BTreeMap::new();
        enabled.insert(ProviderId::Groq, true);
        enabled.insert(ProviderId::Gemini, true);
        Self {
            selected: ModelSelection::new(ProviderId::Groq, "whisper-large-v3-turbo"),
            fallback_chain: vec![ProviderId::Groq, ProviderId::Gemini],
            smart_code_switch: true,
            models,
            base_urls,
            enabled,
            timeout: Duration::from_secs(90),
            transient_retries: 1,
            only_my_languages: false,
            language_hints: Vec::new(),
        }
    }
}

impl HarnessPolicy {
    fn base_url(&self, provider: &ProviderId) -> &str {
        self.base_urls
            .get(provider)
            .map(String::as_str)
            .unwrap_or(match provider {
                ProviderId::Groq => crate::groq::DEFAULT_BASE_URL,
                ProviderId::Gemini => crate::gemini::DEFAULT_BASE_URL,
                ProviderId::Custom(_) => "",
            })
    }

    fn enabled(&self, provider: &ProviderId) -> bool {
        self.enabled.get(provider).copied().unwrap_or(false)
    }

    /// The speech model that will be used if this provider is tried.
    pub fn model_for(&self, provider: &ProviderId) -> String {
        if *provider == self.selected.provider {
            self.selected.model.clone()
        } else {
            self.models
                .get(provider)
                .cloned()
                .unwrap_or_else(|| default_speech_model(provider).to_owned())
        }
    }
}

fn default_speech_model(provider: &ProviderId) -> &'static str {
    match provider {
        ProviderId::Groq => "whisper-large-v3-turbo",
        ProviderId::Gemini => "gemini-transcribe-1",
        ProviderId::Custom(_) => "",
    }
}

/// One provider's outcome within a harness attempt.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderAttempt {
    pub provider: ProviderId,
    pub model: String,
    pub ok: bool,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    pub latency_ms: u64,
}

/// Successful harness output, including fallback telemetry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TranscribeOutcome {
    pub result: ProviderTranscription,
    pub attempts: Vec<ProviderAttempt>,
    pub used_fallback: bool,
    /// Providers tried before the successful one, in order.
    pub route: Vec<String>,
}

/// Every provider failed.
#[derive(Debug, Error)]
#[error("all providers failed: {}", format_attempts(.attempts))]
pub struct HarnessError {
    pub attempts: Vec<ProviderAttempt>,
    pub last_error: Option<String>,
}

fn format_attempts(attempts: &[ProviderAttempt]) -> String {
    attempts
        .iter()
        .map(|a| {
            format!(
                "{}/{}: {}",
                a.provider.as_str(),
                a.model,
                a.message
                    .as_deref()
                    .or(a.category.as_deref())
                    .unwrap_or("failed")
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Persisted quota and local-usage state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QuotaState {
    pub snapshots: BTreeMap<String, QuotaSnapshot>,
    pub gemini_usage: Vec<GeminiUsage>,
    pub groq_last_probe_ms: Option<i64>,
}

/// One locally logged Gemini request for free-tier estimation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeminiUsage {
    pub at_ms: i64,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Published free-tier limits for Gemini Transcribe 1 (checked 2026-12-18):
/// 30 requests/minute, 100,000 tokens/minute, 300 requests/day.
pub const GEMINI_FREE_RPM: f64 = 30.0;
pub const GEMINI_FREE_TPM: f64 = 100_000.0;
pub const GEMINI_FREE_RPD: f64 = 300.0;

/// Result of a quota refresh for one provider.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuotaReport {
    pub provider: ProviderId,
    pub snapshot: QuotaSnapshot,
    pub key_ok: bool,
    #[serde(default)]
    pub detail: String,
}

/// Thread-safe transcription harness.
pub struct Harness {
    policy: Mutex<HarnessPolicy>,
    secrets: Mutex<crate::secrets::Secrets>,
    state: Mutex<QuotaState>,
    state_path: Option<PathBuf>,
    groq: GroqProvider,
    gemini: GeminiProvider,
}

impl Harness {
    /// Build a harness. When `state_path` is set, quota snapshots and local
    /// Gemini usage are persisted there.
    pub fn new(
        policy: HarnessPolicy,
        secrets: crate::secrets::Secrets,
        state_path: Option<PathBuf>,
    ) -> Self {
        let state = state_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<QuotaState>(&b).ok())
            .unwrap_or_default();
        Self {
            policy: Mutex::new(policy),
            secrets: Mutex::new(secrets),
            state: Mutex::new(state),
            state_path,
            groq: GroqProvider,
            gemini: GeminiProvider,
        }
    }

    /// Replace the policy (after settings change).
    pub fn set_policy(&self, policy: HarnessPolicy) {
        *self.policy.lock().expect("harness policy lock poisoned") = policy;
    }

    /// Replace held secrets after the user saves or removes a key.
    pub fn set_secrets(&self, secrets: crate::secrets::Secrets) {
        *self.secrets.lock().expect("harness secrets lock poisoned") = secrets;
    }

    /// Current policy clone.
    pub fn policy(&self) -> HarnessPolicy {
        self.policy
            .lock()
            .expect("harness policy lock poisoned")
            .clone()
    }

    fn persist_locked(&self, state: &QuotaState) {
        if let Some(path) = &self.state_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(bytes) = serde_json::to_vec_pretty(state) {
                let tmp = path.with_extension("json.tmp");
                if std::fs::write(&tmp, bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, path);
                }
            }
        }
    }

    fn api_key(&self, provider: &ProviderId) -> Option<String> {
        self.secrets
            .lock()
            .expect("harness secrets lock poisoned")
            .key(provider.clone())
            .map(str::to_owned)
    }

    /// Providers to try, in order, for a request. The first is the primary.
    pub fn candidate_providers(
        &self,
        request: &SttRequest,
        policy: &HarnessPolicy,
    ) -> Vec<ProviderId> {
        let selected = policy.selected.provider.clone();
        let mut order: Vec<ProviderId> = Vec::new();
        let language_is_auto = request
            .language
            .as_deref()
            .map(|l| {
                let l = l.trim().to_ascii_lowercase();
                l.is_empty() || l == "auto" || l == "multi" || l.contains(',')
            })
            .unwrap_or(true);

        let prefer_gemini = request.diarize
            || (policy.smart_code_switch
                && language_is_auto
                && selected == ProviderId::Groq
                && request.mode == crate::provider::TranscriptionMode::Verbatim);

        if prefer_gemini {
            order.push(ProviderId::Gemini);
            order.push(selected.clone());
        } else {
            order.push(selected.clone());
        }
        for provider in &policy.fallback_chain {
            if !order.contains(provider) {
                order.push(provider.clone());
            }
        }
        // Diarization is only offered by Gemini among built-ins.
        if request.diarize {
            order.retain(|p| *p == ProviderId::Gemini);
        }
        order.retain(|p| policy.enabled(p));
        order.dedup();
        order
    }

    /// Transcribe using routing + fallback. `request.model` and `request.language`
    /// are filled from policy/request as needed.
    pub fn transcribe(&self, mut request: SttRequest) -> Result<TranscribeOutcome, HarnessError> {
        let policy = self.policy();
        let providers = self.candidate_providers(&request, &policy);
        let mut attempts = Vec::new();
        let mut route = Vec::new();
        let mut last_error = None;
        let original_language = request.language.clone();

        if policy.only_my_languages
            && !policy.language_hints.is_empty()
            && request.language.as_deref().is_none_or(|l| {
                let l = l.to_ascii_lowercase();
                l.is_empty() || l == "auto" || l == "multi"
            })
        {
            request.language_hints = policy.language_hints.clone();
        } else {
            request.language_hints.clear();
        }

        for provider in providers {
            let model = policy.model_for(&provider);
            let base_url = policy.base_url(&provider).to_owned();
            let key = match self.api_key(&provider) {
                Some(key) => key,
                None => {
                    let err = ProviderError::MissingKey(provider.clone());
                    attempts.push(ProviderAttempt {
                        provider: provider.clone(),
                        model,
                        ok: false,
                        category: Some(err.category().into()),
                        message: Some(err.to_string()),
                        latency_ms: 0,
                    });
                    last_error = Some(err.to_string());
                    continue;
                }
            };
            route.push(format!("{}/{}", provider.as_str(), model));
            request.model = model.clone();
            request.language = original_language.clone();

            let mut tries = 0u32;
            loop {
                let started = Instant::now();
                let result = match provider {
                    ProviderId::Groq => {
                        self.groq
                            .transcribe(&request, &key, &base_url, policy.timeout)
                    }
                    ProviderId::Gemini => {
                        self.gemini
                            .transcribe(&request, &key, &base_url, policy.timeout)
                    }
                    ProviderId::Custom(_) => Err(ProviderError::Unsupported {
                        provider: provider.clone(),
                        message: "custom providers are not implemented yet".into(),
                    }),
                };
                match result {
                    Ok(mut transcription) => {
                        let latency_ms = started.elapsed().as_millis() as u64;
                        attempts.push(ProviderAttempt {
                            provider: provider.clone(),
                            model: model.clone(),
                            ok: true,
                            category: None,
                            message: None,
                            latency_ms,
                        });
                        self.record_success(&transcription);
                        // Strip the raw unknown quota placeholder from the result.
                        if let Some(q) = &transcription.quota {
                            if q.source == QuotaSource::Unavailable
                                || (q.source == QuotaSource::LocalEstimate && q.windows.is_empty())
                            {
                                transcription.quota = self.snapshot_for(&provider);
                            }
                        }
                        let used_fallback = attempts.iter().any(|a| !a.ok);
                        return Ok(TranscribeOutcome {
                            result: transcription,
                            attempts,
                            used_fallback,
                            route,
                        });
                    }
                    Err(error) => {
                        let latency_ms = started.elapsed().as_millis() as u64;
                        if let ProviderError::RateLimited { quota: Some(q), .. } = &error {
                            self.record_quota(q);
                        }
                        let retryable = matches!(
                            error,
                            ProviderError::Network { .. } | ProviderError::Server { .. }
                        );
                        if retryable && tries < policy.transient_retries {
                            tries += 1;
                            std::thread::sleep(Duration::from_millis(350 * u64::from(tries)));
                            continue;
                        }
                        attempts.push(ProviderAttempt {
                            provider: provider.clone(),
                            model: model.clone(),
                            ok: false,
                            category: Some(error.category().into()),
                            message: Some(error.to_string()),
                            latency_ms,
                        });
                        last_error = Some(error.to_string());
                        break;
                    }
                }
            }
        }
        Err(HarnessError {
            attempts,
            last_error,
        })
    }

    fn record_success(&self, transcription: &ProviderTranscription) {
        let mut state = self.state.lock().expect("quota state lock poisoned");
        if let Some(q) = &transcription.quota {
            if !q.windows.is_empty() || q.source == QuotaSource::Headers {
                state
                    .snapshots
                    .insert(q.provider.as_str().to_owned(), q.clone());
            }
        }
        if transcription.provider == ProviderId::Gemini
            && transcription.model.contains("gemini")
            && transcription.usage.input_tokens > 0
        {
            state.gemini_usage.push(GeminiUsage {
                at_ms: now_ms(),
                input_tokens: transcription.usage.input_tokens,
                output_tokens: transcription.usage.output_tokens,
            });
            prune_gemini_usage(&mut state.gemini_usage);
            let snapshot = gemini_local_snapshot(&state.gemini_usage);
            state.snapshots.insert("gemini".into(), snapshot);
        }
        self.persist_locked(&state);
    }

    fn record_quota(&self, snapshot: &QuotaSnapshot) {
        let mut state = self.state.lock().expect("quota state lock poisoned");
        state
            .snapshots
            .insert(snapshot.provider.as_str().to_owned(), snapshot.clone());
        self.persist_locked(&state);
    }

    /// Latest stored snapshot for one provider.
    pub fn snapshot_for(&self, provider: &ProviderId) -> Option<QuotaSnapshot> {
        let snapshot = self
            .state
            .lock()
            .expect("quota state lock poisoned")
            .snapshots
            .get(provider.as_str())
            .cloned();
        snapshot.map(|mut s| {
            if s.provider == ProviderId::Gemini && s.source == QuotaSource::LocalEstimate {
                let state = self.state.lock().expect("quota state lock poisoned");
                s = gemini_local_snapshot(&state.gemini_usage);
            }
            s
        })
    }

    /// Every stored snapshot (Groq live headers, Gemini local estimate).
    pub fn all_snapshots(&self) -> Vec<QuotaSnapshot> {
        let providers = [ProviderId::Groq, ProviderId::Gemini];
        let mut out = Vec::new();
        for p in providers {
            if let Some(s) = self.snapshot_for(&p) {
                out.push(s);
            }
        }
        out
    }

    /// Check keys and refresh available quota information.
    ///
    /// Groq: sends a quiet 1.2 s tone clip to the transcription endpoint to
    /// read the live `x-ratelimit-*` headers (costs one request and ~1.2 audio
    /// seconds). Gemini: validates the key through the models endpoint and
    /// builds an estimate from published free-tier limits plus locally logged
    /// requests, because Gemini returns no quota headers.
    pub fn refresh_quota(&self) -> Vec<QuotaReport> {
        let policy = self.policy();
        let mut reports = Vec::new();
        for provider in [ProviderId::Groq, ProviderId::Gemini] {
            let Some(key) = self.api_key(&provider) else {
                reports.push(QuotaReport {
                    provider: provider.clone(),
                    snapshot: QuotaSnapshot {
                        provider: provider.clone(),
                        observed_at_ms: now_ms(),
                        source: QuotaSource::Unavailable,
                        windows: Vec::new(),
                        note: "No API key configured.".into(),
                    },
                    key_ok: false,
                    detail: "missing key".into(),
                });
                continue;
            };
            let base_url = policy.base_url(&provider).to_owned();
            match provider {
                ProviderId::Groq => {
                    // Groq returns audio-seconds headers only for clips longer
                    // than about one second; a quiet 1.2 s tone yields both
                    // request and audio-seconds windows for ~1.2 audio seconds.
                    let wav = tone_wav(1200, 440.0);
                    let req = SttRequest {
                        audio: wav,
                        filename: "quota-probe.wav".into(),
                        model: default_speech_model(&provider).to_owned(),
                        duration_ms: 1200,
                        ..Default::default()
                    };
                    match self
                        .groq
                        .transcribe(&req, &key, &base_url, Duration::from_secs(30))
                    {
                        Ok(tx) => {
                            let snapshot = tx.quota.unwrap_or_default();
                            if snapshot.windows.is_empty() {
                                reports.push(QuotaReport {
                                    provider: provider.clone(),
                                    snapshot: self.snapshot_for(&provider).unwrap_or_default(),
                                    key_ok: true,
                                    detail: "key valid, but Groq returned no rate-limit headers"
                                        .into(),
                                });
                            } else {
                                self.record_quota(&snapshot);
                                reports.push(QuotaReport {
                                    provider: provider.clone(),
                                    snapshot,
                                    key_ok: true,
                                    detail: "live x-ratelimit headers refreshed with a quiet 1.2 s probe".into(),
                                });
                            }
                        }
                        Err(error) => {
                            if let ProviderError::RateLimited { quota: Some(q), .. } = &error {
                                self.record_quota(q);
                            }
                            reports.push(QuotaReport {
                                provider: provider.clone(),
                                snapshot: self.snapshot_for(&provider).unwrap_or(QuotaSnapshot {
                                    provider: provider.clone(),
                                    observed_at_ms: now_ms(),
                                    ..Default::default()
                                }),
                                key_ok: !matches!(
                                    error,
                                    ProviderError::Auth { .. } | ProviderError::MissingKey(_)
                                ),
                                detail: error.to_string(),
                            });
                        }
                    }
                }
                ProviderId::Gemini => {
                    // One quick retry: transient DNS/route hiccups are common on
                    // IPv4-only paths and a key check is cheap.
                    let mut attempt = 0;
                    let result = loop {
                        match self
                            .gemini
                            .list_models(&key, &base_url, Duration::from_secs(30))
                        {
                            Err(ProviderError::Network { .. })
                            | Err(ProviderError::Server { .. })
                                if attempt == 0 =>
                            {
                                attempt += 1;
                                std::thread::sleep(Duration::from_millis(350));
                            }
                            other => break other,
                        }
                    };
                    match result {
                        Ok(models) => {
                            let snapshot = {
                                let state = self.state.lock().expect("quota state lock poisoned");
                                gemini_local_snapshot(&state.gemini_usage)
                            };
                            self.record_quota(&snapshot);
                            let speech = models.iter().filter(|m| m.kind == "speech").count();
                            reports.push(QuotaReport {
                            provider: provider.clone(),
                            snapshot,
                            key_ok: true,
                            detail: format!(
                                "key valid; {speech} transcription models visible. Google returns no per-key quota headers, so the windows compare published free-tier limits with Berlivo's locally logged requests."
                            ),
                        });
                        }
                        Err(error) => reports.push(QuotaReport {
                            provider: provider.clone(),
                            snapshot: self.snapshot_for(&provider).unwrap_or_default(),
                            key_ok: false,
                            detail: error.to_string(),
                        }),
                    }
                }
                ProviderId::Custom(_) => {}
            }
        }
        reports
    }

    /// List live models for a provider using its stored key.
    pub fn list_models(&self, provider: &ProviderId) -> Result<Vec<RemoteModel>, ProviderError> {
        let policy = self.policy();
        let key = self
            .api_key(provider)
            .ok_or_else(|| ProviderError::MissingKey(provider.clone()))?;
        let base_url = policy.base_url(provider);
        match provider {
            ProviderId::Groq => self
                .groq
                .list_models(&key, base_url, Duration::from_secs(30)),
            ProviderId::Gemini => self
                .gemini
                .list_models(&key, base_url, Duration::from_secs(30)),
            ProviderId::Custom(_) => Err(ProviderError::Unsupported {
                provider: provider.clone(),
                message: "custom providers are not implemented yet".into(),
            }),
        }
    }
}

fn prune_gemini_usage(usage: &mut Vec<GeminiUsage>) {
    let cutoff = now_ms() - 2 * 86_400_000;
    usage.retain(|u| u.at_ms >= cutoff);
}

/// Build a Gemini quota snapshot from published free-tier limits and locally
/// logged usage. Clearly marked `LocalEstimate`.
pub fn gemini_local_snapshot(usage: &[GeminiUsage]) -> QuotaSnapshot {
    let now = now_ms();
    let minute_ago = now - 60_000;
    let day_ago = now - 86_400_000;
    let rpm = usage.iter().filter(|u| u.at_ms >= minute_ago).count() as f64;
    let rpd = usage.iter().filter(|u| u.at_ms >= day_ago).count() as f64;
    let tpm: f64 = usage
        .iter()
        .filter(|u| u.at_ms >= minute_ago)
        .map(|u| (u.input_tokens + u.output_tokens) as f64)
        .sum();
    QuotaSnapshot {
        provider: ProviderId::Gemini,
        observed_at_ms: now,
        source: QuotaSource::LocalEstimate,
        windows: vec![
            QuotaWindow {
                name: "Requests / minute".into(),
                unit: "requests".into(),
                limit: Some(GEMINI_FREE_RPM),
                remaining: Some((GEMINI_FREE_RPM - rpm).max(0.0)),
                reset: Some("rolling 60 s".into()),
                estimated: true,
            },
            QuotaWindow {
                name: "Tokens / minute".into(),
                unit: "tokens".into(),
                limit: Some(GEMINI_FREE_TPM),
                remaining: Some((GEMINI_FREE_TPM - tpm).max(0.0)),
                reset: Some("rolling 60 s".into()),
                estimated: true,
            },
            QuotaWindow {
                name: "Requests / day".into(),
                unit: "requests".into(),
                limit: Some(GEMINI_FREE_RPD),
                remaining: Some((GEMINI_FREE_RPD - rpd).max(0.0)),
                reset: Some("midnight Pacific".into()),
                estimated: true,
            },
        ],
        note: "Google returns no quota headers for Gemini API keys. Windows use published free-tier limits for gemini-transcribe-1 (checked 2026-12-18) minus Berlivo's locally logged requests; paid tiers and other usage are not included.".into(),
    }
}

/// Parse a reset hint into seconds for display comparisons.
pub fn reset_seconds(window: &QuotaWindow) -> Option<u64> {
    window.reset.as_deref().and_then(parse_duration_hint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::TranscriptionMode;

    fn req(language: Option<&str>) -> SttRequest {
        SttRequest {
            language: language.map(str::to_owned),
            mode: TranscriptionMode::Verbatim,
            ..Default::default()
        }
    }

    #[test]
    fn smart_routing_sends_auto_dictation_to_gemini_first_then_groq() {
        let harness = Harness::new(HarnessPolicy::default(), Default::default(), None);
        let policy = harness.policy();
        assert_eq!(
            harness.candidate_providers(&req(Some("auto")), &policy),
            vec![ProviderId::Gemini, ProviderId::Groq]
        );
        assert_eq!(
            harness.candidate_providers(&req(Some("en")), &policy),
            vec![ProviderId::Groq, ProviderId::Gemini]
        );
        assert_eq!(
            harness.candidate_providers(&req(Some("id,en")), &policy),
            vec![ProviderId::Gemini, ProviderId::Groq]
        );
    }

    #[test]
    fn smart_routing_can_be_disabled() {
        let policy = HarnessPolicy {
            smart_code_switch: false,
            ..HarnessPolicy::default()
        };
        let harness = Harness::new(policy, Default::default(), None);
        let p = harness.policy();
        assert_eq!(
            harness.candidate_providers(&req(Some("auto")), &p),
            vec![ProviderId::Groq, ProviderId::Gemini]
        );
    }

    #[test]
    fn selected_model_controls_primary_and_fallback_uses_other_model() {
        let policy = HarnessPolicy {
            selected: ModelSelection::new(ProviderId::Gemini, "gemini-3.5-transcribe"),
            smart_code_switch: true,
            ..HarnessPolicy::default()
        };
        let harness = Harness::new(policy, Default::default(), None);
        let p = harness.policy();
        assert_eq!(
            harness.candidate_providers(&req(Some("en")), &p),
            vec![ProviderId::Gemini, ProviderId::Groq]
        );
        assert_eq!(p.model_for(&ProviderId::Gemini), "gemini-3.5-transcribe");
        assert_eq!(p.model_for(&ProviderId::Groq), "whisper-large-v3-turbo");
    }

    #[test]
    fn diarized_requests_only_use_gemini() {
        let harness = Harness::new(HarnessPolicy::default(), Default::default(), None);
        let p = harness.policy();
        let mut request = req(Some("en"));
        request.diarize = true;
        assert_eq!(
            harness.candidate_providers(&request, &p),
            vec![ProviderId::Gemini]
        );
    }

    #[test]
    fn gemini_local_estimate_counts_recent_requests() {
        let now = now_ms();
        let usage = vec![
            GeminiUsage {
                at_ms: now - 10_000,
                input_tokens: 100,
                output_tokens: 20,
            },
            GeminiUsage {
                at_ms: now - 5_000,
                input_tokens: 100,
                output_tokens: 20,
            },
            GeminiUsage {
                at_ms: now - 120_000,
                input_tokens: 500,
                output_tokens: 100,
            },
        ];
        let snap = gemini_local_snapshot(&usage);
        assert_eq!(snap.source, QuotaSource::LocalEstimate);
        let rpm = snap
            .windows
            .iter()
            .find(|w| w.name == "Requests / minute")
            .expect("rpm");
        assert_eq!(rpm.remaining, Some(28.0));
        assert!(rpm.estimated);
        let rpd = snap
            .windows
            .iter()
            .find(|w| w.name == "Requests / day")
            .expect("rpd");
        assert_eq!(rpd.remaining, Some(297.0));
    }
}
