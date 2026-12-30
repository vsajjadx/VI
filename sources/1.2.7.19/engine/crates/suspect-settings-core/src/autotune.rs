//! VIctory's automatic adjustment: which settings to try next and what the trials say. Pure: no clock, no game and no
//! file. The caller puts a setup in force, waits for it to settle, records, and hands every trial back; [`next`] says
//! what to try now, or the answer.
//!
//! Every run that tried something else ends on the player's own settings, measured again: that is the way back and the
//! check that the scene did not change, in one frame reset. Only a setup that was measured is ever proposed.

/// A place on the two ladders; 0 is the best picture of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The upscaler's mode.
    pub mode: usize,
    /// The draw distance.
    pub far: usize,
}

/// A step of a ladder: the work it leaves (share of the pixels, or of the distance) and what the picture loses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rung {
    pub work: f64,
    pub loss: u32,
}

/// The upscaler's modes tried, by their render scale; the player's own is put among them.
pub const MODES: [f64; 5] = [1.0, 0.77, 2.0 / 3.0, 0.58, 0.5];
/// The draw distances tried: choices of `draw_scale`. Under 50% the objects' distance does not go down any more.
pub const FARS: [f64; 4] = [1.0, 0.8, 0.6, 0.5];

/// The ladder of `steps` with the player's `own` in it, and the place of the player's.
pub fn ladder(steps: &[f64], own: f64) -> (Vec<f64>, usize) {
    let same = |a: f64| (a - own).abs() < 0.005;
    let mut all: Vec<f64> = steps.iter().copied().filter(|&s| !same(s)).collect();
    all.push(own);
    all.sort_by(|a, b| b.total_cmp(a));
    let at = all.iter().position(|&s| s == own).unwrap_or(0);
    (all, at)
}

/// What the picture loses at a render scale, and at a draw distance: judged, not measured, and only used to put one
/// before the other.
pub fn mode_rung(scale: f64) -> Rung {
    let loss = [(0.99, 0), (0.76, 1), (0.69, 2), (0.66, 3), (0.57, 5), (0.49, 8)].iter().find(|s| scale >= s.0).map_or(13, |s| s.1);
    Rung { work: scale * scale, loss }
}

pub fn far_rung(share: f64) -> Rung {
    let loss = [(0.99, 0), (0.89, 1), (0.79, 2), (0.69, 3), (0.59, 4), (0.49, 6), (0.39, 7), (0.29, 9)].iter().find(|s| share >= s.0).map_or(11, |s| s.1);
    Rung { work: share, loss }
}

/// Why a trial does not count, or the run ends without an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsure {
    ShadersMade,
    SceneMoved,
    TooFewFrames,
    NoTime,
    /// Ray Reconstruction failed with this setup, and Super Resolution drew it in its place.
    FellBack,
}

/// One trial, read from the title's own frames (never a generated one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trial {
    pub setup: Setup,
    /// Its middle, seconds from the start of the run, and all it took with its settling.
    pub at: f64,
    pub took: f64,
    /// The mean frame time without the frames over three times the middle one, and the 95th percentile.
    pub ms: f64,
    pub p95: f64,
    pub draws: f64,
    /// The card's memory in use over its budget.
    pub vram: Option<f64>,
    pub spoiled: Option<Unsure>,
}

#[derive(Clone, Debug)]
pub struct Ask {
    /// The title's own frames a second.
    pub target: f64,
    pub start: Setup,
    /// One rung alone where a ladder cannot be tried.
    pub modes: Vec<Rung>,
    pub fars: Vec<Rung>,
    /// The rate the game is held to now, if it is.
    pub cap: Option<f64>,
    /// Seconds.
    pub budget: f64,
}

/// What holds the rate down, by what each change did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Card,
    Processor,
    Both,
    /// Nothing tried moved it.
    Neither,
    /// Not both ladders were tried.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The player's settings hold the target and nothing better does.
    Already,
    /// A better picture holds it too.
    Better,
    Reached,
    /// It is reached on average, with nothing to spare; the player's own settings are left alone then.
    Barely,
    /// It is there on average, with room, but too many frames take far longer; the same then.
    Uneven,
    /// Out of reach: the best picture among the fastest.
    Closest,
    /// Out of reach, and nothing tried gains enough.
    NothingHelps,
    CapUnderTarget,
    DontKnow(Unsure),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub outcome: Outcome,
    /// The player's own where nothing is proposed.
    pub pick: Setup,
    pub limit: Limit,
    pub fps_start: Option<f64>,
    pub fps_pick: Option<f64>,
    /// The fastest of all that was tried.
    pub fps_most: Option<f64>,
    pub memory_tight: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Try(Setup),
    Done(Verdict),
}

/// Under this share a difference is none: two 10 s means of the same settings differ by more in under 1 of 100.
pub const SAME: f64 = 0.04;
/// Two measures of the player's settings further apart than this: the scene changed.
pub const MOVED: f64 = 0.06;
/// The same for the draws a frame, within a trial too: the idle camera moves them by far more.
pub const DRAWS: f64 = 0.10;
/// Over the target by this much before it counts as held.
pub const MARGIN: f64 = 0.05;
/// Out of reach, the picture is only given for this much.
pub const WORTH: f64 = 0.10;
/// One frame in 20 may take this many times the target's frame time.
pub const SLOW: f64 = 1.30;
/// The card's memory is tight from here on: nothing that needs more is tried.
pub const TIGHT: f64 = 0.90;
/// At the cap the speed left over is not seen.
pub const AT_CAP: f64 = 0.97;
/// Trials between the corners, and steps up from a held target: each may be a frame reset.
pub const BETWEEN: usize = 2;
pub const UPS: usize = 3;
/// Seconds recorded, and the whole run at most.
pub const RECORD: f64 = 10.0;
pub const BUDGET: f64 = 180.0;

