//! Drivers: every device, the newer official drivers found for it (Windows Update and the Microsoft Update
//! Catalog), tick and install with a restore point, and Revert for what Kestrel changed. Plus the graphics driver.

use std::sync::atomic::Ordering::Relaxed;

use eframe::egui::{vec2, Align, Label, Layout, RichText, Ui};

use super::components::*;
use super::upgrades::{apply_tick, plural, tick};
use crate::app::state::{Action, Confirm};
use crate::app::App;
use crate::system::relaunch_as_admin;
use crate::upgrade::devices::{sensitive, Candidate, Device, Found, Source};

fn source_name(c: &Candidate) -> &'static str {
    match c.source {
        Source::WindowsUpdate(_) => "Windows Update",
        Source::Catalog(_) => "Microsoft Update Catalog",
    }
}

fn install_confirm(picked: Vec<(Device, Candidate)>) -> Confirm {
    let list: Vec<String> = picked.iter().map(|(d, c)| format!("• {}: {} ({})", d.name, c.version_or_date(), source_name(c))).collect();
    let storage = picked.iter().any(|(d, _)| sensitive(&d.class));
    Confirm {
        title: if picked.len() == 1 { "Install this driver?".into() } else { format!("Install {} drivers?", picked.len()) },
        body: format!(
            "{}\n\nKestrel creates a restore point first. Only drivers signed by Microsoft's hardware program are installed, and Windows itself refuses one it ranks lower than the current driver. \
             The screen or network may drop for a moment while a driver installs.\n\nEach driver can be put back with Revert on this page, or Roll Back Driver in Device Manager.",
            list.join("\n")
        ),
        warning: Some(if storage {
            "Includes a storage or system driver. If Windows won't start afterwards, use System Restore from the recovery screen. Windows may also need a restart; Kestrel never restarts for you.".into()
        } else {
            "Windows may need a restart to finish. Kestrel never restarts the PC for you.".into()
        }),
        ok: "Install",
        action: Action::InstallDrivers(picked),
    }
}

impl App {
    /// The chipset maker's package and the motherboard maker's support page.
    fn chipset_section(&mut self, ui: &mut Ui) {
        use crate::upgrade::chipset::{amd_page, board_page, detect};
        let admin = self.admin;
        let busy = self.upgrades.device_scan.running() || self.upgrades.driver_install.running();
        let p = self.upgrades.platform.get_or_insert_with(detect).clone();
        let mut pick = false;
        section(ui, "Chipset and motherboard", |_| {});
        group(ui, |ui| {
            let mut i = 0;
            match p.cpu.as_str() {
                "AMD" => {
                    let model = p.chipset.as_ref().map_or("AMD chipset".to_string(), |c| format!("AMD {} chipset", c.0));
                    let desc = match &p.amd_package {
                        Some(v) => format!("AMD Chipset Software {v} installed. AMD's page has the newest version."),
                        None => "AMD Chipset Software isn't installed; Windows added AMD's chipset drivers one by one. AMD's package installs them all, plus AMD's power settings for Ryzen.".into(),
                    };
                    setting_row(ui, i, RichText::new(model).color(TEXT), &desc, |ui| {
                        pick = row_button(ui, admin && !busy, "Install file…")
                            .on_hover_text("Choose the AMD Chipset Software file you downloaded from AMD's page.")
                            .on_disabled_hover_text(if admin {
                                "Wait for the current check or install."
                            } else {
                                "Needs administrator rights."
                            })
                            .clicked();
                        let url = p.chipset.as_ref().map_or("https://www.amd.com/en/support/download/drivers.html".to_string(), amd_page);
                        if row_button(ui, true, "AMD's page").on_hover_text(&url).clicked() {
                            crate::system::open_uri(&url);
                        }
                    });
                    i += 1;
                }
                "Intel" => {
                    setting_row(
                        ui,
                        i,
                        RichText::new("Intel chipset").color(TEXT),
                        "Intel's chipset parts (Management Engine, Serial IO and the like) are checked with the devices below. Intel Driver & Support Assistant also finds Intel's newest drivers.",
                        |ui| {
                            if row_button(ui, true, "Intel's tool").clicked() {
                                crate::system::open_uri("https://www.intel.com/content/www/us/en/support/detect.html");
                            }
                        },
                    );
                    i += 1;
                }
                _ => {}
            }
            if !p.board.is_empty() {
                let title = format!("{} {}", p.board_maker, p.board);
                setting_row(
                    ui,
                    i,
                    RichText::new(title.trim()).color(TEXT),
                    "BIOS updates and the board maker's own drivers and tools.",
                    |ui| {
                        if let Some(url) = board_page(&p.board_maker, &p.board) {
                            if row_button(ui, true, "Support page").on_hover_text(&url).clicked() {
                                crate::system::open_uri(&url);
                            }
                        }
                    },
                );
            }
        });
        ui.add_space(S2);
        caption(ui, "AMD doesn't allow apps to download its chipset package, so get it from AMD's page. Kestrel checks AMD's signature on the file, makes a restore point and runs AMD's installer; every driver it changes can be reverted below.");
        if pick {
            if let Some(path) = crate::system::pick_exe("Choose the AMD Chipset Software file you downloaded") {
                self.confirm = Some(Confirm {
                    title: "Install AMD Chipset Software?".into(),
                    body: format!(
                        "{path}\n\nKestrel checks that AMD signed this file, creates a restore point and saves every device's current driver. Then AMD's installer opens: follow its steps. Each driver it changes shows under Changed by Kestrel, with Revert."
                    ),
                    warning: Some("AMD's installer may ask for a restart. Kestrel never restarts the PC for you.".into()),
                    ok: "Install",
                    action: Action::InstallAmdPackage(path.into()),
                });
            }
        }
    }

