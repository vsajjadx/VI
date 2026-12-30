//! The last settings that held a stretch of play: kept once five minutes went by with the same ones, and brought back,
//! prepared, by the action of that name.

use std::time::{Duration, Instant};

use suspect_gpu::metrics;
use suspect_gpu::vramzones::Zone;
use suspect_ingame_ui::GamePauseState;
use suspect_settings_core::own::{PICTURE_MODE, SECTION};
use suspect_settings_core::presets::picture_mode_in;
use suspect_settings_core::registry::REGISTRY;
use suspect_settings_core::toml::{UnifiedDoc, UnifiedValue};

use super::held::file_now;
use super::rows::{self, Row, at_once, is_a_set};
use super::saved::Loose;
use super::words::t;
use super::{Menu, compare, culprit, saved};
use crate::settings::{copies, unified_config};

/// How long the game runs with the same settings before they count as stable.
const AFTER: Duration = Duration::from_secs(300);
/// The options no row has that a picture mode or a preset sets: the console the title is told it runs on, the memory
/// mode and the size of the interface. With the key of each one's name.
const BESIDE: [(&str, &str, &str); 3] = [
    ("meta", "console", "menu.beside.console"),
    ("graphics", "low_memory", "menu.beside.low_memory"),
    ("graphics", "ui_half", "menu.beside.ui_half"),
];

/// How long this run has played with the same settings.
#[derive(Default)]
pub(super) struct Watch {
    last: Option<Instant>,
    played: Duration,
    kept: bool,
    /// The settings are no longer those the run began with in a way the rows do not tell.
    mixed: bool,
    /// The settings file as this run began with it.
    began: UnifiedDoc,
}

impl Watch {
    pub(super) fn at_start() -> Watch {
        Watch { began: file_now(), ..Watch::default() }
    }

    /// The settings changed: the stretch begins anew.
    pub(super) fn restart(&mut self) {
        (self.played, self.kept) = (Duration::ZERO, false);
    }

    /// A set of options was written into the file, for the next start: nothing of this run is kept any more.
    pub(super) fn stop(&mut self) {
        self.mixed = true;
    }

    /// A second or so passed, played or not; `true` once, when the stretch is long enough.
    fn step(&mut self, now: Instant, playing: bool) -> bool {
        let Some(last) = self.last.replace(now) else { return false };
        if playing {
            self.played += now.saturating_duration_since(last).min(Duration::from_secs(2));
        }
        if self.kept || self.mixed || self.played < AFTER {
            return false;
        }
        self.kept = true;
        true
    }

    fn due(&self, now: Instant) -> bool {
        self.last.is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(1))
    }
}

/// Whether the second just counted is of play: the world is drawn, without the title's own menu or a loading screen.
/// (On a game version whose menus are not known only the draws tell.)
fn is_play(state: GamePauseState, second: Option<metrics::Second>, zone: Zone) -> bool {
    // A card past its last line is not a stable run, whatever it lasted.
    state == GamePauseState::Playing && second.is_some_and(|second| second.draws >= metrics::MENU_DRAWS as f64) && zone != Zone::Critical
}

/// The word `doc` has for an option of [`BESIDE`], its default where it has none.
fn word_of(doc: &UnifiedDoc, section: &str, key: &str) -> String {
    let said = doc.get(section, key).and_then(UnifiedValue::scalar_text).map(|text| text.trim().to_ascii_lowercase());
    said.unwrap_or_else(|| usual(section, key).to_owned())
}

fn usual(section: &str, key: &str) -> &'static str {
    REGISTRY.iter().find(|def| def.section == section && def.key == key).map_or("", |def| def.default)
}

/// The name of an option of [`BESIDE`].
pub(super) fn name(key: &str) -> &'static str {
    BESIDE.iter().find(|(_, of, _)| *of == key).map_or("", |(.., name)| t(name))
}

/// The options of [`BESIDE`] back at their default, where the file has another word, and those that are not offered.
pub(super) fn defaults(menu: &Menu) -> Vec<Loose> {
    let file = menu.held.file();
    let changed = BESIDE.iter().filter(|(section, key, _)| word_of(file, section, key) != usual(section, key));
    changed.map(|&(section, key, _)| (section, key, None)).chain(saved::untold(&UnifiedDoc::new(), file, rows::unlisted())).collect()
}

