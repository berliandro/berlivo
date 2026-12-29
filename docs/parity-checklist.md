# Berlivo ↔ Hex 3.9.0 parity checklist (living document)

Legend: `[x]` done and exercised · `[~]` partial or cloud-adapted (see note) ·
`[ ]` todo / not yet implemented · `N/A` macOS/Linux-only or tied to local
models/OpenCode.

Full feature enumeration studied from Hex 3.9.0: `docs/hex-feature-inventory.md`.
Provider/API verification: `docs/providers.md`. Last updated: 2026-12-29.

## 0.6.1 Verified evidence snapshot (2026-12-29)

- [x] v0.6.1 published: <https://github.com/berliandro/berlivo/releases/tag/v0.6.1>
      with `berlivo-app.exe` (9,528,320 B), `berlivo.exe` (3,752,960 B),
      `berlivo-setup.exe` (13,880,320 B), `Berlivo-0.6.1-windows-x64.zip` and
      `SHA256SUMS.txt`; git tag `v0.6.1`. Unsigned (no certificate configured;
      SmartScreen note kept).
- [x] **Shortcut release/side fixes:** a consumed chord trigger key and its
      auto-repeats stay swallowed through key-up when Ctrl/Shift/Alt is released
      first; Settings/Capture record through the low-level hook so a lone right
      Alt records `right-alt` (left Alt `left-alt`) and digit/numpad/punctuation
      keys round-trip. Unit tests cover all four cases.
- [x] **Long-dictation slicing:** recordings over a provider limit split at the
      middle of the quiet run near the limit (5 min Gemini, 10 min Groq), with
      a hard-cut fallback for continuous audio; chunk offsets are stitched into
      text, word timings and meeting segments. `split_prefers_quiet_pauses_and_covers_audio`
      now cuts inside silence rather than at its edge.
- [x] **Release gates:** `scripts/check.ps1` passed (`cargo fmt --all -- --check`,
      `cargo test --workspace` all tests, clippy `-D warnings`); `scripts/release.ps1
      -SkipTests` + `scripts/verify-release.ps1` passed (PE subsystems app/setup 2,
      CLI 3; icon 7 images + version resources; metadata 0.6.1; SHA256SUMS and zip
      bytes/docs). Published as Latest with the five assets.

## 0. Verified evidence snapshot (v0.5.1)

- [x] v0.5.1 published: <https://github.com/berliandro/berlivo/releases/tag/v0.5.1>
      with `berlivo-app.exe` (9,304,064 B), `berlivo.exe` (3,709,440 B),
      `berlivo-setup.exe` (13,615,104 B), `Berlivo-0.5.1-windows-x64.zip` (12,612,338 B)
      and `SHA256SUMS.txt`; git tag `v0.5.1`.
- [x] Bar/HUD shadow softened: single rounded-box SDF with Gaussian-like bell falloff, blur
      `170s`, offset `(-6s, +16s)`, peak `0.44 × strength` (hero 0.46, HUD 0.54 — effective
      peak ≈0.20 / 0.24, previously 0.27 / 0.31 with a 130s smoothstep core). HUD surfaces are
      now 480×150 default (body at `(40, 32)`) and 352×112 classic (body at `(32, 24)`);
      `BERLIVO_HUD_DUMP=1`: 720×225 px, edge max alpha `[0,0,0,0]`, bbox `(16,9)-(702,203)`.
      `cargo fmt --all -- --check`, `cargo test --workspace`, clippy `-D warnings` pass;
      visual screenshots recaptured.

## 0.6.0 Verified evidence snapshot (2026-12-26)

- [x] v0.6.0 published: <https://github.com/berliandro/berlivo/releases/tag/v0.6.0>
      with `berlivo-app.exe` (9,544,704 B), `berlivo.exe` (3,757,568 B),
      `berlivo-setup.exe` (13,905,920 B), `Berlivo-0.6.0-windows-x64.zip` and
      `SHA256SUMS.txt`; git tag `v0.6.0`. Unsigned (no certificate configured;
      SmartScreen note kept).
- [x] **Shadow hierarchy:** main-tab hero bar `HERO_SHADOW_STRENGTH = 0.30`
      (effective peak ≈0.13) and floating HUD `HUD_SHADOW_STRENGTH = 0.44`
      (effective peak ≈0.19; `BERLIVO_HUD_DUMP=1` max shadow alpha 49/255,
      edges 0, bbox `(16,10)-(701,203)`). Rail slab and palette/onboarding/toast
      overlays stayed at peak 0.060. `docs/screenshots/` refreshed for 0.6.0
      (12 panes + both HUD PNGs).
- [x] **Accessibility labels + contrast:** all inline toggles now carry labels
      (Labs lab name, Models "Smart code-switching" / "Enable <provider>",
      Modes "Rewrite with a cloud text model", Settings "Launch at login";
      generic `toggle` wrapper removed). `scripts/qa/a11y-qa.ps1` passed on the
      0.6.0 release build: Settings pane **16 named CheckBoxes, 0 generic
      `Toggle`**; UIA Invoke on `Start dictation` → `recording`, cancel →
      `idle`; UIA Toggle on `Sound effects` → `settings.json` updated. Status
      inks darkened to `#185536` (ready), `#663f00` (warn), `#8c2118`
      (danger); unit tests verify every text/status ink ≥4.5:1 on all five
      aluminum surfaces (min 4.56) and key labels on record-red/graphite fills.
      Manual Narrator / Accessibility Insights walkthrough still not run.
- [x] **Security + QA automation:** constant-time bearer-token comparison
      (`constant_time_eq`, test passes); `scripts/qa/` now holds
      `winstate-qa.ps1`, `tray-qa.ps1`, `a11y-qa.ps1`, `perf-qa.ps1` + README,
      and all passed against the 0.6.0 release build. `winstate-qa.ps1`:
      placement/maximize/minimize/hide/off-screen clamp `(5000,4000)` →
      `690,425 1500×950`, hidden launch `(-32000,-32000) exstyle 0x190` and
      restore. `tray-qa.ps1`: real overflow button, right-click popup, Start /
      Stop dictation clicks, recording tooltip/badge, hide + left-click
      restore, Quit exits and removes `local-api.json`. `perf-qa.ps1` (20 s
      parked idle, 150% DPI): v0.5.1 baseline 937.5 ms CPU = 4.69% of one core,
      163.6 MB WS, 22.2 ms wake vs 0.6.0 437.5–468.8 ms = 2.19–2.34%, 148.6 MB
      WS, 6.4–7.4 ms wake into `recording`. `scripts/generate-sbom.ps1` emits
      CycloneDX 1.5 with 281 Windows-target components; CI workflow template
      `docs/ci/workflow.yml` added. **Unverified:** not yet copied to
      `.github/workflows/` or executed on GitHub Actions (the push token lacks
      `workflow` scope).
- [x] **Release gates:** `cargo audit` 0.23.0 exit 0 (564 lockfile packages,
      10 allowed unmaintained informational warnings, Linux-only ignores in
      `.cargo/audit.toml`); `scripts/check.ps1` exit 0; `scripts/release.ps1
      -SkipTests` + `scripts/verify-release.ps1` exit 0 (PE subsystem
      app/setup 2, CLI 3; icon 7 images + version resources; metadata 0.6.0;
      SHA256SUMS and zip bytes/docs). Published v0.6.0 as Latest with the five
      assets; `gh release view v0.6.0` digests equal local `SHA256SUMS.txt`
      (app `44d17f28…`, CLI `57ded061…`, setup `4da80fb1…`, zip `2109e487…`
      = 12,876,138 B, SHA256SUMS `23828f42…`).
