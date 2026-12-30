//! The run of the automatic adjustment of the F10 menu: puts a few upscaler modes and draw distances in force one after
//! another, lets each settle, records ten seconds of the title's own frames with the benchmark's recorder, and asks
//! `suspect_settings_core::autotune` what to try next until it has an answer.
//!
//! Nothing of the player's is changed by it. What is tried goes in front of the options (`dlss::try_scale`,
//! `own_fields::try_draw_scale`): the options, the menu and the settings file never have a tried value, and the way
//! back is to try nothing. A run that is cancelled, stopped or lost with the title leaves nothing to undo.
//!
//! It stops by itself when the title is paused, loads, stops drawing or does not take a change, and when its window is
//! not in front. In the frame reset a change of the mode needs, nothing drawn for some seconds is no fault.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use suspect_core::i18n::own::{format as say, text as tr};
use suspect_gpu::dlss;
use suspect_gpu::frame::settings_facts;
use suspect_gpu::metrics::{self, Moment, Recorded, Stats};
use suspect_gpu::overlay::suspect::scene::Rgb;
use suspect_gpu::overlay::suspect::{self as panel, theme};
use suspect_gpu::vramzones::Zone;
use suspect_ingame_ui::GamePauseState;
use suspect_settings_core::autotune::{self, Ask, BUDGET, RECORD, Setup, Step, Trial, Unsure, Verdict};

use crate::benchmark;
use crate::settings::{own, own_fields};

const COUNTDOWN: u32 = 5;
/// How long the card says what comes next before it comes.
const READ: Duration = Duration::from_millis(1500);
/// The card's last change before a recording, and what drawing it costs.
const CARD: Duration = Duration::from_millis(400);
/// The longest the title may take to have a change in force, and then to settle.
const TAKEN: Duration = Duration::from_secs(20);
const SETTLED: Duration = Duration::from_secs(20);
/// Nothing of the first seconds after a change is looked at.
const AFTER_MODE: Duration = Duration::from_secs(2);
const AFTER_FAR: Duration = Duration::from_secs(1);
/// After a frame reset was taken, the title still builds its targets.
const AFTER_RESET: Duration = Duration::from_secs(3);
/// It has settled when three seconds and the three before them are this close.
const LEVEL: f64 = 0.05;
/// No new second for this long, or this many with next to nothing drawn: the title does not draw the world.
const STUCK: Duration = Duration::from_secs(8);
const EMPTY: usize = 3;
/// A recording that takes longer, or has fewer frames, is not of play.
const SLOWEST: Duration = Duration::from_secs(15);
const LEAST: usize = 100;
/// How often a way out is looked for.
const LOOK: Duration = Duration::from_millis(50);
/// How long the last card stays.
const SAID: Duration = Duration::from_secs(8);

// ---- What is asked and what came of it --------------------------------------------------------

/// What holds the title's rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holds {
    /// The frame rate limit.
    Limit,
    VSync,
    /// The frame pacing Auto (VRR): the shown frames stay just under the screen's refresh.
    Pacing,
}

/// The rate the title is held to now, and by what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cap {
    pub(crate) fps: f64,
    pub(crate) by: Holds,
}

pub(crate) fn cap() -> Option<Cap> {
    let present = settings_facts::present_facts();
    let shown = suspect_gpu::dlssfg::generating().map_or(1, |(_, shown)| shown.max(1));
    let by = if settings_facts::held_by_shown_cap() { Holds::Pacing } else { Holds::Limit };
    cap_of((settings_facts::frame_rate_facts().effective_us, by), present.refresh_hz, present.sync_interval, shown)
}

/// `shown`: the frames shown to each of the title's, all of them on the screen's beats under V-Sync.
fn cap_of((limit_us, by): (u64, Holds), refresh_hz: Option<u32>, sync_interval: u32, shown: u32) -> Option<Cap> {
    // (Under two milliseconds nothing holds the title.)
    let limit = (limit_us > 2_000).then(|| Cap { fps: 1e6 / limit_us as f64, by });
    let beats = f64::from(sync_interval) * f64::from(shown.max(1));
    let vsync = refresh_hz.filter(|&hz| hz > 0 && beats > 0.0).map(|hz| Cap { fps: f64::from(hz) / beats, by: Holds::VSync });
    limit.into_iter().chain(vsync).min_by(|a, b| a.fps.total_cmp(&b.fps))
}

/// What the player asks for and what can be tried, best picture first. One alone on a ladder is one that is not tried.
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    /// The title's own frames a second.
    pub(crate) target: f64,
    /// The upscaler's modes: their render scale and their name in the menu.
    pub(crate) modes: Vec<(f64, String)>,
    pub(crate) mode: usize,
    /// The draw distances, 1.0 the title's own.
    pub(crate) fars: Vec<f64>,
    pub(crate) far: usize,
    pub(crate) cap: Option<Cap>,
}

impl Plan {
    pub(crate) fn start(&self) -> Setup {
        Setup { mode: self.mode, far: self.far }
    }

    fn named(&self, setup: Setup, between: &str, far: impl FnOnce(&str) -> String) -> String {
        let mode = (self.modes.len() > 1).then(|| self.modes[setup.mode].1.clone());
        let far = (self.fars.len() > 1).then(|| far(&format!("{:.0}", 100.0 * self.fars[setup.far])));
        mode.into_iter().chain(far).collect::<Vec<_>>().join(between)
    }

    /// The setup in words: "Performance, distance 50%". What is not tried is not named.
    pub(crate) fn name(&self, setup: Setup) -> String {
        self.named(setup, ", ", |share| say("tune.distance", &[&share]))
    }

    /// The same for a narrow column: "Performance · 50%".
    pub(crate) fn short(&self, setup: Setup) -> String {
        if self.modes.len() > 1 { self.named(setup, " \u{00B7} ", |share| format!("{share}%")) } else { self.name(setup) }
    }

    /// The cap as the decision takes it. A limit of 60 is held a hair under 60, and a screen of 59.94 beats says 59:
    /// neither is under a target of 60.
    pub(crate) fn hold(&self) -> Option<f64> {
        self.cap.map(|cap| if cap.fps >= 0.98 * self.target { cap.fps.max(self.target) } else { cap.fps })
    }

