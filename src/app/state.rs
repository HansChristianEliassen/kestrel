use std::sync::mpsc::{channel, Receiver};

use eframe::egui;

use crate::cleaner::CleanItem;
use crate::gamemode;
use crate::optimizer::games::Game;
use crate::optimizer::health::Check;
use crate::optimizer::Tweak;
use crate::startup::StartupEntry;
use crate::uninstaller::InstalledApp;
use crate::upgrade::apps::AppUpdate;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Dashboard,
    Games,
    GameMode,
    Windows,
    Gpu,
    /// Network & input: the connection test, the input test and their settings.
    Network,
    Cleaner,
    Apps,
    Drivers,
    /// Health & tools: health checks, System analysis and Clean test.
    Tools,
    Settings,
}

impl Page {
    /// Sidebar order, in its groups (see `group`); Settings sits at the bottom.
    pub const ALL: [Page; 11] = [
        Page::Dashboard,
        Page::Games,
        Page::GameMode,
        Page::Windows,
        Page::Gpu,
        Page::Network,
        Page::Cleaner,
        Page::Apps,
        Page::Drivers,
        Page::Tools,
        Page::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Home",
            Page::Games => "Games",
            Page::GameMode => "Game Mode",
            Page::Windows => "Windows",
            Page::Gpu => "Graphics",
            Page::Network => "Network & input",
            Page::Cleaner => "Clean up",
            Page::Apps => "Apps",
            Page::Drivers => "Drivers",
            Page::Tools => "Health & tools",
            Page::Settings => "Settings",
        }
    }

    /// The rail area a page belongs to.
    pub fn area(self) -> Area {
        match self {
            Page::Dashboard => Area::Home,
            Page::Games | Page::GameMode => Area::Games,
            Page::Windows | Page::Gpu | Page::Network => Area::Optimize,
            Page::Cleaner => Area::Clean,
            Page::Apps | Page::Drivers => Area::Apps,
            Page::Tools => Area::Health,
            Page::Settings => Area::Settings,
        }
    }
}

/// The round icons on the rail. Each holds a few pages, listed in the column next to it.
#[derive(Clone, Copy, PartialEq)]
pub enum Area {
    Home,
    Games,
    Optimize,
    Clean,
    Apps,
    Health,
    /// Opened from the profile panel, not the rail.
    Settings,
}

impl Area {
    /// Rail order; Settings isn't on the rail.
    pub const RAIL: [Area; 6] = [Area::Home, Area::Games, Area::Optimize, Area::Clean, Area::Apps, Area::Health];

    pub fn label(self) -> &'static str {
        match self {
            Area::Home => "Home",
            Area::Games => "Games",
            Area::Optimize => "Optimize",
            Area::Clean => "Clean up",
            Area::Apps => "Apps & drivers",
            Area::Health => "Health & tools",
            Area::Settings => "Settings",
        }
    }

    pub fn icon(self) -> &'static str {
        use crate::ui::components::icon;
        match self {
            Area::Home => icon::HOME,
            Area::Games => icon::GAME,
            Area::Optimize => icon::SPEED,
            Area::Clean => icon::BROOM,
            Area::Apps => icon::APPS,
            Area::Health => icon::TOOLS,
            Area::Settings => icon::SETTINGS,
        }
    }

    /// The area's entries in the list column: (category heading, entries). A heading of "" draws none.
    pub fn entries(self) -> &'static [(&'static str, &'static [(&'static str, Entry)])] {
        use Entry as E;
        match self {
            Area::Home => &[("", &[("Overview", E::Page(Page::Dashboard))])],
            Area::Games => &[("", &[("Your games", E::Page(Page::Games)), ("Game Mode", E::Page(Page::GameMode))])],
            Area::Optimize => &[
                (
                    "Windows",
                    &[
                        ("Performance", E::Windows(WindowsTab::Performance)),
                        ("Startup apps", E::Windows(WindowsTab::Startup)),
                        ("Services", E::Windows(WindowsTab::Services)),
                        ("Privacy", E::Windows(WindowsTab::Privacy)),
                    ],
                ),
                ("Hardware", &[("Graphics", E::Page(Page::Gpu)), ("Network & input", E::Page(Page::Network))]),
            ],
            Area::Clean => &[(
                "",
                &[
                    ("Junk files", E::Cleanup(CleanupTab::Junk)),
                    ("Large files", E::Cleanup(CleanupTab::Large)),
                    ("Disk usage", E::Cleanup(CleanupTab::Usage)),
                ],
            )],
            Area::Apps => &[
                (
                    "Apps",
                    &[
                        ("Installed", E::Apps(AppsTab::Installed)),
                        ("Get apps", E::Apps(AppsTab::Get)),
                        ("Updates", E::Apps(AppsTab::Updates)),
                    ],
                ),
                ("Drivers", &[("Devices", E::Drivers(DriversTab::Devices)), ("NVIDIA driver", E::Drivers(DriversTab::Nvidia))]),
            ],
            Area::Health => &[(
                "",
                &[
                    ("Health checks", E::Tools(ToolsTab::Health)),
                    ("System analysis", E::Tools(ToolsTab::Analysis)),
                    ("Clean test", E::Tools(ToolsTab::CleanTest)),
                ],
            )],
            Area::Settings => &[(
                "",
                &[
                    ("Personalization", E::Settings(SettingsTab::Personal)),
                    ("Your setup", E::Settings(SettingsTab::Setup)),
                    ("Permissions & updates", E::Settings(SettingsTab::Permissions)),
                    ("Recovery", E::Settings(SettingsTab::Recovery)),
                    ("About", E::Settings(SettingsTab::About)),
                ],
            )],
        }
    }
}

