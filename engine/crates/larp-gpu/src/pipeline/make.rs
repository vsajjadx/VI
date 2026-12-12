//! Host pipelines are made by workers, from the start on: every pipeline
//! the list of an earlier run names ([`listed`], `super::created`) and
//! every one the title creates is queued at once, and the title is kept at
//! its menu until the queue is empty ([`holding_input`]), with the count
//! across the top of the picture ([`progress`]). Translating a shader and
//! the host driver's compile take from milliseconds to seconds each, and
//! the title draws with any of its 84,000 pipelines with no word before:
//! made at the first draw, each held the title's thread for its making
//! (one run: 1,050 first uses in 19 minutes of driving, 809 made by
//! title threads).
//!
//! A draw or dispatch whose pipeline is still not made (a first run has no
//! list, and the title creates its second batch 23 s before its world)
//! asks for it ahead of the queue and waits ([`ready`]).
//!
//! A graphics pipeline made during bulk warmup is normally released once
//! made ([`Pending::make`]), leaving the cached blob on disk (`super::blobs`).
//! In gameplay, completed binds wait in a small FIFO for their first draw
//! to reuse the native pipeline. A draw whose prediction was evicted can
//! still make the pipeline from its cached blob. Kept
//! alive, each of the 95,000 held its own cache of the driver's code and
//! its SPIR-V in the host's memory for the whole run (11.7 GB resident in
//! one run, the size of the blobs on disk), for the few thousand a
//! session draws with.
//!
//! A compute pipeline is kept from its making on, as the title holds its
//! own: it creates each of its few thousand before its world. They are the
//! slowest to make again from a blob, a thread that dispatches with one not
//! made makes it itself, and a dispatch dropped meanwhile loses what later
//! passes and frames read ([`Pending::lasting`]).

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline, PipelineLayout, RectMode};
use super::late_wait::{GAMEPLAY_WAIT_LIMIT, FrameBudget, remaining_for_job};

mod startup_memory;
mod worker_cpu;

#[derive(Default)]
struct Preparing {
    layout: Option<Arc<PipelineLayout>>,
    priority: worker_cpu::JobPriority,
}

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    made: OnceLock<Option<HostPipeline>>,
    /// Binding metadata and the scheduler for its exact in-flight worker.
    preparing: Mutex<Preparing>,
    /// The prepared draw has no shader memory or image writes or rectangle expansion.
    transient_layout: AtomicBool,
    /// First gameplay use that found this job pending, in host microseconds.
    gameplay_requested_us: AtomicU64,
    title_created_us: AtomicU64,
    /// What identifies it across runs (shader containers and state).
    key: String,
    /// The frame a draw or dispatch first asked for it in ([`first_ask`]).
    asked: AtomicU64,
    /// It was made with nothing asking for it and released
    /// ([`Pending::make`]): the title's creation of it queues it no more
    /// ([`queue`]), the first draw or dispatch with it does.
    warmed: AtomicBool,
    /// Keep a learned, expensive pipeline resident without counting a draw.
    retain_for_prefetch: AtomicBool,
    /// A bind queued speculative work that is pending or waiting for use.
    anticipated: AtomicBool,
    /// Draws and dispatches dropped while it was being made: how many, the
    /// first and the last frame ([`note_dropped`]).
    #[cfg(feature = "diagnostics")]
    dropped: Mutex<Option<(u64, u64, u64)>>,
    /// The quad mask variant of this one's pipeline ([`Pending::quad_of`]),
    /// made with its graphics state.
    base: Option<Arc<Pending>>,
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

struct WorkerRegistration<'a> {
    pipeline: &'a Pending,
    worker: &'a Arc<worker_cpu::WorkerThread>,
}

impl Drop for WorkerRegistration<'_> {
    fn drop(&mut self) {
        self.pipeline.preparing.lock().unwrap_or_else(|e| e.into_inner()).priority.finished(self.worker);
    }
}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let key = key_of(shaders.iter().map(|s| (s.stage, s.hash.as_str())), graphics.as_deref());
        Pending {
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            preparing: Mutex::new(Preparing::default()),
            transient_layout: AtomicBool::new(false),
            gameplay_requested_us: AtomicU64::new(u64::MAX),
            title_created_us: AtomicU64::new(u64::MAX),
            key,
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            retain_for_prefetch: AtomicBool::new(false),
            anticipated: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            base: None,
        }
    }

    /// What the quad mask variant of `base`'s host pipeline is made from
    /// (`super::quad_pipeline`): the same shaders and graphics state, and a key
    /// of its own.
    pub(crate) fn quad_of(base: &Arc<Pending>) -> Pending {
        Pending {
            shaders: base.shaders.clone(),
            graphics: None,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            preparing: Mutex::new(Preparing::default()),
            transient_layout: AtomicBool::new(false),
            gameplay_requested_us: AtomicU64::new(u64::MAX),
            title_created_us: AtomicU64::new(u64::MAX),
            key: quad_key(&base.key),
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            retain_for_prefetch: AtomicBool::new(false),
            anticipated: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            base: Some(base.clone()),
        }
    }

    /// What identifies it across runs ([`key_of`]).
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    pub(super) fn complete(&self) -> bool {
        self.made.get().is_some()
    }

    pub(super) fn requires_quad(&self) -> bool {
        self.lasting() || quad_variant_waits()
    }

    fn recording_ask(&self, frame: u64, now: u64) {
        self.gameplay_requested_us.fetch_min(now, Ordering::Relaxed);
        first_ask(self, frame);
    }

    pub(super) fn requested_at(&self) -> u64 {
        self.gameplay_requested_us.load(Ordering::Relaxed)
    }

    /// The pipeline layout has been translated, so the worker can prove
    /// that only an ephemeral color/depth pass would be affected. A depth-
    /// only atlas, compute, culling, decoration bake, or UAV store must run.
    pub(super) fn disposable_world_draw(&self) -> bool {
        self.transient_layout.load(Ordering::Acquire) && self.base.is_none()
            && self.is_async_geometry() && !self.shaders.iter().any(|s| s.cull)
    }

    pub(super) fn overdue_at(&self, now: u64) -> bool {
        !self.complete() && remaining_for_job(self.gameplay_requested_us.load(Ordering::Relaxed), now).is_zero()
    }

    fn register_worker<'a>(&'a self, worker: &'a Arc<worker_cpu::WorkerThread>) -> WorkerRegistration<'a> {
        self.preparing.lock().unwrap_or_else(|e| e.into_inner()).priority.started(worker);
        WorkerRegistration { pipeline: self, worker }
    }

    /// Makes the host pipeline. Compute pipelines, requested graphics
    /// pipelines and failures become final. A completed bind can wait for
    /// its first use in the bounded FIFO. The queue lock coordinates both
    /// paths with a concurrent first request.
    fn make(self: &Arc<Self>) {
        if self.made.get().is_some() {
            return;
        }
        let publish = |layout: Arc<PipelineLayout>| {
            if crate::startup::handed_off() {
                let transient = is_transient_layout(&layout);
                self.transient_layout.store(transient, Ordering::Release);
                self.preparing.lock().unwrap_or_else(|e| e.into_inner()).layout = Some(layout);
            }
        };
        let host = || match &self.base {
            None => HostPipeline::new(&self.shaders, self.graphics.as_deref(), false, publish),
            Some(base) => {
                let made = HostPipeline::new(&self.shaders, base.graphics.as_deref(), true, publish);
                if let Some(p) = &made {
                    tracing::debug!(shaders = ?self.shaders, pixel_stage_added = p.quad_stage, "quad mask variant: made");
                    #[cfg(feature = "diagnostics")]
                    crate::draw::quad_variant_made(p.quad_stage);
                }
                made
            }
        };
        // A managed pass may only reuse a driver-confirmed, byte-identical
        // blob for a job that would be immediately released. Do not use the
        // standalone manifest shortcut for any part of managed startup.
        let disposable = !self.computes() && !self.requested_for_use()
            && !self.anticipated.load(Ordering::Relaxed);
        let managed = crate::startup::active();
        let warming = !managed && disposable;
        let check_approval = managed && disposable && !super::warm::active()
            && !crate::startup::prepare_only();
        let expected = warming.then(|| super::manifest::expected(&self.key)).flatten();
        let decision = super::manifest::warm_decision(
            super::manifest::mode(),
            warming,
            expected.is_some(),
            expected.as_deref().is_some_and(super::blobs::on_disk),
        );
        let skip = decision == super::manifest::Warm::Skip;
        let warmed = warm_or_make(
            skip,
            || {
                forget_described();
                let (made, passed) = super::blobs::unless_on_disk(warming || check_approval, &host);
                let name = super::blobs::take_last_name();
                let own = super::samplers::take_run_own();
                let checked = match (decision, expected.as_deref()) {
                    (super::manifest::Warm::Verify, Some(expected)) => {
                        super::manifest::verified(&self.key, expected, name.as_deref())
                    }
                    _ => true,
                };
                if made.is_some() || passed {
                    super::manifest::note(&self.key, name, own);
                } else if !checked {
                    super::manifest::forget(&self.key);
                }
                (made, passed)
            },
            || self.release_if_unasked(),
            || {
                forget_described();
                let made = host();
                let name = super::blobs::take_last_name();
                let own = super::samplers::take_run_own();
                if made.is_some() {
                    super::manifest::note(&self.key, name, own);
                }
                made
            },
        );
        let (passed_over, skipped) = passed_over_counted(skip, warmed.is_none());
        if passed_over {
            super::blobs::PASSED_OVER.fetch_add(1, Ordering::Relaxed);
        }
        if skipped {
            super::manifest::SKIPPED.fetch_add(1, Ordering::Relaxed);
        }
        let Some(made) = warmed else {
            notify_done();
            return;
        };
        if crate::startup::active() && made.is_none() {
            tracing::error!(
                key = %self.key,
                quad_base = self.base.as_ref().map(|base| base.key()),
                shaders = ?self.shaders,
                "VI startup PSO failed"
            );
        }
        self.clear_preparing();
        match made {
            None => {
                let _ = self.made.set(None);
            }
            Some(pipeline) if self.computes() => {
                KEPT_COMPUTE.fetch_add(1, Ordering::Relaxed);
                let _ = self.made.set(Some(pipeline));
            }
            Some(pipeline) => {
                let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                if self.requested_for_use() {
                    self.keep_for_draw(pipeline);
                } else {
                    let release = if self.anticipated.load(Ordering::Relaxed) {
                        queue.completed.hold(self, pipeline)
                    } else {
                        self.warmed.store(true, Ordering::Relaxed);
                        self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                        Some(pipeline)
                    };
                    drop(queue);
                    if release.is_some() {
                        RELEASED.fetch_add(1, Ordering::Relaxed);
                    }
                    // Release the native PSO outside the scheduler lock.
                    drop(release);
                }
            }
        }
        notify_done();
        #[cfg(feature = "diagnostics")]
        if let Some((count, first, last)) = self.dropped.lock().unwrap_or_else(|e| e.into_inner()).take() {
            tracing::debug!(
                count,
                first,
                last,
                shaders = %self.named(),
                "pipeline: made after draws or dispatches with it were dropped while it was being made"
            );
        }
    }

    fn clear_preparing(&self) {
        if crate::startup::handed_off() {
            self.transient_layout.store(false, Ordering::Release);
            self.preparing.lock().unwrap_or_else(|e| e.into_inner()).layout.take();
        }
    }

    fn keep_for_draw(&self, pipeline: HostPipeline) {
        KEPT_FOR_DRAWS.fetch_add(1, Ordering::Relaxed);
        let _ = self.made.set(Some(pipeline));
    }

    fn requested_for_use(&self) -> bool {
        self.asked.load(Ordering::Relaxed) != u64::MAX || self.retain_for_prefetch.load(Ordering::Relaxed)
    }

    /// Whether it is a compute pipeline.
    fn computes(&self) -> bool {
        matches!(self.shaders.as_slice(), [only] if only.stage == "compute")
    }

    /// Releases a passed-over warming pipeline if no draw asked for it
    /// meanwhile; returns `true` when released.
    fn release_if_unasked(&self) -> bool {
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let asked = self.requested_for_use()
            || self.anticipated.load(Ordering::Relaxed);
        if !asked {
            self.warmed.store(true, Ordering::Relaxed);
            self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        }
        !asked
    }

    /// What the host driver compiles for it, one key per shader ([`Queue::pop`]):
    /// the shared container (never freed), and the low bit for a quad mask
    /// variant's pixel stage, which is a program of its own.
    fn stage_keys(&self) -> impl Iterator<Item = usize> + '_ {
        let quad = self.base.is_some();
        self.shaders
            .iter()
            .map(move |s| Arc::as_ptr(s) as usize | usize::from(quad && s.stage == "pixel"))
    }

    /// Whether what a draw or dispatch with it would have written can be
    /// lost for good when it is dropped ([`wait_lasting`]): a dispatch's
    /// results are read by later passes and frames, and the title's
    /// decoration bake draws its characters' skin once, while it loads.
    fn lasting(&self) -> bool {
        self.computes()
            || self.shaders.iter().any(|s| crate::draw::BAKE_PIXEL_SHADERS.contains(&s.hash.as_str()))
    }

    /// Graphics state of this pipeline, following `base` for quad-mask
    /// variants whose state lives on the base pipeline.
    fn graphics_state(&self) -> Option<&GraphicsState> {
        self.graphics
            .as_deref()
            .or_else(|| self.base.as_deref().and_then(|b| b.graphics.as_deref()))
    }

    /// Whether this pipeline is a non-lasting depth-tested world geometry,
    /// depth-only/shadow, or quad-mask geometry pipeline that can compile
    /// asynchronously without stalling the frame.
    fn is_async_geometry(&self) -> bool {
        !self.lasting()
            && self
                .graphics_state()
                .is_some_and(GraphicsState::is_depth_tested_geometry)
    }

    /// Its shaders with the title's names for them, from their containers
    /// (diagnostics).
    #[cfg(feature = "diagnostics")]
    fn named(&self) -> String {
        let named: Vec<String> = self
            .shaders
            .iter()
            .map(|s| format!("{} {} {}", s.stage, s.hash, entry_name(&s.container).unwrap_or("?")))
            .collect();
        named.join(", ")
    }
}

fn is_transient_layout(layout: &PipelineLayout) -> bool {
    !layout.compute && layout.rects == RectMode::None && !layout.stages.is_empty()
        && layout.stages.iter().all(|stage| {
            let shader = stage.translated();
            stage.root_uavs.is_empty() && !shader.stores && !shader.stores_by_address && !shader.stores_images
                && !shader.replaced
                && !shader.used.iter().any(|resource| matches!(resource.kind,
                    larp_shader::ResourceType::Uav | larp_shader::ResourceType::Other(_)))
        })
}

/// What identifies a title pipeline across runs: its shaders, by stage and
/// container hash, and all its graphics state holds.
pub(crate) fn key_of<'a>(shaders: impl Iterator<Item = (&'a str, &'a str)>, graphics: Option<&GraphicsState>) -> String {
    let mut key = blake3::Hasher::new();
    for (stage, hash) in shaders {
        key.update(stage.as_bytes());
        key.update(hash.as_bytes());
    }
    key.update(graphics.map(GraphicsState::describe).unwrap_or_default().as_bytes());
    key.finalize().to_hex()[..32].to_owned()
}

