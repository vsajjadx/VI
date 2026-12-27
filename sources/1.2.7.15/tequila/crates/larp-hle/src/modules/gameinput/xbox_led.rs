// Adapted from VODKA v0.8.0 / larp-more-better v0.7.0, GPL-3.0-or-later
//! The apply hook publishes one atomic snapshot. Only device owners perform I/O.
//! Global mode wins over each family's legacy setting; the live menu can
//! temporarily override either family without losing the latest title RGB.
use std::{
    sync::{
        LazyLock, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

use super::playstation::{LIGHTBAR_DEFAULT, parse_lightbar_color};

pub(super) type Rgb = [u8; 3];
pub(super) const WHITE: Rgb = [64; 3];
pub(super) const PERIOD: Duration = Duration::from_millis(17);

// RGB, five-bit wrapping generation, two source bits, active. One relaxed
// load always observes a consistent frame, even across a type-2 reset.
const ACTIVE: u32 = 1 << 31;
const TITLE: u32 = ACTIVE | (1 << 29);
const OVERRIDE: u32 = ACTIVE | (2 << 29);
const AMBIENT: u32 = ACTIVE;
const OFF: u32 = 0;
const SOURCE: u32 = 0xe000_0000;
const GENERATION: u32 = 0x1f00_0000;
const INHERIT: u32 = 1;

const fn pack([r, g, b]: Rgb) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn rgb(value: u32) -> Rgb {
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b]
}

fn mode(global: Option<&str>, legacy: Option<&str>) -> u32 {
    for raw in [global, legacy].into_iter().flatten() {
        if raw.trim().eq_ignore_ascii_case("dynamic") {
            return AMBIENT;
        }
        if raw.trim().eq_ignore_ascii_case("off") {
            return OFF;
        }
        if let Some(color) = parse_lightbar_color(raw) {
            return OVERRIDE | pack(color);
        }
    }
    AMBIENT
}

static MODES: LazyLock<[u32; 2]> = LazyLock::new(|| {
    let global = std::env::var("LARP_CONTROLLER_LED").ok();
    ["LARP_XBOX_LED", "LARP_DS_LIGHTBAR"]
        .map(|key| mode(global.as_deref(), std::env::var(key).ok().as_deref()))
});
static LIVE: [AtomicU32; 2] = [const { AtomicU32::new(INHERIT) }; 2];
static NATIVE_REQUESTED: AtomicBool = AtomicBool::new(false);
static BUS: AtomicU32 = AtomicU32::new(AMBIENT | pack(LIGHTBAR_DEFAULT));

fn setting(sony: bool) -> u32 {
    let live = LIVE[usize::from(sony)].load(Relaxed);
    if live != INHERIT {
        return live;
    }
    MODES[usize::from(sony)]
}

pub(super) fn enabled() -> bool {
    setting(false) != OFF || setting(true) != OFF
}

pub(super) const COLORS: &[&str] = &[
    "launch default",
    "dynamic",
    "off",
    "blue",
    "magenta",
    "red",
    "amber",
    "white",
];

pub(super) fn live_index(sony: bool) -> usize {
    let live = LIVE[usize::from(sony)].load(Relaxed);
    COLORS
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, name)| mode(Some(name), None) == live)
        .map_or(0, |(i, _)| i)
}

pub(super) fn set_live(sony: bool, spec: Option<&str>) {
    LIVE[usize::from(sony)].store(spec.map_or(INHERIT, |s| mode(Some(s), None)), Relaxed);
    if !sony && NATIVE_REQUESTED.load(Relaxed) {
        start();
        wake();
    }
}

pub(super) fn color(sony: bool) -> Rgb {
    match setting(sony) {
        AMBIENT => rgb(BUS.load(Relaxed)),
        fixed => rgb(fixed),
    }
}

fn publish(bus: &AtomicU32, frame: u32, accent: bool) -> bool {
    bus.fetch_update(Relaxed, Relaxed, |last| {
        if (accent && last & SOURCE == TITLE) || (last & !GENERATION) == frame {
            return None;
        }
        Some(frame | (last.wrapping_add(1 << 24) & GENERATION))
    })
    .is_ok()
}

