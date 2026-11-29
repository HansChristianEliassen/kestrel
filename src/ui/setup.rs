//! Settings > Your setup: export to a file, and import with a review list.

use eframe::egui::{RichText, Ui};

use super::components::*;
use crate::app::state::SetupDone;
use crate::app::App;
use crate::setup::{self, Kind};

impl App {
    pub(crate) fn setup_section(&mut self, ui: &mut Ui, admin: bool) {
        let busy = self.setup.job.running();
        let (mut export, mut import) = (false, false);
        section(ui, "Your setup", |ui| {
            if busy {
                progress(ui, "Working…");
            }
        });
        group(ui, |ui| {
            setting_row(
                ui,
                0,
                RichText::new("Export my setup").color(TEXT),
                "Saves which Kestrel settings are on, the services and startup apps Kestrel turned off, and your Game Mode setup to a file. Use it after reinstalling Windows or on another PC.",
                |ui| export = button(ui, !busy, "Export…").clicked(),
            );
            setting_row(
                ui,
                1,
                RichText::new("Import a setup").color(TEXT),
                "Reads an exported file and shows what it would change on this PC before anything changes. Restore everything still puts it all back.",
                |ui| import = button(ui, !busy && self.setup.review.is_none(), "Import…").clicked(),
            );
        });
        if export {
            if let Some(path) = crate::system::save_text("Export my setup", "Kestrel setup.txt") {
                self.setup.job.start(ui.ctx(), move || {
                    let text = setup::export(env!("CARGO_PKG_VERSION"));
                    SetupDone::Exported(std::fs::write(&path, text).map(|()| path).map_err(|e| format!("Couldn't save the file: {e}")))
                });
            }
        }
        if import {
            if let Some(path) = crate::system::pick_text("Import a setup") {
                let build = self.build;
                self.setup.job.start(ui.ctx(), move || {
                    SetupDone::Review(
                        std::fs::read_to_string(&path)
                            .map_err(|e| format!("Couldn't read the file: {e}"))
                            .and_then(|text| setup::review(&text, build)),
                    )
                });
            }
        }
        self.setup_review(ui, admin, busy);
    }

    fn setup_review(&mut self, ui: &mut Ui, admin: bool, busy: bool) {
        let Some(items) = &mut self.setup.review else { return };
        let needs_admin = items.iter().any(|i| match &i.kind {
            Kind::Tweak(t) => t.needs_admin(),
            Kind::Service(_) => true,
            _ => false,
        });
        ui.add_space(S3);
        info_bar(ui, Status::Neutral, &format!("{} change(s) for this PC. Untick what you don't want.", items.len()), |_| {});
        if needs_admin && !admin {
            ui.add_space(S2);
            info_bar(
                ui,
                Status::Caution,
                "Some of these need administrator rights (Settings > Restart as administrator); without them they're skipped.",
                |_| {},
            );
        }
        ui.add_space(S2);
        group(ui, |ui| {
            for (i, item) in items.iter_mut().enumerate() {
                row(ui, i, |ui| {
                    checkbox(ui, &mut item.ticked, RichText::new(&item.label).color(TEXT));
                });
            }
        });
        ui.add_space(S2);
        let ticked = items.iter().filter(|i| i.ticked).count();
        let (mut apply, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            apply = button(ui, !busy && ticked > 0, &format!("Apply ({ticked})")).clicked();
            cancel = button(ui, !busy, "Cancel").clicked();
        });
        if apply {
            let items = self.setup.review.take().unwrap_or_default();
            self.setup.job.start(ui.ctx(), move || SetupDone::Applied(setup::apply(&items)));
        } else if cancel {
            self.setup.review = None;
        }
    }
}
