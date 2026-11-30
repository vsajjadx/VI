//! What goes up to copies in the card's memory goes up as it was when its
//! submission was prepared (`VI_SEND_OWN`, on by default; `0`: as
//! before).
//!
//! The sends were copies out of the copies' CPU sides, which the card makes
//! when it comes to the submission. By then later submissions are prepared
//! (two frames of them with `VI_RELAY`), and their refreshes have
//! written the same CPU sides: the earlier submission's shaders then read a
//! later one's bytes. For what the title's CPU writes that is as on the
//! console (it does not write what the card still reads). But the title's
//! own buffer copies are commands in its lists, and those are done by us
//! when a submission is prepared: "a value to a buffer, a draw that reads
//! it" in one submission and the same with another value in the next is
//! ordinary, and both draws read the second value.
//!
//! So each submission's bytes are taken out of the CPU sides into memory of
//! the submission's own when they are taken from the dirty lists, and the
//! card copies them from there. Runs of a few words, which a refresh that
//! sends only what changed makes many of, go as pairs of offset and value,
//! stored by one dispatch per copy; the others as a copy each.

use super::*;
use crate::shadow::Shadow;
use std::sync::atomic::AtomicU64;

pub(super) fn own() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VI_SEND_OWN").is_none_or(|v| v != "0"))
}

/// Runs up to this many bytes go as pairs.
const SHORT: usize = 256;

/// Whether a run of `len` bytes at offset `at` of a copy goes as pairs.
fn short(at: usize, len: usize) -> bool {
    len <= SHORT && at % 4 == 0 && len % 4 == 0
}

/// Whether a run of `len` bytes at offset `at` of a copy in the card's memory
/// is no copy command of its own, but pairs of one dispatch.
pub(crate) fn goes_as_words(at: usize, len: usize) -> bool {
    own() && short(at, len)
}

/// Whether the title's bytes that go in under flights' writes
/// (`Shadow::merge_under_writes`) go in by whole words
/// (`VI_UNDER_WORDS=0`: by the bytes that changed, as before).
///
/// By bytes nearly every run (a float's three low bytes) was a copy command
/// of its own, and a submission with more than 4,096 of them stood until the
/// flights had landed: 4 to 14 ms of a steady frame (session play-1125-0203:
/// "more changed runs than a submission sends up"), for some 20 KB. Whole
/// words are pairs of one dispatch, and are not counted.
///
/// A word is taken to be the title's or the shaders', not shared: where the
/// title changed a byte of a word of which a flight's shader writes another
/// byte, that byte is as it was before the flight. The landing rests on the
/// same ([`crate::shadow::exact_back`]).
pub(crate) fn words_under() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| own() && std::env::var_os("VI_UNDER_WORDS").is_none_or(|v| v != "0"))
}

const SCATTER: &str = r#"
#define RS "RootConstants(num32BitConstants=2, b0), SRV(t0), UAV(u0)"
cbuffer Part : register(b0) { uint at; uint count; };
ByteAddressBuffer pairs : register(t0);
RWByteAddressBuffer card : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= count) return;
    uint2 p = pairs.Load2(at + id.x * 8u);
    card.Store(p.x, p.y);
}
"#;

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

fn pass(host: &Host) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| {
        let code = compile(SCATTER, windows::core::s!("main"), windows::core::s!("cs_5_1")).ok()?;
        // SAFETY: the code lives through the calls; the root signature is
        // inside it.
        unsafe {
            let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &code).ok()?;
            let pso: ID3D12PipelineState = host
                .device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                })
                .ok()?;
            name(&pso, || "vi: changed words sent to the card".into());
            Some(Pass { root, pso })
        }
    })
    .as_ref()
}

/// Memory a submission's sends come from, mapped.
pub(super) struct Memory {
    buffer: ID3D12Resource,
    data: usize,
    size: u64,
}

// SAFETY: a D3D12 object (free-threaded) and its mapping, with one owner.
unsafe impl Send for Memory {}

/// What submissions that have run gave back.
static SPARE: Mutex<Vec<Memory>> = Mutex::new(Vec::new());