/// One entry in the list column: a page, or a tab of one.
#[derive(Clone, Copy, PartialEq)]
pub enum Entry {
    Page(Page),
    Windows(WindowsTab),
    Cleanup(CleanupTab),
    Apps(AppsTab),
    Drivers(DriversTab),
    Tools(ToolsTab),
    Settings(SettingsTab),
}

impl Entry {
    pub fn page(self) -> Page {
        match self {
            Entry::Page(p) => p,
            Entry::Windows(_) => Page::Windows,
            Entry::Cleanup(_) => Page::Cleaner,
            Entry::Apps(_) => Page::Apps,
            Entry::Drivers(_) => Page::Drivers,
            Entry::Tools(_) => Page::Tools,
            Entry::Settings(_) => Page::Settings,
        }
    }
}

/// Settings, split into the entries of its list column.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum SettingsTab {
    #[default]
    Personal,
    Setup,
    Permissions,
    Recovery,
    About,
}

/// Tabs of the Windows page.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum WindowsTab {
    #[default]
    Performance,
    Startup,
    Services,
    Privacy,
}

/// Tabs of the Drivers page.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum DriversTab {
    #[default]
    Devices,
    /// The NVIDIA Driver Optimizer.
    Nvidia,
}

/// Drivers > NVIDIA driver.
#[derive(Default)]
pub struct DriverState {
    /// The NVIDIA card, looked up once (None inside: no NVIDIA card).
    pub gpu: Option<Option<crate::nvdriver::Gpu>>,
    pub studio: bool,
    pub releases: Job<Result<Vec<crate::nvdriver::Release>, String>>,
    pub list: Option<Result<Vec<crate::nvdriver::Release>, String>>,
    pub chosen: usize,
    /// Download progress and cancel, shared with the worker.
    pub progress: std::sync::Arc<crate::nvdriver::Progress>,
    /// What the current worker is doing.
    pub stage: std::sync::Arc<std::sync::Mutex<String>>,
    /// Download or import, then signature check, unpack and analysis.
    pub prepare: Job<Result<crate::nvdriver::Prepared, String>>,
    pub ready: Option<crate::nvdriver::Prepared>,
    pub error: Option<String>,
    pub preset: crate::nvdriver::package::Preset,
    pub keep: std::collections::BTreeSet<String>,
    pub clean: bool,
    /// Build and install: (installer exit code, folders left out).
    pub install: Job<Result<(), String>>,
    /// NVIDIA's installer is running (Kestrel was reopened, or opened, before it finished).
    pub waiting: bool,
    /// Install options, both on unless switched off.
    pub no_block: bool,
    pub no_profile: bool,
    /// Set when the confirmed install is a rollback to this kept version.
    pub rollback: Option<String>,
    /// Telemetry block: live status, and changing it.
    pub tele: Job<crate::nvdriver::telemetry::Status>,
    pub tele_now: Option<crate::nvdriver::telemetry::Status>,
    pub tele_set: Job<Result<(), String>>,
    /// Packages kept for rollback: (version, folder, bytes).
    pub kept: Job<Vec<(String, std::path::PathBuf, u64)>>,
    pub kept_now: Option<Vec<(String, std::path::PathBuf, u64)>>,
    /// Build into a chosen folder.
    pub export: Job<Result<std::path::PathBuf, String>>,
    pub verify: Job<Vec<crate::nvdriver::install::CheckLine>>,
    /// What the last install or export came to.
    pub outcome: Option<Result<String, String>>,
    pub checks: Vec<crate::nvdriver::install::CheckLine>,
    pub cleaning: Job<Result<(), String>>,
    /// Checked once at start for an install that finished while Kestrel was closed.
    pub pending_checked: bool,
}

