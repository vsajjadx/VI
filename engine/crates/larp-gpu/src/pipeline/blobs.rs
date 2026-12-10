//! Compiled host pipelines kept on disk, one cached blob each.
//!
//! Each host pipeline's own cache, `GetCachedBlob`, is kept in a file of
//! its own, named by a hash of all that its host description holds
//! ([`name`]: kind, root signature, the translated shaders' code, which
//! changes when a translation does, and the graphics state), and handed
//! back at creation as `D3D12_CACHED_PIPELINE_STATE`. A pipeline is
//! written once, when it is made, and nothing written is written again.
//!
//! The host's pipeline library, which this replaced, is written whole at
//! every save: 5.35 GB with the pipelines of earlier translations in it,
//! over 79 s under Proton, and a run that ended before a save did lost all
//! it had compiled (two runs compiled the same 2,500 one after
//! the other).
//!
//! - An entry is `blobs/<first two hex digits>/<the rest>` beside the
//!   library's file: a header of ours (a tag, the blob's length and a hash
//!   of it), then the host's blob. A file that is short, of another tag or
//!   whose hash does not match is counted as damaged and taken as absent.
//! - Entries are written by sharded workers below normal priority, to a
//!   temporary name and renamed when complete: a
//!   file under an entry's name is always whole. Queue locks are held for
//!   cache lookups and bookkeeping, never for a disk call. What the queue holds
//!   when the process is killed is lost and compiled again by the next run.
//!   After managed handoff, the same writer can also extract the blob from
//!   a live PSO. A small queue keeps extraction off the renderer's ready path.
//! - The host refuses a blob of another adapter, driver or vkd3d-proton
//!   build (`D3D12_ERROR_ADAPTER_NOT_FOUND`, `D3D12_ERROR_DRIVER_VERSION_MISMATCH`,
//!   also for a blob it finds damaged) or of another description
//!   (`E_INVALIDARG`): vkd3d-proton's `d3d12_cached_pipeline_state_validate`.
//!   The pipeline is then created without it, the code counted, and the
//!   entry replaced.
//!   Under vkd3d-proton each such host has a folder of its own
//!   ([`vkd3d_host`]), so only a blob it finds damaged is refused there.
//! - Under vkd3d-proton a pipeline made without a library has a
//!   `VkPipelineCache` of its own, and its blob holds that cache's data and
//!   the pipeline's SPIR-V, while vkd3d-proton keeps no cache of its own
//!   ([`prepare_host`]); with its own cache a blob holds no driver data.
//! - The list of the title's creations (`created`) is appended to by the
//!   writer (at most every 20 s, from the sweep), and at the end.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{
    AtomicU64, AtomicUsize,
    Ordering::{AcqRel, Acquire, Relaxed},
};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;

/// The cache's folder for pipelines: the entries in `blobs/` under it, the
/// lists of the title's creations (`super::created`) beside them.
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Keeps compiled pipelines and the lists of the title's creations in
/// `dir` from now on.
pub fn use_pipeline_cache(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// The folder they are kept in, if any.
pub(crate) fn dir() -> Option<&'static PathBuf> {
    DIR.get()
}

/// The entries' folder: one of its own with the GPU capture library in
/// the process, which the host takes no other run's pipelines with
/// (`crate::pix`), and under vkd3d-proton one for each host the blobs are
/// made for ([`vkd3d_host`]).
fn entries() -> Option<&'static Path> {
    static ENTRIES: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get()?;
    Some(
        ENTRIES
            .get_or_init(|| {
                if crate::pix::capturing() {
                    dir.join("blobs-pix")
                } else if let Some(host) = vkd3d_host() {
                    dir.join(format!("blobs-{host}"))
                } else {
                    dir.join("blobs")
                }
            })
            .as_path(),
    )
}

/// Under vkd3d-proton, what it takes a cached blob by, as 16 hex digits:
/// a hash of the blob header's version, vendor and device, its build, its
/// shader interface key and the driver's cache UUID
/// (`struct vkd3d_pipeline_blob`, `d3d12_cached_pipeline_state_validate`:
/// a blob that differs in one of them is refused), read from the blob of
/// a pipeline of our own (`crate::indirect::own_pipeline`). `None` on
/// Windows, where a blob's layout is the driver's own, and if that
/// pipeline or its blob is not to be had.
///
/// The entries of each such host are in a folder of their own, so a run
/// of one neither is refused the other's nor writes its own over them:
/// the interface key differs by `VKD3D_CONFIG` (`fault`,
/// `descriptor_qa_checks`) and by the extensions left to vkd3d-proton
/// (`VKD3D_DISABLE_EXTENSIONS`), the UUID by driver version. In one folder,
/// 818 compute pipelines of one run were refused the blobs an earlier run
/// of another interface key had written under their names, and compiled
/// for 5 s each at the load.
fn vkd3d_host() -> Option<&'static str> {
    static HOST: OnceLock<Option<String>> = OnceLock::new();
    HOST.get_or_init(|| {
        if !crate::host::on_wine() {
            return None;
        }
        let Some(pso) = crate::indirect::own_pipeline() else {
            tracing::warn!("pipeline blobs: no pipeline of ours to read the host from, the entries are in `blobs`");
            return None;
        };
        // SAFETY: a live pipeline; the header is copied out before the blob is let go.
        let header = unsafe { pso.GetCachedBlob() }.ok().and_then(|blob| {
            // SAFETY: the blob's own bytes, alive until it is released.
            let bytes =
                unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) };
            // Version, vendor, device (12 bytes), a checksum of the
            // contents (4), then build, interface key and UUID (32).
            (bytes.len() >= 48).then(|| [&bytes[..12], &bytes[16..48]].concat())
        });
        let Some(header) = header else {
            tracing::warn!("pipeline blobs: no cached blob of our own pipeline to read the host from, the entries are in `blobs`");
            return None;
        };
        // FNV-1a, 64 bits.
        let hash = header.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let word = |at: usize| u64::from_le_bytes(header[at..at + 8].try_into().unwrap_or_default());
        let host = format!("{hash:016x}");
        tracing::info!(
            folder = %format!("blobs-{host}"),
            build = %format!("{:x}", word(12)),
            interface_key = %format!("{:x}", word(20)),
            cache_uuid = %header[28..44].iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "pipeline blobs: this host's entries (vkd3d-proton's build, its shader interface key and the driver's cache UUID)"
        );
        Some(host)
    })
    .as_deref()
}

