//! The graphics options as one short code (`suspect_settings_core::share`), through the clipboard: the one of this file
//! is copied, and the changes of one that somebody else copied are prepared as a player's own are.

use suspect_settings_core::share::{self, Bad};

use super::stable::Stable;
use super::words::{say, t};
use super::{Menu, clipboard, draft, stable};
use crate::settings::boot;

/// Copies the code of the settings file and says it: what is prepared is not in it.
pub(super) fn copy(menu: &mut Menu) -> String {
    menu.held.read();
    let code = share::make(menu.held.file()).code;
    let said = match (clipboard::write(&code), draft::prepared(menu)) {
        (false, _) => {
            tracing::warn!("settings code: not copied, the clipboard did not take it");
            "menu.note.code_not_copied"
        }
        (true, 0) => "menu.note.code_copied",
        (true, _) => "menu.note.code_copied_file",
    };
    say(said, &[&code])
}

/// Prepares what the copied code changes and says what came of it. What was prepared makes way for it, and stays where
/// the code changes nothing.
pub(super) fn paste(menu: &mut Menu) -> String {
    menu.held.read();
    let Ok(copied) = clipboard::read() else {
        tracing::warn!("settings code: not read, another program has the clipboard");
        return t("menu.note.code_busy").to_owned();
    };
    let code = match copied.as_deref().map_or(Err(Bad::None), share::read) {
        Ok(code) => code,
        Err(Bad::None) => return t("menu.note.code_none").to_owned(),
        Err(Bad::Wrong) => return t("menu.note.code_wrong").to_owned(),
        Err(Bad::Newer) => return t("menu.note.code_newer").to_owned(),
    };
    let mut doc = menu.held.file().clone();
    let kept = code.put(&mut doc, &boot::boot_caps()).len();
    let Stable { picks, beside, fixed } = stable::difference(menu, doc);
    let before = (std::mem::take(&mut menu.draft), std::mem::take(&mut menu.beside));
    draft::put_all(menu, &picks);
    draft::put_beside(menu, beside);
    let (n, left) = (draft::prepared(menu), kept + code.unknown + fixed);
    if n > 0 {
        stable::keep_now(menu);
    } else {
        (menu.draft, menu.beside) = before;
    }
    match (n, left) {
        (0, 0) => t("menu.note.code_same").to_owned(),
        (n, 0) => say("menu.note.code_staged", &[&n]),
        (n, left) => say("menu.note.code_partly", &[&n, &left]),
    }
}
