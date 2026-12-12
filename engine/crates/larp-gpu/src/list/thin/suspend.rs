//! A paused recording owns its word stream. The scheduler only wakes it;
//! D3D12 calls resume on normal list workers, never on a compiler.
use super::*;
use crate::pipeline::RecordingDependency;
use std::thread;
use std::time::Duration;

static HELPER: OnceLock<thread::Thread> = OnceLock::new();
static PARKED: Mutex<Vec<(Arc<Recording>, RecordingDependency, bool)>> = Mutex::new(Vec::new());
static HAS_JOBS: AtomicBool = AtomicBool::new(false);

// Keep no submitted list alive solely for a potential descriptor rewrite.
// The queue holds the recording until translation has finished.
static READERS: Mutex<Vec<std::sync::Weak<Recording>>> = Mutex::new(Vec::new());
static HAS_READERS: AtomicBool = AtomicBool::new(false);

pub(super) fn register_readers(batch: &Deferred) {
    let mut readers = held(&READERS);
    readers.retain(|r| r.upgrade().is_some_and(|rec| !rec.done() && rec.in_queue.load(Acquire)));
    for rec in &batch.0 {
        if !rec.done() && rec.tables.get() != Some(&0) {
            readers.push(Arc::downgrade(rec));
        }
    }
    HAS_READERS.store(!readers.is_empty(), Release);
}

pub(super) fn snapshot_readers(out: &mut Vec<Arc<Recording>>) {
    if !HAS_READERS.load(Acquire) {
        return;
    }
    let mut readers = held(&READERS);
    readers.retain(|r| {
        if let Some(rec) = r.upgrade()
            && !rec.done() && rec.in_queue.load(Acquire)
        {
            out.push(rec);
            return true;
        }
        false
    });
    HAS_READERS.store(!readers.is_empty(), Release);
}

pub(super) fn start() {
    match thread::Builder::new().name("vi-list-resume".into()).spawn(pump) {
        Ok(handle) => { let _ = HELPER.set(handle.thread().clone()); }
        Err(error) => tracing::error!(%error, "VI could not start the list continuation thread"),
    }
}

pub(crate) fn wake_parked() {
    if HAS_JOBS.load(Acquire) {
        wake();
    }
}

pub(crate) fn wake() {
    if let Some(thread) = HELPER.get() {
        thread.unpark();
    }
}

pub(super) fn enabled() -> bool {
    HELPER.get().is_some() && crate::startup::handed_off()
}

pub(super) fn park(rec: &Arc<Recording>, dep: RecordingDependency, direct: bool) {
    // Publish the pause under the submitter's condvar mutex. Otherwise a
    // first submission can miss this notification before it starts waiting.
    let inner = held(&rec.inner);
    let mut jobs = held(&PARKED);
    jobs.push((rec.clone(), dep, direct));
    HAS_JOBS.store(true, Release);
    // A resumed command list can pause again on a different dependency.
    // Report the deadline once per pause, not just for the list's first PSO.
    rec.late.store(false, Release);
    rec.paused.store(true, Release);
    drop(jobs);
    drop(inner);
    rec.moved.notify_all();
    wake();
}

fn pump() {
    loop {
        thread::park();
        loop {
            let mut resume = Vec::new();
            let mut jobs = held(&PARKED);
            jobs.retain(|(rec, dep, direct)| {
                if rec.abandoned.load(Acquire) || dep.complete() || (*direct && dep.expired_world_draw()) {
                    resume.push(rec.clone());
                    return false;
                }
                if dep.overdue() && !rec.late.swap(true, AcqRel) {
                    tracing::warn!(target: "larp_gpu::frame", key = %dep.key(), frame = crate::frame::current(),
                        age_us = crate::host::now_us().saturating_sub(dep.requested_at()),
                        "VI required PSO exceeded 8 ms; command preserved for background completion");
                }
                true
            });
            let more = !jobs.is_empty();
            HAS_JOBS.store(more, Release);
            drop(jobs);
            if !resume.is_empty() {
                let mut ready = held(&READY);
                for rec in resume.into_iter().rev() {
                    rec.paused.store(false, Release);
                    ready.push_front(rec);
                }
                drop(ready);
                WORK.notify_all();
            }
            if crate::queue::translating() {
                crate::queue::release_held(false, crate::queue::Releaser::Helper);
            }
            if !more && !crate::queue::translating() {
                break;
            }
            // Notification is the fast path. Also notice an abandoned list
            // and the deadline when the driver has not called back at all.
            thread::park_timeout(Duration::from_millis(2));
        }
    }
}

/// No guest list pointers survive the submission call. Reuse of a front
/// creates a new recording and cannot recycle a back still held here.
pub(crate) struct Deferred(pub(super) Vec<Arc<Recording>>);

impl Deferred {
    pub(crate) fn frame_heap_independent(&self) -> bool {
        self.0.iter().all(|rec| rec.heap_free.load(Acquire))
    }

    pub(crate) fn note_submission(&self) {
        for rec in &self.0 {
            rec.note_submission();
        }
    }

    pub(crate) fn first_pause(&self) -> u64 {
        self.0.iter().filter(|r| !r.done()).map(|r| r.first_pause.load(Acquire)).min().unwrap_or(u64::MAX)
    }

    pub(crate) fn ready(&self) -> bool {
        self.0.iter().all(|r| r.done())
    }

    pub(crate) fn backs(&self) -> Vec<This> {
        self.0.iter().map(|r| r.back_ptr.load(Acquire) as This).filter(|p| !p.is_null()).collect()
    }
}

impl Drop for Deferred {
    fn drop(&mut self) {
        for rec in &self.0 {
            rec.in_queue.store(false, Release);
            rec.moved.notify_all();
        }
    }
}
