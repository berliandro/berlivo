# Berlivo Radio Brief

## 1 · Thesis & anti-references

Berlivo is a 1950s field recorder that happens to run on Windows: a dark-oak instrument case, a brass nameplate, a smoked-glass tape door, amber VFD numbers and ivory paper labels, built by hand and carried until the corners wore pale. Every surface is a material with a job: oak is structure, brass is precision, bakelite is what your finger touches, paper is where humans wrote. The HUD is the machine's record head floating over the desktop, not a notification toast; it should feel like a physical deck you could press, with wear that follows edges and hands rather than a uniform noise filter.

- Neon SaaS dark mode: purple-blue gradients, glowing outlines, floating rounded cards, glassmorphism blur.
- "Vintage" skeuomorphism that sacrifices function: photo-real wood, stitched leather, steampunk gears, rivets everywhere.
- Terminal green, flat Material, big drop shadows, 12px+ corner radii, emoji or icon-pack glyphs.
- Uniform film grain over text (mud), animated noise, or any texture regenerated per frame.

## 2 · Palette tokens

Dark theme is primary; all values sRGB hex.

Wood / structure
- `oak-950` #0F0C08 window ground, outer shadow
- `oak-900` #17120C cabinet body
- `oak-800` #211913 faceplate frame, cards
- `oak-700` #2C2217 raised wood, sidebar
- `oak-600` #3B2C1D grain highlight
- `grain-shadow` #0B0806 grain lines
- `grain-light` #4E3823 worn pores
Brass / metal
- `brass-700` #6B5327 engraving, shadow
- `brass-500` #B08C4A trim, screws, knobs
- `brass-300` #D9BC7A specular edge
Ivory / text
- `ivory-100` #EDE4CE primary text
- `ivory-400` #B3A68B secondary text
- `ivory-600` #7E735F disabled text
Oxblood / record
- `oxblood-700` #4E1D1A key recess
- `oxblood-500` #7A2E28 REC lamp base, brand mark
- `oxblood-300` #A84A3C hover
Amber / VFD
- `amber-500` #F2A33C VFD main
- `amber-300` #FFC96B filament core
- `amber-900` #3A2408 unlit segment, glow backing
Patina / paper / signals
- `patina-500` #4E6A5C processing, success (sparingly)
- `paper-200` #E3D5B2 labels
- `paper-500` #A99B79 label shadow
- `danger-500` #B23A2C cancel key
- `danger-300` #D25540 cancel hover
- `focus-400` #F5CE7A 2px focus ring

Light theme (secondary): content swaps to `paper-200` ground / #CBB994 panels / `ink-900` #241B12 text; oak rail, brass and oxblood stay; amber text darkens to #8A5A12 for contrast.

## 3 · Typography

All faces below are installed on this Windows machine (checked in C:\Windows\Fonts); ship zero TTFs and probe at startup.
- Wordmark / brass plate: Engravers MT (`ENGR.TTF`) 20–28px, tracking 1.5. Fallback Georgia Bold.
- Section labels / pane titles: Franklin Gothic Medium (`framd.ttf`), uppercase 10–12px, tracking 0.8–1.2. Fallback Bahnschrift SemiBold.
- UI body: Bahnschrift 12–14px. Fallback Segoe UI.
- Help / long copy: Georgia 13–15px, line height 1.45. Fallback Cambria.
- Live transcript: Georgia 14px committed at 92%; Bahnschrift 13px interim at 60%, no italics (slows reading).
- Data / timecode / logs: Consolas 12–13px tabular. The 7-segment counter is drawn, never typeset.
- Handwritten margin notes: Ink Free 12px at 50%, max one per screen.
- Fallback policy: per-role chain ending in egui's Proportional/Monospace; reserve fixed widths so a missing face never reflows the HUD; never bundle or redistribute Windows fonts.

## 4 · Material formulas (egui painter)

