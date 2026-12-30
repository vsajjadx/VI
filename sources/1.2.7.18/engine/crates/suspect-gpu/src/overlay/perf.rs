//! The monitor's key, what generates frames, and the saved choices of the engine's first
//! performance HUD. That HUD is never drawn: the monitor is VIctory Suspect's own
//! ([`super::suspect::perf`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The panel's size: off, small or medium.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Small = 1,
    Medium = 2,
}

impl Size {
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "0" | "off" => Self::Off,
            "mini" | "small" | "compact" => Self::Small,
            "medium" | "expanded" | "detail" | "detailed" | "full" | "1" => Self::Medium,
            _ => Self::Medium,
        }
    }

    pub fn of(n: u32) -> Size {
        match n % 3 {
            1 => Size::Small,
            2 => Size::Medium,
            _ => Size::Off,
        }
    }
}

/// The size chosen; `u8::MAX` until the environment was read.
static SIZE: AtomicU8 = AtomicU8::new(u8::MAX);

/// Visual style of the corner FPS monitor: the modern `v0.7.0` pill or the
/// classic `v0.6.3` panel (with frametime graph and raw + FG FPS).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Modern = 0,
    Classic = 1,
}

impl Style {
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "classic" | "v063" | "v0.6.3" | "legacy" | "1" => Self::Classic,
            _ => Self::Modern,
        }
    }

    pub fn from_choice(choice: u8) -> Self {
        if choice == Self::Classic as u8 { Self::Classic } else { Self::Modern }
    }
}

static STYLE: AtomicU8 = AtomicU8::new(u8::MAX);
static SHADER_TOAST: AtomicU8 = AtomicU8::new(u8::MAX);

pub fn style() -> Style {
    let raw = STYLE.load(Ordering::Acquire);
    if raw != u8::MAX {
        return Style::from_choice(raw);
    }
    let start = Style::from_setting(&std::env::var("SUSPECT_PERF_OVERLAY_STYLE").unwrap_or_default());
    let _ = STYLE.compare_exchange(u8::MAX, start as u8, Ordering::AcqRel, Ordering::Acquire);
    Style::from_choice(STYLE.load(Ordering::Acquire))
}

pub fn set_style(next: Style) {
    STYLE.store(next as u8, Ordering::Release);
    super::ingame::set_hud_style(next as u8);
}

pub fn parse_shader_toast(value: Option<&str>) -> bool {
    !value.is_some_and(|v| {
        matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
    })
}

pub fn shader_toast() -> bool {
    let raw = SHADER_TOAST.load(Ordering::Acquire);
    if raw != u8::MAX {
        return raw != 0;
    }
    let start = u8::from(parse_shader_toast(std::env::var("SUSPECT_SHADER_TOAST").ok().as_deref()));
    let _ = SHADER_TOAST.compare_exchange(u8::MAX, start, Ordering::AcqRel, Ordering::Acquire);
    SHADER_TOAST.load(Ordering::Acquire) != 0
}

pub fn set_shader_toast(show: bool) {
    SHADER_TOAST.store(u8::from(show), Ordering::Release);
}

/// The size chosen, from the environment the first time.
pub fn size() -> Size {
    if SIZE.load(Ordering::Acquire) == u8::MAX {
        let start = std::env::var("SUSPECT_PERF_OVERLAY").map_or(Size::Off, |value| Size::from_setting(&value));
        let _ = SIZE.compare_exchange(u8::MAX, start as u8, Ordering::AcqRel, Ordering::Acquire);
    }
    Size::of(u32::from(SIZE.load(Ordering::Acquire)))
}

/// Keeps `size` as the one chosen (the settings menu).
pub fn set_size(size: Size) {
    if !bench() {
        SIZE.store(size as u8, Ordering::Release);
    }
}

/// The monitor's key as a virtual key: F9 unless the player chose another.
static KEY: AtomicU8 = AtomicU8::new(0x78);

pub fn ask_key(vk: u8) {
    KEY.store(vk, Ordering::Relaxed);
}

pub fn key_code() -> u8 {
    KEY.load(Ordering::Relaxed)
}

/// The monitor's key as last seen, by either of the two that look at it.
struct Seen {
    held: bool,
    released: Option<Instant>,
}

/// The title's input and [`poll_key`] both see each press, and one may tell a moment late what it
/// saw: held again this soon after its release, it is the press already counted.
const SETTLES: Duration = Duration::from_millis(30);

impl Seen {
    /// Whether a press begins.
    fn press(&mut self, held: bool, now: Instant) -> bool {
        if self.held == held || (held && self.released.is_some_and(|at| now.duration_since(at) < SETTLES)) {
            return false;
        }
        self.held = held;
        self.released = (!held).then_some(now);
        held
    }
}

