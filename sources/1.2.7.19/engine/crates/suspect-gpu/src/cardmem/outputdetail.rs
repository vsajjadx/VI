//! Streamed textures as detailed behind an upscaler as without one
//! (`SUSPECT_STREAM_OUTPUT_DETAIL`).
//!
//! The title chooses a streamed texture's band by its squared distance
//! against thresholds that grow with the pixels of the view it renders. It
//! has a term that takes an upscaler back out of them (`exp2` of minus the
//! samplers' mip bias, squared), which its texture streaming quality holds at
//! 1. So behind an upscaler every level is let go at a distance shorter by
//! the render scale, while the samplers' bias asks for a finer one that is
//! not there. The squared distance times the render scale squared
//! ([`stream_distance`], read by `apps/suspect` `hooks.rs` `stream_band`)
//! puts the bands where the same output has them without an upscaler, never
//! farther. The nearest band is as it was.
//!
//! That the title's term is at 1 is read from the title each frame
//! ([`title_term_at`]) and not taken for granted: while it is anything else
//! the title corrects for the upscaler itself, and nothing is changed.
//!
//! More levels are more memory, on the card and in the PC. So the correction
//! gives way before anything else does ([`GiveWay`]): to half of it, then to
//! none, while the card's use is past its target, the title's pool refuses
//! loads or the PC's memory is short; and it comes back a step at a time once
//! there has been room for a while. The streaming pressure
//! ([`super::Pressure`]) takes its levels off whatever band comes out of this,
//! so it keeps the last word.
//!
//! The factor is after pull request 673 of larp-more-better
//! (GPL-3.0-or-later). The look at the title's own term, the giving way and
//! the check that an upscaler of the engine's answers are this program's.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, Once};

use super::{Headroom, LookState};

/// What the title's squared distances are multiplied by at every streamed
/// texture's band choice, an f32's bits.
static STREAM_DISTANCE: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

/// The factor on the squared distance the title chooses a streamed texture's
/// band by; 1 where nothing changes.
pub fn stream_distance() -> f32 {
    f32::from_bits(STREAM_DISTANCE.load(Relaxed))
}

/// Where the title keeps its own term for an upscaler, squared (an f32's
/// address); 0: not known for this build.
static TITLE_TERM: AtomicUsize = AtomicUsize::new(0);

/// Tells where the title keeps its own term for an upscaler, squared, as its
/// bands take it. Without it nothing is corrected.
///
/// # Safety
/// `at` is the address of an `f32` of the title's that stays mapped for as
/// long as the process runs.
pub unsafe fn title_term_at(at: usize) {
    TITLE_TERM.store(at, Relaxed);
}

fn title_term() -> Option<f32> {
    let at = TITLE_TERM.load(Relaxed);
    // SAFETY: a mapped f32 of the title's, as `title_term_at`'s caller said.
    (at != 0).then(|| unsafe { std::ptr::read_volatile(at as *const f32) })
}

/// The least memory of a card whose streamed textures follow the output
/// unasked: 12 GB cards report somewhat less than 12 GiB.
const OUTPUT_DETAIL_CARD: u64 = 11 << 30;

/// `SUSPECT_STREAM_OUTPUT_DETAIL`: on, off, or by the card's memory (`None`).
fn parse(value: Option<&std::ffi::OsStr>) -> Option<bool> {
    suspect_core::switch::word_in(
        "SUSPECT_STREAM_OUTPUT_DETAIL",
        value,
        &["0", "off", "false", "no", "1", "on", "true", "yes"],
    )
    .map(|word| !matches!(word, "0" | "off" | "false" | "no"))
}

/// Whether the detail follows the output on a card of `dedicated` bytes.
fn follows(asked: Option<bool>, dedicated: u64) -> bool {
    asked.unwrap_or(dedicated >= OUTPUT_DETAIL_CARD)
}

/// How many steps the correction gives way in: whole, half, none.
const MOST_GIVEN: u32 = 2;

/// The factor for a render scale, `given` steps of the correction given away.
fn factor(render_scale: f32, given: u32) -> f32 {
    if !(render_scale > 0.0 && render_scale < 1.0) {
        return 1.0;
    }
    // A third is the smallest scale the upscalers take.
    let scale = render_scale.max(1.0 / 3.0);
    match given {
        0 => scale * scale,
        1 => scale,
        _ => 1.0,
    }
}

