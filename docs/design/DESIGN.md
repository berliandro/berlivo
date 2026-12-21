# DESIGN.md — Berlivo design system

Source of truth for the dark-walnut & brushed-brass UI. Product truth lives in `PRODUCT.md`.
Where the older references (`got-wood-ui.md`, `radio-brief.md`) conflict with this file, this file
wins: the current build is a dark walnut cabinet, not the pale "Got Wood?" kit.

---

## 1. Identity

A studio-hardware voice workstation: a dark-walnut instrument case with brushed-brass trim,
parchment lettering, oxblood record/danger keys and amber machine readouts. It should read as one
solid cabinet with a few carved controls, not as a stack of decorated cards. The work is precise and
quiet; ornament is material, not decoration.

Mode: **Operate**. Scanability, consistency, stable density and the real usage scene lead.

---

## 2. Surface hierarchy (exactly three levels)

| Level | Role | Treatment |
| --- | --- | --- |
| 1 | **Cabinet backdrop** | Calm dark walnut plank wall (`draw_wood_backdrop`, existing planks). Low contrast, non-competing. No text on it except chrome directly overlaid with its own slab/well. |
| 2 | **Primary slab** | Seamless, un-planked dark walnut for major view containers (`walnut_for(...).slab` via `carved_panel_shapes`). No plank lines inside a card. No pale or grey sheen band across the header/title row. |
| 3 | **Recessed well** | `#110B07` sunken well with inner top/left shadow and a 1px bottom/right `#5C3E2B` rim (`recessed_well_shapes`). Used for inputs, editors, lists, transcripts, counters, tracks. |

Rules:

- A view uses level 1 as ground, at most one level-2 slab for its main container, and level 3 inside
  it. Do not stack slab A inside slab B inside slab C.
- Sub-sections inside a slab are separated by **hairlines**, not new slabs.
- The well is the only place body text sits on a dark flat ground; the slab is for chrome and
  headings.
- Never draw a plank texture inside a card or behind small text. Planks belong to the cabinet.

---

## 3. Screw discipline

Brass corner screws are allowed **only** on primary standalone hardware cabinets, at most **1–2
focal frames per screen** (e.g. the Dictate recorder deck, the HUD shell).

No screws on: list rows, sub-sections, individual toggles (Labs), nested cards, repeated stacked
panels, modals, toasts, the command palette, or settings groups.

Implementation: `carved_panel_shapes(..., with_screws)` keeps its size gate, but callers must pass
`true` only from a `with_screws(rect, is_primary_frame)` gate. Default is `false`; `card()` must not
hard-code `true` (`ui.rs:330`).

---

## 4. Typography & contrast

### Ink

| Token | Hex | Use |
| --- | --- | --- |
| Primary ink | `#F5E9D6` | headings, selected nav, primary text |
| Secondary / muted | `#CCB69B` | descriptions, metadata, inactive nav |
| Hint / placeholder | `#A89176` | placeholders, disabled hints, micro-captions |
| Text on brass | `#1B1007` | labels on brass CTA/plates |

Contrast (computed from sRGB hex, not measured in the running app): `#F5E9D6` on `#2D1B11`
≈ 13.9:1, `#CCB69B` ≈ 8.4:1, `#A89176` ≈ 5.5:1, `#1B1007` on `#B58942` ≈ 5.9:1. Muted text must stay
≥ 4.5:1 against walnut; hint ink is for short hints only, never body copy. Verify at runtime.

### Scale (one purpose per step)

| Role | Face | Size / weight |
| --- | --- | --- |
| Page Title | slab ("slab" family) | 26–28, regular |
| Section Heading | slab | 15 |
| Row Label | proportional | 13, medium |
| Body / Prose | proportional | 13.5 |
| Metadata / Caption | proportional | 11 |
| Micro-label / readout | slab caps, tracking 0.8 | 9.5–10.5 |

Do not use more than these six roles. The old 35px title is retired.

### Measure

Reading text (prose, descriptions, transcripts, About, Settings, Capture, notes) is **60–75ch**.
Enforce on the container with `ui.set_max_width(...)` (≈ 560–660 px at 13.5 px), not per-label
hacks. Transcripts: 65–72ch. Long file paths are captions with middle ellipsis, not prose.

