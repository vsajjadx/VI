//! Text to and from Windows' clipboard. Any program can have it open, and one that hangs can hold it: each of the two
//! waits a quarter of a second at most, for they are called while the input is polled. What is in it is never logged.

/// Another program has the clipboard and did not let go of it in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(windows, test)), allow(dead_code, reason = "only Windows has a clipboard here"))]
pub(super) struct Busy;

/// Whether the clipboard has `text` now.
pub(super) fn write(text: &str) -> bool {
    #[cfg(test)]
    return testing::write(text);
    #[cfg(all(windows, not(test)))]
    return {
        let text = text.to_owned();
        system::within(move || system::write(&text)).unwrap_or(false)
    };
    #[cfg(not(any(windows, test)))]
    {
        let _ = text;
        false
    }
}

/// The first letters of the text in the clipboard, `None` where it has none.
pub(super) fn read() -> Result<Option<String>, Busy> {
    #[cfg(test)]
    return testing::read();
    #[cfg(all(windows, not(test)))]
    return system::within(system::read).unwrap_or(Err(Busy));
    #[cfg(not(any(windows, test)))]
    Ok(None)
}

#[cfg(windows)]
#[cfg_attr(test, allow(dead_code, reason = "the tests never open the clipboard of who runs them"))]
mod system {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

    use super::Busy;

    /// `CF_UNICODETEXT`: UTF-16 that ends in a 0.
    const TEXT: u32 = 13;
    const MOST: usize = 4096;
    /// For how long another program's hold is waited for: a clipboard history has it for some tens of milliseconds after
    /// every copy. Less than `WAIT`, so that nothing is copied after the player was told that it was not.
    const PATIENCE: Duration = Duration::from_millis(200);
    const BETWEEN: Duration = Duration::from_millis(5);
    const WAIT: Duration = Duration::from_millis(250);

    /// What `f` gives, `None` if it takes longer than the input can wait.
    pub(super) fn within<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (to, from) = mpsc::channel();
        std::thread::Builder::new().name("suspect-clipboard".into()).spawn(move || drop(to.send(f()))).ok()?;
        from.recv_timeout(WAIT).ok()
    }

    /// A window of this thread that is never shown, for what is copied needs an owner. The game's own would not do: the
    /// clipboard tells its last owner of the next text and waits for it, while the game may be waiting for this thread.
    struct Owner(HWND);

    impl Owner {
        fn new() -> Option<Owner> {
            let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
            let none = std::ptr::null_mut();
            // SAFETY: the class is one of the system's and its name ends in a 0.
            let window = unsafe { CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, none, none, std::ptr::null()) };
            (!window.is_null()).then_some(Owner(window))
        }
    }

    impl Drop for Owner {
        fn drop(&mut self) {
            // SAFETY: a window of this thread's.
            unsafe { DestroyWindow(self.0) };
        }
    }

    /// The clipboard open for this thread, until it is dropped.
    struct Open;

    impl Open {
        fn new(owner: HWND) -> Option<Open> {
            // SAFETY: the owner is none or a window of this thread's.
            insist(|| unsafe { OpenClipboard(owner) } != 0).then_some(Open)
        }
    }

    /// Asks until the answer is yes, for as long as [`PATIENCE`].
    pub(super) fn insist(mut ask: impl FnMut() -> bool) -> bool {
        let began = Instant::now();
        loop {
            if ask() {
                return true;
            }
            if began.elapsed() >= PATIENCE {
                return false;
            }
            std::thread::sleep(BETWEEN);
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: this thread opened it.
            unsafe { CloseClipboard() };
        }
    }

    pub(super) fn write(text: &str) -> bool {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let Some(owner) = Owner::new() else { return false };
        let Some(_open) = Open::new(owner.0) else { return false };
        // SAFETY: the clipboard is open here; the block has room for `units` and is written only while locked. It is
        // the system's from the moment that `SetClipboardData` takes it, and freed here if it does not.
        unsafe {
            if EmptyClipboard() == 0 {
                return false;
            }
            let block = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&units[..]));
            if block.is_null() {
                return false;
            }
            let to = GlobalLock(block).cast::<u16>();
            if !to.is_null() {
                to.copy_from_nonoverlapping(units.as_ptr(), units.len());
                GlobalUnlock(block);
            }
            let taken = !to.is_null() && !SetClipboardData(TEXT, block as HANDLE).is_null();
            if !taken {
                GlobalFree(block);
            }
            taken
        }
    }

    pub(super) fn read() -> Result<Option<String>, Busy> {
        // SAFETY: the clipboard is open while its block is used; no more of it is read than it has, and it is not
        // written.
        unsafe {
            if IsClipboardFormatAvailable(TEXT) == 0 {
                return Ok(None);
            }
            let _open = Open::new(std::ptr::null_mut()).ok_or(Busy)?;
            let block = GetClipboardData(TEXT);
            if block.is_null() {
                return Ok(None);
            }
            let from = GlobalLock(block).cast::<u16>();
            if from.is_null() {
                return Ok(None);
            }
            let units = std::slice::from_raw_parts(from, (GlobalSize(block) / 2).min(MOST));
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
            let text = String::from_utf16_lossy(&units[..end]);
            GlobalUnlock(block);
            Ok(Some(text))
        }
    }
}

/// In the tests the clipboard is a text of the process.
#[cfg(test)]
pub(super) mod testing {
    use std::sync::{Mutex, MutexGuard};

    use super::Busy;

    /// The text; `Err` while another program has the clipboard.
    static HELD: Mutex<Result<Option<String>, ()>> = Mutex::new(Ok(None));

    fn held() -> MutexGuard<'static, Result<Option<String>, ()>> {
        HELD.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn write(text: &str) -> bool {
        let mut held = held();
        let free = held.is_ok();
        if free {
            *held = Ok(Some(text.to_owned()));
        }
        free
    }

    pub(in super::super) fn read() -> Result<Option<String>, Busy> {
        held().clone().map_err(|()| Busy)
    }

    pub(in super::super) fn put(text: Result<Option<&str>, ()>) {
        *held() = text.map(|text| text.map(str::to_owned));
    }
}

#[cfg(all(windows, test))]
mod tests {
    use std::time::{Duration, Instant};

    use super::system::insist;

    #[test]
    fn a_clipboard_that_another_program_holds_for_a_moment_is_waited_for() {
        let began = Instant::now();
        assert!(insist(|| began.elapsed() >= Duration::from_millis(120)), "it gave up after {:?}", began.elapsed());

        let (began, mut asked) = (Instant::now(), 0);
        assert!(insist(|| { asked += 1; true }) && asked == 1 && began.elapsed() < Duration::from_millis(100), "a free one is taken at once");
    }

    #[test]
    fn a_clipboard_that_is_never_let_go_of_is_given_up() {
        let began = Instant::now();
        assert!(!insist(|| false));
        assert!(began.elapsed() >= Duration::from_millis(200), "{:?}", began.elapsed());
    }
}
