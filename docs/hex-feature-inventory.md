# Hex 3.9.0 feature inventory (Berlivo parity study)

Study of the Hex dictation app on Windows, for building Berlivo as a parity clone.
Read-only study: no Hex settings, data, or files were changed.

- **Hex version studied:** 3.9.0 (`hex --version`)
- **Source snapshot:** commit `2b717b79df1ca91a08744eadc3645e94ac9e3b02` (2026-12-18 02:13:58 +0000, "fix(macos): weak-link ScreenCaptureKit so Hex launches on macOS 15 (#4145)")
- **Study date:** 2026-12-18
- **Host:** Windows (x64), Hex installed and running

Parity marker: `[ ]` = not yet in Berlivo (todo). Every row starts as `[ ]`.

## How to read this

Hex is one product with three clients (macOS, Windows, Linux desktop) plus a
shared CLI, a local HTTP API, and a read-only MCP server. Many features are
OS-gated. This document marks what the **Windows** build actually has, and
where a feature is macOS-only or Linux-only.

Evidence sources, in order of authority:

1. The running Windows CLI: `hex --help`, `hex labs list`, `hex settings list
   --json`, `hex model list --json`, `hex status --json`, and per-command
   `--help`.
2. The source snapshot: `docs/`, `src/rune_ui/`, `src/dictation/`,
   `src/app_settings/`, `src/history/`, `src/meeting/`, `src/control/`,
   `src/local_api.rs`, `src/labs.rs`, `README.md`.
3. The published reference: `https://anoma.ly/hex/llms-full.txt`.

Where sources disagree, the notes say so.

## 1. Product shape at a glance

- **Dictation:** hold a shortcut, speak, release; a local speech model
  transcribes and the text is pasted at the cursor. Toggle mode and
  double-tap hands-free lock also exist.
- **Output pipeline:** every dictation runs through ordered steps: vocabulary
  names, word replacements, built-in cleanup, optional OpenCode AI rewrite,
  JavaScript/TypeScript transformations. Steps can differ per app or website
  ("modes").
- **History:** retained dictations with search, detail, optional kept audio,
  re-transcription, and stats.
- **Meetings:** local microphone + system-audio recording, live transcript,
  chapters, notes/summary, tags, retention, and a read-only MCP server.
- **Annotate (formerly Scrawl/Capture):** screen capture with drawing and
  narration, delivered to OpenCode sessions by a router.
- **Labs:** ~70 features on Windows behind individual switches (plus more
  macOS/Linux-only ones).
- **Local API and CLI:** an authenticated loopback HTTP API plus a large
  `hex` command tree; a TypeScript SDK uses the same API.
- **Everything local by default:** no account, no cloud transcription, no
  telemetry; audio is not persisted unless opted in.

Platforms Hex documents: macOS 15+ on Apple silicon, Windows 10/11 (x64 with
AVX2, and ARM64), Linux x86_64/ARM64 with glibc 2.36+ (X11 and Wayland), plus
mobile companions (iOS 18+ keyboard, Android 12+ Preview). The desktop app,
the `hex` CLI, the MCP server, and a TypeScript SDK for the local API are the
main surfaces.

## 2. Panes and UI areas

Main window = sidebar navigation + pane header + pane body, with a search field
and an update/version footer. The sidebar is the single navigation surface;
Labs opens as its own store page, not a pane.

| # | Area | What Hex has | Windows note | Berlivo parity |
|---|------|--------------|--------------|----------------|
| 2.1 | General | Settings for shortcut, model/language, microphone, audio-while-dictating, vocabulary, history, app, agents. v2 layout regroups as Shortcut, Microphone, Transcription, Spelling, While dictating, History, App, Agents. | Full | [ ] |
| 2.2 | Output | Read-only view of the steps every dictation runs (vocabulary, replace words, OpenCode rewrite, transformations), built-in cleanup, style, a Try box with Preview, Vocabulary / Fix this, and per-app rule steps. Edits are made by an agent or `hex settings`; the Modes pane edits when its lab is on. | Full | [ ] |
| 2.3 | Modes | Per-app/website editor: Global mode plus named modes, activation rules, corrections, OpenCode rewrite on/off + model + deadline + instructions, transformations, add/delete mode. | Behind Labs › Modes editor | [ ] |
| 2.4 | History | Newest-first dictation list, search, detail (final text, raw transcript, app, processing, model, latency), copy/delete, multi-select, retention menu, Clear all (two-step), Stats (lab), audio play/copy, transcribe again, versions/compare. macOS builds also merge captures/screenshots into a unified History with a type filter. | List/detail; unified History is macOS-only | [ ] |
| 2.5 | Meetings | `Recordings | Settings` switch. Recordings: start/stop, import audio, mute mic, search, day groups, status pills, detail with summary/chapters/transcript, copy transcript/agent prompt, tags, rename, reveal, summarize, delete. Settings: Calls, Recording, After a meeting, Export, calendar. Setup screen while off. | Full (WASAPI loopback). macOS adds Apple Intelligence summaries and calendar APIs. | [ ] |
| 2.6 | Annotate (Capture) | Captures list + settings. Records screen/window/region (and iPhone on Mac) while drawing and talking; routes the bundle to an OpenCode session with rules, smart routing, auto-send and an Undo ring. | Full (F9 shortcut). macOS has extra capture surfaces. | [ ] |
| 2.7 | Screenshots | Capture toolbar, area/window/full-screen stills, OCR copy, quick-access cards, pin, private screenshot history, screen recording, editor. | macOS only (not shown on Windows) | [ ] |
| 2.8 | Voice Filter | Hex Microphone virtual input, driver status, tuning modes, comfort noise, strength, demo. | Not on Windows (the `fun` capability is off; scenes preview it on macOS and Linux) | [ ] |
| 2.9 | HUD Lab | Developer tuning of the dictation indicator (Dot scope): live demo states, sliders, save/copy/reset `dot-scope.json`. | Dev scenes only, hidden | [ ] |
| 2.10 | Activity | Developer event-log inspector: newest dictation/command/context events, listener state, raw event detail. | Debug builds only, hidden | [ ] |
| 2.11 | What's new | Feed of the newest eight Labs features this build offers, each with date, copy, icon and a Labs link, plus a hand-written Sounds note. | Full | [ ] |
| 2.12 | Labs store | Sidebar item opening all Labs as cards under collapsible group headers, with Discover / Enabled tabs, search, per-lab switches and per-lab settings. Supports `hex://labs/<id>` deep links and "Run setup again". | Full | [ ] |
| 2.13 | Onboarding | First-run window: model download (pick/download), demo, permissions (microphone, accessibility, system audio, paste access on Wayland), waiting, try-it (practice game), ready. Replayable (`hex onboarding reset`, Labs "Run setup again"). | Full; Windows permission rows open Windows privacy settings | [ ] |
| 2.14 | Speech model picker | Modal: compare the saved language's top three models side by side, or browse the full list; language select; download/verify/load progress; delete downloaded models; add a GGUF file; found models on disk; Hugging Face search/import; benchmarks and Parakeet Ultra under Labs. | Full (20 models listed here) | [ ] |
| 2.15 | Vocabulary sheet | From General's Vocabulary row: one row per term ("Spell as") and "Misheard as" spellings, edited in place and saved on typing pause, add/remove, CSV import/export under Labs. Boost is a setting, not a control. | Full | [ ] |
| 2.16 | Sounds sheet | Preview and choose tone sets: Classic keys, Kalimba (signature), Click, Soft, Rise and fall, Wood, Analog, Thock; volume and on/off. | Full | [ ] |
| 2.17 | Agent setup sheet | From General's Agents card: install the Hex skill / MCP config into coding agents (Claude Code, Codex, OpenCode, Pi), copy prompts and commands. | Full | [ ] |
| 2.18 | Paste Last picker | Tap Paste Last for the newest item; hold to open the picker. Preview shows Cleaned / Raw, search, Cancelled scope; macOS also includes captures. | Picker UI is macOS; on Windows Paste Last (Ctrl+Alt+V) pastes directly | [ ] |
| 2.19 | Dictation HUD / capsules | Small recording indicator while listening (Dot scope, or classic red bar under a lab), position top/bottom/hidden, live text beside it (lab), transcribing/processing states, hands-free lock, sounds. | Full | [ ] |
| 2.20 | Capture capsule | Floating capture controls: drawing toolbar, ink, session picker, undo countdown ring, list/always views, feed. | Full | [ ] |
| 2.21 | Meeting capsules | Call-detected offer to record, recording panel/pill with waveform and timer, mute/stop, call-ended state, dock placement, always-record variants, radar alerts. | Full | [ ] |
| 2.22 | Translate result | Floating result card showing original + translation, spoken aloud, Copy only. | macOS 26+ only | [ ] |
| 2.23 | Screenshot extras | Quick-access stack, pin-to-screen, private history overlay, markup editor, video editor. | macOS only | [ ] |
| 2.24 | Tray / menu bar | Windows: tray icon with Show, Enable/Disable listening, Paste last dictation, model menu, meetings (record/stop/copy last), copy last dictation audio (lab), check for updates, Quit. macOS: menu bar equivalents. | Windows uses the system tray; closing the window keeps Hex running | [ ] |
| 2.25 | Settings search | Search field over the sidebar/settings, plus a Command-F / Ctrl-F focus and a Command-K / Ctrl-K search pop-up (v2 layout). | Full | [ ] |

