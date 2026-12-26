//! Shell: main frame, aluminum navigation rail, header, command palette and
//! onboarding.
//!
//! Berlivo Hardware UI: quiet studio gradient backdrop, a bead-blasted
//! aluminum rail slab with the Space Grotesk BERLIVO wordmark and a mini OLED
//! route readout, engraved navigation with one record-red indicator bar, and
//! a calm page header with a single hardware status plate.

use berlivo_core::provider::ProviderId;
use berlivo_core::VERSION;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, Ui, Vec2,
};

use super::super::hardware::paint::with_alpha;
use super::super::hardware::{materials, oled, title, tokens as hw};
use super::super::icons;
use super::super::theme;
use super::super::{BerlivoApp, EngineState, Pane};
use super::common::*;
use super::render_pane;

/// Left rail width (the slab sits 16 px inside the panel so its contained
/// soft shadow fades before reaching the window edge).
const RAIL_W: f32 = 252.0;
/// Slab inset inside the side panel.
const RAIL_INSET: f32 = 16.0;
/// Custom title bar height (frameless window chrome).
const TITLEBAR_H: f32 = 40.0;
/// Page padding.
const PAGE_SIDE: i8 = 28;
const PAGE_TOP: i8 = 16;
const PAGE_BOTTOM: i8 = 0;
/// Command palette outer width.
const PALETTE_W: f32 = 480.0;

// ---------------------------------------------------------------------------
// Frame

pub fn render(app: &mut BerlivoApp, ctx: &egui::Context) {
    let screen = ctx.screen_rect();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    // Frameless window: our own slim modern title bar sits above rail + page.
    egui::TopBottomPanel::top("berlivo-titlebar")
        .exact_height(TITLEBAR_H)
        .frame(Frame::new().fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            materials::studio_background(ui.painter(), screen);
            title_bar(ui, ctx);
        });

    egui::SidePanel::left("berlivo-sidebar")
        .exact_width(RAIL_W)
        .resizable(false)
        .frame(Frame::new().fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            // Quiet studio gradient; each panel paints the full-screen gradient
            // clipped to itself so the regions join seamlessly.
            materials::studio_background(ui.painter(), screen);
            let panel = ui.max_rect();
            let slot = ui.painter().add(egui::Shape::Noop);
            let slab = Rect::from_min_max(
                Pos2::new(panel.left() + RAIL_INSET, panel.top() + RAIL_INSET),
                Pos2::new(panel.right() - RAIL_INSET, panel.bottom() - RAIL_INSET),
            );
            Frame::new()
                .inner_margin(Margin {
                    left: (RAIL_INSET + 16.0) as i8,
                    right: (RAIL_INSET + 16.0) as i8,
                    top: (RAIL_INSET + 14.0) as i8,
                    bottom: (RAIL_INSET + 10.0) as i8,
                })
                .show(ui, |ui| sidebar(app, ui));
            // Rail slab: floating aluminum column with a contained soft shadow
            // (small spread + down-left bias keeps it inside the window).
            let shapes = materials::rail_panel_shapes(ui.ctx(), slab, theme::RADIUS_CARD);
            ui.painter().set(slot, egui::Shape::Vec(shapes));
        });

    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            materials::studio_background(ui.painter(), screen);
            Frame::new()
                .inner_margin(Margin {
                    left: PAGE_SIDE,
                    right: PAGE_SIDE,
                    top: PAGE_TOP,
                    bottom: PAGE_BOTTOM,
                })
                .show(ui, |ui| {
                    top_bar(app, ui);
                    ui.add_space(theme::S12);
                    let size = Vec2::new(ui.available_width(), ui.available_height());
                    ui.allocate_ui_with_layout(size, Layout::top_down(Align::LEFT), |ui| {
                        let pane = app.ui.pane;
                        render_pane(app, pane, ui, ctx);
                    });
                });
        });

    // Hairline window border so the frameless window keeps a crisp edge on
    // any desktop backdrop (skipped while maximized).
    if !maximized {
        let border = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("berlivo-window-border"),
        ));
        border.rect_stroke(
            screen.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, with_alpha(hw::ALU_EDGE_HAIRLINE, 0.58)),
            egui::StrokeKind::Inside,
        );
    }

    if let Some((message, _)) = &app.ui.toast {
        let message = message.clone();
        egui::Area::new(egui::Id::new("berlivo-toast"))
            .anchor(Align2::RIGHT_BOTTOM, [-28.0, -26.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let slot = ui.painter().add(egui::Shape::Noop);
                let out = Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.set_max_width(440.0);
                        label(ui, message, 12.5, theme::TEXT_PRIMARY, false);
                    });
                let rect = out.response.rect;
                let shapes = materials::floating_panel_shapes(ui.ctx(), rect, theme::RADIUS_MD);
                ui.painter().set(slot, egui::Shape::Vec(shapes));
            });
    }
    if app.ui.onboarding_step.is_some() {
        onboarding_overlay(app, ctx);
    }
    command_palette(app, ctx);
}

