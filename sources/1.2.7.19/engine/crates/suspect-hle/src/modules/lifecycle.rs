//! The title's life cycle. A console title is never told it is closing:
//! quitting it or launching a new game first suspends it (its suspend
//! routines run, and it has a second to save) and then ends the process.
//! Closing the title's window does the same here; a new launch then starts
//! `suspect` again, which waits for this process to be gone.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT, SetLastError, WPARAM,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{self as wm, HMENU};
use windows_sys::core::{PCSTR, PCWSTR};

use crate::{HleModule, hle_export};

type Routine = extern "system" fn(quiesced: u8, context: *mut c_void);

// Constrained-before-quiesced lifecycle delivery. A desktop host
// does not deliver the constrained notification on a title window close.
type Registration = (usize, Routine, usize);
struct Subscribers {
    entries: Vec<Registration>,
    running: Vec<(usize, ThreadId)>,
}
struct Notifications {
    subscribers: Mutex<Subscribers>,
    done: Condvar,
}
impl Notifications {
    const fn new() -> Self {
        Self { subscribers: Mutex::new(Subscribers { entries: Vec::new(), running: Vec::new() }), done: Condvar::new() }
    }

    fn register(&self, routine: Option<Routine>, context: *mut c_void, out: *mut usize) -> u32 {
        let Some(routine) = routine else { return ERROR_INVALID_PARAMETER };
        if out.is_null() { return ERROR_INVALID_PARAMETER; }
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut state = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the title provides room for its token; publish it before the callback can run.
        unsafe { out.write(id) };
        state.entries.push((id, routine, context as usize));
        0
    }

