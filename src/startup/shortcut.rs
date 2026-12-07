//! Opt-in desktop shortcut: `Kestrel.lnk` on this user's desktop, pointing at the running exe.
//! The shortcut itself is the setting: on when it exists, off once deleted (by Kestrel or the user), so nothing
//! comes back that the user removed. Each launch brings an existing one up to date, so after an update (or after
//! the exe was moved) it opens this copy and shows the current icon.

use std::path::{Path, PathBuf};

use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, IShellLinkW, SHChangeNotify, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT, SHCNE_CREATE, SHCNE_UPDATEITEM,
    SHCNF_PATHW,
};

const FILE: &str = "Kestrel.lnk";

fn description() -> String {
    format!("Kestrel {}: cleaner and gaming optimizer", crate::update::CURRENT)
}

pub(crate) fn desktop() -> Result<PathBuf, String> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("Couldn't find the desktop: {}", e.message()))?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from).map_err(|e| e.to_string())
    }
}

fn path() -> Result<PathBuf, String> {
    Ok(desktop()?.join(FILE))
}

fn link() -> Result<IShellLinkW, String> {
    unsafe {
        // The calling thread may already have COM set up; that's fine either way.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())
    }
}

/// (target, description) of an existing shortcut.
fn read(lnk: &Path) -> Option<(String, String)> {
    unsafe {
        let l = link().ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ).ok()?;
        let (mut target, mut desc) = ([0u16; 260], [0u16; 512]);
        l.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
        l.GetDescription(&mut desc).ok()?;
        let s = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
        Some((s(&target), s(&desc)))
    }
}

fn write(lnk: &Path, exe: &Path) -> Result<(), String> {
    let fail = |e: windows::core::Error| format!("Couldn't create the desktop shortcut: {}", e.message());
    unsafe {
        let l = link()?;
        let exe_w = HSTRING::from(exe.as_os_str());
        l.SetPath(&exe_w).map_err(fail)?;
        if let Some(dir) = exe.parent() {
            l.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())).map_err(fail)?;
        }
        l.SetIconLocation(&exe_w, 0).map_err(fail)?;
        l.SetDescription(&HSTRING::from(description())).map_err(fail)?;
        let existed = lnk.exists();
        let lnk_w = HSTRING::from(lnk.as_os_str());
        l.cast::<IPersistFile>().map_err(fail)?.Save(&lnk_w, true).map_err(fail)?;
        // Explorer caches shortcut icons; tell it this one changed so an updated icon shows right away.
        let event = if existed { SHCNE_UPDATEITEM } else { SHCNE_CREATE };
        SHChangeNotify(event, SHCNF_PATHW, Some(lnk_w.as_ptr() as *const _), None);
    }
    Ok(())
}

fn exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("Couldn't find Kestrel's own location: {e}"))
}

pub fn is_enabled() -> bool {
    path().is_ok_and(|p| p.exists())
}

pub fn set(on: bool) -> Result<(), String> {
    let lnk = path()?;
    if on {
        write(&lnk, &exe()?)
    } else {
        match std::fs::remove_file(&lnk) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't remove the desktop shortcut: {e}")),
            _ => Ok(()),
        }
    }
}

/// At launch: if the shortcut exists but opens another exe or an older version, points it at this one.
/// Debug builds leave it alone, so a test run never takes over the user's shortcut.
pub fn refresh() {
    if cfg!(debug_assertions) {
        return;
    }
    let (Ok(lnk), Ok(exe)) = (path(), exe()) else { return };
    if !lnk.exists() {
        return;
    }
    let current = read(&lnk);
    let up_to_date = current.as_ref().is_some_and(|(t, d)| t.eq_ignore_ascii_case(&exe.to_string_lossy()) && *d == description());
    if !up_to_date {
        match write(&lnk, &exe) {
            Ok(()) => crate::utils::log("Desktop shortcut: updated to this version"),
            Err(e) => crate::utils::log(&format!("Desktop shortcut: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn write_and_read_back() {
        let dir = std::env::temp_dir().join(format!("kestrel-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join("Kestrel.lnk");
        let exe = std::env::current_exe().unwrap();
        super::write(&lnk, &exe).unwrap();
        let (target, desc) = super::read(&lnk).unwrap();
        assert_eq!(std::path::Path::new(&target), exe.as_path());
        assert_eq!(desc, super::description());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