### 2b. Dictation runtime, HUD and paste behavior

| # | Behavior | Detail | Berlivo parity |
|---|----------|--------|----------------|
| 2b.1 | Trigger modes | Hold (press to start, release to stop), Toggle (press to start, press again to stop), double-tap hands-free lock, double-tap-only mode (needs a key chord), cancel shortcut (Toggle by default; any mode under a lab) | [ ] |
| 2b.2 | Audio timeline | Pre-roll and release tail keep the first and last words; the audio timeline is authoritative even when the UI or another process stalls | [ ] |
| 2b.3 | Streaming vs whole-clip | Models with live streaming write while you talk; others transcribe the clip after release. The live-text lab shows provisional words beside the HUD | [ ] |
| 2b.4 | Pause handling | Long pauses are shortened before transcription (Skip pauses, on by default); silent pieces are skipped when a speech detector is present | [ ] |
| 2b.5 | Microphone lifecycle | Opens on demand; optional release while idle, optional keep-open window after dictation, Bluetooth input avoided by default, system-default or named device | [ ] |
| 2b.6 | While dictating | Mute other audio, pause media, do nothing, or duck it to a chosen volume; speakers-only variant; browser-tab pause on macOS | [ ] |
| 2b.7 | Paste and clipboard | Paste at the cursor, restore the previous clipboard, or keep the dictation on it; copy-only mode; Ctrl+Shift+V for terminals; Paste Last | [ ] |
| 2b.8 | HUD | Small indicator while listening (Dot scope by default, classic bar under a lab), top/bottom/hidden, live text beside it, distinct transcribing/processing states, tone sounds | [ ] |
| 2b.9 | Dictation extras | Double-tap lock, spoken stop phrase (lab), YOLO Return after paste (lab), voice prompt (lab) | [ ] |
| 2b.10 | Idle behavior | Speech model unloads after a chosen idle window (on by default); next dictation reloads it | [ ] |
| 2b.11 | Cancel | Discards the recording: nothing transcribed, pasted or saved (dictations already transcribing finish) | [ ] |
| 2b.12 | Raw dictation | A shortcut (or `--raw`) bypasses the Output steps and pastes the words as heard | [ ] |
| 2b.13 | History kinds | Each result is stored with kind dictation, send, voice action, printed or raw (a cancelled dictation is labeled Cancelled), with app, mode and model when known | [ ] |

### 2c. Meetings UI detail

| # | Feature | Detail | Berlivo parity |
|---|---------|--------|----------------|
| 2c.1 | Call detection and offers | Sees a call start in supported apps/sites, shows an offer capsule; per-provider Ask / Always record / Never offer plus a default policy | [ ] |
| 2c.2 | Recording | Mic ("You") plus system audio ("Them") at once, no bot; mute mic; stop & transcribe; timer and floating indicator | [ ] |
| 2c.3 | Live transcript | Turns appear while recording, with live chapters; draft, final, and recovered transcripts | [ ] |
| 2c.4 | Notes and summary | Short title and summary via OpenCode (or Apple Intelligence on Mac), stored with the meeting; summarize/regenerate in the detail menu | [ ] |
| 2c.5 | Speakers | Remote turns are "Them"; named speakers from Slack huddles (macOS/Windows) or the Google Meet app (Windows lab); voice diarization as Speaker 1… (lab) | [ ] |
| 2c.6 | Search and tags | Stemmed, fuzzy BM25 search (quoted phrases exact); tags, tag filter and tag search (lab) | [ ] |
| 2c.7 | Export and copy | Markdown transcript and notes, SRT/VTT, copy transcript/summary, copy agent prompt; descriptive file names and separate notes file options | [ ] |
| 2c.8 | Lifecycle | Import audio, rename, reveal files, delete to Trash (two-step), retranscribe in another language, restore previous transcript | [ ] |
| 2c.9 | Retention | Meetings kept 24 h / 7 d / 30 d / forever, then moved to the Trash; separate audio retention; exported Markdown is never touched | [ ] |
| 2c.10 | Calendar | Connect calendar, reminder with Record/Join, lead time, excluded calendars, link a recording to its event (macOS in this build) | [ ] |
| 2c.11 | Agent access | `hex mcp` read-only server and `hex meetings` file queries over the same data | [ ] |