- [x] **Live update from installed 0.5.1 to published 0.6.0.** Ignored test
      `cargo test -p berlivo-core --test live_updates -- --ignored --nocapture`
      passed: live release 0.6.0 verified (app 9,544,704 bytes, CLI 3,757,568
      bytes, checksums OK). Installed the official v0.5.1 setup (SHA-256
      `1fce1a81…`, 0.5.1), launched with scratch `BERLIVO_HOME` and
      `BERLIVO_START_PANE=about`; About auto-check showed "UPDATE AVAILABLE
      v0.5.1 → v0.6.0" with `INSTALL & RESTART` (screenshot
      `%TEMP%\berlivo-qa\update-step0.png`). A physical click on the button
      downloaded/staged, spawned the helper, exited and relaunched: installed
      `berlivo-app.exe`/`berlivo.exe` became 0.6.0, a new process ran from the
      install dir, `local\updates` kept only `check-cache.json` (staged
      `v0.6.0` cleaned), logs showed `available 0.6.0`, `restarting into
      0.6.0`, `started`.
      **Limitations found:** the 0.5.1 helper predates delayed self-cleanup, so
      `berlivo.old.exe` remained after this first in-app update, and the
      installed `berlivo-setup.exe` / Add/Remove `DisplayVersion` stay 0.5.1
      until setup is re-run (re-running 0.6.0 setup updated the setup copy and
      DisplayVersion to 0.6.0 and swept the leftover; final dir = exactly three
      exes). Future updates use the 0.6.0 helper, which schedules deletion of
      its own renamed image and sweeps backups (unit-tested). Also: running
      setup over an app launched with a *custom* `BERLIVO_HOME` leaves
      `berlivo-app.old` because the installer's `berlivo quit` uses the default
      home; after quitting that test app, re-running setup swept it. Normal
      same-home installs are unaffected.
- [x] **Independent post-publication re-verification (main `5991dc1`).**
      Re-ran on 2026-12-26 after publication: `scripts/check.ps1` exit 0;
      `cargo audit` exit 0 (564 packages, 10 allowed unmaintained warnings);
      `scripts/verify-release.ps1 -DistDir dist -Version 0.6.0` exit 0
      (unsigned note expected); local `SHA256SUMS.txt` hashes equal the
      uploaded `gh release view v0.6.0` digests (app `44d17f28…`, CLI
      `57ded061…`, setup `4da80fb1…`, zip `2109e487…` = 12,876,138 B);
      `cargo test -p berlivo-core --test live_updates -- --ignored --nocapture`
      passed live (release 0.6.0, app 9,544,704 B, CLI 3,757,568 B, checksums
      OK); `scripts/generate-sbom.ps1 -Out <temp>` produced valid CycloneDX
      1.5 JSON with 281 Windows-target components, 281 with licences, no
      duplicate `bom-ref`s and all five workspace crates present; the installed
      copy is 0.6.0 (`berlivo --version` / `berlivo-setup --version` 0.6.0,
      `berlivo-app.exe` FileVersion/ProductVersion 0.6.0, Start Menu shortcut
      target/icon `…\berlivo-app.exe,0`, uninstall `DisplayVersion 0.6.0`,
      install dir = exactly three exes); `scripts/qa/a11y-qa.ps1` re-run on the
      release build passed (16 named Settings CheckBoxes, 0 generic `Toggle`,
      UIA Invoke on Start dictation → recording → cancel → idle, UIA Toggle on
      Sound effects → `settings.json` updated); no unlabeled `toggle` helper
      remains in the app; QA/CI/SBOM files contain no personal paths.
      Exhaustive `redact_secrets` coverage was added in `diagnostics.rs` (all
      provider/GitHub/Slack prefixes, bearer variants, token/password fields,
      multi-secret lines, plain text untouched).

## Post-0.5.1 professional-readiness evidence (main, included in 0.6.0)

- [x] **Release automation.** `scripts/release.ps1` runs cargo through `cmd /c`,
      builds app + CLI, optionally signs them before building the installer
      (so the embedded payloads are signed), builds setup, optionally signs it,
      packages `dist\` and calls `scripts/verify-release.ps1`. Full Windows
      PowerShell 5.1 run exit 0: workspace tests, 5 assets, PE subsystem
      app/setup = 2 (GUI) and CLI = 3 (console), app + setup icon group (7
      images) + RT_VERSION, version metadata `0.5.1`, `SHA256SUMS.txt` and zip
      entries/digests match. `scripts/check.ps1` also uses `cmd /c` now.
- [x] **Code-signing readiness.** `scripts/release.ps1` accepts
      `BERLIVO_SIGN_THUMBPRINT` or `BERLIVO_SIGN_CERT` (+ password), locates
      `signtool.exe` (env → PATH → Windows Kits), signs with
      `/fd SHA256 /tr <timestamp> /td SHA256`, and requires
      `Get-AuthenticodeSignature` status `Valid` plus an RFC 3161 timestamp.
      Exercised with a temporary self-signed code-signing cert in
      `Cert:\CurrentUser\My` (removed afterwards): signtool from Windows Kits
      `10.0.26100.0 x64` signed `berlivo-app.exe` with a DigiCert timestamp;
      `Get-AuthenticodeSignature` reported `UnknownError` (untrusted root) and
      the gate aborted the release. No certificate exists in the repository or
      store, so published builds stay unsigned and SmartScreen may warn
      (`docs/release-checklist.md`). **Unverified:** `Valid` with a real
      CA-issued certificate.
- [x] **Stale backup cleanup.** Installer removes `berlivo-{app,setup}.{old,new}`,
      `berlivo.{old,new}` and `*.old.exe` leftovers on install and uninstall
      (unit tests in `files.rs`, `install.rs`, `uninstall.rs`); updater retries
      backup deletion, `apply_staged_to_paths` sweeps leftovers next to app/CLI,
      and the CLI helper schedules delayed deletion of its own renamed
      `berlivo.old.exe` through a hidden `cmd` (tests
      `apply_cleans_leftover_swap_backups`,
      `schedules_delayed_deletion_of_leftover_after_exit`). QA found a real bug
      in the installer's self-delete: default Rust argument escaping turned the
      embedded quotes into `\"`, so `cmd.exe /C` silently did nothing and
      `berlivo-setup.exe` stayed behind after uninstall. Fixed by passing the
      command line verbatim (`raw_arg`); covered by
      `scheduled_self_delete_removes_the_setup_and_empty_directory`.
- [x] **Install/upgrade/uninstall QA on this Windows 11 user account** (not a
      fresh VM or brand-new Windows profile): upgraded the installed copy
      0.5.0 → 0.4.0 (`berlivo --version` 0.4.0, registry 0.4.0) → 0.5.0
      (`berlivo --version` 0.5.0, version metadata 0.5.0, shortcut
      `berlivo-app.exe,0`) → new 0.5.1 (`berlivo --version` and
      `berlivo-setup --version` 0.5.1, registry DisplayVersion 0.5.1;
      pre-existing `berlivo-app.old.exe` + `berlivo.old.exe` were removed and
      the install directory contained exactly the three executables).
      Uninstall without purge removed the Start Menu shortcut, uninstall
      registry key, PATH entry and files, and kept `BERLIVO_HOME` data.
      Fresh install wrote three files, shortcut target + icon
      `…\berlivo-app.exe,0`, registry entry and PATH entry. Launching the
      installed GUI app with an empty `BERLIVO_HOME` opened `(540,330)
      1800×1140`, exstyle `0x40110`, zero console windows, and showed the
      first-run onboarding ("Welcome to Berlivo — Step 1 of 4", v0.5.1).
      `--uninstall --silent --purge` with a scratch `BERLIVO_HOME` removed the
      install directory (including self-delete of `berlivo-setup.exe`), the
      scratch `data` and `local` directories, and left another scratch home and
      the real `%APPDATA%\Berlivo` / `%LOCALAPPDATA%\Berlivo` untouched. A final
      fresh reinstall left 0.5.1 installed. Screenshot evidence:
      `%TEMP%\berlivo-qa\onboarding-fresh-install.png` (temp only).
