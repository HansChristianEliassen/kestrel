//! Apps > Drivers: every device on this PC with its current driver, read through Windows' SetupAPI (what Device
//! Manager shows). Read-only here; finding and installing newer drivers builds on this list.

use windows::core::GUID;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_Class, DEVPKEY_Device_CompatibleIds, DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_DriverDate, DEVPKEY_Device_DriverInfPath,
    DEVPKEY_Device_DriverProvider, DEVPKEY_Device_DriverVersion, DEVPKEY_Device_FriendlyName, DEVPKEY_Device_HardwareIds,
    DEVPKEY_Device_InstanceId, DEVPKEY_Device_ProblemCode, DEVPROPKEY, DEVPROPTYPE,
};

/// The driver a device uses now.
#[derive(Clone, Debug, PartialEq)]
pub struct Driver {
    pub version: String,
    /// YYYY-MM-DD.
    pub date: String,
    pub provider: String,
    /// The driver's INF in the driver store, like "oem42.inf".
    pub inf: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// Windows' instance id, like `PCI\VEN_10EC&DEV_8125&...\4&1234&0&00E4`.
    pub instance: String,
    pub name: String,
    /// Device Manager's class name, like "Net" or "System".
    pub class: String,
    /// Most specific first, as Windows matches them.
    pub hwids: Vec<String>,
    pub compatible: Vec<String>,
    pub driver: Option<Driver>,
    /// Device Manager's problem code; 0 when the device works.
    pub problem: u32,
}

/// Device Manager's "The drivers for this device are not installed" (CM_PROB_FAILED_INSTALL).
const NO_DRIVER: u32 = 28;

impl Device {
    /// Only Device Manager's own "not installed" counts: some devices (filters, for one) work without a driver.
    pub fn missing_driver(&self) -> bool {
        self.problem == NO_DRIVER
    }
}

/// Devices Windows creates in software (root-enumerated, software devices, the device tree root, and virtual
/// buses named by a GUID, like Wi-Fi Direct) have no hardware to find a driver for.
fn is_hardware(instance: &str) -> bool {
    let i = instance.to_ascii_uppercase();
    !(["ROOT\\", "SWD\\", "SW\\", "HTREE\\", "{"].iter().any(|p| i.starts_with(p)))
}