/// One-time startup stock, separate from the steady-state pool. Small
/// submissions must not take it before the first large scene upload.
static STARTUP_SPARE: Mutex<Vec<Memory>> = Mutex::new(Vec::new());
static STARTUP_UNTIL: AtomicU64 = AtomicU64::new(0);
// read and set with STARTUP_SPARE held, so the last consumer cannot close
// the window while the worker may still add a buffer.
static STARTUP_STOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const STARTUP_SMALL: u64 = 512 << 20;

/// VI_SEND_KEEP_STARTUP=1 keeps the already committed intro buffers
/// through soft memory pressure until the first matching scene sends.
fn keep_startup() -> bool {
    static KEEP: OnceLock<bool> = OnceLock::new();
    *KEEP.get_or_init(|| std::env::var_os("VI_SEND_KEEP_STARTUP").is_some_and(|v| v == "1"))
}

/// VI_SEND_WARM_STARTUP=1 makes the two large upload classes in the
/// background while the title displays its intro. The 1080p run with
/// pid 2728 spent 384 and 649 ms making a 512 MiB and an 880 MiB upload
/// on its submitting thread. VI_SEND_WARM_STARTUP_LARGE_MB can cover the
/// larger workload, within the same pressure check and a 1024 MiB cap.
pub(super) fn warm_startup(host: &'static Host) {
    if !crate::asked_for!("VI_SEND_WARM_STARTUP") || !own() || on_card() {
        return;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let large_mib = std::env::var("VI_SEND_WARM_STARTUP_LARGE_MB")
            .ok()
            .and_then(|mib| mib.parse::<u64>().ok())
            .filter(|mib| (800..=1024).contains(mib))
            .unwrap_or(800);
        STARTUP_UNTIL.store(coarse_ms().saturating_add(180_000), Ordering::Release);
        if let Err(error) = std::thread::Builder::new().name("vi-upload-startup".into()).spawn(move || {
            for size in [STARTUP_SMALL, large_mib << 20] {
                crate::residency::refresh();
                if crate::residency::pressured()
                    || crate::residency::headroom().is_none_or(|left| left < (6 << 30) + size)
                {
                    break;
                }
                let Some(memory) = allocate(host, size) else { break };
                let mut spare = STARTUP_SPARE.lock().unwrap_or_else(|e| e.into_inner());
                if keep_startup() && coarse_ms() >= STARTUP_UNTIL.load(Ordering::Acquire) {
                    drop(spare);
                    break;
                }
                spare.push(memory);
            }
            if keep_startup() {
                let spare = STARTUP_SPARE.lock().unwrap_or_else(|e| e.into_inner());
                STARTUP_STOCKED.store(true, Ordering::Relaxed);
                if spare.is_empty() {
                    STARTUP_UNTIL.store(0, Ordering::Release);
                }
            }
        }) {
            tracing::warn!(%error, "initial upload buffers will be made on demand");
        }
    });
}

/// At most this much is kept (of the card's memory, with [`on_card`]).
fn kept() -> u64 {
    if on_card() { 256 << 20 } else { 768 << 20 }
}

/// Whether the memory lies in the card's memory, written by the CPU through
/// the bus (`VI_SEND_BAR=1`): the copies on the card's drawing queue, which
/// nothing overlaps, then cross no bus. In a captured frame they took 5.4 ms of
/// the card's 30 (342 copies), and take 0.4 this way; but filling it takes the
/// submitting thread 8-9 ms a frame instead of 3 (73-93 MB, run card-3 against
/// card-1), so it is a loss while the card waits for that thread: off by
/// default.
fn on_card() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VI_SEND_BAR").is_some_and(|v| v == "1"))
}

/// `VI_SEND_FIT_LARGE=1` keeps the reusable power-of-two classes, but
/// rounds a send above the pool's limit to a D3D12 buffer alignment. The
/// title's dirty bytes still go to the same staging offsets and through
/// the same GPU copies, without committing unused pages in a giant class.
fn allocation_size(bytes: u64, limit: u64, fit_large: bool) -> u64 {
    let bytes = bytes.max(8 << 20);
    let class = bytes.next_power_of_two();
    if fit_large && class > limit {
        bytes.next_multiple_of(64 << 10)
    } else {
        class
    }
}

