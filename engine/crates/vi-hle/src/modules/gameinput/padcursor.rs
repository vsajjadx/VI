//! The cursor hidden while a pad plays and the window is fullscreen.
//!
//! A pad's use (`poll`) hides the system cursor
//! over the game's window when that window covers its monitor (Alt+Enter's
//! borderless window, or a window made that size). Moving the mouse past a
//! few pixels, a mouse button or a key shows it again. Everywhere: the
//! world, the menus and the map, with bindings.ini or without.
//!
//! `VI_PAD_HIDES_CURSOR=0` turns it off.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// The mouse must move this far (pixels, either way) to show the cursor
/// again: a resting mouse's jitter stays below it.
const MOVE_PX: i32 = 3;

/// A pad was the input used last.
static PAD: AtomicBool = AtomicBool::new(false);
/// The game's window, as the last message came to it.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
/// Where the cursor stood when the pad took over.
static AT_X: AtomicI32 = AtomicI32::new(0);
static AT_Y: AtomicI32 = AtomicI32::new(0);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VI_PAD_HIDES_CURSOR").map_or(true, |v| v.trim() != "0");
        tracing::info!(on, "input: the cursor hides in fullscreen while a pad plays");
        on
    })
}

fn cursor() -> Option<POINT> {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: a plain query into a local.
    (unsafe { wm::GetCursorPos(&mut p) } != 0).then_some(p)
}

/// Whether `hwnd` covers the whole of its monitor.
fn fullscreen(hwnd: *mut std::ffi::c_void) -> bool {
    let mut window = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut monitor: MONITORINFO = unsafe { std::mem::zeroed() };
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: plain queries on a window of this process, into locals.
    unsafe {
        if wm::GetWindowRect(hwnd, &mut window) == 0
            || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0
        {
            return false;
        }
    }
    let m = monitor.rcMonitor;
    window.left <= m.left && window.top <= m.top && window.right >= m.right && window.bottom >= m.bottom
}

/// Whether the host's pads, joined, are in use: a button, a trigger past a
/// quarter or a stick past half way (a resting stick's drift stays below).
fn in_use(pad: &super::PadState) -> bool {
    pad.buttons != 0
        || pad.left_trigger > 0.25
        || pad.right_trigger > 0.25
        || [pad.left_x, pad.left_y, pad.right_x, pad.right_y].iter().any(|v| v.abs() > 0.5)
}

/// The host's pads at a poll (the poll's thread). The first use after the
/// mouse and keyboard hides the cursor at once: the window is sent the
/// message the cursor's move would send, which [`window_message`] answers.
pub(super) fn poll(pad: &super::PadState) {
    if !in_use(pad) || !on() || PAD.swap(true, Relaxed) {
        return;
    }
    if let Some(p) = cursor() {
        AT_X.store(p.x, Relaxed);
        AT_Y.store(p.y, Relaxed);
    }
    let hwnd = WINDOW.load(Relaxed) as *mut std::ffi::c_void;
    if !hwnd.is_null() {
        let lparam = (wm::HTCLIENT as isize) | ((wm::WM_MOUSEMOVE as isize) << 16);
        // SAFETY: a posted message to a window of this process.
        unsafe { wm::PostMessageW(hwnd, wm::WM_SETCURSOR, hwnd as usize, lparam) };
    }
}

fn give_back(why: &str) {
    if PAD.swap(false, Relaxed) {
        tracing::debug!("input: the cursor shows again ({why})");
    }
}

/// A message to the game's window, before anything else sees it: `Some(1)`
/// when the cursor was hidden (the message is answered).
pub(super) fn window_message(hwnd: *mut std::ffi::c_void, message: u32, lparam: isize) -> Option<isize> {
    if !on() {
        return None;
    }
    WINDOW.store(hwnd as usize, Relaxed);
    match message {
        wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN => give_back("a key"),
        wm::WM_LBUTTONDOWN | wm::WM_RBUTTONDOWN | wm::WM_MBUTTONDOWN | wm::WM_XBUTTONDOWN | wm::WM_MOUSEWHEEL => {
            give_back("a mouse button")
        }
        wm::WM_SETCURSOR if PAD.load(Relaxed) && (lparam & 0xFFFF) as u32 == wm::HTCLIENT => {
            let moved = cursor().is_some_and(|p| {
                (p.x - AT_X.load(Relaxed)).abs() >= MOVE_PX || (p.y - AT_Y.load(Relaxed)).abs() >= MOVE_PX
            });
            if moved {
                give_back("the mouse moved");
            } else if fullscreen(hwnd) {
                // SAFETY: a plain Win32 call on the window's thread.
                unsafe { wm::SetCursor(std::ptr::null_mut()) };
                return Some(1);
            }
        }
        _ => {}
    }
    None
}