/// A REG_MULTI_SZ-style list of UTF-16 strings, as SetupAPI returns string lists.
fn multi_sz(raw: &[u16]) -> Vec<String> {
    raw.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// A FILETIME (100 ns steps since 1601) as YYYY-MM-DD.
fn filetime_date(ft: u64) -> String {
    let secs = (ft / 10_000_000).saturating_sub(11_644_473_600);
    super::drivers::date_from_unix_days((secs / 86_400) as i64)
}

/// One property's raw bytes, or None when the device doesn't have it.
fn property(set: HDEVINFO, data: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut kind = DEVPROPTYPE::default();
    let mut size = 0u32;
    unsafe {
        let _ = SetupDiGetDevicePropertyW(set, data, key, &mut kind, None, Some(&mut size), 0);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        SetupDiGetDevicePropertyW(set, data, key, &mut kind, Some(&mut buf), None, 0).ok()?;
        Some(buf)
    }
}

fn utf16(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
}

fn text(set: HDEVINFO, data: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
    property(set, data, key)
        .map(|b| String::from_utf16_lossy(&utf16(&b)).trim_end_matches('\0').trim().to_string())
        .filter(|s| !s.is_empty())
}

fn list_of(set: HDEVINFO, data: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Vec<String> {
    property(set, data, key).map(|b| multi_sz(&utf16(&b))).unwrap_or_default()
}

fn number(set: HDEVINFO, data: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<u64> {
    let b = property(set, data, key)?;
    match b.len() {
        4 => Some(u64::from(u32::from_le_bytes(b[..4].try_into().ok()?))),
        8 => Some(u64::from_le_bytes(b[..8].try_into().ok()?)),
        _ => None,
    }
}

/// Every present hardware device, sorted by class and name.
pub fn list() -> Vec<Device> {
    let mut out = Vec::new();
    let Ok(set) = (unsafe { SetupDiGetClassDevsW(None::<*const GUID>, None, None, DIGCF_PRESENT | DIGCF_ALLCLASSES) }) else {
        return out;
    };
    for i in 0.. {
        let mut data = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        if unsafe { SetupDiEnumDeviceInfo(set, i, &mut data) }.is_err() {
            break;
        }
        let Some(instance) = text(set, &data, &DEVPKEY_Device_InstanceId) else { continue };
        if !is_hardware(&instance) {
            continue;
        }
        let driver = text(set, &data, &DEVPKEY_Device_DriverInfPath).map(|inf| Driver {
            version: text(set, &data, &DEVPKEY_Device_DriverVersion).unwrap_or_default(),
            date: number(set, &data, &DEVPKEY_Device_DriverDate).map(filetime_date).unwrap_or_default(),
            provider: text(set, &data, &DEVPKEY_Device_DriverProvider).unwrap_or_default(),
            inf,
        });
        out.push(Device {
            name: text(set, &data, &DEVPKEY_Device_FriendlyName)
                .or_else(|| text(set, &data, &DEVPKEY_Device_DeviceDesc))
                .unwrap_or_else(|| instance.clone()),
            class: text(set, &data, &DEVPKEY_Device_Class).unwrap_or_default(),
            hwids: list_of(set, &data, &DEVPKEY_Device_HardwareIds),
            compatible: list_of(set, &data, &DEVPKEY_Device_CompatibleIds),
            problem: number(set, &data, &DEVPKEY_Device_ProblemCode).unwrap_or(0) as u32,
            driver,
            instance,
        });
    }
    unsafe {
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out.sort_by_key(|d| (d.class.to_lowercase(), d.name.to_lowercase()));
    out
}

// ---- Finding newer drivers ------------------------------------------------------------------------------------

/// Where a newer driver comes from (both Microsoft, both signed by Microsoft's hardware program).
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A Windows Update UpdateID; installed through Windows Update itself.
    WindowsUpdate(String),
    /// A Microsoft Update Catalog update id; downloaded, checked and installed by Kestrel.
    Catalog(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub source: Source,
    pub title: String,
    pub provider: String,
    pub version: String,
    /// YYYY-MM-DD.
    pub date: String,
}

impl Candidate {
    /// "driver 1125.33.50.909 (2026-09-08)", or the date alone (Windows Update doesn't report the version).
    pub fn version_or_date(&self) -> String {
        if self.version.is_empty() {
            format!("driver from {}", self.date)
        } else {
            format!("driver {} ({})", self.version, self.date)
        }
    }
}

/// Device Manager classes where a wrong driver can stop Windows from starting or reaching its disks. Shown,
/// never pre-ticked.
const SENSITIVE: [&str; 7] = ["SCSIAdapter", "HDC", "DiskDrive", "Volume", "Firmware", "Processor", "Computer"];

pub fn sensitive(class: &str) -> bool {
    SENSITIVE.iter().any(|c| c.eq_ignore_ascii_case(class))
}

/// Dotted versions compared number by number ("10.72.0.0" > "10.9.1.0").
fn cmp_version(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| s.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (a, b) = (parts(a), parts(b));
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// Windows prefers the newer driver date, then the higher version, for drivers that match a device equally well.
pub fn is_newer(current: &Driver, date: &str, version: &str) -> bool {
    match date.cmp(current.date.as_str()) {
        std::cmp::Ordering::Equal => cmp_version(version, &current.version).is_gt(),
        o => o.is_gt(),
    }
}

/// The maker in a Catalog title, which reads "Realtek Semiconductor Corp. - Net - 10.72.0.0".
fn catalog_provider(title: &str) -> String {
    title.split(" - ").next().unwrap_or("").trim().to_string()
}

/// The same company under its different spellings ("Advanced Micro Devices, Inc." and "AMD").
fn same_provider(a: &str, b: &str) -> bool {
    let key = |s: &str| {
        let words: Vec<String> =
            s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
        match words.first().map(String::as_str) {
            Some("amd") | Some("advanced") => "amd".to_string(),
            Some(w) => w.to_string(),
            None => String::new(),
        }
    };
    !key(a).is_empty() && key(a) == key(b)
}

/// Ticked when the list opens: a newer driver from the maker that already supplies this device's driver (or one
/// replacing Microsoft's generic driver), never for disks, storage controllers or the processor.
pub fn pre_tick(device: &Device, c: &Candidate) -> bool {
    // A later date with a lower version (6001.15.123 after 6001.15.165) is another branch of the driver, not an
    // update: Windows would still take it, so it's shown but left for the user to choose.
    let lower_version = |d: &Driver| !c.version.is_empty() && !d.version.is_empty() && cmp_version(&c.version, &d.version).is_lt();
    !sensitive(&device.class)
        && device
            .driver
            .as_ref()
            .is_none_or(|d| !lower_version(d) && (d.provider.eq_ignore_ascii_case("Microsoft") || same_provider(&d.provider, &c.provider)))
}

/// Whether to look this device up at all. Generic Windows devices (ACPI buttons and timers, HID collections,
/// processor cores, monitors) never get makers' drivers, and the NVIDIA card has GPU > Driver Optimizer.
pub fn worth_checking(device: &Device) -> bool {
    let Some(id) = device.hwids.first().map(|h| h.to_ascii_uppercase()) else { return false };
    let real_bus = ["PCI\\", "USB\\", "HDAUDIO\\", "ACPI\\", "BTHENUM\\"].iter().any(|p| id.starts_with(p));
    let generic =
        ["ACPI\\VEN_PNP", "ACPI\\VEN_ACPI", "ACPI\\VEN_MSFT", "ACPI\\FIXEDBUTTON", "ACPI\\PNP", "ACPI\\GENUINEINTEL", "ACPI\\AUTHENTICAMD"]
            .iter()
            .any(|p| id.starts_with(p));
    let nvidia_card = device.class.eq_ignore_ascii_case("Display") && id.contains("VEN_10DE");
    // Devices on one of Windows' own class drivers that makers don't replace: PCI bridges and root ports, input
    // and HID interfaces, USB audio-class and generic USB devices. Skipping them keeps the search within what the
    // Catalog answers before it starts refusing.
    let inbox_only = device.driver.as_ref().is_some_and(|d| {
        [
            "pci.inf",
            "machine.inf",
            "input.inf",
            "hidserv.inf",
            "keyboard.inf",
            "msmouse.inf",
            "wdma_usb.inf",
            "usb.inf",
            "usbport.inf",
            "winusb.inf",
        ]
        .iter()
        .any(|inf| d.inf.eq_ignore_ascii_case(inf))
    });
    real_bus
        && !generic
        && !nvidia_card
        && !inbox_only
        && !["Processor", "Monitor", "Volume"].iter().any(|c| c.eq_ignore_ascii_case(&device.class))
}

/// The hardware IDs to search, most specific first: up to two, leaving out the revision and class-code forms that
/// the Catalog doesn't index (PCI: board-specific, then the chip; USB: with and without the interface).
pub fn search_ids(device: &Device) -> Vec<String> {
    // Windows lists the plain chip ID (PCI\VEN_x&DEV_y) among the compatible IDs, after the hardware IDs.
    let usable: Vec<&String> = device
        .hwids
        .iter()
        .chain(&device.compatible)
        .filter(|h| {
            let u = h.to_ascii_uppercase();
            !u.contains("&REV_") && !u.contains("&CC_") && !u.contains("COMPAT_")
        })
        .collect();
    let chip = usable.iter().find(|h| !h.to_ascii_uppercase().contains("&SUBSYS_"));
    let board = usable.iter().find(|h| h.to_ascii_uppercase().contains("&SUBSYS_"));
    chip.into_iter().chain(board).map(|h| h.to_string()).collect()
}

/// Newer drivers for one device, newest first: what Windows Update offers for its hardware IDs, and the
/// Catalog entries for this PC's Windows found by `catalog` (one search per ID, stopping at the first that finds any).
pub fn candidates(
    device: &Device,
    wu: &[super::drivers::DriverUpdate],
    catalog: impl Fn(&str) -> Result<Vec<super::catalog::Entry>, String>,
) -> Result<Vec<Candidate>, String> {
    let ids: Vec<String> = device.hwids.iter().chain(&device.compatible).map(|h| h.to_ascii_uppercase()).collect();
    let mut found: Vec<Candidate> = wu
        .iter()
        .filter(|u| ids.contains(&u.hwid.to_ascii_uppercase()))
        .map(|u| Candidate {
            source: Source::WindowsUpdate(u.id.clone()),
            title: u.title.clone(),
            provider: u.maker.clone(),
            version: String::new(),
            date: u.date.clone(),
        })
        .collect();
    // The chip's ID first (it carries the newest drivers); the board-specific one only when that finds nothing,
    // for makers that publish per-board builds.
    for id in search_ids(device) {
        let entries = catalog(&id)?;
        if entries.is_empty() {
            continue;
        }
        found.extend(entries.into_iter().filter(super::catalog::for_this_pc).map(|e| Candidate {
            source: Source::Catalog(e.id),
            provider: catalog_provider(&e.title),
            title: e.title,
            version: e.version,
            date: e.date,
        }));
        break;
    }
    found.retain(|c| device.driver.as_ref().is_none_or(|d| is_newer(d, &c.date, &c.version)));
    found.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| cmp_version(&b.version, &a.version)));
    found.dedup_by(|a, b| a.version == b.version && a.date == b.date && !a.version.is_empty());
    Ok(found)
}

/// The gap between two Catalog searches, and the wait before the one retry when it refuses anyway.
// shortcut: found by trial (it refused after ~10 quick searches, and after ~18 at 1.5 s apart); raise them if
// scans still stop early.
const CATALOG_PACE: std::time::Duration = std::time::Duration::from_secs(3);
const CATALOG_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// One device and the newer drivers found for it (empty when it's up to date or wasn't looked up).
#[derive(Clone, Debug)]
pub struct Found {
    pub device: Device,
    pub candidates: Vec<Candidate>,
}

/// The whole check: every device, Windows Update's offers, and a Catalog search per device worth checking.
/// `done`/`total` report progress. Returns the devices and notes on anything that couldn't be checked.
pub fn scan(done: &std::sync::atomic::AtomicUsize, total: &std::sync::atomic::AtomicUsize) -> (Vec<Found>, Vec<String>) {
    use std::sync::atomic::Ordering::Relaxed;
    // Drivers a maker's package changed after it closed (or after the restart it asked for) get recorded now.
    super::chipset::reconcile();
    let devices = list();
    let mut notes = Vec::new();
    let wu = super::drivers::available().unwrap_or_else(|e| {
        notes.push(format!("Windows Update: {e}"));
        vec![]
    });
    // Identical devices (twelve processor cores, several ports) are looked up once.
    let mut seen = std::collections::HashSet::new();
    let check: Vec<bool> =
        devices.iter().map(|d| worth_checking(d) && d.hwids.first().is_some_and(|h| seen.insert(h.to_ascii_uppercase()))).collect();
    total.store(check.iter().filter(|c| **c).count(), Relaxed);
    // The Catalog starts sending empty pages after a quick burst of searches, so each real request waits a moment
    // after the last, and a search already made (ports and bridges share chip IDs) is answered from memory.
    let cache = std::cell::RefCell::new(std::collections::HashMap::<String, Vec<super::catalog::Entry>>::new());
    let last = std::cell::Cell::new(None::<std::time::Instant>);
    let search = |id: &str| -> Result<Vec<super::catalog::Entry>, String> {
        let key = id.to_ascii_uppercase();
        if let Some(hit) = cache.borrow().get(&key) {
            return Ok(hit.clone());
        }
        if let Some(t) = last.get() {
            std::thread::sleep(CATALOG_PACE.saturating_sub(t.elapsed()));
        }
        let r = super::catalog::search(id).or_else(|_| {
            std::thread::sleep(CATALOG_RETRY);
            super::catalog::search(id)
        });
        last.set(Some(std::time::Instant::now()));
        let entries = r?;
        cache.borrow_mut().insert(key, entries.clone());
        Ok(entries)
    };
    let mut offline = false;
    let mut out = Vec::new();
    for (device, check) in devices.into_iter().zip(check) {
        let candidates = if check && !offline {
            done.fetch_add(1, Relaxed);
            candidates(&device, &wu, search).unwrap_or_else(|e| {
                offline = true;
                notes.push(format!("Microsoft Update Catalog: {e}"));
                vec![]
            })
        } else {
            vec![]
        };
        out.push(Found { device, candidates });
    }
    (out, notes)
}

// ---- Installing and rolling back --------------------------------------------------------------------------------

pub(super) fn backup_key(instance: &str) -> String {
    format!("driver:{instance}")
}

/// An INF's text: Windows accepts UTF-16 (with its byte-order mark) or plain 8-bit text.
fn inf_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&utf16(&bytes[2..]))
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// The most specific of `ids` that an INF lists, if any.
fn listed_id(inf: &str, ids: &[String]) -> Option<String> {
    let text = inf.to_ascii_uppercase();
    ids.iter().find(|id| text.contains(&id.to_ascii_uppercase())).cloned()
}

/// The INF in an unpacked package that lists one of the device's IDs, and which ID.
fn matching_inf(dir: &std::path::Path, ids: &[String]) -> Option<(std::path::PathBuf, String)> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("inf")) {
                if let Some(id) = std::fs::read(&path).ok().and_then(|b| listed_id(&inf_text(&b), ids)) {
                    return Some((path, id));
                }
            }
        }
    }
    None
}