/// Seconds a setup is expected to take to settle: for the plan alone, the caller looks at the game.
pub fn settle(from: Option<Setup>, to: Setup) -> f64 {
    match from {
        Some(from) if from.mode != to.mode => 12.0,
        Some(from) if from.far != to.far => 5.0,
        _ => 3.0,
    }
}

fn fps(ms: f64) -> f64 {
    1000.0 / ms
}

/// How many times faster `now` is than `was`, as a logarithm: near the share for small ones.
fn gain(was: f64, now: f64) -> f64 {
    (was / now).ln()
}

impl Ask {
    fn loss(&self, s: Setup) -> u32 {
        self.modes[s.mode].loss + self.fars[s.far].loss
    }

    fn goal(&self) -> f64 {
        self.cap.map_or(f64::MAX, |cap| 0.98 * cap).min(self.target * (1.0 + MARGIN))
    }

    fn holds(&self, t: &Trial) -> bool {
        fps(t.ms) >= self.goal() && t.p95 <= SLOW * 1000.0 / self.target
    }

    /// What a setup is that reaches the target on average and does not hold it.
    fn short(&self, t: &Trial) -> Outcome {
        if fps(t.ms) >= self.goal() { Outcome::Uneven } else { Outcome::Barely }
    }

    fn lowest(&self) -> Setup {
        Setup { mode: self.modes.len() - 1, far: self.fars.len() - 1 }
    }

    /// The player's mode with the lowest distance, and the lowest mode with the player's distance.
    fn corners(&self) -> [Setup; 2] {
        let low = self.lowest();
        [Setup { far: low.far, ..self.start }, Setup { mode: low.mode, ..self.start }]
    }

    /// The setups from the player's down on both ladders, the best picture first.
    fn below(&self, modes: bool, fars: bool) -> Vec<Setup> {
        let low = self.lowest();
        let mut all: Vec<Setup> = (self.start.mode..=if modes { low.mode } else { self.start.mode })
            .flat_map(|mode| (self.start.far..=if fars { low.far } else { self.start.far }).map(move |far| Setup { mode, far }))
            .collect();
        all.sort_by_key(|&s| self.loss(s));
        all
    }
}

/// The trials with those of another scene marked. At the player's own distance a mode changes the pixels and not what is
/// drawn: with far more or fewer draws than the first one had, the camera looked at something else, also where it was
/// back for the last. (At another distance nothing tells; the player's own setup is compared in the [`answer`].)
pub fn checked(ask: &Ask, trials: &[Trial]) -> Vec<Trial> {
    let first = trials.iter().find(|t| t.setup == ask.start && t.spoiled.is_none()).map(|t| t.draws);
    let elsewhere = |t: &Trial| t.setup != ask.start && t.setup.far == ask.start.far && first.is_some_and(|was| gain(was, t.draws).abs() > DRAWS);
    trials.iter().map(|t| if elsewhere(t) { Trial { spoiled: t.spoiled.or(Some(Unsure::SceneMoved)), ..*t } } else { *t }).collect()
}

/// What to do after `trials`, in the order they were made.
pub fn next(ask: &Ask, trials: &[Trial]) -> Step {
    let all = checked(ask, trials);
    let spent: f64 = all.iter().map(|t| t.took).sum();
    let last = all.last().map(|t| t.setup);
    // With the way back, which is a trial too.
    let fits = |s: Setup| spent + settle(last, s) + RECORD + settle(Some(s), ask.start) + RECORD <= ask.budget;
    let good: Vec<&Trial> = all.iter().filter(|t| t.spoiled.is_none()).collect();
    let mut starts = good.iter().filter(|t| t.setup == ask.start);
    let (first, again) = (starts.next().copied(), starts.next().copied());
    let give_up = |outcome| {
        let now = first.map(|t| fps(t.ms));
        let tight = first.and_then(|t| t.vram).is_some_and(|v| v >= TIGHT);
        Step::Done(Verdict { outcome, pick: ask.start, limit: Limit::Unknown, fps_start: now, fps_pick: now, fps_most: now, memory_tight: tight })
    };
    if ask.cap.is_some_and(|cap| cap < ask.target) {
        return give_up(Outcome::CapUnderTarget);
    }
    // A better picture Ray Reconstruction has no room for is one that does not hold the target, however often it is tried.
    let no_room = |t: &Trial| t.spoiled == Some(Unsure::FellBack) && t.setup != ask.start && first.is_some_and(|a| ask.holds(a));
    // Any other spoiled trial is made again: once in a row, and twice in all.
    if let Some(why) = all.last().filter(|t| !no_room(t)).and_then(|t| t.spoiled) {
        let twice = all.len() >= 2 && all[all.len() - 2].spoiled.is_some();
        let bad = all.iter().filter(|t| t.spoiled.is_some()).count();
        let again = all[all.len() - 1].setup;
        return if twice || bad > 2 || !fits(again) { give_up(Outcome::DontKnow(why)) } else { Step::Try(again) };
    }
    let Some(a) = first else { return Step::Try(ask.start) };
    if let Some(z) = again {
        return Step::Done(answer(ask, &good, a, z));
    }
    // It is there on average: no picture is given for the margin.
    if !ask.holds(a) && fps(a.ms) >= ask.target {
        return give_up(ask.short(a));
    }
    let wanted = if ask.holds(a) { up(ask, &good, a).filter(|&s| all.iter().all(|t| t.setup != s)) } else { down(ask, &good, a) };
    // Nothing else was tried: there is nothing to check.
    let alone = all.iter().all(|t| t.setup == ask.start);
    match wanted {
        Some(s) if fits(s) => Step::Try(s),
        Some(_) if alone => give_up(Outcome::DontKnow(Unsure::NoTime)),
        None if alone => give_up(if ask.holds(a) { Outcome::Already } else { Outcome::NothingHelps }),
        _ => Step::Try(ask.start),
    }
}

