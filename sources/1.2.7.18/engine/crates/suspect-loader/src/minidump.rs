//! A small crash dump beside the crash log, written from the
//! unhandled-exception report (`SUSPECT_CRASH_MINIDUMP`, on unless `0`/`off`).
//!
//! A process of the same program, started for it alone, writes the dump
//! ([`crash_dump_for_another`]). Writing one stops every other thread of the
//! process it is of. Were that the writer's own, one of them could be stopped
//! with a lock the writer needs, and the thread that waits with a limit is
//! stopped too: the crashed process would never end.
//!
//! Only what a stack trace needs: the thread list with their registers and
//! stacks cut to the frame pointers (`MiniDumpFilterMemory`), the module list
//! with the paths cut to their file names (`MiniDumpFilterModulePaths`), and
//! no optional data (`MiniDumpWithoutOptionalData`). No heap, no title memory,
//! no environment, no handle data. The file is `crash.dmp` next to the crash
//! log, one only (the next crash replaces it), and one larger than
//! [`MAX_BYTES`] is deleted instead of kept.

use std::ffi::{OsString, c_void};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_INVALID_PARAMETER, HANDLE, STATUS_HEAP_CORRUPTION,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION, MINIDUMP_TYPE, MiniDumpFilterMemory,
    MiniDumpFilterModulePaths, MiniDumpNormal, MiniDumpWithoutOptionalData,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetCurrentProcess, GetCurrentThreadId, GetProcessId, TerminateProcess,
};

/// The most the faulting thread waits for the dump, while it runs.
pub(crate) const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// The most the second process works on the dump. Past it the threads of the
/// crashed one may be stopped for good, so it is ended from outside.
const WORK_LIMIT: Duration = Duration::from_secs(8);

/// The word that starts the program as the second process.
const COMMAND: &str = "crash-dump";

/// The most a kept dump may weigh.
pub(crate) const MAX_BYTES: u64 = 24 << 20;

/// What the dump holds (see the module's note).
pub(crate) const DUMP_TYPE: MINIDUMP_TYPE =
    MiniDumpNormal | MiniDumpFilterMemory | MiniDumpFilterModulePaths | MiniDumpWithoutOptionalData;

fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::crash::default_on(std::env::var("SUSPECT_CRASH_MINIDUMP").ok().as_deref()))
}

/// Whether `size` bytes of dump are kept.
pub(crate) fn size_kept(size: u64) -> bool {
    size > 0 && size <= MAX_BYTES
}

type MiniDumpWriteDump = unsafe extern "system" fn(
    HANDLE,
    u32,
    HANDLE,
    MINIDUMP_TYPE,
    *const MINIDUMP_EXCEPTION_INFORMATION,
    *const c_void,
    *const c_void,
) -> i32;

/// Windows' own `MiniDumpWriteDump`, looked for when a dump is written. Linked,
/// every start of the program would load a `dbghelp.dll` beside it before
/// `main`, which is where proxies are put that start mods.
fn system_writer() -> std::io::Result<MiniDumpWriteDump> {
    // SAFETY: a terminated name, looked for in the system folder alone; the
    // module stays loaded.
    let module = unsafe {
        LoadLibraryExW(windows_sys::w!("dbghelp.dll"), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
    };
    if module.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a live module and a terminated name.
    let found = unsafe { GetProcAddress(module, windows_sys::s!("MiniDumpWriteDump")) }
        .ok_or_else(std::io::Error::last_os_error)?;
    // SAFETY: the export has this signature.
    Ok(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, MiniDumpWriteDump>(found) })
}

