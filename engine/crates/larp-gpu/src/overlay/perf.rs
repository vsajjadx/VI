//! The upper-edge FPS strip shows independently measured game and output
//! rates, frame time, and frame generation activity. The detailed panel adds
//! a graph, lows, memory pools, utilization, and pipeline statistics.
//! Hidden, a present reads one atomic here. Shown, each of the title's
//! frames at the host's present notes its time ([`frame`]), and four times a
//! second a worker makes and draws the panel from the recorded times, the
//! frame line's figures ([`second`]), and the system's memory queries.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// The panel size: hidden, detailed, or compact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Full = 1,
    Simple = 2,
}

impl Size {
    pub fn of(n: u32) -> Size {
        match n % 3 {
            1 => Size::Full,
            2 => Size::Simple,
            _ => Size::Off,
        }
    }
}

/// HUD session number, whose remainder selects its size; [`UNREAD`] until
/// the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;
static LAST_VISIBLE: AtomicU32 = AtomicU32::new(Size::Simple as u32);

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = match std::env::var("LARP_PERF_OVERLAY").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => Size::Off,
        "mini" | "small" | "simple" => Size::Simple,
        _ => Size::Full,
    };
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

fn next_size(current: Size) -> Size {
    match current {
        Size::Off => Size::Simple,
        Size::Simple => Size::Full,
        Size::Full => Size::Off,
    }
}

/// Show the strip first. The detailed profiler remains one more press away.
pub fn toggle() {
    change_size(next_size);
}

/// Shows the last visible size (compact by default), or hides the HUD.
pub fn toggle_visibility() {
    change_size(|current| {
        if current == Size::Off {
            Size::of(LAST_VISIBLE.load(Ordering::Relaxed))
        } else {
            Size::Off
        }
    });
}

fn change_size(select: impl FnOnce(Size) -> Size) {
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let mut held = sampler::lock();
    let session = toggles();
    let current = Size::of(session);
    let target = select(current);
    let next = session.wrapping_add((target as u32 + 3 - current as u32) % 3);
    TOGGLES.store(next, Ordering::Release);
    match target {
        Size::Off => {
            LAST_VISIBLE.store(current as u32, Ordering::Relaxed);
            *held = None;
            sampler::clear();
            super::hide_corner();
        }
        Size::Simple | Size::Full => {
            // Preserve collected frame history when switching between visible sizes
            // and force an immediate redraw on the next frame.
            if let Some(s) = held.as_mut() {
                s.switch_session(next);
            }
        }
    }
    drop(held);

    let size = match target {
        Size::Off => 0,
        Size::Simple => 1,
        Size::Full => 2,
    };
    super::persist_live_values(&[("VI_PERF_SIZE", size), ("VI_FPS_HUD", u32::from(size != 0))]);
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);
static EXTRAS: AtomicU64 = AtomicU64::new(0);

/// A successful generated present already counted by the normal present path.
pub(crate) fn generated_presented() {
    EXTRAS.fetch_add(1, Ordering::Relaxed);
}

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Frames shown by a present beyond the one it was given: those Streamline's
/// frame generation adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
    EXTRAS.fetch_add(n, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy share in percent, and the megabytes of title
/// memory a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: f64, copied_mb: f64) {
    BUSY.store((busy_percent as f32).to_bits(), Ordering::Relaxed);
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

pub(crate) use sampler::frame;
pub(super) use sampler::{drawn, off_present};

/// Frame times (ms) for the 1% low, 0.1% low, and longest frame. Uses
/// `select_nth_unstable_by` for the mean duration of the slowest fraction.
pub(super) fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([
        tail.iter().sum::<f32>() / one as f32,
        tail[..tenth].iter().sum::<f32>() / tenth as f32,
        tail[0],
    ])
}