    fn ask(&self) -> Ask {
        Ask {
            target: self.target,
            start: self.start(),
            modes: self.modes.iter().map(|mode| autotune::mode_rung(mode.0)).collect(),
            fars: self.fars.iter().map(|&far| autotune::far_rung(far)).collect(),
            cap: self.hold(),
            budget: BUDGET,
        }
    }
}

/// Why a run ended without an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Cancelled,
    /// The title's own pause or a loading screen.
    Paused,
    Focus,
    /// Nothing, or next to nothing, was drawn.
    Stuck,
    NotTaken,
    Failed,
}

impl Stop {
    /// The key of what the player is told.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Stop::Cancelled => "tune.stop.cancelled",
            Stop::Paused => "tune.stop.paused",
            Stop::Focus => "tune.stop.focus",
            Stop::Stuck => "tune.stop.stuck",
            Stop::NotTaken => "tune.stop.not_taken",
            Stop::Failed => "tune.stop.failed",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Report {
    pub(crate) plan: Plan,
    /// In the order they were made, those that do not count among them.
    pub(crate) trials: Vec<Trial>,
    pub(crate) verdict: Verdict,
}

// ---- Starting and ending ----------------------------------------------------------------------

const IDLE: u8 = 0;
const RUNNING: u8 = 1;
const CANCELLED: u8 = 2;
/// Cancelled by a menu that opened by itself and said so: there is nothing to tell later.
const DISMISSED: u8 = 3;
static STATE: AtomicU8 = AtomicU8::new(IDLE);
/// Held to put a setup in force, to take it back and to leave the outcome, so that none goes in after a cancel.
static GATE: Mutex<()> = Mutex::new(());
static LAST: Mutex<Option<Result<Report, Stop>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn running() -> bool {
    STATE.load(Ordering::Acquire) != IDLE
}

/// Ends the run without an answer. The player's settings are in force again when it returns (a mode, from the title's
/// next frame reset on).
pub(crate) fn cancel() {
    let _gate = lock(&GATE);
    if STATE.compare_exchange(RUNNING, CANCELLED, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        back();
    }
}

/// The same for a menu that opens by itself (an achievement's) and says it there: the next opening is not told of it.
/// `false` where no run was going on.
pub(crate) fn dismiss() -> bool {
    let _gate = lock(&GATE);
    if !matches!(STATE.load(Ordering::Acquire), RUNNING | CANCELLED) || lock(&LAST).is_some() {
        return false;
    }
    STATE.store(DISMISSED, Ordering::Release);
    back();
    true
}

/// Nothing is tried any more: what the options say is in force.
fn back() {
    dlss::try_scale(None);
    own_fields::try_draw_scale(None);
}

/// The last run's outcome, once.
pub(crate) fn take_last() -> Option<Result<Report, Stop>> {
    lock(&LAST).take()
}

/// Starts a run, or says with the key of its text why there is none.
pub(crate) fn start(plan: Plan) -> Result<(), &'static str> {
    start_on(std::thread::Builder::new(), plan, Title::default())
}

/// A run that is going on. However its thread ends, or without one, the player's settings are in force, the recorder is
/// free and another can start.
struct Going;

impl Drop for Going {
    fn drop(&mut self) {
        metrics::cancel_recording();
        metrics::want(metrics::TUNER, false);
        let _gate = lock(&GATE);
        back();
        STATE.store(IDLE, Ordering::Release);
    }
}

fn start_on(thread: std::thread::Builder, plan: Plan, mut game: impl Game + Send + 'static) -> Result<(), &'static str> {
    if benchmark::running() || STATE.compare_exchange(IDLE, RUNNING, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Err("tune.busy");
    }
    let going = Going;
    *lock(&LAST) = None;
    let spawned = thread.name("suspect-autotune".into()).spawn(move || {
        metrics::want(metrics::TUNER, true);
        let end = catch_unwind(AssertUnwindSafe(|| run(&plan, &mut game))).unwrap_or(Err(Stop::Failed));
        {
            let _gate = lock(&GATE);
            back();
        }
        // What failed may be the drawing of the cards: the run ends without its last one then.
        let _ = catch_unwind(AssertUnwindSafe(|| match &end {
            Ok((_, verdict)) => {
                tracing::info!(?verdict, "automatic adjustment: finished, the player's settings are in force");
                game.say(tr("tune.card.done"), &say("tune.card.see", &[&own::get("menu_key")]), theme::ACCENT);
            }
            Err(why) => {
                tracing::info!(?why, "automatic adjustment: stopped, the player's settings are in force");
                game.say(tr("tune.card.stopped"), tr(why.key()), theme::WARN);
            }
        }));
        {
            let _gate = lock(&GATE);
            if end.is_ok() || STATE.load(Ordering::Acquire) != DISMISSED {
                *lock(&LAST) = Some(end.map(|(trials, verdict)| Report { trials: autotune::checked(&plan.ask(), &trials), plan, verdict }));
            }
        }
        drop(going);
        game.leave();
    });
    // (Without a thread the run went with what it was to do.)
    spawned.map(|_| ()).map_err(|_| "tune.stop.failed")
}

// ---- The run ----------------------------------------------------------------------------------

/// What a run needs of the title and of the clock; the tests have one of their own.
trait Game {
    fn now(&self) -> Instant;
    fn sleep(&mut self, time: Duration);
    /// What the title shows, and whether its window is in front.
    fn state(&self) -> (GamePauseState, bool);
    /// Puts a render scale and a draw distance in front of the player's; `None` leaves the player's.
    fn put(&mut self, scale: Option<f64>, far: Option<f64>);
    /// The title has what was put.
    fn in_force(&self) -> bool;
    /// The picture is drawn as was asked, and not by what stands in for something that failed.
    fn as_asked(&self) -> bool;
    /// The last seconds, oldest first.
    fn moments(&self) -> Vec<Moment>;
    fn record(&mut self);
    /// Milliseconds of play recorded; `None` without a recording.
    fn recorded(&self) -> Option<f64>;
    fn take(&mut self) -> Option<Recorded>;
    fn say(&mut self, title: &str, line: &str, colour: Rgb);
    /// The last card was said: takes it away in the end.
    fn leave(&mut self);
}

#[derive(Default)]
struct Title {
    /// The last card said.
    card: Option<panel::Shown>,
}

impl Game for Title {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }

    fn state(&self) -> (GamePauseState, bool) {
        (crate::mousehook::pause_state(), suspect_gpu::frame::window_focused())
    }

    fn put(&mut self, scale: Option<f64>, far: Option<f64>) {
        dlss::try_scale(scale);
        own_fields::try_draw_scale(far);
    }

    fn in_force(&self) -> bool {
        !own_fields::changed() && !suspect_gpu::hot_swap::LiveProbe::now().has_pending_reset
    }

    fn as_asked(&self) -> bool {
        // (A frame reset forgets the failure: each mode tried has its own chance.)
        dlss::effective_upscaler() != dlss::DLSS_RR || dlss::rr_denoising()
    }

    fn moments(&self) -> Vec<Moment> {
        metrics::moments()
    }

    fn record(&mut self) {
        metrics::start_recording();
    }

    fn recorded(&self) -> Option<f64> {
        metrics::recorded_ms()
    }

    fn take(&mut self) -> Option<Recorded> {
        metrics::take_recording()
    }

    fn say(&mut self, title: &str, line: &str, colour: Rgb) {
        self.card = benchmark::card(title, line, colour);
    }

    fn leave(&mut self) {
        std::thread::sleep(SAID);
        benchmark::leave(self.card.take());
    }
}