    fn unregister(&self, id: usize) {
        let me = std::thread::current().id();
        let mut state = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        state.entries.retain(|entry| entry.0 != id);
        while state.running.iter().any(|t| t.0 == id && t.1 != me) {
            state = self.done.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn notify(&self) {
        let ids: Vec<_> = self.subscribers.lock().unwrap_or_else(|e| e.into_inner()).entries.iter().map(|e| e.0).collect();
        let me = std::thread::current().id();
        for id in ids {
            let mut state = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
            let Some((_, routine, context)) = state.entries.iter().find(|e| e.0 == id).copied() else { continue };
            state.running.push((id, me));
            drop(state);
            routine(1, context as *mut c_void);
            let mut state = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(i) = state.running.iter().rposition(|v| *v == (id, me)) { state.running.swap_remove(i); }
            drop(state);
            self.done.notify_all();
        }
    }
}

static CONSTRAINED: Notifications = Notifications::new();
static ROUTINES: Notifications = Notifications::new();

fn constrain_then_suspend(constrained: &Notifications, suspend: &Notifications) {
    constrained.notify();
    suspend.notify();
}

#[cfg(test)]
mod suspend_tests {
    use super::*;

    #[test]
    fn constrain_precedes_quiesce_and_can_cancel_a_later_callback() {
        struct State { suspend: Notifications, cancel: usize, calls: Mutex<Vec<u8>> }
        extern "system" fn prepare(flag: u8, ctx: *mut c_void) {
            // SAFETY: these callbacks run on this test's thread while the state lives.
            let s = unsafe { &*ctx.cast::<State>() };
            s.calls.lock().unwrap().push(flag);
            s.suspend.unregister(s.cancel);
        }
        extern "system" fn save(flag: u8, ctx: *mut c_void) {
            // SAFETY: same caller-owned test context as `prepare`.
            unsafe { &*ctx.cast::<State>() }.calls.lock().unwrap().push(1 + flag);
        }
        let mut s = State { suspend: Notifications::new(), cancel: 0, calls: Default::default() };
        let ctx = std::ptr::from_mut(&mut s).cast();
        let constrained = Notifications::new();
        let mut id = 0;
        assert_eq!(constrained.register(Some(prepare), ctx, &mut id), 0);
        assert_eq!(s.suspend.register(Some(save), ctx, &mut s.cancel), 0);
        assert_eq!(s.suspend.register(Some(save), ctx, &mut id), 0);
        constrain_then_suspend(&constrained, &s.suspend);
        assert_eq!(*s.calls.lock().unwrap(), [1, 2]);
    }
}

/// How long the console lets suspend routines run before it ends the title.
const SUSPEND_DEADLINE: Duration = Duration::from_secs(1);

const ERROR_INVALID_PARAMETER: u32 = 87;

pub extern "system" fn RegisterAppStateChangeNotification(
    routine: Option<Routine>,
    context: *mut c_void,
    registration: *mut usize,
) -> u32 {
    ROUTINES.register(routine, context, registration)
}

pub extern "system" fn UnregisterAppStateChangeNotification(registration: usize) {
    ROUTINES.unregister(registration);
}

pub extern "system" fn RegisterAppConstrainedChangeNotification(
    routine: Option<Routine>, context: *mut c_void, registration: *mut usize,
) -> u32 {
    CONSTRAINED.register(routine, context, registration)
}

pub extern "system" fn UnregisterAppConstrainedChangeNotification(registration: usize) {
    CONSTRAINED.unregister(registration);
}

/// The window procedure each subclassed title window had before ours, keyed by
/// `hwnd as usize`. Kept in process-local storage rather than a Win32 window
/// property (`SetPropW`), because `SetPropW` allocates a global atom and fails
/// with `ERROR_NOT_ENOUGH_MEMORY` when the session's global atom table is
/// exhausted (#2155).
static TITLE_PROCS: LazyLock<Mutex<HashMap<usize, isize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub extern "system" fn CreateWindowExW(
    ex_style: u32,
    class: PCWSTR,
    name: PCWSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    let (x, y, width, height) = fit(parent, x, y, width, height);
    // SAFETY: the title's own arguments, forwarded (the size fitted).
    let hwnd = unsafe {
        wm::CreateWindowExW(
            ex_style, class, name, style, x, y, width, height, parent, menu, instance, param,
        )
    };
    suspect_gpu::title_window_made(hwnd as usize);
    hook(hwnd);
    hwnd
}

/// See [`CreateWindowExW`].
pub extern "system" fn CreateWindowExA(
    ex_style: u32,
    class: PCSTR,
    name: PCSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    let (x, y, width, height) = fit(parent, x, y, width, height);
    // SAFETY: the title's own arguments, forwarded (the size fitted).
    let hwnd = unsafe {
        wm::CreateWindowExA(
            ex_style, class, name, style, x, y, width, height, parent, menu, instance, param,
        )
    };
    suspect_gpu::title_window_made(hwnd as usize);
    hook(hwnd);
    hwnd
}

/// A console title sizes its window to its render target (
/// the title: 3840x2160 on a Series X), which can exceed the host's screen.
/// A top-level window larger than the work area is shrunk to fit, keeping
/// its proportions, and centred; what it shows is scaled to it (the swap
/// chain stretches). With another monitor than the primary one asked for
/// (`SUSPECT_MONITOR`) it opens in the middle of that one, whatever its size.
fn fit(parent: HWND, x: i32, y: i32, width: i32, height: i32) -> (i32, i32, i32, i32) {
    if parent.is_null()
        && let Some([left, top, right, bottom]) = suspect_gpu::monitor::chosen_place()
    {
        let to = in_the_middle(&RECT { left, top, right, bottom }, width, height);
        tracing::info!(width, height, ?to, "title window: opened on the monitor asked for");
        return to;
    }
    let mut area = RECT::default();
    // SAFETY: `area` receives the primary monitor's work area.
    let known =
        unsafe { wm::SystemParametersInfoW(wm::SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) };
    let fitted = fit_into(&area, width, height);
    if !parent.is_null() || known == 0 || fitted == (width, height) {
        return (x, y, width, height);
    }
    tracing::debug!(width, height, to = ?fitted, "title window: fitted to the screen");
    in_the_middle(&area, width, height)
}

/// The place in the middle of `area` of a window of `width` x `height`, made
/// smaller if it does not fit; one that leaves its size to Windows
/// (`CW_USEDEFAULT`) gets the corner of `area`.
fn in_the_middle(area: &RECT, width: i32, height: i32) -> (i32, i32, i32, i32) {
    let (w, h) = fit_into(area, width, height);
    if w <= 0 || h <= 0 {
        return (area.left, area.top, w, h);
    }
    let left = area.left + (area.right - area.left - w) / 2;
    let top = area.top + (area.bottom - area.top - h) / 2;
    (left, top, w, h)
}

/// `width` x `height` scaled down to fit `area`, or unchanged if it fits
/// (or is `CW_USEDEFAULT`).
fn fit_into(area: &RECT, width: i32, height: i32) -> (i32, i32) {
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 || aw <= 0 || ah <= 0 || (width <= aw && height <= ah) {
        return (width, height);
    }
    let scale = f64::min(
        f64::from(aw) / f64::from(width),
        f64::from(ah) / f64::from(height),
    );
    (
        (f64::from(width) * scale) as i32,
        (f64::from(height) * scale) as i32,
    )
}

#[cfg(test)]
mod place_tests {
    use super::*;

    /// A second monitor at the left of the primary one, with its taskbar.
    const SECOND: RECT = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };

    #[test]
    fn the_window_opens_inside_the_monitor_asked_for() {
        // One that fits keeps its size.
        assert_eq!(in_the_middle(&SECOND, 1280, 720), (-1600, 160, 1280, 720));
        // The render target of a Series X, larger than the screen, keeps its shape.
        let (x, y, w, h) = in_the_middle(&SECOND, 3840, 2160);
        assert_eq!((w, h), (1848, 1040));
        assert!(x >= SECOND.left && y >= SECOND.top && x + w <= SECOND.right && y + h <= SECOND.bottom, "{x},{y}");
        // A size left to Windows stays so.
        assert_eq!(in_the_middle(&SECOND, wm::CW_USEDEFAULT, 0), (-1920, 0, wm::CW_USEDEFAULT, 0));
    }

    #[test]
    fn a_child_window_and_the_primary_monitor_are_left_as_the_title_asks() {
        let parent = 1 as HWND;
        assert_eq!(fit(parent, 10, 20, 9000, 9000), (10, 20, 9000, 9000));
        if std::env::var_os("SUSPECT_MONITOR").is_none() {
            assert_eq!(fit(std::ptr::null_mut(), 10, 20, 320, 200), (10, 20, 320, 200));
        }
    }
}

/// Puts our procedure in front of the title's.
fn hook(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let ours = window_proc as *const () as isize;
    // SAFETY: a window this thread just created. The title's procedure is
    // recorded before installing `window_proc`, so every forwarded message
    // reaches it without relying on Win32 window properties (`SetPropW`).
    unsafe {
        let previous = wm::GetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC);
        if previous == 0 || previous == ours {
            return;
        }
        TITLE_PROCS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(hwnd as usize, previous);
        SetLastError(0);
        let replaced = wm::SetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC, ours);
        if replaced == 0 && GetLastError() != 0 {
            TITLE_PROCS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(hwnd as usize));
            tracing::warn!(
                hwnd = hwnd as usize,
                error = %std::io::Error::last_os_error(),
                "title window: failed to install window procedure; leaving original intact"
            );
            return;
        }
        if replaced != 0 && replaced != previous && replaced != ours {
            TITLE_PROCS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(hwnd as usize, replaced);
        }
    }
    // SAFETY: a window this thread just created, and a text ended with a NUL.
    unsafe {
        if wm::GetParent(hwnd).is_null() {
            wm::SetWindowTextW(hwnd, suspect_gpu::branding::window_title_wide().as_ptr());
            set_icon(hwnd);
        }
    }
    super::theme::apply(hwnd);
    detach_ime(hwnd);
    start_pgo_stop_watcher();
}

