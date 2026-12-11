//! Hides the local title during managed startup. The launcher owns the visible progress window.
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

type Hwnd = *mut c_void;
const DWMWA_CLOAK: u32 = 13;
const GA_ROOT: u32 = 2;
const SW_SHOWNOACTIVATE: i32 = 4;
const ACK_CONTENTS: &[u8] = b"VI_UI_HIDDEN_V1";

enum Mode {
    PrepareOnly,
    Play(PathBuf),
}

static MODE: OnceLock<Mode> = OnceLock::new();
static ACTIVE: AtomicBool = AtomicBool::new(false);
static HANDED_OFF: AtomicBool = AtomicBool::new(false);
static PRESENTATION: AtomicUsize = AtomicUsize::new(0);
static PRESENTED: AtomicBool = AtomicBool::new(false);
static CLOAKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attribute: u32, value: *const c_void, size: u32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAncestor(hwnd: Hwnd, flags: u32) -> Hwnd;
    fn GetWindowThreadProcessId(hwnd: Hwnd, process: *mut u32) -> u32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, command: i32) -> i32;
}

pub(crate) fn arm() -> Result<(), String> {
    let mode = if std::env::var_os("LARP_PREPARE_ONLY").is_some_and(|value| value == "1") {
        Mode::PrepareOnly
    } else {
        let path = std::env::var_os("LARP_START_ACK").map(PathBuf::from)
            .ok_or("missing VI startup acknowledgement path")?;
        if !path.is_absolute() {
            return Err("VI startup acknowledgement path must be absolute".into());
        }
        match std::fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot inspect VI startup acknowledgement path: {error}")),
            Ok(_) => return Err("stale VI startup acknowledgement path".into()),
        }
        Mode::Play(path)
    };
    MODE.set(mode).map_err(|_| "VI startup was already armed")?;
    ACTIVE.store(true, Ordering::Release);
    Ok(())
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub(crate) fn handed_off() -> bool {
    HANDED_OFF.load(Ordering::Acquire)
}

#[cfg(test)]
pub(crate) fn test_handoff() {
    assert!(!active());
    HANDED_OFF.store(true, Ordering::Release);
}

pub(crate) fn prepare_only() -> bool {
    matches!(MODE.get(), Some(Mode::PrepareOnly))
}

pub(crate) fn has_presentation() -> bool {
    PRESENTATION.load(Ordering::Acquire) != 0 && PRESENTED.load(Ordering::Acquire)
}

pub(crate) fn presented() {
    PRESENTED.store(true, Ordering::Release);
}

fn owned_window(hwnd: Hwnd) -> bool {
    let mut process = 0;
    // SAFETY: HWND is an opaque handle; process points to a live u32.
    let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut process) };
    thread != 0 && process == std::process::id()
}

fn cloak(hwnd: Hwnd, enabled: bool) -> Result<(), String> {
    let value = u32::from(enabled);
    // SAFETY: caller checked ownership; DWM receives a pointer to a BOOL-sized value.
    let result = unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const value).cast(), size_of::<u32>() as u32)
    };
    if result < 0 {
        return Err(format!("cannot {} VI preparation window ({result:#x})", if enabled { "cloak" } else { "uncloak" }));
    }
    Ok(())
}

/// A top-level title window created without WS_VISIBLE. Cloak before showing it without activation.
pub fn window_created(hwnd: Hwnd, requested_visible: bool) {
    if hwnd.is_null() || !owned_window(hwnd) {
        return;
    }
    let mut windows = CLOAKED.lock().unwrap_or_else(|error| error.into_inner());
    if active() && !windows.contains(&(hwnd as usize)) {
        if let Err(error) = cloak(hwnd, true) {
            println!("Error: {error}");
            std::process::exit(1);
        }
        windows.push(hwnd as usize);
    }
    drop(windows);
    if requested_visible {
        // SAFETY: this is our title window; keep it non-activating while it is cloaked.
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE); }
    }
}

pub(crate) fn presentation_window(hwnd: Hwnd) {
    if !active() || hwnd.is_null() {
        return;
    }
    // SAFETY: HWND is the swap-chain window handle.
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let root = if root.is_null() { hwnd } else { root };
    if owned_window(root) {
        window_created(root, false);
        PRESENTATION.store(root as usize, Ordering::Release);
    }
}

pub(crate) fn wait_for_ack() -> Result<(), String> {
    let Some(Mode::Play(path)) = MODE.get() else {
        return Err("missing VI startup acknowledgement mode".into());
    };
    let began = Instant::now();
    loop {
        match std::fs::read(path) {
            Ok(data) if data == ACK_CONTENTS => {
                std::fs::remove_file(path).map_err(|error| error.to_string())?;
                return Ok(());
            }
            Ok(_) => return Err("invalid VI preparation acknowledgement".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        if began.elapsed() >= Duration::from_secs(60) {
            return Err("VI preparation window handoff was not acknowledged".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub(crate) fn release_window() -> Result<(), String> {
    let root = PRESENTATION.load(Ordering::Acquire) as Hwnd;
    let mut windows = CLOAKED.lock().unwrap_or_else(|error| error.into_inner());
    if !owned_window(root) || !windows.contains(&(root as usize)) {
        return Err("VI title presentation window disappeared before handoff".into());
    }
    for &window in windows.iter() {
        let hwnd = window as Hwnd;
        if owned_window(hwnd) {
            cloak(hwnd, false)?;
        }
    }
    windows.clear();
    ACTIVE.store(false, Ordering::Release);
    drop(windows);
    // SAFETY: root was the title's own swap-chain window. Focus is best effort.
    unsafe { SetForegroundWindow(root); }
    // The initial borderless fit may have run while the game was cloaked and
    // could not take foreground Z-order. Refit on the window's thread after
    // handoff so composed and letterboxed modes cover the taskbar when active.
    crate::host::post_refit(windows::Win32::Foundation::HWND(root));
    HANDED_OFF.store(true, Ordering::Release);
    println!("VI_WINDOW_RELEASED");
    Ok(())
}
