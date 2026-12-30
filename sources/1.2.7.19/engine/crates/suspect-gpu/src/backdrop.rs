//! A borderless window of the picture's own shape, with black behind it, on a monitor of another shape.
//!
//! The swap chain's buffers have the picture's size and Windows stretches them over the window. While that covered the
//! monitor, a 2560x1440 picture on a 5120x1440 one had to be squeezed into 1280 columns of its buffer
//! (`planes::aspect_viewport`) to come out in its shape: half of its columns were gone. Here the window gets the
//! picture's shape instead, in the middle of the monitor, and a black window of ours covers the rest. The buffer then
//! holds the picture alone, as on a monitor of its shape, and neither the copy into it nor frame generation is told
//! anything. Where the shapes match nothing of this is used.
//!
//! A fitted window does not cover its monitor, which can cost direct flip or VRR where the driver has no overlay plane
//! for it. So it is only used where the squeezed picture would lose a lot ([`worth`]): not for 16:9 on 16:10 or 3:2.
//!
//! `SUSPECT_BORDERLESS_FIT=0` always squeezes the picture as before, `1` fits it on any other shape. Under Wine it is
//! always squeezed: winex11 makes a window full-screen only if it covers its monitor. `SUSPECT_STRETCH=1` leaves no
//! bars, so nothing is fitted.
//!
//! VIctory Suspect 1.x did the same in its own form (`fit_borderless`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, ClientToScreen, GetMonitorInfoW, GetStockObject, HBRUSH, HMONITOR, IntersectRect, MONITORINFO, RDW_ERASE,
    RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// The black window, once made; 0 before and after.
static BACKDROP: AtomicUsize = AtomicUsize::new(0);
/// The game's window it lies behind: it gets the mouse of the bars.
static GAME: AtomicUsize = AtomicUsize::new(0);
/// The hook of [`watch_cloaking`], 0 without one.
static CLOAKING: AtomicUsize = AtomicUsize::new(0);

/// Moves and sizes nothing, activates nothing.
const Z_ONLY: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0);

/// On which monitors of another shape a window is fitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    Never,
    /// Where squeezing the picture loses a lot of it ([`worth`]).
    Worth,
    Always,
}

/// `switch`: `SUSPECT_BORDERLESS_FIT`.
fn when(switch: Option<&str>, stretch: bool, wine: bool) -> When {
    if stretch || wine {
        return When::Never;
    }
    match switch.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => When::Never,
        Some("1" | "on" | "true" | "yes") => When::Always,
        _ => When::Worth,
    }
}

fn wanted() -> When {
    static WANTED: OnceLock<When> = OnceLock::new();
    *WANTED.get_or_init(|| {
        let switch = std::env::var("SUSPECT_BORDERLESS_FIT").ok();
        when(switch.as_deref(), crate::planes::stretch(), crate::host::on_wine())
    })
}

/// Whether squeezing `picture` for `monitor` loses a fifth of its columns or rows, or more. 16:9 on 21:9 loses a
/// quarter and on 32:9 a half; on 16:10 it is a tenth, too little to give up a window that covers its monitor for.
fn worth(monitor: RECT, picture: [u32; 2]) -> bool {
    let (mw, mh) = (i64::from(monitor.right) - i64::from(monitor.left), i64::from(monitor.bottom) - i64::from(monitor.top));
    let (a, b) = (mw * i64::from(picture[1]), mh * i64::from(picture[0]));
    5 * a.min(b) <= 4 * a.max(b)
}

/// The place of a window showing `picture` on `monitor`, or `None` where it covers the monitor.
fn place_when(when: When, monitor: RECT, picture: [u32; 2]) -> Option<RECT> {
    match when {
        When::Never => None,
        When::Worth => place(monitor, picture).filter(|_| worth(monitor, picture)),
        When::Always => place(monitor, picture),
    }
}
/// The largest place of the shape of `picture` inside `monitor`, in its middle. `None` where the shapes count as the
/// same (`planes::same_shape`): the window then covers the monitor, as ever.
fn place(monitor: RECT, picture: [u32; 2]) -> Option<RECT> {
    let (mw, mh) = (i64::from(monitor.right) - i64::from(monitor.left), i64::from(monitor.bottom) - i64::from(monitor.top));
    let (pw, ph) = (i64::from(picture[0]), i64::from(picture[1]));
    if mw <= 0 || mh <= 0 || pw == 0 || ph == 0 || crate::planes::same_shape(picture, [mw as u32, mh as u32]) {
        return None;
    }
    let nearest = |a: i64, b: i64| (a + b / 2) / b;
    // The side that fills the monitor stays exact, so a picture as wide or as high as it is shown pixel by pixel.
    let (w, h) = if mw * ph > mh * pw { (nearest(mh * pw, ph), mh) } else { (mw, nearest(mw * ph, pw)) };
    // So small that whole pixels do not keep the shape: `planes` would squeeze the picture again.
    if w <= 0 || h <= 0 || !crate::planes::same_shape(picture, [w as u32, h as u32]) {
        return None;
    }
    let (left, top) = (monitor.left + ((mw - w) / 2) as i32, monitor.top + ((mh - h) / 2) as i32);
    Some(RECT { left, top, right: left + w as i32, bottom: top + h as i32 })
}

