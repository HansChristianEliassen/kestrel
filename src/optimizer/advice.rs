//! What a measurement means, in plain words, and what to do about it. Fixes Kestrel can make itself (reversible
//! settings, the refresh rate, the fast GPU for this game) are applied with one click; the rest are explained,
//! with a button to the right place where there is one. Built from the existing health checks and tweaks.

use super::gaming::GameSetting;
use super::health::{self, Check};
use super::measure::Stats;
use super::Tweak;

#[derive(Clone)]
pub enum Fix {
    Tweak(Tweak),
    /// Run this game (exe path) on the high-performance GPU.
    GameGpu(String),
    /// Displays below their maximum refresh rate: (device, current Hz, max Hz). Uses the keep-or-revert dialog.
    Refresh(Vec<(String, u32, u32)>),
    /// Stop these apps from starting with Windows (the reversible Startup apps switch).
    Startup(Vec<crate::startup::StartupEntry>),
    /// Add this game (exe path) to Game Mode with the Performance profile, and turn on automatic Game Mode.
    GameModeFor(String),
}

/// A button to the right place: (label, URI).
pub type Link = Option<(&'static str, &'static str)>;

#[derive(Clone)]
pub struct Advice {
    /// Fixes Kestrel can apply: (title, why it helps, fix).
    pub auto: Vec<(String, String, Fix)>,
    /// Things only the user can do: (title, what and why, optional button (label, URI)).
    pub manual: Vec<(String, String, Link)>,
}

/// Whether the result is fine, and a plain-language verdict.
/// What holds the frame rate back, from PresentMon's GPU-busy share and the frame pattern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    /// The graphics card is busy for nearly the whole frame (percent).
    Gpu(f64),
    /// The graphics card waits for the processor (and Windows) for part of each frame (percent busy).
    Cpu(f64),
    /// V-Sync or a frame limiter holds the game at this many FPS.
    Capped(u32),
    /// PresentMon didn't report GPU busy time.
    Unknown,
}

pub fn limit(s: &Stats) -> Limit {
    match (s.capped_at, s.gpu_busy_pct) {
        (Some(cap), _) => Limit::Capped(cap),
        (None, Some(b)) if b >= 85.0 => Limit::Gpu(b),
        (None, Some(b)) => Limit::Cpu(b),
        (None, None) => Limit::Unknown,
    }
}

/// One plain line saying what limits the game.
pub fn limit_text(l: Limit) -> Option<String> {
    match l {
        Limit::Gpu(b) => Some(format!(
            "Limited by the graphics card (busy {b:.0}% of each frame). The game's own settings help most; Windows changes won't add much here."
        )),
        Limit::Cpu(b) => Some(format!(
            "Limited by the processor or what runs next to the game: the graphics card is only busy {b:.0}% of each frame and waits for the rest."
        )),
        Limit::Capped(cap) => Some(format!("Held at {cap} FPS by V-Sync or a frame limit, so it can't go faster than that.")),
        Limit::Unknown => None,
    }
}

pub fn verdict(s: &Stats) -> (bool, String) {
    // A game held steadily at a limit runs as smoothly as it can at that limit.
    if let (Some(cap), false) = (s.capped_at, s.stutter_pct > 2.0) {
        return (true, format!("Runs steadily at {cap} FPS, held there by V-Sync or a frame limit."));
    }
    let low = s.avg_fps < 60.0;
    let uneven = s.low_fps < 0.5 * s.avg_fps || s.stutter_pct > 2.0;
    let (avg, lows) = (s.avg_fps.round(), s.low_fps.round());
    let text = match (low, uneven) {
        (false, false) => format!("Runs smoothly: {avg} FPS on average, and even the slowest moments stay at {lows} FPS."),
        (true, false) => format!("The frame rate is low: {avg} FPS on average. Under about 60 FPS, games feel less smooth and responsive."),
        (false, true) => {
            format!("The game stutters: it averages {avg} FPS, but the slowest moments drop to {lows} FPS, which you feel as hitches.")
        }
        (true, true) => format!("The frame rate is low and uneven: {avg} FPS on average, dropping to {lows} FPS in the slowest moments."),
    };
    (!low && !uneven, text)
}

