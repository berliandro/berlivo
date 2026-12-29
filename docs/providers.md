# Cloud providers: verified behaviour (2026-12-18)

All API details below were verified live on this machine with the keys from the
local `.env`, using synthetic speech generated locally with Windows TTS (not
Hex's private recordings). Sources: official Groq and Gemini API documentation
plus observed responses. Re-check before relying on limits or schemas.

## Groq

- **Transcription:** `POST https://api.groq.com/openai/v1/audio/transcriptions`
  (`Authorization: Bearer <key>`, multipart `file`, `model`,
  `response_format=json|verbose_json`, `language`, `temperature`,
  `prompt`, `timestamp_granularities[]=word`).
- **Models visible to this key (live `/models`):** `whisper-large-v3-turbo`,
  `whisper-large-v3`, `openai/gpt-oss-120b`, `openai/gpt-oss-20b`,
  `openai/gpt-oss-safeguard-20b`, `qwen/qwen3.8-27b`, `allam-2-7b`,
  `meta-llama/llama-prompt-guard-2-22m`, `meta-llama/llama-prompt-guard-2-86m`,
  `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi`.
- **Rate-limit headers observed:**
  `x-ratelimit-limit-requests`, `x-ratelimit-remaining-requests`,
  `x-ratelimit-reset-requests` (e.g. `6h43m12s`), plus — for clips longer than
  ~1 second — `x-ratelimit-limit-audio-seconds` (1800),
  `x-ratelimit-remaining-audio-seconds`, `x-ratelimit-reset-audio-seconds`.
  A 0.2 s or 0.4 s clip returned only request headers; a 1.2 s tone returned
  both windows. That is why the quota probe uses a quiet 1.2 s tone.
- **A/B observation (13.4 s Indonesian/English TTS clip):**
  - `whisper-large-v3-turbo`, auto: 782 ms, output
    `"Okay, Besok Kita meeting di open code jam Tiga sor Please check the pull request and update the documentation before we deploy to production Nanti aku kirim link niil wat slakye"`.
  - `whisper-large-v3-turbo`, `language=en` + prompt: 784 ms, similar errors
    (`"Besokkita meeting DopenCode Jamtiga Soar"`).
  - Conclusion: very fast, good for explicit single-language dictation, weak on
    Indonesian/English code-switching. Used as the primary model for explicit
    languages and English; fallback for Auto.

## Google Gemini

- **Transcription:** `POST https://generativelanguage.googleapis.com/v1beta/interactions`
  with header `x-goog-api-key`. Body:
  ```json
  {
    "model": "gemini-transcribe-1",
    "input": [{"type": "audio", "data": "<base64 wav>", "mime_type": "audio/wav"}],
    "generation_config": {
      "transcription_config": {
        "language_codes": [],
        "custom_vocabulary": ["OpenCode", "Jarimatika"],
        "mode": {"type": "verbatim", "timestamp_granularities": ["word"], "diarization_mode": "speaker"}
      }
    },
    "store": false
  }
  ```
  `mode` may be `"smart"` or `{"type":"verbatim"}`; Smart is incompatible with
  timestamps and diarization. `language_codes: []` enables automatic detection
  and code-switching.
- **Output:** `status: "completed"`, `steps[].content[].text`, and
  `annotations[].type == "word_info"` entries with `text`, `start_offset`
  (`"0.200s"`), `end_offset`, `language_code`, optional `speaker`
  (`"spk:0"`). Usage is in `usage.total_input_tokens` / `total_output_tokens`.
- **Models visible to this key:** 73, including `gemini-transcribe-1`,
  `gemini-3.5-transcribe`, live variants, `gemini-3.5-flash-lite`,
  `gemini-3.5-flash`, Gemini 4 text models, TTS/image models.
- **Text generation:** `POST /v1beta/models/<model>:generateContent` with
  `contents` and optional `system_instruction`; verified with
  `gemini-3.5-flash-lite` (HTTP 200, ~1.2 s).
- **Rate limits / quota:** response headers contain no quota information.
  Published free-tier limits for `gemini-transcribe-1` (official rate-limit
  docs, checked 2026-12-18): **30 RPM, 100,000 TPM, 300 RPD**. Berlivo shows
  these minus locally logged requests/tokens, clearly labelled **estimated**;
  paid tiers and other keys' usage are not included. A future improvement is
  querying Google Cloud Monitoring / AI Studio, which requires OAuth scopes
  beyond a plain API key.
- **Pricing (official model page):** free tier free of charge; paid input
  $1.25 / 1M tokens (~$0.0019/min audio), output $7.50 / 1M tokens, roughly
  $0.0032/min blended.
- **Limits:** inline request >14 MB is rejected by Berlivo before sending (the
  API allows up to 100 MB inline); diarization up to 15 minutes / 8 speakers;
  transcription up to 8 hours; custom vocabulary up to 1,000 terms. Berlivo
  slices longer recordings into 5-minute pieces at quiet pauses, so a single
  call stays well under the request limit.
- **A/B observation (same 13.4 s clip):**
  - Verbatim + vocabulary + word timestamps: 5.7 s first call, exact mixed
    transcription: `"Okay, besok kita meeting di OpenCode jam tiga sore. Please check the pull request and update the documentation before we deploy to production. Nanti aku kirim link-nya lewat Slack ya."`
  - Smart: 1.2 s warm call, identical text.
  - In-app self-test (Rust worker, 28 vocabulary terms): `gemini-transcribe-1`,
    2.17 s, exact text including `OpenCode`; detected language `ms` for this
    TTS accent (rules still behave: non-English so English-only filler removal
    is skipped).
  - Conclusion: best for Auto/code-switching; used first for Auto dictation
    when Groq is selected.

## Harness routing

- Default selected speech model: `groq/whisper-large-v3-turbo`; fallback chain
  `[groq, gemini]`.
- **Smart code-switching (default on):** if the selected provider is Groq and
  language is Auto/multi, Gemini Transcribe 1 is tried first, then Groq as
  fallback. Explicit languages use the selected model first, then the chain.
- Requests needing diarization only use Gemini.
- **Long recordings** are sliced automatically before each provider call:
  5-minute pieces for Gemini and 10-minute pieces for Groq, cut at the quietest
  pause near the limit. Chunks are transcribed sequentially and stitched with
  text and word/segment timestamp offsets. If the provider fails and the
  harness falls back, the next provider gets a fresh slice plan for its own
  spec.
- Failures (auth, rate limit, 4xx, 5xx, network, missing key) fall through to
  the next provider; network/5xx errors get one retry before falling through.
  A retry applies to the failing chunk only; earlier chunks are not resubmitted
  unless the whole provider fails and the harness moves to the fallback.
- Fallback attempts are returned by the CLI (`attempts`, `route`,
  `used_fallback`).
- Text models: cleanup/rewrite default to `gemini/gemini-3.5-flash-lite`, with
  `groq/openai/gpt-oss-20b` fallback.

## IPv4 note

On this machine an IPv6 route to some APIs sometimes stalled. Provider clients
bind an IPv4 local address (`0.0.0.0`) so requests consistently use IPv4, as
`curl -4` did in testing.