/// Whether Windows' own check finds the INF and its catalog signed through Microsoft's hardware program (WHQL),
/// or by Windows itself.
fn microsoft_signed(signer: &str) -> bool {
    signer == "Microsoft Windows Hardware Compatibility Publisher" || signer == "Microsoft Windows"
}

/// Who signed an INF's catalog, as Windows checks it before installing.
fn inf_signer(inf: &std::path::Path) -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{SetupVerifyInfFileW, SP_INF_SIGNER_INFO_V2_W};
    let mut info = SP_INF_SIGNER_INFO_V2_W { cbSize: std::mem::size_of::<SP_INF_SIGNER_INFO_V2_W>() as u32, ..Default::default() };
    if !unsafe { SetupVerifyInfFileW(&HSTRING::from(inf.as_os_str()), None, &mut info) }.as_bool() {
        return Err(format!("Windows says the driver isn't properly signed ({}).", windows::core::Error::from_win32().message()));
    }
    let end = info.DigitalSigner.iter().position(|&c| c == 0).unwrap_or(info.DigitalSigner.len());
    Ok(String::from_utf16_lossy(&info.DigitalSigner[..end]))
}

/// Saves a device's current driver before something else (Windows Update) changes it, so Revert can put it back.
pub fn remember(device: &Device) -> Result<(), String> {
    let original = device.driver.as_ref().map(|x| format!("{}|{}|{}", x.version, x.date, x.inf)).unwrap_or_default();
    crate::utils::backup::save_original(&backup_key(&device.instance), || Ok(original))
}