/// Appends the title's creations the list on disk lacks
/// (`super::created::save`), and says so.
pub(crate) fn save_created() {
    static CREATED_SAVE_LOCK: Mutex<()> = Mutex::new(());
    let _guard = CREATED_SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match super::created::save() {
        Some(Ok((new, listed))) if new > 0 => {
            tracing::debug!(new, listed, "pipeline creations: listed for the next start")
        }
        Some(Err(e)) => tracing::warn!(error = %e, "pipeline creations: the list for the next start is not saved"),
        _ => {}
    }
    if let Err(error) = super::required::save() {
        tracing::warn!(%error, "Vi could not save learned required pipeline keys");
    }
}

/// The option of vkd3d-proton's `VKD3D_CONFIG` that has it keep compiled
/// pipelines in the application's library.
const APP_CACHE: &str = "pipeline_library_app_cache";

/// Called before the host device is made: under Wine (vkd3d-proton), with
/// pipelines kept on disk, asks vkd3d-proton to keep no cache of its own,
/// so that a pipeline's cached blob holds what it is made from.
///
/// vkd3d-proton keeps a shader cache of its own (`vkd3d-proton.cache` in
/// the working folder) and then gives the application a library of names
/// only: it enforces `global_pipeline_cache` (`device_workarounds.c`,
/// "shader_cache is used, global_pipeline_cache is enforced"), with which
/// `CreatePipelineLibrary` stores neither the SPIR-V nor the driver's
/// compiled pipeline (`d3d12_device_CreatePipelineLibrary`). Its own cache
/// on an NVIDIA card holds shader module identifiers only (2,407 entries of
/// 200 bytes in one), which answer only while the driver's cache
/// still has the pipeline; else the DXIL is converted and compiled again.
/// Measured offline under Proton on the RTX 5090 with the driver's cache
/// off, 11 compute pipelines, made by one process and loaded by the next:
/// as before, a library of 1,816 bytes and every load as slow as a compile
/// (1.7-2.6 s for the 300 KB programs); with this option, 4.2 MB and each
/// load 1-23 ms. A pipeline made without a library then has a
/// `VkPipelineCache` of its own, and its cached blob holds that cache's
/// data and the pipeline's SPIR-V (`vkd3d_serialize_pipeline_state`).
/// vkd3d-proton reads `VKD3D_CONFIG` once, when the first
/// device is made, from this process's environment.
pub(crate) fn prepare_host() {
    if DIR.get().is_none() || !crate::host::on_wine() {
        return;
    }
    let config = std::env::var("VKD3D_CONFIG").unwrap_or_default();
    if config.split([',', ';']).any(|o| o.trim() == APP_CACHE) {
        return;
    }
    let config = if config.trim().is_empty() { APP_CACHE.to_owned() } else { format!("{config},{APP_CACHE}") };
    // SAFETY: on Windows the standard library sets the variable under its
    // own lock with SetEnvironmentVariableW, which is safe to call while
    // other threads run; nothing holds a pointer into the environment.
    unsafe { std::env::set_var("VKD3D_CONFIG", &config) };
    tracing::info!(
        config,
        "vkd3d-proton: keeps compiled pipelines in their cached blobs, not in a cache of its own"
    );
}

/// Host pipelines made, and created from their blobs, since the start.
pub(crate) static MADE: AtomicU64 = AtomicU64::new(0);
pub(crate) static LOADED: AtomicU64 = AtomicU64::new(0);