// ---------------------------------------------------------------------------
// Custom window title bar (frameless chrome)

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowControl {
    Minimize,
    Maximize,
    Close,
}

/// Slim custom title bar: brand mark + wordmark + engraved tagline on the
/// left, draggable empty area in the middle, modern window controls on the
/// right (minimize / maximize-restore / close). Double-click toggles maximize.
fn title_bar(ui: &mut Ui, ctx: &egui::Context) {
    let bar = ui.max_rect();
    let cy = bar.center().y;
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let btn_w = 44.0;
    let btn_h = 30.0;

    // Recessed seam under the title bar (two rows so it reads as a milled step).
    materials::seam_h(ui.painter(), bar.left(), bar.right(), bar.bottom() - 2.0);

    // Left: three-bar acoustic mark (record-red centre bar) + wordmark +
    // tagline, aligned with the rail's inner content edge (32 px).
    let mark_x = bar.left() + 36.0;
    for (dx, h, color) in [
        (-4.6, 8.0, hw::GRAPHITE_HI),
        (0.0, 15.0, hw::ACCENT),
        (4.6, 11.0, hw::GRAPHITE_HI),
    ] {
        let r = Rect::from_center_size(Pos2::new(mark_x + dx, cy - 1.0), Vec2::new(2.8, h));
        ui.painter().rect_filled(r, CornerRadius::same(1), color);
    }
    let name_pos = Pos2::new(bar.left() + 53.0, cy - 1.5);
    ui.painter().text(
        name_pos,
        Align2::LEFT_CENTER,
        "Berlivo",
        theme::sans_bold(13.0),
        theme::TEXT_PRIMARY,
    );
    let name_w = ui
        .painter()
        .layout_no_wrap(
            "Berlivo".to_owned(),
            theme::sans_bold(13.0),
            theme::TEXT_PRIMARY,
        )
        .size()
        .x;
    ui.painter().text(
        Pos2::new(name_pos.x + name_w + 14.0, cy - 1.0),
        Align2::LEFT_CENTER,
        "CLOUD VOICE HARNESS",
        theme::mono(8.0),
        theme::TEXT_MUTED,
    );

    // Right: window controls.
    let close_rect = Rect::from_min_size(
        Pos2::new(bar.right() - btn_w, cy - btn_h * 0.5),
        Vec2::new(btn_w, btn_h),
    );
    let max_rect = close_rect.translate(Vec2::new(-btn_w, 0.0));
    let min_rect = close_rect.translate(Vec2::new(-2.0 * btn_w, 0.0));

    // Drag region: the whole bar minus the control cluster.
    let drag_rect = Rect::from_min_max(
        bar.min,
        Pos2::new(bar.right() - 3.0 * btn_w - 8.0, bar.bottom() - 2.0),
    );
    let drag = ui.interact(
        drag_rect,
        ui.id().with("titlebar-drag"),
        Sense::click_and_drag(),
    );
    if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }

    // Buttons register after the drag area, so they win hit-testing.
    if window_control(ui, min_rect, WindowControl::Minimize, maximized).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
    if window_control(ui, max_rect, WindowControl::Maximize, maximized).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    if window_control(ui, close_rect, WindowControl::Close, maximized).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn window_control(ui: &mut Ui, rect: Rect, kind: WindowControl, maximized: bool) -> egui::Response {
    let id = ui.id().with(("window-control", kind as u8));
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let accessible_name = match kind {
        WindowControl::Minimize => "Minimize window",
        WindowControl::Maximize if maximized => "Restore window",
        WindowControl::Maximize => "Maximize window",
        WindowControl::Close => "Close window",
    };
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, accessible_name));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let is_close = kind == WindowControl::Close;
        if hovered || pressed {
            let bg = if is_close {
                if pressed {
                    with_alpha(Color32::from_rgb(0xd9, 0x36, 0x26), 1.0)
                } else {
                    hw::ACCENT
                }
            } else if pressed {
                with_alpha(hw::ALU_EDGE_HAIRLINE, 0.24)
            } else {
                with_alpha(hw::ALU_EDGE_HAIRLINE, 0.14)
            };
            painter.rect_filled(rect, CornerRadius::same(theme::RADIUS_SM), bg);
        }
        let ink = if is_close && (hovered || pressed) {
            hw::RECORD_KEY_INK
        } else if hovered {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        };
        let c = rect.center() + Vec2::new(0.0, -0.5);
        let w = 1.5_f32;
        match kind {
            WindowControl::Minimize => {
                painter.rect_filled(
                    Rect::from_center_size(c + Vec2::new(0.0, 0.5), Vec2::new(11.0, w)),
                    CornerRadius::same(1),
                    ink,
                );
            }
            WindowControl::Maximize => {
                if maximized {
                    // Restore: two offset frames.
                    let front =
                        Rect::from_center_size(c + Vec2::new(-1.0, 1.5), Vec2::new(9.0, 8.0));
                    painter.rect_stroke(
                        front,
                        CornerRadius::same(1),
                        Stroke::new(w, ink),
                        egui::StrokeKind::Inside,
                    );
                    let back = Rect::from_min_max(
                        Pos2::new(c.x - 2.5, c.y - 5.0),
                        Pos2::new(c.x + 5.5, c.y + 3.0),
                    );
                    painter.add(egui::Shape::line(
                        vec![
                            Pos2::new(back.left(), back.bottom() - 1.5),
                            back.left_top(),
                            Pos2::new(back.right() - 1.5, back.top()),
                        ],
                        Stroke::new(w, ink),
                    ));
                } else {
                    let sq = Rect::from_center_size(c + Vec2::new(0.0, 0.5), Vec2::new(10.0, 10.0));
                    painter.rect_stroke(
                        sq,
                        CornerRadius::same(1),
                        Stroke::new(w, ink),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            WindowControl::Close => {
                let d = 5.0;
                painter.add(egui::Shape::line_segment(
                    [c + Vec2::new(-d, -d), c + Vec2::new(d, d)],
                    Stroke::new(w, ink),
                ));
                painter.add(egui::Shape::line_segment(
                    [c + Vec2::new(d, -d), c + Vec2::new(-d, d)],
                    Stroke::new(w, ink),
                ));
            }
        }
    }
    response
}

// ---------------------------------------------------------------------------
// Header

fn top_bar(app: &mut BerlivoApp, ui: &mut Ui) {
    let pane = app.ui.pane;
    let (title, subtitle) = pane_title(pane);

    let update_pending = app
        .ui
        .update
        .info
        .as_ref()
        .is_some_and(|u| u.update_available);

    let full_w = ui.available_width();
    let link_w = if update_pending {
        key_width(ui, "Update available", true) + theme::S12
    } else {
        0.0
    };
    let left_w = (full_w - link_w).max(180.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S12;
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 58.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.spacing_mut().item_spacing.y = theme::S2;
                label(ui, title, 24.0, theme::TEXT_PRIMARY, true);
                ui.scope(|ui| {
                    ui.set_max_width(PROSE_MEASURE.min(left_w));
                    label(ui, subtitle, 12.0, theme::TEXT_SECONDARY, false);
                });
            },
        );
        if update_pending {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Update available").clicked() {
                    app.ui.pane = Pane::About;
                }
            });
        }
    });
    ui.add_space(theme::S12);
    hairline(ui);
}