/// Downloads one Catalog driver, checks it and installs it for `device` (and identical devices). Needs
/// administrator rights. Returns whether Windows needs a restart. The download is deleted afterwards.
pub fn install_catalog(device: &Device, c: &Candidate) -> Result<bool, String> {
    let Source::Catalog(id) = &c.source else { return Err("This driver comes from Windows Update.".into()) };
    if !id.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-') {
        return Err("The update id isn't valid.".into());
    }
    let dir = crate::utils::data_dir().join("drivers").join(id);
    let result = fetch_and_check(device, id, &dir).and_then(|(inf, hwid)| install_inf(&hwid, &inf));
    let _ = std::fs::remove_dir_all(&dir);
    if result.is_ok() {
        crate::utils::log(&format!("Drivers: installed {} for {}", c.title, device.name));
    }
    result
}

/// Downloads Catalog update `id` into `dir`, unpacks it with Windows' expand.exe, and returns the INF that lists
/// the device and the ID it lists, once Windows confirms Microsoft's hardware program signed it. Changes nothing.
fn fetch_and_check(device: &Device, id: &str, dir: &std::path::Path) -> Result<(std::path::PathBuf, String), String> {
    let _ = std::fs::remove_dir_all(dir);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    let url = super::catalog::download_url(id)?;
    let cab = dir.join("driver.cab");
    let (done, total, cancel) = (Default::default(), Default::default(), Default::default());
    crate::update::http::download_to(&url, &cab, &done, &total, &cancel)?;
    let expand = crate::system::env_path("SystemRoot").join(r"System32\expand.exe");
    crate::system::run_hidden(&expand.to_string_lossy(), &[&cab.to_string_lossy(), "-F:*", &files.to_string_lossy()])?;
    let ids: Vec<String> = device.hwids.iter().chain(&device.compatible).cloned().collect();
    let (inf, hwid) = matching_inf(&files, &ids).ok_or("This driver package doesn't list this exact device, so it wasn't installed.")?;
    let signer = inf_signer(&inf)?;
    if !microsoft_signed(&signer) {
        return Err(format!("The driver is signed by \"{signer}\", not by Microsoft's hardware program, so it wasn't installed."));
    }
    Ok((inf, hwid))
}