Build every noise texture once at startup, upload as TextureHandle, tile with UV; zero per-frame noise.
- Dark oak: 256×256 tile. Value noise with anisotropic cells (8px across, 64px along grain), 2 octaves, then ring bands `sin(noise*9 + y*0.15)`; lerp `oak-900→oak-700`, grain lines `grain-shadow` at 0.5, sparse pores `grain-light` at 0.15. Draw as one textured rect.
- Worn edges: 1px inner top/left `brass-300` at 0.18; 1px outer #050403 at 0.6; 3–5 seeded corner chips as 1px ivory lines at 0.08. Radius max 4px on panels, 6px on the HUD shell.
- Grunge: 96×96 alpha noise multiplied at 0.06–0.10 on chrome only, never behind body text; 12 seeded scratches per panel, ±8° from horizontal, 1px, ivory/brass at 0.05–0.10.
- Brass plate: vertical 3-stop gradient `brass-300→brass-500→brass-700`, 1px `brass-700` bottom edge, 1px `brass-300` top; engraved text = `brass-700` glyphs offset +1y with a 0.5-alpha `brass-300` line at −1y. Screws r=3: `brass-500` disc, 1px dark slot at 30°.
- Baffle grille: dark holes r=2 on an 8px grid inside a clipped rounded rect over `oak-900`; chrome areas only, never behind text.
- VU glass: 3px radius, #1B140C at 0.92; backlight = three nested rounded rects `amber-500` at 0.10/0.08/0.06; ivory scale ticks every 6°; needle 1.5px `oxblood-500` with 1px `oak-950` shadow; glass sheen = one white polygon at 0.05.
- Bakelite key: fill #241C15, 1px top #4C3A2A, 2px bottom #0A0705, radius 2; pressed = content 1px down and bottom shadow 1px; glyph `ivory-100` at 0.9.
- 7-segment: segments as 4–6px rects/trapezoids; lit `amber-500` with a 1px `amber-300` core; unlit `amber-900` at 0.35; glow = one dilated pass at 0.08, never a real blur.
- VFD REC dot: r=3 `amber-500` plus two halo circles at 0.15/0.07.
- HUD grain: one 256×128 noise quad at 0.07 over the whole bar; that is the entire grunge budget for the HUD.

## 5 · HUD spec (hero)

460×92 logical px, radius 6, transparent window outside the shell. 6px oak frame; faceplate inset (6,6,448,80) radius 4, #171310 at 0.92, so text always sits on a calm ground. Four screws r=3 at (12,12) (448,12) (12,80) (448,80).

```
┌──────────────────────────────────────────────────────────┐
│ ○                                               ○        │
│  ┌──────────┐  ●REC 00:42  ▁▃▅▂▇▃▁▅  ┌─────┐┌─────┐     │
│  │  VU  ╱   │  ●    HOLD           │  ■  ││  ✕  │     │
│  │ ──────── │  live transcript tail…└─────┘└─────┘     │
│  └──────────┘                 [ HANDS-FREE ▭ ]           │
│ ○                                               ○        │
└──────────────────────────────────────────────────────────┘
```

Zones (x,y,w,h):
- VU: glass (14,14,96,38); pivot (62,50); scale −20…+3 dB over ±48°; label `LEVEL` 8px at (14,54).
- Counter: REC dot r=4 at (126,22); five 12×20 digits from x=136, gap 2 (ends 204); `MM:SS`, tenths tick every 100ms.
- State: 9px caps tracking 1.2 at (124,38): `REC`, `HOLD`, `FREE`, `PROC`, `MEET`, plus a 3-dot ellipsis advancing every 400ms while processing.
- Waveform: (212,20,120,18); 24 mirrored bars 3px wide, 2px gap, `amber-500` at 0.8, ivory peak caps at 0.5; ring buffer, no smoothing beyond 80ms.
- Live text: (124,56,208,17); Georgia 13px, one line, tail-visible with a leading ellipsis when it overflows (newest words matter); committed 0.92 ivory, interim 0.60; 2px oxblood caret blinks 530ms while recording.
- Transport: Stop 32×30 at (368,14), Cancel 32×30 at (404,14); glyphs ■ and ✕ at 12px. Hands-free rocker 68×14 at (368,52), label 8px, latched right with an amber dot.
- Processing bar: 2px amber line (120,86)-(340,88), indeterminate, only in `PROC`.

States:
- Recording (hold): REC dot pulses 1.2s (alpha 0.7–1.0), timer runs, needle springs critically damped, waveform live, caret blinks, shell edge `amber-500` at 0.12.
- Hands-free: rocker latched, state `FREE`, dot steady; same controls, no extra chrome.
- Processing: timer frozen, needle decays to −20dB in 250ms, waveform becomes a slow 0.3-alpha crawl, keys dim to 50% except Cancel (100%), state `PROC`, processing bar runs.
- Meeting: six 10×18 digits `HH:MM:SS`, state `MEET`, VU shows 1s RMS, live line prefixes speaker `S2:`.

