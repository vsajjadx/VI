//! What is really playing, for the log, F9 and F10: the output Windows gives, what the title was told and why, and the
//! channels it sends. No name of an output: a player shares these texts.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use suspect_core::i18n::own::{format, text};

use super::mix::object;
use super::{Asked, Endpoint, Why};

/// What the title opened its stream with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    /// The places it sends a sound for (`AudioObjectType`).
    pub objects: u32,
    /// The moving sounds it asked for.
    pub dynamic: u32,
    /// The side pair was given to the back speakers.
    pub relabeled: bool,
    /// Through [`super::stream`], not Windows'.
    pub own_mix: bool,
}

impl Sent {
    fn channels(&self) -> u32 {
        self.objects.count_ones()
    }

    /// Whether the centre and a pair of surrounds get a sound.
    fn surround(&self) -> bool {
        const SIDES: u32 = object::SIDE_LEFT | object::SIDE_RIGHT;
        const BACKS: u32 = object::BACK_LEFT | object::BACK_RIGHT;
        self.objects & object::FRONT_CENTER != 0 && (self.objects & SIDES == SIDES || self.objects & BACKS == BACKS)
    }
}

/// How a setup of the title's sound went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub works: bool,
    pub asked: Asked,
    /// Of the output that plays, or of the title's where none does.
    pub endpoint: Option<Endpoint>,
    pub why: Why,
    /// The title's flag, and the one it was given.
    pub headphones: (u8, u8),
    pub force_stereo: bool,
    /// Another output than the one the title chose.
    pub other_output: bool,
    /// What was tried after the first way failed, the last one being what plays.
    pub fallback: Option<&'static str>,
}

#[derive(Default)]
struct Now {
    /// A setup is running, and the streams it opens are its own.
    during: bool,
    setup: Option<Setup>,
    sent: Option<Sent>,
    /// The title gave its output up.
    gave_up: bool,
}

static NOW: Mutex<Now> = Mutex::new(Now { during: false, setup: None, sent: None, gave_up: false });

fn now() -> MutexGuard<'static, Now> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The title begins a setup, or another way of one: what it opened before is closed.
pub fn setup_begins() {
    let mut now = now();
    (now.during, now.sent) = (true, None);
}

/// The setup ended.
pub fn setup_ends(setup: Setup) {
    let mut now = now();
    now.during = false;
    now.gave_up &= !setup.works;
    let news = news(now.setup.as_ref(), &setup);
    now.setup = Some(setup);
    if news {
        say(&setup, now.sent.as_ref());
    }
}

fn news(before: Option<&Setup>, setup: &Setup) -> bool {
    setup.works || before != Some(setup)
}

/// The title goes on without an output (`true`), which it may do without another setup, or has one again.
pub fn gave_up(on: bool) {
    now().gave_up = on;
}

/// The title opened a stream.
pub fn stream(sent: Sent) {
    if !sent.own_mix {
        REFUSED.went_well();
    }
    let mut now = now();
    if now.during && now.sent.is_some_and(|before| before.channels() >= sent.channels()) {
        return;
    }
    let changed = now.sent != Some(sent);
    now.sent = Some(sent);
    if let Some(setup) = now.setup.filter(|_| changed && !now.during) {
        say(&setup, Some(&sent));
    }
}

/// A failure the title meets again at each try, every 100 ms while an output is away: said once for each code, and again
/// after a success.
pub struct Said(AtomicU32);

impl Said {
    pub const fn new() -> Said {
        Said(AtomicU32::new(0))
    }

    /// Whether `code` is to be said.
    pub fn news(&self, code: i32) -> bool {
        self.0.swap(code as u32, Ordering::Relaxed) != code as u32
    }

