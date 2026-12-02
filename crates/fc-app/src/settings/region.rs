//! Settings › Language and region (pen `O1xF8`): language, date format, time format, first day of the week, time
//! zone.

use super::rows;
use crate::app::FrankApp;
use eframe::egui::Ui;
use fc_core::remote::PrefsSet;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();
    // ponytail: only the time format is here; language, date format, week start and time zone are not built yet.
    let mut uses_24 = prefs.uses_24_hour_clock;
    rows::row(ui, "24 hour clock", "21:30 instead of 9:30 PM.", |ui| {
        if crate::widgets::switch(ui, &mut uses_24, "").changed() {
            set.uses_24_hour_clock = Some(uses_24);
        }
    });
    super::apply(app, &set);
}