fn memory(host: &Host, size: u64) -> Option<Memory> {
    let until = STARTUP_UNTIL.load(Ordering::Acquire);
    let keep = until > 0 && keep_startup();
    let pressured = until > 0 && crate::residency::pressured();
    if until > 0 && (coarse_ms() >= until
        || keep && crate::residency::upload_refused()
        || pressured && (!keep || crate::residency::headroom().is_none_or(|left| left < 2 << 30)
            || crate::residency::critical_commit())) {
        discard_startup(keep);
    }
    {
        let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = take_fitting(&mut spare, size) {
            return Some(m);
        }
    }
    if keep && size > STARTUP_SMALL / 4 && STARTUP_UNTIL.load(Ordering::Acquire) > 0 {
        let reused = {
            let mut spare = STARTUP_SPARE.lock().unwrap_or_else(|e| e.into_inner());
            let buffer = startup_slot(spare.iter().map(|m| m.size), size).map(|slot| spare.swap_remove(slot));
            if spare.is_empty() && STARTUP_STOCKED.load(Ordering::Relaxed) {
                STARTUP_UNTIL.store(0, Ordering::Release);
            }
            buffer
        };
        if let Some(m) = reused {
            tracing::info!(needed_mib = size >> 20, reserved_mib = m.size >> 20, pressured,
                "reused an upload buffer prepared during startup");
            return Some(m);
        }
        if pressured && size > STARTUP_SMALL {
            // a new large commitment must not compete with idle reservations
            // that could not serve it. driver releases run outside the lock.
            discard_startup(true);
        }
    } else if !keep && until > 0 && size > STARTUP_SMALL / 2 {
        let mut spare = STARTUP_SPARE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = take_fitting(&mut spare, size) {
            tracing::info!(needed_mib = size >> 20, reserved_mib = m.size >> 20, "reused an upload buffer prepared during startup");
            return Some(m);
        }
    }
    static FIT_LARGE: OnceLock<bool> = OnceLock::new();
    let fit_large = *FIT_LARGE.get_or_init(|| std::env::var_os("VI_SEND_FIT_LARGE").is_some_and(|v| v == "1"));
    allocate(host, allocation_size(size, kept(), fit_large))
}

fn discard_startup(close: bool) {
    let mut spare = STARTUP_SPARE.lock().unwrap_or_else(|e| e.into_inner());
    if close {
        STARTUP_UNTIL.store(0, Ordering::Release);
    }
    let discarded = std::mem::take(&mut *spare);
    drop(spare);
    drop(discarded);
}

/// only cpu upload storage is selected here, on the submit thread. the
/// dirty ranges still go once from the cpu mirror into this mapping, then
/// to the same card buffers for the shaders. the byte count is unchanged.
/// the 36.53 fps run made 256 and 885 mib sends for 176 and 270 ms at
/// scene entry, even though intro work had made 512 and 960 mib buffers.
fn startup_slot(sizes: impl Iterator<Item = u64>, size: u64) -> Option<usize> {
    if size <= STARTUP_SMALL / 4 {
        return None;
    }
    sizes.enumerate()
        .filter(|&(_, capacity)| capacity >= size && (size > STARTUP_SMALL || capacity <= STARTUP_SMALL))
        .min_by_key(|&(_, capacity)| capacity)
        .map(|(slot, _)| slot)
}

fn take_fitting(spare: &mut Vec<Memory>, size: u64) -> Option<Memory> {
    let fit = spare.iter().enumerate().filter(|(_, m)| m.size >= size).min_by_key(|(_, m)| m.size).map(|(i, _)| i)?;
    Some(spare.swap_remove(fit))
}