/// The pipeline creations running now: thread, what (load, make), the
/// pipeline, and since when (`crate::host::now_us`).
static CALLS: Mutex<Vec<(u32, &'static str, String, u64)>> = Mutex::new(Vec::new());

thread_local! {
    /// The pipeline this thread is making (its shaders), for [`CALLS`].
    static LABEL: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Names the pipeline this thread makes next: its shaders.
pub(crate) fn label(text: String) {
    LABEL.with(|l| *l.borrow_mut() = text);
}

/// The pipeline this thread is making ([`label`]).
fn label_now() -> String {
    LABEL.with(|l| l.borrow().clone())
}

/// A creation of this thread, listed in [`CALLS`] until dropped.
struct Call(u32, u64, #[allow(dead_code)] larp_tracy::Zone);

fn call(what: &'static str, name: &str) -> Call {
    let (thread, since) = (crate::host::thread_id(), crate::host::now_us());
    let label = LABEL.with(|l| l.borrow().clone());
    let zone = larp_tracy::Zone::at(match what {
        "load" => larp_tracy::location!("pipeline: load"),
        _ => larp_tracy::location!("pipeline: create"),
    });
    zone.text(format_args!("{label}"));
    CALLS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((thread, what, format!("{name} {label}"), since));
    Call(thread, since, zone)
}

impl Drop for Call {
    fn drop(&mut self) {
        CALLS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|c| (c.0, c.3) != (self.0, self.1));
    }
}

/// For the report when the host device is removed: the pipeline creations
/// running at that moment.
pub(crate) fn removal_note() -> String {
    use std::fmt::Write;
    let now = crate::host::now_us();
    let mut text = String::from("pipelines: ");
    let calls = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    if calls.is_empty() {
        text.push_str("no creation running");
    }
    for (i, (thread, what, name, since)) in calls.iter().enumerate() {
        let _ = write!(
            text,
            "{}{what} of {name} running for {:.1} ms on thread {thread}",
            if i == 0 { "" } else { ", " },
            now.saturating_sub(*since) as f64 / 1000.0
        );
    }
    text
}

/// A pipeline's name on disk: the hash of what its host
/// description holds.
pub(crate) fn name(kind: &str, root: &[u8], code: &[&[u8]], state: &str) -> String {
    let mut h = blake3::Hasher::new();
    for part in [kind.as_bytes(), root].into_iter().chain(code.iter().copied()).chain([state.as_bytes()]) {
        h.update(&(part.len() as u64).to_le_bytes());
        h.update(part);
    }
    h.finalize().to_hex()[..32].to_owned()
}

/// The entry's file for the pipeline named `name` ([`name`], 32 hex
/// digits).
fn path_of(dir: &Path, name: &str) -> PathBuf {
    let split = name.len().min(2);
    dir.join(&name[..split]).join(&name[split..])
}

/// An entry's header: [`TAG`], the blob's length (u64, little-endian) and
/// the first 16 bytes of its blake3 hash; the blob follows.
const TAG: &[u8; 8] = b"VICBLOB1";
pub(super) const HEADER: usize = 8 + 8 + 16;

fn header(blob: &[u8]) -> [u8; HEADER] {
    let mut header = [0u8; HEADER];
    header[..8].copy_from_slice(TAG);
    header[8..16].copy_from_slice(&(blob.len() as u64).to_le_bytes());
    header[16..].copy_from_slice(&blake3::hash(blob).as_bytes()[..16]);
    header
}

fn validated_payload(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() <= HEADER || &bytes[..8] != TAG {
        return None;
    }
    let payload = &bytes[HEADER..];
    let expected = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    (expected == payload.len() as u64
        && bytes[16..HEADER] == blake3::hash(payload).as_bytes()[..16])
        .then_some(payload)
}

fn hex_pair(pair: &[u8; 2]) -> Option<u8> {
    let digit = |b: u8| char::from(b).to_digit(16).map(|n| n as u8);
    Some((digit(pair[0])? << 4) | digit(pair[1])?)
}

fn parse_hex<const N: usize>(hex: &str) -> Option<[u8; N]> {
    let (pairs, remainder) = hex.as_bytes().as_chunks::<2>();
    if pairs.len() != N || !remainder.is_empty() {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, pair) in bytes.iter_mut().zip(pairs) {
        *byte = hex_pair(pair)?;
    }
    Some(bytes)
}

/// The 256 pipeline key prefixes. The scan records candidate files from
/// directory metadata; a normal load verifies the header and payload hash.
struct DiskIndex([RwLock<HashSet<[u8; 16]>>; 256]);

impl DiskIndex {
    fn scan(dir: &Path) -> Self {
        let index = Self(std::array::from_fn(|_| RwLock::new(HashSet::new())));
        let Ok(entries) = std::fs::read_dir(dir) else {
            return index;
        };
        let buckets: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                if !entry.file_type().ok()?.is_dir() {
                    return None;
                }
                let [prefix] = parse_hex(entry.file_name().to_str()?)?;
                Some((prefix, entry.path()))
            })
            .collect();

        let next = AtomicUsize::new(0);
        let scan_buckets = || {
            while let Some((prefix, path)) = buckets.get(next.fetch_add(1, Relaxed)) {
                let Ok(entries) = std::fs::read_dir(path) else {
                    continue;
                };
                let keys: Vec<_> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let name = entry.file_name();
                        let suffix: [u8; 15] = parse_hex(name.to_str()?)?;
                        if !entry
                            .metadata()
                            .is_ok_and(|m| m.is_file() && m.len() > HEADER as u64)
                        {
                            return None;
                        }
                        let mut key = [0; 16];
                        key[0] = *prefix;
                        key[1..].copy_from_slice(&suffix);
                        Some(key)
                    })
                    .collect();
                index.0[usize::from(*prefix)]
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .extend(keys);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..buckets.len().min(8) {
                let _ = std::thread::Builder::new().spawn_scoped(scope, &scan_buckets);
            }
            scan_buckets();
        });
        index
    }

    fn contains(&self, key: &[u8; 16]) -> bool {
        self.0[usize::from(key[0])]
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains(key)
    }

    fn insert(&self, key: [u8; 16]) {
        self.0[usize::from(key[0])]
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key);
    }

    fn remove(&self, key: &[u8; 16]) {
        self.0[usize::from(key[0])]
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
    }
}

static DISK_INDEX: OnceLock<DiskIndex> = OnceLock::new();

fn disk_index(dir: &Path) -> &'static DiskIndex {
    DISK_INDEX.get_or_init(|| DiskIndex::scan(dir))
}

fn invalidate_indexed(name: &str) {
    if let (Some(dir), Some(key)) = (entries(), parse_hex(name)) {
        disk_index(dir).remove(&key);
    }
}

thread_local! {
    /// This thread makes a pipeline only for its blob ([`unless_on_disk`]),
    /// and whether [`pipeline`] passed one over because it had one.
    static WARMING: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
    static OPTIONAL_FILL: std::cell::Cell<Option<OptionalFill>> = const { std::cell::Cell::new(None) };
}

#[derive(Clone, Copy)]
pub(super) enum OptionalFill {
    Cached,
    Written,
    Unavailable,
}

/// A separate startup job can fill an ordinary exact cache entry without
/// changing the required creation or persistence accounting.
pub(super) fn fill_optional_blob(make: impl FnOnce()) -> OptionalFill {
    let previous = OPTIONAL_FILL.replace(Some(OptionalFill::Unavailable));
    unless_on_disk(true, make);
    OPTIONAL_FILL.replace(previous).unwrap_or(OptionalFill::Unavailable)
}

pub(super) fn filling_optional_blob() -> bool {
    OPTIONAL_FILL.get().is_some()
}

/// `make`'s result and whether it was passed over: with `warming`, a
/// graphics or mesh pipeline [`pipeline`] is asked for on this thread
/// meanwhile is not created if its entry is on disk or queued for the
/// writer ([`on_disk`]); `make` then sees the creation fail, and says
/// nothing of it ([`passed_over`]). For a pipeline made at the menu for
/// its blob alone (`super::make`): at a start after the first, every one.
pub(crate) fn unless_on_disk<T>(warming: bool, make: impl FnOnce() -> T) -> (T, bool) {
    WARMING.set((warming, false));
    let made = make();
    let (_, passed) = WARMING.replace((false, false));
    (made, passed)
}

