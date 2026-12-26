# Berlivo architecture

Berlivo is a pure-Rust Windows desktop application (with portable core code)
that keeps Hex's dictation workflow and replaces the local speech engine with a
cloud multi-provider harness.

## Workspace layout

```
crates/berlivo-core/        library: providers, harness, cleanup, history, meetings, MCP, updates, settings, diagnostics
crates/berlivo-hardware/    reusable egui 0.31 hardware UI kit: tokens, typography, paint, materials, bar, OLED, key, knob, fader, slider, toggle, segmented, panel, title
apps/berlivo-cli/           `berlivo.exe` console CLI + update helper
apps/berlivo-app/           `berlivo-app.exe` native GUI (eframe/egui with AccessKit, cpal, tray-icon, Win32)
apps/berlivo-installer/     `berlivo-setup.exe` silent per-user installer/uninstaller
docs/                       inventory, parity checklist, architecture, providers, installer, release checklist, security
scripts/                    release build, verification gates and checks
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
- **`updates.rs`** — GitHub Releases API check with **Atom-feed fallback**
  (`releases.atom` + direct `releases/download/<tag>/<asset>` URLs) when the API
  is rate-limited (403/429), transient HTTP retries with bounded exponential
  backoff, cached last-good check (`updates/check-cache.json`, 12 h), checksum-
  verified staging plus PE signature/subsystem validation (`validate_pe`),
  stale staged-dir/temp sweep and rollback, atomic executable swap (rename old,
  copy new) and helper orchestration.
- **`diagnostics.rs`** — credential redaction (`redact_secrets`), size-capped
  log rotation (`append_log_line`, 1 MiB, two backups) and `build_support_bundle`.
- **`secrets.rs`** — Windows DPAPI (`CryptProtectData`) encrypted key blob.
- **`settings.rs`** — typed settings with `serde` defaults and dotted-path
  get/set including Hex-compatible aliases (`dictation_hotkey`, `labs.*`, …).
- **`labs.rs`** — registry of 103 Hex Labs entries (71 Windows + 32
  platform-only) and Berlivo support status.

## Desktop app (`apps/berlivo-app`)

- **UI thread** owns all mutable app state and renders with eframe/egui using
  the light flat **Berlivo Hardware UI** (ten panes, onboarding overlay, toast,
  custom frameless title bar). `app.rs` re-exports `berlivo_hardware as
  hardware`; custom widgets expose AccessKit roles/names so Narrator and UI
  Automation see buttons, checkboxes, sliders and window controls.
- **Command messages** (`messages.rs`): every background producer (tray menu
  and click threads, global keyboard hook, local API, HUD WndProc) sends
  `AppCommand` through `UiSender`, which sends on the channel and calls
  `egui::Context::request_repaint()`. That keeps tray/hidden recording, API
  calls and HUD actions immediate even when the main window is parked
  off-screen.
- **Tray/hidden mode**: closing to tray or launching `--hidden` calls
  `platform::park_window`: it saves the window style/rect/maximized state,
  switches to a `WS_EX_TOOLWINDOW` window without a taskbar button and moves it
  to `(-32000,-32000)` while staying shown to winit (a `Visible(false)` window
  stops receiving `RedrawRequested`). `ensure_parked` re-asserts the tool-window
  style each hidden frame on `--hidden` launches (winit can re-apply its stored
  flags after the first frame). `restore_window` restores style, rect,
  maximize state and focus. While parked and idle the app skips painting the
  main UI and schedules a 2 s repaint only for call detection (no timer when
  Meetings is off); active recording keeps the 33 ms cadence.
- **Window placement** (`settings.window_placement`): the normal window rect
  in physical pixels plus `maximized` is captured via `GetWindowPlacement`
  (so the restored size survives a maximized session), persisted with a 700 ms
  debounce and flushed on hide/quit, then clamped on launch to the nearest
  monitor work area (min 1000×600 logical scaled by monitor DPI, re-centered
  when the old monitor is gone) and re-applied in exact physical pixels on the
  first frame.
- **Tray** (`tray.rs`) shows dynamic labels: tooltip and digital icon badge
  follow engine state (`Idle`, `Recording`/`MeetingRecording`, `Transcribing`);
  menu item toggles between `Start dictation`, `Stop dictation` and disabled
  `Transcribing…`; left click restores the window, right click opens the menu.
  First close-to-tray queues a one-time restore toast.
- **Diagnostics**: panic hook writes redacted `crash.txt` + Windows minidump;
  About → Diagnostics offers Copy diagnostics / Save support bundle (see
  `diagnostics.rs` and `docs/security.md`).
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
- **Local API** (`api.rs`) binds `127.0.0.1:0`, writes a bearer token to
  `%LOCALAPPDATA%\Berlivo\local-api.json`, and forwards authenticated requests
  to the UI thread via a reply channel.
- **Platform glue** (`platform.rs`) handles clipboard/paste simulation
  (`SendInput` Ctrl+V / Ctrl+Shift+V, optional Return for YOLO mode), foreground
  app detection, clipboard file drops for audio, tones (`Beep`), single-instance
  mutex, GDI screen capture, layered HUD presentation, `park_window` /
  `restore_window` / `ensure_parked`, and window placement capture/clamping.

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

1. App/CLI checks `GET https://api.github.com/repos/<repo>/releases/latest`
   (or `/releases` for Dev channel) with bounded retry/backoff for transient
   failures. On API rate limit (403/429) or failure it immediately falls back
   to the public Atom feed (`releases.atom`) and direct download URLs. If both
   fail, a fresh (< 12 h) cached result from `updates\check-cache.json` is
   returned with `from_cache` and a note, instead of failing the check.
