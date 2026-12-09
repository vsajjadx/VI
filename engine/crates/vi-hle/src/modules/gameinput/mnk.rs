//! Mouse and keyboard as a pad, from `bindings.ini` (`VI_MNK_BINDINGS`,
//! the file's path; unset or a file that does not read: off). Ported from
//! Vi's `mnk.rs` (v2026.12.04.01): keys and mouse buttons press the
//! pad's buttons, triggers and left stick as the file binds them; the
//! mouse's motion is the right stick (the cursor kept at the window's
//! centre and hidden while the game window has the focus). In
//! `VI_WHEEL_MODE=weapon`, scroll opens and selects the weapon wheel until
//! a click confirms. Native mode makes each wheel notch a short press of
//! the bound `WheelUp` or `WheelDown` pseudo key.
//!
//! Keys are read from the keyboard state the poll already has, so the F10
//! menu, which takes the keys while open, takes these too; the mouse's look
//! rests while it is open.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use super::menumouse::UiMode;
use super::weapon_wheel;
use super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP,
    VIEW, X, Y,
};

/// The settings menu (F10) takes the input: the mouse rests and the cursor
/// is left free. Set by the poll (`menu_input`).
pub(super) static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// Whether `vk` names a mouse button (`Mouse1`..`Mouse5` are the virtual
/// keys 1, 2, 4, 5 and 6).
fn is_mouse_button(vk: u8) -> bool {
    matches!(vk, 1..=6)
}

/// The mouse buttons the window's message loop has seen down, a bit per
/// virtual key: a press the 8 ms poll races with is still seen, and a
/// release is the real button-up.
static LATCHED: AtomicU32 = AtomicU32::new(0);

fn physical_buttons() -> u32 {
    // SAFETY: plain Win32 queries. Mouse3 is VK_MBUTTON (4).
    [1u8, 2, 4, 5, 6]
        .into_iter()
        .filter(|vk| unsafe { GetAsyncKeyState((*vk).into()) } < 0)
        .fold(0u32, |v, vk| v | 1 << vk)
}

/// Forgets every button: the focus is gone, so no button-up is coming.
pub(crate) fn forget_buttons() {
    let latched = LATCHED.swap(0, Relaxed);
    let _ = sample_weapon_wheel(physical_buttons(), latched, false, true, input_us());
}

/// A mouse message from the window's loop. Returns whether it was a button's.
pub(crate) fn note_button(message: u32, wparam: usize) -> bool {
    let (vk, held) = match message {
        wm::WM_LBUTTONDOWN => (1u8, true),
        wm::WM_LBUTTONUP => (1u8, false),
        wm::WM_RBUTTONDOWN => (2, true),
        wm::WM_RBUTTONUP => (2, false),
        wm::WM_MBUTTONDOWN => (4, true),
        wm::WM_MBUTTONUP => (4, false),
        // The high word of `wparam`: XBUTTON1 is Mouse4, XBUTTON2 Mouse5.
        wm::WM_XBUTTONDOWN | wm::WM_XBUTTONUP => {
            let which = ((wparam >> 16) & 0xffff) as u16;
            (if which == 2 { 6 } else { 5 }, message == wm::WM_XBUTTONDOWN)
        }
        _ => return false,
    };
    if held {
        LATCHED.fetch_or(1 << vk, Relaxed);
    } else {
        LATCHED.fetch_and(!(1 << vk), Relaxed);
    }
    true
}

const BUTTONS: &[(&str, u32)] = &[
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("Menu", MENU),
    ("View", VIEW),
    ("DpadUp", UP),
    ("DpadDown", DOWN),
    ("DpadLeft", LEFT),
    ("DpadRight", RIGHT),
];
/// The triggers, the left stick's four ways and the right stick's (look,
/// beside the mouse).
const AXES: [&str; 10] =
    ["LT", "RT", "MoveLeft", "MoveRight", "MoveDown", "MoveUp", "LookLeft", "LookRight", "LookDown", "LookUp"];

/// The wheel as two pseudo virtual keys (0x0E and 0x0F are unassigned).
const WHEEL_UP: u8 = 0x0E;
const WHEEL_DOWN: u8 = 0x0F;
/// One notch, as `WM_MOUSEWHEEL` counts.
const WHEEL_DELTA: i32 = 120;
/// A notch presses its key this long, then lets go this long.
const WHEEL_PULSE_MS: u64 = 70;
const WHEEL_GAP_MS: u64 = 40;
/// Notches waiting, at most.
const WHEEL_QUEUE_MAX: usize = 16;

/// Wheel deltas as presses: each whole notch one short press, one after
/// another.
#[derive(Default)]
struct Wheel {
    /// Delta short of a whole notch.
    rest: i32,
    queue: VecDeque<u8>,
    /// The key being pressed, and until when (ms).
    now: Option<(u8, u64)>,
    /// No new press before this (ms).
    free_at: u64,
}

impl Wheel {
    /// A delta (positive: up); a turn the other way drops what was left.
    fn scroll(&mut self, delta: i32) {
        if delta != 0 && self.rest != 0 && (delta < 0) != (self.rest < 0) {
            self.rest = 0;
        }
        self.rest = self.rest.saturating_add(delta);
        let key = if self.rest > 0 { WHEEL_UP } else { WHEEL_DOWN };
        let n = (self.rest / WHEEL_DELTA).unsigned_abs() as usize;
        self.rest %= WHEEL_DELTA;
        for _ in 0..n {
            if self.queue.len() < WHEEL_QUEUE_MAX {
                self.queue.push_back(key);
            }
        }
    }

