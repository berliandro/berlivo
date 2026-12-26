# PRODUCT.md — Berlivo

## What Berlivo is

Berlivo is a Windows desktop voice-to-text harness written in pure Rust (egui/eframe). You hold a
global shortcut, speak, and clean text lands at the cursor of whatever app has focus. Speech is
transcribed in the cloud (Groq Whisper, Google Gemini Transcribe) with a configurable fallback
chain; optional Gemini/Groq text models clean up or rewrite the result. It also records meetings
with speaker labels and notes, keeps a local history of every dictation (raw + final), manages
vocabulary and per-app/per-site modes, takes screenshots, and exposes a local API/CLI/MCP surface.

The app has two windows:

- **Main window** (default 1200×760 outer: a 40 px custom title bar above 1200×720 content; minimum
  1000×640): frameless with its own DWM-rounded studio title bar (acoustic mark, Berlivo wordmark,
  drag region, minimize / maximize / close) and a left navigation rail plus ten views.
- **Floating HUD** (480×150 surface: 400.1×72 symmetric clean Berlivo bar + one soft whole-shape
  shadow; or a 352×112 compact classic bar): the record head that floats over the desktop while
  dictating. It is a per-pixel-transparent layered window rendered synchronously in the same frame
  (no readback lag) that shows the aluminum slab, two mirrored brass audio jacks and centered OLED
  display (waveform, record dot, Space Mono timer) with its feathered shadow over whatever is
  behind it — no wordmark, buttons or icons on the bar. It never steals focus when it appears;
  click the bar to focus it, then Enter/Space finish a recording and Esc cancels. Global
  dictation/cancel shortcuts and the Dictate deck keys work everywhere else.

Everything is local-first: settings and history on disk, API keys encrypted with Windows DPAPI,
meetings and screenshots in local folders. Audio goes only to the providers the user calls.

## Who it is for

One power user (the owner) dictating mixed Indonesian/English all day across apps, recording calls,
and curating a local transcript archive. He knows the product deeply, wants density and honesty over
marketing, and tunes models, Labs and shortcuts himself. There is no multi-tenant admin, no team
dashboard, no billing surface.

## Key jobs

1. **Dictate anywhere** — start/stop by shortcut, HUD or the Dictate view; see level, state and the last take.
2. **Review and reuse transcripts** — History list, detail, copy/paste, audio playback, re-transcribe, fix output.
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
| HUD | Live recording state over other apps | Stop / Cancel (Enter/Space/Esc while focused; global shortcuts) |
| Dictate | Start a dictation, see the last take, scratchpad, recent dictations | Start dictation |
| History | Find, read, copy, replay or repair any dictation | Copy (selected entry) |
| Meetings | Record a call or read a past meeting | Record meeting |
| Vocabulary | Add/remove terms and misheard spellings | Add term |
| Modes | Edit Global and per-app/site processing | Save mode |
| Capture | Configure and take screenshots | Take screenshot now |
| Models & APIs | Keys, endpoints, speech/text model, fallback, quota | Select a speech model |
| Labs | Toggle experimental features and their inline options | Each lab toggle |
| Settings | Shortcuts, audio, output, history, startup, updates, local API | Change a shortcut |
| About | Version, updates, parity/credits, paths, shortcuts, what's new, activity | Check for updates |

Onboarding is a 4-step overlay; Ctrl+K opens a view/setting command palette; toasts confirm actions.

## The identity: "Berlivo Hardware UI"

Berlivo's interface is studio audio hardware through a modern-minimalist lens: quiet studio-gray
backdrop, flat bead-blasted aluminum cards with visible grain and crisp 1px hairlines (no bevels
or "cheap 3D" depth), glossy jet-black OLED glass, flat matte graphite keys/toggles/sliders and
one record-red accent (`#fa4635`). The symmetric clean bar (two brass audio jacks + centered OLED,
no wordmark) HUD, and the Dictate control deck (clean bar + vertical Input Sensitivity fader +
graphite trim knob and transport keys) are the signature elements. Berlivo's own embedded type
system is **Space Grotesk** (brand, headings, body, labels) + **Space Mono** (readouts, metadata,
keycaps), SIL OFL 1.1; icons are **Lucide** (ISC) vector SVGs. The frameless window draws its own
slim studio title bar; the main scroll area reaches the bottom edge of the window. The hardware
kit is packaged as the reusable workspace library crate `crates/berlivo-hardware` (resizable,
config-driven fader/toggle/segmented/bar/OLED/keys) with its own README. The full visual
specification, tokens, component contract and per-view rules live in `DESIGN.md`; the accepted
kit and reference artwork are the source of the values.

