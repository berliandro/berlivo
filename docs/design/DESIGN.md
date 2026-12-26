# DESIGN.md — Berlivo Hardware UI (v2, modern-minimal foundation)

Authoritative visual specification for the Berlivo desktop app and its floating bar HUD. Product
truth lives in `PRODUCT.md`; this file owns the look, the type, the foundation and the component
contract.

Source of truth for values: `crates/berlivo-hardware/src/tokens.rs`. Reusable primitives
live in the `crates/berlivo-hardware/` library crate and are re-exported to the app as
`app::hardware` (`theme.rs` + `views/common.rs`). Embedded typefaces and icons live under
`apps/berlivo-app/assets/`.

Mode: **Operate** (desktop workstation). Scanability, consistency and the real usage scene lead.

---

## 1. The world

**Berlivo Hardware UI** is studio audio hardware seen through a modern-minimalist lens: quiet
studio-gray backdrop, flat bead-blasted aluminum surfaces with visible grain texture, crisp 1px
hairlines, glossy jet-black OLED glass, matte graphite controls and one record-red accent
(`#fa4635`). It should read like a clean Braun / Dieter Rams / modern audio instrument — **not**
skeuomorphic "cheap 3D" depth.

**Foundation rule (v2).** Boxes, cards, tabs, wells and buttons are flat: solid tone + grain
texture + one hairline border. No embossed bevel bands, no inner-shadow rings, no diagonal "3D"
card gradients, no stacked contact shadows on in-window surfaces. Depth is expressed by tone
(card lighter than backdrop, well darker) and by hairline borders only. Cast shadows survive only
on truly floating objects (hero bar display, HUD, command palette, onboarding modal, toast) and as
the rail slab's contained soft shadow.

**Type + icon identity.** Berlivo uses its own embedded type system — **Space Grotesk**
(proportional companion designed for readability, keeping the retro 1960s–70s grotesque quirks)
for the brand, headings, body and uppercase labels, and **Space Mono** (1960s–70s geometric
display/terminal heritage, dotted zero) for readouts, metadata and keycaps. Icons are **Lucide**
(24×24 modern-minimal line icons, ISC License) shipped as SVG files and parsed into vector
strokes at runtime.

### The one rule that keeps the bar clean

> **The clean bar surface has ZERO buttons, ZERO icons, ZERO knobs and ZERO sliders.**

The bar is a pure display object. Its surface shows only: aluminum slab + frame + grain, **two
mirrored brass audio jacks** (one per cap, symmetric around the screen), centered OLED glass +
soft gloss, waveform + centre line, record dot + glow, mono readout, and **one soft cast shadow
from the whole silhouette**. The `BERLIVO` wordmark was removed from the bar (both the floating
HUD and the in-app hero bar) so the lockup is symmetric. The old multi-colour OLED strip is
retired. Interaction belongs to the app around the bar (global hotkeys; focused-HUD
Enter/Space/Esc transport).

### Allowed component set per surface

| Surface | Allowed | Forbidden |
| --- | --- | --- |
| **Clean bar surface** (HUD, Dictate hero) | aluminum slab + frame + grain, two mirrored brass audio jacks, centered OLED glass + soft gloss + subtle glass rim highlight, waveform + centre line, record dot + glow, Space Mono readout, one soft whole-shape cast shadow | **zero buttons, zero icons, zero knobs, zero sliders, zero wordmark**, colour strip, menus, toggles, chips, emoji, extra text, bright outline stacks |
| **Control deck** (Dictate deck; hardware controls anywhere) | vertical adjustable fader (INPUT SENSITIVITY), small matte dark trim knob, flat recessed sliders with flat graphite thumbs, flat graphite keys, flat record-red primary key, indicator dots, OLED readouts, flat hairline seams, brass audio jacks | stacked bevel rings, bottom lips, heavy contact shadows, glossy chrome knobs, accent-filled toggle tracks |
| **App chrome** (rail, header, lists, settings, cards) | quiet studio gradient, flat aluminum cards/slabs (tone + grain + hairline), flat darker wells, graphite micro-keys, Space Grotesk labels, Space Mono captions, Lucide icons, single accent `#fa4635` | embossed/gradient cards, inner-shadow wells, drop-shadowed white cards, purple/blue gradients, multi-accent palettes, icon packs mixed together |

---

## 2. Tokens

### 2.1 Color