/// Saves the current driver of every device the INF will update (Windows updates all devices with this ID), then
/// lets Windows install it. Without force, Windows refuses a driver it ranks lower than the current one.
fn install_inf(hwid: &str, inf: &std::path::Path) -> Result<bool, String> {
    use windows::core::HSTRING;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        UpdateDriverForPlugAndPlayDevicesW, UPDATEDRIVERFORPLUGANDPLAYDEVICES_FLAGS,
    };
    use windows::Win32::Foundation::{BOOL, ERROR_NO_MORE_ITEMS, ERROR_NO_SUCH_DEVINST};
    let affected: Vec<Device> =
        list().into_iter().filter(|d| d.hwids.iter().chain(&d.compatible).any(|h| h.eq_ignore_ascii_case(hwid))).collect();
    for d in &affected {
        remember(d)?;
    }
    let mut reboot = BOOL(0);
    let r = unsafe {
        UpdateDriverForPlugAndPlayDevicesW(
            None,
            &HSTRING::from(hwid),
            &HSTRING::from(inf.as_os_str()),
            UPDATEDRIVERFORPLUGANDPLAYDEVICES_FLAGS(0),
            Some(&mut reboot),
        )
    };
    if let Err(e) = r {
        // Nothing changed: drop the saved originals again.
        for d in &affected {
            let _ = crate::utils::backup::remove(&backup_key(&d.instance));
        }
        return Err(match e.code() {
            c if c == ERROR_NO_MORE_ITEMS.to_hresult() => {
                "Windows kept the current driver: it ranks it as the better match for this device.".into()
            }
            c if c == ERROR_NO_SUCH_DEVINST.to_hresult() => "The device isn't connected right now.".into(),
            _ => format!("Windows couldn't install it: {}", e.message()),
        });
    }
    Ok(reboot.as_bool())
}

