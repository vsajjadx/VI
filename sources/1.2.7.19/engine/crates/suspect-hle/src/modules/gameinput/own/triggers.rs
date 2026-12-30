//! How strong each DualSense trigger's effects are (`[suspect] ds_strength_left`, `ds_strength_right`): its own
//! strength, else the common one (`[controls] ds_trigger_strength`).

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use suspect_settings_core::own::OwnDef;

use super::super::ps5_trigger::Intensity;

/// A side with no strength of its own.
const COMMON: u8 = u8::MAX;
static LEFT: AtomicU8 = AtomicU8::new(COMMON);
static RIGHT: AtomicU8 = AtomicU8::new(COMMON);

/// The option's words by their number (`suspect_settings_core::own`).
const STRENGTHS: [Intensity; 4] = [Intensity::Strong, Intensity::Medium, Intensity::Weak, Intensity::Off];

fn changed(def: &'static OwnDef, word: &'static str) {
    let side = if def.key == "ds_strength_left" { &LEFT } else { &RIGHT };
    let own = def.number(word).filter(|number| *number >= 0.0);
    side.store(own.map_or(COMMON, |number| number as u8), Relaxed);
}

pub(super) fn listen() {
    for key in ["ds_strength_left", "ds_strength_right"] {
        crate::settings::own::on_change(key, changed);
    }
}

fn strength(side: u8, common: Intensity) -> Intensity {
    STRENGTHS.get(usize::from(side)).copied().unwrap_or(common)
}

/// The left and the right trigger's strength, `common` where a side has none of its own.
pub(in super::super) fn strengths(common: Intensity) -> (Intensity, Intensity) {
    super::listen();
    (strength(LEFT.load(Relaxed), common), strength(RIGHT.load(Relaxed), common))
}

#[cfg(test)]
mod tests {
    use suspect_settings_core::own::find;
    use suspect_settings_core::registry::Kind;

    use super::*;

    /// Issue #182: each trigger's own strength wins, then the common one.
    #[test]
    fn should_pick_each_trigger_strength_by_its_own_value_first() {
        assert_eq!(strength(2, Intensity::Strong), Intensity::Weak);
        assert_eq!(strength(0, Intensity::Percent(40)), Intensity::Strong);
        assert_eq!(strength(COMMON, Intensity::Percent(40)), Intensity::Percent(40));
        assert_eq!(strength(COMMON, Intensity::Off), Intensity::Off);
    }

    #[test]
    fn every_word_of_the_options_is_the_strength_it_names() {
        for key in ["ds_strength_left", "ds_strength_right"] {
            let def = find(key).unwrap();
            let Kind::Enum(choices) = def.kind else { panic!("{key} is no list") };
            assert_eq!(def.default, "common");
            assert!(def.number(def.default).unwrap() < 0.0);
            for choice in choices.iter().filter(|choice| choice.text != "common") {
                let named = Intensity::parse(Some(choice.text)).unwrap();
                assert_eq!(strength(choice.value as u8, Intensity::Percent(1)), named, "{}", choice.text);
            }
        }
    }
}