    /// The pseudo key pressed at `ms`, if any.
    fn poll(&mut self, ms: u64) -> Option<u8> {
        if let Some((key, until)) = self.now {
            if ms < until {
                return Some(key);
            }
            self.now = None;
            self.free_at = until + WHEEL_GAP_MS;
        }
        if ms >= self.free_at
            && let Some(key) = self.queue.pop_front()
        {
            self.now = Some((key, ms + WHEEL_PULSE_MS));
            return Some(key);
        }
        None
    }
}

fn wheel() -> MutexGuard<'static, Wheel> {
    static WHEEL: OnceLock<Mutex<Wheel>> = OnceLock::new();
    WHEEL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn weapon_wheel_mode() -> bool {
    static WEAPON: OnceLock<bool> = OnceLock::new();
    *WEAPON.get_or_init(|| {
        std::env::var("VI_WHEEL_MODE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("weapon"))
    })
}

fn capture_disabled() -> bool {
    static NEVER: OnceLock<bool> = OnceLock::new();
    *NEVER.get_or_init(|| std::env::var("VI_MOUSE_CAPTURE").is_ok_and(|v| v == "0"))
}

fn input_us() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}

fn weapon_input() -> MutexGuard<'static, weapon_wheel::Input> {
    static INPUT: OnceLock<Mutex<weapon_wheel::Input>> = OnceLock::new();
    INPUT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// The native camera reads only this flag, never the wheel's mutex. The
// game's HUD flag arrives after LB's opening delay, so it cannot cover
// the whole gesture on its own.
static WEAPON_WHEEL_OPEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn weapon_wheel_open() -> bool {
    WEAPON_WHEEL_OPEN.load(std::sync::atomic::Ordering::Acquire)
}

fn sample_weapon_wheel(
    physical: u32,
    latched: u32,
    allowed: bool,
    cancel: bool,
    now: u64,
) -> (u32, Option<PadState>) {
    if !weapon_wheel_mode() {
        return (physical | latched, None);
    }
    let mut input = weapon_input();
    let before = input.is_open();
    let result = input.sample(physical, latched, allowed, cancel, now);
    let open = input.is_open();
    if before != open {
        // Keep the camera blocked while clearing both raw counts and the
        // blended-camera latch, including the frame that closes the wheel.
        WEAPON_WHEEL_OPEN.store(true, std::sync::atomic::Ordering::Release);
        crate::mouselook::clear_motion();
        tracing::info!(open, "Vi mouse weapon wheel changed");
    }
    WEAPON_WHEEL_OPEN.store(open, std::sync::atomic::Ordering::Release);
    result
}

/// A `WM_MOUSEWHEEL` delta from the window procedure: counted while mouse
/// and keyboard is on, the window has the focus and F10 is closed.
pub(crate) fn wheel_scroll(hwnd: HWND, delta: i32) {
    if delta == 0 {
        return;
    }
    if MENU_OPEN.load(Relaxed) {
        CAPTURE_WHEEL.store(u32::from(if delta > 0 { WHEEL_UP } else { WHEEL_DOWN }), Relaxed);
        return;
    }
    if enabled() && unsafe { wm::GetForegroundWindow() } == hwnd {
        let delta = if std::env::var("VI_WHEEL_SCROLL_INVERT").as_deref() == Ok("1") {
            delta.saturating_neg()
        } else {
            delta
        };
        if weapon_wheel_mode() {
            if !vi_gpu::cursor_free()
                && !capture_disabled()
                && !vi_gpu::pipeline::holding_input()
                && !vi_gpu::vi_window::gate_active()
            {
                weapon_input().scroll(delta);
            }
        } else {
            wheel().scroll(delta);
        }
    }
}

/// The native look's settings (`crate::mouselook`): `NativeAim` (1, or 0
/// for the right stick only), `AimSensitivity` (radians per mouse count,
/// unset: 0.0015), `InvertY` (0 or 1) and `MenuMouse` (1, or 0 for the
/// pad's way on menus and the map).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AimSettings {
    pub native: bool,
    pub sensitivity: Option<f32>,
    pub invert_y: bool,
    pub menus: bool,
}

impl Default for AimSettings {
    fn default() -> Self {
        Self { native: true, sensitivity: None, invert_y: false, menus: true }
    }
}

/// The native look's settings; `None` while mouse and keyboard is off.
pub(crate) fn aim_settings() -> Option<AimSettings> {
    config().map(|b| b.aim)
}

