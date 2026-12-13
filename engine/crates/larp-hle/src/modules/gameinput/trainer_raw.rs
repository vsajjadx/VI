//! VI Trainer reads native foreground gamepad reports using Raw Input. The
//! existing HID connection still owns all output, touchpad and speaker I/O.
//! Take only the controls left by the menu, never simulate OS keystrokes or
//! guess menu depth from F7, Backspace or a gamepad chord.
use super::{PadState, playstation};
use std::mem::size_of;
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::UI::{Input::*, WindowsAndMessaging as wm};

struct Sample {
    id: u64,
    at: Instant,
    filtered: PadState,
}

impl Sample {
    fn apply(&self, id: u64, mut pad: PadState, now: Instant) -> PadState {
        if id != self.id || now.saturating_duration_since(self.at) > Duration::from_millis(32) {
            return pad;
        }
        let raw = self.filtered;
        // Never introduce another press, even if the two OS paths arrive in
        // different orders. Keep the HID reader's special touchpad mapping.
        let nav = super::UP
            | super::DOWN
            | super::LEFT
            | super::RIGHT
            | super::A
            | super::B
            | super::X
            | super::Y
            | super::LEFT_SHOULDER
            | super::RIGHT_SHOULDER;
        pad.buttons &= !nav | raw.buttons;
        // Block-all centers all four axes at 128 and clears the triggers.
        // Leave the title's stick response and trigger values alone otherwise.
        if raw.buttons == 0
            && raw.left_trigger == 0.0
            && raw.right_trigger == 0.0
            && [raw.left_x, raw.left_y, raw.right_x, raw.right_y]
                .iter()
                .all(|v| v.abs() < 0.004)
        {
            return PadState::default();
        }
        pad
    }
}

static LAST: Mutex<Option<Sample>> = Mutex::new(None);
pub(super) fn filter(id: u64, pad: PadState, now: Instant) -> PadState {
    let output = LAST
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map_or(pad, |s| s.apply(id, pad, now));
    // Log just one sustained consumption per button press. One differing
    // sample can be normal polling skew between Raw Input and direct HID.
    use std::sync::atomic::{AtomicU32, Ordering};
    static HELD: AtomicU32 = AtomicU32::new(0);
    let nav = super::UP | super::DOWN | super::LEFT | super::RIGHT | super::A | super::B;
    if pad.buttons & !output.buttons & nav != 0 {
        if HELD.fetch_add(1, Ordering::Relaxed) == 2 {
            eprintln!("VI Trainer: gamepad navigation consumed before gameplay");
        }
    } else {
        HELD.store(0, Ordering::Relaxed);
    }
    output
}

fn decode(data: &[u8], stride: usize, count: usize, bt: bool) -> Option<PadState> {
    let end = stride.checked_mul(count)?;
    let report = data.get(end.checked_sub(stride)?..end)?;
    match (report.first()?, bt, stride) {
        (0x31, true, 78) | (0x01, false, 64) | (0x01, true, 78) => (),
        _ => return None,
    }
    playstation::parse(playstation::Sony::DualSense, report, bt)
}

fn in_use(devices: &[RAWINPUTDEVICE]) -> bool {
    devices
        .iter()
        .any(|d| d.usUsagePage == 1 && matches!(d.usUsage, 0 | 5))
}

pub(super) fn start() {
    static START: Once = Once::new();
    if !super::trainer::enabled() {
        return;
    }
    START.call_once(|| {
        if let Err(e) = std::thread::Builder::new()
            .name("VI Trainer gamepad".into())
            .spawn(listen)
        {
            eprintln!("VI Trainer: gamepad listener failed {e}");
        }
    });
}

fn listen() {
    // Use this process's foreground only. A dedicated message queue keeps
    // high-rate Bluetooth traffic off the rendering and mouse threads.
    // SAFETY: this thread creates and owns the message-only window, and
    // every output buffer is valid for the sizes passed to user32.
    unsafe {
        let mut existing = [RAWINPUTDEVICE::default(); 32];
        let mut n = existing.len() as u32;
        let size = size_of::<RAWINPUTDEVICE>() as u32;
        let used = GetRegisteredRawInputDevices(existing.as_mut_ptr(), &mut n, size) as usize;
        if used > existing.len() || in_use(&existing[..used]) {
            eprintln!("VI Trainer: preserving existing gamepad registration (count={used})");
            return;
        }
        let hwnd = wm::CreateWindowExW(
            0,
            windows_sys::core::w!("STATIC"),
            windows_sys::core::w!("VI Trainer"),
            0,
            0,
            0,
            0,
            0,
            wm::HWND_MESSAGE,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            eprintln!("VI Trainer: no controller message window");
            return;
        }
        let rid = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 5,
            dwFlags: RIDEV_DEVNOTIFY,
            hwndTarget: hwnd,
        };
        if RegisterRawInputDevices(&rid, 1, size) == 0 {
            eprintln!("VI Trainer: gamepad registration failed");
            wm::DestroyWindow(hwnd);
            return;
        }
        eprintln!("VI Trainer: foreground Raw Input enabled for gamepads");
        let mut pad = RawPad::default();
        let mut msg = wm::MSG::default();
        while wm::GetMessageW(&mut msg, hwnd, 0, 0) > 0 {
            match msg.message {
                wm::WM_INPUT => pad.read(msg.lParam),
                wm::WM_INPUT_DEVICE_CHANGE => {
                    pad = RawPad::default();
                    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
                _ => {}
            }
            // The default procedure must release every foreground input.
            wm::DispatchMessageW(&msg);
        }
        wm::DestroyWindow(hwnd);
    }
}

#[derive(Default)]
struct RawPad {
    device: usize,
    connection: Option<(u64, bool)>,
    refresh: Option<Instant>,
    logged: bool,
}