/// Gives the title's window the program's icon, its resource 1 (`apps/suspect/build.rs`), as it is drawn for the two
/// sizes Windows shows it in at the window's DPI: one alone for both is resized, and the small one comes out blurred.
fn set_icon(hwnd: HWND) {
    // (Not by the features of `windows-sys`: another one renames every function the profile of a release goes by.)
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDpiForWindow(hwnd: HWND) -> u32;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    }
    /// Those loaded so far, by their size: never destroyed, for a window uses them as long as it is there.
    static LOADED: Mutex<Vec<(i32, LPARAM)>> = Mutex::new(Vec::new());
    // SAFETY: a resource of this program by its number; the window is one of this thread's.
    unsafe {
        let program = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let dpi = GetDpiForWindow(hwnd).max(96);
        for (kind, metric) in [(wm::ICON_SMALL, wm::SM_CXSMICON), (wm::ICON_BIG, wm::SM_CXICON)] {
            let size = GetSystemMetricsForDpi(metric, dpi);
            let icon = {
                let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
                match loaded.iter().find(|(of, _)| *of == size) {
                    Some(&(_, icon)) => icon,
                    None => {
                        // Not LR_SHARED: it may answer with one of another size.
                        let icon = wm::LoadImageW(program, std::ptr::without_provenance(1), wm::IMAGE_ICON, size, size, wm::LR_DEFAULTCOLOR) as LPARAM;
                        loaded.push((size, icon));
                        icon
                    }
                }
            };
            if icon != 0 {
                wm::SendMessageW(hwnd, wm::WM_SETICON, kind as WPARAM, icon);
            }
        }
    }
}

fn start_pgo_stop_watcher() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let Ok(path) = std::env::var("SUSPECT_PGO_STOP_FILE") else {
            return;
        };
        let path = path.trim().to_owned();
        if path.is_empty() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("pgo-stop-watch".into())
            .spawn(move || {
                let p = std::path::Path::new(&path);
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    if p.exists() {
                        tracing::info!(path = %path, "PGO: stop file detected, triggering clean end_title()");
                        end_title("pgo stop file", Box::new(|| {}));
                        break;
                    }
                }
            });
    });
}

/// Detaches the Windows IME from `hwnd` so CJK input methods (MS Pinyin,
/// Sogou, etc.) never pop up candidate boxes or intercept WASD/Shift keys
/// during gameplay. Opt out with `SUSPECT_IME_DETACH=0`.
fn detach_ime(hwnd: HWND) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let enabled = *ENABLED.get_or_init(|| {
        std::env::var("SUSPECT_IME_DETACH").ok().as_deref().map(str::trim) != Some("0")
    });
    if !enabled || hwnd.is_null() {
        return;
    }
    #[link(name = "imm32")]
    unsafe extern "system" {
        fn ImmAssociateContextEx(hwnd: HWND, himc: *mut c_void, flags: u32) -> i32;
    }
    // SAFETY: `hwnd` is a valid window handle on this thread; passing a null
    // HIMC with flags=0 detaches the IME only from this window.
    unsafe {
        let _ = ImmAssociateContextEx(hwnd, std::ptr::null_mut(), 0);
    }
}

extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // A user close (close button, Alt+F4, window or taskbar menu); a
    // console title never sees one, nor a WM_CLOSE from it.
    if message == wm::WM_SYSCOMMAND && wparam & 0xFFF0 == wm::SC_CLOSE as usize {
        end_title("window closed", Box::new(|| {}));
        return 0;
    }
    // Alt or F10 puts a window into menu mode: the system runs a modal menu
    // loop on the thread that owns the window, which is the title's. The
    // title then stops (no frames, no input) until a key ends the loop, and
    // nothing shows it, since the window has no menu bar;
    // the title aborts itself about half a minute later. A console has no window
    // menu. The mouse still opens it from the title bar.
    if message == wm::WM_SYSCOMMAND && wparam & 0xFFF0 == wm::SC_KEYMENU as usize {
        return 0;
    }
    // Alt+Enter is the layer's (a console title has no such key): the
    // window the picture is shown in becomes a borderless one over its
    // monitor, or goes back.
    if matches!(message, wm::WM_DISPLAYCHANGE | wm::WM_MOVE) {
        suspect_gpu::dlssfg::display_changed();
    }
    if message == wm::WM_SETTINGCHANGE {
        super::theme::apply_for_setting(hwnd, lparam);
    }
    // SAFETY: a query of the window this message is for.
    if message == wm::WM_DPICHANGED && unsafe { wm::GetParent(hwnd) }.is_null() {
        set_icon(hwnd);
    }
    if message == wm::WM_SETFOCUS {
        detach_ime(hwnd);
    }
    // Ahead of Alt+Enter's, which may answer the message itself.
    if message == wm::WM_ACTIVATEAPP {
        suspect_core::shortcuts::window_in_front(wparam != 0);
    }
    if !super::gameinput::script::physical_input_locked()
        && suspect_gpu::alt_enter(hwnd, message, wparam, lparam)
    {
        return 0;
    }
    if super::gameinput::mouse::handle_window_message(hwnd, message, wparam, lparam) {
        return isize::from(message == wm::WM_SETCURSOR);
    }
    if message == wm::WM_NCDESTROY {
        suspect_gpu::title_window_gone(hwnd as usize);
    }
    let title = {
        let mut procs = TITLE_PROCS.lock().unwrap_or_else(|e| e.into_inner());
        if message == wm::WM_NCDESTROY {
            procs.remove(&(hwnd as usize))
        } else {
            procs.get(&(hwnd as usize)).copied()
        }
    };
    // SAFETY: `title` is the procedure or Win32 ANSI/Unicode call-proc token
    // saved by `hook`. Fall back to `DefWindowProcW` if absent rather than
    // calling `CallWindowProcW(NULL, ...)`.
    unsafe {
        match title.filter(|&p| p != 0) {
            Some(proc) => {
                let proc = std::mem::transmute::<isize, wm::WNDPROC>(proc);
                wm::CallWindowProcW(proc, hwnd, message, wparam, lparam)
            }
            None => wm::DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

static ENDING: AtomicBool = AtomicBool::new(false);

/// Whether the title is being ended ([`end_title`]): what it lets go of from
/// then on, its audio output among it, is no fault to warn of.
pub fn ending() -> bool {
    ENDING.load(Ordering::SeqCst)
}

/// Suspends the title as the console does when it ends it, runs `then`
/// (once), then ends the process. Returns at once; later calls do nothing.
pub(crate) fn end_title(why: &'static str, then: Box<dyn FnOnce() + Send>) {
    if ENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    tracing::info!("title: constraining then suspending ({why})");
    // Whoever comes first (the routines or the deadline) runs `then`; the
    // other waits for it, so the process never ends halfway through.
    let then = std::sync::Arc::new(Mutex::new(Some(then)));
    let finish = move |how: &str| {
        let mut then = then.lock().unwrap_or_else(|e| e.into_inner());
        tracing::info!("title: ending ({how})");
        if let Some(then) = then.take() {
            then();
        }
        end();
    };
    let late = finish.clone();
    // Not on the calling thread: titles hand the suspend to their window
    // thread and wait for it inside the routine.
    std::thread::spawn(move || {
        suspect_tracy::thread_name("suspect: title suspend routines");
        super::placement::title_thread();
        constrain_then_suspend(&CONSTRAINED, &ROUTINES);
        finish("suspended");
    });
    std::thread::spawn(move || {
        std::thread::sleep(SUSPEND_DEADLINE);
        late("did not finish suspending in time");
    });
}

/// Set in the environment of a relaunched `suspect`: an inherited handle
/// of the process it replaces.
const RELAUNCHED_FROM: &str = "SUSPECT_RELAUNCHED_FROM";

/// `exe` with `args`. What this run set in the environment from the settings
/// file is left out: the new one reads the file again, with what was changed
/// since (the window mode of Alt+Enter, the rows of F10).
fn relaunch_command(exe: &std::path::Path, args: &[std::ffi::OsString]) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    command.args(args);
    crate::settings::remove_menu_env_on(&mut command);
    command
}

#[cfg(test)]
mod relaunch_tests {
    use super::relaunch_command;

    #[test]
    fn a_relaunched_title_reads_the_settings_file_again() {
        const VAR: &str = "SUSPECT_TEST_RELAUNCH_MODE";
        crate::settings::set_by_menu(VAR);
        let command = relaunch_command(std::path::Path::new("suspect.exe"), &["run".into(), "title.exe".into()]);
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["run", "title.exe"]);
        assert!(command.get_envs().any(|(name, value)| name == VAR && value.is_none()), "{command:?}");
    }
}