/// Tabs of the Health & tools page.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum ToolsTab {
    #[default]
    Health,
    Analysis,
    CleanTest,
}

#[derive(Default)]
pub struct ServicesState {
    pub list: Vec<crate::services::Candidate>,
    pub load: Job<Vec<crate::services::Candidate>>,
    pub loaded: bool,
    /// Apply or Revert in progress: one result line per service.
    pub apply: Job<Vec<String>>,
}

/// One background operation: a short-lived thread whose result is picked up by the UI.
pub struct Job<T>(Option<Receiver<T>>);

impl<T> Default for Job<T> {
    fn default() -> Self {
        Job(None)
    }
}

impl<T: Send + 'static> Job<T> {
    pub fn start(&mut self, ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
        self.0 = Some(rx);
    }

    pub fn running(&self) -> bool {
        self.0.is_some()
    }

    pub fn poll(&mut self) -> Option<T> {
        let r = self.0.as_ref()?.try_recv().ok()?;
        self.0 = None;
        Some(r)
    }
}

pub enum Action {
    Clean,
    Uninstall(Vec<InstalledApp>),
    ApplyTweaks(Vec<Tweak>),
    RestoreAll,
    /// Swap in the verified update and restart.
    InstallUpdate,
    UpdateApps(Vec<AppUpdate>),
    /// Fresh installs from Apps > Get apps.
    InstallApps(Vec<AppUpdate>),
    /// The automatic fixes suggested after measuring a game.
    ApplyFixes(Vec<crate::optimizer::advice::Fix>),
    /// Reverts the fixes applied from the last measurement.
    UndoFixes(Vec<crate::optimizer::advice::Fix>),
    /// Drivers: restore point first, then these drivers (Windows Update installs its own; Kestrel the Catalog ones).
    InstallDrivers(Vec<(crate::upgrade::devices::Device, crate::upgrade::devices::Candidate)>),
    /// Drivers: put back the driver a device had before Kestrel changed it (instance id).
    RevertDriver(String),
    /// Apps > Installed: remove Microsoft Edge with its own uninstaller, then its program folder and shortcuts.
    RemoveEdge,
    /// Apps > Installed: delete these Edge leftovers (shortcuts, folders, or its browsing data).
    RemoveEdgeLeftovers(Vec<std::path::PathBuf>),
    /// Drivers > Chipset: restore point, then run this AMD Chipset Software file (signature checked first).
    InstallAmdPackage(std::path::PathBuf),
    /// Windows > Performance: the profile items to apply.
    ApplyProfile(Vec<crate::optimizer::profiles::Item>),
    /// Drivers > NVIDIA driver: build the stripped package and install it.
    InstallNvDriver,
    /// Settings > Remove Kestrel.
    RemoveKestrel,
}

