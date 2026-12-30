//! The performance monitor, in a corner of the output or the middle of its
//! top ([`super::ask_monitor_corner`]): F9 goes from compact
//! to advanced, to developer, to hidden. Its figures come from the engine's
//! one source (`crate::metrics`), the same the benchmark and the support
//! report read.
//!
//! - compact: one strip, the title's rate and frame time, how busy the card
//!   and the processors are, the card's memory against its budget and the RAM;
//!   one group more while frames are generated, which names the generator
//!   ("DLSS-G 2x") beside the frames shown; a short line under it for each
//!   warning;
//! - advanced: the rate, the frames' times as a line, the last minute's
//!   average, 1% low, P99 and stutters, the bars of the card, the processors
//!   and the card's memory, the generator's figures, the warnings with what to
//!   do about them;
//! - developer, in two columns: also the rest of the minute's statistics, the
//!   driver's own times of the card's work (Reflex's reports) or why there are
//!   none, what probably holds the rate back, the memory's history, the card's
//!   sensors, what runs, the title's options in force and what the layer does
//!   inside (pools, streaming, pipelines).
//!
//! The statistics are of play alone (`crate::metrics::Play`): loads, menus
//! and the two seconds after them are left out, and the developer's view says
//! so.
//! A freeze in play (a frame of 500 ms or more between frames of the world)
//! is play: in every figure, and counted apart too.
//!
//! A thread of its own gathers it four times a second and hands the panel to
//! [`super`], which draws it off the presents. The thread that presents only
//! notes each frame's time ([`crate::metrics`]). Hidden, the thread sleeps (it
//! is not made before the monitor first shows), the sensors are not asked and
//! no frame time is kept.

mod alerts;
mod panel;
mod readout;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// The monitor's size, in the order F9 goes through them from hidden.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Mode {
    #[default]
    Hidden = 0,
    Compact = 1,
    Advanced = 2,
    Developer = 3,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Hidden, Mode::Compact, Mode::Advanced, Mode::Developer];

    fn of(n: u32) -> Mode {
        Mode::ALL[(n % 4) as usize]
    }

    /// The word of the option `monitor` in the settings file.
    pub fn word(self) -> &'static str {
        ["off", "compact", "advanced", "developer"][self as usize]
    }

    /// Hidden for anything but one of the words.
    pub fn parse(text: &str) -> Mode {
        Mode::ALL.into_iter().find(|m| m.word().eq_ignore_ascii_case(text.trim())).unwrap_or_default()
    }
}

// The groups of figures a player can turn off.
pub const SHOW_GPU: u32 = 1;
pub const SHOW_CPU: u32 = 2;
pub const SHOW_MEMORY: u32 = 4;
pub const SHOW_SENSORS: u32 = 8;
pub const SHOW_GRAPH: u32 = 16;
pub const SHOW_MODES: u32 = 32;
pub const SHOW_ALL: u32 = 63;

static SHOW: AtomicU32 = AtomicU32::new(SHOW_ALL);

/// The groups shown.
pub fn shown() -> u32 {
    SHOW.load(Ordering::Relaxed)
}

/// Shows a group ([`SHOW_GPU`] and the rest) or leaves it out.
pub fn ask_show(group: u32, on: bool) {
    if on {
        SHOW.fetch_or(group & SHOW_ALL, Ordering::Relaxed);
    } else {
        SHOW.fetch_and(!group, Ordering::Relaxed);
    }
    WAKE.notify_all();
}

/// The modes in force in words ("Ray tracing: Lite"), from who knows the
/// settings (`suspect_hle::settings`). Called on the monitor's thread, with no
/// lock held.
static MODES: OnceLock<fn() -> Vec<String>> = OnceLock::new();

pub fn on_modes(modes: fn() -> Vec<String>) {
    let _ = MODES.set(modes);
}