fn pane_title(pane: Pane) -> (&'static str, &'static str) {
    match pane {
        Pane::Dictate => (
            "Dictate",
            "Speak once. Berlivo routes it to the best cloud model and inserts clean text.",
        ),
        Pane::History => (
            "History",
            "Every dictation, raw and final, with optional audio and local stats.",
        ),
        Pane::Vocabulary => (
            "Vocabulary",
            "Names and terms your speech models should get right.",
        ),
        Pane::Modes => (
            "Modes",
            "App- and website-specific corrections, rewrites and transformations.",
        ),
        Pane::Meetings => (
            "Meetings",
            "No-bot meeting recording with speaker-attributed transcripts and notes.",
        ),
        Pane::Capture => (
            "Capture",
            "Screenshots with a global shortcut, saved locally.",
        ),
        Pane::Models => (
            "Models & APIs",
            "Connect providers, pick speech models, watch quota and fallback.",
        ),
        Pane::Labs => (
            "Labs",
            "Experimental features from Hex, and how Berlivo covers each one.",
        ),
        Pane::Settings => ("Settings", "Shortcuts, audio, output, startup and updates."),
        Pane::About => (
            "About",
            "Updates, credits, and how Berlivo is put together.",
        ),
    }
}

// ---------------------------------------------------------------------------
// Sidebar