/// Whether [`pipeline`] passed over the creation it was last asked for on
/// this thread ([`unless_on_disk`]): not a failure, and not to be tried
/// another way.
pub(crate) fn passed_over() -> bool {
    WARMING.get().1
}

/// Checks the cache during warming, before building the host description.
pub(crate) fn pass_over_if_on_disk(name: &str) -> bool {
    if WARMING.get().0 && on_disk(name) {
        WARMING.set((true, true));
        PASSED_OVER.fetch_add(1, Relaxed);
        return true;
    }
    false
}

/// Whether the entry named `name` is queued for the writer or on disk at
/// its full header's length (a damaged one is found when it is read).
fn on_disk(name: &str) -> bool {
    if QUEUED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|q| q.contains_key(name)) {
        return true;
    }
    let Some(dir) = entries() else { return false };
    if let Some(key) = parse_hex(name) {
        return disk_index(dir).contains(&key);
    }
    std::fs::metadata(path_of(dir, name)).is_ok_and(|m| m.is_file() && m.len() > HEADER as u64)
}

/// What [`read`] found for a pipeline.
enum Found {
    /// The host's blob.
    Blob(Arc<[u8]>),
    /// No entry.
    Absent,
    /// An entry that is short, of another tag or whose hash does not match.
    Damaged,
}

/// The entry named `name`: still in the writer's queue, or on disk.
fn read(name: &str) -> Found {
    if let Some(blob) = QUEUED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|q| q.get(name)) {
        return Found::Blob(blob.clone());
    }
    let Some(dir) = entries() else { return Found::Absent };
    let _zone = larp_tracy::zone!("pipeline blob: read");
    let began = Instant::now();
    let bytes = std::fs::read(path_of(dir, name));
    let found = match bytes {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Found::Absent,
        Err(_) => Found::Damaged,
        Ok(bytes) => validated_payload(&bytes)
            .map_or(Found::Damaged, |payload| Found::Blob(Arc::from(payload))),
    };
    COUNTS.read.add(began.elapsed());
    found
}

/// A time measured many times: how many, the total and the longest, in
/// microseconds.
struct Timed([AtomicU64; 3]);

impl Timed {
    const fn new() -> Timed {
        Timed([const { AtomicU64::new(0) }; 3])
    }

    fn add(&self, took: Duration) {
        let us = took.as_micros() as u64;
        self.0[0].fetch_add(1, Relaxed);
        self.0[1].fetch_add(us, Relaxed);
        self.0[2].fetch_max(us, Relaxed);
    }

    fn n(&self) -> u64 {
        self.0[0].load(Relaxed)
    }

    /// "<n> in <total> ms, longest <longest> ms".
    fn text(&self) -> String {
        let ms = |i: usize| self.0[i].load(Relaxed) as f64 / 1e3;
        format!("{} in {:.1} ms, longest {:.1} ms", self.n(), ms(1), ms(2))
    }
}

/// The kinds of pipeline [`pipeline`] is given.
const KINDS: [&str; 3] = ["compute", "graphics", "mesh"];

struct Counts {
    /// Pipelines whose entry was not on disk, was damaged, or was refused
    /// by the host (and created without it).
    absent: AtomicU64,
    damaged: AtomicU64,
    /// Entries written, and their bytes (header included); writes that
    /// failed; `GetCachedBlob` calls that failed.
    written: AtomicU64,
    written_bytes: AtomicU64,
    write_failed: AtomicU64,
    blob_failed: AtomicU64,
    /// Entries in the writer's queue now, and the most at once.
    queue: AtomicU64,
    queue_peak: AtomicU64,
    deferred_skipped: AtomicU64,
    write: Timed,
    get_blob: Timed,
    read: Timed,
    /// Creation by kind ([`KINDS`]): with a blob (accepted), and without.
    with_blob: [Timed; 3],
    without: [Timed; 3],
    /// The bytes of the blobs pipelines were created with, by kind: what a
    /// pipeline kept alive holds on the host's side is about its blob.
    blob_bytes: [AtomicU64; 3],
}

static COUNTS: Counts = Counts {
    absent: AtomicU64::new(0),
    damaged: AtomicU64::new(0),
    written: AtomicU64::new(0),
    written_bytes: AtomicU64::new(0),
    write_failed: AtomicU64::new(0),
    blob_failed: AtomicU64::new(0),
    queue: AtomicU64::new(0),
    queue_peak: AtomicU64::new(0),
    deferred_skipped: AtomicU64::new(0),
    write: Timed::new(),
    get_blob: Timed::new(),
    read: Timed::new(),
    with_blob: [const { Timed::new() }; 3],
    without: [const { Timed::new() }; 3],
    blob_bytes: [const { AtomicU64::new(0) }; 3],
};

/// Blobs the host refused at creation, by result code.
static REFUSED: Mutex<BTreeMap<i32, u64>> = Mutex::new(BTreeMap::new());

/// Pipelines not created because their entry was there ([`unless_on_disk`]).
pub(crate) static PASSED_OVER: AtomicU64 = AtomicU64::new(0);

/// Blobs handed to the writer and not on disk yet, by name: a second
/// pipeline of the same name meanwhile is given this one.
static QUEUED: Mutex<Option<HashMap<String, Arc<[u8]>>>> = Mutex::new(None);

#[derive(Clone, Copy)]
enum CacheStage {
    CachedCreate,
    FreshCreate,
    Extract,
}

fn native_thread_cpu_us() -> Option<u64> {
    if !crate::startup::handed_off() {
        return None;
    }
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own thread and four writable FILETIME values.
    let ok = unsafe { GetThreadTimes(GetCurrentThread(), &mut created, &mut exited, &mut kernel, &mut user) };
    let ticks = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ok != 0).then(|| ticks(kernel).saturating_add(ticks(user)) / 10)
}