struct Run<'a, G> {
    game: &'a mut G,
    plan: &'a Plan,
    began: Instant,
    /// What is in force.
    now: Setup,
    /// From here on the seconds are of what is in force.
    since: Instant,
    /// From here on the title draws as always; `None` while a frame reset is awaited.
    calm: Option<Instant>,
    /// When the last frame reset was taken.
    reset: Option<Instant>,
    /// The card's memory was past its last line before anything was tried.
    critical: bool,
    /// The menu's key, which cancels.
    key: &'static str,
}

fn run(plan: &Plan, game: &mut impl Game) -> Result<(Vec<Trial>, Verdict), Stop> {
    let began = game.now();
    let critical = game.moments().last().is_some_and(|m| m.zone == Zone::Critical);
    let mut run = Run { game, plan, began, now: plan.start(), since: began, calm: Some(began), reset: None, critical, key: own::get("menu_key") };
    // (The menu it was started from closes first.)
    run.wait(CARD / 4)?;
    for left in (1..=COUNTDOWN).rev() {
        let line = say("bench.cancel_with", &[&run.key]);
        run.game.say(&say("tune.card.countdown", &[&left]), &line, theme::ACCENT);
        run.wait(Duration::from_secs(1))?;
    }
    let ask = plan.ask();
    let mut trials = Vec::new();
    loop {
        match autotune::next(&ask, &trials) {
            Step::Done(verdict) => return Ok((trials, verdict)),
            Step::Try(setup) => {
                trials.push(run.trial(setup, trials.len() + 1)?);
                let trial = autotune::checked(&ask, &trials)[trials.len() - 1];
                tracing::info!(
                    setup = %plan.name(setup),
                    fps = format_args!("{:.1}", 1000.0 / trial.ms),
                    p95_ms = format_args!("{:.1}", trial.p95),
                    draws = format_args!("{:.0}", trial.draws),
                    vram_pct = format_args!("{:.0}", 100.0 * trial.vram.unwrap_or(0.0)),
                    took_s = format_args!("{:.0}", trial.took),
                    not_counted = ?trial.spoiled,
                    "automatic adjustment: test {}",
                    trials.len(),
                );
            }
        }
    }
}

