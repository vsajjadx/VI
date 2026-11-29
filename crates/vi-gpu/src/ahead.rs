//! Buffers of 64 KiB made ahead of the title's need for them.
//!
//! Every title buffer gets a copy of the host's, rounded up to 64 KiB, and with
//! `VI_CARD_BUFFERS` a second one in the card's memory. Making one pair takes about
//! 0.8 ms (two committed resources, each waited for until its memory is there), and the title
//! asks for thousands in the frame a scene starts in: the first frame with a 3D scene of a new
//! game made 3,450 of them and stood for 2.8 s of its 4 s over them alone (run full1,
//! 2026-11-27, RTX 4070 SUPER + Ryzen 7 7800X3D), and while a scene streams in about a
//! thousand a second are made by the threads a frame waits for.
//!
//! A thread of low priority makes them while the title shows its logos and keeps some in
//! store afterwards (`VI_BUFFERS_AHEAD=<n>`: that many at first, at most 1024 kept
//! afterwards; default 4096; `0`: none, every buffer is made when it is asked for, as before).
//! A buffer taken from here is what [`crate::host::Host::shared_buffer`] or
//! [`crate::host::Host::uav_buffer`] would have made then: new, zeroed, its memory there.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// The size of the buffers made ahead: what a title buffer of up to 64 KiB is rounded to.
pub(crate) const SIZE: u64 = 1 << 16;

/// Kept in store once the first lot is made.
const KEPT: usize = 1024;

/// A buffer the CPU maps, and where.
struct Shared(ID3D12Resource, usize);

// SAFETY: D3D12 objects are free-threaded; the address is of the buffer's own mapping, which
// lives as long as it does.
unsafe impl Send for Shared {}

struct Card(ID3D12Resource);

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Card {}

static SHARED: Mutex<Vec<Shared>> = Mutex::new(Vec::new());
static CARD: Mutex<Vec<Card>> = Mutex::new(Vec::new());
/// Whether the title's buffers get a side in the card's memory (seen by `crate::shadow`).
static CARD_WANTED: AtomicBool = AtomicBool::new(false);
/// Taken from the store: buffers the CPU maps, buffers on the card.
static TAKEN: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

// The worker prepares empty, resident backing only, with no title bytes.
const LOAD_LIMIT: u64 = 96 << 20;
const LOAD_RESOURCE_LIMIT: u64 = 16 << 20;
const LOAD_BATCH_BYTES: u64 = 32 << 20;
const LOAD_BATCH_COUNT: usize = 16;
const LOAD_REQUESTS: usize = 128;
const LOAD_PER_SIZE: usize = 32;
const LOAD_HEADROOM: u64 = 6 << 30;

struct LoadStock {
    waiting: VecDeque<u64>,
    ready: Vec<(u64, Shared)>,
    bytes: u64,
}

static LOAD: Mutex<[LoadStock; 2]> = Mutex::new([const {
    LoadStock { waiting: VecDeque::new(), ready: Vec::new(), bytes: 0 }
}; 2]);
static LOAD_THREAD: OnceLock<std::thread::Thread> = OnceLock::new();
static LOAD_TAKEN: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];

fn load_buffers() -> bool {
    // VI_LOAD_BUFFER_PREP=1 prepares larger backing only on a useful hint.
    crate::asked_for!("VI_LOAD_BUFFER_PREP")
}

fn useful(size: u64) -> bool {
    (SIZE + 1..=LOAD_RESOURCE_LIMIT).contains(&size)
}

/// Hints at an exact width without waiting or starting a worker. The
/// already-started worker checks whether to prepare a device-local side.
pub(crate) fn request(size: u64) {
    if !load_buffers() || !useful(size) {
        return;
    }
    let Ok(mut stocks) = LOAD.try_lock() else { return };
    let mut queued = false;
    for stock in stocks.iter_mut() {
        let already = stock.waiting.iter().filter(|&&s| s == size).count()
            + stock.ready.iter().filter(|(s, _)| *s == size).count();
        if stock.waiting.len() < LOAD_REQUESTS && already < LOAD_PER_SIZE {
            stock.waiting.push_back(size);
            queued = true;
        }
    }
    drop(stocks);
    if queued && let Some(worker) = LOAD_THREAD.get() {
        worker.unpark();
    }
}

fn take_load(size: u64, card: bool) -> Option<Shared> {
    if !load_buffers() || !useful(size) {
        return None;
    }
    let kind = usize::from(card);
    let made = LOAD.try_lock().ok().and_then(|mut stocks| {
        let stock = &mut stocks[kind];
        if let Some(index) = stock.ready.iter().position(|(s, _)| *s == size) {
            stock.bytes -= size.next_multiple_of(SIZE);
            return Some(stock.ready.swap_remove(index).1);
        }
        // The caller will make this one itself; a queued hint for it is moot.
        if let Some(index) = stock.waiting.iter().position(|&s| s == size) {
            stock.waiting.remove(index);
        }
        None
    });
    LOAD_TAKEN[2 * kind + usize::from(made.is_none())].fetch_add(1, Ordering::Relaxed);
    made
}

