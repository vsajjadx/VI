//! The monitor the game is shown on (`SUSPECT_MONITOR`, the launcher's
//! *Monitor*): Windows' device name of a display (`\\.\DISPLAY2`), or its
//! number in primary-first order (1, 2, ...); unset or `primary`: the primary
//! monitor. The window opens in its middle (borderless then covers it),
//! `match_monitor` takes its physical pixel size, and the frame cap's `auto`
//! takes its refresh.

use std::sync::OnceLock;

use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::core::BOOL;

/// A monitor: its device name, desktop rect, physical pixel mode, and primary flag.
#[derive(Clone, Debug)]
pub(crate) struct Monitor {
    pub(crate) device: String,
    pub(crate) area: RECT,
    /// Its rect without the taskbar.
    pub(crate) work: RECT,
    pub(crate) physical: (u32, u32),
    pub(crate) primary: bool,
}

fn physical_size_for_device(device_utf16: &[u16], fallback: RECT) -> (u32, u32) {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};

    // SAFETY: `DEVMODEW` is a plain C struct; `dmSize` is initialized before the Win32 call.
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = size_of::<DEVMODEW>() as u16;
    // SAFETY: `device_utf16` is NUL-terminated UTF-16 and `mode` is validly sized.
    let ok = unsafe { EnumDisplaySettingsW(device_utf16.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0;
    if ok && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0 {
        return (mode.dmPelsWidth, mode.dmPelsHeight);
    }
    (
        (fallback.right - fallback.left).max(0) as u32,
        (fallback.bottom - fallback.top).max(0) as u32,
    )
}

/// Orders monitors primary-first, then ascending by device name (matching the launcher).
fn sort_monitors(list: &mut [Monitor]) {
    list.sort_by(|a, b| {
        b.primary
            .cmp(&a.primary)
            .then_with(|| a.device.to_ascii_lowercase().cmp(&b.device.to_ascii_lowercase()))
    });
}

/// Every monitor, sorted primary-first then by device name.
fn all() -> Vec<Monitor> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the Vec passed below, alive for the call.
        let list = unsafe { &mut *(list.0 as *mut Vec<Monitor>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: a structure of the size it names.
        if unsafe { GetMonitorInfoW(monitor, std::ptr::from_mut(&mut info).cast::<MONITORINFO>()) }.as_bool() {
            let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
            let mut wide = Vec::with_capacity(len + 1);
            wide.extend_from_slice(&info.szDevice[..len]);
            wide.push(0);
            let area = info.monitorInfo.rcMonitor;
            let physical = physical_size_for_device(&wide, area);
            list.push(Monitor {
                device: String::from_utf16_lossy(&info.szDevice[..len]),
                area,
                work: info.monitorInfo.rcWork,
                physical,
                primary: info.monitorInfo.dwFlags & 1 != 0,
            });
        }
        BOOL(1)
    }
    let mut list: Vec<Monitor> = Vec::new();
    // SAFETY: the callback writes only into `list`, which outlives the call.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(std::ptr::from_mut(&mut list) as isize));
    }
    sort_monitors(&mut list);
    list
}

/// The monitor asked for ([`SUSPECT_MONITOR`]); `None`: the primary one (or
/// one asked for that is not there, said once).
pub(crate) fn chosen() -> Option<&'static Monitor> {
    static CHOSEN: OnceLock<Option<Monitor>> = OnceLock::new();
    CHOSEN
        .get_or_init(|| {
            let asked = std::env::var("SUSPECT_MONITOR").unwrap_or_default();
            let asked = asked.trim();
            if asked.is_empty() || asked.eq_ignore_ascii_case("primary") {
                return None;
            }
            let monitors = all();
            let found = match asked.parse::<usize>() {
                Ok(n) if n >= 1 => monitors.get(n - 1).cloned(),
                _ => monitors.iter().find(|m| m.device.eq_ignore_ascii_case(asked)).cloned(),
            };
            match &found {
                Some(m) => tracing::info!(
                    asked,
                    device = %m.device,
                    area = format_args!("{}x{} at {},{}", m.area.right - m.area.left, m.area.bottom - m.area.top, m.area.left, m.area.top),
                    physical = format_args!("{}x{}", m.physical.0, m.physical.1),
                    primary = m.primary,
                    "monitor: the game is shown on this one (SUSPECT_MONITOR)"
                ),
                None => tracing::warn!(
                    asked,
                    there = ?monitors.iter().map(|m| m.device.as_str()).collect::<Vec<_>>(),
                    "monitor: no such monitor (SUSPECT_MONITOR); the primary one is used"
                ),
            }
            found
        })
        .as_ref()
}

