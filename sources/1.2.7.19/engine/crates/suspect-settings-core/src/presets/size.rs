//! What a picture mode does with the size of the output. A mode whose name is a size writes it; the others only ask for
//! the monitor's, and leave one the player chose himself as it is. Both the launcher and F10 say it before the mode is
//! applied, from [`size_with`].

use super::{apply_picture_mode, picture_mode, validated};
use crate::own;
use crate::toml::{UnifiedDoc, UnifiedValue};

pub const SIZE: (&str, &str) = ("display", "resolution");
/// The option's word for the monitor's own size, its default.
pub const MONITORS: &str = "match_monitor";

/// The output's size as it is and as a picture mode leaves it, in the words of `display.resolution`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeSize {
    pub now: String,
    pub then: String,
    /// The player chose the size and the mode, which asks for the monitor's, leaves it.
    pub kept: bool,
}

fn size_in(doc: &UnifiedDoc) -> String {
    let word = doc.get(SIZE.0, SIZE.1).and_then(|value| validated(SIZE.0, SIZE.1, value)).and_then(|value| value.scalar_text());
    word.unwrap_or_else(|| MONITORS.to_owned())
}

fn asked_by(mode: &str) -> Option<&'static str> {
    picture_mode(mode)?.sets.iter().find(|(section, key, _)| (*section, *key) == SIZE).map(|(.., word)| *word)
}

/// Whether a mode's word for the size is the monitor's: it promises no size, so it holds with any the player chooses.
pub(super) fn asks_for_the_monitors(set: (&str, &str, &str)) -> bool {
    set == (SIZE.0, SIZE.1, MONITORS)
}

/// Whether the size of `doc` stays with a mode that asks for the monitor's: the player chose it. One that the mode
/// named in the file wrote is no choice of his, also when another option has ended that mode since.
pub(super) fn stays(doc: &UnifiedDoc, set: (&str, &str, &str)) -> bool {
    let size = size_in(doc);
    let named = doc.get(own::SECTION, own::PICTURE_MODE).and_then(UnifiedValue::as_str);
    asks_for_the_monitors(set) && size != MONITORS && named.and_then(asked_by) != Some(size.as_str())
}

/// The option that picking the mode `key` may take out of a file, where [`stays`] does not leave it: a copy of the
/// settings that has the mode and a size of the player's puts that size back after it.
pub fn may_take_out(key: &str) -> &'static [(&'static str, &'static str)] {
    if asked_by(key) == Some(MONITORS) { &[SIZE] } else { &[] }
}

/// What picking the mode `key` in place of what `doc` has does with the size; `None` for one that says nothing of it.
pub fn size_with(doc: &UnifiedDoc, key: &str) -> Option<ModeSize> {
    let asked = asked_by(key)?;
    let mut after = doc.clone();
    apply_picture_mode(&mut after, key);
    let (now, then) = (size_in(doc), size_in(&after));
    let kept = then != asked;
    Some(ModeSize { now, then, kept })
}

#[cfg(test)]
mod tests {
    use super::super::{PICTURE_MODES, picture_mode_in};
    use super::*;

    fn with(size: &str) -> UnifiedDoc {
        let mut doc = UnifiedDoc::new();
        doc.set(SIZE.0, SIZE.1, size);
        doc
    }

    fn after(doc: &UnifiedDoc, modes: &[&str]) -> UnifiedDoc {
        let mut doc = doc.clone();
        for mode in modes {
            let told = size_with(&doc, mode);
            let was = size_in(&doc);
            assert!(apply_picture_mode(&mut doc, mode));
            assert_eq!(picture_mode_in(&doc), *mode, "with {}", size_in(&doc));
            match told {
                Some(told) => assert_eq!((told.now, told.then), (was, size_in(&doc)), "{mode}: what is said is what is done"),
                None => assert_eq!(size_in(&doc), was, "{mode}: nothing said, nothing done"),
            }
        }
        doc
    }

    #[test]
    fn a_mode_that_names_no_size_keeps_the_one_the_player_chose() {
        for mode in ["series-s-upscaled", "series-s", "series-x", "ps5-pro"] {
            for size in ["1920x1080", "3440x1440", "2560x1440"] {
                assert_eq!(size_in(&after(&with(size), &[mode])), size, "{mode}");
            }
            assert_eq!(size_in(&after(&with(MONITORS), &[mode])), MONITORS);
            assert_eq!(size_in(&after(&UnifiedDoc::new(), &[mode])), MONITORS);
        }
        let of = |size: &str, mode: &str| size_with(&with(size), mode).map(|told| (told.now, told.then, told.kept));
        let own = "1920x1080".to_owned();
        assert_eq!(of("1920x1080", "series-x"), Some((own.clone(), own.clone(), true)));
        assert_eq!(of(MONITORS, "series-x"), Some((MONITORS.into(), MONITORS.into(), false)));
        assert_eq!(of("1920x1080", "ps5-pro"), None);
        assert_eq!(of("1920x1080", "custom"), None);
        // From one to another it stays too, and also with an option of the set changed in between.
        assert_eq!(size_in(&after(&with("1920x1080"), &["series-x", "series-s", "ps5-pro", "series-s-upscaled"])), "1920x1080");
        let mut changed = after(&with("1920x1080"), &["native-1440p"]);
        changed.set(SIZE.0, SIZE.1, "1920x1080");
        assert_eq!(picture_mode_in(&changed), "custom");
        assert_eq!(size_in(&after(&changed, &["series-x"])), "1920x1080");
    }

    #[test]
    fn a_mode_named_by_its_size_writes_it_and_says_which_it_was() {
        for mode in ["1080p-to-1440p", "1080p-upscaled", "native-1440p"] {
            for size in ["1920x1080", MONITORS] {
                let told = size_with(&with(size), mode).unwrap();
                assert_eq!((told.now.as_str(), told.then.as_str(), told.kept), (size, "2560x1440", false), "{mode}");
            }
            let same = size_with(&with("2560x1440"), mode).unwrap();
            assert_eq!((same.now == same.then, same.kept), (true, false));
            // The size a mode wrote is no choice of the player's: the next one takes it away again, and says so.
            let left = after(&with("1920x1080"), &[mode]);
            let told = size_with(&left, "series-x").unwrap();
            assert_eq!((told.now.as_str(), told.then.as_str(), told.kept), ("2560x1440", MONITORS, false), "{mode}");
            assert_eq!(size_in(&after(&left, &["series-x"])), MONITORS);
        }
        let naming: Vec<&str> = PICTURE_MODES.iter().filter(|mode| asked_by(mode.key).is_some_and(|size| size != MONITORS)).map(|mode| mode.key).collect();
        assert_eq!(naming, ["1080p-to-1440p", "1080p-upscaled", "native-1440p"], "the launcher and F10 name these as the ones that set it");
    }

    /// A size changed after a mode that asks for the monitor's does not end the mode; any other does.
    #[test]
    fn a_mode_that_names_no_size_holds_with_any() {
        let mut doc = after(&UnifiedDoc::new(), &["series-x"]);
        doc.set(SIZE.0, SIZE.1, "1920x1080");
        assert_eq!(picture_mode_in(&doc), "series-x");
        let mut doc = after(&UnifiedDoc::new(), &["native-1440p"]);
        doc.set(SIZE.0, SIZE.1, "1920x1080");
        assert_eq!(picture_mode_in(&doc), "custom");
        assert_eq!(doc.get(own::SECTION, own::PICTURE_MODE).and_then(UnifiedValue::as_str), Some("native-1440p"));
    }
}