| Group | Tokens |
| --- | --- |
| Studio backdrop | `STUDIO_BG_0 #c5c8cb`, `STUDIO_BG_1 #cfd1d4`, `STUDIO_BG_2 #d2d4d7`, shadow ink `#050607` |
| Flat surfaces | card `SURFACE_CARD #d7d9db`, floating `SURFACE_FLOATING #dcdee0`, well `SURFACE_WELL #bfc2c5`, well hover `#b8bbbe`, hairline ink `SURFACE_BORDER_INK #2f353c` (15–17% alpha), seam alpha 13% |
| Flat graphite controls | fill `#34383d`, hover `#3e4349`, pressed `#272b30`, label `#cfd3d7`, dark border `#0d0f12` ~72% |
| Record-red key | fill `#fa4635`, hover `#ff5544`, pressed `#e43c2b`, ink `#160806` |
| Toggle light thumb | `THUMB_LIGHT #eef0f1` |
| OLED glass | bezel `#030405`, glass `#0b0c0e`, inner border `#1c1e22`, rim arc `#fbfcfc`, gloss tint `#ffffff` max 11% plateau |
| Ink on glass | waveform `#f6f7f8`, readout `#f2f3f4`, centre line `#ffffff` 27%, record dot `#fa4635`, glow `#ff4a36` |
| Brass eyelet | silver `#dfe1ea → #c6c8d2 → #8f929c`, gold `#876d3c / #957a44 / #a2864c / #c4a666 / #dcc488`, specular `#f6e8b6`, cream `#fbf1ca`, recess `#4a3d25`, bore `#050505` |
| Signal / status | ok `#5fa37a`, amber `#d99f4e`, danger `#a82a1f`, lamps `#ff5a43` / `#fb4635`, lamp off `#2c2f33` |
| Ink on aluminum | `TEXT_PRIMARY #23272c`, `TEXT_SECONDARY #2f353c`, `TEXT_MUTED #3a4047`, label ink `#3e444c` |
| Legacy kit tokens | The old bevel/gradient/strip tokens remain in `tokens.rs` for kit compatibility; the UI no longer paints bevel bands, diagonal card gradients or the OLED colour strip. |

**Accent budget:** one accent — record red `#fa4635`: the record lamp/dot, the active nav bar,
the single record-red primary key per view/deck, focus rings, and the ON-state of nothing else
(toggles are monochrome). No other multi-colour elements remain; the OLED colour strip is retired.

**Alpha note (egui 0.31):** `with_alpha` computes sRGB-premultiplied colors (egui blends in gamma
space). Never hard-code linear-premultiplied colors in widgets.

### 2.2 Radius scale & nested rounding

| Token | px | Use |
| --- | --- | --- |
| `RADIUS_XS` | 4 | keycaps, micro tags, index badges |
| `RADIUS_SM` | 8 | controls: keys, chips, wells, nav plates, inputs, thumbs |
| `RADIUS_MD` | 14 | selected cards, popovers |
| `RADIUS_LG` | 24 | cards, rail slab, modals, palette, toast |
| `RADIUS_XL` / `2XL` / `3XL` | 45 / 74 / 86 | OLED glass / housing / bar outer left corners at reference scale |
| bar right end | 108 | right corners, concentric with screen r 74 |

**Nested rounding:** `inner_radius = max(RADIUS_XS, outer_radius − inset)`.

### 2.3 Spacing & shell metrics

`S2, S4, S6, S8, S12, S16, S20, S24, S32, S40`. Page padding 28 sides / 16 top / **0 bottom** —
the main ScrollArea runs to the bottom edge of the window (no cut-off bottom strip; each pane
still ends its scroll content with 24 px breathing room). Rail panel 252 wide, slab inset 16
(contained shadow fades before the window edge); card padding 16; row gap 12; section gap 24;
custom title bar 40 high.

### 2.4 Typography & icons (chosen system)

