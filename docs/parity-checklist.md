# Berlivo ↔ Hex 3.9.0 parity checklist (living document)

Legend: `[x]` done and exercised · `[~]` partial or cloud-adapted (see note) ·
`[ ]` todo / not yet implemented · `N/A` macOS/Linux-only or tied to local
models/OpenCode.

Full feature enumeration studied from Hex 3.9.0: `docs/hex-feature-inventory.md`.
Provider/API verification: `docs/providers.md`. Last updated: 2026-12-18.

## 0. Verified evidence snapshot

- [x] Core library tests: 79 unit tests passed, plus mock-HTTP update-flow
      integration test (`tests/updates_http.rs`) and live GitHub release test
      (`tests/live_updates.rs`, ignored by default).
- [x] Installer tests: 34 passed (`cargo test -p berlivo-setup`).
- [x] App tests: hotkey parsing, engine stop-phrase (`cargo test -p berlivo-app`).
- [x] CLI definition check (`cargo test -p berlivo`).
- [x] `cargo fmt --check`, `cargo test --workspace` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass (`scripts/check.ps1`).
- [x] GitHub repo and release published:
      <https://github.com/berliandro/berlivo/releases/tag/v0.1.0> with
      `berlivo-app.exe`, `berlivo.exe`, `berlivo-setup.exe`,
      `Berlivo-0.1.0-windows-x64.zip`, `SHA256SUMS.txt` (GitHub SHA-256 digests).
- [x] Live update check/download: CLI reports `0.1.0` up to date; live test as
      `0.0.9` downloaded both release binaries, verified checksums and PE
      headers (8,180,224 + 3,627,008 bytes).
- [x] Update helper swap: `berlivo __apply-update` replaced staged app + CLI
      binaries in temp targets, removed backup and launched the restart target.