/// At each poll of the input: once a second, counts the play; after [`AFTER`] of it what this run really runs with is
/// kept, by a thread of its own.
pub(super) fn tick(menu: &mut Menu) {
    let now = Instant::now();
    if !menu.watch.due(now) {
        return;
    }
    let trying = crate::autotune::running() || compare::is_trying(menu) || culprit::is_running(menu);
    let playing = !menu.open && !trying && is_play(crate::mousehook::pause_state(), metrics::last_second(), metrics::zone_of(metrics::vram()).0);
    if !menu.watch.step(now, playing) {
        return;
    }
    let Some(settings) = unified_config::active_path() else { return };
    menu.held.read();
    let doc = ran(menu, menu.held.file().clone());
    let path = copies::stable_path(&settings);
    let written = std::thread::Builder::new().name("suspect-settings".into()).spawn(move || match copies::write(&path, &doc) {
        Ok(()) => tracing::info!("settings: kept as the last stable ones ({} minutes of play)", AFTER.as_secs() / 60),
        Err(e) => tracing::warn!(%e, "settings: the stable ones are not kept"),
    });
    if let Err(e) = written {
        tracing::warn!(%e, "settings: the stable ones are not kept");
    }
}

/// `doc`, the settings file, with what this run has of the options that changed and wait for the next start: those have
/// not been tried. One that a variable fixes for this start stays as the file has it.
pub(super) fn ran(menu: &Menu, mut doc: UnifiedDoc) -> UnifiedDoc {
    let began = &menu.watch.began;
    let as_begun = |doc: &mut UnifiedDoc, section: &'static str, key: &'static str| saved::put_loose(doc, &(section, key, began.get(section, key).cloned()));
    for row in kept_rows().filter(|&row| menu.held.pending(row) && menu.held.lock(row).is_none()) {
        match menu.held.running(row) {
            Some(v) => saved::set(&mut doc, row, v),
            // It began with a value that is none of the row's choices.
            None => saved::place(row).into_iter().for_each(|(section, key)| as_begun(&mut doc, section, key)),
        }
    }
    let without_a_line = BESIDE.iter().map(|&(section, key, _)| (section, key)).chain(rows::unlisted().filter_map(saved::place));
    without_a_line.for_each(|(section, key)| as_begun(&mut doc, section, key));
    doc
}

/// The rows that go back with the stable settings: all but the keys and what else is taken at once, and the set of
/// graphics options, which is what the others make of it.
fn kept_rows() -> impl Iterator<Item = Row> {
    use suspect_ingame_ui::SettingId::GraphicsPreset;
    rows::options().filter(|&row| !at_once(row) && row != Row::Engine(GraphicsPreset))
}

pub(super) struct Stable {
    /// The rows whose value in the copy is not the present one.
    pub(super) picks: Vec<(Row, u16)>,
    /// What else goes back with them: the options no row has, the values no choice stands for, and the picture mode's
    /// name.
    pub(super) beside: Vec<Loose>,
    /// How many of the options stay, for a variable fixes them for this start.
    pub(super) fixed: usize,
}

/// The last stable settings; `None` while there are none.
pub(super) fn read(menu: &Menu) -> Option<Stable> {
    let doc = copies::read(&copies::stable_path(&unified_config::active_path()?))?;
    Some(difference(menu, doc))
}