fn flag(input: &str) -> Option<bool> {
    match input.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

struct Bindings {
    buttons: Vec<(u8, u32)>,
    axes: [Vec<u8>; 10],
    sensitivity: f32,
    /// Keys that sprint: the left stick clicked as the player starts moving with one held.
    sprint: Vec<u8>,
    sprint_mode: SprintMode,
    aim: AimSettings,
}

/// Every named key, by the name `bindings.ini` uses (the first of a code is the one written).
const NAMES: &[(&str, u8)] = &[
    ("Mouse1", 1), ("Mouse2", 2), ("Mouse3", 4), ("Mouse4", 5), ("Mouse5", 6),
    ("WheelUp", WHEEL_UP), ("WheelDown", WHEEL_DOWN),
    ("Backspace", 0x08), ("Tab", 0x09), ("Enter", 0x0D), ("Shift", 0x10), ("Ctrl", 0x11), ("Alt", 0x12),
    ("CapsLock", 0x14), ("Esc", 0x1B), ("Space", 0x20), ("PageUp", 0x21), ("PageDown", 0x22), ("End", 0x23),
    ("Home", 0x24), ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28), ("Insert", 0x2D), ("Delete", 0x2E),
    ("Numpad0", 0x60), ("Numpad1", 0x61), ("Numpad2", 0x62), ("Numpad3", 0x63), ("Numpad4", 0x64), ("Numpad5", 0x65),
    ("Numpad6", 0x66), ("Numpad7", 0x67), ("Numpad8", 0x68), ("Numpad9", 0x69), ("Multiply", 0x6A), ("Add", 0x6B),
    ("Subtract", 0x6D), ("Decimal", 0x6E), ("Divide", 0x6F),
    ("F1", 0x70), ("F2", 0x71), ("F3", 0x72), ("F4", 0x73), ("F5", 0x74), ("F6", 0x75), ("F7", 0x76), ("F8", 0x77),
    ("F9", 0x78), ("F10", 0x79), ("F11", 0x7A), ("F12", 0x7B),
    ("LShift", 0xA0), ("RShift", 0xA1), ("LCtrl", 0xA2), ("RCtrl", 0xA3), ("LAlt", 0xA4), ("RAlt", 0xA5),
    ("Semicolon", 0xBA), ("Equals", 0xBB), ("Comma", 0xBC), ("Minus", 0xBD), ("Period", 0xBE), ("Slash", 0xBF),
    ("Tilde", 0xC0), ("LBracket", 0xDB), ("Backslash", 0xDC), ("RBracket", 0xDD), ("Quote", 0xDE),
];

fn key(name: &str) -> Option<u8> {
    let name = name.trim();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0].to_ascii_uppercase());
    }
    if let Some(hex) = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16).ok().filter(|v| *v > 0 && *v < 255);
    }
    NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, vk)| vk)
}

pub(crate) fn key_name(vk: u8) -> String {
    if vk.is_ascii_digit() || vk.is_ascii_uppercase() {
        return char::from(vk).to_string();
    }
    NAMES.iter().find(|(_, v)| *v == vk).map_or_else(|| format!("0x{vk:02X}"), |(n, _)| (*n).to_owned())
}

fn parse(file: &str) -> Bindings {
    let mut b = Bindings { buttons: Vec::new(), axes: Default::default(), sensitivity: 0.045, sprint: Vec::new(), sprint_mode: SprintMode::default(), aim: AimSettings::default() };
    for (i, line) in file.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if parse_line(&mut b, line).is_none() {
            tracing::warn!("mouse and keyboard: bindings.ini line {} not understood, skipped: {line}", i + 1);
        }
    }
    default_look_keys(&mut b);
    b
}

/// One line into `b`; `None` if it is not understood.
fn parse_line(b: &mut Bindings, line: &str) -> Option<()> {
        let (out, input) = line.split_once('=')?;
    let out = out.trim();
        if out.eq_ignore_ascii_case("Sensitivity") {
            b.sensitivity =
                input.trim().parse::<f32>().ok().filter(|s| s.is_finite() && *s > 0.0)?;
            return Some(());
        }
        if out.eq_ignore_ascii_case("AimSensitivity") {
            b.aim.sensitivity = Some(
                input.trim().parse::<f32>().ok().filter(|s| s.is_finite() && *s > 0.0)?,
            );
            return Some(());
        }
        if out.eq_ignore_ascii_case("NativeAim") {
            b.aim.native = flag(input)?;
            return Some(());
        }
        if out.eq_ignore_ascii_case("MenuMouse") {
            b.aim.menus = flag(input)?;
            return Some(());
        }
        if out.eq_ignore_ascii_case("SprintMode") {
            b.sprint_mode = SprintMode::parse(input)?;
            return Some(());
        }
        if out.eq_ignore_ascii_case("InvertY") {
            b.aim.invert_y = flag(input)?;
            return Some(());
        }
        let keys = input.split(',').map(key).collect::<Option<Vec<_>>>()?;
        if out.eq_ignore_ascii_case("Sprint") {
            b.sprint.extend(keys);
        } else if let Some((_, bit)) = BUTTONS.iter().find(|(name, _)| name.eq_ignore_ascii_case(out)) {
            b.buttons.extend(keys.into_iter().map(|k| (k, *bit)));
        } else {
            let index = AXES.iter().position(|s| s.eq_ignore_ascii_case(out))?;
            b.axes[index].extend(keys);
        }
    Some(())
}

/// The right stick on I J K L where the file gives it no key (minigames such as unhooking a
/// trailer need it, and the mouse is the camera's there), unless that key is already used.
fn default_look_keys(b: &mut Bindings) {
    for (axis, vk) in [(6, b'J'), (7, b'L'), (8, b'K'), (9, b'I')] {
        let used = b.axes.iter().any(|a| a.contains(&vk)) || b.sprint.contains(&vk) || b.buttons.iter().any(|&(k, _)| k == vk);
        if b.axes[axis].is_empty() && !used {
            b.axes[axis].push(vk);
        }
    }
}


