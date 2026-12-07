//! Measure > which driver held up the processor during the game's hitches. A kernel event trace (ETW, the same
//! data LatencyMon and xperf read) records every DPC and interrupt routine with how long it ran; the long ones are
//! matched to the game's slowest frames by time. Read-only; needs administrator rights, like Measure itself.
//!
//! The session runs in system-logger mode under its own name, so it never stops or replaces another tool's
//! "NT Kernel Logger" session.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, OpenTraceW, ProcessTrace, StartTraceW, CONTROLTRACE_HANDLE, EVENT_HEADER_FLAG_64_BIT_HEADER, EVENT_RECORD,
    EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_FLAG_DPC, EVENT_TRACE_FLAG_INTERRUPT, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
    EVENT_TRACE_REAL_TIME_MODE, EVENT_TRACE_SYSTEM_LOGGER_MODE, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_RAW_TIMESTAMP,
    PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};

use crate::system::wide;

const SESSION: &str = "Kestrel driver latency";
/// PerfInfo: the kernel MOF class of the DPC and interrupt events.
const PERFINFO: GUID = GUID::from_u128(0xce1dbfb4_137e_4da6_87b0_3f59aa102cbc);
/// Delays from 0.5 ms are kept for matching to hitches; shorter ones only count towards each driver's totals.
const LONG_US: u64 = 500;

/// One driver's routines while measuring.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Driver {
    pub file: String,
    pub max_us: u64,
    /// Runs of 1 ms or more.
    pub over_1ms: u32,
    /// How many of the game's worst hitches it ran long during.
    pub in_hitches: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Worst first.
    pub drivers: Vec<Driver>,
    /// How many hitches were checked.
    pub hitches: u32,
}

/// What the trace collects; filled by the event callback on the trace thread.
#[derive(Default)]
struct Raw {
    /// Routine address -> (count of 1 ms+ runs, longest run in ticks).
    routines: HashMap<u64, (u32, u64)>,
    /// (routine, start tick, length in ticks) for runs of `LONG_US` and more.
    long: Vec<(u64, i64, i64)>,
    /// Loaded kernel drivers: (base, size, file name), read when the trace ends.
    images: Vec<(u64, u64, String)>,
    freq: i64,
}

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    let rec = &*rec;
    let raw = &mut *(rec.UserContext as *mut Raw);
    let h = &rec.EventHeader;
    // Some events (the session's own header, for one) carry no data.
    if rec.UserData.is_null() || rec.UserDataLength == 0 {
        return;
    }
    let data = std::slice::from_raw_parts(rec.UserData as *const u8, rec.UserDataLength as usize);
    let wide_ptrs = u32::from(h.Flags) & EVENT_HEADER_FLAG_64_BIT_HEADER != 0;
    if h.ProviderId == PERFINFO && matches!(h.EventDescriptor.Opcode, 66..=69) {
        // ThreadedDPC 66, ISR 67, DPC 68, TimerDPC 69: InitialTime (entry tick), then Routine (a pointer).
        if let Some((start, routine)) = perfinfo(data, wide_ptrs) {
            let ticks = h.TimeStamp - start;
            if ticks <= 0 || raw.freq == 0 {
                return;
            }
            let us = ticks as u64 * 1_000_000 / raw.freq as u64;
            let e = raw.routines.entry(routine).or_default();
            e.0 += u32::from(us >= 1000);
            e.1 = e.1.max(ticks as u64);
            if us >= LONG_US {
                raw.long.push((routine, start, ticks));
            }
        }
    }
}

/// (InitialTime, Routine) from a DPC or ISR event.
fn perfinfo(data: &[u8], wide_ptrs: bool) -> Option<(i64, u64)> {
    let start = i64::from_le_bytes(data.get(0..8)?.try_into().ok()?);
    let routine = if wide_ptrs {
        u64::from_le_bytes(data.get(8..16)?.try_into().ok()?)
    } else {
        u64::from(u32::from_le_bytes(data.get(8..12)?.try_into().ok()?))
    };
    Some((start, routine))
}

