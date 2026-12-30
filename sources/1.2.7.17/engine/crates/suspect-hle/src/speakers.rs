//! Which speakers the title plays on: `[suspect] audio_output` (`SUSPECT_AUDIO_OUTPUT`).
//!
//! The title opens a Windows spatial stream and picks its channels from a `headphones` argument that says "headphones"
//! on outputs that are none, a television among them. With it, it asks for the front pair alone, on a 5.1 or 7.1
//! output too. Without it, it asks for the centre, the subwoofer and the surrounds of such an output.
//!
//! Here is what is decided, in functions without Windows: from what an output is ([`Endpoint`]) and what the player
//! asked ([`Asked`]) to what the title is told ([`plan`]), and the way on when that fails ([`rescue`]). The calls are
//! in `spatial_fallback.rs` (the title's setup of its sound), `modules/audio/spatial.rs` (its stream) and
//! [`stream`] (the stream made here when Windows has none for it).
//!
//! Who chose nothing gets the title's own arguments on every output, as in 2.0.1. That an output is real speakers is
//! not guessed: headsets and virtual outputs call themselves speakers too, and one set to 5.1 may have two speakers, or
//! headphones in its front jack. There the title would send its speech to a centre that nobody hears.

pub mod mix;
#[cfg(windows)]
pub mod probe;
pub mod status;
#[cfg(windows)]
pub mod stream;
#[cfg(all(test, windows))]
pub(crate) mod tests;

use std::sync::OnceLock;

/// The option of `suspect.toml`.
pub const KEY: &str = "audio_output";
const VARIABLE: &str = "SUSPECT_AUDIO_OUTPUT";

/// `dwChannelMask` of a wave format.
pub mod speaker {
    pub const FRONT_LEFT: u32 = 0x1;
    pub const FRONT_RIGHT: u32 = 0x2;
    pub const FRONT_CENTER: u32 = 0x4;
    pub const LOW_FREQUENCY: u32 = 0x8;
    pub const BACK_LEFT: u32 = 0x10;
    pub const BACK_RIGHT: u32 = 0x20;
    pub const BACK_CENTER: u32 = 0x100;
    pub const SIDE_LEFT: u32 = 0x200;
    pub const SIDE_RIGHT: u32 = 0x400;
    pub const TOP_FRONT_LEFT: u32 = 0x1000;
    pub const TOP_FRONT_RIGHT: u32 = 0x4000;
    pub const TOP_BACK_LEFT: u32 = 0x8000;
    pub const TOP_BACK_RIGHT: u32 = 0x2_0000;

    pub const BACKS: u32 = BACK_LEFT | BACK_RIGHT;
    pub const SIDES: u32 = SIDE_LEFT | SIDE_RIGHT;
    pub const STEREO: u32 = FRONT_LEFT | FRONT_RIGHT;
    /// 5.1 with its surrounds behind, as Windows names "5.1 surround" of most cards.
    pub const BACK_51: u32 = 0x3F;
    /// 5.1 with its surrounds at the sides.
    pub const SIDE_51: u32 = 0x60F;
    pub const SURROUND_71: u32 = 0x63F;
}

use speaker::{BACKS, FRONT_CENTER, SIDES};

/// What the player asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Asked {
    /// Nothing is changed, as in 2.0.1.
    #[default]
    Game,
    /// Surround on every output Windows gives a centre and surrounds.
    Surround,
    /// The front pair alone.
    Stereo,
    /// Only by the variable, to try it on any output: the stream made here from the start.
    OwnMix,
}

impl Asked {
    pub const ALL: [Asked; 4] = [Asked::Game, Asked::Surround, Asked::Stereo, Asked::OwnMix];

    pub fn word(self) -> &'static str {
        match self {
            Asked::Game => "game",
            Asked::Surround => "surround",
            Asked::Stereo => "stereo",
            Asked::OwnMix => "own-mix",
        }
    }

    pub fn parse(text: &str) -> Option<Asked> {
        Asked::ALL.into_iter().find(|asked| asked.word().eq_ignore_ascii_case(text.trim()))
    }
}