/// Looks for causes on this PC (reads settings and runs the health checks; takes a few seconds).
/// `in_game_mode`: the game is already in the Game Mode list with automatic Game Mode on.
/// `latency`: which drivers held up the processor while measuring (None if that trace couldn't run).
pub fn advise(exe: &str, build: u32, in_game_mode: bool, stats: &Stats, latency: Option<&super::latency::Report>) -> Advice {
    let bottleneck = limit(stats);
    let mut auto = Vec::new();
    for t in [Tweak::GameMode, Tweak::GameDvrOff, Tweak::WindowedGames, Tweak::PowerMode, Tweak::GpuScheduling, Tweak::NvShaderCache] {
        if t.unsupported(build).is_none() && !t.is_applied() && t.not_needed().is_none() {
            let info = t.info();
            auto.push((info.title.to_string(), info.benefit.to_string(), Fix::Tweak(t)));
        }
    }
    // Only PCs with two graphics chips (most gaming laptops) can run a game on the wrong one.
    let saved = crate::utils::backup::all();
    if health::gpu_drivers().len() >= 2 && !GameSetting::HighPerfGpu.status(exe, &saved).0 {
        auto.push((
            "Use the fast graphics card for this game".into(),
            "This PC has two graphics chips, and Windows may be running the game on the slower, power-saving one.".into(),
            Fix::GameGpu(exe.to_string()),
        ));
    }
    let file = std::path::Path::new(exe).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !in_game_mode && crate::gamemode::watch::protected(&file).is_none() {
        auto.push((
            "Game Mode for this game".into(),
            "While you play, background apps in your list get efficiency mode and power settings switch to performance; all undone when the game closes.".into(),
            Fix::GameModeFor(exe.to_string()),
        ));
    }
    let entries = crate::startup::list();
    let startup: Vec<crate::startup::StartupEntry> =
        crate::startup::recommended(&entries).into_iter().filter(|(_, on, _)| *on).map(|(i, ..)| entries[i].clone()).collect();
    if !startup.is_empty() {
        let names: Vec<&str> = startup.iter().map(|e| e.name.as_str()).collect();
        auto.push((
            format!("Stop {} from starting with Windows", names.join(", ")),
            "They keep running in the background and use memory and processor time while you play. They still open when you start them."
                .into(),
            Fix::Startup(startup),
        ));
    }
    let checks = health::run();
    let mut manual = Vec::new();
    if !Tweak::MemoryIntegrityOff.is_applied() {
        manual.push((
            "Memory integrity is on".to_string(),
            "This Windows security feature costs about 4 to 10 percent in games limited by the processor. Turning it off is a security trade-off, so Kestrel never does it on its own: it's offered in Home > Set up this PC for gaming, or you can change it in Windows Security.".to_string(),
            Some(("Open Core isolation", "windowsdefender://coreisolation")),
        ));
    }
    for c in checks {
        if !c.refresh_fix.is_empty() {
            let (_, cur, max) = c.refresh_fix[0];
            auto.push((
                format!("Raise the screen's refresh rate to {max} Hz"),
                format!("Your screen runs at {cur} Hz but supports {max} Hz, so you can't see more than {cur} FPS."),
                Fix::Refresh(c.refresh_fix.clone()),
            ));
        } else if wanted(&c) {
            manual.push((c.title.to_string(), c.detail, c.link));
        }
    }
    // What helps most depends on what limits the game; those items come first.
    let gpu_name = health::gpu_drivers().into_iter().map(|g| g.0).find(|n| !n.contains("Basic")).unwrap_or_default().to_lowercase();
    let first: Vec<(String, String, Link)> = match bottleneck {
        Limit::Gpu(_) => {
            let rtx = gpu_name.contains("rtx");
            let (upscaler, app): (&str, Link) = if gpu_name.contains("nvidia") {
                (if rtx { "DLSS" } else { "FSR or XeSS" }, Some(("NVIDIA app", "https://www.nvidia.com/en-us/software/nvidia-app/")))
            } else if gpu_name.contains("amd") || gpu_name.contains("radeon") {
                ("FSR", Some(("AMD Software", "https://www.amd.com/en/products/software/adrenalin.html")))
            } else {
                ("XeSS or FSR", None)
            };
            vec![
                (
                    format!("Turn on {upscaler} in the game"),
                    format!("Upscaling renders fewer pixels and sharpens the picture back up. In the game's graphics settings, set {upscaler} to Quality or Balanced: often 30 to 70 percent more FPS with little visible difference."),
                    None,
                ),
                (
                    "Lower the heaviest graphics settings".into(),
                    "Shadows, ray tracing, volumetric fog and clouds, and resolution scale cost the most. Lowering them one step each helps far more than any Windows setting when the graphics card is the limit.".into(),
                    app,
                ),
            ]
        }
        Limit::Cpu(_) => vec![(
            "Lower the settings that load the processor".into(),
            "Crowd and traffic density, view or draw distance, physics and simulation quality load the processor. Graphics settings like shadows matter less here. Closing apps running next to the game helps too.".into(),
            None,
        )],
        Limit::Capped(cap) => vec![(
            format!("Raise or remove the {cap} FPS limit"),
            format!("The game is held at {cap} FPS by V-Sync or a frame limiter in its settings. If your screen can show more, turn V-Sync off or raise the limit. With G-SYNC or FreeSync, a limit a few FPS below the screen's refresh rate is smoothest."),
            None,
        )],
        Limit::Unknown => vec![(
            "Lower the game's graphics settings".into(),
            "In the game's video or graphics options, choose a lower preset, or turn down resolution scale, shadows and effects. This often helps more than any Windows setting.".into(),
            None,
        )],
    };
    // Memory integrity matters when the processor is the limit; otherwise it goes after the game's settings.
    if !matches!(bottleneck, Limit::Cpu(_)) {
        if let Some(i) = manual.iter().position(|m| m.0 == "Memory integrity is on") {
            let item = manual.remove(i);
            manual.push(item);
        }
    }
    manual.splice(0..0, first);
    // Right after a driver update the first run stutters while shaders compile; say so before any other advice.
    // Measurements are saved under the game's file name, not its full path.
    let last = super::measure::history(&file).last().map(|(t, _)| *t);
    if let Some((title, text)) = super::shaders::measure_note(last, !verdict(stats).0) {
        manual.insert(0, (title, text, None));
    }
    // A driver that stalled the processor during the hitches explains them better than any setting.
    if let Some((title, text)) = latency.and_then(super::latency::advice) {
        manual.insert(0, (title, text, Some(("Device Manager", "devmgmt.msc"))));
    }
    // A card that is full or overheating holds the game back whatever else limits it, so these go first.
    if let Some(item) = overheating(stats) {
        manual.insert(0, item);
    }
    if let Some(item) = vram_full(stats) {
        manual.insert(0, item);
    }
    Advice { auto, manual }
}