fn note_slow_stage(stage: CacheStage, name: &str, elapsed: Duration, cpu_start: Option<u64>, ok: bool) {
    if !crate::startup::handed_off() || elapsed < Duration::from_millis(100) {
        return;
    }
    static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    let last = &LAST[stage as usize];
    let now = crate::host::now_ms().saturating_add(1);
    // Always report second-scale calls. Rate-limit ordinary slow calls by stage.
    if elapsed < Duration::from_secs(1)
        && last.fetch_update(Relaxed, Relaxed, |previous| {
            (previous == 0 || now.saturating_sub(previous) >= 1_000).then_some(now)
        }).is_err()
    {
        return;
    }
    let stage = match stage {
        CacheStage::CachedCreate => "cached_create",
        CacheStage::FreshCreate => "fresh_create",
        CacheStage::Extract => "extract",
    };
    let cpu_us = cpu_start.and_then(|start| native_thread_cpu_us().map(|end| end.saturating_sub(start)));
    tracing::info!(stage, blob_key = name, shaders = %label_now(), ms = elapsed.as_millis() as u64, cpu_us, ok,
        "Vi slow native PSO cache stage");
}

/// The pipeline named `name`, of `kind`: by `create` with its cached blob
/// if there is one, else (or if the host refuses it) by `create(None)`,
/// its blob then queued for the writer. Returned at once in every case.
pub(crate) fn pipeline(
    name: &str,
    kind: &str,
    create: impl Fn(Option<&[u8]>) -> windows::core::Result<ID3D12PipelineState>,
) -> windows::core::Result<ID3D12PipelineState> {
    if filling_optional_blob() {
        return optional_pipeline(name, create);
    }
    if kind != "compute" && pass_over_if_on_disk(name) {
        return Err(windows::core::Error::from(windows::Win32::Foundation::E_ABORT));
    }
    let kind = KINDS.iter().position(|&k| k == kind).unwrap_or(KINDS.len() - 1);
    let began = Instant::now();
    let (found, replace) = match read(name) {
        Found::Blob(blob) => {
            let cpu_start = native_thread_cpu_us();
            let created = Instant::now();
            let made = {
                let _call = call("load", name);
                create(Some(&blob))
            };
            let elapsed = created.elapsed();
            note_slow_stage(CacheStage::CachedCreate, name, elapsed, cpu_start, made.is_ok());
            match made {
                Ok(pso) => {
                    COUNTS.with_blob[kind].add(elapsed);
                    COUNTS.blob_bytes[kind].fetch_add(blob.len() as u64, Relaxed);
                    LOADED.fetch_add(1, Relaxed);
                    crate::host::trail(|| {
                        format!(
                            "pipeline blobs: created {} from its blob in {:.1} ms",
                            label_now(),
                            began.elapsed().as_secs_f64() * 1e3
                        )
                    });
                    return Ok(pso);
                }
                Err(e) => {
                    invalidate_indexed(name);
                    let first = {
                        let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
                        let first = refused.is_empty();
                        *refused.entry(e.code().0).or_default() += 1;
                        first
                    };
                    if first {
                        tracing::debug!(
                            error = %e,
                            "pipeline blobs: the host refused a cached blob (another driver, adapter or vkd3d-proton \
                             build, or a damaged blob), the pipeline is made without it and its entry replaced; the \
                             counts line has them by code"
                        );
                    }
                    (format!("its blob refused: {e}"), true)
                }
            }
        }
        Found::Absent => {
            if let (Some(index), Some(key)) = (DISK_INDEX.get(), parse_hex(name)) {
                index.remove(&key);
            }
            COUNTS.absent.fetch_add(1, Relaxed);
            ("no blob".to_owned(), false)
        }
        Found::Damaged => {
            invalidate_indexed(name);
            COUNTS.damaged.fetch_add(1, Relaxed);
            ("its blob damaged".to_owned(), true)
        }
    };
    let cpu_start = native_thread_cpu_us();
    let created = Instant::now();
    let made = {
        let _call = call("make", name);
        create(None)
    };
    let elapsed = created.elapsed();
    note_slow_stage(CacheStage::FreshCreate, name, elapsed, cpu_start, made.is_ok());
    let pso = made?;
    COUNTS.without[kind].add(elapsed);
    MADE.fetch_add(1, Relaxed);
    crate::host::trail(|| {
        format!(
            "pipeline blobs: made {} in {:.1} ms ({found})",
            label_now(),
            began.elapsed().as_secs_f64() * 1e3
        )
    });
    if DIR.get().is_none() {
        if crate::startup::active() {
            COUNTS.write_failed.fetch_add(1, Relaxed);
        }
        return Ok(pso);
    }
    if crate::startup::handed_off() {
        queue_extraction(name, &pso);
    } else if let Some(blob) = extract(name, &pso) {
        queue(name, blob, replace);
    }
    Ok(pso)
}

fn optional_pipeline(
    name: &str,
    create: impl FnOnce(Option<&[u8]>) -> windows::core::Result<ID3D12PipelineState>,
) -> windows::core::Result<ID3D12PipelineState> {
    if on_disk(name) {
        OPTIONAL_FILL.set(Some(OptionalFill::Cached));
        WARMING.set((true, true));
        return Err(windows::core::Error::from(windows::Win32::Foundation::E_ABORT));
    }
    let Some(dir) = entries() else {
        return Err(windows::core::Error::from(windows::Win32::Foundation::E_ABORT));
    };
    let pso = {
        let _call = call("optional startup", name);
        create(None)?
    };
    if let Ok(blob) = read_host_blob(&pso)
        && !blob.is_empty() && write(dir, disk_index(dir), name, &blob, false, false)
    {
        OPTIONAL_FILL.set(Some(OptionalFill::Written));
    }
    Ok(pso)
}

fn read_host_blob(pso: &ID3D12PipelineState) -> windows::core::Result<Arc<[u8]>> {
    let getting = larp_tracy::zone!("pipeline blob: get from the host");
    // SAFETY: a live pipeline; the blob is copied out before it is let go.
    let blob = unsafe { pso.GetCachedBlob() }.map(|blob| {
        // SAFETY: the blob's own bytes, alive until it is released.
        let bytes = unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) };
        Arc::<[u8]>::from(bytes)
    });
    drop(getting);
    blob
}