2. If `semver(latest) > semver(current)`, the user clicks **Install & restart**.
3. Worker sweeps stale `v*` directories/`*.download` temps, downloads into a
   clean `%LOCALAPPDATA%\Berlivo\updates\v<version>` with retries, hashes as it
   streams, verifies against the asset `digest` or `SHA256SUMS.txt`, and
   validates PE headers/subsystems (app GUI 2, CLI console 3). Any mismatch or
   failure deletes the version directory (rollback). Releases without a
   checksum are refused.
4. App saves its window placement, spawns `berlivo __apply-update --staged …
   --app … --pid … --launch …` with `CREATE_NO_WINDOW` and exits.
5. Helper waits up to 20 s for the app PID to exit, renames existing binaries to
   `*.old.exe`, copies staged binaries, removes backups with retries, sweeps
   leftover backups, launches the new app with `--updated`, and cleans old
   staged directories. The helper's own renamed `berlivo.old.exe` is locked
   while it runs, so it schedules a delayed hidden-`cmd` delete after exit. The
   installer also sweeps `*.old.exe`, `*.old` and `*.new` files on the next
   install or uninstall; its own self-delete passes the command line to
   `cmd.exe /C` verbatim (`raw_arg`) so quoting cannot silently fail.

Because `%LOCALAPPDATA%\Programs\Berlivo` is user-writable, this never prompts
for UAC.

## Security notes

- API keys live only in `secrets.dat`, DPAPI-encrypted to the current Windows
  user; they are never written to settings, logs, CLI output or the repo. Logs
  and the support bundle redact key/token patterns (`diagnostics.rs`).
- Local API binds loopback only and requires a 256-bit bearer token stored in
  the user's local app data; unauthorized requests get HTTP 401. `icacls`
  confirms `local-api.json` and `secrets.dat` inherit user-profile ACLs
  (SYSTEM, Administrators, current user only).
- Update downloads require matching SHA-256 checksums and valid PE headers/
  subsystems; a release without a checksum for an asset is refused.
- Release binaries are not Authenticode-signed (no certificate is configured);
  `scripts/release.ps1` signs with `signtool` and verifies
  `Get-AuthenticodeSignature` when a certificate is supplied. SmartScreen may
  warn until then. See `docs/security.md` and `docs/release-checklist.md`.
