//! What our threads are waiting for when the title stops making frames.
//!
//! Each thread that waits at one of our locks or conditions notes what it
//! waits for in a slot of its own ([`doing`]: a word, an address or number,
//! and since when), and puts back what it noted before when the wait ends.
//! The noting is a few atomic stores, made only where a thread is about to
//! block (a lock found held, a condition waited on), so it costs nothing
//! on the paths that do not wait.
//!
//! A thread of ours ([`start`]) looks at the frame count once a second.
//! When no frame has begun for `LARP_STALL_S` seconds (20 by default; 0
//! turns it off) it says, once per stall, every slot that is not idle: the
//! thread (its id and name), what it waits for, where, and for how long;
//! and the state of the locks it can look at without waiting (the guards'
//! and the journal's: held or free, and the thread that last took each).
//! One run stopped for 4 min 30 s with nothing said; this says who waits for
//! whom.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What a thread is doing, as noted in its slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub(crate) enum Doing {
    /// Nothing noted (running, or never waited).
    Nothing = 0,
    /// A kept thread with nothing to do (`crate::shadow`'s wide refresh).
    Idle,
    /// Waiting for the guards' lock (`crate::watch`).
    GuardsLock,
    /// Waiting for the write-watch journal's lock.
    JournalLock,
    /// Waiting to read title memory in place while the runtime changes its
    /// mapping (argument: the address).
    ReadingWait,
    /// The runtime waiting to change title memory's mapping until reads in
    /// place end (argument: the address).
    ChangeWait,
    /// Our handler of a write to a guarded block (argument: the address).
    Handler,
    /// Waiting for the card (a fence).
    CardWait,
    /// Waiting for the line of submissions sent ahead to move (a flight
    /// landed, joined, or the relay moved).
    LineWait,
    /// Waiting for the other threads' jobs of a wide refresh.
    WideWait,
    /// Waiting for a pipeline another thread makes.
    PipelineWait,
    /// Making a pipeline on this thread (a draw or dispatch waits for it).
    PipelineMake,
    /// Background submission relay waiting for a GPU flight.
    RelayFence,
    /// The swap chain's actual DXGI Present call.
    PresentCall,
}

impl Doing {
    fn from(n: u32) -> Doing {
        const ALL: [Doing; 14] = [
            Doing::Nothing,
            Doing::Idle,
            Doing::GuardsLock,
            Doing::JournalLock,
            Doing::ReadingWait,
            Doing::ChangeWait,
            Doing::Handler,
            Doing::CardWait,
            Doing::LineWait,
            Doing::WideWait,
            Doing::PipelineWait,
            Doing::PipelineMake,
            Doing::RelayFence,
            Doing::PresentCall,
        ];
        ALL.get(n as usize).copied().unwrap_or(Doing::Nothing)
    }
}

/// Threads with a slot at most; later ones note nothing.
const SLOTS: usize = 256;

/// A cache line of its own: only its thread writes it, and a slot shared
/// a line with two others before (each store of one thread took the line
/// from the others).
#[repr(align(64))]
struct Slot {
    /// The thread's id (0: free).
    thread: AtomicU32,
    what: AtomicU32,
    arg: AtomicU64,
    /// Milliseconds since the process's clock began, as [`COARSE`] had it.
    since: AtomicU64,
    /// Notes made ([`doing`]) and locks taken ([`took`]) by the thread
    /// (diagnostics; only the thread itself counts, with a plain store).
    #[cfg(feature = "diagnostics")]
    counts: [AtomicU64; 2],
}

static SLOT: [Slot; SLOTS] = [const {
    Slot {
        thread: AtomicU32::new(0),
        what: AtomicU32::new(0),
        arg: AtomicU64::new(0),
        since: AtomicU64::new(0),
        #[cfg(feature = "diagnostics")]
        counts: [const { AtomicU64::new(0) }; 2],
    }
}; SLOTS];

/// The process's clock in milliseconds ([`now_ms`]) as the thread that
/// watches for stalls last read it (every 100 ms): what a note stores,
/// with no clock read of its own. One run: 8,346 notes and 26,239 locks
/// taken a frame, each with a read of the clock.
static COARSE: AtomicU64 = AtomicU64::new(0);

