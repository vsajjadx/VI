// Copyright (C) 2026 the Kelvaroq contributors.
// Copyright (C) 2026 DKSuspect.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Three fields of the title's settings block that decide much of its light and that its own levels never raise:
//! `volumetrics_raymarch_quality`, `ambient_lighting_quality` and `particle_lighting_quality`. Left alone they run at
//! Medium, Medium and Low whatever the rest is set to.
//!
//! A value of ours goes in only where the title's own is one of the field's levels, 0 to 3: another build of the title
//! may keep something else at these places. `SUSPECT_HIDDEN_LEVELS_GUARD=0` writes it without looking.
//!
//! Adapted from `settings/hidden.rs` of Kelvaroq-Resurrectum (GPL-3.0-or-later). The fields were found by fever308
//! (RicerBoy/DropItLikeItsHot #406), their levels by 808squigg (Fidelity 1.7.2). Changed here: the guard is asked at
//! every write, so the saved `[raw_block]` values and the menu's live changes pass it too, and it has a switch.

use std::sync::OnceLock;

pub(super) const KEYS: [&str; 3] = ["volumetrics_raymarch_quality", "ambient_lighting_quality", "particle_lighting_quality"];

/// Whether the title's own value of `key` is none of its levels, so the field is not ours to write. `title`: that
/// value, `None` while nobody has read it.
fn unknown(key: &str, title: Option<f64>) -> bool {
    KEYS.contains(&key) && title.is_some_and(|own| ![0.0, 1.0, 2.0, 3.0].contains(&own))
}

/// Whether the field `key` keeps what the title has in it, for the run.
pub(super) fn left_alone(key: &str, title: Option<f64>) -> bool {
    if !unknown(key, title) {
        return false;
    }
    static GUARDED: OnceLock<bool> = OnceLock::new();
    if !*GUARDED.get_or_init(|| !super::env_flag_off(std::env::var("SUSPECT_HIDDEN_LEVELS_GUARD").ok().as_deref())) {
        return false;
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        println!(
            "settings       {key} left alone: the title keeps {} there, which is none of its levels (SUSPECT_HIDDEN_LEVELS_GUARD=0 writes it all the same)",
            title.unwrap_or_default()
        );
    });
    true
}

#[cfg(test)]
mod tests {
    use suspect_game::settings::{BLOCK_SIZE, Kind, SETTINGS, Target};
    use suspect_settings_core::toml::UnifiedDoc;

    use super::super::{Opt, State, apply_ours, boot, effective_block_value, file, read, state, store, write};
    use super::*;

    fn field(key: &str) -> usize {
        let def = SETTINGS.iter().find(|def| def.key == key).expect(key);
        let Target::Field { at, kind: Kind::I32 } = def.target else { panic!("{key}") };
        assert_eq!(def.choices.iter().map(|choice| choice.value).collect::<Vec<_>>(), [0.0, 1.0, 2.0, 3.0], "{key}");
        at
    }

    #[test]
    fn a_value_goes_in_only_over_one_of_the_levels() {
        for key in KEYS {
            for own in [0.0, 1.0, 2.0, 3.0] {
                assert!(!unknown(key, Some(own)), "{key} over {own}");
                assert_eq!(effective_block_value(key, Some(3.0), false, true, Some(own), false), Some(3.0), "{key} over {own}");
            }
            for own in [-1.0, 4.0, 1_065_353_216.0] {
                assert!(unknown(key, Some(own)), "{key} over {own}");
                assert_eq!(effective_block_value(key, Some(3.0), false, true, Some(own), false), None, "{key} over {own}");
            }
            assert!(!unknown(key, None), "{key}: nobody has read the title's yet");
        }
        assert!(!unknown("volumetrics_lighting_quality", Some(7.0)), "no other field is looked at");
        assert_eq!(effective_block_value("volumetrics_lighting_quality", Some(3.0), false, true, Some(7.0), false), Some(3.0));
    }

    /// The whole way: a saved `[raw_block]` value over a block as the title fills it, twice, since the second apply no
    /// longer reads the title's own; with the guard, and with its switch off.
    #[test]
    fn a_saved_value_reaches_a_known_field_and_never_another_builds() {
        const NAME: &str = "settings::hidden::tests::a_saved_value_reaches_a_known_field_and_never_another_builds";
        const CHILD: &str = "SUSPECT_TEST_HIDDEN_LEVELS";
        if std::env::var_os(CHILD).is_none() {
            // The settings' state is one for the whole program, and so is the switch.
            for switch in [None, Some("0")] {
                let mut child = std::process::Command::new(std::env::current_exe().unwrap());
                child.args(["--exact", NAME, "--nocapture"]).env(CHILD, "1").env_remove("SUSPECT_HIDDEN_LEVELS_GUARD");
                if let Some(word) = switch {
                    child.env("SUSPECT_HIDDEN_LEVELS_GUARD", word);
                }
                assert!(child.status().unwrap().success(), "{switch:?}");
            }
            return;
        }
        let on = std::env::var_os("SUSPECT_HIDDEN_LEVELS_GUARD").is_none();
        for key in KEYS {
            let at = field(key);
            for (own, guarded) in [(1.0, 3.0), (0.0, 3.0), (3.0, 3.0), (640.0, 640.0), (-2.0, -2.0)] {
                let then = if on { guarded } else { 3.0 };
                *state() = Some(State {
                    path: std::path::PathBuf::new(),
                    file: file::File::parse(""),
                    opts: SETTINGS
                        .iter()
                        .map(|def| Opt { def, wanted: None, running: None, launch_value: None, queued: None, title: None, env: None })
                        .collect(),
                    store: store::Store::default(),
                    manager: None,
                    live: false,
                    applied: false,
                });
                let stamps = boot::raw_stamps(&UnifiedDoc::parse(&format!("[raw_block]\n{key} = \"ultra\"\n")));
                assert_eq!(stamps.len(), 1, "{key}");
                for time in 0..2 {
                    let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
                    let block = copy.as_mut_ptr().cast::<u8>();
                    // SAFETY: our own block of BLOCK_SIZE bytes.
                    let got = unsafe {
                        write(block, at, Kind::I32, own);
                        apply_ours(block, &stamps).expect("settings state");
                        read(block, at, Kind::I32)
                    };
                    assert_eq!(got, then, "{key} over {own}, apply {time}");
                }
            }
        }
    }
}