pub(super) fn title(value: Option<Rgb>) {
    let frame = value.map_or(AMBIENT | pack(LIGHTBAR_DEFAULT), |c| TITLE | pack(c));
    if publish(&BUS, frame, false) {
        wake_output();
    }
}

#[cfg(test)]
pub(super) fn reset_live() {
    for live in &LIVE {
        live.store(INHERIT, Relaxed);
    }
    title(None);
}

/// The existing rumble thread samples peaks. A short attack and a longer
/// decay cover brief gunshots without delaying explicit title effects.
#[derive(Default)]
pub(super) struct Accent {
    strength: u8,
    peak: u8,
    last: Option<Instant>,
}

impl Accent {
    pub(super) fn tick(&mut self, motors: super::Motors) {
        if self.strength == 0 && self.peak == 0 && motors.0 == 0 {
            return;
        }
        if setting(false) != AMBIENT && setting(true) != AMBIENT {
            return;
        }
        if BUS.load(Relaxed) & SOURCE == TITLE {
            self.peak = 0;
            self.strength = 0;
            return;
        }
        let (low, high) = motors.speeds();
        self.peak = self
            .peak
            .max(((low.max(high) >> 8) as u8).saturating_sub(144));
        if self.strength == 0 && self.peak == 0 {
            return;
        }
        if self.last.is_some_and(|last| last.elapsed() < PERIOD) {
            return;
        }
        self.last = Some(Instant::now());
        let frame = self.step();
        if publish(&BUS, frame, true) {
            wake_output();
        }
    }

    fn step(&mut self) -> u32 {
        self.strength = if self.peak > self.strength {
            self.strength + (self.peak - self.strength).div_ceil(2)
        } else {
            self.strength.saturating_sub(9).max(self.peak)
        };
        self.peak = self.peak.saturating_sub(16);
        let s = self.strength;
        AMBIENT | pack([s, s / 5, LIGHTBAR_DEFAULT[2] + s / 3])
    }
}

static WORKER: OnceLock<thread::Thread> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);
static HOTPLUG: AtomicBool = AtomicBool::new(true);
static LISTENING: AtomicBool = AtomicBool::new(false);
static FINISHED: OnceLock<std::sync::Mutex<std::sync::mpsc::Receiver<()>>> = OnceLock::new();

fn wake() {
    if let Some(worker) = WORKER.get() {
        worker.unpark();
    }
}

fn wake_output() {
    if LISTENING.load(Relaxed) && setting(false) == AMBIENT {
        wake();
    }
}

pub(super) fn start() {
    NATIVE_REQUESTED.store(true, Relaxed);
    if setting(false) == OFF || FINISHED.get().is_some() {
        return;
    }
    let (done, rx) = std::sync::mpsc::channel();
    if FINISHED.set(std::sync::Mutex::new(rx)).is_err() {
        return;
    }
    if let Err(error) = thread::Builder::new()
        .name("Xbox Guide LED".into())
        .spawn(move || {
            let _ = WORKER.set(thread::current());
            native::run();
            let _ = done.send(());
        })
    {
        tracing::debug!(%error, "Could not start the Guide LED worker");
    }
}

pub(super) fn shutdown() {
    if let Some(done) = FINISHED.get()
        && !STOP.swap(true, Relaxed)
    {
        wake();
        let _ = super::lock(done).recv_timeout(Duration::from_millis(300));
    }
}

// Microsoft GIP devices only. The Elite's USB RGB command is the one used in
// SDL_hidapi_xboxone.c (HIDAPI_DriverXboxOne_SetJoystickLED). 0x0e is a GIP
// command, NOT a Bluetooth HID report ID. Never send it to a BT collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Guide {
    Elite,
    Mono,
    Bluetooth,
}

fn guide(vid: u16, pid: u16) -> Option<Guide> {
    if vid != 0x045e {
        return None;
    }
    match pid {
        0x0b00 => Some(Guide::Elite),
        0x0b05 | 0x0b22 => Some(Guide::Bluetooth),
        0x02d1 | 0x02dd | 0x02e3 | 0x02ea | 0x0b12 => Some(Guide::Mono),
        _ => None,
    }
}