fn extract(name: &str, pso: &ID3D12PipelineState) -> Option<Arc<[u8]>> {
    let cpu_start = native_thread_cpu_us();
    let asked = Instant::now();
    let blob = read_host_blob(pso);
    let elapsed = asked.elapsed();
    COUNTS.get_blob.add(elapsed);
    note_slow_stage(CacheStage::Extract, name, elapsed, cpu_start, blob.as_ref().is_ok_and(|blob| !blob.is_empty()));
    match blob {
        Ok(blob) if !blob.is_empty() => Some(blob),
        Ok(_) => {
            COUNTS.blob_failed.fetch_add(1, Relaxed);
            None
        }
        Err(e) => {
            if COUNTS.blob_failed.fetch_add(1, Relaxed) == 0 {
                tracing::warn!(error = %e, "pipeline blobs: the host gave none for a pipeline, it is compiled again by the next run");
            }
            None
        }
    }
}

/// What the writer is given.
enum Job {
    /// An entry: written unless one is there already, or over it
    /// (`replace`: the one there was refused or damaged).
    Entry { name: String, blob: Arc<[u8]>, replace: bool },
    /// A freshly created gameplay PSO to extract and write on the same shard.
    Extract { name: String, pso: ID3D12PipelineState },
    /// The list of the title's creations, and the counts' line after it.
    Created,
}

/// Names held until their extraction and write have finished. If this
/// queue is full the new PSO can still render and the cache can be retried.
const MAX_DEFERRED_EXTRACTIONS: usize = 16;
static DEFERRED_EXTRACTIONS: Mutex<Vec<String>> = Mutex::new(Vec::new());

static FLUSH: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());
static CREATED_DIRS: OnceLock<RwLock<HashSet<PathBuf>>> = OnceLock::new();
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn writer_count(logical: usize) -> usize {
    (logical / 4).clamp(2, 4)
}

fn shard(name: &str, count: usize) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    name.hash(&mut hash);
    hash.finish() as usize % count
}

fn created_dirs() -> &'static RwLock<HashSet<PathBuf>> {
    CREATED_DIRS.get_or_init(|| RwLock::new(HashSet::new()))
}

fn ensure_parent_dir(parent: &Path) -> std::io::Result<()> {
    let cache = created_dirs();
    if !cache
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .contains(parent)
    {
        std::fs::create_dir_all(parent)?;
        cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(parent.to_path_buf());
    }
    Ok(())
}

fn reserve_extraction(pending: &mut Vec<String>, name: &str) -> bool {
    if pending.len() >= MAX_DEFERRED_EXTRACTIONS || pending.iter().any(|key| key == name) {
        return false;
    }
    pending.push(name.to_owned());
    true
}

fn queue_extraction(name: &str, pso: &ID3D12PipelineState) {
    let mut pending = DEFERRED_EXTRACTIONS.lock().unwrap_or_else(|e| e.into_inner());
    if !reserve_extraction(&mut pending, name) {
        COUNTS.deferred_skipped.fetch_add(1, Relaxed);
        return;
    }
    count_job();
    let sent = send(Job::Extract { name: name.to_owned(), pso: pso.clone() });
    drop(pending);
    if !sent {
        COUNTS.write_failed.fetch_add(1, Relaxed);
        finish_extraction(name);
    }
}

fn finish_extraction(name: &str) {
    DEFERRED_EXTRACTIONS.lock().unwrap_or_else(|e| e.into_inner()).retain(|key| key != name);
    finish_job();
}

fn count_job() {
    COUNTS.queue_peak.fetch_max(COUNTS.queue.fetch_add(1, Relaxed) + 1, Relaxed);
}

/// Hands `blob` to the writer.
fn queue(name: &str, blob: Arc<[u8]>, replace: bool) {
    let mut queued = QUEUED.lock().unwrap_or_else(|e| e.into_inner());
    queued
        .get_or_insert_with(HashMap::new)
        .insert(name.to_owned(), Arc::clone(&blob));
    count_job();
    // Keep insertion and submission in the same order for jobs sharing a key.
    let sent = send(Job::Entry {
        name: name.to_owned(),
        blob: Arc::clone(&blob),
        replace,
    });
    drop(queued);
    if !sent {
        COUNTS.write_failed.fetch_add(1, Relaxed);
        forget(name, &blob);
    }
}

/// Removes a finished job's entry if a later job has not replaced it.
fn forget(name: &str, blob: &Arc<[u8]>) {
    if let Some(queued) = QUEUED.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        && queued
            .get(name)
            .is_some_and(|entry| Arc::ptr_eq(entry, blob))
    {
        queued.remove(name);
    }
    finish_job();
}

fn finish_job() {
    if COUNTS.queue.fetch_sub(1, AcqRel) == 1 {
        let (lock, done) = &FLUSH;
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        done.notify_all();
    }
}

/// Sends `job` to a writer shard, starting the pool on first use.
fn send(job: Job) -> bool {
    static WRITERS: OnceLock<Vec<Sender<Job>>> = OnceLock::new();
    let writers = WRITERS.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
        let count = writer_count(logical);
        let mut writers = Vec::with_capacity(count);
        for i in 0..count {
            let (sender, jobs) = channel();
            let worker = std::thread::Builder::new().name(format!("larp-pipeline-blobs-{i}")).spawn(move || {
                // Below the title's threads and ours that it waits for.
                // SAFETY: a plain call on our own thread.
                unsafe {
                    use windows::Win32::System::Threading::*;
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }
                for job in jobs {
                    match job {
                        Job::Entry { name, blob, replace } => {
                            if let Some(dir) = entries() {
                                write(dir, disk_index(dir), &name, &blob, replace, true);
                            } else if crate::startup::active() {
                                COUNTS.write_failed.fetch_add(1, Relaxed);
                            }
                            forget(&name, &blob);
                        }
                        Job::Extract { name, pso } => {
                            if let Some(blob) = extract(&name, &pso) && let Some(dir) = entries() {
                                // This blob comes from an exact, successful fresh creation.
                                // Publish it even if a duplicate request found a stale entry.
                                write(dir, disk_index(dir), &name, &blob, true, true);
                            }
                            drop(pso);
                            finish_extraction(&name);
                        }
                        Job::Created => {
                            save_created();
                            say("a save of the list");
                        }
                    }
                }
            });
            match worker {
                Ok(_) => writers.push(sender),
                Err(error) => tracing::warn!(%error, worker = i, "pipeline blobs: writer thread did not start"),
            }
        }
        writers
    });
    if writers.is_empty() {
        return false;
    }
    let index = match &job {
        Job::Entry { name, .. } | Job::Extract { name, .. } => shard(name, writers.len()),
        Job::Created => 0,
    };
    writers[index].send(job).is_ok()
}