#[cfg(test)]
#[test]
fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
    for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
        let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
        let got = frame_lows(times.iter().copied());
        if n < 100 {
            assert_eq!(got, None);
            continue;
        }
        times.sort_by(|a, b| b.total_cmp(a));
        let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
        assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
    }
}

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    use super::super::{Band, CornerOutput, Panel, Place as OverlayPlace, Prepared, Row, Span, Tone, mark_shown, prepare_corner};
    use crate::hostmem::{Place, Pool};
    use super::{BUSY, COPIED, EXTRAS, Ordering, PRESENTS, Size, TOGGLES, toggles};

    /// The panel's width in characters. The graph has a bar for each three
    /// pixels of it before scaling ([`GRAPH`] frames).
    const COLUMNS: u16 = 30;
    const GRAPH: usize = COLUMNS as usize * 4;
    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(250);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;
    const LOWS_LEAST: usize = 100;

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The [`TOGGLES`] it was started at: shown again, it starts anew.
        toggles: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
        // Same sampling window as presents, without guessing activity from a requested multiplier.
        extras: VecDeque<u64>,
    }

    impl Sampler {
        fn new(toggles: u32, now: Instant) -> Self {
            Self {
                toggles,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
                extras: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
            }
        }

        pub(super) fn switch_session(&mut self, toggles: u32) {
            self.toggles = toggles;
            // Force refresh on the very next present without discarding samples.
            self.refreshed = Some(self.last.checked_sub(REFRESH).unwrap_or(self.last));
        }

        /// Copies into previously used buffers when the worker has returned them.
        fn copy_from(&mut self, from: &Self) {
            self.toggles = from.toggles;
            self.last = from.last;
            self.minute_ms = from.minute_ms;
            self.refreshed = from.refreshed;
            self.times.clone_from(&from.times);
            self.minute.clone_from(&from.minute);
            self.presents.clone_from(&from.presents);
            self.extras.clone_from(&from.extras);
        }
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The latest work and last prepared upload for the current show of F9.
    /// Rasterization, memory queries, and D3D12 allocation all run outside
    /// this lock.
    #[derive(Default)]
    struct Work {
        session: u32,
        output: Option<CornerOutput>,
        pending: Option<Sampler>,
        spare: Option<Sampler>,
        drawn: Option<Prepared>,
        changed: bool,
    }

    static WORK: Mutex<Work> = Mutex::new(Work {
        session: 0,
        output: None,
        pending: None,
        spare: None,
        drawn: None,
        changed: false,
    });
    static WAKE: Condvar = Condvar::new();
    static WORKER: OnceLock<bool> = OnceLock::new();

    pub(in crate::overlay) fn off_present() -> bool {
        WORKER.get().copied().unwrap_or(false)
    }

    fn start_worker() -> bool {
        *WORKER.get_or_init(|| {
            match std::thread::Builder::new().name("vi-perf-overlay".into()).spawn(draw_panels) {
                Ok(_) => true,
                Err(error) => {
                    tracing::warn!(%error, "performance overlay: falling back to drawing on present");
                    false
                }
            }
        })
    }

    pub(in crate::overlay) fn drawn(output: CornerOutput) -> Option<Prepared> {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        if Size::of(work.session) == Size::Off {
            return None;
        }
        if work.output == Some(output) {
            return work.drawn.clone();
        }
        work.output = Some(output);
        let previous = work.drawn.take();
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        drop(previous);
        None
    }

    pub(super) fn clear() {
        let previous = {
            let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *work)
        };
        drop(previous);
    }

    fn stage(sampler: &Sampler) {
        let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
        let new_session = work.session != sampler.toggles;
        let stale = if new_session { work.drawn.take() } else { None };
        work.session = sampler.toggles;
        let mut figures = work.pending.take().or_else(|| work.spare.take())
            .unwrap_or_else(|| Sampler::new(sampler.toggles, sampler.last));
        figures.copy_from(sampler);
        work.pending = Some(figures);
        work.changed = true;
        WAKE.notify_one();
        drop(work);
        drop(stale);
        if new_session {
            mark_shown(OverlayPlace::Corner);
        }
    }

    fn draw_panels() {
        let mut panel = None;
        loop {
            let (session, output, figures) = {
                let work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                let mut work = WAKE.wait_while(work, |work| !work.changed).unwrap_or_else(|e| e.into_inner());
                work.changed = false;
                (work.session, work.output, work.pending.take())
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(figures) = &figures {
                    panel = Some((session, figures.panel()));
                }
                let (made_for, panel) = panel.as_ref()?;
                if *made_for != session {
                    return None;
                }
                prepare_corner(panel, output?)
            }));
            let ready = result.unwrap_or_else(|_| {
                tracing::warn!("performance overlay: drawing panicked");
                None
            });
            let previous = {
                let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(figures) = figures
                    && work.spare.is_none()
                {
                    work.spare = Some(figures);
                }
                match ready {
                    Some(ready) if work.session == session && work.output == output => work.drawn.replace(ready),
                    other => other,
                }
            };
            drop(previous);
        }
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        if Size::of(toggles()) == Size::Off {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if Size::of(t) == Size::Off {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler::new(t, now));
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > GRAPH {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        s.extras.push_back(EXTRAS.load(Ordering::Relaxed));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
            s.extras.pop_front();
        }
        if start_worker() {
            stage(s);
        } else {
            super::super::show_in_corner(s.panel());
        }
    }

    fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
        Span {
            column,
            text: text.into(),
            tone,
        }
    }

    /// A span that ends at the panel's right edge.
    fn right(text: impl Into<String>, tone: Tone) -> Span {
        let text = text.into();
        span(COLUMNS.saturating_sub(text.chars().count() as u16), text, tone)
    }

    /// A row of a label at the left and its value at the right.
    fn line(label: &str, value: impl Into<String>, tone: Tone) -> Row {
        Row {
            band: Band::Plain,
            spans: vec![span(0, label, Tone::Dim), right(value, tone)],
        }
    }

    /// A frame time as the rate it makes and itself, in the columns every
    /// such row shares: "<rate> fps  <time> ms", the time with a decimal
    /// under 100 ms.
    fn rate_and_time(ms: f32) -> String {
        let time = if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") };
        format!("{:>3.0} fps {time:>6} ms", 1000.0 / ms.max(0.001))
    }

    fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    /// A size as the pools' rows give it: GB with a decimal from 1 GB on,
    /// else MB.
    fn size(bytes: u64) -> String {
        if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
    }

    /// A pool's colour in the in-game performance panel.
    fn colour(pool: Pool) -> [u8; 3] {
        match pool {
            Pool::Streamed => [0xf9, 0x73, 0x16],   // Ember orange
            Pool::Textures => [0xfb, 0xbf, 0x24],   // Warm amber
            Pool::Copies => [0x4a, 0xde, 0x80],     // Ready green
            Pool::FedHeap => [0x38, 0xbd, 0xf8],    // Crisp sky
            Pool::Geometry => [0xc0, 0x84, 0xfc],   // Soft violet
            Pool::RayTracing => [0xf8, 0x71, 0x71], // Coral red
            Pool::Bind => [0x2d, 0xd4, 0xbf],       // Teal
            Pool::FrameGen => [0xf4, 0x72, 0xb6],   // Rose
            Pool::Sharpen => [0x86, 0xef, 0xac],    // Mint
            Pool::RayReconstruction => [0x81, 0x8c, 0xf8], // Periwinkle
            Pool::Upload => [0xa3, 0xe6, 0x35],     // Lime
            Pool::ReadBack => [0xd6, 0xb2, 0x8a],   // Sand
            Pool::Diagnostics => [0xa8, 0x9f, 0x96],// Warm stone
            Pool::AliasPool => [0xfd, 0xe0, 0x47],  // Bright gold
        }
    }

    /// A pool with less than this on the card has no row of its own.
    const ROW_LEAST: u64 = 64 << 20;

    /// The card's memory by the layer's pools, under the `VRAM` row: a bar
    /// of the pools and the free space of the layer's heaps stacked,
    /// largest first, and the memory no pool names after them, on a scale
    /// whose whole width is the larger of `budget` and `used` (or of what
    /// the pools hold), with a mark at the budget; then, largest first, a
    /// row for each of these of [`ROW_LEAST`] or more, its name in its
    /// colour and its size, with a bar of its share of the same scale
    /// under it; the smaller ones, whatever they are, in one row.
    fn memory(rows: &mut Vec<Row>, budget: u64, used: u64) {
        let free = super::super::free_rgb();
        let other = super::super::other_rgb();
        let unnamed_c = super::super::unnamed_rgb();
        let a = crate::hostmem::now();
        let mut parts: Vec<(&str, u64, [u8; 3])> =
            a.largest(Place::Card).into_iter().map(|(p, bytes)| (p.name(), bytes, colour(p))).collect();
        if a.free[Place::Card as usize] > 0 {
            parts.push(("heaps' free space", a.free[Place::Card as usize], free));
        }
        parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
        let named = a.total(Place::Card);
        let unnamed = used.saturating_sub(named);
        let scale = budget.max(used).max(named).max(1);
        let share = |bytes: u64| (u128::from(bytes) * u128::from(u16::MAX) / u128::from(scale)) as u16;
        let meter = |parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8| Row {
            band: Band::Meter { parts, mark, thick },
            spans: Vec::new(),
        };
        let stacked = parts.iter().map(|&(_, bytes, c)| (share(bytes), c)).chain([(share(unnamed), unnamed_c)]).collect();
        rows.push(meter(stacked, Some(share(budget)), 4));
        if unnamed > 0 {
            let at = parts.iter().position(|p| p.1 < unnamed).unwrap_or(parts.len());
            parts.insert(at, ("named by no pool", unnamed, unnamed_c));
        }
        let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
        parts.retain(|p| p.1 >= ROW_LEAST);
        if small > 0 {
            parts.push(("the smaller ones", small, other));
        }
        for (name, bytes, c) in parts {
            // The remainder's name in the panel's dim tone: its colour is
            // dimmer, as its bar's place is.
            let tone = if c == unnamed_c { Tone::Dim } else { Tone::Rgb(c) };
            let spans = vec![span(0, name, tone), right(size(bytes), Tone::Text)];
            rows.push(Row { band: Band::Plain, spans });
            rows.push(meter(vec![(share(bytes), c)], None, 2));
        }
    }

    const GENERATED: [u8; 3] = [213, 162, 212];
    const HUD_WHITE: [u8; 3] = [245, 240, 248];
    const HUD_PINK: [u8; 3] = [253, 116, 175];

    struct Rates {
        game: Option<f32>,
        frame_ms: Option<f32>,
        present: Option<f64>,
    }

    /// The two rates have independent measured windows. In particular,
    /// never derive the present rate from the requested FG multiplier.
    fn rates(times: &VecDeque<f32>, presents: &VecDeque<(Instant, u64)>) -> Rates {
        let (mut n, mut sum) = (0u32, 0.0f32);
        for &ms in times.iter().rev() {
            if sum >= RATE_OVER_MS {
                break;
            }
            (n, sum) = (n + 1, sum + ms);
        }
        let valid = n > 0 && sum > 0.0 && sum.is_finite();
        let present = match (presents.front(), presents.back()) {
            (Some(&(t0, c0)), Some(&(t1, c1))) if t1 > t0 => c1
                .checked_sub(c0)
                .map(|count| count as f64 / t1.duration_since(t0).as_secs_f64()),
            _ => None,
        };
        Rates {
            game: valid.then(|| n as f32 * 1000.0 / sum),
            frame_ms: valid.then(|| sum / n as f32),
            present,
        }
    }

    fn fg_mode(each: u32, asked: u32) -> String {
        if each > 0 {
            format!("FG {}\u{d7}", each.saturating_add(1))
        } else if asked > 0 {
            "FG IDLE".to_string()
        } else {
            "FG OFF".to_string()
        }
    }

    fn sampled_mode(each: u32, asked: u32, extras: &VecDeque<u64>) -> String {
        let active = matches!((extras.front(), extras.back()), (Some(a), Some(b)) if b > a);
        fg_mode(if active { each } else { 0 }, asked.max(each))
    }

    fn compact_panel(rates: &Rates, mode: String) -> Panel {
        let game = rates.game.map_or_else(|| "-".to_string(), |v| format!("{v:.0}"));
        let output = rates.present.map_or_else(|| "-".to_string(), |v| format!("{v:.0}"));
        let time = rates.frame_ms.map_or_else(|| "-".to_string(), |v| format!("{v:.1} ms"));
        // Single row even with the bitmap font. Numeric fields keep a fixed right edge.
        let end = |at: u16, text: String, tone| span(at.saturating_sub(text.chars().count() as u16), text, tone);
        Panel {
            columns: 40,
            rows: vec![Row {
                band: Band::Plain,
                spans: vec![
                    span(0, "GAME", Tone::Dim),
                    end(9, game, Tone::Rgb(HUD_WHITE)),
                    span(11, "OUT", Tone::Dim),
                    end(19, output, Tone::Rgb(GENERATED)),
                    end(30, time, Tone::Rgb(HUD_WHITE)),
                    end(40, mode, Tone::Rgb(GENERATED)),
                ],
            }],
        }
    }

    impl Sampler {
        fn panel(&self) -> Panel {
            let rates = rates(&self.times, &self.presents);
            let each = if crate::xefg::presents() {
                crate::xefg::shown_each().saturating_sub(1)
            } else {
                crate::dlssfg::generated_each()
            };
            let mode = sampled_mode(each, crate::dlssfg::asked(), &self.extras);
            if Size::of(self.toggles) == Size::Simple {
                return compact_panel(&rates, mode);
            }
            let longest = self.times.iter().copied().fold(0.0f32, f32::max);
            let mut head = Vec::new();
            if let Some(rate) = rates.game {
                let rate = format!("{rate:.0}");
                let after = rate.chars().count() as u16 * 2 + 1;
                head.push(span(0, rate, Tone::Rgb(HUD_WHITE)));
                head.push(span(after, "Game FPS", Tone::Dim));
                head.push(right(format!("{:.1} ms", rates.frame_ms.unwrap_or(0.0)), Tone::Rgb(HUD_WHITE)));
            } else {
                head.push(span(0, "-", Tone::Dim));
                head.push(span(3, "Game FPS", Tone::Dim));
            }
            let mut rows = vec![
                line("Performance", mode, Tone::Rgb(HUD_PINK)),
                Row { band: Band::Head, spans: head },
                line("Present FPS", rates.present.map_or_else(|| "-".to_string(), |v| format!("{v:.0}")), Tone::Rgb(GENERATED)),
            ];
            // The frames' times, a bar each, the top of the graph the
            // longest (at least 33.3 ms, a frame at 30 fps); one more than
            // half again as long as the median is a hitch.
            let mut sorted: Vec<f32> = self.times.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
            let top = longest.max(1000.0 / 30.0);
            let bars = self
                .times
                .iter()
                .map(|&ms| {
                    let tone = if ms > 1.5 * median { Tone::Fixed } else { Tone::Rgb(HUD_PINK) };
                    ((ms / top * 255.0).clamp(0.0, 255.0) as u8, tone)
                })
                .collect();
            rows.push(Row {
                band: Band::Bars(bars),
                spans: Vec::new(),
            });
            // The last minute's frames: the slowest hundredth and the
            // slowest thousandth of them, each as the mean of those
            // frames' times (at least one frame), and the longest.
            if self.minute.len() >= LOWS_LEAST
                && let Some([one, tenth, longest]) = super::frame_lows(self.minute.iter().copied())
            {
                rows.push(line("1% low", rate_and_time(one), Tone::Rgb(HUD_WHITE)));
                rows.push(line("0.1% low", rate_and_time(tenth), Tone::Rgb(HUD_WHITE)));
                rows.push(line("longest", rate_and_time(longest), Tone::Dim));
            } else {
                for label in ["1% low", "0.1% low", "longest"] {
                    rows.push(line(label, "-", Tone::Dim));
                }
            }
            // The card's last second, from the frame line.
            let [busy, copied] = [&BUSY, &COPIED].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            if !busy.is_nan() {
                rows.push(line("GPU", format!("{busy:.0}%  {copied:.0} MB/frame"), Tone::Rgb(HUD_WHITE)));
            }
            // Memory: the process's committed private memory, labelled
            // Commit, not RAM: it counts pages committed whether in the PC's
            // physical memory or not, so it reads above the resident figure
            // (`crate::host::private_bytes`: one counter, no walk of the
            // working set on the present thread); the card's own memory in
            // use, the target the layer aims to stay under
            // (`crate::cardmem`) and the budget, then that memory by the
            // layer's pools ([`memory`]); and the PC's memory shared with
            // the card once it is used.
            rows.push(line("Commit", format!("{:.1} GB", gb(crate::host::private_bytes())), Tone::Rgb(HUD_WHITE)));
            if let Some(g) = crate::host::host().and_then(|h| h.video_memory_groups()) {
                let over = |group: [u64; 4]| if group[1] > group[0] { Tone::Fixed } else { Tone::Rgb(HUD_WHITE) };
                let target = crate::cardmem::figures().map_or(g[0][0], |f| f.target());
                rows.push(line("VRAM", format!("{:.1} / {:.1} / {:.1} GB", gb(g[0][1]), gb(target), gb(g[0][0])), over(g[0])));
                memory(&mut rows, g[0][0], g[0][1]);
                if g[1][1] >= 1 << 29 {
                    rows.push(line("shared", format!("{:.1} / {:.1} GB", gb(g[1][1]), gb(g[1][0])), over(g[1])));
                }
            }
            // Host pipelines made and loaded so far; and, while any is being
            // made, those being made now and those queued behind them (the
            // queue's count holds both).
            let [made, loaded, making, waiting] = crate::pipeline::host_counts();
            rows.push(line("pipelines", format!("{}", made + loaded), Tone::Rgb(HUD_WHITE)));
            if waiting > 0 {
                rows.push(line("compiling", format!("{making} now, {} queued", waiting.saturating_sub(making)), Tone::Fixed));
            }
            Panel { columns: COLUMNS, rows }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn hud_present_rate_is_measured_independently_of_game_rate() {
            let t = Instant::now();
            let times = std::iter::repeat_n(40.0, 25).collect();
            let presents = VecDeque::from([(t, 100), (t + Duration::from_secs(1), 137)]);
            let r = rates(&times, &presents);
            assert_eq!(r.game, Some(25.0));
            assert_eq!(r.frame_ms, Some(40.0));
            assert_eq!(r.present, Some(37.0));
            let panel = compact_panel(&r, fg_mode(1, 1));
            assert_eq!(panel.rows.len(), 1);
            assert_eq!(panel.rows[0].spans[1].text, "25");
            assert_eq!(panel.rows[0].spans[3].text, "37");
            assert_eq!(panel.rows[0].spans[4].text, "40.0 ms");
        }

        #[test]
        fn hud_keeps_measured_presents_when_fg_is_off() {
            let t = Instant::now();
            let r = rates(&VecDeque::from([20.0; 50]), &VecDeque::from([(t, 0), (t + Duration::from_secs(1), 49)]));
            let panel = compact_panel(&r, fg_mode(0, 0));
            assert_eq!(panel.rows[0].spans[5].text, "FG OFF");
            assert_eq!(panel.rows[0].spans[1].text, "50");
            assert_eq!(panel.rows[0].spans[3].text, "49");
            assert_eq!(fg_mode(0, 1), "FG IDLE");
        }

        #[test]
        fn hud_warmup_and_counter_reset_do_not_invent_rates() {
            let t = Instant::now();
            let r = rates(&VecDeque::new(), &VecDeque::from([(t, 99)]));
            assert_eq!((r.game, r.frame_ms, r.present), (None, None, None));
            let r = rates(&VecDeque::from([0.0]), &VecDeque::from([(t, 99), (t + Duration::from_secs(1), 1)]));
            assert_eq!((r.game, r.frame_ms, r.present), (None, None, None));
            let panel = compact_panel(&r, fg_mode(1, 1));
            assert!([1, 3, 4].iter().all(|&i| panel.rows[0].spans[i].text == "-"));
        }

        #[test]
        fn hud_cycles_strip_first_and_reports_only_successful_generation() {
            use super::super::next_size;
            assert_eq!(next_size(Size::Off), Size::Simple);
            assert_eq!(next_size(Size::Simple), Size::Full);
            assert_eq!(next_size(Size::Full), Size::Off);
            assert_eq!(sampled_mode(1, 1, &VecDeque::from([9, 9])), "FG IDLE");
            assert_eq!(sampled_mode(5, 5, &VecDeque::from([9, 10])), "FG 6×");
            assert_eq!(sampled_mode(0, 0, &VecDeque::from([9, 10])), "FG OFF");
        }

        #[test]
        fn hud_strip_fits_outputs_and_keeps_right_corner_free() {
            use crate::overlay::{vi_look, raster, Look};
            let rates = Rates { game: Some(1000.), frame_ms: Some(1234.5), present: Some(6000.) };
            let panel = compact_panel(&rates, "FG IDLE".to_string());
            let spans = &panel.rows[0].spans;
            assert!(spans.windows(2).all(|p| p[0].column as usize + p[0].text.chars().count() < p[1].column as usize));
            for (scale, output) in [(0.75, (1920, 1080)), (1.5, (1280, 720)), (1.125, (3440, 1440)), (3.0, (3840, 2160))] {
                let pic = vi_look::paint_performance(&panel, scale, output).expect("FPS strip");
                assert!(pic.height <= output.1 / 20 && pic.width <= output.0 / 2);
                assert_eq!(pic.pixels.len() as u32, pic.width * pic.height);
                assert!(pic.pixels.iter().any(|rgb| rgb[1] > 170));
                if scale == 0.75 {
                    assert_eq!((pic.width, pic.height), (312, 24));
                }
            }
            assert!(vi_look::paint_performance(&panel, 1.0, (8, 8)).is_none());
            assert!(vi_look::paint_performance(&panel, f32::NAN, (1920, 1080)).is_none());
            let bitmap = raster(&panel, Look { scale: 0.75, margin: 4, row: 24, border: false });
            assert_eq!(bitmap.height, 24);
        }
    }

}
