//! Controller & input > Input test: how often the mouse and a controller report to Windows while you move them.
//! Mouse: Raw Input events per second; controller: XInput packet changes per second. Read-only.

use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, SetTimer, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_INPUT, WM_TIMER,
};

pub const SECONDS: u64 = 5;
/// Report rates mice and controllers are sold with.
const STANDARD: [u32; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const BUCKET: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    /// Reports per second, rounded to the nearest standard rate when close to one.
    pub hz: u32,
    /// Share of the time you moved in which it reported at (nearly) its full rate.
    pub steady_pct: u32,
}

/// The rate from report times (seconds from the start), counted in 0.1-second steps. Steps without reports are
/// time you weren't moving; the busiest steps show the full rate. None with under a second of movement.
pub fn rate(times: &[f64]) -> Option<Rate> {
    let last = times.iter().copied().fold(0.0, f64::max);
    let mut counts = vec![0u32; (last / BUCKET) as usize + 1];
    for &t in times {
        counts[(t / BUCKET) as usize] += 1;
    }
    let mut active: Vec<u32> = counts.into_iter().filter(|&c| c > 1).collect();
    if active.len() < 10 {
        return None;
    }
    active.sort_unstable_by(|a, b| b.cmp(a));
    let raw = f64::from(active[active.len() / 10]) / BUCKET;
    let hz = STANDARD.into_iter().find(|&s| (raw - f64::from(s)).abs() <= f64::from(s) * 0.15).unwrap_or(raw.round() as u32);
    let full = active.iter().filter(|&&c| f64::from(c) >= 0.8 * f64::from(hz) * BUCKET).count();
    Some(Rate { hz, steady_pct: (full * 100 / active.len()) as u32 })
}

/// Puts back the process's earlier mouse registration (winit's, for Kestrel's window) even if the test fails.
struct Restore(Option<RAWINPUTDEVICE>, HWND);

impl Drop for Restore {
    fn drop(&mut self) {
        let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
        let back = self.0.unwrap_or(RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() });
        unsafe {
            let _ = RegisterRawInputDevices(&[back], size);
            let _ = DestroyWindow(self.1);
        }
    }
}

/// Listens to every mouse for `SECONDS` and returns the rate of the one that reported most.
pub fn mouse() -> Result<Rate, String> {
    let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    // Raw Input registration is per process; keep the one that's there now (winit's) to put it back afterwards.
    let mut list = [RAWINPUTDEVICE::default(); 16];
    let mut n = list.len() as u32;
    let got = unsafe { GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut n, size) };
    let earlier = (got != u32::MAX).then(|| list[..got as usize].iter().copied().find(|d| d.usUsagePage == 1 && d.usUsage == 2)).flatten();
    let hwnd =
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, None, None) }
            .map_err(|e| e.message())?;
    let _restore = Restore(earlier, hwnd);
    let mine = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
    unsafe { RegisterRawInputDevices(&[mine], size) }.map_err(|e| e.message())?;
    unsafe { SetTimer(hwnd, 1, 100, None) };
    let start = Instant::now();
    let mut events: Vec<(isize, f64)> = Vec::with_capacity(50_000);
    let mut msg = MSG::default();
    while start.elapsed() < Duration::from_secs(SECONDS) {
        if !unsafe { GetMessageW(&mut msg, hwnd, 0, 0) }.as_bool() {
            break;
        }
        if msg.message == WM_INPUT {
            let mut raw = RAWINPUT::default();
            let mut len = std::mem::size_of::<RAWINPUT>() as u32;
            let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
            let read = unsafe { GetRawInputData(HRAWINPUT(msg.lParam.0 as _), RID_INPUT, Some(&mut raw as *mut _ as _), &mut len, header) };
            if read != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE.0 {
                let m = unsafe { raw.data.mouse };
                // Movement only: button-only reports don't follow the polling rate.
                if m.lLastX != 0 || m.lLastY != 0 {
                    events.push((raw.header.hDevice.0 as isize, start.elapsed().as_secs_f64()));
                }
            }
        } else if msg.message != WM_TIMER {
            unsafe { DispatchMessageW(&msg) };
        }
    }
    unsafe {
        let _ = KillTimer(hwnd, 1);
    }
    best(&events)
        .ok_or_else(|| "The mouse hardly moved. Click Test mouse again and keep moving it quickly in circles until the test ends.".into())
}

/// The rate of the device with the most reports.
fn best(events: &[(isize, f64)]) -> Option<Rate> {
    let mut devices: Vec<isize> = events.iter().map(|e| e.0).collect();
    devices.sort_unstable();
    devices.dedup();
    let top = devices.into_iter().max_by_key(|d| events.iter().filter(|e| e.0 == *d).count())?;
    rate(&events.iter().filter(|e| e.0 == top).map(|e| e.1).collect::<Vec<_>>())
}