### 2d. Annotate / Capture UI detail

| # | Feature | Detail | Berlivo parity |
|---|---------|--------|----------------|
| 2d.1 | Capture | Screen, window, region (iPhone on Mac), with ink drawn while narrating; F9 on Windows/Linux, Option-Shift-S on Mac | [ ] |
| 2d.2 | Bundle | `.hexannotation` package: `annotation.json`, `summary.md`, frames, contact sheet, optional `recording.mp4` / `audio.wav`, `capture.json` | [ ] |
| 2d.3 | Routing | Picks an OpenCode session by site, app, terminal folder, localhost project, or rules; smart routing; steer or queue delivery; Undo window | [ ] |
| 2d.4 | Sending | Capsule picker and `hex annotate send`; `--to <session>`, `--always` saves a rule; queued retry when OpenCode does not answer | [ ] |
| 2d.5 | Agent tools | `inspect`, `zoom`, `frames`, `skill` read a bundle for an agent; skill install into Claude Code, Codex, OpenCode, Pi | [ ] |
| 2d.6 | Retention | Video/audio kept 7 days, whole bundle 30 days by default; copy-as-zip lab | [ ] |
| 2d.7 | Screenshots (macOS) | Capture toolbar, area/window/full screen, OCR text, quick-access cards, pin, private history, editor, recording | [ ] |

### 2e. Onboarding detail

| # | Page / step | Detail | Berlivo parity |
|---|-------------|--------|----------------|
| 2e.1 | Download | Recommends a first model for the language (Parakeet Unified English on an English system), or continue without one | [ ] |
| 2e.2 | Demo | A short animated demo of dictation, with the option to watch another | [ ] |
| 2e.3 | Permissions | Microphone, accessibility, system audio, and paste access (Wayland); Windows rows open the Windows privacy settings | [ ] |
| 2e.4 | Waiting | Shows the model download/prepare progress | [ ] |
| 2e.5 | Try | Practice dictation game before using the real app | [ ] |
| 2e.6 | Ready | Final screen; onboarding is replayable later without touching settings, history or models | [ ] |

## 3. Settings groups and key features

`hex settings list --json` on this install reports **270 settings**, of which
**151 are writable** and **154 are available on Windows**. All keys are dotted
paths into `settings.json`. The app, the window and `hex settings set|apply`
share the same validation rules.

| # | Group | Representative keys / features | Windows note | Berlivo parity |
|---|-------|-------------------------------|--------------|----------------|
| 3.1 | Shortcut & activation | `dictation_hotkey`, `shortcut_mode` (hold/toggle), `double_tap_lock`, `double_tap_only`, `cancel_hotkey`, `raw_dictation_hotkey`, `paste_last_hotkey`, `second_dictation_hotkey`, `model_switch_hotkey`/`model_switch_other`, `terminal_paste_hotkey`, `extra_dictation_hotkeys`, `typed_text_hotkey`, `translate_hotkey`/`translate_target`/`translate_speak` | Most available; extras/translate are macOS, typed-text is Linux | [ ] |
| 3.2 | Microphone & input | `microphone`, `avoid_bluetooth_microphone`, `release_microphone_while_idle`, `transcription_device` (auto/gpu/cpu), `keyboard_model_switching.enabled`/`mappings` | WASAPI devices (`hex devices`); GPU/CPU choice on Windows/Linux | [ ] |
| 3.3 | Audio while dictating | `recording_audio_behavior` (mute / pause media / do nothing / duck), `recording_duck_volume`, `pause_browser_media` | Duck is the saved default here; browser pause is macOS | [ ] |
| 3.4 | Transcription & language | `transcription.model`, `transcription.language`, `chinese_script`, `cjk_spacing`, `clean_up_what_i_say`, `vocabulary_boost` (off/light/normal/strong), `transcription_recents`, `screen_vocabulary`, `learn_from_corrections`, Only-my-languages list | Cleanup, boost, recents available; screen vocabulary and learn-from-corrections are macOS | [ ] |
| 3.5 | Output & modes | `dictation_processing.default_mode` (Global mode: `post_processing` enabled/model/prompt/variant/deadline, `replacements`, `transformations`), `dictation_processing.modes` (per-app rules) | Full | [ ] |
| 3.6 | History & stats | `history_retention` (off/day/week/month/forever; 7 days documented default), `typing_wpm`, Stats under Labs (`history_stats`, `history_stats_strip`) writing a daily rollup in `usage.json` | Full; this install is set to month | [ ] |
| 3.7 | Meetings | `meetings.enabled`, `meetings.hotkey`, `meetings.output_folder`, `meetings.summaries` (off / mac / opencode), `meetings.opencode_model`, `meetings.show_recording_indicator`, indicator corner/display, `meetings.retention`, `meetings.audio_retention`, `meetings.speaker_names`, `meetings.live_chapters`, `meetings.stop_when_call_ends`, `meetings.export.descriptive_filenames`, `meetings.export.notes_file`, `meetings.providers`, `meetings.default_policy`, `meetings.calendar.*` | Full recording; the `mac` summary choice and calendar keys are macOS | [ ] |
| 3.8 | Capture / Annotate | `capture.enabled`, `capture.hotkey`, `capture.replay_hotkey`, `capture.transcriber` (parakeet/apple), `capture.folder`, `capture.media_days`, `capture.bundle_days`, `capture.routing` (rules, sites, apps, terminals, servers, autoSend, delivery, smartRouting, agentHost/Opencode), `capture.show_overlays_in_recordings` | Full; Apple transcriber and replay are macOS | [ ] |
| 3.9 | Screenshots & screen recording | `screenshots.*` (hotkeys, folder, format, quality, editor, history, pin, quick access, recording codec/fps/resolution, microphone, system audio), `labs.screen_recording` | Recording works on Windows (MP4 + optional mic); most screenshot keys are macOS-only | [ ] |
| 3.10 | Sounds & appearance | `sound_effects`, `sound_effect_volume`, `sound_theme` (8 sets), `ui_language` (13 languages), `indicator_position` (top/bottom/hidden), appearance lab (light/dark/system), `updates.channel` (stable/dev) | Full | [ ] |
| 3.11 | Startup & desktop | `enable_on_launch`, `paste_with_shift`, `gnome_keyboard_shortcuts`, `share_dictation_shortcut`, launch-at-login, Dock icon (macOS) | enable_on_launch and paste_with_shift are Windows/Linux; GNOME keys are Linux; share shortcut is Windows | [ ] |
| 3.12 | Labs | `labs.*` switches and per-lab payloads (see section 4) | 143 `labs.*` keys exist; many are other-OS only | [ ] |
| 3.13 | Experimental | `experimental.hex_microphone`, `_mode`, `_comfort_noise`, `_strength` | Not available on Windows | [ ] |
| 3.14 | Vocabulary store | Vocabulary entries (term + "sounds like" list) live in settings and are edited by the sheet or `hex vocabulary add|remove`; models read them as prompt or bias, some not at all | Full | [ ] |
| 3.15 | Updates | Update channel, hourly + manual update checks, staged update with restart, package-manager/source-build variants, managed-organization lock | Full; Windows Inno installer | [ ] |