/// How the memory stands for the streamed textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Memory {
    /// The next frames' textures fit.
    Room,
    /// They may not: what there is stays, and nothing comes back.
    Near,
    /// The card is past its target, the title's pool refuses loads, or the
    /// PC's free memory is low.
    Short,
    /// The card is past its budget: the system moves memory to the PC's.
    Over,
}

/// The PC's free memory under which it counts as short, as for the other
/// caches (`crate::host::ram_idle_ms`), and what is to be free again.
const RAM_SHORT: u64 = 2 << 30;
const RAM_ROOM: u64 = 3 << 30;

fn memory(state: LookState, headroom: Headroom, pressure: u32, ram: Option<u64>) -> Memory {
    if state == LookState::PastBudget {
        Memory::Over
    } else if state == LookState::PastTarget || pressure > 0 || ram.is_some_and(|free| free < RAM_SHORT) {
        Memory::Short
    } else if matches!(headroom, Headroom::NearTarget | Headroom::PastTarget) || ram.is_some_and(|free| free < RAM_ROOM) {
        Memory::Near
    } else {
        Memory::Room
    }
}

/// Frames in a row of short memory before a step is given, and the frames a
/// step has to show in the card's use before the next.
const HOT_FRAMES: u32 = 8;
const SETTLE_FRAMES: u32 = 120;
/// Frames in a row with room before a step comes back (ten seconds at 60),
/// doubled each time one that came back is given again within
/// [`UNDONE_FRAMES`], up to [`MOST_BOUNCES`] doublings (five minutes).
const CALM_FRAMES: u32 = 600;
const UNDONE_FRAMES: u32 = 3600;
const MOST_BOUNCES: u32 = 5;

/// How much of the correction is given away now, stepped once a frame.
#[derive(Debug, Clone, Copy)]
struct GiveWay {
    given: u32,
    hot: u32,
    calm: u32,
    since: u32,
    came_back: bool,
    bounces: u32,
}

impl GiveWay {
    const NEW: GiveWay = GiveWay { given: 0, hot: 0, calm: 0, since: SETTLE_FRAMES, came_back: false, bounces: 0 };

    fn step(&mut self, memory: Memory) -> u32 {
        self.since = self.since.saturating_add(1);
        self.hot = if matches!(memory, Memory::Short | Memory::Over) { self.hot.saturating_add(1) } else { 0 };
        self.calm = if memory == Memory::Room { self.calm.saturating_add(1) } else { 0 };
        let over = memory == Memory::Over;
        if self.given < MOST_GIVEN && self.hot >= HOT_FRAMES && (over || self.since >= SETTLE_FRAMES) {
            if self.came_back {
                self.bounces = if self.since <= UNDONE_FRAMES { (self.bounces + 1).min(MOST_BOUNCES) } else { 0 };
            }
            self.given = if over { MOST_GIVEN } else { self.given + 1 };
            (self.hot, self.calm, self.since, self.came_back) = (0, 0, 0, false);
        } else if self.given > 0 && self.calm >= CALM_FRAMES << self.bounces {
            self.given -= 1;
            (self.hot, self.calm, self.since, self.came_back) = (0, 0, 0, true);
        }
        self.given
    }
}

struct State {
    frame: u64,
    way: GiveWay,
    /// The PC's free memory at the last look, and the frames to the next.
    ram: Option<u64>,
    ram_in: u32,
}

/// Frames between two looks at the PC's free memory.
const RAM_LOOK_FRAMES: u32 = 60;

