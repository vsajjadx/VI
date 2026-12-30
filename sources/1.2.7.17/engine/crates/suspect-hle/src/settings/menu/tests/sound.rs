//! The row of the sound output: what plays, and why the choice does nothing.

use super::*;
use crate::modules::audio::set_no_audio_output;
use crate::speakers::status::{Sent, Setup, setup_begins, setup_ends, stream};
use crate::speakers::{Asked, Endpoint, KEY, Why};

const FRONT_PAIR: u32 = 0x6;
const OF_51: u32 = 0x7E;

/// The title's setup went well on a 5.1 output, with the sounds of `objects`.
fn plays(asked: Asked, objects: u32) {
    setup_begins();
    stream(Sent { objects, ..Sent::default() });
    setup_ends(Setup {
        works: true,
        asked,
        endpoint: Some(Endpoint { channels: 6, mask: 0x3F, rate: 48_000, form_factor: Some(1), dynamic: Some(0), ..Endpoint::default() }),
        why: Why::AskedSurround,
        headphones: (1, 0),
        force_stereo: false,
        other_output: false,
        fallback: None,
    });
}

#[test]
fn what_plays_is_green_only_where_it_is_what_was_asked_for() {
    let Some(rig) = alone("sound::what_plays_is_green_only_where_it_is_what_was_asked_for") else { return };
    let row = own(KEY).unwrap();
    let now = || reasons::running_now(&rig.menu, row).unwrap();
    let said = |words: &str, colour| (words.to_owned(), colour);
    assert!(reasons::running_now(&rig.menu, row).is_none(), "nothing is set up yet");
    plays(Asked::Surround, OF_51);
    assert_eq!(now(), said("6 channels (5.1)", theme::ACCENT));
    plays(Asked::Stereo, FRONT_PAIR);
    assert_eq!(now(), said("2 of 6 channels (5.1)", theme::ACCENT));
    plays(Asked::Surround, FRONT_PAIR);
    assert_eq!(now(), said("2 of 6 channels (5.1)", theme::WARN));
    set_no_audio_output(true);
    assert_eq!(now(), said("No output", theme::WARN));
}
#[test]
fn the_row_says_why_a_choice_does_less_or_nothing() {
    let Some(mut rig) = alone("sound::the_row_says_why_a_choice_does_less_or_nothing") else { return };
    let row = own(KEY).unwrap();
    let why = |menu: &Menu| {
        let all = reasons::as_prepared(menu);
        reasons::why_not(menu, row, &all, None).map(|why| (why.text, why.marked))
    };
    let told = |key: &'static str| Some((t(key).to_owned(), false));
    go_to(&mut rig.menu, row);
    assert_eq!(why(&rig.menu), None, "nothing is set up yet");

    // As the player starts: the way to the surround of this output is said.
    plays(Asked::Game, FRONT_PAIR);
    assert_eq!(why(&rig.menu), told("menu.why.surround_unused"));
    plays(Asked::Game, OF_51);
    assert_eq!(why(&rig.menu), None, "the title sends it by itself");

    rig.menu.set(row, 1);
    plays(Asked::Surround, OF_51);
    assert_eq!(why(&rig.menu), None);
    plays(Asked::Surround, FRONT_PAIR);
    assert_eq!(why(&rig.menu), told("menu.why.surround_failed"));

    crate::speakers::status::leave_alone();
    assert_eq!(why(&rig.menu), Some((t("menu.why.sound_left_alone").to_owned(), true)));
}