/// The host pipeline [`Pending::make`] ends with for a pipeline, or `None`
/// if it was passed over for its blob and released ([`Pending::release_if_unasked`]).
fn warm_or_make<P>(
    skip: bool,
    describe: impl FnOnce() -> (Option<P>, bool),
    release: impl FnOnce() -> bool,
    make: impl FnOnce() -> Option<P>,
) -> Option<Option<P>> {
    let (made, passed) = if skip { (None, true) } else { describe() };
    if passed {
        if release() {
            return None;
        }
        return Some(make());
    }
    Some(made)
}

/// Which counters a pipeline [`warm_or_make`] passed over adds to:
/// `super::blobs::PASSED_OVER`, and `super::manifest::SKIPPED` when the warm
/// manifest passed it over (`skip`). Neither unless it was `released`.
fn passed_over_counted(skip: bool, released: bool) -> (bool, bool) {
    (released, released && skip)
}

/// Forgets what this thread's last description left for the warm manifest
/// before [`Pending::make`] describes a pipeline.
fn forget_described() {
    let _ = super::blobs::take_last_name();
    let _ = super::samplers::take_run_own();
}

/// The title's name of a shader (`PS_<name>_<hash>_Wrapped`), as its
/// container holds it (diagnostics).
#[cfg(feature = "diagnostics")]
fn entry_name(container: &[u8]) -> Option<&str> {
    const END: &[u8] = b"_Wrapped";
    let end = container.windows(END.len()).position(|w| w == END)? + END.len();
    let start = container[..end]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
        .map_or(0, |i| i + 1);
    std::str::from_utf8(&container[start..end]).ok()
}

/// A draw or dispatch with `p` was dropped while it was being made
/// (diagnostics): its first such drop is said at once, with the shaders'
/// names; how many there were, and in which frames, when it is made. (The
/// frame lines' counts of drops by reason cover one second in five.)
#[cfg(feature = "diagnostics")]
pub(crate) fn note_dropped(p: &Pending) {
    let frame = crate::frame::current();
    let mut dropped = p.dropped.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((count, _, last)) = dropped.as_mut() {
        *count += 1;
        *last = frame;
        return;
    }
    *dropped = Some((1, frame, frame));
    drop(dropped);
    tracing::debug!(
        frame,
        lasting = p.lasting(),
        shaders = %p.named(),
        "pipeline: a draw or dispatch dropped while it is being made (the first with this pipeline)"
    );
}

/// Why a pipeline has no host pipeline (diagnostics): its shaders that do
/// not translate, else "refused" or "being made"; `None` if it has one.
#[cfg(feature = "diagnostics")]
pub(crate) fn missing(p: &Pending) -> Option<String> {
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

/// Graphics pipelines kept for the draws that asked for them, compute
/// pipelines (all kept), and the graphics pipelines released as soon as
/// made because nothing had asked ([`Pending::make`]).
static KEPT_FOR_DRAWS: AtomicU64 = AtomicU64::new(0);
static KEPT_COMPUTE: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);

/// Signalled whenever a worker has made a pipeline.
static DONE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());
/// Active waiters sleeping on [`DONE`], updated with `SeqCst` so
/// [`notify_done`] skips locking [`DONE`] when 0 without losing a wakeup (`#4037`).
static DONE_WAITERS: AtomicUsize = AtomicUsize::new(0);

struct DoneWaiter;
impl DoneWaiter {
    fn enter() -> Self {
        DONE_WAITERS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for DoneWaiter {
    fn drop(&mut self) {
        DONE_WAITERS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn notify_done() {
    crate::list::wake_parked();
    if DONE_WAITERS.load(Ordering::SeqCst) != 0 {
        let (lock, done) = &DONE;
        let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
        done.notify_all();
    }
}

/// Waiting allowed per title frame, over all threads.
const WAIT_BUDGET: Duration = Duration::from_millis(500);

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// Non-blocking peek: returns the host pipeline only if already compiled,
/// without queuing, waiting, or advancing drop/quad tracking.
pub(crate) fn peek(p: &Arc<Pending>) -> Option<&HostPipeline> {
    p.made.get().and_then(Option::as_ref)
}

/// Promote a real command and recover any completed anticipation while
/// holding the queue lock. The recorder yields instead of helping compile
/// or waiting on DONE. Workers learn the elapsed time at completion.
pub(super) fn request_recording(p: &Arc<Pending>) -> bool {
    if p.complete() || !workers() {
        return false;
    }
    p.recording_ask(crate::frame::current(), crate::host::now_us());
    if !start_in_background(p, REQUESTED) || p.complete() {
        return false;
    }
    if crate::frame::world_ready() {
        let mut preparing = p.preparing.lock().unwrap_or_else(|e| e.into_inner());
        if !p.complete() {
            preparing.priority.request();
        }
    }
    !p.complete()
}

/// The host pipeline, queued on first use. A proven optional world draw can
/// give up its current use once the gameplay budget elapses.
pub(crate) fn ready(p: &Arc<Pending>, optional: impl FnOnce() -> bool) -> Option<&HostPipeline> {
    if let Some(made) = p.made.get() {
        if p.asked.load(Ordering::Relaxed) == u64::MAX {
            first_ask(p, crate::frame::current());
        }
        return made.as_ref();
    }
    let frame = crate::frame::current();
    first_ask(p, frame);
    let playing = crate::startup::handed_off();
    let has_quad_fallback = p.base.is_some() && !p.lasting() && !quad_variant_waits();
    if playing && has_quad_fallback && start_in_background(p, FALLBACK_QUAD) {
        // The draw already has the base PSO. Use it now while the worker
        // loads or compiles the masked variant, even without a watchdog.
        return peek(p);
    }
    let cull = p.shaders.iter().any(|shader| shader.cull);
    if playing && !bulk_building() && crate::frame::world_ready()
        && !cull && !p.lasting() && p.base.is_none()
        && matches!(p.shaders.as_slice(), [first, second]
            if matches!((first.stage, second.stage), ("vertex", "pixel") | ("pixel", "vertex")))
        && p.graphics_state().is_some_and(GraphicsState::is_optional_world_color)
        && optional()
        && let GameplayPipeline::Finished(pipeline) = ready_in_gameplay(p, frame)
    {
        return pipeline;
    }
    start(p, REQUESTED);
    if playing || cull || crate::startup::active() && super::warm::active() {
        wait_for(p, frame);
    } else if waits_for_all() {
        // Non-lasting quad mask variants seamlessly fall back to their base
        // pipeline (`draw::State::quad_pipeline`) while workers finish building
        // them (#1640), eliminating multi-second title-thread stalls.
        if !has_quad_fallback && (!p.is_async_geometry() || wait_all_graphics()) {
            wait_for(p, frame);
        }
    } else {
        wait(p, frame);
        if p.made.get().is_none() && p.lasting() && p.asked.load(Ordering::Relaxed) == frame {
            wait_lasting(p, frame);
        }
    }
    p.made.get()?.as_ref()
}

enum GameplayPipeline<'a> {
    Required,
    Finished(Option<&'a HostPipeline>),
}

fn ready_in_gameplay(p: &Arc<Pending>, frame: u64) -> GameplayPipeline<'_> {
    let now = crate::host::now_us();
    let requested = p.gameplay_requested_us.fetch_min(now, Ordering::Relaxed).min(now);
    if !start_in_background(p, REQUESTED) {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::error!("Vi gameplay PSO deadline has no background compiler; PSOs will wait"));
        return GameplayPipeline::Required;
    }

    wait_gameplay(p, frame, requested);
    if let Some(made) = p.made.get() {
        return GameplayPipeline::Finished(made.as_ref());
    }
    if !p.transient_layout.load(Ordering::Acquire) {
        return GameplayPipeline::Required;
    }

    let count = crate::frame::note_gameplay_pso_omitted();
    if count.is_power_of_two() {
        tracing::info!(
            count, frame, key = %p.key, compute = p.computes(), quad = p.base.is_some(),
            age_us = crate::host::now_us().saturating_sub(requested), pending = waiting(),
            "Vi gameplay command skipped at PSO deadline; worker continues"
        );
    }
    GameplayPipeline::Finished(None)
}

/// All gameplay recording threads share the allowance of one title frame.
fn wait_gameplay(p: &Pending, frame: u64, requested: u64) {
    static BUDGET: Mutex<FrameBudget> = Mutex::new(FrameBudget::new());
    if p.made.get().is_some() || remaining_for_job(requested, crate::host::now_us()).is_zero() {
        return;
    }
    let remaining = BUDGET.lock().unwrap_or_else(|e| e.into_inner()).take(frame, GAMEPLAY_WAIT_LIMIT);
    if remaining.is_zero() {
        return;
    }
    let began = Instant::now();
    let job_remaining = remaining_for_job(requested, crate::host::now_us());
    if !job_remaining.is_zero() {
        until_made(p, remaining.min(job_remaining));
    }
    BUDGET.lock().unwrap_or_else(|e| e.into_inner()).give_back(frame, remaining.saturating_sub(began.elapsed()));
}

fn first_ask(p: &Pending, frame: u64) {
    if p.asked.compare_exchange(u64::MAX, frame, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    if let Some(base) = &p.base {
        super::created::note_quad(&base.key);
    }
}

/// `LARP_WAIT_PIPELINES=1` forces synchronous waits even on depth-tested world
/// geometry and shadow PSOs (useful for deterministic benchmarks or debugging).
fn wait_all_graphics() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_WAIT_PIPELINES").is_some_and(|v| v == "1"))
}

/// `LARP_QUAD_VARIANT_WAIT=1` restores synchronous waiting on non-lasting quad
/// mask PSO variants (#1640). Off by default so draws fall back to the base PSO
/// while background workers compile unseen variants.
fn quad_variant_waits() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_QUAD_VARIANT_WAIT").is_some_and(|v| v == "1");
        if on {
            tracing::info!("pipelines: draws wait for their quad mask variant being made (LARP_QUAD_VARIANT_WAIT)");
        }
        on
    })
}

/// Whether a draw or dispatch whose pipeline is being made waits for it,
/// however long that takes: nothing is dropped for a pipeline that is
/// being made. On where the title's watchdog can be fed
/// ([`feed_watchdog_at`]: this build of the title); otherwise the frame's
/// budget ([`wait`]) and the waits past it ([`wait_lasting`]).
///
/// Two cold runs dropped the first frames of work the title
/// sets up once and then carries from frame to frame (hair strands, the
/// sky's and the lights' caches), and stayed wrong minutes after every
/// pipeline was made (hair broken, the scene darker); a warm run,
/// same build, dropped almost nothing and was right. A warm run's late
/// pipeline is rare (18 first drops in all of it) and costs one load or
/// compile (a tenth of a second mostly; graphics ones are made on the
/// waiting thread), so it is waited for too.
fn waits_for_all() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = HEARTBEAT.load(Ordering::Relaxed) != 0;
        tracing::info!(
            on,
            "pipelines: draws and dispatches wait for every pipeline being made, however long (where the title's \
             watchdog is fed)"
        );
        on
    })
}

/// The title's watchdog heartbeat (0: not known for this build).
static HEARTBEAT: AtomicUsize = AtomicUsize::new(0);

/// The title's watchdog heartbeat is at `at` (`larp_loader::watchdog_heartbeat`).
pub(crate) fn feed_watchdog_at(at: usize) {
    HEARTBEAT.store(at, Ordering::Relaxed);
    feeder();
}

/// Whether the watchdog is fed for the whole run and not only while a title
/// thread waits for a pipeline: with GPU-based validation on
/// (`LARP_D3D12_GBV` with the debug layer; `crate::host`). Validation
/// patches every shader, a pipeline's first use then takes a third of a
/// second to a second with no title thread in [`wait_for`], and the
/// world's first frame outlasts the watchdog's 30 seconds (one run
/// was ended by the watchdog). A frame's time under validation
/// says nothing the watchdog should judge.
fn feeds_always() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_D3D12_DEBUG").is_some()
            && std::env::var_os("LARP_D3D12_GBV").is_some()
    })
}

/// Title threads waiting in [`wait_for`] now.
static IN_WAIT: AtomicU64 = AtomicU64::new(0);

/// A stretch of time in which title threads waited for pipelines
/// ([`wait_for`]), from the first wait to the last one's end with less
/// than a second between waits.
struct Episode {
    began: Instant,
    frame: u64,
    /// Library loads and compiles so far when it began, and those made by
    /// title threads ([`MADE_HERE`]).
    made: u64,
    here: u64,
    waits: u64,
    longest: Duration,
    /// When the last wait ended (`None` while one is under way).
    ended: Option<Instant>,
    /// When it was last said while under way ([`tell_episode`]).
    told: Option<Instant>,
}

static EPISODE: Mutex<Option<Episode>> = Mutex::new(None);

/// Library loads and compiles so far.
fn made_so_far() -> u64 {
    super::blobs::MADE.load(Ordering::Relaxed) + super::blobs::LOADED.load(Ordering::Relaxed)
}

