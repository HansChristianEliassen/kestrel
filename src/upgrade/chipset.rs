//! Apps > Drivers > Chipset: which chipset and motherboard this PC has, AMD's chipset package (verified and run
//! from the file the user downloads, since AMD's site forbids automated downloads) and the board maker's support
//! page. Device drivers the package changes are recorded so Revert can put each one back.

use std::path::Path;

use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

use super::devices;
use crate::utils::{backup, data_dir};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Platform {
    /// "AMD", "Intel" or "".
    pub cpu: String,
    pub board_maker: String,
    pub board: String,
    /// Chipset model from the board's name, like "B650", and AMD's socket for it ("am5").
    pub chipset: Option<(String, &'static str)>,
    /// The installed "AMD Chipset Software" version, if any.
    pub amd_package: Option<String>,
}

/// AMD desktop chipsets and their socket, as AMD's driver pages name them.
const AMD_CHIPSETS: [(&str, &str); 17] = [
    ("A620", "am5"),
    ("B650", "am5"),
    ("B650E", "am5"),
    ("X670", "am5"),
    ("X670E", "am5"),
    ("B840", "am5"),
    ("B850", "am5"),
    ("X870", "am5"),
    ("X870E", "am5"),
    ("A320", "am4"),
    ("B350", "am4"),
    ("X370", "am4"),
    ("B450", "am4"),
    ("X470", "am4"),
    ("A520", "am4"),
    ("B550", "am4"),
    ("X570", "am4"),
];

/// The AMD chipset in a board's model name ("TUF GAMING B650-PLUS WIFI" -> B650, AM5).
pub fn amd_chipset(board: &str) -> Option<(String, &'static str)> {
    board.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|word| {
        AMD_CHIPSETS.iter().find(|(model, _)| model.eq_ignore_ascii_case(word)).map(|(model, socket)| (model.to_string(), *socket))
    })
}

/// AMD's driver page for a chipset (checked: these answer, a made-up model gives 404).
pub fn amd_page(chipset: &(String, &'static str)) -> String {
    format!("https://www.amd.com/en/support/downloads/drivers.html/chipsets/{}/{}.html", chipset.1, chipset.0.to_lowercase())
}

/// The board maker's support search for this board, for the BIOS and the maker's own extras.
pub fn board_page(maker: &str, board: &str) -> Option<String> {
    let q: String =
        board.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let m = maker.to_lowercase();
    if m.contains("asus") {
        Some(format!("https://www.asus.com/support/search-result/?searchType=support&searchKey={q}"))
    } else if m.contains("micro-star") || m.contains("msi") {
        Some(format!("https://www.msi.com/search/{q}"))
    } else if m.contains("gigabyte") {
        Some(format!("https://www.gigabyte.com/Search?kw={q}"))
    } else if m.contains("asrock") {
        Some(format!("https://www.asrock.com/support/index.asp?cat=Download&Model={q}"))
    } else {
        None
    }
}

/// Board maker and model from the SMBIOS table's Base Board structure (type 2: manufacturer and product are
/// string numbers at offsets 4 and 5).
fn board_from_smbios(table: &[u8]) -> Option<(String, String)> {
    let mut i = 0;
    while i + 4 <= table.len() {
        let (kind, len) = (table[i], table[i + 1] as usize);
        if len < 4 || i + len > table.len() {
            return None;
        }
        let mut end = i + len;
        while end + 1 < table.len() && !(table[end] == 0 && table[end + 1] == 0) {
            end += 1;
        }
        if kind == 2 && len > 5 {
            let strings: Vec<String> =
                table[i + len..end].split(|&b| b == 0).map(|s| String::from_utf8_lossy(s).trim().to_string()).collect();
            let get = |n: u8| (n as usize).checked_sub(1).and_then(|k| strings.get(k).cloned()).unwrap_or_default();
            return Some((get(table[i + 4]), get(table[i + 5])));
        }
        if kind == 127 {
            return None;
        }
        i = end + 2;
    }
    None
}

fn installed_amd_package() -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    [r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"]
        .iter()
        .filter_map(|p| hklm.open_subkey_with_flags(p, KEY_READ).ok())
        .find_map(|root| {
            root.enum_keys().flatten().find_map(|k| {
                let key = root.open_subkey(&k).ok()?;
                let name: String = key.get_value("DisplayName").ok()?;
                name.eq_ignore_ascii_case("AMD Chipset Software").then(|| key.get_value("DisplayVersion").unwrap_or_default())
            })
        })
}

/// This PC's processor maker, board and chipset. Read-only and quick.
pub fn detect() -> Platform {
    let vendor: String = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|k| k.get_value("VendorIdentifier"))
        .unwrap_or_default();
    let cpu = match vendor.as_str() {
        "AuthenticAMD" => "AMD",
        "GenuineIntel" => "Intel",
        _ => "",
    }
    .to_string();
    let (board_maker, board) = crate::optimizer::health::smbios_table().as_deref().and_then(board_from_smbios).unwrap_or_default();
    let chipset = if cpu == "AMD" { amd_chipset(&board) } else { None };
    Platform { amd_package: if cpu == "AMD" { installed_amd_package() } else { None }, cpu, board_maker, board, chipset }
}