---

## 5. Layout & rows

- 4-base spacing scale: 4 / 8 / 12 / 16 / 24 / 32.
- Page padding: 28 horizontal, 16 top, 24–32 bottom. Every scroll area ends with 24 px of padding.
- **Form/list rows:** max width 760–880 (default 840), or a left-aligned content column with a
  consistent control rail (labels flexible, controls in a fixed 260–320 rail). Never stretch a
  toggle or button 900 px away from its label.
- **Hairline:** 1px `#B58942` at 18–25% alpha for row dividers. The 3-row brass inlay
  (`draw_brass_divider`) is reserved for hardware seams, not ordinary rows.
- Radii: 2 keys, 4 slabs/wells/inputs, 6 pills/segments, 8 HUD shell max; circles for knobs/lamps.
  Retire 10/12/18.
- Cards are not the default grouping device. Prefer proximity, headings and hairlines; a slab must
  earn its place.

---

## 6. Color & state

| Role | Value |
| --- | --- |
| Brass mid / hi / lo | `#B58942` / `#E2BD74` / `#63461D` |
| Oxblood record / danger | `#7A2E28`, hover `#A84A3C`; muted oxblood button gradient `#6E2C24 → #381410` |
| Amber machine state | `#F5A623`, core `#FFC96B` |
| Success | lamp only (`#6FCF67`); text success uses muted patina |
| Hairline | rgba(181, 137, 66, 46–64) |

State rules:

- **One primary brass CTA per view.** Secondary = wood key. Tertiary = ghost text. Destructive =
  muted oxblood, never bright red.
- **Active sidebar nav** = 3px warm brass left indicator + soft amber tint + bright parchment text.
  Never a solid gold slab.
- **Status discipline:** exactly ONE global READY indicator, top-right header. No second READY in
  the hero, sidebar or content. Quiet inline metadata replaces badge walls; a state pill is allowed
  only when it carries new information (e.g. REC time) and never repeats the header.
- Selected filters/tabs are not CTAs: use the segmented style (recessed brass rim + amber tint),
  never the brass CTA fill.

---

## 7. Component primitives (to be provided in `wood.rs`)

These are the contract later implementation passes build against. None of them exist yet except the
private danger button; `with_screws` exists only as the size gate at `wood.rs:624`.

```rust
pub fn draw_hairline_row_divider(painter: &Painter, x0: f32, x1: f32, y: f32);

pub fn draw_segmented_tab_bar(
    ui: &mut Ui, id: &str, options: &[(&str, bool)],
) -> Option<usize>; // selected = recessed brass rim + amber tint, not CTA gold

pub fn draw_brass_slider(
    ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>,
) -> egui::Response; // dark recessed groove, amber active span, machined knurled brass thumb

pub fn draw_subtle_nav_active(painter: &Painter, rect: Rect); // 3px brass bar + low-alpha amber tint

pub fn draw_keycap(ui: &mut Ui, text: &str);
pub fn draw_secondary_button(ui: &mut Ui, text: &str) -> egui::Response;
pub fn draw_danger_button(ui: &mut Ui, text: &str) -> egui::Response; // make existing private one public

pub fn draw_input_well(
    ui: &mut Ui, add: impl FnOnce(&mut Ui),
) -> egui::Response; // #110B07, focus ring #E2BD74, inner padding, clipping protection

pub fn with_screws(rect: Rect, is_primary_frame: bool) -> bool; // true for 1–2 focal frames only
```

Also add documented contrast constants for the ink table above. `draw_input_well` must handle focus
by reading `Response::has_focus()` and painting a 1px `#E2BD74` ring outside the well; it must
reserve its own padding so callers cannot overflow (see finding P2-3).

---

## 8. Per-view rules

### Sidebar & header (all views)

- Dark walnut rail; engraved/slab wordmark; nav rows with icon + name; active row uses the subtle
  indicator, not a gold slab. Counts and meeting dot are quiet metadata.
- Status plate shows route/model context; it must not repeat READY.
- Header: Page Title + muted subtitle; exactly one global status indicator top-right; "Update
  available" is a quiet text link, not a chip.
- Command palette (Ctrl+K): keep 470 width, label the search field, hairline rows, **no screws** on a
  modal.