/// Where the title's window opens when a monitor other than the primary one
/// was asked for: its rect without the taskbar, as `[left, top, right, bottom]`.
/// `None`: the primary monitor, where Windows puts a new window by itself.
/// Borderless then covers the monitor the window is on. Asked of Windows
/// again each time: since the start the monitor may have been unplugged (the
/// primary one is used) or have another place.
pub fn chosen_place() -> Option<[i32; 4]> {
    place_among(&chosen()?.device, &all())
}

fn place_among(device: &str, there: &[Monitor]) -> Option<[i32; 4]> {
    place_of(there.iter().find(|m| m.device.eq_ignore_ascii_case(device))?)
}

fn place_of(m: &Monitor) -> Option<[i32; 4]> {
    let there = |r: RECT| r.right > r.left && r.bottom > r.top;
    let r = if there(m.work) { m.work } else { m.area };
    (!m.primary && there(r)).then_some([r.left, r.top, r.right, r.bottom])
}

/// `[left, top, width, height]` of a window of `width` x `height` in the
/// middle of `place`, made smaller, with its shape, if it does not fit: one
/// that reached over the next monitor could count as being on that one.
pub(crate) fn window_in(place: [i32; 4], width: i32, height: i32) -> [i32; 4] {
    let (pw, ph) = (place[2] - place[0], place[3] - place[1]);
    let (w, h) = if width <= pw && height <= ph {
        (width, height)
    } else {
        let scale = f64::min(f64::from(pw) / f64::from(width), f64::from(ph) / f64::from(height));
        ((f64::from(width) * scale) as i32, (f64::from(height) * scale) as i32)
    };
    [place[0] + (pw - w) / 2, place[1] + (ph - h) / 2, w, h]
}

/// Physical pixel resolution `(width, height)` of the chosen monitor (or primary),
/// queried DPI-independently via `EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS)`.
pub fn chosen_physical_size() -> Option<(u32, u32)> {
    if let Some(m) = chosen() {
        return (m.physical.0 > 0 && m.physical.1 > 0).then_some(m.physical);
    }
    all()
        .into_iter()
        .next()
        .map(|m| m.physical)
        .filter(|&(w, h)| w > 0 && h > 0)
}

/// Refresh rate in Hz of the chosen monitor (or primary), as `EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS)`
/// reports it; `None` when it cannot be read.
pub fn chosen_refresh_hz() -> Option<u32> {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};

    let device = match chosen() {
        Some(m) => m.device.clone(),
        None => all().into_iter().next()?.device,
    };
    let wide: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = size_of::<DEVMODEW>() as u16;
    let ok = unsafe { EnumDisplaySettingsW(wide.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0;
    (ok && mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency)
}

/// The size `display.resolution = "match_monitor"` asks the title for on a monitor of `w` x `h`: one it can draw.
///
/// The title has five sizes of its own, all 16:9. Asked for another, it takes the largest of them that fits and leaves
/// the picture in a corner of it, or its UI memory pool, sized for what was asked for, fails its check at `+0x247AF2D`
/// at start. So:
/// - `2560x1600`, `1920x1200` and a screen wider than 16:9 stay as they are on Series X (`!series_s`): those get a
///   native output (`ultrawide.rs` of the program, whose measure of "wide" this is).
/// - Everything else takes the largest of the title's sizes inside it: other 16:10 screens (`2880x1800` takes
///   `2560x1440`), 3:2 and 4:3 ones, those some pixels off 16:9 (`1366x768`) and 16:9 ones the title has no size for
///   (`5120x2880`, `2880x1620`). One smaller than all of them takes `1280x720`.
/// - On Series S a wide screen takes one at or below `2560x1440`.
pub fn clamp_match_monitor(w: u32, h: u32, series_s: bool) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (w, h);
    }
    if !series_s && matches!((w, h), (2560, 1600) | (1920, 1200)) {
        return (w, h);
    }
    const TITLE: [(u32, u32); 5] = [(3840, 2160), (2560, 1440), (1920, 1080), (1664, 936), (1280, 720)];
    // More than 1 % over 16:9: 1366x768 is a 16:9 screen.
    let wide = u64::from(w) * 900 > u64::from(h) * 1616;
    if wide && !series_s && w >= 1280 && h >= 720 {
        return (w, h);
    }
    let (most_w, most_h) = if wide && series_s { (w.min(2560), h.min(1440)) } else { (w, h) };
    TITLE.into_iter().find(|&(tw, th)| tw <= most_w && th <= most_h).unwrap_or((1280, 720))
}