/// The bindings, read once (`VI_MNK_BINDINGS`); `None`: off.
/// Vi (from Vi): the keys bound to each gamepad control, first choice first, for the
/// keyboard prompts (`vi_game::prompts::use_bound_keys`); `None` while mouse and keyboard is off.
pub fn prompt_keys() -> Option<Vec<(vi_core::pad::PadControl, Vec<u8>)>> {
    use vi_core::pad::PadControl;
    let b = config()?;
    const BUTTON_CONTROLS: [(u32, PadControl); 14] = [
        (A, PadControl::A),
        (B, PadControl::B),
        (X, PadControl::X),
        (Y, PadControl::Y),
        (LEFT_SHOULDER, PadControl::LeftShoulder),
        (RIGHT_SHOULDER, PadControl::RightShoulder),
        (LEFT_STICK, PadControl::LeftStick),
        (RIGHT_STICK, PadControl::RightStick),
        (MENU, PadControl::Menu),
        (VIEW, PadControl::View),
        (UP, PadControl::Up),
        (DOWN, PadControl::Down),
        (LEFT, PadControl::Left),
        (RIGHT, PadControl::Right),
    ];
    // In `AXES`' order.
    const AXIS_CONTROLS: [PadControl; 10] = [
        PadControl::LeftTrigger,
        PadControl::RightTrigger,
        PadControl::LeftStickLeft,
        PadControl::LeftStickRight,
        PadControl::LeftStickDown,
        PadControl::LeftStickUp,
        PadControl::RightStickLeft,
        PadControl::RightStickRight,
        PadControl::RightStickDown,
        PadControl::RightStickUp,
    ];
    let buttons = BUTTON_CONTROLS.iter().map(|&(bit, control)| {
        let keys = b.buttons.iter().filter(|&&(_, on)| on == bit).map(|&(key, _)| key);
        (control, keys.collect::<Vec<u8>>())
    });
    let axes = AXIS_CONTROLS.iter().zip(&b.axes).map(|(&control, keys)| (control, keys.clone()));
    Some(buttons.chain(axes).collect())
}

static CONFIG: std::sync::RwLock<Option<&'static Bindings>> = std::sync::RwLock::new(None);

fn config() -> Option<&'static Bindings> {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(reload);
    *CONFIG.read().unwrap_or_else(|e| e.into_inner())
}

/// Reads `bindings.ini` (again, after the F10 menu changed it). The set replaced is kept: a few
/// hundred bytes a change, and a poll may still be reading it.
fn reload() {
    let Some(file) = file() else { return };
    match std::fs::read_to_string(&file) {
        Ok(text) => {
            let b = parse(&text);
            tracing::info!(
                file = %file.display(),
                buttons = b.buttons.len(),
                sensitivity = b.sensitivity,
                sprint = ?b.sprint_mode,
                "mouse and keyboard: on, as bindings.ini binds them"
            );
            *CONFIG.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::leak(Box::new(b)));
        }
        Err(e) => tracing::warn!("mouse and keyboard: off, bindings.ini does not read: {e}"),
    }
}

/// The bindings file, if mouse and keyboard is on.
pub(crate) fn file() -> Option<std::path::PathBuf> {
    std::env::var_os("VI_MNK_BINDINGS").map(Into::into)
}

/// What the F10 menu lists: the name in the file and in the menu.
pub(crate) const ACTIONS: &[(&str, &str)] = &[
    ("MoveUp", "Move forward"), ("MoveDown", "Move back"), ("MoveLeft", "Move left"), ("MoveRight", "Move right"),
    ("LookUp", "Right stick up"), ("LookDown", "Right stick down"), ("LookLeft", "Right stick left"),
    ("LookRight", "Right stick right"), ("Sprint", "Sprint"), ("RT", "RT  (shoot, accelerate)"),
    ("LT", "LT  (aim, brake)"), ("A", "A button"), ("B", "B button"), ("X", "X button"), ("Y", "Y button"),
    ("LB", "LB  (weapon wheel)"), ("RB", "RB"), ("LS", "Left stick click"), ("RS", "Right stick click"),
    ("DpadUp", "D-pad up"), ("DpadDown", "D-pad down"), ("DpadLeft", "D-pad left"), ("DpadRight", "D-pad right"),
    ("View", "View button"), ("Menu", "Menu button"),
];

/// The keys bound to the action named `name` now.
pub(crate) fn bound(name: &str) -> Vec<u8> {
    let Some(b) = config() else { return Vec::new() };
    if name.eq_ignore_ascii_case("Sprint") {
        return b.sprint.clone();
    }
    if let Some((_, bit)) = BUTTONS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return b.buttons.iter().filter(|&&(_, on)| on == *bit).map(|&(k, _)| k).collect();
    }
    AXES.iter().position(|n| n.eq_ignore_ascii_case(name)).map_or_else(Vec::new, |i| b.axes[i].clone())
}

/// `text` with the lines of action `name` replaced by one binding `keys` (none: the action is
/// removed); comments and the other lines stay.
fn rebound(text: &str, name: &str, keys: &[u8]) -> String {
    let new = (!keys.is_empty())
        .then(|| format!("{name} = {}", keys.iter().map(|&k| key_name(k)).collect::<Vec<_>>().join(", ")));
    let mut out: Vec<String> = Vec::new();
    let mut placed = false;
    for line in text.lines() {
        let code = line.split('#').next().unwrap_or("");
        if code.split_once('=').is_some_and(|(n, _)| n.trim().eq_ignore_ascii_case(name)) {
            if !placed {
                out.extend(new.clone());
                placed = true;
            }
        } else {
            out.push(line.to_owned());
        }
    }
    if !placed {
        out.extend(new);
    }
    out.join("\r\n") + "\r\n"
}

