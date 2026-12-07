//! Play: how to start a game the way its launcher expects. Battle.net and Riot games quit at once when their exe
//! is started directly, and Steam and Epic games often restart through their launcher anyway, so Play asks the
//! launcher. Read-only: it reads launcher manifests and checks that files exist.

use std::fs;
use std::path::{Path, PathBuf};

use super::games::vdf_values;
use crate::system::env_path;
use crate::utils::json_str;

#[derive(Debug, PartialEq)]
pub enum Launch {
    /// A launcher link, opened through Explorer so the game never inherits Kestrel's administrator rights.
    Uri(String),
    /// The launcher's exe with arguments, and the launcher's name for messages.
    Command { exe: String, args: String, launcher: &'static str },
    /// The game's own exe, through Explorer.
    Exe,
}

/// Battle.net's launch codes by game exe (from bnetlauncher's game list, github.com/dafzor/bnetlauncher).
const BATTLE_NET: &[(&str, &str)] = &[
    ("cod.exe", "AUKS"),
    ("cod22-cod.exe", "AUKS"),
    ("modernwarfare.exe", "ODIN"),
    ("blackopscoldwar.exe", "ZEUS"),
    ("vanguard.exe", "FORE"),
    ("overwatch.exe", "Pro"),
    ("diablo iv.exe", "Fen"),
    ("wow.exe", "WoW"),
    ("hearthstone.exe", "WTCG"),
];

/// Riot Client product ids by game exe.
const RIOT: &[(&str, &str)] =
    &[("valorant.exe", "valorant"), ("leagueclient.exe", "league_of_legends"), ("league of legends.exe", "league_of_legends")];

fn lookup(table: &[(&str, &'static str)], file: &str) -> Option<&'static str> {
    table.iter().find(|(exe, _)| *exe == file).map(|(_, code)| *code)
}

pub fn how(exe: &str) -> Launch {
    let path = Path::new(exe);
    let file = path.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let (Some(code), Some(bnet)) = (lookup(BATTLE_NET, &file), battle_net_exe()) {
        return Launch::Command { exe: bnet, args: format!("--exec=\"launch {code}\""), launcher: "Battle.net" };
    }
    if let (Some(product), Some(riot)) = (lookup(RIOT, &file), riot_client()) {
        return Launch::Command { exe: riot, args: format!("--launch-product={product} --launch-patchline=live"), launcher: "Riot Client" };
    }
    if let Some(id) = steam_dir(path).and_then(|(apps, dir)| steam_app_id(&apps, &dir)) {
        return Launch::Uri(format!("steam://rungameid/{id}"));
    }
    if let Some(app) = epic_app_name(path) {
        return Launch::Uri(format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"));
    }
    Launch::Exe
}

fn existing(p: PathBuf) -> Option<String> {
    p.is_file().then(|| p.to_string_lossy().into_owned())
}

/// Where Battle.net is installed (any drive), from Windows' uninstall list, else the default folders.
fn battle_net_exe() -> Option<String> {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let registered = [r"SOFTWARE\WOW6432Node", r"SOFTWARE"].into_iter().find_map(|root| {
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(format!(r"{root}\Microsoft\Windows\CurrentVersion\Uninstall\Battle.net"))
            .ok()?;
        existing(PathBuf::from(key.get_value::<String, _>("InstallLocation").ok()?).join("Battle.net.exe"))
    });
    registered.or_else(|| {
        ["ProgramFiles(x86)", "ProgramFiles"].into_iter().find_map(|v| existing(env_path(v).join(r"Battle.net\Battle.net.exe")))
    })
}

fn riot_client() -> Option<String> {
    let installs = fs::read_to_string(env_path("ProgramData").join(r"Riot Games\RiotClientInstalls.json")).unwrap_or_default();
    json_str(&installs, "rc_default")
        .map(|p| PathBuf::from(p.replace('/', "\\")))
        .and_then(existing)
        .or_else(|| existing(PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe")))
}

/// For an exe under `<library>\steamapps\common\<installdir>\…`: the steamapps folder and the install folder name.
fn steam_dir(exe: &Path) -> Option<(PathBuf, String)> {
    let parts: Vec<_> = exe.components().collect();
    let i = parts.iter().position(|c| c.as_os_str().eq_ignore_ascii_case("common"))?;
    if i == 0 || !parts[i - 1].as_os_str().eq_ignore_ascii_case("steamapps") || i + 2 >= parts.len() {
        return None;
    }
    let apps: PathBuf = parts[..i].iter().collect();
    Some((apps, parts[i + 1].as_os_str().to_string_lossy().into_owned()))
}

fn steam_app_id(steamapps: &Path, installdir: &str) -> Option<String> {
    fs::read_dir(steamapps).ok()?.flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            return None;
        }
        let text = fs::read_to_string(e.path()).ok()?;
        let dir = vdf_values(&text, "installdir").into_iter().next()?;
        dir.eq_ignore_ascii_case(installdir).then(|| vdf_values(&text, "appid").into_iter().next()).flatten()
    })
}

fn epic_app_name(exe: &Path) -> Option<String> {
    let exe = exe.to_string_lossy().to_lowercase();
    let dir = env_path("ProgramData").join(r"Epic\EpicGamesLauncher\Data\Manifests");
    fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let text = fs::read_to_string(e.path()).ok()?;
        let install = json_str(&text, "InstallLocation")?.replace('/', "\\").to_lowercase();
        (!install.is_empty() && exe.starts_with(&install)).then(|| json_str(&text, "AppName")).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_paths() {
        let (apps, dir) =
            steam_dir(Path::new(r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe")).unwrap();
        assert_eq!(apps, PathBuf::from(r"D:\SteamLibrary\steamapps"));
        assert_eq!(dir, "Counter-Strike Global Offensive");
        assert!(steam_dir(Path::new(r"E:\Call of Duty\_retail_\cod.exe")).is_none());
        assert!(steam_dir(Path::new(r"C:\common\game.exe")).is_none());
    }

    #[test]
    fn launcher_codes() {
        assert_eq!(lookup(BATTLE_NET, "cod.exe"), Some("AUKS"));
        assert_eq!(lookup(BATTLE_NET, "overwatch.exe"), Some("Pro"));
        assert_eq!(lookup(RIOT, "valorant.exe"), Some("valorant"));
        assert_eq!(lookup(BATTLE_NET, "cs2.exe"), None);
        // Tables are matched on lower-case file names.
        assert!(BATTLE_NET.iter().chain(RIOT).all(|(exe, _)| *exe == exe.to_lowercase()));
    }
}
