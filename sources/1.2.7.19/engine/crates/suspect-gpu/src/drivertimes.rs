//! `SUSPECT_DRIVER_TIMES` (on; `0` turns it off): the driver's own times of
//! each frame, from Reflex's latency reports (`NvAPI_D3D_GetLatency`), for the
//! monitor.
//!
//! Why: the frame line's "card busy" share counts the time the card had work
//! of ours queued (fences), not the time it was working, so it cannot say
//! whether a frame waits on the card or on the processor. The driver times
//! every frame Reflex marks (`crate::reflex`: the title's simulation, the
//! submission, the present) and the card's own work on it: how long the card
//! was really rendering the frame (`gpuActiveRenderTimeUs`, idle gaps left
//! out) and how far apart two frames ended on the card (`gpuFrameTimeUs`).
//! Their ratio is the card's real load.
//!
//! What it costs: `crate::reflex` asks for the last 64 frames' reports once a
//! second whoever looks, and hands them over here; through Streamline, where
//! it does not, they are asked for only while the monitor shows them
//! ([`want`]). Nothing per frame. It reads; it changes nothing the driver, the
//! card or a pipeline does.
//!
//! What it needs: Reflex's markers, so the low latency mode on, or DLSS frame
//! generation (Streamline gives the markers then). With neither, or a driver
//! that refuses, there are no figures (`None`), never zeros. Above 64 frames
//! a second the figures are of the last 64 frames of each second: a sample.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::reflex::FrameReport;

/// One stage's middle and 95th percentile, microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spread {
    pub p50_us: u64,
    pub p95_us: u64,
}

impl Spread {
    fn of(values: &mut [u64]) -> Option<Spread> {
        if values.is_empty() {
            return None;
        }
        values.sort_unstable();
        let last = values.len() - 1;
        let at = |q: f64| values[((last as f64) * q).round() as usize];
        Some(Spread { p50_us: at(0.50), p95_us: at(0.95) })
    }

    pub fn p50_ms(self) -> f64 {
        self.p50_us as f64 / 1e3
    }

    pub fn p95_ms(self) -> f64 {
        self.p95_us as f64 / 1e3
    }
}

/// What the driver says of the frames of a stretch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriverTimes {
    /// Frames the figures are of.
    pub frames: usize,
    /// The card actually rendering a frame, idle gaps left out.
    pub card: Spread,
    /// Between the ends of two frames on the card.
    pub card_interval: Spread,
    /// The card's real load: its rendering time over the time between
    /// frames, summed over the stretch, 0 to 1.
    pub card_load: f64,
    /// The title's simulation (its update thread's game tick, which also
    /// waits for its render thread).
    pub simulation: Option<Spread>,
    /// The submission: from the submit thread's start of a frame to its
    /// present (the title's submit thread and the layer's translation).
    pub submit: Option<Spread>,
    /// The present call.
    pub present: Option<Spread>,
    /// The driver's own work on the frame.
    pub driver: Option<Spread>,
    /// The frame waiting in the system's queue for the card.
    pub os_queue: Option<Spread>,
    /// From the simulation's start to the card's end of the frame.
    pub latency: Option<Spread>,
}

/// The figures of the frames of `reports` above `after` (frames already
/// counted), and the highest frame among them; `None` where none is whole.
fn summarize(reports: &[FrameReport], after: u64) -> Option<(DriverTimes, u64)> {
    let mut card = Vec::with_capacity(reports.len());
    let mut interval = Vec::with_capacity(reports.len());
    let (mut simulation, mut submit, mut present, mut driver, mut os_queue, mut latency) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut busy, mut between) = (0u64, 0u64);
    let mut highest = after;
    let span = |start: u64, end: u64, into: &mut Vec<u64>| {
        if start != 0 && end >= start {
            into.push(end - start);
        }
    };
    for r in reports {
        // A frame the card has not finished yet has no end: next time.
        if r.frame <= after || r.gpu_end == 0 || r.gpu_end < r.gpu_start {
            continue;
        }
        highest = highest.max(r.frame);
        let active = if r.gpu_active_us != 0 { u64::from(r.gpu_active_us) } else { r.gpu_end - r.gpu_start };
        card.push(active);
        if r.gpu_frame_us != 0 {
            interval.push(u64::from(r.gpu_frame_us));
            busy += active.min(u64::from(r.gpu_frame_us));
            between += u64::from(r.gpu_frame_us);
        }
        span(r.simulation_start, r.simulation_end, &mut simulation);
        span(r.submit_start, r.submit_end, &mut submit);
        span(r.present_start, r.present_end, &mut present);
        span(r.driver_start, r.driver_end, &mut driver);
        span(r.os_queue_start, r.os_queue_end, &mut os_queue);
        span(r.simulation_start, r.gpu_end, &mut latency);
    }
    // Without the card's times nothing can be said of its load.
    let card_spread = Spread::of(&mut card)?;
    let interval_spread = Spread::of(&mut interval)?;
    Some((
        DriverTimes {
            frames: card.len(),
            card: card_spread,
            card_interval: interval_spread,
            card_load: if between > 0 { busy as f64 / between as f64 } else { 0.0 },
            simulation: Spread::of(&mut simulation),
            submit: Spread::of(&mut submit),
            present: Spread::of(&mut present),
            driver: Spread::of(&mut driver),
            os_queue: Spread::of(&mut os_queue),
            latency: Spread::of(&mut latency),
        },
        highest,
    ))
}

/// The switch, read once.
fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("SUSPECT_DRIVER_TIMES")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

static WANTED: AtomicBool = AtomicBool::new(false);

