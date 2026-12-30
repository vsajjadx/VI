//! The end of a crash: the process ends, whatever else is stuck
//! (`SUSPECT_CRASH_EXIT_S`, 15 s unless set; `0`: left to the title's filter
//! and Windows, as before).
//!
//! After our report the title's own unhandled-exception filter runs. It waits
//! for things that may never come on a PC (its upload, a lock of a stuck
//! thread), and with no limit the game stayed on screen, "not responding",
//! until the player ended it.
//!
//! The order: the report and the dump are written, then the time starts, then
//! the title's filter runs. When it returns the process ends at once; when it
//! does not, a thread of ours ends it. The report can hang too (on stderr's
//! lock, say), so an end is due before it already, later by the time a dump may
//! take ([`REPORT_LIMIT`]). Our thread starts with the handlers: one made in a
//! crash could wait for good for the loader's lock. It allocates nothing at the
//! end, for the heap's lock may be held by whoever is stuck.
//!
//! Not covered: the first-chance line of `crash::handler`, printed before any
//! filter runs, when nobody knows yet whether the exception ends the process.

use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId, TerminateProcess};

use crate::crash::{EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH};

/// Seconds the title's filter gets when `SUSPECT_CRASH_EXIT_S` does not say.
const DEFAULT_GRACE_S: u32 = 15;

/// What the report gets beyond that time: the longest wait for the dump and for
/// the log's writer.
const REPORT_LIMIT: Duration = crate::minidump::WAIT_LIMIT.saturating_add(suspect_core::logging::FLUSH_LIMIT);

/// An unhandled-exception filter, as the title registers its own.
pub type TitleFilter = unsafe extern "system" fn(*const EXCEPTION_POINTERS) -> i32;

/// The end that is due while the report is written or the title's filter runs.
struct Due {
    at: Instant,
    code: u32,
    /// The crash log, opened beforehand, and what to add to it.
    last_words: Option<(File, String)>,
}

static DUE: Mutex<Option<Due>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();
/// The thread whose crash ends the process: the first one. 0: none.
static CRASHED: AtomicU32 = AtomicU32::new(0);
/// Set by [`start`]. `None`: the switch is off, or the thread did not start.
static GRACE: OnceLock<Option<Duration>> = OnceLock::new();

/// `SUSPECT_CRASH_EXIT_S`: whole seconds, at most 600; 0 is off.
fn grace_from(value: Option<&str>) -> u32 {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(DEFAULT_GRACE_S).min(600)
}

/// Starts the thread that ends the process; before any title code runs.
pub(crate) fn start() {
    GRACE.get_or_init(|| {
        let seconds = grace_from(std::env::var("SUSPECT_CRASH_EXIT_S").ok().as_deref());
        if seconds == 0 {
            return None;
        }
        let started = std::thread::Builder::new().name("suspect-crash-exit".into()).stack_size(128 << 10).spawn(watch);
        started.is_ok().then_some(Duration::from_secs(seconds.into()))
    });
}

fn due() -> MutexGuard<'static, Option<Due>> {
    DUE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The thread: waits for an end that is due, and brings it.
fn watch() {
    let mut now_due = due();
    loop {
        let left = now_due.as_ref().map(|end| end.at.saturating_duration_since(Instant::now()));
        now_due = match left {
            None => CHANGED.wait(now_due).unwrap_or_else(|e| e.into_inner()),
            Some(left) if left.is_zero() => break,
            Some(left) => CHANGED.wait_timeout(now_due, left).unwrap_or_else(|e| e.into_inner()).0,
        };
    }
    let Some(end) = now_due.as_mut() else { return };
    // Not to stderr: a write to a console can block.
    if let Some((log, line)) = &mut end.last_words {
        let _ = log.write_all(line.as_bytes());
    }
    terminate(end.code)
}

/// Ends the process now: no exit functions and no detach code, which could wait
/// for a lock of a stuck thread.
fn terminate(code: u32) -> ! {
    // SAFETY: our own process.
    unsafe { TerminateProcess(GetCurrentProcess(), code) };
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The process ends `limit` from now with `code`, if `what` has not ended by
/// then. It takes the place of an end that is due already.
fn end_after(limit: Duration, code: u32, what: &str) {
    let at = Instant::now() + limit;
    due().get_or_insert(Due { at, code, last_words: None }).at = at;
    CHANGED.notify_all();
    // Only now, with the end due: the heap and the file can make us wait too.
    let line = format!("  {what} did not end within {} s: the process was ended (SUSPECT_CRASH_EXIT_S)\n", limit.as_secs());
    let words = crate::crash::crash_log().map(|log| (log, line));
    // The old words are let go after the lock, which our thread needs.
    let old = due().as_mut().map(|end| std::mem::replace(&mut end.last_words, words));
    drop(old);
}

/// The title's filter took the exception back: the process goes on.
fn take_back() {
    let taken = due().take();
    CHANGED.notify_all();
    drop(taken);
    CRASHED.store(0, Ordering::SeqCst);
}

/// The exception's code, which the process ends with; never 0, a good end.
///
/// # Safety
/// `info`, if not null, points at the exception being dispatched.
unsafe fn code_of(info: *const EXCEPTION_POINTERS) -> u32 {
    // SAFETY: as the caller says; a null record has no code.
    unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) }
        .map_or(1, |record| record.ExceptionCode as u32)
        .max(1)
}