/// Writes a new binding to the file and takes it into use.
pub(crate) fn rebind(name: &str, keys: &[u8]) -> std::io::Result<()> {
    let file = file().ok_or_else(|| std::io::Error::other("mouse and keyboard is off"))?;
    let text = std::fs::read_to_string(&file)?;
    std::fs::write(&file, rebound(&text, name, keys))?;
    reload();
    Ok(())
}

/// The file as shipped.
const DEFAULT_FILE: &str = include_str!("default-bindings.ini");

pub(crate) fn reset_bindings() -> std::io::Result<()> {
    let file = file().ok_or_else(|| std::io::Error::other("mouse and keyboard is off"))?;
    std::fs::write(&file, DEFAULT_FILE)?;
    reload();
    Ok(())
}

/// The keys and mouse buttons down now, for the menu's key capture: `keys` as the poll has them,
/// Shift, Ctrl and Alt by their side-less codes, and a wheel notch seen since the last call.
pub(super) fn down_now(keys: &[KeyState]) -> Vec<u8> {
    let mut down: Vec<u8> = keys
        .iter()
        .map(|k| match k.virtual_key {
            0xA0 | 0xA1 => 0x10,
            0xA2 | 0xA3 => 0x11,
            0xA4 | 0xA5 => 0x12,
            v => v,
        })
        .collect();
    // SAFETY: plain Win32 queries.
    down.extend([1u8, 2, 4, 5, 6].into_iter().filter(|&vk| unsafe { GetAsyncKeyState(vk.into()) } < 0));
    let notch = CAPTURE_WHEEL.swap(0, Relaxed);
    if notch != 0 {
        down.push(notch as u8);
    }
    down
}

/// The left button just pressed on the F10 menu's header button (the cursor is free while the
/// menu is open).
pub(super) fn clicked_menu_button() -> Option<vi_gpu::overlay::MenuHit> {
    static WAS_DOWN: AtomicBool = AtomicBool::new(false);
    // SAFETY: plain Win32 queries.
    let down = unsafe { GetAsyncKeyState(1) } < 0;
    if !MENU_OPEN.load(Relaxed) || WAS_DOWN.swap(down, Relaxed) || !down {
        return None;
    }
    let mut at = POINT { x: 0, y: 0 };
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut pid = 0;
    // SAFETY: plain Win32 queries on the foreground window, checked to be ours.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        wm::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != std::process::id()
            || wm::GetCursorPos(&mut at) == 0
            || windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut at) == 0
            || wm::GetClientRect(hwnd, &mut client) == 0
        {
            return None;
        }
    }
    vi_gpu::overlay::vi_menu_hit(at.x,at.y,(client.right,client.bottom)).or_else(||vi_gpu::overlay::on_header_button(at.x,at.y,(client.right,client.bottom)).then_some(vi_gpu::overlay::MenuHit::Restart))
}

/// A wheel notch while the F10 menu is open: kept for the key capture.
static CAPTURE_WHEEL: AtomicU32 = AtomicU32::new(0);

pub(crate) fn enabled() -> bool {
    config().is_some()
}

/// The cursor is hidden: mouse and keyboard on, F10 closed, the cursor held
/// at the window's centre for the look.
pub(crate) fn hides_cursor() -> bool {
    enabled() && !MENU_OPEN.load(Relaxed) && !vi_gpu::cursor_free() && (crate::mouselook::captured() || mouse().centered)
}

#[derive(Default)]
struct Mouse {
    window: usize,
    velocity: [f32; 2],
    stick: [f32; 2],
    last: Option<Instant>,
    last_motion: Option<Instant>,
    centered: bool,
}

fn mouse() -> MutexGuard<'static, Mouse> {
    static STATE: OnceLock<Mutex<Mouse>> = OnceLock::new();
    STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The cursor's displacement from the client area's centre, and the cursor
/// put back there; `None` without the focus, or with the cursor outside
/// the client area before the look has it.
fn recenter(hwnd: HWND, centered: bool) -> Option<[i32; 2]> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: plain Win32 queries on a window of this process.
    unsafe {
        if wm::GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let mut top_left = POINT { x: 0, y: 0 };
        let mut bottom_right = POINT { x: rect.right, y: rect.bottom };
        if windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut top_left) == 0
            || windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut bottom_right) == 0
            || wm::GetCursorPos(&mut cursor) == 0
            || wm::GetForegroundWindow() != hwnd
        {
            return None;
        }
        // Not pulled from the title bar or outside before the look has it.
        if !centered
            && (cursor.x < top_left.x || cursor.x >= bottom_right.x || cursor.y < top_left.y || cursor.y >= bottom_right.y)
        {
            return None;
        }
        let center = POINT {
            x: top_left.x + (bottom_right.x - top_left.x) / 2,
            y: top_left.y + (bottom_right.y - top_left.y) / 2,
        };
        let delta = [cursor.x - center.x, cursor.y - center.y];
        if delta != [0, 0] && wm::SetCursorPos(center.x, center.y) == 0 {
            return None;
        }
        Some(delta)
    }
}