/// [`COARSE`], or the clock itself while nothing keeps it (the watching
/// thread not started, or `LARP_STALL_S=0`).
fn coarse() -> u64 {
    match COARSE.load(Relaxed) {
        0 => now_ms(),
        at => at,
    }
}
static TAKEN: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// This thread's slot (`u32::MAX`: none yet; `SLOTS`: none left).
    static MINE: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
}

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn slot() -> Option<&'static Slot> {
    let i = MINE.try_with(|m| {
        if m.get() == u32::MAX {
            let i = TAKEN.fetch_add(1, Relaxed).min(SLOTS as u32);
            if (i as usize) < SLOTS {
                SLOT[i as usize].thread.store(thread_id(), Relaxed);
            }
            m.set(i);
        }
        m.get()
    });
    i.ok().and_then(|i| SLOT.get(i as usize))
}

const TIMED_WAITS: [Doing; 5] =
    [Doing::CardWait, Doing::LineWait, Doing::WideWait, Doing::RelayFence, Doing::PresentCall];
const WAIT_BUDGET_US: u64 = 8_000;
const WAIT_REPORT_INTERVAL: Duration = Duration::from_secs(1);

struct WaitSample {
    frame: u64,
    detail: u64,
    context: &'static str,
    started_us: u64,
    finished_us: u64,
}

impl WaitSample {
    fn elapsed_us(&self) -> u64 {
        self.finished_us.saturating_sub(self.started_us)
    }
}

struct WaitReport {
    pending: Option<WaitSample>,
    last_reported: Option<Instant>,
}

static WAIT_REPORTS: [Mutex<WaitReport>; TIMED_WAITS.len()] =
    [const { Mutex::new(WaitReport { pending: None, last_reported: None }) }; TIMED_WAITS.len()];

struct TimedWait {
    index: usize,
    frame: u64,
    detail: u64,
    context: &'static str,
    started_us: u64,
}

impl TimedWait {
    fn begin(what: Doing, detail: u64, context: &'static str) -> Option<Self> {
        let index = TIMED_WAITS.iter().position(|&cause| cause == what)?;
        if COARSE.load(Relaxed) == 0 || !crate::startup::handed_off() {
            return None;
        }
        Some(Self {
            index,
            frame: crate::frame::current(),
            detail,
            context,
            started_us: crate::host::now_us(),
        })
    }

    fn finish(&self) {
        let sample = WaitSample {
            frame: self.frame,
            detail: self.detail,
            context: self.context,
            started_us: self.started_us,
            finished_us: crate::host::now_us(),
        };
        if sample.elapsed_us() < WAIT_BUDGET_US {
            return;
        }
        // The waiting thread may still hold submission locks. Do not wait
        // on the reporter or run the logger on this thread.
        let Ok(mut report) = WAIT_REPORTS[self.index].try_lock() else { return };
        if report.pending.as_ref().is_none_or(|old| old.elapsed_us() < sample.elapsed_us()) {
            report.pending = Some(sample);
        }
    }
}

fn report_gameplay_waits() {
    let now = Instant::now();
    for (&cause, report) in TIMED_WAITS.iter().zip(&WAIT_REPORTS) {
        let sample = {
            let mut report = report.lock().unwrap_or_else(|error| error.into_inner());
            if report.last_reported.is_some_and(|last| now.duration_since(last) < WAIT_REPORT_INTERVAL) {
                continue;
            }
            let Some(sample) = report.pending.take() else { continue };
            report.last_reported = Some(now);
            sample
        };
        tracing::info!(
            frame = sample.frame, ?cause, detail = sample.detail, context = sample.context,
            wait_start_us = sample.started_us,
            wait_end_us = sample.finished_us,
            waited_us = sample.elapsed_us(),
            "Vi gameplay dependency wait"
        );
    }
}

const GAMEPLAY_PRESENT_HITCH_US: u64 = 80_000;
const TRANSITION_PRESENT_HITCH_US: u64 = 250_000;
static LAST_TITLE_PRESENT_END: AtomicU64 = AtomicU64::new(0);
static LAST_TITLE_DXGI_END: AtomicU64 = AtomicU64::new(0);
static PRESENT_HITCH: Mutex<Option<PresentHitch>> = Mutex::new(None);