fn seen<'a>(run: &[&'a Trial], s: Setup) -> Option<&'a Trial> {
    run.iter().rev().find(|t| t.setup == s).copied()
}

/// The target is held: one step of better picture at a time, the distance first (it needs no frame reset).
fn up(ask: &Ask, run: &[&Trial], a: &Trial) -> Option<Setup> {
    let best = run.iter().filter(|t| ask.holds(t)).min_by_key(|t| ask.loss(t.setup))?;
    let tight = run.iter().rev().find_map(|t| t.vram).is_some_and(|v| v >= TIGHT);
    if tight || run.len() > UPS || ask.cap.is_some_and(|cap| fps(a.ms) >= AT_CAP * cap) {
        return None;
    }
    let s = best.setup;
    let up = [(s.far > 0).then(|| Setup { far: s.far - 1, ..s }), (s.mode > 0).then(|| Setup { mode: s.mode - 1, ..s })];
    // (A distance over the title's own is no better picture by the losses.)
    up.into_iter().flatten().find(|&to| ask.loss(to) < ask.loss(s) && seen(run, to).is_none())
}

/// The target is not held: each ladder at its lowest, both together if neither was enough (a processor and a card close
/// to each other hide one another), then what these say is the best picture that holds it, and one better than that.
fn down(ask: &Ask, run: &[&Trial], a: &Trial) -> Option<Setup> {
    let corners = ask.corners();
    let low = ask.lowest();
    let unseen = |s: Setup| s != ask.start && seen(run, s).is_none();
    if let Some(corner) = corners.into_iter().find(|&s| unseen(s)) {
        return Some(corner);
    }
    if unseen(low) && !corners.iter().any(|&s| seen(run, s).is_some_and(|t| ask.holds(t))) {
        return Some(low);
    }
    let between = run.iter().filter(|t| t.setup != ask.start && t.setup != low && !corners.contains(&t.setup));
    if between.clone().count() >= BETWEEN {
        return None;
    }
    let of = |s: Setup| seen(run, s).map_or(0.0, |t| gain(a.ms, t.ms));
    let [gf, gm] = corners.map(of);
    let gb = seen(run, low).map_or(gf + gm, |t| gain(a.ms, t.ms)).max(gf).max(gm);
    // Between the corners the time goes with the pixels and with the distance.
    let part = |rungs: &[Rung], from: usize, at: usize| {
        let (top, end) = (rungs[from].work, rungs[rungs.len() - 1].work);
        if top - end <= 0.0 { 0.0 } else { (top - rungs[at].work) / (top - end) }
    };
    let guess = |s: Setup| {
        let (x, y) = (part(&ask.modes, ask.start.mode, s.mode), part(&ask.fars, ask.start.far, s.far));
        a.ms * (-(gm * x * (1.0 - y) + gf * y * (1.0 - x) + gb * x * y)).exp()
    };
    // One that was slower than guessed corrects the others.
    let off = between.map(|t| (t.ms / guess(t.setup)).ln()).fold(0.0, f64::max).exp();
    let time = |s: Setup| seen(run, s).map_or_else(|| guess(s) * off, |t| t.ms);
    let ways = ask.below(gm >= SAME || gb - gf >= SAME, gf >= SAME || gb - gm >= SAME);
    let will = |s: Setup| seen(run, s).map_or_else(|| fps(time(s)) >= ask.goal(), |t| ask.holds(t));
    if let Some(&s) = ways.iter().find(|&&s| will(s)) {
        if unseen(s) {
            return Some(s);
        }
        // It was measured and holds it. A cap or the processor hides how fast a low corner really is, and all between
        // looks slower than it is by that: the middle one of the better pictures that no trial speaks against.
        let fails = |s: Setup| run.iter().any(|t| !ask.holds(t) && t.setup.mode >= s.mode && t.setup.far >= s.far);
        let better: Vec<Setup> = ways.into_iter().filter(|&o| o.mode <= s.mode && o.far <= s.far && unseen(o) && !fails(o)).collect();
        return better.get(better.len() / 2).copied();
    }
    let fastest = ways.iter().map(|&s| time(s)).fold(f64::MAX, f64::min);
    if gain(a.ms, fastest) < WORTH {
        return None;
    }
    ways.into_iter().find(|&s| gain(time(s), fastest) < SAME && gain(a.ms, time(s)) >= WORTH).filter(|&s| unseen(s))
}