fn sidebar(app: &mut BerlivoApp, ui: &mut Ui) {
    // Brand lockup: BERLIVO wordmark set in our Space Grotesk Bold brand face
    // and a tracked Space Mono tagline, both flush to the same left edge.
    let brand_left = ui.cursor().left();
    let (brand_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
    let _logo_extent = title::paint_title_at(
        ui.painter(),
        Pos2::new(brand_left, brand_rect.top() - 5.0),
        33.0,
        hw::LOGO_OUTLINE,
    );
    ui.add_space(theme::S2);
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        ui.add(
            egui::Label::new(
                RichText::new("CLOUD VOICE HARNESS")
                    .font(theme::mono(8.5))
                    .color(theme::TEXT_MUTED)
                    .extra_letter_spacing(1.1),
            )
            .selectable(false),
        );
    });
    ui.add_space(theme::S12);
    hairline(ui);
    ui.add_space(theme::S12);

    route_plate(app, ui);
    ui.add_space(theme::S12);

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = theme::S2;
        rail_section_label(ui, "Workspace");
        for pane in [
            Pane::Dictate,
            Pane::History,
            Pane::Vocabulary,
            Pane::Modes,
            Pane::Meetings,
        ] {
            nav_item(app, ui, pane);
        }
        rail_section_label(ui, "Configure");
        for pane in [
            Pane::Capture,
            Pane::Models,
            Pane::Labs,
            Pane::Settings,
            Pane::About,
        ] {
            nav_item(app, ui, pane);
        }
    });

    // Version and today's word count, above a seam, pinned to the bottom.
    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let words_today: usize = app
            .history
            .entries
            .iter()
            .filter(|e| berlivo_core::provider::now_ms() - e.timestamp_ms < 86_400_000)
            .map(|e| e.words())
            .sum();
        ui.add(
            egui::Label::new(
                RichText::new(format!("v{VERSION}  ·  {words_today} words today"))
                    .font(theme::mono(9.5))
                    .color(theme::TEXT_MUTED),
            )
            .selectable(false),
        );
        ui.add_space(theme::S8);
        hairline(ui);
        ui.add_space(theme::S8);
    });
}

/// Effective route summary (same logic as the legacy plate).
fn route_summary(app: &BerlivoApp) -> String {
    let selection = app.effective_model();
    if app.settings.routing.smart_code_switch
        && app.effective_language().eq_ignore_ascii_case("auto")
        && selection.provider == ProviderId::Groq
    {
        "AUTO · GEMINI FIRST".to_owned()
    } else {
        format!(
            "{} · {}",
            selection.provider.display_name(),
            selection.model
        )
        .to_uppercase()
    }
}