/// Runs `f` with this thread's coordinates in the screen's own pixels, whatever the process declared of itself
/// (`SUSPECT_DPI_AWARE=0`): in a scaled desktop's, a place rounds to a pixel off the picture's size, which blurs it.
pub(crate) fn in_real_pixels<T>(f: impl FnOnce() -> T) -> T {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    }
    /// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
    const PER_MONITOR: isize = -4;
    struct Back(isize);
    impl Drop for Back {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: the context this thread had.
                unsafe { SetThreadDpiAwarenessContext(self.0) };
            }
        }
    }
    // SAFETY: changes only what this thread is told; put back on the way out.
    let _back = Back(unsafe { SetThreadDpiAwarenessContext(PER_MONITOR) });
    f()
}

fn area_of(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: a structure of the size it names.
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(info.rcMonitor)
}

/// Whether a borderless window showing `picture` is fitted on `monitor`, rather than covering it.
pub(crate) fn fits(monitor: HMONITOR, picture: [u32; 2]) -> bool {
    in_real_pixels(|| area_of(monitor).and_then(|m| place_when(wanted(), m, picture))).is_some()
}

/// Puts the frameless `game` in its place on `monitor` with the backdrop behind it. False, with nothing done, where
/// the window covers the monitor instead ([`fits`]). `first`: it becomes borderless now, so it comes to the front as a
/// covering one does; else it keeps its order. [`stack`] follows. On the window's thread.
pub(crate) fn fit(game: HWND, monitor: HMONITOR, picture: [u32; 2], first: bool) -> bool {
    in_real_pixels(|| {
        let Some(m) = area_of(monitor) else { return false };
        let Some(at) = place_when(wanted(), m, picture) else { return false };
        let Some(backdrop) = made() else { return false };
        GAME.store(game.0 as usize, Ordering::Release);
        let mut now = RECT::default();
        // SAFETY: the shown window and our own, on their thread; plain calls on them.
        unsafe {
            if first || GetWindowRect(game, &mut now).is_err() || now != at {
                let (after, flags) = if first { (Some(HWND_TOP), SWP_FRAMECHANGED) } else { (None, SWP_NOZORDER | SWP_NOACTIVATE) };
                let _ = SetWindowPos(game, after, at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOOWNERZORDER | flags);
                tracing::info!(
                    picture = format_args!("{}x{}", picture[0], picture[1]),
                    monitor = format_args!("{}x{} at {},{}", m.right - m.left, m.bottom - m.top, m.left, m.top),
                    window = format_args!("{}x{} at {},{}", at.right - at.left, at.bottom - at.top, at.left, at.top),
                    "borderless: the window has the picture's shape, with black bars behind it (SUSPECT_BORDERLESS_FIT)"
                );
            }
            let _ = SetWindowPos(
                backdrop,
                None,
                m.left,
                m.top,
                m.right - m.left,
                m.bottom - m.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        true
    })
}

/// The order of the two windows. While the game is the window in use (`active`) both are in front of the taskbar, or it
/// would lie over the bars: Windows takes it away only for a window that covers its monitor. Else neither is topmost, so
/// that what the player switched to can cover them. On the window's thread.
pub(crate) fn stack(game: HWND, active: bool) {
    let Some(backdrop) = backdrop() else { return };
    // SAFETY: the shown window and our own, on their thread: order, visibility and plain queries.
    unsafe {
        let show = IsWindowVisible(game).as_bool() && !IsIconic(game).as_bool() && !is_cloaked(game);
        // The game first when they come up and last when they go down: the black is never over the picture.
        if active {
            let mut monitor = RECT::default();
            let _ = GetWindowRect(backdrop, &mut monitor);
            raise(game, backdrop, &taskbars(monitor), monitor);
        } else if is_topmost(game) || is_topmost(backdrop) {
            let front = foreground_in_front();
            let _ = SetWindowPos(backdrop, Some(HWND_NOTOPMOST), 0, 0, 0, 0, Z_ONLY);
            let _ = SetWindowPos(game, Some(front.unwrap_or(HWND_NOTOPMOST)), 0, 0, 0, 0, Z_ONLY);
            let _ = SetWindowPos(backdrop, Some(game), 0, 0, 0, 0, Z_ONLY);
        } else {
            let _ = SetWindowPos(backdrop, Some(game), 0, 0, 0, 0, Z_ONLY);
        }
        if !show {
            hide();
        } else if !IsWindowVisible(backdrop).as_bool() {
            let _ = ShowWindow(backdrop, SW_SHOWNOACTIVATE);
            // Black at once, not when the title next asks for a paint message.
            let _ = RedrawWindow(Some(backdrop), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW);
        }
    }
}

/// Puts `game`, with the black behind it, in front of `bars` (the taskbars on `monitor`) but not of what the player keeps
/// always on top there, such as a video or a chat over the bars.
fn raise(game: HWND, backdrop: HWND, bars: &[HWND], monitor: RECT) {
    let windows = front_to_back();
    let bars: Vec<usize> = bars.iter().map(|b| b.0 as usize).collect();
    let rise = rise(&windows, &bars, game.0 as usize, backdrop.0 as usize);
    // SAFETY: order and plain queries; a window of another program that is gone or refuses only stays where it is.
    unsafe {
        let bar = match rise {
            Rise::Stay => return,
            Rise::NoBar => {
                if !is_topmost(game) {
                    let _ = SetWindowPos(game, Some(HWND_TOP), 0, 0, 0, 0, Z_ONLY);
                }
                let _ = SetWindowPos(backdrop, Some(game), 0, 0, 0, 0, Z_ONLY);
                return;
            }
            Rise::Over { bar, after } => {
                if let Some(after) = after {
                    let _ = SetWindowPos(game, Some(HWND(windows[after].hwnd as *mut _)), 0, 0, 0, 0, Z_ONLY);
                }
                bar
            }
        };
        // Some of the system's own windows let none behind them: then in front of all.
        let placed = is_topmost(game) && is_before(game, HWND(windows[bar].hwnd as *mut _));
        if !placed {
            let _ = SetWindowPos(game, Some(HWND_TOPMOST), 0, 0, 0, 0, Z_ONLY);
        }
        let _ = SetWindowPos(backdrop, Some(game), 0, 0, 0, 0, Z_ONLY);
        // A taskbar that was clicked is in front of those windows, so the game is now too: they come up again, in their
        // order. Not waited for: another program may be busy.
        for w in windows[if placed { bar } else { 0 }..].iter().rev() {
            let hwnd = HWND(w.hwnd as *mut _);
            if w.visible && w.topmost && !bars.contains(&w.hwnd) && hwnd != game && hwnd != backdrop && touches(hwnd, monitor) {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, Z_ONLY | SWP_ASYNCWINDOWPOS);
            }
        }
    }
}

/// What [`raise`] does, of windows by their place in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rise {
    /// Both are in front of the taskbars already: whatever is in front of them stays there.
    Stay,
    /// No taskbar here: nothing to be topmost for.
    NoBar,
    /// In front of `bar`, the first taskbar, and right behind `after`, the last window seen in front of that one.
    Over { bar: usize, after: Option<usize> },
}