pub(crate) fn take_shared(size: u64) -> Option<(ID3D12Resource, *mut u8)> {
    take_load(size, false).map(|Shared(buffer, data)| (buffer, data as *mut u8))
}

pub(crate) fn take_card(size: u64) -> Option<ID3D12Resource> {
    take_load(size, true).map(|Shared(buffer, _)| buffer)
}

fn fill_load(host: &crate::host::Host, card: bool, mut room: u64) {
    let kind = usize::from(card);
    let sizes = {
        let mut stocks = LOAD.lock().unwrap_or_else(|e| e.into_inner());
        let stock = &mut stocks[kind];
        if room <= SIZE {
            stock.waiting.clear();
            return;
        }
        room = room.min(LOAD_LIMIT - stock.bytes).min(LOAD_BATCH_BYTES);
        let mut sizes = Vec::new();
        stock.waiting.retain(|&size| {
            if card && !crate::shadow::ahead_card_eligible(size) {
                return false;
            }
            let charge = size.next_multiple_of(SIZE);
            if sizes.len() == LOAD_BATCH_COUNT || charge > room {
                return true;
            }
            sizes.push(size);
            room -= charge;
            false
        });
        sizes
    };
    if sizes.is_empty() {
        return;
    }
    let made = host.prepare_buffer_batch(&sizes, card);
    let mut stocks = LOAD.lock().unwrap_or_else(|e| e.into_inner());
    let stock = &mut stocks[kind];
    for (size, item) in sizes.into_iter().zip(made) {
        if let Some((buffer, data)) = item {
            stock.bytes += size.next_multiple_of(SIZE);
            stock.ready.push((size, Shared(buffer, data as usize)));
        }
    }
}

fn fill_small(host: &crate::host::Host, shared: usize, card: usize) {
    let widths = [SIZE; LOAD_BATCH_COUNT];
    if shared != 0 {
        let made = host.prepare_buffer_batch(&widths[..shared], false);
        SHARED.lock().unwrap_or_else(|e| e.into_inner()).extend(
            made.into_iter().flatten().map(|(buffer, data)| Shared(buffer, data as usize)),
        );
    }
    if card != 0 {
        let made = host.prepare_buffer_batch(&widths[..card], true);
        CARD.lock().unwrap_or_else(|e| e.into_inner()).extend(made.into_iter().flatten().map(|(buffer, _)| Card(buffer)));
    }
}

fn first() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("VI_BUFFERS_AHEAD").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(4096).min(16384)
    })
}

/// Starts the thread that makes the buffers, once. Called when the first title buffer of any
/// size gets a copy in the card's memory ([`want_card`]), which is in a run's first second:
/// the store is full long before the first frame with a scene (started at the first buffer of
/// [`SIZE`], as until run v1q of 2026-11-27, it was 46 s into the run and 2 s before that
/// frame: 1,806 of its 3,674 buffers were still made when asked for).
///
/// Not at the first buffer of ours of any kind: the tools make such buffers too, and `vi
/// warm` starts a process for every 40 pipelines. With 4,096 buffers made in each of them it
/// compiled 18 pipelines a second in place of 350 (2026-11-27, 88,604 pipelines).
pub(crate) fn start() {
    if first() == 0 && !load_buffers() {
        return;
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        if std::thread::Builder::new().name("vi-ahead".into()).spawn(fill).is_err() {
            tracing::warn!("no thread for the buffers made ahead: each is made when it is asked for");
        }
    });
}

/// Says that the title's buffers get a side in the card's memory, so such buffers are made
/// ahead from now on.
pub(crate) fn want_card() {
    CARD_WANTED.store(true, Ordering::Relaxed);
    start();
}

/// A buffer of [`SIZE`] the CPU maps, if one is in store.
pub(crate) fn shared() -> Option<(ID3D12Resource, *mut u8)> {
    if first() == 0 {
        return None;
    }
    let made = SHARED.lock().unwrap_or_else(|e| e.into_inner()).pop()?;
    TAKEN[0].fetch_add(1, Ordering::Relaxed);
    Some((made.0, made.1 as *mut u8))
}

/// A buffer of [`SIZE`] in the card's memory, if one is in store. Asking says that the
/// title's buffers get such a side, so they are made ahead from now on.
pub(crate) fn card() -> Option<ID3D12Resource> {
    if first() == 0 {
        return None;
    }
    CARD_WANTED.store(true, Ordering::Relaxed);
    let made = CARD.lock().unwrap_or_else(|e| e.into_inner()).pop()?;
    TAKEN[1].fetch_add(1, Ordering::Relaxed);
    Some(made.0)
}

