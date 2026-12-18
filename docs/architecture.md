# Berlivo architecture

Berlivo is a pure-Rust Windows desktop application (with portable core code)
that keeps Hex's dictation workflow and replaces the local speech engine with a
cloud multi-provider harness.

## Workspace layout

```
crates/berlivo-core/        library: providers, harness, cleanup, history, meetings, MCP, updates, settings
apps/berlivo-cli/           `berlivo.exe` console CLI + update helper
apps/berlivo-app/           `berlivo-app.exe` native GUI (eframe/egui, cpal, tray-icon, Win32)
apps/berlivo-installer/     `berlivo-setup.exe` silent per-user installer/uninstaller
docs/                       inventory, parity checklist, architecture, providers, installer
scripts/                    release build and checks
```

## Core (`crates/berlivo-core`)

- **`provider.rs`** — provider-neutral speech types (`SttRequest`,
  `ProviderTranscription`, `WordTiming`, `TranscriptSegment`), static speech
  catalog, generic `x-ratelimit-*` parsing, `QuotaSnapshot`.
- **`groq.rs`** — Groq multipart `/audio/transcriptions`, prompt biasing,
  `verbose_json` word timestamps, request ID and header quotas.
- **`gemini.rs`** — Gemini `POST /v1beta/interactions` with inline base64 WAV,
  `transcription_config` (language codes, up to 1,000 custom vocabulary terms,
  verbatim/smart mode, word timestamps, speaker diarization), annotation
  parsing into words/segments, `/models` listing.
- **`harness.rs`** — routing, fallback chain, transient retries, quota state,
  local Gemini free-tier estimator, key validation and quota probes.
- **`llm.rs`** — text generation on Gemini `generateContent` with Groq chat
  fallback for AI rewrite, cloud cleanup and meeting notes.
- **`cleanup.rs` / `postprocess.rs`** — deterministic cleanup, vocabulary
  spellings, modes, replacements, built-in transformations, styles, signature
  and clipboard phrase; produces an `AiAction` plan for the app worker.
- **`history.rs`** — retained history, Kept WAV recordings, pruning, search,
  stats (WPM, time saved, top apps, heatmap, streaks).
- **`meetings.rs`** — meeting folders (`meeting.json` + `audio.wav`), speaker
  segments, chapters, notes, tags, search, retention, Markdown/SRT/VTT export
  and re-transcription snapshots.
- **`mcp.rs`** — read-only stdio MCP server (5 tools + resource).
- **`updates.rs`** — GitHub Releases check, checksum-verified staging, atomic
  executable swap (rename old, copy new), helper orchestration.
- **`secrets.rs`** — Windows DPAPI (`CryptProtectData`) encrypted key blob.
- **`settings.rs`** — typed settings with `serde` defaults and dotted-path
  get/set including Hex-compatible aliases (`dictation_hotkey`, `labs.*`, …).
- **`labs.rs`** — registry of 103 Hex Labs entries (71 Windows + 32
  platform-only) and Berlivo support status.

## Desktop app (`apps/berlivo-app`)

- **UI thread** owns all mutable app state and renders with eframe/egui using a
  custom charcoal/ember design system (ten panes, onboarding overlay, toast).
- **Keyboard hook thread** (`hotkeys.rs`) installs `WH_KEYBOARD_LL`, parses
  flexible shortcuts (chords, single keys, modifier-only), implements hold,
  toggle, 280 ms double-tap lock window, hold-through-keys, cancel suppression
  and forwards `AppCommand::Hotkey` messages.
- **Audio capture** (`audio_capture.rs`) uses cpal (WASAPI) into a shared
  `Arc<Mutex<Vec<f32>>>`; 16 kHz mono PCM16 WAV is encoded at stop with optional
  pause shortening.
- **Worker threads** (`engine.rs`) run cloud transcription and post-processing
  off the UI thread and send `WorkerEvent`s back. Meeting transcription and
  summarization run on their own worker.
- **Floating HUD** (`render_hud`) is a transparent, always-on-top, mouse
  pass-through immediate egui viewport shown while recording/transcribing, with
  dot and classic-bar modes, top/bottom/hidden positioning and live tail text.
- **Tray** (`tray.rs`) shows Show / Start-stop / Paste last / Quit.
- **Local API** (`api.rs`) binds `127.0.0.1:0`, writes a bearer token to
  `%LOCALAPPDATA%\Berlivo\local-api.json`, and forwards authenticated requests
  to the UI thread via a reply channel.
- **Platform glue** (`platform.rs`) handles clipboard/paste simulation
  (`SendInput` Ctrl+V / Ctrl+Shift+V, optional Return for YOLO mode), foreground
  app detection, clipboard file drops for audio, tones (`Beep`), single-instance
  mutex and GDI screen capture.

## Data locations

| Data | Location |
| --- | --- |
| Settings, history, kept dictation WAVs, usage, models cache | `%APPDATA%\Berlivo` |
| DPAPI-encrypted secrets, logs, quota cache, local API token, staged updates | `%LOCALAPPDATA%\Berlivo` |
| Meetings and exported Markdown (configurable) | `%USERPROFILE%\Documents\Berlivo Meetings` |
| Screenshots (configurable) | `%APPDATA%\Berlivo\captures\screenshots` |
| Program binaries (per-user install) | `%LOCALAPPDATA%\Programs\Berlivo` |

`BERLIVO_HOME` overrides everything into one directory for portable runs and
tests. `BERLIVO_DATA_DIR` / `BERLIVO_LOCAL_DIR` override individually.

## Update flow

1. App checks `GET https://api.github.com/repos/<repo>/releases/latest`
   (or `/releases` for Dev channel).
2. If `semver(latest) > semver(current)`, the user clicks **Install & restart**.
3. Worker downloads `berlivo-app.exe` and optional `berlivo.exe` into
   `%LOCALAPPDATA%\Berlivo\updates\v<version>`, hashing as it streams, and
   verifies against the asset `digest` or `SHA256SUMS.txt`; mismatch aborts.
4. App spawns `berlivo __apply-update --staged … --app … --pid … --launch …`
   with `CREATE_NO_WINDOW` and exits.
5. Helper waits up to 20 s for the app PID to exit, renames existing binaries to
   `*.old.exe`, copies staged binaries, removes backups, launches the new app
   with `--updated`, and cleans old staged directories.

Because `%LOCALAPPDATA%\Programs\Berlivo` is user-writable, this never prompts
for UAC.

## Security notes

- API keys live only in `secrets.dat`, DPAPI-encrypted to the current Windows
  user; they are never written to settings, logs, CLI output or the repo.
- Local API binds loopback only and requires a 256-bit bearer token stored in
  the user's local app data; unauthorized requests get HTTP 401.
- Update downloads require matching SHA-256 checksums; a release without a
  checksum for an asset is refused.