    pub fn went_well(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
}

static REFUSED: Said = Said::new();

/// Windows refused the title's stream with `code`.
pub fn refused(code: i32) {
    if REFUSED.news(code) {
        tracing::warn!("audio output: Windows refused the game's spatial stream ({:#010x})", code as u32);
    }
}

/// Whether the title's setup is not followed in this start, by a variable or on another build of the title: then the
/// option does nothing.
static LEFT_ALONE: AtomicBool = AtomicBool::new(false);

pub fn leave_alone() {
    LEFT_ALONE.store(true, Ordering::Relaxed);
}

pub fn left_alone() -> bool {
    LEFT_ALONE.load(Ordering::Relaxed)
}

fn say(setup: &Setup, sent: Option<&Sent>) {
    let line = line(setup, sent);
    if setup.works { tracing::info!("audio output: {line}") } else { tracing::warn!("audio output: {line}") }
}

/// Everything about it in one line, in English like the rest of the log.
fn line(setup: &Setup, sent: Option<&Sent>) -> String {
    let mut line = match sent.filter(|_| setup.works) {
        None if !setup.works => "no sound could be set up".to_owned(),
        None => "the game plays".to_owned(),
        Some(sent) => {
            let through = if sent.own_mix { "Suspect's own mix" } else { "Windows" };
            let moved = if sent.relabeled { ", sides on the back speakers" } else { "" };
            let moving = if sent.dynamic > 0 { format!(" and up to {} moving", sent.dynamic) } else { String::new() };
            format!("the game plays {} channels{moving} (places {:#x}{moved}) through {through}", sent.channels(), sent.objects)
        }
    };
    let mut add = |part: String| {
        line.push_str("; ");
        line.push_str(&part);
    };
    match &setup.endpoint {
        None => add("output unknown".to_owned()),
        Some(end) => {
            let layout = end.layout().unwrap_or("another layout");
            let kind = end.form_factor.map_or("unknown".to_owned(), |kind| kind.to_string());
            add(format!("output {} channels, {layout}, mask {:#x}, {} Hz, kind {kind}", end.channels, end.mask, end.rate));
            add(match end.dynamic {
                Some(0) => "Windows spatial sound off".to_owned(),
                Some(moving) => format!("Windows spatial sound on ({moving} moving sounds)"),
                None => "Windows spatial sound not available".to_owned(),
            });
        }
    }
    add(format!("asked {}", setup.asked.word()));
    add(format!("headphones {} -> {}, force stereo {}", setup.headphones.0, setup.headphones.1, u8::from(setup.force_stereo)));
    add(setup.why.text().to_owned());
    if setup.other_output {
        add("on another output than the game's".to_owned());
    }
    add(format!("fallback: {}", setup.fallback.unwrap_or("none")));
    line
}

/// What plays in the player's words, such as "6 channels (5.1)"; `None` before the title sets up its sound.
pub fn words() -> Option<String> {
    let now = now();
    if now.gave_up {
        return Some(text("sound.none").to_owned());
    }
    in_words(&now.setup?, now.sent.as_ref())
}

/// Whether what [`words`] says is less than what was asked for: no sound, or the front pair where surround was wanted.
pub fn falls_short() -> bool {
    let now = now();
    now.gave_up || now.setup.is_some_and(|setup| !setup.works) || (front_pair_alone(&now) && now.setup.is_some_and(|setup| setup.asked == Asked::Surround))
}

/// The output has a centre and surrounds, and the title sends them nothing.
pub fn leaves_surround() -> bool {
    let now = now();
    !now.gave_up && front_pair_alone(&now)
}

fn front_pair_alone(now: &Now) -> bool {
    let has = now.setup.is_some_and(|setup| setup.works && setup.endpoint.is_some_and(|end| end.has_surround()));
    has && now.sent.is_some_and(|sent| !sent.surround())
}

/// Whether the output the title was set up on has a centre and surrounds; `None` before that, or where Windows did not
/// say.
pub fn has_surround() -> Option<bool> {
    now().setup.and_then(|setup| setup.endpoint).map(|end| end.has_surround())
}

fn in_words(setup: &Setup, sent: Option<&Sent>) -> Option<String> {
    if !setup.works {
        return Some(text("sound.none").to_owned());
    }
    let (sent, end) = (sent?.channels(), setup.endpoint?);
    let has = u32::from(end.channels);
    let mut words = if end.dynamic.is_some_and(|n| n > 0) {
        format("sound.spatial", &[&sent])
    } else if sent < has {
        format("sound.of", &[&sent, &has])
    } else {
        format("sound.channels", &[&has])
    };
    if let Some(layout) = end.layout().filter(|_| end.has_surround()) {
        words.push_str(&format!(" ({layout})"));
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BED_51: u32 = 0x7E;

    fn setup(channels: u16, mask: u32) -> Setup {
        Setup {
            works: true,
            asked: Asked::Surround,
            endpoint: Some(Endpoint { channels, mask, rate: 48_000, form_factor: Some(1), dynamic: Some(0), ..Endpoint::default() }),
            why: Why::AskedSurround,
            headphones: (1, 0),
            force_stereo: false,
            other_output: false,
            fallback: None,
        }
    }

    #[test]
    fn the_line_says_what_a_report_needs() {
        let sent = Sent { objects: BED_51, dynamic: 0, relabeled: true, own_mix: false };
        assert_eq!(
            line(&setup(6, 0x3F), Some(&sent)),
            "the game plays 6 channels (places 0x7e, sides on the back speakers) through Windows; output 6 channels, 5.1, \
             mask 0x3f, 48000 Hz, kind 1; Windows spatial sound off; asked surround; headphones 1 -> 0, force stereo 0; \
             surround was asked for; fallback: none"
        );
        let own = Setup { fallback: Some("Suspect's own mix"), other_output: true, ..setup(8, 0x63F) };
        let said = line(&own, Some(&Sent { own_mix: true, relabeled: false, ..sent }));
        for part in ["through Suspect's own mix", "output 8 channels, 7.1, mask 0x63f", "on another output", "fallback: Suspect's own mix"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        let silent = Setup { works: false, endpoint: None, why: Why::Unread, ..setup(2, 3) };
        assert!(line(&silent, None).starts_with("no sound could be set up; output unknown;"));
        // With a spatial format of Windows', moving sounds.
        let mut atmos = setup(2, 3);
        atmos.endpoint.as_mut().unwrap().dynamic = Some(20);
        let said = line(&atmos, Some(&Sent { objects: 0x1FFE, dynamic: 16, ..Sent::default() }));
        assert!(said.contains("12 channels and up to 16 moving") && said.contains("spatial sound on (20 moving sounds)"), "{said}");
    }

    /// The title asks every 100 ms while no output works.
    #[test]
    fn the_same_failure_is_said_once() {
        let silent = Setup { works: false, ..setup(6, 0x3F) };
        let playing = setup(6, 0x3F);
        assert!(news(None, &silent) && news(Some(&playing), &silent) && news(Some(&silent), &playing));
        assert!(!news(Some(&silent), &silent));
        assert!(news(Some(&playing), &playing), "each setup that works, as each change of output");
        assert!(news(Some(&silent), &Setup { endpoint: None, ..silent }));
    }

    #[test]
    fn a_failure_is_said_again_only_with_another_code_or_after_a_success() {
        let said = Said::new();
        assert_eq!([5, 5, 7, 7, 5].map(|code| said.news(code)), [true, false, true, false, true]);
        said.went_well();
        assert!(said.news(5));
    }

    #[test]
    fn the_places_of_the_title_are_surround_with_a_centre_and_a_pair() {
        let of = |objects| Sent { objects, ..Sent::default() }.surround();
        // The bed of 5.1 with its sides, the same given to the back speakers, 7.1, and one with moving sounds.
        assert!([0x7E, 0x19E, 0x1FE, 0x1FFE].into_iter().all(of));
        // The front pair, three in front, and four without a centre.
        assert!(![0, 0x6, 0xE, 0x66].into_iter().any(of));
    }

    /// The title may give an output up in mid-game, without another setup.
    #[test]
    #[cfg(windows)]
    fn an_output_the_title_gave_up_is_not_said_to_play() {
        use crate::modules::audio::set_no_audio_output;
        let _alone = crate::speakers::ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let plays = || {
            setup_begins();
            stream(Sent { objects: 0x6, ..Sent::default() });
            setup_ends(setup(2, 0x3));
        };
        let none = Some(text("sound.none").to_owned());
        plays();
        assert_ne!(words(), none);
        set_no_audio_output(true);
        assert_eq!(words(), none);
        set_no_audio_output(false);
        assert_ne!(words(), none, "it has one again");
        // A setup that works comes before the title says so.
        set_no_audio_output(true);
        plays();
        assert_ne!(words(), none);
        set_no_audio_output(false);
    }

    #[test]
    fn the_words_are_short_and_true() {
        let sent = |objects| Sent { objects, ..Sent::default() };
        let said = |setup: &Setup, objects| in_words(setup, Some(&sent(objects))).unwrap();
        assert_eq!(said(&setup(2, 0x3), 0x6), format("sound.channels", &[&2]));
        assert_eq!(said(&setup(6, 0x3F), BED_51), format("sound.channels", &[&6]) + " (5.1)");
        assert_eq!(said(&setup(6, 0x60F), 0x6), format("sound.of", &[&2, &6]) + " (5.1)");
        assert_eq!(said(&setup(8, 0x63F), BED_51), format("sound.of", &[&6, &8]) + " (7.1)");
        // A DualSense's four are its two channels and its motors: no surround to name.
        assert_eq!(said(&setup(4, 0x33), 0x6), format("sound.of", &[&2, &4]));
        let mut atmos = setup(2, 0x3);
        atmos.endpoint.as_mut().unwrap().dynamic = Some(20);
        assert_eq!(said(&atmos, 0x1FFE), format("sound.spatial", &[&12]));
        for key in ["sound.channels", "sound.of", "sound.spatial", "sound.none"] {
            assert_ne!(text(key), key);
        }
        assert_eq!(in_words(&setup(2, 0x3), None), None, "the title's stream was not seen");
        assert!(in_words(&Setup { works: false, ..setup(2, 3) }, None).is_some());
    }
}