/// The monitor shows the times, or stops showing them.
pub(crate) fn want(on: bool) {
    WANTED.store(on, Relaxed);
}

/// Whether the reports are worth working out: someone shows them.
pub(crate) fn wanted() -> bool {
    WANTED.load(Relaxed) && enabled()
}

struct State {
    /// The highest frame counted so far.
    counted: u64,
    /// The last second's figures, and when they were taken.
    last: Option<(DriverTimes, Instant)>,
}

static STATE: Mutex<State> = Mutex::new(State { counted: 0, last: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks for the reports the driver refused in a row; past a few the monitor
/// says so.
static REFUSED: AtomicU32 = AtomicU32::new(0);
const REFUSED_MOST: u32 = 5;
/// Figures older than this are not shown.
const FRESH: Duration = Duration::from_secs(3);

/// The driver's last 64 frames, once a second, on the thread that presents;
/// `None`: it refused them.
pub(crate) fn reported(reports: Option<&[FrameReport]>) {
    let Some(reports) = reports else {
        REFUSED.fetch_add(1, Relaxed);
        return;
    };
    REFUSED.store(0, Relaxed);
    if wanted() {
        state().take(reports);
    }
}

impl State {
    fn take(&mut self, reports: &[FrameReport]) {
        if let Some((times, highest)) = summarize(reports, self.counted) {
            (self.counted, self.last) = (highest, Some((times, Instant::now())));
        }
    }
}

/// The last second's figures, for the monitor; `None` when there are none or
/// they are more than a few seconds old.
pub fn last() -> Option<DriverTimes> {
    if !enabled() {
        return None;
    }
    state().last.filter(|(_, at)| at.elapsed() <= FRESH).map(|(t, _)| t)
}

/// Why [`last`] has nothing, for the monitor; `None` when it has figures, and
/// on a card whose driver has no such reports.
pub fn why_none() -> Option<&'static str> {
    if !crate::hardware::nvidia() {
        None
    } else if !enabled() {
        Some("monitor.driver_times_off")
    } else if last().is_some() {
        None
    } else if !crate::reflex::markers_given() {
        Some("monitor.driver_times_need_reflex")
    } else if REFUSED.load(Relaxed) >= REFUSED_MOST {
        Some("monitor.driver_times_refused")
    } else {
        Some("monitor.driver_times_waiting")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(frame: u64, start: u64, active: u32, interval: u32) -> FrameReport {
        // SAFETY: plain integers and arrays, valid when all zero.
        let mut r: FrameReport = unsafe { std::mem::zeroed() };
        r.frame = frame;
        r.simulation_start = start;
        r.simulation_end = start + 4_000;
        r.submit_start = start + 4_000;
        r.submit_end = start + 9_000;
        r.present_start = start + 9_000;
        r.present_end = start + 9_500;
        r.gpu_start = start + 10_000;
        r.gpu_end = start + 10_000 + u64::from(active) + 1_000;
        r.gpu_active_us = active;
        r.gpu_frame_us = interval;
        r
    }

    #[test]
    fn the_layout_is_nvapis() {
        assert_eq!(std::mem::offset_of!(FrameReport, gpu_active_us), 112);
        assert_eq!(std::mem::offset_of!(FrameReport, gpu_frame_us), 116);
    }

    #[test]
    fn a_card_rendering_most_of_the_time_is_near_full_load() {
        let reports: Vec<_> = (1..=10).map(|i| report(i, i * 20_000, 19_000, 20_000)).collect();
        let (t, highest) = summarize(&reports, 0).unwrap();
        assert_eq!((t.frames, highest), (10, 10));
        assert!((t.card_load - 0.95).abs() < 1e-9);
        assert_eq!(t.simulation.unwrap().p50_us, 4_000);
        assert_eq!(t.submit.unwrap().p50_us, 5_000);
    }

    #[test]
    fn a_card_waiting_for_frames_has_the_load_of_its_own_work() {
        let reports: Vec<_> = (1..=10).map(|i| report(i, i * 33_000, 12_000, 33_000)).collect();
        let (t, _) = summarize(&reports, 0).unwrap();
        assert!(t.card_load < 0.4, "{}", t.card_load);
        assert_eq!(t.card.p50_us, 12_000);
        assert_eq!(t.card_interval.p50_us, 33_000);
    }

    #[test]
    fn frames_counted_or_unfinished_are_left_out() {
        let mut reports: Vec<_> = (1..=6).map(|i| report(i, i * 20_000, 10_000, 20_000)).collect();
        reports[5].gpu_end = 0;
        let (t, highest) = summarize(&reports, 2).unwrap();
        assert_eq!((t.frames, highest), (3, 5));
        assert!(summarize(&reports, 5).is_none());
    }

    #[test]
    fn no_card_times_means_no_figures_not_zeros() {
        // SAFETY: as above.
        let empty: [FrameReport; 4] = unsafe { std::mem::zeroed() };
        assert!(summarize(&empty, 0).is_none());
    }

    #[test]
    fn each_frame_is_counted_in_one_second_alone() {
        let mut reports: Vec<_> = (1..=10).map(|i| report(i, i * 20_000, 19_000, 20_000)).collect();
        let mut s = State { counted: 0, last: None };
        let frames = |s: &State| s.last.map(|(t, _)| t.frames);
        s.take(&reports);
        assert_eq!(frames(&s), Some(10));
        // The next second's reports still hold them.
        reports.push(report(11, 220_000, 19_000, 20_000));
        s.take(&reports);
        assert_eq!(frames(&s), Some(1));
    }
}
