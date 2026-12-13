//! VI Trainer's default gamepad shortcut. The launcher delegates just the
//! default combo, so the trainer and the engine cannot both toggle on one tap.
use super::{DOWN, PadState, RIGHT_SHOULDER, SHARE};
use std::time::{Duration, Instant};

const CHORD: u32 = RIGHT_SHOULDER | DOWN;
const GRACE: Duration = Duration::from_millis(75);

#[derive(Default)]
pub(super) struct TrainerChord {
    held: u32,
    captured: u32,
    down_at: Option<Instant>,
}

impl TrainerChord {
    // One instance per device, before the title merges controllers. Don't
    // trigger on held buttons when leaving F1, switching focus or using Share.
    pub(super) fn poll(&mut self, pad: &mut PadState, now: Instant, allowed: bool) -> bool {
        let held = pad.buttons & CHORD;
        let edge = held & !self.held;
        self.held = held;
        self.captured &= held;
        if !allowed || pad.buttons & SHARE != 0 {
            self.down_at = None;
            pad.buttons &= !self.captured;
            return false;
        }
        if edge & DOWN != 0 {
            self.down_at = Some(now);
        } else if held & DOWN == 0 {
            self.down_at = None;
        }
        let toggle = held == CHORD
            && edge != 0
            && self.captured == 0
            && self.down_at.is_some_and(|t| now.duration_since(t) <= GRACE);
        if toggle {
            self.captured = CHORD;
        }
        pad.buttons &= !self.captured;
        toggle
    }
}

#[cfg(windows)]
pub(super) fn enabled() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        if std::env::var("VI_TRAINER_TOGGLE").as_deref() != Ok("1")
            || std::env::var("VI_NO_MODS").as_deref() != Ok("0")
        {
            return false;
        }
        // SAFETY: query only, following the launcher-verified local mod load.
        let module = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(windows_sys::core::w!(
                "MenyooDX12.dll"
            ))
        };
        let available = !module.is_null();
        eprintln!("VI Trainer: gamepad shortcut R1 + Down, loaded={available}");
        available
    });
    *ON
}

#[cfg(not(windows))]
pub(super) fn enabled() -> bool {
    false
}

/// Dispatch to this game's own foreground window, like its keyboard menu
/// messages. No system-wide keys, focus changes or time spent waiting for UI.
#[cfg(windows)]
pub(super) fn toggle() {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    let mut pid = 0;
    // SAFETY: the OS owns the foreground handle. No pointers cross processes.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        if hwnd.is_null()
            || wm::GetWindowThreadProcessId(hwnd, &mut pid) == 0
            || pid != std::process::id()
            || wm::IsIconic(hwnd) != 0
        {
            return;
        }
        // F7 scan code 0x41. The trainer listens for non-repeated keydown.
        let down = wm::PostMessageW(hwnd, wm::WM_KEYDOWN, 0x76, 0x0041_0001) != 0;
        let up = down && wm::PostMessageW(hwnd, wm::WM_KEYUP, 0x76, 0xc041_0001u32 as isize) != 0;
        eprintln!("VI Trainer: R1 + Down, window toggle sent={}", down && up);
    }
}

#[cfg(not(windows))]
pub(super) fn toggle() {}

#[cfg(test)]
mod tests {
    use super::super::{A, LEFT_SHOULDER};
    use super::*;

    fn poll(state: &mut TrainerChord, now: Instant, buttons: u32, enabled: bool) -> (bool, u32) {
        let mut pad = PadState {
            buttons,
            ..Default::default()
        };
        let toggle = state.poll(&mut pad, now, enabled);
        (toggle, pad.buttons)
    }

    #[test]
    fn trainer_chord_fires_once_for_both_a_hold_and_a_simultaneous_press() {
        let mut p = TrainerChord::default();
        let now = Instant::now();
        for first in [0, RIGHT_SHOULDER, DOWN] {
            assert_eq!(poll(&mut p, now, first, true), (false, first));
            let at = now + Duration::from_millis(if first == DOWN { 20 } else { 350 });
            assert_eq!(poll(&mut p, at, CHORD | A, true), (true, A));
            assert_eq!(poll(&mut p, at, CHORD, true), (false, 0));
            assert_eq!(poll(&mut p, at, RIGHT_SHOULDER, true), (false, 0));
            assert_eq!(poll(&mut p, at, 0, true), (false, 0));
        }
    }

    #[test]
    fn trainer_chord_respects_custom_bindings_share_and_f1() {
        let mut p = TrainerChord::default();
        let now = Instant::now();
        assert_eq!(poll(&mut p, now, CHORD, false), (false, CHORD));
        assert_eq!(poll(&mut p, now, CHORD, true), (false, CHORD));
        poll(&mut p, now, 0, true);
        let all = CHORD | SHARE;
        assert_eq!(poll(&mut p, now, all, true), (false, all));
        assert_eq!(poll(&mut p, now, CHORD, true), (false, CHORD));
        assert_eq!(
            poll(&mut p, now, LEFT_SHOULDER, true),
            (false, LEFT_SHOULDER)
        );
        assert_eq!(poll(&mut p, now, DOWN, true), (false, DOWN));
        assert_eq!(poll(&mut p, now + GRACE * 2, CHORD, true), (false, CHORD));
    }
}
