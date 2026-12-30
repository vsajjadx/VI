//! The menu's rows as the settings file has them: each one's section and key, and the words that stand for its values
//! there. What the profiles, the last stable settings, the recommendations and the benchmark's results are written in.

use suspect_ingame_ui::SettingId;
use suspect_ingame_ui::settings::value;
use suspect_settings_core::offered;
use suspect_settings_core::own::{OWN, PICTURE_MODE, SECTION};
use suspect_settings_core::presets::{self, picture_mode_in};
use suspect_settings_core::toml::{UnifiedDoc, UnifiedValue};

use super::rows::{Row, own};
use super::words::own_words;
use crate::settings::overlay::{canon_entry, put_number, token_index};
use crate::settings::unified_config::{self, engine_game_value_to_toml, game_setting_location};

const GRAPHICS: &str = "graphics";
const RECONSTRUCTION: &str = "ray_reconstruction";
/// The title's own value, said outright: a key a copy does not have is one it says nothing of.
const TITLES_OWN: &str = "default";

/// The section and key of `row`; `None` for a row that is no option of the file.
pub(super) fn place(row: Row) -> Option<(&'static str, &'static str)> {
    match row {
        Row::Own(i) => OWN.get(i).map(|def| (SECTION, def.key)),
        Row::Engine(id) => id.canon().map(|canon| (canon.section, canon.key)).or_else(|| id.game_key().map(game_setting_location)),
        _ => None,
    }
}

/// The row of an option of the file. The latency's key is two rows of the engine's: the one with all its values.
pub(super) fn row_of(section: &str, key: &str) -> Option<Row> {
    if section == SECTION {
        return own(key);
    }
    let there = |id: &SettingId| *id != SettingId::FrameWarp && place(Row::Engine(*id)) == Some((section, key));
    SettingId::ALL.into_iter().find(there).map(Row::Engine)
}

fn words(row: Row) -> Vec<&'static str> {
    match row {
        Row::Own(i) => OWN.get(i).map(own_words).unwrap_or_default(),
        Row::Engine(id) => id.canon().map_or(id.spec().options, |canon| canon.tokens).to_vec(),
        _ => Vec::new(),
    }
}

/// The file's word for the value `v` of `row`.
pub(super) fn word(row: Row, v: u16) -> Option<&'static str> {
    words(row).get(usize::from(v)).map(|word| if word.is_empty() { TITLES_OWN } else { *word })
}

/// The first value of `row` with that word.
pub(super) fn of_word(row: Row, word: &str) -> Option<u16> {
    let is = |have: &&str| have.eq_ignore_ascii_case(word) || (word == TITLES_OWN && have.is_empty());
    let at = words(row).iter().position(is)?;
    u16::try_from(at).ok()
}

/// The value `doc` has for `row`; `None` where it says nothing of it, or a value the menu has no choice for.
pub(super) fn value_in(doc: &UnifiedDoc, row: Row) -> Option<u16> {
    let (section, key) = place(row)?;
    let said = doc.get(section, key);
    let is_on = |key: &str| doc.get(GRAPHICS, key).and_then(UnifiedValue::as_bool);
    let Row::Engine(id) = row else {
        let text = said?.scalar_text()?;
        return of_word(row, if key == PICTURE_MODE { picture_mode_in(doc) } else { own_word(row, &text)? });
    };
    match id {
        // One option of the menu's, two keys of the file's.
        SettingId::Upscaler => {
            let reconstruct = is_on(RECONSTRUCTION);
            let v = match said {
                Some(value) => index(row, value)?,
                None => reconstruct.map(|_| value::UPSCALER_DLSS)?,
            };
            Some(if v == value::UPSCALER_DLSS && reconstruct == Some(true) { value::UPSCALER_DLSS_RR } else { v })
        }
        SettingId::MotionBlur => {
            let scale = value_in(doc, Row::Engine(SettingId::MotionBlurScale));
            match said {
                None => scale.map(|v| v + 1),
                Some(on) if on.as_bool()? => Some(scale.unwrap_or(SettingId::MotionBlurScale.spec().default) + 1),
                Some(_) => Some(value::OFF),
            }
        }
        SettingId::FrameWarp => Some(u16::from(said?.scalar_text()? == "frame_warp")),
        _ => index(row, said?),
    }
}