/// Episodes under a second, and their milliseconds (said in the
/// "host pipelines: all made" line).
static SHORT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` until it is made. During managed gameplay only workers
/// compile it. The watchdog is fed meanwhile
/// ([`feeder`]).
///
/// During preparation, the recording thread can still help drain the queue
/// while waiting for graphics or compute.
fn wait_for(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait until made");
    feeder();
    if IN_WAIT.fetch_add(1, Ordering::Relaxed) == 0 {
        let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
        match episode.as_mut() {
            Some(e) => e.ended = None,
            None => {
                *episode = Some(Episode {
                    began: Instant::now(),
                    frame,
                    made: made_so_far(),
                    here: MADE_HERE.load(Ordering::Relaxed),
                    waits: 0,
                    longest: Duration::ZERO,
                    ended: None,
                    told: None,
                })
            }
        }
    }
    let started = Instant::now();
    let layout_prepared = p.preparing.try_lock().is_ok_and(|preparing| preparing.layout.is_some());
    let transient_layout = p.transient_layout.load(Ordering::Acquire);
    let world_ready = crate::frame::world_ready();
    let made_here_flag = claim_for_title(p);
    if made_here_flag {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineMake, frame);
        make_here(p);
    } else if p.made.get().is_none() {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineWait, frame);
        if world_ready && crate::startup::handed_off() && !bulk_building() && p.made.get().is_none() {
            let mut preparing = p.preparing.lock().unwrap_or_else(|e| e.into_inner());
            if p.made.get().is_none() {
                preparing.priority.request();
            }
        }
        let _waiter = DoneWaiter::enter();
        let (lock, done) = &DONE;
        let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut said = Duration::from_secs(60);
        while p.made.get().is_none() {
            held = done.wait_timeout(held, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
            if started.elapsed() >= said {
                said *= 2;
                tracing::warn!(
                    s = started.elapsed().as_secs(),
                    being_made = waiting(),
                    shaders = ?p.shaders,
                    "pipeline: a draw or dispatch is still waiting for it"
                );
            }
        }
    }
    let waited = started.elapsed();
    learn_required_wait(p, waited, frame);
    if waited >= Duration::from_millis(50) {
        let priority_inherited = p.preparing.lock().unwrap_or_else(|e| e.into_inner()).priority.inherited;
        let kind = if p.computes() {
            "compute"
        } else if p.lasting() {
            "bake"
        } else if p
            .graphics_state()
            .is_some_and(GraphicsState::is_depth_tested_geometry)
        {
            "graphics_depth"
        } else {
            "graphics_no_depth"
        };
        let rts = p
            .graphics_state()
            .map_or(0, |g| g.targets.NumRenderTargets);
        let wait_started_us = crate::host::now_us().saturating_sub(waited.as_micros() as u64);
        let created_to_wait_us = wait_started_us.checked_sub(p.title_created_us.load(Ordering::Relaxed));
        tracing::info!(
            ms = waited.as_millis() as u64,
            key = %p.key,
            kind,
            rts,
            made_here = made_here_flag,
            priority_inherited,
            layout_prepared,
            transient_layout,
            world_ready,
            frame,
            created_to_wait_us,
            being_made = waiting(),
            "pipeline: stall on draw/dispatch"
        );
    }
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = episode.as_mut() {
        e.waits += 1;
        e.longest = e.longest.max(waited);
        if IN_WAIT.fetch_sub(1, Ordering::Relaxed) == 1 {
            e.ended = Some(Instant::now());
        }
    } else {
        IN_WAIT.fetch_sub(1, Ordering::Relaxed);
    }
}

fn learn_required_wait(p: &Pending, elapsed: Duration, frame: u64) {
    if elapsed < Duration::from_millis(8) || p.base.is_some() || p.computes() || !crate::startup::handed_off()
        || !p.made.get().is_some_and(Option::is_some)
    {
        return;
    }
    let ms = elapsed.as_millis() as u64;
    if super::required::note(p.key(), ms) {
        tracing::info!(ms, frame, key = %p.key, "Vi learned a required PSO stall");
    }
}

/// A bounded gameplay caller may have already moved on when the worker finishes.
fn learn_gameplay_completion(p: &Pending) {
    let requested = p.gameplay_requested_us.load(Ordering::Relaxed);
    if requested == u64::MAX || p.base.is_some() || p.computes() || !p.made.get().is_some_and(Option::is_some) {
        return;
    }
    let ms = crate::host::now_us().saturating_sub(requested) / 1000;
    if super::required::note(p.key(), ms) {
        tracing::info!(ms, key = %p.key, "Vi learned a late PSO from worker completion");
    }
}

/// Ends the episode if no wait is under way and the last ended a second
/// ago or more: said in a line if it took a second or more.
fn end_episode() {
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_ref() else { return };
    let Some(ended) = e.ended else { return };
    if IN_WAIT.load(Ordering::Relaxed) != 0 || ended.elapsed() < Duration::from_secs(1) {
        return;
    }
    let took = ended.duration_since(e.began);
    if took >= Duration::from_secs(1) {
        tracing::debug!(
            frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
            first_frame = e.frame,
            s = format_args!("{:.1}", took.as_secs_f64()),
            pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
            waits = e.waits,
            longest_s = format_args!("{:.1}", e.longest.as_secs_f64()),
            still_being_made = waiting(),
            "pipelines: title threads waited for pipelines being made"
        );
    } else {
        SHORT[0].fetch_add(1, Ordering::Relaxed);
        SHORT[1].fetch_add(took.as_millis() as u64, Ordering::Relaxed);
    }
    *episode = None;
}

/// Says an episode under way every 30 s (its end is said by
/// [`end_episode`]; in one run it never ended, and no single wait reached
/// the minute that [`wait_for`] warns at): how long so far, the pipelines
/// made meanwhile (by anyone: loaded or compiled), and who is making what.
fn tell_episode() {
    const EVERY: Duration = Duration::from_secs(30);
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_mut() else { return };
    if e.told.unwrap_or(e.began).elapsed() < EVERY {
        return;
    }
    e.told = Some(Instant::now());
    let workers = WORKERS.load(Ordering::Relaxed);
    let busy = BUSY.load(Ordering::Relaxed);
    tracing::debug!(
        s = e.began.elapsed().as_secs(),
        first_frame = e.frame,
        frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
        pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
        made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
        waits_ended = e.waits,
        title_threads_waiting = IN_WAIT.load(Ordering::Relaxed),
        title_threads_making = HERE_NOW.load(Ordering::Relaxed),
        workers_making = busy,
        workers_idle = workers.saturating_sub(busy),
        being_made = waiting(),
        "pipelines: title threads are waiting for pipelines being made (every 30 s while it lasts)"
    );
}

/// Starts, once, the thread that feeds the title's watchdog twice a second
/// while pipelines are queued or being made ([`WAITING`]) or a title thread
/// waits for one, or all the time ([`feeds_always`]) (its heartbeat changes,
/// as when the title advances: the watchdog ends the title after 30 seconds
/// without a change), and ends the wait episodes ([`end_episode`]).
///
/// While the queue is not empty, and not only while a title thread waits
/// in here: at its start the title maps its memory pool for some hundred
/// frames' worth of time without ending a frame, in no call of ours, and
/// that stretch grows with what the workers compile beside it (2.3 s with
/// every pipeline loaded from its blob in one run; with the blobs refused
/// and compiled anew, 88 s in another, and three more were ended by
/// the watchdog 30 s into it with no wait of ours under way).
fn feeder() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("larp-watchdog-feed".into()).spawn(|| {
            let mut fed = false;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let at = HEARTBEAT.load(Ordering::Relaxed);
                if at != 0
                    && (WAITING.load(Ordering::Relaxed) != 0
                        || IN_WAIT.load(Ordering::Relaxed) != 0
                        || AT_PHASES.load(Ordering::Relaxed)
                        || feeds_always())
                {
                    // SAFETY: the heartbeat of this build of the title
                    // (`larp_loader::watchdog_heartbeat`), an aligned
                    // 8-byte value in its mapped data; the title only
                    // stores times there and compares them.
                    unsafe { (*(at as *const AtomicU64)).fetch_add(1, Ordering::Relaxed) };
                    FEEDS.fetch_add(1, Ordering::Relaxed);
                    if !fed {
                        fed = true;
                        if feeds_always() {
                            tracing::info!("title's watchdog: fed for the whole run (GPU-based validation is on)");
                        } else {
                            tracing::info!("title's watchdog: fed while pipelines are being made");
                        }
                    }
                }
                end_episode();
                tell_episode();
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "title's watchdog: no thread to feed it");
        }
    });
}

/// Times the watchdog was fed ([`feeder`]).
static FEEDS: AtomicU64 = AtomicU64::new(0);

/// The waits past the frame's budget ([`wait_lasting`]) go only to work
/// the title asks for once (as first made they did not):
///
/// - Only in the frame a pipeline is first asked for. A program the title
///   runs every frame asks again in the next one and loses one frame's
///   output; one it runs once has no next frame. At world entry in one cold run
///   753 pipelines' lasting work and 562 others
///   were dropped in one frame; "made after drops" showed most of them
///   running every frame (CS_ComputeImposterTransform: 16,294 dispatches
///   dropped over 54 frames), and 15 of the 17 waits were lost, at
///   4 s a frame, until the 60 s the run had were gone.
/// - The pipeline waited for goes to the front of the queue: it waited
///   behind the 1,145 asked for before it, which a 4 s wait cannot outlast.
/// - In place of 60 s per run: waits bank a quarter of the time that
///   passes, up to this, so later once-work (a character baked as it
///   streams in) still finds some, and frames are held for no more than a
///   quarter of any long stretch.
const LASTING_BANK: Duration = Duration::from_secs(8);

/// Puts `p`, asked for and not taken by a worker yet, at the front of the queue.
fn bump(p: &Arc<Pending>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if p.queue_state.load(Ordering::Relaxed) == REQUESTED {
        // The entry further back is passed over once a worker has taken it.
        queue.requested.push_front(p.clone());
    }
}

/// A draw or dispatch keeps what it would write when its pipeline is still
/// being made:
///
/// - A graphics pipeline no worker has taken yet is made by the title's
///   thread that waits for it, within the frame's wait ([`wait`]), not
///   behind the queued ones. In one run the workers were
///   at the compute programs a change had made new (1,757 queued), and the
///   decoration bake's first draw (`PS_BakeDecorations`) waited
///   its 500 ms for one of them to come free and was dropped: its pipeline
///   was made 0.8 s after its first bind, the driver's part in 11 ms.
///   Graphics pipelines took a driver at most 2.1 s in those runs
///   (90% under 0.45 s); compute pipelines up to 14 s (90% under 2.6 s),
///   and are left to the workers.
/// - A draw or dispatch whose loss lasts ([`Pending::lasting`]) waits on
///   past the frame's wait ([`wait_lasting`]).
///
/// Takes `p` from the queue for the calling thread to make, if it is queued
/// and no worker has taken it ([`Queue::pop`] passes it over then); whether
/// it did.
fn claim(p: &Pending) -> bool {
    let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let state = p.queue_state.load(Ordering::Relaxed);
    if state != QUEUED && state != REQUESTED {
        return false;
    }
    p.queue_state.store(MAKING, Ordering::Relaxed);
    true
}

/// Keep the driver's compiler in the background worker pool after handoff.
fn claim_for_title(p: &Pending) -> bool {
    (!crate::startup::handed_off() || !workers()) && claim(p)
}

/// Makes `p` on this thread ([`claim`]ed): counted as a worker counts it,
/// and the last one made says the queue ran out as a worker would (in one run
/// title threads made the last ones of world entry, and the "all
/// made" line after it never came).
fn make_here(p: &Arc<Pending>) {
    HERE_NOW.fetch_add(1, Ordering::Relaxed);
    p.make();
    HERE_NOW.fetch_sub(1, Ordering::Relaxed);
    MADE_HERE.fetch_add(1, Ordering::Relaxed);
    finished();
}

/// Pipelines made by the title's threads that waited for them ([`claim`]).
static MADE_HERE: AtomicU64 = AtomicU64::new(0);
/// Title threads making a pipeline now ([`make_here`]), workers making one
/// now, and workers started ([`workers`]).
static HERE_NOW: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);
static WORKERS: AtomicU64 = AtomicU64::new(0);

/// Pipelines being made now, by workers and by title threads.
pub(crate) fn making_now() -> u64 {
    BUSY.load(Ordering::Relaxed) + HERE_NOW.load(Ordering::Relaxed)
}

/// What all of a frame's waits past its budget may take ([`wait_lasting`]).
const LASTING_FRAME: Duration = Duration::from_secs(4);

/// Waits on for `p` after the frame's budget ([`wait`]) when what its draw
/// or dispatch writes would be lost for good: up to [`LASTING_FRAME`] for
/// all of a frame's such waits together, and what is banked
/// ([`LASTING_BANK`]), so no frame is held anywhere near the title's watchdog (about 30 s
/// without its main thread advancing, `larp-loader` `hooks`). A compute
/// pipeline is waited for, not made here: one can take a driver many
/// seconds, and a wait can end.
fn wait_lasting(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait past the frame's budget");
    /// The frame `frame_spent` is of; what was taken of it; what is
    /// banked ([`LASTING_BANK`]) and when that was last counted.
    struct Spent {
        frame: u64,
        frame_spent: Duration,
        bank: Option<(Duration, Instant)>,
    }
    static SPENT: Mutex<Spent> = Mutex::new(Spent {
        frame: u64::MAX,
        frame_spent: Duration::ZERO,
        bank: None,
    });
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame != frame {
            (spent.frame, spent.frame_spent) = (frame, Duration::ZERO);
        }
        let now = Instant::now();
        let (banked, at) = spent.bank.unwrap_or((LASTING_BANK, now));
        let room = (banked + now.duration_since(at) / 4).min(LASTING_BANK);
        spent.bank = Some((room, now));
        let left = LASTING_FRAME.saturating_sub(spent.frame_spent).min(room);
        spent.frame_spent += left;
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = banked.saturating_sub(left);
        }
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    if !p.computes() && claim_for_title(p) {
        make_here(p);
    } else {
        bump(p);
        until_made(p, left);
    }
    let waited = started.elapsed().min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame == frame {
            spent.frame_spent = spent.frame_spent.saturating_sub(left - waited);
        }
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = (*banked + (left - waited)).min(LASTING_BANK);
        }
    }
    let kept = p.made.get().is_some();
    if kept {
        learn_required_wait(p, started.elapsed(), frame);
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::debug!(
            frame,
            ms = waited.as_millis() as u64,
            kept,
            "pipeline: a draw or dispatch whose loss would last waited for it past the frame's budget (the first)"
        );
    });
    KEPT[usize::from(!kept)].fetch_add(1, Ordering::Relaxed);
    KEPT_MS.fetch_add(waited.as_millis() as u64, Ordering::Relaxed);
}

/// Waits past the frames' budgets ([`wait_lasting`]) that ended with the
/// pipeline made, and those that did not; and their milliseconds.
static KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static KEPT_MS: AtomicU64 = AtomicU64::new(0);

/// Waits until `p` is made or `left` has passed.
fn until_made(p: &Pending, left: Duration) {
    if p.made.get().is_some() {
        return;
    }
    let started = Instant::now();
    let _waiter = DoneWaiter::enter();
    let (lock, done) = &DONE;
    let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
    while p.made.get().is_none() {
        let rest = left.saturating_sub(started.elapsed());
        if rest.is_zero() {
            break;
        }
        held = done.wait_timeout(held, rest).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The key of the quad mask variant of the pipeline with `key`.
fn quad_key(key: &str) -> String {
    blake3::hash(format!("{key} quad mask").as_bytes()).to_hex()[..32].to_owned()
}

/// Title pipelines by key: the title's creation of one the list named
/// gets the one queued or made already, and so does a second creation of
/// the same.
static SHARED: Mutex<Option<HashMap<String, Arc<Pending>>>> = Mutex::new(None);

// Bounded successful native predictions only. No pending placeholder is
// inserted into SHARED or the persistent title catalog by a guess.
// A title creation claiming the same key takes the object exactly once.
type SpareObjects<T> = HashMap<String, Mutex<Option<T>>>;
static OPTIONAL_OBJECTS: OnceLock<SpareObjects<HostPipeline>> = OnceLock::new();

fn consume_hint<T>(hints: &SpareObjects<T>, key: &str) -> Option<T> {
    hints.get(key)?.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The one pipeline with this exact key.
pub(crate) fn shared(p: Pending) -> Arc<Pending> {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.get_or_insert_with(HashMap::new).entry(p.key.clone()).or_insert_with(|| {
        if let Some(native) = OPTIONAL_OBJECTS.get().and_then(|hints| consume_hint(hints, p.key())) {
            p.keep_for_draw(native);
        }
        Arc::new(p)
    }).clone()
}

/// Only retained or observed jobs are included in warm startup_counts.
/// Warm graphics hints are bounded and precede the larger compute batch.
/// Actual draws and dispatches still have the highest priority.
fn startup_retention(p: &Pending, warm: bool, learned: bool) -> Option<u8> {
    if warm && p.computes() {
        Some(QUEUED)
    } else if learned {
        Some(if warm { ANTICIPATED } else { QUEUED })
    } else {
        None
    }
}

/// Hands `p` to the workers unless it is queued or made, or one of its
/// shaders is skipped (`LARP_SKIP_PIPELINES`).
fn queue(p: &Arc<Pending>, retain_recorded: bool) {
    if crate::startup::active()
        && (p.shaders.is_empty() || super::skipped_shader(&p.shaders).is_some())
    {
        println!("Error: VI startup PSO has no usable shaders");
        std::process::exit(1);
    }
    let retention = if crate::startup::active() {
        let learned = super::required::wanted(p.key());
        if learned && p.computes() {
            super::required::forget_resident(p.key());
        }
        startup_retention(p, super::warm::active(), learned || retain_recorded)
    } else {
        None
    };
    if retention.is_some() {
        // A worker decides under the same lock whether to keep its result or
        // release it and reset the queue state before this requeue attempt.
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        p.retain_for_prefetch.store(true, Ordering::Relaxed);
    }
    // One made and released already has its blob: its first draw makes it.
    // A catalog match discovered while it warmed should become resident.
    if retention.is_none() && p.warmed.load(Ordering::Relaxed) {
        return;
    }
    if super::skipped_shader(&p.shaders).is_none() && !p.shaders.is_empty() {
        start(p, retention.unwrap_or(QUEUED));
    }
}

/// `LARP_LAZY_PIPELINES=1`: skip eager preloading of all ~93k listed/created
/// pipelines and compile only the pipelines actually drawn or dispatched
/// (used by automated benchmarks to iterate on compiler changes in ~1 min).
fn lazy_pipelines() -> bool {
    if crate::startup::active() {
        return false;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_LAZY_PIPELINES")
            .is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
    })
}

/// At the title's creation of a pipeline: the one with its key, queued for
/// the workers. The first creation starts the listed ones ([`listed`]).
pub(crate) fn created(p: Pending) -> Arc<Pending> {
    if !lazy_pipelines() {
        static LISTED: std::sync::Once = std::sync::Once::new();
        LISTED.call_once(listed);
    }
    CREATED[usize::from(p.computes())].fetch_add(1, Ordering::Relaxed);
    let p = shared(p);
    let first_title_creation = p.title_created_us
        .compare_exchange(u64::MAX, crate::host::now_us(), Ordering::Relaxed, Ordering::Relaxed)
        .is_ok();
    let warm = super::warm::active();
    let lazy = lazy_pipelines();
    let learned = warm && super::required::wanted(p.key());
    let playing = crate::startup::handed_off();
    if playing && learned {
        prefetch(&p);
    } else {
        let anticipated = playing && !lazy && first_title_creation && anticipate_creation(&p);
        if !anticipated && ((!warm && !lazy) || (learned && crate::startup::active())) {
            queue(&p, false);
        }
    }
    p
}

fn prefetch(p: &Arc<Pending>) {
    if p.made.get().is_none() && workers() && !p.retain_for_prefetch.swap(true, Ordering::Relaxed) {
        tracing::debug!(key = %p.key, "Vi queues a learned required PSO");
        start_in_background(p, QUEUED);
    }
}

#[cfg(test)]
pub(super) fn check_skin_residency(predicted: Vec<(Pending, bool)>, requested: Vec<Pending>) {
    assert!(!predicted.is_empty() && predicted.len() == requested.len());
    let dir = std::path::PathBuf::from(std::env::var_os("VI_TEST_SCRATCH").unwrap());
    assert!(dir.is_absolute() && dir.join("vi-test-only").is_file());
    super::use_pipeline_cache(dir);
    crate::shader_replace::open().expect("LARP_SHADER_REPLACE points to the staged shaders");
    crate::shader_cache::prepare_host_for_cache();
    let host = crate::host::host().expect("D3D12 adapter");
    println!("adapter: {}", crate::host::wait_test_support::adapter_name(host));
    crate::startup::arm().expect("LARP_START_ACK must point to a new scratch path");
    assert!(!crate::startup::prepare_only());
    fill_optional_startup(predicted);
    let status = optional_startup_progress();
    assert_eq!(status.unavailable, 0);
    if std::env::var_os("VI_TEST_WARM").is_some() {
        assert_eq!(status.cached, requested.len());
    } else {
        assert_eq!(status.written, requested.len());
    }
    for p in requested {
        let start = Instant::now();
        let claimed = shared(p);
        assert!(peek(&claimed).is_some(), "unretained pipeline {}", claimed.key());
        assert!(ready(&claimed, || panic!("cannot fall back")).is_some());
        let elapsed = start.elapsed();
        println!("skin {} first use {} ns", claimed.key(), elapsed.as_nanos());
        assert!(elapsed < Duration::from_millis(8));
        assert!(consume_hint(OPTIONAL_OBJECTS.get().unwrap(), claimed.key()).is_none());
    }
}

#[cfg(test)]
pub(super) fn check_resident_effects(pipelines: &[Arc<Pending>]) {
    crate::shader_replace::open().expect("point LARP_SHADER_REPLACE at the packaged shader directory");
    crate::shader_cache::prepare_host_for_cache();
    let host = crate::host::host().expect("D3D12 adapter");
    println!("adapter: {}", crate::host::wait_test_support::adapter_name(host));
    crate::startup::arm().expect("set LARP_PREPARE_ONLY=1 for the isolated process");
    for p in pipelines {
        queue(p, true);
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    for p in pipelines {
        while !p.complete() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(peek(p).is_some(), "unretained pipeline {}", p.key());
    }
    for p in pipelines {
        let start = Instant::now();
        assert!(ready(p, || panic!("resident effect cannot use a fallback")).is_some());
        let elapsed = start.elapsed();
        println!("{} first use {elapsed:?}", p.key());
        assert!(elapsed < Duration::from_millis(8));
    }
}

/// Only retire learned slots after matching both the attachment state
/// and the two entry points in this launch's checked catalog.
fn retire_weathering_hints(keys: &BTreeSet<String>, scores: &super::required::Scores) {
    for key in keys {
        if scores.contains_key(key) {
            super::required::forget_resident(key);
        }
    }
}

fn queue_warm_hints(scores: &super::required::Scores) -> (usize, usize, Vec<(Pending, bool)>) {
    let Some(mut catalog) = super::warm::take_prefetch_catalog() else { return (0, 0, Vec::new()) };
    // Extract the unobserved hints first. Even a score from a different
    // profile must not promote one into the required queue.
    let skin = std::mem::take(&mut catalog.optional_skin).into_iter()
        .filter_map(|key| catalog.pending(&key).map(|p| (p, true))).collect();
    let mesh = std::mem::take(&mut catalog.mesh);
    super::required::set_mesh_hints(&mesh);
    let exact = super::required::ranked(scores);
    let compute = catalog.compute_keys();
    let quad_bases = std::mem::take(&mut catalog.quad_bases);
    let weathering = std::mem::take(&mut catalog.weathering);
    let effects = std::mem::take(&mut catalog.effects);
    retire_weathering_hints(&weathering, scores);
    let mut queued = HashSet::new();
    let mut variants = 0;
    let other = mesh.all_keys().chain(&weathering).chain(&effects).chain(&quad_bases).chain(&compute).map(String::as_str);
    for key in exact.iter().copied().chain(other) {
        // pending() consumes the recipe, even if a learned key also appears
        // in the recorded mask or mesh set. Keep both PSOs on the first hit.
        if let Some(pending) = catalog.pending(key) {
            let p = shared(pending);
            let recorded = quad_bases.contains(key) && p.graphics.is_some();
            queue(&p, recorded || weathering.contains(key) || effects.contains(key));
            if recorded && !super::replacement_without_quad(&p.shaders) {
                queue(&shared(Pending::quad_of(&p)), true);
                variants += 1;
            }
            queued.insert(key);
        }
    }
    tracing::info!(exact = exact.iter().filter(|key| queued.contains(**key)).count(),
        recorded_quad_variants = variants,
        resident_effects = effects.iter().filter(|key| queued.contains(key.as_str())).count(),
        tiled_weathering = weathering.iter().filter(|key| queued.contains(key.as_str())).count(),
        compute = compute.iter().filter(|key| queued.contains(key.as_str())).count(),
        mesh_siblings = mesh.keys.iter().filter(|key| queued.contains(key.as_str())).count(),
        mesh_srgb_d16 = mesh.srgb_d16.iter().filter(|key| queued.contains(key.as_str())).count(),
        mesh_families = mesh.families,
        "VI startup retains learned PSOs from the verified warm catalog");
    (queued.len(), variants, skin)
}

/// Queues every pipeline the list of earlier runs names
/// (`super::created`), on a thread of its own, and starts the progress
/// ([`progress`]). The title creates its first pipelines in its first
/// seconds, before its menu; from then the workers have the whole set, the
/// second batch included, which the title itself creates only when its
/// world loads.
///
/// Managed preparation builds the exact recorded quad mask variants. Other
/// starts also predict variants by target set. The title sets a
/// quad sample mask for the fading draws of its G-buffer draw lists, LOD
/// cross-fades and entity alpha, and one title pipeline serves its masked
/// and unmasked draws:
/// which pipelines fade is said only at the draw, but a creation
/// says what it draws to. In one run 382 of the 451 pipelines with a
/// variant drew to the two six-target sets, which 6,924 of the listed
/// creations do.
fn listed() {
    HOLD.store(true, Ordering::Relaxed);
    if crate::startup::active() {
        super::manifest::load();
    }
    let scores = if crate::startup::active() {
        let mut scores = super::warm::prefetch_paths().map_or_else(Default::default, |(path, previous)| {
            super::required::begin(path, previous.as_deref())
        });
        let warm = super::warm::select(&mut scores);
        super::required::select_prefetch(&scores);
        if warm {
            let (queued, variants, skin) = queue_warm_hints(&scores);
            println!("VI_PRESTART_BEGIN recipes={queued} variants={variants} unique={}", queued + variants);
            // The first title creation must return so required jobs can run.
            if !skin.is_empty() && !crate::startup::prepare_only() {
                let started = std::thread::Builder::new().name("vi-warm-skin".into()).spawn(move || {
                    fill_optional_startup(skin);
                    LISTED_QUEUED.store(true, Ordering::Release);
                });
                if started.is_ok() { return; }
                tracing::warn!("VI could not start optional resident preparation");
            }
            LISTED_QUEUED.store(true, Ordering::Release);
            return;
        }
        scores
    } else {
        Default::default()
    };
    let spawned = std::thread::Builder::new().name("larp-pipelines-listed".into()).spawn(move || {
        let began = Instant::now();
        let managed = crate::startup::active();
        if !managed {
            super::manifest::load();
        }
        let (list, containers, quads) = if managed {
            match super::created::checked_catalog() {
                Ok(catalog) => catalog,
                Err(error) => {
                    println!("Error: VI startup catalog: {error}");
                    std::process::exit(1);
                }
            }
        } else {
            let quads = super::created::RecordedQuads { all: super::created::quads(), ..Default::default() };
            (super::created::list(), super::created::containers(), quads)
        };
        let fades = if managed {
            super::created::predict_fades(&list, &containers, &quads.all)
        } else {
            Vec::new()
        };
        let with_variant = quads.all;
        let effects = if managed { super::created::resident_effect_keys(&list, &containers) } else { BTreeSet::new() };
        let weathering = if managed {
            let keys = super::created::tiled_weathering_keys(&list, &containers);
            retire_weathering_hints(&keys, &scores);
            keys
        } else {
            BTreeSet::new()
        };
        if managed && (list.is_empty()
            || std::env::var_os("LARP_DISCOVERY_ONLY").is_some_and(|value| value == "1"))
        {
            println!("VI_ADAPTIVE_STARTUP discovery=1");
        }
        let mesh = if managed { super::created::mesh_hints(&list, &scores) } else { Default::default() };
        super::required::set_mesh_hints(&mesh);
        let mut exact_unmatched: HashSet<_> = scores.keys().map(String::as_str).collect();
        let mut siblings_unmatched: HashSet<_> = mesh.keys.iter().map(String::as_str).collect();
        let mut srgb_d16_unmatched: HashSet<_> = mesh.srgb_d16.iter().map(String::as_str).collect();
        let target_sets: HashSet<String> = if managed {
            HashSet::new()
        } else {
            list.iter()
                .filter(|listed| with_variant.contains(&listed.key()))
                .filter_map(|listed| Some(listed.graphics()?.target_set()))
                .collect()
        };
        let recorded_variants = with_variant.len();
        let mut required_quads = if managed { with_variant } else { HashSet::new() };
        let [mut queued, mut variants, mut without_shader, mut replacements_without_quad] = [0u64; 4];
        for listed in &list {
            let shaders: Option<Vec<Arc<Shader>>> = listed
                .shaders
                .iter()
                .map(|(stage, hash)| containers.get(hash).map(|container| super::shader(stage, container)))
                .collect();
            let Some(shaders) = shaders else {
                without_shader += 1;
                continue;
            };
            let graphics = listed.graphics();
            let predicted = !managed && graphics.as_ref().is_some_and(|g| target_sets.contains(&g.target_set()));
            let p = shared(Pending::new(shaders, graphics));
            exact_unmatched.remove(p.key());
            siblings_unmatched.remove(p.key());
            srgb_d16_unmatched.remove(p.key());
            let recorded = required_quads.remove(p.key());
            if recorded && p.graphics.is_none() {
                println!("Error: VI startup catalog variant has no graphics pipeline: {}", p.key());
                std::process::exit(1);
            }
            let retain_pair = recorded && quads.retained.contains(p.key());
            queue(&p, retain_pair || weathering.contains(p.key()) || effects.contains(p.key()));
            queued += 1;
            if recorded || predicted {
                if super::replacement_without_quad(&p.shaders) {
                    replacements_without_quad += 1;
                } else {
                    queue(&shared(Pending::quad_of(&p)), retain_pair);
                    variants += 1;
                }
            }
        }
        tracing::info!(
            listed = list.len(),
            queued,
            quad_mask_variants = variants,
            recorded_variants,
            replacements_without_quad,
            their_target_sets = target_sets.len(),
            without_a_stored_shader = without_shader,
            ms = began.elapsed().as_millis() as u64,
            "pipelines: those of the title's creations in earlier runs are queued"
        );
        if managed {
            tracing::info!(exact = scores.len() - exact_unmatched.len(), mesh_siblings = mesh.keys.len() - siblings_unmatched.len(),
                mesh_srgb_d16 = mesh.srgb_d16.len() - srgb_d16_unmatched.len(),
                resident_effects = effects.len(), tiled_weathering = weathering.len(),
                mesh_families = mesh.families, "VI startup retains learned PSOs from the full catalog");
            if without_shader != 0 {
                println!("Error: VI startup catalog contains {without_shader} records with missing shaders");
                std::process::exit(1);
            }
            if !required_quads.is_empty() {
                println!("Error: VI startup catalog contains {} variants with missing base pipelines", required_quads.len());
                std::process::exit(1);
            }
            println!("VI_PRESTART_BEGIN recipes={queued} variants={variants} unique={}", startup_counts().total);
            if !std::env::var_os("LARP_DISCOVERY_ONLY").is_some_and(|value| value == "1") {
                let mut candidates = super::created::predict_srgb_d16(&list, &containers);
                tracing::info!(predicted_fades = fades.len(), "VI preparing optional mask variants");
                candidates.extend(fades.into_iter().map(|p| (p, false)));
                fill_optional_startup(candidates);
            }
        }
        LISTED_QUEUED.store(true, Ordering::Release);
    });
    if let Err(error) = spawned {
        if crate::startup::active() {
            println!("Error: cannot queue the VI startup catalog: {error}");
            std::process::exit(1);
        }
        tracing::warn!(%error, "pipelines: no thread to queue the listed ones");
        LISTED_QUEUED.store(true, Ordering::Release);
    }
    if !crate::startup::active() {
        progress();
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct OptionalStartupProgress {
    total: usize,
    cached: usize,
    written: usize,
    unavailable: usize,
}

impl OptionalStartupProgress {
    fn finished(self) -> usize {
        self.cached + self.written + self.unavailable
    }
}

static OPTIONAL_STARTUP: Mutex<OptionalStartupProgress> = Mutex::new(OptionalStartupProgress {
    total: 0, cached: 0, written: 0, unavailable: 0,
});

fn optional_startup_progress() -> OptionalStartupProgress {
    *OPTIONAL_STARTUP.lock().unwrap_or_else(|error| error.into_inner())
}

/// Fill exact blobs after the observed work has drained and before startup
/// can publish its receipt. These jobs never enter the title's PSO map.
fn fill_optional_startup(candidates: Vec<(Pending, bool)>) {
    let total = candidates.len();
    if total == 0 {
        return;
    }
    let logical = std::thread::available_parallelism().map_or(4, |count| count.get());
    let workers = (logical / 2).clamp(1, 8).min(total);
    OPTIONAL_STARTUP.lock().unwrap_or_else(|error| error.into_inner()).total = total;
    println!("VI_PRESTART_OPTIONAL_BEGIN total={total} workers={workers}");
    while !startup_idle() {
        std::thread::sleep(Duration::from_millis(25));
    }
    if startup_counts().failed != 0 {
        OPTIONAL_STARTUP.lock().unwrap_or_else(|error| error.into_inner()).unavailable = total;
        println!("VI_PRESTART_OPTIONAL_RESULT total={total} cached=0 written=0 unavailable={total} reason=required-failure");
        return;
    }

    let keep_live = !crate::startup::prepare_only();
    let live = Mutex::new(SpareObjects::new());
    let candidates = Mutex::new(candidates.into_iter());
    std::thread::scope(|scope| {
        for index in 0..workers {
            if let Err(error) = std::thread::Builder::new().name(format!("vi-optional-pso-{index}"))
                .spawn_scoped(scope, || {
                    disable_worker_power_throttling();
                    loop {
                        let next = candidates.lock().unwrap_or_else(|error| error.into_inner()).next();
                        let Some((pipeline, predicted)) = next else { break };
                        let keep = keep_live && predicted && super::skipped_shader(&pipeline.shaders).is_none();
                        let slot = optional_startup_slot();
                        let result = super::blobs::fill_optional_blob(keep, || {
                            super::blobs::label(format!("{:?}", pipeline.shaders));
                            let made = HostPipeline::new(&pipeline.shaders, pipeline.graphics_state(),
                                pipeline.base.is_some(), |_| {});
                            if keep && let Some(native) = made {
                                live.lock().unwrap_or_else(|e| e.into_inner())
                                    .insert(pipeline.key().to_owned(), Mutex::new(Some(native)));
                            }
                        });
                        drop(slot);
                        let mut progress = OPTIONAL_STARTUP.lock().unwrap_or_else(|error| error.into_inner());
                        match result {
                            super::blobs::OptionalFill::Cached => progress.cached += 1,
                            super::blobs::OptionalFill::Written => progress.written += 1,
                            super::blobs::OptionalFill::Unavailable => progress.unavailable += 1,
                        }
                    }
                })
            {
                tracing::warn!(%error, "Vi could not start an optional startup PSO worker");
            }
        }
    });
    let mut progress = OPTIONAL_STARTUP.lock().unwrap_or_else(|error| error.into_inner());
    let objects = live.into_inner().unwrap_or_else(|e| e.into_inner());
    if !objects.is_empty() {
        tracing::info!(resident = objects.len(), "VI native skin predictions ready");
        let _ = OPTIONAL_OBJECTS.set(objects);
    }
    progress.unavailable += total - progress.finished();
    println!("VI_PRESTART_OPTIONAL_RESULT total={total} cached={} written={} unavailable={}",
        progress.cached, progress.written, progress.unavailable);
}

/// Whether [`listed`] has queued all observed work and completed optional cache fills.
static LISTED_QUEUED: AtomicBool = AtomicBool::new(false);

/// Whether the title is kept at its menu ([`holding_input`]).
static HOLD: AtomicBool = AtomicBool::new(false);

/// Whether the title gets no input yet: from its first creation of a
/// pipeline until the workers' queue has been empty for [`HOLD_EMPTY`]
/// with the listed pipelines queued. The title's menu shows and its world
/// does not start; the menu's own first batch is created within 4 s of
/// the first creation (58,003 graphics pipelines), far
/// faster than the workers make it, so a queue that long empty has no
/// more coming before a button is pressed. Held once: the pipelines the title creates
/// later (the second batch of a first run, with no list; tens in play)
/// are made beside the title.
pub fn holding_input() -> bool {
    HOLD.load(Ordering::Relaxed)
}

const HOLD_EMPTY: Duration = Duration::from_secs(3);

/// Whether the title stands in [`wait_until_all_made`] (its watchdog is
/// fed meanwhile, [`feeder`]).
static AT_PHASES: AtomicBool = AtomicBool::new(false);

/// Returns when no pipeline is queued or being made: called on the
/// title's thread where the title itself waits for all its pipeline jobs,
/// at the end of the routine that builds its render phases
/// (`frame_render_phases_create`).
/// That routine's constructors create the
/// title's second batch, some 23,500 pipelines, after the start is
/// pressed, and then wait with no limit for the console's compiles; here
/// a creation returns at once, so that wait is over at once and the world
/// started 23 s later with the batch still being made. In a run whose
/// list named the batch ([`listed`]) the queue is empty by then, and this
/// returns at once; in a first run the title stands on its loading screen
/// until the batch is made, the count at the top ([`progress`]).
pub fn wait_until_all_made() {
    let began = Instant::now();
    let waiting = WAITING.load(Ordering::Relaxed);
    feeder();
    AT_PHASES.store(true, Ordering::Relaxed);
    AVAILABLE.notify_all();
    sync_driver_compiler_priority(true);
    while WAITING.load(Ordering::Relaxed) > 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
    AT_PHASES.store(false, Ordering::Relaxed);
    sync_driver_compiler_priority(false);
    tracing::info!(
        queued_at_its_start = waiting,
        ms = began.elapsed().as_millis() as u64,
        "pipelines: the title's render phases are built, it was held until every queued pipeline was made"
    );
}

/// Pipelines made of those ever queued (by workers and by title threads).
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// One left the queue made.
fn finished() {
    FINISHED.fetch_add(1, Ordering::Release);
    if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
        say_drained();
    }
}

pub(crate) fn arm_startup(title_hash: &str, console: &str, settings: &std::path::Path) -> Result<(), String> {
    crate::startup::arm()?;
    super::warm::arm(title_hash, console, settings);
    HOLD.store(true, Ordering::Release);
    feeder();
    std::thread::Builder::new().name("vi-startup-preparation".into()).spawn(startup_progress)
        .map_err(|error| format!("cannot start VI preparation monitor: {error}"))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StartupCounts {
    total: usize,
    ready: usize,
    failed: usize,
    observed: bool,
}

impl StartupCounts {
    fn pending(self) -> usize {
        self.total - self.ready - self.failed
    }

    fn result(self) {
        println!(
            "VI_PRESTART_RESULT total={} ready={} existing_failures=0 unexpected_failures={} pending={}",
            self.total, self.ready, self.failed, self.pending()
        );
    }
}

fn startup_counts() -> StartupCounts {
    let shared = SHARED.lock().unwrap_or_else(|error| error.into_inner());
    let mut counts = StartupCounts { total: 0, ready: 0, failed: 0, observed: false };
    if let Some(map) = shared.as_ref() {
        let warm = super::warm::active();
        for pipeline in map.values() {
            let asked = pipeline.asked.load(Ordering::Acquire) != u64::MAX;
            let retain = pipeline.retain_for_prefetch.load(Ordering::Acquire);
            if warm && !asked && !retain {
                continue;
            }
            counts.observed |= warm && asked;
            counts.total += 1;
            match pipeline.made.get() {
                Some(Some(_)) => counts.ready += 1,
                Some(None) => counts.failed += 1,
                // Nonresident graphics PSOs were either made here or matched an exact
                // blob already accepted by this driver. A requested PSO must be live.
                None if !asked && !retain && pipeline.warmed.load(Ordering::Acquire) => counts.ready += 1,
                None => {}
            }
        }
    }
    counts
}

fn startup_idle() -> bool {
    WAITING.load(Ordering::Acquire) == 0 && making_now() == 0
}

fn same_preparation(counts: StartupCounts) -> bool {
    startup_idle() && startup_counts() == counts
        && super::blobs::startup_pending_writes() == 0 && !super::created::waiting()
}

fn finish_managed_startup(acknowledged: &mut bool) -> Result<bool, String> {
    use std::io::Write as _;

    if !startup_idle() {
        return Ok(false);
    }
    let counts = startup_counts();
    if counts.failed != 0 {
        counts.result();
        return Err(format!("VI startup prepared {} of {} observed PSOs", counts.ready, counts.total));
    }
    if counts.total == 0 || counts.pending() != 0 {
        return Ok(false);
    }
    super::blobs::flush_startup_cache()?;
    if !same_preparation(counts) {
        return Ok(false);
    }
    if !super::warm::active() {
        match super::warm::record(counts.total, || same_preparation(counts)) {
            Ok(true) => {}
            Ok(false) => return Ok(false),
            Err(error) => tracing::warn!(%error, "Vi could not record reusable startup preparation"),
        }
        if !same_preparation(counts) {
            return Ok(false);
        }
    }

    counts.result();
    println!(
        "VI_STARTUP_READY completed={} pending=0 loaded={} compiled={} cached={}",
        counts.total, super::blobs::LOADED.load(Ordering::Relaxed),
        super::blobs::MADE.load(Ordering::Relaxed),
        super::blobs::PASSED_OVER.load(Ordering::Relaxed)
    );
    if !*acknowledged {
        println!("VI_PRESTART_RELEASE");
        std::io::stdout().flush().map_err(|error| error.to_string())?;
        if crate::startup::prepare_only() {
            println!("VI_PRESTART_ONLY_DONE");
            std::io::stdout().flush().map_err(|error| error.to_string())?;
            std::process::exit(0);
        }

        crate::startup::wait_for_ack()?;
        *acknowledged = true;
    }
    // The title can request another pipeline while the launcher hides its
    // preparation window. Keep the title cloaked and reuse the consumed ack.
    if !same_preparation(counts) {
        return Ok(false);
    }
    crate::startup::release_window()?;
    {
        // Retire idle burst workers before a lone gameplay request can
        // wake one of them instead of a steady worker.
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        HOLD.store(false, Ordering::Release);
        AVAILABLE.notify_all();
    }
    println!("VI_PRESTART_UI_ACKNOWLEDGED");
    std::io::stdout().flush().map_err(|error| error.to_string())?;
    Ok(true)
}

fn startup_progress() {
    let mut acknowledged = false;
    let mut quiet_since = None;
    let mut quiet_generation = 0;
    let mut last_report = Instant::now();
    let mut last_change = last_report;
    let mut previous = StartupCounts { total: 0, ready: 0, failed: 0, observed: false };
    let mut previous_optional = OptionalStartupProgress::default();
    while crate::startup::active() {
        std::thread::sleep(Duration::from_millis(250));
        if last_report.elapsed() >= Duration::from_secs(1) {
            let counts = startup_counts();
            let optional = optional_startup_progress();
            if counts != previous || optional != previous_optional {
                previous = counts;
                previous_optional = optional;
                last_change = Instant::now();
            }
            println!(
                "VI_STARTUP_PROGRESS {} of {} pipelines; pending={} loaded={} compiled={} cached={} optional_total={} optional_done={}",
                counts.ready + optional.finished(), counts.total + optional.total,
                counts.pending() + optional.total - optional.finished(), super::blobs::LOADED.load(Ordering::Relaxed),
                super::blobs::MADE.load(Ordering::Relaxed), super::blobs::PASSED_OVER.load(Ordering::Relaxed),
                optional.total, optional.finished()
            );
            last_report = Instant::now();
        }
        // Optional fills never enter the title queue. Count its idle time
        // while they run, but never release before the last optional worker
        // joins. Detect required jobs that start and finish between polls.
        let listed = LISTED_QUEUED.load(Ordering::Acquire);
        let all_required_queued = listed || optional_startup_progress().total > 0;
        if all_required_queued && startup_idle() && crate::startup::has_presentation()
            && (!super::warm::active() || startup_counts().observed)
        {
            let generation = FINISHED.load(Ordering::Acquire);
            if generation != quiet_generation {
                quiet_generation = generation;
                quiet_since = None;
            }
            let quiet = super::warm::active() || quiet_since.get_or_insert_with(Instant::now).elapsed() >= HOLD_EMPTY;
            if listed && quiet {
                match finish_managed_startup(&mut acknowledged) {
                    Ok(true) => return,
                    Ok(false) => quiet_since = None,
                    Err(error) => {
                        println!("Error: {error}");
                        std::process::exit(1);
                    }
                }
            }
        } else {
            quiet_since = None;
        }
        if last_change.elapsed() >= Duration::from_secs(10 * 60) {
            startup_counts().result();
            println!("Error: VI startup did not reach a verified quiet and presented state");
            std::process::exit(1);
        }
    }
}

/// `LARP_HIDE_PIPELINE_BANNER`: hides the top-of-screen "Compiling pipelines"
/// progress banner while keeping startup holding and background compilation intact.
fn hide_pipeline_banner() -> bool {
    static HIDE: OnceLock<bool> = OnceLock::new();
    *HIDE.get_or_init(|| {
        std::env::var("LARP_HIDE_PIPELINE_BANNER").ok().is_some_and(|v| {
            matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes")
        })
    })
}

/// Starts the thread that shows the queue's progress across the top of
/// the picture while pipelines are being made, a bar and "made / of" for
/// the batch since the queue was last empty (while the title is held, and
/// later for a batch of [`SHOWN_FROM`] or more), and that ends the hold.
fn progress() {
    /// A batch smaller than this after the hold is not shown: a handful
    /// made in play would flash the bar.
    const SHOWN_FROM: u64 = 10;
    let hide_banner = hide_pipeline_banner();
    let spawned = std::thread::Builder::new().name("larp-pipelines-progress".into()).spawn(move || {
        // What was finished when the batch began, and since when the queue is empty.
        let mut batch_from = FINISHED.load(Ordering::Relaxed);
        let mut empty_since: Option<Instant> = None;
        let mut shown: Option<(u64, u64)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let waiting = WAITING.load(Ordering::Relaxed);
            let made = FINISHED.load(Ordering::Relaxed).saturating_sub(batch_from);
            let of = made + waiting;
            let hold = HOLD.load(Ordering::Relaxed);
            if waiting == 0 {
                let since = *empty_since.get_or_insert_with(Instant::now);
                if hold && LISTED_QUEUED.load(Ordering::Relaxed) && since.elapsed() >= HOLD_EMPTY {
                    HOLD.store(false, Ordering::Relaxed);
                    AVAILABLE.notify_all();
                    sync_driver_compiler_priority(false);
                    tracing::info!(
                        made,
                        skipped_with_blob = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
                        manifest_skipped = super::manifest::SKIPPED.load(Ordering::Relaxed),
                        "pipelines: every queued one is made, the title gets its input"
                    );
                }
                if !HOLD.load(Ordering::Relaxed) {
                    batch_from = FINISHED.load(Ordering::Relaxed);
                    if shown.take().is_some() {
                        crate::overlay::hide_top();
                    }
                    continue;
                }
            } else {
                empty_since = None;
            }
            if !hide_banner && (hold || of >= SHOWN_FROM) && shown != Some((made, of)) {
                shown = Some((made, of));
                crate::overlay::show_at_top(progress_panel(made, of));
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread for their progress, the title is not held at its menu");
        HOLD.store(false, Ordering::Relaxed);
        AVAILABLE.notify_all();
    }
}

/// The progress panel: the count, and a bar under it.
fn progress_panel(made: u64, of: u64) -> crate::overlay::Panel {
    use crate::overlay::{Band, Panel, Row, Span, Tone};
    const COLUMNS: u16 = 40;
    let count = format!("{made} / {of}");
    let filled = if of == 0 { u16::MAX } else { (made * u64::from(u16::MAX) / of) as u16 };
    Panel {
        columns: COLUMNS,
        rows: vec![
            Row {
                band: Band::Plain,
                spans: vec![
                    Span { column: 0, text: "Compiling pipelines".into(), tone: Tone::Text },
                    Span { column: COLUMNS - count.len() as u16, text: count, tone: Tone::Value },
                ],
            },
            Row {
                band: Band::Meter { parts: vec![(filled, crate::overlay::accent_rgb())], mark: None, thick: 4 },
                spans: Vec::new(),
            },
        ],
    }
}

/// Title pipelines created (with shaders): graphics and mesh, compute.
static CREATED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` while frame `frame` has budget left ([`WAIT_BUDGET`]).
///
/// The frame's budget is one for all threads together: a thread that
/// waits takes what is left of it and gives back what it did not use.
/// Counted only when a wait had ended, the budget was one per thread: each
/// of the title's five recording threads began its first wait of a frame
/// with nothing counted yet and waited the whole half second, 2.5 s of
/// waiting in every frame in which pipelines were being made (several runs:
/// "2504 ms waiting for pipelines" in each such frame).
fn wait(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait in the frame's budget");
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now).
    static SPENT: Mutex<(u64, Duration)> = Mutex::new((u64::MAX, Duration::ZERO));
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.0 != frame {
            *spent = (frame, Duration::ZERO);
        }
        let left = WAIT_BUDGET.saturating_sub(spent.1);
        spent.1 += left;
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    // (A graphics pipeline takes a driver well under the budget mostly;
    // one made here can take longer, and the frame's budget is spent then.)
    if !p.computes() && claim_for_title(p) {
        make_here(p);
    } else {
        until_made(p, left);
    }
    let elapsed = started.elapsed();
    let waited = elapsed.min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == frame {
            spent.1 = spent.1.saturating_sub(left - waited);
        }
    }
    if p.lasting() {
        learn_required_wait(p, elapsed, frame);
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

/// Where a pipeline stands with the makers.
const NOT_QUEUED: u8 = 0;
/// Listed, or created by the title, and asked for by nothing yet.
const QUEUED: u8 = 1;
/// Bound by a command list and likely to be used in that list soon.
const ANTICIPATED: u8 = 2;
/// A resident base can draw while this variant uses speculative capacity.
const FALLBACK_QUAD: u8 = ANTICIPATED;
/// A draw or dispatch asks for it now ([`ready`]): ahead of the queued.
const REQUESTED: u8 = 3;
const MAKING: u8 = 4;
const MAX_ANTICIPATED: usize = 32;
// A single city block can bind more than 32 states ahead of first use.
// Keep completed objects longer without feeding any extra queued jobs.
const MAX_COMPLETED_BINDS: usize = 192;

/// Hold only a bounded number of native results from unused binds. While a
/// result is here its queue state remains MAKING, so no worker can rebuild
/// it. Either its first real request takes it, or FIFO eviction rearms it
/// for a later bind or draw.
struct CompletedAnticipation<T>(VecDeque<(Arc<Pending>, T)>);

impl<T> CompletedAnticipation<T> {
    const fn new() -> Self {
        Self(VecDeque::new())
    }

    fn hold(&mut self, pending: &Arc<Pending>, result: T) -> Option<T> {
        let release = if self.0.len() == MAX_COMPLETED_BINDS {
            self.0.pop_front().map(|(old, result)| {
                old.warmed.store(true, Ordering::Relaxed);
                old.anticipated.store(false, Ordering::Relaxed);
                old.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                result
            })
        } else {
            None
        };
        self.0.push_back((pending.clone(), result));
        release
    }

    fn take(&mut self, pending: &Arc<Pending>) -> Option<T> {
        let index = self.0.iter().position(|(owner, _)| Arc::ptr_eq(owner, pending))?;
        self.0.remove(index).map(|(_, result)| result)
    }
}

/// How far into the graphics lane [`Queue::pop`] looks for a pipeline
/// whose new shaders no other worker is compiling: a material's variants
/// run to more than 64 in the world's load.
const GRAPHICS_SCAN: usize = 256;

struct Queue {
    /// Compute pipelines, made ahead of the graphics variants: the slowest
    /// to make start with every worker free, not as the last few.
    compute_queued: VecDeque<Arc<Pending>>,
    /// Compute PSOs stay resident. Bound even completed predictions until used.
    compute_predictions: Vec<Arc<Pending>>,
    queued: VecDeque<Arc<Pending>>,
    anticipated: VecDeque<Arc<Pending>>,
    completed: CompletedAnticipation<HostPipeline>,
    requested: VecDeque<Arc<Pending>>,
    background_busy: usize,
    startup_memory: startup_memory::StartupBudget,
    started: BTreeSet<usize>,
    compiling: Vec<(usize, usize)>,
}

impl Queue {
    const fn new() -> Self {
        Self {
            compute_queued: VecDeque::new(),
            compute_predictions: Vec::new(),
            queued: VecDeque::new(),
            anticipated: VecDeque::new(),
            completed: CompletedAnticipation::new(),
            requested: VecDeque::new(),
            background_busy: 0,
            startup_memory: startup_memory::StartupBudget::new(),
            started: BTreeSet::new(),
            compiling: Vec::new(),
        }
    }

    fn anticipate(&mut self, p: &Arc<Pending>) -> Option<bool> {
        if self.anticipated.len() >= MAX_ANTICIPATED
            || p.made.get().is_some()
            || p.requested_for_use()
            || p.queue_state.load(Ordering::Relaxed) > QUEUED
        {
            return None;
        }
        p.anticipated.store(true, Ordering::Relaxed);
        self.push(p, ANTICIPATED)
    }

    /// Let a new PSO become resident before its first bind.
    /// Actual binds and demands still go ahead of these predictions.
    fn anticipate_creation(&mut self, p: &Arc<Pending>) -> Option<bool> {
        if p.made.get().is_some() || p.requested_for_use()
            || p.queue_state.load(Ordering::Relaxed) != NOT_QUEUED
        {
            return None;
        }
        if p.computes() {
            if self.compute_predictions.len() >= MAX_ANTICIPATED {
                self.compute_predictions.retain(|job| !job.requested_for_use() && !matches!(job.made.get(), Some(None)));
                if self.compute_predictions.len() >= MAX_ANTICIPATED {
                    return None;
                }
            }
            self.compute_predictions.push(Arc::clone(p));
        } else {
            if self.queued.len() >= MAX_ANTICIPATED {
                return None;
            }
            p.anticipated.store(true, Ordering::Relaxed);
        }
        self.push(p, QUEUED)
    }

    /// Queues a pipeline, or puts a queued one among those asked for.
    /// Returns whether it is new to the queue, or `None` if nothing changed.
    fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        match priority {
            REQUESTED => self.requested.push_back(p.clone()),
            ANTICIPATED => self.anticipated.push_back(p.clone()),
            _ if p.computes() => self.compute_queued.push_back(p.clone()),
            _ => self.queued.push_back(p.clone()),
        }
        Some(prev == NOT_QUEUED)
    }

    fn pop(&mut self, speculate: bool) -> Option<Arc<Pending>> {
        fn take(queue: &mut VecDeque<Arc<Pending>>, priority: u8) -> Option<Arc<Pending>> {
            std::iter::from_fn(|| queue.pop_front()).find(|p| p.queue_state.load(Ordering::Relaxed) == priority)
        }
        // Ignore an entry promoted by a later request or claimed since it was queued.
        let p = take(&mut self.requested, REQUESTED).or_else(|| {
            if !speculate {
                return None;
            }
            take(&mut self.anticipated, ANTICIPATED)
                .or_else(|| take(&mut self.compute_queued, QUEUED))
                .or_else(|| self.pop_graphics())
        })?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        let owner = Arc::as_ptr(&p) as usize;
        for key in p.stage_keys() {
            if self.started.insert(key) {
                self.compiling.push((owner, key));
            }
        }
        Some(p)
    }

    fn done(&mut self, p: &Arc<Pending>) {
        let owner = Arc::as_ptr(p) as usize;
        self.compiling.retain(|&(pipeline, _)| pipeline != owner);
    }

    /// The first queued graphics pipeline none of whose shaders another
    /// worker is compiling for the first time, within [`GRAPHICS_SCAN`] of
    /// the front; else the front one (larpcity/larp#4434: -14% cold CPU).
    fn pop_graphics(&mut self) -> Option<Arc<Pending>> {
        while self.queued.front().is_some_and(|p| p.queue_state.load(Ordering::Relaxed) != QUEUED) {
            self.queued.pop_front();
        }
        let compiling = &self.compiling;
        let at = if compiling.is_empty() {
            0
        } else {
            self.queued
                .iter()
                .take(GRAPHICS_SCAN)
                .position(|p| {
                    p.queue_state.load(Ordering::Relaxed) == QUEUED
                        && !p.stage_keys().any(|k| compiling.iter().any(|&(_, c)| c == k))
                })
                .unwrap_or(0)
        };
        self.queued.remove(at)
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();
static OPTIONAL_SLOT_AVAILABLE: Condvar = Condvar::new();

/// Start work on bind even if this PSO has never been compiled or seen before.
/// Only actual draws and dispatches can use the reserved request capacity.
pub(crate) fn anticipate(p: &Arc<Pending>) {
    if !crate::startup::handed_off() || bulk_building() || p.made.get().is_some() || p.requested_for_use()
        || p.queue_state.load(Ordering::Relaxed) > QUEUED
        || p.shaders.is_empty() || super::skipped_shader(&p.shaders).is_some() || !workers()
    {
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    notify_queued(queue.anticipate(p));
}

fn anticipate_creation(p: &Arc<Pending>) -> bool {
    if p.shaders.is_empty() || super::skipped_shader(&p.shaders).is_some() || !workers() {
        return false;
    }
    let change = {
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let change = queue.anticipate_creation(p);
        notify_queued(change);
        change
    };
    if change.is_some() {
        tracing::debug!(key = %p.key, compute = p.computes(), "Vi queues a PSO at its first title creation");
    }
    change.is_some()
}

fn notify_queued(change: Option<bool>) {
    if let Some(new) = change {
        if new {
            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        if !bulk_building() && !crate::startup::handed_off() {
            AVAILABLE.notify_all();
        } else {
            AVAILABLE.notify_one();
        }
    }
}

/// Queues `p`, or puts it ahead of the queued for a draw that asks. Queue
/// changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    // An ask looks under the lock ([`Queue::push`]): a worker may be about
    // to release the pipeline it is making ([`Pending::make`]).
    if priority != REQUESTED && p.queue_state.load(Ordering::Relaxed) >= priority {
        return;
    }
    if !start_in_background(p, priority)
        && p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED
    {
        p.make();
    }
}

fn start_in_background(p: &Arc<Pending>, priority: u8) -> bool {
    if !workers() {
        return false;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if p.anticipated.load(Ordering::Relaxed)
        && (priority == REQUESTED || p.requested_for_use())
        && let Some(pipeline) = queue.completed.take(p)
    {
        p.keep_for_draw(pipeline);
        return true;
    }
    notify_queued(queue.push(p, priority));
    true
}

/// A pending compile keeps its assigned capacity until the driver returns.
enum WorkPermit {
    Startup,
    Gameplay,
}

impl Drop for WorkPermit {
    fn drop(&mut self) {
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        match self {
            Self::Startup => {
                queue.startup_memory.active -= 1;
                OPTIONAL_SLOT_AVAILABLE.notify_one();
            }
            Self::Gameplay => queue.background_busy -= 1,
        }
        AVAILABLE.notify_one();
    }
}

fn memory_status() -> Option<startup_memory::MemoryStatus> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: status is writable and its length identifies the initialized structure.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(startup_memory::MemoryStatus {
        total: status.ullTotalPhys,
        physical: status.ullAvailPhys,
        commit: status.ullAvailPageFile,
    })
}

fn optional_startup_slot() -> WorkPermit {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    while queue.requested.iter().any(|p| p.queue_state.load(Ordering::Relaxed) == REQUESTED)
        || !queue.startup_memory.has_slot(Instant::now(), memory_status)
    {
        queue = OPTIONAL_SLOT_AVAILABLE.wait_timeout(queue, startup_memory::SAMPLE_INTERVAL)
            .unwrap_or_else(|e| e.into_inner()).0;
    }
    queue.startup_memory.active += 1;
    WorkPermit::Startup
}

/// How many pipeline workers may run concurrently during active gameplay
/// (`!bulk_building()`): `(logical / 6).clamp(1, 3)` (MiniXS #501 â€” 2 on 6C/12T),
/// overrideable via `LARP_IN_WORLD_PIPELINE_WORKERS`.
fn in_world_worker_cap() -> usize {
    static CAP: OnceLock<usize> = OnceLock::new();
    *CAP.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
        let default = (logical / 6).clamp(1, 3);
        let cap = std::env::var("LARP_IN_WORLD_PIPELINE_WORKERS")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .map(|n| n.max(1))
            .unwrap_or(default);
        tracing::info!(in_world_cap = cap, logical, "host pipeline workers: in-world concurrency cap");
        cap
    })
}

fn in_world_requested_cap() -> usize {
    static CAP: OnceLock<usize> = OnceLock::new();
    *CAP.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
        (logical / 3).clamp(2, 3).max(in_world_worker_cap())
    })
}