/// Sets [`stream_distance`] for the title's frame `frame` as it begins
/// (`crate::frame`), after the pressure's step. A second call for the same
/// frame does nothing.
pub(crate) fn tick(frame: u64) {
    static ASKED: LazyLock<Option<bool>> =
        LazyLock::new(|| parse(std::env::var_os("SUSPECT_STREAM_OUTPUT_DETAIL").as_deref()));
    static STATE: Mutex<State> = Mutex::new(State { frame: u64::MAX, way: GiveWay::NEW, ram: None, ram_in: 0 });
    let Ok(mut s) = STATE.try_lock() else { return };
    if s.frame == frame {
        return;
    }
    s.frame = frame;
    // With the title's own upscaler the scale asked for is not the one it renders at.
    let upscaled = crate::dlss::answering() != crate::dlss::OWN;
    let scale = if upscaled { crate::dlss::current_render_scale() } else { 1.0 };
    let set = if !follows(*ASKED, crate::heaps::dedicated()) || factor(scale, 0) == 1.0 {
        1.0
    } else if let Some(term) = title_term().filter(|&term| term != 1.0) {
        // (Before the title's first streaming tick it is 0.)
        if term > 0.0 {
            static SAID: Once = Once::new();
            SAID.call_once(|| {
                tracing::info!(
                    term,
                    "card memory: the title corrects its streamed textures for the upscaler itself; left as it is \
                     (SUSPECT_STREAM_OUTPUT_DETAIL, said once)"
                );
            });
        }
        1.0
    } else if title_term().is_none() {
        1.0
    } else {
        s.ram_in = s.ram_in.saturating_sub(1);
        if s.ram_in == 0 {
            s.ram_in = RAM_LOOK_FRAMES;
            s.ram = crate::host::available_physical_ram();
        }
        let look = super::look_state_for_pressure(super::look_state(), crate::poolheap::has_replaced());
        let ram = s.ram;
        factor(scale, s.way.step(memory(look, super::headroom(), super::pressure_level(), ram)))
    };
    let given = s.way.given;
    drop(s);
    if STREAM_DISTANCE.swap(set.to_bits(), Relaxed) != set.to_bits() {
        tracing::info!(
            render_scale = scale,
            factor = set,
            given,
            "card memory: streamed texture detail follows the output's size where the factor is below 1; {given} of \
             {MOST_GIVEN} steps of it given up for memory (SUSPECT_STREAM_OUTPUT_DETAIL)"
        );
    }
}

