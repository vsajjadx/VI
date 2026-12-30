//! The language of the title's own texts and subtitles.
//!
//! The title takes it from the user's Windows locale: it calls
//! `GetUserDefaultLocaleName` at its start, then `LocaleNameToLCID`.
//! `SUSPECT_GAME_LANGUAGE=<locale>` (`es-MX`, `zh-CN`, `fr-FR`) answers that
//! call instead of Windows; unset, or `auto`, Windows answers. The language of
//! the menus and messages of this program is `SUSPECT_LANGUAGE`.
#![allow(non_snake_case)]
// Title code calls this through its import table, passing a pointer the real
// API would trust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::modules::files::host;

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

/// The BCP-47 locale `raw` names; `None` for none, or for `auto`, `default`
/// and `system`.
fn parse(raw: Option<&str>) -> Option<String> {
    let tag = raw?.trim();
    if tag.is_empty() || ["auto", "default", "system"].iter().any(|word| tag.eq_ignore_ascii_case(word)) {
        return None;
    }
    if tag.len() <= 32 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        Some(tag.replace('_', "-"))
    } else {
        tracing::warn!(value = tag, "SUSPECT_GAME_LANGUAGE: invalid locale tag, ignored");
        None
    }
}

/// The locale `SUSPECT_GAME_LANGUAGE` asks for, if any.
pub(crate) fn asked() -> Option<&'static str> {
    static LANGUAGE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    LANGUAGE
        .get_or_init(|| {
            let asked = parse(std::env::var("SUSPECT_GAME_LANGUAGE").ok().as_deref());
            if let Some(locale) = &asked {
                tracing::info!(%locale, "game language: in place of the user's locale (SUSPECT_GAME_LANGUAGE)");
            }
            asked
        })
        .as_deref()
}

/// Writes `locale` and a NUL as UTF-16 into the `cap` units at `out`; the
/// units written with the NUL, or 0 where they do not fit.
fn write(locale: &str, out: *mut u16, cap: i32) -> i32 {
    let wide: Vec<u16> = locale.encode_utf16().chain(Some(0)).collect();
    if out.is_null() || cap <= 0 || (cap as usize) < wide.len() {
        return 0;
    }
    // SAFETY: the caller gives `cap` writable units at `out`.
    unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), out, wide.len()) };
    wide.len() as i32
}

/// `int GetUserDefaultLocaleName(LPWSTR lpLocaleName, int cchLocaleName)`.
pub extern "system" fn GetUserDefaultLocaleName(out: *mut u16, cap: i32) -> i32 {
    let Some(locale) = asked() else {
        return host!("kernelbase.dll", "GetUserDefaultLocaleName": extern "system" fn(*mut u16, i32) -> i32)(out, cap);
    };
    let written = write(locale, out, cap);
    if written == 0 {
        // SAFETY: no preconditions.
        unsafe { windows_sys::Win32::Foundation::SetLastError(ERROR_INSUFFICIENT_BUFFER) };
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_is_taken_and_no_choice_leaves_windows_own() {
        assert_eq!(parse(Some("es-MX")).as_deref(), Some("es-MX"));
        assert_eq!(parse(Some(" zh_CN ")).as_deref(), Some("zh-CN"));
        for none in [None, Some(""), Some("  "), Some("auto"), Some("Default"), Some("SYSTEM")] {
            assert_eq!(parse(none), None, "{none:?}");
        }
        for wrong in ["es MX", "../es", "a-very-long-tag-that-no-locale-has-at-all"] {
            assert_eq!(parse(Some(wrong)), None, "{wrong:?}");
        }
    }

    #[test]
    fn the_locale_is_written_whole_or_not_at_all() {
        let mut out = [7u16; 8];
        assert_eq!(write("es-MX", out.as_mut_ptr(), 8), 6);
        assert_eq!(String::from_utf16_lossy(&out[..5]), "es-MX");
        assert_eq!(out[5..], [0, 7, 7]);
        let mut short = [7u16; 5];
        assert_eq!(write("es-MX", short.as_mut_ptr(), 5), 0);
        assert_eq!(short, [7; 5]);
        assert_eq!(write("es-MX", std::ptr::null_mut(), 8), 0);
        assert_eq!(write("es-MX", out.as_mut_ptr(), -1), 0);
    }

    fn windows_own(out: &mut [u16]) -> i32 {
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(out: *mut u16, cap: i32) -> i32;
        }
        unsafe { GetUserDefaultLocaleName(out.as_mut_ptr(), out.len() as i32) }
    }

    /// Bound under each DLL name the title may import it from, it gives what
    /// Windows gives until a language is asked for (the variable is read once,
    /// so each case has a process of its own).
    #[test]
    fn the_title_is_answered_by_windows_until_a_language_is_asked_for() {
        const CHILD: &str = "SUSPECT_TEST_GAME_LANGUAGE_CHILD";
        const NAME: &str = "modules::game_language::tests::the_title_is_answered_by_windows_until_a_language_is_asked_for";
        if let Ok(expected) = std::env::var(CHILD) {
            for dll in ["kernel32.dll", "KERNELBASE.dll", "api-ms-win-core-localization-l1-2-1.dll"] {
                let bound = crate::registry::lookup(dll, "GetUserDefaultLocaleName");
                assert_eq!(bound, Some(GetUserDefaultLocaleName as *const () as usize), "{dll}");
            }
            let mut out = [0u16; 85];
            let len = GetUserDefaultLocaleName(out.as_mut_ptr(), out.len() as i32);
            if expected.is_empty() {
                let mut own = [0u16; 85];
                assert_eq!((len, out), (windows_own(&mut own), own));
            } else {
                assert_eq!(String::from_utf16_lossy(&out[..len as usize - 1]), expected);
            }
            return;
        }
        for (asked, expected) in [(None, ""), (Some("auto"), ""), (Some("ja_JP"), "ja-JP")] {
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child.args(["--exact", NAME, "--test-threads=1"]).env(CHILD, expected).env_remove("SUSPECT_GAME_LANGUAGE");
            if let Some(asked) = asked {
                child.env("SUSPECT_GAME_LANGUAGE", asked);
            }
            let child = child.output().unwrap();
            let stdout = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success() && stdout.contains("1 passed"), "{asked:?}: {stdout}");
        }
    }
}