fn title_present_hitch(
    last: &AtomicU64,
    real_title_frame: bool,
    world_ready: bool,
    dxgi_end: u64,
) -> Option<(u64, bool)> {
    if !real_title_frame {
        return None;
    }
    // Keep the phase and its timestamp together. The low bit holds the phase.
    // A gap that crosses a phase boundary uses the larger transition threshold.
    let previous = last.swap((dxgi_end << 1) | u64::from(world_ready), Relaxed);
    let previous_dxgi_end = previous >> 1;
    let gameplay = world_ready && previous & 1 != 0;
    let threshold = if gameplay { GAMEPLAY_PRESENT_HITCH_US } else { TRANSITION_PRESENT_HITCH_US };
    (previous_dxgi_end != 0 && dxgi_end.saturating_sub(previous_dxgi_end) >= threshold)
        .then_some((previous_dxgi_end, gameplay))
}

/// Timestamps carried with one title frame, including a real frame sent to
/// the frame generation pacer. A zero queue timestamp means timing is disabled.
#[derive(Clone, Copy, Default)]
pub(crate) struct PresentTiming {
    queue_start: u64,
    previous_queue_end: u64,
    held_drained: u64,
    host_start: u64,
    presenter_start: u64,
    presenter_locked: u64,
    token: u64,
    world_ready: bool,
}

struct PresentHitch {
    timing: PresentTiming,
    title_frame: u64,
    path: &'static str,
    gameplay: bool,
    previous_dxgi_end: u64,
    dxgi_start: u64,
    dxgi_end: u64,
}

impl PresentTiming {
    pub(crate) fn queue_entered() -> Self {
        if COARSE.load(Relaxed) == 0 || !crate::startup::handed_off() {
            return Self::default();
        }
        Self {
            queue_start: crate::host::now_us(),
            previous_queue_end: LAST_TITLE_PRESENT_END.load(Relaxed),
            token: crate::frame::current(),
            world_ready: crate::frame::world_ready(),
            ..Self::default()
        }
    }

    pub(crate) fn held_drained(&mut self) {
        if self.queue_start != 0 {
            self.held_drained = crate::host::now_us();
        }
    }

    pub(crate) fn host_entered(&mut self) {
        if self.queue_start != 0 {
            self.host_start = crate::host::now_us();
        }
    }

    pub(crate) fn presenter_locked(&mut self) {
        if self.queue_start != 0 {
            self.presenter_locked = crate::host::now_us();
        }
    }

    pub(crate) fn presenter_entered(&mut self) {
        if self.queue_start != 0 {
            self.presenter_start = crate::host::now_us();
        }
    }

    pub(crate) fn queue_finished(self) {
        LAST_TITLE_PRESENT_END.store(if self.queue_start != 0 { crate::host::now_us() } else { 0 }, Relaxed);
    }

    pub(crate) fn dxgi(
        self,
        title_frame: u64,
        path: &'static str,
        real_title_frame: bool,
        present: impl FnOnce() -> windows::core::HRESULT,
    ) -> windows::core::HRESULT {
        let track_gap = real_title_frame && self.queue_start != 0;
        let world_ready = track_gap && self.world_ready && crate::frame::world_ready();
        let (dxgi_start, dxgi_end, result) = {
            let _noted = doing_in(Doing::PresentCall, title_frame, path);
            let dxgi_start = if track_gap { crate::host::now_us() } else { 0 };
            let result = present();
            let dxgi_end = if track_gap && result.0 == 0 { crate::host::now_us() } else { 0 };
            (dxgi_start, dxgi_end, result)
        };
        if let Some((previous_dxgi_end, gameplay)) =
            title_present_hitch(&LAST_TITLE_DXGI_END, real_title_frame, world_ready, dxgi_end)
            && let Ok(mut pending) = PRESENT_HITCH.try_lock()
            && pending.as_ref().is_none_or(|old| {
                old.dxgi_end.saturating_sub(old.previous_dxgi_end) < dxgi_end.saturating_sub(previous_dxgi_end)
            })
        {
            *pending = Some(PresentHitch {
                timing: self,
                title_frame,
                path,
                gameplay,
                previous_dxgi_end,
                dxgi_start,
                dxgi_end,
            });
        }
        result
    }
}