// xboxgip.sys uses a 20-byte envelope rather than the four-byte wire header.
// Layout and announce IOCTL: sinuke/xbox-led-control, GipDirectSender.cs.
// Use only IDs from this connection's Microsoft gamepad announcements.
struct Packet {
    bytes: [u8; 25],
    len: usize,
}

impl std::ops::Deref for Packet {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

fn packet(id: [u8; 8], kind: Guide, [r, g, b]: Rgb) -> Option<Packet> {
    let mut bytes = [0; 25];
    bytes[..8].copy_from_slice(&id);
    match kind {
        Guide::Elite => {
            bytes[8] = 0x0e;
            bytes[12] = 5;
            bytes[22..].copy_from_slice(&[r, g, b]);
        }
        Guide::Mono => {
            // MS-GIPUSB LED (0x0a), steady, brightness within 0..47.
            let brightness = (u16::from(r.max(g).max(b)) * 40 / 255) as u8;
            bytes[8] = 0x0a;
            bytes[9] = 0x20;
            bytes[12] = 3;
            bytes[21] = u8::from(brightness != 0);
            bytes[22] = brightness;
        }
        Guide::Bluetooth => return None,
    }
    Some(Packet {
        len: 20 + usize::from(bytes[12]),
        bytes,
    })
}

fn announcement(bytes: &[u8]) -> Option<([u8; 8], Guide)> {
    if bytes.len() < 32 || bytes[8] != 2 {
        return None;
    }
    let vid = u16::from_le_bytes([bytes[28], bytes[29]]);
    let pid = u16::from_le_bytes([bytes[30], bytes[31]]);
    let kind = guide(vid, pid)?;
    (kind != Guide::Bluetooth).then(|| (bytes[..8].try_into().unwrap(), kind))
}

mod native {
    use super::*;
    use std::{
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::HidD_GetHidGuid},
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_IO_PENDING, ERROR_SHARING_VIOLATION, GENERIC_READ,
            GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            ReadFile, WriteFile,
        },
        System::{
            IO::{
                CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
            },
            Threading::CreateEventW,
        },
    };

    unsafe extern "system" fn changed(
        _: HCMNOTIFICATION,
        _: *const core::ffi::c_void,
        _: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        HOTPLUG.store(true, Relaxed);
        wake();
        0
    }

    struct Driver {
        file: OwnedHandle,
        event: OwnedHandle,
    }
    impl Driver {
        fn open() -> io::Result<Self> {
            // SAFETY: terminated device name and shared, non-exclusive handles.
            unsafe {
                let file = CreateFileW(
                    windows_sys::w!(r"\\.\XboxGIP"),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    null_mut(),
                );
                if file == INVALID_HANDLE_VALUE {
                    return Err(io::Error::last_os_error());
                }
                let file = OwnedHandle::from_raw_handle(file);
                let event = CreateEventW(null(), 1, 0, null());
                if event.is_null() {
                    return Err(io::Error::last_os_error());
                }
                Ok(Self {
                    file,
                    event: OwnedHandle::from_raw_handle(event),
                })
            }
        }

        // Only one request in flight. Cancel and drain before reusing the
        // event or returning the caller's buffer. Shutdown itself is bounded.
        fn request(&self, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32) -> Option<usize> {
            let file = self.file.as_raw_handle();
            let mut ov = OVERLAPPED {
                hEvent: self.event.as_raw_handle(),
                ..Default::default()
            };
            let mut count = 0;
            // SAFETY: both handles, the OVERLAPPED and the borrowed buffers
            // live until the operation completes, including cancellation.
            unsafe {
                if start(file, &mut ov) == 0 && GetLastError() != ERROR_IO_PENDING {
                    return None;
                }
                if GetOverlappedResultEx(file, &ov, &mut count, 40, 0) == 0 {
                    CancelIoEx(file, &ov);
                    GetOverlappedResult(file, &ov, &mut count, 1);
                    return None;
                }
            }
            Some(count as usize)
        }

        fn discover(&self) -> Vec<([u8; 8], Guide)> {
            let mut devices = Vec::new();
            // SAFETY: ask for current GIP announcements, no payload.
            self.request(|file, ov| unsafe {
                DeviceIoControl(file, 0x40001cd0, null(), 0, null_mut(), 0, null_mut(), ov)
            });
            let mut buf = [0; 4096];
            for _ in 0..64 {
                if STOP.load(Relaxed) {
                    break;
                }
                // SAFETY: request waits for the read before releasing buf.
                let Some(n) = self.request(|file, ov| unsafe {
                    ReadFile(file, buf.as_mut_ptr(), buf.len() as u32, null_mut(), ov)
                }) else {
                    break;
                };
                if let Some(device) = announcement(&buf[..n])
                    && !devices.contains(&device)
                {
                    devices.push(device);
                }
            }
            devices
        }

        fn write(&self, id: [u8; 8], kind: Guide, color: Rgb) -> bool {
            let Some(bytes) = packet(id, kind, color) else {
                return false;
            };
            // SAFETY: request drains the write while bytes is still live.
            self.request(|file, ov| unsafe {
                WriteFile(file, bytes.as_ptr(), bytes.len() as u32, null_mut(), ov)
            }) == Some(bytes.len())
        }
    }

    fn microsoft_paths() -> Vec<Vec<u16>> {
        // Windows may expose an XInput compatibility PID instead of the
        // physical USB PID. Use HID paths only to detect topology changes.
        // The GIP announcement is authoritative for writes.
        let mut found = super::super::playstation::hid_paths();
        found.retain(|path| {
            let path = String::from_utf16_lossy(path).to_ascii_lowercase();
            path.contains("vid_045e") || path.contains("vid&0002045e")
        });
        found.sort();
        found
    }

    pub(super) fn run() {
        let mut notification = null_mut();
        let mut filter = CM_NOTIFY_FILTER {
            cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            ..Default::default()
        };
        // SAFETY: the callback uses only static state, no borrowed context.
        let registered = unsafe {
            HidD_GetHidGuid(&mut filter.u.DeviceInterface.ClassGuid);
            CM_Register_Notification(&filter, null(), Some(changed), &mut notification)
                == CR_SUCCESS
        };
        let mut previous: Option<Vec<Vec<u16>>> = None;
        let mut driver = None;
        let mut devices = Vec::new();
        let mut last = None;
        let mut sent_at = Instant::now() - PERIOD;
        while !STOP.load(Relaxed) {
            if HOTPLUG.swap(false, Relaxed) {
                let paths = microsoft_paths();
                if previous.as_ref() != Some(&paths) {
                    for path in &paths {
                        if previous.as_ref().is_some_and(|old| old.contains(path)) {
                            continue;
                        }
                        let name = String::from_utf16_lossy(path).to_ascii_lowercase();
                        if ["pid_0b05", "pid_0b22", "pid&0b05", "pid&0b22"]
                            .iter()
                            .any(|pid| name.contains(pid))
                        {
                            tracing::debug!(
                                "Elite Series 2 Bluetooth detected. Use USB or an RGB-capable SDL backend for Guide lighting."
                            );
                        }
                    }
                    previous = Some(paths);
                    driver = match Driver::open() {
                        Ok(handle) => Some(handle),
                        Err(error) => {
                            let code = error.raw_os_error().map(|v| v as u32);
                            if matches!(code, Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)) {
                                tracing::debug!(%error, "Xbox Guide LED owned by another driver. Try SDL3 with a supported Elite Series 2.");
                            }
                            None
                        }
                    };
                    devices = driver.as_ref().map(Driver::discover).unwrap_or_default();
                    LISTENING.store(!devices.is_empty(), Relaxed);
                    last = None;
                }
            }
            if let Some(driver) = &driver
                && !devices.is_empty()
                && last != Some(color(false))
            {
                if let Some(wait) = PERIOD.checked_sub(sent_at.elapsed()) {
                    thread::park_timeout(wait);
                    continue;
                }
                let current = color(false);
                devices.retain(|&(id, kind)| {
                    // Equally bright red and blue frames are identical on white-only pads.
                    if kind == Guide::Mono
                        && last.is_some_and(|old: Rgb| {
                            old.into_iter().max() == current.into_iter().max()
                        })
                    {
                        return true;
                    }
                    let ok = driver.write(id, kind, current);
                    if !ok {
                        tracing::debug!(?kind, "Guide LED unavailable, skipping until reconnect");
                    }
                    ok
                });
                LISTENING.store(!devices.is_empty(), Relaxed);
                last = Some(current);
                sent_at = Instant::now();
                continue;
            }
            if registered {
                thread::park();
            } else {
                thread::park_timeout(Duration::from_secs(5));
                HOTPLUG.store(true, Relaxed);
            }
        }
        LISTENING.store(false, Relaxed);
        if let Some(driver) = &driver {
            for (id, kind) in devices {
                driver.write(id, kind, if kind == Guide::Mono { [128; 3] } else { WHITE });
            }
        }
        if registered {
            // SAFETY: unregister our own successfully created subscription.
            unsafe {
                CM_Unregister_Notification(notification);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_mode_wins_and_each_family_keeps_its_legacy_fallback() {
        let xbox = Some("amber");
        let sony = Some("magenta");
        assert_eq!(mode(None, None), AMBIENT);
        assert_eq!(mode(None, xbox), OVERRIDE | 0x944f00);
        assert_eq!(mode(None, sony), OVERRIDE | 0xf330d9);
        for legacy in [xbox, sony] {
            assert_eq!(mode(Some(" dynamic "), legacy), AMBIENT);
            assert_eq!(mode(Some("OFF"), legacy), OFF);
            assert_eq!(mode(Some("Tequila"), legacy), OVERRIDE | 0xf330d9);
            assert_eq!(mode(Some("#0a10F0"), legacy), OVERRIDE | 0x0a10f0);
            assert_eq!(mode(Some("1é234"), legacy), mode(None, legacy));
        }
    }

    #[test]
    fn title_beats_accent_even_when_a_worker_already_computed_the_next_frame() {
        let base = AMBIENT | pack(LIGHTBAR_DEFAULT);
        let bus = AtomicU32::new(base);
        let mut accent = Accent {
            peak: 111,
            ..Default::default()
        };
        let first = accent.step();
        let second = accent.step();
        assert!(rgb(first)[0] > 0 && rgb(first)[0] < rgb(second)[0]);
        assert!(publish(&bus, first, true));
        let red = TITLE | pack([255, 0, 0]);
        assert!(publish(&bus, red, false));
        assert!(!publish(&bus, red, false));
        assert!(!publish(&bus, second, true));
        let frame = bus.load(Relaxed);
        assert_eq!(frame & GENERATION, 2 << 24);
        assert_eq!(frame & SOURCE, TITLE);
        assert_eq!(rgb(frame), [255, 0, 0]);
        assert!(publish(&bus, base, false));
        assert!(publish(&bus, second, true));
        for _ in 0..24 {
            accent.step();
        }
        assert_eq!(accent.step(), base);
    }

    #[test]
    fn elite_gip_envelope_and_white_only_brightness_are_transport_specific() {
        let id = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut announce = [0; 32];
        announce[..8].copy_from_slice(&id);
        announce[8] = 2;
        announce[28..].copy_from_slice(&[0x5e, 4, 0, 11]);
        assert_eq!(announcement(&announce), Some((id, Guide::Elite)));
        assert!(announcement(&announce[..31]).is_none());
        let bytes = packet(id, Guide::Elite, [255, 1, 2]).unwrap();
        assert_eq!(&bytes[..8], &id);
        assert_eq!(
            &bytes[8..],
            &[0x0e, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 1, 2]
        );
        assert_eq!(
            &packet(id, Guide::Mono, [128; 3]).unwrap()[20..],
            &[0, 1, 20]
        );
        assert_eq!(guide(0x045e, 0x0b12), Some(Guide::Mono));
        assert_eq!(guide(0x054c, 0x0b00), None);
        for pid in [0x0b05, 0x0b22] {
            assert_eq!(guide(0x045e, pid), Some(Guide::Bluetooth));
            assert!(packet(id, Guide::Bluetooth, [1; 3]).is_none());
        }
    }
}