/// Loaded kernel drivers: (base address, size up to the next driver, file name). A system-logger session doesn't
/// get the kernel's image rundown, so the list comes from Windows directly. Since 24H2 it only reports real
/// addresses to a process with the debug privilege on, so that is turned on for the call and put back after.
fn loaded_drivers() -> Vec<(u64, u64, String)> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_DEBUG_NAME, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
        TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::ProcessStatus::{K32EnumDeviceDrivers, K32GetDeviceDriverBaseNameW};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = HANDLE::default();
    let mut before = TOKEN_PRIVILEGES::default();
    let mut adjusted = false;
    unsafe {
        let mut luid = LUID::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_ok()
            && LookupPrivilegeValueW(None, SE_DEBUG_NAME, &mut luid).is_ok()
        {
            let on =
                TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            let mut len = 0;
            adjusted = AdjustTokenPrivileges(
                token,
                false,
                Some(&on),
                std::mem::size_of::<TOKEN_PRIVILEGES>() as u32,
                Some(&mut before),
                Some(&mut len),
            )
            .is_ok();
        }
    }
    let mut bases = vec![std::ptr::null_mut(); 2048];
    let mut needed = 0u32;
    let ok = unsafe { K32EnumDeviceDrivers(bases.as_mut_ptr(), (bases.len() * 8) as u32, &mut needed) }.as_bool();
    let mut list: Vec<(u64, String)> = if ok {
        bases[..(needed as usize / 8).min(bases.len())]
            .iter()
            .filter(|b| !b.is_null())
            .filter_map(|&b| {
                let mut name = [0u16; 260];
                let n = unsafe { K32GetDeviceDriverBaseNameW(b, &mut name) } as usize;
                (n > 0).then(|| (b as u64, String::from_utf16_lossy(&name[..n])))
            })
            .collect()
    } else {
        vec![]
    };
    unsafe {
        if adjusted {
            let _ = AdjustTokenPrivileges(token, false, Some(&before), 0, None, None);
        }
        if !token.is_invalid() {
            let _ = CloseHandle(token);
        }
    }
    list.sort_by_key(|d| d.0);
    let ends: Vec<u64> = list.iter().skip(1).map(|d| d.0).chain([u64::MAX]).collect();
    list.into_iter().zip(ends).map(|((base, name), end)| (base, end - base, name)).collect()
}

/// A running trace; `finish` stops it and returns what it saw.
pub struct Trace {
    name: Vec<u16>,
    worker: std::thread::JoinHandle<Raw>,
    started: Arc<AtomicBool>,
}

fn properties(name: &[u16]) -> Vec<u64> {
    let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let total = size + name.len() * 2;
    let mut buf = vec![0u64; total.div_ceil(8)];
    let p = unsafe { &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
    p.Wnode.BufferSize = total as u32;
    p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.Wnode.ClientContext = 1; // timestamps in QPC ticks, the clock PresentMon's CPUStartQPC uses
    p.Wnode.Guid = GUID::from_u128(0x6b1e0d5a_4f1c_4c47_9a52_6b6573747265);
    p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_SYSTEM_LOGGER_MODE;
    p.EnableFlags = EVENT_TRACE_FLAG_DPC | EVENT_TRACE_FLAG_INTERRUPT;
    p.LoggerNameOffset = size as u32;
    buf
}

fn stop(name: &[u16]) {
    let mut buf = properties(name);
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            PCWSTR(name.as_ptr()),
            buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
            EVENT_TRACE_CONTROL_STOP,
        );
    }
}

/// Starts the trace. Fails without administrator rights.
pub fn start() -> Result<Trace, String> {
    let name = wide(SESSION);
    stop(&name); // a session left over from a crash
    let mut buf = properties(&name);
    let mut handle = CONTROLTRACE_HANDLE::default();
    let r = unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
    if r.0 != 0 {
        return Err(format!("Windows refused the driver trace (error {}).", r.0));
    }
    let started = Arc::new(AtomicBool::new(false));
    let flag = started.clone();
    let consumer_name = name.clone();
    let worker = std::thread::spawn(move || {
        let mut raw = Box::new(Raw::default());
        unsafe { windows::Win32::System::Performance::QueryPerformanceFrequency(&mut raw.freq) }.ok();
        let mut logger = consumer_name.clone();
        let mut log =
            EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(logger.as_mut_ptr()), Context: &mut *raw as *mut Raw as _, ..Default::default() };
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        let h = unsafe { OpenTraceW(&mut log) };
        if h.Value != u64::MAX {
            flag.store(true, Ordering::SeqCst);
            // Blocks until the session stops.
            unsafe {
                let _ = ProcessTrace(&[h], None, None);
                let _ = CloseTrace(h);
            }
        }
        *raw
    });
    Ok(Trace { name, worker, started })
}