/// A label in the overlay's language (`locales/suspect`), English without one.
fn tr(key: &str, en: &'static str) -> &'static str {
    suspect_core::i18n::own::lookup(key).unwrap_or(en)
}

// ---- The mode ---------------------------------------------------------------

static MODE: AtomicU32 = AtomicU32::new(Mode::Hidden as u32);
/// The title presents: from then on the monitor can show, and its thread is
/// not made beside the start, which still writes the environment.
static PRESENTS: AtomicBool = AtomicBool::new(false);

pub fn mode() -> Mode {
    Mode::of(MODE.load(Ordering::Acquire))
}

/// Shows the monitor in `to` from now on, or from the first present on.
pub fn ask(to: Mode) {
    let mut work = work();
    // A panel being made as the mode changes is not shown after.
    MODE.store(to as u32, Ordering::Release);
    work.session = work.session.wrapping_add(1);
    if PRESENTS.load(Ordering::Acquire) {
        apply(to);
    }
}

/// F9: the next mode, shown at once.
pub fn toggle() -> Mode {
    let next = Mode::of(mode() as u32 + 1);
    ask(next);
    next
}

/// The title presents a frame. The first shows the mode asked for before it.
#[inline]
pub(in crate::overlay) fn presents_begin() {
    if !PRESENTS.load(Ordering::Relaxed) {
        first_present();
    }
}

#[cold]
fn first_present() {
    let _work = work();
    if !PRESENTS.swap(true, Ordering::AcqRel) {
        apply(mode());
    }
}

/// Starts and stops what `to` needs, under [`WORK`]'s lock.
fn apply(to: Mode) {
    let to = if super::super::perf::bench() { Mode::Hidden } else { to };
    crate::metrics::want(crate::metrics::MONITOR, to != Mode::Hidden);
    // The card's load in every size; the compact one shows nothing else of theirs.
    crate::sensors::want(crate::sensors::LOAD, to != Mode::Hidden);
    crate::sensors::want(crate::metrics::MONITOR, to >= Mode::Advanced);
    crate::drivertimes::want(to >= Mode::Advanced);
    if to != Mode::Hidden && start() {
        WAKE.notify_all();
    } else {
        super::hide_monitor();
    }
}

// ---- The thread -------------------------------------------------------------

/// How often the monitor is made anew.
const REFRESH: Duration = Duration::from_millis(250);

struct Work {
    /// Changes with the mode: what was made for another is not shown.
    session: u32,
}

static WORK: Mutex<Work> = Mutex::new(Work { session: 0 });
static WAKE: Condvar = Condvar::new();

fn work() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

fn start() -> bool {
    static THREAD: OnceLock<bool> = OnceLock::new();
    *THREAD.get_or_init(|| match std::thread::Builder::new().name("suspect-monitor".into()).spawn(run) {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "performance monitor: no thread to draw it, it is not shown");
            false
        }
    })
}

fn run() {
    let mut keeper = readout::Keeper::default();
    loop {
        let session = {
            let mut work = work();
            while mode() == Mode::Hidden {
                work = WAKE.wait(work).unwrap_or_else(|e| e.into_inner());
            }
            work.session
        };
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| panel::draw(&keeper.read(mode()))));
        let work = work();
        match made {
            Ok(scene) if work.session == session => super::show_monitor(scene),
            // Made for another mode: anew at once.
            Ok(_) => continue,
            Err(_) => {
                tracing::warn!("performance monitor: drawing it panicked");
                keeper = readout::Keeper::default();
            }
        }
        drop(WAKE.wait_timeout(work, REFRESH).unwrap_or_else(|e| e.into_inner()));
    }
}