fn allocate(host: &Host, size: u64) -> Option<Memory> {
    let started = std::time::Instant::now();
    let mapped = if on_card() { host.mapped_card_buffer(size, false) } else { None };
    // VI_SEND_NO_ZERO_LARGE=1 lets the driver skip the initial clear of a
    // large snapshot. take fills every byte named by a copy or scatter
    // pair, and the GPU never reads the alignment padding.
    let flags = if size >= 256 << 20 && crate::asked_for!("VI_SEND_NO_ZERO_LARGE") {
        D3D12_HEAP_FLAG_CREATE_NOT_ZEROED
    } else {
        D3D12_HEAP_FLAG_NONE
    };
    let (buffer, data) = match mapped {
        Some(made) => made,
        None => host.upload_buffer_with_flags(size, flags)?,
    };
    name(&buffer, || "bytes a submission sends up".into());
    let elapsed = started.elapsed();
    if elapsed.as_millis() >= 5 {
        tracing::info!(mib = size >> 20, ms = elapsed.as_secs_f64() * 1000.0, "a new submission upload buffer took time to allocate");
    }
    Some(Memory {
        buffer,
        data: data as usize,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::{allocation_size, startup_slot};

    #[test]
    fn startup_uploads_keep_the_large_buffer_for_the_scene() {
        let mib = 1 << 20;
        assert_eq!(startup_slot([960 * mib, 512 * mib].into_iter(), 255 * mib), Some(1));
        assert_eq!(startup_slot([960 * mib].into_iter(), 255 * mib), None);
        assert_eq!(startup_slot([960 * mib, 512 * mib].into_iter(), 885 * mib), Some(0));
        assert_eq!(startup_slot([512 * mib, 960 * mib].into_iter(), 1040 * mib), None);
        assert_eq!(startup_slot([512 * mib, 960 * mib].into_iter(), 128 * mib), None);
    }

    #[test]
    fn large_sends_fit_the_pool_or_use_the_requested_aligned_size() {
        let mib = 1 << 20;
        let limit = 768 * mib;
        assert_eq!(allocation_size(3 * mib, limit, true), 8 * mib);
        assert_eq!(allocation_size(257 * mib, limit, true), 512 * mib);
        assert_eq!(allocation_size(640 * mib, limit, true), 640 * mib);
        assert_eq!(allocation_size(1100 * mib + 1, limit, true), 1100 * mib + (64 << 10));
        assert_eq!(allocation_size(1100 * mib + 1, limit, false), 2048 * mib);
    }
}

/// The submission has run.
pub(super) fn give_back(memory: Memory) {
    let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
    spare.push(memory);
    spare.sort_by_key(|m| std::cmp::Reverse(m.size));
    let mut excess = spare.iter().map(|m| m.size).sum::<u64>().saturating_sub(kept());
    if excess == 0 {
        return;
    }
    let mut count = 0;
    for m in &*spare {
        if excess == 0 {
            break;
        }
        excess = excess.saturating_sub(m.size);
        count += 1;
    }
    // Dropping the GPU resource may wait inside the driver. The next
    // submission can already take the buffers that stay in the pool.
    let discarded: Vec<_> = spare.drain(..count).collect();
    drop(spare);
    drop(discarded);
}

/// Since the last frame-rate line: bytes copied, runs copied, words stored,
/// microseconds of taking them out of the CPU sides.
pub(super) static STATS: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// One copy's sends: ranges copied (offset in the copy, in the memory,
/// bytes), and its pairs (where in the memory, how many).
struct Copy {
    runs: Vec<(usize, u64, usize)>,
    pairs: (u64, u32),
}

/// Where a submission's bytes are taken to.
pub(super) struct Own {
    memory: Memory,
    copies: Vec<Copy>,
}

/// Runs whose pairs are one piece of work.
const RUNS_AT_A_TIME: usize = 4096;

const BULK_JOB_BYTES: usize = 1 << 20;

/// Keeps small copies together and splits large copies at the job boundary.
fn bulk_jobs(moves: &[(usize, usize, usize)]) -> Vec<Vec<(usize, usize, usize)>> {
    let mut jobs = Vec::new();
    let mut job = Vec::new();
    let mut bytes = 0;
    for &(source, destination, len) in moves {
        let mut offset = 0;
        while offset < len {
            let count = (BULK_JOB_BYTES - bytes).min(len - offset);
            job.push((source + offset, destination + offset, count));
            offset += count;
            bytes += count;
            if bytes == BULK_JOB_BYTES {
                jobs.push(std::mem::take(&mut job));
                bytes = 0;
            }
        }
    }
    if !job.is_empty() {
        jobs.push(job);
    }
    jobs
}

#[cfg(test)]
mod pack_tests {
    use super::{BULK_JOB_BYTES, bulk_jobs};

    #[test]
    fn bulk_jobs_copy_each_range_exactly_with_its_original_destination() {
        let bytes = BULK_JOB_BYTES;
        let source = 10 * bytes;
        let destination = 20 * bytes;
        let jobs = bulk_jobs(&[(100, 200, 3), (source, destination, 2 * bytes + 1), (300, 400, 2)]);
        assert_eq!(jobs, [
            vec![(100, 200, 3), (source, destination, bytes - 3)],
            vec![(source + bytes - 3, destination + bytes - 3, bytes)],
            vec![(source + 2 * bytes - 3, destination + 2 * bytes - 3, 4), (300, 400, 2)],
        ]);
    }
}

/// Takes what `dirty` sends up out of the CPU sides.
pub(super) fn take(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)]) -> Option<Own> {
    let began = std::time::Instant::now();
    pass(host)?;
    // Runs of whole words of the copy: only those are pairs. (A byte beside
    // them in a word may be the card's.)
    let mut at = 0u64;
    let mut copies = Vec::with_capacity(dirty.len());
    let mut work = Vec::new();
    for (shadow, ranges) in dirty {
        let mut runs = Vec::new();
        let mut words = 0usize;
        let first = work.len();
        let from = shadow.card_data() as usize;
        for chunk in ranges.chunks(RUNS_AT_A_TIME) {
            let before = words;
            for &(a, b) in chunk {
                let bytes = b - a;
                if short(a, bytes) {
                    words += bytes / 4;
                } else {
                    runs.push((a, at, bytes));
                    at += (bytes as u64).next_multiple_of(16);
                }
            }
            if words > before {
                work.push((from, chunk, before as u64 * 8));
            }
        }
        // The pairs go after this copy's long runs. Fix their chunk
        // offsets now instead of walking the dirty ranges again.
        for (_, _, offset) in &mut work[first..] {
            *offset += at;
        }
        copies.push(Copy { runs, pairs: (at, words as u32) });
        at += (words as u64 * 8).next_multiple_of(16);
    }
    if at == 0 {
        return None;
    }
    let memory = memory(host, at)?;
    let mut moves: Vec<(usize, usize, usize)> = Vec::new();
    for ((shadow, _), copy) in dirty.iter().zip(&copies) {
        let from = shadow.card_data() as usize;
        moves.extend(copy.runs.iter().map(|&(a, to, n)| (from + a, memory.data + to as usize, n)));
    }
    let one = |i: usize| {
        let (from, ranges, to) = work[i];
        let mut to = (memory.data + to as usize) as *mut [u32; 2];
        for &(a, b) in ranges.iter().filter(|&&(a, b)| short(a, b - a)) {
            for offset in (a..b).step_by(4) {
                // SAFETY: inside the copy's mapping (its CPU side, which
                // the thread that asked, and waits, alone writes in these
                // ranges) and inside the memory, which has room for every
                // pair, a piece of work's behind the last one's.
                unsafe {
                    let word = ((from + offset) as *const u32).read_unaligned();
                    to.write([offset as u32, word]);
                    to = to.add(1);
                }
            }
        }
    };
    let bulk_bytes: u64 = moves.iter().map(|m| m.2 as u64).sum();
    STATS[0].fetch_add(bulk_bytes, Ordering::Relaxed);
    STATS[1].fetch_add(moves.len() as u64, Ordering::Relaxed);
    STATS[2].fetch_add(copies.iter().map(|c| u64::from(c.pairs.1)).sum(), Ordering::Relaxed);
    // VI_SEND_PACK_TOGETHER=1 also sends large bulk-only snapshots to
    // the scoped pool. Its caller finishes its own batch before leaving,
    // while copy_all can take unrelated work from the shared queue.
    // copy_all may rewrite projection bytes at the source in wide mode.
    if !moves.is_empty()
        && (!work.is_empty() || bulk_bytes > 4 << 20)
        && crate::asked_for!("VI_SEND_PACK_TOGETHER")
        && crate::aspect::target().is_none()
    {
        let jobs = bulk_jobs(&moves);
        crate::land::each_under(work.len() + jobs.len(), &|i| {
            if let Some(bulk) = i.checked_sub(work.len()) {
                for &(source, destination, len) in &jobs[bulk] {
                    // SAFETY: the bulk ranges and pair ranges occupy disjoint slices of this submission's upload buffer.
                    unsafe { std::ptr::copy_nonoverlapping(source as *const u8, destination as *mut u8, len) };
                }
            } else {
                one(i);
            }
        });
    } else {
        crate::land::each_under(work.len(), &one);
        crate::shadow::copy_all(moves);
    }
    STATS[3].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    Some(Own { memory, copies })
}