/// The GDI device of the monitor the game shows on (`\\.\DISPLAY1`): the one asked for, else the primary.
pub(crate) fn device_for_hdr() -> String {
    if let Some(m) = chosen() {
        return m.device.clone();
    }
    all().into_iter().find(|m| m.primary).map(|m| m.device).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(device: &str, primary: bool, physical: (u32, u32)) -> Monitor {
        Monitor {
            device: device.to_owned(),
            area: RECT { left: 0, top: 0, right: physical.0 as i32, bottom: physical.1 as i32 },
            work: RECT { left: 0, top: 0, right: physical.0 as i32, bottom: physical.1 as i32 - 40 },
            physical,
            primary,
        }
    }

    #[test]
    fn the_window_is_placed_only_on_a_monitor_that_is_not_the_primary_one() {
        let mut second = mk(r"\\.\DISPLAY2", false, (1920, 1080));
        second.area = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        second.work = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };
        assert_eq!(place_of(&second), Some([-1920, 0, 0, 1040]));
        // Windows did not give the part without the taskbar.
        second.work = RECT::default();
        assert_eq!(place_of(&second), Some([-1920, 0, 0, 1080]));
        assert_eq!(place_of(&mk(r"\\.\DISPLAY1", true, (1920, 1080))), None);
    }

    #[test]
    fn the_place_is_the_one_the_monitor_has_now() {
        let primary = mk(r"\\.\DISPLAY1", true, (1920, 1080));
        let mut second = mk(r"\\.\DISPLAY2", false, (1920, 1080));
        second.work = RECT { left: 1920, top: 0, right: 3840, bottom: 1040 };
        let asked = second.device.clone();
        assert_eq!(place_among(&asked, &[primary.clone(), second.clone()]), Some([1920, 0, 3840, 1040]));
        // Unplugged since the start.
        assert_eq!(place_among(&asked, &[primary.clone()]), None);
        // Made the primary one since the start.
        second.primary = true;
        assert_eq!(place_among(&asked, &[second]), None);
    }

    #[test]
    fn a_window_larger_than_the_monitor_does_not_reach_the_next_one() {
        for place in [[-1920, 0, 0, 1040], [0, -1080, 1920, -40], [1920, 200, 4480, 1600]] {
            for (width, height) in [(1296, 759), (1936, 1119), (2576, 1479), (3456, 1479), (3856, 2199)] {
                let [x, y, w, h] = window_in(place, width, height);
                assert!(x >= place[0] && y >= place[1] && x + w <= place[2] && y + h <= place[3], "{place:?} {width}x{height}: {x},{y} {w}x{h}");
                let shape = |w: i32, h: i32| f64::from(w) / f64::from(h);
                assert!((shape(w, h) - shape(width, height)).abs() < 0.01, "{width}x{height}: {w}x{h}");
            }
        }
        // One that fits keeps its size.
        assert_eq!(window_in([-1920, 0, 0, 1040], 1296, 760), [-1608, 140, 1296, 760]);
    }

    #[test]
    fn sort_monitors_places_primary_first_then_orders_by_device_name() {
        let mut list = vec![
            mk(r"\\.\DISPLAY3", false, (1920, 1080)),
            mk(r"\\.\DISPLAY2", true, (2560, 1440)),
            mk(r"\\.\DISPLAY1", false, (3840, 2160)),
        ];
        sort_monitors(&mut list);
        let names: Vec<&str> = list.iter().map(|m| m.device.as_str()).collect();
        assert_eq!(names, [r"\\.\DISPLAY2", r"\\.\DISPLAY1", r"\\.\DISPLAY3"]);
    }

    #[test]
    fn clamp_match_monitor_matches_launcher_16_10_and_series_s_ultrawide_rules() {
        // 16:9 passes through verbatim (including 1440p under Series X so 4K presets stay 1440p).
        assert_eq!(clamp_match_monitor(2560, 1440, false), (2560, 1440));
        assert_eq!(clamp_match_monitor(1920, 1080, false), (1920, 1080));
        assert_eq!(clamp_match_monitor(3840, 2160, false), (3840, 2160));
        // Native 16:10 (2560x1600, 1920x1200) pass through on Series X; other 16:10 & Series S clamp to 16:9.
        assert_eq!(clamp_match_monitor(1920, 1200, false), (1920, 1200));
        assert_eq!(clamp_match_monitor(2560, 1600, false), (2560, 1600));
        assert_eq!(clamp_match_monitor(1920, 1200, true), (1920, 1080));
        assert_eq!(clamp_match_monitor(2560, 1600, true), (2560, 1440));
        assert_eq!(clamp_match_monitor(2880, 1800, false), (2560, 1440));
        assert_eq!(clamp_match_monitor(3840, 2400, false), (3840, 2160));
        assert_eq!(clamp_match_monitor(1280, 800, true), (1280, 720));
        // Ultrawide passes through on Series X, but clamps to <= 2560x1440 16:9 on Series S.
        assert_eq!(clamp_match_monitor(3440, 1440, false), (3440, 1440));
        assert_eq!(clamp_match_monitor(5120, 1440, false), (5120, 1440));
        assert_eq!(clamp_match_monitor(3440, 1440, true), (2560, 1440));
        assert_eq!(clamp_match_monitor(5120, 1440, true), (2560, 1440));
        assert_eq!(clamp_match_monitor(2560, 1080, true), (1920, 1080));
    }

    /// Screens the title has no size for: they were handed over as they are, and the title does not start with some.
    #[test]
    fn match_monitor_never_asks_for_a_size_the_title_does_not_have() {
        for series_s in [false, true] {
            for ((w, h), size) in [
                ((1366, 768), (1280, 720)),
                ((1360, 768), (1280, 720)),
                ((1600, 900), (1280, 720)),
                ((1680, 945), (1664, 936)),
                ((2048, 1152), (1920, 1080)),
                ((2880, 1620), (2560, 1440)),
                ((3200, 1800), (2560, 1440)),
                ((3413, 1920), (2560, 1440)),
                ((5120, 2880), (3840, 2160)),
                ((5760, 3240), (3840, 2160)),
                ((7680, 4320), (3840, 2160)),
                ((2256, 1504), (1920, 1080)),
                ((3000, 2000), (2560, 1440)),
                ((1280, 1024), (1280, 720)),
                ((1024, 768), (1280, 720)),
                ((1080, 1920), (1280, 720)),
                ((1280, 600), (1280, 720)),
            ] {
                assert_eq!(clamp_match_monitor(w, h, series_s), size, "{w}x{h}, Series S: {series_s}");
            }
        }
        // Screens wider than 16:9, those of a span of monitors too, keep their own size on Series X.
        for (w, h) in [(2560, 1080), (3840, 1080), (3840, 1600), (4096, 2160), (5120, 2160), (5760, 1080), (11520, 2160)] {
            assert_eq!(clamp_match_monitor(w, h, false), (w, h));
        }
    }
}
