//! How long openNR stays off once the card has run short of memory. After a first shortage it is back as soon as that
//! ends. If the card is short again soon after, the model is what does not fit: then its memory goes back to the card, and
//! it is tried again only after a longer quiet each time, so that the picture does not go to and fro every few seconds.
//! That memory is, on an RTX 3070, 330 MB for a model of 1920x1080, 480 for 2560x1440 and 920 for 3840x2160; making the
//! model anew takes from a quarter to more than half a second.
//!
//! The longer wait and its figures are @hombagay's (pull request 132 of VODKA, GPL-3.0-or-later: `Recovery` in its
//! `dlss/nr.rs`). Changed: the first shortage waits for nothing more, as in 2.1.0; a frame in which the card's figures
//! cannot be read counts neither way; another size of the model starts anew.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// The quiet frames asked for after the second shortage; each one that follows soon doubles them.
const QUIET: u32 = 300;
const QUIET_MOST: u32 = QUIET * 32;
/// A shortage within this many frames of the model's return is of its making.
const SOON: u64 = 600;
/// The pressure from which the card is short: its use is past the budget and Windows moves memory out of it.
const SHORT: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Turn {
    Runs,
    Waits,
    /// It waits, and what is made for the model goes. In a later frame than the one it stopped in, so that no list that
    /// is still open has it.
    LetGo,
}

struct Pause {
    /// The quiet frames in a row it ends after; 0: with the shortage.
    needs: u32,
    quiet: u32,
    frame: u64,
    /// What is made for the model has still to go.
    holds: bool,
}

struct Pauses {
    now: Option<Pause>,
    /// The frame the model came back in, and the quiet frames that took.
    back: Option<(u64, u32)>,
    work: [u32; 2],
}

impl Pauses {
    const NEW: Self = Self { now: None, back: None, work: [0; 2] };

    /// `fits`: whether the card has room for the model's pictures; `None` where that cannot be read now.
    fn step(&mut self, frame: u64, work: [u32; 2], short: bool, fits: Option<bool>, backs_off: bool) -> Turn {
        if self.work != work {
            self.work = work;
            self.back = None;
            if let Some(pause) = &mut self.now {
                pause.needs = 0;
            }
        }
        let Some(pause) = &mut self.now else {
            if !short {
                return Turn::Runs;
            }
            let needs = match self.back {
                Some((at, before)) if backs_off && frame.saturating_sub(at) < SOON => (before * 2).clamp(QUIET, QUIET_MOST),
                _ => 0,
            };
            if needs > 0 {
                tracing::info!(
                    frames = needs,
                    "DLSS 5 neural rendering: openNR does not fit beside the title: its memory goes back to the card, and it \
                     is tried again after that many frames with room (SUSPECT_DLSS_NR_BACKOFF)"
                );
            }
            self.now = Some(Pause { needs, quiet: 0, frame, holds: needs > 0 });
            return Turn::Waits;
        };
        if pause.frame != frame {
            pause.frame = frame;
            pause.quiet = match fits {
                _ if short => 0,
                Some(true) => pause.quiet.saturating_add(1),
                Some(false) => 0,
                None => pause.quiet,
            };
            if std::mem::take(&mut pause.holds) {
                return Turn::LetGo;
            }
        }
        if short || pause.quiet < pause.needs {
            return Turn::Waits;
        }
        self.back = Some((frame, pause.needs));
        self.now = None;
        Turn::Runs
    }
}

/// `SUSPECT_DLSS_NR_BACKOFF=0`: back with the end of every shortage and nothing let go, as up to 2.1.0.
fn backs_off() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::parse_encode(std::env::var("SUSPECT_DLSS_NR_BACKOFF").ok().as_deref()))
}

static PAUSES: Mutex<Pauses> = Mutex::new(Pauses::NEW);
static PAUSED: AtomicBool = AtomicBool::new(false);