/// Whether burst worker `index` leaves once the startup menu hold ends
/// (`index >= steady && !holding`).
fn leaves(index: usize, steady: usize, holding: bool) -> bool {
    index >= steady && !holding
}

// A driver cache hit can still block behind an unrelated cold creation.
// Reuse the once-per-second RAM/commit sample, never query the OS under
// QUEUE. Always let a requested PSO use all the existing worker slots.
fn gameplay_admission(busy: usize, slots: usize, tight: bool) -> (bool, bool) {
    let speculative = if tight { 1 } else { slots.saturating_sub(1).max(1) };
    (busy < slots, busy < speculative && busy < slots)
}

fn next(worker: usize, steady: usize, background_slots: usize) -> Option<(Arc<Pending>, Option<WorkPermit>)> {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let cap = in_world_worker_cap();
    let req_cap = in_world_requested_cap();
    loop {
        let background = crate::startup::handed_off();
        let startup = !background && (crate::startup::active() || bulk_building());
        if leaves(worker, steady, startup || holding_input()) {
            return None;
        }
        if startup && !queue.startup_memory.has_slot(Instant::now(), memory_status) {
            // Wait before removing a job so either active worker can take a
            // newly requested pipeline ahead of the remaining bulk work.
            queue = AVAILABLE.wait_timeout(queue, startup_memory::SAMPLE_INTERVAL)
                .unwrap_or_else(|e| e.into_inner()).0;
            continue;
        }
        // A backlog of long prefetch compiles must leave capacity for the
        // next demanded pipeline. A single-slot machine still makes progress.
        let (available, speculate) = if background {
            gameplay_admission(queue.background_busy, background_slots, crate::heaps::upload_pressure())
        } else {
            (startup || worker < req_cap, startup || worker < cap)
        };
        if available && let Some(p) = queue.pop(speculate)
        {
            let permit = if background {
                queue.background_busy += 1;
                Some(WorkPermit::Gameplay)
            } else if startup {
                queue.startup_memory.active += 1;
                Some(WorkPermit::Startup)
            } else {
                None
            };
            return Some((p, permit));
        }
        queue = AVAILABLE.wait(queue).unwrap_or_else(|e| e.into_inner());
    }
}