### 3b. Output pipeline detail

| # | Piece | Detail | Berlivo parity |
|---|-------|--------|----------------|
| 3b.1 | Step order | A mode's steps run in order: vocabulary names, corrections/replacements, OpenCode rewrite (when on), then transformations. Built-in cleanup is a separate switch; dictation style sits after the rewrite and before transformations | [ ] |
| 3b.2 | Mode matching | The Global mode is the fallback; a mode's application names and browser hosts activate it for the app or website in front | [ ] |
| 3b.3 | Rewrite | Per-mode OpenCode rewrite: on/off, model, instructions/prompt, variant, deadline (30 s default); the model picker lists OpenCode models | [ ] |
| 3b.4 | Transformations | JS/TS functions in `~/.config/hex/hex.config.ts` using `defineHexConfig`; `hex commands init` writes types, AGENTS.md and tsconfig; reloads about a third of a second after a change, keeping the last good config on failure | [ ] |
| 3b.5 | Transform sandbox | Scripts get `fetch`, `node:child_process` (`exec`, `execFile`) and `node:util`, but no filesystem, environment, `process` or npm packages; network and programs run only after Hex approves the config's exact content hash | [ ] |
| 3b.6 | Transform context | Describes the foreground app, browser host and URL, window title, and whether the text came from dictation or the typed-text lab | [ ] |
| 3b.7 | Try box | Type a sentence and preview the steps; Vocabulary and Fix this (lab) sit beside the result and copy an agent prompt about the wrong result | [ ] |
| 3b.8 | Read-only Output | The pane displays steps; edits come from the person's agent through `hex settings`, or from the Modes pane when its lab is on | [ ] |
| 3b.9 | Cleanup | "Clean up what I say" removes ums, repeats and spoken self-corrections and writes spoken numbers, emails and links as text (English) | [ ] |
| 3b.10 | Extras | Dictation style (Polished/Casual/Notes/Verbatim), signature, clipboard phrase, voice prompt, skip short rewrites, CJK spacing | [ ] |
| 3b.11 | Raw path | Raw dictation bypasses every Output step; Voice Action, meetings and the local API are left out of style handling | [ ] |

### 3c. Data, retention and privacy

| # | Rule | Detail | Berlivo parity |
|---|------|--------|----------------|
| 3c.1 | Dictation history | The only dictation text store: 7 days by default (up to 10,000 entries / 16 MiB), searchable; audio is not kept unless Keep recordings is on | [ ] |
| 3c.2 | Meeting retention | Meetings (and their audio unless a separate window is chosen) expire to the Trash; exported Markdown is never deleted by retention | [ ] |
| 3c.3 | Capture retention | Capture media and bundles expire on their own windows; routing receipts/outbox live outside the bundle | [ ] |
| 3c.4 | Usage rollup | `usage.json` keeps daily counts only, with no text or app names, and only while the stats lab is on | [ ] |
| 3c.5 | Logs | Event logs never contain dictated text, full URLs or window titles | [ ] |
| 3c.6 | Local API | Owner-only discovery file plus bearer token; loopback host check; request body limits | [ ] |
| 3c.7 | No cloud | No account, no cloud transcription, no in-app telemetry; Hugging Face searches are header-only, on demand and read-only | [ ] |
| 3c.8 | Managed policy | macOS profile `anomaly.hex` can disable Meetings, Annotate, OpenCode processing, transforms, Labs and updates; Windows reads only `DisableUpdates`; Linux none | [ ] |

## 4. Labs

`hex labs list` on Windows prints **71 features**. It is OS-filtered: macOS-only
and Linux-only labs are not printed here (for example Translate, Screenshots,
Mouse shortcuts), and stable builds never list Dev-only labs. All 71 listed
below are therefore Windows-applicable; several are also available on other
platforms, and the description or settings text names the OS when it is
specific. Defaults come from the same command (`on`/`off`).