/// What this start has: the option is read once, when the title first sets up its sound.
pub fn asked() -> Asked {
    #[cfg(test)]
    if let Some(asked) = IN_TEST.get() {
        return asked;
    }
    static ASKED: OnceLock<Asked> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let words = Asked::ALL.map(Asked::word);
        suspect_core::switch::word(VARIABLE, &words).and_then(Asked::parse).unwrap_or_default()
    })
}

#[cfg(test)]
thread_local! {
    /// What the player asked for in the test of this thread; `None`: nothing.
    pub static IN_TEST: std::cell::Cell<Option<Asked>> = const { std::cell::Cell::new(None) };
}

/// Tests that set up the title's sound, or look at what plays.
#[cfg(test)]
pub static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What Windows says of an output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Endpoint {
    /// Those of the format Windows mixes in.
    pub channels: u16,
    pub mask: u32,
    pub rate: u32,
    /// `EndpointFormFactor`, for the log.
    pub form_factor: Option<u32>,
    /// The moving sounds Windows offers for it: above 0 a spatial sound format (Dolby Atmos, DTS, Windows Sonic) is on.
    /// `None`: not asked, or refused.
    pub dynamic: Option<u32>,
}

/// A centre and a pair of surrounds: the least the title's surround needs.
fn surrounds(mask: u32) -> bool {
    mask & FRONT_CENTER != 0 && (mask & BACKS == BACKS || mask & SIDES == SIDES)
}

impl Endpoint {
    /// Whether the output has more to play on than the front pair. (A DualSense has four channels, two of them its
    /// motors.)
    pub fn has_surround(&self) -> bool {
        self.channels >= 6 && surrounds(self.mask)
    }

    fn spatial(&self) -> bool {
        self.dynamic.is_some_and(|n| n > 0)
    }

    /// Its speakers as players name them; `None` for any other set.
    pub fn layout(&self) -> Option<&'static str> {
        match (self.channels, self.mask) {
            (2, speaker::STEREO) => Some("stereo"),
            (6, speaker::BACK_51 | speaker::SIDE_51) => Some("5.1"),
            (8, _) if self.has_surround() => Some("7.1"),
            _ => None,
        }
    }
}

/// Why the title is told what it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Windows did not say what the output is.
    Unread,
    /// The output has no centre and surrounds.
    NoSurround,
    /// A spatial sound format of Windows is on, and makes its own surround.
    Spatial,
    AskedSurround,
    AskedStereo,
    AskedGame,
    AskedOwnMix,
}

impl Why {
    pub fn text(self) -> &'static str {
        match self {
            Why::Unread => "Windows does not say what the output is",
            Why::NoSurround => "the output has no centre and surround channels",
            Why::Spatial => "a spatial sound format of Windows is on",
            Why::AskedSurround => "surround was asked for",
            Why::AskedStereo => "stereo was asked for",
            Why::AskedGame => "the game was left alone",
            Why::AskedOwnMix => "Suspect's own stream was asked for",
        }
    }
}

/// The title's `headphones` argument.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Headphones {
    /// The title's own.
    #[default]
    Keep,
    No,
    Yes,
}

impl Headphones {
    /// The register the title's function gets: only its low byte is the flag, and the title's own goes as it came.
    pub fn register(self, title: u32) -> u32 {
        match self {
            Headphones::Keep => title,
            Headphones::No => title & !0xFF,
            Headphones::Yes => title & !0xFF | 1,
        }
    }
}

/// What the title is told of an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub headphones: Headphones,
    /// The title's own switch that leaves only the front pair.
    pub force_stereo: bool,
    /// The centre and the surrounds are wanted: a failure is not answered with stereo while there is another way.
    pub surround: bool,
    /// The stream made here, before Windows'.
    pub own_mix: bool,
    pub why: Why,
}

impl Plan {
    const fn keep(why: Why) -> Plan {
        Plan { headphones: Headphones::Keep, force_stereo: false, surround: false, own_mix: false, why }
    }

    const fn surround(why: Why) -> Plan {
        Plan { headphones: Headphones::No, surround: true, ..Plan::keep(why) }
    }
}