/// Writes a dump of `process` to `path`, for the exception at `info` in it
/// (null: none). `thread` is its faulting thread.
///
/// # Safety
/// `info`, if not null, points in `process` at the exception being dispatched
/// on `thread`, which stays blocked while this runs.
unsafe fn write_dump(process: HANDLE, path: &Path, info: *const EXCEPTION_POINTERS, thread: u32) -> std::io::Result<()> {
    let write = system_writer()?;
    let file = std::fs::File::create(path)?;
    let exception =
        MINIDUMP_EXCEPTION_INFORMATION { ThreadId: thread, ExceptionPointers: info.cast_mut(), ClientPointers: 1 };
    // SAFETY: a process we may read, a file we hold open, and an exception
    // record in that process, as the caller says.
    let ok = unsafe {
        write(
            process,
            GetProcessId(process),
            file.as_raw_handle(),
            DUMP_TYPE,
            if info.is_null() { std::ptr::null() } else { &raw const exception },
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    let result = match ok {
        // The error is an HRESULT here; its code is what the caller can pass on.
        0 => Err(std::io::Error::last_os_error()),
        _ if file.metadata().is_ok_and(|m| size_kept(m.len())) => Ok(()),
        _ => Err(std::io::ErrorKind::FileTooLarge.into()),
    };
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

/// The second process: `args`, those of the program without its name, tell
/// whether this one was started to write another's dump. It then does, and the
/// answer is the code to exit with at once.
pub fn crash_dump_for_another(mut args: impl Iterator<Item = OsString>) -> Option<i32> {
    if args.next()? != COMMAND {
        return None;
    }
    let mut number = || args.next()?.to_str()?.parse::<usize>().ok();
    let given = (|| Some((number()?, number()? as u32, number()?, number()? as u32)))();
    let (Some((process, thread, info, code)), Some(path)) = (given, args.next()) else {
        return Some(ERROR_INVALID_PARAMETER as i32);
    };
    std::thread::spawn(move || {
        std::thread::sleep(WORK_LIMIT);
        end(process, code);
        std::process::exit(1);
    });
    // SAFETY: the process that started this one gave its own handle, and its
    // thread of the exception waits for the end of this one.
    let written = unsafe { write_dump(process as HANDLE, &PathBuf::from(path), info as *const EXCEPTION_POINTERS, thread) };
    Some(written.map_or_else(|e| e.raw_os_error().filter(|&code| code != 0).unwrap_or(1), |()| 0))
}

/// Ends `process`, whatever its threads do, as the exception `code` would.
fn end(process: usize, code: u32) {
    // SAFETY: a handle with full access, the crashed process's own.
    unsafe { TerminateProcess(process as HANDLE, code) };
}

/// What comes before [`COMMAND`] when the program starts itself: nothing. The
/// tests' program is told which test plays the second process.
#[cfg(not(test))]
const BEFORE: [&str; 0] = [];
#[cfg(test)]
const BEFORE: [&str; 3] = ["--exact", "minidump::tests::the_second_process_of_a_test", "--nocapture"];

/// Has a second process write the dump of this one to `path`, for the exception
/// at address `info` (0: none) with `code` on `thread`. Returns the size kept,
/// or why there is none.
fn from_a_second_process(path: &Path, info: usize, code: u32, thread: u32) -> Result<u64, String> {
    let mut me: HANDLE = std::ptr::null_mut();
    // SAFETY: a duplicate of our own process handle, which the process started
    // next inherits.
    let duplicated = unsafe {
        let own = GetCurrentProcess();
        DuplicateHandle(own, own, own, &mut me, 0, 1, DUPLICATE_SAME_ACCESS)
    };
    if duplicated == 0 {
        return Err(format!("no handle for the process that writes it ({})", std::io::Error::last_os_error()));
    }
    let status = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .args(BEFORE)
            .arg(COMMAND)
            .args([me as usize, thread as usize, info, code as usize].map(|n| n.to_string()))
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    });
    // SAFETY: our duplicate, used no more.
    unsafe { CloseHandle(me) };
    match status {
        Ok(status) if status.success() => std::fs::metadata(path).map(|m| m.len()).map_err(|e| e.to_string()),
        Ok(status) => Err(format!("the process that writes it ended with {:#x}", status.code().unwrap_or(-1))),
        Err(e) => Err(format!("the process that writes it did not start: {e}")),
    }
}

/// The dump's file beside the crash log.
pub(crate) fn dump_file(log: &Path) -> std::path::PathBuf {
    log.with_file_name("crash.dmp")
}

/// Runs `work` on a helper thread and waits at most `limit` for its answer.
/// `None`: it did not answer in time (the helper is left behind), panicked, or
/// the thread could not start.
fn bounded<T: Send + 'static>(
    name: &str,
    limit: std::time::Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            if let Ok(answer) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
                let _ = send.send(answer);
            }
        })
        .ok()?;
    receive.recv_timeout(limit).ok()
}