impl Own {
    /// Records the sends into `list`; the copies that `looked` says are in
    /// `COPY_DEST`, the others in the common state. Those with a "before" are
    /// left readable by compute shaders.
    ///
    /// # Safety
    /// An open list of ours, whose compute state is set anew behind this.
    pub(super) unsafe fn record(
        &self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)],
        looked: impl Fn(&Shadow) -> bool,
    ) {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        let (mut first, mut last) = (Vec::new(), Vec::new());
        for ((shadow, _), copy) in dirty.iter().zip(&self.copies) {
            for &(a, from, n) in &copy.runs {
                // SAFETY: the caller's; live buffers, ranges inside them.
                unsafe { list.CopyBufferRegion(&shadow.buffer, a as u64, &self.memory.buffer, from, n as u64) };
            }
            let mut state = (looked(shadow) || !copy.runs.is_empty()).then_some(dest);
            if copy.pairs.1 > 0 {
                if let Some(was) = state {
                    first.push(transition(&shadow.buffer, was, write));
                }
                state = Some(write);
            }
            let hashed = shadow.card_sides().is_some_and(|(_, before, _)| before.is_some());
            if let Some(was) = state
                && hashed
                && (!copy.runs.is_empty() || copy.pairs.1 > 0)
            {
                last.push(transition(&shadow.buffer, was, read));
            }
        }
        // SAFETY: the caller's; live objects.
        unsafe {
            if !first.is_empty() {
                list.ResourceBarrier(&first);
            }
            if let Some(pass) = pass(host)
                && self.copies.iter().any(|c| c.pairs.1 > 0)
            {
                list.SetComputeRootSignature(&pass.root);
                list.SetPipelineState(&pass.pso);
                list.SetComputeRootShaderResourceView(1, self.memory.buffer.GetGPUVirtualAddress());
                for ((shadow, _), copy) in dirty.iter().zip(&self.copies).filter(|(_, c)| c.pairs.1 > 0) {
                    list.SetComputeRootUnorderedAccessView(2, shadow.buffer.GetGPUVirtualAddress());
                    const MOST: u32 = 64 * D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION;
                    let (at, words) = copy.pairs;
                    let mut done = 0;
                    while done < words {
                        let n = (words - done).min(MOST);
                        let constants = [at as u32 + done * 8, n];
                        list.SetComputeRoot32BitConstants(0, 2, constants.as_ptr().cast(), 0);
                        list.Dispatch(n.div_ceil(64), 1, 1);
                        done += n;
                    }
                }
            }
            if !last.is_empty() {
                list.ResourceBarrier(&last);
            }
        }
    }

    /// The memory, to be kept until the submission has run.
    pub(super) fn memory(self) -> Memory {
        self.memory
    }
}
