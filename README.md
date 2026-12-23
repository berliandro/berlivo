# Berlivo

**Cloud voice-to-text harness — pure Rust, lightweight, fast.**

Berlivo is a parity-minded reimplementation of [Hex](https://github.com/anomalyco/hex)
3.9.0 for Windows. Hex runs speech-to-text locally; on a laptop without a strong
GPU that is slow. Berlivo keeps Hex's dictation workflow — hold a shortcut,
speak, get clean text at your cursor — and moves transcription to a
multi-provider cloud harness: **Groq Whisper large-v3-turbo** and **Google
Gemini Transcribe 1** (plus `gemini-3.5-transcribe`), with configurable routing
and fallback.

Berlivo's interface is the **"Berlivo Hardware UI"**: a modern-minimalist take on studio
audio equipment — flat bead-blasted aluminum surfaces with visible grain and crisp 1px
hairlines, glossy jet-black OLED glass, flat matte graphite controls and one record-red
accent (`#fa4635`). It uses its own embedded type system, **Space Grotesk** + **Space Mono**
(SIL OFL 1.1), and **Lucide** line icons (ISC) rendered as pure vector geometry in Rust — no
new crates. The floating **clean Berlivo bar HUD** is a wordmark-free, shorter aluminum slab
with a brass eyelet and OLED display, zero buttons or icons on the bar, and no colour strip.
Also included: frameless window with a slim custom title bar, tray menu, CLI, local API, MCP
server for meetings, silent per-user installer and no-UAC self-updates.

- Living parity checklist vs Hex: [`docs/parity-checklist.md`](docs/parity-checklist.md)
- Hex feature inventory studied from Hex 3.9.0: [`docs/hex-feature-inventory.md`](docs/hex-feature-inventory.md)
- Architecture: [`docs/architecture.md`](docs/architecture.md)
- Verified provider behaviour (Groq/Gemini, quota, A/B): [`docs/providers.md`](docs/providers.md)
- Installer and updates: [`docs/installer.md`](docs/installer.md)
- Berlivo Hardware UI specification: [`docs/design/DESIGN.md`](docs/design/DESIGN.md)
  (retired wood kit notes: [`docs/design/got-wood-ui.md`](docs/design/got-wood-ui.md))

![Berlivo Dictate pane](docs/screenshots/dictate.png)

Floating clean Berlivo bar HUD (recording / transcribing; no controls on the bar):

| Recording | Transcribing |
| --- | --- |
| ![HUD recording](docs/screenshots/hud-recording.png) | ![HUD processing](docs/screenshots/hud-processing.png) |

## Why the routing favours Gemini for Auto

A/B tests on a mixed Indonesian/English clip showed:

| Provider / model | Latency | Result |
| --- | --- | --- |
| Groq `whisper-large-v3-turbo` | ~0.8 s | Fast, but mangled code-switching (`"Besokkita meeting DopenCode Jamtiga Soar"`) |
| Gemini `gemini-transcribe-1` | 1.2–2.2 s | Exact: `"Okay, besok kita meeting di OpenCode jam tiga sore. Please check the pull request…"` |

So the default is:

- **Selected model:** `groq/whisper-large-v3-turbo` (fast for explicit languages)
- **Smart code-switching (on):** with Language = **Auto** (the default) and Groq
  selected, **Gemini Transcribe 1 is tried first**, then Groq as fallback.
- **Fallback chain:** configurable; default `Groq → Gemini`. Explicit-language
  dictations (English, Indonesian, …) go to the selected model first, then fall
  back to the other provider.
- Meetings with speaker diarization always use Gemini.
- AI rewrite / cleanup / meeting notes use `gemini/gemini-3.5-flash-lite` with
  `groq/openai/gpt-oss-20b` fallback.

Everything is configurable in **Models & APIs**.

## Quick start

### Install (per user, silent, no UAC)

Download the latest installer from
[GitHub Releases](https://github.com/berliandro/berlivo/releases/latest), then run:

```powershell
.\berlivo-setup.exe
```

The installer embeds Berlivo, copies it to `%LOCALAPPDATA%\Programs\Berlivo`,
adds it to your user `PATH`, creates a Start Menu shortcut (`Berlivo`), writes
an uninstall entry, and starts the app. No prompts, no admin rights.

Build the installer yourself:

```powershell
cargo build --release -p berlivo-app -p berlivo
cargo build --release -p berlivo-setup
.\target\release\berlivo-setup.exe --no-launch
```

Or run `scripts\release.ps1` to build everything into `dist\` with checksums.

### Add API keys

In the app: **Models & APIs → save key** for Groq and/or Gemini. Keys are stored
locally in `%LOCALAPPDATA%\Berlivo\secrets.dat`, encrypted with Windows DPAPI
(current user only). They are never written to the repository, settings, logs
or CLI output.

From the CLI / dotenv (for development):

```powershell
berlivo keys import-dotenv "D:\Personal\Time management\.env"
berlivo keys status
```

At least one key is required. For the mixed-language route, configure both.

### Dictate

- Default: **Ctrl + Shift + Space** hold to talk, release to transcribe; double-tap
  quickly for hands-free, press again to stop. Toggle mode is available in
  Settings.
- **Paste last:** Ctrl + Alt + V.
- **Cancel:** Esc while a toggled/locked recording runs (or enable Labs ›
  Cancel in any mode).
- If Berlivo's own window is focused, dictated text lands in the **Scratchpad**
  on the Dictate page.
- A **floating clean Berlivo bar HUD** (416×152 surface: 350.7×72 wordmark-free bar + soft cast
  shadow; or the 304×108 compact classic bar) appears at the top/bottom centre while recording,
  transcribing or recording a meeting: bead-blasted aluminum slab, brass eyelet and an OLED
  display with the live waveform, pulsing record dot, Space Mono timer (`00:14`) and centre line.
  It is rendered in the same frame (a CPU-rasterised egui bar uploaded straight to a layered
  window, no readback lag) with real per-pixel transparency, so the bar and its feathered shadow
  float over any app. The clean bar has **no buttons, icons, knobs or sliders** and never steals
  focus when it appears; click the bar to focus it and press Enter/Space to finish or Esc to
  cancel, or use the dictation/cancel shortcuts and the hardware keys on the Dictate deck.
- **Screenshot:** F9 (full screen PNG; Capture adds a countdown, copy-only mode
  and a recent-captures history).

## Feature tour

| Pane | What it does |
| --- | --- |
| **Dictate** | Control deck: the clean bar with live waveform/timer, graphite transport keys (record-red primary), Clean/RAW hardware switch, large matte-aluminum Input Sensitivity knob with radial dial, small graphite Tone Volume trim knob, route preview (primary + fallback), language, smart code-switching, last transcript (Final/Raw, copy/paste), scratchpad, recent dictations, stats strip, call-detected banner. |
| **History** | Search/rank history, split list + detail, final vs raw, copy/paste, playback of kept audio, re-transcribe with current model, "Fix output…" learned corrections, copy kept audio as a file, rewrite with current mode, stats with rollup outliving retention, kept cancelled words, two-step clear. |
| **Vocabulary** | Terms + "sounds like" spellings, boost levels, CSV import/export (Labs), sent to Gemini `custom_vocabulary` and Groq prompt, local post-replacement. |
| **Modes** | Global + app/site-scoped modes, `heard => wanted` corrections, built-in + custom `js:`/`ts:`/`cmd:` transformations, per-mode speech model/language, AI rewrite (prompt/model/cutoff/neutral/prompt style), instant "Try it" preview. |
| **Meetings** | Microphone + WASAPI system-audio loopback (You/Them tracks), live transcription line, Gemini diarization, notes/title/chapters, tags, search, audio import, call detection policies + auto-stop, radar term toasts, mic muting while dictating, Markdown / notes file export, SRT/VTT, retention, re-transcribe + restore. |
| **Capture** | Full-screen still screenshots via GDI, F9 shortcut, countdown, copy-only mode, folder, clipboard, recent-captures history (area/window picker and video remain roadmap). |
| **Models & APIs** | Groq/Gemini cards (encrypted keys, enabled toggles, base URLs, models, live model lists), speech model picker with filter/sort (Labs), routing/fallback chain, cleanup/rewrite text models, quota panel with refresh. |
| **Labs** | 104 labs entries (Hex Windows + platform-only + custom transforms) with live toggles, inline options including keyboard-layout model mappings, and honest Done / Cloud / Partial / Todo / N/A badges. |
| **Settings** | Flat grouped settings: shortcuts + recorder, audio (duck/mute/pause, sensitivity, release tail, 8 synthesized sound sets), output/cleanup (Chinese script, smart spacing), history, startup/theme, updates, local API, Ctrl+K search palette. |
| **About** | Update check + one-click install & restart, What's new, Activity log, parity summary, credits, data paths, shortcut reference, logs folder, onboarding replay. |

Other features: one light hardware universe (bead-blasted aluminum, OLED glass,
graphite controls, record-red accent), tray menu (Show, Start/stop dictation, Paste last, Quit), close-to-tray,
onboarding overlay, launch at login, single-instance handling, warm microphone
pre-roll (320 ms) and release tail, double-tap-only mode, shared-shortcut
pass-through, keyboard-layout and per-app model switching, keep cancelled
words, and a 4-step key/CTA first-run.

## CLI

`berlivo.exe` is the console CLI. Read commands work without the app; control
commands use the running app's loopback API (exit code 3 when it is not
running).

```powershell
berlivo --help
berlivo status --json
berlivo start                         # opens the app hidden in the tray
berlivo window show

berlivo transcribe meeting.m4a --json # direct cloud STT, no app needed
berlivo dictation start
berlivo dictation stop --print        # waits and prints the transcript
berlivo dictation toggle --json
berlivo paste-last

berlivo models list
berlivo models refresh
berlivo quota                         # Groq live headers + Gemini estimate
berlivo keys status
berlivo keys import-dotenv path\to\.env

berlivo settings list
berlivo settings get dictation_hotkey
berlivo settings set shortcut_mode toggle
berlivo settings set "labs.spoken_symbols" true

berlivo vocabulary list --json
berlivo vocabulary add OpenCode --sounds-like "open code,opencoat"
berlivo vocabulary export vocab.csv
berlivo vocabulary import vocab.csv

berlivo history --since 7d --search "release" --json
berlivo history --app slack --grep friday
berlivo history stats --since 30d --json   # needs: berlivo labs on history-stats
berlivo history clear --yes

berlivo labs list
berlivo labs on copy-only
berlivo labs off copy-only

berlivo meetings list --json
berlivo meetings show latest --md
berlivo meetings show latest --srt > call.srt
berlivo meetings search "release schedule"
berlivo meetings tags <id> --add release
berlivo meetings export <id>
berlivo meetings retranscribe <id> --language id
berlivo meetings restore-transcript <id>
berlivo meetings record / stop / copy-last
berlivo mcp                           # read-only meetings MCP over stdio

berlivo check-for-updates --json
berlivo launch-at-login on
berlivo devices
berlivo logs -n 30
```

Hex-compatible setting keys/aliases are supported (`dictation_hotkey`,
`shortcut_mode`, `paste_last_hotkey`, `cancel_hotkey`, `history_retention`,
`typing_wpm`, `clean_up_what_i_say`, `labs.*`, `meetings.*`, `capture.*`,
`updates.channel`, …). See `berlivo settings list`.

### Local API (CLI ↔ app)

The app binds `127.0.0.1:<random>` with a 256-bit bearer token written to
`%LOCALAPPDATA%\Berlivo\local-api.json` (token never logged). Endpoints:
`GET /status`, `POST /dictation`, `/paste-last`, `/settings/reload`,
`/history/clear`, `/meeting`, `/window`, `/shutdown`, `/onboarding`,
`/quota/refresh`, `/processing`, `GET /meetings/events` (snapshot).

### MCP

`berlivo mcp` serves recorded meetings read-only over stdio with the five Hex
tools (`list_meetings`, `search_transcripts`, `get_transcript`,
`get_meeting_notes`, `get_chapters`) and a `berlivo-meeting://<id>` resource
(`hex-meeting://<id>` is accepted too). It reads the meetings folder and never
starts or modifies the app.

Example `opencode.json`:

```json
{
  "mcp": {
    "servers": {
      "berlivo": { "type": "local", "command": ["berlivo", "mcp"] }
    }
  }
}
```

## Updates

Updates use GitHub Releases (default repo: `berliandro/berlivo`, configurable in
Settings → Updates → repository).

- **Check:** `GET /repos/<repo>/releases/latest` (Stable) or `/releases` (Dev).
- **Install & restart:** downloads `berlivo-app.exe` and `berlivo.exe` into
  `%LOCALAPPDATA%\Berlivo\updates\v<version>` and verifies SHA-256 against the
  release asset `digest` or `SHA256SUMS.txt`. A release without a checksum is
  refused.
- **Swap:** launches `berlivo __apply-update …`, exits, helper waits for the old
  PID, renames the current binaries to `*.old.exe`, copies the verified files,
  removes backups, and restarts the app. Entirely inside the user's own folders
  → **no UAC prompt**, restart in seconds.

Release assets to upload for a version:

1. `berlivo-app.exe`
2. `berlivo.exe`
3. `SHA256SUMS.txt` (generated by `scripts\release.ps1`)
4. `berlivo-setup.exe` (for new installs)
5. Optional: `Berlivo-<version>-windows-x64.zip`

**Current status:** [v0.3.0 is published](https://github.com/berliandro/berlivo/releases/tag/v0.3.0)
with all five assets above (`berlivo-app.exe`, `berlivo.exe`, `berlivo-setup.exe`,
`Berlivo-0.3.0-windows-x64.zip`, `SHA256SUMS.txt`).

- v0.3.0 is the **Berlivo Hardware UI** release: flat modern-minimal textured surfaces, embedded
  Space Grotesk + Space Mono type, Lucide icons, frameless custom title bar, and a same-frame
  CPU-rasterised floating clean-bar HUD (wordmark-free, shorter, no colour strip, cleaned light
  reflection; click to focus then Enter/Space/Esc).
- Workspace tests, fmt check, clippy and the release installer build pass; `berlivo --version`
  and `berlivo-setup --version` report `0.3.0`.
- The updater verifies `SHA256SUMS.txt` (generated by `scripts\release.ps1`) before swapping
  binaries; `gh release create v0.3.0` publishes the same five assets as v0.2.0 and v0.1.0.

## Build and test

Requirements: Rust stable (tested with 1.100 / edition 2021), Windows 10/11.
Optional: `ffmpeg` on PATH for importing non-WAV audio/video files in the CLI
and drop-to-transcribe.

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build --release -p berlivo-app -p berlivo
cargo build --release -p berlivo-setup
```

Layout:

```
crates/berlivo-core/       providers, harness, cleanup, history, meetings, MCP, updates, settings, DPAPI secrets
apps/berlivo-cli/          berlivo.exe CLI + __apply-update helper
apps/berlivo-app/          native egui app (hotkeys, cpal capture, HUD, tray, API, updater UI)
apps/berlivo-installer/    berlivo-setup.exe silent installer/uninstaller
docs/                      inventory, parity checklist, architecture, providers, installer
scripts/                   release build, checks
```

Tests include 79 core unit tests plus HTTP update-flow and live-release
integration tests covering cleanup parity with Hex, providers, quota parsing,
harness routing, history, meetings, MCP, updates/checksum/swap, secrets DPAPI
round-trip and vocab CSV; 34 installer tests; hotkey parsing and app engine
tests. Run `scripts\check.ps1` for fmt + tests + clippy `-D warnings` (all pass).
See `docs/parity-checklist.md` §0 for the verified evidence snapshot.

## Security and privacy

- API keys: DPAPI encrypted, local-only, never in repo/settings/logs/CLI output.
- Audio/text leave the machine only to the providers you configure with your
  own keys. No telemetry, no account, no bundled analytics.
- History, recordings, meetings, settings, logs live under `%APPDATA%\Berlivo`
  and `%LOCALAPPDATA%\Berlivo`. `BERLIVO_HOME` can relocate everything.
- Update assets must match SHA-256 checksums.
- Local API is loopback-only and bearer-token protected.

## Parity status and known gaps

Berlivo matches Hex's dictation surface closely, including the 71 Windows Labs
and many platform-only registry entries. Remaining gaps are tracked honestly in
[`docs/parity-checklist.md`](docs/parity-checklist.md), the largest being:

- Meetings capture the microphone only; **system-audio loopback** (other call
  participants) is not implemented yet.
- Capture is **still screenshots**; area/window picker, video screen recording,
  Annotate ink/narration/OpenCode routing are todo.
- History: no re-transcribe-in-place/playback of kept recordings yet.
- Pre-roll/release-tail audio, Windows audio ducking, smart spacing, double-tap
  only enforcement and browser URL detection for website modes are todo/partial.
- Arbitrary JS/TS transforms (`hex.config.ts`) are replaced by built-in
  transformations; cloud AI rewrite/cleanup/summaries replace local
  Apple-Intelligence/OpenCode features.
- UI is English-only; no What's new/Activity/HUD Lab/settings search yet.
- GitHub Releases updater is fully implemented and unit-tested but not yet
  exercised against a published release.

## License

MIT. Behaviour-compatible cleanup rules adapted from Hex (MIT) are credited in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