/// Writes to a unique temporary path beside the entry, then renames it when whole.
fn write(dir: &Path, index: &DiskIndex, name: &str, blob: &[u8], replace: bool, required: bool) -> bool {
    let _zone = larp_tracy::zone!("pipeline blob: write");
    let path = path_of(dir, name);
    let key = parse_hex(name);
    if !replace && std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() > HEADER as u64) {
        if let Some(key) = key {
            index.insert(key);
        }
        return true;
    }
    let began = Instant::now();
    let seq = TMP_SEQ.fetch_add(1, Relaxed);
    let tmp = path.with_extension(format!("{}.{seq}.tmp", std::process::id()));
    let written = (|| -> std::io::Result<()> {
        let parent = path.parent().expect("blob path has a parent");
        ensure_parent_dir(parent)?;
        let mut file = match std::fs::File::create(&tmp) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                created_dirs()
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(parent);
                ensure_parent_dir(parent)?;
                std::fs::File::create(&tmp)?
            }
            result => result?,
        };
        use std::io::Write;
        thread_local! {
            static WRITE_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        }
        WRITE_BUF.with(|buf| {
            let mut buf = buf.borrow_mut();
            buf.reserve(HEADER + blob.len());
            buf.extend_from_slice(&header(blob));
            buf.extend_from_slice(blob);
            let result = file.write_all(&buf);
            buf.clear();
            if buf.capacity() > (4 << 20) {
                buf.shrink_to(1 << 20);
            }
            result
        })?;
        if crate::startup::active() {
            file.sync_data()?;
        }
        drop(file);
        std::fs::rename(&tmp, &path)
    })();
    if required {
        COUNTS.write.add(began.elapsed());
    }
    match written {
        Ok(()) => {
            if let Some(key) = key {
                index.insert(key);
            }
            if required {
                COUNTS.written.fetch_add(1, Relaxed);
                COUNTS.written_bytes.fetch_add((HEADER + blob.len()) as u64, Relaxed);
            }
            true
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            if required && COUNTS.write_failed.fetch_add(1, Relaxed) == 0 {
                tracing::warn!(error = %e, path = %path.display(), "pipeline blobs: an entry was not written");
            }
            false
        }
    }
}