impl RawPad {
    fn identify(handle: HANDLE) -> Option<(u64, bool)> {
        let mut name = [0u16; 512];
        let mut size = name.len() as u32;
        // SAFETY: the incoming device handle belongs to a current WM_INPUT.
        // RIDI_DEVICENAME takes a count in UTF-16 code units.
        let len = unsafe {
            GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, name.as_mut_ptr().cast(), &mut size)
        } as usize;
        let path = String::from_utf16_lossy(name.get(..len)?)
            .trim_end_matches('\0')
            .to_ascii_lowercase();
        if !path.contains("054c") || !(path.contains("0ce6") || path.contains("0df2")) {
            return None;
        }
        let id = playstation::connection_for_path(&path)?;
        Some((id, path.contains("{00001124-")))
    }

    fn read(&mut self, lparam: isize) {
        let mut storage = [0u64; 256];
        let mut size = size_of_val(&storage) as u32;
        let header = size_of::<RAWINPUTHEADER>();
        // SAFETY: aligned, initialized storage and an OS-provided input handle.
        // GetRawInputData is the trainer's native gamepad navigation path.
        let n = unsafe {
            GetRawInputData(
                lparam as HRAWINPUT,
                RID_INPUT,
                storage.as_mut_ptr().cast(),
                &mut size,
                header as u32,
            )
        } as usize;
        if n < header + 8 || n > size_of_val(&storage) {
            return;
        }
        // SAFETY: n bounds the initialized header and the variable-length raw data.
        let hdr = unsafe { storage.as_ptr().cast::<RAWINPUTHEADER>().read_unaligned() };
        if hdr.dwType != RIM_TYPEHID || hdr.hDevice.is_null() {
            return;
        }
        let now = Instant::now();
        if self.device != hdr.hDevice as usize || self.refresh.is_none_or(|t| now >= t) {
            self.device = hdr.hDevice as usize;
            self.connection = Self::identify(hdr.hDevice);
            self.refresh = Some(
                now + if self.connection.is_some() {
                    Duration::from_secs(2)
                } else {
                    Duration::from_millis(200)
                },
            );
        }
        let Some((id, bt)) = self.connection else {
            return;
        };
        // SAFETY: bytes after the header are the RAWHID fixed prefix followed
        // by count reports. Check both lengths before parsing the last one.
        let data = unsafe {
            std::slice::from_raw_parts(storage.as_ptr().cast::<u8>().add(header), n - header)
        };
        let stride = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        let Some(filtered) = decode(&data[8..], stride, count, bt) else {
            return;
        };
        if !self.logged {
            self.logged = true;
            eprintln!(
                "VI Trainer: DualSense Raw Input active, report={:#04x} size={stride}",
                data[8]
            );
        }
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Sample {
            id,
            at: now,
            filtered,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{A, B, DOWN, LEFT, RIGHT, RIGHT_SHOULDER, SHARE, UP};
    use super::*;

    fn packet(id: u8, size: usize, hat: u8) -> Vec<u8> {
        let mut r = vec![0u8; size];
        r[0] = id;
        let (off, key) = match id {
            0x31 => (2, 9),
            _ => (1, 8),
        };
        r[off..off + 4].fill(128);
        r[key] = hat;
        r
    }

    #[test]
    fn trainer_reports_match_dualsense_bluetooth_usb_and_edge() {
        for (report, size, bt) in [(0x31, 78, true), (0x01, 64, false)] {
            for (hat, buttons) in [
                (0, UP),
                (2, RIGHT),
                (4, DOWN),
                (6, LEFT),
                (0x28, A),
                (0x48, B),
                (8, 0),
            ] {
                let input = packet(report, size, hat);
                assert_eq!(decode(&input, size, 1, bt).unwrap().buttons, buttons);
            }
        }
        let mut input = packet(0x31, 78, 4);
        input.extend_from_slice(&packet(0x31, 78, 0x28));
        assert_eq!(decode(&input, 78, 2, true).unwrap().buttons, A);
        assert!(decode(&input[..150], 78, 2, true).is_none());
        assert!(decode(&input, 78, 0, true).is_none());
        assert!(decode(&input, 0, 1, true).is_none());
        assert!(decode(&input, usize::MAX, 4, true).is_none());
        assert!(decode(&input, 78, 1, false).is_none());
        assert!(decode(&[0x01; 11], 11, 1, true).is_none());
    }

    #[test]
    fn trainer_will_not_replay_a_button_or_consume_another_controllers_input() {
        let now = Instant::now();
        let held = PadState {
            buttons: A | DOWN | B | RIGHT_SHOULDER,
            left_x: 0.8,
            ..Default::default()
        };
        let mut s = Sample {
            id: 21,
            at: now,
            filtered: PadState::default(),
        };
        assert_eq!(s.apply(21, held, now), PadState::default());
        assert_eq!(s.apply(22, held, now), held);
        assert_eq!(s.apply(21, held, now + Duration::from_secs(2)), held);
        s.filtered = held;
        assert_eq!(s.apply(21, PadState::default(), now), PadState::default());
        assert_eq!(s.apply(21, held, now), held);
        s.filtered.buttons = SHARE | RIGHT_SHOULDER;
        let fp = PadState {
            buttons: SHARE | RIGHT_SHOULDER,
            ..Default::default()
        };
        assert_eq!(s.apply(21, fp, now), fp);
    }

    #[test]
    fn trainer_does_not_replace_an_existing_registration() {
        let collections = |usage| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            ..Default::default()
        };
        assert!(in_use(&[collections(2), collections(5)]));
        assert!(in_use(&[collections(0)]));
        assert!(!in_use(&[collections(2), collections(6)]));
    }
}