#[cfg(test)]
mod queue_tests {
    use super::*;

    #[test]
    fn memory_pressure_limits_only_speculative_gameplay_work() {
        for slots in 1..=8 {
            for busy in 0..=slots {
                let (demand, background) = gameplay_admission(busy, slots, true);
                assert_eq!(demand, busy < slots);
                assert_eq!(background, busy == 0);
                assert_eq!(gameplay_admission(busy, slots, false),
                    (demand, busy < slots.saturating_sub(1).max(1)));
            }
        }
        assert_eq!(gameplay_admission(0, 0, true), (false, false));
    }

    #[test]
    fn exact_reserved_object_consumed_once_without_substitution() {
        let map = HashMap::from([("a".to_string(), Mutex::new(Some(42)))]);
        assert_eq!(consume_hint(&map, "b"), None);
        assert_eq!(consume_hint(&map, "a"), Some(42));
        assert_eq!(consume_hint(&map, "a"), None);
    }

    #[test]
    fn warm_compute_is_counted_but_leaves_graphics_and_live_requests_first() {
        let cs = super::super::shader("compute", b"test: warm compute");
        let compute = Arc::new(Pending::new(vec![cs], None));
        let graphics = Arc::new(Pending::new(Vec::new(), None));
        let demand = Arc::new(Pending::new(Vec::new(), None));
        assert_eq!(startup_retention(&compute, false, false), None);
        assert_eq!(startup_retention(&graphics, false, true), Some(QUEUED));
        assert_eq!(startup_retention(&graphics, true, false), None);
        let mut queue = Queue::new();
        assert_eq!(queue.push(&compute, startup_retention(&compute, true, false).unwrap()), Some(true));
        assert_eq!(queue.push(&graphics, startup_retention(&graphics, true, true).unwrap()), Some(true));
        assert_eq!(queue.push(&demand, REQUESTED), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &demand));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &graphics));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &compute));
        assert!(queue.pop(true).is_none());
    }

    #[test]
    fn new_compute_creation_can_start_early_without_taking_demand_capacity() {
        let shader = super::super::shader("compute", b"test: new compute creation");
        let mut queue = Queue::new();
        let jobs: Vec<_> = (0..=MAX_ANTICIPATED)
            .map(|_| Arc::new(Pending::new(vec![shader.clone()], None)))
            .collect();
        for job in &jobs[..MAX_ANTICIPATED] {
            assert_eq!(queue.anticipate_creation(job), Some(true));
        }
        assert_eq!(queue.anticipate_creation(&jobs[MAX_ANTICIPATED]), None);
        assert!(queue.pop(false).is_none());
        assert_eq!(queue.push(&jobs[1], REQUESTED), Some(false));
        assert!(Arc::ptr_eq(&queue.pop(false).unwrap(), &jobs[1]));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &jobs[0]));
        // Compute PSOs stay resident. Draining the queue must not allow an
        // unbounded number of never-used predictions into memory.
        assert_eq!(queue.anticipate_creation(&jobs[MAX_ANTICIPATED]), None);
        first_ask(&jobs[1], 42);
        assert_eq!(queue.anticipate_creation(&jobs[MAX_ANTICIPATED]), Some(true));
    }

    #[test]
    fn recording_dependency_keeps_first_deadline_and_treats_failure_as_terminal() {
        let p = Arc::new(Pending::new(Vec::new(), None));
        let mut queue = Queue::new();
        assert_eq!(queue.anticipate_creation(&p), Some(true));
        p.recording_ask(40, 100_000);
        assert_eq!(queue.push(&p, REQUESTED), Some(false));
        assert!(Arc::ptr_eq(&queue.pop(false).unwrap(), &p));
        let dependency = super::super::RecordingDependency(p.clone());
        p.recording_ask(41, 106_000);
        assert_eq!(p.asked.load(Ordering::Relaxed), 40);
        assert_eq!(dependency.key(), p.key());
        assert!(!dependency.complete());
        assert!(!p.overdue_at(107_999));
        assert!(p.overdue_at(108_000));
        assert_eq!(queue.push(&p, REQUESTED), None);
        assert!(queue.pop(true).is_none());
        assert!(p.made.set(None).is_ok());
        assert!(dependency.complete());
        assert!(!dependency.overdue());
        assert!(!request_recording(&p));
    }

    #[test]
    fn quad_with_base_fallback_leaves_the_reserved_slot_free() {
        let base = Arc::new(Pending::new(Vec::new(), None));
        let quad = Arc::new(Pending::quad_of(&base));
        let mut queue = Queue::new();
        assert_eq!(queue.push(&quad, FALLBACK_QUAD), Some(true));
        assert!(queue.pop(false).is_none());
        assert_eq!(queue.push(&base, REQUESTED), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(false).unwrap(), &base));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &quad));
    }

    #[test]
    fn new_graphics_pipeline_can_start_at_creation_without_a_learned_key() {
        let fresh = Arc::new(Pending::new(Vec::new(), None));
        let bound = Arc::new(Pending::new(Vec::new(), None));
        let mut queue = Queue::new();
        assert_eq!(queue.anticipate_creation(&fresh), Some(true));
        assert_eq!(queue.anticipate_creation(&fresh), None);
        assert!(fresh.anticipated.load(Ordering::Relaxed));
        assert!(queue.pop(false).is_none());
        assert_eq!(queue.anticipate(&bound), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &bound));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &fresh));
    }

    #[test]
    fn creation_speculation_is_bounded_and_binding_promotes_it() {
        let mut queue = Queue::new();
        let jobs: Vec<_> = (0..=MAX_ANTICIPATED)
            .map(|_| Arc::new(Pending::new(Vec::new(), None)))
            .collect();
        for job in &jobs[..MAX_ANTICIPATED] {
            assert_eq!(queue.anticipate_creation(job), Some(true));
        }
        assert_eq!(queue.anticipate_creation(&jobs[MAX_ANTICIPATED]), None);
        assert_eq!(queue.anticipate(&jobs[MAX_ANTICIPATED - 1]), Some(false));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &jobs[MAX_ANTICIPATED - 1]));
        assert_eq!(queue.push(&jobs[MAX_ANTICIPATED], REQUESTED), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(false).unwrap(), &jobs[MAX_ANTICIPATED]));
    }

    #[test]
    fn fresh_and_cached_binds_share_prediction_and_can_be_promoted() {
        let fresh = Arc::new(Pending::new(Vec::new(), None));
        let cached = Arc::new(Pending::new(Vec::new(), None));
        cached.warmed.store(true, Ordering::Relaxed);
        let mut queue = Queue::new();

        assert_eq!(queue.anticipate(&fresh), Some(true));
        assert_eq!(queue.anticipate(&cached), Some(true));
        assert_eq!(queue.anticipate(&fresh), None);
        assert!(queue.pop(false).is_none());

        assert_eq!(queue.push(&cached, REQUESTED), Some(false));
        assert!(Arc::ptr_eq(&queue.pop(false).unwrap(), &cached));
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &fresh));
        assert!(queue.pop(true).is_none());
    }

    #[test]
    fn abandoned_binds_do_not_exhaust_the_prediction_budget() {
        let mut queue = Queue::new();
        let predictions: Vec<_> = (0..MAX_ANTICIPATED)
            .map(|_| Arc::new(Pending::new(Vec::new(), None)))
            .collect();
        for prediction in &predictions {
            assert_eq!(queue.anticipate(prediction), Some(true));
        }
        let next = Arc::new(Pending::new(Vec::new(), None));
        assert_eq!(queue.anticipate(&next), None);
        assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), &predictions[0]));
        assert_eq!(queue.anticipate(&next), Some(true));
        assert_eq!(queue.anticipated.len(), MAX_ANTICIPATED);
    }

    #[test]
    fn completed_bind_is_reused_and_eviction_rearms_the_queue() {
        let mut queue = Queue::new();
        let mut completed = CompletedAnticipation::new();
        let predictions: Vec<_> = (0..=MAX_COMPLETED_BINDS)
            .map(|_| Arc::new(Pending::new(Vec::new(), None)))
            .collect();
        for (index, pending) in predictions.iter().enumerate() {
            assert_eq!(queue.anticipate(pending), Some(true));
            assert!(Arc::ptr_eq(&queue.pop(true).unwrap(), pending));
            assert_eq!(completed.hold(pending, index), (index == MAX_COMPLETED_BINDS).then_some(0));
        }

        assert_eq!(completed.0.len(), MAX_COMPLETED_BINDS);
        assert_eq!(completed.take(&predictions[0]), None);
        assert!(predictions[0].warmed.load(Ordering::Relaxed));
        assert_eq!(queue.anticipate(&predictions[0]), Some(true));

        let kept = &predictions[1];
        assert_eq!(queue.push(kept, REQUESTED), None);
        assert_eq!(completed.take(kept), Some(1));
        assert_eq!(completed.take(kept), None);
        assert!(queue.pop(false).is_none());
    }

    #[test]
    fn stalled_speculation_does_not_prevent_admitting_required_work() {
        use std::sync::mpsc;

        let queue = Mutex::new(Queue::new());
        let speculative = Arc::new(Pending::new(Vec::new(), None));
        let required = Arc::new(Pending::new(Vec::new(), None));
        assert_eq!(queue.lock().unwrap().anticipate(&speculative), Some(true));

        let (began, running) = mpsc::channel();
        let (finished, release) = mpsc::channel();
        std::thread::scope(|scope| {
            let queue = &queue;
            scope.spawn(move || {
                let job = queue.lock().unwrap().pop(true).unwrap();
                assert!(Arc::ptr_eq(&job, &speculative));
                began.send(()).unwrap();
                let _ = release.recv_timeout(Duration::from_secs(2));
            });
            running.recv().unwrap();
            let admitted = {
                let mut queue = queue.lock().unwrap();
                queue.push(&required, REQUESTED);
                queue.pop(false)
            };
            finished.send(()).unwrap();
            assert!(Arc::ptr_eq(&admitted.unwrap(), &required));
        });
    }
}