fn rise(windows: &[Seen], bars: &[usize], game: usize, black: usize) -> Rise {
    let Some(bar) = windows.iter().position(|w| bars.contains(&w.hwnd)) else { return Rise::NoBar };
    let before = |hwnd| windows[..bar].iter().position(|w| w.hwnd == hwnd && w.topmost);
    if let (Some(game), Some(black)) = (before(game), before(black))
        && game < black
    {
        return Rise::Stay;
    }
    let after = windows[..bar].iter().rposition(|w| w.visible && w.topmost && w.hwnd != game && w.hwnd != black);
    Rise::Over { bar, after }
}

/// The taskbars seen on `monitor`, one that hides itself included.
fn taskbars(monitor: RECT) -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        // SAFETY: plain queries; bounded, as the windows may change while they are looked for.
        while let Some(bar) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) }.ok().filter(|_| found.len() < 32) {
            // SAFETY: as above.
            if unsafe { IsWindowVisible(bar) }.as_bool() && touches(bar, monitor) {
                found.push(bar);
            }
            last = Some(bar);
        }
    }
    found
}

fn touches(hwnd: HWND, area: RECT) -> bool {
    let (mut of, mut both) = (RECT::default(), RECT::default());
    // SAFETY: plain queries.
    unsafe { GetWindowRect(hwnd, &mut of).is_ok() && IntersectRect(&mut both, &of, &area).as_bool() }
}

fn is_topmost(hwnd: HWND) -> bool {
    // SAFETY: a plain query of a window.
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Whether `front` is in front of `back`.
fn is_before(front: HWND, back: HWND) -> bool {
    let windows = front_to_back();
    let at = |hwnd: HWND| windows.iter().position(|w| w.hwnd == hwnd.0 as usize);
    matches!((at(front), at(back)), (Some(front), Some(back)) if front < back)
}

/// Whether Windows keeps `hwnd` off the screen though it is visible: it is on another virtual desktop.
fn is_cloaked(hwnd: HWND) -> bool {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(hwnd: HWND, attribute: u32, value: *mut u32, size: u32) -> i32;
    }
    /// `DWMWA_CLOAKED`.
    const CLOAKED: u32 = 14;
    let mut cloaked = 0;
    // SAFETY: writes the four bytes it is told of.
    unsafe { DwmGetWindowAttribute(hwnd, CLOAKED, &mut cloaked, 4) >= 0 && cloaked != 0 }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWinEventHook(
        first: u32,
        last: u32,
        module: isize,
        called: extern "system" fn(isize, u32, HWND, i32, i32, u32, u32),
        process: u32,
        thread: u32,
        flags: u32,
    ) -> isize;
    fn UnhookWinEvent(hook: isize) -> i32;
}

/// Has Windows tell this thread when the game's window goes away with its virtual desktop and comes back. The black is a
/// tool window, which belongs to no desktop and so stays on all of them. Of every process: it is the shell that does it.
fn watch_cloaking() {
    unwatch_cloaking();
    // SAFETY: called on this thread, from its message loop; undone with the black window or this thread.
    let hook = unsafe { SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, 0, cloaking, 0, 0, WINEVENT_OUTOFCONTEXT) };
    if hook == 0 {
        tracing::warn!("borderless: Windows does not tell of virtual desktops; the black bars may stay on another one");
    }
    CLOAKING.store(hook as usize, Ordering::Release);
}

