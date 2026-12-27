//! Speaker settings belong to VI's launcher profile, not the title's graphics file.
use super::Opt;
use SpeakerControl::{Gain, Output, Scanner};
use larp_game::settings::{Choice, Page, Setting, SpeakerControl, Target, TitleChoices, When};

const SWITCH: &[Choice] = &[
    Choice {
        text: "Off",
        value: 0.0,
    },
    Choice {
        text: "On",
        value: 1.0,
    },
];

macro_rules! levels {
    ($($level:literal),+) => {
        &[$(Choice { text: concat!(stringify!($level), " dB"), value: $level as f64 }),+]
    };
}

const CONTROLS: &[Setting] = &[
    Setting {
        key: "VI_DS_SPEAKER",
        page: Page::Picture,
        label: "DualSense speaker",
        about: "Off mutes controller effects. Disconnect the DualSense to hear them on the main speakers.",
        target: Target::Speaker(Output),
        choices: TitleChoices::Fixed(SWITCH),
        when: When::Now,
        env: None,
    },
    Setting {
        key: "VI_DS_SPEAKER_GAIN_DB",
        page: Page::Picture,
        label: "Speaker volume",
        about: "Adjust live from -30 to +24 dB. A short tone previews the level when the speaker is quiet.",
        target: Target::Speaker(Gain),
        choices: TitleChoices::Fixed(levels![
            -30, -29, -28, -27, -26, -25, -24, -23, -22, -21, -20, -19, -18, -17, -16, -15, -14,
            -13, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9,
            10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24
        ]),
        when: When::Now,
        env: None,
    },
    Setting {
        key: "VI_DS_SPEAKER_RADIO",
        page: Page::Picture,
        label: "Police scanner on speaker",
        about: "Play police radio on the DualSense. Switch off to hear it in the main mix. Nearby vehicle sounds stay in the world.",
        target: Target::Speaker(Scanner),
        choices: TitleChoices::Fixed(SWITCH),
        when: When::Now,
        env: None,
    },
];

/// The launcher supplies the starting values. They stay editable in F1.
pub(super) fn append(opts: &mut Vec<Opt>, (enabled, db, radio): (bool, i32, bool)) {
    let picks = [
        usize::from(enabled),
        (db.clamp(-30, 24) + 30) as usize,
        usize::from(radio),
    ];
    for (def, i) in CONTROLS.iter().zip(picks) {
        opts.push(Opt {
            def,
            wanted: Some(i),
            running: Some(i),
            queued: None,
            title: None,
            env: None,
        });
    }
}

fn values(opts: &[Opt]) -> [(&'static str, i32); 3] {
    [Output, Gain, Scanner].map(|control| {
        let opt = opts
            .iter()
            .find(|o| o.def.target == Target::Speaker(control))
            .expect("speaker controls are installed together");
        (opt.def.key, opt.written().unwrap_or_default() as i32)
    })
}

pub(super) fn apply(opts: &[Opt]) {
    let prefs = values(opts);
    #[cfg(windows)]
    crate::modules::gameinput::set_live_speaker(prefs[0].1 != 0, prefs[1].1, prefs[2].1 != 0);
    larp_gpu::overlay::persist_live_values(&prefs);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_speaker_levels_and_switches_round_trip_independently() {
        for db in -30..=24 {
            for enabled in [false, true] {
                for radio in [false, true] {
                    let mut opts = Vec::new();
                    append(&mut opts, (enabled, db, radio));
                    assert_eq!(
                        values(&opts),
                        [
                            ("VI_DS_SPEAKER", i32::from(enabled)),
                            ("VI_DS_SPEAKER_GAIN_DB", db),
                            ("VI_DS_SPEAKER_RADIO", i32::from(radio)),
                        ]
                    );
                    assert!(
                        opts.iter()
                            .all(|o| o.env.is_none() && o.when(false) == When::Now)
                    );
                    assert_eq!(opts[1].text(opts[1].wanted), format!("{db} dB"));
                }
            }
        }
    }
}