impl<G: Game> Run<'_, G> {
    /// The ways out that are not the end.
    fn look(&self) -> Result<(), Stop> {
        if STATE.load(Ordering::Acquire) != RUNNING {
            return Err(Stop::Cancelled);
        }
        let (state, focused) = self.game.state();
        if !focused {
            return Err(Stop::Focus);
        }
        let now = self.game.now();
        let Some(calm) = self.calm.filter(|&calm| calm <= now) else {
            // In a frame reset only the title's own menus are told from it.
            return if matches!(state, GamePauseState::NativePauseMenu | GamePauseState::Frontend) { Err(Stop::Paused) } else { Ok(()) };
        };
        let moments = self.game.moments();
        // Until it draws again after the reset it may still say that it loads; one that never does is found below.
        let building = self.reset.is_some_and(|reset| moments.last().is_none_or(|m| m.at <= reset));
        if state != GamePauseState::Playing && !(building && state == GamePauseState::Loading) {
            return Err(Stop::Paused);
        }
        let last = moments.last().map_or(calm, |m| m.at.max(calm));
        let empty = moments.iter().rev().take_while(|m| m.at > calm && m.second.draws < metrics::MENU_DRAWS as f64).count();
        if now.saturating_duration_since(last) > STUCK || empty >= EMPTY { Err(Stop::Stuck) } else { Ok(()) }
    }

    fn wait(&mut self, time: Duration) -> Result<(), Stop> {
        let until = self.game.now() + time;
        loop {
            self.look()?;
            let left = until.saturating_duration_since(self.game.now());
            if left.is_zero() {
                return Ok(());
            }
            self.game.sleep(left.min(LOOK));
        }
    }

    fn trial(&mut self, to: Setup, n: usize) -> Result<Trial, Stop> {
        let began = self.game.now();
        let name = if to == self.plan.start() { tr("tune.mine").to_owned() } else { self.plan.name(to) };
        let title = say("tune.card.step", &[&n, &name]);
        let line = |key: &str, by: &str| say(key, &[&by]);
        let freezes = to.mode != self.now.mode;
        if freezes {
            self.game.say(&title, &line("tune.card.freeze", self.key), theme::WARN);
        } else {
            self.game.say(&title, &line("tune.card.settling", self.key), theme::ACCENT);
        }
        self.wait(READ)?;
        self.put(to)?;
        if freezes {
            self.game.say(&title, &line("tune.card.settling", self.key), theme::ACCENT);
        }
        self.settle()?;
        // The card stays as it is while it records, and is the same in every trial.
        self.game.say(&title, &line("tune.card.measuring", self.key), theme::ACCENT);
        self.wait(CARD)?;
        self.measure(to, began)
    }

    /// Puts `to` in force. The player's own setup is nothing tried, never its own figures.
    fn put(&mut self, to: Setup) -> Result<(), Stop> {
        if to == self.now {
            return Ok(());
        }
        let resets = to.mode != self.now.mode;
        let own = self.plan.start();
        {
            let _gate = lock(&GATE);
            if STATE.load(Ordering::Acquire) != RUNNING {
                return Err(Stop::Cancelled);
            }
            let scale = (to.mode != own.mode).then(|| self.plan.modes[to.mode].0);
            let far = (to.far != own.far).then(|| self.plan.fars[to.far]);
            self.game.put(scale, far);
        }
        self.now = to;
        if resets {
            self.calm = None;
        }
        let until = self.game.now() + TAKEN;
        while !self.game.in_force() {
            if self.game.now() >= until {
                return Err(Stop::NotTaken);
            }
            self.wait(LOOK)?;
        }
        let now = self.game.now();
        if resets {
            (self.reset, self.calm) = (Some(now), Some(now + AFTER_RESET));
        }
        self.since = now + if resets { AFTER_MODE } else { AFTER_FAR };
        Ok(())
    }

    /// Waits for the frame times to level out. One that does not is recorded all the same: the recording says whether
    /// it counts.
    fn settle(&mut self) -> Result<(), Stop> {
        let until = self.game.now() + SETTLED;
        while !settled(&self.game.moments(), self.since, self.critical) && self.game.now() < until {
            self.wait(LOOK)?;
        }
        Ok(())
    }

    fn measure(&mut self, setup: Setup, began: Instant) -> Result<Trial, Stop> {
        let from = self.game.now();
        self.game.record();
        loop {
            self.wait(LOOK)?;
            let ms = self.game.recorded().ok_or(Stop::Failed)?;
            if ms >= 1000.0 * RECORD || self.game.now().saturating_duration_since(from) >= SLOWEST {
                break;
            }
        }
        let recorded = self.game.take().ok_or(Stop::Failed)?;
        let as_asked = self.game.as_asked();
        let to = self.game.now();
        // A second is counted at its end: one that ends as the recording begins is of before it.
        let during: Vec<Moment> = self.game.moments().into_iter().filter(|m| m.at > from + Duration::from_millis(500)).collect();
        let seconds = |a: Instant, b: Instant| b.saturating_duration_since(a).as_secs_f64();
        let at = seconds(self.began, from) + seconds(from, to) / 2.0;
        let trial = trial_of(setup, &recorded, &during, (at, seconds(began, to)), to.saturating_duration_since(from) >= SLOWEST);
        Ok(if as_asked { trial } else { Trial { spoiled: Some(Unsure::FellBack), ..trial } })
    }
}

/// Whether the last six seconds after `since` are level. A card past its last line gives memory back for some seconds
/// after a frame reset, and pipelines are made: both are waited for (not a card that was past it before the run).
fn settled(moments: &[Moment], since: Instant, critical: bool) -> bool {
    let after: Vec<&Moment> = moments.iter().filter(|m| m.at > since).collect();
    let Some(last) = after.last_chunk::<6>() else { return false };
    let [was, now] = [&last[..3], &last[3..]].map(|three| three.iter().map(|m| m.second.ms).sum::<f64>());
    (now / was).ln().abs() <= LEVEL && last[5].making == 0 && (critical || last[5].zone != Zone::Critical)
}