/// Watches every connected XInput controller for `SECONDS` and returns the rate of the busiest one.
pub fn controller() -> Result<Rate, String> {
    let read = |slot: u32| {
        let mut s = XINPUT_STATE::default();
        (unsafe { XInputGetState(slot, &mut s) } == 0).then_some(s.dwPacketNumber)
    };
    // Reading an empty slot is slow, so only the connected ones are watched.
    let mut slots: Vec<(u32, u32)> = (0..4).filter_map(|s| read(s).map(|p| (s, p))).collect();
    if slots.is_empty() {
        return Err("No controller found. Kestrel tests Xbox-style (XInput) controllers; connect one and try again. PlayStation and Switch controllers show up only through Steam Input or DS4Windows.".into());
    }
    let start = Instant::now();
    let mut events: Vec<(isize, f64)> = Vec::with_capacity(50_000);
    while start.elapsed() < Duration::from_secs(SECONDS) {
        for (slot, last) in &mut slots {
            if let Some(p) = read(*slot) {
                if p != *last {
                    *last = p;
                    events.push((*slot as isize, start.elapsed().as_secs_f64()));
                }
            }
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    best(&events)
        .ok_or_else(|| "The controller hardly changed. Click Test controller again and keep moving both sticks until the test ends.".into())
}

/// What the mouse result means.
pub fn mouse_text(r: &Rate) -> String {
    let mut text = match r.hz {
        0..=300 => format!("{} Hz. Normal for an office mouse, but low for a gaming mouse: it adds up to {} ms of input delay. If your mouse has its own software (Logitech G HUB, Razer Synapse and the like), set the polling rate to 1000 Hz there.", r.hz, 1000 / r.hz.max(1)),
        301..=700 => format!("{} Hz. Fine; most gaming mice can do 1000 Hz in their own software, which shortens input delay by about a millisecond.", r.hz),
        701..=2500 => format!("{} Hz. Good for gaming.", r.hz),
        _ => format!("{} Hz. Very high rates cost processor time with every movement, and some games stutter with them. If a game stutters while you move the mouse, try 1000 Hz in the mouse's software.", r.hz),
    };
    text.push_str(&steadiness(r, "With a wireless mouse, put the receiver close to it (a USB extension cable on the desk helps) and away from USB 3 ports and the Wi-Fi router. With a wired one, use a USB port on the back of the PC rather than a hub or the front panel."));
    text
}

/// What the controller result means.
pub fn controller_text(r: &Rate) -> String {
    let mut text = format!("{} reports per second reach Windows. Higher is more responsive; a USB cable usually gives a faster, steadier rate than Bluetooth or a wireless adapter.", r.hz);
    text.push_str(&steadiness(
        r,
        "Over Bluetooth or wireless, move closer, and keep the adapter away from USB 3 ports and the Wi-Fi router.",
    ));
    text
}

fn steadiness(r: &Rate, fix: &str) -> String {
    if r.steady_pct >= 85 {
        format!(" Steady: full rate {}% of the time you moved.", r.steady_pct)
    } else {
        format!(
            " Unsteady: full rate only {}% of the time you moved. If you kept moving the whole time, reports are being lost. {fix}",
            r.steady_pct
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reports every `1/hz` seconds while moving, for `secs` seconds.
    fn reports(hz: f64, secs: f64) -> Vec<f64> {
        (0..(hz * secs) as usize).map(|i| i as f64 / hz).collect()
    }

    #[test]
    fn steady_rates_snap_to_standard() {
        assert_eq!(rate(&reports(1000.0, 3.0)), Some(Rate { hz: 1000, steady_pct: 100 }));
        assert_eq!(rate(&reports(125.0, 3.0)).map(|r| r.hz), Some(125));
        assert_eq!(rate(&reports(7950.0, 2.0)).map(|r| r.hz), Some(8000));
        // Between standard rates: the measured value, within one report per 0.1 s step.
        let hz = rate(&reports(700.0, 3.0)).unwrap().hz;
        assert!((700..=710).contains(&hz), "{hz}");
    }

    #[test]
    fn pauses_dont_lower_the_rate_but_dropouts_lower_steadiness() {
        let mut t = reports(1000.0, 1.0);
        t.extend(reports(1000.0, 1.0).into_iter().map(|x| x + 3.0)); // two seconds apart
        assert_eq!(rate(&t), Some(Rate { hz: 1000, steady_pct: 100 }));
        // Half of each second at a quarter of the rate (a wireless mouse losing reports).
        let mut d = Vec::new();
        for s in 0..3 {
            d.extend(reports(1000.0, 0.5).into_iter().map(|x| x + s as f64));
            d.extend(reports(250.0, 0.5).into_iter().map(|x| x + s as f64 + 0.5));
        }
        let r = rate(&d).unwrap();
        assert_eq!(r.hz, 1000);
        assert!(r.steady_pct < 60, "{r:?}");
    }

    #[test]
    fn too_little_movement() {
        assert_eq!(rate(&reports(1000.0, 0.5)), None);
        assert_eq!(rate(&[]), None);
    }

    #[test]
    fn busiest_device_wins() {
        let mut e: Vec<(isize, f64)> = reports(1000.0, 2.0).into_iter().map(|t| (1, t)).collect();
        e.extend(reports(125.0, 2.0).into_iter().map(|t| (2, t)));
        assert_eq!(best(&e).map(|r| r.hz), Some(1000));
    }

    #[test]
    fn advice_by_rate() {
        let t = |hz, steady_pct| mouse_text(&Rate { hz, steady_pct });
        assert!(t(125, 100).contains("up to 8 ms") && t(125, 100).contains("Steady"));
        assert!(t(1000, 100).starts_with("1000 Hz. Good"));
        assert!(t(8000, 100).contains("stutter"));
        assert!(t(1000, 40).contains("Unsteady") && t(1000, 40).contains("receiver"));
        assert!(controller_text(&Rate { hz: 250, steady_pct: 95 }).starts_with("250 reports per second"));
    }

    #[test]
    #[ignore = "needs you to move the mouse for 5 seconds"]
    fn live_mouse() {
        eprintln!("Move the mouse quickly in circles for {SECONDS} seconds…");
        let r = mouse();
        eprintln!("{r:?}");
        if let Ok(r) = r {
            eprintln!("{}", mouse_text(&r));
        }
    }
}