| # | Lab id | Default | Summary | Windows | Berlivo parity |
|---|--------|---------|---------|---------|----------------|
| 1 | `live-text` | off | Show provisional words beside the HUD while dictating | Yes | [ ] |
| 2 | `faster-live-text` | off | Shorter lookahead for live words, at more GPU work | Yes | [ ] |
| 3 | `terminal-paste` | off | Paste with Ctrl+Shift+V for apps that ignore Ctrl+V (`paste_with_shift`) | Yes | [ ] |
| 4 | `keyboard-model-switching` | off | Changing keyboard language switches to the model picked for it (macOS, Windows, X11) | Yes | [ ] |
| 5 | `model-switch-shortcut` | off | One shortcut swaps dictation to another model/language and back | Yes | [ ] |
| 6 | `share-shortcut` | off | Let apps such as Discord see the dictation shortcut too | Yes | [ ] |
| 7 | `unload-idle` | **on** | Free the speech model's memory after idle minutes | Yes | [ ] |
| 8 | `keep-microphone-open` | off | Keep the mic open a while after dictation so the next one starts at once | Yes | [ ] |
| 9 | `keep-on-clipboard` | off | Leave the dictation on the clipboard after pasting | Yes | [ ] |
| 10 | `copy-only` | off | Put the dictation on the clipboard instead of pasting (macOS and Windows) | Yes | [ ] |
| 11 | `spoken-formatting` | off | Spoken "new line", "new paragraph", "open/close quote" become formatting | Yes | [ ] |
| 12 | `filler-words` | **on** | Remove um/uh without an AI model | Yes | [ ] |
| 13 | `tech-words` | **on** | Write tech terms the standard way ("a p i" → API, "github" → GitHub) | Yes | [ ] |
| 14 | `italian-cleanup` | off | Remove Italian hesitations and fix accents/apostrophes without AI | Yes | [ ] |
| 15 | `second-dictation-shortcut` | off | A second shortcut dictates like the main one | Yes | [ ] |
| 16 | `terminal-paste-shortcut` | off | Another dictation shortcut that always pastes with Ctrl+Shift+V (Windows, Linux) | Yes | [ ] |
| 17 | `spoken-symbols` | off | Spoken "comma", "colon", "hashtag", "underscore" become symbols | Yes | [ ] |
| 18 | `picker-sort-filter` | off | Sort the model list by size/name and filter to your language | Yes | [ ] |
| 19 | `benchmark-details` | off | Show each model's error rate, language and test details | Yes | [ ] |
| 20 | `parakeet-ultra` | off | Offer Parakeet Ultra (tuned Parakeet v3 from Moondream) in the picker | Yes | [ ] |
| 21 | `special-keys` | off | Use Insert, Home, End, Page Up/Down alone as a shortcut | Yes (setting text says Linux) | [ ] |
| 22 | `history-stats` | off | Stats button, heatmap, hourly strip, time saved, `usage.json` rollup | Yes | [ ] |
| 23 | `history-stats-strip` | off | Show the stats dialog's six headline numbers as a strip above History | Yes | [ ] |
| 24 | `skip-pauses` | **on** | Shorten long pauses before transcription so slow machines paste sooner | Yes (Linux and Windows) | [ ] |
| 25 | `output-fixes` | **on** | Vocabulary / Fix this beside Output's Try result | Yes | [ ] |
| 26 | `model-in-place` | off | Add a model file and use it where it is, without copying | Yes | [ ] |
| 27 | `k-quant-models` | off | Add Q6_K/Q5_K/Q4_K model files (smaller, unverified) | Yes | [ ] |
| 28 | `picker-downloaded` | off | Show only downloaded models with the space they take | Yes | [ ] |
| 29 | `keep-recordings` | **on** | Keep dictation audio in History for re-transcription | Yes | [ ] |
| 30 | `appearance` | off | Light/dark for the main window instead of the system's | Yes | [ ] |
| 31 | `screen-recording` | off | Record the screen with its own shortcut and settings (macOS, Windows, Linux) | Yes | [ ] |
| 32 | `opencode-in-wsl` | off | Use OpenCode running in WSL for Modes rewriting and its model picker | Yes (Windows) | [ ] |
| 33 | `api-processing` | off | Local API clients can ask for Global-mode processing (`process=global`) | Yes | [ ] |
| 34 | `api-timestamps` | **on** | Local API clients can ask for segment/word timestamps | Yes | [ ] |
| 35 | `speakers-only` | off | Apply "While dictating" only when sound plays through speakers | Yes | [ ] |
| 36 | `voice-prompt` | off | Say "rewrite this" plus an instruction to redo the text with the mode's AI model | Yes | [ ] |
| 37 | `copy-capture-zip` | off | A finished capture copies as one light zip (no video/audio) | Yes | [ ] |
| 38 | `yolo-mode` | off | Press Return after a pasted dictation so the message sends itself | Yes | [ ] |
| 39 | `copy-dictation-audio` | off | Copy audio from History and the tray/menu bar (needs Keep recordings) | Yes | [ ] |
| 40 | `stop-phrase` | off | A spoken phrase ends a hands-free dictation; the phrase is not pasted | Yes | [ ] |
| 41 | `hold-through-keys` | off | A modifier-only held shortcut is not ended by pressing another key or clicking after the first second | Yes (macOS and Windows) | [ ] |
| 42 | `modes-editor` | off | Adds the editable Modes pane; Output stays read-only | Yes | [ ] |
| 43 | `skip-short-rewrites` | off | Paste dictations under a per-mode word cutoff without the OpenCode rewrite | Yes | [ ] |
| 44 | `drop-transcribe` | off | Drop an audio/video file on the window to save its transcript as text beside it | Yes | [ ] |
| 45 | `vocabulary-files` | off | Import vocabulary from CSV and export the list as CSV | Yes | [ ] |
| 46 | `annotate-agent-tools` | off | `hex annotate inspect/zoom/frames/skill` for coding agents | Yes | [ ] |
| 47 | `annotate-agent-install` | off | An Agents section in Annotate writes the hex-annotate skill into agent folders | Yes | [ ] |
| 48 | `annotate-last-session` | off | Remember the session a site/folder/app's capture was sent to (past day) as a suggestion | Yes | [ ] |
| 49 | `annotate-repeat-send` | off | Send the next capture of the same site/folder/app to that session within five minutes | Yes | [ ] |
| 50 | `signature` | off | Append a signature line to each normal dictation | Yes | [ ] |
| 51 | `dictation-style` | off | Write each dictation as Polished, Casual, Notes or Verbatim | Yes | [ ] |
| 52 | `stop-any-call-recording` | off | Stop an offered/manual call recording 30 s after the call app leaves the mic | Yes | [ ] |
| 53 | `clipboard-phrase` | off | Saying "my clipboard" inserts the clipboard text in quotes | Yes | [ ] |
| 54 | `meeting-audio-source` | off | Record one app or output device in a meeting instead of all computer audio | Yes | [ ] |
| 55 | `meeting-api-status` | off | API clients can read meeting mic/system levels and transcript progress | Yes | [ ] |
| 56 | `meeting-shortcut` | off | Keyboard shortcut starts/stops a meeting recording | Yes | [ ] |
| 57 | `classic-indicator` | off | Classic slim red bar indicator instead of the dot | Yes | [ ] |
| 58 | `rise-and-fall-sounds` | off | Make the Rise and fall sound set selectable/playable | Yes | [ ] |
| 59 | `meet-app-speaker-names` | off | Read the installed Google Meet app's window via UI Automation to name speakers | Yes (Windows) | [ ] |
| 60 | `meeting-lifecycle-events` | off | Meeting lifecycle events on `GET /meetings/events` (ids only) | Yes | [ ] |
| 61 | `meeting-tags` | off | Tags on finished recordings, tag filter, tags in exported Markdown | Yes | [ ] |
| 62 | `vocabulary-spellings` | off | Models that take no vocabulary still apply "misheard as" spellings after a whole-clip run | Yes | [ ] |
| 63 | `sound-alike-vocabulary` | off | Apply vocabulary spelling to sound-alike names and split compounds | Yes | [ ] |
| 64 | `cancel-any-mode` | off | Cancel discards a dictation in every trigger mode, not only Toggle | Yes | [ ] |
| 65 | `meeting-retranscribe` | off | Transcribe a meeting's saved audio again in another language, keeping the old transcript | Yes | [ ] |
| 66 | `history-actions` | off | Compare a dictation with its original transcript and copy a mode-rewritten version | Yes | [ ] |
| 67 | `speaker-diarization` | off | Tell remote speakers apart by voice as Speaker 1, 2, … with in-memory embeddings | Yes | [ ] |
| 68 | `only-my-languages` | off | With Language Auto, transcribe only among the languages you speak | Yes | [ ] |
| 69 | `new-settings-window` | off | Redesigned flat settings groups, sidebar search, plainer names | Yes | [ ] |
| 70 | `meeting-exclude-dictation` | off | Silence the mic in a meeting recording while dictating (macOS and Windows) | Yes | [ ] |
| 71 | `windows-proxy-sign-in` | off | Sign in to an HTTP proxy with the Windows account (Kerberos/NTLM) for downloads | Yes (Windows) | [ ] |