/// Puts back the driver a device had before Kestrel changed it, with Windows' own Roll Back Driver.
pub fn revert(instance: &str) -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        DiRollbackDriver, SetupDiCreateDeviceInfoList, SetupDiDestroyDeviceInfoList, SetupDiOpenDeviceInfoW, ROLLBACK_FLAG_NO_UI,
    };
    let key = backup_key(instance);
    let Some(saved) = crate::utils::backup::get(&key) else { return Ok("Nothing to put back.".into()) };
    let original = saved.split('|').next().unwrap_or("").to_string();
    let Some(device) = list().into_iter().find(|d| d.instance.eq_ignore_ascii_case(instance)) else {
        crate::utils::backup::remove(&key)?;
        return Ok(format!("{instance}: no longer on this PC, nothing to put back"));
    };
    if device.driver.as_ref().is_some_and(|d| d.version == original) {
        crate::utils::backup::remove(&key)?;
        return Ok(format!("{}: already on driver {original}", device.name));
    }
    unsafe {
        let set = SetupDiCreateDeviceInfoList(None, None).map_err(|e| e.message())?;
        let mut data = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        let r = SetupDiOpenDeviceInfoW(set, &HSTRING::from(instance), None, 0, Some(&mut data))
            .and_then(|()| DiRollbackDriver(set, &data, None, ROLLBACK_FLAG_NO_UI, None));
        let _ = SetupDiDestroyDeviceInfoList(set);
        r.map_err(|e| format!("{}: Windows couldn't roll back the driver ({})", device.name, e.message()))?;
    }
    crate::utils::backup::remove(&key)?;
    crate::utils::log(&format!("Drivers: rolled back {} (was {original})", device.name));
    Ok(format!("{}: rolled back to driver {original}", device.name))
}