/// Advice when the graphics card's own memory was at least 90% full while measuring.
fn vram_full(s: &Stats) -> Option<(String, String, Link)> {
    let (used, total) = s.vram?;
    if total == 0 || used * 10 < total * 9 {
        return None;
    }
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    Some((
        "Graphics memory is almost full".into(),
        format!(
            "The game used {:.1} of the graphics card's {:.0} GB. When it fills up, textures spill into much slower system memory and the game hitches. Lower Texture quality one step in the game's settings (often frees 1 to 2 GB with little visible difference); ray tracing and frame generation use graphics memory too. Closing browsers and video apps next to the game also helps.",
            gb(used),
            gb(total)
        ),
        None,
    ))
}

/// Advice when an NVIDIA card slowed itself down because of heat in at least a tenth of the measurement.
fn overheating(s: &Stats) -> Option<(String, String, Link)> {
    let (pct, temp) = s.heat?;
    if pct < 10 {
        return None;
    }
    Some((
        "The graphics card slowed down because of heat".into(),
        format!(
            "It held back its speed to cool down during {pct}% of the measurement, at up to {temp} °C. That costs FPS and makes frame times uneven. Clean the dust out of the card and case and check the case fans. In MSI Afterburner, a steeper fan curve or a Power limit of 80 to 90% usually costs only a few percent of FPS and runs much cooler. Cards a few years old often need new thermal paste."
        ),
        None,
    ))
}

/// Health findings that can cost frame rate or cause stutter (not the network or security status).
fn wanted(c: &Check) -> bool {
    // HDR and colour findings affect the picture, not the frame rate.
    c.attention && !matches!(c.title, "Network connection" | "Memory integrity (Core isolation)" | "HDR and colour")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(avg: f64, low: f64, stutter: f64) -> Stats {
        Stats {
            frames: 1000,
            avg_fps: avg,
            low_fps: low,
            stutter_pct: stutter,
            gpu_busy_pct: None,
            capped_at: None,
            vram: None,
            heat: None,
        }
    }

    #[test]
    fn limits() {
        let mut st = s(100.0, 70.0, 0.2);
        assert_eq!(limit(&st), Limit::Unknown);
        st.gpu_busy_pct = Some(97.0);
        assert_eq!(limit(&st), Limit::Gpu(97.0));
        st.gpu_busy_pct = Some(55.0);
        assert!(matches!(limit(&st), Limit::Cpu(_)) && limit_text(limit(&st)).unwrap().contains("55%"));
        st.capped_at = Some(165);
        assert_eq!(limit(&st), Limit::Capped(165));
        assert!(verdict(&st).0 && verdict(&st).1.contains("165 FPS"));
    }

    #[test]
    fn overheating_threshold() {
        let mut st = s(60.0, 25.0, 3.0);
        assert!(overheating(&st).is_none());
        st.heat = Some((5, 83));
        assert!(overheating(&st).is_none());
        st.heat = Some((40, 87));
        assert!(overheating(&st).unwrap().1.contains("40% of the measurement, at up to 87 °C"));
    }

    #[test]
    fn vram_full_threshold() {
        const GB: u64 = 1 << 30;
        let mut st = s(60.0, 25.0, 3.0);
        assert!(vram_full(&st).is_none());
        st.vram = Some((7 * GB, 8 * GB)); // 87.5%: fine
        assert!(vram_full(&st).is_none());
        st.vram = Some((7 * GB + GB / 2, 8 * GB)); // 93.75%
        assert!(vram_full(&st).unwrap().1.contains("7.5 of the graphics card's 8 GB"));
        st.vram = Some((1, 0));
        assert!(vram_full(&st).is_none());
    }

    #[test]
    fn verdicts() {
        assert!(verdict(&s(144.0, 110.0, 0.3)).0);
        let (ok, text) = verdict(&s(45.0, 38.0, 0.5));
        assert!(!ok && text.starts_with("The frame rate is low:"));
        let (ok, text) = verdict(&s(120.0, 40.0, 0.8));
        assert!(!ok && text.starts_with("The game stutters"));
        assert!(!verdict(&s(120.0, 90.0, 3.0)).0); // many hitches even with good lows
        assert!(verdict(&s(45.0, 20.0, 5.0)).1.starts_with("The frame rate is low and uneven"));
    }
}
