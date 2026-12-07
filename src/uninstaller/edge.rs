//! Apps > Installed > Microsoft Edge: removing Edge the way Microsoft allows it (in the EEA, where Edge's uninstall
//! entry isn't marked "can't remove"), with Edge's own uninstaller, then its leftover program folder and shortcuts.
//! Edge's browsing data is a separate choice. WebView2, EdgeCore and Edge Update are never touched: apps need them.

use std::path::{Path, PathBuf};

use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

use crate::system::{env_path, is_admin, shell_execute};

const UNINSTALL_KEY: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft Edge";

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub version: String,
    /// Edge's own uninstaller and its arguments, from its uninstall entry (what Windows Settings runs).
    setup: PathBuf,
    args: String,
    /// Microsoft allows removing it here (no NoRemove flag; Microsoft sets one outside the EEA).
    pub allowed: bool,
}

/// `"C:\...\setup.exe" --uninstall ...` -> (exe, args).
fn split_command(cmd: &str) -> Option<(PathBuf, String)> {
    let cmd = cmd.trim();
    let rest = cmd.strip_prefix('"')?;
    let (exe, args) = rest.split_once('"')?;
    Some((PathBuf::from(exe), args.trim().to_string()))
}

/// The uninstaller must be Edge's own setup.exe inside Edge's Program Files folder: the uninstall entry lives in
/// HKLM, but Kestrel runs it as administrator, so it checks rather than trusts it.
fn trusted_setup(exe: &Path, program_files_x86: &Path) -> bool {
    let edge = program_files_x86.join(r"Microsoft\Edge\Application");
    let (e, root) = (exe.to_string_lossy().to_lowercase(), edge.to_string_lossy().to_lowercase());
    e.starts_with(&format!("{root}\\")) && e.ends_with(r"\installer\setup.exe") && !e.contains("..")
}

/// Edge as Windows registers it, or None when it isn't installed.
pub fn detect() -> Option<Edge> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(UNINSTALL_KEY).ok()?;
    let cmd: String = key.get_value("UninstallString").ok()?;
    let (setup, args) = split_command(&cmd)?;
    let no_remove: u32 = key.get_value("NoRemove").unwrap_or(0);
    Some(Edge { version: key.get_value("DisplayVersion").unwrap_or_default(), setup, args, allowed: no_remove == 0 })
}

/// Whether Edge is still the default browser (links would have nothing to open them).
pub fn is_default_browser() -> bool {
    RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice")
        .and_then(|k| k.get_value::<String, _>("ProgId"))
        .is_ok_and(|p| p.to_ascii_lowercase().starts_with("msedge"))
}

/// Runs Edge's own uninstaller and waits for it. Needs administrator rights.
pub fn uninstall() -> Result<String, String> {
    let edge = detect().ok_or("Microsoft Edge isn't installed.")?;
    if !edge.allowed {
        return Err("Microsoft doesn't allow removing Edge in this region (only in the EEA), so Kestrel won't force it.".into());
    }
    if !is_admin() {
        return Err("Removing Edge needs administrator rights (Settings > Restart as administrator).".into());
    }
    if is_default_browser() {
        return Err("Edge is still your default browser. Choose another one first in Settings > Apps > Default apps.".into());
    }
    if !trusted_setup(&edge.setup, &env_path("ProgramFiles(x86)")) {
        return Err(format!("Edge's uninstaller isn't where Edge installs it ({}), so Kestrel won't run it.", edge.setup.display()));
    }
    let code = shell_execute(&edge.setup.to_string_lossy(), &edge.args, false, Some(&std::sync::atomic::AtomicBool::new(false)))?;
    // Edge's setup can hand over to a copy of itself and exit early: give it a moment to finish.
    for _ in 0..60 {
        if detect().is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    crate::utils::log(&format!("Edge: uninstaller exited with {code}"));
    match detect() {
        None => Ok(format!("Microsoft Edge {} was removed.", edge.version)),
        Some(_) => Err(format!("Edge's uninstaller finished (code {code}), but Edge is still installed.")),
    }
}

/// What Edge leaves behind: its program folder and its shortcuts. Only once Edge is gone.
pub fn leftovers() -> Vec<PathBuf> {
    if detect().is_some() {
        return vec![];
    }
    let (appdata, programdata, public) = (env_path("APPDATA"), env_path("ProgramData"), env_path("PUBLIC"));
    let mut out = vec![env_path("ProgramFiles(x86)").join(r"Microsoft\Edge")];
    let shortcut = "Microsoft Edge.lnk";
    out.extend([
        public.join("Desktop").join(shortcut),
        programdata.join(r"Microsoft\Windows\Start Menu\Programs").join(shortcut),
        appdata.join(r"Microsoft\Windows\Start Menu\Programs").join(shortcut),
        appdata.join(r"Microsoft\Internet Explorer\Quick Launch").join(shortcut),
        appdata.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar").join(shortcut),
    ]);
    if let Ok(desktop) = crate::startup::shortcut::desktop() {
        out.push(desktop.join(shortcut));
    }
    out.retain(|p| std::fs::symlink_metadata(p).is_ok());
    out
}

/// Edge's browsing data (favorites, passwords, history, extensions), if Edge is gone and the folder is still here.
pub fn browsing_data() -> Option<PathBuf> {
    let dir = env_path("LOCALAPPDATA").join(r"Microsoft\Edge");
    (detect().is_none() && dir.is_dir()).then_some(dir)
}

/// Deletes leftovers through the cleaner's safe delete (no links followed, nothing outside each folder).
pub fn remove(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            if p.is_dir() {
                let (n, bytes, skipped) = crate::cleaner::cleanup::delete_tree(p);
                let left = if skipped > 0 { format!(", {skipped} in use were left") } else { String::new() };
                format!("✔ {}: {n} files ({}){left}", p.display(), crate::ui::fmt_bytes(bytes))
            } else if crate::cleaner::cleanup::delete_file(p) {
                format!("✔ {}", p.display())
            } else {
                format!("✖ {}: couldn't delete it", p.display())
            }
        })
        .inspect(|l| crate::utils::log(&format!("Edge leftovers: {l}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_command_and_trust() {
        let cmd = r#""C:\Program Files (x86)\Microsoft\Edge\Application\158.0.4370.61\Installer\setup.exe" --uninstall --msedge --channel=stable --system-level --verbose-logging"#;
        let (exe, args) = split_command(cmd).unwrap();
        assert_eq!(args, "--uninstall --msedge --channel=stable --system-level --verbose-logging");
        let pf = Path::new(r"C:\Program Files (x86)");
        assert!(trusted_setup(&exe, pf));
        assert!(!trusted_setup(Path::new(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\1\Installer\setup.exe"), pf));
        assert!(!trusted_setup(Path::new(r"C:\Users\x\AppData\Local\Temp\setup.exe"), pf));
        assert!(!trusted_setup(Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\..\..\evil\Installer\setup.exe"), pf));
        assert_eq!(split_command("setup.exe --uninstall"), None);
    }

    #[test]
    #[ignore = "reads this PC's Edge install (read-only)"]
    fn live_detect() {
        eprintln!("{:?} default={} leftovers={:?} data={:?}", detect(), is_default_browser(), leftovers(), browsing_data());
    }
}