fn report_present_hitch() {
    let hitch = PRESENT_HITCH.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(PresentHitch { timing, title_frame, path, gameplay, previous_dxgi_end, dxgi_start, dxgi_end }) = hitch else { return };
    let since_queue_end = (timing.previous_queue_end != 0).then(|| timing.queue_start.saturating_sub(timing.previous_queue_end));
    let (phase, message) = if gameplay {
        ("gameplay", "Vi gameplay present hitch")
    } else {
        ("menu_or_transition", "Vi transition present hitch")
    };
    tracing::info!(
        title_frame, token = timing.token, path, phase,
        prior_dxgi_end_us = previous_dxgi_end,
        queue_entry_us = timing.queue_start,
        dxgi_start_us = dxgi_start,
        dxgi_end_us = dxgi_end,
        gap_us = dxgi_end.saturating_sub(previous_dxgi_end),
        prior_dxgi_to_queue_us = timing.queue_start.saturating_sub(previous_dxgi_end),
        prior_queue_done_to_entry_us = since_queue_end,
        held_drain_us = timing.held_drained.saturating_sub(timing.queue_start),
        queue_to_host_us = timing.host_start.saturating_sub(timing.held_drained),
        host_to_presenter_us = timing.presenter_start.saturating_sub(timing.host_start),
        presenter_lock_us = timing.presenter_locked.saturating_sub(timing.presenter_start),
        presenter_to_dxgi_us = dxgi_start.saturating_sub(timing.presenter_locked),
        dxgi_us = dxgi_end.saturating_sub(dxgi_start),
        "{message}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gameplay_hitch_threshold_is_eighty_milliseconds() {
        let last = AtomicU64::new(0);
        assert_eq!(title_present_hitch(&last, true, true, 1_000), None);
        assert_eq!(title_present_hitch(&last, true, true, 80_999), None);
        assert_eq!(title_present_hitch(&last, true, true, 160_999), Some((80_999, true)));
    }

    #[test]
    fn menu_and_cross_phase_hitches_use_transition_threshold() {
        let last = AtomicU64::new(0);
        assert_eq!(title_present_hitch(&last, true, false, 1_000), None);
        assert_eq!(title_present_hitch(&last, true, true, 250_999), None);
        assert_eq!(title_present_hitch(&last, true, false, 500_999), Some((250_999, false)));
        assert_eq!(title_present_hitch(&last, true, false, 750_999), Some((500_999, false)));
        assert_eq!(title_present_hitch(&last, true, true, 1_250_999), Some((750_999, false)));
    }

    #[test]
    fn generated_frames_do_not_change_title_history_and_failed_title_frames_reset_it() {
        let last = AtomicU64::new(0);
        assert_eq!(title_present_hitch(&last, true, true, 1_000), None);
        assert_eq!(title_present_hitch(&last, false, false, 75_999), None);
        assert_eq!(title_present_hitch(&last, true, true, 81_000), Some((1_000, true)));
        assert_eq!(title_present_hitch(&last, true, true, 0), None);
        assert_eq!(title_present_hitch(&last, true, true, 1_000_000), None);
    }
}

/// What [`doing`] returns: puts the slot back as it was when dropped.
pub(crate) struct Noted {
    before: Option<(u32, u64, u64)>,
    timed: Option<TimedWait>,
    /// The profiler's zone of it (`larp_tracy`).
    #[allow(dead_code)]
    zone: larp_tracy::Zone,
}

/// The profiler's zone of `what`.
fn zone(what: Doing) -> larp_tracy::Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return larp_tracy::Zone::off();
    }
    larp_tracy::Zone::at(match what {
        Doing::Nothing => return larp_tracy::Zone::off(),
        Doing::Idle => at!("idle"),
        Doing::GuardsLock => at!("wait: the guards' lock"),
        Doing::JournalLock => at!("wait: the write-watch journal's lock"),
        Doing::ReadingWait => at!("wait: reading in place while the mapping changes"),
        Doing::ChangeWait => at!("wait: a mapping change until reads in place end"),
        Doing::Handler => at!("guard fault: a write to a guarded block"),
        Doing::CardWait => at!("wait: the card (a fence)"),
        Doing::LineWait => at!("wait: the line of flights"),
        Doing::WideWait => at!("wait: the other threads' refresh jobs"),
        Doing::PipelineWait => at!("pipeline: wait for another thread's"),
        Doing::PipelineMake => at!("pipeline: make here"),
        Doing::RelayFence => at!("wait: relay GPU fence"),
        Doing::PresentCall => at!("wait: swap chain Present"),
    })
}