static SEEN: Mutex<Seen> = Mutex::new(Seen { held: false, released: None });

/// The monitor's key seen held or not (by the title's input or by [`poll_key`]).
#[inline(never)]
pub fn key(held: bool) {
    let press = SEEN.lock().unwrap_or_else(|e| e.into_inner()).press(held, Instant::now());
    if press && !bench() && !super::ingame::bench() {
        super::suspect::monitor_key();
    }
}

pub(super) fn bench() -> bool {
    static BENCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BENCH.get_or_init(|| super::ingame::bench_mode(std::env::vars()))
}

/// The key read while the game's window has the focus, at most every [`POLL_EVERY_MS`]: the title does not
/// poll its input at every moment (at the start, while it loads), and a press then was lost. (A
/// press is held for longer than that, and the queries are system calls: not made at each present.)
fn poll_key() {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
    let last = LAST.load(Ordering::Relaxed);
    if last != 0 && now - last < POLL_EVERY_MS {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0u32;
    // SAFETY: plain queries of the foreground window and the key's state.
    let ours = unsafe {
        let window = foreground_for_legacy_poll();
        !window.is_invalid() && GetWindowThreadProcessId(window, Some(&mut pid)) != 0 && pid == std::process::id()
    };
    if ours {
        // SAFETY: as above.
        let down = |vk| unsafe { GetAsyncKeyState(vk) < 0 };
        key(down(i32::from(key_code())));
        if !bench() {
            crate::hdrshot::key_state(down(0x7A));
        }
    }
}

#[inline(never)]
fn foreground_for_legacy_poll() -> windows::Win32::Foundation::HWND {
    if bench() {
        windows::Win32::Foundation::HWND::default()
    } else {
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }
    }
}

/// The time between two readings of the key by [`poll_key`].
const POLL_EVERY_MS: u64 = 50;

/// Frame generation now: frames shown for each of the title's (0: off), its name, whether it is
/// AMD's (one added to each), and whether Streamline presents the generated frames (our presents
/// then count only the title's).
pub fn generation() -> (u32, &'static str, bool, bool) {
    if crate::xefg::presents() {
        let shown = crate::xefg::shown_each();
        return if shown > 1 { (shown, "XeSS", false, true) } else { (0, "", false, true) };
    }
    if crate::slfg::live() {
        let n = crate::slfg::shown_per_frame();
        return if n > 1 { (n, "DLSS", false, true) } else { (0, "", false, true) };
    }
    match crate::dlssfg::running() {
        Some(g) => (
            crate::dlssfg::generated_each() + 1,
            g.name(),
            matches!(g, crate::dlssfg::Generator::Fsr | crate::dlssfg::Generator::Ditto),
            false,
        ),
        None => (0, "", false, false),
    }
}

/// One of the title's frames was presented.
#[inline(never)]
pub(crate) fn frame() {
    super::suspect::perf::presents_begin();
    poll_key();
}

#[cfg(test)]
#[test]
fn a_press_seen_by_both_is_one_whichever_tells_late() {
    let at = |ms| Instant::now() + Duration::from_millis(ms);
    let mut seen = Seen { held: false, released: None };
    // The two see it held, then one sees it released and the other tells what it read just before.
    let told = [(0, true), (4, true), (90, false), (91, true), (92, false), (95, false)];
    assert_eq!(told.map(|(ms, held)| seen.press(held, at(ms))), [true, false, false, false, false, false]);
    // A quick second press.
    assert!(seen.press(true, at(140)));
    assert!(!seen.press(false, at(150)));
    // Held again at once and still held once it has settled: a press after all.
    assert!(!seen.press(true, at(160)));
    assert!(seen.press(true, at(185)));
}

#[cfg(test)]
#[test]
fn perf_style_and_shader_toast_parsers_honor_aliases_and_defaults() {
    for classic in ["classic", "CLASSIC", "v063", "v0.6.3", "legacy", "1"] {
        assert_eq!(Style::from_setting(classic), Style::Classic, "{classic:?}");
    }
    for modern in ["", "modern", "default", "0", "unknown"] {
        assert_eq!(Style::from_setting(modern), Style::Modern, "{modern:?}");
    }
    assert!(parse_shader_toast(None));
    for on in ["", "1", "true", "on", "yes"] {
        assert!(parse_shader_toast(Some(on)), "{on:?}");
    }
    for off in ["0", " 0 ", "off", "OFF", "false", "no"] {
        assert!(!parse_shader_toast(Some(off)), "{off:?}");
    }
    set_shader_toast(false);
    assert!(!shader_toast());
    set_shader_toast(true);
    assert!(shader_toast());
}
