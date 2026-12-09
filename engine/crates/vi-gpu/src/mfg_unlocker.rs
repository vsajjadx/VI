//! MFG Unlocker (github.com/dashdogy/MFG-Unlocker, MIT; someone else's mod,
//! not part of vi and not shipped with it): DLSS multi frame generation on
//! RTX 40, DLSS frame generation on RTX 30 and 20, and XeSS multi frame
//! generation on other cards, through the title's Streamline frame
//! generation. The player puts its release's `MFGUnlocker.dll` in
//! `bin\mfg`; it is loaded here under its own name, before the title makes
//! its device or Streamline loads, as Windows would load it in place of
//! `winmm.dll` beside a game.
//!
//! Loaded, it does what [`crate::mfg_unlock`] (vi's own RTX 40 unlock)
//! does and more, so that one stands aside: two changes to the same branch
//! of NVIDIA's model would not agree.
//!
//! It keeps its settings and logs beside `vi.exe` (`RTX40MFG-UI.ini`,
//! `RTXMFG-*.log`). Its menu key is Backspace, a key of the keyboard
//! layout (`bindings.ini`), so where the player has not picked one it is
//! set to F7 before the load.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

/// The release's file name.
const DLL: &str = "MFGUnlocker.dll";
/// Its menu's key where the player has not picked one: F7.
const MENU_KEY: u32 = 0x76;
/// Its settings file, beside the program that loads it.
const SETTINGS: &str = "RTX40MFG-UI.ini";

/// What became of it at the start.
enum Start {
    /// Turned off (F10, MFG Unlocker).
    Off,
    /// Not in `bin\mfg`.
    Missing(PathBuf),
    Loaded(PathBuf),
    /// Windows' error code.
    Failed(PathBuf, u32),
}

static START: OnceLock<Start> = OnceLock::new();
static LOADED: AtomicBool = AtomicBool::new(false);

/// Whether it is loaded in this run.
pub fn loaded() -> bool {
    LOADED.load(Relaxed)
}

/// The menu's choice since the start, for the next one: 0 none made, 1
/// off, 2 on, 3 default.
static NEXT: AtomicU8 = AtomicU8::new(0);

/// At the start (the settings file read, before the title runs): loads it
/// unless `on` is `Some(false)`; `None`, the default, loads it if it is
/// there. Only the first call loads; a later one (F10) is the next start's.
pub fn start(on: Option<bool>) {
    if START.get().is_some() {
        NEXT.store(match on { Some(false) => 1, Some(true) => 2, None => 3 }, Relaxed);
        return;
    }
    START.get_or_init(|| {
        if on == Some(false) {
            tracing::info!("MFG Unlocker: off (F10), not loaded");
            return Start::Off;
        }
        let Some(dll) = find() else {
            let at = default_place().unwrap_or_else(|| PathBuf::from("bin\\mfg").join(DLL));
            if on == Some(true) {
                tracing::warn!("MFG Unlocker: on, but there is no {}; running without it", at.display());
            }
            return Start::Missing(at);
        };
        if let Some(dir) = exe_dir() {
            menu_key(&dir.join(SETTINGS));
        }
        match load(&dll) {
            Ok(()) => {
                LOADED.store(true, Relaxed);
                tracing::info!(dll = %dll.display(), "MFG Unlocker: loaded; vi's own RTX 40 unlock stands aside");
                println!("mfg unlocker   loaded ({}); F7 opens its menu", dll.display());
                Start::Loaded(dll)
            }
            Err(code) => {
                tracing::warn!(dll = %dll.display(), code, "MFG Unlocker: did not load; running without it");
                Start::Failed(dll, code)
            }
        }
    });
}

/// Called before Streamline probes DLSS-G support (it loads the unlocker if the settings
/// have not started it yet: an RTX 20/30 card then sees frame generation as supported).
/// Nothing if the start already happened, whatever its outcome.
pub fn ensure_started() {
    if START.get().is_none() {
        start(None);
    }
}

/// A line for the menu.
pub fn status() -> String {
    let now = now_status();
    match NEXT.load(Relaxed) {
        0 => now,
        1 => format!("{now} Next start: off."),
        _ => format!("{now} Next start: loaded if it is in bin\\mfg."),
    }
}

