# Berlivo × "Got Wood?" UI kit

The owner's steering reference is the **Got Wood?** light wood UI kit
(`C:\Users\nberl\AppData\Local\Temp\opencode\berlivo-ui-ref.jpg` at design
time). It replaced the earlier dark-radio art direction: the primary look is
now the warm light-wood kit; a dark-oak theme remains as an explicit opt-in
with the same embossed/engraved control craft.

## Reference read

- **Surface**: warm honey birch/pine planks, fine vertical grain, plank seams
  every ~150px, soft center bloom and slightly darker edges.
- **Controls**: pale wood pieces *glued onto* the surface: raised rounded
  faces, bright top gloss, dark 1px outline, thick wooden lip and soft shadow.
  Pressed controls sink and flatten.
- **Lettering**: chunky slab-serif (Rockwell Bold, `ROCKB.TTF`) burnt into the
  wood in dark brown `#402A12`/`#694419`, with a one-pixel cream catch-line
  below each glyph so it reads debossed.
- **Kit parts reproduced**: Push-button, square icon keys, pill slider/progress
  bar, vertical/horizontal slide toggle with a raised wooden knob, checkbox,
  dropdown, breadcrumb pill text, share/heart icon keys.

## Palette (light primary, sampled from the reference)

| Token | Hex | Use |
| --- | --- | --- |
| plank base | `#D8B083` | background midpoint |
| plank light | `#F1D9B6` | cream grain streaks |
| plank dark | `#A8794A` | dark grain lines |
| seam | `#92673E` | plank grooves |
| face top / mid / bottom | `#EFCFA9` / `#DDBA90` / `#C69C6E` | raised wood controls |
| lip / border | `#966B3F` / `#8C6239` | underside, outline |
| inset | `#CFA678` | wells, tracks, inputs |
| burnt ink | `#402A12` | body text, captions |
| soft ink | `#6B4A28` | secondary text |
| gold | `#E09F4C` / `#C3782C` | toggle fill, REC lamp, progress fill |

**Dark theme (secondary)**: the earlier black-oak palette (`#0F0C08`–`#3B2C1D`,
brass `#B08C4A`, ivory `#EDE4CE`, amber `#F2A33C`, oxblood `#7A2E28`) with
the same bevel vocabulary (raised highlights, 1px outlines, pressed travel).

## Materials in code

All textures are procedural and built once at startup in
`apps/berlivo-app/src/app/radio.rs` (`RadioArt`):

- `planks` – 512×512 seamless tile: 128px planks, wavy vertical grain from
  three periodic value-noise octaves, dark grain lines, seams with light
  chamfer, sparse pores and per-plank tone variation.
- `glow` – 128×128 premultiplied additive warm highlight laid over the center
  of wood panels (the reference's bright center).
- `wood`/`grunge` – legacy dark-oak tile + scratch overlay for the dark theme.

`docs/design/wood-bg.svg` is the vector remake of the plank background for
design reference. The app itself does not decode SVG (keeps the binary small
and avoids a rasterizer); it uses the equivalent texture recipe directly.

The light wood control kit lives in `apps/berlivo-app/src/app/wood.rs`:
`draw_face` (raise/inset/ghost, hover/pressed/disabled, gloss, lip, shadow,
faint grain), `text_embossed`, `toggle_switch`, `wood_knob`, `draw_checkbox`,
`draw_vu_light`, `record_key_light`, `wood_key_button` and the light HUD
renderers.

## Floating HUD (hero, 460×92 logical px)

The active overlay is a carved light-wood deck:

```
┌────────────────────────────────────────────────────────────┐  plank shell, rounded 11,
│ ┌──────────┐  ● 00:03  ▂▃▅▂▇▃▁  ┌─────┐ ┌─────┐            │  thick lip + soft shadow
│ │ VU glass │  REC       live text │ STOP │ │ CANCEL│           │
│ │  ╱       │  L E V E L           └─────┘ └─────┘            │
│ └──────────┘              ☐ RAW  (●) FREE                   │
└────────────────────────────────────────────────────────────┘
```

- VU in a slightly slanted rounded cream window: brown scale ticks, rust
  needle, red zone, brown "VU" mark; driven by live RMS with a critically
  damped spring.
- REC lamp (gold/rust, pulsing) + 7-segment burnt digits (`MM:SS`, or
  `HH:MM:SS` in meeting mode) + slab state label (`REC`, `FREE`, `PROC`,
  `MEET`).
- Burnt 24-bar mirrored waveform; live transcript tail in dark-brown Georgia
  with blinking rust caret; processing shows the busy label tail and a sliding
  gold progress fill in a reference-style pill track.
- Raised wooden STOP and reddish-wood CANCEL keys (clickable, with hover
  gloss and 1.5px press travel); wooden slide switch for hands-free; wooden
  checkbox for RAW. Esc cancels and Enter/Space stops while the HUD has focus.
- Clicking the HUD focuses it; before pasting, `platform::paste_text` restores
  the captured target window with `focus_window(hwnd)`.

Dark theme HUD: same 460×92 layout with black oak, brass trim, amber VFD
counter, oxblood needle and bakelite keys.

## Main window

- Full-bleed plank background on the cabinet rail and the content area.
- Rail: burnt-in **Berlivo** slab wordmark, raised pale status plate, nav rows
  as glued-on wooden keys (active row raised), engraved section labels.
- Header: large burnt slab pane title (35px Rockwell Bold) with cream catch
  line, body subtitle, wooden status pills.
- Cards: raised pale-wood plates (10px radius, warm shadow, inner gloss line,
  no screws in light mode); inset wells for inputs/transcripts; wooden
  push-buttons, chips, switches, knobs, progress pills and keycaps.
- Dictate hero: carved VU/knob/REC deck with burnt 7-seg counter, route plate
  on the right.

## Theme selection

`System` resolves to **Light** (the wood kit). `Dark` is opt-in in Settings or
Labs › Appearance. All controls share the same code path and switch materials
by palette.