/// The value the whole settings file `doc` gives `row`: `usual` where it has no key for it.
pub(super) fn value_or(doc: &UnifiedDoc, row: Row, usual: Option<u16>) -> Option<u16> {
    value_in(doc, row).or_else(|| {
        let (section, key) = place(row)?;
        usual.filter(|_| doc.get(section, key).is_none())
    })
}

fn own_word(row: Row, text: &str) -> Option<&'static str> {
    let Row::Own(i) = row else { return None };
    OWN.get(i)?.word(text)
}

fn index(row: Row, value: &UnifiedValue) -> Option<u16> {
    let Row::Engine(id) = row else { return None };
    if let Some(at) = id.canon().and_then(|canon| token_index(canon, value)) {
        return u16::try_from(at).ok();
    }
    let text = value.scalar_text()?;
    of_word(row, &text).or_else(|| {
        // The file has a percentage without its sign.
        let figure = |text: &str| text.trim_end_matches('%').parse::<f64>().ok();
        let number = figure(&text)?;
        let at = words(row).iter().position(|have| figure(have).is_some_and(|have| (have - number).abs() < 1e-6))?;
        u16::try_from(at).ok()
    })
}

/// What the settings file keeps for the value `v` of `row`; `None` for the title's own, which needs no key.
fn kept(row: Row, v: u16) -> Option<UnifiedValue> {
    let word = word(row, v)?;
    match row {
        Row::Engine(SettingId::MotionBlur) => Some(UnifiedValue::Bool(v != value::OFF)),
        Row::Engine(id) if id.canon().is_some() => canon_entry(id, v).map_or_else(|_| Some(UnifiedValue::from(word)), |(_, value)| value),
        Row::Engine(id) => engine_game_value_to_toml(id.game_key()?, word)?.as_str().map(|text| UnifiedValue::from(text.as_str())),
        _ => Some(UnifiedValue::from(word)),
    }
}

/// Writes the value `v` of `row` into `doc` as the settings file has it: without a key for the title's own.
pub(super) fn set(doc: &mut UnifiedDoc, row: Row, v: u16) {
    put(doc, row, v);
    if let Some((section, key)) = place(row).filter(|_| kept(row, v).is_none()) {
        doc.remove(section, key);
    }
}

/// The same with the title's own said too: for a copy of some of the rows.
pub(super) fn put(doc: &mut UnifiedDoc, row: Row, v: u16) {
    // The latency's other row has said it.
    let Some((section, key)) = place(row).filter(|_| row != Row::Engine(SettingId::FrameWarp)) else { return };
    if row == Row::Engine(SettingId::Upscaler) {
        doc.set(GRAPHICS, RECONSTRUCTION, UnifiedValue::Bool(v == value::UPSCALER_DLSS_RR));
    }
    doc.set(section, key, kept(row, v).unwrap_or_else(|| UnifiedValue::from(TITLES_OWN)));
}

// ---- What no choice of a row stands for --------------------------------------------

/// A key of the file beside the rows' choices: its section, its name and its value there, `None` for no key. An option
/// without a row, or a value that is none of its row's (a frame limit of 144).
pub(super) type Loose = (&'static str, &'static str, Option<UnifiedValue>);

/// What `doc` has for `row`, where none of its choices is that.
pub(super) fn loose(doc: &UnifiedDoc, row: Row) -> Option<Loose> {
    let (section, key) = place(row)?;
    let value = doc.get(section, key).filter(|_| value_in(doc, row).is_none())?;
    Some((section, key, Some(value.clone())))
}

/// The fields of the title's that choosing `v` for `row` takes out of the file; of a picture mode, the player's size.
pub(super) fn governed(row: Row, v: u16) -> &'static [(&'static str, &'static str)] {
    let Row::Own(i) = row else { return &[] };
    OWN.get(i).zip(word(row, v)).map_or(&[], |(def, word)| match def.key {
        PICTURE_MODE => presets::size::may_take_out(word),
        key => presets::governed(key, word),
    })
}

/// Whether it is a change of its own; a field that goes with the option that takes it out is told with that one, and an
/// option that is not offered is not told at all.
pub(super) fn counts((section, key, value): &Loose) -> bool {
    // The name of a picture mode whose options are told one by one, or are here already.
    if (*section, *key) == (SECTION, PICTURE_MODE) {
        return true;
    }
    if !offered::option(section, key) {
        return false;
    }
    let Some(row) = row_of(section, key) else { return true };
    let mut alone = UnifiedDoc::new();
    if let Some(value) = value {
        alone.set(section, key, value.clone());
    }
    value_in(&alone, row).is_none()
}

