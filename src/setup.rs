//! Settings > Export / Import my setup: which Kestrel settings are on, which services and startup apps Kestrel
//! turned off, and the Game Mode setup, in one text file. Importing shows a review list first and changes things
//! through the same reversible paths as everywhere else (originals saved, Restore everything puts them back).
//! The file holds no original values: those belong to the PC they came from.

use crate::optimizer::Tweak;

/// Turned on only when the user ticks them: security trade-offs.
const UNTICKED: [Tweak; 2] = [Tweak::MemoryIntegrityOff, Tweak::UpdatesOff];

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Tweak(Tweak),
    /// A Services row, by title.
    Service(String),
    /// A startup app to turn off, by name.
    StartupOff(String),
    /// Game Mode's settings file, whole.
    GameMode(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub kind: Kind,
    /// Ticked when the review list opens.
    pub ticked: bool,
}

/// The file's text for this PC.
pub fn export(version: &str) -> String {
    let mut s = format!(
        "# Kestrel setup, exported by Kestrel {version} on {}. Import it in Settings > Import a setup.\n",
        crate::system::local_time()
    );
    for t in Tweak::ALL.into_iter().filter(|t| t.is_applied()) {
        s.push_str(&format!("tweak\t{}\n", t.key()));
    }
    // Services and startup apps Kestrel turned off (not ones that were off already).
    for c in crate::services::candidates().into_iter().filter(|c| c.saved && c.applied()) {
        s.push_str(&format!("service\t{}\n", c.title));
    }
    for e in crate::startup::list().into_iter().filter(|e| !e.enabled && !e.protected) {
        s.push_str(&format!("startup-off\t{}\n", e.name));
    }
    for line in crate::gamemode::Config::load().to_text().lines() {
        s.push_str(&format!("gamemode\t{line}\n"));
    }
    s
}

/// The file's entries: (kind, value). Unknown kinds and comments are skipped, so newer files still import.
fn entries(text: &str) -> Vec<(&str, &str)> {
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect()
}

/// What importing `text` would change on this PC: only what isn't already so here.
pub fn review(text: &str, build: u32) -> Result<Vec<Item>, String> {
    let entries = entries(text);
    if entries.is_empty() {
        return Err("This isn't a Kestrel setup file, or it's empty.".into());
    }
    let (services, startup) = (crate::services::candidates(), crate::startup::list());
    let mut items = Vec::new();
    for (kind, value) in &entries {
        match *kind {
            "tweak" => {
                if let Some(t) = Tweak::ALL.into_iter().find(|t| t.key() == *value && t.unsupported(build).is_none() && !t.is_applied()) {
                    items.push(Item { label: t.info().title.to_string(), kind: Kind::Tweak(t), ticked: !UNTICKED.contains(&t) });
                }
            }
            "service" if services.iter().any(|c| c.title == *value && !c.applied()) => {
                items.push(Item { label: format!("Service: {value}"), kind: Kind::Service(value.to_string()), ticked: true });
            }
            "startup-off" if startup.iter().any(|e| e.name == *value && e.enabled && !e.protected) => {
                items.push(Item {
                    label: format!("Don't start with Windows: {value}"),
                    kind: Kind::StartupOff(value.to_string()),
                    ticked: true,
                });
            }
            _ => {}
        }
    }
    let game_mode: String = entries.iter().filter(|(k, _)| *k == "gamemode").map(|(_, v)| format!("{v}\n")).collect();
    if !game_mode.is_empty() && game_mode != crate::gamemode::Config::load().to_text() {
        let c = crate::gamemode::Config::parse(&game_mode);
        items.push(Item {
            label: format!(
                "Game Mode: {} game(s), {} app(s) to close, automatic {}",
                c.games.len(),
                c.close.len(),
                if c.auto { "on" } else { "off" }
            ),
            kind: Kind::GameMode(game_mode),
            ticked: true,
        });
    }
    Ok(items)
}

/// Applies the ticked items. One line per item.
pub fn apply(items: &[Item]) -> Vec<String> {
    let mut out = Vec::new();
    for item in items.iter().filter(|i| i.ticked) {
        let result = match &item.kind {
            Kind::Tweak(t) => t.apply(),
            Kind::Service(title) => match crate::services::candidates().into_iter().find(|c| c.title == title) {
                Some(c) => {
                    out.extend(crate::services::apply(&c));
                    continue;
                }
                None => Err("not on this PC".into()),
            },
            Kind::StartupOff(name) => match crate::startup::list().into_iter().find(|e| &e.name == name) {
                Some(e) => crate::startup::set_enabled(&e, false),
                None => Err("not on this PC".into()),
            },
            Kind::GameMode(text) => crate::gamemode::Config::parse(text).save(),
        };
        out.push(match result {
            Ok(()) => format!("✔ {}", item.label),
            Err(e) => format!("✖ {}: {e}", item.label),
        });
    }
    crate::utils::log(&format!("Imported a setup: {} item(s)", out.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_skip_comments_and_keep_tabs_in_values() {
        let text = "# Kestrel setup\ntweak\tgame_mode\ngamemode\tgame\tperformance\tC:\\Games\\a.exe\nnonsense\n";
        assert_eq!(entries(text), vec![("tweak", "game_mode"), ("gamemode", "game\tperformance\tC:\\Games\\a.exe")]);
    }

    #[test]
    fn not_a_setup_file() {
        assert!(review("hello", 26200).is_err());
        assert!(review("", 26200).is_err());
    }

    #[test]
    fn every_tweak_key_is_unique() {
        let mut keys: Vec<&str> = Tweak::ALL.iter().map(|t| t.key()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), Tweak::ALL.len());
    }

    #[test]
    #[ignore = "reads this PC's settings"]
    fn live_export_and_review_round_trip() {
        let text = export("test");
        eprintln!("{text}");
        // Everything exported from this PC is already so here, except Game Mode if it's unchanged: nothing to do.
        let items = review(&text, crate::system::windows_build()).unwrap();
        eprintln!("{items:#?}");
        assert!(items.is_empty());
    }
}