fn unwatch_cloaking() {
    let hook = CLOAKING.swap(0, Ordering::AcqRel);
    if hook != 0 {
        // SAFETY: our own hook; one whose thread is gone is refused.
        unsafe { UnhookWinEvent(hook as isize) };
    }
}

extern "system" fn cloaking(_hook: isize, _event: u32, hwnd: HWND, object: i32, child: i32, _thread: u32, _time: u32) {
    if hwnd.0.is_null() || hwnd.0 as usize != GAME.load(Ordering::Acquire) || object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    // As it is now: the message may be late.
    if is_cloaked(hwnd) {
        hide();
    } else {
        // Shows the black only if the window is still a fitted one.
        crate::host::post_fit(hwnd);
    }
}

/// A window from the front to the back.
#[derive(Clone, Copy)]
struct Seen {
    hwnd: usize,
    /// Itself, or the one its dialogs and palettes belong to.
    owner: usize,
    visible: bool,
    topmost: bool,
}

fn front_to_back() -> Vec<Seen> {
    // SAFETY: plain queries; a handle that is gone meanwhile only ends the walk.
    unsafe {
        let mut next = GetTopWindow(None).ok();
        let windows = std::iter::from_fn(|| {
            let hwnd = next?;
            next = GetWindow(hwnd, GW_HWNDNEXT).ok();
            Some(Seen {
                hwnd: hwnd.0 as usize,
                owner: GetAncestor(hwnd, GA_ROOTOWNER).0 as usize,
                visible: IsWindowVisible(hwnd).as_bool() && !is_cloaked(hwnd),
                topmost: is_topmost(hwnd),
            })
        });
        // Bounded: the order may change while it is read.
        windows.take(4096).collect()
    }
}

/// The last window of the program in use, if that one is already in front of all the windows that are not topmost.
/// Leaving the topmost ones puts a window in front of all others, so the game would come up over what the player has just
/// switched to: it goes behind that instead. One not raised yet comes up after the game by itself.
fn raised(foreground: usize, windows: &[Seen]) -> Option<usize> {
    let used = windows.iter().find(|w| w.hwnd == foreground)?;
    // With its dialogs and palettes, which lie in front of it; one of those may be topmost.
    let mut there = used.topmost;
    let mut last = None;
    for w in windows.iter().filter(|w| w.visible && !w.topmost).take_while(|w| w.owner == used.owner) {
        there |= w.hwnd == foreground;
        last = Some(w.hwnd);
    }
    last.filter(|_| there)
}

fn foreground_in_front() -> Option<HWND> {
    // SAFETY: plain queries.
    let (foreground, desktop) = unsafe { (GetForegroundWindow(), GetShellWindow()) };
    let ours = [GAME.load(Ordering::Acquire), BACKDROP.load(Ordering::Acquire)];
    // The desktop lies behind everything: nothing goes behind it.
    if foreground.0.is_null() || ours.contains(&(foreground.0 as usize)) || foreground == desktop {
        return None;
    }
    let mut windows = front_to_back();
    windows.retain(|w| !ours.contains(&w.hwnd));
    raised(foreground.0 as usize, &windows).map(|hwnd| HWND(hwnd as *mut _))
}
/// Takes the black away: the window has its frame again, covers its monitor or is minimized.
pub(crate) fn hide() {
    if let Some(backdrop) = backdrop() {
        // SAFETY: our own window, on the thread that made it.
        let _ = unsafe { ShowWindow(backdrop, SW_HIDE) };
    }
}

/// The game's window `hwnd` is being destroyed: the black does not outlive it. Another window's thread makes its own.
pub(crate) fn game_gone(hwnd: HWND) {
    if GAME.compare_exchange(hwnd.0 as usize, 0, Ordering::AcqRel, Ordering::Relaxed).is_ok()
        && let Some(backdrop) = backdrop()
    {
        unwatch_cloaking();
        BACKDROP.store(0, Ordering::Release);
        // SAFETY: our own window, on the thread that made it: the game's.
        let _ = unsafe { DestroyWindow(backdrop) };
    }
}

/// Whether `hwnd` is the black window: never one to show the picture in.
pub(crate) fn is(hwnd: usize) -> bool {
    hwnd != 0 && hwnd == BACKDROP.load(Ordering::Acquire)
}

/// The black window, if there is one.
pub(crate) fn backdrop() -> Option<HWND> {
    let hwnd = HWND(BACKDROP.load(Ordering::Acquire) as *mut _);
    // SAFETY: `IsWindow` takes any handle.
    (!hwnd.0.is_null() && unsafe { IsWindow(Some(hwnd)) }.as_bool()).then_some(hwnd)
}

/// The backdrop, made hidden if there is none.
fn made() -> Option<HWND> {
    if let Some(there) = backdrop() {
        return Some(there);
    }
    const CLASS: PCWSTR = w!("suspect-backdrop");
    // SAFETY: registers our class (again: refused, which is as good) and makes a window of it.
    let made = unsafe {
        GetModuleHandleW(None).and_then(|instance| {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(backdrop_proc),
                hInstance: instance.into(),
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: CLASS,
                ..Default::default()
            });
            // Neither in the taskbar nor in Alt+Tab, and never the active window.
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            CreateWindowExW(style, CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
        })
    };
    match made {
        Ok(hwnd) => {
            BACKDROP.store(hwnd.0 as usize, Ordering::Release);
            watch_cloaking();
            Some(hwnd)
        }
        Err(error) => {
            tracing::warn!(%error, "borderless: no window for the black bars; the picture is squeezed into its buffer as before");
            None
        }
    }
}