/// What the title is told of `endpoint`, `None` where Windows did not say what it is.
pub fn plan(asked: Asked, endpoint: Option<&Endpoint>) -> Plan {
    let Some(end) = endpoint else {
        return match asked {
            Asked::Game => Plan::keep(Why::AskedGame),
            Asked::Stereo => Plan { force_stereo: true, ..Plan::keep(Why::AskedStereo) },
            _ => Plan::keep(Why::Unread),
        };
    };
    match asked {
        Asked::Game => Plan::keep(Why::AskedGame),
        Asked::OwnMix if end.has_surround() => Plan { own_mix: true, ..Plan::surround(Why::AskedOwnMix) },
        Asked::OwnMix => Plan { own_mix: true, ..Plan::keep(Why::AskedOwnMix) },
        // An output with two channels and no format of Windows' plays stereo as it is.
        Asked::Stereo if end.channels <= 2 && !end.spatial() => Plan::keep(Why::NoSurround),
        Asked::Stereo => {
            let headphones = if end.has_surround() && !end.spatial() { Headphones::Yes } else { Headphones::Keep };
            Plan { headphones, force_stereo: true, ..Plan::keep(Why::AskedStereo) }
        }
        _ if !end.has_surround() => Plan::keep(Why::NoSurround),
        // The title already asks for a full bed there, whatever it says of headphones.
        _ if end.spatial() => Plan::keep(Why::Spatial),
        Asked::Surround => Plan::surround(Why::AskedSurround),
    }
}

/// A way on after the title's setup failed on an output, before other outputs are tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The stream made here, with every channel.
    OwnMix,
    /// The title's own arguments, as without this option.
    TitlesOwn,
    ForcedStereo,
}

/// The ways on, in their order. `title_no_headphones`: the title said "no headphones" by itself. `windows_ready`:
/// Windows still offers spatial formats for the output, so its stream may work with other arguments.
pub fn rescue(plan: &Plan, title_no_headphones: bool, windows_ready: bool) -> Vec<Step> {
    use Step::{ForcedStereo, OwnMix, TitlesOwn};
    if plan.own_mix {
        return if windows_ready { vec![TitlesOwn, ForcedStereo] } else { vec![] };
    }
    if plan.force_stereo {
        // It was stereo that failed.
        return if windows_ready { vec![TitlesOwn] } else { vec![] };
    }
    if !plan.surround {
        return if windows_ready { vec![ForcedStereo] } else { vec![] };
    }
    match (windows_ready, title_no_headphones) {
        // Windows has nothing for the output: only a stream of another kind can play.
        (false, _) => vec![OwnMix],
        // The title's own call was this one.
        (true, true) => vec![OwnMix, ForcedStereo],
        (true, false) => vec![OwnMix, TitlesOwn, ForcedStereo],
    }
}

/// What was written into the title's force-stereo switch from here, to take it back.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Forced {
    /// The title's value before.
    was: Option<u8>,
    /// The output it was needed for; `None` where the player asked for stereo.
    output: Option<String>,
}

impl Forced {
    pub const fn new() -> Forced {
        Forced { was: None, output: None }
    }

    /// The switch's value for the setup of `output`. What a rescue needed stays, on the next outputs too, as in 2.0.1;
    /// it ends on another output whose `surround` was asked for.
    pub fn before_setup(&mut self, now: u8, output: Option<&str>, stereo: bool, surround: bool) -> u8 {
        let mut value = now;
        let stays = self.output.is_some() && (!surround || self.output.as_deref() == output);
        if let Some(was) = self.was
            && !stays
        {
            (value, self.was, self.output) = (was, None, None);
        }
        if stereo && value == 0 {
            self.was = Some(value);
            value = 1;
        }
        value
    }

    /// A setup in stereo saved the sound of `output`.
    pub fn rescued(&mut self, output: Option<&str>) {
        // Unnamed, it cannot be told from the next one: then it stays for no other.
        (self.was, self.output) = (Some(0), Some(output.unwrap_or_default().to_owned()));
    }
}

#[cfg(test)]
mod decisions {
    use super::*;

    fn speakers(channels: u16, mask: u32) -> Endpoint {
        Endpoint { channels, mask, rate: 48_000, form_factor: Some(1), dynamic: Some(0) }
    }

