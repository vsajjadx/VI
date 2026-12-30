//! Tells Windows that the game draws in the screen's own pixels (`SUSPECT_DPI_AWARE=0` leaves it out).
//!
//! A program that says nothing is taken for one that knows of no display scaling. With Windows' scaling above 100 % it
//! is then told of a smaller screen (a 4K one at 150 % as 2560x1440) and the desktop stretches its window to the real
//! one. A stretched window goes through the desktop's compositor at every frame and is never handed to the screen
//! directly, so G-SYNC and VRR stay off and the picture comes later.
//!
//! It is the process's, can be set once and has to come before the first window, the title's or a mod's. A choice the
//! player made in the program's Properties > Compatibility > "Change high DPI settings" is applied by Windows before the
//! program starts and stays as it is.
//!
//! After pull request 738 of larp-more-better (commit 264cfda, GPL-3.0-or-later).

/// What [`declare`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declared {
    /// Windows now gives the process real pixels.
    Now,
    /// It was set before: a compatibility setting, a manifest or a DLL.
    Before,
    /// Refused, with Windows' error code.
    Refused(u32),
    /// `SUSPECT_DPI_AWARE=0`: not asked for.
    Off,
}

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`, and the one before it for a system that does not know that (Windows
/// before 1703, older Wine).
const PER_MONITOR: [isize; 2] = [-4, -3];

/// On unless the switch says otherwise.
fn wanted(switch: Option<&str>) -> bool {
    !switch.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
}

/// Asks for each of [`PER_MONITOR`] until the system knows one. `set` makes one call of
/// `SetProcessDpiAwarenessContext` and gives the error it left, if any.
fn ask(mut set: impl FnMut(isize) -> Result<(), u32>) -> Declared {
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_INVALID_PARAMETER: u32 = 87;
    for context in PER_MONITOR {
        match set(context) {
            Ok(()) => return Declared::Now,
            Err(ERROR_ACCESS_DENIED) => return Declared::Before,
            Err(ERROR_INVALID_PARAMETER) => {}
            Err(error) => return Declared::Refused(error),
        }
    }
    Declared::Refused(ERROR_INVALID_PARAMETER)
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
}

/// Declares the process aware of each monitor's scaling. To be called before anything that can make a window.
pub fn declare() -> Declared {
    let switch = std::env::var("SUSPECT_DPI_AWARE").ok();
    let done = if wanted(switch.as_deref()) { ask(set) } else { Declared::Off };
    match done {
        Declared::Now => tracing::info!("display scaling: the game's window is in the screen's own pixels"),
        Declared::Before => tracing::info!("display scaling: set before the start (a compatibility setting or a DLL), which stays"),
        Declared::Refused(error) => {
            tracing::warn!(error, "display scaling: Windows did not take the setting; above 100% it stretches the window");
        }
        Declared::Off => tracing::info!("display scaling: left to Windows (SUSPECT_DPI_AWARE=0); above 100% it stretches the window"),
    }
    done
}

#[cfg(windows)]
fn set(context: isize) -> Result<(), u32> {
    // SAFETY: a plain call that takes one of Windows' named values; the error is read on the same thread right after it.
    unsafe {
        if SetProcessDpiAwarenessContext(context) != 0 { Ok(()) } else { Err(windows_sys::Win32::Foundation::GetLastError()) }
    }
}

#[cfg(not(windows))]
fn set(_: isize) -> Result<(), u32> {
    Err(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_made_before_is_told_from_a_refusal() {
        let answers = |answers: &[Result<(), u32>]| {
            let (mut asked, mut left) = (Vec::new(), answers.iter().copied());
            let done = ask(|context| {
                asked.push(context);
                left.next().expect("asked again after an answer that settles it")
            });
            (done, asked)
        };
        assert_eq!(answers(&[Ok(())]), (Declared::Now, vec![-4]));
        assert_eq!(answers(&[Err(5)]), (Declared::Before, vec![-4]));
        assert_eq!(answers(&[Err(8)]), (Declared::Refused(8), vec![-4]));
        assert_eq!(answers(&[Err(87), Ok(())]), (Declared::Now, vec![-4, -3]), "an older system");
        assert_eq!(answers(&[Err(87), Err(5)]), (Declared::Before, vec![-4, -3]));
        assert_eq!(answers(&[Err(87), Err(87)]), (Declared::Refused(87), vec![-4, -3]));
    }

    #[test]
    fn the_switch_turns_it_off_and_nothing_else_does() {
        for on in [None, Some(""), Some("1"), Some("on"), Some("yes")] {
            assert!(wanted(on), "{on:?}");
        }
        for off in ["0", " 0 ", "off", "OFF", "false"] {
            assert!(!wanted(Some(off)), "{off}");
        }
    }

    /// A window that a mod or the title makes before the call keeps the old scaling: nothing of the run may come first,
    /// and no other command is changed.
    #[test]
    fn the_run_declares_it_before_anything_that_can_make_a_window() {
        let main = include_str!("main.rs");
        let at = |what: &str| main.find(what).unwrap_or_else(|| panic!("main.rs has no `{what}`"));
        let declared = at("dpi::declare()");
        assert_eq!(main.matches("dpi::declare()").count(), 1);
        for before in ["suspect_core::logging::init()", "Command::Run {\n            exe,"] {
            assert!(at(before) < declared, "`{before}` comes after dpi::declare()");
        }
        for later in ["run::menu_choices(", "mods::load_xinput()", "nvprofile::startup_shader_heap()", "mods::load_early(", "run::run("] {
            assert!(declared < at(later), "`{later}` runs before dpi::declare()");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_gives_every_later_thread_real_pixels() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetThreadDpiAwarenessContext() -> isize;
            fn GetAwarenessFromDpiAwarenessContext(context: isize) -> i32;
        }
        /// `DPI_AWARENESS_PER_MONITOR_AWARE`, of both contexts.
        const EACH_MONITOR: i32 = 2;
        // Not `Now` where the test program was set before (Wine 9 does so).
        let first = ask(set);
        assert!(matches!(first, Declared::Now | Declared::Before), "{first:?}");
        if first == Declared::Now {
            // SAFETY: plain queries of the calling thread.
            let later = std::thread::spawn(|| unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) });
            assert_eq!(later.join().unwrap(), EACH_MONITOR);
        }
        assert_eq!(ask(set), Declared::Before, "set once; a second call leaves it");
    }
}