### Labs present in the catalog but not listed on Windows

From `hex settings list --json`: `labs.*` keys that are unavailable on this
Windows build, with the platform named by the settings registry. These are
Labs features (some Dev-only) that a full parity target would eventually
cover; the OS in parentheses is where they run. Grouped, every id listed.

- **macOS:** `vocabulary-menu`, `cursor-context`, `mouse-shortcuts`,
  `keep-bluetooth-mic-warm`, `dictation-mic`, `backup-microphone`,
  `airpods-stereo`, `paste-dictation-audio`, `return-to-app`, `horizon-typing`,
  `clean-up-with-apple-intelligence`, `neutral-voice`, `prompt-rewrite`,
  `more-dictation-shortcuts`, `shortcut-picks-mode`, `smart-spacing`,
  `sided-modifier-chords`, `tap-or-hold`, `toggle-stop-immediately`,
  `double-tap-modifiers`, `microphone-key`, `recent-dictations`,
  `hide-menu-bar-icon`, `start-in-menu-bar`, `caps-lock-dictation`,
  `middle-mouse-dictation`, `caps-lock-light`, `notch-indicator`,
  `hud-height`, `indicator-follows-mouse`, `liquid-glass-hud`,
  `voice-isolation`, `screenshots`, `annotate-replay`,
  `annotate-arrow-suggestions`, `screenshot-auto-close`, `unified-capture`,
  `annotate-shortcut-pastes`, `meeting-microphone-mute`, `meeting-radar`,
  `hide-meeting-menu-bar-timer`, `keep-cancelled-words`, `calendar-menu`,
  `hide-unanswered-invites`, `pause-menu`, `dictation-menu`, `voice-remote`,
  `translate`
- **Linux:** `compositor-shortcuts`, `live-typing`, `airpods-direct-capture`,
  `gnome-clipboard-restore`, `typed-text`, `gnome-meeting-capsules`,
  `gnome-annotate`, `annotate-pointer-screen`
- **Linux and macOS:** `section-key-alone`

## 5. CLI commands

`hex` on Windows is `hex.com` (a console shim that runs `hex.exe` and waits).
Control commands talk to the one running Hex over its owner-only local API;
every command accepts `--json` where it prints, is idempotent, and returns
stable exit codes (0 done/unchanged, 1 refused/failed, 2 usage, 3 not running,
4 no speech, 130 Ctrl-C).

| # | Command | Main subcommands / flags | What it does | Berlivo parity |
|---|---------|--------------------------|--------------|----------------|
| 5.1 | `hex status` | `--json` | What Hex is doing: listener, capture, meeting, model, features, permissions, window, update, labs, capabilities | [ ] |
| 5.2 | `hex start` | | Open Hex if not running and wait until it answers | [ ] |
| 5.3 | `hex quit` / `restart` | `--force` | Quit/reopen; refused while recording | [ ] |
| 5.4 | `hex dictation` | `start`, `stop`, `toggle`, `cancel`; `--print`, `--raw`, `--mic <name>` | Start/stop/toggle/cancel a dictation as the shortcut would; print transcript instead of pasting | [ ] |
| 5.5 | `hex paste-last` | | Re-paste the last dictation | [ ] |
| 5.6 | `hex typed-text` | | Run the focused field's text through Output steps and replace it (Linux) | [ ] |
| 5.7 | `hex transcribe <file>` | `--model`, `--language` | Transcribe an audio/video file and print the text | [ ] |
| 5.8 | `hex screenshot` | `--pick` | Capture the display under the pointer (Labs, macOS) | [ ] |
| 5.9 | `hex settings` | `list`, `get`, `set`, `apply <file|->` | Read/change any persisted setting, all-or-none apply | [ ] |
| 5.10 | `hex model` (alias `models`) | `list`, `use`, `install`, `switch`, `cancel`, `status`, `devices`, `check`, `transcribe`, `import`, `rename`, `repair`, `remove` | Model catalog, selection, downloads, GGUF import and maintenance | [ ] |
| 5.11 | `hex window` | `show [pane]`, `hide` | Open the window at a pane or hide it | [ ] |
| 5.12 | `hex onboarding` | `reset` / `restart` | Replay first-run onboarding | [ ] |
| 5.13 | `hex check-for-updates` | | Check now; Hex shows the result | [ ] |
| 5.14 | `hex launch-at-login` | `on`, `off` | Report/change Launch at Login (Windows Run key) | [ ] |
| 5.15 | `hex vocabulary` | `list`, `add <term> --sounds-like`, `remove` | Edit the shared vocabulary through the running Hex | [ ] |
| 5.16 | `hex history` | filters `--since --until --app --grep --search --limit --raw --json --oldest-first`; `clear --yes`; `stats` | Read retained history from disk; clear; stats (Labs) | [ ] |
| 5.17 | `hex meetings` | `list`, `show`, `chapters`, `search`, `tags`, `record`, `stop`, `copy-last`, `delete`, `retranscribe`, `restore-transcript` | Read/search meetings from disk; record/stop in the running app | [ ] |
| 5.18 | `hex mcp` | `--meetings-dir <path>` | Serve meetings over MCP (stdio), read-only | [ ] |
| 5.19 | `hex commands` | `init`, `check` | Manage the `~/.config/hex` personal transformations workspace | [ ] |
| 5.20 | `hex labs` | `list`, `on <id>`, `off <id>`; `link <feature>` (macOS) | List/toggle Labs | [ ] |
| 5.21 | `hex annotate` (alias `capture`) | `start`, `stop`, `cancel`, `toggle`, `status`, `replay`, `list`, `show`, `send`, `undo`, `route`, `inspect`, `zoom`, `frames`, `skill` | Capture, inspect and deliver Annotate bundles | [ ] |
| 5.22 | `hex completions <shell>` | bash, zsh, fish, elvish, powershell | Print a completion script | [ ] |
| 5.23 | `hex logs` | `--process`, `-n N`, `-f` | Tail Hex logs; works without Hex running | [ ] |
| 5.24 | `hex app` | `--hidden`, Rune args | Open the native Windows application | [ ] |
| 5.25 | `hex listen` | `--device`, `--model`, `--language` | Listen globally: hold the shortcut to dictate and release to paste (Windows local mode) | [ ] |
| 5.26 | `hex record` | `--device`, `--copy`, `--model`, `--language` | Record one microphone capture and transcribe it locally | [ ] |
| 5.27 | `hex devices` | | List WASAPI microphones | [ ] |
| 5.28 | `hex service --embedded` | hidden | Headless transcription service used by `hex transcribe` when Hex is stopped; no dictation engine, no `/control` | [ ] |
| 5.29 | `hex dev …` | dev builds only, e.g. `call-window` (macOS) | Developer probes; absent from stable builds | [ ] |