/// Starts `suspect` again with `args` (after the title has suspended); the
/// new process waits until this one has ended.
pub(crate) fn relaunch(args: Vec<std::ffi::OsString>) {
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    let mut me: HANDLE = std::ptr::null_mut();
    // SAFETY: an inheritable duplicate of our own process handle.
    let duplicated = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            GetCurrentProcess(),
            GetCurrentProcess(),
            &mut me,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    } != 0;
    let spawned = std::env::current_exe().and_then(|exe| {
        let mut command = relaunch_command(&exe, &args);
        if duplicated {
            command.env(RELAUNCHED_FROM, (me as usize).to_string());
        }
        command.spawn()
    });
    match spawned {
        Ok(child) => tracing::info!(pid = child.id(), ?args, "relaunch: started"),
        Err(e) => tracing::warn!(%e, "relaunch: failed, the title just ends"),
    }
}

/// In a relaunched `suspect`: waits (30 s at most) for the process it
/// replaces to be gone, so the two never share the title's files.
pub fn wait_for_previous() {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let Some(handle) = std::env::var(RELAUNCHED_FROM)
        .ok()
        .and_then(|h| h.parse::<usize>().ok())
    else {
        return;
    };
    // SAFETY: removing our own variable before any other thread reads it.
    unsafe { std::env::remove_var(RELAUNCHED_FROM) };
    let handle = handle as HANDLE;
    // SAFETY: the inherited process handle the previous process gave us.
    unsafe {
        WaitForSingleObject(handle, 30_000);
        CloseHandle(handle);
    }
}

static BEFORE_EXIT: std::sync::OnceLock<extern "C" fn()> = std::sync::OnceLock::new();

/// Register optional title-exit reporting before guest code runs.
pub fn before_exit(callback: extern "C" fn()) {
    let _ = BEFORE_EXIT.set(callback);
}

static EXIT_SUMMARIES: Mutex<Vec<fn()>> = Mutex::new(Vec::new());

/// Registers a summary logged when the title exits, before the logs are flushed.
pub fn log_at_exit(summary: fn()) {
    let mut summaries = EXIT_SUMMARIES.lock().unwrap_or_else(|e| e.into_inner());
    if !summaries.iter().any(|known| std::ptr::fn_addr_eq(*known, summary)) {
        summaries.push(summary);
    }
}

pub(crate) fn report_exit(code: u32) {
    suspect_core::shortcuts::put_back_for_good();
    let summaries = EXIT_SUMMARIES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for summary in summaries {
        summary();
    }
    if let Some(callback) = BEFORE_EXIT.get() {
        callback();
    }
    suspect_gpu::nr::session_ended(code);
    crate::settings::boot::release_lock();
}

fn end() {
    // First: whatever below stalls or fails, Windows has its keyboard shortcuts back.
    suspect_core::shortcuts::put_back_for_good();
    // Release any stiff DualSense triggers and stop pad rumble before terminating.
    super::gameinput::shutdown();
    // Stop live settings inbox poller and flush any coalesced settings writes before terminating.
    crate::settings::inbox::stop();
    if let Err(error) = crate::settings::unified_config::flush_unified_writes_sync() {
        tracing::warn!(%error, "lifecycle: final suspect.toml flush failed");
    }
    crate::settings::boot::release_lock();
    // Drain async frame-meter reports before saving caches or flushing logs.
    suspect_gpu::finish_meter_reports();
    // Restore Windows HDR state if hdrauto enabled it for this run.
    suspect_gpu::hdrauto::restore();
    // Compiled host pipelines kept for the next run.
    suspect_gpu::pipeline::save_pipeline_cache();
    super::xgamesave::drain_on_exit();
    write_profile();
    suspect_gpu::nvtex_store::shutdown();
    report_exit(0);
    let clean = suspect_gpu::on_wine() && prepare_clean_exit();
    suspect_core::logging::flush(suspect_core::logging::FLUSH_LIMIT);
    if clean {
        // SAFETY: ends this process with its libraries' and the host's exit
        // routines, where NVIDIA's driver for Linux writes its shader cache.
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(end_quietly));
            windows_sys::Win32::System::Threading::ExitProcess(0)
        };
    }
    // SAFETY: ends this process, as the console ends a suspended title.
    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

/// A fault in a library's exit routine is no crash of the title, which has
/// ended: no report, no dump.
unsafe extern "system" fn end_quietly(
    _: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    // SAFETY: ends this process, as `end` does.
    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
    0
}

/// How long `ExitProcess` may take before the watchdog ends the process with
/// `TerminateProcess`. A relaunched `suspect` waits 30 s for this one.
const CLEAN_EXIT_MOST: Duration = Duration::from_secs(20);