impl Mouse {
    fn update_look(&mut self, delta: [i32; 2], now: Instant, elapsed: Duration, sensitivity: f32) {
        if delta != [0, 0] {
            self.last_motion = Some(now);
        }
        if self.last_motion.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(40)) {
            self.velocity = [0.0; 2];
            self.stick = [0.0; 2];
            return;
        }
        let seconds = elapsed.as_secs_f32().max(0.001);
        let weight = 1.0 - (-seconds / 0.020).exp();
        // Velocity filtered before it is limited: clamping bursts first
        // loses motion at low frame rates.
        for (v, d) in self.velocity.iter_mut().zip([delta[0] as f32, -(delta[1] as f32)]) {
            let target = d * sensitivity * 0.008 / seconds;
            *v += weight * (target - *v);
        }
        let length = self.velocity[0].hypot(self.velocity[1]);
        if length <= 0.001 {
            self.stick = [0.0; 2];
        } else {
            // Small movements past the controller's dead zone, direction kept.
            let gain = (0.24 + 0.76 * length.min(1.0)) / length;
            self.stick = self.velocity.map(|v| v * gain);
        }
    }
}

/// The pad mouse and keyboard make now, `keys` the keyboard's held keys as
/// the poll has them; `None` while off. Current controller activity cancels
/// the scroll gesture without changing the ordinary mouse/key bindings.
pub(super) fn sample(keys: &[KeyState], controller_active: bool) -> Option<PadState> {
    let b = config()?;
    let mut m = mouse();
    let physical = physical_buttons();
    // SAFETY: plain Win32 queries.
    let hwnd = unsafe { wm::GetForegroundWindow() };
    let mut pid = 0;
    unsafe { wm::GetWindowThreadProcessId(hwnd, &mut pid) };
    if MENU_OPEN.load(Relaxed) || hwnd.is_null() || pid != std::process::id() {
        crate::mouselook::set_captured(hwnd, false);
        let _ = sample_weapon_wheel(physical, LATCHED.load(Relaxed), false, true, input_us());
        *m = Mouse::default();
        *wheel() = Wheel::default();
        return Some(PadState::default());
    }
    if m.window != hwnd as usize {
        *m = Mouse { window: hwnd as usize, ..Default::default() };
    }
    // Vi: F2 freed the pointer: the mouse is not the game's at all.
    let free = vi_gpu::cursor_free();
    if free {
        crate::mouselook::set_captured(hwnd, false);
        *m = Mouse { window: hwnd as usize, ..Default::default() };
        *wheel() = Wheel::default();
    }
    // The title's look takes the mouse 1:1 in the world; on its menus the
    // cursor is free, and on the weapon wheel the mouse is the stick.
    let native = !free && crate::mouselook::installed() && crate::mouselook::menu_or_paused().is_none();
    crate::mouselook::set_captured(hwnd, native);
    let native = native && !crate::mouselook::radial_wheel_active();
    let now = Instant::now();
    let elapsed = m.last.map_or(Duration::from_millis(8), |last| now.duration_since(last));
    let wheel_was_open = weapon_wheel_open();
    if wheel_was_open && !free {
        // The scroll gesture supplies the right stick. Keep the fallback
        // cursor centred, but never turn its motion into a selection.
        if !crate::mouselook::installed() {
            m.centered = recenter(hwnd, m.centered).is_some();
        }
        m.velocity = [0.0; 2];
        m.stick = [0.0; 2];
        m.last_motion = None;
        m.last = Some(now);
    } else if native {
        m.velocity = [0.0; 2];
        m.stick = [0.0; 2];
        m.centered = false;
        m.last = Some(now);
    } else if crate::mouselook::installed() && !crate::mouselook::captured() {
        // A menu: the cursor is the title's and the player's, not the look's.
        *m = Mouse { window: hwnd as usize, ..Default::default() };
    } else if elapsed >= Duration::from_millis(8) {
        let displacement = recenter(hwnd, m.centered);
        let delta = if m.centered { displacement.unwrap_or_default() } else { [0, 0] };
        m.centered = displacement.is_some();
        m.update_look(delta, now, elapsed, b.sensitivity);
        m.last = Some(now);
    }
    // On the title's menus and map the mouse is theirs (`menumouse`): its
    // buttons and wheel are not the bindings'. Back in the world, a button
    // still held from a menu's click does nothing until let go.
    let ui = crate::mouselook::ui_mode();
    let was_ui = UI_WAS_ON.swap(ui != UiMode::None, Relaxed);
    if ui != UiMode::None && !was_ui {
        forget_buttons();
        *wheel() = Wheel::default();
    } else if ui == UiMode::None && was_ui {
        SWALLOWED.store(physical, Relaxed);
        forget_buttons();
    }
    let swallowed = SWALLOWED.fetch_and(physical, Relaxed) & physical;
    let ui_pad = super::menumouse::pad(ui, physical);
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = now.duration_since(*START.get_or_init(|| now)).as_millis() as u64;
    let latched = LATCHED.load(Relaxed);
    let cancel = manual_wheel_cancel(b, keys, physical | latched);
    let wheel_allowed = !free
        && !controller_active
        && !capture_disabled()
        && ui == UiMode::None
        && !vi_gpu::pipeline::holding_input()
        && !vi_gpu::vi_window::gate_active()
        && (crate::mouselook::captured() || (!crate::mouselook::installed() && m.centered));
    let (buttons, wheel_pad) = sample_weapon_wheel(physical, latched, wheel_allowed, cancel, input_us());
    if wheel_was_open || weapon_wheel_open() {
        m.velocity = [0.0; 2];
        m.stick = [0.0; 2];
        m.last_motion = None;
    }
    let wheel_key = if weapon_wheel_mode() { None } else { wheel().poll(ms) };
    let held = |vk: u8| match vk {
        _ if ui != UiMode::None && (is_mouse_button(vk) || vk == WHEEL_UP || vk == WHEEL_DOWN) => false,
        WHEEL_UP | WHEEL_DOWN => wheel_key == Some(vk),
        _ if is_mouse_button(vk) => swallowed & (1 << vk) == 0 && buttons & (1 << vk) != 0,
        _ => key_held(keys, vk),
    };
    let axes = b.axes.each_ref().map(|keys| u8::from(keys.iter().copied().any(held)) as f32);
    let moving = axes[2..6].iter().any(|a| *a != 0.0);
    let sprint_wanted = ui == UiMode::None && moving && b.sprint.iter().copied().any(held);
    let sprint_buttons = lock_sprint().step(sprint_wanted, now, b.sprint_mode);
    let mut pad = PadState {
        buttons: b.buttons.iter().filter(|(vk, _)| held(*vk)).fold(ui_pad.buttons, |v, (_, bit)| v | bit)
            | sprint_buttons,
        left_trigger: axes[0].max(ui_pad.left_trigger),
        right_trigger: axes[1].max(ui_pad.right_trigger),
        left_x: axes[3] - axes[2],
        left_y: axes[5] - axes[4],
        // The look keys over the mouse while one is held.
        right_x: if axes[7] - axes[6] != 0.0 { axes[7] - axes[6] } else { m.stick[0] },
        right_y: if axes[9] - axes[8] != 0.0 { axes[9] - axes[8] } else { m.stick[1] },
    };
    weapon_wheel::apply(&mut pad, wheel_pad);
    Some(pad)
}

