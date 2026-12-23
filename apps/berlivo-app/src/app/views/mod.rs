//! View modules and pane dispatch.

use eframe::egui::{self, Ui};

use super::{BerlivoApp, Pane};

pub(super) mod about;
pub(super) mod capture;
pub(super) mod common;
pub(super) mod dictate;
pub(super) mod history;
pub(super) mod hud;
pub(super) mod hud_soft;
pub(super) mod labs;
pub(super) mod meetings;
pub(super) mod models;
pub(super) mod modes;
pub(super) mod settings;
pub(super) mod shell;
pub(super) mod vocabulary;

use self::about::pane_about;
use self::capture::pane_capture;
use self::dictate::pane_dictate;
use self::history::pane_history;
use self::labs::pane_labs;
use self::meetings::pane_meetings;
use self::models::pane_models;
use self::modes::pane_modes;
use self::settings::pane_settings;
use self::vocabulary::pane_vocabulary;

pub(super) fn render_pane(app: &mut BerlivoApp, pane: Pane, ui: &mut Ui, _ctx: &egui::Context) {
    match pane {
        Pane::Dictate => pane_dictate(app, ui),
        Pane::History => pane_history(app, ui),
        Pane::Vocabulary => pane_vocabulary(app, ui),
        Pane::Modes => pane_modes(app, ui),
        Pane::Meetings => pane_meetings(app, ui),
        Pane::Capture => pane_capture(app, ui),
        Pane::Models => pane_models(app, ui),
        Pane::Labs => pane_labs(app, ui),
        Pane::Settings => pane_settings(app, ui),
        Pane::About => pane_about(app, ui),
    }
}