- [x] **Tray UX: dynamic labels, recording icon, first-run hint.** The tray
      tooltip and menu now follow the engine: `Berlivo — cloud voice-to-text` /
      `Berlivo — recording dictation` / `Berlivo — recording meeting` /
      `Berlivo — transcribing…`; the menu item reads `Start dictation` while
      idle, `Stop dictation` while recording and `Transcribing…` (disabled)
      while busy; the icon gains a record-red badge in the bottom-right corner
      while dictating or recording a meeting. Left-click now only restores the
      window (right-click opens the menu; `with_menu_on_left_click(false)`).
      First close-to-tray sets `general.tray_hint_shown`, queues a one-time
      toast ("Berlivo keeps running in the tray…") shown on the next restore,
      and onboarding step 2 explains the tray behaviour.
      Verified against the real Windows 11 tray (`tray-qa.ps1` in the QA temp
      folder): opened the hidden-icons overflow via UI Automation, invoked the
      `Berlivo - cloud voice-to-text` button; right-click opened the native
      `#32768` popup (`tray-menu-idle.png`); clicking item 2 ("Start
      dictation") put `GET /status` into `recording` with log
      `tray started dictation`; the tray button showed the recording tooltip
      and badge (`tray-icon-recording.png`, `tray-menu-recording.png` reads
      "Stop dictation"); clicking item 2 again logged `tray stopped dictation`;
      `POST /window hide` parked the window at `(-32000,-32000)` and a real
      left-click on the tray icon restored `(540,330) 1800×1140` with
      `exstyle 0x40110`; clicking "Quit Berlivo" exited the process and removed
      `local-api.json`. Note: Windows 11's XAML tray appends the previous
      tooltip to the UIA name after NIM_MODIFY (its own Windows Security icon
      shows the same concatenation); the live tooltip/menu text is correct.
- [x] **Window size/position/maximized persistence.** `Settings.window_placement`
      stores the normal window rectangle in physical pixels + `maximized`;
      `platform::window_placement` reads it via `GetWindowPlacement` while
      maximized (so the restored size survives), ignores parked/minimized
      states; `launch_geometry` and `apply_saved_window_placement` clamp it to
      the nearest monitor work area (min 1000×600 logical scaled by monitor
      DPI, re-centered when the old monitor is gone) and re-maximize;
      changes are debounced (700 ms) and flushed on hide/quit.
      Verified with `winstate-qa.ps1` against the release build at 150% DPI:
      fresh launch centers 1800×1140; moving to `300,180 1500×950` persists
      the physical rect after the debounce; relaunch restores it; maximizing
      persists `maximized:true` with the normal rect kept; relaunch is zoomed
      and un-maximizing returns to `300,180 1500×950`; minimizing does not
      overwrite placement; closing to tray persists the normal rect before
      parking; an injected off-screen placement `(5000,4000)` was clamped and
      centered to `690,425 1500×950` and re-saved; `--hidden` launch parks at
      `(-32000,-32000)` `exstyle 0x190` (no taskbar button) and `POST
      /window show` restores the saved rect. Hidden-launch parking needed
      `platform::ensure_parked`: winit re-applied its stored window flags
      after the first-frame park and restored `WS_EX_APPWINDOW`/its own
      off-screen position; re-asserting the tool-window style each hidden
      frame fixes it (`exstyle 0x190` confirmed).
- [x] **Updater resilience, cache and staging rollback.**
      `updates::get_with_retry` retries network errors/HTTP 408/5xx (and 429 or
      rate-limited 403 on the Atom feed and downloads) up to 3 attempts with
      exponential backoff from 250 ms, honouring a capped `Retry-After`; the API
      check still falls back to the Atom feed immediately on 403/429. Downloads
      retry transient failures/interrupted streams and never leave `.download`
      temps. `check_for_update_cached` stores the last successful check in
      `local\updates\check-cache.json` (12 h, same repo/channel) and returns it
      with `from_cache: true` + a short `cache_note` (root cause) when both API
      and feed fail; the CLI and About show the note. `stage_update` sweeps
      stale `v*` directories and `*.download` files before staging and deletes
      the version directory on any failure (rollback). Verified by
      `tests/updates_resilience.rs` (mock server: API 503 ×2 then success =
      3 calls; app download 503 retried; stale `v0.1.0` + `leftover.download`
      removed when staging `v0.2.0`; tampered re-stage removes the version dir;
      rate-limited API + feed-down returns cached `0.2.0` with `from_cache` and
      note; missing cache returns the combined friendly error), existing
      `updates_http` and `updates_feed_fallback` tests, and the release CLI:
      live `berlivo check-for-updates --json` on 0.5.1 wrote the cache; rerun
      with unreachable API/web bases exited 0 with `from_cache: true` and note
      `GitHub could not be reached: GitHub API rate limit reached…` (mock env).
- [x] **Crash diagnostics, log rotation, redaction, support bundle.**
      Panic hook writes redacted `crash.txt`, `process.log` and a Windows
      minidump `crash-<stamp>.dmp` (`MiniDumpWriteDump`, normal + data
      segments); startup errors are redacted. `process.log` and
      `berlivo.ndjson` now go through `berlivo_core::diagnostics::append_log_line`:
      API keys (`gsk_`, `AIza`, `sk-`, `ghp_`/`github_pat_`, `xox?`), Bearer
      tokens and `api_key`/`token`/`secret`/`password` fields become
      `[redacted]`; files rotate at 1 MiB keeping `.1`/`.2` backups. About →
      Diagnostics adds "Copy diagnostics" and "Save support bundle"
      (`build_support_bundle`: version, OS/arch, paths, log file sizes,
      engine/window/tray state, provider configured booleans, update status,
      last error, last 30 redacted activity events; never reads `secrets.dat`
      or `local-api.json`). Verified by core unit tests (`redact_secrets`,
      rotation keeps ≤ cap + two backups, bundle contains metadata and no
      tokens/keys) and app test `crash_minidump_writes_a_valid_mdmp` (MDMP
      signature, >1 KiB). **Unverified:** clicking the two About buttons via
      UI automation (unit-tested builder only).
- [x] **Accessibility (AccessKit/UIA).** eframe's `accesskit` feature is now
      enabled (adds transitive accesskit/accesskit_winit crates, recorded in
      `THIRD_PARTY_NOTICES.md`). Custom hardware buttons and icon buttons report
      `Button` names from their text/tooltip; toggles report `CheckBox` with the
      setting/row title; the INPUT SENSITIVITY fader reports `Slider` named
      "Input sensitivity" with a 0–100 numeric value; the TONE VOLUME rotary
      trim reports `Slider` "Tone volume"; segmented controls report
      `Button` `"Clean / RAW — selected Clean"` (arrow/Home/End navigation added
      for focused segmented controls); title-bar controls report `Minimize
      window`, `Maximize window`/`Restore window`, `Close window`. Verified
      against the release build with UI Automation (`a11y-qa.ps1` in the QA
      temp folder): all names/roles above present; UIA Invoke on `Start
      dictation` started recording (`GET /status` = `recording`) and cancel
      returned `idle`; settings pane showed 15 named CheckBoxes + 1 generic
      `Toggle`; UIA Toggle on `Sound effects` flipped On → Off and
      `settings.json` `audio.sound_effects` matched. **Unverified / gaps:** no
      manual Narrator or Accessibility Insights walkthrough, some inline
      toggles on secondary panes still expose the generic name `Toggle`, and
      colour contrast was not measured.
- [x] **Tray-idle performance.** While parked in the tray and idle, the main
      UI is not painted and the repaint timer is 2 s (only for call detection;
      no timer at all when Meetings is disabled); `UiSender` still wakes egui
      immediately and active recording/transcription keeps the 33 ms cadence.
      Measured 20 s parked-idle window at 150% DPI (`perf-qa.ps1`, release
      builds, scratch homes): v0.5.1 baseline 765.6 ms CPU = 3.83% of one core,
      working set 163 MB, private ~101 MB, wake-to-recording 20.8 ms; new build
      312.5–359.4 ms CPU = 1.56–1.80% of one core, working set ~149 MB, private
      ~95–96 MB, wake-to-recording 5.4–6.6 ms with engine state `recording`.
      Parked window stayed at `(-32000,-32000)` with `exstyle 0x190`.
- [x] **Dependency/security audit and notices.** `cargo audit` 0.23.0 scanned
      564 lockfile packages: raw 2 vulnerabilities (quick-xml 0.30
      RUSTSEC-2026-0194/0195) and 11 warnings. Both vulnerabilities and
      glib 0.18 unsoundness exist only in Linux/GTK optional chains (absent
      from `cargo tree --target x86_64-pc-windows-msvc -i …`); `.cargo/audit.toml`
      ignores those three with reasons, after which `cargo audit` exits 0 with
      10 allowed unmaintained-informational warnings (chrono, paste proc-macro,
      ttf-parser, plus Linux-only ones). `icacls` on `local-api.json` and
      `secrets.dat`: SYSTEM, Administrators and the current user only
      (inherited profile ACL; no Users/Everyone). Log redaction/rotation and
      updater TLS (rustls), mandatory SHA-256 and PE subsystem validation are
      covered in `docs/security.md` and by tests. `THIRD_PARTY_NOTICES.md`,
      `docs/architecture.md`, `docs/design/DESIGN.md`, `docs/design/PRODUCT.md`,
      `README.md` and new `CHANGELOG.md` / `docs/security.md` updated.
      **Follow-ups delivered in 0.6.0:** `scripts/generate-sbom.ps1` emits a
      CycloneDX 1.5 SBOM (281 Windows-target components), interactive QA lives
      in `scripts/qa/`, and `docs/ci/workflow.yml` is the CI template (not yet
      run on Actions). `cargo deny` is still not installed, and the unrelated
      working-tree leftovers (`docs/design/wood-bg.svg` modification,
      `docs/prompt/`, `research/`) were left untouched.
- [x] **Main-tab (hero) bar shadow softened.** `bar::paint` uses a dedicated
      `HERO_SHADOW_STRENGTH = 0.30` instead of 0.46, so the effective peak alpha
      at the silhouette drops from ≈0.20 to ≈0.13 (HUD stays 0.54, effective
      ≈0.24). Shadow SDF, blur `170s`, offset `(-6s, +16s)` and layout extents
      are unchanged; unit test `hero_shadow_is_softer_than_the_hud_shadow`
      locks the ratio. Captured the Dictate pane at 150% DPI
      (`soft_dictate.png`) and refreshed `docs/screenshots/dictate.png`: the
      dark halo around the slab is now a gentle contact shadow.
- [x] **Floating HUD shadow softened after background-composite review.**
      `BERLIVO_HUD_DUMP=1` bitmap at the previous `HUD_SHADOW_STRENGTH = 0.54`
      had a dense shadow core: 19,396 of 65,555 shadow pixels in the 41–60
      alpha band, peak shadow alpha 61/255 ≈ 0.239, darkest at logical
      `(42, 97)` lower-left of the slab. Compositing that bitmap over white,
      light studio, mock document (text/red/blue blocks) and dark
      code-editor-like backgrounds showed a broad dark halo over white/light
      content while the shadow is essentially invisible on dark content.
      Softening `HUD_SHADOW_STRENGTH` to 0.44 (effective peak ≈0.19, still
      deeper than the hero's ≈0.13) produces a gentle floating shadow that
      still separates the slab from a white document; the rail slab
      (peak 0.060, spread 8) and palette/onboarding/toast overlays (peak
      0.060, spread 18) looked subtle and contained, so they were left
      unchanged. Verified with a fresh dump (720×225, edges alpha 0, bbox
      `(16,10)-(701,203)`, max shadow alpha 49/255 ≈ 0.192), the
      `hero_shadow_is_softer_than_the_hud_shadow` test, and recaptured
      `docs/screenshots/hud-recording.png` / `hud-processing.png` with
      `hud_shot.ps1` (rec/proc previews).
- [x] **Screenshots refreshed.** `refresh_shots.ps1` + `shots_to_docs.py`
      recaptured all 12 panes (dictate, history, vocabulary, modes, meetings,
      capture, models, labs, settings, about, palette, onboarding) from the
      current debug build at 1800×1140 physical, resized to 1200×760 in
      `docs/screenshots/`; dictate/about visually spot-checked (v0.5.1, flat
      hardware UI unchanged). HUD images were refreshed again after the HUD
      shadow softening (rec/proc previews, 900×280).
- [x] **Automated verification.** `scripts/verify-release.ps1` is the
      reproducible gate for PE subsystem/icon/version, SHA256SUMS and zip
      integrity; the tray, window-state, accessibility and performance checks
      live in `scripts/qa/` (`tray-qa.ps1`, `winstate-qa.ps1`, `a11y-qa.ps1`,
      `perf-qa.ps1` + README) and run against release builds with scratch
      `BERLIVO_HOME`s; installer shortcut target + icon path were checked after
      every install/upgrade. The live updater test
      (`cargo test -p berlivo-core --test live_updates -- --ignored`) ran for
      0.6.0 (see the 0.6.0 snapshot above) and stays documented in
      `docs/release-checklist.md` for the next published release.
- [ ] Still unverified / open follow-ups after 0.6.0:
      - genuine clean VM / brand-new Windows user profile (first-ever
        HKCU/PATH state): this host is Windows 11 Home 10.0.26300 with
        `WindowsSandbox.exe` absent and the Hyper-V PowerShell module
        unavailable, so this check needs an external VM or a throwaway Windows
        profile;
      - Authenticode `Valid` with a real CA-issued certificate: no certificate
        is available; the signing path was exercised only with a temporary
        self-signed cert (rejected by the gate as expected);
      - manual Narrator / Accessibility Insights walkthrough: Narrator exists,
        Accessibility Insights for Windows is not installed, and a human
        listening pass was not performed (automated WCAG AA contrast unit tests
        and UIA role/name/Invoke/Toggle QA passed);
      - CI template `docs/ci/workflow.yml` has not run on GitHub Actions: the
        push token scopes are `gist, read:org, repo` (no `workflow` scope to
        add `.github/workflows/ci.yml`);
      - an in-app update driven by the 0.6.0 helper to a newer published
        release: unit-tested only (`0.5.1 → 0.6.0` used the 0.5.1 helper; its
        two leftover limitations are recorded in the 0.6.0 snapshot above);
      - optional: `cargo-deny` is not installed; the CycloneDX SBOM is a CI
        artifact, not one of the five release assets; parked-idle CPU is
        ~2.2–2.3% of one core (2 s call-detection timer); multi-monitor /
        multi-DPI clamping has unit-test coverage only.

## 0.049 Historical evidence snapshot (v0.5.0)

- [x] v0.5.0 published: <https://github.com/berliandro/berlivo/releases/tag/v0.5.0>
      with `berlivo-app.exe` (9,304,064 B), `berlivo.exe` (3,709,440 B),
      `berlivo-setup.exe` (13,615,104 B), `Berlivo-0.5.0-windows-x64.zip` and
      `SHA256SUMS.txt`; git tag `v0.5.0`.
- [x] `berlivo --version` and `berlivo-setup --version` report `0.5.0` (installer from a
      console via `Start-Process -RedirectStandardOutput`; `--dry-run` prints normally).
- [x] `cargo fmt --all -- --check`, `cargo test --workspace` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass (incl. new app icon test).
- [x] **Tray / hidden-to-tray recording fixed.** Root cause: winit/eframe only runs `update`
      for a *shown* window, so `ViewportCommand::Visible(false)` froze the app: tray menu
      actions, global shortcuts and local API calls queued until the window was shown again.
      Fix: (a) every command producer sends through `UiSender`, which calls
      `egui::Context::request_repaint()`; (b) closing to tray or launching hidden parks the
      main window off-screen (`-32000,-32000`) with `WS_EX_TOOLWINDOW` (no taskbar/Alt-Tab
      button) but keeps it shown to winit; restore resets style, position and maximized state.
      Verified in the release build: sent `WM_CLOSE` → window parked at
      `(-21333,-21333)` with `ex=0x400` (toolwindow), then `POST /dictation start` answered in
      41 ms with `recording` and the HUD captured over the desktop; cancel and
      `POST /window show` restored `(360,220)-(1560,980)` and `ex=0x262416`.
- [x] **Taskbar / Start Menu icon + no console window.** `berlivo-app.exe` and
      `berlivo-setup.exe` now carry embedded multi-size icons (16/24/32/48/64/128/256 `.ico`)
      and Win32 version metadata via `winresource` at build time; runtime tray/window icons
      draw the same acoustic mark. PE subsystem check: app `2 (WINDOWS_GUI)`, setup
      `2 (WINDOWS_GUI)`, CLI `3 (WINDOWS_CUI)`. Launching the release app shows only the
      `Berlivo` main window (no console window); `WM_GETICON` returns non-zero big/small icons;
      extracted exe icon is 32×32 with the record-red centre bar. Setup attaches to the parent
      console when started from a terminal, still shows errors in a native dialog when
      double-clicked, and silently replaces 0.4.0 in place (verified installed 0.5.0 files and
      the Start Menu shortcut pointing at the app exe,0 icon).
- [x] Fatal startup errors show a native message box and stay in `startup-error.txt`; a panic
      hook writes `crash.txt` in the per-user log directory before aborting.

## 0.04 Historical evidence snapshot (v0.4.0)

- [x] v0.4.0 published: <https://github.com/berliandro/berlivo/releases/tag/v0.4.0>
      with `berlivo-app.exe` (9,255,936 B), `berlivo.exe` (3,709,440 B),
      `berlivo-setup.exe` (13,522,432 B), `Berlivo-0.4.0-windows-x64.zip` and
      `SHA256SUMS.txt`; git tag `v0.4.0`.
- [x] `berlivo --version` and `berlivo-setup --version` report `0.4.0`.
- [x] `cargo fmt --all -- --check`, `cargo test --workspace` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass (core 94 + Atom
      fallback + HTTP update tests, hardware library 15 tests; app, CLI and installer
      suites).
- [x] Update-check 403 fixed in `berlivo-core`: unauthenticated GitHub API requests
      share 60 requests/hour/IP, so a rate-limited API check now falls back to the public
      `releases.atom` feed + direct `releases/download/<tag>/<asset>` URLs (still verified
      against `SHA256SUMS.txt`). Friendly rate-limit message when both fail. Verified by
      `tests/updates_feed_fallback.rs`, atom parser unit test, and live
      `tests/live_updates.rs`.
- [x] Hardware kit extracted to workspace library crate `crates/berlivo-hardware` with
      README; new config-driven `fader` (`FaderConfig`), `toggle` (`ToggleConfig`) and
      `segmented` (`SegmentedConfig`) modules; bar/OLED/keys/knobs/sliders stay rect-driven.
- [x] Floating HUD/hero bar is symmetric: wordmark removed, two mirrored brass audio jacks,
      centered OLED, same 5.556:1 aspect. One soft cast shadow from the whole slab (single
      rounded-box SDF). `BERLIVO_HUD_DUMP=1` bitmap: 720×219 px, edge max alpha `[0,0,0,0]`,
      non-zero bbox `(25,14)-(691,188)`.
- [x] INPUT SENSITIVITY rotary dial replaced by vertical fader (0–100%, 1% steps, ticks both
      sides, numeric labels; clicking the track updated the value in the running app). OUTPUT
      two-option segmented toggles when either half is clicked (verified clicking the active
      CLEAN half switched to RAW). Vocabulary remove actions are boxless ghost icons aligned
      in a fixed right column; rail wordmark and tagline now share a left edge.
- [x] Spec and screenshots updated: `docs/design/DESIGN.md`, `docs/design/PRODUCT.md`,
      `docs/screenshots/dictate.png`, `about.png`, `vocabulary.png`, `hud-recording.png`,
      `hud-processing.png`.

## 0.05 Historical evidence snapshot (v0.3.0)

- [x] v0.3.0 published: <https://github.com/berliandro/berlivo/releases/tag/v0.3.0>
      with `berlivo-app.exe` (9,224,192 B), `berlivo.exe` (3,693,056 B),
      `berlivo-setup.exe` (13,474,304 B), `Berlivo-0.3.0-windows-x64.zip` and
      `SHA256SUMS.txt`; git tag `v0.3.0`.
- [x] **Berlivo Hardware UI v2** shipped: flat modern-minimal foundation, embedded
      Space Grotesk + Space Mono, Lucide icons, frameless custom title bar, same-frame HUD,
      main scroll to bottom, READY plate removed, onboarding grid fixed.
- [x] HUD lifecycle verified in a real recording; frameless title bar controls verified.

## 0.1 Historical evidence snapshot (v0.2.0)

- [x] Core library tests: 93 unit tests passed (including Chinese script
      conversion, 8 synthesized sound sets, JS/TS/command transforms with Node,
      learned Output fixes, usage rollup after History pruning, call detection
      and policies, speaker labelling, Labs registry) plus mock-HTTP update
      test (`tests/updates_http.rs`, 1 passed) and live GitHub release test
      (`tests/live_updates.rs`, ignored by default, passed live against
      v0.2.0: app 8,544,256 bytes, CLI 3,693,056 bytes, checksums verified).
- [x] Installer tests: 33 passed (`cargo test -p berlivo-setup`), including
      OneDrive-redirected Desktop resolution.
- [x] App tests: 7 passed (hotkey parsing, engine stop phrase, Windows layout
      id normalization, …).
- [x] CLI tests: 2 passed (`cargo test -p berlivo`).
- [x] `cargo fmt --check`, `cargo test --workspace` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass.
- [x] v0.2.0 published: <https://github.com/berliandro/berlivo/releases/tag/v0.2.0>
      with `berlivo-app.exe` (8,544,256 B), `berlivo.exe` (3,693,056 B),
      `berlivo-setup.exe` (12,794,368 B), `Berlivo-0.2.0-windows-x64.zip`
      (11,787,256 B) and `SHA256SUMS.txt`; git tag `v0.2.0`.
- [x] Live update check from the installed 0.1.0: `check-for-updates --json`
      reports `update_available: true`, latest `0.2.0`, with release notes and
      assets; the live test downloads v0.2.0 assets and verifies checksums/PE
      headers.
- [x] Installer upgrade 0.1.0 → 0.2.0: silent per-user install exits 0;
      installed `berlivo-app.exe` and `berlivo.exe` SHA-256 hashes match
      `dist\`; `berlivo --version` reports 0.2.0.
- [x] Installed 0.2.0 hotkey end-to-end: Ctrl+Shift+Space down → state
      `recording` (HUD screenshots captured) → release → Gemini
      gemini-transcribe-1 returned the mixed Indonesian/English clip intact →
      History entry saved (kind dictation, 30+ words, audio kept).
- [x] Local API smoke on running 0.2.0: `GET /models` (4 speech models),
      `GET /dictations?limit=1` (1 entry), `GET /streams` (4 events),
      `POST /control {"action":"status"}` → idle.
- [x] Release 0.2.0 assets built from commit `13683ed`; docs and screenshots
      updated in the follow-up commit.
- [x] UI evidence (docs/screenshots): `dictate.png`, `history.png`,
      `models.png`, `meetings.png`, `labs.png`, `settings.png`, `about.png`
      (installed 0.2.0, light "Got Wood?" theme), `hud-recording.png` and
      `hud-processing.png` (floating HUD captured over another window at
      2880×1800 / 150% scaling).
## 1. Dictation runtime

- [x] Global hold-to-talk and toggle modes (`shortcut_mode`).
- [x] Double-tap hands-free lock (280 ms delayed release; second quick press
      locks instead of stopping).
- [x] Double-tap only: hold shortcuts ignore single taps; a double tap starts
      hands-free and another double tap stops (app enforces it with the hook's
      double-tap window).
- [x] Cancel shortcut (Toggle, locked, or Labs › Cancel in any mode); Escape is
      swallowed only while recording is active.
- [x] Raw dictation shortcut and UI Raw toggle; skips Output steps.
- [x] Second dictation shortcut, terminal-paste shortcut, paste-last shortcut,
      model-switch shortcut (alternate model/language), meeting shortcut.
- [x] Configurable shortcuts recorded in Settings/Capture through the
      low-level hook, so bare modifiers keep their physical side (right Alt
      records `right-alt`), and digit/numpad/punctuation keys are captured;
      hex-style names (`right-option`, modifier-only chords) parse correctly.
- [x] Default chord Ctrl+Shift+Space; left/right modifier-only bindings
      supported. A consumed trigger key and its auto-repeats stay swallowed
      until key-up even when Ctrl/Shift/Alt is released first.
- [x] Hold-through-keys lab: modifier-only holds survive other keys after 1 s.
- [x] Share shortcut lab: trigger chords still trigger Berlivo but are no
      longer swallowed while the lab is on, so other apps receive them (cancel
      stays swallowed while recording).
- [x] Keyboard model switching: reads the foreground window's keyboard layout
      ID (`0x0409` style) and applies `labs.keyboard_model_switching_mappings`
      on dictation (editable in Labs; `/control` `keyboard.layout` /
      `keyboard.switch`).
- [x] App model switching: Modes › Speech model selects the provider/model and
      language used for that app/host when Labs › App model switching is on.
- [x] Pre-roll buffer and release tail: a warm microphone keeps a 320 ms rolling
      ring buffer promoted at record start; `audio.release_tail_ms` (default
      180 ms) is captured after release.
- [x] Microphone list, selected mic or system default, Bluetooth-avoid heuristic.
- [x] Release microphone while idle / keep mic open: the warm stream is reused
      across dictations and closed after `keep_microphone_open_seconds`, or
      immediately when release-while-idle is on.
- [x] While dictating: WASAPI endpoint volume duck (default 20%) / mute / media
      Play-Pause via key, restored when dictation ends (best effort when no
      render endpoint is available).
- [x] Skip long pauses before upload (`shorten_pauses`, 240 ms keep, speech intact).
- [x] Stop phrase lab (trailing phrase trimmed; periodic cloud snapshots trigger
      automatic stop while recording).
- [x] Live text lab (periodic cloud chunk snapshots; shown in HUD tail and hero).
- [x] Model switch shortcut toggles selected model/language at runtime.
- [x] App model switching by foreground app name via Modes; browser-host mode
      matching exists in the engine and API callers can set it, but automatic
      browser URL/host detection is not wired yet.
- [x] Floating HUD: transparent, always-on-top, **interactive** 460×92 tape-deck
      viewport (light "Got Wood?" wood kit by default; dark oak theme variant):
      VU, REC lamp, 7-seg timer, burnt waveform, live transcript tail, STOP /
      CANCEL keys, hands-free slide switch, RAW checkbox, processing progress
      pill. Top/bottom/hidden; Classic slim bar; clicking restores focus to
      the captured target window before pasting; Esc cancels / Enter stops.
- [x] Dictation indicator for meeting recording: HUD shows MEET + `HH:MM:SS`
      meeting timer and the live meeting transcript tail.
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
- [x] JS/TS/command transformations: mode transformations accept `js:<file>`,
      `ts:<file>` (Node 24 native TS stripping) and `cmd:<program> [args]`,
      receiving text on stdin and returning text on stdout, 5 s timeout,
      opt-in via Labs › Custom transforms, fail-open. Tested with Node.
      (A full embedded JS runtime is intentionally not used.)
- [x] AI rewrite per mode: prompt, model override, deadline display, skip short
      rewrites under N words (with lab), neutral voice, coding-prompt rewrite.
- [x] Voice prompt lab ("rewrite this …" utterance split into instruction + body).
- [x] Dictation style lab: Polished, Casual, Notes, Verbatim.
- [x] Chinese script conversion (`output.chinese_script`: none, simplified,
      traditional_tw, traditional_hk): compact common-character table with
      word heuristics for 发/髮, 干/乾/幹, 后/後, 里/裡, 面/麵, 台/臺 plus TW/HK
      differences; tests in `chinese.rs` and postprocess. Rare characters are
      not converted (not a full OpenCC dictionary).
- [x] CJK spacing between Han/Kana and Latin/digits (no-op for non-CJK).
- [~] Browser URL/host auto-detection for website Modes is still not wired.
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
- [~] Smart spacing: scratchpad inserts already space-separate text; no
      Windows UI Automation caret/context probe for external apps yet.
- [x] Output fixes lab: History detail "Fix output…" lets you edit the final
      text, updates the stored entry, and learns the differing words as a
      Global phrase replacement rule (tested in postprocess).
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
- [x] Stats rollup outliving retention: text-free daily counts in
      `local/usage.json` (`UsageRollup`, 400-day cap) written on every
      dictation and overlaid by `stats_with_rollup`; unit tested.
- [x] Clear history two-step confirmation in UI; CLI requires `--yes`; removes
      owned recordings.
- [x] Re-transcribe a kept dictation recording from History with the current
      model and Output pipeline (background worker, updates the entry).
- [x] Kept-audio playback in the app (Play / Stop audio via PlaySound, WAV).
- [x] Keep cancelled words: cancelled recordings are transcribed in the
      background, saved in History with kind `cancelled`, counted in stats,
      and never pasted.
- [x] History "Fix output…" learned corrections (Output fixes lab).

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
- [x] Model list sort/filter lab: Models & APIs filters the speech catalog by
      name/provider/traits and toggles A–Z vs Recommended order.
- [x] Benchmark details lab: quality/speed/context notes shown on cards.
- [N/A] Local GGUF models (Parakeet, Whisper local, Qwen, Cohere, etc.), model
      download/import/quant labs, Parakeet Ultra, unload-idle, model-in-place.
- [x] Text models: Gemini 3.5 Flash-Lite default, Groq gpt-oss-20b fallback.

## 6. Meetings

- [x] Meetings pane, on/off setup, record/stop/discard, microphone and/or
      WASAPI loopback system-audio capture, live transcript line, Import audio.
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
- [x] System-audio capture via WASAPI loopback (default render endpoint) and
      two-track You/Them separation: mic track → `You`, system track →
      diarized `Speaker N`/`Them`, merged by timeline; `system.wav` kept beside
      `audio.wav`. Audio source choice: mic+system / mic only / system only.
- [x] Call detection (heuristic process names + call window titles, 2 s poll),
      per-provider/default policies (`ask` banner in Dictate, `always_record`,
      `never_offer`), and auto-stop when the call ends
      (`stop_when_call_ends` + `stop-any-call-recording`).
- [x] Live transcription during the call: 2.5 s chunk snapshots send deltas to
      the active speech model and show a running LIVE line in Meetings; the HUD
      shows the meeting timer and live text. Chapters/notes are finalized at
      stop (heuristic chapters, cloud summaries when enabled).
- [x] Import audio files as meetings (WAV/MP3/M4A/OGG/FLAC/WebM/MP4 via ffmpeg
      when available) with diarization, title from filename, meeting saved.
- [~] Speaker names from Slack huddles / Google Meet windows: not read from
      call-app UI Automation; Gemini diarization labels voices Speaker 1..N
      (placeholder names via `label_speakers` heuristic).
- [N/A] Calendar matching/reminders (not available on Windows Hex either).
- [x] Meeting microphone mute / leave dictation out of meetings (mutes the
      meeting capture stream while dictating), meeting radar term toasts from
      the live transcript, meeting audio source lab.
- [~] Echo suppression and muting local call playback while recording (radar)
      are not implemented; a shared mic also emits the active-call echo.
- [x] Meeting shortcut lab, meeting tags lab, retranscribe lab, meeting API
      status lab (partial), lifecycle events snapshot endpoint.
- [N/A] OpenCode summaries — replaced by cloud Gemini summaries.

## 7. Capture / Annotate

- [x] Global screenshot shortcut (F9 configurable), enable toggle, save folder,
      copy to clipboard, PNG via Windows GDI, tray/global shortcut wiring.
- [x] Capture pane status list and open folder/latest.
- [x] Countdown timer (0/2/3/5/10 s), copy-only mode (clipboard, no file), and
      screenshot history / recent-captures quick-access list in Capture.
- [~] Area/window picker, freeze screen, pin/markup editor and private history
      overlay: still full-screen GDI captures only.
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
      rewrite is on), `/meetings/events`.
- [x] Local API additions: `GET /dictations`, `/transcriptions`, `/history`
      (with `?limit=`), `GET /models` (speech catalog + selected + text
      models), `GET /streams` & `/events` (recent-event snapshot with optional
      `?type=`), and `POST /control` (`status`, `dictation.start/stop/toggle/
      cancel`, `paste_last`, `meeting.record/stop/cancel`, `window.show/hide`,
      `pane`, `settings.reload`, `history.clear`, `onboarding.replay`,
      `keyboard.layout`, `keyboard.switch`, `quit`).
- [~] `/streams` is a recent-event snapshot, not a live SSE/NDJSON stream;
      `/meetings/active/levels` streaming is also pending.
- [x] MCP stdio server read-only: `list_meetings`, `search_transcripts`,
      `get_transcript`, `get_meeting_notes`, `get_chapters`; resource
      `berlivo-meeting://<id>` and `hex-meeting://<id>` alias.
- [x] `logs` reads NDJSON event log or process log.

## 9. App shell, UI, onboarding, settings

- [x] "Got Wood?" light-wood identity (reference-driven redesign, see
      `docs/design/got-wood-ui.md` and `docs/design/wood-bg.svg`): procedural
      honey-birch plank background with seams and center bloom; raised pale-wood
      buttons/keys with lip shadow, gloss and press travel; Rockwell Bold burnt
      lettering with cream catch-line; inset wells; wooden slide toggles,
      checkboxes, knobs, VU glass, 7-seg counters and progress pills; engraved
      Berlivo wordmark and slab pane titles. No photos or external assets.
- [x] Secondary dark oak theme keeps the same embossed/embossed-control craft
      (black oak planks, brass trim, bakelite keys, amber VFD).
- [x] Ten panes: Dictate, History, Vocabulary, Modes, Meetings, Capture, Models
      & APIs, Labs, Settings, About.
- [x] Light primary + dark oak opt-in; `System` resolves to Light; flat grouped
      Settings with Settings/pane search (Ctrl+K palette).
- [x] Onboarding overlay (4 steps), replay from About / CLI.
- [x] Tray icon with Show / Start-stop / Paste-last / Quit; double-click shows.
- [x] Close button hides to tray; Quit via tray/CLI/API.
- [x] Toasts, empty states, error surfaces, first-run key CTA.
- [x] Launch at login (HKCU Run key, no admin), status display.
- [ ] Desktop drag-and-drop transcription (Labs › Drop to transcribe) is still
      not wired in the app window.
- [x] What's new / changelog card and Activity log card in About (filterable),
      HUD Lab card in Labs (position, classic bar, live text, sound feedback),
      Settings/pane search via Ctrl+K command palette.
- [ ] UI translations (Hex has 13 interface languages; Berlivo is English-only).
- [ ] Full keyboard navigation of lists (Ctrl+K palette works; list rows are
      pointer-driven).
- [x] Settings pane covers shortcuts, audio, output, history, startup, theme,
      update channel, local API, plus Labs inline options.
- [x] Sound sets: Classic, Signature, Click, Soft, Rise and fall, Wood, Analog
      and Thock are synthesized locally as PCM WAVs (window, plucks, clicks,
      thocks) scaled by sound_effect_volume and played through PlaySound;
      error/success/cancel variants covered by unit tests in `sounds.rs`.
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
- [~] Full in-app "Install & restart" click: v0.2.0 is published and a live
      check from 0.1.0 sees the update, downloads and verifies checksums; the
      helper swap is tested and the UI invokes it, but the final click itself is
      not automated.
- [ ] Code signing / SmartScreen reputation (binaries are unsigned; Windows
      SmartScreen may warn on first download).
- [x] Installer resolves OneDrive-redirected Desktop for `--desktop`
      (`OneDrive`/`OneDriveConsumer` env → `Desktop`, fallback
      `<USERPROFILE>\OneDrive\Desktop`, then `<USERPROFILE>\Desktop`; tested).

## 11. Labs registry (source of truth: `crates/berlivo-core/src/labs.rs`)

The first 71 rows are the Labs `hex labs list` reports on Windows 3.9.0; the rest
are platform-only / local-model labs from Hex's 143 `labs.*` settings. The Labs
pane in the app renders this registry with live toggles and notes.

| Lab id | Name | Category | Berlivo status | Note |
| --- | --- | --- | --- | --- |
| `live-text` | Live text | Dictation | Partial | HUD shows live words from periodic cloud chunk snapshots; streaming latency is higher than local live text. |
| `faster-live-text` | Faster live text | Dictation | Partial | Cloud live snapshots use a 1.8 s cadence instead of 3 s when on. |
| `terminal-paste` | Paste in terminals | Dictation | Done | Maps to general.paste_with_shift. |
| `keyboard-model-switching` | Keyboard model switching | Models | Done | Reads the foreground window layout (`0x0409` style) and applies `labs.keyboard_model_switching_mappings` on dictation; editable in Labs, `/control` keyboard.layout / keyboard.switch. |
| `model-switch-shortcut` | Model switch shortcut | Models | Done | Uses general.model_switch_hotkey and model_switch_other. |
| `share-shortcut` | Share shortcut | Dictation | Done | Trigger chords still fire Berlivo but pass through to other apps when the lab is on (the cancel key stays swallowed while recording). |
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
| `picker-sort-filter` | Sort and filter models | Models | Done | Models & APIs card filters by name/provider/traits and sorts A-Z or Recommended. |
| `benchmark-details` | Benchmark details | Models | Done | Catalog shows speed/quality notes instead of local error rates. |
| `parakeet-ultra` | Parakeet Ultra | Models | N/A | Local GGUF model; Berlivo uses cloud STT. |
| `special-keys` | Standalone special keys | Dictation | Done | The low-level hook accepts standalone special keys. |
| `history-stats` | History stats | History | Done | Computed from retained history; requires the lab like Hex. |
| `history-stats-strip` | History stats strip | History | Done | Shown when both history-stats and this lab are on. |
| `skip-pauses` | Skip pauses | Dictation | Cloud-adapted | Local silence compression before upload; speech samples are untouched. |
| `output-fixes` | Output fixes | Output | Done | History detail "Fix output..." edits the stored text and learns the differing words as a Global replacement rule. |
| `model-in-place` | Model in place | Models | N/A | No local models. |
| `k-quant-models` | K-quant models | Models | N/A | No local models. |
| `picker-downloaded` | Downloaded models only | Models | N/A | Cloud models need no download; the picker can still filter by provider. |
| `keep-recordings` | Keep recordings | History | Done | WAV files stored under history-audio. |
| `appearance` | Appearance | App | Done | Theme switch in Settings and title bar. |
| `screen-recording` | Screen recording | Capture | Todo | Capture pane does still screenshots with countdown/copy-only/history; video recording is not implemented yet. |
| `opencode-in-wsl` | OpenCode in WSL | Output | N/A | Berlivo uses cloud text models for rewriting. |
| `api-processing` | API processing | API | Done | POST /processing?process=global when enabled. |
| `api-timestamps` | API timestamps | API | Done | POST /transcribe with timestamps=true returns provider word timings. |
| `speakers-only` | Speakers only | Audio | Partial | WASAPI endpoint ducking/muting is implemented; detecting speakers vs headphones is not. |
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
| `stop-any-call-recording` | Stop when call ends (any recording) | Meetings | Done | Heuristic call detection (process names + call window titles) polls every 2 s and stops the meeting when the call ends. |
| `clipboard-phrase` | Clipboard phrase | Output | Done | Whole-word, case-insensitive, applied after AI steps. |
| `meeting-audio-source` | Meeting audio source | Meetings | Done | Choice of microphone + WASAPI system loopback, microphone only, or system audio only. |
| `meeting-api-status` | Meeting API status | Meetings | Partial | `/status`, `/meetings/events` and `/streams` expose meeting id, elapsed time, level and recent events; no live SSE stream yet. |
| `meeting-shortcut` | Meeting shortcut | Meetings | Done | Uses meetings.hotkey via the low-level hook. |
| `classic-indicator` | Classic indicator | Dictation | Done | HUD style option. |
| `rise-and-fall-sounds` | Rise and fall sounds | Audio | Done | sound_theme rise_and_fall. |
| `meet-app-speaker-names` | Meet app speaker names | Meetings | Partial | Gemini diarization labels remote voices Speaker 1..N; reading names from the Meet window is not implemented. |
| `meeting-lifecycle-events` | Meeting lifecycle events | Meetings | Partial | GET/POST `/meetings/events` returns a snapshot of recent meeting events; it is not a streaming SSE feed. |
| `meeting-tags` | Meeting tags | Meetings | Done | Tags stored in meeting.json and exported as YAML frontmatter. |
| `vocabulary-spellings` | Vocabulary spellings | Vocabulary | Cloud-adapted | Deterministic spellings always apply for cloud models when boost is not Off; toggle kept for parity. |
| `sound-alike-vocabulary` | Sound-alike vocabulary | Vocabulary | Partial | Exact sounds-like spellings plus split-compound rejoining; accent/fuzzy phonetic matching is limited. |
| `cancel-any-mode` | Cancel in any mode | Dictation | Done | Cancel hotkey works while recording; otherwise only in Toggle mode. |
| `meeting-retranscribe` | Transcribe meetings again | Meetings | Done | Keeps previous transcript snapshot for restore. |
| `history-actions` | History actions | History | Done | Compare raw/final, copy rewritten with current mode, Re-transcribe kept audio, and Fix output in History detail. |
| `speaker-diarization` | Speaker diarization | Meetings | Cloud-adapted | Uses Gemini Transcribe 1 speaker diarization (up to 8 speakers, recordings up to 15 minutes) instead of local voice clustering. |
| `only-my-languages` | Only my languages | Dictation | Done | Sent as Gemini language_codes hints; Groq Whisper has no multi-language hint so it still auto-detects. |
| `new-settings-window` | Flat settings layout | App | Done | Berlivo's Settings uses a flat grouped layout by default; toggle kept for parity. |
| `meeting-exclude-dictation` | Leave dictation out of meetings | Meetings | Done | Mutes the meeting microphone stream while a dictation is recording and unmutes when it ends. |
| `windows-proxy-sign-in` | Windows proxy sign-in | App | Todo | Uses reqwest's default system proxy handling without Negotiate/NTLM credentials. |
| `more-dictation-shortcuts` | More dictation shortcuts (macOS) | Dictation | N/A | macOS-only in Hex. |
| `translate` | Translate (macOS 26+) | Dictation | N/A | macOS 26+ only in Hex. |
| `typed-text` | Transform typed text (Linux) | Output | N/A | Linux-only in Hex. |
| `screenshots` | Screenshots toolbar (macOS) | Capture | N/A | macOS-only in Hex; Berlivo Capture offers Windows still screenshots with countdown, copy-only and history. |
| `annotate-replay` | Annotate replay (macOS 27+) | Capture | N/A | macOS-only in Hex. |
| `unified-capture` | Unified capture | Capture | N/A | macOS-only capture UI in Hex. |
| `voice-isolation` | Voice isolation (macOS) | Audio | N/A | macOS-only. |
| `keep-bluetooth-mic-warm` | Keep Bluetooth mic warm (macOS) | Audio | N/A | macOS-only in Hex. |
| `dictation-mic` | Dictation mic override (macOS) | Audio | N/A | macOS-only in Hex. |
| `backup-microphone` | Backup microphone (macOS) | Audio | N/A | macOS-only in Hex. |
| `airpods-direct-capture` | AirPods direct capture (Linux) | Audio | N/A | Linux-only in Hex. |
| `airpods-stereo` | AirPods stereo (macOS) | Audio | N/A | macOS-only in Hex. |
| `keep-cancelled-words` | Keep cancelled words | History | Done | Cancelled recordings are transcribed, stored with kind `cancelled`, counted in stats and never pasted. |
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
| `meeting-microphone-mute` | Mute meeting microphone | Meetings | Done | Mutes the meeting capture stream while dictating (see also Leave dictation out of meetings). |
| `meeting-radar` | Meeting radar | Meetings | Partial | Watched terms or vocabulary words toast from the live transcript; muting call playback locally is not implemented. |
| `tailscale-remote` | Remote OpenCode routing | Capture | N/A | OpenCode integration feature. |


## 12. Remaining gaps and next steps (v0.2.0 audit)

Closed in v0.2.0: warm-microphone 320 ms pre-roll + release tail, WASAPI duck/
mute/pause, double-tap-only, shared-shortcut pass-through, keyboard-layout and
per-app model switching, 8 synthesized sound sets, keep cancelled words,
History playback + re-transcription + learned Output fixes, stats rollup in
`usage.json`, Chinese script conversion, JS/TS/command transforms, model
picker filter/sort, WASAPI loopback meetings with You/Them tracks and
`system.wav`, live meeting transcription line, audio import as meeting,
heuristic call detection with per-provider policies and auto-stop, meeting
radar term toasts, mic muting while dictating, meeting audio-source choice,
interactive light-wood/dark-oak tape-deck HUD, Capture countdown/copy-only/
recent history, local API `/dictations`, `/transcriptions`, `/models`,
`/streams` snapshot and `/control`, What's new + Activity cards, HUD Lab,
Ctrl+K search palette, OneDrive Desktop resolution in the installer, and the
full "Got Wood?" light-wood redesign (primary) with dark oak secondary.

Still open and tracked honestly:

1. **Capture / Annotate**: area/window picker (still full-screen GDI),
   freeze, pin/markup editor, video screen recording, Annotate package /
   contact sheet / frames / zoom / agent tools / OpenCode routing.
2. **Streaming / quotas**: `/streams` is a recent-event snapshot rather than
   live SSE/NDJSON; `/meetings/active/levels` streaming; Gemini account-tier
   quota via OAuth/Monitoring/AI Studio (current quota uses live Groq headers
   and a published-limit local estimate for Gemini).
3. **Smaller input/context gaps**: browser URL/host auto-detection for website
   Modes; UI Automation caret probe for Smart spacing in external apps;
   reading speaker names from Meet/Slack windows (diarization labels Speaker
   1..N); echo suppression and muting local call playback while radar records;
   full OpenCC-level Chinese dictionary (compact common-character table ships);
   UI translations (13 Hex languages); full keyboard list navigation.
4. **Release/ops**: code signing / SmartScreen reputation; automated end-to-end
   click of the in-app "Install & restart" button (live check/download/verify
   and helper swap are tested); Drop-to-transcribe in the app window.
5. **Platform N/A**: macOS/Linux-only Hex features (Apple Speech/Intelligence,
   AirPods, CapsLock light, EventKit calendar, macOS menu-bar items, local
   GGUF models, OpenCode desktop routing) remain documented as N/A rather than
   emulated.