/// Under Wine: whether `end` ends the process with `ExitProcess` instead of
/// `TerminateProcess`, for the sake of NVIDIA's driver. Only when asked
/// (`SUSPECT_CLEAN_EXIT=1`): an exit routine that stalls leaves the process
/// behind without a window ([`watch_exit`]), and nobody has tried it on Linux.
/// Adapted from VODKA 479e0db (HombaGay420, VODKA #3844), where it is on.
fn clean_exit(switch: Option<&str>) -> bool {
    switch.map(str::trim) == Some("1")
}

/// Decides for `ExitProcess` and gets ready for it: the windows go first,
/// since the exit can take long, and a watchdog starts. False: end with
/// `TerminateProcess`, as ever.
fn prepare_clean_exit() -> bool {
    let nvidia = suspect_gpu::host_started() && suspect_gpu::adapter_info().is_some_and(|(vendor, _)| vendor == 0x10de);
    let swap_chain_held = suspect_gpu::dlssfg::swap_chain_held();
    let switch = std::env::var("SUSPECT_CLEAN_EXIT").ok();
    let clean = clean_exit(switch.as_deref());
    tracing::info!(nvidia, swap_chain_held, ?switch, "title: ending with {}", if clean { "ExitProcess" } else { "TerminateProcess" });
    if !clean {
        return false;
    }
    if let Err(error) = watch_exit(CLEAN_EXIT_MOST) {
        tracing::warn!(%error, "title: no watchdog for ExitProcess, ending with TerminateProcess");
        return false;
    }
    hide_windows();
    true
}

/// Ends the process with `TerminateProcess` if `ExitProcess` has not done so
/// after `most`. It covers a stall before `ExitProcess` ends the other
/// threads (one at the loader lock); after that this thread is gone too.
fn watch_exit(most: Duration) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("suspect: exit watchdog".into())
        .spawn(move || {
            std::thread::sleep(most);
            // SAFETY: ends this process, as `end` does without a clean exit.
            unsafe { TerminateProcess(GetCurrentProcess(), 0) };
        })
        .map(drop)
}

