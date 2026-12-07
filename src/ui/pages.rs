//! The single-area pages of the sidebar: Game Mode, Graphics, Network & input, Drivers and Health & tools.

use eframe::egui::{RichText, Ui};

use super::components::*;
use crate::app::state::{DriversTab, Page, ToolsTab};
use crate::app::App;
use crate::system::open_uri;

impl App {
    pub(crate) fn game_mode_screen(&mut self, ui: &mut Ui) {
        page_header(ui, "Game Mode", "Quiets your PC while you play; everything goes back when the game closes.");
        self.game_mode_page(ui);
    }

    /// Graphics settings only: what Kestrel finds about the card and screen is on Health & tools, the NVIDIA
    /// driver on Drivers.
    pub(crate) fn gpu_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Graphics", "Settings for your graphics card. Checks of the card and screen are under Health & tools.");
        self.settings_list(ui, Page::Gpu);
    }

    /// Network & input: the connection test, the mouse and controller test, and the settings for both.
    pub(crate) fn network_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Network & input", "Test your connection, mouse and controller, and keep uploads from competing with your games.");
        self.network_test(ui);
        self.input_test(ui);
        self.settings_list(ui, Page::Network);
    }

    /// Drivers: every device's driver, and the NVIDIA Driver Optimizer.
    pub(crate) fn drivers_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Drivers", "Newer official drivers for every device, the chipset, and the NVIDIA driver without its extras.");
        pivot(ui, &mut self.drivers_view, &[(DriversTab::Devices, "Devices"), (DriversTab::Nvidia, "NVIDIA driver")]);
        match self.drivers_view {
            DriversTab::Devices => self.drivers_tab(ui),
            DriversTab::Nvidia => self.driver_optimizer(ui),
        }
    }

    /// Ping, jitter and packet loss to the router and the internet, with what they mean.
    fn network_test(&mut self, ui: &mut Ui) {
        use crate::optimizer::network::{self, Stats};
        let busy = self.net.job.running();
        let mut run = false;
        section(ui, "Connection test", |_| {});
        ui.horizontal(|ui| {
            run = accent_button(ui, !busy, if self.net.last.is_some() { "Test again" } else { "Test connection" }).clicked();
            if busy {
                progress(ui, "Testing (about 4 seconds)…");
            }
        });
        ui.add_space(S2);
        caption(
            ui,
            "Pings your router and Cloudflare's 1.1.1.1. A game's own servers can be farther away; run it while nothing else downloads.",
        );
        if let Some(result) = &self.net.last {
            ui.add_space(S3);
            match result {
                Err(e) => info_bar(ui, Status::Caution, &format!("The test didn't run: {e}"), |_| {}),
                Ok(r) => {
                    let line = |s: &Stats| format!("{:.0} ms ping · {:.1} ms jitter · {:.0}% lost", s.avg_ms, s.jitter_ms, s.loss_pct());
                    group(ui, |ui| {
                        let mut n = 0;
                        if let Some((label, s)) = &r.router {
                            setting_row(ui, n, RichText::new(label).color(TEXT), &line(s), |_| {});
                            n += 1;
                        }
                        setting_row(ui, n, RichText::new(network::INTERNET.1).color(TEXT), &line(&r.internet), |_| {});
                    });
                    ui.add_space(S2);
                    for v in network::verdict(r) {
                        ui.label(RichText::new(v).color(TEXT));
                    }
                }
            }
        }
        if run {
            self.net.job.start(ui.ctx(), network::run);
        }
    }

    /// Mouse polling rate and controller report rate, measured while the user moves them. Read-only.
    fn input_test(&mut self, ui: &mut Ui) {
        use crate::optimizer::input;
        let busy = self.input.job.running();
        let mut start = None;
        section(ui, "Input test", |_| {});
        group(ui, |ui| {
            let rows = [
                (true, "Mouse polling rate", "Test mouse", "Move the mouse quickly in circles…", &self.input.mouse),
                (false, "Controller report rate", "Test controller", "Move both sticks…", &self.input.controller),
            ];
            for (i, (mouse, title, label, doing, last)) in rows.into_iter().enumerate() {
                let (lead, desc) = match last {
                    None if mouse => (None, format!("How often your mouse reports to Windows. Click Test mouse, then move it quickly in circles for {} seconds.", input::SECONDS)),
                    None => (None, format!("How often an Xbox-style controller reports to Windows. Click Test controller, then keep moving both sticks for {} seconds.", input::SECONDS)),
                    Some(Err(e)) => (Some(Status::Caution), e.clone()),
                    Some(Ok(r)) => (
                        Some(if r.steady_pct >= 85 { Status::Ok } else { Status::Caution }),
                        if mouse { input::mouse_text(r) } else { input::controller_text(r) },
                    ),
                };
                setting_row_note(ui, i, lead, RichText::new(title).color(TEXT), &desc, None, |ui| {
                    if busy && self.input.mouse_running == mouse {
                        progress(ui, doing);
                    } else if button(ui, !busy, label).clicked() {
                        start = Some(mouse);
                    }
                });
            }
        });
        if let Some(mouse) = start {
            self.input.mouse_running = mouse;
            self.input.job.start(ui.ctx(), move || (mouse, if mouse { input::mouse() } else { input::controller() }));
        }
    }

    pub(crate) fn tools_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Health & tools", "What Kestrel finds on this PC, what Windows runs, and a clean test to rule out other software.");
        pivot(
            ui,
            &mut self.tools_tab,
            &[(ToolsTab::Health, "Health checks"), (ToolsTab::Analysis, "System analysis"), (ToolsTab::CleanTest, "Clean test")],
        );
        match self.tools_tab {
            ToolsTab::Health => self.page_checks(ui, None),
            ToolsTab::Analysis => self.analysis_tab(ui),
            ToolsTab::CleanTest => self.clean_test_tab(ui),
        }
    }

    fn clean_test_tab(&mut self, ui: &mut Ui) {
        let (desc, label) = match self.clean.active {
            Some((s, a)) => (format!("On: {s} services and {a} startup apps are off. Measure your game, then end the test."), "End test"),
            None => (
                "Turns off other programs that start with Windows for one restart, so you can measure your game without them, then puts them back. Windows' own services, anti-cheat, launchers and hardware software stay on.".to_string(),
                "Start…",
            ),
        };
        let mut click = false;
        group(ui, |ui| {
            setting_row(ui, 0, RichText::new("Clean test").color(TEXT), &desc, |ui| {
                click = button(ui, !self.clean.run.running(), label).clicked();
            });
        });
        if click {
            match self.clean.active {
                Some(_) => self.clean.run.start(ui.ctx(), crate::cleantest::end),
                None => self.open_clean_test(ui.ctx()),
            }
        }
    }

    /// The status checks with these titles (all of them for None), with their links and fixes.
    pub(crate) fn page_checks(&mut self, ui: &mut Ui, titles: Option<&[&str]>) {
        let checking = self.gaming.checks_job.running();
        let mut recheck = false;
        section(ui, "Found on this PC", |ui| {
            if checking {
                progress(ui, "Checking");
            } else {
                recheck = link(ui, "Check again").clicked();
            }
        });
        let mut fix = None;
        group(ui, |ui| {
            let shown: Vec<_> = self.gaming.checks.iter().filter(|c| titles.is_none_or(|t| t.contains(&c.title))).collect();
            if shown.is_empty() {
                row(ui, 0, |ui| {
                    if checking || self.gaming.checks.is_empty() {
                        progress(ui, "Checking…");
                    } else {
                        ui.label(RichText::new("Nothing to report here.").color(TEXT_2));
                    }
                });
            }
            for (i, c) in shown.into_iter().enumerate() {
                let lead = if c.attention { Status::Caution } else { Status::Ok };
                setting_row_note(ui, i, Some(lead), RichText::new(c.title).color(TEXT), &c.detail, None, |ui| {
                    if let Some((label, uri)) = c.link {
                        if row_button(ui, true, label).clicked() {
                            open_uri(uri);
                        }
                    }
                    if !c.refresh_fix.is_empty() && row_button(ui, self.gaming.refresh_trial.is_none(), "Fix").clicked() {
                        fix = Some(c.refresh_fix.clone());
                    }
                });
            }
        });
        if recheck {
            self.gaming.checks_job.start(ui.ctx(), crate::optimizer::health::run);
        }
        if let Some(fixes) = fix {
            self.try_refresh_fix(fixes);
        }
    }
}