impl Drop for Noted {
    fn drop(&mut self) {
        if let (Some((what, arg, since)), Some(s)) = (self.before, slot()) {
            s.what.store(what, Relaxed);
            s.arg.store(arg, Relaxed);
            s.since.store(since, Relaxed);
        }
        if let Some(timed) = &self.timed {
            timed.finish();
        }
    }
}

/// Notes in this thread's slot that it is doing `what` (at `arg`) until
/// what this returns is dropped: plain stores into the thread's own cache
/// line, the time from [`COARSE`].
pub(crate) fn doing(what: Doing, arg: u64) -> Noted {
    doing_in(what, arg, "")
}

pub(crate) fn doing_in(what: Doing, arg: u64, context: &'static str) -> Noted {
    let zone = zone(what);
    let Some(s) = slot() else {
        return Noted { before: None, timed: None, zone };
    };
    #[cfg(feature = "diagnostics")]
    s.counts[0].store(s.counts[0].load(Relaxed) + 1, Relaxed);
    let before = (s.what.load(Relaxed), s.arg.load(Relaxed), s.since.load(Relaxed));
    s.arg.store(arg, Relaxed);
    s.since.store(coarse(), Relaxed);
    s.what.store(what as u32, Relaxed);
    Noted { before: Some(before), timed: TimedWait::begin(what, arg, context), zone }
}

/// Diagnostics: notes made ([`doing`]) and locks taken ([`took`]) since
/// the last call, all threads: summed from the slots.
#[cfg(feature = "diagnostics")]
pub(crate) fn notes() -> [u64; 2] {
    static LAST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    std::array::from_fn(|i| {
        let all: u64 = SLOT[..taken].iter().map(|s| s.counts[i].load(Relaxed)).sum();
        all.saturating_sub(LAST[i].swap(all, Relaxed))
    })
}

/// The thread that last took a lock of [`crate::watch`] (0 the guards', 1
/// the journal's), and when ([`COARSE`]).
pub(crate) static TAKER: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];

/// This thread took lock `which` of [`TAKER`]. Stored only where it
/// changes: a thread that takes the lock again and again within the same
/// tenth of a second reads the line and leaves it shared.
pub(crate) fn took(which: usize) {
    #[cfg(feature = "diagnostics")]
    if let Some(s) = slot() {
        s.counts[1].store(s.counts[1].load(Relaxed) + 1, Relaxed);
    }
    let (thread, at) = (u64::from(thread_id()), coarse());
    if TAKER[which][0].load(Relaxed) != thread {
        TAKER[which][0].store(thread, Relaxed);
    }
    if TAKER[which][1].load(Relaxed) != at {
        TAKER[which][1].store(at, Relaxed);
    }
}

/// The seconds without a new frame after which the stall is said
/// (`LARP_STALL_S`, 20 by default; 0: never).
fn after_s() -> u64 {
    static S: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("LARP_STALL_S").ok().and_then(|v| v.parse().ok()).unwrap_or(20))
}

/// Starts the thread that watches for stalls, once.
pub(crate) fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if after_s() == 0 {
        return;
    }
    ONCE.call_once(|| {
        COARSE.store(now_ms(), Relaxed);
        let _ = std::thread::Builder::new().name("larp-stall".into()).spawn(|| {
            let mut frame = crate::frame::current();
            let mut since = std::time::Instant::now();
            // Said at the time, and once more at three times it (what
            // moved between the two tells a slow wait from a stuck one).
            let mut said = 0;
            loop {
                std::thread::sleep(std::time::Duration::from_millis(100));
                COARSE.store(now_ms(), Relaxed);
                crate::host::tick();
                report_gameplay_waits();
                report_present_hitch();
                let now = crate::frame::current();
                if now != frame {
                    (frame, since, said) = (now, std::time::Instant::now(), 0);
                    continue;
                }
                let s = since.elapsed().as_secs();
                if (said == 0 && s >= after_s()) || (said == 1 && s >= 3 * after_s()) {
                    said += 1;
                    say(&format!("no frame begun for {s} s (frame {frame})"));
                    if said == 1 {
                        // Dump stacks at the first stall report (20 s default) so we
                        // capture deadlocks before the title's 30 s watchdog kills the
                        // process (#122).
                        stacks("no frame begun");
                    }
                }
            }
        });
    });
}

