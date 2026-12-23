//! Typography: Berlivo's own type system â€” **Space Grotesk** + **Space Mono**
//! (both SIL Open Font License 1.1, embedded in the binary).
//!
//! Chosen for the "modern-minimalist yet retro" hardware world:
//! - **Space Grotesk** (Florian Karsten, 2018) is the proportional companion
//!   of Space Mono: a clean contemporary grotesque that keeps the retro
//!   1960sâ€“70s advertising quirks â€” engineered, calm, and distinctive as the
//!   brand, heading, body and uppercase label face.
//! - **Space Mono** (Colophon Foundry, 2016) draws on 1960sâ€“70s geometric
//!   lettering (Microgramma / Eurostile, NASA Worm, early computer displays)
//!   with a dotted zero; used for OLED readouts, metadata and keycaps.
//!
//! Embedded faces: SpaceGrotesk-Regular/Medium/Bold, SpaceMono-Regular/Bold.
//! Licences: `apps/berlivo-app/assets/fonts/OFL-*.txt`.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Galley, Painter, Pos2,
    Rect,
};

use super::tokens::TRACKING_CAPS;

pub const FAMILY_BODY: &str = "hw-ui";
pub const FAMILY_BOLD: &str = "hw-bold";
pub const FAMILY_LABEL: &str = "hw-label";
pub const FAMILY_MONO: &str = "hw-mono";
pub const FAMILY_MONO_BOLD: &str = "hw-mono-bold";

const SG_REGULAR: &[u8] =
    include_bytes!("../../../apps/berlivo-app/assets/fonts/SpaceGrotesk-Regular.ttf");
const SG_MEDIUM: &[u8] =
    include_bytes!("../../../apps/berlivo-app/assets/fonts/SpaceGrotesk-Medium.ttf");
const SG_BOLD: &[u8] =
    include_bytes!("../../../apps/berlivo-app/assets/fonts/SpaceGrotesk-Bold.ttf");
const SM_REGULAR: &[u8] =
    include_bytes!("../../../apps/berlivo-app/assets/fonts/SpaceMono-Regular.ttf");
const SM_BOLD: &[u8] = include_bytes!("../../../apps/berlivo-app/assets/fonts/SpaceMono-Bold.ttf");

/// Register the embedded Space Grotesk / Space Mono faces into an egui
/// [`FontDefinitions`]. egui's bundled faces remain as glyph fallbacks.
pub fn build_fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let default_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    fonts.font_data.insert(
        FAMILY_BODY.to_owned(),
        FontData::from_static(SG_REGULAR).into(),
    );
    fonts.font_data.insert(
        FAMILY_LABEL.to_owned(),
        FontData::from_static(SG_MEDIUM).into(),
    );
    fonts.font_data.insert(
        FAMILY_BOLD.to_owned(),
        FontData::from_static(SG_BOLD).into(),
    );
    fonts.font_data.insert(
        FAMILY_MONO.to_owned(),
        FontData::from_static(SM_REGULAR).into(),
    );
    fonts.font_data.insert(
        FAMILY_MONO_BOLD.to_owned(),
        FontData::from_static(SM_BOLD).into(),
    );

    // Proportional: Space Grotesk Regular first, then egui fallbacks.
    let mut prop_list = vec![FAMILY_BODY.to_owned()];
    prop_list.extend(default_prop.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop_list);

    // Monospace: Space Mono (dotted zero) first, then egui mono fallbacks.
    let mut mono_list = vec![FAMILY_MONO.to_owned()];
    mono_list.extend(default_mono.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, mono_list);

    // Custom families (bold / uppercase labels / bold mono).
    let prop_fallback = fonts.families[&FontFamily::Proportional].clone();
    let mono_fallback = fonts.families[&FontFamily::Monospace].clone();
    let register = |fonts: &mut FontDefinitions, name: &str, fallback: &[String]| {
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    };
    register(&mut fonts, FAMILY_BOLD, &prop_fallback);
    // Labels: Space Grotesk Medium, with Bold + body as fallbacks.
    let label_fallback = {
        let mut list = vec![FAMILY_BOLD.to_owned()];
        list.extend(prop_fallback.iter().cloned());
        list
    };
    register(&mut fonts, FAMILY_LABEL, &label_fallback);
    let mono_bold_fallback = {
        let mut list = vec![FAMILY_MONO.to_owned()];
        list.extend(mono_fallback.iter().cloned());
        list
    };
    register(&mut fonts, FAMILY_MONO_BOLD, &mono_bold_fallback);
    fonts
}

/// Install fonts on the egui context.
pub fn install(ctx: &Context) {
    ctx.set_fonts(build_fonts());
}

/// Body font.
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Strong (bold) body font.
pub fn bold(size: f32) -> FontId {
    /* If the bold face failed to load, egui resolves unknown families to
     * the default proportional font - acceptable fallback. */
    FontId::new(size, FontFamily::Name(FAMILY_BOLD.into()))
}

/// Uppercase hardware label font (Space Grotesk Medium).
pub fn label(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_LABEL.into()))
}

/// Slashed-zero monospace readout font.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Bold monospace (readout emphasis).
pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MONO_BOLD.into()))
}

/// Engraved uppercase label job: bold label face, +8% tracking.
pub fn engraved_job(text: &str, size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        TextFormat {
            font_id: label(size),
            color,
            extra_letter_spacing: size * TRACKING_CAPS,
            ..Default::default()
        },
    );
    job
}

/// Lay out an engraved uppercase label.
pub fn engraved_galley(painter: &Painter, text: &str, size: f32, color: Color32) -> Arc<Galley> {
    painter.layout_job(engraved_job(text, size, color))
}

/// Paint an engraved uppercase label at `pos` with `align`; returns ink rect.
pub fn paint_engraved(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
) -> Rect {
    let galley = engraved_galley(painter, text, size, color);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// Brand display face (Space Grotesk Bold): the BERLIVO wordmark only.
pub fn brand(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_BOLD.into()))
}

/// Laid-out BERLIVO wordmark with tight display tracking.
pub fn brand_galley(painter: &Painter, size: f32, color: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(
        "BERLIVO",
        0.0,
        TextFormat {
            font_id: brand(size),
            color,
            extra_letter_spacing: size * 0.01,
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

/// Monospace readout laid out with optional tracking; helper for custom
/// text painting on glass or aluminum.
pub fn paint_mono(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
) -> Rect {
    painter.text(pos, align, text, mono(size), color)
}