/// The factor's part of the memory account's line; empty while it is 1.
pub(super) fn summary_line() -> String {
    let factor = stream_distance();
    if factor == 1.0 {
        return String::new();
    }
    format!("; streamed textures follow the output's size (SUSPECT_STREAM_OUTPUT_DETAIL): squared distances x{factor:.3}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    const GB: u64 = 1 << 30;

    fn run(way: &mut GiveWay, memory: Memory, frames: u32) -> u32 {
        (0..frames).fold(way.given, |_, _| way.step(memory))
    }

    #[test]
    fn it_is_on_by_itself_from_12_gb_and_by_word_on_any_card() {
        for small in [0, 8 * GB, 10 * GB] {
            assert!(!follows(None, small), "{small}");
        }
        // A 12 GB card reports less than 12 GiB.
        assert!(follows(None, 12 * GB - (300 << 20)));
        assert!(follows(Some(true), 8 * GB) && !follows(Some(false), 24 * GB));
        for (word, want) in [
            (None, None),
            (Some(""), None),
            (Some("junk"), None),
            (Some("1"), Some(true)),
            (Some(" On "), Some(true)),
            (Some("0"), Some(false)),
            (Some("off"), Some(false)),
        ] {
            assert_eq!(parse(word.map(OsStr::new)), want, "{word:?}");
        }
    }

    /// The title's rule: thresholds four times apart that shrink with the
    /// rendered pixels.
    fn index(d2: f32, pixels: f32) -> usize {
        [1.0, 4.0, 16.0].iter().position(|t| t * pixels > d2).unwrap_or(3)
    }

    #[test]
    fn the_whole_factor_gives_the_unscaled_views_bands_and_half_of_it_none_finer() {
        for none in [1.0, 1.5, 0.0, -1.0, f32::NAN, f32::INFINITY] {
            for given in 0..=MOST_GIVEN {
                assert_eq!(factor(none, given), 1.0, "{none} {given}");
            }
        }
        assert_eq!(factor(0.01, 0), (1.0f32 / 3.0) * (1.0 / 3.0), "no lower than the smallest scale there is");
        for scale in [0.5f32, 0.58, 2.0 / 3.0, 0.77, 0.9] {
            assert_eq!(factor(scale, MOST_GIVEN), 1.0);
            let (mut coarser_before, mut mended) = (0, 0);
            for step in 0..200 {
                let d2 = (step as f32 * 0.025 + 0.013).powi(2);
                let (native, before) = (index(d2, 1.0), index(d2, scale * scale));
                let half = index(d2 * factor(scale, 1), scale * scale);
                assert_eq!(index(d2 * factor(scale, 0), scale * scale), native, "{scale} {d2}");
                assert!((native..=before).contains(&half), "{scale} {d2}");
                coarser_before += u32::from(before > native);
                mended += u32::from(before > native && half == native);
            }
            assert!(0 < mended && mended < coarser_before, "{scale}: {mended} of {coarser_before}");
        }
    }

    #[test]
    fn memory_is_short_by_the_card_the_titles_pool_or_the_pc() {
        use Headroom::{Clear, NearTarget, PastTarget as Past, Unreported};
        use LookState::{PastBudget, PastTarget, UnderTarget, Unknown};
        for (state, headroom, pressure, ram, want) in [
            (UnderTarget, Clear, 0, Some(8 * GB), Memory::Room),
            // No figures of the card or the PC: as the rest of the layer, there is room.
            (Unknown, Unreported, 0, None, Memory::Room),
            (UnderTarget, NearTarget, 0, Some(8 * GB), Memory::Near),
            (UnderTarget, Clear, 0, Some(3 * GB - 1), Memory::Near),
            // A pool on its way out holds the card past the target for a moment.
            (UnderTarget, Past, 0, Some(8 * GB), Memory::Near),
            (PastTarget, Past, 0, Some(8 * GB), Memory::Short),
            (UnderTarget, Clear, 1, Some(8 * GB), Memory::Short),
            (UnderTarget, Clear, 0, Some(2 * GB - 1), Memory::Short),
            (PastBudget, Past, 4, Some(GB), Memory::Over),
        ] {
            assert_eq!(memory(state, headroom, pressure, ram), want, "{state:?} {headroom:?} {pressure} {ram:?}");
        }
    }

    #[test]
    fn it_gives_way_step_by_step_and_at_once_past_the_budget() {
        let mut way = GiveWay::NEW;
        assert_eq!(run(&mut way, Memory::Near, 100_000), 0, "near the target it stays");
        assert_eq!(run(&mut way, Memory::Short, HOT_FRAMES - 1), 0);
        assert_eq!(run(&mut way, Memory::Room, 1), 0, "a short moment is none");
        assert_eq!(run(&mut way, Memory::Short, HOT_FRAMES), 1);
        assert_eq!(run(&mut way, Memory::Short, SETTLE_FRAMES - 1), 1, "the first step has to show first");
        assert_eq!(run(&mut way, Memory::Short, 1), 2);
        assert_eq!(run(&mut way, Memory::Short, 1_000_000), MOST_GIVEN);
        let mut way = GiveWay::NEW;
        assert_eq!(run(&mut way, Memory::Over, HOT_FRAMES), MOST_GIVEN);
    }

    #[test]
    fn it_comes_back_only_after_lasting_room_and_more_slowly_when_undone() {
        let mut way = GiveWay::NEW;
        run(&mut way, Memory::Over, HOT_FRAMES);
        assert_eq!(run(&mut way, Memory::Near, 1_000_000), 2, "near the target nothing comes back");
        assert_eq!(run(&mut way, Memory::Room, CALM_FRAMES - 1), 2);
        assert_eq!(run(&mut way, Memory::Near, 1), 2);
        assert_eq!(run(&mut way, Memory::Room, CALM_FRAMES - 1), 2, "in a row");
        assert_eq!(run(&mut way, Memory::Room, 1), 1);
        assert_eq!(run(&mut way, Memory::Room, CALM_FRAMES), 0);

        // The world does not fit with it: each round trip waits twice as long as the one before.
        let mut waits = Vec::new();
        for _ in 0..8 {
            let mut short = 0;
            while way.step(Memory::Short) == 0 {
                short += 1;
                assert!(short < 1_000);
            }
            let mut room = 1;
            while way.step(Memory::Room) != 0 {
                room += 1;
            }
            waits.push(room);
        }
        assert_eq!(waits, [1, 2, 3, 4, 5, 5, 5, 5].map(|bounces| CALM_FRAMES << bounces));

        // One that lasted starts over.
        run(&mut way, Memory::Near, UNDONE_FRAMES);
        assert_eq!(run(&mut way, Memory::Short, HOT_FRAMES), 1);
        assert_eq!(run(&mut way, Memory::Room, CALM_FRAMES), 0);
    }

    /// Whole ticks, with a scale and a term of the title's: in a process of
    /// its own, as the factor is the process's.
    #[test]
    fn a_tick_sets_the_factor_only_while_the_titles_term_is_one() {
        crate::cardmem::isolated_gpu_test_env(
            concat!(module_path!(), "::a_tick_sets_the_factor_only_while_the_titles_term_is_one"),
            None,
            &[("SUSPECT_STREAM_OUTPUT_DETAIL", Some("1"))],
            || {
                // (No card is made here, and too few frames pass for a PC short of memory to count.)
                crate::dlss::set_taken_for_test(Some(crate::dlss::DLSS), Some(0.5));
                tick(1);
                assert_eq!(stream_distance(), 1.0, "where the title keeps its term is not known");
                let term: &'static mut f32 = Box::leak(Box::new(0.0));
                let at = std::ptr::from_mut(term);
                // SAFETY: leaked, so mapped for the rest of the process.
                unsafe { title_term_at(at as usize) };
                let set = |value: f32, frame: u64| {
                    // SAFETY: the leaked f32, written and read on this thread alone.
                    unsafe { at.write_volatile(value) };
                    tick(frame);
                    stream_distance()
                };
                assert_eq!(set(0.0, 2), 1.0, "before the title's first streaming tick");
                assert_eq!(set(4.0, 3), 1.0, "the title corrects by itself");
                assert_eq!(set(1.0, 4), 0.25);
                assert!(summary_line().contains("x0.250"), "{}", summary_line());
                assert_eq!(set(4.0, 4), 0.25, "once a frame");
                assert_eq!(set(4.0, 5), 1.0);
                assert_eq!(summary_line(), "");
                crate::dlss::set_taken_for_test(Some(crate::dlss::DLSS), Some(0.8));
                assert_eq!(set(1.0, 6), 0.8f32 * 0.8, "a changed render scale is followed at once");
                crate::dlss::set_taken_for_test(Some(crate::dlss::OWN), Some(0.5));
                assert_eq!(set(1.0, 7), 1.0, "the title's own upscaler");
            },
        );
    }

    /// The whole way from the title's wait for its next frame, on cards of two sizes, with the
    /// switch and without.
    #[test]
    fn the_titles_frame_sets_the_factor_by_the_switch_and_the_cards_memory() {
        const EXPECTED: &str = "SUSPECT_TEST_EXPECTED_STREAM_FACTOR";
        if let Ok(expected) = std::env::var(EXPECTED) {
            crate::host::host().expect("D3D12 host");
            let term: &'static f32 = Box::leak(Box::new(1.0));
            // SAFETY: leaked, so mapped for the rest of the process.
            unsafe { title_term_at(std::ptr::from_ref(term) as usize) };
            crate::dlss::set_taken_for_test(Some(crate::dlss::DLSS), Some(0.5));
            let mut token = 0;
            // The origin event, no time to wait, a token even so.
            crate::frame::wait(std::ptr::null(), 0, 0, std::ptr::null(), 2, &mut token);
            assert_ne!(token, 0, "a frame began");
            assert_eq!(stream_distance(), expected.parse::<f32>().unwrap());
            return;
        }
        for (card_mb, word, expected) in
            [("8018", None, "1"), ("12282", None, "0.25"), ("8018", Some("1"), "0.25"), ("12282", Some("0"), "1")]
        {
            crate::cardmem::isolated_gpu_test_env(
                concat!(module_path!(), "::the_titles_frame_sets_the_factor_by_the_switch_and_the_cards_memory"),
                Some(card_mb),
                &[("SUSPECT_STREAM_OUTPUT_DETAIL", word), (EXPECTED, Some(expected))],
                || unreachable!("the child looks at the factor before it starts another process"),
            );
        }
    }
}