/// Installed physical RAM in GiB (rounded down), or `None` if unavailable.
fn total_ram_gib() -> Option<u64> {
    memory_status().filter(|m| m.total > 0).map(|m| m.total.div_ceil(1 << 30))
}

/// The most pipeline workers a PC's physical memory lets compile concurrently
/// (~400â€“600 MB driver working set each; 32 GiB capped at 8 so PCs with
/// background apps open do not exhaust physical RAM and thrash the pagefile, #239).
fn memory_cap(ram_gib: Option<u64>) -> usize {
    match ram_gib {
        Some(gb) if gb <= 16 => 4,
        Some(gb) if gb <= 24 => 6,
        Some(gb) if gb <= 32 => 8,
        Some(gb) if gb <= 64 => 16,
        Some(_) => 24,
        None => 8,
    }
}

/// Steady worker count: three quarters of logical processors, capped by RAM.
fn default_workers_for(logical: usize, ram_gib: Option<u64>) -> usize {
    (logical * 3 / 4).clamp(2, 24).min(memory_cap(ram_gib)).max(2)
}

/// Startup menu-hold burst worker count: up to 100% of logical processors
/// (capped at 24 and by RAM) while the title waits at its menu; extra workers
/// past `steady` exit once the hold ends (`larpcity/larp`).
fn hold_workers_for(logical: usize, ram_gib: Option<u64>) -> usize {
    logical.clamp(2, 24).min(memory_cap(ram_gib)).max(default_workers_for(logical, ram_gib))
}