/// Restore everything: every driver Kestrel changed, put back. One line per device.
pub fn restore_all() -> Vec<String> {
    crate::utils::backup::with_prefix("driver:")
        .into_iter()
        .map(|(instance, _)| match revert(&instance) {
            Ok(line) => format!("✔ {line}"),
            Err(e) => format!("✖ {e}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "downloads one driver from the Microsoft Update Catalog and checks it; installs nothing"]
    fn live_fetch_and_check() {
        let lan = list().into_iter().find(|d| d.name.contains("2.5GbE")).expect("no Realtek 2.5GbE controller");
        let entry =
            super::super::catalog::search(r"PCI\VEN_10EC&DEV_8125").unwrap().into_iter().find(super::super::catalog::for_this_pc).unwrap();
        eprintln!("{} {}", entry.title, entry.id);
        let dir = crate::utils::data_dir().join("drivers").join(&entry.id);
        let r = fetch_and_check(&lan, &entry.id, &dir);
        let _ = std::fs::remove_dir_all(&dir);
        let (inf, hwid) = r.unwrap();
        eprintln!("INF {} lists {hwid}", inf.display());
    }

    #[test]
    fn inf_matching_and_signers() {
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("[Realtek.NTamd64]\r\n%Desc% = Inst, PCI\\VEN_10EC&DEV_8125\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let text = inf_text(&utf16);
        let ids = vec!["PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043".to_string(), "pci\\ven_10ec&dev_8125".to_string()];
        assert_eq!(listed_id(&text, &ids).as_deref(), Some("pci\\ven_10ec&dev_8125"));
        assert_eq!(listed_id("[Version]\nClass=Net", &ids), None);
        assert!(microsoft_signed("Microsoft Windows Hardware Compatibility Publisher"));
        assert!(microsoft_signed("Microsoft Windows"));
        assert!(!microsoft_signed("Realtek Semiconductor Corp."));
    }

    #[test]
    #[ignore = "asks Windows Update and the Microsoft Update Catalog about this PC's devices (network, read-only)"]
    fn live_scan() {
        // Every search the scan makes, with how many entries each returned (to spot an empty or throttled reply).
        if std::env::var_os("KESTREL_SCAN_TRACE").is_some() {
            for d in list().into_iter().filter(worth_checking) {
                for id in search_ids(&d) {
                    std::thread::sleep(CATALOG_PACE);
                    let r = super::super::catalog::search(&id);
                    eprintln!("  {:<60} {:?}", id, r.as_ref().map(Vec::len));
                }
            }
        }
        let (done, total) = (Default::default(), Default::default());
        let (found, notes) = scan(&done, &total);
        eprintln!("checked {} devices", total.load(std::sync::atomic::Ordering::Relaxed));
        for f in found.iter().filter(|f| !f.candidates.is_empty()) {
            let cur = f.device.driver.as_ref().map_or("none".to_string(), |d| format!("{} {} ({})", d.version, d.date, d.provider));
            eprintln!("{} [{}] now {cur}", f.device.name, f.device.class);
            for c in &f.candidates {
                eprintln!("    {:?} {} {} {} | tick={}", c.source, c.version, c.date, c.provider, pre_tick(&f.device, c));
            }
        }
        eprintln!("notes: {notes:?}");
    }

    fn device(class: &str, hwids: &[&str], provider: &str, date: &str, version: &str) -> Device {
        Device {
            instance: format!("{}\\1", hwids[0]),
            name: "Test device".into(),
            class: class.into(),
            hwids: hwids.iter().map(|s| s.to_string()).collect(),
            compatible: vec![],
            driver: Some(Driver { version: version.into(), date: date.into(), provider: provider.into(), inf: "oem1.inf".into() }),
            problem: 0,
        }
    }

    fn entry(id: &str, title: &str, date: &str, version: &str) -> super::super::catalog::Entry {
        super::super::catalog::Entry {
            id: id.into(),
            title: title.into(),
            products: "Windows 11 Client, version 24H2 and later, Servicing Drivers".into(),
            classification: "Drivers (Networking)".into(),
            date: date.into(),
            version: version.into(),
            size: "1 MB".into(),
        }
    }

    #[test]
    fn newer_by_date_then_version() {
        let cur = Driver { version: "10.9.1.0".into(), date: "2026-01-01".into(), provider: "Realtek".into(), inf: String::new() };
        assert!(is_newer(&cur, "2026-02-01", "1.0"));
        assert!(!is_newer(&cur, "2025-12-31", "99.0"));
        assert!(is_newer(&cur, "2026-01-01", "10.72.0.0"));
        assert!(!is_newer(&cur, "2026-01-01", "10.9.1.0"));
    }

    #[test]
    fn makers_and_ticks() {
        assert_eq!(catalog_provider("Realtek Semiconductor Corp. - Net - 10.72.0.0"), "Realtek Semiconductor Corp.");
        assert!(same_provider("Advanced Micro Devices, Inc.", "AMD"));
        assert!(same_provider("Realtek Semiconductor Corp.", "Realtek"));
        assert!(!same_provider("Intel Corporation", "Realtek"));
        let c = |p: &str| Candidate {
            source: Source::Catalog("x".into()),
            title: String::new(),
            provider: p.into(),
            version: String::new(),
            date: String::new(),
        };
        let lan = device("Net", &["PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043&REV_05"], "Realtek", "2026-06-03", "1125.31.603.2026");
        assert!(pre_tick(&lan, &c("Realtek Semiconductor Corp.")));
        assert!(!pre_tick(&lan, &c("Intel Corporation")));
        // This PC's Wi-Fi: a later date but a lower version is shown, not ticked.
        let wifi = device("Net", &["PCI\\VEN_10EC&DEV_B852"], "Realtek Semiconductor Corp.", "2026-07-13", "6001.15.165.3");
        let branch = Candidate { version: "6001.15.123.362".into(), date: "2026-07-16".into(), ..c("Realtek Semiconductor Corp.") };
        assert!(!pre_tick(&wifi, &branch));
        assert!(pre_tick(&wifi, &Candidate { version: "6001.16.10.0".into(), ..branch.clone() }));
        let generic = device("System", &["PCI\\VEN_1022&DEV_43F5"], "Microsoft", "2006-06-21", "10.0.26100.1");
        assert!(pre_tick(&generic, &c("Advanced Micro Devices, Inc.")));
        let nvme = device("SCSIAdapter", &["PCI\\VEN_15B7&DEV_5006"], "Western Digital Corporation", "2021-02-16", "3.3");
        assert!(!pre_tick(&nvme, &c("Western Digital Corporation")));
    }

    #[test]
    fn which_devices_and_ids() {
        let lan = device(
            "Net",
            &[
                "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043&REV_05",
                "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043",
                "PCI\\VEN_10EC&DEV_8125&REV_05",
                "PCI\\VEN_10EC&DEV_8125",
                "PCI\\VEN_10EC&DEV_8125&CC_020000",
            ],
            "Realtek",
            "2026-06-03",
            "1",
        );
        assert!(worth_checking(&lan));
        // The chip first, the board-specific ID as the fallback.
        assert_eq!(search_ids(&lan), vec!["PCI\\VEN_10EC&DEV_8125", "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043"]);
        // As Windows reports it: the plain chip ID is a compatible ID.
        let mut real = device(
            "Net",
            &[
                "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043&REV_05",
                "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043",
                "PCI\\VEN_10EC&DEV_8125&CC_020000",
            ],
            "Realtek",
            "",
            "",
        );
        real.compatible = vec!["PCI\\VEN_10EC&DEV_8125&REV_05".into(), "PCI\\VEN_10EC&DEV_8125".into(), "PCI\\VEN_10EC&CC_020000".into()];
        assert_eq!(search_ids(&real), vec!["PCI\\VEN_10EC&DEV_8125", "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043"]);
        // USB: the device ID; Windows' class-compatible IDs are left out.
        let mut usb = device("Bluetooth", &["USB\\VID_13D3&PID_3571&REV_0000", "USB\\VID_13D3&PID_3571"], "Realtek", "", "");
        usb.compatible = vec!["USB\\COMPAT_VID_13D3&Class_E0&SubClass_01&Prot_01".into(), "USB\\Class_E0".into()];
        assert_eq!(search_ids(&usb), vec!["USB\\VID_13D3&PID_3571"]);
        assert!(!worth_checking(&device("System", &["ACPI\\VEN_PNP&DEV_0C02"], "Microsoft", "", "")));
        assert!(!worth_checking(&device("HIDClass", &["HID\\VID_248A&PID_5B2F&MI_01&Col05"], "Microsoft", "", "")));
        assert!(!worth_checking(&device("Display", &["PCI\\VEN_10DE&DEV_1E84"], "NVIDIA", "", "")));
        assert!(worth_checking(&device("System", &["ACPI\\VEN_AMDI&DEV_0030"], "Advanced Micro Devices, Inc", "", "")));
    }

    #[test]
    fn candidates_keep_only_newer_from_both_ids() {
        let lan = device(
            "Net",
            &["PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043", "PCI\\VEN_10EC&DEV_8125"],
            "Realtek",
            "2026-06-03",
            "1125.31.603.2026",
        );
        let asked = std::cell::RefCell::new(Vec::new());
        let found = candidates(&lan, &[], |id| {
            asked.borrow_mut().push(id.to_string());
            Ok(if id.contains("SUBSYS") {
                // Only an older driver under the board-specific ID, as for this PC's network chip.
                vec![entry("c", "Realtek Net Driver Update (1125.29.50.202)", "2026-02-01", "1125.29.50.202")]
            } else {
                vec![
                    entry("a", "Realtek Semiconductor Corp. - Net - 1125.40.0.0", "2026-10-01", "1125.40.0.0"),
                    entry("b", "Realtek Semiconductor Corp. - Net - 1125.20.0.0", "2025-01-01", "1125.20.0.0"),
                ]
            })
        })
        .unwrap();
        // The chip ID found drivers, so the board-specific one wasn't searched.
        assert_eq!(asked.into_inner(), vec!["PCI\\VEN_10EC&DEV_8125"]);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].version.as_str(), found[0].provider.as_str()), ("1125.40.0.0", "Realtek Semiconductor Corp."));
        assert!(candidates(&lan, &[], |_| Err("offline".into())).is_err());
    }

    #[test]
    fn string_lists_and_dates() {
        let raw: Vec<u16> = "PCI\\VEN_10EC&DEV_8125\0PCI\\VEN_10EC\0\0".encode_utf16().collect();
        assert_eq!(multi_sz(&raw), vec!["PCI\\VEN_10EC&DEV_8125", "PCI\\VEN_10EC"]);
        assert!(multi_sz(&[0, 0]).is_empty());
        // 2026-11-07 00:00 UTC as a FILETIME.
        assert_eq!(filetime_date(134_384_832_000_000_000), "2026-11-07");
    }

    #[test]
    fn software_devices_are_left_out() {
        assert!(is_hardware(r"PCI\VEN_10DE&DEV_1E84&SUBSYS_00000000\4&1"));
        assert!(is_hardware(r"USB\VID_046D&PID_C539\5&2"));
        assert!(!is_hardware(r"ROOT\SYSTEM\0001"));
        assert!(!is_hardware(r"swd\MMDEVAPI\{0.0.0}"));
        assert!(!is_hardware(r"HTREE\ROOT\0"));
        assert!(!is_hardware(r"SW\{96E080C7-143C-11D1-B40F-00A0C9223196}\{3C0D501A}"));
        assert!(!is_hardware(r"{5d624f94-8850-40c3-a3fa-a4fd2080baf3}\vwifimp_wfd\5&1"));
    }

    #[test]
    #[ignore = "reads this PC's devices (read-only)"]
    fn live_list() {
        let all = list();
        for d in &all {
            let drv = d.driver.as_ref().map_or("NO DRIVER".to_string(), |x| format!("{} {} {} {}", x.version, x.date, x.provider, x.inf));
            eprintln!("{:<16} {:<50} problem={} | {} | {}", d.class, d.name, d.problem, drv, d.hwids.first().map_or("", String::as_str));
        }
        eprintln!("{} devices, {} without a driver", all.len(), all.iter().filter(|d| d.missing_driver()).count());
        assert!(!all.is_empty());
    }
}