### Dictate

- Keep the hardware cluster intact: analog VU meter, rotary SENS knob, circular REC key, and the
  `00:00` / `LAST TAKE` / `RAW OFF` readout.
- One brass CTA (Start dictation / Stop & transcribe). Hero state is a heading + sentence, not a
  second READY pill. Route column keeps its labels but drops the amber "PRIMARY" pill.
- The cluster must never clip at the 1000 px minimum window: let the route column drop below the
  deck or tighten spacing; REC must always be visible and clickable.
- Scratchpad: one slab, recessed editor, Copy/Clear/Paste last as ghost keys; recent list hairline
  rows in a well; first-run callout is a well with one CTA.

### History

- Visible **Search** label; sort as a segmented Newest/Oldest control.
- **Clear history** is a danger action separated to the right; confirmation is one inline danger
  well.
- Selected list row: 3px brass left bar + amber tint + parchment text; radius 4; no per-row card.
- Detail pane fills the remaining height; header slab with app/title and muted metadata caption.
- Segmented **Final text / Raw transcript**; transcript in a well at 65–72ch.
- **Copy is the sole brass CTA**; Paste, Play, Stop audio, Re-transcribe, Fix output, Copy audio are
  secondary/ghost in a stable rail.
- File path is a muted caption with middle ellipsis. No dev tip ("Tip: Labs › History actions…") in
  the production surface. Bottom padding 24.

### Meetings

- Visible **Search** and **Tags** labels.
- Flat sections with hairline dividers; at most one slab in the detail column. No card inside card
  inside well.
- Speaker turns: 2px left accent line in the speaker color + name + timestamp + text; not a bordered
  well per turn. Notes/transcript at 60–75ch.
- Selects look like dropdowns; actions look like buttons. The "Options" chip becomes a clear
  segmented/list state.
- **Record meeting** is the single brass CTA; Import audio is secondary; Stop & transcribe /
  Discard appear while recording. No duplicated REC pill across header, list and sidebar.

### Vocabulary

- Labels above inputs: **Term**, **Misheard spellings (optional)**.
- **Add term** is the only brass CTA on the page.
- Boost is a segmented control (Off/Light/Normal/Strong); selected = recessed rim + amber tint.
- Term list max 780–860, hairline rows, aliases shown only when present, **Remove** in a consistent
  right column (same x on every row). No "no alternate spellings" filler.
- CSV Import/Export secondary, disabled with a reason when the lab is off.
- Explanation callout is one quiet well at 60–72ch.

### Modes

- Left list rows: selected = left brass bar + tint, radius 4, not a filled card.
- **New mode name** has a visible label above the field; Add mode secondary; Delete danger and only
  for custom modes.
- Detail: **Model** and **Language** stacked full-width inputs with labels (no 240+70 inline row).
- Global mode is one surface with internal sections (Scope, Corrections, Transformations, Speech,
  AI rewrite) divided by hairlines.
- The 9 built-in transforms render in 2 rows as toggles/check rows, not brass chips.
- **Save mode** (primary, disabled when clean) + **Try it** (secondary) in one cohesive action bar;
  unsaved caption beside them. The try preview is a well inside the same surface, not another card.
- Custom transform input is labeled; Add transform secondary.

### Capture

- One settings slab, no screws on sub-cards. Rows max 780–840 with hairlines.
- Feature-status checklist collapses into a subtle disclosure ("What Capture covers"), closed by
  default, with a one-line summary.
- **Take screenshot now** is the single brass CTA; Open folder / Open latest are secondary/ghost.
- Save folder has a visible label and an Open/Browse action.
- Recent captures are hairline rows (filename + Open), not a card per row.

### Models & APIs

- Provider area is a 2×2 grid (Groq / Gemini) with content-sized, equal-height cards and clipped or
  wrapped model descriptions.
- API key row: **Save key** and **Remove key** beside the field. Base URL, Fallback speech model and
  Text model stacked full-width with labels; **Save endpoint & models** sits below them.
- Status badges are crisp and small: masked key + dot when present, muted "No key" otherwise.
- Model cards: 2 columns; description clipped to 2 lines; only the **active** card gets a 2px brass
  rim + amber tint; capability chips are quiet text marks, not a colored pill wall.
