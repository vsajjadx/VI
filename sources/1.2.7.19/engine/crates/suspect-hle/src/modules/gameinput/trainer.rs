//! VI Trainer input bridge and bounded menu navigation.
use super::{B, PadState, VIEW, UP, DOWN, LEFT, RIGHT, A, X, Y};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const CHORD: u32 = VIEW | B; // DualSense Share + Circle
const GRACE: Duration = Duration::from_millis(90);
const DEBOUNCE: Duration = Duration::from_millis(70);
const REPEAT_AFTER: Duration = Duration::from_millis(360);
const REPEAT_EVERY: Duration = Duration::from_millis(115);
const PULSE: Duration = Duration::from_millis(36);
const NAV: [u32; 8] = [UP, DOWN, LEFT, RIGHT, A, B, X, Y];
static OPEN: AtomicBool = AtomicBool::new(false);
static KEY_HELD: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Default)]
struct RepeatButton {
    held: bool,
    pulse_until: Option<Instant>,
    next_repeat: Option<Instant>,
    last_press: Option<Instant>,
}

#[derive(Default)]
pub(super) struct TrainerChord {
    held: u32,
    captured: u32,
    first_at: Option<Instant>,
    repeat: [RepeatButton; 8],
}

impl TrainerChord {
    pub(super) fn poll(&mut self, pad: &mut PadState, now: Instant, allowed: bool) -> bool {
        static BIND: std::sync::LazyLock<u32> = std::sync::LazyLock::new(||
            std::env::var("VI_TRAINER_CHORD").map(|s| super::parse_pad_chord(&s)).unwrap_or(CHORD));
        let chord = *BIND;
        let held = pad.buttons & chord;
        let edge = held & !self.held;
        self.held = held;
        self.captured &= held;
        if !allowed {
            self.first_at = None;
            pad.buttons &= !self.captured;
            return false;
        }
        if edge != 0 && self.first_at.is_none() { self.first_at = Some(now); }
        if held == 0 { self.first_at = None; }
        let toggle = chord != 0 && held == chord && edge != 0 && self.captured == 0
            && (chord != CHORD || self.first_at.is_some_and(|at| now.saturating_duration_since(at) <= GRACE));
        if toggle { self.captured = chord; }
        pad.buttons &= !self.captured;
        if OPEN.load(Ordering::Acquire) { self.filter_navigation(pad, now); }
        else { self.repeat = [RepeatButton::default(); 8]; }
        toggle
    }

    fn filter_navigation(&mut self, pad: &mut PadState, now: Instant) {
        let mask = NAV.into_iter().fold(0, |all, bit| all | bit);
        let mut output = 0;
        for (index, bit) in NAV.into_iter().enumerate() {
            let state = &mut self.repeat[index];
            if pad.buttons & bit == 0 {
                state.held = false;
                state.pulse_until = None;
                state.next_repeat = None;
                continue;
            }
            if !state.held {
                state.held = true;
                let ready = state.last_press.is_none_or(|at| now.saturating_duration_since(at) >= DEBOUNCE);
                if ready {
                    state.last_press = Some(now);
                    state.pulse_until = Some(now + PULSE);
                } else {
                    state.pulse_until = Some(now);
                }
                state.next_repeat = Some(now + REPEAT_AFTER);
            } else if state.next_repeat.is_some_and(|at| now >= at) {
                state.last_press = Some(now);
                state.pulse_until = Some(now + PULSE);
                state.next_repeat = Some(now + REPEAT_EVERY);
            }
            if state.pulse_until.is_some_and(|until| now < until) { output |= bit; }
        }
        pad.buttons = (pad.buttons & !mask) | output;
    }
}

pub(super) fn observe_keys(keys: &[super::KeyState]) {
    let held = keys.iter().any(|key| key.virtual_key == 0x72); // F3
    if KEY_HELD.swap(held, Ordering::AcqRel) != held && held {
        OPEN.fetch_xor(true, Ordering::AcqRel);
    }
}

#[cfg(windows)]
pub(super) fn enabled() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        if std::env::var("LARP_TRAINER_TOGGLE").as_deref() != Ok("1")
            || std::env::var("LARP_NO_MODS").as_deref() == Ok("1") { return false; }
        let module = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
            windows_sys::core::w!("MenyooDX12.dll")) };
        let loaded = !module.is_null();
        eprintln!("VI Trainer: controller, F3, loaded={loaded}");
        loaded
    });
    *ON
}

#[cfg(not(windows))]
pub(super) fn enabled() -> bool { false }

#[cfg(windows)]
pub(super) fn toggle() {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    OPEN.fetch_xor(true, Ordering::AcqRel);
    let mut pid = 0;
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        if hwnd.is_null() || wm::GetWindowThreadProcessId(hwnd, &mut pid) == 0
            || pid != std::process::id() || wm::IsIconic(hwnd) != 0 { return; }
        let down = wm::PostMessageW(hwnd, wm::WM_KEYDOWN, 0x72, 0x003D_0001) != 0;
        let up = down && wm::PostMessageW(hwnd, wm::WM_KEYUP, 0x72, 0xC03D_0001u32 as isize) != 0;
        eprintln!("VI Trainer: controller, F3 toggle sent={}", down && up);
    }
}

#[cfg(not(windows))]
pub(super) fn toggle() {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn share_circle_is_edge_triggered_and_captured_until_release() {
        let mut chord = TrainerChord::default();
        let now = Instant::now();
        let mut pad = PadState { buttons: VIEW, ..Default::default() };
        assert!(!chord.poll(&mut pad, now, true));
        pad.buttons = VIEW | B;
        assert!(chord.poll(&mut pad, now + Duration::from_millis(20), true));
        assert_eq!(pad.buttons & CHORD, 0);
        pad.buttons = VIEW | B;
        assert!(!chord.poll(&mut pad, now + Duration::from_millis(40), true));
        assert_eq!(pad.buttons & CHORD, 0);
        pad.buttons = 0;
        chord.poll(&mut pad, now + Duration::from_millis(50), true);
        pad.buttons = VIEW | B;
        assert!(chord.poll(&mut pad, now + Duration::from_millis(70), true));
    }

    #[test]
    fn held_navigation_repeats_at_a_bounded_rate_and_debounces_bounce() {
        let mut chord = TrainerChord::default();
        OPEN.store(true, Ordering::Release);
        let now = Instant::now();
        let mut pad = PadState { buttons: DOWN, ..Default::default() };
        chord.filter_navigation(&mut pad, now);
        assert_ne!(pad.buttons & DOWN, 0);
        pad.buttons = DOWN;
        chord.filter_navigation(&mut pad, now + Duration::from_millis(100));
        assert_eq!(pad.buttons & DOWN, 0);
        pad.buttons = DOWN;
        chord.filter_navigation(&mut pad, now + Duration::from_millis(360));
        assert_ne!(pad.buttons & DOWN, 0);
        pad.buttons = 0;
        chord.filter_navigation(&mut pad, now + Duration::from_millis(370));
        pad.buttons = DOWN;
        chord.filter_navigation(&mut pad, now + Duration::from_millis(390));
        assert_eq!(pad.buttons & DOWN, 0);
        OPEN.store(false, Ordering::Release);
    }
}
