//! What a picture mode does with the resolution, said beside it while it is chosen and until it is applied.

use suspect_ingame_ui::SettingId;
use suspect_settings_core::presets::size::{MONITORS, size_with};

use super::reasons::Reason;
use super::rows::Row;
use super::words::{self, say};
use super::{Menu, draft, saved};

const SIZE: Row = Row::Engine(SettingId::Resolution);

/// A size as the player knows it: the monitor's in its pixels while it is the one in use.
fn said(menu: &Menu, word: &str) -> String {
    match menu.held.output {
        (w, h) if word == MONITORS && w > 0 && menu.held.running(SIZE) == Some(0) => format!("{w}x{h}"),
        _ if word == MONITORS => words::engine_choice(SettingId::Resolution, SettingId::Resolution.spec().options[0]),
        _ => word.to_owned(),
    }
}

/// Which size the mode on `row` takes away and which it brings, or that the player's own stays. Nothing of one that is
/// not being chosen, and nothing with a resolution prepared beside it, which goes over the mode's: one chosen, or that
/// of the copy of the settings the mode came with.
pub(super) fn of_the_size(menu: &Menu, row: Row) -> Option<Reason> {
    let tried = menu.edit.filter(|_| menu.selected() == Some(row));
    let comes_with_it = tried.is_none() && menu.beside.iter().any(|loose| saved::place(SIZE) == Some((loose.0, loose.1)));
    if comes_with_it || draft::staged(menu, SIZE) {
        return None;
    }
    let chosen = || draft::chosen(menu, row).filter(|_| draft::staged(menu, row));
    let size = size_with(menu.held.file(), saved::word(row, tried.or_else(chosen)?)?)?;
    let [now, then] = [&size.now, &size.then].map(|word| said(menu, word));
    let text = match size.kept {
        true => say("menu.why.mode_keeps_size", &[&then]),
        false if now != then => say("menu.why.mode_changes_size", &[&now, &then]),
        false => return None,
    };
    Some(Reason { text, cannot: false, marked: false })
}