fn fill() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: this thread's own priority.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    }
    // (The first buffer may be asked for while the host is still being set up.)
    let mut waited = 0;
    let host = loop {
        if let Some(host) = crate::host::host() {
            break host;
        }
        waited += 1;
        if waited > 1200 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let began = Instant::now();
    let mut want = first();
    let mut said = false;
    let load = load_buffers();
    let mut reported = ([0; 4], began);
    if load {
        let _ = LOAD_THREAD.set(std::thread::current());
    }
    loop {
        let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner()).len();
        let card = CARD.lock().unwrap_or_else(|e| e.into_inner()).len();
        let card_wanted = CARD_WANTED.load(Ordering::Relaxed);
        // On the card only while it has room to spare: a store there must not take what
        // textures need (seven tenths of the budget; the title's own copies stop at eight).
        let local = card_wanted.then(|| host.video_memory()).flatten()
            .map(|[budget, used, ..]| (budget / 100 * 70).saturating_sub(used));
        let card_room = card_wanted && local.is_none_or(|room| room >= SIZE);
        let (more_shared, more_card) = (shared < want, card < want && card_room);
        if load {
            crate::residency::refresh();
            let room = if crate::residency::pressured() { 0 } else { crate::residency::headroom().unwrap_or(0) };
            let exact_room = room.saturating_sub(LOAD_HEADROOM);
            let ready = card_wanted && host.card_ready();
            fill_load(host, false, exact_room);
            if ready && crate::shadow::ahead_card_eligible(LOAD_RESOURCE_LIMIT) {
                // Resolve card limits outside the stock lock. The shared
                // batch above admitted at most LOAD_BATCH_BYTES.
                fill_load(host, true, exact_room.saturating_sub(LOAD_BATCH_BYTES).min(local.unwrap_or(0)));
            }
            if reported.1.elapsed() >= Duration::from_secs(5) {
                let counts = LOAD_TAKEN.each_ref().map(|n| n.load(Ordering::Relaxed));
                if counts != reported.0 {
                    let [shared_hits, shared_misses, card_hits, card_misses] = counts;
                    let stocks = LOAD.lock().unwrap_or_else(|e| e.into_inner());
                    let [shared_bytes, card_bytes] = stocks.each_ref().map(|stock| stock.bytes);
                    drop(stocks);
                    tracing::info!(shared_hits, shared_misses, card_hits, card_misses, shared_bytes, card_bytes,
                        "prepared exact-width buffer backing (VI_LOAD_BUFFER_PREP)");
                }
                reported = (counts, Instant::now());
            }
            let small_room = (room.saturating_sub(4 << 30) / SIZE) as usize;
            let shared_n = want.saturating_sub(shared).min(LOAD_BATCH_COUNT).min(small_room);
            let card_n = if ready && more_card {
                want.saturating_sub(card).min(LOAD_BATCH_COUNT)
                    .min(local.map_or(LOAD_BATCH_COUNT, |room| (room.saturating_sub(LOAD_BATCH_BYTES) / SIZE) as usize))
                    .min(small_room.saturating_sub(shared_n))
            } else {
                0
            };
            if shared_n != 0 || card_n != 0 {
                fill_small(host, shared_n, card_n);
                continue;
            }
            if more_shared || more_card {
                std::thread::park_timeout(Duration::from_millis(20));
                continue;
            }
        }
        if !more_shared && !more_card {
            if !said && want != 0 && shared >= want && (card >= want || !card_room) && card_wanted {
                said = true;
                tracing::info!(
                    "buffers of 64 KiB made ahead (VI_BUFFERS_AHEAD={}): {} the CPU maps, {} on the card, in store {:.1} s after \
                     the first title buffer got its copy on the card; taken meanwhile {} and {}; from now on {} are kept",
                    first(),
                    shared,
                    card,
                    began.elapsed().as_secs_f64(),
                    TAKEN[0].load(Ordering::Relaxed),
                    TAKEN[1].load(Ordering::Relaxed),
                    first().min(KEPT)
                );
                want = first().min(KEPT);
            }
            let idle = Duration::from_millis(if said { 20 } else { 50 });
            if load {
                std::thread::park_timeout(idle);
            } else {
                std::thread::sleep(idle);
            }
            continue;
        }
        if more_shared
            && let Some((buffer, data)) = host.shared_buffer_now(SIZE)
        {
            SHARED.lock().unwrap_or_else(|e| e.into_inner()).push(Shared(buffer, data as usize));
        }
        if more_card
            && let Some(buffer) = host.uav_buffer(SIZE)
        {
            CARD.lock().unwrap_or_else(|e| e.into_inner()).push(Card(buffer));
        }
    }
}
