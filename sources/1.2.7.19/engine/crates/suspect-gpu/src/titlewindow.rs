//! Which window of the process the picture is shown in.
//!
//! The title makes its window through the layer (`suspect_hle`'s `CreateWindowExW` and `CreateWindowExA`), which notes
//! it here. A mod in the same process makes its windows with Windows' own functions, so they are not noted. Before, the
//! first visible window of the process was taken: with a mod's in front the swap chain was made for that one, and the
//! game's stayed white or hidden.
//!
//! After pull request 742 of larp-more-better (commit e7321eb, GPL-3.0-or-later); VIctory Suspect 1.x had the same
//! repair in its own form.

use std::sync::{Mutex, MutexGuard, PoisonError};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
use windows::core::BOOL;

/// The windows the title made that are not destroyed.
static MADE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn made() -> MutexGuard<'static, Vec<usize>> {
    MADE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The title made the window `hwnd` (0: it did not get one).
pub fn title_window_made(hwnd: usize) {
    let mut made = made();
    if hwnd != 0 && !made.contains(&hwnd) {
        made.push(hwnd);
    }
}

/// The window `hwnd` is being destroyed: its handle may be given to another.
pub fn title_window_gone(hwnd: usize) {
    made().retain(|&w| w != hwnd);
}

/// Whether the title made the window `hwnd` and it is not destroyed.
pub fn is_title_window(hwnd: usize) -> bool {
    made().contains(&hwnd)
}

/// What an enumeration of the process's top-level windows has shown so far.
#[derive(Debug, Default)]
struct Found {
    /// The first visible window the title made.
    title: Option<usize>,
    /// Whether the title has a window at all, visible or not.
    title_has_one: bool,
    /// The first visible window of anyone's.
    any: Option<usize>,
    others: u32,
}

impl Found {
    fn see(&mut self, hwnd: usize, visible: bool, titles: bool) {
        self.title_has_one |= titles;
        if !visible {
            return;
        }
        self.any = self.any.or(Some(hwnd));
        if titles {
            self.title = self.title.or(Some(hwnd));
        } else {
            self.others += 1;
        }
    }

    /// The title's visible window. Where its own is not visible, none, as if no one else had windows (the layer then
    /// makes one, as ever); where none is known to be the title's, the first visible one, as before.
    fn pick(&self) -> Option<usize> {
        if self.title_has_one { self.title } else { self.any }
    }
}

/// The visible top-level window of this process to show the picture in: the title's, if it made one.
pub(crate) fn find() -> Option<HWND> {
    extern "system" fn visit(hwnd: HWND, windows: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: a window handle from the enumeration; `windows` is the vector of the call below, which outlives it.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            // Not the black behind a fitted window either: it is the layer's own.
            if process == GetCurrentProcessId() && !crate::backdrop::is(hwnd.0 as usize) {
                (*(windows.0 as *mut Vec<(usize, bool)>)).push((hwnd.0 as usize, IsWindowVisible(hwnd).as_bool()));
            }
        }
        true.into()
    }
    let mut windows: Vec<(usize, bool)> = Vec::new();
    // SAFETY: the callback only pushes to `windows`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut windows as isize)) };
    let mut found = Found::default();
    for (hwnd, visible) in windows {
        found.see(hwnd, visible, is_title_window(hwnd));
    }
    let picked = found.pick();
    if found.others > 0 {
        tracing::info!(
            picked = picked.unwrap_or(0),
            titles = found.title.is_some(),
            others = found.others,
            "swap chain: the process has visible windows the title did not make (a mod's, for one)"
        );
    }
    picked.map(|hwnd| HWND(hwnd as *mut _))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows as `EnumWindows` gives them, the one in front first: handle, visible, noted as the title's.
    fn pick(windows: &[(usize, bool, bool)]) -> Option<usize> {
        let mut found = Found::default();
        for &(hwnd, visible, titles) in windows {
            found.see(hwnd, visible, titles);
        }
        found.pick()
    }

    #[test]
    fn the_titles_window_is_taken_wherever_it_lies_among_others() {
        assert_eq!(pick(&[(1, true, false), (2, true, true)]), Some(2));
        assert_eq!(pick(&[(2, true, true), (1, true, false)]), Some(2));
        // The first of its own, as before.
        assert_eq!(pick(&[(1, true, false), (2, true, true), (3, true, true)]), Some(2));
        // A hidden helper of the title's own does not stand for it.
        assert_eq!(pick(&[(4, false, true), (1, true, false), (2, true, true)]), Some(2));
    }

    #[test]
    fn a_mod_window_never_beats_a_title_window_not_shown_yet() {
        assert_eq!(pick(&[(1, true, false), (2, false, true)]), None);
        assert_eq!(pick(&[(2, false, true), (1, true, false)]), None);
    }

    #[test]
    fn the_first_visible_window_is_taken_where_none_is_known_to_be_the_titles() {
        assert_eq!(pick(&[(5, false, false), (1, true, false), (2, true, false)]), Some(1));
        assert_eq!(pick(&[(5, false, false)]), None);
        assert_eq!(pick(&[]), None);
    }

    /// Handles are used again by Windows: one that is gone must not stand for a mod's later window.
    #[test]
    fn a_window_is_the_titles_from_its_making_to_its_end() {
        let (one, two) = (0x7fff_0001, 0x7fff_0002);
        title_window_made(0);
        assert!(!is_title_window(0), "a window that was not made");
        for _ in 0..2 {
            title_window_made(one);
        }
        title_window_made(two);
        assert!(is_title_window(one) && is_title_window(two));
        title_window_gone(one);
        assert!(!is_title_window(one) && is_title_window(two), "noted twice, gone once");
        title_window_gone(two);
        assert!(!is_title_window(two));
    }
}