/// What prints every thread's stack (`larp_loader::dump_stacks`,
/// [`stacks_with`]).
static STACKS: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Keeps `dump` for [`stacks`].
pub(crate) fn stacks_with(dump: fn()) {
    let _ = STACKS.set(dump);
}

/// Every thread's stack, once per run: where each thread waits during a
/// stall (at a lock of ours, the title's, or in the system). At the second
/// report of a stall, three times `LARP_STALL_S` without a frame: a
/// title that has stopped for good says nothing else, and no debugger
/// attaches from outside under Proton. `LARP_STACKS` (diagnostics
/// builds) prints them at set times instead.
fn stacks(why: &str) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Some(dump) = STACKS.get() else { return };
    if DONE.swap(true, Relaxed) {
        return;
    }
    tracing::warn!("stall: {why}; every thread's stack follows (said once)");
    dump();
}

/// The name a thread was given (`SetThreadDescription`), if any.
fn name_of(thread: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    // SAFETY: a handle opened and closed here; the description is the
    // system's string, freed with `LocalFree`.
    unsafe {
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, thread);
        if handle.is_null() {
            return String::new();
        }
        let mut text: *mut u16 = std::ptr::null_mut();
        let ok = GetThreadDescription(handle, &mut text) >= 0 && !text.is_null();
        let mut name = String::new();
        if ok {
            let mut n = 0;
            while *text.add(n) != 0 && n < 256 {
                n += 1;
            }
            name = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            windows_sys::Win32::Foundation::LocalFree(text.cast());
        }
        CloseHandle(handle);
        name
    }
}

/// Says what every thread with a slot is waiting for, and the locks'
/// state, under `why`.
pub(crate) fn say(why: &str) {
    let now = now_ms();
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    let mut lines = Vec::new();
    let mut idle = 0;
    for s in &SLOT[..taken] {
        let what = Doing::from(s.what.load(Relaxed));
        match what {
            Doing::Nothing => continue,
            Doing::Idle => {
                idle += 1;
                continue;
            }
            _ => {}
        }
        let thread = s.thread.load(Relaxed);
        let arg = s.arg.load(Relaxed);
        let at = format!("at {arg:#x}");
        lines.push(format!(
            "thread {thread} \"{}\": {what:?} {at} for {} ms",
            name_of(thread),
            now.saturating_sub(s.since.load(Relaxed))
        ));
    }
    // What waiting queues hold: a title thread may wait for a fence whose
    // signal a queue holds behind a wait (`crate::queue::held_report`).
    let queues = crate::queue::held_report();
    let locks = crate::watch::locks_state();
    let taker = |w: usize| {
        let (t, at) = (TAKER[w][0].load(Relaxed), TAKER[w][1].load(Relaxed));
        format!("last taken by thread {t} \"{}\" {} ms ago", name_of(t as u32), now.saturating_sub(at))
    };
    let head = format!(
        "stall: {why}; {}; {} threads of ours noted a wait ({idle} more idle); guards' lock {} ({}), journal's {} ({}); {}",
        crate::host::submitting_now(),
        lines.len(),
        if locks.0 { "held" } else { "free" },
        taker(0),
        if locks.1 { "held" } else { "free" },
        taker(1),
        locks.2
    );
    // Into a file of its own first (`stalls.log` in `LARP_DATA_DIR`):
    // if what stopped the title is the log itself (a writer that no
    // longer reads the output), the lines below never come out.
    if let Some(dir) = std::env::var_os("LARP_DATA_DIR") {
        use std::io::Write;
        if let Ok(mut file) =
            std::fs::OpenOptions::new().create(true).append(true).open(std::path::Path::new(&dir).join("stalls.log"))
        {
            let _ = writeln!(file, "{head}");
            for line in lines.iter().chain(&queues) {
                let _ = writeln!(file, "  {line}");
            }
        }
    }
    tracing::warn!("{head}");
    for line in lines.iter().chain(&queues) {
        tracing::warn!("  stall: {line}");
    }
}