## 6. MCP server (`hex mcp`)

Read-only MCP over stdio; reads the meetings folder without launching Hex, no
login, no API key, no network. `--meetings-dir` points at a mirrored folder.
A binary named `hex-meetings-mcp` always serves meetings with the same flags.

| # | MCP tool | Returns | Berlivo parity |
|---|----------|---------|----------------|
| 6.1 | `list_meetings` | Meetings newest first: id, title, start, duration, status, transcript kind, participants, whether notes exist. Filters `since`, `until`, `query`, `limit` (default 20, max 200), `include_in_progress` | [ ] |
| 6.2 | `search_transcripts` | Ranked passages with meeting id/title, speaker, offset, absolute time, snippet, match counts. Fuzzy + stemmed BM25; `meeting_id` narrows; `limit` default 10, max 50 | [ ] |
| 6.3 | `get_transcript` | Merged You/Them turns with mm:ss offsets and clock times. `start`/`end` (or `from`/`to`), `speaker` (you/them/all), `max_chars` (default 20,000), `cursor` | [ ] |
| 6.4 | `get_meeting_notes` | Stored title and a summary of at most two sentences; never generates notes | [ ] |
| 6.5 | `get_chapters` | Topics with name, one line, start/end offsets; never generates chapters | [ ] |
| 6.6 | Resource `hex-meeting://<meeting_id>` | That meeting's metadata, stored notes and transcript as Markdown | [ ] |

## 7. Local API surface

Loopback HTTP on a random port published in the owner-only discovery file
`local-api.json` (`port`, `token`, `apiVersion`) in `%APPDATA%\hex` on Windows.
Every request needs `Authorization: Bearer <token>`; non-loopback Host headers
are refused (DNS-rebinding guard). Request bodies are size-capped (control
64 KiB, replies 1 MiB).

| # | Route | Purpose | Berlivo parity |
|---|-------|---------|----------------|
| 7.1 | `POST /control` | The version-6 control protocol: status, quit/restart, dictation, paste-last, typed-text, meeting record/stop/copy/delete/retranscribe/restore, settings get/set/apply, model list/use/switch/install/cancel, window show/hide, screenshot, onboarding reset, history clear, check updates, launch at login, vocabulary list/add/remove, Annotate capture commands | [ ] |
| 7.2 | `POST /transcriptions` | Transcribe a 16 kHz mono WAV piece. Query: `model`, `language`, `process=global` (Labs), `timestamps=segment|word` (Labs). Used by `hex transcribe`, the SDK and `/streams` clients | [ ] |
| 7.3 | Text-processing route (`process=global`) | Applies Global mode's corrections, rewrite and transformations to API text when Labs › Process API transcripts is on | [ ] |
| 7.4 | `POST /streams` and `/streams/{id}/…` | Live pushed-audio transcription: create, push audio, finish/cancel; partial segments plus final text; stream owner token header | [ ] |
| 7.5 | `POST /dictations` and `/dictations/{id}/…` | Service-capture dictation sessions: start, `finish`, `cancel`, `levels`, `partials`, `audio`, `heartbeat` with a per-dictation owner token | [ ] |
| 7.6 | `GET /health` | Liveness | [ ] |
| 7.7 | `GET /capabilities` | Audio formats, partials, service capture, streams, output processing, developer control, control | [ ] |
| 7.8 | `GET /profile/vitals` | Process resource snapshot | [ ] |
| 7.9 | `GET /models` | Model catalog info | [ ] |
| 7.10 | `POST /models/{id}/prepare` | Download/verify/load a model | [ ] |
| 7.11 | `GET /meetings/events` | Meeting event stream (finished; lifecycle with Labs) | [ ] |
| 7.12 | `GET /meetings/active/levels` | Mic/system levels of the recording meeting (Labs) | [ ] |
| 7.13 | Developer routes | Dev-build-only endpoints such as the macOS accessibility probe | [ ] |

## 8. Speech models

`hex model list --json` on this install lists **20 models**. Installed here:
Parakeet Unified English (selected) and Qwen3-ASR 0.6B. Catalog families:

- **Parakeet family:** Parakeet Unified English (streams, 731 MB), Parakeet v2,
  Parakeet v3 (25 European languages + auto), Orukeet, Fluid Speech Pro,
  Underdog Bark 3.0 Pro/Clean, Nemotron 3.5 ASR (streams).
- **Whisper family:** Whisper large-v3-turbo (any language), ivrit.ai Whisper
  large-v3-turbo (Hebrew), NB-Whisper Medium (Norwegian), KB-Whisper Medium
  (Swedish).
- **Qwen3-ASR:** 0.6B, 1.7B, QwenCleo-ASR 1.7B (Arabic).
- **Cohere:** Cohere Transcribe, Cohere Transcribe 2, Cohere Transcribe 2 Nano.
- **Other:** GigaAM v3 (Russian), Granite Speech 5.0.
- **Apple Speech** exists only on the Mac build.
- Model metadata: languages, size, installed/selected, `streams`,
  `vocabulary` mode (`bias` / `prompt` / `none`), `supports_recognition_hints`,
  source (`hex`, `download`, `imported`, `found: owner/name@abcdef1`),
  `supports_language_detection`, `accepts_language_hint`, `realtime`, and
  `architecture` (parakeet, whisper, qwen3_asr, cohere_asr, cohere_v2, gigaam,
  sensevoice, granite_speech5_ctc).
- You can add a GGUF file (copied, used in place, or K-quant under Labs), or use
  a compatible file found in the Hugging Face cache. Model downloads can resume
  and honour a proxy (with the Windows proxy sign-in lab).