/// Existing engine-wide overrides still set both counts. The VI launcher's
/// startup preference only controls admission until the window is released.
fn worker_counts_for(
    logical: usize,
    ram_gib: Option<u64>,
    managed: bool,
    get: impl Fn(&str) -> Option<String>,
) -> (usize, usize, Option<usize>) {
    let env_val = get("LARP_PIPELINE_WORKERS")
        .or_else(|| get("LARP_PRELOAD_THREADS"))
        .or_else(|| get("LARP_PRELOAD_CPU"));
    let asked = match env_val.as_deref().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("low") => Some((logical / 4).max(1)),
        Some("medium" | "med") => Some((logical / 2).max(2)),
        Some("high") => Some((logical * 3 / 4).clamp(2, 24)),
        Some("max" | "full") => Some(logical.clamp(2, 32)),
        Some(n) => n.parse::<usize>().ok().map(|v| v.clamp(1, 32)),
        None => None,
    };
    if let Some(n) = asked {
        return (n, n, None);
    }
    let steady = default_workers_for(logical, ram_gib);
    if managed && let Some(n) = get("LARP_PIPELINE_THREADS").and_then(|s| s.trim().parse::<usize>().ok()) {
        let limit = n.clamp(1, logical.max(1)).min(startup_memory::burst_cap(ram_gib));
        return (steady, limit, Some(limit));
    }
    (steady, hold_workers_for(logical, ram_gib), None)
}

fn worker_count(logical: usize) -> (usize, usize) {
    let ram_gib = total_ram_gib();
    let (workers, while_held, startup_limit) = worker_counts_for(
        logical, ram_gib, crate::startup::active(), |name| std::env::var(name).ok(),
    );
    if let Some(limit) = startup_limit {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).startup_memory.request_threads(limit);
    }
    tracing::info!(workers, while_held, logical, ram_gib = ?ram_gib, "host pipeline workers: started");
    // A small startup request must leave the steady pool intact for gameplay.
    (workers, workers.max(while_held))
}

const COMMIT_LOW_BYTES: u64 = 2 << 30;
/// The workers that keep compiling while memory headroom is low.
const THROTTLED_WORKERS: usize = 2;

/// How many of `max_threads` offline compile threads (`larp` `translate` /
/// `prepare-shaders --pipelines`) may compile at once with
/// `commit_headroom` bytes left: all of them when it is not known or at
/// [`COMMIT_LOW_BYTES`] and over, [`THROTTLED_WORKERS`] under it, as a
/// run's bulk compile ([`startup_memory::StartupBudget`]). Never none.
pub(crate) fn effective_compile_slots(max_threads: usize, commit_headroom: Option<u64>) -> usize {
    let max = max_threads.max(1);
    match commit_headroom {
        Some(headroom) if headroom < COMMIT_LOW_BYTES => max.min(THROTTLED_WORKERS),
        _ => max,
    }
}

/// Whether bulk startup/loading pipeline compilation is active (menu hold or
/// render-phase wait, before gameplay). During bulk builds workers run at
/// normal priority so Alt-Tabbing to another app (like a browser) does not
/// starve or EcoQoS-throttle compilation; during gameplay they drop back to
/// below-normal so stray compiles never preempt title render/audio threads.
/// The blob writers follow it too (`super::blobs`).
pub(super) fn bulk_building() -> bool {
    crate::startup::active() || HOLD.load(Ordering::Relaxed) || AT_PHASES.load(Ordering::Relaxed)
}

/// Opts a pipeline compile worker out of Windows 11 EcoQoS thread power
/// throttling so unfocused/Alt-Tabbed pipeline builds keep full CPU clocks.
fn disable_worker_power_throttling() {
    // SAFETY: plain call on our own thread; `state` outlives the call.
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadInformation, THREAD_POWER_THROTTLING_CURRENT_VERSION,
            THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE,
            ThreadPowerThrottling,
        };
        let state = THREAD_POWER_THROTTLING_STATE {
            Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        let _ = SetThreadInformation(
            GetCurrentThread(),
            ThreadPowerThrottling,
            (&raw const state).cast(),
            size_of_val(&state) as u32,
        );
    }
}