impl Trace {
    /// Stops the trace and matches its long delays to `hitches` (start and end tick of each slow frame).
    pub fn finish(self, hitches: &[(i64, i64)]) -> Option<Report> {
        self.raw().map(|raw| report(&raw, hitches))
    }

    fn raw(self) -> Option<Raw> {
        stop(&self.name);
        let mut raw = self.worker.join().ok()?;
        raw.images = loaded_drivers();
        (self.started.load(Ordering::SeqCst) && !raw.routines.is_empty()).then_some(raw)
    }
}

/// The driver file a routine address belongs to.
fn owner(images: &[(u64, u64, String)], addr: u64) -> String {
    images.iter().find(|(base, size, _)| addr >= *base && addr < base + size).map_or_else(|| "unknown driver".into(), |i| i.2.clone())
}

fn report(raw: &Raw, hitches: &[(i64, i64)]) -> Report {
    let mut by_file: HashMap<String, Driver> = HashMap::new();
    for (&routine, &(over, max)) in &raw.routines {
        let file = owner(&raw.images, routine);
        let d = by_file.entry(file.clone()).or_insert_with(|| Driver { file, ..Default::default() });
        d.over_1ms += over;
        d.max_us = d.max_us.max(max * 1_000_000 / raw.freq.max(1) as u64);
    }
    for &(start, end) in hitches {
        let mut hit: Vec<String> =
            raw.long.iter().filter(|(_, s, len)| *s < end && s + len > start).map(|(routine, ..)| owner(&raw.images, *routine)).collect();
        hit.sort();
        hit.dedup();
        for file in hit {
            if let Some(d) = by_file.get_mut(&file) {
                d.in_hitches += 1;
            }
        }
    }
    let mut drivers: Vec<Driver> = by_file.into_values().filter(|d| d.max_us >= LONG_US).collect();
    drivers.sort_by_key(|d| std::cmp::Reverse((d.in_hitches, d.max_us)));
    Report { drivers, hitches: hitches.len() as u32 }
}

/// What a driver file is, and what usually helps, for the most common sources of long DPCs.
fn known(file: &str) -> (&'static str, &'static str) {
    let f = file.to_lowercase();
    let has = |names: &[&str]| names.iter().any(|n| f.starts_with(n));
    if has(&["nvlddmkm", "amdkmdag", "atikmdag", "igdkmd", "dxgkrnl"]) {
        ("the graphics driver", "Install the graphics driver again, ideally a clean install (Drivers > NVIDIA driver for NVIDIA cards), or try the previous version.")
    } else if has(&[
        "netwtw",
        "netwaw",
        "netwbw",
        "rtwlan",
        "rtl8",
        "mtkwl",
        "athw",
        "qcwlan",
        "bcmwl",
        "ndis",
        "tcpip",
        "rt640",
        "rtcx",
        "e1d",
        "e1i",
        "e2f",
        "kill",
        "netadaptercx",
    ]) {
        ("the network or Wi-Fi driver", "Update the network driver from your motherboard or laptop maker's support page. In Device Manager, turn off the adapter's power saving. If you play on Ethernet, turning Wi-Fi off can help too.")
    } else if has(&["hdaudbus", "portcls", "rtkvhd", "rthdaudio", "nahimic", "ks.sys", "usbaudio"]) {
        ("the audio driver", "Update the audio driver from your motherboard or laptop maker. In Sound settings, turn off audio enhancements and disable outputs you don't use, such as the monitor's speakers.")
    } else if has(&["acpi", "intelppm", "amdppm"]) {
        ("power management (ACPI)", "Usually the BIOS or battery firmware. Update the BIOS and chipset drivers from your PC or motherboard maker; on a laptop, plug it in and use the Best performance power mode.")
    } else if has(&["storport", "stornvme", "storahci", "iastor", "nvme", "disk.sys"]) {
        ("the storage driver", "Update the chipset and storage (NVMe/SATA) drivers from your motherboard or PC maker.")
    } else if has(&["usbxhci", "ucx01000", "usbport", "usbhub", "hidclass", "hidusb", "mouclass", "kbdclass"]) {
        ("a USB or input device driver", "Unplug USB devices you don't need while playing, and update the chipset drivers. A mouse at 4000 Hz or more can also cause this; try 1000 Hz.")
    } else {
        ("a device driver", "Find which device or program installed it (search the file name), then update or remove it.")
    }
}