/// How it stands in this run.
fn now_status() -> String {
    match START.get() {
        None => String::new(),
        Some(Start::Off) => "Off: not loaded in this run.".to_owned(),
        Some(Start::Missing(at)) => format!(
            "Not there: put MFGUnlocker.dll from its releases (github.com/dashdogy/MFG-Unlocker) at {}, then start again.",
            at.display()
        ),
        Some(Start::Loaded(dll)) if !crate::streamline::active() => format!(
            "Loaded ({}), but Streamline is not set up ({}): it has nothing to work through.",
            dll.display(),
            crate::streamline::status().unwrap_or_else(|| "not yet".to_owned())
        ),
        Some(Start::Loaded(_)) => {
            "Loaded: Frame generator dlss, then 3x and up in Frame generation. F7 opens its own menu.".to_owned()
        }
        Some(Start::Failed(dll, code)) => format!("{} did not load (Windows error {code}); see play.log.", dll.display()),
    }
}

/// The folder of the program.
fn exe_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_owned())
}

/// `bin\mfg\MFGUnlocker.dll`, beside the program.
fn default_place() -> Option<PathBuf> {
    Some(exe_dir()?.join("mfg").join(DLL))
}

/// The DLL: `VI_MFG_UNLOCKER_DLL`, else `mfg\` beside the program, else
/// beside its folder (the profiling build runs from `bin\tracy`).
fn find() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("VI_MFG_UNLOCKER_DLL").filter(|v| !v.is_empty()) {
        let named = PathBuf::from(named);
        return named.is_file().then_some(named);
    }
    let dir = exe_dir()?;
    [Some(dir.join("mfg").join(DLL)), dir.parent().map(|up| up.join("mfg").join(DLL))]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
}

/// Loads it for good; Windows' error code if not.
fn load(dll: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let name: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a terminated full path; the module stays loaded for the run.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        // SAFETY: plain call.
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

/// Sets its menu key to F7 in `ini` where no key is there yet (Backspace,
/// its default, is a key of the keyboard layout). A key the player picked
/// in its menu stays.
fn menu_key(ini: &Path) {
    let text = std::fs::read_to_string(ini).unwrap_or_default();
    let Some(new) = with_menu_key(&text) else { return };
    match std::fs::write(ini, new) {
        Ok(()) => tracing::info!("MFG Unlocker: its menu key set to F7 in {}", ini.display()),
        Err(e) => tracing::warn!("MFG Unlocker: {} not written ({e}); its menu key stays Backspace", ini.display()),
    }
}

/// `text` with `ToggleKey` = F7 under `[Overlay]`, or `None` where a key is
/// set there already.
fn with_menu_key(text: &str) -> Option<String> {
    let mut in_overlay = false;
    let mut overlay_at = None;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.starts_with('[') {
            in_overlay = t.eq_ignore_ascii_case("[Overlay]");
            if in_overlay {
                overlay_at = Some(i);
            }
        } else if in_overlay && t.split('=').next().is_some_and(|k| k.trim().eq_ignore_ascii_case("ToggleKey")) {
            return None;
        }
    }
    let key = format!("ToggleKey={MENU_KEY}");
    let mut lines: Vec<&str> = text.lines().collect();
    match overlay_at {
        Some(i) => lines.insert(i + 1, &key),
        None => {
            lines.push("[Overlay]");
            lines.push(&key);
        }
    }
    Some(lines.join("\r\n") + "\r\n")
}

#[cfg(test)]
mod tests {
    use super::with_menu_key;

    #[test]
    fn menu_key_added_once() {
        assert_eq!(with_menu_key("").as_deref(), Some("[Overlay]\r\nToggleKey=118\r\n"));
        assert_eq!(
            with_menu_key("[Overlay]\r\nScale=1\r\n[Keybinds]\r\nA=1\r\n").as_deref(),
            Some("[Overlay]\r\nToggleKey=118\r\nScale=1\r\n[Keybinds]\r\nA=1\r\n")
        );
        assert_eq!(with_menu_key("[Overlay]\r\nToggleKey = 45\r\n"), None);
        assert!(with_menu_key("[Keybinds]\r\nToggleKey=8\r\n").unwrap().ends_with("[Overlay]\r\nToggleKey=118\r\n"));
    }
}