/// What of the copy `doc` goes into the file with `picks`, the choices of its `rows` that differ from the file's: the
/// values no choice stands for, and the fields that one of `picks` takes out and the copy has.
pub(super) fn beside(doc: &UnifiedDoc, file: &UnifiedDoc, rows: impl Iterator<Item = Row>, picks: &[(Row, u16)]) -> Vec<Loose> {
    let text = |doc: &UnifiedDoc, section: &str, key: &str| doc.get(section, key).and_then(UnifiedValue::scalar_text);
    let numbers = rows.filter_map(|row| loose(doc, row)).filter(|(section, key, _)| text(doc, section, key) != text(file, section, key));
    let fields = picks
        .iter()
        .flat_map(|&(row, v)| governed(row, v))
        .filter(|&&at| !picks.iter().any(|&(row, _)| place(row) == Some(at)))
        .filter(|(section, key)| text(doc, section, key).is_some_and(|text| text != TITLES_OWN))
        .map(|&(section, key)| (section, key, doc.get(section, key).cloned()));
    numbers.chain(fields).collect()
}

/// What the copy `doc` has of `rows`, options that are not offered, where `file` has something else.
pub(super) fn untold(doc: &UnifiedDoc, file: &UnifiedDoc, rows: impl Iterator<Item = Row>) -> Vec<Loose> {
    let said = |doc: &UnifiedDoc, section: &str, key: &str| {
        doc.get(section, key).filter(|value| value.scalar_text().is_none_or(|text| text != TITLES_OWN)).cloned()
    };
    let keys = rows.filter_map(place).map(|(section, key)| (section, key, said(doc, section, key)));
    keys.filter(|(section, key, value)| *value != said(file, section, key)).collect()
}

pub(super) fn put_loose(doc: &mut UnifiedDoc, (section, key, value): &Loose) {
    match value {
        Some(value) => doc.set(section, key, value.clone()),
        None => drop(doc.remove(section, key)),
    }
}