/// The time the monitor's own threads take for one refresh in each mode,
/// milliseconds: gathering and drawing, without the upload (the tests' and the
/// report's figure; nothing is shown).
pub fn cost_of_a_refresh(rounds: u32) -> Vec<(Mode, f64)> {
    let mut keeper = readout::Keeper::default();
    [Mode::Compact, Mode::Advanced, Mode::Developer]
        .into_iter()
        .map(|mode| {
            let start = std::time::Instant::now();
            for _ in 0..rounds.max(1) {
                let scene = panel::draw(&keeper.read(mode));
                std::hint::black_box(super::draw(super::Kind::Monitor, &scene, super::Target::now(1920, 1080)));
            }
            (mode, start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds.max(1)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_go_round_the_modes_in_order() {
        let mut m = Mode::Hidden;
        let mut seen = Vec::new();
        for _ in 0..4 {
            m = Mode::of(m as u32 + 1);
            seen.push(m);
        }
        assert_eq!(seen, [Mode::Compact, Mode::Advanced, Mode::Developer, Mode::Hidden]);
    }

    #[test]
    fn should_read_every_word_back_and_hide_for_any_other() {
        for m in Mode::ALL {
            assert_eq!(Mode::parse(m.word()), m);
        }
        assert_eq!(Mode::parse(" Advanced "), Mode::Advanced);
        assert_eq!(Mode::parse("medium"), Mode::Hidden);
    }

    /// Nothing runs before the title presents nor after the monitor is
    /// hidden; the mode asked for at the start shows from the first present.
    #[test]
    fn should_show_from_the_first_present_and_ask_for_nothing_while_hidden() {
        if crate::overlay::ingame::tests::run_in_child_of(
            "overlay::suspect::perf::tests",
            "should_show_from_the_first_present_and_ask_for_nothing_while_hidden",
        ) {
            return;
        }
        let shown = || crate::overlay::shown();
        // Waits until the panel shown has every one of `words`.
        let says = |words: &[&str]| {
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            loop {
                let scene = super::super::work().panels[super::super::Kind::Monitor as usize].scene.clone();
                let text = scene.map(|s| s.texts()).unwrap_or_default();
                if shown() && words.iter().all(|w| text.contains(w)) {
                    return;
                }
                assert!(std::time::Instant::now() < deadline, "{words:?} not in {text:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert_eq!(mode(), Mode::Hidden);
        presents_begin();
        assert!(!shown() && crate::metrics::wanted() == 0 && !crate::drivertimes::wanted(), "off is off");

        PRESENTS.store(false, Ordering::Release);
        ask(Mode::Compact);
        assert!(!shown() && crate::metrics::wanted() == 0, "not before a present");
        presents_begin();
        says(&["no data"]);
        assert_eq!((crate::metrics::wanted(), crate::drivertimes::wanted()), (crate::metrics::MONITOR, false));
        // The figures the frame meter gives, as the player sees them.
        for _ in 0..121 {
            crate::metrics::frame(20_000, 3000);
        }
        let second = crate::metrics::Second { fps: 50.0, ms: 20.0, busy_pct: Some(81.0), draws: 3000.0, ..Default::default() };
        crate::metrics::second(second);
        says(&["50\nFPS", "20.0\nms", "GPU\n81 %"]);
        // Nothing watches the fences unless a switch asks for it: the load is
        // the driver's own count, and a dash where it gives none (another
        // maker's card, no library).
        let unwatched = crate::metrics::Second { busy_pct: None, ..second };
        crate::metrics::second(unwatched);
        says(&["50\nFPS", "GPU\n\u{2014}"]);
        crate::sensors::read_for_test(Some(64));
        says(&["50\nFPS", "GPU\n64 %"]);
        crate::sensors::read_for_test(None);
        says(&["50\nFPS", "GPU\n\u{2014}"]);
        crate::metrics::second(second);

        assert_eq!(toggle(), Mode::Advanced);
        says(&["50\nFPS", "20.0 ms", "GPU\n81 %", "30 FPS"]);
        assert_eq!(toggle(), Mode::Developer);
        says(&["VI\nDX12", crate::branding::VERSION, "81 %    16.2 ms", "2 s, 120 frames", "Pipelines ready", "Memory zone"]);
        assert!(crate::drivertimes::wanted());
        assert_eq!(toggle(), Mode::Hidden);
        assert!(!shown() && crate::metrics::wanted() == 0 && !crate::drivertimes::wanted());
        crate::sensors::read_for_test(Some(64));
        assert_eq!(crate::sensors::latest(), None, "nor for the sensors");
        // What the thread was making for the mode before is not shown after.
        std::thread::sleep(Duration::from_millis(400));
        assert!(!shown());
    }

    /// `cargo test -- cost_of_the_monitor --ignored --nocapture`, in release:
    /// what one refresh costs its threads on this PC.
    #[test]
    #[ignore = "measures this PC"]
    fn cost_of_the_monitor() {
        for (mode, ms) in cost_of_a_refresh(200) {
            println!("{mode:?}: {ms:.3} ms a refresh, {:.2}% of one processor at 4 a second", ms * 4.0 / 10.0);
        }
    }
}
