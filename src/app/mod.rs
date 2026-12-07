#[cfg(debug_assertions)]
pub(crate) mod devshots;
pub mod state;

use eframe::egui;

use crate::cleaner::{clean_items, scan_all};
use crate::gamemode;
use crate::optimizer::{games, health, Preset, Tweak};
use crate::system::{create_restore_point, is_admin, windows_build};
use crate::ui::components::{
    accent_button, button, confirm, dialog, dialog_buttons, dialog_title, secondary, toasts, Toast, BG, RAIL, SIDEBAR,
};
use crate::utils::log;
use crate::utils::logging::read_history;
use crate::{startup, uninstaller, update, upgrade};
use state::*;

pub struct App {
    pub(crate) page: Page,
    pub(crate) admin: bool,
    pub(crate) build: u32,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) toasts: Vec<Toast>,
    /// The Overview's status checks have been requested once.
    pub(crate) overview_requested: bool,
    /// The Overview also lists status checks that need no attention.
    pub(crate) show_ok_checks: bool,
    pub(crate) cleaner: CleanerState,
    pub(crate) apps: AppsState,
    pub(crate) upgrades: UpgradeState,
    pub(crate) startup: StartupState,
    pub(crate) services: ServicesState,
    pub(crate) clean: CleanTestState,
    pub(crate) analysis: AnalysisState,
    pub(crate) profile: ProfileState,
    pub(crate) tools_tab: ToolsTab,
    /// Which Settings entry is open.
    pub(crate) settings_tab: crate::app::state::SettingsTab,
    /// "Show every setting" was clicked on this page (reset when you leave it).
    pub(crate) show_every: bool,
    pub(crate) net: NetTestState,
    pub(crate) input: InputTestState,
    pub(crate) setup: SetupState,
    pub(crate) edge: EdgeState,
    /// The settings search box; while it has text, results replace the page.
    pub(crate) search: String,
    pub(crate) drivers_view: DriversTab,
    pub(crate) driver: DriverState,
    pub(crate) gaming: GamingState,
    pub(crate) opt: OptState,
    pub(crate) gamemode: GameModeState,
    pub(crate) history: String,
    /// Settings > About this PC, read when Settings opens.
    pub(crate) about: Vec<(&'static str, String)>,
    /// Notification-area icon, present only while "Keep watching after closing the window" is on.
    tray: Option<crate::system::tray::Tray>,
    /// Exit was chosen from the tray menu, so the next close request really closes.
    exiting: bool,
    /// The window was closed to the tray: minimized, without a taskbar button.
    tucked: bool,
    tucked_seen: bool,
    /// Started by the "Start with Windows" entry: tuck into the tray as soon as it exists.
    start_tucked: bool,
    /// The taskbar button still has to go: the window wasn't visible yet when it was tucked away.
    hide_button: bool,
    pub(crate) updates: UpdateState,
    /// When the last automatic update check started (this run).
    update_tried: Option<std::time::Instant>,
    /// Start this exe (the freshly installed update) once Kestrel has closed.
    relaunch: Option<std::path::PathBuf>,
    #[cfg(debug_assertions)]
    shots: Option<devshots::Shots>,
    /// Page to open on the first frame, after a "Restart as administrator" from that page.
    start_page: Option<String>,
    /// The app icon as a texture, for the sidebar (made on first draw).
    pub(crate) brand: Option<egui::TextureHandle>,
}

impl App {
    pub fn new() -> Self {
        let build = windows_build();
        let mut app = App {
            page: Page::Dashboard,
            admin: is_admin(),
            build,
            confirm: None,
            toasts: Vec::new(),
            overview_requested: false,
            show_ok_checks: false,
            cleaner: CleanerState::default(),
            apps: AppsState::default(),
            upgrades: UpgradeState::default(),
            startup: StartupState::default(),
            services: ServicesState::default(),
            analysis: AnalysisState::default(),
            profile: ProfileState { applied: crate::optimizer::profiles::has_record(), ..Default::default() },
            tools_tab: ToolsTab::default(),
            settings_tab: Default::default(),
            show_every: false,
            net: NetTestState::default(),
            input: InputTestState::default(),
            setup: SetupState::default(),
            edge: EdgeState::default(),
            search: String::new(),
            drivers_view: DriversTab::default(),
            driver: DriverState::default(),
            clean: CleanTestState { active: crate::cleantest::active_counts(), ..Default::default() },
            gaming: GamingState::default(),
            opt: OptState::default(),
            gamemode: GameModeState::default(),
            history: String::new(),
            about: Vec::new(),
            tray: None,
            exiting: false,
            tucked: false,
            tucked_seen: false,
            start_tucked: std::env::args().any(|a| a == crate::system::START_ARG),
            hide_button: false,
            updates: UpdateState::default(),
            update_tried: None,
            relaunch: None,
            #[cfg(debug_assertions)]
            shots: devshots::Shots::from_env(),
            brand: None,
            start_page: std::env::args().find_map(|a| a.strip_prefix(crate::system::PAGE_ARG).map(String::from)),
        };
        // This launch is the new version (or the update was never installed): the previous exe is no longer needed.
        update::clean_up();
        // After an update or a move, an existing desktop shortcut is pointed at this exe (off the UI thread).
        std::thread::spawn(startup::shortcut::refresh);
        if build < 22000 {
            app.show_error(
                "Windows 11 required",
                "Kestrel supports Windows 11 only. On this version of Windows some settings won't exist or won't do anything.",
            );
        }
        // Debug screenshot runs sit next to a real Kestrel: they must not touch its Game Mode session or go online.
        #[cfg(debug_assertions)]
        if app.shots.is_some() {
            app.gamemode.config.auto = false;
            app.updates.prefs.enabled = false;
            return app;
        }
        // Game Mode was still on when Kestrel last stopped (crash, power cut): put everything back now.
        if gamemode::is_active() {
            let (lines, ok) = gamemode::restore();
            let title = if ok { "Game Mode settings restored" } else { "Game Mode settings partly restored" };
            app.show_notice(title, format!("Game Mode was still on when Kestrel last closed unexpectedly.\n\n{}", lines.join("\n")));
        }
        app
    }

    pub(crate) fn game_mode_on(&mut self, ctx: &egui::Context, profile: gamemode::Profile, game: Option<String>) {
        let gm = &mut self.gamemode;
        let actions = profile.actions(&gm.config);
        let close = gm.config.close.clone();
        let trigger = game.clone().unwrap_or_else(|| "turned on by hand".into());
        // Turned on automatically, the game is already running; `play` clears this until the game has started.
        gm.on = Some(GameModeOn { profile, seen: game.is_some(), game, started: std::time::Instant::now() });
        gm.job.start(ctx, move || {
            let lines = gamemode::activate(profile, &actions, &close, &trigger);
            (lines, gamemode::is_active())
        });
    }

    pub(crate) fn game_mode_off(&mut self, ctx: &egui::Context) {
        self.gamemode.job.start(ctx, || {
            let (lines, ok) = gamemode::restore();
            (lines, !ok)
        });
    }