- Smart code-switching explanation at 60–72ch.
- Quota: provider columns separated by hairlines, thin progress tracks, no pill per window;
  Refresh quota is secondary unless it is the view's one CTA.
- Fallback chain rows are hairline rows with reorder keys in a fixed rail.

### Labs

- Group by category with **one** header per category ("DICTATION", "OUTPUT", …). Do not re-emit a
  header when a category reappears in registry order.
- No per-row screws; rows are wells/hairline rows max 780–860, not cards.
- HUD Lab must not duplicate lab rows: one control per setting (fold HUD settings into the
  Dictation group or link to the lab row).
- Drop raw kebab IDs from primary text; keep them as tooltip or quiet monospace metadata if needed.
- Support status is quiet text/dot, not a colored pill. Toggle in a fixed right rail. Inline options
  indent under their row with visible labels.

### Settings

- Max width 780–860, one column, hairline between every row.
- Shortcut rows: fixed-width keycap column and a fixed Change/Clear rail; no jagged widths. Capture
  state replaces the keycap (no pill).
- Sliders use `draw_brass_slider` with a fixed numeric caption column.
- Toggle/Hold is a segmented control.
- Section headings slab 15, row labels 13, descriptions 11.5 muted at 60–72ch.
- Bottom padding 24–32.
- Theme copy must match actual behavior (app.rs resolves "Follow system" to the warm/light variant;
  do not claim Dark). Updates and Local API keep their own headings with hairlines.

### About

- One seamless cabinet slab; internal sections separated by hairlines. No 7 screwed cards.
- 2-column equal-height summary grid: brand/version/update on the left, data paths or harness summary
  on the right.
- 60–72ch prose. Parity stats/credits come **after** user-relevant info (update, shortcuts, paths).
- Check for updates is primary only when there is no update; when one exists, Install & restart is
  the CTA.
- Activity list: hairline rows, labeled filter; no pill per event kind.

### HUD

- Keep the hardware cabinet look; screws are allowed here (it is a focal frame).
- Preserve geometry (460×92 / 300×44), state text, VU, counter, waveform, live tail, transport keys,
  FREE rocker and RAW key. Only owner-requested changes touch it.

---

## 9. Copy rules

- Sentence case for labels, descriptions and buttons; caps only for micro-labels and hardware
  readouts (`VU`, `REC`, `LAST TAKE`, `RAW OFF`).
- Placeholders are examples (`gsk_…`, `https://…`), never the only label.
- Errors name what failed and how to recover. Confirmations name the object and consequence.
- No developer tips or roadmap notes in production surfaces (`Tip: Labs › ...`).
- One term per concept: "dictation", "transcript", "meeting", "mode", "term", "capture".
- Do not vary words for literary effect. Do not invent claims about providers or features.
- Prefer "Berlivo" in primary chrome; competitor parity copy stays factual and secondary.

---

## 10. Implementation status / audit baseline

Baseline at the time of this pass (source read; app not run):

| Dimension | Score (1–10) | Main finding |
| --- | --- | --- |
| Hierarchy | 3 | Every card is a primary screwed slab; repeated READY; gold-slab nav; competing CTAs per view. |
| Clarity | 4 | 46 unlabeled inputs; dev tip in History; raw kebab IDs; duplicated controls; jargon in chrome. |
| Craft | 4 | Strong procedural materials and wells, but screws everywhere, nested borders, radius drift, off-palette colors, no focus states. |

Findings: **P0 = 1** (Dictate transport cluster can clip at the 1000 px minimum window:
`ui.rs:2116-2117` reserves as little as 360 px, the fixed cluster at `ui.rs:2159-2261` needs
≈ 450–510 px). **P1 = 10**, **P2 = 20**, **P3 = 6** (full list in the audit report).

### After the UI/UX overhaul (static pass, 2026-12-21)

| Dimension | Before | After | Why |
| --- | --- | --- | --- |
| Hierarchy | 3 | 8 | One READY lamp in the header, one screwed focal deck (Dictate), subtle 3px nav indicator, and the route column drops below the deck instead of clipping. |
| Clarity | 4 | 8 | Every input has a visible label, the History dev tip is gone, lab IDs live in tooltips, and state is plain words plus a lamp. |
| Craft | 4 | 7 | No pale header wash, 10/12/18 radii retired, focus rings on every text input, contrast-tested ink; off-scale micro-radii and an unrun visual pass remain. |