pub struct Confirm {
    pub title: String,
    pub body: String,
    pub warning: Option<String>,
    pub ok: &'static str,
    pub action: Action,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum CleanupTab {
    #[default]
    Junk,
    Large,
    Usage,
}

#[derive(Default)]
pub struct CleanerState {
    pub items: Vec<CleanItem>,
    pub scan: Job<Vec<CleanItem>>,
    pub clean: Job<Vec<String>>,
    pub tab: CleanupTab,
    /// None until the large-files search has run once.
    pub large: Option<Vec<(std::path::PathBuf, u64)>>,
    pub large_job: Job<Vec<(std::path::PathBuf, u64)>>,
    /// Disk usage: the folder being shown and its entries, largest first.
    pub usage_dir: Option<std::path::PathBuf>,
    pub usage: Vec<crate::cleaner::usage::Entry>,
    pub usage_job: Job<Vec<crate::cleaner::usage::Entry>>,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum AppsTab {
    #[default]
    Installed,
    Get,
    Updates,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum SortBy {
    #[default]
    Name,
    Size,
}

/// Per app: (app name, folders it may have left behind with their sizes)
pub type Leftovers = Vec<(String, Vec<(std::path::PathBuf, u64)>)>;

#[derive(Default)]
pub struct AppsState {
    pub apps: Vec<InstalledApp>,
    pub note: Option<String>,
    pub load: Job<(Vec<InstalledApp>, Option<String>)>,
    /// One uninstaller after another: (result lines, leftovers).
    pub uninstall: Job<(Vec<String>, Leftovers)>,
    pub leftovers: Leftovers,
    /// Names in the running queue, and the index of the one whose uninstaller is running.
    pub queue: Vec<String>,
    pub queue_pos: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Set by "Stop waiting" while an uninstaller runs (moves on to the next app).
    pub stop_waiting: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set by "Cancel the rest": no further uninstallers start.
    pub cancel_queue: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Ids (`InstalledApp::id`) ticked for bulk uninstall.
    pub selected: std::collections::HashSet<String>,
    pub search: String,
    pub sort: SortBy,
    pub optional_only: bool,
    pub loaded: bool,
    pub tab: AppsTab,
    /// Get apps: the search box, its results (None before a search) and the ids ticked for installing.
    pub get_query: String,
    pub get_results: Option<Vec<AppUpdate>>,
    pub get_job: Job<Result<Vec<AppUpdate>, String>>,
    pub get_selected: std::collections::HashSet<String>,
}

#[derive(Default)]
pub struct StartupState {
    /// Memory in use now by the running startup apps, by program file name.
    pub memory: std::collections::HashMap<String, u64>,
    pub by_memory: bool,
    /// Kestrel itself starts with Windows (read when Settings opens).
    pub self_start: bool,
    /// Kestrel's shortcut is on the desktop (read when Settings opens).
    pub desktop_shortcut: bool,
    pub entries: Vec<StartupEntry>,
    pub load: Job<Vec<StartupEntry>>,
    /// (entry index, result) of a switch in progress; Task Scheduler can take a moment.
    pub toggle: Job<(usize, Result<(), String>)>,
    pub loaded: bool,
}

/// (applied, has saved original) per tweak, in `Tweak::ALL` order.
/// Plus why the setting wouldn't do anything on this PC, if it wouldn't.
pub type TweakStatus = Vec<(bool, bool, Option<String>)>;

/// (display device, old Hz, new Hz)
pub type RefreshChange = (String, u32, u32);

/// Tabs on a game's own page.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum GameTab {
    Measure,
    #[default]
    Settings,
    More,
}

/// (game name, exe file name, the measurement with its advice).
pub type MeasureResult = (String, String, Result<(crate::optimizer::measure::Stats, crate::optimizer::advice::Advice), String>);

/// Gaming > Per-game > Game settings, while open.
pub struct SettingsDialog {
    pub name: String,
    pub exe: String,
    pub source: Option<crate::optimizer::game_settings::Source>,
    pub preset: crate::optimizer::game_settings::Preset,
    /// What the chosen preset would change: (setting, from, to).
    pub changes: Vec<crate::optimizer::game_settings::Change>,
}

pub struct Measured {
    pub name: String,
    pub stats: crate::optimizer::measure::Stats,
    /// The measurement before this one, for the comparison.
    pub before: Option<crate::optimizer::measure::Stats>,
    pub advice: crate::optimizer::advice::Advice,
    /// Fixes applied from this result (kept for Undo); the next measurement shows the difference.
    pub applied: Vec<crate::optimizer::advice::Fix>,
}

pub struct GamingState {
    pub status: TweakStatus,
    pub status_job: Job<TweakStatus>,
    pub checks: Vec<Check>,
    pub checks_job: Job<Vec<Check>>,
    pub apply: Job<Vec<String>>,
    pub games: Vec<Game>,
    pub games_job: Job<Vec<Game>>,
    pub game_search: String,
    /// Refresh rates just raised and not yet confirmed: (when, changes).
    pub refresh_trial: Option<(std::time::Instant, Vec<RefreshChange>)>,
    /// A running measurement: (game name, exe file name, result).
    /// A running measurement: (game name, exe file name, result with advice).
    pub measure: Job<MeasureResult>,
    /// Game being measured and when it started (for the countdown).
    pub measuring: Option<(String, std::time::Instant)>,
    /// The latest measurement this session, shown on the Measure tab.
    pub last: Option<Measured>,
    /// Which of the games in `games` is running (checked every few seconds on a game's page).
    pub running: Option<usize>,
    pub running_checked: Option<std::time::Instant>,
    pub settings: Option<SettingsDialog>,
    /// The open game is installed on a hard drive (read when its page opens).
    pub on_hdd: bool,
    /// The game whose page is open on Games (index into `games`).
    pub selected_game: Option<usize>,
    pub game_tab: GameTab,
    pub windows_tab: WindowsTab,
    /// Game to open once the game list has loaded (after a restart as administrator from its page).
    pub pending_game: Option<usize>,
    /// Measure was clicked before PresentMon was installed: (game name, exe), started once the install finishes.
    pub pending_measure: Option<(String, String)>,
}

impl Default for GamingState {
    fn default() -> Self {
        GamingState {
            status: Vec::new(),
            status_job: Job::default(),
            checks: Vec::new(),
            checks_job: Job::default(),
            apply: Job::default(),
            selected_game: None,
            game_tab: GameTab::Measure,
            windows_tab: WindowsTab::Performance,
            pending_game: None,
            games: Vec::new(),
            games_job: Job::default(),
            game_search: String::new(),
            refresh_trial: None,
            measure: Job::default(),
            measuring: None,
            last: None,
            running: None,
            running_checked: None,
            pending_measure: None,
            settings: None,
            on_hdd: false,
        }
    }
}

pub fn tweak_status() -> TweakStatus {
    Tweak::ALL.iter().map(|t| (t.is_applied(), t.has_backup(), t.not_needed())).collect()
}

/// Puts back the saved originals of `tweaks`; with `everything`, also startup apps, services, a clean test,
/// profiles, per-game settings, refresh rates, the NVIDIA telemetry block and device drivers Kestrel installed.
/// One line per item, "✖" on failure.
pub fn restore(tweaks: &[Tweak], everything: bool) -> Vec<String> {
    let mut lines: Vec<String> = tweaks
        .iter()
        .filter_map(|t| match t.restore() {
            Ok(true) => Some(format!("✔ Restored: {}", t.info().title)),
            Ok(false) => None,
            Err(e) => Some(format!("✖ {}: {e}", t.info().title)),
        })
        .collect();
    if everything {
        lines.extend(crate::startup::restore_all());
        lines.extend(crate::services::restore_all());
        lines.extend(crate::cleantest::end());
        lines.extend(crate::optimizer::profiles::undo());
        lines.extend(crate::optimizer::gaming::restore_all_games());
        lines.extend(crate::optimizer::health::restore_displays());
        lines.extend(crate::nvdriver::telemetry::restore());
        lines.extend(crate::upgrade::devices::restore_all());
    }
    lines
}

/// Why Kestrel can't be removed yet, if it can't: a restore failed, an original is still saved, or a game's
/// settings file still has a preset (its original sits in Kestrel's folder, and only Undo knows the game's path).
fn removal_blockers(lines: &[String], still_saved: &[String], game_presets: &[String]) -> Option<String> {
    let mut why = Vec::new();
    if lines.iter().any(|l| l.starts_with('✖')) {
        why.push("Some changes couldn't be put back (listed below). Often Settings > Restart as administrator fixes that.".to_string());
    }
    if !still_saved.is_empty() {
        why.push(format!("Originals are still saved for: {}.", still_saved.join(", ")));
    }
    if !game_presets.is_empty() {
        why.push(format!(
            "Game settings presets are still on: {}. Use Undo on each game's Game settings tab first.",
            game_presets.join(", ")
        ));
    }
    (!why.is_empty()).then(|| format!("Kestrel wasn't removed, so no saved original is lost. {}", why.join(" ")))
}

/// Settings > Remove Kestrel: Restore everything, and only when nothing Kestrel saved is left, delete its data
/// folder, desktop shortcut and Start with Windows entry, then exit. Returns the lines when it stops instead.
pub fn remove_kestrel() -> Vec<String> {
    let dir = crate::utils::data_dir();
    let mut lines = restore(&Tweak::ALL.into_iter().rev().collect::<Vec<_>>(), true);
    let still_saved: Vec<String> = crate::utils::backup::all().into_keys().collect();
    let game_presets: Vec<String> = std::fs::read_dir(dir.join("game-settings"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".original").map(String::from))
        .collect();
    if let Some(why) = removal_blockers(&lines, &still_saved, &game_presets) {
        lines.insert(0, why);
        return lines;
    }
    for result in [crate::startup::autostart::set(false), crate::startup::shortcut::set(false)] {
        if let Err(e) = result {
            lines.insert(0, format!("Everything is restored, but Kestrel wasn't removed: {e}"));
            return lines;
        }
    }
    // From here nothing may write to the folder again, so Kestrel exits as soon as it's gone.
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        lines.insert(
            0,
            format!(
                "Everything is restored, but Kestrel's folder couldn't be deleted ({e}). Close Kestrel and delete {} yourself.",
                dir.display()
            ),
        );
        return lines;
    }
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    unsafe {
        MessageBoxW(
            None,
            w!("Kestrel is removed. Everything it changed is back as it was, and its data folder, desktop shortcut and Start with Windows entry are gone.\n\nDelete kestrel.exe yourself to finish."),
            w!("Kestrel"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
    std::process::exit(0);
}

#[cfg(test)]
mod remove_tests {
    use super::removal_blockers;

    #[test]
    fn removal_needs_a_clean_restore() {
        let ok = vec!["✔ Restored: Game Mode".to_string()];
        assert_eq!(removal_blockers(&ok, &[], &[]), None);
        let failed = vec!["✖ GPU scheduling: Needs administrator rights".to_string()];
        assert!(removal_blockers(&failed, &[], &[]).unwrap().contains("Restart as administrator"));
        assert!(removal_blockers(&ok, &["service:diagtrack".into()], &[]).unwrap().contains("service:diagtrack"));
        assert!(removal_blockers(&ok, &[], &["GameUserSettings".into()]).unwrap().contains("Undo on each game"));
    }
}

#[derive(Default, PartialEq)]
pub enum OptStage {
    #[default]
    Closed,
    Scanning,
    Review,
    Applying,
    Done(Vec<String>),
}

/// Why Game Mode is on.
pub struct GameModeOn {
    pub profile: gamemode::Profile,
    /// File name of the game that turned it on automatically; None when turned on by hand.
    pub game: Option<String>,
    /// That game has been seen running (a session started with Play waits for the game to start).
    pub seen: bool,
    /// When the session started: a Play session whose game never shows up ends after a while.
    pub started: std::time::Instant,
}

pub struct GameModeState {
    pub config: gamemode::Config,
    /// Result lines, and whether Game Mode changes are still applied afterwards.
    pub job: Job<(Vec<String>, bool)>,
    pub on: Option<GameModeOn>,
    pub hook: Option<windows::Win32::UI::Accessibility::HWINEVENTHOOK>,
    /// Turned off by hand while a game was running: don't turn it back on until that game closes.
    pub suppressed: bool,
    pub last_check: std::time::Instant,
    /// Scan for games was clicked: say so even when no new game turns up.
    pub scan_asked: bool,
    /// The scan at startup (with automatic Game Mode on) has been started.
    pub scanned: bool,
    /// Open apps for the background-app picker, with memory use, largest first.
    pub apps: Vec<(String, u64)>,
}

impl GameModeState {
    /// Open apps by memory use, leaving out the games in the Game Mode list (never opened).
    pub fn background_apps(&self) -> Vec<(String, u64)> {
        let games: Vec<String> = self.config.games.iter().map(|g| g.file_name()).collect();
        gamemode::watch::app_memory(&games)
    }
}

impl Default for GameModeState {
    fn default() -> Self {
        GameModeState {
            config: gamemode::Config::load(),
            job: Job::default(),
            on: None,
            hook: None,
            suppressed: false,
            last_check: std::time::Instant::now(),
            apps: Vec::new(),
            scan_asked: false,
            scanned: false,
        }
    }
}

pub struct UpdateState {
    pub prefs: crate::update::Prefs,
    pub check: Job<Result<Option<crate::update::Release>, String>>,
    /// The check was started from Settings, so "no update" and errors are reported.
    pub manual: bool,
    pub available: Option<crate::update::Release>,
    /// "Remind me later" was chosen this session.
    pub hidden: bool,
    pub download: Job<Result<std::path::PathBuf, String>>,
    /// (bytes done, bytes total) of the running download.
    pub progress: std::sync::Arc<(std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64)>,
    /// Verified update waiting for a restart.
    pub staged: Option<std::path::PathBuf>,
    pub last_error: Option<String>,
}

impl Default for UpdateState {
    fn default() -> Self {
        UpdateState {
            prefs: crate::update::Prefs::load(),
            check: Job::default(),
            manual: false,
            available: None,
            hidden: false,
            download: Job::default(),
            progress: Default::default(),
            staged: None,
            last_error: None,
        }
    }
}

/// What the Optimize PC scan found.
pub struct OptScan {
    pub tweaks: Vec<Tweak>,
    pub already_active: usize,
    pub items: Vec<CleanItem>,
    pub startup_enabled: usize,
    /// Displays below their maximum refresh rate: (device, current Hz, max Hz).
    pub refresh: Vec<(String, u32, u32)>,
    /// Titles of other health checks that need attention (report only).
    pub attention: Vec<&'static str>,
    /// Memory integrity is on (offered, unticked, behind a warning).
    pub memory_integrity: bool,
    /// Startup apps worth turning off: (entry, ticked by default, why).
    pub startup_off: Vec<(StartupEntry, bool, &'static str)>,
    /// Detected games not yet in the Game Mode list: (name, exe).
    pub gm_games: Vec<(String, String)>,
    /// Preinstalled extras that can be removed (Store apps, reinstallable).
    pub extras: Vec<InstalledApp>,
}

#[derive(Default)]
pub struct OptState {
    pub stage: OptStage,
    pub scan: Job<OptScan>,
    pub apply: Job<Vec<String>>,
    pub tweaks: Vec<(Tweak, bool)>,
    pub already_active: usize,
    pub items: Vec<CleanItem>,
    pub startup_enabled: usize,
    pub restore_point: bool,
    /// The review list is open; the dialog starts with a one-line summary.
    pub details: bool,
    pub refresh: Vec<(String, u32, u32)>,
    pub refresh_on: bool,
    pub attention: Vec<&'static str>,
    /// None when memory integrity is already off; Some(ticked) when it's offered.
    pub memory_integrity: Option<bool>,
    pub startup_off: Vec<(StartupEntry, bool, &'static str)>,
    pub gm_games: Vec<(String, String)>,
    /// "Game Mode for your games" is ticked.
    pub gm_on: bool,
    pub extras: Vec<InstalledApp>,
    pub extras_on: bool,
}

/// The Updates page: app updates through winget, driver updates through Windows Update.
#[derive(Default)]
pub struct UpgradeState {
    /// None until the first check.
    pub apps: Option<Vec<AppUpdate>>,
    pub apps_job: Job<Result<Vec<AppUpdate>, String>>,
    /// The running check started by itself when Home opened: a failure (offline) is logged, not shown.
    pub apps_auto: bool,
    /// Ids ticked for "Update selected".
    pub apps_selected: std::collections::HashSet<String>,
    /// One `winget upgrade` after another: result lines.
    pub install: Job<Vec<String>>,
    /// Names in the running queue, and the index of the one updating.
    pub queue: Vec<String>,
    pub queue_pos: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub cancel_queue: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Drivers: every device and the newer drivers found, from the last check (None until then).
    pub devices: Option<Vec<crate::upgrade::devices::Found>>,
    /// What couldn't be checked in the last scan (Windows Update or the Catalog unreachable).
    pub device_notes: Vec<String>,
    pub device_scan: Job<(Vec<crate::upgrade::devices::Found>, Vec<String>)>,
    /// Scan progress: devices looked up so far, and how many will be.
    pub scan_done: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub scan_total: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Instance ids ticked for Install selected.
    pub drivers_selected: std::collections::HashSet<String>,
    /// (result lines, restart needed)
    pub driver_install: Job<Result<(Vec<String>, bool), String>>,
    pub restart_needed: bool,
    /// Devices whose driver Kestrel changed: (instance id, original driver version). Re-read after changes.
    pub driver_backups: Option<Vec<(String, String)>>,
    /// Processor maker, board and chipset; read when the Drivers tab first shows.
    pub platform: Option<crate::upgrade::chipset::Platform>,
    /// Graphics adapters: (name, driver version, age in months). Read when the page opens.
    pub gpus: Vec<(String, String, Option<i32>)>,
    /// Date Windows Update resumes (YYYY-MM-DD), while paused. Read when the page opens.
    pub wu_paused: Option<String>,
    /// Weeks chosen for "Pause for" (1, 2 or 5).
    pub pause_weeks: u64,
    /// The running queue installs new apps (Get apps) rather than updating.
    pub new_installs: bool,
    /// Updates hidden by "Skip this version" in the last check.
    pub skipped: usize,
}

/// Clean test: the review dialog and the running test.
#[derive(Default)]
pub struct CleanTestState {
    pub open: bool,
    pub plan: Job<crate::cleantest::Plan>,
    pub loaded: Option<crate::cleantest::Plan>,
    /// Item ids the user unticked in the review.
    pub unticked: std::collections::HashSet<String>,
    /// Starting or ending a test: one line per item.
    pub run: Job<Vec<String>>,
    /// Lines from a test just started, shown with Restart now.
    pub started: Option<Vec<String>>,
    /// (services, startup apps) off while a test is on.
    pub active: Option<(usize, usize)>,
}

/// Windows > System analysis.
#[derive(Default)]
pub struct AnalysisState {
    pub loaded: bool,
    pub job: Job<(crate::optimizer::analysis::Snapshot, Vec<crate::optimizer::analysis::Finding>)>,
    pub now: Option<crate::optimizer::analysis::Snapshot>,
    pub findings: Vec<crate::optimizer::analysis::Finding>,
    pub baseline: Option<crate::optimizer::analysis::Snapshot>,
}

/// Windows > Performance > Profile.
#[derive(Default)]
pub struct ProfileState {
    pub profile: crate::optimizer::profiles::Profile,
    /// The profile the current plan was made for.
    pub loaded: Option<crate::optimizer::profiles::Profile>,
    pub plan: Job<(crate::optimizer::profiles::Hardware, Vec<crate::optimizer::profiles::Item>)>,
    pub hw: Option<crate::optimizer::profiles::Hardware>,
    pub items: Vec<crate::optimizer::profiles::Item>,
    /// Ticked item ids.
    pub ticked: std::collections::HashSet<String>,
    /// Applying or undoing: one line per item.
    pub apply: Job<Vec<String>>,
    /// A profile has been applied and not undone (for the status bar).
    pub applied: bool,
}

/// (Edge if installed, leftover shortcuts and folders, browsing data folder, Edge is the default browser).
pub type EdgeView = (Option<crate::uninstaller::edge::Edge>, Vec<std::path::PathBuf>, Option<std::path::PathBuf>, bool);

/// Apps > Installed > Microsoft Edge: what's there (read when needed), and the running removal.
#[derive(Default)]
pub struct EdgeState {
    pub view: Option<EdgeView>,
    pub job: Job<Vec<String>>,
}

/// Settings > Export / Import my setup.
#[derive(Default)]
pub struct SetupState {
    pub job: Job<SetupDone>,
    /// The import review list, open until applied or cancelled.
    pub review: Option<Vec<crate::setup::Item>>,
}

pub enum SetupDone {
    Exported(Result<String, String>),
    Review(Result<Vec<crate::setup::Item>, String>),
    Applied(Vec<String>),
}

/// Network & input > Input test: the running test (true = mouse) and the last result of each.
#[derive(Default)]
pub struct InputTestState {
    pub job: Job<(bool, Result<crate::optimizer::input::Rate, String>)>,
    pub mouse_running: bool,
    pub mouse: Option<Result<crate::optimizer::input::Rate, String>>,
    pub controller: Option<Result<crate::optimizer::input::Rate, String>>,
}

/// Network > Test.
#[derive(Default)]
pub struct NetTestState {
    pub job: Job<Result<crate::optimizer::network::NetResult, String>>,
    pub last: Option<Result<crate::optimizer::network::NetResult, String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_in_the_list_column_of_its_area() {
        let areas = Area::RAIL.into_iter().chain([Area::Settings]);
        let entries: Vec<(Area, Entry)> =
            areas.flat_map(|a| a.entries().iter().flat_map(move |(_, l)| l.iter().map(move |(_, e)| (a, *e)))).collect();
        for (area, e) in &entries {
            assert!(e.page().area() == *area, "{} is listed under the wrong area", e.page().label());
        }
        for p in Page::ALL {
            assert!(entries.iter().any(|(_, e)| e.page() == p), "{} can't be reached", p.label());
        }
    }
}
