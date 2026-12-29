# Changelog

All notable changes to Berlivo are documented here. Releases before 0.5.1 are
summarised from `README.md` and `docs/parity-checklist.md`.

## 0.6.1 — Shortcut fixes and long-dictation slicing (2026-12-29)

- Fixed shortcut release handling: a consumed shortcut key (and its
  auto-repeat) stays swallowed when Ctrl, Shift or Alt is released first, so
  the trigger letter/space can no longer leak into the focused app. The
  Settings recorder now listens through the low-level hook, which also makes
  single physical modifiers bindable — pressing and releasing right Alt saves
  `right-alt` (left Alt saves `left-alt`) — and captures digit, numpad and
  punctuation keys the old egui recorder dropped or could not round-trip.
- Long dictations no longer go to a provider as one oversized request: the
  harness slices recordings at the quietest pause near a per-provider limit
  (5 min for Gemini, 10 min for Groq), transcribes the pieces sequentially,
  and stitches text, word timings and meeting segments back together with
  timestamp offsets. Fallback gets a fresh slice plan for its own spec.
- Added exhaustive `redact_secrets` tests in `berlivo-core` covering every
  documented credential shape (provider/GitHub/Slack prefixes, bearer variants,
  token/password fields, multi-secret lines, plain text untouched). No runtime
  behavior changed after the 0.6.0 tag.
- Recorded the independent post-publication re-verification of 0.6.0 and the
  remaining unverified items in `docs/parity-checklist.md` (§0.6.0 snapshot).

## 0.6.0 — Professional readiness and post-0.5.1 polish (2026-12-26)

### UI

- Main-tab (hero) bar shadow softened: `bar::paint` now uses
  `HERO_SHADOW_STRENGTH = 0.30` (was 0.46), dropping the effective peak alpha
  from ≈0.20 to ≈0.13 while keeping the same SDF, blur, offset and layout
  extents. `docs/screenshots/dictate.png` refreshed.
- Floating HUD shadow softened as well: `HUD_SHADOW_STRENGTH` 0.54 → 0.44,
  dropping its effective peak alpha from ≈0.24 to ≈0.19. The HUD bitmap
  composited over white/light/dark/mixed backgrounds showed a dense dark
  halo (19,396 shadow pixels in the 41–60 alpha band out of 65,555), which the
  softer setting turns into a gentle floating shadow while still separating
  the slab from white documents. Rail slab and floating overlay
  (palette/onboarding/toast) shadows were reviewed and left unchanged;
  `docs/screenshots/hud-recording.png` and `hud-processing.png` refreshed
  (dump: max shadow alpha 49/255 ≈ 0.19, edges 0, bbox `(16,10)-(701,203)`).

### Accessibility, security and automation (0.6.0)

- Every remaining inline hardware toggle now carries an explicit
  screen-reader label (Labs: lab name; Models: "Smart code-switching" and
  "Enable <provider>"; Modes: "Rewrite with a cloud text model"; Settings:
  "Launch at login"; all `setting_toggle`/`toggle_row` rows use their title).
  The Settings pane exposes 16 named CheckBoxes and 0 generic `Toggle`
  entries under AccessKit/UI Automation; unlabeled generic wrapper removed.
- Status text inks darkened to pass WCAG AA 4.5:1 on every aluminum surface
  (`STATUS_READY_INK #185536`, `STATUS_WARN_INK #663f00`,
  `STATUS_DANGER_INK #8c2118`); unit tests verify body/secondary/caption/
  status inks against face-high through recess surfaces and key labels on
  record-red/graphite fills.
- Local API bearer-token check compares bytes in constant time
  (`api.rs::constant_time_eq`, unit-tested).
- Interactive QA scripts now live in `scripts/qa/` (`winstate-qa.ps1`,
  `tray-qa.ps1`, `a11y-qa.ps1`, `perf-qa.ps1` + README) and all passed
  against the 0.6.0 release build (Settings checkboxes 16 named / 0 generic).
- `scripts/generate-sbom.ps1` emits a minimal CycloneDX 1.5 JSON SBOM from
  `cargo metadata --locked --filter-platform x86_64-pc-windows-msvc`
  (281 Windows-target components).