    pub(crate) fn drivers_tab(&mut self, ui: &mut Ui) {
        self.chipset_section(ui);
        let admin = self.admin;
        let up = &mut self.upgrades;
        if up.driver_backups.is_none() {
            up.driver_backups = Some(
                crate::utils::backup::with_prefix("driver:")
                    .into_iter()
                    .map(|(instance, saved)| (instance, saved.split('|').next().unwrap_or("").to_string()))
                    .collect(),
            );
        }
        let (scanning, installing) = (up.device_scan.running(), up.driver_install.running());
        let busy = scanning || installing;
        let mut check = false;
        section(ui, "Device drivers", |ui| {
            if scanning {
                let (d, t) = (up.scan_done.load(Relaxed), up.scan_total.load(Relaxed));
                progress(ui, &if t > 0 { format!("Checking {d} of {t} devices") } else { "Listing devices".into() });
            } else if up.devices.is_some() && !installing {
                check = link(ui, "Check again").clicked();
            }
        });
        if up.restart_needed {
            info_bar(ui, Status::Caution, "Restart Windows to finish installing drivers.", |_| {});
            ui.add_space(S2);
        }
        if installing {
            info_bar(
                ui,
                Status::Neutral,
                "Creating a restore point, then downloading, checking and installing. This can take several minutes.",
                |ui| {
                    ui.add(eframe::egui::Spinner::new().size(14.0).color(TEXT_2));
                },
            );
            ui.add_space(S2);
        }
        for note in &up.device_notes {
            info_bar(ui, Status::Caution, note, |_| {});
            ui.add_space(S2);
        }
        let newer: Vec<&Found> = up.devices.iter().flatten().filter(|f| !f.candidates.is_empty()).collect();
        let mut restart = false;
        if !admin && (!newer.is_empty() || up.driver_backups.as_ref().is_some_and(|b| !b.is_empty())) {
            info_bar(ui, Status::Caution, "Installing or reverting drivers needs administrator rights.", |ui| {
                restart = row_button(ui, true, "Restart as administrator").clicked();
            });
            ui.add_space(S2);
        }

        let mut install: Option<Vec<(Device, Candidate)>> = None;
        let mut revert: Option<String> = None;
        let mut toggled = None;
        match &up.devices {
            None => {
                group(ui, |ui| {
                    if scanning {
                        row(ui, 0, |ui| {
                            progress(ui, "Reading this PC's devices, then asking Windows Update and the Microsoft Update Catalog…")
                        });
                    } else {
                        setting_row(
                            ui,
                            0,
                            RichText::new("Not checked yet").color(TEXT),
                            "Lists every device and looks for newer official drivers: Windows Update, including the optional drivers Windows doesn't install by itself, and the Microsoft Update Catalog. Checking only looks; it takes a few minutes, because Microsoft only answers a few searches at a time.",
                            |ui| check = accent_button(ui, true, "Check for drivers").clicked(),
                        );
                    }
                });
            }
            Some(all) => {
                let missing: Vec<&Found> = all.iter().filter(|f| f.device.missing_driver()).collect();
                if !missing.is_empty() {
                    section(ui, "Missing drivers", |_| {});
                    group(ui, |ui| {
                        for (i, f) in missing.iter().enumerate() {
                            let found = f
                                .candidates
                                .first()
                                .map_or("No official driver found. Check the device maker's support page.".to_string(), |c| {
                                    format!("{} available from {}", c.version_or_date(), source_name(c))
                                });
                            setting_row_note(ui, i, Some(Status::Caution), RichText::new(&f.device.name).color(TEXT), &found, None, |ui| {
                                if !f.candidates.is_empty() {
                                    tick(ui, &up.drivers_selected, &f.device.instance, !busy, &mut toggled);
                                }
                            });
                        }
                    });
                }
                section(ui, "Newer drivers found", |_| {});
                let picked: Vec<&Found> = newer.iter().filter(|f| up.drivers_selected.contains(&f.device.instance)).copied().collect();
                if !picked.is_empty() && !busy {
                    info_bar(ui, Status::Neutral, &format!("{} selected.", plural(picked.len(), "driver")), |ui| {
                        if row_button(ui, admin, "Install selected").on_disabled_hover_text("Needs administrator rights.").clicked() {
                            install = Some(picked.iter().map(|f| (f.device.clone(), f.candidates[0].clone())).collect());
                        }
                    });
                    ui.add_space(S2);
                }
                group(ui, |ui| {
                    let list: Vec<&&Found> = newer.iter().filter(|f| !f.device.missing_driver()).collect();
                    if list.is_empty() {
                        empty_state(ui, "Every device is up to date", "No newer official driver was found for this PC's devices.");
                    }
                    for (i, f) in list.iter().enumerate() {
                        let (d, c) = (&f.device, &f.candidates[0]);
                        row(ui, i, |ui| {
                            ui.horizontal(|ui| {
                                tick(ui, &up.drivers_selected, &d.instance, !busy, &mut toggled);
                                let left = ui.available_width() - 150.0;
                                ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(left);
                                    ui.add(Label::new(RichText::new(&d.name).color(TEXT)).truncate());
                                    let now = d.driver.as_ref().map_or("none".to_string(), |x| format!("{} ({}, {})", x.version, x.date, x.provider));
                                    caption(ui, format!("{} · now {now} → {} from {}", d.class, c.version_or_date(), source_name(c)));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if sensitive(&d.class) {
                                        status(ui, Status::Caution, "Storage or system").on_hover_text(
                                            "A wrong driver here can stop Windows from starting. Install only if you need this driver; it isn't ticked for you.",
                                        );
                                    }
                                });
                            });
                        });
                    }
                });
                let changed: Vec<(String, String, String)> = up
                    .driver_backups
                    .iter()
                    .flatten()
                    .map(|(instance, original)| {
                        let name = all.iter().find(|f| &f.device.instance == instance).map_or(instance.clone(), |f| f.device.name.clone());
                        (instance.clone(), name, original.clone())
                    })
                    .collect();
                if !changed.is_empty() {
                    section(ui, "Changed by Kestrel", |_| {});
                    group(ui, |ui| {
                        for (i, (instance, name, original)) in changed.iter().enumerate() {
                            let was = if original.is_empty() { "no driver before".to_string() } else { format!("was driver {original}") };
                            setting_row(ui, i, RichText::new(name).color(TEXT), &was, |ui| {
                                if row_button(ui, admin && !busy, "Revert").on_disabled_hover_text("Needs administrator rights.").clicked()
                                {
                                    revert = Some(instance.clone());
                                }
                            });
                        }
                    });
                }
                let up_to_date = all.len() - newer.len() - missing.iter().filter(|f| f.candidates.is_empty()).count();
                ui.add_space(S2);
                caption(ui, format!("{} other devices have no newer official driver, or use Windows' built-in drivers.", up_to_date));
            }
        }
        ui.add_space(S2);
        caption(
            ui,
            "Only Microsoft-signed drivers from Windows Update and the Microsoft Update Catalog. The NVIDIA graphics driver has its own tab here: NVIDIA driver.",
        );
        apply_tick(&mut up.drivers_selected, toggled);
        self.graphics_driver(ui);
        if check {
            self.check_driver_updates(ui.ctx());
        }
        if restart {
            if let Err(e) = relaunch_as_admin("drivers") {
                self.show_error("Restart as administrator", e);
            }
        }
        if let Some(picked) = install {
            self.confirm = Some(install_confirm(picked));
        }
        if let Some(instance) = revert {
            self.confirm = Some(Confirm {
                title: "Put back the earlier driver?".into(),
                body: "Windows rolls this device back to the driver it had before Kestrel changed it (Device Manager's Roll Back Driver). The device may drop for a moment.".into(),
                warning: None,
                ok: "Revert",
                action: Action::RevertDriver(instance),
            });
        }
    }
}