/// The answer, between the two measures of the player's settings: `a` before the others and `z` after them.
fn answer(ask: &Ask, run: &[&Trial], a: &Trial, z: &Trial) -> Verdict {
    let apart = gain(a.ms, z.ms).abs();
    let middle = (a.ms * z.ms).sqrt();
    let tight = [a, z].iter().any(|t| t.vram.is_some_and(|v| v >= TIGHT));
    let fastest = run.iter().map(|t| t.ms).fold(middle, f64::min);
    let say = |outcome, pick, limit, ms: f64| Verdict {
        outcome,
        pick,
        limit,
        fps_start: Some(fps(middle)),
        fps_pick: Some(fps(ms)),
        fps_most: Some(fps(fastest)),
        memory_tight: tight,
    };
    let stay = |outcome, limit| say(outcome, ask.start, limit, middle);
    if apart > MOVED || gain(a.draws, z.draws).abs() > DRAWS {
        return stay(Outcome::DontKnow(Unsure::SceneMoved), Limit::Unknown);
    }
    let others = || run.iter().copied().filter(|t| t.setup != ask.start);
    if ask.holds(a) {
        let better = others().filter(|t| ask.holds(t) && ask.loss(t.setup) < ask.loss(ask.start)).min_by_key(|t| ask.loss(t.setup));
        return better.map_or_else(|| stay(Outcome::Already, Limit::Unknown), |t| say(Outcome::Better, t.setup, Limit::Unknown, t.ms));
    }
    // What the player's settings took at that moment, between their two measures.
    let gained = |t: &Trial| {
        let k = ((t.at - a.at) / (z.at - a.at)).clamp(0.0, 1.0);
        a.ms.ln() * (1.0 - k) + z.ms.ln() * k - t.ms.ln()
    };
    let same = SAME.max(1.5 * apart);
    let corners = ask.corners();
    let of = |s: Setup| seen(run, s).filter(|_| s != ask.start).map(&gained);
    let [gf, gm] = corners.map(|s| of(s).unwrap_or(0.0));
    let gb = of(ask.lowest()).unwrap_or(0.0).max(gf).max(gm);
    // A ladder that gained nothing, alone or over the other, is left as the player has it, and is not what limits.
    let (modes, fars) = (gm >= same || gb - gf >= same, gf >= same || gb - gm >= same);
    let limit = if ask.modes.len() - 1 == ask.start.mode || ask.fars.len() - 1 == ask.start.far {
        Limit::Unknown
    } else {
        match (modes, fars) {
            (true, false) => Limit::Card,
            (false, true) => Limit::Processor,
            (false, false) if gb < same => Limit::Neither,
            _ => Limit::Both,
        }
    };
    let ways = ask.below(modes, fars);
    let gains: Vec<&Trial> = ways.iter().filter(|&&s| s != ask.start).filter_map(|&s| seen(run, s)).filter(|t| gained(t) >= same).collect();
    if fps(middle) >= ask.target {
        return stay(Outcome::Barely, limit);
    }
    if let Some(t) = gains.iter().find(|t| ask.holds(t)) {
        return say(Outcome::Reached, t.setup, limit, t.ms);
    }
    if let Some(t) = gains.iter().find(|t| fps(t.ms) >= ask.target) {
        return say(ask.short(t), t.setup, limit, t.ms);
    }
    let most = gains.iter().map(|t| gained(t)).fold(0.0, f64::max);
    let worth = gains.iter().find(|t| gained(t) >= same.max(WORTH) && most - gained(t) < SAME);
    worth.map_or_else(|| stay(Outcome::NothingHelps, limit), |t| say(Outcome::Closest, t.setup, limit, t.ms))
}

