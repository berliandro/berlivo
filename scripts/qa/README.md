# Berlivo QA scripts

Interactive smoke checks that complement `scripts\check.ps1` and
`scripts\verify-release.ps1`. All scripts default to the release binaries in
`target\release\` and use throwaway `BERLIVO_HOME` directories under
`%TEMP%\berlivo-qa\`; they never touch `%APPDATA%\Berlivo` or
`%LOCALAPPDATA%\Berlivo`.

Build first:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1 -SkipTests
```

| Script | What it verifies | Requirements |
| --- | --- | --- |
| `winstate-qa.ps1` | Window size/position/maximized persistence, debounced save, minimize ignored, hide/show to tray, off-screen placement clamped to the work area (`5000,4000` → centered), `--hidden` launch parked at `(-32000,-32000)` `exstyle 0x190` and restored on show. | Unlocked desktop, one monitor; secondary-monitor clamping is covered by unit tests (`clamp_window_rect`). |
| `tray-qa.ps1` | Real Windows 11 tray: hidden-icons overflow button name/tooltip, right-click native popup, clicking **Start dictation** / **Stop dictation** (status + logs + screenshots), recording badge icon, hide + left-click restore, **Quit Berlivo** removing `local-api.json`. Writes `tray-menu-idle.png`, `tray-menu-recording.png`, `tray-icon-recording.png` to `%TEMP%\berlivo-qa\`. | Interactive signed-in desktop with Explorer taskbar; the tray icon usually lives in the overflow flyout. Menu item click offsets assume the default 5-row menu (`Show rel 24`, dictation `rel 62`, paste `rel 102`, quit `rel 144`). |
| `a11y-qa.ps1` | AccessKit/UI Automation roles and names: window controls, hardware buttons, segmented control, `Input sensitivity` slider (value 50), `Tone volume` knob, labelled CheckBoxes; UIA `InvokePattern` on **Start dictation** starts recording; UIA `TogglePattern` on **Sound effects** updates `settings.json`. | Interactive desktop. Manual Narrator/Accessibility Insights walkthrough is still recommended. |
| `perf-qa.ps1` | 20 s parked-idle CPU/memory and wake-to-recording latency vs the v0.5.1 baseline (`perf-old-0.5.1.exe`) for the active build. | Baseline binary at `%TEMP%\berlivo-qa\perf-old-0.5.1.exe` (download once with `gh release download v0.5.1 --pattern berlivo-app.exe --dir "$env:TEMP\berlivo-qa"` and rename to `perf-old-0.5.1.exe`). |

Usage examples:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\qa\winstate-qa.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\qa\tray-qa.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\qa\a11y-qa.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\qa\perf-qa.ps1
```

Pass `-AppExe`, `-CliExe`, `-BerlivoHome` (or `-NewExe` / `-OldExe` for
`perf-qa.ps1`) to override defaults. These scripts are desktop-session tests:
they move the mouse/click the tray and should not run on a machine you are
actively using. The CI workflow template `docs\ci\workflow.yml` runs the
non-interactive gates (`check.ps1` equivalent, `cargo audit`,
`release.ps1 -SkipTests`, `verify-release.ps1`, SBOM generation) and uploads
`dist\` + `sbom.cdx.json` once copied to `.github\workflows\ci.yml` with a
workflow-scoped GitHub token.