    const KEPT: Plan = Plan::keep(Why::NoSurround);
    const EVERY: [(u16, u32); 9] = [(0, 0), (1, 0x4), (2, 0), (2, 0x3), (4, 0x33), (6, 0x3F), (6, 0x60F), (8, 0x63F), (8, 0xFF)];

    #[test]
    fn who_chose_nothing_gets_the_titles_own_arguments_on_every_output() {
        assert_eq!(Asked::default(), Asked::Game);
        let kept = Plan::keep(Why::AskedGame);
        for (channels, mask) in EVERY {
            for form_factor in [None].into_iter().chain((0..=10).map(Some)) {
                for dynamic in [None, Some(0), Some(20)] {
                    let end = Endpoint { form_factor, dynamic, ..speakers(channels, mask) };
                    assert_eq!(plan(Asked::default(), Some(&end)), kept, "{end:?}");
                }
            }
        }
        assert_eq!(plan(Asked::default(), None), kept);
        assert_eq!(kept.headphones, Headphones::Keep);
        assert!(!kept.force_stereo && !kept.surround && !kept.own_mix);
        for title in [0, 1, 0x9C48_E101, 0x35FB_3C00] {
            assert_eq!(kept.headphones.register(title), title);
        }
    }

    /// Two channels, or the four of a DualSense, two of them its motors.
    #[test]
    fn surround_changes_nothing_on_an_output_without_it() {
        for (channels, mask) in [(2, 0x3), (1, 0x4), (2, 0), (0, 0), (4, 0x33)] {
            for dynamic in [None, Some(0), Some(20)] {
                let end = Endpoint { dynamic, ..speakers(channels, mask) };
                assert_eq!(plan(Asked::Surround, Some(&end)), KEPT, "{end:?}");
            }
        }
        assert_eq!(plan(Asked::Stereo, Some(&speakers(2, 0x3))), KEPT, "it plays stereo as it is");
        assert_eq!(plan(Asked::Surround, None), Plan::keep(Why::Unread));
    }

    #[test]
    fn surround_asks_the_title_for_it_where_windows_has_the_channels() {
        for (channels, mask, name) in [(6, 0x3F, "5.1"), (6, 0x60F, "5.1"), (8, 0x63F, "7.1"), (8, 0xFF, "7.1")] {
            for form_factor in [None].into_iter().chain((0..=10).map(Some)) {
                let end = Endpoint { form_factor, ..speakers(channels, mask) };
                let plan = plan(Asked::Surround, Some(&end));
                assert_eq!(plan, Plan::surround(Why::AskedSurround), "{end:?}");
                assert_eq!(plan.headphones.register(0x9C48_E101), 0x9C48_E100);
                assert_eq!(end.layout(), Some(name));
            }
        }
        // Windows could not say whether a format is on: the title's setup fails too, and the rescue keeps the channels.
        let unasked = Endpoint { dynamic: None, ..speakers(6, 0x3F) };
        assert!(plan(Asked::Surround, Some(&unasked)).surround);
        // A format of Windows' already makes surround of the title's full bed.
        let atmos = Endpoint { dynamic: Some(20), ..speakers(8, 0x63F) };
        assert_eq!(plan(Asked::Surround, Some(&atmos)), Plan::keep(Why::Spatial));
    }

    #[test]
    fn stereo_leaves_the_front_pair_on_every_output() {
        for (channels, mask) in [(6, 0x3F), (6, 0x60F), (8, 0x63F)] {
            let plan = plan(Asked::Stereo, Some(&speakers(channels, mask)));
            assert!(plan.force_stereo && !plan.surround && plan.headphones == Headphones::Yes);
            assert_eq!(plan.headphones.register(0x100), 0x101);
        }
        // Headphones with Windows Sonic: the title would send a full bed.
        let sonic = Endpoint { form_factor: Some(3), dynamic: Some(16), ..speakers(2, 0x3) };
        let with_sonic = plan(Asked::Stereo, Some(&sonic));
        assert!(with_sonic.force_stereo && with_sonic.headphones == Headphones::Keep);
        assert!(plan(Asked::Stereo, None).force_stereo);
    }