| Role | Face | Notes |
| --- | --- | --- |
| **Brand wordmark** | Space Grotesk Bold, uppercase, solid ink (`title::paint_title`) | `BERLIVO` fitted to its rect. Used on rail, in-app hero bar, About, onboarding, title bar wordmark. No outline/vector-path lettering remains. |
| **Body / headings** | Space Grotesk Regular (400) and Bold (700), Space Grotesk Medium (500) for labels | 24 page title, 17–20 card/header titles, 13.5–14 body, 12.5 secondary, 11.5 hints. |
| **Uppercase labels** | Space Grotesk Medium uppercase, tracking +8% (`label_font`, `engraved_label`) | Field labels 10, hardware keys 10–14, chips 10, group captions 9–10, dial numerals. |
| **Readouts / metadata** | Space Mono Regular + Bold (dotted zero) | OLED readouts, timers, captions, keycaps, metadata. |
| **Icons** | Lucide 24×24 line icons (ISC), `icons.rs` | SVG sources in `apps/berlivo-app/assets/icons/lucide/` + `LICENSE`; parsed once into flattened vector polylines, stroked at ~2.15/24 grid units. `Icon::Record` is a solid record dot. |

Embedded font files: `apps/berlivo-app/assets/fonts/` — `SpaceGrotesk-Regular.ttf`,
`SpaceGrotesk-Medium.ttf`, `SpaceGrotesk-Bold.ttf`, `SpaceMono-Regular.ttf`,
`SpaceMono-Bold.ttf`, plus `OFL-SpaceGrotesk.txt` and `OFL-SpaceMono.txt` (SIL OFL 1.1). egui's
bundled faces remain as glyph fallbacks.

---

## 3. Foundation materials (`berlivo-hardware`: `materials.rs`, `paint.rs`)

- **Studio backdrop (`studio_background`)**: horizontal `#c5c8cb → #cfd1d4 → #d2d4d7`, subtle top
  wash, bottom 5.5% shade, bottom-left vignette, top-right glint. Painted per panel and clipped so
  rail and page join seamlessly.
- **Flat aluminum card (`module_panel_shapes`)**: solid `SURFACE_CARD` fill + tiled procedural
  grain (opaque white/dark speckles tinted by vertex alpha, 128 px tile) + one 1px inside hairline
  `rgba(#2f353c, 0.15)`. No gradient, no bevel bands, no cast shadow. `floating_panel_shapes` adds
  the feathered floating shadow (peak 0.060, spread 18 px, outer alpha 0) over `SURFACE_FLOATING`.
  `rail_panel_shapes` uses a contained shadow (peak 0.060, spread 8 px, offset (-0.4, 2.2)).
- **Flat well (`well_shapes`)**: solid `SURFACE_WELL` (+ grain when painted with a Context) +
  1px hairline (17% normal, 30% hover); focus = 1.6 px record-red border. No inner shadows,
  gradients or bounce highlights.
- **Seams (`seam_h` / `seam_v`)**: single 1px flat hairline `rgba(#2f353c, 0.13)` (no embossed
  dark+light pair).
- **Flat graphite keys (`graphite_key_cap`, `materials::key_reflections`)** and record-red keys
  (`key.rs`): solid fill (hover lighter, pressed darker) + grain + a soft right-side light
  reflection band + one dark 1px border. `key_reflections` is a gentle sheen toward the right
  edge (max alpha ~0.12–0.17 on graphite, ~0.15–0.20 on record red); no bevel rings, bottom lips
  or contact shadows. Focus uses a 1px inner cream ring.
- **Fader / trim knob / lamps**: INPUT SENSITIVITY is a vertical fader (silver capsule track,
  dark slot, graphite thumb with grip lines, major/minor tick ladders both sides and numeric
  labels from `FaderConfig`). The small TONE VOLUME control keeps the matte dark trim knob with
  knurled ring. Brass audio jacks and tiny LED dots stay as reference hardware objects.
- **Reusable component library**: the whole hardware kit lives in the workspace crate
  `crates/berlivo-hardware` (`berlivo-hardware`) and is re-exported by the app as
  `app::hardware`. Components are parameterised: `FaderConfig` (height, track width, thumb
  height, min/max, step, major/minor ticks, labels, suffix), `ToggleConfig` (width, height,
  inset), `SegmentedConfig` (width, height, font size, binary toggle), plus rect-driven
  `bar`/`oled`/`eyelet`/`key`/`knob`/`slider`. See `crates/berlivo-hardware/README.md`.
- **Procedural grain**: 128×128 texture generated once per egui context and cached. No raster
  assets ship in the repo.

---

## 4. Components