    /// Automatic Game Mode: reacts to foreground-window changes (no polling while no game runs),
    /// and while a detected game runs, rechecks every 5 seconds whether it has closed (a game doesn't always
    /// trigger a focus change when it exits).
    fn game_mode_tick(&mut self, ctx: &egui::Context) {
        const RECHECK: std::time::Duration = std::time::Duration::from_secs(5);
        let gm = &mut self.gamemode;
        match (gm.config.auto, gm.hook) {
            (true, None) => gm.hook = gamemode::watch::start(ctx),
            (false, Some(h)) => {
                gamemode::watch::stop(h);
                gm.hook = None;
            }
            _ => {}
        }
        // A session tied to a game (automatic, or started with Play) is watched even when automatic mode is off.
        let auto_session = gm.on.as_ref().is_some_and(|o| o.game.is_some());
        if (!gm.config.auto && !auto_session) || gm.job.running() {
            return;
        }
        let due = auto_session && gm.last_check.elapsed() >= RECHECK;
        if !(gamemode::watch::take_change() || due) {
            if auto_session {
                ctx.request_repaint_after(RECHECK.saturating_sub(gm.last_check.elapsed()));
            }
            return;
        }
        gm.last_check = std::time::Instant::now();
        // Wakes the next check exactly one interval from now; a no-op frame if no game is running.
        ctx.request_repaint_after(RECHECK);
        let running = crate::system::running_processes();
        if let Some(on) = gm.on.as_mut().filter(|o| o.game.is_some()) {
            // Ends when its game closes, but only once the game was seen running (a launch takes a while).
            if on.game.as_ref().is_some_and(|g| running.contains(g)) {
                on.seen = true;
            } else if on.seen {
                self.game_mode_off(ctx);
            } else if on.started.elapsed() >= std::time::Duration::from_secs(3 * 60) {
                // Play started nothing (the launcher refused, or the game failed): don't stay on for a game that isn't there.
                let game = on.game.clone().unwrap_or_default();
                self.game_mode_off(ctx);
                self.show_notice(
                    "Game Mode",
                    format!("Turned off: {game} didn't start within 3 minutes. Start it again with Play when you're ready."),
                );
            }
            return;
        }
        let game = gm.config.running_game(&running).map(|g| (g.profile, g.file_name()));
        match (game, gm.on.is_some()) {
            (Some((profile, name)), false) if gm.config.auto && !gm.suppressed => self.game_mode_on(ctx, profile, Some(name)),
            (None, _) => gm.suppressed = false,
            _ => {}
        }
    }

    /// Play: Game Mode with the game's profile (its Game Mode entry, or the manual profile), then the game itself,
    /// started the way its launcher expects (see `launch`), never with Kestrel's administrator rights.
    pub(crate) fn play(&mut self, ctx: &egui::Context, exe: &str) {
        use crate::optimizer::launch::{how, Launch};
        let file = std::path::Path::new(exe).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        let explorer = |target: &str| crate::system::shell_execute("explorer.exe", &format!("\"{target}\""), false, None);
        let started = match how(exe) {
            Launch::Uri(uri) => explorer(&uri).map(|_| uri),
            // Started from an elevated Kestrel the launcher would run as administrator too: open it instead.
            Launch::Command { exe: launcher, launcher: name, .. } if self.admin => {
                self.show_notice(
                    "Play",
                    format!("Kestrel is running as administrator, so it opened {name} instead of starting the game with those rights. Press Play in {name}."),
                );
                explorer(&launcher).map(|_| launcher)
            }
            Launch::Command { exe: launcher, args, .. } => {
                crate::system::shell_execute(&launcher, &args, false, None).map(|_| format!("{launcher} {args}"))
            }
            Launch::Exe => explorer(exe).map(|_| exe.to_string()),
        };
        match started {
            Ok(how) => log(&format!("Play: started {exe} via {how}")),
            Err(e) => return self.show_error("Couldn't start the game", e),
        }
        if self.gamemode.on.is_some() {
            return; // already on; leave the running session alone
        }
        let gm = &self.gamemode;
        let profile = gm.config.games.iter().find(|g| g.file_name() == file).map_or(gm.config.manual_profile, |g| g.profile);
        self.game_mode_on(ctx, profile, Some(file));
        if let Some(on) = &mut self.gamemode.on {
            on.seen = false;
        }
        self.gamemode.last_check = std::time::Instant::now();
    }

    /// Applies (or with `undo`, reverts) the fixes suggested after measuring. Each kind uses its own reversible path.
    fn apply_fixes(&mut self, ctx: &egui::Context, fixes: Vec<crate::optimizer::advice::Fix>, undo: bool) {
        use crate::optimizer::advice::Fix;
        use crate::optimizer::gaming::GameSetting;
        let (mut tweaks, mut gpu, mut startup_apps, mut lines) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for fix in &fixes {
            match fix {
                Fix::Tweak(t) => tweaks.push(*t),
                Fix::GameGpu(exe) => gpu.push(exe.clone()),
                Fix::Startup(list) => startup_apps.extend(list.iter().cloned()),
                Fix::Refresh(list) if undo => lines.extend(health::restore_displays()),
                Fix::Refresh(list) => self.try_refresh_fix(list.clone()),
                Fix::GameModeFor(exe) => {
                    let file = std::path::Path::new(exe).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let cfg = &mut self.gamemode.config;
                    if undo {
                        // Automatic Game Mode stays on: other games in the list may rely on it.
                        cfg.games.retain(|g| g.file_name() != file);
                    } else if !cfg.games.iter().any(|g| g.file_name() == file) {
                        cfg.games.push(gamemode::GameEntry { exe: exe.clone(), profile: gamemode::Profile::Performance });
                    }
                    if !undo {
                        cfg.auto = true;
                    }
                    lines.push(match cfg.save() {
                        Ok(()) if undo => "\u{2714} Removed the game from Game Mode".to_string(),
                        Ok(()) => "\u{2714} Game Mode turns on by itself for this game".to_string(),
                        Err(e) => format!("\u{2716} Game Mode: {e}"),
                    });
                }
            }
        }
        if let Some(m) = &mut self.gaming.last {
            if undo {
                m.applied.clear();
            } else {
                m.advice.auto.clear();
                m.applied = fixes;
            }
        }
        if !startup_apps.is_empty() {
            self.startup.loaded = false;
        }
        if undo {
            // Tweaks go back through the normal restore path (refused while Game Mode is on, with a message).
            self.start_restore(ctx, tweaks, false);
            for exe in gpu {
                lines.push(match GameSetting::HighPerfGpu.undo(&exe) {
                    Ok(()) => "\u{2714} The game uses Windows' default graphics card again".into(),
                    Err(e) => format!("\u{2716} Graphics card: {e}"),
                });
            }
            for e in &startup_apps {
                lines.push(match startup::set_enabled(e, true) {
                    Ok(()) => format!("\u{2714} Starts with Windows again: {}", e.name),
                    Err(err) => format!("\u{2716} {}: {err}", e.name),
                });
            }
            if !lines.is_empty() {
                self.show_notice("Fixes undone", lines.join("\n"));
            }
            return;
        }
        self.gaming.apply.start(ctx, move || {
            lines.extend(apply_tweaks(&tweaks));
            for exe in gpu {
                lines.push(match GameSetting::HighPerfGpu.apply(&exe) {
                    Ok(()) => "\u{2714} The game now uses the fast graphics card (next time it starts)".into(),
                    Err(e) => format!("\u{2716} Fast graphics card: {e}"),
                });
            }
            for e in &startup_apps {
                lines.push(match startup::set_enabled(e, false) {
                    Ok(()) => format!("\u{2714} Doesn't start with Windows anymore: {}", e.name),
                    Err(err) => format!("\u{2716} {}: {err}", e.name),
                });
            }
            lines
        });
    }