    #[test]
    fn the_stream_made_here_can_be_tried_on_any_output() {
        for (channels, mask, headphones) in [(2, 0x3, Headphones::Keep), (6, 0x3F, Headphones::No)] {
            let plan = plan(Asked::OwnMix, Some(&speakers(channels, mask)));
            assert!(plan.own_mix && plan.headphones == headphones);
        }
    }

    #[test]
    fn a_failure_keeps_the_channels_and_never_ends_worse_than_before() {
        use Step::{ForcedStereo, OwnMix, TitlesOwn};
        let of = |asked, end: &Endpoint, title_no_headphones, ready| rescue(&plan(asked, Some(end)), title_no_headphones, ready);
        // Who chose nothing, or has no surround: as 2.0.1.
        for title in [false, true] {
            for (channels, mask) in EVERY {
                assert_eq!(of(Asked::Game, &speakers(channels, mask), title, true), [ForcedStereo]);
                assert_eq!(of(Asked::Game, &speakers(channels, mask), title, false), []);
            }
            assert_eq!(of(Asked::Surround, &speakers(2, 0x3), title, true), [ForcedStereo]);
            assert_eq!(of(Asked::Surround, &speakers(2, 0x3), title, false), []);
        }
        for end in [speakers(6, 0x3F), speakers(6, 0x60F), speakers(8, 0x63F)] {
            assert_eq!(of(Asked::Surround, &end, false, true), [OwnMix, TitlesOwn, ForcedStereo]);
            assert_eq!(of(Asked::Surround, &end, true, true), [OwnMix, ForcedStereo]);
            // Windows without spatial sound at all, as a cut-down one.
            assert_eq!(of(Asked::Surround, &end, false, false), [OwnMix]);
            assert_eq!(of(Asked::Surround, &end, true, false), [OwnMix]);
            assert_eq!(of(Asked::Stereo, &end, false, true), [TitlesOwn]);
            assert_eq!(of(Asked::OwnMix, &end, false, true), [TitlesOwn, ForcedStereo]);
        }
    }

    #[test]
    fn stereo_that_saved_an_output_ends_where_surround_is_wanted() {
        let mut forced = Forced::new();
        assert_eq!(forced.before_setup(0, Some("a"), false, false), 0);
        forced.rescued(Some("a"));
        assert_eq!(forced.before_setup(1, Some("a"), false, true), 1, "the output that needed it");
        assert_eq!(forced.before_setup(1, Some("b"), false, false), 1, "another one, as in 2.0.1");
        assert_eq!(forced.before_setup(1, Some("5.1"), false, true), 0);
        assert_eq!(forced, Forced::new());

        // One that did not say its name.
        forced.rescued(None);
        assert_eq!(forced.before_setup(1, None, false, false), 1);
        assert_eq!(forced.before_setup(1, None, false, true), 0);

        // The player's: on where it is wanted, off on an output that is stereo by itself.
        assert_eq!(forced.before_setup(0, Some("5.1"), true, false), 1);
        assert_eq!(forced.before_setup(1, Some("5.1"), true, false), 1);
        assert_eq!(forced.before_setup(1, Some("headphones"), false, false), 0);
        assert_eq!(forced, Forced::new());

        // The title's own stays the title's.
        assert_eq!(forced.before_setup(1, Some("a"), false, true), 1);
        assert_eq!(forced.before_setup(1, Some("a"), true, false), 1);
        assert_eq!(forced, Forced::new());
    }

    #[test]
    fn the_words_are_the_options_and_one_for_the_variable() {
        let def = suspect_settings_core::own::find(KEY).unwrap();
        assert_eq!(def.env, Some(VARIABLE));
        assert_eq!(Asked::parse(def.default), Some(Asked::default()));
        for asked in Asked::ALL {
            assert_eq!(Asked::parse(&format!(" {} ", asked.word().to_uppercase())), Some(asked));
            assert_eq!(def.word(asked.word()).is_some(), asked != Asked::OwnMix);
        }
        assert_eq!(Asked::parse("7.1"), None);
    }
}