| Component | Module | Notes |
| --- | --- | --- |
| **Clean bar** | `berlivo-hardware::bar` | Symmetric slab: two mirrored brass audio jacks, centered OLED, no wordmark. `bar::paint` (in-page hero) and `bar::paint_hud` (floating HUD) differ only in shadow strength. Body aspect 5.556:1 (`body_size` / `hud_body_size`); `shadow_extents(height)` reports reserved shadow reach. One soft cast shadow is a single rounded-box SDF field (no separate band/cavity/drop). No control slots. Right rim uses one soft satin sheen; no hard white specular line or corner arc. |
| **OLED** | `hardware/oled.rs` | 48-bar waveform + glow, centre line, record/off/busy lamp, Space Mono readout, soft diagonal gloss wash (11% plateau). Reflection is one quiet rim highlight on the glass's lit right corners (top 42%, bottom 20%); no bright arcs on the outer housing. Without the retired colour strip the waveform and centre line span the full glass width (up to 28·k pitch, 38·k right margin). `paint_mini_glass` + `paint_wave_bars` for mini meters; `paint_glass_readout` for the rail route plate. |
| **Brass audio jacks** | `berlivo-hardware::eyelet` | 120-unit kit geometry scaled by `outer_radius / 52`; painted on both bar caps and as the rail route mark. |
| **Indicator lamp** | `hardware/lamp.rs` | Lit: small radial halo + core; unlit: matte lens. Inline status chips use a flat solid 3px dot. |
| **Keys / buttons** | `hardware/key.rs`, `common::button` | Flat Graphite / Record / Danger keys; `primary_button`, `secondary_button`, `danger_button`, `ghost_button` (quiet flat wash). |
| **Chips** | `common::hardware_chip` | Selected = flat graphite pill; unselected = flat well plate. |
| **Toggles** | `berlivo-hardware::toggle` (`theme::toggle` wrapper) | Flat monochrome capsule: OFF = well track + graphite thumb; ON = graphite track + light aluminum thumb; `ToggleConfig` sets width/height/thumb inset. Click or Space/Enter flips. |
| **Segmented selector** | `berlivo-hardware::segmented` (`theme::segmented` wrapper) | Flat well track with the selected segment as a flat graphite pill. Two-option controls read as a toggle: clicking anywhere, including the active half, switches to the other option (`binary_toggle` can disable this). |
| **Sliders** | `berlivo-hardware::slider` | Horizontal settings slider: flat recessed capsule track + thin centre line + flat graphite pill thumb; drag / click / arrows / Home/End. Vertical deck slider retains the kit groove/thumb. |
| **Fader (INPUT SENSITIVITY)** | `berlivo-hardware::fader` | `fader::vertical(ui, &mut value, &FaderConfig)`; fully adjustable height, track width, thumb height, range, step, major/minor ticks, numeric labels and suffix. Silver capsule, dark recessed slot, graphite thumb with grip lines, ticks both sides. Drag/click + arrows/PageUp/PageDown/Home/End. |
| **Large rotary knob (library)** | `berlivo-hardware::knob` | `knob::large(ui, &mut value, diameter, show_dial)` remains available in the library: matte aluminum disc + grain, raised ridge aligned to the 1..40 dial, ticks and numerals. Not used on the Dictate deck anymore. |
| **Trim knob** | `berlivo-hardware::knob` | `knob::trim(ui, &mut value, radius)`; matte dark cap, knurl band, pointer and dot ring (TONE VOLUME). |
| **Keycap** | `theme::keycap` | Flat graphite chip with Space Mono legend. |
| **Panels / seams** | `hardware/panel.rs`, `common::card` | Flat shadowless aluminum cards radius 24, padding 16; single-line seams. |
| **Icons** | `icons.rs` | Lucide SVG files parsed at first use and cached. Pane mapping: mic, rotate-ccw-clock, book-open, sliders-horizontal, users, camera, cpu, flask-conical, settings, info; actions: copy, trash, chevron-down, arrow-up, arrow-down, refresh-cw; record dot. |

### Control states

- hover: lighter flat fill / darker hairline (no layout shift);
- pressed: darker flat fill, keys translate 1 px down;
- focus: 1px inner cream ring on graphite keys, record-red hairline on light wells;
- disabled: matte well veil + 45% label, no glow.

---

## 5. The floating recording HUD

`views/hud.rs` presents the clean bar with real per-pixel desktop transparency, including the
feathered `#050607` cast shadow, floating over any app.