/// Mini OLED route readout on the aluminum rail + dictation keycap below it.
fn route_plate(app: &mut BerlivoApp, ui: &mut Ui) {
    let route = route_summary(app);
    let width = ui.available_width();
    let height = 96.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    // Mini OLED glass display (r 74-style housing with thin dark bezel).
    let outer = Rect::from_min_size(rect.min, Vec2::new(width, 58.0));
    let glass = oled::paint_mini_glass(painter, outer);
    if glass.width() > 24.0 {
        // Eyebrow: small lamp + engraved "ROUTE" on glass.
        let recording = app.state == EngineState::Recording;
        oled::paint_glass_readout(
            painter,
            Rect::from_min_max(
                Pos2::new(glass.left(), glass.top()),
                Pos2::new(glass.right(), glass.center().y + 2.0),
            ),
            Some((
                if recording {
                    hw::REC_DOT
                } else {
                    hw::SIGNAL_OK
                },
                true,
                if recording { 1.0 } else { 0.55 },
            )),
            "ROUTE",
            8.0,
            glass.left() + 12.0,
        );
        // Route value: Space Mono on glass, ellipsized.
        let font = theme::mono(11.0);
        let text = ellipsize(ui, &route, &font, (glass.width() - 28.0).max(20.0));
        painter.with_clip_rect(glass).text(
            Pos2::new(glass.left() + 14.0, glass.top() + glass.height() * 0.64),
            Align2::LEFT_CENTER,
            text,
            font,
            hw::INK_READOUT,
        );
    }

    // Below the glass: graphite keycap + engraved caption.
    let row_y = rect.top() + 58.0 + 10.0;
    let legend = app.settings.general.dictation_hotkey.clone();
    let font = theme::mono(10.0);
    let galley = painter.layout_no_wrap(legend.clone(), font, hw::GRAPHITE_LABEL);
    let key_w = (galley.size().x + 14.0).max(26.0);
    let key_rect = Rect::from_min_size(Pos2::new(rect.left(), row_y + 4.0), Vec2::new(key_w, 20.0));
    theme::keycap(painter, key_rect, &legend);
    painter.text(
        Pos2::new(key_rect.right() + theme::S6, key_rect.center().y),
        Align2::LEFT_CENTER,
        "DICTATE",
        theme::label_font(9.5),
        hw::LABEL_INK,
    );
    if hovered {
        painter.rect_stroke(
            outer.expand(1.5),
            CornerRadius::same(theme::RADIUS_MD),
            Stroke::new(1.2_f32, with_alpha(hw::ACCENT, 0.45)),
            egui::StrokeKind::Outside,
        );
    }

    if response.clicked() {
        app.ui.pane = Pane::Dictate;
    }
}

fn rail_section_label(ui: &mut Ui, text: &str) {
    ui.add_space(theme::S6);
    micro_caption(ui, text);
    ui.add_space(theme::S4);
}

fn micro_caption(ui: &mut Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text.to_uppercase())
                .font(theme::mono(9.0))
                .color(theme::TEXT_MUTED)
                .extra_letter_spacing(0.8),
        )
        .selectable(false)
        .wrap(),
    );
}

fn draw_pane_icon(painter: &egui::Painter, center: Pos2, pane: Pane, color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::splat(icons::ICON_SIZE));
    icons::draw(painter, rect, icons::pane_icon(pane), color);
}

fn pane_name(pane: Pane) -> &'static str {
    match pane {
        Pane::Dictate => "Dictate",
        Pane::History => "History",
        Pane::Vocabulary => "Vocabulary",
        Pane::Modes => "Modes",
        Pane::Meetings => "Meetings",
        Pane::Capture => "Capture",
        Pane::Models => "Models & APIs",
        Pane::Labs => "Labs",
        Pane::Settings => "Settings",
        Pane::About => "About",
    }
}

fn nav_item(app: &mut BerlivoApp, ui: &mut Ui, pane: Pane) {
    let selected = app.ui.pane == pane;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Right gutter reserved for the history count or the meeting lamp.
    let badge_w = match pane {
        Pane::History => 34.0,
        Pane::Meetings if app.meeting_recorder.is_some() => 24.0,
        _ => 10.0,
    };
    let label_font = if selected {
        theme::sans_bold(12.5)
    } else {
        theme::sans(12.5)
    };
    let icon_center = Pos2::new(rect.left() + 19.0, rect.center().y);
    let text_x = rect.left() + 36.0;
    let text = ellipsize(
        ui,
        pane_name(pane),
        &label_font,
        (rect.right() - badge_w - text_x).max(24.0),
    );

    let (ink, icon_ink) = if selected || hovered {
        (theme::TEXT_PRIMARY, theme::TEXT_PRIMARY)
    } else {
        (theme::TEXT_SECONDARY, theme::TEXT_SECONDARY)
    };

    {
        let painter = ui.painter();
        if selected {
            // Recessed aluminum plate + record-red indicator bar.
            theme::nav_active(painter, rect, theme::RADIUS_CONTROL);
        } else if hovered {
            painter.rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS_CONTROL),
                with_alpha(hw::SURFACE_BORDER_INK, 0.06),
            );
        }
        draw_pane_icon(painter, icon_center, pane, icon_ink);
        painter.with_clip_rect(rect).text(
            Pos2::new(text_x, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            label_font,
            ink,
        );
    }

    match pane {
        Pane::History => {
            let count = app.history.entries.len();
            if count > 0 {
                ui.painter().text(
                    Pos2::new(rect.right() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    theme::mono(10.5),
                    if selected {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    },
                );
            }
        }
        Pane::Meetings if app.meeting_recorder.is_some() => {
            theme::led_dot(
                ui.painter(),
                Pos2::new(rect.right() - 15.0, rect.center().y),
                theme::SIGNAL_ORANGE,
                true,
            );
        }
        _ => {}
    }

    if response.clicked() {
        app.ui.pane = pane;
    }
}