    /// Measures a running game for `measure::SECONDS` in the background.
    pub(crate) fn start_measure(&mut self, ctx: &egui::Context, name: String, exe: &str) {
        use crate::optimizer::measure;
        let file = std::path::Path::new(exe).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        if measure::presentmon().is_none() {
            let (pm_name, pm_id) = measure::PRESENTMON;
            let tool =
                upgrade::apps::AppUpdate { name: pm_name.into(), id: pm_id.into(), current: String::new(), available: String::new() };
            self.confirm = Some(Confirm {
                title: "Install PresentMon to measure games?".into(),
                body: format!(
                    "Kestrel measures frame rates with PresentMon, Intel's free, open-source (MIT) frame-time tool used by reviewers. It's a single small program installed through winget ({pm_id}), which checks it against the catalog's hash.\n\nMeasuring starts by itself once it's installed."
                ),
                warning: None,
                ok: "Install",
                action: Action::InstallApps(vec![tool]),
            });
            self.gaming.pending_measure = Some((name, exe.to_string()));
            return;
        }
        if !self.admin {
            return self.show_error(
                "Measure",
                "Measuring needs administrator rights, because Windows protects the event tracing PresentMon uses (Settings > Restart as administrator).",
            );
        }
        if !crate::system::running_processes().contains(&file) {
            return self.show_error("Measure", format!("Start {name} first and get into gameplay, then click Measure."));
        }
        self.gaming.measuring = Some((name.clone(), std::time::Instant::now()));
        let (path, build) = (exe.to_string(), self.build);
        let in_game_mode = self.gamemode.config.auto && self.gamemode.config.games.iter().any(|g| g.file_name() == file);
        self.gaming.measure.start(ctx, move || {
            // Time to switch back to the game; the switch itself would otherwise show up as the worst frames.
            std::thread::sleep(std::time::Duration::from_secs(measure::COUNTDOWN));
            // Sounds, because the countdown can't be seen from inside the game.
            use windows::Win32::System::Diagnostics::Debug::MessageBeep;
            use windows::Win32::UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_OK};
            let _ = unsafe { MessageBeep(MB_OK) };
            // The advice is gathered right away, while the game is still open, so it matches what was measured.
            let result = measure::capture(&file)
                .map(|(s, latency)| (s, crate::optimizer::advice::advise(&path, build, in_game_mode, &s, latency.as_ref())));
            let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
            (name, file, result)
        });
    }

    /// Adds or removes the tray icon to match the setting, handles its clicks, and turns closing the window
    /// into tucking it away (minimized, no taskbar button) while the icon is there.
    fn tray_tick(&mut self, ctx: &egui::Context) {
        use crate::system::tray::{taskbar_button, Request, Tray};
        let want = self.gamemode.config.tray;
        if want && self.tray.is_none() {
            // Drawn at the tray's own size (16 px at 100% scaling) so the small-size details survive.
            let size =
                unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON) };
            self.tray = Tray::add(ctx, &crate::icon_sized(size.clamp(16, 64) as usize));
            if self.tray.is_none() {
                self.gamemode.config.tray = false;
                let _ = self.gamemode.config.save();
                self.show_error(
                    "Notification area",
                    "Windows didn't accept the notification-area icon, so closing the window still exits Kestrel.",
                );
            }
        } else if !want {
            self.tray = None;
        }
        // Started with Windows: the window was created hidden; show it minimized, and tucked away if the tray is there.
        if std::mem::take(&mut self.start_tucked) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            if self.tray.is_some() {
                self.tucked = true;
                self.hide_button = true;
            }
        }
        // The window only becomes visible after this frame, so keep trying until its button can be removed.
        if self.hide_button {
            if taskbar_button(false) {
                self.hide_button = false;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        match self.tray.as_ref().and_then(|t| t.take()) {
            Some(Request::Open) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some(Request::Exit) => {
                self.exiting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
        if self.tray.is_some() && !self.exiting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            self.hide_button = !taskbar_button(false);
            self.tucked = true;
        }
        // Restored by the icon, a second launch or Alt+Tab: give the taskbar button back.
        // (The minimize takes effect after this frame, so wait until it has been seen.)
        match ctx.input(|i| i.viewport().minimized) {
            Some(true) if self.tucked => self.tucked_seen = true,
            Some(false) if self.tucked && self.tucked_seen => {
                self.hide_button = false;
                taskbar_button(true);
                (self.tucked, self.tucked_seen) = (false, false);
            }
            _ => {}
        }
    }

    /// Asks GitHub for a newer release in the background. `manual` reports "up to date" and errors too.
    pub(crate) fn start_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if !self.updates.check.running() {
            self.updates.manual = manual;
            self.updates.check.start(ctx, update::latest);
        }
    }

    pub(crate) fn start_update_download(&mut self, ctx: &egui::Context) {
        let Some(release) = self.updates.available.clone() else { return };
        if self.updates.download.running() {
            return;
        }
        let progress = self.updates.progress.clone();
        self.updates.download.start(ctx, move || update::download(&release, &progress.0, &progress.1));
    }

    /// Asks before closing Kestrel to install the verified update ("Later" keeps it for Settings > Updates).
    pub(crate) fn run_install_update(&mut self, _ctx: &egui::Context) {
        let version = self.updates.available.as_ref().map(|r| r.version.clone()).unwrap_or_default();
        let game_mode = if gamemode::is_active() { " Game Mode ends first and puts your settings back." } else { "" };
        self.confirm = Some(Confirm {
            title: format!("Restart to install Kestrel {version}?"),
            body: format!(
                "The update was downloaded and its signature checked. Kestrel will close and start the new version.{game_mode}\n\nYour settings, Game Mode setup and saved originals are kept."
            ),
            warning: None,
            ok: "Restart now",
            action: Action::InstallUpdate,
        });
    }

    /// The new version is put in place, then Kestrel closes normally (ending Game Mode first) and starts it.
    fn install_update(&mut self, ctx: &egui::Context) {
        let Some(staged) = self.updates.staged.take() else { return };
        let target = match std::env::current_exe() {
            Ok(t) => t,
            Err(e) => return self.show_error("Update", e.to_string()),
        };
        match update::install(&staged, &target) {
            Ok(()) => {
                self.relaunch = Some(target);
                self.exiting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.show_error("Update not installed", e),
        }
    }

    /// Non-blocking notification; errors stay until dismissed.
    pub(crate) fn show_notice(&mut self, title: &str, body: impl Into<String>) {
        self.toasts.push(Toast::new(title, body));
    }

    pub(crate) fn show_error(&mut self, title: &str, body: impl Into<String>) {
        self.toasts.push(Toast::error(title, body));
    }

    /// Opens an entry of the list column: its page, on the right tab.
    pub(crate) fn open_entry(&mut self, e: crate::app::state::Entry, ctx: &egui::Context) {
        use crate::app::state::Entry;
        match e {
            Entry::Page(_) => {}
            Entry::Windows(t) => self.gaming.windows_tab = t,
            Entry::Cleanup(t) => self.cleaner.tab = t,
            Entry::Apps(t) => self.apps.tab = t,
            Entry::Drivers(t) => self.drivers_view = t,
            Entry::Tools(t) => self.tools_tab = t,
            Entry::Settings(t) => self.settings_tab = t,
        }
        if e.page() == Page::Games {
            self.gaming.selected_game = None; // "Your games" is the list, not the last game opened
        }
        self.go(e.page(), ctx);
    }

    /// Switches page and loads its data on first visit (never in the background otherwise).
    pub(crate) fn go(&mut self, page: Page, ctx: &egui::Context) {
        if page != self.page {
            self.show_every = false;
        }
        self.page = page;
        match page {
            Page::Apps => {
                if !self.apps.loaded {
                    self.load_apps(ctx);
                }
                self.upgrades.gpus = health::gpu_drivers();
                self.upgrades.wu_paused = upgrade::pause::paused_until();
            }
            Page::Windows => {
                self.refresh_gaming(ctx);
                if !self.startup.loaded {
                    self.load_startup(ctx);
                }
            }
            Page::Games => {
                if self.gaming.games.is_empty() {
                    self.load_games(ctx);
                }
            }
            Page::GameMode => {
                if self.gaming.games.is_empty() {
                    self.load_games(ctx);
                }
                self.gamemode.apps = self.gamemode.background_apps();
            }
            Page::Gpu | Page::Network | Page::Cleaner | Page::Tools => self.refresh_gaming(ctx),
            Page::Drivers => self.upgrades.gpus = health::gpu_drivers(),
            Page::Settings => {
                self.history = read_history();
                self.about = health::system_summary();
                self.startup.self_start = startup::autostart::is_enabled();
                self.startup.desktop_shortcut = startup::shortcut::is_enabled();
            }
            _ => {}
        }
    }

    pub(crate) fn start_scan(&mut self, ctx: &egui::Context) {
        if !self.cleaner.scan.running() && !self.cleaner.clean.running() {
            self.cleaner.scan.start(ctx, scan_all);
        }
    }

    pub(crate) fn load_apps(&mut self, ctx: &egui::Context) {
        self.apps.loaded = true;
        self.apps.load.start(ctx, uninstaller::list);
    }

    pub(crate) fn check_app_updates(&mut self, ctx: &egui::Context) {
        if !self.upgrades.apps_job.running() && !self.upgrades.install.running() {
            self.upgrades.apps_job.start(ctx, upgrade::apps::available);
        }
    }

    /// Drivers: every device, Windows Update's offers and the Microsoft Update Catalog (only on a click).
    pub(crate) fn check_driver_updates(&mut self, ctx: &egui::Context) {
        let up = &mut self.upgrades;
        if !up.device_scan.running() && !up.driver_install.running() {
            up.scan_done.store(0, std::sync::atomic::Ordering::Relaxed);
            up.scan_total.store(0, std::sync::atomic::Ordering::Relaxed);
            let (done, total) = (up.scan_done.clone(), up.scan_total.clone());
            up.device_scan.start(ctx, move || upgrade::devices::scan(&done, &total));
        }
    }

    pub(crate) fn load_startup(&mut self, ctx: &egui::Context) {
        self.startup.loaded = true;
        self.startup.load.start(ctx, startup::list);
    }

    pub(crate) fn refresh_gaming(&mut self, ctx: &egui::Context) {
        if !self.gaming.status_job.running() {
            self.gaming.status_job.start(ctx, tweak_status);
        }
        if !self.gaming.checks_job.running() {
            self.gaming.checks_job.start(ctx, health::run);
        }
        if self.gaming.games.is_empty() {
            self.load_games(ctx);
        }
    }

    pub(crate) fn load_games(&mut self, ctx: &egui::Context) {
        if !self.gaming.games_job.running() {
            self.gaming.games_job.start(ctx, games::find_all);
        }
    }

    /// After a game scan: with automatic Game Mode on (or Scan for games clicked), every new game joins the
    /// Game Mode list, so it turns on by itself for games installed later, and a notice names them.
    fn add_detected_games(&mut self) {
        let asked = std::mem::take(&mut self.gamemode.scan_asked);
        if !asked && !self.gamemode.config.auto {
            return;
        }
        // "Other" means a program with per-game settings, not necessarily a game.
        let found: Vec<(String, String)> =
            self.gaming.games.iter().filter(|g| g.source != "Other").map(|g| (g.name.clone(), g.exe().to_string())).collect();
        let added = self.gamemode.config.add_detected(&found);
        if added.is_empty() {
            if asked {
                self.show_notice("Scan for games", "No new games found. Every game Kestrel can find is already in your list.");
            }
            return;
        }
        if let Err(e) = self.gamemode.config.save() {
            return self.show_error("Scan for games", e);
        }
        log(&format!("Game Mode: added {}", added.join(", ")));
        let n = added.len();
        self.show_notice(
            "Game Mode",
            format!(
                "Added {n} game{} to Game Mode, so it turns on by itself when {} start: {}. Remove any you don't want under Games > Game Mode.",
                if n == 1 { "" } else { "s" },
                if n == 1 { "it" } else { "they" },
                added.join(", ")
            ),
        );
    }

    /// Raises each display to its maximum, then waits for the user to keep it (see `refresh_trial_dialog`).
    pub(crate) fn try_refresh_fix(&mut self, fixes: Vec<(String, u32, u32)>) {
        let mut applied = Vec::new();
        let mut errors = Vec::new();
        for (device, old, new) in fixes {
            match health::set_refresh_rate(&device, new) {
                Ok(()) => applied.push((device, old, new)),
                Err(e) => errors.push(e),
            }
        }
        if !applied.is_empty() {
            self.gaming.refresh_trial = Some((std::time::Instant::now(), applied));
        }
        if !errors.is_empty() {
            self.show_error("Refresh rate", errors.join("\n"));
        }
    }

    fn refresh_trial_dialog(&mut self, ctx: &egui::Context) {
        const SECONDS: u64 = 15;
        let Some((started, list)) = &self.gaming.refresh_trial else { return };
        let left = SECONDS.saturating_sub(started.elapsed().as_secs());
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let (mut keep, mut revert) = (false, left == 0);
        let (_, close) = dialog(ctx, "refresh_trial", 400.0, |ui| {
            dialog_title(ui, "Keep this refresh rate?");
            for (device, old, new) in list {
                ui.label(format!("{}: {old} Hz to {new} Hz", device.trim_start_matches(r"\\.\")));
            }
            ui.add_space(4.0);
            secondary(ui, format!("If the screen went black or flickers, just wait. It switches back in {left} seconds."));
            dialog_buttons(ui, |ui| {
                revert |= button(ui, true, "Revert").clicked();
                keep = accent_button(ui, true, "Keep").clicked();
            });
        });
        revert |= close && !keep;
        if !(keep || revert) {
            return;
        }
        let (_, list) = self.gaming.refresh_trial.take().unwrap();
        for (device, old, new) in &list {
            if revert {
                if let Err(e) = health::set_refresh_rate(device, *old) {
                    self.show_error("Refresh rate", format!("Couldn't switch back: {e}"));
                }
            } else if let Err(e) = health::keep_refresh_rate(device, *old) {
                self.show_error(
                    "Refresh rate",
                    format!("{new} Hz is active, but Kestrel couldn't save the old value for Restore all: {e}"),
                );
            }
        }
        self.gaming.checks_job.start(ctx, health::run);
    }

    pub(crate) fn start_restore_point(&mut self, ctx: &egui::Context) {
        self.gaming.apply.start(ctx, || vec![create_restore_point().unwrap_or_else(|e| format!("Restore point failed: {e}"))]);
    }

    pub(crate) fn start_optimize(&mut self, ctx: &egui::Context) {
        self.opt.stage = OptStage::Scanning;
        let build = self.build;
        let known: Vec<String> = self.gamemode.config.games.iter().map(|g| g.file_name()).collect();
        let games: Vec<(String, String)> = self.gaming.games.iter().map(|g| (g.name.clone(), g.exe().to_string())).collect();
        let auto_on = self.gamemode.config.auto;
        self.opt.scan.start(ctx, move || {
            // The Performance preset, plus the machine-wide settings that help games (never part of a preset).
            let recommended: Vec<Tweak> = Tweak::ALL
                .into_iter()
                .filter(|t| {
                    (Preset::Performance.includes(*t)
                        || matches!(t, Tweak::GpuScheduling | Tweak::DeliveryUploadOff)
                        // Full GPU clocks cost battery life: not offered on laptops.
                        || (*t == Tweak::NvShaderCache && !crate::optimizer::hardware::has_battery()))
                        && t.unsupported(build).is_none()
                })
                .collect();
            // A correctly configured PC shouldn't be offered changes: settings already on or without effect here are left out.
            let (active, tweaks): (Vec<Tweak>, Vec<Tweak>) =
                recommended.into_iter().partition(|t| t.is_applied() || t.not_needed().is_some());
            let mut refresh = Vec::new();
            let mut attention = Vec::new();
            for c in health::run() {
                if !c.refresh_fix.is_empty() {
                    refresh = c.refresh_fix;
                } else if c.attention {
                    attention.push(c.title);
                }
            }
            let entries = startup::list();
            let startup_off = startup::recommended(&entries).into_iter().map(|(i, on, why)| (entries[i].clone(), on, why)).collect();
            // Detected games not yet in the Game Mode list (or none, when automatic Game Mode is already on for all).
            let gm_games: Vec<(String, String)> = games
                .into_iter()
                .filter(|(_, exe)| {
                    let file = std::path::Path::new(exe).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
                    // Windows components (like explorer.exe) always run, so Game Mode would never end.
                    !known.contains(&file) && gamemode::watch::protected(&file).is_none()
                })
                .collect();
            let extras: Vec<uninstaller::InstalledApp> =
                uninstaller::list().0.into_iter().filter(|a| a.optional && a.blocked().is_none()).collect();
            OptScan {
                memory_integrity: !Tweak::MemoryIntegrityOff.is_applied(),
                startup_off,
                gm_games: if gm_games.is_empty() && auto_on { Vec::new() } else { gm_games },
                extras,
                tweaks,
                already_active: active.len(),
                items: scan_all().into_iter().filter(|i| i.found.count > 0).collect(),
                startup_enabled: startup::list().iter().filter(|e| e.enabled).count(),
                refresh,
                attention,
            }
        });
    }

    /// Restores the given tweaks; with `everything`, also startup, per-game and display changes.
    pub(crate) fn start_restore(&mut self, ctx: &egui::Context, tweaks: Vec<Tweak>, everything: bool) {
        // Ending Game Mode writes its own snapshot back, which would undo this restore.
        if gamemode::is_active() {
            self.show_error("Turn off Game Mode first","Game Mode is on and puts its settings back when it ends, which would undo this restore. Turn off Game Mode, then try again.");
            return;
        }
        if everything {
            self.startup.loaded = false; // reload the Startup page on next visit
        }
        self.gaming.apply.start(ctx, move || {
            let mut lines = crate::app::state::restore(&tweaks, everything);
            if lines.is_empty() {
                lines.push("There were no saved settings to restore.".into());
            }
            lines
        });
    }

    /// Settings > Remove Kestrel, after its confirmation.
    pub(crate) fn start_remove(&mut self, ctx: &egui::Context) {
        if gamemode::is_active() {
            self.show_error(
                "Turn off Game Mode first",
                "Game Mode is on and puts its settings back when it ends. Turn it off, then remove Kestrel.",
            );
            return;
        }
        self.gaming.apply.start(ctx, crate::app::state::remove_kestrel);
    }

    fn run(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Clean => {
                let items: Vec<_> = std::mem::take(&mut self.cleaner.items).into_iter().filter(|i| i.selected).collect();
                self.cleaner.clean.start(ctx, move || clean_items(&items));
            }
            Action::Uninstall(apps) => {
                use std::sync::atomic::Ordering::Relaxed;
                let (stop, cancel, pos) = (self.apps.stop_waiting.clone(), self.apps.cancel_queue.clone(), self.apps.queue_pos.clone());
                cancel.store(false, Relaxed);
                self.apps.leftovers.clear();
                self.apps.selected.clear();
                self.apps.queue = apps.iter().map(|a| a.name.clone()).collect();
                let ctx2 = ctx.clone();
                self.apps.uninstall.start(ctx, move || {
                    let (mut lines, mut leftovers) = (Vec::new(), Vec::new());
                    for (i, app) in apps.iter().enumerate() {
                        if cancel.load(Relaxed) {
                            lines.push(format!("Skipped {} (you cancelled the rest).", app.name));
                            continue;
                        }
                        pos.store(i, Relaxed);
                        stop.store(false, Relaxed);
                        ctx2.request_repaint();
                        match uninstaller::uninstall(app, &stop) {
                            Ok(m) => lines.push(m),
                            Err(e) => lines.push(format!("✖ {}: {e}", app.name)),
                        }
                        let left = uninstaller::leftovers(app);
                        if !left.is_empty() {
                            leftovers.push((app.name.clone(), left));
                        }
                    }
                    (lines, leftovers)
                });
            }
            Action::ApplyTweaks(tweaks) => self.gaming.apply.start(ctx, move || apply_tweaks(&tweaks)),
            // Reverse order: per-plan power settings are restored before the power plan itself switches back.
            Action::RestoreAll => self.start_restore(ctx, Tweak::ALL.into_iter().rev().collect(), true),
            Action::InstallUpdate => self.install_update(ctx),
            Action::ApplyFixes(fixes) => self.apply_fixes(ctx, fixes, false),
            Action::UndoFixes(fixes) => self.apply_fixes(ctx, fixes, true),
            Action::UpdateApps(apps) => self.start_app_queue(ctx, apps, false),
            Action::InstallApps(apps) => self.start_app_queue(ctx, apps, true),
            Action::ApplyProfile(items) => self.profile.apply.start(ctx, move || crate::optimizer::profiles::apply(&items)),
            Action::InstallNvDriver => self.start_driver_install(ctx),
            Action::RemoveKestrel => self.start_remove(ctx),
            Action::InstallDrivers(picked) => {
                self.upgrades.drivers_selected.clear();
                self.upgrades.driver_backups = None;
                self.upgrades.driver_install.start(ctx, move || {
                    use upgrade::devices::{install_catalog, remember, Source};
                    // The restore point is the safety net, but a PC with System Protection off can still install.
                    let point = create_restore_point()
                        .unwrap_or_else(|e| format!("No restore point: {e} Each driver can still be reverted on this page."));
                    let mut lines = vec![point];
                    let mut reboot = false;
                    // Windows Update installs its own offers; their devices' drivers are saved first so Revert works.
                    let wu: Vec<String> = picked
                        .iter()
                        .filter_map(|(d, c)| match &c.source {
                            Source::WindowsUpdate(id) => remember(d).ok().map(|()| id.clone()),
                            Source::Catalog(_) => None,
                        })
                        .collect();
                    if !wu.is_empty() {
                        match upgrade::drivers::install(&wu) {
                            Ok((l, r)) => {
                                lines.extend(l);
                                reboot |= r;
                            }
                            Err(e) => lines.push(format!("✖ Windows Update: {e}")),
                        }
                    }
                    for (d, c) in picked.iter().filter(|(_, c)| matches!(c.source, Source::Catalog(_))) {
                        match install_catalog(d, c) {
                            Ok(r) => {
                                lines.push(format!("✔ {}: driver {}", d.name, c.version));
                                reboot |= r;
                            }
                            Err(e) => lines.push(format!("✖ {}: {e}", d.name)),
                        }
                    }
                    lines.iter().skip(1).for_each(|l| log(&format!("Driver update: {l}")));
                    Ok((lines, reboot))
                });
            }
            Action::InstallAmdPackage(exe) => {
                self.upgrades.driver_backups = None;
                self.upgrades.platform = None;
                self.upgrades.driver_install.start(ctx, move || {
                    let point = create_restore_point()
                        .unwrap_or_else(|e| format!("No restore point: {e} Each changed driver can still be reverted on this page."));
                    let mut lines = vec![point];
                    lines.extend(upgrade::chipset::install_amd_package(&exe)?);
                    Ok((lines, false))
                });
            }
            Action::RemoveEdge => {
                self.edge.view = None;
                self.edge.job.start(ctx, || {
                    use crate::uninstaller::edge;
                    match edge::uninstall() {
                        // Edge is gone: its program folder and shortcuts go too. Browsing data is the user's call.
                        Ok(line) => std::iter::once(format!("✔ {line}")).chain(edge::remove(&edge::leftovers())).collect(),
                        Err(e) => vec![format!("✖ {e}")],
                    }
                });
            }
            Action::RemoveEdgeLeftovers(paths) => {
                self.edge.view = None;
                self.edge.job.start(ctx, move || crate::uninstaller::edge::remove(&paths));
            }
            Action::RevertDriver(instance) => {
                self.upgrades.driver_backups = None;
                self.upgrades
                    .driver_install
                    .start(ctx, move || upgrade::devices::revert(&instance).map(|line| (vec![format!("✔ {line}")], false)));
            }
        }
    }

    /// Runs winget for each app, one after another: updates, or with `new`, fresh installs from "Get apps".
    fn start_app_queue(&mut self, ctx: &egui::Context, apps: Vec<upgrade::apps::AppUpdate>, new: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        let up = &mut self.upgrades;
        let (cancel, pos) = (up.cancel_queue.clone(), up.queue_pos.clone());
        cancel.store(false, Relaxed);
        up.new_installs = new;
        if new {
            self.apps.get_selected.clear();
        } else {
            up.apps_selected.clear();
        }
        up.queue = apps.iter().map(|a| a.name.clone()).collect();
        let ctx2 = ctx.clone();
        up.install.start(ctx, move || {
            let mut lines = Vec::new();
            for (i, app) in apps.iter().enumerate() {
                if cancel.load(Relaxed) {
                    lines.push(format!("Skipped {} (you cancelled the rest).", app.name));
                    continue;
                }
                pos.store(i, Relaxed);
                ctx2.request_repaint();
                let result = if new { upgrade::apps::install_new(app) } else { upgrade::apps::install(app) };
                let line = result.unwrap_or_else(|e| format!("\u{2716} {e}"));
                log(&format!("App {}: {line} ({} {})", if new { "install" } else { "update" }, app.id, app.available));
                lines.push(line);
            }
            lines
        });
    }

    pub(crate) fn apply_optimize(&mut self, ctx: &egui::Context) {
        let mut tweaks: Vec<Tweak> = self.opt.tweaks.iter().filter(|(_, on)| *on).map(|(t, _)| *t).collect();
        if self.opt.memory_integrity == Some(true) {
            tweaks.push(Tweak::MemoryIntegrityOff);
        }
        let startup_off: Vec<startup::StartupEntry> =
            self.opt.startup_off.iter().filter(|(_, on, _)| *on).map(|(e, ..)| e.clone()).collect();
        if !startup_off.is_empty() {
            self.startup.loaded = false; // reload the Startup apps page on its next visit
        }
        // Game Mode for the detected games: added with the Performance profile, and automatic Game Mode turned on.
        let mut gm_line = None;
        if self.opt.gm_on {
            let cfg = &mut self.gamemode.config;
            for (_, exe) in &self.opt.gm_games {
                cfg.games.push(gamemode::GameEntry { exe: exe.clone(), profile: gamemode::Profile::Performance });
            }
            cfg.auto = true;
            gm_line = Some(match cfg.save() {
                Ok(()) => format!(
                    "\u{2714} Game Mode turns on by itself for your games{}",
                    if self.opt.gm_games.is_empty() { String::new() } else { format!(" ({} added)", self.opt.gm_games.len()) }
                ),
                Err(e) => format!("\u{2716} Game Mode for your games: {e}"),
            });
        }
        if self.opt.extras_on && !self.opt.extras.is_empty() {
            let extras = std::mem::take(&mut self.opt.extras);
            self.run(Action::Uninstall(extras), ctx);
        }
        let items: Vec<_> = std::mem::take(&mut self.opt.items).into_iter().filter(|i| i.selected).collect();
        let restore_point = self.opt.restore_point;
        self.opt.stage = OptStage::Applying;
        self.opt.apply.start(ctx, move || {
            let mut lines = Vec::new();
            if restore_point {
                match create_restore_point() {
                    Ok(msg) => lines.push(msg),
                    Err(e) => return vec![format!("Nothing was changed because the restore point failed: {e}")],
                }
            }
            lines.extend(apply_tweaks(&tweaks));
            for e in &startup_off {
                lines.push(match startup::set_enabled(e, false) {
                    Ok(()) => format!("\u{2714} Doesn't start with Windows anymore: {}", e.name),
                    Err(err) => format!("\u{2716} {}: {err}", e.name),
                });
            }
            lines.extend(gm_line);
            lines.extend(clean_items(&items));
            lines
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some((lines, still_on)) = self.gamemode.job.poll() {
            self.show_notice(if still_on { "Game Mode is on" } else { "Game Mode is off" }, lines.join("\n"));
            if !still_on {
                self.gamemode.on = None;
            }
            self.refresh_gaming(ctx); // statuses on the Gaming page may have changed
        }
        if let Some(items) = self.cleaner.scan.poll() {
            self.cleaner.items = items;
        }
        if let Some(entries) = self.cleaner.usage_job.poll() {
            self.cleaner.usage = entries;
        }
        if let Some(files) = self.cleaner.large_job.poll() {
            self.cleaner.large = Some(files);
        }
        if let Some(lines) = self.cleaner.clean.poll() {
            self.show_notice("Cleanup complete", lines.join("\n"));
        }
        if let Some((apps, note)) = self.apps.load.poll() {
            self.apps.apps = apps;
            self.apps.note = note;
        }
        if let Some(result) = self.updates.check.poll() {
            let manual = std::mem::take(&mut self.updates.manual);
            match result {
                Ok(found) => {
                    self.updates.last_error = None;
                    self.updates.prefs.last_check = update::now();
                    if let Err(e) = self.updates.prefs.save() {
                        self.show_error("Updates", e);
                    }
                    if found.is_none() && manual {
                        self.show_notice("No update available", format!("Kestrel {} is the latest version.", update::CURRENT));
                    }
                    self.updates.available = found;
                }
                // Automatic checks fail quietly (offline is normal); the reason shows in Settings > Updates.
                Err(e) => {
                    if manual {
                        self.show_error("Couldn't check for updates", e.clone());
                    }
                    self.updates.last_error = Some(e);
                }
            }
        }
        if let Some(result) = self.updates.download.poll() {
            match result {
                Ok(path) => {
                    self.updates.staged = Some(path);
                    self.run_install_update(ctx);
                }
                Err(e) => self.show_error("Update not installed", e),
            }
        }
        if let Some((lines, leftovers)) = self.apps.uninstall.poll() {
            self.apps.leftovers = leftovers;
            self.apps.queue.clear();
            self.show_notice("Uninstall", lines.join("\n"));
            self.load_apps(ctx);
        }
        if let Some(result) = self.upgrades.apps_job.poll() {
            match result {
                Ok(list) => {
                    let (list, hidden) = upgrade::apps::without_skipped(list);
                    self.upgrades.skipped = hidden;
                    // Ticks for apps that are no longer listed would update nothing.
                    self.upgrades.apps_selected.retain(|id| list.iter().any(|a| &a.id == id));
                    self.upgrades.apps = Some(list);
                }
                Err(e) if self.upgrades.apps_auto => crate::utils::log(&format!("App updates: automatic check failed: {e}")),
                Err(e) => self.show_error("Couldn't check for app updates", e),
            }
            self.upgrades.apps_auto = false;
        }
        if let Some(lines) = self.upgrades.install.poll() {
            self.upgrades.queue.clear();
            if self.upgrades.new_installs {
                self.show_notice("Get apps", lines.join("\n"));
                self.load_apps(ctx); // the new apps appear under Installed apps
                                     // PresentMon was installed for a measurement: start it now instead of asking for another click.
                if let Some((name, exe)) = self.gaming.pending_measure.take() {
                    if crate::optimizer::measure::presentmon().is_some() {
                        self.start_measure(ctx, name, &exe);
                    }
                }
            } else {
                self.show_notice("App updates", lines.join("\n"));
                self.check_app_updates(ctx);
            }
        }
        if let Some(result) = self.apps.get_job.poll() {
            match result {
                Ok(list) => self.apps.get_results = Some(list),
                Err(e) => self.show_error("Couldn't search for apps", e),
            }
        }
        if let Some((found, notes)) = self.upgrades.device_scan.poll() {
            // Safe picks start ticked (see devices::pre_tick); the user unticks or adds the rest.
            self.upgrades.drivers_selected = found
                .iter()
                .filter(|f| f.candidates.first().is_some_and(|c| upgrade::devices::pre_tick(&f.device, c)))
                .map(|f| f.device.instance.clone())
                .collect();
            self.upgrades.devices = Some(found);
            self.upgrades.device_notes = notes;
            self.upgrades.driver_backups = None;
        }
        if let Some(lines) = self.edge.job.poll() {
            self.edge.view = None;
            self.load_apps(ctx); // the Installed list changed
            self.show_notice("Microsoft Edge", lines.join("\n"));
        }
        if let Some(result) = self.upgrades.driver_install.poll() {
            match result {
                Ok((mut lines, reboot)) => {
                    if reboot {
                        lines.push("Restart Windows to finish installing. Kestrel doesn't restart for you.".into());
                    }
                    self.upgrades.restart_needed |= reboot;
                    self.show_notice("Driver updates", lines.join("\n"));
                }
                Err(e) => self.show_error("Drivers not installed", e),
            }
            self.upgrades.gpus = health::gpu_drivers();
            // Re-read the devices here instead of searching everything again: drop offers that aren't newer any more.
            if let Some(found) = &mut self.upgrades.devices {
                let fresh = upgrade::devices::list();
                for f in found.iter_mut() {
                    if let Some(d) = fresh.iter().find(|d| d.instance == f.device.instance) {
                        f.device = d.clone();
                        f.candidates.retain(|c| d.driver.as_ref().is_none_or(|x| upgrade::devices::is_newer(x, &c.date, &c.version)));
                    }
                }
            }
        }
        if let Some((name, file, result)) = self.gaming.measure.poll() {
            self.gaming.measuring = None;
            match result {
                Ok((stats, advice)) => {
                    let before = crate::optimizer::measure::history(&file).last().map(|h| h.1);
                    crate::optimizer::measure::save(&file, &stats);
                    let text = crate::optimizer::measure::describe(&stats, before.as_ref());
                    log(&format!("Measure {file}: {text}"));
                    self.show_notice(&format!("{name}: measured"), format!("{text}. Details and fixes are on its page under Games."));
                    self.gaming.last = Some(Measured { name, stats, before, advice, applied: Vec::new() });
                }
                Err(e) => self.show_error(&format!("{name}: not measured"), e),
            }
        }
        if let Some(entries) = self.startup.load.poll() {
            let names: std::collections::HashSet<String> = entries.iter().filter_map(|e| startup::exe_name(&e.command)).collect();
            self.startup.memory = crate::gamemode::watch::process_memory(&names);
            self.startup.entries = entries;
        }
        if let Some((now, findings)) = self.analysis.job.poll() {
            // The first measurement becomes the baseline, so there is always something to compare with later.
            if self.analysis.baseline.is_none() && crate::optimizer::analysis::save_baseline(&now).is_ok() {
                self.analysis.baseline = Some(now);
            }
            self.analysis.now = Some(now);
            self.analysis.findings = findings;
        }
        if let Some((hw, items)) = self.profile.plan.poll() {
            // Security-sensitive and removal items start unticked; everything else that can change starts ticked.
            self.profile.ticked = items.iter().filter(|i| i.offered() && !i.sensitive).map(|i| i.id()).collect();
            self.profile.hw = Some(hw);
            self.profile.items = items;
        }
        if let Some(lines) = self.profile.apply.poll() {
            if !lines.is_empty() {
                self.show_notice("Profile", lines.join("\n"));
            }
            self.profile.loaded = None;
            self.profile.applied = crate::optimizer::profiles::has_record();
            self.services.loaded = false;
            self.services.list.clear();
            self.refresh_gaming(ctx);
        }
        if let Some(r) = self.net.job.poll() {
            self.net.last = Some(r);
        }
        match self.setup.job.poll() {
            Some(SetupDone::Exported(Ok(path))) => self.show_notice(
                "Setup exported",
                format!("Saved to {path}. Import it in Settings on another PC or after reinstalling Windows."),
            ),
            Some(SetupDone::Exported(Err(e)) | SetupDone::Review(Err(e))) => self.show_error("Setup", e),
            Some(SetupDone::Review(Ok(items))) if items.is_empty() => {
                self.show_notice("Import a setup", "Everything in this file is already set up on this PC.")
            }
            Some(SetupDone::Review(Ok(items))) => self.setup.review = Some(items),
            Some(SetupDone::Applied(lines)) => {
                // Reload, or the copy in memory would be saved over the imported Game Mode setup.
                self.gamemode.config = crate::gamemode::Config::load();
                self.refresh_gaming(ctx);
                self.show_notice("Setup imported", lines.join("\n"));
            }
            None => {}
        }
        match self.input.job.poll() {
            Some((true, r)) => self.input.mouse = Some(r),
            Some((false, r)) => self.input.controller = Some(r),
            None => {}
        }
        if let Some(p) = self.clean.plan.poll() {
            self.clean.loaded = Some(p);
        }
        if let Some(lines) = self.clean.run.poll() {
            let ended = self.clean.active.is_some();
            self.clean.active = crate::cleantest::active_counts();
            if ended {
                self.show_notice("Clean test ended", format!("Everything is back on. Restart to finish.\n{}", lines.join("\n")));
            } else {
                self.clean.started = Some(lines);
            }
        }
        if let Some(list) = self.services.load.poll() {
            self.services.list = list;
        }
        if let Some(lines) = self.services.apply.poll() {
            if lines.iter().any(|l| !l.starts_with('✔')) {
                self.show_notice(
                    "Services",
                    lines.join(
                        "
",
                    ),
                );
            }
            self.services.load.start(ctx, crate::services::candidates);
        }
        if let Some((i, result)) = self.startup.toggle.poll() {
            match (result, self.startup.entries.get_mut(i)) {
                (Ok(()), Some(e)) => e.enabled = !e.enabled,
                (Ok(()), None) => {}
                (Err(err), _) => self.show_error("Couldn't change startup app", err),
            }
        }
        if let Some(status) = self.gaming.status_job.poll() {
            self.gaming.status = status;
        }
        if let Some(checks) = self.gaming.checks_job.poll() {
            self.gaming.checks = checks;
        }
        if let Some(games) = self.gaming.games_job.poll() {
            self.gaming.games = games;
            if let Some(i) = self.gaming.pending_game.take().filter(|i| *i < self.gaming.games.len()) {
                self.open_game(i);
            }
            self.add_detected_games();
        }
        if let Some(lines) = self.gaming.apply.poll() {
            // One switch that just worked needs no message; failures, notes ("(needs a restart)") and lists do.
            if !matches!(&lines[..], [l] if l.starts_with('✔') && !l.ends_with(')')) {
                self.show_notice("Settings", lines.join("\n"));
            }
            self.clean.active = crate::cleantest::active_counts();
            self.refresh_gaming(ctx);
            self.gaming.games.iter_mut().for_each(|g| g.refresh());
        }
        if let Some(found) = self.opt.scan.poll() {
            // Machine-wide settings can only be applied as administrator, so they start unticked otherwise.
            self.opt.tweaks = found.tweaks.into_iter().map(|t| (t, self.admin || !t.needs_admin())).collect();
            self.opt.memory_integrity = found.memory_integrity.then_some(false);
            self.opt.startup_off = found.startup_off;
            self.opt.gm_on = !found.gm_games.is_empty() || !self.gamemode.config.auto;
            self.opt.gm_games = found.gm_games;
            self.opt.extras = found.extras;
            self.opt.extras_on = false;
            self.opt.already_active = found.already_active;
            self.opt.items = found.items;
            self.opt.startup_enabled = found.startup_enabled;
            self.opt.refresh_on = !found.refresh.is_empty();
            self.opt.refresh = found.refresh;
            self.opt.attention = found.attention;
            self.opt.restore_point = self.admin;
            self.opt.details = false;
            self.opt.stage = OptStage::Review;
        }
        if let Some(mut lines) = self.opt.apply.poll() {
            // The refresh-rate change needs the user's keep-or-revert answer, so it runs here, after everything else.
            let refresh = std::mem::take(&mut self.opt.refresh);
            if self.opt.refresh_on && !refresh.is_empty() && !lines.iter().any(|l| l.starts_with("Nothing was changed")) {
                lines.push("Display refresh rate raised: press Keep in the dialog, or it switches back in 15 seconds.".into());
                self.try_refresh_fix(refresh);
            }
            if lines.is_empty() {
                lines.push("Nothing was selected, so nothing changed.".into());
            }
            self.opt.stage = OptStage::Done(lines);
            self.cleaner.items.clear();
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(c) = &self.confirm {
            if let Some(ok) = confirm(ctx, &c.title, &c.body, c.warning.as_deref(), c.ok) {
                let c = self.confirm.take().unwrap();
                if ok {
                    self.run(c.action, ctx);
                }
            }
        }
        if self.opt.stage != OptStage::Closed {
            self.optimize_dialog(ctx);
        }
        self.refresh_trial_dialog(ctx);
        self.clean_test_dialog(ctx);
        // First launch: ask once whether to check for updates. Nothing goes online before the answer.
        if !self.updates.prefs.asked && self.confirm.is_none() && self.opt.stage == OptStage::Closed {
            self.update_opt_in(ctx);
        }
        toasts(ctx, &mut self.toasts);
    }
}

/// One line per tweak. Settings that are already right or wouldn't do anything on this PC are reported
/// as such and left alone, so the summary shows what really changed.
pub(crate) fn apply_tweaks(tweaks: &[Tweak]) -> Vec<String> {
    tweaks
        .iter()
        .map(|t| {
            let title = t.info().title;
            if let Some(why) = t.not_needed() {
                return format!("{NOT_NEEDED}{title}. {why}");
            }
            if t.is_applied() {
                return format!("{ALREADY}{title}");
            }
            match t.apply() {
                Ok(()) => match t.takes_effect() {
                    Some(when) => format!("✔ {title} ({when})"),
                    None => format!("✔ {title}"),
                },
                Err(e) => format!("✖ {title}: {e}"),
            }
        })
        .collect()
}

/// Line prefixes the result summary groups by.
pub(crate) const ALREADY: &str = "Already set: ";
pub(crate) const NOT_NEEDED: &str = "Not needed: ";

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(debug_assertions)]
        self.shots_tick(ctx);
        self.tray_tick(ctx);
        if let Some(page) = self.start_page.take() {
            match page.as_str() {
                // "game:2": the page of that game (opened once the game list has loaded).
                p if p.starts_with("game:") => {
                    self.gaming.pending_game = p[5..].parse().ok();
                    self.go(Page::Games, ctx);
                }
                "updates" => {
                    self.apps.tab = AppsTab::Updates;
                    self.go(Page::Apps, ctx);
                }
                "drivers" => {
                    self.drivers_view = DriversTab::Devices;
                    self.go(Page::Drivers, ctx);
                }
                "settings" => self.open_entry(crate::app::state::Entry::Settings(crate::app::state::SettingsTab::Permissions), ctx),
                "cleantest" => {
                    self.go(Page::Dashboard, ctx);
                    if self.clean.active.is_none() {
                        self.open_clean_test(ctx);
                    }
                }
                "profile" => {
                    self.gaming.windows_tab = WindowsTab::Performance;
                    self.go(Page::Windows, ctx);
                }
                "services" => {
                    self.gaming.windows_tab = WindowsTab::Services;
                    self.go(Page::Windows, ctx);
                }
                "driver" => {
                    self.drivers_view = DriversTab::Nvidia;
                    self.go(Page::Drivers, ctx);
                }
                "gpu" => self.go(Page::Gpu, ctx),
                "network" => self.go(Page::Network, ctx),
                _ => {}
            }
        }
        // A driver install that finished while Kestrel was closed (NVIDIA's OpenGL driver closes it mid-install).
        if !self.driver.pending_checked {
            self.driver.pending_checked = true;
            match crate::nvdriver::install::install_state() {
                crate::nvdriver::install::InstallState::Done(p) => {
                    self.drivers_view = DriversTab::Nvidia;
                    self.go(Page::Drivers, ctx);
                    self.driver_check(ctx, p);
                }
                crate::nvdriver::install::InstallState::Running => {
                    self.drivers_view = DriversTab::Nvidia;
                    self.go(Page::Drivers, ctx);
                    self.driver.waiting = true;
                }
                crate::nvdriver::install::InstallState::Idle => {}
            }
        }
        self.poll(ctx);
        self.game_mode_tick(ctx);
        // After the window is up (never delays startup), then whenever the daily check falls due while Kestrel keeps
        // running (in the tray, for example). A failed check (offline) is retried at most hourly.
        const RETRY: std::time::Duration = std::time::Duration::from_secs(60 * 60);
        if self.updates.prefs.enabled {
            let tried_recently = self.update_tried.is_some_and(|t| t.elapsed() < RETRY);
            if !tried_recently && self.updates.prefs.check_due(update::now()) {
                self.update_tried = Some(std::time::Instant::now());
                self.start_update_check(ctx, false);
            }
            // One frame an hour is enough to notice the check is due; nothing runs in between.
            ctx.request_repaint_after(RETRY);
        }
        if self.updates.download.running() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        // With automatic Game Mode on, look for newly installed games once per start (reads launcher files only).
        if self.gamemode.config.auto && !self.gamemode.scanned {
            self.gamemode.scanned = true;
            self.load_games(ctx);
        }
        if self.page == Page::Dashboard && !self.overview_requested {
            self.overview_requested = true;
            self.refresh_gaming(ctx);
            // Home's Next steps fill in by themselves: both only read. Drivers stay on a click, because their check
            // paces dozens of Microsoft Update Catalog searches and can take minutes.
            if self.cleaner.items.is_empty() {
                self.start_scan(ctx);
            }
            if self.upgrades.apps.is_none() && !self.upgrades.apps_job.running() {
                self.check_app_updates(ctx);
                self.upgrades.apps_auto = true;
            }
        }
        egui::SidePanel::left("rail")
            .exact_width(crate::ui::shell::RAIL_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::default().fill(RAIL).inner_margin(egui::Margin { left: 0, right: 0, top: 12, bottom: 12 }))
            .show(ctx, |ui| self.rail(ui));
        egui::SidePanel::left("list")
            .exact_width(crate::ui::shell::LIST_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::default().fill(SIDEBAR).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 8 }))
            .show(ctx, |ui| self.list_column(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin { left: 32, right: 24, top: 24, bottom: 0 }))
            .show(ctx, |ui| {
                // Readable line length on wide windows: content stops growing at 920 px.
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    // 12 px gutter so the scrollbar never sits on the lists' edge.
                    ui.set_max_width((ui.available_width() - 12.0).min(920.0));
                    self.status_bar(ui);
                    self.update_banner(ui);
                    self.clean_test_banner(ui);
                    if !self.search.trim().is_empty() {
                        self.search_results(ui);
                        ui.add_space(24.0);
                        return;
                    }
                    match self.page {
                        Page::Dashboard => self.dashboard(ui),
                        Page::GameMode => self.game_mode_screen(ui),
                        Page::Games => self.games_page(ui),
                        Page::Windows => self.windows_page(ui),
                        Page::Gpu => self.gpu_page(ui),
                        Page::Network => self.network_page(ui),
                        Page::Drivers => self.drivers_page(ui),
                        Page::Tools => self.tools_page(ui),
                        Page::Cleaner => self.cleaner_page(ui),
                        Page::Apps => self.apps_page(ui),
                        Page::Settings => self.settings_page(ui),
                    }
                    ui.add_space(24.0);
                });
            });
        self.dialogs(ctx);
    }

    /// Kestrel leaves nothing running, so closing it ends Game Mode and puts every setting back.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.tray = None;
        if let Some(h) = self.gamemode.hook.take() {
            gamemode::watch::stop(h);
        }
        if gamemode::is_active() {
            gamemode::restore();
        }
        // The new instance waits for this one's single-instance lock, so it starts once this process is gone.
        if let Some(exe) = self.relaunch.take() {
            if std::process::Command::new(&exe).arg(crate::system::RELAUNCHED).spawn().is_err() {
                log("Update: installed, but the new version didn't start; open Kestrel again");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_use_power_mode_not_plan() {
        let perf = Tweak::ALL.map(|t| Preset::Performance.includes(t));
        assert!(perf[Tweak::PowerMode.index()] && perf[Tweak::GameMode.index()]);
        let off = [Tweak::HighPerfPower, Tweak::NoMouseAccel, Tweak::UsbSuspendOff, Tweak::NoTransparency, Tweak::NoAnimations];
        for t in off.into_iter().chain([Tweak::NoBackgroundApps]) {
            assert!(!perf[t.index()], "{t:?} should not be in a preset");
        }
        assert!(!Preset::Balanced.includes(Tweak::PowerMode));
    }
}