- Added CI workflow template `docs/ci/workflow.yml`: fmt, workspace tests,
  clippy `-D warnings`, `cargo install cargo-audit --locked` + `cargo audit`,
  `scripts/release.ps1 -SkipTests`, SBOM generation and artifact upload on
  `windows-latest`. The push token lacks `workflow` scope, so it is a template
  (copy to `.github/workflows/ci.yml` with a workflow-scoped token) and has not
  run on GitHub Actions yet.
- 0.6.0 release assets: `berlivo-app.exe` (9,544,704 B), `berlivo.exe`
  (3,757,568 B), `berlivo-setup.exe` (13,905,920 B),
  `Berlivo-0.6.0-windows-x64.zip`, `SHA256SUMS.txt`; `cargo audit` exit 0
  (10 allowed unmaintained informational warnings, Linux-only ignores
  documented in `.cargo/audit.toml`).

### Release engineering

- `scripts/release.ps1` runs cargo through `cmd /c` (Windows PowerShell 5 no
  longer aborts on cargo's stderr), builds app + CLI, optionally signs them
  before building the installer so embedded payloads are signed too, builds the
  installer, signs it, packages `dist\` and runs `scripts/verify-release.ps1`.
- `scripts/verify-release.ps1` gates the five assets: PE subsystem (app/setup 2
  GUI, CLI 3 console), icon group + version resource and version metadata on
  app/setup, `SHA256SUMS.txt` digests, zip contents/bytes, and Authenticode
  status (required with `-RequireSigning`).
- Optional `signtool` signing via `BERLIVO_SIGN_THUMBPRINT` or
  `BERLIVO_SIGN_CERT` (+ password), `/fd SHA256 /tr <RFC3161> /td SHA256`,
  verified with `Get-AuthenticodeSignature` (Valid + timestamp). No
  certificate is stored in the repo; unsigned releases keep the SmartScreen
  warning. Added `docs/release-checklist.md` and updated `docs/installer.md`.
- `scripts/check.ps1` also runs cargo through `cmd /c`.

### Installer, upgrade and uninstall

- Installer removes `berlivo-{app,setup}.{old,new}`, `berlivo.{old,new}` and
  `*.old.exe` leftovers on install and uninstall; updater retries backup
  deletion, sweeps backups after swaps, and the CLI update helper schedules a
  delayed hidden-`cmd` delete of its own renamed `berlivo.old.exe`.
- Fixed installer self-delete: `cmd.exe /C` now receives the command line
  verbatim (`raw_arg`) instead of Rust-escaped quotes that silently did
  nothing, so `berlivo-setup.exe` and the empty install directory are removed
  after uninstall.
- Verified on this Windows 11 user: 0.5.0 → 0.4.0 → 0.5.0 → new 0.5.1 upgrades,
  uninstall without purge, fresh install, installed GUI launch + first-run
  onboarding, `--uninstall --purge` with a scratch `BERLIVO_HOME`, and final
  fresh reinstall (evidence in `docs/parity-checklist.md`). Clean-VM /
  brand-new-Windows-profile QA remains unverified.

### Tray, window state, updater, diagnostics

- Tray tooltip, dictation menu label (`Start dictation` / `Stop dictation` /
  disabled `Transcribing…`) and icon (record-red corner badge while dictating
  or meeting-recording) follow live state. Left click restores the window;
  right click opens the popup. First close-to-tray shows a one-time restore
  toast; onboarding step 2 explains tray behavior. Verified against the real
  Windows 11 tray via UI Automation and real clicks.
- Main-window normal rect + maximized state persist in
  `settings.window_placement`, debounced 700 ms and flushed on hide/quit,
  clamped on launch to the nearest monitor work area (minimum 1000×600 logical,
  re-centered when a monitor is gone). Hidden `--hidden` launches park as
  `WS_EX_TOOLWINDOW` windows at `(-32000,-32000)` and restore the saved
  placement (`ensure_parked` fixes winit re-applying its flags after frame 1).
- Updater: bounded retries with exponential backoff and capped `Retry-After`
  for transient API/feed/download failures; downloads retry interrupted
  streams; failed staging sweeps stale `v*` dirs/`*.download` temps and rolls
  back; `check_for_update_cached` serves a fresh (<12 h) cached check with a
  note when API + feed both fail; staged assets must pass PE header/subsystem
  validation (app GUI 2, CLI console 3).
- Diagnostics: panic hook writes redacted `crash.txt` + a Windows minidump
  `crash-<stamp>.dmp`; `process.log`/`berlivo.ndjson` redact API keys, bearer
  tokens and token fields, and rotate at 1 MiB with `.1`/`.2` backups; About →
  Diagnostics adds `Copy diagnostics` / `Save support bundle` (version, OS,
  paths, log sizes, state, redacted activity; no keys/tokens).

### Accessibility, performance, security and docs

- Enabled egui's `accesskit` feature: custom hardware buttons, icon buttons,
  toggles (`CheckBox` with setting title), fader (`Slider`, numeric value),
  Tone Volume knob (`Slider`), segmented selectors and window controls expose
  AccessKit roles/names. Verified with UI Automation: UIA Invoke on
  `Start dictation` started recording, UIA Toggle on `Sound effects` updated
  `settings.json`.
- Parked-in-tray idle skips full UI painting and schedules a 2 s repaint only
  for call detection (no timer when Meetings is off); `UiSender` wakes egui
  immediately and active recording keeps the 33 ms cadence. Measured 20 s
  parked-idle run at 150% DPI: v0.5.1 765.6 ms CPU (3.83% of one core) vs new
  312–359 ms (1.56–1.80%), working set ~163 MB vs ~149 MB, wake-to-recording
  ~21 ms vs ~5–6 ms.
- `cargo audit` 0.23.0 on 564 lockfile packages: the only vulnerabilities
  (quick-xml 0.30 ×2) and glib unsoundness are Linux/GTK-only optional chains
  absent from the Windows target; `.cargo/audit.toml` documents ignores;
  `cargo audit` exits 0 with unmaintained-informational warnings (chrono,
  paste proc-macro, ttf-parser on Windows). Added `docs/security.md`, updated
  `THIRD_PARTY_NOTICES.md` (AccessKit crates), `docs/architecture.md`,
  `docs/design/DESIGN.md`, `docs/design/PRODUCT.md`.

## 0.5.1 — Bar/HUD shadow softening

- Single rounded-box SDF shadow with Gaussian-like falloff, blur `170s`, offset
  `(-6s, +16s)`, peak `0.44 × strength` (hero 0.46, HUD 0.54). HUD surfaces
  480×150 default and 352×112 classic.
- Release assets: `berlivo-app.exe` (9,304,064 B), `berlivo.exe` (3,709,440 B),
  `berlivo-setup.exe` (13,615,104 B), `Berlivo-0.5.1-windows-x64.zip`,
  `SHA256SUMS.txt`.

## 0.5.0 — Finalization

- App and setup are GUI-subsystem Windows executables with embedded multi-size
  icon + version metadata; no console window; setup attaches to the parent
  console and shows a native error dialog when double-clicked.
- Tray/hidden recording fixed: `UiSender` wakes egui for tray/hotkey/API/HUD
  commands; the window parks off-screen with `WS_EX_TOOLWINDOW` while staying
  shown to winit; `restore_window` restores style/rect/maximize.
- Panic hook writes `crash.txt` + process log; startup errors show a native
  dialog; updater falls back to the Atom feed + direct download URLs and still
  verifies `SHA256SUMS.txt`.

## 0.4.0 — Hardware UI feedback

- Symmetric clean bar (two jacks, centered OLED, no wordmark), single soft
  whole-shape shadow, vertical INPUT SENSITIVITY fader, Clean/RAW segmented
  toggles, aligned ghost vocabulary trash, reusable `berlivo-hardware` crate
  (fader/toggle/segmented/configs), Atom-feed update fallback.

## 0.3.0 — Berlivo Hardware UI v2

- Flat modern-minimal light hardware design, embedded Space Grotesk + Space
  Mono, Lucide icons, frameless custom title bar, same-frame HUD, focus and
  layout audits, docs screenshots refreshed.

## 0.2.0 — Parity closure

- Cloud dictation harness (Groq + Gemini), History, Vocabulary, Modes,
  Meetings, Capture, Labs registry, local API + CLI, MCP server, installer,
  synthetic sound sets, update flow. Earlier 0.1.x iterations established the
  initial app shell.
