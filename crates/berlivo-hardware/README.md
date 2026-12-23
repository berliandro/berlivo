# berlivo-hardware

Reusable **Berlivo Hardware** component library for [`egui`](https://github.com/emilk/egui) 0.31 —
the bead-blasted aluminum, graphite and OLED hardware kit used by the Berlivo desktop app,
packaged as a plain Rust library crate with no app state or platform dependencies.

This is the Rust/egui equivalent of a front-end component library or design system
(think Radix/shadcn/Material/Fluent, but for immediate-mode desktop UI): components are
plain functions/values parameterised by tokens and explicit rects or configs, so another
screen or another app can reuse, resize and re-theme them.

## Components

| Module | What it draws | How to adjust it |
| --- | --- | --- |
| `tokens` | Colors, radii, spacing, type scale, bar/control reference metrics | Import the constants; every widget composes them |
| `typography` | Space Grotesk (Regular/Medium/Bold) + Space Mono (Regular/Bold), `install(ctx)` | `engraved_galley`, `brand_galley`, `mono`, labels |
| `bar` | Symmetric clean bar: aluminum slab, **two brass audio jacks**, centered OLED, one soft whole-shape shadow | Pass any `body: Rect`; `body_size(height)` / `hud_body_size(height)` keep the 5.56:1 aspect; `shadow_extents(height)` tells callers how much margin the shadow needs |
| `oled` | Glossy jet-black OLED shell + full-width waveform, centre line, record lamp and mono readout | Pass `Rect` (`paint_shell`, `bar_glass_geom`); `BarContent` drives lamp/wave/time/strip/readout |
| `eyelet` | Brushed brass audio jack | `eyelet::paint(painter, center, outer_radius)` |
| `fader` | Vertical channel-strip fader: aluminum capsule, dark slot, graphite thumb, tick ladders | `FaderConfig { height, track_width, thumb_height, min, max, step, major_ticks, minor_per_major, show_tick_labels, decimals, label_suffix, .. }`; drag/click + arrows/Page/Home/End |
| `knob` | Large rotary dial and small trim knob | `knob::large(ui, &mut v, diameter, labels)` / `knob::trim(ui, &mut v, diameter)` |
| `slider` | Horizontal/vertical recessed sliders | `slider::horizontal(ui, &mut v, range, width, readout)` / `slider::vertical(ui, &mut v, height)` |
| `toggle` | Flat capsule toggle switch | `ToggleConfig { width, height, thumb_inset }` + `toggle::toggle(ui, &mut bool, &cfg)` / `toggle::paint(...)` |
| `segmented` | Segmented selector / binary switch with graphite selected pill | `SegmentedConfig { width, height, font_size, binary_toggle }` + `segmented_with`; two-option controls flip when the active half is clicked |
| `key` | Flat graphite/record-red hardware keys | `key::paint_key` with any rect, `KeyTone`, `KeyState` |
| `lamp`, `panel`, `materials`, `paint`, `title` | Indicator lamps, panel helpers, seams/wells/keys, grain/gradient/arc primitives, BERLIVO wordmark | Token and rect driven |

## Example: fader with custom length, width, ticks and numbers

```rust
use berlivo_hardware::fader::{vertical, FaderConfig};

let cfg = FaderConfig {
    height: 168.0,          // travel length
    track_width: 34.0,      // width of the aluminum capsule
    thumb_height: 54.0,     // graphite thumb length
    min: 0.0,
    max: 100.0,
    step: 1.0,
    major_ticks: 5,         // 0, 25, 50, 75, 100
    minor_per_major: 4,     // four minor ticks between each major pair
    show_tick_labels: true, // numeric labels on the left of the ticks
    decimals: 0,
    label_suffix: "%".into(),
    ..FaderConfig::default()
};
let response = vertical(ui, &mut sensitivity_percent, &cfg);
```

`FaderConfig::total_width()` returns the full width (track + tick ladders + label column), so
the tick rows, labels and thumb scale together when you change the config.

## Example: resized toggle and binary segmented switch

```rust
use berlivo_hardware::toggle::{toggle, ToggleConfig};
use berlivo_hardware::segmented::{segmented_with, SegmentedConfig};

let big = ToggleConfig { width: 52.0, height: 28.0, thumb_inset: 3.0 };
let changed = toggle(ui, &mut enabled, &big).changed();

let mode = SegmentedConfig { width: 148.0, height: 28.0, font_size: 11.0, binary_toggle: true };
if let Some(index) = segmented_with(ui, &mode, &["Clean", "RAW"], selected).clicked {
    selected = index;
}
```

## Rendering notes

- All widgets paint pure egui vector shapes/meshes; no raster images or extra crates.
- `typography::install(ctx)` must be called once on the target egui `Context` (the app and its
  software HUD renderer both do this).
- Shadows are composited as premultiplied-alpha mesh colors, so they work on both the GPU
  renderer and the CPU HUD rasteriser.
- Bar/slab geometry is rect based: pass any rect (the app uses 400×72 default HUD, 289×52
  classic HUD and a width-driven in-page hero bar) and internal metrics scale with height.

## Workspace

The crate is a member of the Berlivo workspace (`crates/berlivo-hardware`) and is re-exported
by `berlivo-app` as `app::hardware`. Font licences live in
`apps/berlivo-app/assets/fonts/` (SIL OFL 1.1); Lucide icon licences are in
`apps/berlivo-app/assets/icons/lucide/` (ISC).
