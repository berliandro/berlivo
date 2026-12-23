//! Aluminum panels, recessed modules and panel seam lines.

use eframe::egui::{Context, Painter, Rect, Shape, Ui};

use super::materials::{module_panel_shapes, seam_h, seam_v, well_shapes};
use super::tokens::RADIUS_LG;

/// Recessed panel seam line (horizontal): 1 px dark core `#4a4d51` at 88%
/// plus 1 px light line `#e6e8ea` at 62% below it.
pub fn paint_seam_h(painter: &Painter, x0: f32, x1: f32, y: f32) {
    seam_h(painter, x0, x1, y);
}

/// Vertical panel seam line: dark core + light line on its right.
pub fn paint_seam_v(painter: &Painter, x: f32, y0: f32, y1: f32) {
    seam_v(painter, x, y0, y1);
}

/// Bead-blasted aluminum module panel (radius.lg = 24) painted directly.
pub fn paint_panel(ctx: &Context, painter: &Painter, rect: Rect) {
    painter.add(Shape::Vec(module_panel_shapes(ctx, rect, RADIUS_LG)));
}

/// Paint a recessed aluminum module (input well / readout well).
pub fn paint_recess(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    radius: u8,
    hovered: bool,
    focused: bool,
) {
    painter.add(Shape::Vec(well_shapes(
        Some(ctx),
        rect,
        radius,
        hovered,
        focused,
    )));
}

/// Reserve a background shape slot, run `add`, then drop the aluminum panel
/// material behind the returned content. Returns the content and the outer
/// panel rect.
pub fn paneled<R>(
    ui: &mut Ui,
    margin: i8,
    radius: u8,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, Rect) {
    let idx = ui.painter().add(Shape::Noop);
    let frame = eframe::egui::Frame::new()
        .fill(eframe::egui::Color32::TRANSPARENT)
        .inner_margin(eframe::egui::Margin::same(margin));
    let out = frame.show(ui, add);
    let rect = out.response.rect;
    let shapes = module_panel_shapes(ui.ctx(), rect, radius);
    ui.painter().set(idx, Shape::Vec(shapes));
    (out.inner, rect)
}
