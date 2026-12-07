//! Apps > Installed: the Microsoft Edge row. Remove Edge where Microsoft allows it, then its leftovers, and its
//! browsing data as a separate choice.

use eframe::egui::{RichText, Ui};

use super::components::*;
use crate::app::state::{Action, Confirm};
use crate::app::App;
use crate::uninstaller::edge;

fn size(paths: &[std::path::PathBuf]) -> u64 {
    paths
        .iter()
        .map(|p| if p.is_dir() { crate::uninstaller::installed_apps::dir_size(p) } else { std::fs::metadata(p).map_or(0, |m| m.len()) })
        .sum()
}

impl App {
    pub(crate) fn edge_section(&mut self, ui: &mut Ui) {
        let (admin, busy) = (self.admin, self.edge.job.running());
        let (installed, leftovers, data, default) = self
            .edge
            .view
            .get_or_insert_with(|| (edge::detect(), edge::leftovers(), edge::browsing_data(), edge::is_default_browser()))
            .clone();
        if installed.is_none() && leftovers.is_empty() && data.is_none() {
            return; // nothing of Edge left
        }
        let mut action = None;
        section(ui, "Microsoft Edge", |ui| {
            if busy {
                progress(ui, "Working…");
            }
        });
        group(ui, |ui| {
            let mut i = 0;
            if let Some(e) = &installed {
                let title = RichText::new(format!("Microsoft Edge {}", e.version)).color(TEXT);
                if !e.allowed {
                    setting_row(ui, i, title, "Microsoft only lets you remove Edge in the EEA. Kestrel doesn't force it: forced removal breaks Windows features, and Windows Update brings Edge back.", |_| {});
                } else {
                    let desc = if default {
                        "Edge is your default browser. Choose another one first, then remove Edge."
                    } else {
                        "Microsoft lets you remove Edge here. Its program folder and shortcuts go too. WebView2, which other apps use, stays."
                    };
                    setting_row(ui, i, title, desc, |ui| {
                        let enabled = admin && !busy && !default;
                        let hover = if !admin {
                            "Needs administrator rights."
                        } else if default {
                            "Make another browser the default first."
                        } else {
                            "Wait for the current task."
                        };
                        if row_button(ui, enabled, "Remove Edge…").on_disabled_hover_text(hover).clicked() {
                            action = Some(Confirm {
                                title: "Remove Microsoft Edge?".into(),
                                body: format!(
                                    "Kestrel runs Edge's own uninstaller (the same one Windows Settings uses), then deletes Edge's program folder and its shortcuts.\n\n\
                                     Kept: WebView2 and Edge Update, which other apps need, and your Edge browsing data (favorites, passwords, history), which you can delete separately afterwards.\n\n\
                                     To get Edge back later: Apps > Get apps, search for Microsoft Edge. Version {}.",
                                    e.version
                                ),
                                warning: Some("Links that open \"in Edge\" (some Windows help and widgets pages) open in your default browser or not at all.".into()),
                                ok: "Remove Edge",
                                action: Action::RemoveEdge,
                            });
                        }
                        if default && row_button(ui, true, "Default apps").clicked() {
                            crate::system::open_uri("ms-settings:defaultapps");
                        }
                    });
                }
                i += 1;
            }
            if !leftovers.is_empty() {
                let desc = format!("{} shortcuts and folders, {}", leftovers.len(), fmt_bytes(size(&leftovers)));
                setting_row(ui, i, RichText::new("Edge leftovers").color(TEXT), &desc, |ui| {
                    if row_button(ui, !busy, "Remove…").clicked() {
                        let list: Vec<String> = leftovers.iter().map(|p| format!("• {}", p.display())).collect();
                        action = Some(Confirm {
                            title: "Remove Edge's leftovers?".into(),
                            body: format!("{}\n\nFiles in use are left alone. Links are never followed.", list.join("\n")),
                            warning: None,
                            ok: "Remove",
                            action: Action::RemoveEdgeLeftovers(leftovers.clone()),
                        });
                    }
                });
                i += 1;
            }
            if let Some(dir) = &data {
                let desc = format!("Favorites, saved passwords, history and extensions, {}.", fmt_bytes(size(std::slice::from_ref(dir))));
                setting_row(ui, i, RichText::new("Edge's browsing data").color(TEXT), &desc, |ui| {
                    if row_button(ui, !busy, "Delete…").clicked() {
                        action = Some(Confirm {
                            title: "Delete Edge's browsing data?".into(),
                            body: format!(
                                "{}\n\nThis deletes Edge's favorites, saved passwords, history, cookies and extensions on this PC. Anything synced to your Microsoft account stays there.",
                                dir.display()
                            ),
                            warning: Some("This can't be undone. Export your favorites and passwords first if you want to keep them.".into()),
                            ok: "Delete",
                            action: Action::RemoveEdgeLeftovers(vec![dir.clone()]),
                        });
                    }
                });
            }
        });
        if let Some(c) = action {
            self.confirm = Some(c);
        }
    }
}