Behavior & accessibility:
- Targets ≥28×28, gaps ≥5. Hover adds a 1px brass rim; press moves content down 1px; release commits. No color flash.
- Never steal focus on appear. Click focuses the HUD; Esc cancels, Enter/Space stops. Capture the foreground HWND before showing and restore it with SetForegroundWindow after hiding.
- Contrast: ivory on faceplate ≥7:1; amber digits are 20px and ≥4.5:1; state is always text + glyph, never color alone.
- Focus ring: 2px `focus-400` outside the key, 1px gap. Reduced motion: no pulse or needle overshoot, 4Hz level updates.
- Performance: 60fps only while recording; idle = zero repaints; one noise quad; no per-frame texture allocations.

## 6 · Main window

Structure: 232px oak rail, content up to 960px, 48px header; 8px spacing grid everywhere.
- Rail: brass brand plate 176×44 at (28,24), `BERLIVO` in Engravers 20px, two screws; nav rows 32px, active = 2px `oxblood-500` left tick + `ivory-100`, inactive `ivory-400`; bottom power knob 28px and version 9px.
- Content: `oak-800` faceplate; header is a 28px paper label strip with the pane title in Franklin 11px caps and one red pencil tick; 1px `brass-700` rule below.
- Cards: inset #221A12, radius 4, 1px #0B0806 inner top, 1px #3A2C1D inner bottom, four r=2.5 screws at 8px inset, padding 16; max shadow 2px.
- Buttons: primary = bakelite transport key, 36px tall, min 120px, glyph + uppercase label; secondary = ghost with 1px `brass-700` border; destructive = `oxblood-500`.
- Dictate hero: VU 180×92 with amber backlight, one 44px brass knob (270° arc, tick every 9°) bound only to sensitivity, and a 64px oxblood REC circle. Knobs for continuous values, switches for booleans, keys for actions.
- Settings: brass toggle 34×16 on recess #0D0A07, 12px thumb `brass-500` with 3 knurl lines, on = thumb right + amber 1px underline.
- Ten panes stay readable: max two textures per view (chrome + one hero), body text always on flat surfaces; type scale 10/12/14/20/28; one accent per pane, oxblood reserved for record/destructive; 16px line icons at 1.5px; tables as paper-label rows 28px tall.

```
┌───────────────┬──────────────────────────────────────────┐
│ BERLIVO       │ DICTATE                        ─ paper  │
│ [brass plate] │ ┌──────────────────────────────────────┐ │
│ ▸ Dictate     │ │  VU ▮▮▮╱      ◉ REC       ○ knob    │ │
│   History     │ └──────────────────────────────────────┘ │
│   Settings    │ ┌───────────┐ ┌───────────┐              │
│   About       │ │ card      │ │ card      │              │
│ ◉ power       │ └───────────┘ └───────────┘              │
└───────────────┴──────────────────────────────────────────┘
```

## 7 · Do / Don't

Do:
- Keep text on quiet, flat grounds; grain lives on chrome.
- Use 1px bevels and one light source (top-left) everywhere.
- Precompute textures and reuse TextureHandles; profile at 100% and 150% DPI.
- Reserve oxblood for record/danger and amber for machine state.

Don't:
- No photo wood, stitched leather, steampunk gears, or icon packs; controls are custom-drawn vectors/text glyphs, not curated assets (validated: cohesion, per-state wear, zero licensing/size cost).
- No blur bloom, neumorphic double shadows, glassmorphism, or radii above 6px.
- No texture behind <14px text, no animated noise, no more than two accents per view.
- No knob for a boolean, no icon-only destructive action without a label or tooltip.

Rubric (score 1–5 each, aim ≥4):
1. State in one glance: can you name it in under a second at arm's length?
2. Material credibility: does wood read as wood at 100% and 150%, not mud?
3. Legibility: contrast, tail truncation, counter readable while moving.
4. Hierarchy: REC / STOP / CANCEL unmistakable, Cancel never mistaken for Stop.
5. Cohesion: HUD, rail and content share palette, faces and bevels.
6. Restraint: no kitsch, ≤2 textures per view, ornament never crowds a control.
7. Tactility: press, hover and latch states read without animation.
8. Performance: steady 60fps, no per-frame noise or texture uploads.
