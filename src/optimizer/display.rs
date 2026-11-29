//! HDR and colour output per screen, from Windows' display configuration and colour profiles. Read-only.

use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE,
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL, LUID};
use windows::Win32::Graphics::Gdi::{
    DISPLAYCONFIG_COLOR_ENCODING, DISPLAYCONFIG_COLOR_ENCODING_RGB, DISPLAYCONFIG_COLOR_ENCODING_YCBCR420,
    DISPLAYCONFIG_COLOR_ENCODING_YCBCR422, DISPLAYCONFIG_COLOR_ENCODING_YCBCR444,
};
use windows::Win32::UI::ColorSystem::{
    ColorProfileGetDisplayDefault, CPST_EXTENDED_DISPLAY_COLOR_MODE, CPT_ICC, WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER,
    WCS_PROFILE_MANAGEMENT_SCOPE_SYSTEM_WIDE,
};

use super::health::Check;

/// How Windows sends colour to the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Encoding {
    Rgb,
    YCbCr444,
    /// Colour at half (4:2:2) or a quarter (4:2:0) of the resolution: fine for video, blurry for text.
    Subsampled(&'static str),
    Other,
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub hdr_supported: bool,
    pub hdr_on: bool,
    pub bits: u32,
    pub encoding: Encoding,
    /// The HDR colour profile set for this screen (made by the Windows HDR Calibration app), if any.
    pub hdr_profile: Option<String>,
}

fn encoding(e: DISPLAYCONFIG_COLOR_ENCODING) -> Encoding {
    match e {
        DISPLAYCONFIG_COLOR_ENCODING_RGB => Encoding::Rgb,
        DISPLAYCONFIG_COLOR_ENCODING_YCBCR444 => Encoding::YCbCr444,
        DISPLAYCONFIG_COLOR_ENCODING_YCBCR422 => Encoding::Subsampled("4:2:2"),
        DISPLAYCONFIG_COLOR_ENCODING_YCBCR420 => Encoding::Subsampled("4:2:0"),
        _ => Encoding::Other,
    }
}

/// DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 (wingdi.h, Windows 11 24H2 and newer; not in windows-rs 0.58).
#[repr(C)]
#[derive(Default)]
struct AdvancedColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Bit 4: HDR supported, bit 5: HDR turned on by the user (bits 0–1 also count wide colour, so not used).
    flags: u32,
    encoding: DISPLAYCONFIG_COLOR_ENCODING,
    bits: u32,
    /// DISPLAYCONFIG_ADVANCED_COLOR_MODE: 0 SDR, 1 wide colour (WCG), 2 HDR.
    mode: i32,
}
const GET_ADVANCED_COLOR_INFO_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);

/// (HDR supported, HDR on, bits per colour channel, encoding). Uses the 24H2 query, which tells HDR apart from
/// wide colour (Auto Color Management), and falls back to the older one, where "advanced colour" means HDR.
fn color_info(adapter: LUID, id: u32) -> Option<(bool, bool, u32, DISPLAYCONFIG_COLOR_ENCODING)> {
    let header = |r#type, size| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type, size: size as u32, adapterId: adapter, id };
    let mut v2 =
        AdvancedColorInfo2 { header: header(GET_ADVANCED_COLOR_INFO_2, std::mem::size_of::<AdvancedColorInfo2>()), ..Default::default() };
    if unsafe { DisplayConfigGetDeviceInfo(&mut v2.header) } == 0 {
        return Some((v2.flags & (1 << 4) != 0, v2.mode == 2, v2.bits, v2.encoding));
    }
    let mut v1 = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: header(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>()),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut v1.header) } != 0 {
        return None;
    }
    let flags = unsafe { v1.Anonymous.value };
    Some((flags & 1 != 0, flags & 2 != 0, v1.bitsPerColorChannel, v1.colorEncoding))
}

/// Every active screen. Empty if Windows doesn't answer.
pub fn screens() -> Vec<Screen> {
    let (mut np, mut nm) = (0u32, 0u32);
    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO>;
    let mut modes: Vec<DISPLAYCONFIG_MODE_INFO>;
    // The configuration can change between the two calls; retry a few times.
    let mut tries = 0;
    loop {
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) } != ERROR_SUCCESS {
            return vec![];
        }
        paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let r = unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) };
        if r == ERROR_SUCCESS {
            break;
        }
        tries += 1;
        if tries == 3 {
            return vec![];
        }
    }
    paths.truncate(np as usize);
    paths
        .iter()
        .filter_map(|p| {
            let t = &p.targetInfo;
            let (hdr_supported, hdr_on, bits, enc) = color_info(t.adapterId, t.id)?;
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of_val(&target) as u32;
            target.header.adapterId = t.adapterId;
            target.header.id = t.id;
            let name = if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0 {
                String::from_utf16_lossy(&target.monitorFriendlyDeviceName).trim_end_matches('\0').trim().to_string()
            } else {
                String::new()
            };
            // The user's own HDR profile first, then one set for everyone on this PC. Only read when HDR is on.
            let hdr_profile = [WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER, WCS_PROFILE_MANAGEMENT_SCOPE_SYSTEM_WIDE]
                .into_iter()
                .filter(|_| hdr_on)
                .find_map(|scope| {
                    let s = unsafe {
                        ColorProfileGetDisplayDefault(scope, t.adapterId, p.sourceInfo.id, CPT_ICC, CPST_EXTENDED_DISPLAY_COLOR_MODE)
                    }
                    .ok()?;
                    let name = unsafe { s.to_string() }.ok();
                    unsafe {
                        let _ = LocalFree(HLOCAL(s.0 as _));
                    }
                    name.filter(|n| !n.trim().is_empty())
                });
            Some(Screen {
                name: if name.is_empty() { "Screen".into() } else { name },
                hdr_supported,
                hdr_on,
                bits,
                encoding: encoding(enc),
                hdr_profile,
            })
        })
        .collect()
}