/// Puts `keys` in the settings file, and in force what the game takes while it runs.
pub(super) fn write(keys: &[Loose]) -> std::io::Result<()> {
    if let Some(settings) = unified_config::active_path() {
        unified_config::update_async(&settings, |doc| {
            let mut canonical = doc.canonical_doc();
            keys.iter().for_each(|key| put_loose(&mut canonical, key));
            *doc = unified_config::UnifiedDocument::from_file_text(&canonical.to_toml());
        })?;
        // Some of them are of a graphics preset: its row's name is of the file as it is now.
        crate::settings::store::saved_options_changed();
    }
    for (section, key, value) in keys {
        let number = value.as_ref().and_then(UnifiedValue::scalar_text).and_then(|text| text.trim().parse().ok());
        if let (Some(Row::Engine(id)), Some(number)) = (row_of(section, key), number) {
            put_number(id, number);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::rows::{left_out, options, unlisted};
    use super::*;

    /// Rows without a value of their own in the file: a set of the others, and a switch of the menu.
    fn has_none(row: Row) -> bool {
        matches!(row, Row::Engine(SettingId::GraphicsPreset | SettingId::RawTweaks))
    }

    #[test]
    fn every_value_of_every_row_is_read_back_from_a_copy() {
        for row in options().filter(|&row| !has_none(row) && place(row).is_some()) {
            // The picture mode is one only while the options of its set are too.
            if row == own(PICTURE_MODE).unwrap() || row == Row::Engine(SettingId::FrameWarp) || row == Row::Engine(SettingId::RayReconstruction) {
                continue;
            }
            let of_two = |v: u16| {
                let Row::Engine(SettingId::MotionBlur) = row else { return UnifiedDoc::new() };
                let mut doc = UnifiedDoc::new();
                put(&mut doc, Row::Engine(SettingId::MotionBlurScale), v.saturating_sub(1));
                doc
            };
            for v in 0..u16::try_from(words(row).len()).unwrap() {
                let mut doc = of_two(v);
                put(&mut doc, row, v);
                let read = UnifiedDoc::parse(&doc.to_toml());
                // No cap on the memory is what this one is without a choice.
                let same = if (row, v) == (Row::Engine(SettingId::VramLimit), 0) { 1 } else { v };
                // And the file's reader takes this one out: no interval of its own is no key.
                if (row, v) == (Row::Engine(SettingId::SyncInterval), 0) {
                    assert_eq!(value_or(&read, row, Some(0)), Some(0));
                    continue;
                }
                assert_eq!(value_in(&read, row), Some(same), "{row:?}: {:?}", place(row));
                set(&mut doc, row, v);
                let usual = word(row, v) == Some(TITLES_OWN);
                assert!(value_in(&doc, row) == Some(same) || (usual && value_in(&doc, row).is_none()), "{row:?}");
            }
            assert_eq!(value_in(&UnifiedDoc::new(), row), None, "{row:?}: nothing is said of it");
        }
    }

    #[test]
    fn a_key_leads_to_its_row_and_back() {
        for row in options().filter(|&row| row != Row::Engine(SettingId::FrameWarp)) {
            if let Some((section, key)) = place(row) {
                assert_eq!(row_of(section, key), Some(row), "[{section}] {key}");
            }
        }
        assert_eq!(row_of("graphics", "latency_mode"), Some(Row::Engine(SettingId::Reflex)));
        assert!(SettingId::ALL.into_iter().filter(|&id| left_out(id)).all(|id| place(Row::Engine(id)).is_some()));
        assert_eq!(row_of("graphics", "nothing"), None);
    }

    #[test]
    fn what_no_choice_stands_for_goes_back_with_a_copy_and_what_its_choices_take_out() {
        let copy = UnifiedDoc::parse(
            "[display]\nframe_rate = 144\nhdr_peak_nits = 700\n\n[graphics]\ncard_budget = 7000\n\n[raw_block]\nbvh_quality = \"ultra\"\nrt_dynamic_shadows = \"default\"\n",
        );
        let file = UnifiedDoc::parse("[display]\nframe_rate = 60\n\n[graphics]\ncard_budget = 7000\n\n[raw_block]\nbvh_quality = \"ultra\"\n");
        let tracing = own("ray_tracing").unwrap();
        let picks = [(tracing, of_word(tracing, "off").unwrap())];
        let found = beside(&copy, &file, options(), &picks);
        let keys: Vec<(&str, bool)> = found.iter().map(|loose| (loose.1, counts(loose))).collect();
        assert_eq!(keys, [("frame_rate", true), ("bvh_quality", false)], "the same or the title's own is nothing to put back");
        assert_eq!(found[0].2, Some(UnifiedValue::Int(144)));
        assert!(beside(&copy, &copy, options(), &[]).is_empty());
        assert!(counts(&("meta", "console", None)) && governed(tracing, of_word(tracing, "full").unwrap()).is_empty());
    }

    #[test]
    fn what_is_not_offered_goes_with_a_copy_and_is_not_told() {
        let copy = UnifiedDoc::parse("[display]\nframe_pacing = \"auto_vrr\"\n\n[raw_block]\ntexture_quality = \"ultra\"\nsharpen_intensity = \"default\"\n");
        let file = UnifiedDoc::parse("[raw_block]\ndesired_fps = \"60\"\n");
        let found = untold(&copy, &file, unlisted());
        let mut keys: Vec<(&str, Option<String>)> = found.iter().map(|(_, key, value)| (*key, value.as_ref().and_then(UnifiedValue::scalar_text))).collect();
        keys.sort_unstable();
        assert_eq!(keys, [("desired_fps", None), ("frame_pacing", Some("auto_vrr".into())), ("texture_quality", Some("ultra".into()))]);
        assert!(!found.iter().any(counts));
        assert!(untold(&copy, &copy, unlisted()).is_empty());
    }

    #[test]
    fn the_two_rows_of_the_latency_are_read_from_its_one_key() {
        let mut doc = UnifiedDoc::new();
        for (v, warp) in [(0, 0), (1, 0), (2, 0), (3, 1)] {
            put(&mut doc, Row::Engine(SettingId::Reflex), v);
            put(&mut doc, Row::Engine(SettingId::FrameWarp), warp);
            assert_eq!(value_in(&doc, Row::Engine(SettingId::Reflex)), Some(v));
            assert_eq!(value_in(&doc, Row::Engine(SettingId::FrameWarp)), Some(warp));
        }
    }
}
