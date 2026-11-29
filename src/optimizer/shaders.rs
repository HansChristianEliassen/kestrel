//! Notices when the graphics driver changes. A new driver starts with an empty shader cache, so every game
//! compiles its shaders again: longer first loads and stutter in the first minutes, which looks like a problem
//! but isn't. Kestrel only remembers the driver versions it has seen, in %LOCALAPPDATA%\Kestrel\drivers-seen.txt.

use super::health::{self, Check};
use crate::utils::data_dir;

/// How long after a driver change Kestrel mentions it.
const RECENT_SECS: u64 = 14 * 24 * 3600;

/// One graphics adapter as last seen: name, driver version, when that version first appeared (0 = already there
/// when Kestrel first looked), and the version before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub gpu: String,
    pub version: String,
    pub since: u64,
    pub previous: String,
}

fn path() -> std::path::PathBuf {
    data_dir().join("drivers-seen.txt")
}

fn parse(text: &str) -> Vec<Seen> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 4).then(|| Seen { gpu: f[0].into(), version: f[1].into(), since: f[2].parse().unwrap_or(0), previous: f[3].into() })
        })
        .collect()
}

fn format(list: &[Seen]) -> String {
    list.iter().map(|s| format!("{}\t{}\t{}\t{}\n", s.gpu, s.version, s.since, s.previous)).collect()
}

/// The saved list brought up to date with the adapters present now (name, driver version). Adapters missing right
/// now are kept: during a clean driver install the card briefly has no driver, and forgetting it would make the
/// new driver look like a first sighting instead of a change.
fn merge(saved: &[Seen], now_present: &[(String, String)], now: u64) -> Vec<Seen> {
    let mut list: Vec<Seen> = now_present
        .iter()
        .filter(|(gpu, version)| !gpu.contains('\t') && !version.contains('\t') && !version.is_empty())
        .map(|(gpu, version)| match saved.iter().find(|s| &s.gpu == gpu) {
            Some(s) if &s.version == version => s.clone(),
            Some(s) => Seen { gpu: gpu.clone(), version: version.clone(), since: now, previous: s.version.clone() },
            None => Seen { gpu: gpu.clone(), version: version.clone(), since: 0, previous: String::new() },
        })
        .collect();
    let missing: Vec<Seen> = saved.iter().filter(|s| !list.iter().any(|l| l.gpu == s.gpu)).cloned().collect();
    list.extend(missing);
    list
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Reads the drivers now installed, records any change, and returns the list.
pub fn seen() -> Vec<Seen> {
    let saved = parse(&std::fs::read_to_string(path()).unwrap_or_default());
    let present: Vec<(String, String)> = health::gpu_drivers().into_iter().map(|(name, version, _)| (name, version)).collect();
    let list = merge(&saved, &present, now());
    if list != saved && !list.is_empty() {
        let _ = crate::utils::write_atomic(&path(), format(&list).as_bytes());
    }
    list
}

/// The newest driver change in the last two weeks.
pub fn recent(list: &[Seen], now: u64) -> Option<&Seen> {
    list.iter().filter(|s| s.since > 0 && now.saturating_sub(s.since) < RECENT_SECS).max_by_key(|s| s.since)
}

/// "today", "yesterday", "3 days ago".
fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) / 86_400 {
        0 => "today".into(),
        1 => "yesterday".into(),
        d => format!("{d} days ago"),
    }
}

fn detail(list: &[Seen], now: u64) -> String {
    match recent(list, now) {
        Some(s) => format!(
            "Kestrel found a new graphics driver {} ({} to {}). A new driver starts with an empty shader cache, so each game builds its shaders again: expect longer first loads and some stutter in the first minutes of play. That's normal and goes away as you play. If a game has a shader step in its menu or on first start, let it finish. Measure a game after one session on the new driver for a fair result.",
            ago(s.since, now),
            s.previous,
            s.version
        ),
        None if list.iter().any(|s| s.since > 0) => {
            "No graphics driver change in the last two weeks, so games use the shaders they already built.".into()
        }
        None => "Kestrel tells you here when the graphics driver changes, because each change empties the shader cache and games stutter for a while as they rebuild it.".into(),
    }
}

pub fn check() -> Check {
    Check { title: "Shader cache", detail: detail(&seen(), now()), attention: false, link: None, refresh_fix: Vec::new() }
}

/// Measure advice when this is the game's first measurement since a recent driver change and it stuttered.
/// `last_measured`: when the game was measured before (unix time).
pub fn measure_note(last_measured: Option<u64>, stuttered: bool) -> Option<(String, String)> {
    let list = seen();
    let change = recent(&list, now())?;
    if !stuttered || last_measured.is_some_and(|t| t >= change.since) {
        return None;
    }
    Some((
        "Shaders are being built again after the driver update".into(),
        format!(
            "Kestrel found a new graphics driver {}, and this is the game's first measurement since. Part of this stutter is likely the game compiling shaders for the new driver, which stops once it has played for a while. Play for 10 to 15 minutes and measure again before changing anything.",
            ago(change.since, now())
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn present(v: &str) -> Vec<(String, String)> {
        vec![("NVIDIA GeForce RTX 2070 SUPER".into(), v.into())]
    }

    #[test]
    fn first_sight_is_not_a_change() {
        let list = merge(&[], &present("32.0.15.9186"), 1000);
        assert_eq!(list[0].since, 0);
        assert!(recent(&list, 1000).is_none());
        assert!(detail(&list, 1000).starts_with("Kestrel tells you here"));
    }

    #[test]
    fn a_new_version_is_recorded_once() {
        let first = merge(&[], &present("1"), 1000);
        let changed = merge(&first, &present("2"), 5000);
        assert_eq!((changed[0].since, changed[0].previous.as_str()), (5000, "1"));
        // Seen again later: unchanged.
        assert_eq!(merge(&changed, &present("2"), 9000), changed);
        assert_eq!(parse(&format(&changed)), changed);
    }

    #[test]
    fn recent_window_and_wording() {
        let list = merge(&merge(&[], &present("1"), 0), &present("2"), 100_000);
        let d = detail(&list, 100_000 + 86_400 + 5);
        assert!(d.starts_with("Kestrel found a new graphics driver yesterday (1 to 2)."));
        assert!(recent(&list, 100_000 + RECENT_SECS).is_none());
        assert!(detail(&list, 100_000 + RECENT_SECS).starts_with("No graphics driver change"));
        assert_eq!(ago(0, 3 * 86_400), "3 days ago");
    }

    #[test]
    fn bad_lines_are_skipped() {
        assert!(parse("broken\nx\ty\n").is_empty());
        assert!(merge(&[], &[("a\tb".into(), "1".into())], 1).is_empty());
    }

    #[test]
    fn a_card_without_driver_for_a_while_is_remembered() {
        let before = merge(&[], &present("1"), 0);
        // Mid clean install: no NVIDIA driver, so the card isn't listed.
        let during = merge(&before, &[], 100);
        assert_eq!(during, before);
        let after = merge(&during, &present("2"), 200);
        assert_eq!((after[0].since, after[0].previous.as_str()), (200, "1"));
    }
}