**Symmetric, wordmark-free bar.** The bar (both the floating HUD and the in-app hero bar) drops
the logotype bay: slab = left jack cap + centered OLED + right jack cap, mirrored exactly
(`BAR_BODY_W = 2341.5` reference units, aspect 5.556:1). Default HUD surface **480×150** logical
points with body **400.1×72** at `(40, 32)`; classic compact surface **352×112** with body
**288.9×52** at `(32, 24)`. One shadow is painted for the whole slab as a single rounded-box SDF
field: a wide Gaussian-like bell falloff (blur `170s`, offset `(-6s, +16s)`, normalised to 0 at
the feather limit), peak alpha `0.44 × strength` (effective peak ≈0.13 hero / ≈0.19 HUD).
Strength: HUD 0.44 (softened from 0.54), in-app hero bar 0.30 (softened from 0.46). Margins contain
the full shadow extents, so the feather fades to alpha 0 on all four bitmap edges (verified via
`BERLIVO_HUD_DUMP=1`: 720×225 px, edge alpha 0, non-zero bbox `(16,10)-(701,203)`, max shadow
alpha 49/255 ≈ 0.19). The colour strip is not drawn on any bar.

**Same-frame compositing — no readback latency.**

1. On every root frame while the HUD is live, `views/hud_soft.rs` (`SoftHud`) paints the bar in a
   private `egui::Context` (embedded fonts installed), tessellates it and rasterises the meshes
   on the CPU into a premultiplied sRGB RGBA bitmap at `round(size × ppp)` physical pixels. The
   rasteriser mirrors `egui_glow`: gamma-space vertex × texture multiply, premultiplied alpha
   (`rgb = src + dst·(1−srcA)`, `a = srcA·(1−dstA) + dstA`), linear texture filtering with
   clamp/repeat wrap, pixel-rounded scissors and a half-open fill rule. The context, font atlas
   and grain texture stay warm between recordings.