// ---- Simulated PCs -------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct Dice(u64);

    impl Dice {
        fn one(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn bell(&mut self) -> f64 {
            (0..12).map(|_| self.one()).sum::<f64>() - 6.0
        }
    }

    #[derive(Clone)]
    struct Pc {
        /// The title's own time at full distance, and the part of it that goes with the distance.
        cpu: f64,
        cpu_far: f64,
        /// The card's time without pixels, the time for all the screen's pixels, and what the frame adds after it.
        card: f64,
        pixels: f64,
        serial: f64,
        /// Of a 10 s mean, one trial to the next, and the drift over 100 s.
        noise: f64,
        drift: f64,
        /// From this second the title's idle camera cuts from place to place.
        idle_from: f64,
        cap: Option<f64>,
        vram: Option<f64>,
    }

    /// Native, ultra quality, quality, balanced, performance; 100, 80, 60, 50%.
    fn ladders() -> (Vec<Rung>, Vec<Rung>) {
        (MODES.map(mode_rung).into(), FARS.map(far_rung).into())
    }

    impl Pc {
        /// Fitted by hand to what the owner's logs show (RTX 3070, Ryzen 5 5600X): no prediction.
        fn owner() -> Pc {
            Pc { cpu: 31.0, cpu_far: 7.0, card: 21.4, pixels: 9.9, serial: 1.5, noise: 0.012, drift: 0.01, idle_from: 1e9, cap: None, vram: Some(0.88) }
        }

        fn ms(&self, ask: &Ask, s: Setup) -> f64 {
            let cpu = self.cpu - self.cpu_far * (1.0 - ask.fars[s.far].work);
            let card = self.card + self.pixels * ask.modes[s.mode].work + self.serial;
            // Two that take turns waiting for each other: the longer one, a little over it when they are close.
            (cpu.powi(10) + card.powi(10)).powf(0.1)
        }

        /// The whole run on this PC: the verdict and its trials.
        fn tune(&self, ask: &Ask, seed: u64) -> (Verdict, Vec<Trial>) {
            let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let (mut all, mut t, mut was): (Vec<Trial>, f64, f64) = (vec![], 0.0, 0.0);
            loop {
                let s = match next(ask, &all) {
                    Step::Done(v) => return (v, all),
                    Step::Try(s) => s,
                };
                assert!(all.len() < 16, "never ends");
                let last = all.last().map(|x| x.setup);
                let reset = last.is_some_and(|l| l.mode != s.mode);
                let wait = settle(last, s) + if reset { 8.0 * dice.one() } else { 0.0 };
                let at = t + wait + RECORD / 2.0;
                t += wait + RECORD;
                was = 0.34 * was + self.noise * dice.bell();
                let mut ms = self.ms(ask, s) * (was + self.drift * at / 100.0).exp();
                let mut draws = 4400.0 * (1.0 + 0.02 * dice.bell());
                let mut spoiled = None;
                if t > self.idle_from {
                    let busy = dice.one();
                    draws = 3300.0 + 8000.0 * busy;
                    ms *= 0.88 + 0.4 * busy;
                    // The draws move within the recording two times in three.
                    spoiled = (dice.one() < 0.66).then_some(Unsure::SceneMoved);
                }
                if let Some(cap) = self.cap {
                    ms = ms.max(1000.0 / cap);
                }
                all.push(Trial { setup: s, at, took: wait + RECORD, ms, p95: ms * 1.13, draws, vram: self.vram, spoiled });
            }
        }
    }

    fn ask(target: f64, mode: usize) -> Ask {
        let (modes, fars) = ladders();
        Ask { target, start: Setup { mode, far: 0 }, modes, fars, cap: None, budget: BUDGET }
    }

    type Run = (Verdict, Vec<Trial>);

    /// Many throws of the dice, their shares printed, with what every run must keep to.
    fn many(name: &str, pc: &Pc, ask: &Ask) -> Vec<Run> {
        let runs: Vec<Run> = (1..=4000).map(|seed| pc.tune(ask, seed)).collect();
        let took = |r: &Run| r.1.iter().map(|t| t.took).sum::<f64>();
        let resets = |r: &Run| r.1.windows(2).filter(|w| w[0].setup.mode != w[1].setup.mode).count() as f64;
        let n = runs.len() as f64;
        let mean = |of: &dyn Fn(&Run) -> f64| runs.iter().map(of).sum::<f64>() / n;
        let most = |of: &dyn Fn(&Run) -> f64| runs.iter().map(of).fold(0.0, f64::max);
        let mut ways: Vec<(String, usize)> = vec![];
        for (v, _) in &runs {
            let k = format!("{:?} {}/{} {:?}", v.outcome, v.pick.mode, v.pick.far, v.limit);
            match ways.iter_mut().find(|w| w.0 == k) {
                Some(w) => w.1 += 1,
                None => ways.push((k, 1)),
            }
        }
        ways.sort_by_key(|w| std::cmp::Reverse(w.1));
        println!(
            "\n{name}: truly {:.1} FPS; {:.1} trials, {:.0} s (at most {:.0}), {:.1} frame resets (at most {:.0})",
            1000.0 / pc.ms(ask, ask.start),
            mean(&|r| r.1.len() as f64),
            mean(&took),
            most(&took),
            mean(&resets),
            most(&resets),
        );
        for (k, m) in ways.iter().take(6) {
            println!("   {:5.1}%  {k}", 100.0 * *m as f64 / n);
        }
        for (v, all) in &runs {
            assert!(all.iter().any(|t| t.setup == v.pick && t.spoiled.is_none()) || v.pick == ask.start, "only what was measured");
            let measured = !matches!(v.outcome, Outcome::DontKnow(_)) && all.len() > 1;
            assert!(!measured || all.last().unwrap().setup == ask.start, "it ends on the player's settings");
            // One late frame reset at the end is all that can go past it.
            assert!(all.iter().map(|t| t.took).sum::<f64>() <= BUDGET + 8.0);
        }
        runs
    }

    fn share(runs: &[Run], f: impl Fn(&Verdict) -> bool) -> f64 {
        runs.iter().filter(|r| f(&r.0)).count() as f64 / runs.len() as f64
    }

    const NATIVE: usize = 0;
    const QUALITY: usize = 2;
    const PERFORMANCE: usize = 4;

    /// The processor holds it and nothing lightens it.
    fn stuck() -> Pc {
        Pc { cpu: 40.0, cpu_far: 0.0, card: 9.0, pixels: 5.0, ..Pc::owner() }
    }

    #[test]
    fn a_card_limit_lowers_the_resolution_alone() {
        let pc = Pc { cpu: 14.0, cpu_far: 3.0, card: 8.0, pixels: 24.0, ..Pc::owner() };
        let ask = ask(45.0, NATIVE);
        let v = many("card limit from native, target 45", &pc, &ask);
        assert!(share(&v, |x| x.outcome == Outcome::Reached) > 0.95);
        assert!(share(&v, |x| x.pick.far != 0) < 0.02);
        assert!(share(&v, |x| x.limit == Limit::Card) > 0.95);
        assert!(share(&v, |x| x.outcome == Outcome::Reached && 1000.0 / pc.ms(&ask, x.pick) < 45.0) < 0.01, "it is held");
    }

    #[test]
    fn a_processor_limit_never_costs_resolution() {
        let pc = Pc { cpu: 42.0, cpu_far: 18.0, card: 9.0, pixels: 5.0, ..Pc::owner() };
        let v = many("processor limit, target 28", &pc, &ask(28.0, QUALITY));
        assert!(share(&v, |x| x.pick.mode != QUALITY) < 0.01);
        assert!(share(&v, |x| x.limit == Limit::Processor) > 0.95);
        assert!(share(&v, |x| x.outcome == Outcome::Reached) > 0.95);
    }

    #[test]
    fn nothing_helps_and_the_settings_stay() {
        let v = many("nothing helps, target 60", &stuck(), &ask(60.0, QUALITY));
        assert!(share(&v, |x| x.outcome == Outcome::NothingHelps && x.limit == Limit::Neither) > 0.9);
        assert!(share(&v, |x| x.pick != ask(60.0, QUALITY).start) < 0.01);
    }

    #[test]
    fn a_target_out_of_reach_is_said() {
        let ask60 = ask(60.0, QUALITY);
        let v = many("the owner's PC, target 60", &Pc::owner(), &ask60);
        assert!(share(&v, |x| !matches!(x.outcome, Outcome::Closest | Outcome::NothingHelps | Outcome::DontKnow(_))) == 0.0);
        let hard = Pc { cpu: 16.0, cpu_far: 4.0, card: 15.0, pixels: 24.0, ..Pc::owner() };
        let v = many("a weak card, target 90", &hard, &ask(90.0, NATIVE));
        assert!(share(&v, |x| x.outcome == Outcome::Closest && x.fps_pick > x.fps_start) > 0.95);
        many("the owner's PC from native, target 30", &Pc::owner(), &ask(30.0, NATIVE));
    }

    #[test]
    fn no_picture_is_given_for_a_target_that_is_there_already() {
        let v = many("the owner's PC, target 30", &Pc::owner(), &ask(30.0, QUALITY));
        assert!(share(&v, |x| ladders().0[x.pick.mode].loss + ladders().1[x.pick.far].loss > ladders().0[QUALITY].loss) < 0.02);
    }

    #[test]
    fn room_to_spare_goes_to_the_picture() {
        let pc = Pc { cpu: 12.0, card: 6.0, pixels: 9.0, vram: Some(0.6), ..Pc::owner() };
        let ask = ask(60.0, PERFORMANCE);
        let v = many("a fast PC at performance, target 60", &pc, &ask);
        assert!(share(&v, |x| x.outcome == Outcome::Better) > 0.95);
        assert!(share(&v, |x| 1000.0 / pc.ms(&ask, x.pick) < 60.0) < 0.01);
    }

    #[test]
    fn a_full_memory_raises_nothing_and_says_so() {
        let pc = Pc { cpu: 12.0, card: 6.0, pixels: 9.0, vram: Some(0.96), ..Pc::owner() };
        let v = many("the same, its memory full", &pc, &ask(60.0, PERFORMANCE));
        assert!(share(&v, |x| x.outcome == Outcome::Already && x.memory_tight) == 1.0);
        assert!(v.iter().all(|r| r.1.len() == 1), "not even tried");
    }

    #[test]
    fn a_wrong_drop_is_rare_even_when_noisy() {
        // 1.2% is what this title does standing still; 4.5% is far worse than any recording of it.
        for (noise, most) in [(0.012, 0.001), (0.02, 0.005), (0.03, 0.02), (0.045, 0.05)] {
            let v = many(&format!("nothing helps, noise {:.1}%", 100.0 * noise), &Pc { noise, ..stuck() }, &ask(60.0, QUALITY));
            assert!(share(&v, |x| x.pick.mode != QUALITY || x.pick.far != 0) <= most);
        }
    }

    #[test]
    fn a_scene_that_drifts_is_not_a_gain() {
        for drift in [-0.10, 0.10] {
            let v = many(&format!("nothing helps, drift {:.0}% in 100 s", 100.0 * drift), &Pc { drift, ..stuck() }, &ask(60.0, QUALITY));
            assert!(share(&v, |x| x.pick.mode != QUALITY || x.pick.far != 0) < 0.03);
        }
    }

    #[test]
    fn the_idle_camera_is_not_taken_for_a_setting() {
        for from in [20.0, 35.0, 60.0, 90.0] {
            let v = many(&format!("idle camera from second {from:.0}, nothing helps"), &Pc { idle_from: from, ..stuck() }, &ask(60.0, QUALITY));
            assert!(share(&v, |x| x.pick.mode != QUALITY || x.pick.far != 0) < 0.03);
        }
    }

    #[test]
    fn a_cap_says_so_and_can_be_held() {
        let pc = Pc { cap: Some(30.0), cpu: 14.0, card: 6.0, ..Pc::owner() };
        assert!(matches!(next(&Ask { cap: Some(30.0), ..ask(60.0, QUALITY) }, &[]), Step::Done(v) if v.outcome == Outcome::CapUnderTarget), "before any trial");
        for (cap, target) in [(60.0, 55.0), (60.0, 60.0)] {
            let pc = Pc { cap: Some(cap), pixels: 6.0, cpu: 12.0, card: 5.0, ..pc.clone() };
            let v = many(&format!("a cap of {cap:.0}, target {target:.0}"), &pc, &Ask { cap: Some(cap), ..ask(target, QUALITY) });
            assert!(share(&v, |x| x.outcome == Outcome::Already) == 1.0);
        }
    }

    #[test]
    fn a_ladder_that_cannot_be_tried_is_left_alone() {
        let (modes, fars) = ladders();
        // No upscaler: the distance alone, and no frame reset at all.
        let far_only = Ask { modes: vec![modes[0]], ..ask(28.0, NATIVE) };
        let v = many("processor limit, no upscaler, target 28", &Pc { cpu: 42.0, cpu_far: 18.0, card: 9.0, pixels: 5.0, ..Pc::owner() }, &far_only);
        assert!(share(&v, |x| x.outcome == Outcome::Reached && x.limit == Limit::Unknown) > 0.95);
        assert!(v.iter().all(|r| r.1.iter().all(|t| t.setup.mode == 0)));
        // The distance fixed by the launcher: the mode alone.
        let mode_only = Ask { fars: vec![fars[0]], ..ask(45.0, NATIVE) };
        let v = many("card limit, the distance fixed, target 45", &Pc { cpu: 14.0, card: 8.0, pixels: 24.0, ..Pc::owner() }, &mode_only);
        assert!(share(&v, |x| x.outcome == Outcome::Reached) > 0.95);
        let neither = Ask { modes: vec![modes[0]], fars: vec![fars[0]], ..ask(60.0, NATIVE) };
        assert!(many("nothing to try", &stuck(), &neither).iter().all(|r| r.1.len() == 1 && r.0.outcome == Outcome::NothingHelps));
    }

    #[test]
    fn it_ends_within_the_time() {
        for noise in [0.005, 0.02, 0.05] {
            for target in [30.0, 45.0, 60.0] {
                many(&format!("noise {:.1}%, target {target:.0}", 100.0 * noise), &Pc { noise, ..Pc::owner() }, &ask(target, NATIVE));
            }
        }
    }

    #[test]
    fn spoiled_twice_is_not_known() {
        let start = ask(60.0, QUALITY).start;
        let bad = |at| Trial { setup: start, at, took: 12.0, ms: 33.0, p95: 38.0, draws: 4400.0, vram: None, spoiled: Some(Unsure::ShadersMade) };
        assert_eq!(next(&ask(60.0, QUALITY), &[bad(7.0)]), Step::Try(start));
        assert!(matches!(next(&ask(60.0, QUALITY), &[bad(7.0), bad(19.0)]), Step::Done(v) if v.outcome == Outcome::DontKnow(Unsure::ShadersMade)));
    }

    #[test]
    fn the_players_own_step_is_on_the_ladder() {
        assert_eq!(ladder(&MODES, 2.0 / 3.0), (MODES.into(), 2));
        assert_eq!(ladder(&MODES, 0.70), (vec![1.0, 0.77, 0.70, 2.0 / 3.0, 0.58, 0.5], 2));
        assert_eq!(ladder(&MODES, 1.0 / 3.0).1, 5, "ultra performance only where it is the player's");
        assert_eq!(ladder(&FARS, 1.5), (vec![1.5, 1.0, 0.8, 0.6, 0.5], 0));
        assert_eq!(ladder(&FARS, 0.4), (vec![1.0, 0.8, 0.6, 0.5, 0.4], 4));
        for rungs in [MODES.map(mode_rung).to_vec(), [1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2].map(far_rung).to_vec()] {
            assert!(rungs.windows(2).all(|w| w[0].work > w[1].work && w[0].loss < w[1].loss), "{rungs:?}");
        }
        // Over the title's own distance there is no better picture to go up to.
        let (fars, at) = ladder(&FARS, 1.0);
        assert_eq!((fars[at], far_rung(1.5).loss), (1.0, 0));
    }

    // ---- What the best picture is ----

    /// The best picture that truly holds the target on this PC, which nobody knows while it runs.
    fn truth(pc: &Pc, ask: &Ask) -> Option<Setup> {
        let held = pc.cap.map_or(0.0, |cap| 1000.0 / cap);
        ask.below(true, true).into_iter().find(|&s| fps(pc.ms(ask, s).max(held)) >= ask.goal())
    }

    fn trial(mode: usize, far: usize, at: f64, ms: f64, draws: f64) -> Trial {
        Trial { setup: Setup { mode, far }, at, took: 20.0, ms, p95: ms * 1.13, draws, vram: Some(0.8), spoiled: None }
    }

    /// The answer after `all`, each of which must be what was asked for then.
    fn verdict(ask: &Ask, all: &[Trial]) -> Verdict {
        for (i, t) in all.iter().enumerate() {
            assert_eq!(next(ask, &all[..i]), Step::Try(t.setup), "trial {}", i + 1);
        }
        match next(ask, all) {
            Step::Done(v) => v,
            Step::Try(s) => panic!("{s:?} is asked for"),
        }
    }

    #[test]
    fn a_cap_does_not_cost_picture() {
        let pc = Pc { cpu: 10.0, cpu_far: 2.0, card: 4.0, pixels: 18.0, cap: Some(60.0), vram: Some(0.6), ..Pc::owner() };
        // Truly 42.6 FPS at native, 61.8 at ultra quality and 93 at performance, which shows as 60.
        let v = many("cap 60 from native", &pc, &Ask { cap: Some(60.0), ..ask(60.0, NATIVE) });
        assert!(share(&v, |x| x.outcome == Outcome::Reached && x.pick.mode <= 1) > 0.9);
        // Truly 51.9 at quality and 62.7 at balanced.
        let pc = Pc { pixels: 31.0, ..pc };
        let v = many("cap 60 from quality", &pc, &Ask { cap: Some(60.0), ..ask(60.0, QUALITY) });
        assert!(share(&v, |x| x.outcome == Outcome::Reached && x.pick.mode == 3) > 0.9);
    }

    #[test]
    fn a_worse_picture_than_needed_is_rare() {
        // Many cards, held back by a cap or by the processor's own floor, which hide the room in the same way.
        for (cap, start, most) in [(Some(60.0), NATIVE, 0.20), (Some(60.0), QUALITY, 0.10), (None, NATIVE, 0.10), (None, QUALITY, 0.08)] {
            let (mut reached, mut worse) = (0, 0);
            for (cpu, card) in [8.0, 11.0, 13.0, 15.0].into_iter().flat_map(|cpu| [3.0, 5.0, 7.0, 9.0].map(|card| (cpu, card))) {
                for pixels in [10.0, 14.0, 18.0, 22.0, 26.0, 30.0, 36.0] {
                    let pc = Pc { cpu, cpu_far: 1.0, card, pixels, cap, vram: Some(0.6), ..Pc::owner() };
                    let ask = Ask { cap, ..ask(60.0, start) };
                    let Some(best) = truth(&pc, &ask).filter(|&s| s != ask.start) else { continue };
                    for seed in 1..=50 {
                        let (v, _) = pc.tune(&ask, seed);
                        if v.outcome == Outcome::Reached {
                            reached += 1;
                            worse += usize::from(ask.loss(v.pick) > ask.loss(best));
                        }
                    }
                }
            }
            let share = worse as f64 / reached as f64;
            println!("cap {cap:?} from {start}: {reached} reached, {:.1}% with a worse picture than needed", 100.0 * share);
            assert!(share < most, "cap {cap:?} from {start}: {share}");
        }
    }

    #[test]
    fn what_limits_is_true_of_what_is_proposed() {
        // The mode alone gains 2%, but 6% more with the distance: it is not "no help".
        let all = [trial(2, 0, 12.0, 37.3, 4400.0), trial(2, 3, 32.0, 34.8, 3900.0), trial(4, 0, 57.0, 36.7, 4400.0), trial(4, 3, 77.0, 32.9, 3900.0), trial(2, 0, 102.0, 37.3, 4400.0)];
        let said = next(&ask(60.0, QUALITY), &all);
        assert!(matches!(said, Step::Done(v) if (v.outcome, v.pick, v.limit) == (Outcome::Closest, Setup { mode: 4, far: 3 }, Limit::Both)), "{said:?}");
        let owner = Pc::owner();
        for pc in [Pc { card: 22.4, ..owner.clone() }, Pc { cpu_far: 9.0, ..owner.clone() }, owner] {
            for (target, start) in [(60.0, QUALITY), (30.0, NATIVE), (35.0, QUALITY)] {
                let ask = ask(target, start);
                let v = many(&format!("what limits, card {}, target {target:.0}", pc.card), &pc, &ask);
                assert_eq!(share(&v, |x| x.limit == Limit::Processor && x.pick.mode > start), 0.0, "\"a lower mode did not help\"");
                assert_eq!(share(&v, |x| x.limit == Limit::Card && x.pick.far > 0), 0.0);
            }
        }
    }

    #[test]
    fn out_of_reach_the_picture_is_given_for_ten_percent_or_not_at_all() {
        // Performance alone gains 7%, with the distance 10.5%.
        let all = [trial(2, 0, 12.0, 37.3, 4400.0), trial(2, 3, 32.0, 35.48, 3900.0), trial(4, 0, 57.0, 34.78, 4400.0), trial(4, 3, 77.0, 33.58, 3900.0), trial(2, 0, 102.0, 37.3, 4400.0)];
        let v = verdict(&ask(60.0, QUALITY), &all);
        assert_eq!((v.outcome, v.pick), (Outcome::Closest, Setup { mode: 4, far: 3 }));
        let owner = Pc::owner();
        for pc in [Pc { card: 22.4, ..owner.clone() }, Pc { cpu_far: 9.0, ..owner.clone() }, owner] {
            let v = many(&format!("out of reach, card {}", pc.card), &pc, &ask(60.0, QUALITY));
            // (Against the middle of the player's two measures; the rule takes them as they were at that moment.)
            let little = |x: &Verdict| x.outcome == Outcome::Closest && (x.fps_pick.unwrap() / x.fps_start.unwrap()).ln() < WORTH - MOVED / 2.0;
            assert_eq!(share(&v, little), 0.0);
        }
    }

    #[test]
    fn a_trial_of_another_scene_in_the_middle_is_made_again() {
        let ask = ask(30.0, QUALITY);
        // At performance the camera looked at a third less, and was back afterwards.
        let all = [trial(2, 0, 12.0, 37.3, 4400.0), trial(2, 3, 32.0, 37.0, 3900.0), trial(4, 0, 57.0, 31.5, 3000.0)];
        assert_eq!(next(&ask, &all), Step::Try(Setup { mode: 4, far: 0 }), "it does not count");
        // It draws the same as before: the mode does nothing here.
        let more = [all[0], all[1], all[2], trial(4, 0, 77.0, 37.1, 4380.0), trial(4, 3, 97.0, 36.8, 3900.0), trial(2, 0, 122.0, 37.2, 4390.0)];
        let v = verdict(&ask, &more);
        assert_eq!((v.outcome, v.pick), (Outcome::NothingHelps, ask.start));
        // It looks at something else again: nobody knows.
        let v = verdict(&ask, &[all[0], all[1], all[2], trial(4, 0, 77.0, 31.0, 2900.0)]);
        assert_eq!((v.outcome, v.pick), (Outcome::DontKnow(Unsure::SceneMoved), ask.start));
    }

    #[test]
    fn a_rate_with_room_and_slow_frames_is_not_one_with_nothing_to_spare() {
        let ask = ask(60.0, QUALITY);
        // 71.9 FPS on average, one frame in 20 of 23 ms.
        let v = verdict(&ask, &[Trial { p95: 23.0, ..trial(2, 0, 12.0, 13.9, 4400.0) }]);
        assert_eq!((v.outcome, v.pick), (Outcome::Uneven, ask.start));
        let v = verdict(&ask, &[trial(2, 0, 12.0, 16.5, 4400.0)]);
        assert_eq!(v.outcome, Outcome::Barely, "60.6 has nothing to spare");
        // The same of a setup that is proposed.
        let all = [trial(2, 0, 12.0, 20.0, 4400.0), trial(2, 3, 32.0, 19.8, 3900.0), Trial { p95: 23.0, ..trial(4, 0, 57.0, 13.9, 4400.0) }];
        let said = next(&ask, &[&all[..], &[trial(2, 0, 82.0, 20.0, 4400.0)]].concat());
        assert!(matches!(said, Step::Done(v) if (v.outcome, v.pick.mode) == (Outcome::Uneven, 4)), "{said:?}");
    }

    #[test]
    fn a_better_picture_that_ray_reconstruction_has_no_room_for_is_not_proposed() {
        let ask = ask(60.0, QUALITY);
        let lost = |t: Trial| Trial { spoiled: Some(Unsure::FellBack), ..t };
        // Ultra quality looks fast because Super Resolution drew it. It is not tried twice, and what is there is known.
        let all = [trial(2, 0, 12.0, 14.0, 4400.0), lost(trial(1, 0, 37.0, 13.0, 4400.0)), trial(2, 0, 62.0, 14.1, 4400.0)];
        let v = verdict(&ask, &all);
        assert_eq!((v.outcome, v.pick), (Outcome::Already, ask.start));
        // Where a step was needed, or with the player's own settings, nothing can be compared.
        let slow = trial(2, 0, 12.0, 20.0, 4400.0);
        for all in [vec![slow, trial(2, 3, 32.0, 19.8, 3900.0), lost(trial(4, 0, 57.0, 13.0, 4400.0)), lost(trial(4, 0, 77.0, 13.0, 4400.0))], vec![lost(slow), lost(slow)]] {
            let v = verdict(&ask, &all);
            assert_eq!((v.outcome, v.pick), (Outcome::DontKnow(Unsure::FellBack), ask.start));
        }
    }
}