/// One Measure advice item for the driver that held the game up most, if any did.
pub fn advice(r: &Report) -> Option<(String, String)> {
    let d = r.drivers.first()?;
    let ms = d.max_us as f64 / 1000.0;
    let (what, fix) = known(&d.file);
    if d.in_hitches >= 2 || (d.in_hitches >= 1 && r.hitches <= 3) {
        Some((
            format!("A driver held up the processor during {} of the {} worst hitches", d.in_hitches, r.hitches),
            format!("{what} ({}) ran for up to {ms:.1} ms at a time, and nothing else on that processor core can run meanwhile, the game included. {fix}", d.file),
        ))
    } else if d.max_us >= 2000 {
        Some((
            format!("A driver sometimes holds up the processor for {ms:.1} ms"),
            format!("{what} ({}) ran that long {} time(s) while you played. It didn't line up with the worst hitches this time, but delays this long can cause them. {fix}", d.file, d.over_1ms.max(1)),
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> Raw {
        let mut r = Raw { freq: 1_000_000, ..Default::default() }; // 1 tick = 1 µs
        r.images = vec![(0x1000, 0x1000, "Netwtw14.sys".into()), (0x5000, 0x1000, "nvlddmkm.sys".into())];
        r.routines.insert(0x1100, (3, 3000));
        r.routines.insert(0x5100, (0, 600));
        r.routines.insert(0x9000, (0, 100)); // short, unknown: left out
        r.long = vec![(0x1100, 1_000, 3000), (0x1100, 50_000, 2500), (0x5100, 90_000, 600)];
        r
    }

    #[test]
    fn long_delays_are_matched_to_hitches() {
        let rep = report(&raw(), &[(2_000, 18_000), (49_000, 60_000), (200_000, 210_000)]);
        assert_eq!(rep.hitches, 3);
        assert_eq!(rep.drivers[0], Driver { file: "Netwtw14.sys".into(), max_us: 3000, over_1ms: 3, in_hitches: 2 });
        assert_eq!(rep.drivers[1].in_hitches, 0);
        assert_eq!(rep.drivers.len(), 2);
        let (title, text) = advice(&rep).unwrap();
        assert!(title.contains("2 of the 3 worst hitches"), "{title}");
        assert!(text.starts_with("the network or Wi-Fi driver (Netwtw14.sys) ran for up to 3.0 ms"), "{text}");
    }

    #[test]
    fn no_match_needs_a_really_long_delay() {
        let rep = report(&raw(), &[(300_000, 310_000)]);
        assert!(advice(&rep).unwrap().0.contains("sometimes holds up the processor for 3.0 ms"));
        let mut quiet = raw();
        quiet.routines.insert(0x1100, (0, 900));
        quiet.long.clear();
        assert_eq!(advice(&report(&quiet, &[])), None);
    }

    #[test]
    fn event_payloads() {
        let mut d = 123i64.to_le_bytes().to_vec();
        d.extend(0xffff_f800_0000_1234u64.to_le_bytes());
        assert_eq!(perfinfo(&d, true), Some((123, 0xffff_f800_0000_1234)));
        assert_eq!(perfinfo(&d[..10], true), None);
    }

    #[test]
    #[ignore = "needs administrator rights; traces drivers for 10 seconds"]
    fn live_trace() {
        let t = start().expect("start");
        std::thread::sleep(std::time::Duration::from_secs(10));
        let raw = t.raw().expect("no events");
        let named = raw.routines.keys().filter(|&&a| owner(&raw.images, a) != "unknown driver").count();
        eprintln!(
            "{} drivers loaded, {} routines ({named} with a driver name), {} runs of 0.5 ms+",
            raw.images.len(),
            raw.routines.len(),
            raw.long.len()
        );
        let mut top: Vec<(&u64, &(u32, u64))> = raw.routines.iter().collect();
        top.sort_by_key(|r| std::cmp::Reverse(r.1 .1));
        for (addr, (over, max)) in top.into_iter().take(8) {
            eprintln!("{:>8} us  {over:>4} over 1 ms  {}", max * 1_000_000 / raw.freq as u64, owner(&raw.images, *addr));
        }
        eprintln!("{:#?}", report(&raw, &[]));
    }
}