/// What the whole copy `doc` of the settings changes. The picture mode as the choice of its row would write its whole
/// set again and leave nothing to undo: the options are those of the copy, and only the name goes beside them.
pub(super) fn difference(menu: &Menu, mut doc: UnifiedDoc) -> Stable {
    let rows = || kept_rows().filter(|&row| !is_a_set(row));
    let picks: Vec<(Row, u16)> = rows()
        .filter_map(|row| Some((row, saved::value_or(&doc, row, menu.held.default_of(row))?)))
        .filter(|&(row, v)| !menu.held.has(row, v))
        .collect();
    let file = menu.held.file();
    let mut beside = saved::beside(&doc, file, rows().filter(|&row| menu.held.lock(row).is_none()), &picks);
    let differ = BESIDE.iter().filter(|(section, key, _)| word_of(&doc, section, key) != word_of(file, section, key));
    beside.extend(differ.map(|&(section, key, _)| (section, key, doc.get(section, key).cloned())));
    beside.extend(saved::untold(&doc, file, rows::unlisted()));

    let mut fixed: Vec<_> = picks.iter().filter(|&&(row, v)| menu.held.lock_for(row, v).is_some()).filter_map(|&(row, _)| saved::place(row)).collect();
    fixed.sort_unstable();
    fixed.dedup();
    let in_file = |(section, key): (&'static str, &'static str)| (section, key, file.get(section, key).cloned());
    // A mode whose set is not whole here, for a variable fixes an option of it, is not named.
    fixed.iter().for_each(|&at| saved::put_loose(&mut doc, &in_file(at)));
    let mode = picture_mode_in(&doc);
    // The name the file has may be of a mode that its options had left and those of the copy bring back.
    saved::put_loose(&mut doc, &in_file((SECTION, PICTURE_MODE)));
    if [picture_mode_in(file), picture_mode_in(&doc)].iter().any(|now| *now != mode) {
        beside.push(mode_name(mode));
    }
    Stable { picks, beside, fixed: fixed.len() }
}

/// The picture mode by its name alone.
pub(super) fn mode_name(mode: &str) -> Loose {
    (SECTION, PICTURE_MODE, Some(UnifiedValue::from(mode)))
}

/// Without stable settings yet, what this run has now is kept as such: the way back from another player's.
pub(super) fn keep_now(menu: &mut Menu) {
    if there() {
        return;
    }
    let Some(settings) = unified_config::active_path() else { return };
    match copies::write(&copies::stable_path(&settings), &ran(menu, menu.held.file().clone())) {
        Ok(()) => menu.has_stable = true,
        Err(e) => tracing::warn!(%e, "settings: the stable ones are not kept"),
    }
}

pub(super) fn there() -> bool {
    unified_config::active_path().is_some_and(|settings| copies::stable_path(&settings).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_five_minutes_of_play_with_the_same_settings_are_stable() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        let at = |s: u64| start + Duration::from_secs(s);
        for s in 0..300 {
            assert!(!watch.step(at(s), true), "second {s}");
        }
        watch.restart();
        assert!(!watch.step(at(300), true));
        // A load of ten minutes is not play.
        assert!(!watch.step(at(900), false));
        let told: Vec<u64> = (901..1400).filter(|&s| watch.step(at(s), true)).collect();
        assert_eq!(told, [1199]);
        watch.restart();
        watch.stop();
        assert!(!(1400..1900).any(|s| watch.step(at(s), true)), "with a set written for the next start");
    }

    /// A code is prepared as a copy of the settings is: an option it carries that no row and nothing beside them has
    /// would be left as it is without a word. One that is not offered goes with the others (`saved::untold`).
    #[test]
    fn every_option_of_a_code_can_be_prepared() {
        let rows: Vec<Row> = kept_rows().chain(rows::unlisted()).collect();
        for shared in suspect_settings_core::share::ROWS {
            let (section, key) = (shared.section, shared.key);
            let there = saved::row_of(section, key).is_some_and(|row| rows.contains(&row)) || BESIDE.iter().any(|(s, k, _)| (*s, *k) == (section, key));
            assert!(there, "{}", shared.name());
        }
    }

    #[test]
    fn menus_and_loading_screens_are_no_play() {
        let drawn = |draws: f64| Some(metrics::Second { draws, ..metrics::Second::default() });
        assert!(is_play(GamePauseState::Playing, drawn(900.0), Zone::Normal));
        for state in [GamePauseState::NativePauseMenu, GamePauseState::Frontend, GamePauseState::Loading] {
            assert!(!is_play(state, drawn(900.0), Zone::Normal), "{state:?}");
        }
        // A game version whose menus are not known always says it plays.
        assert!(!is_play(GamePauseState::Playing, drawn(6.0), Zone::Normal), "the world is not drawn");
        assert!(!is_play(GamePauseState::Playing, None, Zone::Normal), "nothing is presented");
        assert!(!is_play(GamePauseState::Playing, drawn(900.0), Zone::Critical));
    }
}
