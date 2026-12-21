# PRODUCT.md — Berlivo

## What Berlivo is

Berlivo is a Windows desktop voice-to-text harness written in pure Rust (egui/eframe). You hold a
global shortcut, speak, and clean text lands at the cursor of whatever app has focus. Speech is
transcribed in the cloud (Groq Whisper, Google Gemini Transcribe) with a configurable fallback
chain; optional Gemini/Groq text models clean up or rewrite the result. It also records meetings
with speaker labels and notes, keeps a local history of every dictation (raw + final), manages
vocabulary and per-app/per-site modes, takes screenshots, and exposes a local API/CLI/MCP surface.

The app has two windows:

- **Main window** (default 1200×720, minimum 1000×600): a left cabinet rail and ten panes.
- **Floating HUD** (460×92 tape deck, or a 300×44 classic strip): the record head that floats over
  the desktop while dictating; it never steals focus on appear and restores the target window
  before pasting.

Everything is local-first: settings and history on disk, API keys encrypted with Windows DPAPI,
meetings and screenshots in local folders. Audio goes only to the providers the user calls.

## Who it is for

One power user (the owner) dictating mixed Indonesian/English all day across apps, recording calls,
and curating a local transcript archive. He knows the product deeply, wants density and honesty over
marketing, and tunes models, Labs and shortcuts himself. There is no multi-tenant admin, no team
dashboard, no billing surface.

## Key jobs

1. **Dictate anywhere** — start/stop by shortcut, HUD or the Dictate pane; see level, state and last take.
2. **Review and reuse** transcripts — History list, detail, copy/paste, audio playback, re-transcribe, fix output.
3. **Record and read meetings** — microphone + system audio, speaker turns, notes, chapters, tags, exports.
4. **Teach names** — Vocabulary terms with optional misheard spellings and a boost level.
5. **Shape output per context** — Global and custom Modes: apps, websites, corrections, transforms, rewrite.
6. **Capture screenshots** — global shortcut, countdown, copy-only, recent captures.
7. **Connect providers and pick models** — API keys, endpoints, speech/text model, fallback, quota.
8. **Tune the machine** — Labs toggles, shortcuts, audio, output, history retention, updates.
9. **Know what this build is** — About: version, updates, credits, data paths, activity.

## Surfaces and views

| Surface | Job | Primary action |
| --- | --- | --- |
| HUD | Live recording state over other apps | Stop / Cancel |
| Dictate | Start a dictation, see the last take, scratchpad, recent dictations | Start dictation / REC |
| History | Find, read, copy, replay or repair any dictation | Copy (selected entry) |
| Meetings | Record a call or read a past meeting | Record meeting |
| Vocabulary | Add/remove terms and misheard spellings | Add term |
| Modes | Edit Global and per-app/site processing | Save mode |
| Capture | Configure and take screenshots | Take screenshot now |
| Models & APIs | Keys, endpoints, speech/text model, fallback, quota | Select a speech model |
| Labs | Toggle experimental features and their inline options | Each lab toggle |
| Settings | Shortcuts, audio, output, history, startup, updates, local API | Change a shortcut |
| About | Version, updates, parity/credits, paths, shortcuts, what's new, activity | Check for updates |

Onboarding is a 4-step overlay; Ctrl+K opens a pane/setting command palette; toasts confirm actions.

## Hard product constraints

These are non-negotiable for any UI/UX pass:

- **Pure code, no image assets.** Every texture, icon, meter, key and screw is drawn procedurally
  with egui's painter or generated from math at startup. `docs/design/wood-bg.svg` is a design
  reference only; the app does not decode SVG.
- **No new crates.** No icon packs, no bundled fonts, no UI frameworks. Fonts are installed Windows
  faces probed at startup with fallbacks (`ui.rs` `apply_style`).
- **Preserve the dark walnut & brushed brass identity.** Dark walnut cabinet, brass trim, parchment
  ink, oxblood for record/danger, amber for machine state. Dark is the primary world. Existing
  design references `got-wood-ui.md` and `radio-brief.md` are superseded where they conflict with
  this brief (they described a pale "Got Wood?" primary theme that the current build no longer uses).
- **Keep the Dictate hardware cluster.** Analog VU meter, rotary SENS knob, circular REC key, and the
  `00:00` / `LAST TAKE` / `RAW OFF` readout stay together as one instrument deck.
- **No business-logic changes.** This is a visual/UX pass: do not change settings semantics,
  provider calls, history storage, meeting flow, hotkey behavior or API surface. Layout, copy,
  drawing and component structure only.

## Truth rules

- Do not invent features, settings or states that the code does not have. Copy must reflect what the
  code actually does (e.g. "Follow system" resolution, lab support labels).
- Every visible control must work, and every state shown must be reachable.
- "Hex 3.9 parity" is existing product vocabulary for the feature comparison; keep factual parity
  claims accurate rather than decorative.