/// A real LB or pause binding takes over from the scroll gesture. The
/// wheel pseudo keys must not cancel the gesture they just opened.
fn manual_wheel_cancel(b: &Bindings, keys: &[KeyState], buttons: u32) -> bool {
    key_held(keys, 0x1B)
        || b.buttons.iter().any(|&(vk, bit)| {
            matches!(bit, LEFT_SHOULDER | MENU)
                && !matches!(vk, WHEEL_UP | WHEEL_DOWN)
                && if is_mouse_button(vk) { buttons & (1 << vk) != 0 } else { key_held(keys, vk) }
        })
}

/// Whether `vk` is held in `keys`. The poll reports Shift, Ctrl and Alt by
/// side only (`0xA0`..=`0xA5`, as devices do), so their generic keys
/// (`0x10`..=`0x12`, the names Shift, Ctrl and Alt) are either side's.
fn key_held(keys: &[KeyState], vk: u8) -> bool {
    let sides = match vk {
        0x10 => [0xA0, 0xA1],
        0x11 => [0xA2, 0xA3],
        0x12 => [0xA4, 0xA5],
        _ => [vk, vk],
    };
    keys.iter().any(|k| sides.contains(&k.virtual_key))
}

/// A sprint click starts this long after the player starts moving (the
/// stick already pushed when the game sees it in), and holds this long.
const SPRINT_DELAY: Duration = Duration::from_millis(60);
const SPRINT_CLICK: Duration = Duration::from_millis(120);
/// `tap`: A pressed this long, then let go this long, over and over.
const SPRINT_TAP_ON: Duration = Duration::from_millis(70);
const SPRINT_TAP_OFF: Duration = Duration::from_millis(90);

/// How the pad sprints (`SprintMode` in bindings.ini).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SprintMode {
    /// The left stick clicked once as the player starts moving.
    #[default]
    Click,
    /// The left stick held in while moving.
    HoldLs,
    /// A tapped over and over while moving (GTA V's way).
    TapA,
    /// A held while moving.
    HoldA,
}

impl SprintMode {
    fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "click" => Self::Click,
            "hold" | "holdls" => Self::HoldLs,
            "tap" | "tapa" => Self::TapA,
            "holda" => Self::HoldA,
            _ => return None,
        })
    }
}

/// Sprint as the pad does it, while the player moves with a sprint key held
/// (never standing still, where the stick's click is another action).
#[derive(Default)]
struct Sprint {
    /// Since when sprint has been wanted.
    since: Option<Instant>,
}

impl Sprint {
    /// The pad buttons sprint presses now.
    fn step(&mut self, wanted: bool, now: Instant, mode: SprintMode) -> u32 {
        if !wanted {
            self.since = None;
            return 0;
        }
        let since = *self.since.get_or_insert(now);
        let t = now.duration_since(since);
        match mode {
            SprintMode::Click => {
                if t >= SPRINT_DELAY && t < SPRINT_DELAY + SPRINT_CLICK {
                    LEFT_STICK
                } else {
                    0
                }
            }
            SprintMode::HoldLs => LEFT_STICK,
            SprintMode::HoldA => A,
            SprintMode::TapA => {
                let period = (SPRINT_TAP_ON + SPRINT_TAP_OFF).as_micros();
                if t.as_micros() % period < SPRINT_TAP_ON.as_micros() { A } else { 0 }
            }
        }
    }
}