/// What an unhandled-exception filter does: reports the crash
/// ([`crate::report_unhandled`]), lets the title's own filter run for a limited
/// time, and ends the process. It returns only when that filter takes the
/// exception back, or with the switch off (then with the filter's answer).
///
/// # Safety
/// `info` comes from the system, for an exception being dispatched on this
/// thread; `title` is the filter the title registered.
pub unsafe fn end_unhandled(info: *const EXCEPTION_POINTERS, title: Option<TitleFilter>) -> i32 {
    let grace = GRACE.get().copied().flatten();
    // SAFETY: a plain query.
    let thread = unsafe { GetCurrentThreadId() };
    let claim = || CRASHED.compare_exchange(0, thread, Ordering::SeqCst, Ordering::SeqCst);
    let first = grace.is_some().then(claim);
    // A crash while this thread was in one of its own: the outer one is not
    // over, and its end stays due.
    let nested = first == Some(Err(thread));
    // SAFETY: forwarded from the caller.
    let code = unsafe { code_of(info) };
    if let (Some(grace), Some(Ok(_))) = (grace, first) {
        end_after(grace + REPORT_LIMIT, code, "the crash report");
    }
    // SAFETY: forwarded from the caller.
    unsafe { crate::report_unhandled(info) };
    suspect_core::logging::flush(Duration::from_secs(2));
    if grace.is_some() && !nested && first != Some(Ok(0)) {
        // Another thread crashed first and may still be writing its report or
        // dump, which our end would cut. It ends the process, for which a time
        // is set, or goes on.
        while claim().is_err() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if let Some(grace) = grace.filter(|_| !nested) {
        end_after(grace, code, "the title's own crash handler");
    }
    // SAFETY: the title registered it for exceptions such as this one.
    let answer = title.map_or(EXCEPTION_CONTINUE_SEARCH, |title| unsafe { title(info) });
    if grace.is_none() {
        return answer;
    }
    if answer == EXCEPTION_CONTINUE_EXECUTION {
        if !nested {
            take_back();
        }
        return answer;
    }
    suspect_core::logging::flush(Duration::from_secs(2));
    terminate(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        RaiseException, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode, SetUnhandledExceptionFilter,
    };

    /// Which title the child process below plays, and its crash log.
    const TITLE: &str = "SUSPECT_TEST_CRASH_EXIT_TITLE";
    const LOG: &str = "SUSPECT_TEST_CRASH_EXIT_LOG";
    const ACCESS_VIOLATION: i32 = 0xC000_0005_u32 as i32;
    const WENT_ON: i32 = 7;
    const LATE: &str = "did not end within";
    /// Not one the vectored handler reports: it goes straight to the filter.
    const RAISED: u32 = 0xE000_0001;

    #[test]
    fn the_time_is_whole_seconds_and_fifteen_unless_it_says() {
        for (value, seconds) in
            [(None, 15), (Some(""), 15), (Some("soon"), 15), (Some("-1"), 15), (Some("0"), 0), (Some(" 4 "), 4), (Some("9999"), 600)]
        {
            assert_eq!(grace_from(value), seconds, "{value:?}");
        }
    }

    #[test]
    fn the_code_is_the_exceptions_and_never_that_of_a_good_end() {
        use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_RECORD;
        // SAFETY: plain data for which all zeros is a value.
        let mut record: EXCEPTION_RECORD = unsafe { std::mem::zeroed() };
        let pointers = EXCEPTION_POINTERS { ExceptionRecord: &mut record, ContextRecord: std::ptr::null_mut() };
        // SAFETY: null, or a record that lives here.
        unsafe {
            assert_eq!(code_of(std::ptr::null()), 1);
            assert_eq!(code_of(&pointers), 1);
            (*pointers.ExceptionRecord).ExceptionCode = ACCESS_VIOLATION;
            assert_eq!(code_of(&pointers), 0xC000_0005);
        }
    }

    unsafe extern "system" fn hangs(_: *const EXCEPTION_POINTERS) -> i32 {
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }

    unsafe extern "system" fn returns(_: *const EXCEPTION_POINTERS) -> i32 {
        EXCEPTION_CONTINUE_SEARCH
    }

    unsafe extern "system" fn takes_it_back(_: *const EXCEPTION_POINTERS) -> i32 {
        EXCEPTION_CONTINUE_EXECUTION
    }

    /// The child process of the tests below; nothing to do without its words.
    #[test]
    fn a_title_that_crashes() {
        let (Ok(title), Some(log)) = (std::env::var(TITLE), std::env::var_os(LOG)) else { return };
        // As the runtime's filter does with the title's.
        unsafe extern "system" fn hanging(info: *const EXCEPTION_POINTERS) -> i32 {
            // SAFETY: the system's exception.
            unsafe { end_unhandled(info, Some(hangs)) }
        }
        unsafe extern "system" fn returning(info: *const EXCEPTION_POINTERS) -> i32 {
            // SAFETY: as above.
            unsafe { end_unhandled(info, Some(returns)) }
        }
        unsafe extern "system" fn resuming(info: *const EXCEPTION_POINTERS) -> i32 {
            // SAFETY: as above.
            unsafe { end_unhandled(info, Some(takes_it_back)) }
        }
        // SAFETY: this process's own error mode: no window about the crash.
        unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
        crate::crash::report_crashes();
        crate::crash::log_crashes_to(log.into());
        let filter: TitleFilter = match title.as_str() {
            "hangs" => hanging,
            "returns" => returning,
            _ => resuming,
        };
        // SAFETY: a filter of the right type; then exceptions, on purpose.
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
            if title == "report hangs" {
                let (held, holds) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _stderr = std::io::stderr().lock();
                    held.send(()).unwrap();
                    std::thread::sleep(Duration::from_secs(3600));
                });
                holds.recv().unwrap();
                RaiseException(RAISED, 0, 0, std::ptr::null());
            }
            if title == "takes it back" {
                RaiseException(RAISED, 0, 0, std::ptr::null());
                // Past the time that had started.
                std::thread::sleep(Duration::from_millis(2500));
                std::process::exit(WENT_ON);
            }
            (0x10 as *const u32).read_volatile();
        }
        unreachable!("the read went through");
    }

    /// Runs that child; its exit code (`None`: it had to be killed) and log.
    fn crashed(title: &str, seconds: &str) -> (Option<i32>, String) {
        let dir = std::env::temp_dir().join(format!("suspect-crash-exit-{}-{}", std::process::id(), title.replace(' ', "-")));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("crashes.log");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_exit::tests::a_title_that_crashes", "--nocapture"])
            .env(TITLE, title)
            .env(LOG, &log)
            .env("SUSPECT_CRASH_EXIT_S", seconds)
            .env_remove("SUSPECT_CRASH_MINIDUMP")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let began = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if began.elapsed() > Duration::from_secs(60) {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        (status.and_then(|s| s.code()), text)
    }

    #[test]
    fn a_title_filter_that_hangs_is_ended_after_the_report_and_the_dump() {
        let (code, log) = crashed("hangs", "1");
        assert_eq!(code, Some(ACCESS_VIOLATION), "{log}");
        let report = log.find("suspect: unhandled exception 0xc0000005").expect(&log);
        let dump = log.find("  minimal dump: ").expect(&log);
        let end = log.find(LATE).expect(&log);
        assert!(report < dump && dump < end, "{log}");
    }

    /// Another thread keeps stderr, which the report prints to.
    #[test]
    fn a_report_that_hangs_is_ended_too() {
        let (code, log) = crashed("report hangs", "1");
        assert_eq!(code, Some(RAISED as i32), "{log}");
        assert!(log.contains("the crash report did not end within") && !log.contains("unhandled exception"), "{log}");
    }

    #[test]
    fn a_title_filter_that_returns_is_not_waited_for() {
        // More than the child gets here: only the end at once brings this code.
        let (code, log) = crashed("returns", "600");
        assert_eq!(code, Some(ACCESS_VIOLATION), "{log}");
        assert!(log.contains("  minimal dump: ") && !log.contains(LATE), "{log}");
    }

    #[test]
    fn a_title_that_takes_the_exception_back_goes_on() {
        let (code, log) = crashed("takes it back", "1");
        assert_eq!(code, Some(WENT_ON), "{log}");
        assert!(log.contains("suspect: unhandled exception 0xe0000001") && !log.contains(LATE), "{log}");
    }
}