/// Whether the exception says the process heap is damaged: its lock may be held
/// by the dead thread, and the helper thread needs it.
///
/// # Safety
/// `info`, if not null, points at the exception being dispatched.
unsafe fn heap_is_damaged(info: *const EXCEPTION_POINTERS) -> bool {
    // SAFETY: as the caller says; a null record is no such exception.
    unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) }
        .is_some_and(|record| record.ExceptionCode == STATUS_HEAP_CORRUPTION)
}

/// For an unhandled exception: has the dump written once per process, asked for
/// on a helper thread (the faulting thread may have no stack left), and says
/// what came of it as a line for the crash log. `None`: the switch is off, it
/// was done, or the heap is damaged.
///
/// # Safety
/// `info` is the exception being dispatched on the calling thread.
pub(crate) unsafe fn for_unhandled(log: &Path, info: *const EXCEPTION_POINTERS) -> Option<String> {
    static DONE: AtomicBool = AtomicBool::new(false);
    // SAFETY: forwarded from the caller.
    if !enabled() || unsafe { heap_is_damaged(info) } || DONE.swap(true, Ordering::SeqCst) {
        return None;
    }
    let path = dump_file(log);
    // SAFETY: the calling thread's own id.
    let thread = unsafe { GetCurrentThreadId() };
    // SAFETY: as the caller says; a null record has no code.
    let code = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) }.map_or(1, |record| record.ExceptionCode as u32);
    let info = info as usize;
    // The faulting thread waits here, so the exception stays alive for the
    // second process. The limit holds while the threads run: a start that hangs
    // on a lock of the dead thread ends there. While they are stopped for the
    // dump, `WORK_LIMIT` holds in the other process.
    let result = bounded("crash-dump", WAIT_LIMIT, {
        let path = path.clone();
        move || from_a_second_process(&path, info, code, thread)
    })
    .unwrap_or_else(|| Err(format!("no answer in {} s or the dump thread failed; going on without a dump", WAIT_LIMIT.as_secs())));
    Some(match result {
        Ok(size) => format!(
            "  minimal dump: {} ({} KiB; stacks cut to their frame pointers, module paths cut to file names; SUSPECT_CRASH_MINIDUMP=0 skips it)",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("crash.dmp"),
            size.div_ceil(1024)
        ),
        Err(why) => format!("  minimal dump: none ({why})"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_unless_off() {
        use crate::crash::default_on;
        for on in [None, Some("1"), Some(""), Some("yes")] {
            assert!(default_on(on), "{on:?}");
        }
        for off in ["0", " off ", "OFF", "false", "No"] {
            assert!(!default_on(Some(off)), "{off:?}");
        }
    }

    /// The second process of the tests below: this one test, with the program's
    /// words behind it. Without them it has nothing to do.
    #[test]
    fn the_second_process_of_a_test() {
        if let Some(code) = crash_dump_for_another(std::env::args_os().skip_while(|arg| arg != COMMAND)) {
            std::process::exit(code);
        }
    }

    #[test]
    fn a_program_started_for_anything_else_writes_no_dump() {
        let asked = |args: &[&str]| crash_dump_for_another(args.iter().map(OsString::from));
        assert_eq!(asked(&[]), None);
        assert_eq!(asked(&["run", COMMAND, "1", "2", "3", "4", "x"]), None);
        for wrong in [&[COMMAND][..], &[COMMAND, "1", "2", "3", "4"], &[COMMAND, "1", "2", "far", "4", "x"]] {
            assert_eq!(asked(wrong), Some(ERROR_INVALID_PARAMETER as i32), "{wrong:?}");
        }
    }

    /// Windows loads what the import table names before `main`: a proxy with
    /// that name beside the program would start its mods there.
    #[test]
    fn the_program_does_not_link_dbghelp() {
        let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let info = suspect_pe::ImageInfo::parse(&program).expect("a program");
        let names: Vec<_> = info.imports.iter().map(|module| module.dll.to_ascii_lowercase()).collect();
        assert!(names.iter().any(|name| name.starts_with("kernel32")), "{names:?}");
        assert!(!names.iter().any(|name| name.starts_with("dbghelp")), "{names:?}");
    }

    /// What is left when a dump does not end: the crashed process with every
    /// thread stopped, as this one that never ran.
    #[test]
    fn a_process_with_all_its_threads_stopped_is_ended_with_the_exceptions_code() {
        const CREATE_SUSPENDED: u32 = 4;
        let mut stopped = std::process::Command::new(std::env::current_exe().unwrap())
            .args(BEFORE)
            .stdout(Stdio::null())
            .creation_flags(CREATE_SUSPENDED)
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(stopped.try_wait().unwrap().is_none(), "it does not run");
        end(stopped.as_raw_handle() as usize, 0xC000_0005);
        assert_eq!(stopped.wait().unwrap().code(), Some(0xC000_0005_u32 as i32));
    }

    #[test]
    fn a_dump_over_the_limit_or_empty_is_not_kept() {
        assert!(!size_kept(0));
        assert!(size_kept(1));
        assert!(size_kept(MAX_BYTES));
        assert!(!size_kept(MAX_BYTES + 1));
    }

    #[test]
    fn the_dump_type_filters_memory_and_module_paths() {
        // Exactly these three on a normal dump: nothing that adds data
        // segments, full memory, handles, the environment (process thread
        // data), private memory or code.
        assert_eq!(MiniDumpFilterMemory, 0x8);
        assert_eq!(MiniDumpFilterModulePaths, 0x80);
        assert_eq!(MiniDumpWithoutOptionalData, 0x400);
        assert_eq!(DUMP_TYPE, 0x8 | 0x80 | 0x400);
    }

    #[test]
    fn heap_corruption_gets_no_dump() {
        use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_RECORD;
        // SAFETY: plain data for which all zeros is a value.
        let mut record: EXCEPTION_RECORD = unsafe { std::mem::zeroed() };
        let pointers = EXCEPTION_POINTERS { ExceptionRecord: &mut record, ContextRecord: std::ptr::null_mut() };
        // SAFETY: null, or a record that lives here.
        unsafe {
            assert!(!heap_is_damaged(std::ptr::null()));
            assert!(!heap_is_damaged(&pointers));
            (*pointers.ExceptionRecord).ExceptionCode = STATUS_HEAP_CORRUPTION;
            assert!(heap_is_damaged(&pointers));
        }
    }

    #[test]
    fn a_dump_that_does_not_end_is_left_behind() {
        let short = std::time::Duration::from_millis(20);
        assert_eq!(bounded("test-quick", WAIT_LIMIT, || 7), Some(7));
        assert_eq!(bounded("test-slow", short, || std::thread::sleep(std::time::Duration::from_secs(2))), None);
        assert_eq!(bounded("test-panics", WAIT_LIMIT, || -> u32 { panic!("a dump that panics") }), None);
    }

    /// The unhandled-exception path: a dump asked for by a helper thread for an
    /// exception record of the thread that waits for it, as the filter does.
    #[test]
    fn a_dump_for_an_exception_is_written_by_a_second_process() {
        use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD, RtlCaptureContext};
        let dir = std::env::temp_dir().join(format!("suspect-minidump-exc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crash.dmp");
        #[repr(align(16))]
        struct Aligned(CONTEXT);
        // SAFETY: plain data for which all zeros is a value.
        let mut context = Aligned(unsafe { std::mem::zeroed() });
        // SAFETY: fills our context with this thread's state.
        unsafe { RtlCaptureContext(&mut context.0) };
        // SAFETY: as above.
        let mut record: EXCEPTION_RECORD = unsafe { std::mem::zeroed() };
        record.ExceptionCode = 0xC000_0005_u32 as i32;
        let pointers = EXCEPTION_POINTERS { ExceptionRecord: &mut record, ContextRecord: &mut context.0 };
        let (address, thread) = (&raw const pointers as usize, unsafe { GetCurrentThreadId() });
        let helper = {
            let path = path.clone();
            // This thread waits in `join`, so `pointers` lives.
            std::thread::spawn(move || from_a_second_process(&path, address, 0xC000_0005, thread))
        };
        let size = helper.join().unwrap().expect("a dump");
        eprintln!("exception dump: {size} bytes");
        assert!(size_kept(size), "{size} bytes");
        assert_eq!(&std::fs::read(&path).unwrap()[..4], b"MDMP");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A process that dies of an access violation, through the handlers the
    /// engine installs: the report first, then the dump beside it.
    #[test]
    fn a_crash_leaves_its_report_and_a_dump_beside_it() {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
        };
        const CHILD: &str = "SUSPECT_TEST_CRASH_LOG";
        if let Some(log) = std::env::var_os(CHILD) {
            // SAFETY: this process's own error mode: no window about the crash.
            unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
            crate::crash::report_crashes();
            crate::crash::log_crashes_to(log.into());
            // SAFETY: not safe at all: nothing is mapped there.
            unsafe { (0x10 as *const u32).read_volatile() };
            unreachable!("the read went through");
        }
        let dir = std::env::temp_dir().join(format!("suspect-minidump-crash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "minidump::tests::a_crash_leaves_its_report_and_a_dump_beside_it", "--nocapture"])
            .env(CHILD, dir.join("crashes.log"))
            .env_remove("SUSPECT_CRASH_MINIDUMP")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stderr);
        assert_eq!(child.status.code(), Some(0xC000_0005_u32 as i32), "{said}");
        let log = std::fs::read_to_string(dir.join("crashes.log")).unwrap();
        let report = log.find("suspect: unhandled exception 0xc0000005").expect(&log);
        let dumped = log.find("  minimal dump: crash.dmp (").expect(&log);
        assert!(report < dumped, "{log}");
        assert_eq!(&std::fs::read(dir.join("crash.dmp")).unwrap()[..4], b"MDMP");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A real dump of this process: small, and without the user's profile
    /// folder in it (module paths and stacks are cut).
    #[test]
    fn a_dump_is_small_and_holds_no_personal_path() {
        let dir = std::env::temp_dir().join(format!("suspect-minidump-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crash.dmp");
        // SAFETY: the calling thread's own id.
        let size = from_a_second_process(&path, 0, 1, unsafe { GetCurrentThreadId() }).expect("a dump");
        assert!(size_kept(size), "{size} bytes");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..4], b"MDMP");
        // The profile folder, as ASCII and as UTF-16, in any case.
        let profile = std::env::var("USERPROFILE").unwrap_or_default().to_ascii_lowercase();
        if !profile.is_empty() {
            let wide: Vec<u8> = profile.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let lower: Vec<u8> = bytes.iter().map(u8::to_ascii_lowercase).collect();
            let has = |needle: &[u8]| lower.windows(needle.len()).any(|w| w == needle);
            assert!(!has(profile.as_bytes()), "the profile folder is in the dump (ASCII)");
            // UTF-16 text has a zero after each ASCII letter: lower-case it on the wide form too.
            let wide_lower: Vec<u8> = wide.iter().map(u8::to_ascii_lowercase).collect();
            assert!(!has(&wide_lower), "the profile folder is in the dump (UTF-16)");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