2. The bitmap is uploaded in the same call via `UpdateLayeredWindow` to a layered popup
   (`WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, 32bpp DIB, `ULW_ALPHA`). No off-screen
   viewport, no screenshot readback pass: state and timer changes appear in the frame that
   produced them.
3. Position: centred on the primary work area; top `work.top + 2·ppp` or bottom
   `work.bottom − surface − 6·ppp`.
4. While inactive (`!busy && !settling`) the window is hidden (`views::hud::hide`); the renderer
   stays warm.

Content: OLED readout `MM:SS` (`H:MM:SS` from one hour) in Space Mono, record dot pulsing at
1.6 s while recording, off-white busy dot + shimmering bars while transcribing, solid red dot +
reference silhouette on Done, off lens + silhouette on Idle; waveform + centre line span the glass
(no colour strip).

The HUD is a **pure display bar**: no buttons, icons, knobs or sliders. It appears with
`SW_SHOWNOACTIVATE` so it never steals focus; clicking the bar focuses it, and while focused
Enter/Space finish a recording and Esc cancels (WndProc posts `AppCommand::Hud(Stop | Cancel)`).
Global shortcuts and the Dictate deck keys work everywhere else. Verified end-to-end in a real
recording: Start dictation → HUD Recording with running timer over another window → click HUD bar
(foreground = `Berlivo HUD`) → Enter/Space stop → Processing/Done → hidden after settle.

Developer preview: `BERLIVO_HUD_PREVIEW=rec|proc|done|idle` plus optional `classic` / `bottom`
tokens joined with `-`.

---

## 6. Shell and views

- **Desktop identity + tray mode**: release `berlivo-app.exe` and `berlivo-setup.exe` embed the
  multi-size acoustic-mark icon (`apps/berlivo-app/assets/berlivo.ico`) and Win32 version
  metadata; both are GUI-subsystem executables (no console window on launch). Closing to the
  tray or launching hidden parks the main window off-screen as a `WS_EX_TOOLWINDOW` (no
  taskbar/Alt-Tab button) while keeping it shown to winit so tray menu actions, shortcuts and
  local API commands wake egui immediately; the HUD still appears over the desktop while
  recording. Tray left click restores the window.
- **Frameless window + custom title bar**: main window undecorated
  (`ViewportBuilder::with_decorations(false)`), default **1200×760** outer = 40 px title bar +
  1200×720 content (minimum 1000×640). Title bar: three-bar acoustic mark with record-red centre,
  `Berlivo` wordmark, mono `CLOUD VOICE HARNESS` tagline, drag region (`StartDrag`; double-click
  toggles maximize), minimize / maximize-restore / close controls (hover plate, accent-red close,
  hide-to-tray flow), 2 px seam below, 1 px window border when not maximized; DWM rounded corners
  via `platform::round_window_corners`.
- **Backdrop**: quiet studio gradient; **rail**: flat bead-blasted slab inset 16 px in the 252 px
  rail panel (radius 24) with a contained soft shadow; solid Space Grotesk `BERLIVO` wordmark +
  tracked Space Mono tagline; mini OLED route plate + keycap; nav sections `WORKSPACE` /
  `CONFIGURE`; selected item = flat well plate + crisp record-red indicator bar + bold label;
  Lucide pane icons; version/word count at the bottom.
- **Header**: 24 px bold page title + 12 px secondary subtitle; the global READY status plate is
  removed — only the optional ghost `Update available` action sits on the right; single-line
  seam below. (Live engine state remains in the Dictate deck header and HUD.)
- **Main scrolling area**: fills to the bottom edge of the window (bottom page margin 0); panes
  keep 24 px bottom spacing inside their scroll content.
- **Dictate (control deck)**: aluminum card with two columns (≥ 840 px) separated by a vertical
  seam. Left: deck header (state lamp + state + provider/model), headline + subline, **symmetric
  clean Berlivo bar** (two jacks, centered OLED, no wordmark, no colour strip), transport keys,
  OUTPUT segmented switch (two-option switch: clicking either half toggles Clean/RAW), shortcut
  keycap legend, trim `TONE VOLUME` knob, live-words OLED well. Right: route primary, vertical
  `INPUT SENSITIVITY` fader + tick ladder + numeric readout, fallback chain, language selector,
  smart code-switching toggle, vocabulary note. Below: call banner, stats strip, scratchpad card,
  recent dictations, last transcript card.
- **History / Vocabulary / Modes / Meetings / Capture / Models / Labs / Settings / About**:
  flat aluminum cards, flat wells, single-line seams, flat graphite keys/toggles/segmented
  switches, Lucide icons, record-red only for the single primary action (and selected model
  hairline / focus). Vocabulary rows use a fixed three-column grid (term | misheard spellings |
  remove action) with a boxless ghost trash icon in a fixed right column; hovering reveals a
  quiet well. Rule: primary actions stay filled/record-red, secondary outlined, while repetitive
  row-level actions are plain/ghost (Maersk/Carbon/ICS guidance: repetitive table-row actions
  stay low-emphasis, with one primary per action group).
- **Rail brand lockup**: the `BERLIVO` wordmark and `CLOUD VOICE HARNESS` tagline share the same
  left edge (wordmark painted flush with `title::paint_title_at`, no fixed-width centering box).
- **Overlays**: command palette and onboarding are flat floating aluminum cards (radius 24) with
  soft feathered shadows over a dark scrim. Onboarding header shows the solid wordmark + title +
  step counter; step 0 uses a strict grid: fixed 28 px number column (`01` in Space Mono Bold,
  muted), 16 px gap, 14 px bold title + 12.5 px copy column; 20 px between rows.
- **Toast**: flat aluminum card, radius 14, bottom-right.

---

## 7. Accessibility and contrast

- Text on card `#d7d9db`: `TEXT_PRIMARY` ≥ 10:1, `TEXT_SECONDARY` ≥ 7:1, muted labels ≥ 4.5:1.
- OLED readout ink on glass ≥ 12:1. Graphite key label on `#34383d` ≥ 7:1. Dark ink on record-red
  ≥ 4.5:1 (white on `#fa4635` is banned).
- Focus is always visible (cream inner ring on graphite keys, record-red border on light wells).
- Disabled controls remain legible (well veil + 45% label), never color-only.
- Controls keep accessible `WidgetInfo`; icons are paired with labels or tooltips.

---

## 8. Module map (Rust)

```
apps/berlivo-app/
  assets/
    fonts/          // Space Grotesk Regular/Medium/Bold, Space Mono Regular/Bold + OFL licences
    icons/lucide/   // Lucide SVGs (ISC) + LICENSE
  src/
    main.rs         // frameless viewport, default 1200x760, icon
    platform.rs     // layered HUD upload/key dispatch, rounded corners, DWM, clipboard, tones...
    src/app/
      icons.rs      // Lucide SVG parser + cached vector paths; Icon enum, pane_icon
      theme.rs      // app facade over berlivo-hardware + app-specific controls (icon_button, keycap)
      app.rs        // app state, commands, HUD model; re-exports berlivo_hardware as hardware
      views/
        shell.rs        // studio backdrop, custom title bar, rail, header, palette, onboarding, toast
        hud.rs          // symmetric HUD model/geometry + upload
        hud_soft.rs     // same-frame CPU rasteriser for the HUD
        common.rs       // card, flat buttons, ghost icon buttons, chips, fields, progress, mini meter
        dictate.rs      // control deck (symmetric bar, OUTPUT switch, INPUT SENSITIVITY fader)
        *.rs            // History, Vocabulary, Modes, Meetings, Capture, Models, Labs, Settings, About
crates/berlivo-hardware/   // reusable egui component library (workspace crate, README inside)
  src/
    tokens.rs       // flat surface + graphite/record key tokens, radii, spacing, symmetric bar metrics
    paint.rs        // gradients, clipping, radial/ring meshes, arcs, grain texture
    materials.rs    // studio backdrop, flat cards, flat wells, single-line seams, flat keys
    typography.rs   // embedded Space Grotesk + Space Mono, label/mono helpers, brand face
    title.rs        // solid BERLIVO wordmark in Space Grotesk Bold (paint_title_at flush helper)
    eyelet.rs       // brass audio jack / eyelet
    lamp.rs         // indicator lamp
    oled.rs         // OLED shell, gloss, clean reflection, bar content (no strip), mini meters
    bar.rs          // symmetric clean bar + single soft whole-shape shadow (SDF field)
    key.rs          // flat graphite / record-red / danger keys
    knob.rs         // large matte aluminum knob + dial, matte dark trim knob
    fader.rs        // adjustable vertical fader (FaderConfig + vertical)
    slider.rs       // flat horizontal settings slider (+ vertical kit slider)
    toggle.rs       // adjustable flat capsule toggle (ToggleConfig + toggle)
    segmented.rs    // adjustable segmented selector / binary toggle (SegmentedConfig)
    panel.rs        // panel & well helpers, seams
crates/berlivo-core/       // updates.rs: API check + Atom-feed/rate-limit fallback
```

No new external crates; the only workspace change is the internal `berlivo-hardware` library
crate added to `Cargo.toml` / `Cargo.lock`. No raster assets and no `include_bytes!()` images.
Fonts (SIL OFL 1.1) and Lucide SVG icons (ISC) are embedded as text / font bytes with their
licence files.

---

## 9. Verification checklist

- [x] Clean bar surfaces (HUD, hero) show only the allowed set — zero buttons/icons/knobs/sliders
      and zero wordmark; two mirrored brass audio jacks; centered OLED; colour strip removed
      everywhere; waveform + centre line use the full glass width.
- [x] Floating HUD is symmetric (400.1×72 default / 288.9×52 classic body); one soft whole-shape
      shadow (single rounded-box SDF, no corner cavity/band seams) with alpha 0 on all four
      bitmap borders (verified via `BERLIVO_HUD_DUMP`: 720×225, edges 0, bbox 16..702 × 9..203).
- [x] INPUT SENSITIVITY uses the adjustable vertical fader (height 168, track 34, thumb 54,
      0–100% step 1%, 5 major ticks × 4 minor, numeric labels); OUTPUT Clean/RAW toggles when
      either half is clicked; About update check falls back to the Atom release feed when the
      GitHub API returns 403 rate-limit; vocabulary rows align ghost remove actions in a fixed
      right column; rail wordmark/tagline share a left edge.
- [x] Light reflection cleaned: bar right rim uses one soft satin sheen (no white specular line
      or corner arc); OLED keeps the soft gloss wash (11%) plus one quiet glass rim highlight;
      keys/pills/thumbs carry only a soft right-side sheen.
- [x] Flat modern-minimal foundation: cards, tabs, wells and buttons use solid tone + grain +
      one hairline; no bevel bands, diagonal card gradients, inner shadows or contact shadows on
      in-window surfaces. Shadows exist only on the hero bar display, HUD, palette, onboarding
      modal, toast and the contained rail slab.
- [x] Embedded type system: Space Grotesk (Regular/Medium/Bold) + Space Mono (Regular/Bold),
      OFL licence files included; solid Space Grotesk Bold `BERLIVO` wordmark replaces the old
      outline path; labels uppercase tracked; readouts Space Mono dotted-zero.
- [x] Icons replaced with Lucide (ISC), SVG sources + LICENSE in assets, parsed into vector
      strokes; all 10 panes + action icons verified visually.
- [x] Header READY status plate removed; live state remains in the deck header/HUD.
- [x] Main ScrollArea reaches the bottom edge of the window (page bottom margin 0).
- [x] Onboarding step layout uses a fixed number column and aligned title/body grid (text
      placement fixed).
- [x] HUD lifecycle verified in a real recording: Recording → click HUD bar to focus → Enter/Space
      stop → Processing/Done → hidden; focus returns to previous window.
- [x] Frameless main window with custom 40 px title bar: drag, minimize, maximize/restore and
      close-to-tray verified; DWM rounded corners applied; maximize fills the work area.
- [x] Every view screenshot refreshed (1200×760 incl. title bar) and lower sections of Settings,
      Models, Dictate, Labs, Modes, Meetings, About audited after the redesign.
- [x] `cargo fmt --all -- --check`, `cargo test --workspace`, `cargo clippy --workspace
      --all-targets -- -D warnings` and `cargo build --release -p berlivo-app` pass.

## 10. Developer preview hooks (visual QA only)

- `BERLIVO_START_PANE=dictate|history|vocabulary|modes|meetings|capture|models|labs|settings|about`
- `BERLIVO_SKIP_ONBOARDING=1` / unset to view onboarding
- `BERLIVO_OPEN_PALETTE=meet` / `1` opens the command palette with an optional query
- `BERLIVO_HUD_PREVIEW=rec|proc|done|idle` renders the clean bar HUD without recording; combine
  with `classic` and/or `bottom` tokens (e.g. `classic-rec`, `bottom-proc`)
- `BERLIVO_HUD_DUMP=1` saves the first rasterised HUD bitmap (premultiplied RGBA PNG, shadow +
  transparency) to `%TEMP%\berlivo-hud-dump.png` for pixel inspection
- `BERLIVO_HOME=<dir>` relocates settings/history for seeded screenshots

## 11. Post-0.5.1 readiness notes (no visual redesign)

- **Tray**: the 32 px tray icon keeps the aluminum tile + acoustic bars; while dictating or
  recording a meeting a record-red badge ringed in tile aluminum sits in the bottom-right corner.
  Tooltip and popup labels follow engine state; the popup itself keeps the native Windows menu
  (Show Berlivo / Start·Stop dictation / Paste last dictation / Quit Berlivo). Left click restores
  the window, right click opens the popup. Onboarding step 2 mentions tray behavior.
- **Window chrome**: frameless 40 px title bar unchanged; its three controls now expose
  AccessKit names (`Minimize window`, `Maximize window`/`Restore window`, `Close window`). Window
  placement persists across launches (clamped to visible work area).
- **Accessibility roles/names** (AccessKit enabled): custom hardware buttons and icon buttons
  report `Button`, toggles report `CheckBox` with the setting title, the INPUT SENSITIVITY fader
  and TONE VOLUME rotary trim report `Slider` (fader exposes 0–100 numeric value), and segmented
  selectors report `Button` with `"option / option — selected …"`. Focus rings stay as designed;
  keyboard Space/Enter activates focused clickable controls and arrow keys change a focused
  segmented control.
- **About → Diagnostics**: new flat section below Activity with two secondary keys
  (`Copy diagnostics`, `Save support bundle`) and a one-line status message; prose follows the
  same measure and typography as neighbouring sections.
- **Shadow hierarchy**: the in-page hero bar (Dictate deck) uses a soft contact shadow
  (`HERO_SHADOW_STRENGTH = 0.30`, effective peak alpha ≈0.13 over the light studio panels) and
  the floating desktop HUD is slightly deeper (`HUD_SHADOW_STRENGTH = 0.44`, ≈0.19, softened from
  0.54 after compositing the HUD bitmap over white/light/dark/photo-like backgrounds showed a dense
  dark halo around the slab) so neither reads as a heavy halo; SDF shape, blur `170s`, offset
  `(-6s, +16s)` and reserved extents are identical. The rail slab and floating overlays
  (palette/onboarding/toast) keep their light feathered stack shadows (peak 0.060).