/// Called once a second by the host's sweep: at most
/// every 20 s, when the title created pipelines the list lacks or
/// entries were written since the last time, the writer appends to the
/// list and says the counts.
pub(crate) fn save_soon() {
    // Managed startup commits the catalog itself before publishing a receipt.
    if crate::startup::active() {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms();
    if now < LAST.load(Relaxed) + 20_000 {
        return;
    }
    let written = COUNTS.written.load(Relaxed);
    if !super::created::waiting() && !super::required::dirty() && WRITTEN.load(Relaxed) == written {
        return;
    }
    LAST.store(now, Relaxed);
    WRITTEN.store(written, Relaxed);
    send(Job::Created);
}

pub(crate) fn startup_pending_writes() -> u64 {
    COUNTS.queue.load(Acquire)
}

/// The engine stays gated until all submitted writes finish and the queued catalog is persisted.
pub(crate) fn flush_startup_cache() -> Result<(), String> {
    let (lock, done) = &FLUSH;
    let guard = lock.lock().unwrap_or_else(|error| error.into_inner());
    let (guard, _) = done.wait_timeout_while(guard, Duration::from_secs(120), |_| {
        startup_pending_writes() != 0
    }).unwrap_or_else(|error| error.into_inner());
    let pending = startup_pending_writes();
    drop(guard);
    let mut write_failed = COUNTS.write_failed.load(Acquire);
    let no_blob = COUNTS.blob_failed.load(Acquire);
    if pending == 0 && let Some(Err(error)) = super::created::save()
    {
        println!("Error: cannot save the Vi startup pipeline catalog: {error}");
        write_failed += 1;
    }
    println!(
        "VI_PRESTART_CACHE loaded={} compiled={} written={} pending={pending} write_failed={write_failed} no_blob={no_blob}",
        LOADED.load(Relaxed), MADE.load(Relaxed), COUNTS.written.load(Relaxed)
    );
    if pending != 0 || write_failed != 0 || no_blob != 0 {
        return Err("Vi startup cache did not persist every usable pipeline".into());
    }
    Ok(())
}

/// At the end (`end_title`): waits up to 2 s for the
/// writer's queue to be written, then says the counts.
pub(crate) fn end() {
    let (lock, done) = &FLUSH;
    let held = lock.lock().unwrap_or_else(|e| e.into_inner());
    drop(
        done.wait_timeout_while(held, Duration::from_secs(2), |_| {
            COUNTS.queue.load(Acquire) > 0
        })
        .unwrap_or_else(|e| e.into_inner()),
    );
    say("the end");
}

/// The counts' line, said `at` a save of the list, the end, or the
/// diagnostics report.
fn say(at: &str) {
    let refused = {
        let refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
        let n: u64 = refused.values().sum();
        let codes: Vec<String> = refused.iter().map(|(code, n)| format!("{n} with {:#x}", *code as u32)).collect();
        if codes.is_empty() { "0".to_owned() } else { format!("{n} ({})", codes.join(", ")) }
    };
    let by_kind = |timed: &[Timed; 3]| {
        KINDS.iter().zip(timed).map(|(kind, t)| format!("{kind} {}", t.text())).collect::<Vec<_>>().join("; ")
    };
    let blob_mb = KINDS
        .iter()
        .zip(&COUNTS.blob_bytes)
        .map(|(kind, b)| format!("{kind} {:.0}", b.load(Relaxed) as f64 / 1e6))
        .collect::<Vec<_>>()
        .join("; ");
    let loaded: u64 = COUNTS.with_blob.iter().map(Timed::n).sum();
    let made: u64 = COUNTS.without.iter().map(Timed::n).sum();
    tracing::debug!(
        at,
        loaded_with_blob = loaded,
        made_without = made,
        no_entry = COUNTS.absent.load(Relaxed),
        damaged = COUNTS.damaged.load(Relaxed),
        refused = %refused,
        written = COUNTS.written.load(Relaxed),
        written_mb = format_args!("{:.1}", COUNTS.written_bytes.load(Relaxed) as f64 / 1e6),
        write_failed = COUNTS.write_failed.load(Relaxed),
        no_blob_from_host = COUNTS.blob_failed.load(Relaxed),
        queue_now = COUNTS.queue.load(Relaxed),
        queue_peak = COUNTS.queue_peak.load(Relaxed),
        deferred_skipped = COUNTS.deferred_skipped.load(Relaxed),
        writes = %COUNTS.write.text(),
        get_cached_blob = %COUNTS.get_blob.text(),
        reads = %COUNTS.read.text(),
        create_with_blob = %by_kind(&COUNTS.with_blob),
        create_without = %by_kind(&COUNTS.without),
        blob_mb = %blob_mb,
        "pipeline blobs since the start: pipelines created with their blob and made without one (no entry \
         on disk, a damaged entry, or a blob the host refused, by result code), entries written by the writer \
         thread and their MB, its queue now and at most, and the times: writes, GetCachedBlob, reads, creation \
         with a blob and without by kind, and the MB of the blobs created with by kind"
    );
}

/// The diagnostics report's line (`copystat`).
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    say("the diagnostics report");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_uses_metadata_and_load_validates_payload() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("larp-blob-scan-{}", std::process::id()));
        std::fs::create_dir(&root)?;
        let name = "01000000000000000000000000000000";
        let key = parse_hex(name).unwrap();
        let path = path_of(&root, name);
        let other = "02000000000000000000000000000000";
        let other_key = parse_hex(other).unwrap();
        let other_path = path_of(&root, other);
        std::fs::create_dir(path.parent().unwrap())?;
        std::fs::create_dir(other_path.parent().unwrap())?;
        std::fs::write(&path, [0u8; HEADER + 1])?;
        std::fs::write(&other_path, [0u8; HEADER])?;
        let index = DiskIndex::scan(&root);
        assert!(index.contains(&key));
        assert!(!index.contains(&other_key));
        assert!(validated_payload(&std::fs::read(&path)?).is_none());

        index.remove(&key);
        assert!(write(&root, &index, name, b"repaired", true, true));
        assert!(index.contains(&key));
        let mut bytes = std::fs::read(&path)?;
        assert_eq!(validated_payload(&bytes), Some(b"repaired".as_slice()));
        bytes[HEADER] ^= 1;
        assert!(validated_payload(&bytes).is_none());

        std::fs::remove_file(&path)?;
        std::fs::remove_dir(path.parent().unwrap())?;
        assert!(write(&root, &index, name, b"recreated directory", false, false));
        assert_eq!(
            validated_payload(&std::fs::read(&path)?),
            Some(b"recreated directory".as_slice())
        );
        std::fs::remove_file(&path)?;
        std::fs::remove_file(&other_path)?;
        std::fs::remove_dir(path.parent().unwrap())?;
        std::fs::remove_dir(other_path.parent().unwrap())?;
        std::fs::remove_dir(root)
    }

    #[test]
    fn optional_blob_errors_do_not_change_required_persistence_accounting() -> std::io::Result<()> {
        let blocked = std::env::temp_dir().join(format!("larp-optional-blocked-{}", std::process::id()));
        std::fs::write(&blocked, b"a regular file, not a cache directory")?;
        let index = DiskIndex::scan(&blocked);
        let failed = COUNTS.write_failed.load(Acquire);
        let no_blob = COUNTS.blob_failed.load(Acquire);
        assert!(!write(&blocked, &index, "01000000000000000000000000000000", b"optional", false, false));
        assert_eq!(COUNTS.write_failed.load(Acquire), failed);
        assert_eq!(COUNTS.blob_failed.load(Acquire), no_blob);
        assert!(matches!(fill_optional_blob(|| ()), OptionalFill::Unavailable));
        assert!(!filling_optional_blob());
        std::fs::remove_file(blocked)
    }

    #[test]
    fn gameplay_extraction_queue_deduplicates_and_bounds_live_handles() {
        let mut pending = Vec::new();
        assert!(reserve_extraction(&mut pending, "one"));
        assert!(!reserve_extraction(&mut pending, "one"));
        for i in 1..MAX_DEFERRED_EXTRACTIONS {
            assert!(reserve_extraction(&mut pending, &format!("entry {i}")));
        }
        assert!(!reserve_extraction(&mut pending, "next"));
        pending.retain(|name| name != "one");
        assert!(reserve_extraction(&mut pending, "next"));
        assert_eq!(pending.len(), MAX_DEFERRED_EXTRACTIONS);
    }

    #[test]
    fn flush_waits_for_writes_on_every_shard() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("larp-blob-writers-{}", std::process::id()));
        std::fs::create_dir(&root)?;
        use_pipeline_cache(root.clone());
        let dir = entries().expect("pipeline cache has an entries directory");
        assert!(dir.starts_with(&root));

        let keys: Vec<_> = (0..32).map(|i| format!("{i:032x}")).collect();
        for name in &keys {
            queue(name, Arc::from(name.as_bytes()), false);
        }
        let last = &keys[0];
        queue(last, Arc::from(b"replacement".as_slice()), true);
        end();

        assert_eq!(COUNTS.queue.load(Acquire), 0);
        for name in &keys {
            let path = path_of(dir, name);
            let bytes = std::fs::read(&path)?;
            let expected = if name == last {
                b"replacement".as_slice()
            } else {
                name.as_bytes()
            };
            assert_eq!(validated_payload(&bytes), Some(expected));
            assert!(on_disk(name));
            std::fs::remove_file(path)?;
        }
        std::fs::remove_dir(dir.join("00"))?;
        std::fs::remove_dir(dir)?;
        std::fs::remove_dir(root)
    }
}