/// Windows HDR Calibration in the Microsoft Store.
const CALIBRATION_APP: &str = "ms-windows-store://pdp/?productid=9N7F2SM5D1LR";

/// One line per screen, and whether anything needs fixing.
pub fn describe(screens: &[Screen]) -> (String, bool, bool) {
    let mut attention = false;
    let mut needs_calibration = false;
    let lines: Vec<String> = screens
        .iter()
        .map(|s| {
            let mut line = format!("{}: ", s.name);
            line.push_str(match (s.hdr_supported, s.hdr_on) {
                (_, true) => "HDR on",
                (true, false) => "HDR off (the screen supports it)",
                (false, false) => "SDR",
            });
            if s.bits > 0 {
                line.push_str(&format!(", {}-bit colour", s.bits));
            }
            match s.encoding {
                Encoding::Rgb => line.push_str(", RGB"),
                Encoding::YCbCr444 => line.push_str(", YCbCr 4:4:4"),
                Encoding::Subsampled(kind) => {
                    attention = true;
                    line.push_str(&format!(
                        ", YCbCr {kind}. Colour is sent at reduced resolution, so text and thin lines look blurry or fringed. It usually means the cable or port can't carry this resolution and refresh rate in full: use DisplayPort or an HDMI 2.1 cable, or set the output colour format to RGB in your graphics driver's control panel"
                    ));
                }
                Encoding::Other => {}
            }
            if s.hdr_on {
                match &s.hdr_profile {
                    Some(p) => line.push_str(&format!(". Calibrated (profile {p})")),
                    None => {
                        attention = true;
                        needs_calibration = true;
                        line.push_str(". Not calibrated: without a profile, Windows guesses the screen's brightness, which often makes HDR look washed out or clips highlights. The free Windows HDR Calibration app fixes this in a few minutes");
                    }
                }
                if s.bits == 8 {
                    line.push_str(". HDR at 8-bit can show banding in skies and shadows; if the screen supports 10-bit, set it in your graphics driver's control panel (it may need a lower refresh rate or DisplayPort)");
                }
            }
            line
        })
        .collect();
    let detail = if lines.is_empty() { "Couldn't read the screens' colour settings.".to_string() } else { lines.join(". ") + "." };
    (detail, attention, needs_calibration)
}

pub fn check() -> Check {
    let (detail, attention, calibrate) = describe(&screens());
    let link = if calibrate { ("Get HDR Calibration", CALIBRATION_APP) } else { ("HDR settings", "ms-settings:display-hdr") };
    Check { title: "HDR and colour", detail, attention, link: Some(link), refresh_fix: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(hdr_on: bool, bits: u32, encoding: Encoding, profile: Option<&str>) -> Screen {
        Screen { name: "LG".into(), hdr_supported: true, hdr_on, bits, encoding, hdr_profile: profile.map(String::from) }
    }

    #[test]
    fn sdr_rgb_is_fine() {
        let (text, attention, cal) = describe(&[screen(false, 8, Encoding::Rgb, None)]);
        assert_eq!(text, "LG: HDR off (the screen supports it), 8-bit colour, RGB.");
        assert!(!attention && !cal);
    }

    #[test]
    fn hdr_without_profile_needs_calibration() {
        let (text, attention, cal) = describe(&[screen(true, 10, Encoding::Rgb, None)]);
        assert!(attention && cal && text.contains("Not calibrated") && !text.contains("banding"));
        let (text, attention, cal) = describe(&[screen(true, 10, Encoding::Rgb, Some("LG HDR.icc"))]);
        assert!(!attention && !cal && text.contains("Calibrated (profile LG HDR.icc)"));
    }

    #[test]
    fn subsampling_and_8_bit_hdr() {
        let (text, attention, _) = describe(&[screen(false, 8, Encoding::Subsampled("4:2:0"), None)]);
        assert!(attention && text.contains("YCbCr 4:2:0") && text.contains("blurry"));
        let (text, _, _) = describe(&[screen(true, 8, Encoding::Rgb, Some("p.icc"))]);
        assert!(text.contains("banding"));
    }

    #[test]
    fn no_screens() {
        assert_eq!(describe(&[]).0, "Couldn't read the screens' colour settings.");
    }

    #[test]
    #[ignore = "reads this PC's screens"]
    fn live_screens() {
        for s in screens() {
            eprintln!("{s:?}");
        }
        eprintln!("{}", check().detail);
    }
}