/// The mouse over the bars is the game's, as when its window covered them: a click there takes the mouse, the map and
/// the menu see the pointer go past their edge, and the arrow hides with the game's.
extern "system" fn backdrop_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let game = HWND(GAME.load(Ordering::Acquire) as *mut _);
    // SAFETY: plain calls on our window and the game's, both of this thread.
    unsafe {
        match message {
            // Closing the game is its own window's.
            WM_CLOSE => return LRESULT(0),
            WM_MOUSEACTIVATE => {
                if !game.0.is_null() {
                    let _ = SetForegroundWindow(game);
                }
                return LRESULT(MA_NOACTIVATE as isize);
            }
            WM_SETCURSOR if !game.0.is_null() => {
                return SendMessageW(game, message, Some(WPARAM(game.0 as usize)), Some(lparam));
            }
            WM_MOUSEFIRST..=WM_MOUSELAST if !game.0.is_null() => {
                // The wheel's place is the screen's already.
                let at = if matches!(message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) { lparam } else { in_client(hwnd, game, lparam) };
                return SendMessageW(game, message, Some(wparam), Some(at));
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

/// A mouse message's place in `from`'s client area, in `to`'s.
fn in_client(from: HWND, to: HWND, lparam: LPARAM) -> LPARAM {
    let [x, y] = unpacked(lparam);
    let mut at = POINT { x, y };
    // SAFETY: plain conversions between two live windows.
    unsafe {
        let _ = ClientToScreen(from, &mut at);
        let _ = ScreenToClient(to, &mut at);
    }
    packed([at.x, at.y])
}

fn unpacked(lparam: LPARAM) -> [i32; 2] {
    [i32::from(lparam.0 as u16 as i16), i32::from((lparam.0 >> 16) as u16 as i16)]
}

/// Past the left or the top edge the place is negative, so each half is cut to its 16 bits.
fn packed([x, y]: [i32; 2]) -> LPARAM {
    LPARAM((u32::from(x as i16 as u16) | u32::from(y as i16 as u16) << 16) as i32 as isize)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// There is one black window at a time: for the tests that make it.
    pub(crate) static ONE_BACKDROP: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT { left, top, right: left + width, bottom: top + height }
    }

    fn placed(monitor: (i32, i32), picture: [u32; 2]) -> Option<[i32; 4]> {
        place(rect(0, 0, monitor.0, monitor.1), picture).map(|r| [r.left, r.top, r.right - r.left, r.bottom - r.top])
    }

    #[test]
    fn a_picture_as_high_or_as_wide_as_the_monitor_is_shown_pixel_by_pixel() {
        // The screen of the report, and a 21:9 one.
        assert_eq!(placed((5120, 1440), [2560, 1440]), Some([1280, 0, 2560, 1440]));
        assert_eq!(placed((3440, 1440), [2560, 1440]), Some([440, 0, 2560, 1440]));
        assert_eq!(placed((3840, 1080), [1920, 1080]), Some([960, 0, 1920, 1080]));
        assert_eq!(placed((5120, 1440), [3440, 1440]), Some([840, 0, 3440, 1440]));
        assert_eq!(placed((1920, 1200), [1920, 1080]), Some([0, 60, 1920, 1080]));
        assert_eq!(placed((2560, 1440), [2560, 1080]), Some([0, 180, 2560, 1080]));
    }

    #[test]
    fn pictures_of_every_shape_on_monitors_of_every_shape() {
        for (monitor, picture, at) in [
            // Larger and smaller 16:9 pictures.
            ((5120, 1440), [3840, 2160], [1280, 0, 2560, 1440]),
            ((3440, 1440), [1920, 1080], [440, 0, 2560, 1440]),
            // 16:10.
            ((1920, 1080), [1920, 1200], [96, 0, 1728, 1080]),
            ((3440, 1440), [2560, 1600], [568, 0, 2304, 1440]),
            // 21:9 and 32:9 on 16:9.
            ((1920, 1080), [3440, 1440], [0, 138, 1920, 804]),
            ((3840, 2160), [5120, 1440], [0, 540, 3840, 1080]),
            // 4:3.
            ((1920, 1080), [1280, 960], [240, 0, 1440, 1080]),
            ((5120, 1440), [1600, 1200], [1600, 0, 1920, 1440]),
            // On its side.
            ((1080, 1920), [1920, 1080], [0, 656, 1080, 608]),
            ((1440, 2560), [5120, 1440], [0, 1077, 1440, 405]),
            ((1440, 3440), [1600, 1200], [0, 1180, 1440, 1080]),
        ] {
            assert_eq!(placed(monitor, picture), Some(at), "{picture:?} on {monitor:?}");
        }
    }

    #[test]
    fn a_monitor_of_the_pictures_shape_is_covered_as_ever() {
        for (monitor, picture) in [
            ((2560, 1440), [2560, 1440]),
            ((3840, 2160), [1280, 720]),
            ((1920, 1080), [3840, 2160]),
            ((5120, 1440), [5120, 1440]),
            ((3440, 1440), [3440, 1440]),
            ((1920, 1200), [2560, 1600]),
            // Some pixels off 16:9, and the 21:9 ones among themselves.
            ((1366, 768), [1280, 720]),
            ((1360, 768), [1280, 720]),
            ((2560, 1080), [3440, 1440]),
        ] {
            assert_eq!(placed(monitor, picture), None, "{picture:?} on {monitor:?}");
        }
    }

    /// Whatever the sizes: inside the monitor, in its middle, along one side of it, in a shape `planes` leaves whole.
    #[test]
    fn a_place_keeps_the_picture_whole_on_any_monitor() {
        let monitors = [
            rect(0, 0, 1920, 1080),
            rect(0, 0, 5120, 1440),
            rect(-5120, -300, 5120, 1440),
            rect(1920, -1439, 3440, 1439),
            rect(-1080, -1920, 1080, 1920),
            rect(-1367, 11, 1367, 769),
            rect(2561, 7, 1279, 1023),
            rect(-3441, 0, 3441, 1441),
        ];
        let pictures =
            [[3840, 2160], [2560, 1440], [1664, 936], [1921, 1079], [1920, 1200], [2560, 1600], [3440, 1440], [5120, 1440], [1280, 1024], [1025, 767]];
        let mut fitted = 0;
        for m in monitors {
            for picture in pictures {
                let (mw, mh) = (m.right - m.left, m.bottom - m.top);
                let Some(at) = place(m, picture) else {
                    assert!(crate::planes::same_shape(picture, [mw as u32, mh as u32]), "{picture:?} on {m:?}");
                    continue;
                };
                fitted += 1;
                let (w, h) = (at.right - at.left, at.bottom - at.top);
                assert!(at.left >= m.left && at.top >= m.top && at.right <= m.right && at.bottom <= m.bottom, "{picture:?} on {m:?}: {at:?}");
                assert!((w == mw) != (h == mh), "{picture:?} on {m:?}: {at:?}");
                let bars = [at.left - m.left, m.right - at.right, at.top - m.top, m.bottom - at.bottom];
                assert!((bars[0] - bars[1]).abs() <= 1 && (bars[2] - bars[3]).abs() <= 1, "{picture:?} on {m:?}: {bars:?}");
                assert!(crate::planes::same_shape(picture, [w as u32, h as u32]), "{picture:?} on {m:?}: {at:?}");
            }
        }
        assert!(fitted > 40, "{fitted}");
    }

    #[test]
    fn a_place_moves_with_its_monitor() {
        assert_eq!(place(rect(-5120, 0, 5120, 1440), [2560, 1440]), Some(rect(-3840, 0, 2560, 1440)));
        assert_eq!(place(rect(-1200, -400, 1200, 1920), [1920, 1080]), Some(rect(-1200, 222, 1200, 675)));
    }

    #[test]
    fn sizes_that_are_none_place_nothing() {
        assert_eq!(placed((5120, 1440), [0, 1440]), None);
        assert_eq!(placed((5120, 1440), [2560, 0]), None);
        assert_eq!(placed((0, 1440), [2560, 1440]), None);
        assert_eq!(placed((-5, 1440), [2560, 1440]), None);
        // Too small for the shape.
        assert_eq!(placed((3, 100), [2560, 1440]), None);
    }

    #[test]
    fn the_switch_the_stretch_setting_and_wine_decide() {
        for (switches, asked) in [
            (&[None, Some(""), Some("auto")][..], When::Worth),
            (&[Some("1"), Some(" ON "), Some("yes")], When::Always),
            (&[Some("0"), Some(" 0 "), Some("OFF"), Some("false"), Some("no")], When::Never),
        ] {
            for &switch in switches {
                assert_eq!(when(switch, false, false), asked, "{switch:?}");
                assert_eq!([when(switch, true, false), when(switch, false, true)], [When::Never; 2], "{switch:?}");
            }
        }
    }

    /// A laptop's 16:10 or 3:2 screen keeps the window that covers it, unless asked.
    #[test]
    fn a_window_is_fitted_where_the_squeezed_picture_would_lose_a_lot() {
        for (monitor, picture, lot) in [
            ((5120, 1440), [2560, 1440], true),
            ((3440, 1440), [2560, 1440], true),
            ((2560, 1080), [1920, 1080], true),
            ((5120, 1440), [3440, 1440], true),
            ((1920, 1080), [3440, 1440], true),
            ((1080, 1920), [1920, 1080], true),
            ((1280, 1024), [1920, 1080], true),
            ((1920, 1200), [1920, 1080], false),
            ((2560, 1600), [3840, 2160], false),
            ((2256, 1504), [1920, 1080], false),
            ((1920, 1080), [1920, 1200], false),
        ] {
            let m = rect(-300, 40, monitor.0, monitor.1);
            assert!(place_when(When::Always, m, picture).is_some() && place_when(When::Never, m, picture).is_none());
            assert_eq!(place_when(When::Worth, m, picture), place(m, picture).filter(|_| lot), "{picture:?} on {monitor:?}");
        }
        assert_eq!(place_when(When::Always, rect(0, 0, 2560, 1440), [1920, 1080]), None);
    }
    #[test]
    fn a_place_left_of_the_window_survives_its_message() {
        for at in [[0, 0], [100, 50], [-1280, 700], [3839, -1], [-1, -1]] {
            assert_eq!(unpacked(packed(at)), at);
        }
    }

    fn seen(hwnd: usize, visible: bool, topmost: bool) -> Seen {
        Seen { hwnd, owner: hwnd, visible, topmost }
    }

    #[test]
    fn the_game_goes_behind_only_what_was_raised_already() {
        let of = |owner, w: Seen| Seen { owner, ..w };
        // Behind the taskbar and a hidden helper it is in front.
        assert_eq!(raised(7, &[seen(1, true, true), seen(2, false, false), seen(7, true, false), seen(3, true, false)]), Some(7));
        // Another is in front of it still: it will come up by itself, and nothing is put behind the other.
        assert_eq!(raised(7, &[seen(3, true, false), seen(7, true, false)]), None);
        // One that is topmost itself stays over the game anyway.
        assert_eq!(raised(7, &[seen(7, true, true), seen(3, true, false)]), None);
        // With a dialog of its own in front, whichever of the two is used: behind both.
        let dialog = [of(7, seen(8, true, false)), seen(7, true, false), seen(3, true, false)];
        assert_eq!([raised(7, &dialog), raised(8, &dialog)], [Some(7); 2]);
        // A topmost palette in use, and its program's window.
        assert_eq!(raised(8, &[of(7, seen(8, true, true)), seen(7, true, false), seen(3, true, false)]), Some(7));
        // Only its dialog is in front so far.
        assert_eq!(raised(7, &[of(7, seen(8, true, false)), seen(3, true, false), seen(7, true, false)]), None);
        assert_eq!(raised(7, &[]), None);
        assert_eq!(raised(0, &[seen(3, true, false)]), None);
    }

    #[test]
    fn the_game_rises_over_the_taskbar_and_no_further() {
        const GAME: usize = 1;
        const BLACK: usize = 2;
        const BAR: usize = 3;
        let of = |windows: &[Seen]| rise(windows, &[BAR, 4], GAME, BLACK);
        let (game, black, bar) = (seen(GAME, true, true), seen(BLACK, true, true), seen(BAR, true, true));
        let (low_game, low_black) = (seen(GAME, true, false), seen(BLACK, true, false));
        // From below: behind the video and the chat, not behind a hidden window or one that is not topmost.
        assert_eq!(
            of(&[seen(8, true, true), seen(9, true, true), seen(10, false, true), bar, low_game, low_black]),
            Rise::Over { bar: 3, after: Some(1) }
        );
        assert_eq!(of(&[seen(10, false, true), bar, low_game, low_black]), Rise::Over { bar: 1, after: None });
        // The first of two taskbars.
        assert_eq!(of(&[seen(4, true, true), seen(9, true, true), bar, low_game]), Rise::Over { bar: 0, after: None });
        // Up already, whatever came in front of them or between them.
        assert_eq!(of(&[seen(9, true, true), game, black, bar]), Rise::Stay);
        assert_eq!(of(&[game, seen(9, true, true), black, bar]), Rise::Stay);
        // The taskbar was raised over one of them, or they are the wrong way round.
        assert_eq!(of(&[game, bar, black]), Rise::Over { bar: 1, after: None });
        assert_eq!(of(&[black, game, bar]), Rise::Over { bar: 2, after: None });
        assert_eq!(of(&[seen(9, true, true), low_game, low_black]), Rise::NoBar);
    }

    /// A window of this thread off every screen; hidden until shown.
    fn window(title: PCWSTR) -> HWND {
        // SAFETY: a hidden window of a predefined class.
        unsafe { CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), title, WS_POPUP, -30000, -30000, 16, 9, None, None, None, None) }
            .unwrap()
    }

    /// `of` in the order Windows has them, by their index.
    fn order_of(of: &[HWND]) -> Vec<usize> {
        front_to_back().iter().filter_map(|w| of.iter().position(|h| h.0 as usize == w.hwnd)).collect()
    }

    /// Windows off every screen, one of them standing for the taskbar: Windows keeps the order as asked for.
    #[test]
    fn windows_keeps_the_black_right_behind_the_game_and_what_is_always_on_top_in_front() {
        let _alone = ONE_BACKDROP.lock().unwrap_or_else(|e| e.into_inner());
        let [game, bar, video, chat, other] =
            [w!("test game"), w!("test taskbar"), w!("test video"), w!("test chat"), w!("test other")].map(window);
        let black = made().expect("a backdrop");
        GAME.store(game.0 as usize, Ordering::Release);
        assert!(is(black.0 as usize) && !is(game.0 as usize) && !is(0));
        let area = rect(-30000, -30000, 64, 36);
        let all = [game, black, bar, video, chat, other];
        const NAMES: [&str; 6] = ["game", "black", "bar", "video", "chat", "other"];
        let named = || order_of(&all).into_iter().map(|i| NAMES[i]).collect::<Vec<_>>();
        let right_behind = || unsafe { GetWindow(game, GW_HWNDNEXT) }.ok() == Some(black);
        let up = || (is_topmost(game), is_topmost(black));
        let to_top = |hwnd| unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, Z_ONLY) }.unwrap();
        // SAFETY: windows of this thread, off every screen and never active.
        let steps = unsafe {
            SetWindowPos(black, None, area.left, area.top, 64, 36, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            for hwnd in [other, bar, video, chat, game] {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            for hwnd in [bar, video, chat] {
                to_top(hwnd);
            }
            SetWindowPos(game, Some(HWND_TOP), 0, 0, 0, 0, Z_ONLY).unwrap();
            stack(game, false);
            let shown = IsWindowVisible(black).as_bool();
            let mut steps = Vec::new();
            let mut step = |name| steps.push((name, named(), up(), right_behind()));
            step("down");
            raise(game, black, &[bar], area);
            step("up");
            raise(game, black, &[bar], area);
            step("up again");
            // The player clicks the taskbar, then the game.
            to_top(bar);
            stack(game, false);
            step("down, taskbar clicked");
            raise(game, black, &[bar], area);
            step("up, taskbar clicked");
            stack(game, false);
            SetWindowPos(other, Some(HWND_TOP), 0, 0, 0, 0, Z_ONLY).unwrap();
            step("down, covered");
            // No taskbar on this monitor.
            raise(game, black, &[], area);
            step("up, no taskbar");
            hide();
            (shown, steps)
        };
        // SAFETY: as above.
        let style = unsafe { GetWindowLongPtrW(black, GWL_EXSTYLE) } as u32;
        game_gone(other);
        let kept = backdrop().is_some();
        game_gone(game);
        let gone = backdrop().is_none() && !is(black.0 as usize) && CLOAKING.load(Ordering::Acquire) == 0;
        for hwnd in [game, bar, video, chat, other] {
            // SAFETY: windows of this thread.
            unsafe { DestroyWindow(hwnd) }.unwrap();
        }
        let (shown, steps) = steps;
        assert!(shown);
        let down = (false, false);
        let expected: [(&str, &[&str], (bool, bool)); 7] = [
            ("down", &["chat", "video", "bar", "game", "black", "other"], down),
            ("up", &["chat", "video", "game", "black", "bar", "other"], (true, true)),
            ("up again", &["chat", "video", "game", "black", "bar", "other"], (true, true)),
            ("down, taskbar clicked", &["bar", "chat", "video", "game", "black", "other"], down),
            ("up, taskbar clicked", &["chat", "video", "game", "black", "bar", "other"], (true, true)),
            ("down, covered", &["chat", "video", "bar", "other", "game", "black"], down),
            ("up, no taskbar", &["chat", "video", "bar", "game", "black", "other"], down),
        ];
        for ((name, order, up, right_behind), (expected_name, expected_order, expected_up)) in steps.iter().zip(expected) {
            assert_eq!((*name, &order[..], *up, *right_behind), (expected_name, expected_order, expected_up, true), "{steps:?}");
        }
        assert_eq!(style & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0, (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0);
        assert!(kept, "another window's end is not the game's");
        assert!(gone);
    }

    /// The game's window is cloaked, as when the player goes to another virtual desktop, and comes back.
    #[test]
    fn the_black_goes_away_with_the_games_virtual_desktop() {
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(hwnd: HWND, attribute: u32, value: *const u32, size: u32) -> i32;
        }
        /// `DWMWA_CLOAK`.
        const CLOAK: u32 = 13;
        let _alone = ONE_BACKDROP.lock().unwrap_or_else(|e| e.into_inner());
        let game = window(w!("test game"));
        let black = made().expect("a backdrop");
        GAME.store(game.0 as usize, Ordering::Release);
        // SAFETY: windows of this thread, off every screen; plain calls on them.
        let seen = unsafe {
            SetWindowPos(black, None, -30000, -30000, 64, 36, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            let _ = ShowWindow(game, SW_SHOWNOACTIVATE);
            let visible = || IsWindowVisible(black).as_bool();
            // Runs this thread's messages until `done`, two seconds at most; whether it was.
            let wait = |done: &mut dyn FnMut(&MSG) -> bool| {
                let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
                let mut msg = MSG::default();
                loop {
                    msg.message = 0;
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        if done(&msg) {
                            return true;
                        }
                        DispatchMessageW(&msg);
                    }
                    msg.message = 0;
                    if done(&msg) {
                        return true;
                    }
                    if std::time::Instant::now() > until {
                        return false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            let cloak = |on: u32| DwmSetWindowAttribute(game, CLOAK, &on, 4);
            stack(game, false);
            let before = visible();
            let set = cloak(1);
            let hidden = wait(&mut |_| !visible());
            // The game loses the focus after that: the black does not come back.
            stack(game, false);
            let stays_hidden = !visible();
            let unset = cloak(0);
            let asked = wait(&mut |msg| msg.hwnd == game && msg.message == crate::host::WM_APP_FIT);
            stack(game, false);
            let back = visible();
            game_gone(game);
            DestroyWindow(game).unwrap();
            (before, set, hidden, stays_hidden, unset, asked, back)
        };
        assert_eq!(seen, (true, 0, true, true, 0, true, true));
    }
}