// ---------------------------------------------------------------------------
// Command palette (Ctrl+K)

fn command_palette(app: &mut BerlivoApp, ctx: &egui::Context) {
    let ctrl_k = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K));
    if ctrl_k {
        app.ui.palette_open = !app.ui.palette_open;
    }
    if !app.ui.palette_open {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.ui.palette_open = false;
        return;
    }
    let targets: Vec<(&str, Pane, &str)> = vec![
        (
            "Dictate",
            Pane::Dictate,
            "deck vu rec sensitivity shortcut scratchpad live text",
        ),
        (
            "History",
            Pane::History,
            "transcripts stats recordings re-transcribe playback fix output",
        ),
        (
            "Vocabulary",
            Pane::Vocabulary,
            "terms sounds like spellings boost csv",
        ),
        (
            "Modes",
            Pane::Modes,
            "global apps websites replacements transformations speech model prompt",
        ),
        (
            "Meetings",
            Pane::Meetings,
            "calls loopback diarization notes chapters tags summaries import audio",
        ),
        (
            "Capture",
            Pane::Capture,
            "screenshots countdown copy only history capture shortcut",
        ),
        (
            "Models & APIs",
            Pane::Models,
            "groq gemini keys quota fallback routing smart code switching filter sort",
        ),
        (
            "Labs",
            Pane::Labs,
            "experimental labs hud lab custom transforms sounds hide naive status",
        ),
        (
            "Settings",
            Pane::Settings,
            "shortcuts audio microphone output chinese script history theme startup updates API",
        ),
        (
            "About",
            Pane::About,
            "version update whats new changelog activity credits data paths logs",
        ),
    ];
    let mut jump: Option<Pane> = None;
    let opened_now = ctrl_k;
    let content_w = PALETTE_W - 2.0 * theme::S16;
    egui::Area::new(egui::Id::new("berlivo-palette"))
        .anchor(Align2::CENTER_TOP, [0.0, 74.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let slot = ui.painter().add(egui::Shape::Noop);
            let out = Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(Margin::same(theme::S16 as i8))
                .show(ui, |ui| {
                    ui.set_width(content_w);
                    let search = labeled_search(
                        ui,
                        "palette-search",
                        "Search",
                        &mut app.ui.settings_search,
                        "Jump to a pane or setting…",
                        content_w,
                    );
                    if opened_now {
                        search.request_focus();
                    }
                    ui.add_space(theme::S12);
                    hairline(ui);
                    ui.add_space(theme::S4);

                    let q = app.ui.settings_search.trim().to_lowercase();
                    let mut any = false;
                    for (index, (name, pane, keywords)) in targets.iter().enumerate() {
                        if !q.is_empty()
                            && !name.to_lowercase().contains(&q)
                            && !keywords
                                .split_whitespace()
                                .any(|k| k.contains(&q) || q.contains(k))
                        {
                            continue;
                        }
                        any = true;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(content_w, 32.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(theme::RADIUS_CONTROL),
                                with_alpha(hw::SURFACE_BORDER_INK, 0.07),
                            );
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if index > 0 {
                            materials::seam_h(ui.painter(), rect.left(), rect.right(), rect.top());
                        }

                        let id = format!("{pane:?}").to_lowercase();
                        let id_font = theme::mono(10.0);
                        let id_w = ui
                            .painter()
                            .layout_no_wrap(id.clone(), id_font.clone(), theme::TEXT_MUTED)
                            .size()
                            .x;
                        let name_font = theme::sans(13.0);
                        let name_text =
                            ellipsize(ui, name, &name_font, (rect.width() - id_w - 28.0).max(40.0));
                        ui.painter().text(
                            Pos2::new(rect.left() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            name_text,
                            name_font,
                            theme::TEXT_PRIMARY,
                        );
                        ui.painter().text(
                            Pos2::new(rect.right() - 10.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            id,
                            id_font,
                            theme::TEXT_MUTED,
                        );
                        if resp.clicked() {
                            jump = Some(*pane);
                        }
                    }
                    if !any {
                        ui.add_space(theme::S8);
                        label(
                            ui,
                            "No matching pane. Try: audio, meetings, capture, history, labs.",
                            12.0,
                            theme::TEXT_SECONDARY,
                            false,
                        );
                    }
                    ui.add_space(theme::S8);
                });
            let rect = out.response.rect;
            let shapes = materials::floating_panel_shapes(ui.ctx(), rect, theme::RADIUS_CARD);
            ui.painter().set(slot, egui::Shape::Vec(shapes));
        });
    if let Some(pane) = jump {
        app.ui.pane = pane;
        app.ui.palette_open = false;
        app.ui.settings_search.clear();
    }
}

// ---------------------------------------------------------------------------
// Onboarding

fn onboarding_overlay(app: &mut BerlivoApp, ctx: &egui::Context) {
    let Some(step) = app.ui.onboarding_step else {
        return;
    };

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("onboarding-scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            materials::scrim(ui.painter(), rect);
        });

    egui::Window::new("berlivo-onboarding")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(620.0)
        .frame(Frame::new().fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            let slot = ui.painter().add(egui::Shape::Noop);
            let out = Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(Margin::same(theme::S24 as i8))
                .show(ui, |ui| {
                    ui.set_width(552.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S12;
                        let (logo, _) =
                            ui.allocate_exact_size(Vec2::new(132.0, 30.0), Sense::hover());
                        title::paint_title(ui.painter(), logo, hw::LOGO_OUTLINE);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = theme::S2;
                            label(ui, "Welcome to Berlivo", 20.0, theme::TEXT_PRIMARY, true);
                            micro_caption(ui, &format!("Step {} of 4", step + 1));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_button(ui, "Skip").clicked() {
                                app.ui.onboarding_step = None;
                                app.settings.general.onboarding_complete = true;
                                app.save_settings();
                            }
                        });
                    });
                    ui.add_space(theme::S16);
                    hairline(ui);
                    ui.add_space(theme::S16);

                    match step {
                        0 => {
                            label(
                                ui,
                                "Cloud dictation that feels instant.",
                                17.0,
                                theme::TEXT_PRIMARY,
                                true,
                            );
                            ui.add_space(theme::S12);
                            for (number, (title, desc)) in [
                                ("Groq + Gemini harness", "Whisper large-v3-turbo for speed and Gemini Transcribe 1 for mixed Indonesian/English, with configurable fallback."),
                                ("Clean text, every time", "Filler removal, spoken punctuation, tech terms, vocabulary, modes and AI rewrites run before text lands at your cursor."),
                                ("Pure Rust, light and fast", "A small native desktop app with its own installer, silent per-user updates and a local CLI/MCP surface."),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let row_w = ui.available_width();
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::S16;
                                    // Fixed number column so titles and copy align on one grid.
                                    let (num_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(28.0, 20.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().text(
                                        Pos2::new(num_rect.left(), num_rect.top() + 3.0),
                                        Align2::LEFT_TOP,
                                        format!("{:02}", number + 1),
                                        theme::mono_bold(10.5),
                                        theme::TEXT_MUTED,
                                    );
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = theme::S4;
                                        ui.set_width((row_w - 28.0 - theme::S16).max(160.0));
                                        ui.add_space(1.0);
                                        label(ui, title, 14.0, theme::TEXT_PRIMARY, true);
                                        prose(ui, desc, 12.5, theme::TEXT_SECONDARY);
                                    });
                                });
                                ui.add_space(theme::S20);
                            }
                        }
                        1 => {
                            label(
                                ui,
                                "Connect your speech providers",
                                17.0,
                                theme::TEXT_PRIMARY,
                                true,
                            );
                            ui.add_space(theme::S6);
                            prose(
                                ui,
                                "Your keys are stored locally with Windows DPAPI encryption. Nothing is committed to the repository.",
                                12.5,
                                theme::TEXT_SECONDARY,
                            );
                            ui.add_space(theme::S16);
                            let secrets = app.secrets_store.load();
                            for provider in ProviderId::BUILTIN {
                                let status = secrets.status(provider.clone());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::S8;
                                    status_dot(
                                        ui,
                                        if status.configured {
                                            theme::STATUS_READY
                                        } else {
                                            theme::STATUS_WARN
                                        },
                                    );
                                    label(ui, provider.display_name(), 13.0, theme::TEXT_PRIMARY, true);
                                    label(
                                        ui,
                                        if status.configured {
                                            format!("Key saved · {}", status.masked)
                                        } else {
                                            "No key yet — add one in Models & APIs".to_owned()
                                        },
                                        12.0,
                                        theme::TEXT_SECONDARY,
                                        false,
                                    );
                                });
                                ui.add_space(theme::S8);
                            }
                            ui.add_space(theme::S8);
                            if secondary_button(ui, "Open Models & APIs to add keys").clicked() {
                                app.ui.pane = Pane::Models;
                                app.ui.onboarding_step = None;
                                app.settings.general.onboarding_complete = true;
                                app.save_settings();
                            }
                        }
                        2 => {
                            label(
                                ui,
                                "One shortcut does the talking",
                                17.0,
                                theme::TEXT_PRIMARY,
                                true,
                            );
                            ui.add_space(theme::S6);
                            prose(
                                ui,
                                "Hold the shortcut, speak, release. Double-tap quickly for hands-free, then press again to finish. Or switch to Toggle in Settings.",
                                12.5,
                                theme::TEXT_SECONDARY,
                            );
                            ui.add_space(theme::S16);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = theme::S8;
                                keycap_widget(ui, &app.settings.general.dictation_hotkey);
                                label(ui, "hold or toggle to dictate", 13.0, theme::TEXT_PRIMARY, false);
                            });
                            ui.add_space(theme::S8);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = theme::S8;
                                keycap_widget(ui, &app.settings.general.cancel_hotkey);
                                label(ui, "cancel while recording", 13.0, theme::TEXT_PRIMARY, false);
                            });
                            ui.add_space(theme::S12);
                            prose(
                                ui,
                                "When Berlivo's own window is focused, dictation lands in the Scratchpad on the Dictate page — handy for trying things.",
                                12.0,
                                theme::TEXT_SECONDARY,
                            );
                            ui.add_space(theme::S8);
                            prose(
                                ui,
                                "Closing the window hides Berlivo to the system tray so your shortcut keeps working. Left-click the tray icon to reopen it, or right-click for Start / Stop dictation and Quit.",
                                12.0,
                                theme::TEXT_SECONDARY,
                            );
                        }
                        _ => {
                            label(
                                ui,
                                "You're ready to dictate.",
                                17.0,
                                theme::TEXT_PRIMARY,
                                true,
                            );
                            ui.add_space(theme::S6);
                            prose(
                                ui,
                                "Press the shortcut anywhere, or click Start dictation. Every dictation is saved to History with its raw and final text; meet Meetings and Labs whenever you're curious.",
                                12.5,
                                theme::TEXT_SECONDARY,
                            );
                            ui.add_space(theme::S12);
                            label(
                                ui,
                                "Replay this tour any time from About.",
                                11.5,
                                theme::TEXT_SECONDARY,
                                false,
                            );
                        }
                    }

                    ui.add_space(theme::S24);
                    hairline(ui);
                    ui.add_space(theme::S12);
                    ui.horizontal(|ui| {
                        if step > 0 && secondary_button(ui, "Back").clicked() {
                            app.ui.onboarding_step = Some(step - 1);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if step < 3 {
                                if primary_button(ui, "Continue").clicked() {
                                    app.ui.onboarding_step = Some(step + 1);
                                }
                            } else if primary_button(ui, "Start using Berlivo").clicked() {
                                app.ui.onboarding_step = None;
                                app.settings.general.onboarding_complete = true;
                                app.save_settings();
                            }
                        });
                    });
                });
            let rect = out.response.rect;
            let shapes = materials::floating_panel_shapes(ui.ctx(), rect, theme::RADIUS_CARD);
            ui.painter().set(slot, egui::Shape::Vec(shapes));
        });
}

/// Keycap widget used by the rail/sidebar brand area (kept for reuse).
#[allow(dead_code)]
fn keycap_widget(ui: &mut Ui, legend: &str) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(legend.to_owned(), theme::mono(10.5), hw::GRAPHITE_LABEL);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 14.0, 22.0), Sense::hover());
    theme::keycap(ui.painter(), rect, legend);
    response
}