// ---- Running a maker's package, with every changed driver recorded --------------------------------------------

/// Every device's driver before a package runs: one "instance<TAB>version|date|inf" line each, after a first line
/// with the time it was written (unix seconds).
fn snapshot_path() -> std::path::PathBuf {
    data_dir().join("drivers-before-package.txt")
}

fn driver_line(d: &devices::Device) -> String {
    d.driver.as_ref().map(|x| format!("{}|{}|{}", x.version, x.date, x.inf)).unwrap_or_default()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Saves the original driver of every device whose driver differs from the snapshot taken before a package ran
/// (and has no saved original yet), so each can be reverted. Safe to run any number of times. After a restart the
/// snapshot is cleared: by then the package has finished. Returns one line per device it recorded.
pub fn reconcile() -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(snapshot_path()) else { return vec![] };
    let mut lines = text.lines();
    let taken: u64 = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
    let before: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once('\t')).collect();
    let current = devices::list();
    let mut out = Vec::new();
    for d in &current {
        let Some((_, old)) = before.iter().find(|(i, _)| i.eq_ignore_ascii_case(&d.instance)) else { continue };
        if *old != driver_line(d) && backup::save_original(&devices::backup_key(&d.instance), || Ok(old.to_string())).is_ok() {
            let was = old.split('|').next().unwrap_or("");
            let now_v = d.driver.as_ref().map_or("", |x| x.version.as_str());
            out.push(format!("{}: {} → {now_v}", d.name, if was.is_empty() { "no driver" } else { was }));
        }
    }
    // Windows' uptime tells whether the PC restarted since the snapshot.
    let boot = now().saturating_sub(unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000);
    if taken < boot {
        let _ = std::fs::remove_file(snapshot_path());
    }
    out
}

/// Runs a maker's driver package the user downloaded (AMD Chipset Software): Kestrel checks AMD's signature,
/// saves every device's current driver, runs AMD's own installer in its window and waits for it, then records
/// which drivers changed. Needs administrator rights; the restore point is made by the caller.
pub fn install_amd_package(exe: &Path) -> Result<Vec<String>, String> {
    crate::nvdriver::verify_signer(exe, "O=Advanced Micro Devices", "AMD")?;
    let before: String = devices::list().iter().map(|d| format!("{}\t{}\n", d.instance, driver_line(d))).collect();
    crate::utils::write_atomic(&snapshot_path(), format!("{}\n{before}", now()).as_bytes()).map_err(|e| e.to_string())?;
    crate::utils::log(&format!("Chipset: running {}", exe.display()));
    let code = crate::system::shell_execute(&exe.to_string_lossy(), "", false, Some(&std::sync::atomic::AtomicBool::new(false)))?;
    let mut lines = reconcile();
    if lines.is_empty() {
        lines.push(format!("AMD's installer closed (code {code}) without changing a driver yet. If it asked for a restart, the changes show here after it; they're recorded then too."));
    } else {
        lines.iter().for_each(|l| crate::utils::log(&format!("Chipset: {l}")));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chipsets_from_board_names() {
        assert_eq!(amd_chipset("TUF GAMING B650-PLUS WIFI"), Some(("B650".into(), "am5")));
        assert_eq!(amd_chipset("ROG CROSSHAIR X670E HERO"), Some(("X670E".into(), "am5")));
        assert_eq!(amd_chipset("B550 AORUS ELITE"), Some(("B550".into(), "am4")));
        assert_eq!(amd_chipset("PRIME Z790-P"), None);
        assert_eq!(amd_page(&("B650".into(), "am5")), "https://www.amd.com/en/support/downloads/drivers.html/chipsets/am5/b650.html");
        assert_eq!(
            board_page("ASUSTeK COMPUTER INC.", "TUF GAMING B650-PLUS WIFI").as_deref(),
            Some("https://www.asus.com/support/search-result/?searchType=support&searchKey=TUF%20GAMING%20B650-PLUS%20WIFI")
        );
        assert_eq!(board_page("Dell Inc.", "0X8DXD"), None);
    }

    #[test]
    fn board_from_the_smbios_table() {
        // A type-0 structure with one string, then the base board (type 2) with manufacturer 1 and product 2.
        let mut t = vec![0u8, 4, 0, 0];
        t.extend(b"BIOS\0\0");
        let mut board = vec![2u8, 8, 1, 0, 1, 2, 0, 0];
        board.extend(b"ASUSTeK COMPUTER INC.\0TUF GAMING B650-PLUS WIFI\0\0");
        t.extend(board);
        t.extend([127, 4, 0, 0, 0, 0]);
        assert_eq!(board_from_smbios(&t), Some(("ASUSTeK COMPUTER INC.".into(), "TUF GAMING B650-PLUS WIFI".into())));
        assert_eq!(board_from_smbios(&[127, 4, 0, 0, 0, 0]), None);
    }

    #[test]
    #[ignore = "reads this PC's processor, board and installed AMD package"]
    fn live_detect() {
        let p = detect();
        eprintln!("{p:?}");
        if let Some(c) = &p.chipset {
            eprintln!("{}", amd_page(c));
        }
        eprintln!("{:?}", board_page(&p.board_maker, &p.board));
    }
}
