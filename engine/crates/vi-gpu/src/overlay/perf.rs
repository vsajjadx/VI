//! The Vi performance HUD in the output's upper-right corner.
//! Compact mode separates the game's frame rate from the measured present
//! rate and shows the mean game-frame interval. Present FPS counts host
//! swap-chain submissions plus reported generated frames; it is not a
//! monitor scan-out measurement or a multiplication of the game's rate.
//! The FG badge names the selected mode, not a measured generation ratio.
//!
//! Full mode also shows frame-time history, lows, memory and pipeline
//! diagnostics. F10 cycles full, compact and hidden; VI_PERF_OVERLAY can
//! select the initial mode. Sampling and painting refresh four times a
//! second, with no submission-path lock taken.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Toggles of the panel so far, modulo STATES; [`UNREAD`] until the
/// environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let on = match std::env::var("VI_PERF_OVERLAY").ok().as_deref(){
        None|Some(""|"0"|"off")=>0,
        Some("mini"|"compact")=>2,
        _=>1,
    };
    let _ = TOGGLES.compare_exchange(UNREAD, on, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// [`TOGGLES`] modulo this says what shows: 0 nothing, 1 the whole panel,
/// 2 the compact one.
const STATES: u32 = 3;
const HIDDEN: u32 = 0;
const COMPACT: u32 = 2;

/// Steps the panel: hidden, whole, compact, hidden.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let _sampler = sampler::lock();
    let next=TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1)%STATES;
    if next==HIDDEN {super::hide_corner();}
    if let Some(path)=std::env::var_os("VI_LIVE_FILE").map(std::path::PathBuf::from){
        // File is the VI launcher sidecar; preserve its other settings.
        let prior=std::fs::read_to_string(&path).unwrap_or_default();
        let mut lines:Vec<String>=prior.lines().filter(|l|!l.starts_with("VI_PERF_SIZE=")&&!l.starts_with("VI_FPS_HUD=")).map(str::to_owned).collect();
        let size=match next{0=>0,1=>2,_=>1};
        lines.push(format!("VI_PERF_SIZE={size}"));
        lines.push(format!("VI_FPS_HUD={}",u8::from(size!=0)));
        let temp=path.with_extension("perf-new");
        if let Err(e)=std::fs::write(&temp,lines.join("\n")+"\n").and_then(|_|std::fs::rename(&temp,&path)){
            tracing::warn!(error=%e,"VI: cannot persist FPS HUD preference");
        }
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Frames shown by a present beyond the one it was given: those Streamline's
/// frame generation adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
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

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use super::super::{Band, Panel, Row, Span, Tone};
    use crate::hostmem::{Place, Pool};
    use super::{BUSY, COMPACT, COPIED, HIDDEN, Ordering, PRESENTS, STATES, TOGGLES, toggles};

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
    /// The lows have a figure from this many frames on.
    const LOWS_LEAST: usize = 100;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;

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
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        if toggles() % STATES == HIDDEN {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if t % STATES == HIDDEN {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler {
                toggles: t,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
            });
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
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        super::super::show_in_corner(s.panel());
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

    /// A pool's colour, distinct from the others' on the panel's dark
    /// ground.
    fn colour(pool: Pool) -> [u8; 3] {
        match pool {
            Pool::Streamed => [86, 156, 255],
            Pool::Textures => [255, 146, 72],
            Pool::Copies => [96, 206, 124],
            Pool::FedHeap => [236, 206, 76],
            Pool::Geometry => [184, 124, 255],
            Pool::RayTracing => [255, 98, 124],
            Pool::Bind => [80, 214, 214],
            Pool::FrameGen => [244, 124, 206],
            Pool::Sharpen => [140, 232, 176],
            Pool::Upload => [168, 196, 92],
            Pool::ReadBack => [204, 164, 126],
            Pool::Diagnostics => [164, 164, 196],
            Pool::AliasPool => [226, 232, 120],
        }
    }

    /// The rate frame generation presents at, in the head.
    const GENERATED: [u8; 3] = [213, 162, 212];

    /// The free space of the layer's heaps, what is under [`ROW_LEAST`]
    /// together, and the card's memory no pool names.
    const FREE: [u8; 3] = [112, 132, 162];
    const OTHER: [u8; 3] = [136, 140, 150];
    const UNNAMED: [u8; 3] = [84, 92, 110];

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
        let a = crate::hostmem::now();
        let mut parts: Vec<(&str, u64, [u8; 3])> =
            a.largest(Place::Card).into_iter().map(|(p, bytes)| (p.name(), bytes, colour(p))).collect();
        if a.free[Place::Card as usize] > 0 {
            parts.push(("heaps' free space", a.free[Place::Card as usize], FREE));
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
        let stacked = parts.iter().map(|&(_, bytes, c)| (share(bytes), c)).chain([(share(unnamed), UNNAMED)]).collect();
        rows.push(meter(stacked, Some(share(budget)), 4));
        if unnamed > 0 {
            let at = parts.iter().position(|p| p.1 < unnamed).unwrap_or(parts.len());
            parts.insert(at, ("named by no pool", unnamed, UNNAMED));
        }
        let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
        parts.retain(|p| p.1 >= ROW_LEAST);
        if small > 0 {
            parts.push(("the smaller ones", small, OTHER));
        }
        for (name, bytes, c) in parts {
            // The remainder's name in the panel's dim tone: its colour is
            // dimmer, as its bar's place is.
            let tone = if c == UNNAMED { Tone::Dim } else { Tone::Rgb(c) };
            let spans = vec![span(0, name, tone), right(size(bytes), Tone::Text)];
            rows.push(Row { band: Band::Plain, spans });
            rows.push(meter(vec![(share(bytes), c)], None, 2));
        }
    }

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

    fn compact_panel(rates: &Rates, mode: String) -> Panel {
        const NARROW: u16 = 14;
        let row = |label: &str, value: String, tone: Tone| {
            let at = NARROW.saturating_sub(value.chars().count() as u16);
            Row { band: Band::Plain, spans: vec![span(0, label, Tone::Dim), span(at, value, tone)] }
        };
        Panel {
            columns: NARROW,
            rows: vec![
                row("", mode, Tone::Rgb(GENERATED)),
                row("Game FPS", rates.game.map_or_else(|| "-".to_string(), |v| format!("{v:.0}")), Tone::Rgb(HUD_WHITE)),
                row("Present FPS", rates.present.map_or_else(|| "-".to_string(), |v| format!("{v:.0}")), Tone::Rgb(GENERATED)),
                row("Frame time", rates.frame_ms.map_or_else(|| "-".to_string(), |v| format!("{v:.1} ms")), Tone::Rgb(HUD_WHITE)),
            ],
        }
    }

    impl Sampler {
        fn panel(&self) -> Panel {
            let rates = rates(&self.times, &self.presents);
            let mode = fg_mode(crate::dlssfg::generated_each(), crate::dlssfg::asked());
            if self.toggles % STATES == COMPACT {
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
            let mut slowest: Vec<f32> = self.minute.iter().copied().collect();
            slowest.sort_by(|a, b| b.total_cmp(a));
            let low = |share: f32| {
                let k = ((slowest.len() as f32 * share).ceil() as usize).max(1);
                slowest[..k].iter().sum::<f32>() / k as f32
            };
            if slowest.len() >= LOWS_LEAST {
                rows.push(line("1% low", rate_and_time(low(0.01)), Tone::Rgb(HUD_WHITE)));
                rows.push(line("0.1% low", rate_and_time(low(0.001)), Tone::Rgb(HUD_WHITE)));
                rows.push(line("longest", rate_and_time(slowest[0]), Tone::Dim));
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
            assert_eq!(panel.rows[1].spans[1].text, "25");
            assert_eq!(panel.rows[2].spans[1].text, "37");
            assert_eq!(panel.rows[3].spans[1].text, "40.0 ms");
        }

        #[test]
        fn hud_keeps_measured_presents_when_fg_is_off() {
            let t = Instant::now();
            let r = rates(&VecDeque::from([20.0; 50]), &VecDeque::from([(t, 0), (t + Duration::from_secs(1), 49)]));
            let panel = compact_panel(&r, fg_mode(0, 0));
            assert_eq!(panel.rows[0].spans[1].text, "FG OFF");
            assert_eq!(panel.rows[1].spans[1].text, "50");
            assert_eq!(panel.rows[2].spans[1].text, "49");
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
            assert!(panel.rows[1..].iter().all(|row| row.spans[1].text == "-"));
        }
    }

}
