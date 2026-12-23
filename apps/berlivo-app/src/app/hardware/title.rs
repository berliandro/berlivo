//! BERLIVO wordmark — set in our own brand face (Space Grotesk Bold).
//!
//! Replaces the retired hollow-outline Agency FB path logotype with the
//! chosen "modern-minimalist yet retro" type system: clean geometric
//! letterforms, engraved dark ink, fitted to the caller's rect.

use eframe::egui::{Color32, Painter, Rect};

use super::tokens::LOGO_OUTLINE;
use super::typography;

/// Brand wordmark text.
pub const BRAND_TEXT: &str = "BERLIVO";

/// Paint the BERLIVO wordmark fitted (centred, aspect kept) inside `rect`.
pub fn paint_title(painter: &Painter, rect: Rect, color: Color32) {
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return;
    }
    // Measure at a reference size, then scale to fit the rect on both axes.
    let probe = typography::brand_galley(painter, 100.0, color);
    let psize = probe.size();
    if psize.x <= 0.0 || psize.y <= 0.0 {
        return;
    }
    let scale = (rect.width() / psize.x).min(rect.height() / psize.y);
    let size = (100.0 * scale).clamp(4.0, 600.0);
    let galley = typography::brand_galley(painter, size, color);
    let pos = rect.center() - galley.size() * 0.5;
    painter.galley(pos, galley, color);
}

/// Unfitted paint helper: brand ink token by default.
pub fn paint_logo(painter: &Painter, rect: Rect) {
    paint_title(painter, rect, LOGO_OUTLINE);
}

/// Test hook: the wordmark copy and family role.
#[cfg(test)]
pub(crate) fn text_for_tests() -> &'static str {
    BRAND_TEXT
}