The old dark-walnut/brass "Got Wood?" world, the dark "Signal Studio" pass (`wood.rs`, `radio.rs`,
`got-wood-ui.md`, `radio-brief.md`, `wood-bg.svg`) are retired. Those files are history only; where
they conflict with `DESIGN.md`, `DESIGN.md` wins.

## Hard product constraints

These are non-negotiable for any UI/UX pass:

- **Pure code / lightweight vector only.** Zero raster image assets (`.png`, `.jpg`, `.jpeg`,
  `.webp`, `.bmp`) and zero `include_bytes!()` images. Every icon, grain, meter, key, knob, fader,
  toggle and material is drawn as vector geometry / generated meshes in Rust with egui's painter
  (the grain is a small procedural texture generated once at runtime; the logotype is drawn from
  the embedded Space Grotesk Bold font).
- **No new external crates; one internal library crate.** The hardware component kit lives in the
  workspace crate `crates/berlivo-hardware` (`berlivo-hardware`, no third-party additions beyond
  egui already in the lockfile); no UI frameworks. Type is the embedded open-source system Space
  Grotesk + Space Mono (SIL OFL 1.1) and icons are embedded Lucide SVGs (ISC), both shipped with
  their licence files under `apps/berlivo-app/assets/`.
- **UI work + narrow core fix.** UI code lives in `apps/berlivo-app/src/`, the reusable component
  kit in `crates/berlivo-hardware/`, window chrome in `main.rs`, plus docs. `crates/berlivo-core/`
  is changed only for the update-check fallback (Atom release feed when the GitHub API is
  rate-limited); `apps/berlivo-cli/`, `apps/berlivo-installer/`, hotkeys, audio capture, API
  client, tray and callback behavior are untouched.
- **Preserve every behavior.** This is a visual/UX reboot: do not change settings semantics,
  provider calls, history storage, meeting flow, hotkey behavior or API surface. Layout, copy,
  drawing and component structure only. Every visible control keeps working, and every state shown
  stays reachable.
- **One accent.** One record-red primary action per view (the record-red hardware key); the global
  header status plate is retired (live state stays in the Dictate deck header and HUD). Clean bar
  surfaces carry no controls and no colour strip. See `DESIGN.md` §2.1 and §1.

## Truth rules

- Do not invent features, settings or states that the code does not have. Copy must reflect what the
  code actually does (e.g. "Follow system" resolution, lab support labels).
- Every visible control must work, and every state shown must be reachable.
- "Hex 3.9 parity" is existing product vocabulary for the feature comparison; keep factual parity
  claims accurate rather than decorative.
- Long names, paths and transcript titles must ellipsize rather than overlap or clip.

## Post-0.5.1 readiness (professional polish)

- **Trust/release**: `scripts/release.ps1` builds, optionally signs (signtool + Authenticode
  verification; no certificate is currently configured so releases remain unsigned and SmartScreen
  may warn), packages and verifies releases (`scripts/verify-release.ps1`: PE subsystem/icon/version,
  SHA256SUMS, zip bytes). See `docs/release-checklist.md`.
- **Install/update hygiene**: installer/updater/helper clean stale `*.old.exe`, `*.old`, `*.new` and
  `*.download` artifacts; failed stages roll back; installer self-delete works verbatim through
  `cmd /C`.
- **Tray + window state**: tray tooltip/menu/icon reflect recording state; left click restores,
  right click opens the menu; size/position/maximized persist and are clamped to the visible work
  area across monitor/DPI changes; hidden launches stay parked as tool windows.
- **Updater/network**: bounded retries with backoff for transient failures, Atom feed fallback on
  API rate limits, cached last-good check for 12 h when both fail, PE subsystem validation on
  staged assets.
- **Diagnostics + accessibility**: redacted rotating logs, panic minidumps, About support bundle
  (no keys/tokens); AccessKit exposes roles/names for custom hardware widgets and window controls
  (AccessKit transitive crates are the only new runtime dependency, justified by screen-reader
  support). Parked idle CPU is roughly halved and wake latency stays single-digit milliseconds.