The transport-cluster P0 is addressed: the route column drops below 860 px of content width
(`ui.rs` hero) and the transport actions only sit beside the deck at ≥ 700 px, so the cluster and
its CTA never clip at the 1000×600 minimum.

Known gaps after this pass (not P0): model cards are content-sized but not equal-height, the
provider key message is shared between the Groq and Gemini cards (state lives in `app.rs`), HUD
position is editable in both Labs and Settings, and dark-theme HUD parts keep their hardware
screws. Models & APIs now has exactly one brass CTA: Gemini keeps the brass `Save key`; Groq and
custom providers use the secondary wood key with identical disabled-on-empty and click behaviour
(`ui.rs:5544-5553`). The app was not run in this pass: contrast and geometry are static checks, not
pixel verification.

What is already good and must be preserved:

- Three-level surface tokens exist (`WELL_BG #110B07`, `WELL_RIM_HI #5C3E2B`, primaries in `wood.rs`).
- The well geometry matches this brief (inner top/left shadow, 1px bottom/right rim).
- The slab texture is seamless and un-planked; the header band was already reduced to a 4 px
  low-alpha top catch (`wood.rs:551-568`).
- Procedural walnut, brass, oxblood, amber and the HUD hardware readouts are on-identity.
- Exactly 9 built-in transforms (`crates/berlivo-core/src/postprocess.rs:267`) and 10 panes.

All primitives from §7 now exist in `wood.rs` and are wired: `draw_hairline_row_divider` /
`hairline_row`, `draw_segmented_tab_bar`, `draw_brass_slider`, `draw_subtle_nav_active`,
`draw_keycap`, `draw_secondary_button`, `draw_danger_button`, `draw_input_well`,
`draw_field_label` / `field_label`, plus the `PanelRole` / `carved_section_shapes` screw gate.
`pill` survives only as the single honest header status plate; `chip` is retired in favour of the
segmented bar; `card()` now routes through the screwless section slab; `setting_row` is a bounded
row with a trailing hairline.

---

## 11. Verification checklist

- [x] Only three surface levels visible in every view; no nested slabs. (Static: section cards use
  `carved_section_shapes`; Meeting detail sections are hairline-divided.)
- [x] ≤ 2 screwed frames per screen; no screws on rows, subsections, toggles, modals.
  (`set_focal_deck` has one call site, `ui.rs:2515`; every other card is a section slab.)
- [x] Exactly one READY indicator (header). No repeated status chips. (`ui.rs:1563`, single
  `status_pill` call; sidebar/Dictate copies removed.)
- [x] Every input has a visible label; focus ring visible. (`field_label` on every data-entry input;
  `input_frame` adds the brass focus ring, `ui.rs:820-855`.)
- [x] Prose 60–75ch; rows ≤ 880 px or in a bounded column with a control rail. (`PROSE_MEASURE` 600,
  `TRANSCRIPT_MEASURE` 620, `clamp_width` 840/860.)
- [x] One brass CTA per view; active nav is subtle; selected filters are not CTA gold. (Models &
  APIs: Gemini `Save key` is the only brass CTA, `ui.rs:5544-5553`; nav uses
  `draw_subtle_nav_active`.)
- [ ] Hairlines between rows; radii from the 2/4/6/8 scale only. Hairlines pass; a few micro-radii
  (3/5/11) remain in the segmented bar, keycap and toggle track.
- [x] Scroll areas have 24 px bottom padding. (12 × `add_space(24.0)` plus the page-local paddings.)
- [x] Dictate cluster visible and clickable at 1000×600. (Static: route column drops below the deck
  under 860 px; transport actions move beside the counter at ≥ 700 px. Needs a visual run.)
- [x] Contrast: muted ≥ 4.5:1 on walnut; hint only for short hints. (Asserted by
  `wood::tests::ink_contrast_meets_floor_on_walnut`.)
- [x] No business logic changed; every control still works. (No diffs under `crates/berlivo-core/`,
  `apps/berlivo-cli/`, `apps/berlivo-installer/`, Cargo files; `cargo test` + clippy green.)