- [x] Release installer installed per-user to `%LOCALAPPDATA%\Programs\Berlivo`
      (installed binary hashes match `dist\`, PATH + Start Menu shortcut +
      HKCU uninstall entry verified; no UAC).
- [x] Live transcription: Groq whisper-large-v3-turbo (782 ms) and Gemini
      gemini-transcribe-1 (2.17 s through the app's Rust worker) on a synthetic
      mixed Indonesian/English clip; Gemini text exact, Groq fast but poor on
      code-switching.
- [x] Live quota refresh: Groq x-ratelimit Audio seconds (1799/1800) and
      Requests via 1.2 s tone probe; Gemini local estimate from published free
      limits.
- [x] App GUI launches, local API authenticates, CLI `status`, `dictation
      start/stop --print --json` (1.2 s worker round trip), settings set/get,
      labs on/off, window show.
- [x] Hotkey end-to-end with developer audio + synthetic SendInput keys:
      Ctrl+Shift+Space down → state `recording` → release → worker → history
      entry + transcript rendered + audio kept `history-audio/1.wav`.
- [x] Floating HUD viewport captured over other windows while recording.
- [x] Installer: compiled release, silent per-user install, Start Menu shortcut,
      uninstall registry entry, user PATH; update swap/checksum helpers tested.

## 1. Dictation runtime

- [x] Global hold-to-talk and toggle modes (`shortcut_mode`).
- [x] Double-tap hands-free lock (280 ms delayed release; second quick press
      locks instead of stopping).
- [~] Double-tap only: setting persisted and exposed, not enforced by the hook.
- [x] Cancel shortcut (Toggle, locked, or Labs › Cancel in any mode); Escape is
      swallowed only while recording is active.
- [x] Raw dictation shortcut and UI Raw toggle; skips Output steps.
- [x] Second dictation shortcut, terminal-paste shortcut, paste-last shortcut,
      model-switch shortcut (alternate model/language), meeting shortcut.
- [x] Configurable shortcuts recorded in Settings/Capture; hex-style names
      (`right-option`, modifier-only chords) parse correctly.
- [x] Default chord Ctrl+Shift+Space; left/right modifier-only bindings supported.
- [x] Hold-through-keys lab: modifier-only holds survive other keys after 1 s.
- [~] Share shortcut lab: hook consumes trigger keys; not shared with other apps.
- [~] Keyboard model switching / app model switching: settings/shortcut surface
      only; automatic switching not wired.
- [ ] Pre-roll buffer before press and configurable release tail (audio starts at
      the key press; release captures until key up).
- [x] Microphone list, selected mic or system default, Bluetooth-avoid heuristic.
- [~] Release microphone while idle / keep mic open: stream is always opened
      per dictation and closed on stop; keep-open timer is not used.
- [ ] While dictating: mute / pause media / duck system audio (setting stored,
      no audio session control yet).
- [x] Recording / stop / cancel / error tones with themes including Rise and fall.
- [x] Skip long pauses before upload (`shorten_pauses`, 240 ms keep, speech intact).
- [x] Stop phrase lab (trailing phrase trimmed; periodic cloud snapshots trigger
      automatic stop while recording).
- [x] Live text lab (periodic cloud chunk snapshots; shown in HUD tail and hero).
- [x] Model switch shortcut toggles selected model/language at runtime.
- [x] App model switching by foreground app name via Modes; browser-host mode
      matching exists in the engine but URL/host detection is not wired yet.
- [x] Floating HUD: transparent, always-on-top, click-through immediate viewport;
      top/bottom/hidden; dot mode and Classic slim bar/orb; live words tail.
- [~] Dictation indicator for meeting recording shares the HUD (meeting state line).
- [x] Single-instance app; second launch asks the running instance to show.

## 2. Output pipeline & paste

- [x] Raw text vs final text stored and shown; `--raw` / Raw toggle.
- [x] Spoken formatting (English/Spanish/Italian) — Hex-compatible rules.
- [x] Spoken symbols (English + Spanish/Italian language-gated) — Hex-compatible.
- [x] Remove filler words (English) — Hex-compatible rules.
- [x] Tech terms: recasing, plurals, spelled-letter runs "a p i" → API, pairs
      CI/CD, GitHub, macOS; skips backtick code spans.
- [x] Italian cleanup (hesitations + accent/apostrophe fixes).
- [x] Clean up what I say: local deterministic English cleanup (spacing,
      punctuation, duplicate words, pronoun I, spoken emails/URLs, casing).
- [x] Optional cloud cleanup through Gemini 3.5 Flash-Lite / Groq fallback.
- [x] Vocabulary prompt terms to providers (Gemini up to 1,000; Groq prompt up
      to ~180 terms / 900 chars).
- [x] Vocabulary "sounds like" replacement post-transcription; longest match,
      whole phrase, case-insensitive; Boost Off disables.
- [x] Sound-alike lab: exact sounds-like + split-compound rejoining
      (`open code` → `OpenCode`); full accent/phonetic heuristic partial.
- [x] Modes: Global + custom per app / website host; first match wins.
- [x] Mode corrections (`heard => wanted`), longest whole-phrase match.
- [x] Built-in transformations: trim, lowercase, uppercase, sentence case,
      title case, bullets, numbered, single line, strip empty lines.
- [ ] Arbitrary JS/TS transformations from `hex.config.ts` / `hex commands`.
- [x] AI rewrite per mode: prompt, model override, deadline display, skip short
      rewrites under N words (with lab), neutral voice, coding-prompt rewrite.
- [x] Voice prompt lab ("rewrite this …" utterance split into instruction + body).
- [x] Dictation style lab: Polished, Casual, Notes, Verbatim.
- [~] Chinese script conversion (simplified / Traditional TW / HK): setting
      stored; CJK↔Latin spacing implemented, character conversion not yet.
- [~] CJK spacing between Han/Kana and Latin/digits (no-op for non-CJK).
- [x] Signature lab (own line or same line, max 200 chars validation logic,
      skipped when already signed).
- [x] Clipboard phrase lab (whole-word, multiple occurrences, quoted clipboard,
      empty clipboard leaves phrase).
- [x] Paste via clipboard + simulated Ctrl+V (SendInput).
- [x] Paste with Ctrl+Shift+V (setting / terminal shortcut).
- [x] Copy only lab (clipboard, no paste).
- [x] Keep on clipboard lab; restore previous clipboard text otherwise.
- [x] Paste last (shortcut, tray, UI, history detail).
- [x] YOLO mode lab: sends Return after paste; optional app allow-list; only
      when original window is still foreground.
- [~] Smart spacing (space before a dictation after a word): setting stored, not
      implemented (no caret/UIA text probe).
- [~] Output fixes lab: Output preview + result card link to Vocabulary; no
      one-click "Fix this" free-form correction.
- [x] Scratchpad insert when Berlivo itself is focused (test surface).

## 3. History & stats

- [x] History entries: timestamp, app, mode, final, raw, provider/model,
      language, duration, latency, kept recording path, kind.
- [x] Retention off/day/week/month/forever; 10,000 entries / 16 MiB caps; prunes
      expired entries and owned recordings; atomic JSON save.
- [x] Keep recordings lab: 16 kHz mono WAV per dictation in `history-audio/`.
- [x] Kept recordings pruned with entries; Copy audio file lab places WAV on the
      clipboard as a file drop (temp copy).
- [x] Search (substring + ranked fuzzy/stem-ish), grep raw/final, app filter,
      since/until parsing (`3d`, `today`, date, RFC 3339), oldest first, limit.
- [x] Raw vs final compare in History detail (with History actions lab gating
      always-compare), copy, paste into focused app.
- [x] History actions lab: "Rewrite with current mode & copy" (deterministic)
      without mutating stored history.
- [x] Dictation stats (Labs › History stats): dictations, words, speaking WPM,
      time saved vs typing WPM, top apps, peak hour, current/longest streak,
      heatmap, average latency; compact strip above History / Dictate.
- [ ] Stats rollup outliving retention (`usage.json` equivalent) is not
      implemented yet; stats read retained history only.
- [x] Clear history two-step confirmation in UI; CLI requires `--yes`; removes
      owned recordings.
- [ ] Re-transcribe a kept dictation recording with another model from History.
- [ ] Kept-audio playback in the app.
- [ ] Keep cancelled words lab (macOS-only in Hex registry).

## 4. Vocabulary

- [x] Add, merge duplicates, remove; case-insensitive term match.
- [x] Sounds-like spellings stored per term, comma input, dedupe.
- [x] Boost levels Off/Light/Normal/Strong controlling prompt inclusion and
      replacement.
- [x] CSV import (merge) / export with quoted fields (Labs › Vocabulary CSV).
- [x] Per-mode vocabulary merged ahead of shared list.

## 5. Models, APIs and quota

- [x] Groq provider (whisper-large-v3-turbo, whisper-large-v3; multipart,
      verbose_json timestamps, prompt biasing, error classification).
- [x] Gemini provider (gemini-transcribe-1, gemini-3.5-transcribe; Interactions
      API inline audio, custom vocabulary, smart/verbatim, timestamps,
      diarization; only-models list).
- [x] Multi-provider harness: selectable speech model, configurable fallback
      chain order, enabled toggles, smart code-switch routing, transient retry,
      attempt telemetry, all-failed error with attempts.
- [x] Provider model listing live + cached (`models-cache.json`); cards show
      speech models clickable to select.
- [x] Masked key status; keys saved DPAPI-encrypted; remove/clear; never echoed.
- [x] Quota pane: Groq live headers (requests + audio seconds after 1.2 s probe),
      Gemini key validation + published free-tier estimate with local usage;
      cached snapshots persisted.
- [ ] Gemini account-tier quota (OAuth/Monitoring/AI Studio integration).
- [x] Configurable base URLs, default fallback models, text models.
- [x] Provider/model selection reflects in Dictate route card, status JSON, CLI.
- [~] Model list sort/filter labs: picker sort/filter not implemented (catalog is
      4 cloud models); benchmark-details notes are shown.
- [x] Benchmark details lab: quality/speed/context notes shown on cards.
- [N/A] Local GGUF models (Parakeet, Whisper local, Qwen, Cohere, etc.), model
      download/import/quant labs, Parakeet Ultra, unload-idle, model-in-place.
- [x] Text models: Gemini 3.5 Flash-Lite default, Groq gpt-oss-20b fallback.

## 6. Meetings

- [x] Meetings pane, on/off setup, record/stop/discard, mic-only capture.
- [x] Cloud transcription with Gemini Transcribe 1, speaker diarization lab
      (Speaker 1..N), automatic mixed-language handling.
- [x] Notes pane: title, at most two sentences summary, chapters from cloud
      model; heuristic local chapters when summaries off.
- [x] Search: stemmed/fuzzy, quoted phrases, tags/title/notes, top two hits per
      meeting.
- [x] Tags: add/remove, search by tag, YAML frontmatter in exported Markdown.
- [x] Markdown export (+ separate linked Notes file, descriptive file names),
      SRT/VTT rendering (`meetings subtitles`, `show --srt/--vtt`).
- [x] Retention (day/week/month/forever via settings; Off treated as 7 days as
      in Hex) and separate audio retention; exported Markdown never touched by
      retention; manual delete removes folder and exported files.
- [x] Re-transcribe from kept audio with optional language; previous transcript
      snapshot retained; Restore previous swaps back.
- [x] CLI: list/show/chapters/search/tags/export/subtitles/retranscribe/
      restore-transcript/delete/record/stop/copy-last; MCP server.
- [ ] System-audio capture (WASAPI loopback) and two-track You/Them separation.
- [ ] Call detection / provider policies / auto-record when call starts.
- [ ] Live transcription + live chapters during the call (currently after stop).
- [ ] Import audio files as meetings (Hex macOS has Import audio).
- [ ] Speaker names from Slack huddles / Google Meet window (Gemini diarization
      labels voices instead).
- [ ] Calendar matching/reminders (not available on Windows Hex either).
- [ ] Echo suppression, meeting microphone mute, meeting radar, audio source lab.
- [x] Meeting shortcut lab, meeting tags lab, retranscribe lab, meeting API
      status lab (partial), lifecycle events snapshot endpoint.
- [N/A] OpenCode summaries — replaced by cloud Gemini summaries.

## 7. Capture / Annotate

- [x] Global screenshot shortcut (F9 configurable), enable toggle, save folder,
      copy to clipboard, PNG via Windows GDI, tray/global shortcut wiring.
- [x] Capture pane status list and open folder/latest.
- [ ] Area/window picker, countdown timer, freeze screen, screenshot history,
      quick-access cards, pin/markup editor, private history overlay.
- [ ] Video screen recording with system audio/mic, unified capture bar,
      Annotate ink overlay, narration, rolling 15 s replay buffer.
- [ ] Annotate package (`.hexannotation`), contact sheet, frames, zoom/inspect,
      agent skills, OpenCode session routing / auto-send rules.
- [N/A] macOS-only screenshot features (Retina scaling, codecs, OCR dev tools).

## 8. CLI, local API and MCP

- [x] `berlivo` CLI: status, start, quit, restart, dictation
      start/stop/toggle/cancel (--print/--raw/--language/--model), paste-last,
      transcribe (WAV + ffmpeg formats, --provider/--model/--language/--smart/
      --timestamps/--output/--json), settings list/get/set, keys status/set/
      import-env/import-dotenv, models list/refresh, quota [--cached],
      vocabulary list/add/remove/export/import, history (+clear/stats), meetings
      (all listed in §6), labs list/on/off, mcp, logs, window show/hide,
      onboarding replay, check-for-updates, launch-at-login, devices.
- [x] Exit codes: 3 not running, 4 no speech, 1 error, 2 usage.
- [x] `--json` versioned replies; history and meetings work without the app.
- [x] Settings aliases for Hex dotted keys (`dictation_hotkey`, `shortcut_mode`,
      `history_retention`, `labs.*`, `meetings.export.*`, …).
- [x] Local API: bearer token, loopback random port, `/status`, `/dictation`,
      `/paste-last`, `/settings/reload`, `/history/clear`, `/meeting` (record/
      stop/copy-last/cancel), `/window`, `/shutdown`, `/onboarding`,
      `/quota/refresh`, `/processing` (Global deterministic; fails when AI
      rewrite is on), `/meetings/events` (snapshot, not SSE stream).
- [~] Local API surface vs Hex: no `/control` generic command, `/transcriptions`,
      `/dictations`, `/models`, `/streams`, `/meetings/active/levels` streaming.
- [x] MCP stdio server read-only: `list_meetings`, `search_transcripts`,
      `get_transcript`, `get_meeting_notes`, `get_chapters`; resource
      `berlivo-meeting://<id>` and `hex-meeting://<id>` alias.
- [x] `logs` reads NDJSON event log or process log.

## 9. App shell, UI, onboarding, settings

- [x] Own visual identity (charcoal/ember "Berlivo" palette, vector logo, vector
      nav icons, rounded cards, custom switches/pills/keycaps, native title bar).
- [x] Ten panes: Dictate, History, Vocabulary, Modes, Meetings, Capture, Models
      & APIs, Labs, Settings, About.
- [x] Light and dark themes + system follow; flat grouped Settings.
- [x] Onboarding overlay (4 steps), replay from About / CLI.
- [x] Tray icon with Show / Start-stop / Paste-last / Quit; double-click shows.
- [x] Close button hides to tray; Quit via tray/CLI/API.
- [x] Toasts, empty states, error surfaces, first-run key CTA.
- [x] Launch at login (HKCU Run key, no admin), status display.
- [x] Desktop drag-and-drop transcription (Labs › Drop to transcribe): not yet.
- [ ] What's new / changelog pane, Activity pane, HUD Lab, Settings search
      (Ctrl+K palette), keyboard navigation of lists.
- [ ] UI translations (Hex has 13 interface languages; Berlivo is English-only).
- [x] Settings pane covers shortcuts, audio, output, history, startup, theme,
      update channel, local API, plus Labs inline options.
- [~] Sound set selection themes beyond Classic/Rise-and-fall use the same Beep
      patterns (no bundled samples, volume cannot scale Win32 Beep).
- [x] About: version, update check/install, parity summary, credits, data paths,
      shortcut reference, logs folder.

## 10. Installer, updates and release

- [x] Pure-Rust silent installer `berlivo-setup.exe` (no NSIS/WiX): embeds app
      and CLI, installs per user to `%LOCALAPPDATA%\Programs\Berlivo`, no UAC.
- [x] Adds install dir to user PATH (preserving REG_SZ/REG_EXPAND_SZ and
      unrelated entries), Start Menu shortcut, optional Desktop shortcut.
- [x] Uninstall registry entry (DisplayName/Version/Publisher/Icon/Uninstall/
      QuietUninstall/EstimatedSize); uninstall removes files, shortcut, PATH,
      Run value, with `--purge` for user data.
- [x] `--dry-run` installs files into a scratch dir without registry/PATH/
      shortcut/launch (used by tests).
- [x] GitHub Releases update check (stable latest / dev prereleases), semver
      comparison, asset digest or `SHA256SUMS.txt` verification, staging dir,
      progress events, helper swap + restart with no UAC.
- [x] Unit tests: checksum parsing, tamper rejection, atomic swap, staged app +
      CLI replacement, process wait fallback.
- [x] Release script producing `berlivo-app.exe`, `berlivo.exe`,
      `berlivo-setup.exe`, `SHA256SUMS.txt` and a zip.
- [x] GitHub repo pushed and v0.1.0 release published; live check, asset
      download, digest/SHA256SUMS verification tested against the real release.
- [~] Full in-app "Install & restart" click against a newer published version:
      download/verify and helper swap are verified separately, but no v0.1.1+
      release has been published to exercise the clicked flow end to end.
- [ ] Code signing / SmartScreen reputation.
- [ ] Installer resolves OneDrive-redirected Desktop for `--desktop`.

## 11. Labs registry (source of truth: `crates/berlivo-core/src/labs.rs`)

The first 71 rows are the Labs `hex labs list` reports on Windows 3.9.0; the rest
are platform-only / local-model labs from Hex's 143 `labs.*` settings. The Labs
pane in the app renders this registry with live toggles and notes.

| Lab id | Name | Category | Berlivo status | Note |
| --- | --- | --- | --- | --- |
| `live-text` | Live text | Dictation | Partial | HUD shows live words from periodic cloud chunk snapshots; streaming latency is higher than local live text. |
| `faster-live-text` | Faster live text | Dictation | Partial | Cloud live snapshots use a 1.8 s cadence instead of 3 s when on. |
| `terminal-paste` | Paste in terminals | Dictation | Done | Maps to general.paste_with_shift. |
| `keyboard-model-switching` | Keyboard model switching | Models | Todo | Windows keyboard layout ID switching is not wired yet. |
| `model-switch-shortcut` | Model switch shortcut | Models | Done | Uses general.model_switch_hotkey and model_switch_other. |
| `share-shortcut` | Share shortcut | Dictation | Todo | Berlivo's low-level hook consumes its chord; not shared yet. |
| `unload-idle` | Free memory when idle | Models | N/A | No local speech model to unload; the HTTP client is idle between calls. |
| `keep-microphone-open` | Keep mic open after dictating | Audio | Done | Audio settings keep_microphone_open_seconds. |
| `keep-on-clipboard` | Keep on clipboard | Output | Done | Paste controller leaves the transcript on the clipboard. |
| `copy-only` | Copy only | Output | Done | No Ctrl+V is sent; history still records the dictation. |
| `spoken-formatting` | Spoken formatting | Output | Done | Ported Hex rules in cleanup.rs. |
| `filler-words` | Remove filler words | Output | Done | Ported Hex rules in cleanup.rs. |
| `tech-words` | Tech terms | Output | Done | Recasing, pairs and spelled-letter joining; code spans are skipped. |
| `italian-cleanup` | Clean up Italian | Output | Done | Local deterministic rules for Italian dictations. |
| `second-dictation-shortcut` | Second dictation shortcut | Dictation | Done | Runs in the low-level keyboard hook. |
| `terminal-paste-shortcut` | Terminal paste shortcut | Dictation | Done | Runs in the low-level keyboard hook. |
| `spoken-symbols` | Spoken symbols | Output | Done | Ported Hex rules, including Spanish and Italian words. |
| `picker-sort-filter` | Sort and filter models | Models | Done | Models & APIs pane sorts/filters the catalog. |
| `benchmark-details` | Benchmark details | Models | Done | Catalog shows speed/quality notes instead of local error rates. |
| `parakeet-ultra` | Parakeet Ultra | Models | N/A | Local GGUF model; Berlivo uses cloud STT. |
| `special-keys` | Standalone special keys | Dictation | Done | The low-level hook accepts standalone special keys. |
| `history-stats` | History stats | History | Done | Computed from retained history; requires the lab like Hex. |
| `history-stats-strip` | History stats strip | History | Done | Shown when both history-stats and this lab are on. |
| `skip-pauses` | Skip pauses | Dictation | Cloud-adapted | Local silence compression before upload; speech samples are untouched. |
| `output-fixes` | Output fixes | Output | Partial | Output Try offers Add to vocabulary; free-form fix requests are not implemented. |
| `model-in-place` | Model in place | Models | N/A | No local models. |
| `k-quant-models` | K-quant models | Models | N/A | No local models. |
| `picker-downloaded` | Downloaded models only | Models | N/A | Cloud models need no download; the picker can still filter by provider. |
| `keep-recordings` | Keep recordings | History | Done | WAV files stored under history-audio. |
| `appearance` | Appearance | App | Done | Theme switch in Settings and title bar. |
| `screen-recording` | Screen recording | Capture | Todo | Capture pane currently does still screenshots; video recording is planned. |
| `opencode-in-wsl` | OpenCode in WSL | Output | N/A | Berlivo uses cloud text models for rewriting. |
| `api-processing` | API processing | API | Done | POST /processing?process=global when enabled. |
| `api-timestamps` | API timestamps | API | Done | POST /transcribe with timestamps=true returns provider word timings. |
| `speakers-only` | Speakers only | Audio | N/A | Audio ducking/muting is not implemented. |
| `voice-prompt` | Voice prompt | Output | Done | Detected after deterministic cleanup; instruction is split at a colon or sentence break. |
| `copy-capture-zip` | Copy capture zip | Capture | Todo | Depends on full Annotate capture. |
| `yolo-mode` | YOLO mode | Output | Done | Optional app allow-list; Return is sent only to the original foreground window. |
| `copy-dictation-audio` | Copy dictation audio | History | Done | Writes the kept WAV file to the clipboard as a file drop. |
| `stop-phrase` | Stop phrase | Dictation | Done | Cloud pass: trailing phrase is trimmed and recording stops automatically after transcription. |
| `hold-through-keys` | Hold through keys | Dictation | Done | Hook ignores unrelated keys until the modifier is released after the first second. |
| `modes-editor` | Modes editor | Output | Done | Modes pane is always editable in Berlivo. |
| `skip-short-rewrites` | Skip short rewrites | Output | Done | Uses post_processing.skip_under_words. |
| `drop-transcribe` | Drop to transcribe | Files | Done | Window accepts dropped files via ffmpeg import. |
| `vocabulary-files` | Vocabulary CSV | Vocabulary | Done | Import merges; export writes term,sounds_like. |
| `annotate-agent-tools` | Annotate agent tools | Capture | Todo | Depends on full Annotate capture. |
| `annotate-agent-install` | Annotate agent install | Capture | Todo | Depends on full Annotate capture. |
| `annotate-last-session` | Annotate last session | Capture | N/A | OpenCode session routing is not part of the cloud harness. |
| `annotate-repeat-send` | Annotate repeat send | Capture | N/A | OpenCode session routing is not part of the cloud harness. |
| `signature` | Signature | Output | Done | Own line or same line; skipped when already signed. |
| `dictation-style` | Dictation style | Output | Done | Local deterministic style pass. |
| `stop-any-call-recording` | Stop when call ends (any recording) | Meetings | Todo | Call-app activity detection is not implemented. |
| `clipboard-phrase` | Clipboard phrase | Output | Done | Whole-word, case-insensitive, applied after AI steps. |
| `meeting-audio-source` | Meeting audio source | Meetings | Todo | Meeting capture uses microphone plus system loopback when available. |
| `meeting-api-status` | Meeting API status | Meetings | Partial | Status JSON exposes the active meeting id, elapsed time and level. |
| `meeting-shortcut` | Meeting shortcut | Meetings | Done | Uses meetings.hotkey via the low-level hook. |
| `classic-indicator` | Classic indicator | Dictation | Done | HUD style option. |
| `rise-and-fall-sounds` | Rise and fall sounds | Audio | Done | sound_theme rise_and_fall. |
| `meet-app-speaker-names` | Meet app speaker names | Meetings | Todo | Gemini speaker diarization labels voices Speaker 1..N instead. |
| `meeting-lifecycle-events` | Meeting lifecycle events | Meetings | Done | GET /meetings/events streams lifecycle events. |
| `meeting-tags` | Meeting tags | Meetings | Done | Tags stored in meeting.json and exported as YAML frontmatter. |
| `vocabulary-spellings` | Vocabulary spellings | Vocabulary | Cloud-adapted | Deterministic spellings always apply for cloud models when boost is not Off; toggle kept for parity. |
| `sound-alike-vocabulary` | Sound-alike vocabulary | Vocabulary | Partial | Exact sounds-like spellings plus split-compound rejoining; accent/fuzzy phonetic matching is limited. |
| `cancel-any-mode` | Cancel in any mode | Dictation | Done | Cancel hotkey works while recording; otherwise only in Toggle mode. |
| `meeting-retranscribe` | Transcribe meetings again | Meetings | Done | Keeps previous transcript snapshot for restore. |
| `history-actions` | History actions | History | Partial | Raw/final compare and copy are implemented; one-click Re-run mode is not yet. |
| `speaker-diarization` | Speaker diarization | Meetings | Cloud-adapted | Uses Gemini Transcribe 1 speaker diarization (up to 8 speakers, recordings up to 15 minutes) instead of local voice clustering. |
| `only-my-languages` | Only my languages | Dictation | Done | Sent as Gemini language_codes hints; Groq Whisper has no multi-language hint so it still auto-detects. |
| `new-settings-window` | Flat settings layout | App | Done | Berlivo's Settings uses a flat grouped layout by default; toggle kept for parity. |
| `meeting-exclude-dictation` | Leave dictation out of meetings | Meetings | Todo | Capture paths are separate from dictation; live mic muting is not implemented. |
| `windows-proxy-sign-in` | Windows proxy sign-in | App | Todo | Uses reqwest's default system proxy handling without Negotiate/NTLM credentials. |
| `more-dictation-shortcuts` | More dictation shortcuts (macOS) | Dictation | N/A | macOS-only in Hex. |
| `translate` | Translate (macOS 26+) | Dictation | N/A | macOS 26+ only in Hex. |
| `typed-text` | Transform typed text (Linux) | Output | N/A | Linux-only in Hex. |
| `screenshots` | Screenshots toolbar (macOS) | Capture | N/A | macOS-only in Hex; Berlivo Capture offers Windows still screenshots. |
| `annotate-replay` | Annotate replay (macOS 27+) | Capture | N/A | macOS-only in Hex. |
| `unified-capture` | Unified capture | Capture | N/A | macOS-only capture UI in Hex. |
| `voice-isolation` | Voice isolation (macOS) | Audio | N/A | macOS-only. |
| `keep-bluetooth-mic-warm` | Keep Bluetooth mic warm (macOS) | Audio | N/A | macOS-only in Hex. |
| `dictation-mic` | Dictation mic override (macOS) | Audio | N/A | macOS-only in Hex. |
| `backup-microphone` | Backup microphone (macOS) | Audio | N/A | macOS-only in Hex. |
| `airpods-direct-capture` | AirPods direct capture (Linux) | Audio | N/A | Linux-only in Hex. |
| `airpods-stereo` | AirPods stereo (macOS) | Audio | N/A | macOS-only in Hex. |
| `keep-cancelled-words` | Keep cancelled words (macOS) | History | N/A | macOS-only in Hex. |
| `calendar-menu` | Calendar menu (macOS) | Meetings | N/A | Calendar capability is unavailable on Windows Hex. |
| `hide-unanswered-invites` | Hide unanswered invites (macOS) | Meetings | N/A | macOS-only in Hex. |
| `pause-menu` | Pause Hex (macOS) | App | N/A | macOS menu-bar feature. |
| `dictation-menu` | Dictation menu (macOS) | Dictation | N/A | macOS menu-bar feature; Berlivo's tray has Start Dictation. |
| `notch-indicator` | Notch indicator (macOS) | Dictation | N/A | macOS-only. |
| `hud-height` | HUD height (macOS) | Dictation | N/A | macOS-only layout option. |
| `indicator-follows-mouse` | Indicator follows mouse (macOS) | Dictation | N/A | macOS-only. |
| `liquid-glass-hud` | Liquid Glass HUD (macOS) | Dictation | N/A | macOS-only visual effect. |
| `mouse-shortcuts` | Mouse shortcuts (macOS) | Dictation | N/A | macOS-only in Hex. |
| `cursor-context` | Cursor context (macOS) | Output | N/A | OpenCode/macOS-only. |
| `vocabulary-menu` | Vocabulary menu (macOS) | Vocabulary | N/A | macOS menu-bar feature. |
| `return-to-app` | Return to app (macOS) | Output | N/A | macOS-only; Berlivo restores the foreground window best-effort on Windows. |
| `paste-dictation-audio` | Paste dictation audio (macOS) | Output | N/A | OpenCode/macOS-only. |
| `horizon-typing` | Horizon typing (macOS) | Output | N/A | macOS-only. |
| `neutral-voice` | Neutral voice (macOS) | Output | Cloud-adapted | Available as a per-mode toggle in Berlivo using the cloud rewrite model. |
| `prompt-rewrite` | Rewrite as a prompt (macOS) | Output | Cloud-adapted | Per-mode toggle uses the configured rewrite model. |
| `meeting-microphone-mute` | Mute meeting microphone (macOS) | Meetings | N/A | macOS-only in Hex. |
| `meeting-radar` | Meeting radar | Meetings | Todo | Developer-build macOS feature in Hex. |
| `tailscale-remote` | Remote OpenCode routing | Capture | N/A | OpenCode integration feature. |


## 12. Highest-value next steps

1. WASAPI loopback system-audio capture for Meetings → real You/Them calls.
2. Kept-recording re-transcription in History + audio playback.
3. Pre-roll/release-tail ring buffer and Windows audio ducking.
4. Browser URL detection so website-host Modes match in Edge/Chrome.
5. Area/window screenshot picker + video capture/Annotate basics.
6. Publish GitHub repo/release and exercise the live updater end to end.
7. Optional JS/TS transformation hooks with explicit network approval.