fn lock_sprint() -> MutexGuard<'static, Sprint> {
    static SPRINT: OnceLock<Mutex<Sprint>> = OnceLock::new();
    SPRINT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The mouse was the menus' at the last poll.
static UI_WAS_ON: AtomicBool = AtomicBool::new(false);
/// Mouse buttons held since a menu let the mouse go: ignored until let go.
static SWALLOWED: AtomicU32 = AtomicU32::new(0);

/// The windows' message handler (`vi_gpu::on_window_input`): mouse
/// buttons and the wheel noted, the buttons forgotten with the focus, and
/// the cursor hidden over the client area while the look holds it. Every
/// message but a hidden cursor's goes on to the window as before.
pub(crate) fn window_message(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    // A pad in use and the window fullscreen: no cursor (`padcursor`). Not while the F10 menu is open.
    if !MENU_OPEN.load(Relaxed) {
        if let Some(answer) = super::padcursor::window_message(hwnd, message, lparam) {
            return Some(answer);
        }
    }
    // The F10 menu has a button to click: the arrow shows over it, mouse and keyboard on or off.
    if MENU_OPEN.load(Relaxed) && message == wm::WM_SETCURSOR && (lparam & 0xFFFF) as u32 == wm::HTCLIENT {
        // SAFETY: plain Win32 calls on the window's thread; a system cursor.
        unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
        return Some(1);
    }
    if !enabled() {
        return None;
    }
    crate::mouselook::window_message(hwnd, message, lparam);
    // The title's menus and map: the cursor shows and is theirs.
    let ui = crate::mouselook::ui_mode();
    if ui != UiMode::None {
        match message {
            wm::WM_SETCURSOR if (lparam & 0xFFFF) as u32 == wm::HTCLIENT => {
                // SAFETY: plain Win32 calls on the window's thread; a system cursor.
                unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
                return Some(1);
            }
            wm::WM_KILLFOCUS => forget_buttons(),
            _ => {
                super::menumouse::window_message(ui, hwnd, message, wparam, lparam);
            }
        }
        return None;
    }
    match message {
        wm::WM_MOUSEWHEEL => wheel_scroll(hwnd, i32::from((wparam >> 16) as u16 as i16)),
        wm::WM_KILLFOCUS => forget_buttons(),
        wm::WM_SETCURSOR if (lparam & 0xFFFF) as u32 == wm::HTCLIENT && hides_cursor() => {
            // SAFETY: a plain Win32 call on the window's thread.
            unsafe { wm::SetCursor(std::ptr::null_mut()) };
            return Some(1);
        }
        _ => {
            note_button(message, wparam);
        }
    }
    None
}

#[cfg(test)]
mod bind_tests {
    use super::*;

    #[test]
    fn manual_wheel_cancel_honors_real_bindings_and_ignores_scroll_keys() {
        let b = parse("LB=Tab,C,WheelUp,WheelDown\nMenu=Esc\n");
        assert!(!manual_wheel_cancel(&b, &[], 0));
        for vk in [0x09, b'C', 0x1B] {
            let keys = [KeyState { virtual_key: vk, ..KeyState::default() }];
            assert!(manual_wheel_cancel(&b, &keys, 0));
        }
        for vk in [WHEEL_UP, WHEEL_DOWN] {
            let keys = [KeyState { virtual_key: vk, ..KeyState::default() }];
            assert!(!manual_wheel_cancel(&b, &keys, 0));
        }
        let mouse_lb = parse("LB=Mouse4\n");
        assert!(manual_wheel_cancel(&mouse_lb, &[], 1 << 5));
        assert!(!manual_wheel_cancel(&mouse_lb, &[], 1 << 1));
    }

    #[test]
    fn a_bad_line_is_skipped_and_the_rest_bound() {
        let b = parse("MoveUp = W\nX = NoSuchKey\nnonsense\nY = F5, [bad\nA = Enter\n");
        assert_eq!(b.axes[5], vec![b'W']);
        assert_eq!(b.buttons, vec![(0x0D, A)]);
    }

    #[test]
    fn the_right_stick_gets_i_j_k_l_unless_used() {
        let b = parse("X = J\n");
        assert_eq!(b.axes[6], Vec::<u8>::new());
        assert_eq!((b.axes[7].clone(), b.axes[9].clone()), (vec![b'L'], vec![b'I']));
    }

    #[test]
    fn every_name_reads_back() {
        for vk in 1..=254u8 {
            assert_eq!(key(&key_name(vk)), Some(vk), "{}", key_name(vk));
        }
    }

    #[test]
    fn rebinding_replaces_an_actions_lines_and_keeps_comments() {
        let t = rebound("# top\nB = R\nX = Space\nB = Backspace\n", "B", &[b'G']);
        assert_eq!(t, "# top\r\nB = G\r\nX = Space\r\n");
        assert_eq!(rebound(&t, "B", &[]), "# top\r\nX = Space\r\n");
        assert!(rebound(&t, "RB", &[0x10]).ends_with("RB = Shift\r\n"));
    }

    #[test]
    fn the_shipped_file_binds_every_action() {
        let b = parse(DEFAULT_FILE);
        assert!(b.axes[6..].iter().all(|a| !a.is_empty()));
        for (name, _) in ACTIONS {
            let in_file = DEFAULT_FILE.lines().any(|l| l.split_once('=').is_some_and(|(n, _)| n.trim() == *name));
            assert!(in_file, "{name}");
        }
    }
}