| # | Model capability | Detail | Berlivo parity |
|---|------------------|--------|----------------|
| 8.1 | Local inference | 16 kHz audio, streaming partials for some models, 30 s pieces for whole-clip runs | [ ] |
| 8.2 | Model manager | Catalog, download, verify, load, delete, import GGUF, rename, repair, remove | [ ] |
| 8.3 | Language handling | Auto detection where supported, language hints, per-model language lists, Chinese script choice | [ ] |
| 8.4 | Vocabulary integration | Prompt-based (Whisper/Qwen3-ASR), bias-based (Parakeet), none (Cohere/GigaAM/Granite), plus Labs spellings/sound-alike | [ ] |
| 8.5 | Compute selection | auto/gpu/cpu; Vulkan GPU on Windows x64 with AVX2, CPU otherwise and on ARM64 | [ ] |

## 9. Windows-specific notes

- **Dictation shortcut:** the docs say hold left Alt on Windows (Option on
  Mac), and Paste Last is Ctrl+Alt+V. The shortcut schema is macOS-shaped
  (`option` = Alt); this install's saved `dictation_hotkey` reads
  `right-option`, so verify the exact default side on a fresh install.
- **Audio:** WASAPI input; meetings record system audio through WASAPI
  loopback. `hex devices` lists inputs. Bluetooth headsets are avoided for input
  by default.
- **Paste:** Ctrl+V normally, Ctrl+Shift+V for terminals (`paste_with_shift`
  or the terminal-paste labs).
- **Process model:** one tray process per login session; closing the window
  keeps Hex in the tray; Quit is in the tray (macOS uses the menu bar / Cmd-Q).
- **Install:** per-user Inno Setup installer, no admin rights, adds `hex` to
  PATH; `hex.com` is the console shim.
- **GPU:** Vulkan 1.2 on x64 when available (with crash fallback to CPU),
  otherwise CPU; ARM64 is CPU.
- **Seen in this Windows build:** `hex listen`, `hex record`, `hex devices`
  (WASAPI), `hex app`, `enable_on_launch`, `share_dictation_shortcut`,
  `meet-app-speaker-names`, `windows-proxy-sign-in`, `opencode-in-wsl`, tray.
- **Managed policy:** Windows reads only `DisableUpdates`; macOS reads the full
  `anomaly.hex` profile set; Linux reads none.
- **Not available on Windows:** Screenshots suite, Voice Filter / Hex
  Microphone, Apple Intelligence, Translate, menu-bar extras, most macOS
  microphone and HUD experiments (see section 4).
- **Data folders:** `%APPDATA%\hex` (settings.json, history.json,
  history-audio, local-api.json, versions, updates, opencode) and
  `%LOCALAPPDATA%\hex` (models, logs, and machine-local capture data).

## 10. Suggested parity build order (proposal)

Not a Hex feature list; a short ordering for Berlivo based on dependencies
seen in the source.

- [ ] Foundation: settings store with dotted keys + validation, local speech model runtime, microphone capture, paste/clipboard, shortcut listener, HUD.
- [ ] Dictation core: hold/toggle, double-tap lock, cancel, raw mode, Paste Last, processing pipeline (cleanup, replacements, vocabulary, transforms).
- [ ] Output/modes + vocabulary sheet + history.
- [ ] Model picker and catalog management, language handling.
- [ ] CLI control tree and local API (`/control`, `/transcriptions`, `/streams`, `/dictations`), then MCP.
- [ ] Meetings (recording, transcription, notes, retention, tags, export) and Annotate.
- [ ] Labs features in dependency order (high-value cross-platform ones first).
- [ ] Platform-specific extras (macOS screenshots/menu bar, Linux portals, Windows tray/Meet/Proxy).

## 11. Sources and evidence notes

- **Hex version:** 3.9.0, from `hex --version` on this Windows PC.
- **Commit:** `2b717b79df1ca91a08744eadc3645e94ac9e3b02`, dated
  2026-12-18 02:13:58 +0000, from `git log -1` in the read-only snapshot
  `C:\Users\nberl\AppData\Local\Temp\opencode\hex-study`. The snapshot is a
  sparse clone: `docs/`, `src/rune_ui/`, `src/dictation/`,
  `src/app_settings/`, `src/history/`, `src/meeting/`, `src/control/` and
  selected top-level files; it may not equal the exact installed 3.9.0 binary.
- **Date of study:** 2026-12-18.
- **Live commands run (all read-only):** `hex --version`, `hex status
  --json`, `hex labs list`, `hex settings list --json`, `hex model list --json`,
  and `--help` for `hex`, `history`, `meetings`, `vocabulary`, `annotate`,
  `commands`, `mcp`, `settings`, `model`, `listen`, `record`, `devices`, `app`,
  `window`, `labs`.
- **Reference docs:** `https://anoma.ly/hex/llms-full.txt` (fetched
  2026-12-18).
- **Source files read (selection):** `README.md`; `docs/README.md`,
  `docs/cli.md`, `docs/transcript-cli.md`, `docs/streams.md`,
  `docs/hex-annotation.md`; `src/labs.rs`; `src/local_api.rs`;
  `src/rune_ui/sidebar.rs`, `scenes.rs`, `general.rs`, `general/page.rs`,
  `output.rs`, `history.rs`, `meetings.rs`, `meetings/setup.rs`,
  `vocabulary.rs`, `modes.rs`, `picker.rs`, `whats_new.rs`, `labs.rs`,
  `settings.rs`, `platform_settings.rs`, `hud_lab.rs`, `activity.rs`;
  directories `src/rune_ui/capture_capsule/`, `src/rune_ui/meeting_capsules/`,
  `src/rune_ui/onboarding_kit/`, `src/rune_ui/meetings/`;
  `src/meeting/mcp.rs`; `src/windows/rune.rs`.
- **Installed data:** only directory listings of `%APPDATA%\hex` and
  `%LOCALAPPDATA%\hex` were read. No transcripts, audio, or private content was
  copied into this repo.
- **Counts:** 270 settings (151 writable, 154 available on Windows), 71 Labs
  printed on Windows, 20 speech models in the catalog, 2 installed.
- **Known source conflicts:** (a) `docs/cli.md` says in one place that Linux
  and Windows answer `/control` with `control-unavailable`, while elsewhere it
  says the shared control host carries the commands on both; the running
  Windows Hex answers `hex status` and other control commands, so the former
  passage is stale. (b) The docs' Windows dictation key (left Alt) versus the
  saved `right-option` binding noted above. (c) Stable-build Labs output omits
  Dev-only Labs, so section 4's platform list is necessarily partial for
  dev-only features.
