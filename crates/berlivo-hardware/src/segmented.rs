//! Adjustable segmented selector / binary toggle switch.
//!
//! Flat well track with hairline, one graphite selected pill and compact
//! uppercase labels. Width, height, label size and binary-toggle behaviour are
//! configurable. Two-option controls read as a switch by default: clicking
//! anywhere (including the active half) flips to the other option.

use egui::{
    Color32, CornerRadius, CursorIcon, Key, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

use super::materials::{key_reflections, well_shapes};
use super::paint::{round_rect_poly, with_alpha};
use super::tokens::*;
use super::typography;

/// Configuration for [`segmented_with`].
#[derive(Clone, Copy, Debug)]
pub struct SegmentedConfig {
    /// Total control width.
    pub width: f32,
    /// Total control height.
    pub height: f32,
    /// Label font size in logical pixels.
    pub font_size: f32,
    /// When there are exactly two options, a click on the active option (or
    /// the track gap) switches to the other option.
    pub binary_toggle: bool,
}

impl Default for SegmentedConfig {
    fn default() -> Self {
        Self {
            width: 180.0,
            height: 28.0,
            font_size: 11.0,
            binary_toggle: true,
        }
    }
}

/// Result of a segmented interaction.
pub struct SegmentedResponse {
    pub response: Response,
    /// Newly selected index, if the click requested a change.
    pub clicked: Option<usize>,
}

/// Paint the segmented track and selected pill; returns each segment's rect.
pub fn paint(
    painter: &Painter,
    rect: Rect,
    labels: &[&str],
    selected: usize,
    font_size: f32,
) -> Vec<Rect> {
    let mut segments = Vec::with_capacity(labels.len());
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return segments;
    }
    let radius = (rect.height() * 0.5).round().clamp(1.0, 255.0) as u8;
    painter.add(Shape::Vec(well_shapes(None, rect, radius, false, false)));
    if labels.is_empty() {
        return segments;
    }
    let pad = (rect.height() * 0.11).clamp(2.0, 4.0);
    let inner = rect.shrink(pad);
    let seg_w = inner.width() / labels.len() as f32;
    let seg_r = ((inner.height() * 0.5).round().clamp(1.0, 255.0)) as u8;
    for (i, label) in labels.iter().enumerate() {
        let seg = Rect::from_min_size(
            Pos2::new(inner.left() + i as f32 * seg_w, inner.top()),
            Vec2::new(seg_w, inner.height()),
        );
        segments.push(seg);
        if i == selected {
            let pill_radii = CornerRadius::same(seg_r);
            let body = round_rect_poly(seg, pill_radii, 6);
            painter.rect_filled(seg, pill_radii, KEY_GRAPHITE_FILL);
            key_reflections(painter, &body, seg, 0.14, 0.0);
            painter.rect_stroke(
                seg,
                pill_radii,
                Stroke::new(1.0_f32, with_alpha(GRAPHITE_BOTTOM_LIP, 0.80)),
                StrokeKind::Inside,
            );
        }
        let ink = if i == selected {
            GRAPHITE_LABEL
        } else {
            LABEL_INK
        };
        let galley =
            painter.layout_no_wrap(label.to_uppercase(), typography::label(font_size), ink);
        let pos = seg.center() - galley.size() * 0.5;
        painter
            .with_clip_rect(seg.shrink2(Vec2::new(2.0, 0.0)))
            .galley(pos, galley, ink);
    }
    segments
}

/// Segmented selector with full configuration.
pub fn segmented_with(
    ui: &mut Ui,
    cfg: &SegmentedConfig,
    labels: &[&str],
    selected: usize,
) -> SegmentedResponse {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(cfg.width.max(40.0), cfg.height.max(18.0)), sense);

    let mut clicked = None;
    if enabled && !labels.is_empty() {
        // Keyboard: a focused segmented control responds to Space/Enter
        // (egui's fake click) and additionally to the arrow keys / Home / End.
        if response.has_focus() {
            let (next, previous, home, end) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::Home),
                    i.key_pressed(Key::End),
                )
            });
            let current = selected.min(labels.len() - 1);
            if next || previous || home || end {
                clicked = Some(if home {
                    0
                } else if end {
                    labels.len() - 1
                } else if cfg.binary_toggle && labels.len() == 2 {
                    1 - current
                } else if next {
                    (current + 1).min(labels.len() - 1)
                } else {
                    current.saturating_sub(1)
                });
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let segments = paint(ui.painter(), rect, labels, selected, cfg.font_size);
        if enabled {
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                response.request_focus();
                let hit = response
                    .interact_pointer_pos()
                    .and_then(|pos| segments.iter().position(|seg| seg.contains(pos)));
                let keyboard = clicked.take();
                clicked = if cfg.binary_toggle && labels.len() == 2 {
                    let current = selected.min(1);
                    keyboard.or(Some(match hit {
                        Some(index) if index != current => index,
                        _ => 1 - current,
                    }))
                } else {
                    hit.or(keyboard)
                };
            }
        }
        if response.has_focus() {
            let r = ((rect.height() * 0.5).round().clamp(1.0, 255.0) as u8).saturating_add(1);
            ui.painter().rect_stroke(
                rect.expand(1.0),
                CornerRadius::same(r),
                Stroke::new(1.6_f32, with_alpha(ACCENT, 0.92)),
                StrokeKind::Inside,
            );
        }
        if !enabled {
            let r = ((rect.height() * 0.5).round().clamp(1.0, 255.0)) as u8;
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(r),
                Color32::from_rgba_premultiplied(150, 152, 155, 150),
            );
        }
    }

    // Expose the control to accessibility tools (AccessKit/Narrator): a button
    // whose name lists the options and the currently selected one.
    let accessible = if labels.is_empty() {
        "Selector".to_owned()
    } else {
        let current = labels[selected.min(labels.len() - 1)];
        format!("{} — selected {current}", labels.join(" / "))
    };
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &accessible));
    SegmentedResponse { response, clicked }
}

/// Convenience wrapper matching the app's default metrics (28 px tall,
/// tracked 11 px labels, binary toggle enabled).
pub fn segmented(ui: &mut Ui, width: f32, labels: &[&str], selected: usize) -> SegmentedResponse {
    let cfg = SegmentedConfig {
        width,
        ..SegmentedConfig::default()
    };
    segmented_with(ui, &cfg, labels, selected)
}

#[cfg(test)]
mod tests {
    fn click_target(
        labels_len: usize,
        selected: usize,
        hit: Option<usize>,
        binary: bool,
    ) -> Option<usize> {
        if binary && labels_len == 2 {
            let current = selected.min(1);
            Some(match hit {
                Some(index) if index != current => index,
                _ => 1 - current,
            })
        } else {
            hit
        }
    }

    #[test]
    fn binary_segmented_click_on_active_half_toggles() {
        assert_eq!(click_target(2, 0, Some(0), true), Some(1));
        assert_eq!(click_target(2, 0, Some(1), true), Some(1));
        assert_eq!(click_target(2, 1, Some(1), true), Some(0));
        assert_eq!(click_target(2, 1, Some(0), true), Some(0));
        // Three-option selectors keep strict selection semantics.
        assert_eq!(click_target(3, 0, Some(0), true), Some(0));
        assert_eq!(click_target(3, 0, Some(2), true), Some(2));
        // Opt-out flag restores plain selection for two options.
        assert_eq!(click_target(2, 0, Some(0), false), Some(0));
    }
}