/// Hides this process's visible top-level windows. Those of other threads
/// are only asked to go (their thread may be busy), so this waits a moment
/// for them.
fn hide_windows() {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    unsafe extern "system" fn collect(hwnd: HWND, windows: LPARAM) -> i32 {
        let mut process = 0u32;
        // SAFETY: a window `EnumWindows` gave; `windows` is the `Vec` below.
        unsafe {
            wm::GetWindowThreadProcessId(hwnd, &mut process);
            if process == GetCurrentProcessId() && wm::IsWindowVisible(hwnd) != 0 {
                (*(windows as *mut Vec<HWND>)).push(hwnd);
            }
        }
        1
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `collect` only pushes to `windows`, which outlives the call;
    // the rest are plain calls on windows of this process.
    unsafe {
        wm::EnumWindows(Some(collect), &raw mut windows as LPARAM);
        for &hwnd in &windows {
            wm::ShowWindowAsync(hwnd, wm::SW_HIDE);
        }
        for _ in 0..25 {
            if windows.iter().all(|&hwnd| wm::IsWindowVisible(hwnd) == 0) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

std::arch::global_asm!(
    ".pushsection .drectve,\"yni\"",
    ".ascii \" /ALTERNATENAME:__llvm_profile_write_file=suspect_pgo_write_noop \"",
    ".ascii \" /ALTERNATENAME:__llvm_profile_reset_counters=suspect_pgo_reset_noop \"",
    ".popsection",
);

const NOT_INSTRUMENTED: std::ffi::c_int = std::ffi::c_int::MIN;

#[unsafe(no_mangle)]
extern "C" fn suspect_pgo_write_noop() -> std::ffi::c_int {
    NOT_INSTRUMENTED
}

static PGO_RESET_NOOP_HIT: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
extern "C" fn suspect_pgo_reset_noop() {
    PGO_RESET_NOOP_HIT.store(true, Ordering::Relaxed);
}

/// Resets LLVM PGO instrumentation counters to zero if this binary was built
/// with `-Cprofile-generate`. Returns `true` when real compiler-rt counters
/// were reset and `false` on an uninstrumented build (COFF `/ALTERNATENAME` noop).
pub fn reset_pgo_counters() -> bool {
    unsafe extern "C" {
        fn __llvm_profile_reset_counters();
    }
    // SAFETY: Linked either to compiler-rt `__llvm_profile_reset_counters`
    // under `-Cprofile-generate` or to `suspect_pgo_reset_noop` via `.drectve`.
    unsafe { __llvm_profile_reset_counters() };
    !PGO_RESET_NOOP_HIT.load(Ordering::Relaxed)
}

fn write_counters() -> Option<std::ffi::c_int> {
    unsafe extern "C" {
        fn __llvm_profile_write_file() -> std::ffi::c_int;
    }
    Some(unsafe { __llvm_profile_write_file() }).filter(|&rc| rc != NOT_INSTRUMENTED)
}

fn write_profile() {
    static PGO_FLUSHED: AtomicBool = AtomicBool::new(false);
    if PGO_FLUSHED.swap(true, Ordering::SeqCst) {
        return;
    }
    match write_counters() {
        Some(rc) => tracing::info!(
            rc,
            "pgo-flush: __llvm_profile_write_file() completed before TerminateProcess"
        ),
        None => tracing::debug!("pgo-flush: noop, this build is not instrumented"),
    }
}

pub(crate) fn module() -> HleModule {
    suspect_gpu::on_pgo_reset(reset_pgo_counters);
    HleModule {
        name: "lifecycle",
        dlls: &[
            "api-ms-win-core-psm-appnotify-*",
            "ext-ms-win-rtcore-ntuser-window-*",
        ],
        exports: vec![
            hle_export!(RegisterAppStateChangeNotification),
            hle_export!(UnregisterAppStateChangeNotification),
            hle_export!(RegisterAppConstrainedChangeNotification),
            hle_export!(UnregisterAppConstrainedChangeNotification),
            hle_export!(CreateWindowExW),
            hle_export!(CreateWindowExA),
        ],
    }
}

#[cfg(test)]
mod pgo_noop_tests {
    use super::*;

    #[test]
    fn a_build_without_counters_links_and_has_none_to_write_or_reset() {
        assert_eq!(write_counters(), None);
        assert!(!reset_pgo_counters());
    }
}

#[cfg(test)]
mod clean_exit_tests {
    use super::{clean_exit, watch_exit};
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Duration;
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, ExitProcess, FlsAlloc, FlsSetValue};

    /// Where the second process stalls.
    const STALL: &str = "LIFECYCLE_TEST_STALL";

    #[test]
    fn only_the_switch_ends_with_exit_process() {
        assert!(clean_exit(Some("1")));
        assert!(clean_exit(Some(" 1 ")));
        for off in [None, Some(""), Some("0"), Some("junk")] {
            assert!(!clean_exit(off), "{off:?}");
        }
    }

    /// Longer than the test below looks, and not for ever if it fails.
    fn stall() {
        std::thread::sleep(Duration::from_secs(30));
    }

    unsafe extern "system" fn exit_routine(_: *const c_void) {
        stall();
    }

    /// The second process of the test below. Without its variable it has
    /// nothing to do.
    #[test]
    fn the_second_process_of_a_test() {
        let Ok(at) = std::env::var(STALL) else { return };
        watch_exit(Duration::from_millis(200)).unwrap();
        if at == "exit routine" {
            // SAFETY: a slot of this thread, whose routine runs in
            // `ExitProcess`, when the watchdog's thread is gone.
            unsafe {
                assert_ne!(FlsSetValue(FlsAlloc(Some(exit_routine)), std::ptr::dangling()), 0);
                ExitProcess(0);
            }
        }
        stall();
    }

    /// Why the clean exit is not on by itself.
    #[test]
    fn the_watchdog_ends_a_stall_before_the_exit_routines_but_not_in_one() {
        let mut stalled = ["before", "exit routine"].map(|at| {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "modules::lifecycle::clean_exit_tests::the_second_process_of_a_test", "--nocapture"])
                .env(STALL, at)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .unwrap()
        });
        std::thread::sleep(Duration::from_secs(4));
        let ended = stalled.each_mut().map(|process| process.try_wait().unwrap().is_some());
        for process in &mut stalled {
            let _ = process.kill();
            let _ = process.wait();
        }
        assert_eq!(ended, [true, false]);
    }
}

#[cfg(test)]
mod ending_tests {
    use super::{end_title, ending};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CHILD: &str = "LIFECYCLE_TEST_ENDING";
    const NAME: &str = "modules::lifecycle::ending_tests::the_title_is_ending_from_its_end_on_and_not_before";

    #[test]
    fn the_title_is_ending_from_its_end_on_and_not_before() {
        if std::env::var_os(CHILD).is_none() {
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env(CHILD, "1")
                .stdin(Stdio::null())
                .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&child.stdout) + String::from_utf8_lossy(&child.stderr);
            assert_eq!(child.status.code(), Some(7), "{said}");
            return;
        }
        assert!(!ending());
        // Leaves before `end`: a test writes nothing of the player's.
        end_title("test", Box::new(|| std::process::exit(if ending() { 7 } else { 8 })));
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}

#[cfg(test)]
mod wndproc_tests {
    use super::*;
    use std::ffi::CString;
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, GetUpdateRect, InvalidateRect, PAINTSTRUCT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
    use windows_sys::core::w;

    const CUSTOM_MSG: u32 = wm::WM_APP + 0x42;
    static PAINT_COUNT: AtomicUsize = AtomicUsize::new(0);
    static CUSTOM_COUNT: AtomicUsize = AtomicUsize::new(0);

    extern "system" fn ansi_title_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == wm::WM_PAINT {
            PAINT_COUNT.fetch_add(1, Ordering::SeqCst);
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: valid HWND inside WM_PAINT.
            unsafe {
                BeginPaint(hwnd, &mut ps);
                EndPaint(hwnd, &ps);
            }
            return 0;
        }
        if message == CUSTOM_MSG {
            CUSTOM_COUNT.fetch_add(1, Ordering::SeqCst);
            return 0x1234;
        }
        // SAFETY: forwarding unhandled messages to the ANSI default procedure.
        unsafe { wm::DefWindowProcA(hwnd, message, wparam, lparam) }
    }

    #[test]
    fn subclassed_ansi_window_forwards_paint_and_cleans_up_without_window_props() {
        PAINT_COUNT.store(0, Ordering::SeqCst);
        CUSTOM_COUNT.store(0, Ordering::SeqCst);

        let class_name = CString::new(format!("suspect_lifecycle_test_{}", std::process::id())).unwrap();
        // SAFETY: registering a temporary ANSI window class for this test process.
        let instance = unsafe { GetModuleHandleA(std::ptr::null()) };
        let wc = wm::WNDCLASSA {
            lpfnWndProc: Some(ansi_title_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr().cast(),
            ..Default::default()
        };
        let atom = unsafe { wm::RegisterClassA(&wc) };
        assert_ne!(atom, 0, "RegisterClassA failed: {}", std::io::Error::last_os_error());

        // CreateWindowExA hooks the window via `hook(hwnd)` and produces a
        // Win32 ANSI->Unicode call-proc handle from `GetWindowLongPtrW`.
        let hwnd = CreateWindowExA(
            0,
            class_name.as_ptr().cast(),
            c"suspect-test".as_ptr().cast(),
            wm::WS_OVERLAPPEDWINDOW,
            0,
            0,
            64,
            64,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        assert!(!hwnd.is_null(), "CreateWindowExA failed: {}", std::io::Error::last_os_error());

        // The picture goes to the windows noted here, not to a mod's.
        assert!(suspect_gpu::is_title_window(hwnd as usize));

        // Must not depend on `SetPropW(hwnd, L"suspect.wndproc", ...)`.
        // SAFETY: querying property on a live HWND we own.
        assert!(unsafe { wm::GetPropW(hwnd, w!("suspect.wndproc")) }.is_null());

        // Invalidate and dispatch WM_PAINT: must reach `ansi_title_proc` and
        // clear the pending update region.
        // SAFETY: valid HWND we own.
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            wm::SendMessageW(hwnd, wm::WM_PAINT, 0, 0);
        }
        assert_eq!(PAINT_COUNT.load(Ordering::SeqCst), 1);
        let mut rect = RECT::default();
        // SAFETY: valid HWND we own.
        assert_eq!(unsafe { GetUpdateRect(hwnd, &mut rect, 0) }, 0, "update region must be validated");

        // Custom message reaches the original ANSI procedure.
        // SAFETY: valid HWND we own.
        assert_eq!(unsafe { wm::SendMessageW(hwnd, CUSTOM_MSG, 0, 0) }, 0x1234);
        assert_eq!(CUSTOM_COUNT.load(Ordering::SeqCst), 1);

        // Hooking the same window a second time must be a no-op (no recursion).
        hook(hwnd);
        // SAFETY: valid HWND we own.
        assert_eq!(unsafe { wm::SendMessageW(hwnd, CUSTOM_MSG, 0, 0) }, 0x1234);
        assert_eq!(CUSTOM_COUNT.load(Ordering::SeqCst), 2);

        // Destroying the window removes its entry on WM_NCDESTROY.
        // SAFETY: valid HWND we own.
        assert_ne!(unsafe { wm::DestroyWindow(hwnd) }, 0);
        assert!(
            !TITLE_PROCS.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&(hwnd as usize)),
            "WM_NCDESTROY must remove the TITLE_PROCS entry"
        );
        assert!(!suspect_gpu::is_title_window(hwnd as usize), "a destroyed window is no longer the title's");

        // SAFETY: unregistering our test class after its window is destroyed.
        unsafe { wm::UnregisterClassA(class_name.as_ptr().cast(), instance) };
    }
}