/// What a recording says, and whether it counts. `at` is its middle and all the trial took, in seconds; `slow` that it
/// did not fill up in time.
fn trial_of(setup: Setup, recorded: &Recorded, during: &[Moment], (at, took): (f64, f64), slow: bool) -> Trial {
    let (median, p95) = Stats::of(&recorded.times).map_or((0.0, 0.0), |stats| (stats.median_ms, stats.p95_ms));
    // A hitch of the title's own streaming is not of the setup.
    let usual: Vec<f64> = recorded.times.iter().map(|&ms| f64::from(ms)).filter(|&ms| ms <= 3.0 * median).collect();
    let mean = |all: &[f64]| if all.is_empty() { 0.0 } else { all.iter().sum::<f64>() / all.len() as f64 };
    let draws: Vec<f64> = during.iter().map(|m| m.second.draws).collect();
    let (first, second) = draws.split_at(draws.len() / 2);
    let spoiled = if during.iter().any(|m| m.making > 0) {
        Some(Unsure::ShadersMade)
    } else if draws.len() >= 4 && (mean(first) / mean(second)).ln().abs() > autotune::DRAWS {
        Some(Unsure::SceneMoved)
    } else if slow || recorded.left_out > 0 || recorded.times.len() < LEAST {
        Some(Unsure::TooFewFrames)
    } else {
        None
    };
    let vram = during.iter().filter_map(|m| m.vram).filter(|vram| vram.1 > 0).map(|(used, budget)| used as f64 / budget as f64);
    Trial { setup, at, took, ms: mean(&usual), p95, draws: mean(&draws), vram: vram.reduce(f64::max), spoiled }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use suspect_settings_core::autotune::{FARS, Limit, MODES, Outcome};

    use super::*;

    /// The state, what is tried and the recorder are the process's: each of these tests runs in one of its own. `false`
    /// in the one that only starts it.
    fn alone(test: &str) -> bool {
        const CHILD: &str = "SUSPECT_TEST_AUTOTUNE";
        if std::env::var(CHILD).as_deref() == Ok(test) {
            suspect_core::i18n::initialize(Some("en"));
            dlss::ask_scale(OWN_SCALE);
            return true;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("autotune::tests::{test}"), "--nocapture"])
            .env(CHILD, test)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&output.stderr));
        false
    }

    /// What the player's options say, apart from every mode tried.
    const OWN_SCALE: f64 = 0.7;

    /// The player's settings are in force, nobody records and nothing runs.
    fn all_back() -> bool {
        (f64::from(dlss::current_render_scale()) - OWN_SCALE).abs() < 1e-6
            && own_fields::tried().is_none()
            && metrics::recorded_ms().is_none()
            && metrics::wanted() == 0
            && !running()
    }

    pub(crate) fn plan(target: f64) -> Plan {
        let names = ["Native", "Ultra quality", "Quality", "Balanced", "Performance"];
        Plan { target, modes: MODES.into_iter().zip(names.map(String::from)).collect(), mode: 2, fars: FARS.into(), far: 0, cap: None }
    }

    /// A made-up title: its frame times by what is in force, a clock that only moves when somebody sleeps, and what
    /// happens to it.
    #[derive(Clone)]
    struct Made {
        began: Instant,
        now: Instant,
        /// The time of its frames at quality and full distance, and the parts that go with the pixels and the distance.
        ms: f64,
        pixels: f64,
        far: f64,
        tried: (Option<f64>, Option<f64>),
        /// When what was put is in force; the title draws nothing until the second.
        taken: Option<(Instant, Instant)>,
        reset: Option<Instant>,
        next: Instant,
        moments: Vec<Moment>,
        recording: Option<Instant>,
        cards: Arc<Mutex<Vec<String>>>,
        script: Script,
    }

    /// What goes wrong, in seconds from the start of the run.
    #[derive(Clone, Default)]
    struct Script {
        cancel: Option<f64>,
        panic: Option<f64>,
        paused: Option<f64>,
        behind: Option<f64>,
        /// Draws nothing at all, or next to nothing, between the two.
        silent: Option<[f64; 2]>,
        empty: Option<[f64; 2]>,
        never_takes: bool,
        /// How long a frame reset freezes it, and its memory is past the last line after one.
        freeze: f64,
        full: f64,
        /// It says that it loads while a frame reset is going on.
        loads: bool,
        /// Its clock is the real one, a good deal faster.
        slow: bool,
        /// Its cards cannot be drawn.
        no_cards: bool,
        /// One frame in ten takes twice as long.
        uneven: bool,
        /// Ray Reconstruction has no room at this render scale (`None`: the player's own).
        falls_back: Option<Option<f64>>,
    }

    /// The clock of a slow one: 0 goes, 1 is asked to stand still, 2 does.
    static CLOCK: AtomicU8 = AtomicU8::new(0);

    /// Holds a run of [`going`] where it is while `during` goes on.
    pub(crate) fn held<R>(during: impl FnOnce() -> R) -> R {
        CLOCK.store(1, Ordering::Release);
        while CLOCK.load(Ordering::Acquire) != 2 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let result = during();
        CLOCK.store(0, Ordering::Release);
        result
    }

    impl Made {
        /// A processor's limit: only the draw distance lightens it.
        fn new(script: Script) -> Made {
            let began = Instant::now();
            Made {
                began,
                now: began,
                ms: 38.0,
                pixels: 0.0,
                far: 12.0,
                tried: (None, None),
                taken: None,
                reset: None,
                next: began + Duration::from_secs(1),
                moments: Vec::new(),
                recording: None,
                cards: Arc::default(),
                script: Script { freeze: if script.freeze == 0.0 { 2.0 } else { script.freeze }, ..script },
            }
        }

        fn at(&self) -> f64 {
            (self.now - self.began).as_secs_f64()
        }

        fn frame(&self) -> f64 {
            let scale = self.tried.0.unwrap_or(2.0 / 3.0);
            self.ms - self.pixels * (4.0 / 9.0 - scale * scale) - self.far * (1.0 - self.tried.1.unwrap_or(1.0))
        }

        fn frozen(&self, at: Instant) -> bool {
            self.taken.is_some_and(|(_, until)| at < until)
        }

        fn second(&mut self) {
            let at = (self.next - self.began).as_secs_f64();
            let during = |span: Option<[f64; 2]>| span.is_some_and(|[a, b]| at >= a && at < b);
            if !self.frozen(self.next) && !during(self.script.silent) {
                let ms = self.frame();
                let full = self.reset.is_some_and(|reset| (self.next - reset).as_secs_f64() < self.script.full);
                self.moments.push(Moment {
                    at: self.next,
                    second: metrics::Second { fps: 1000.0 / ms, ms, draws: if during(self.script.empty) { 4.0 } else { 4000.0 }, ..Default::default() },
                    vram: Some(if full { (99, 100) } else { (80, 100) }),
                    making: 0,
                    zone: if full { Zone::Critical } else { Zone::Watch },
                });
            }
            self.next += Duration::from_secs(1);
        }
    }

    impl Game for Made {
        fn now(&self) -> Instant {
            self.now
        }

        fn sleep(&mut self, time: Duration) {
            if self.script.slow {
                std::thread::sleep(Duration::from_millis(1));
                let _ = CLOCK.compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire);
                while CLOCK.load(Ordering::Acquire) == 2 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            self.now += time;
            while self.next <= self.now {
                self.second();
            }
            if self.script.cancel.is_some_and(|at| self.at() >= at) {
                self.script.cancel = None;
                cancel();
                // Before the run sees it.
                assert!((f64::from(dlss::current_render_scale()) - OWN_SCALE).abs() < 1e-6 && own_fields::tried().is_none());
            }
            assert!(!self.script.panic.is_some_and(|at| self.at() >= at), "made to fail");
        }

        fn state(&self) -> (GamePauseState, bool) {
            let past = |at: Option<f64>| at.is_some_and(|at| self.at() >= at);
            let state = if past(self.script.paused) {
                GamePauseState::NativePauseMenu
            } else if self.script.loads && self.taken.is_some_and(|(taken, until)| taken < until && self.now < until) {
                GamePauseState::Loading
            } else {
                GamePauseState::Playing
            };
            (state, !past(self.script.behind))
        }

        fn put(&mut self, scale: Option<f64>, far: Option<f64>) {
            Title::default().put(scale, far);
            let resets = scale != self.tried.0;
            self.tried = (scale, far);
            let taken = self.now + Duration::from_millis(if resets { 300 } else { 30 });
            self.taken = Some((taken, if resets { taken + Duration::from_secs_f64(self.script.freeze) } else { taken }));
            if resets {
                self.reset = Some(taken);
            }
        }

        fn in_force(&self) -> bool {
            !self.script.never_takes && self.taken.is_none_or(|(taken, _)| self.now >= taken)
        }

        fn as_asked(&self) -> bool {
            self.script.falls_back != Some(self.tried.0)
        }

        fn moments(&self) -> Vec<Moment> {
            self.moments.clone()
        }

        fn record(&mut self) {
            Title::default().record();
            self.recording = Some(self.now);
        }

        fn recorded(&self) -> Option<f64> {
            Title::default().recorded().and(self.recording).map(|from| 1000.0 * (self.now - from).as_secs_f64())
        }

        fn take(&mut self) -> Option<Recorded> {
            let ms = self.recorded()?;
            let frame = self.frame();
            let long = |i: usize| if self.script.uneven && i.is_multiple_of(10) { 2.0 } else { 1.0 };
            Some(Recorded { times: (0..(ms / frame) as usize).map(|i| (frame * long(i)) as f32).collect(), ..Title::default().take()? })
        }

        fn say(&mut self, title: &str, line: &str, _: Rgb) {
            assert!(!self.script.no_cards, "made to fail");
            lock(&self.cards).push(format!("{title} | {line}"));
        }

        fn leave(&mut self) {}
    }

    fn start_with(plan: Plan, made: Made) -> bool {
        start_on(std::thread::Builder::new(), plan, made).is_ok()
    }

    /// For the menu's tests: a whole run of `plan`, its outcome left for the menu. `costs`: what the pixels and the
    /// distance take of a frame.
    pub(crate) fn play(plan: Plan, [pixels, far]: [f64; 2]) {
        assert!(start_with(plan, Made { pixels, far, ..Made::new(Script::default()) }));
        ended();
    }

    /// The same where one frame in ten takes twice as long.
    pub(crate) fn play_uneven(plan: Plan) {
        assert!(start_with(plan, Made::new(Script { uneven: true, ..Default::default() })));
        ended();
    }

    /// The same where Ray Reconstruction fails with the player's own settings.
    pub(crate) fn play_without_rr(plan: Plan) {
        assert!(start_with(plan, Made::new(Script { falls_back: Some(None), ..Default::default() })));
        ended();
    }

    /// One that is still going on, with something tried in force.
    pub(crate) fn going(plan: Plan) {
        assert!(start_with(plan, Made::new(Script { slow: true, ..Default::default() })));
        while own_fields::tried().is_none() {
            assert!(running(), "nothing was tried");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub(crate) fn ended() {
        while running() {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The whole run on `made`, by the thread a real one has, and the cards it said.
    fn tried(made: Made, target: f64) -> (Result<Report, Stop>, Vec<String>) {
        let cards = made.cards.clone();
        assert!(start_with(plan(target), made));
        ended();
        let end = take_last().expect("an outcome");
        assert!(take_last().is_none(), "told once");
        let cards = lock(&cards).clone();
        (end, cards)
    }

    #[test]
    fn a_whole_run_answers_and_the_players_settings_are_back() {
        if !alone("a_whole_run_answers_and_the_players_settings_are_back") {
            return;
        }
        let (end, cards) = tried(Made::new(Script::default()), 28.0);
        let report = end.unwrap();
        assert!(all_back());
        let verdict = report.verdict;
        assert_eq!((verdict.outcome, verdict.limit, verdict.pick), (Outcome::Reached, Limit::Processor, Setup { mode: 2, far: 2 }), "{report:?}");
        assert!((verdict.fps_start.unwrap() - 26.3).abs() < 0.1 && (verdict.fps_pick.unwrap() - 30.1).abs() < 0.1, "{verdict:?}");
        let order: Vec<(usize, usize)> = report.trials.iter().map(|t| (t.setup.mode, t.setup.far)).collect();
        assert_eq!((order[0], order[1], *order.last().unwrap()), ((2, 0), (2, 3), (2, 0)), "its own first and last: {order:?}");
        assert!(report.trials.iter().all(|t| t.spoiled.is_none() && t.vram == Some(0.8) && t.draws == 4000.0));
        assert!(report.trials.iter().map(|t| t.took).sum::<f64>() < BUDGET);

        assert!(cards[0].starts_with("Stand still: it starts in 5 | F10 cancels"), "{cards:?}");
        assert!(cards.contains(&"Test 1: Your settings | Measuring: do not move. F10 cancels".to_owned()), "{cards:?}");
        assert!(cards.contains(&"Test 3: Performance, distance 100% | The picture will stop for a few seconds. F10 cancels".to_owned()), "{cards:?}");
        assert_eq!(cards.last().unwrap(), "Adjustment finished | Press F10 to see the result");
        // Every freeze is announced, and only those.
        let freezes = report.trials.windows(2).filter(|two| two[0].setup.mode != two[1].setup.mode).count();
        assert_eq!(cards.iter().filter(|card| card.contains("will stop")).count(), freezes);
    }

    #[test]
    fn cancelled_at_any_moment_or_lost_the_settings_are_back() {
        if !alone("cancelled_at_any_moment_or_lost_the_settings_are_back") {
            return;
        }
        let long = {
            let (end, _) = tried(Made::new(Script::default()), 28.0);
            5.0 + end.unwrap().trials.iter().map(|t| t.took).sum::<f64>()
        };
        // The countdown, the cards, the frame resets, the settling and the recordings all come under one of these.
        let mut at = 0.3;
        while at < long {
            let (end, cards) = tried(Made::new(Script { cancel: Some(at), ..Default::default() }), 28.0);
            assert_eq!(end.unwrap_err(), Stop::Cancelled, "at {at:.1} s");
            assert_eq!(cards.last().unwrap(), "The adjustment stopped | Cancelled: your settings are back.");
            assert!(all_back(), "cancelled at {at:.1} s");
            at += 1.7;
        }
        std::panic::set_hook(Box::new(|_| {}));
        for at in [2.0, 30.0, 45.0, 60.0] {
            let (end, _) = tried(Made::new(Script { panic: Some(at), ..Default::default() }), 28.0);
            assert_eq!(end.unwrap_err(), Stop::Failed, "at {at:.1} s");
            assert!(all_back(), "lost at {at:.1} s");
        }
    }

    #[test]
    fn a_run_whose_cards_fail_ends_and_another_can_start() {
        if !alone("a_run_whose_cards_fail_ends_and_another_can_start") {
            return;
        }
        std::panic::set_hook(Box::new(|_| {}));
        assert!(start_with(plan(28.0), Made::new(Script { no_cards: true, ..Default::default() })));
        let began = Instant::now();
        while running() {
            assert!(began.elapsed() < Duration::from_secs(5), "it is said to go on for ever");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(all_back());
        assert_eq!(take_last().expect("an outcome").unwrap_err(), Stop::Failed);
        assert!(tried(Made::new(Script::default()), 28.0).0.is_ok());
    }

    #[test]
    fn a_run_without_a_thread_says_that_it_failed() {
        if !alone("a_run_without_a_thread_says_that_it_failed") {
            return;
        }
        // No address space has room for this stack.
        let none = std::thread::Builder::new().stack_size(1 << 60);
        assert_eq!(start_on(none, plan(28.0), Made::new(Script::default())), Err("tune.stop.failed"));
        assert!(all_back());
        STATE.store(RUNNING, Ordering::Release);
        assert_eq!(start_on(std::thread::Builder::new(), plan(28.0), Made::new(Script::default())), Err("tune.busy"));
        STATE.store(IDLE, Ordering::Release);
        assert!(tried(Made::new(Script::default()), 28.0).0.is_ok());
    }

    #[test]
    fn a_mode_ray_reconstruction_has_no_room_for_is_not_proposed() {
        if !alone("a_mode_ray_reconstruction_has_no_room_for_is_not_proposed") {
            return;
        }
        // 26.3 FPS where 20 are asked for, and a better picture costs nothing here.
        let (end, _) = tried(Made::new(Script::default()), 20.0);
        assert_eq!((end.as_ref().unwrap().verdict.outcome, end.unwrap().verdict.pick.mode), (Outcome::Better, 0));
        let (end, _) = tried(Made::new(Script { falls_back: Some(Some(MODES[1])), ..Default::default() }), 20.0);
        let report = end.unwrap();
        assert_eq!((report.verdict.outcome, report.verdict.pick), (Outcome::Already, plan(20.0).start()), "{report:?}");
        assert_eq!(report.trials.iter().filter(|t| t.spoiled == Some(Unsure::FellBack)).count(), 1, "{report:?}");
        assert_eq!(report.trials.last().unwrap().setup, plan(20.0).start());
        // With the player's own settings it is not known what they do.
        let (end, _) = tried(Made::new(Script { falls_back: Some(None), ..Default::default() }), 28.0);
        assert_eq!(end.unwrap().verdict.outcome, Outcome::DontKnow(Unsure::FellBack));
        assert!(all_back());
    }

    #[test]
    fn a_run_a_menu_ended_by_itself_is_not_told_later() {
        if !alone("a_run_a_menu_ended_by_itself_is_not_told_later") {
            return;
        }
        assert!(!dismiss(), "nothing was going on");
        for cancelled in [false, true] {
            going(plan(60.0));
            held(|| {
                if cancelled {
                    cancel();
                }
                assert!(dismiss() && own_fields::tried().is_none());
            });
            ended();
            assert!(take_last().is_none() && all_back());
        }
        // One that had ended by then is not lost.
        assert!(tried(Made::new(Script::default()), 28.0).0.is_ok());
        play(plan(28.0), [0.0, 12.0]);
        assert!(!dismiss() && take_last().is_some_and(|end| end.is_ok()));
    }

    #[test]
    fn nothing_goes_in_force_after_a_cancel() {
        if !alone("nothing_goes_in_force_after_a_cancel") {
            return;
        }
        let plan = plan(60.0);
        let mut made = Made::new(Script::default());
        let began = made.now;
        let mut run = Run { game: &mut made, plan: &plan, began, now: plan.start(), since: began, calm: Some(began), reset: None, critical: false, key: "F10" };
        STATE.store(RUNNING, Ordering::Release);
        assert_eq!(run.put(Setup { mode: 4, far: 3 }), Ok(()));
        assert_eq!((dlss::current_render_scale(), own_fields::tried()), (0.5, Some(0.5)));
        // The player's own is nothing tried, never its own figures.
        assert_eq!(run.put(Setup { mode: 2, far: 3 }), Ok(()));
        assert_eq!((f64::from(dlss::current_render_scale()) as f32, own_fields::tried()), (OWN_SCALE as f32, Some(0.5)));
        cancel();
        assert_eq!(run.put(Setup { mode: 4, far: 0 }), Err(Stop::Cancelled));
        STATE.store(IDLE, Ordering::Release);
        assert!(all_back());
    }

    #[test]
    fn a_frame_reset_stops_nothing_and_the_same_outside_one_does() {
        if !alone("a_frame_reset_stops_nothing_and_the_same_outside_one_does") {
            return;
        }
        // Frozen for five seconds, its memory past the last line for thirteen, and it even says that it loads.
        let (end, _) = tried(Made::new(Script { freeze: 5.0, full: 13.0, loads: true, ..Default::default() }), 28.0);
        let report = end.unwrap();
        assert_eq!(report.verdict.outcome, Outcome::Reached);
        assert!(report.trials.iter().all(|t| t.spoiled.is_none() && t.vram == Some(0.8)), "measured after it was over: {report:?}");
        for script in [Script { silent: Some([10.0, 30.0]), ..Default::default() }, Script { empty: Some([10.0, 15.0]), ..Default::default() }] {
            let (end, _) = tried(Made::new(script), 28.0);
            assert_eq!(end.unwrap_err(), Stop::Stuck);
            assert!(all_back());
        }
    }

    #[test]
    fn a_pause_another_window_and_a_change_not_taken_each_say_so() {
        if !alone("a_pause_another_window_and_a_change_not_taken_each_say_so") {
            return;
        }
        for (script, why, said) in [
            (Script { paused: Some(12.0), ..Default::default() }, Stop::Paused, "The game was paused or loading: your settings are back."),
            (Script { behind: Some(12.0), ..Default::default() }, Stop::Focus, "The game window lost the focus: your settings are back."),
            (Script { never_takes: true, ..Default::default() }, Stop::NotTaken, "The game did not take a change in time: your settings are back."),
        ] {
            let (end, cards) = tried(Made::new(script), 28.0);
            assert_eq!(end.unwrap_err(), why);
            assert!(cards.last().unwrap().ends_with(said), "{cards:?}");
            assert!(all_back(), "{why:?}");
        }
    }

    #[test]
    fn a_benchmark_and_a_run_refuse_each_other() {
        if !alone("a_benchmark_and_a_run_refuse_each_other") {
            return;
        }
        let folder = std::env::temp_dir().join(format!("suspect-autotune-{}", std::process::id()));
        STATE.store(RUNNING, Ordering::Release);
        assert!(!benchmark::start(PathBuf::from(&folder), "Beach".into(), Vec::new()));
        assert!(!start_with(plan(60.0), Made::new(Script::default())), "one at a time");
        STATE.store(IDLE, Ordering::Release);
        assert!(benchmark::start(PathBuf::from(&folder), "Beach".into(), Vec::new()));
        assert!(!start_with(plan(60.0), Made::new(Script::default())));
        benchmark::cancel();
        while benchmark::running() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!folder.exists() && all_back());
    }

    #[test]
    fn a_cap_is_the_lower_of_the_limit_and_the_screens() {
        use Holds::{Limit, Pacing, VSync};
        let cap = |fps, by| Some(Cap { fps, by });
        assert_eq!(cap_of((0, Limit), Some(144), 0, 1), None);
        assert_eq!(cap_of((1_000, Limit), None, 1, 1), None, "a thousand a second holds nothing");
        assert_eq!(cap_of((25_000, Limit), Some(144), 0, 1), cap(40.0, Limit));
        assert_eq!(cap_of((25_000, Limit), Some(60), 2, 1), cap(30.0, VSync));
        assert_eq!(cap_of((10_000, Limit), Some(144), 1, 2), cap(72.0, VSync), "half of what is shown is the title's");
        assert_eq!(cap_of((20_000, Pacing), Some(120), 0, 2), cap(50.0, Pacing));
        let hold = |target, fps| Plan { cap: cap(fps, VSync), ..plan(target) }.hold();
        assert_eq!(hold(60.0, 1e6 / 16_667.0), Some(60.0), "a limit of 60 allows 60");
        assert_eq!((hold(60.0, 59.0), hold(60.0, 50.0), hold(60.0, 144.0)), (Some(60.0), Some(50.0), Some(144.0)));
    }

    #[test]
    fn a_recording_counts_only_when_it_is_of_one_scene() {
        let setup = Setup { mode: 0, far: 0 };
        let recorded = |times: Vec<f32>, left_out| Recorded { times, presented_fps: None, dropped: 0, left_out, left_out_seconds: 0.0, stalls: 0 };
        let now = Instant::now();
        let second = |draws: f64, making| Moment {
            at: now,
            second: metrics::Second { ms: 20.0, draws, ..Default::default() },
            vram: Some((6, 8)),
            making,
            zone: Zone::Normal,
        };
        let steady = vec![second(3000.0, 0); 10];
        let of = |times: Vec<f32>, left_out, during: &[Moment], slow| trial_of(setup, &recorded(times, left_out), during, (12.0, 14.0), slow);
        // A hitch is not of the setup, and the 95th percentile is of all of them.
        let mut times = vec![20.0; 480];
        times[100] = 300.0;
        let good = of(times.clone(), 0, &steady, false);
        assert_eq!((good.ms, good.p95, good.draws, good.vram, good.spoiled), (20.0, 20.0, 3000.0, Some(0.75), None));
        assert_eq!((good.at, good.took), (12.0, 14.0));
        let mut busy = steady.clone();
        busy[7].making = 3;
        assert_eq!(of(times.clone(), 0, &busy, false).spoiled, Some(Unsure::ShadersMade));
        let moved: Vec<Moment> = (0..10).map(|i| second(if i < 5 { 3000.0 } else { 3600.0 }, 0)).collect();
        assert_eq!(of(times.clone(), 0, &moved, false).spoiled, Some(Unsure::SceneMoved));
        for trial in [of(times.clone(), 2, &steady, false), of(times, 0, &steady, true), of(vec![140.0; 70], 0, &steady, false), of(vec![], 0, &[], false)] {
            assert_eq!(trial.spoiled, Some(Unsure::TooFewFrames));
        }
    }

    #[test]
    fn it_has_settled_when_two_stretches_agree_and_the_memory_is_calm() {
        let began = Instant::now();
        let at = |i: u64, ms: f64| Moment {
            at: began + Duration::from_secs(i),
            second: metrics::Second { ms, draws: 3000.0, ..Default::default() },
            vram: None,
            making: 0,
            zone: Zone::Normal,
        };
        let level: Vec<Moment> = (1..=8).map(|i| at(i, 30.0 + (i % 2) as f64)).collect();
        assert!(settled(&level, began, false));
        assert!(!settled(&level, began + Duration::from_secs(3), false), "too few after the change");
        let falling: Vec<Moment> = (1..=8).map(|i| at(i, 50.0 - 3.0 * i as f64)).collect();
        assert!(!settled(&falling, began, false));
        let mut full = level.clone();
        full[7].zone = Zone::Critical;
        assert!(!settled(&full, began, false) && settled(&full, began, true), "a card that was full before stays so");
        let mut making = level;
        making[7].making = 1;
        assert!(!settled(&making, began, false));
    }

    #[test]
    fn a_setup_is_named_by_what_is_tried() {
        if !alone("a_setup_is_named_by_what_is_tried") {
            return;
        }
        let low = Setup { mode: 4, far: 3 };
        let both = plan(60.0);
        assert_eq!((both.name(low).as_str(), both.short(low).as_str()), ("Performance, distance 50%", "Performance \u{00B7} 50%"));
        let mode = Plan { fars: vec![0.8], far: 0, ..plan(60.0) };
        assert_eq!((mode.name(Setup { mode: 4, far: 0 }), mode.short(Setup { mode: 1, far: 0 })), ("Performance".into(), "Ultra quality".into()));
        let far = Plan { modes: vec![(1.0, String::new())], mode: 0, ..plan(60.0) };
        let low = Setup { mode: 0, far: 2 };
        assert_eq!((far.name(low).as_str(), far.short(low).as_str()), ("distance 60%", "distance 60%"));
    }
}