/// What the model does in this frame, at `work` pixels.
pub(super) fn turn(work: [u32; 2]) -> Turn {
    let short = crate::cardmem::pressure_level() >= SHORT;
    if !short && !PAUSED.load(Relaxed) {
        return Turn::Runs;
    }
    let fits = crate::cardmem::last_look().map(|figures| super::opennr::fits(figures, work));
    let turn = PAUSES.lock().unwrap_or_else(|e| e.into_inner()).step(crate::frame::current(), work, short, fits, backs_off());
    PAUSED.store(turn != Turn::Runs, Relaxed);
    turn
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: [u32; 2] = [1920, 1080];

    struct Game {
        pauses: Pauses,
        frame: u64,
        backs_off: bool,
    }

    impl Game {
        fn new(backs_off: bool) -> Self {
            Self { pauses: Pauses::NEW, frame: 10, backs_off }
        }

        fn frame(&mut self, short: bool, fits: Option<bool>) -> Turn {
            self.frame += 1;
            self.pauses.step(self.frame, WORK, short, fits, self.backs_off)
        }

        /// The frames with room until it runs again, and whether anything was let go.
        fn until_it_runs(&mut self) -> (u32, bool) {
            let mut let_go = false;
            for frames in 1.. {
                match self.frame(false, Some(true)) {
                    Turn::Runs => return (frames, let_go),
                    Turn::LetGo => let_go = true,
                    Turn::Waits => {}
                }
            }
            unreachable!()
        }
    }

    #[test]
    fn a_first_shortage_ends_with_itself_and_those_that_follow_wait_longer_each_time() {
        let mut game = Game::new(true);
        assert_eq!(game.frame(false, Some(true)), Turn::Runs);
        assert_eq!([game.frame(true, None), game.frame(true, Some(false))], [Turn::Waits; 2]);
        assert_eq!(game.until_it_runs(), (1, false), "as in 2.1.0");
        let mut waits = Vec::new();
        for _ in 0..8 {
            assert_eq!(game.frame(true, Some(false)), Turn::Waits);
            waits.push(game.until_it_runs());
        }
        assert_eq!(waits, [300, 600, 1200, 2400, 4800, 9600, 9600, 9600].map(|frames| (frames, true)));
        // A while without a shortage, and the next is a first one again.
        game.frame += SOON;
        assert_eq!(game.frame(true, Some(false)), Turn::Waits);
        assert_eq!(game.until_it_runs(), (1, false));
    }

    #[test]
    fn the_quiet_is_in_a_row_and_in_frames_of_the_title() {
        let mut game = Game::new(true);
        game.frame(true, None);
        game.until_it_runs();
        game.frame(true, None);
        assert_eq!(game.frame(true, None), Turn::LetGo);
        for _ in 0..QUIET - 1 {
            assert_eq!(game.frame(false, Some(true)), Turn::Waits);
        }
        // Twice in one frame is one, and a look another thread holds is none.
        assert_eq!(game.pauses.step(game.frame, WORK, false, Some(true), true), Turn::Waits);
        assert_eq!(game.frame(false, None), Turn::Waits);
        // No room, or a shortage: from the start.
        for (short, fits) in [(false, Some(false)), (true, Some(true))] {
            assert_eq!(game.frame(short, fits), Turn::Waits);
            for _ in 0..QUIET - 1 {
                assert_eq!(game.frame(false, Some(true)), Turn::Waits);
            }
        }
        assert_eq!(game.frame(false, Some(true)), Turn::Runs);
    }

    #[test]
    fn a_model_of_another_size_does_not_wait_for_the_one_before() {
        let mut game = Game::new(true);
        game.frame(true, None);
        game.until_it_runs();
        game.frame(true, None);
        assert_eq!([game.frame(false, Some(true)), game.frame(false, Some(true))], [Turn::LetGo, Turn::Waits]);
        assert_eq!(game.pauses.step(game.frame + 1, [960, 540], true, None, true), Turn::Waits, "but for the shortage");
        assert_eq!(game.pauses.step(game.frame + 2, [960, 540], false, None, true), Turn::Runs);
    }

    #[test]
    fn without_it_every_shortage_ends_with_itself_and_nothing_goes() {
        let mut game = Game::new(false);
        for _ in 0..4 {
            assert_eq!([game.frame(true, None), game.frame(true, None)], [Turn::Waits; 2]);
            assert_eq!(game.until_it_runs(), (1, false));
        }
    }
}