/// Keeps a pipeline worker (or a blob writer, `super::blobs`) at
/// `THREAD_PRIORITY_NORMAL` during bulk startup /
/// loading builds (`bulk == true`) and `THREAD_PRIORITY_BELOW_NORMAL` during
/// gameplay (`bulk == false`), avoiding redundant syscalls in steady state.
pub(super) fn sync_worker_priority(bulk: bool, current_bulk: &mut Option<bool>) {
    if *current_bulk == Some(bulk) {
        return;
    }
    *current_bulk = Some(bulk);
    // SAFETY: a plain call on our own thread.
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
            THREAD_PRIORITY_NORMAL,
        };
        let prio = if bulk { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_BELOW_NORMAL };
        let _ = SetThreadPriority(GetCurrentThread(), prio);
    }
}

/// Opt-in driver shader compiler thread throttling (`LARP_THROTTLE_NV_COMPILER=1`).
/// Disabled by default: lowering `"D3D Background Thread 0..N"` below `NORMAL`
/// causes multi-second priority-inversion stalls whenever `larp-list-*` waits
/// synchronously inside `CreateGraphicsPipelineState`.
fn sync_driver_compiler_priority(bulk: bool) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| {
        std::env::var("LARP_THROTTLE_NV_COMPILER")
            .is_ok_and(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("on"))
    }) {
        return;
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        use std::collections::HashMap;
        use std::ffi::c_void;
        use std::sync::atomic::AtomicU64;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
            Thread32Next,
        };
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
        use windows_sys::Win32::System::ProcessStatus::{K32GetModuleInformation, MODULEINFO};
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetCurrentProcessId, OpenThread, SetThreadPriority,
            THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL,
            THREAD_QUERY_LIMITED_INFORMATION, THREAD_SET_LIMITED_INFORMATION,
        };

        #[link(name = "ntdll", kind = "raw-dylib")]
        unsafe extern "system" {
            fn NtQueryInformationThread(
                thread: *mut c_void,
                class: u32,
                info: *mut c_void,
                len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }

        #[link(name = "kernelbase", kind = "raw-dylib")]
        unsafe extern "system" {
            fn GetThreadDescription(thread: *mut c_void, description: *mut *mut u16) -> i32;
        }

        // Throttle periodic sweeps to at most once every 5s when the state didn't change.
        static LAST_STATE: AtomicU8 = AtomicU8::new(u8::MAX);
        static LAST_SWEEP_MS: AtomicU64 = AtomicU64::new(0);
        static LAST_CHANGED: AtomicUsize = AtomicUsize::new(0);
        static START: OnceLock<Instant> = OnceLock::new();
        let now_ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
        let want_state = u8::from(bulk);
        let prev_state = LAST_STATE.load(Ordering::Relaxed);
        let prev_ms = LAST_SWEEP_MS.load(Ordering::Relaxed);
        if prev_state == want_state && now_ms.saturating_sub(prev_ms) < 5_000 {
            return;
        }
        LAST_SWEEP_MS.store(now_ms, Ordering::Relaxed);
        LAST_STATE.store(want_state, Ordering::Relaxed);

        let module_range = |name: &std::ffi::CStr| -> Option<(usize, usize)> {
            // SAFETY: querying module bounds in our own process.
            unsafe {
                let h = GetModuleHandleA(name.as_ptr().cast());
                if h.is_null() {
                    return None;
                }
                let mut mi: MODULEINFO = std::mem::zeroed();
                if K32GetModuleInformation(
                    GetCurrentProcess(),
                    h,
                    &mut mi,
                    size_of::<MODULEINFO>() as u32,
                ) == 0
                {
                    return None;
                }
                let base = mi.lpBaseOfDll as usize;
                Some((base, base.saturating_add(mi.SizeOfImage as usize)))
            }
        };

        let nvcomp = module_range(c"nvgpucomp64.dll");
        let nvwgf = module_range(c"nvwgf2umx.dll");

        // Enumerate all threads belonging to our own process via ToolHelp32.
        let me = unsafe { GetCurrentProcessId() };
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return;
        }
        let mut tids: Vec<u32> = Vec::with_capacity(128);
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        if unsafe { Thread32First(snap, &mut entry) } != 0 {
            loop {
                if entry.th32OwnerProcessID == me && entry.th32ThreadID != 0 {
                    tids.push(entry.th32ThreadID);
                }
                entry.dwSize = size_of::<THREADENTRY32>() as u32;
                if unsafe { Thread32Next(snap, &mut entry) } == 0 {
                    break;
                }
            }
        }
        unsafe { CloseHandle(snap) };

        // UTF-16 prefix for "D3D Background Thread" (D3D12Core.dll background shader compiler pool).
        const D3D_BG_PREFIX: &[u16] = &[
            b'D' as u16, b'3' as u16, b'D' as u16, b' ' as u16,
            b'B' as u16, b'a' as u16, b'c' as u16, b'k' as u16,
            b'g' as u16, b'r' as u16, b'o' as u16, b'u' as u16,
            b'n' as u16, b'd' as u16, b' ' as u16, b'T' as u16,
            b'h' as u16, b'r' as u16, b'e' as u16, b'a' as u16,
            b'd' as u16,
        ];

        // Inspect thread descriptions ("D3D Background Thread *") and Win32 start addresses.
        const THREAD_QUERY_SET_WIN32_START_ADDRESS: u32 = 9;
        let mut direct_targets: Vec<u32> = Vec::new();
        let mut d3d_bg_count = 0usize;
        let mut nvwgf_by_start: HashMap<usize, Vec<u32>> = HashMap::new();
        for tid in tids {
            // SAFETY: querying description and start address of a thread in our own process.
            let h = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid) };
            if h.is_null() {
                continue;
            }
            let mut desc_ptr: *mut u16 = std::ptr::null_mut();
            let mut matched_desc = false;
            if unsafe { GetThreadDescription(h, &mut desc_ptr) } >= 0 && !desc_ptr.is_null() {
                // SAFETY: GetThreadDescription returns a NUL-terminated UTF-16 string.
                unsafe {
                    let mut len = 0usize;
                    while len < D3D_BG_PREFIX.len() && *desc_ptr.add(len) != 0 {
                        len += 1;
                    }
                    if len == D3D_BG_PREFIX.len()
                        && std::slice::from_raw_parts(desc_ptr, len) == D3D_BG_PREFIX
                    {
                        matched_desc = true;
                    }
                    LocalFree(desc_ptr.cast());
                }
            }
            if matched_desc {
                unsafe { CloseHandle(h) };
                direct_targets.push(tid);
                d3d_bg_count += 1;
                continue;
            }
            let mut start_addr = 0usize;
            let st = unsafe {
                NtQueryInformationThread(
                    h,
                    THREAD_QUERY_SET_WIN32_START_ADDRESS,
                    (&raw mut start_addr).cast(),
                    size_of::<usize>() as u32,
                    std::ptr::null_mut(),
                )
            };
            unsafe { CloseHandle(h) };
            if st < 0 || start_addr == 0 {
                continue;
            }
            if nvcomp.is_some_and(|(lo, hi)| start_addr >= lo && start_addr < hi) {
                direct_targets.push(tid);
            } else if nvwgf.is_some_and(|(lo, hi)| start_addr >= lo && start_addr < hi) {
                nvwgf_by_start.entry(start_addr).or_default().push(tid);
            }
        }
        for (_addr, group) in nvwgf_by_start {
            if group.len() >= 3 {
                direct_targets.extend(group);
            }
        }
        if direct_targets.is_empty() {
            return;
        }
        static IN_WORLD_PRIO: OnceLock<i32> = OnceLock::new();
        let in_world_prio = *IN_WORLD_PRIO.get_or_init(|| {
            std::env::var("LARP_NV_COMPILER_PRIO")
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .map(|p| p.clamp(-15, 0))
                .unwrap_or(THREAD_PRIORITY_BELOW_NORMAL)
        });
        let target_prio = if bulk { THREAD_PRIORITY_NORMAL } else { in_world_prio };
        let mut changed = 0usize;
        for tid in direct_targets {
            let h = unsafe { OpenThread(THREAD_SET_LIMITED_INFORMATION, 0, tid) };
            if !h.is_null() {
                if unsafe { SetThreadPriority(h, target_prio) } != 0 {
                    changed += 1;
                }
                unsafe { CloseHandle(h) };
            }
        }
        let prev_changed = LAST_CHANGED.swap(changed, Ordering::Relaxed);
        if changed > 0 && (prev_state != want_state || prev_changed != changed) {
            tracing::info!(
                threads = changed,
                d3d_bg = d3d_bg_count,
                bulk,
                priority = target_prio,
                "D3D12/NVIDIA driver shader compiler pool priority adjusted"
            );
        }
    }
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
        let (steady, workers) = worker_count(logical);
        let background = Arc::new(worker_cpu::BackgroundPlan::detect(logical));
        for i in 0..workers {
            let background = background.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("larp-pipelines-{i}"))
                .spawn(move || {
                    disable_worker_power_throttling();
                    super::blobs::waits_for_room();
                    let worker = worker_cpu::WorkerThread::current();
                    let mut current_bulk = None;
                    let mut scheduled_background = false;
                    sync_worker_priority(crate::startup::active() || bulk_building(), &mut current_bulk);
                    loop {
                        let asked = Instant::now();
                        let Some((p, permit)) = next(i, steady, background.slots.min(steady)) else {
                            WORKERS.fetch_sub(1, Ordering::Relaxed);
                            return;
                        };
                        let bulk = bulk_building();
                        if !bulk {
                            sync_driver_compiler_priority(false);
                        }
                        let in_background = matches!(permit, Some(WorkPermit::Gameplay)) && !bulk;
                        if in_background != scheduled_background {
                            background.apply(in_background);
                            scheduled_background = in_background;
                        }
                        sync_worker_priority(bulk, &mut current_bulk);
                        let began = Instant::now();
                        BUSY.fetch_add(1, Ordering::Relaxed);
                        {
                            let _registered = worker.as_ref().filter(|_| in_background).map(|worker| p.register_worker(worker));
                            p.make();
                        }
                        if worker.as_ref().is_some_and(|worker| worker.take_restore()) {
                            background.apply(in_background);
                            current_bulk = None;
                            sync_worker_priority(bulk, &mut current_bulk);
                        }
                        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).done(&p);
                        learn_gameplay_completion(&p);
                        BUSY.fetch_sub(1, Ordering::Relaxed);
                        let ns = |d: Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
                        WORKER_NS[0].fetch_add(ns(began - asked), Ordering::Relaxed);
                        WORKER_NS[1].fetch_add(ns(began.elapsed()), Ordering::Relaxed);
                        finished();
                        drop(permit);
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "host pipeline workers: one not started");
            } else {
                WORKERS.fetch_add(1, Ordering::Relaxed);
                running = true;
            }
        }
        running
    })
}

/// The workers' time since the start, in ns: waiting for a pipeline to
/// make, and making them (of which the translations' and the host's are
/// `TRANSLATION_NS` and the blobs' counts). Read by [`say_drained`].
static WORKER_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: the "host pipelines: all made" line, after
/// a batch of 10 or more.
fn say_drained() {
    use super::blobs::{LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::debug!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed),
            kept_for_draws = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
            kept_compute = KEPT_COMPUTE.load(Ordering::Relaxed),
            released_unasked = RELEASED.load(Ordering::Relaxed),
            not_made_blob_on_disk = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
            manifest_skipped = super::manifest::SKIPPED.load(Ordering::Relaxed),
            lasting_waits_kept = KEPT[0].load(Ordering::Relaxed),
            lasting_waits_lost = KEPT[1].load(Ordering::Relaxed),
            lasting_wait_ms = KEPT_MS.load(Ordering::Relaxed),
            created_graphics = CREATED[0].load(Ordering::Relaxed),
            created_compute = CREATED[1].load(Ordering::Relaxed),
            short_wait_episodes = SHORT[0].load(Ordering::Relaxed),
            short_wait_episode_ms = SHORT[1].load(Ordering::Relaxed),
            watchdog_feeds = FEEDS.load(Ordering::Relaxed),
            resident_gb = format_args!("{:.1}", crate::host::private_resident() as f64 / 1e9),
            workers_waiting_s = WORKER_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            workers_making_s = WORKER_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            translating_s = super::TRANSLATION_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            waiting_for_translations_s =
                super::TRANSLATION_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            "host pipelines: all made"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn offline_compile_slots_follow_the_bulk_throttle() {
        // Not known, or at the throttle's line and over: every thread.
        assert_eq!(effective_compile_slots(24, None), 24);
        assert_eq!(effective_compile_slots(24, Some(64 * GIB)), 24);
        assert_eq!(effective_compile_slots(24, Some(COMMIT_LOW_BYTES)), 24);
        // Under it: as many as a throttled run keeps compiling.
        assert_eq!(effective_compile_slots(24, Some(COMMIT_LOW_BYTES - 1)), THROTTLED_WORKERS);
        assert_eq!(effective_compile_slots(24, Some(0)), THROTTLED_WORKERS);
        // Never more than asked, never none.
        assert_eq!(effective_compile_slots(1, Some(0)), 1);
        assert_eq!(effective_compile_slots(0, None), 1);
        assert_eq!(effective_compile_slots(0, Some(0)), 1);
    }

    #[test]
    fn launcher_pipeline_threads_only_configure_managed_startup() {
        let launcher = |name: &str| (name == "LARP_PIPELINE_THREADS").then(|| "20".to_owned());
        assert_eq!(worker_counts_for(20, Some(32), true, launcher), (8, 16, Some(16)));
        assert_eq!(worker_counts_for(20, Some(32), false, launcher), (8, 8, None));
        assert_eq!(worker_counts_for(20, Some(32), true, |_| None), (8, 8, None));
        assert_eq!(worker_counts_for(20, Some(24), true, launcher), (6, 6, Some(6)));
        assert_eq!(worker_counts_for(12, Some(32), true, launcher), (8, 12, Some(12)));
        let low = |name: &str| (name == "LARP_PIPELINE_THREADS").then(|| "4".to_owned());
        assert_eq!(worker_counts_for(20, Some(32), true, low), (8, 4, Some(4)));
        for key in ["LARP_PIPELINE_WORKERS", "LARP_PRELOAD_THREADS", "LARP_PRELOAD_CPU"] {
            let both = |name: &str| if name == key { Some("medium".to_owned()) } else { launcher(name) };
            assert_eq!(worker_counts_for(20, Some(32), true, both), (10, 10, None));
        }
    }

    #[test]
    fn worker_counts_scale_with_cpu_and_ram() {
        // 16 GB PCs cap at 4 workers even on high-core CPUs.
        assert_eq!(default_workers_for(16, Some(15)), 4);
        assert_eq!(hold_workers_for(16, Some(15)), 4);
        // 32 GB, 12-thread PC: capped at 8 workers (both steady and hold) to avoid RAM exhaustion (#239).
        assert_eq!(default_workers_for(12, Some(31)), 8);
        assert_eq!(hold_workers_for(12, Some(31)), 8);
        // 64 GB, 16-thread PC: 12 steady, 16 during startup menu hold.
        assert_eq!(default_workers_for(16, Some(63)), 12);
        assert_eq!(hold_workers_for(16, Some(63)), 16);
        // 128 GB, 32-thread PC: 24 steady and 24 hold.
        assert_eq!(default_workers_for(32, Some(127)), 24);
        assert_eq!(hold_workers_for(32, Some(127)), 24);
        // Burst workers only exit once menu hold ends.
        assert!(!leaves(15, 12, true));
        assert!(leaves(15, 12, false));
        assert!(!leaves(11, 12, false));
    }
}