#[cfg(test)]
mod exit_summary_tests {
    use super::*;

    static REPORTS: Mutex<()> = Mutex::new(());
    static SUMMARIES: AtomicUsize = AtomicUsize::new(0);
    static LOGGED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    fn summary() {
        SUMMARIES.fetch_add(1, Ordering::SeqCst);
    }

    fn logged() -> Vec<&'static str> {
        LOGGED.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn log(name: &'static str) {
        LOGGED.lock().unwrap_or_else(|e| e.into_inner()).push(name);
    }

    fn first() {
        log("first");
    }

    fn second() {
        log("second");
    }

    fn third() {
        log("third");
    }

    #[test]
    fn every_registered_summary_is_logged_once_per_exit_report_in_the_order_registered() {
        let _reports = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
        log_at_exit(first);
        log_at_exit(second);
        log_at_exit(first);
        log_at_exit(third);
        report_exit(0);
        assert_eq!(logged(), ["first", "second", "third"]);
        report_exit(0);
        assert_eq!(logged(), ["first", "second", "third", "first", "second", "third"]);
    }

    #[test]
    fn the_registered_summary_is_logged_on_every_exit_report() {
        let _reports = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
        log_at_exit(summary);
        let before = SUMMARIES.load(Ordering::SeqCst);
        report_exit(0);
        assert_eq!(SUMMARIES.load(Ordering::SeqCst), before + 1);
    }
}
