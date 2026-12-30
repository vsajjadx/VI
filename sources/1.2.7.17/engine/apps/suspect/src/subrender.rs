//! The logical CPU count sets the default recorder budget. `SUSPECT_SUBRENDER_WORKERS` (or
//! `SUSPECT_RECORDER_WORKERS`) selects an explicit count, and
//! `SUSPECT_SUBRENDER_CAP` limits it. The native launch count supports 1–5.
//!
//! The title records its parallel render phases on five threads, a count
//! compiled into it: its per-thread data are static arrays of five (by the
//! index byte in the thread's TLS block) or six (by index + flag, the
//! render thread first), addressed from some four thousand instructions,
//! and a setter called off those threads changes all six elements with
//! code written out six times. What is done about each, before the title
//! runs (the arrays first, the count last):
//!
//! 1. Every such array is moved to memory near the image with room behind
//!    it, and every instruction that addresses it is aimed there
//!    (`suspect_loader::move_data`, which finds them itself and refuses on
//!    a count the build's table does not give). The first elements stay as
//!    they are laid out, so the title's code for its own five is unchanged.
//! 2. An added thread gets an index byte the build never used
//!    (`suspect_game::subrender`, `added`), so its elements lie in that
//!    room, and the title's indexed code serves it as written.
//! 3. The setters that change "all six" are detoured to a thunk that runs
//!    each again for every added element (`suspect_loader`, `replay`), from
//!    the first start of the recording threads on.
//! 4. What the title counts or encodes by thread: the count itself, the
//!    index byte a thread is given, the waiter's tag in a task's budget
//!    word (the thread's number, so it stays in four bits), the ranks that
//!    have a page reservation, and the mask of slots its contexts take in
//!    the textures' state records (a byte: eight threads at most). A record
//!    has two pointers for each of five such slots; an added thread's are
//!    kept here, by the record's address (`track_cell`).
//! 5. Arrays inside objects (the particle manager's, the async queue's
//!    events, the render-phase objects' viewports): the object is made
//!    longer and the added elements lie behind its end, or the array is
//!    used at its end. Where the title builds or rewrites an array element
//!    by element, with code written out for five, the added elements are
//!    done right after its last (`suspect_loader::call_after`): the same
//!    call, or a copy of the last element where the title makes them alike.
//!
//! Async compute is turned off by the title's own switch: each recording
//! thread would have a second context for it, and the title has twelve
//! track slots for all its contexts (the render thread's and five threads'
//! two each are eleven).
//!
//! After the arrays are moved, a step that fails leaves the title's count
//! at five: the moved arrays alone change nothing it does.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use suspect_game::subrender::{Act, By, Fill, Subrender, Table};

/// The build's recording threads, and the elements it has by slot.
const BUILT: usize = 5;

struct Live {
    table: &'static Subrender,
    base: usize,
    /// Where each of the table's arrays is now.
    homes: Vec<usize>,
    /// The index bytes of the threads added.
    added: &'static [u8],
}

static LIVE: OnceLock<Live> = OnceLock::new();

/// The element of an added thread (its number among the added ones, its
/// index byte) in an array addressed by `by`.
fn element(by: By, k: usize, index: u8) -> usize {
    match by {
        By::Slot => index as usize + 1,
        By::Worker => index as usize,
        By::Thread | By::Rank => BUILT + k,
    }
}

/// The elements the build has in an array, and the elements it gets.
fn elements(by: By, highest: u8) -> (usize, usize) {
    match by {
        By::Slot => (BUILT + 1, highest as usize + 2),
        By::Worker => (BUILT, highest as usize + 1),
        By::Thread | By::Rank => (BUILT, 16),
    }
}

/// The bytes a moved array gets: every row where it is, and the last one
/// as long as the highest element needs.
fn room(t: &Table, highest: u8) -> usize {
    let (built, all) = elements(t.by, highest);
    t.len - built * t.stride + all * t.stride
}

impl Live {
    /// Calls `each` with the address of every added thread's element in
    /// every row of array `i`, and of the build's last element in that row.
    fn added_elements(&self, i: usize, mut each: impl FnMut(usize, usize)) {
        let t = &self.table.tables[i];
        let (built, _) = elements(t.by, 0);
        for &row in t.rows {
            let first = self.homes[i] + row;
            for (k, &index) in self.added.iter().enumerate() {
                each(first + element(t.by, k, index) * t.stride, first + (built - 1) * t.stride);
            }
        }
    }
}

/// Fast non-cryptographic hasher for pointer/tuple keys in `TRACK` shards.
#[derive(Default)]
struct FastHash(u64);

impl std::hash::Hasher for FastHash {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.0 = (self.0.rotate_left(5) ^ (i as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<FastHash>>;

const TRACK_SHARDS: usize = 64;
const TRACK_TLS_SLOTS: usize = 512;

#[inline]
fn track_hash(entry: usize) -> usize {
    ((entry >> 6).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 55) as usize
}

/// The pointers a texture's state record would hold for the queue slots
/// behind the build's five (two for each: `first_use_rec`, `worker_xrec`),
/// by the record's address, sharded across 64 locks. A record's cells are
/// never taken away: the title clears a record it allocates, and so are
/// they then (in place), which lets each recording thread cache `(entry, ptr)`
/// lock-free in TLS forever.
static TRACK: [std::sync::RwLock<Option<FastMap<usize, &'static [std::sync::atomic::AtomicU64; 6]>>>;
    TRACK_SHARDS] = [const { std::sync::RwLock::new(None) }; TRACK_SHARDS];

thread_local! {
    static TRACK_TLS: std::cell::UnsafeCell<[(usize, *const [std::sync::atomic::AtomicU64; 6]); TRACK_TLS_SLOTS]> =
        const { std::cell::UnsafeCell::new([(0, std::ptr::null()); TRACK_TLS_SLOTS]) };
    static LOCAL_SHADOW_VIEWS: std::cell::RefCell<FastMap<(usize, usize, usize), usize>> =
        std::cell::RefCell::new(FastMap::default());
}

/// Where record `entry` keeps pointer `kind` (0, 1) of queue slot `slot`
/// (5 to 7).
extern "C" fn track_cell(entry: usize, slot: usize, kind: usize) -> *const std::sync::atomic::AtomicU64 {
    let at = ((slot - BUILT) * 2 + kind).min(5);
    let h = track_hash(entry);
    let tls_slot = h & (TRACK_TLS_SLOTS - 1);
    let cached = TRACK_TLS.with(|cell| {
        // SAFETY: thread-local cell, accessed only inside this non-reentrant
        // leaf function without holding any reference across calls.
        let entry_ref = unsafe { &(*cell.get())[tls_slot] };
        if entry_ref.0 == entry && !entry_ref.1.is_null() {
            Some(entry_ref.1)
        } else {
            None
        }
    });
    if let Some(cells) = cached {
        // SAFETY: `cells` came from a leaked `&'static [AtomicU64; 6]`.
        return unsafe { &(*cells)[at] };
    }
    let shard = &TRACK[h & (TRACK_SHARDS - 1)];
    let cells: &'static [std::sync::atomic::AtomicU64; 6] = if let Some(cells) =
        shard.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|map| map.get(&entry).copied())
    {
        cells
    } else {
        let mut map = shard.write().unwrap_or_else(|e| e.into_inner());
        *map.get_or_insert_with(Default::default)
            .entry(entry)
            .or_insert_with(|| Box::leak(Box::new([const { std::sync::atomic::AtomicU64::new(0) }; 6])))
    };
    let ptr = cells as *const [std::sync::atomic::AtomicU64; 6];
    TRACK_TLS.with(|cell| {
        // SAFETY: thread-local cell, single mutable write.
        unsafe { (*cell.get())[tls_slot] = (entry, ptr) };
    });
    &cells[at]
}

/// After the title cleared a record it just allocated (`entry`).
fn track_made(entry: usize, _: usize) {
    let shard = &TRACK[track_hash(entry) & (TRACK_SHARDS - 1)];
    if let Some(cells) = shard.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|map| map.get(&entry)) {
        for cell in cells.iter() {
            cell.store(0, Ordering::Relaxed);
        }
    }
}

/// A view as the title keeps it (`title_tex_view`): the texture at +8, the
/// range of its last transition at +0x12, its descriptor at +0x18.
#[repr(C, align(16))]
struct View([u8; 32]);

/// The view of target `index` of the row at `row` for the thread whose
/// index byte is `scaled / 16`. The title's five views of a target differ
/// in nothing but the range each thread writes before it uses its own
/// (they have one descriptor), and a use begins and ends within one call
/// on one thread: an added thread's is a copy of the first thread's, taken
/// again at every use so that it follows the title's making the views anew.
extern "C" fn shadow_view(row: usize, scaled: usize, index: usize) -> usize {
    let key = (row, scaled >> 4, index);
    let view = LOCAL_SHADOW_VIEWS.with(|cell| {
        let mut map = cell.borrow_mut();
        *map.entry(key)
            .or_insert_with(|| Box::leak(Box::new(View([0; 32]))) as *mut View as usize)
    });
    unsafe {
        let first = *((*(row as *const usize) + index * 8) as *const usize);
        std::ptr::copy_nonoverlapping(first as *const u8, view as *mut u8, 32);
    }
    view
}

unsafe extern "C" {
    fn suspect_shadow_view_r12();
    fn suspect_shadow_view_r15();
    fn suspect_track_load_first();
    fn suspect_track_store_first();
    fn suspect_track_clear_second();
    fn suspect_track_load_second();
    fn suspect_track_store_second();
    fn suspect_track_clear_first();
}

// One routine for each of the six instructions (`track_slots`), called in
// its place: the instruction itself for a slot below five, else the same
// on the cell `track_cell` gives. `suspect_track_cell` takes the record,
// the slot and the kind on the stack, returns the cell in rax and keeps
// every other register and the flags; the two that clear keep the flags
// themselves, the others stand before a `test` or a `cmp`.
std::arch::global_asm!(
    "
    .globl suspect_track_cell
suspect_track_cell:
    pushfq
    push rbp
    mov rbp, rsp
    push rcx
    push rdx
    push r8
    push r9
    push r10
    push r11
    lea rsp, [rsp - 0x80]
    and rsp, -16
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    movups [rsp + 0x60], xmm4
    movups [rsp + 0x70], xmm5
    mov rcx, [rbp + 40]
    mov rdx, [rbp + 32]
    mov r8, [rbp + 24]
    call {cell}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    movups xmm4, [rsp + 0x60]
    movups xmm5, [rsp + 0x70]
    lea rsp, [rbp - 48]
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdx
    pop rcx
    pop rbp
    popfq
    ret

    .globl suspect_shadow_view
suspect_shadow_view:
    pushfq
    push rbp
    mov rbp, rsp
    push rcx
    push rdx
    push r8
    push r9
    push r10
    push r11
    lea rsp, [rsp - 0x80]
    and rsp, -16
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    movups [rsp + 0x60], xmm4
    movups [rsp + 0x70], xmm5
    mov rcx, [rbp + 40]
    mov rdx, [rbp + 32]
    mov r8, [rbp + 24]
    call {view}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    movups xmm4, [rsp + 0x60]
    movups xmm5, [rsp + 0x70]
    lea rsp, [rbp - 48]
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdx
    pop rcx
    pop rbp
    popfq
    ret

    .globl suspect_shadow_view_r12
suspect_shadow_view_r12:
    pushfq
    cmp eax, 80
    jae 1f
    mov rax, [rax + rdx]
    mov r12, [rax + rcx*8]
    popfq
    ret
1:  push rdx
    push rax
    push rcx
    call suspect_shadow_view
    lea rsp, [rsp + 24]
    mov r12, rax
    popfq
    ret

    .globl suspect_shadow_view_r15
suspect_shadow_view_r15:
    pushfq
    cmp eax, 80
    jae 1f
    mov rax, [rax + rdx]
    mov r15, [rax + rcx*8]
    popfq
    ret
1:  push rdx
    push rax
    push rcx
    call suspect_shadow_view
    lea rsp, [rsp + 24]
    mov r15, rax
    popfq
    ret

    .globl suspect_track_load_first
suspect_track_load_first:
    cmp edi, 5
    jae 1f
    mov r12, [r13 + rdi*8]
    ret
1:  push rax
    push r13
    push rdi
    push 0
    call suspect_track_cell
    lea rsp, [rsp + 24]
    mov r12, [rax]
    pop rax
    ret

    .globl suspect_track_store_first
suspect_track_store_first:
    cmp edi, 5
    jae 1f
    mov [r13 + rdi*8], r12
    ret
1:  push rax
    push r13
    push rdi
    push 0
    call suspect_track_cell
    lea rsp, [rsp + 24]
    mov [rax], r12
    pop rax
    ret

    .globl suspect_track_clear_second
suspect_track_clear_second:
    pushfq
    cmp edi, 5
    jae 1f
    mov qword ptr [r13 + rdi*8 + 0x28], 0
    popfq
    ret
1:  push rax
    push r13
    push rdi
    push 1
    call suspect_track_cell
    lea rsp, [rsp + 24]
    mov qword ptr [rax], 0
    pop rax
    popfq
    ret

    .globl suspect_track_load_second
suspect_track_load_second:
    cmp r12d, 5
    jae 1f
    mov rbx, [r14 + r12*8 + 0x28]
    ret
1:  push rax
    push r14
    push r12
    push 1
    call suspect_track_cell
    lea rsp, [rsp + 24]
    mov rbx, [rax]
    pop rax
    ret

    .globl suspect_track_store_second
suspect_track_store_second:
    cmp r12d, 5
    jae 1f
    mov [r14 + r12*8 + 0x28], rbx
    ret
1:  push rax
    push r14
    push r12
    push 1
    call suspect_track_cell
    lea rsp, [rsp + 24]
    mov [rax], rbx
    pop rax
    ret

    .globl suspect_track_clear_first
suspect_track_clear_first:
    pushfq
    cmp r12d, 5
    jae 1f
    mov qword ptr [r14 + r12*8], 0
    popfq
    ret
1:  push rax
    push r14
    push r12
    push 0
    call suspect_track_cell
    lea rsp, [rsp + 24]
    mov qword ptr [rax], 0
    pop rax
    popfq
    ret
    ",
    cell = sym track_cell,
    view = sym shadow_view,
);

/// `frame_run_render_phases` as it was.
static RUN_PHASES: AtomicUsize = AtomicUsize::new(0);
static TRACKED_NATIVE_PHASES: AtomicUsize = AtomicUsize::new(0);

extern "system" fn tracked_native_phases(list: usize, b: usize, c: usize, d: usize) -> u64 {
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 =
        unsafe { std::mem::transmute(TRACKED_NATIVE_PHASES.load(Ordering::Acquire)) };
    suspect_core::phase::run_phases_enter();
    let result = original(list, b, c, d);
    suspect_core::phase::run_phases_exit();
    result
}

fn track_native_phases(base: usize, s: &Subrender) -> bool {
    if !suspect_hle::spin_floor::enabled() {
        return false;
    }
    // Copy only the verified Win64 prologue, before any title thread runs.
    const ENTRY: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x78];
    let result = unsafe {
        suspect_loader::detour(
            base + s.run_phases,
            ENTRY,
            &[],
            tracked_native_phases as *const () as usize,
            &TRACKED_NATIVE_PHASES,
        )
    };
    if let Err(error) = &result {
        tracing::warn!(%error, "recording phase tracker unavailable");
    }
    result.is_ok()
}

/// In place of `frame_run_render_phases(list)`, whose first call makes the
/// recording threads: before that call, the added threads' elements of the
/// arrays marked so become copies of the build's last one (which no thread
/// has had for its own yet), their wait semaphores are made, and the
/// setters start to run for them too.
extern "system" fn run_phases(list: usize, b: usize, c: usize, d: usize) -> u64 {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| {
        let Some(live) = LIVE.get() else { return };
        let s = live.table;
        for (i, t) in s.tables.iter().enumerate() {
            if t.fill == Fill::Copy {
                // SAFETY: elements of an array of ours, `stride` long each;
                // no thread has an added element's index yet.
                live.added_elements(i, |element, last| unsafe {
                    std::ptr::copy_nonoverlapping(last as *const u8, element as *mut u8, t.stride);
                    for &at in t.fix {
                        let pointer = (element + at) as *mut usize;
                        if let Some(inside) = pointer.read().checked_sub(last).filter(|&inside| inside < t.stride) {
                            pointer.write(element + inside);
                        }
                    }
                });
            }
        }
        // SAFETY: the title's own maker of these semaphores, on its render
        // thread; the table of handles is ours, 16 long.
        let create: extern "system" fn(u32) -> usize = unsafe { std::mem::transmute(live.base + s.semaphore_create) };
        live.added_elements(s.wait_semaphores, |element, _| unsafe { (element as *mut usize).write(create(0)) });
        suspect_loader::replay_for(live.added);
    });
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(RUN_PHASES.load(Ordering::Acquire)) };
    let base = LPT_BASE.load(Ordering::Acquire);
    let (split, split_3way, split_4way) = if base != 0 && lighting_split_installed() {
        inject_lighting_split(list, base)
    } else {
        (false, false, false)
    };
    let p11_split = if base != 0 && p11_split_installed() {
        inject_p11_split(list, base)
    } else {
        false
    };
    // The flags only weigh this frame's scheduling. A part knows itself by its
    // address and its tier by the set it was put in with, and the next frame
    // splits only once every part has ended (`LIGHT_IN_FLIGHT`). So a part that
    // still runs here keeps its order: nobody lets the waiting ones go early
    // (`leave_unsplit` does if a producer never comes).
    struct RunPhasesSplitGuard;
    impl Drop for RunPhasesSplitGuard {
        fn drop(&mut self) {
            SPLIT_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            SPLIT_3WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            SPLIT_4WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            P11_SPLIT_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
        }
    }
    SPLIT_ACTIVE_THIS_FRAME.store(split, Ordering::Release);
    SPLIT_3WAY_ACTIVE_THIS_FRAME.store(split_3way, Ordering::Release);
    SPLIT_4WAY_ACTIVE_THIS_FRAME.store(split_4way, Ordering::Release);
    P11_SPLIT_ACTIVE_THIS_FRAME.store(p11_split, Ordering::Release);
    let _split_guard = RunPhasesSplitGuard;
    suspect_core::phase::run_phases_enter();
    let result = original(list, b, c, d);
    drop(_split_guard);
    lpt_flush_pending_wakes();
    suspect_core::phase::parity_finish_frame();
    suspect_core::phase::run_phases_exit();
    result
}

/// Subrender worker-queue scheduling mode (`SUSPECT_SUBRENDER_LPT`):
/// - `Off`: passthrough FIFO (baseline).
/// - `TopN(n)`: hoist the `n` heaviest independent phases to the front of the
///   parallel batch while keeping remaining tasks in original FIFO order.
/// - `Dynamic`: hoist ALL independent phases with live EMA >= 1.2 ms descending
///   by EMA duration, keeping tiny tasks in FIFO order so `T_submit` stays fed.
/// - `All`: full dynamic LPT (sort all independent phases descending by EMA).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LptMode {
    Off,
    TopN(usize),
    Dynamic,
    All,
}

fn lpt_mode() -> LptMode {
    static MODE: OnceLock<LptMode> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("SUSPECT_SUBRENDER_LPT") {
        Ok(val) => {
            let s = val.trim().to_ascii_lowercase();
            match s.as_str() {
                "0" | "off" | "false" | "no" => LptMode::Off,
                "all" | "full" => LptMode::All,
                "dyn" | "dynamic" | "auto" => LptMode::Dynamic,
                "top6" => LptMode::TopN(6),
                "1" | "on" | "true" | "top4" => LptMode::TopN(4),
                _ => match s.parse::<usize>() {
                    Ok(0) => LptMode::Off,
                    Ok(n) => LptMode::TopN(n.min(32)),
                    Err(_) => LptMode::Dynamic,
                },
            }
        }
        Err(_) => LptMode::Dynamic,
    })
}

static LPT_BASE: AtomicUsize = AtomicUsize::new(0);
static LPT_PENDING_LEN: AtomicUsize = AtomicUsize::new(0);
static UNLOCK_WAKE_READY: AtomicBool = AtomicBool::new(false);
static mut LPT_PENDING_EVENTS: [usize; 16] = [0; 16];

/// Lock-free EMA duration table (microseconds) for dynamic full-wave LPT.
/// Slots `0..499` = mixed `(pid, fn_rva)` (or `pid & 0x7F` when `SUSPECT_LPT_DYNAMIC_POP=0`);
/// `500..506` = split sub-phases.
const EMA_LIGHT_A: usize = 500;
const EMA_LIGHT_A2: usize = 501;
const EMA_LIGHT_B: usize = 502;
const EMA_LIGHT_C: usize = 503;
const EMA_P11_A: usize = 504;
const EMA_P11_B: usize = 505;
static LPT_EMA_US: [std::sync::atomic::AtomicU32; 512] =
    [const { std::sync::atomic::AtomicU32::new(0) }; 512];

static LPT_WAVE_POPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static ACTIVE_DYN_HOISTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static DYN_HOIST_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static DYN_UNREADY_SKIP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static INITIAL_HOISTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static WAVE_WORKERS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(8);
static LPT_THREADS: AtomicU32 = AtomicU32::new(BUILT as u32);
static CREDIT_HOOKS_READY: AtomicBool = AtomicBool::new(false);
static WEIGHT_REVISION: AtomicU64 = AtomicU64::new(0);
static SEGMENT_BOUND: AtomicU64 = AtomicU64::new(0);
const EMA_WRITE_DONE: u64 = 1 << 16;

fn fast_pop_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    CREDIT_HOOKS_READY.load(Ordering::Relaxed)
        && *ENABLED.get_or_init(|| std::env::var("SUSPECT_SUBRENDER_FAST_POP").as_deref() == Ok("1"))
}

/// `SUSPECT_SUBRENDER_A2_FIRST` (default on; `0`/`false`/`off`/`no` disables): Part B
/// is not started while the part it waits for (Part A2, in a 2-way or 3-way frame Part A)
/// is still queued. Off, B goes by its weight alone and may hold a worker until then.
fn a2_first_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| parse_default_on_switch(std::env::var("SUSPECT_SUBRENDER_A2_FIRST").ok().as_deref()))
}

/// Which parts of the split lighting have to leave the queue before which.
///
/// The parts wait for each other on the workers that run them. A part taken while the
/// one it waits for is still queued parks its worker for nothing, and with every worker
/// parked so the queue would stand still. The order kept here: no part stands in the
/// queue before a part it waits for. They are put in that way (A1, A2, B, C), and the two
/// places that change the queue, both under its lock, keep it so: [`Self::order_wave`] and
/// [`Self::worker_pick`]. A part a worker takes then only waits for parts that others
/// already run, and those wait for none but the ones taken before them. So the frame goes
/// on with any number of workers.
///
/// After the `LightingOrder` of 1.x, which Tequila has too; here with Part A1, all
/// the parts at once, and only while one of them is queued.
#[derive(Clone, Copy, Debug)]
struct LightingOrder {
    /// The title's own phase, Part A or A1; 0 once a worker has it.
    source: usize,
    four_way: bool,
    /// Part B waits: at `49b`, at the reflection lighting, in a 2-way frame at `0x4e`.
    b_waits: bool,
    /// Part C waits for Part A2 / A (`SUSPECT_LIGHTING_3WAY_SYNC`).
    c_waits: bool,
    /// Part C waits for Part A1 (`SUSPECT_LIGHTING_4WAY_C_AFTER_A1`).
    c_waits_a1: bool,
    /// Part C waits for Part B's end too (`full`).
    c_waits_b: bool,
}

impl LightingOrder {
    /// The order this frame still needs; none once a worker has taken every part
    /// that another waits for.
    fn current() -> Option<Self> {
        (LIGHT_QUEUED.load(Ordering::Acquire) != 0).then(|| {
            Self::new(
                LIGHT_TIER.load(Ordering::Acquire),
                LIGHT_SRC_PHASE.load(Ordering::Acquire),
                a2_first_enabled(),
                c_after_a1_enabled(),
                lighting_3way_sync(),
            )
        })
    }

    fn new(tier: u8, source: usize, a2_first: bool, c_after_a1: bool, sync: ThreeWaySync) -> Self {
        Self {
            source,
            four_way: tier == 4,
            b_waits: a2_first,
            c_waits: tier >= 3 && sync != ThreeWaySync::None,
            c_waits_a1: tier >= 3 && c_after_a1,
            c_waits_b: tier >= 3 && sync == ThreeWaySync::Full,
        }
    }

    fn is_part(&self, phase: usize) -> bool {
        phase != 0
            && (phase == self.source
                || phase == PART_A2_PHASE.addr()
                || phase == PART_B_PHASE.addr()
                || phase == PART_C_PHASE.addr())
    }

    /// Whether the part `waiting` waits for the part `first`.
    fn waits_for(&self, waiting: usize, first: usize) -> bool {
        let is_source = self.source != 0 && first == self.source;
        let is_producer = if self.four_way { first == PART_A2_PHASE.addr() } else { is_source };
        if waiting == PART_B_PHASE.addr() {
            self.b_waits && is_producer
        } else if waiting == PART_C_PHASE.addr() {
            (self.c_waits && is_producer)
                || (self.c_waits_a1 && is_source)
                || (self.c_waits_b && first == PART_B_PHASE.addr())
        } else {
            false
        }
    }

    /// Puts the parts among `tasks` in order within the places they have now. Every
    /// other task, and how many of the first ones carry a credit, stays as it was.
    fn order_wave(&self, tasks: &mut [usize], phase_of: impl Fn(usize) -> usize) {
        let mut places = [0usize; 4];
        let mut parts = [(0usize, 0usize); 4];
        let mut n = 0;
        for (at, &task) in tasks.iter().enumerate() {
            let phase = phase_of(task);
            if self.is_part(phase) && n < parts.len() {
                (places[n], parts[n]) = (at, (task, phase));
                n += 1;
            }
        }
        let mut left = [true; 4];
        for &place in &places[..n] {
            // The first of those left that waits for none of the others left. There is one
            // always: C waits for B, both for A1 and A2, and those for nobody.
            let next = (0..n).find(|&i| {
                left[i] && !(0..n).any(|k| k != i && left[k] && self.waits_for(parts[i].1, parts[k].1))
            });
            let Some(next) = next else { return };
            left[next] = false;
            tasks[place] = parts[next].0;
        }
    }

    /// The place in the queue a worker takes instead of `pick` (0 is the head): the first
    /// of the queued parts that the part at `pick` waits for, if there is one. `parts` are
    /// the lighting parts seen in the queue and their places.
    fn worker_pick(&self, pick: usize, parts: &[(usize, usize)]) -> usize {
        let Some(&(_, picked)) = parts.iter().find(|&&(at, _)| at == pick) else { return pick };
        parts.iter().filter(|&&(_, phase)| self.waits_for(picked, phase)).map(|&(at, _)| at).min().unwrap_or(pick)
    }
}

/// Pure default-ON boolean switch parser (`0`/`false`/`off`/`no`, case-insensitive, disables).
fn parse_default_on_switch(raw: Option<&str>) -> bool {
    !matches!(
        raw.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("0" | "false" | "off" | "no")
    )
}

/// `SUSPECT_LIGHTING_4WAY_A1_FIRST` (default on; `0`/`false`/`off`/`no` disables): in a
/// 4-way frame, Part A1 (`0x3e..0x15b511b`) is moved to the head of the queued batch.
/// It is short (~1.8 ms), so the heavy-first order left it near the tail (~9.5 ms
/// into `run_phases`), and Part C waits for it ([`c_after_a1_enabled`]).
fn a1_first_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_default_on_switch(std::env::var("SUSPECT_LIGHTING_4WAY_A1_FIRST").ok().as_deref()))
}

/// `SUSPECT_LIGHTING_4WAY_C_AFTER_A1` (default on; `0`/`false`/`off`/`no` disables): in a
/// 4-way frame, Part C (`0x15b63ab..0x53`) waits at `0x15b63b4` until Part A1
/// (`0x3e..0x15b511b` and the epilogue) has ended. Retail runs C's code after A1's; with both recorded
/// side by side, the full-size `R8_UNORM` tiled shadow mask A1 draws came out empty in
/// roughly one frame in eight (sun shadows on sand dropping out for single frames).
fn c_after_a1_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_default_on_switch(std::env::var("SUSPECT_LIGHTING_4WAY_C_AFTER_A1").ok().as_deref());
        tracing::info!("lighting split: 4-way Part C waits for Part A1 (SUSPECT_LIGHTING_4WAY_C_AFTER_A1) on={on}");
        on
    })
}

/// `SUSPECT_LIGHTING_REFLECTION_SYNC` (default on; `0`/`false`/`off`/`no` disables):
/// Part B waits for `PAST_46` before the reflection lighting ([`light_at_62eb`]), and
/// what it waited is left out of its weight in the scheduler ([`part_work_us`]).
fn reflection_sync_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_default_on_switch(std::env::var("SUSPECT_LIGHTING_REFLECTION_SYNC").ok().as_deref()))
}

/// A lighting part's time for the scheduler's average, without what it waited for the
/// other parts. A wait counted as work makes Part B and Part C look heavier than the part
/// they wait for: they are started ahead of it and wait longer.
fn part_work_us(dt: u64, blocked: u64) -> u64 {
    dt.saturating_sub(blocked)
}

/// Moves `first` to the head of `tasks`; every other task keeps its order.
fn order_lighting_first(tasks: &mut [usize], first: usize) {
    if let Some(at) = tasks.iter().position(|&task| task == first) {
        tasks[..=at].rotate_right(1);
    }
}

fn hoist_room(workers: u32, active: u32) -> usize {
    workers.saturating_sub(2).saturating_sub(active) as usize
}

fn wave_workers(pending: usize, threads: u32) -> u32 {
    pending.min(threads as usize).min(8) as u32
}

fn begin_wave_credits(
    active: &AtomicU32,
    initial: &AtomicU32,
    wave_workers: &AtomicU32,
    previous_pops: u32,
    workers: u32,
    credit_tracking: bool,
) -> (usize, usize) {
    wave_workers.store(workers, Ordering::Relaxed);
    if !credit_tracking {
        initial.store(0, Ordering::Relaxed);
        active.store(0, Ordering::Release);
        return (0, 0);
    }
    let carried = initial.load(Ordering::Relaxed).saturating_sub(previous_pops);
    initial.store(carried, Ordering::Relaxed);
    (hoist_room(workers, active.load(Ordering::Acquire)), carried as usize)
}

fn initial_hoist_limit(mode: LptMode, cap_hoist: usize, room: usize) -> usize {
    match mode {
        LptMode::Off => 0,
        LptMode::TopN(n) => n.min(room),
        LptMode::Dynamic | LptMode::All => cap_hoist.min(room),
    }
}

fn grant_initial_credits(active: &AtomicU32, initial: &AtomicU32, hoisted: u32, credit_tracking: bool) {
    if credit_tracking && hoisted > 0 {
        initial.fetch_add(hoisted, Ordering::Relaxed);
        active.fetch_add(hoisted, Ordering::AcqRel);
    }
}

fn release_credit(active: &AtomicU32) {
    let _ = active.fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| Some(v.saturating_sub(1)));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PopCredit {
    InheritInitial,
    Fifo,
    MayHoist,
}

fn pop_credit(pop_idx: u32, initial: u32, workers: u32, active: u32, count: usize) -> PopCredit {
    if pop_idx < initial {
        PopCredit::InheritInitial
    } else if count <= 1 || count > 120 || pop_idx < workers || hoist_room(workers, active) == 0 {
        PopCredit::Fifo
    } else {
        PopCredit::MayHoist
    }
}

#[cfg(test)]
mod hoist_credit_tests {
    use super::*;

    struct Credits {
        active: AtomicU32,
        initial: AtomicU32,
        workers: AtomicU32,
        pops: u32,
    }

    impl Credits {
        fn new() -> Self {
            Self { active: AtomicU32::new(0), initial: AtomicU32::new(0), workers: AtomicU32::new(8), pops: 0 }
        }

        fn start_wave(&mut self, mode: LptMode, cap_hoist: usize, workers: u32, tracking: bool) -> usize {
            let (room, _) = begin_wave_credits(&self.active, &self.initial, &self.workers, self.pops, workers, tracking);
            self.pops = 0;
            let hoisted = initial_hoist_limit(mode, cap_hoist, room);
            grant_initial_credits(&self.active, &self.initial, hoisted as u32, tracking);
            hoisted
        }

        fn pop(&mut self, count: usize) -> PopCredit {
            let credit = pop_credit(
                self.pops,
                self.initial.load(Ordering::Relaxed),
                self.workers.load(Ordering::Relaxed),
                self.active.load(Ordering::Acquire),
                count,
            );
            self.pops += 1;
            if credit == PopCredit::MayHoist {
                self.active.fetch_add(1, Ordering::AcqRel);
            }
            credit
        }

        fn finish_hoisted(&self) {
            release_credit(&self.active);
        }

        fn active(&self) -> u32 {
            self.active.load(Ordering::Acquire)
        }
    }

    #[test]
    fn fifo_workers_cannot_hoist_while_six_initial_hoists_run() {
        let mut c = Credits::new();
        assert_eq!(c.start_wave(LptMode::Dynamic, 6, 8, true), 6);
        for _ in 0..6 {
            assert_eq!(c.pop(40), PopCredit::InheritInitial);
        }
        assert_eq!(c.pop(34), PopCredit::Fifo);
        assert_eq!(c.pop(33), PopCredit::Fifo);
        assert_eq!(c.active(), 6);
        assert_eq!(hoist_room(8, c.active()), 0);
        assert_eq!(c.pop(32), PopCredit::Fifo);
        assert_eq!(c.pop(31), PopCredit::Fifo);
        assert_eq!(c.active(), 6);
    }

    #[test]
    fn one_finished_initial_hoist_frees_exactly_one_dynamic_hoist() {
        let mut c = Credits::new();
        c.start_wave(LptMode::Dynamic, 6, 8, true);
        for _ in 0..8 {
            c.pop(40);
        }
        c.finish_hoisted();
        assert_eq!(c.active(), 5);
        assert_eq!(hoist_room(8, c.active()), 1);
        assert_eq!(c.pop(30), PopCredit::MayHoist);
        assert_eq!(c.active(), 6);
        assert_eq!(c.pop(29), PopCredit::Fifo);
        assert_eq!(c.active(), 6);
    }

    #[test]
    fn a_single_queued_task_still_inherits_its_initial_credit() {
        assert_eq!(pop_credit(0, 1, 8, 1, 1), PopCredit::InheritInitial);
        assert_eq!(pop_credit(1, 2, 8, 2, 1), PopCredit::InheritInitial);
        assert_eq!(pop_credit(2, 6, 8, 6, 121), PopCredit::InheritInitial);
        assert_eq!(pop_credit(1, 1, 8, 1, 1), PopCredit::Fifo);
        assert_eq!(pop_credit(9, 0, 8, 0, 121), PopCredit::Fifo);
    }

    #[test]
    fn unpopped_initial_hoists_keep_their_credits_into_the_next_wave() {
        let mut c = Credits::new();
        c.start_wave(LptMode::Dynamic, 6, 8, true);
        for _ in 0..4 {
            assert_eq!(c.pop(40), PopCredit::InheritInitial);
        }
        c.finish_hoisted();
        c.finish_hoisted();
        assert_eq!(c.active(), 4);
        assert_eq!(c.start_wave(LptMode::Dynamic, 6, 8, true), 2);
        assert_eq!(c.active(), 6);
        assert_eq!(c.initial.load(Ordering::Relaxed), 4);
        for _ in 0..4 {
            assert_eq!(c.pop(40), PopCredit::InheritInitial);
        }
        for _ in 4..10 {
            assert_eq!(c.pop(30), PopCredit::Fifo);
        }
        assert_eq!(c.active(), 6);

        let mut d = Credits::new();
        d.start_wave(LptMode::Dynamic, 6, 8, true);
        assert_eq!(d.pop(40), PopCredit::InheritInitial);
        d.finish_hoisted();
        assert_eq!(d.active(), 5);
        assert_eq!(d.start_wave(LptMode::TopN(4), 6, 8, true), 1);
        assert_eq!(d.active(), 6);
        assert_eq!(d.initial.load(Ordering::Relaxed), 6);
        for _ in 0..6 {
            assert_eq!(d.pop(40), PopCredit::InheritInitial);
        }
        assert_eq!(d.pop(34), PopCredit::Fifo);
    }

    #[test]
    fn wave_boundary_and_release_never_underflow() {
        let d = Credits::new();
        d.initial.store(3, Ordering::Relaxed);
        d.active.store(5, Ordering::Release);
        assert_eq!(begin_wave_credits(&d.active, &d.initial, &d.workers, 9, 8, true), (1, 0));
        assert_eq!(d.active(), 5);
        assert_eq!(d.initial.load(Ordering::Relaxed), 0);

        d.initial.store(4, Ordering::Relaxed);
        assert_eq!(begin_wave_credits(&d.active, &d.initial, &d.workers, 0, 8, false), (0, 0));
        assert_eq!(d.active(), 0);
        assert_eq!(d.initial.load(Ordering::Relaxed), 0);

        d.finish_hoisted();
        assert_eq!(d.active(), 0);
        d.active.store(1, Ordering::Release);
        d.finish_hoisted();
        d.finish_hoisted();
        assert_eq!(d.active(), 0);
    }

    #[test]
    fn running_hoists_from_the_last_wave_shrink_the_next_waves_room() {
        let mut c = Credits::new();
        c.start_wave(LptMode::Dynamic, 6, 8, true);
        for _ in 0..8 {
            c.pop(40);
        }
        assert_eq!(c.start_wave(LptMode::Dynamic, 6, 8, true), 0);
        assert_eq!(c.active(), 6);
        for _ in 0..3 {
            c.finish_hoisted();
        }
        assert_eq!(c.start_wave(LptMode::TopN(4), 6, 8, true), 3);
        assert_eq!(c.active(), 6);
    }

    #[test]
    fn every_mode_and_worker_count_keeps_two_fifo_workers() {
        let modes = [LptMode::TopN(4), LptMode::TopN(6), LptMode::TopN(32), LptMode::Dynamic, LptMode::All];
        for workers in 5..=8u32 {
            for mode in modes {
                for cap_hoist in [5, 6, 7, 128] {
                    for tracking in [true, false] {
                        let mut c = Credits::new();
                        c.active.store(3, Ordering::Release);
                        let hoisted = c.start_wave(mode, cap_hoist, workers, tracking) as u32;
                        if tracking {
                            assert!(3 + hoisted <= workers - 2, "{mode:?} cap={cap_hoist} workers={workers}");
                        } else {
                            assert_eq!(hoisted, 0, "{mode:?} cap={cap_hoist} workers={workers}");
                        }
                        for _ in 0..3 * workers {
                            c.pop(60);
                            assert!(c.active() <= workers - 2, "{mode:?} cap={cap_hoist} workers={workers}");
                        }
                    }
                }
            }
            for active in 0..=workers {
                for pop_idx in 0..2 * workers {
                    if pop_credit(pop_idx, 0, workers, active, 60) == PopCredit::MayHoist {
                        assert!(active < workers - 2);
                    }
                }
            }
        }
        for threads in 5..=8u32 {
            for pending in 0..=16 {
                assert!(wave_workers(pending, threads) <= threads);
            }
            assert_eq!(wave_workers(2 * threads as usize, threads), threads);
        }
        assert_eq!(wave_workers(3, 8), 3);
        assert_eq!(initial_hoist_limit(LptMode::Off, 128, 6), 0);
        assert_eq!(initial_hoist_limit(LptMode::All, 128, 6), 6);
    }
}

fn segment_prefix_bound(cached: u64, wave: u64, head: usize) -> Option<u32> {
    if cached == 0 || cached >> 30 != wave {
        return None;
    }
    let start = (cached >> 23) as usize & 127;
    let end = (cached >> 16) as usize & 127;
    let distance = |slot: usize| slot.wrapping_sub(start) & 127;
    (distance(head) < distance(end)).then_some((cached & 0xffff) as u32)
}

#[cfg(test)]
#[test]
fn segment_bound_stops_at_a_wrapped_sentinel() {
    let bound = 42 << 30 | 126 << 23 | 3 << 16 | 2900;
    for head in [126, 127, 0, 1, 2] {
        assert_eq!(segment_prefix_bound(bound, 42, head), Some(2900));
    }
    for head in [125, 3, 4] {
        assert_eq!(segment_prefix_bound(bound, 42, head), None);
    }
    assert_eq!(segment_prefix_bound(bound, 43, 1), None);
}

#[cfg(test)]
#[test]
fn four_way_lighting_takes_part_a1_first_and_keeps_the_others_in_order() {
    let mut tasks = [13, 22, 17, 12, 93];
    order_lighting_first(&mut tasks, 12);
    assert_eq!(tasks, [12, 13, 22, 17, 93]);
    order_lighting_first(&mut tasks, 12);
    assert_eq!(tasks, [12, 13, 22, 17, 93], "already first");
    order_lighting_first(&mut tasks, 93);
    assert_eq!(tasks, [93, 12, 13, 22, 17], "from the tail");
    // Control: a task that is not queued moves nothing.
    order_lighting_first(&mut tasks, 27);
    assert_eq!(tasks, [93, 12, 13, 22, 17]);
}

#[cfg(test)]
#[test]
fn hoists_leave_two_workers_for_the_queue_in_its_order() {
    for workers in 5..=8 {
        let room = hoist_room(workers, 0);
        assert_eq!(room, (workers - 2) as usize);
        assert_eq!(hoist_room(workers, room as u32), 0);
        assert_eq!(hoist_room(workers, room as u32 - 1), 1);
    }
}

thread_local! {
    static TLS_DYN_HOISTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What the lighting part on this worker has waited for the others so far.
    static TLS_LIGHT_BLOCKED_US: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn lpt_dynamic_pop_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("SUSPECT_LPT_DYNAMIC_POP").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        );
        tracing::info!("perf: dynamic ready-aware subrender pop + collision-free EMA (SUSPECT_LPT_DYNAMIC_POP) on={on}");
        on
    })
}

#[inline]
fn lpt_ema_update(slot: usize, dt_us: u32) {
    let clamped = dt_us.min(50_000);
    let cell = &LPT_EMA_US[slot & 0x1FF];
    let old = cell.load(Ordering::Relaxed);
    let next = if old == 0 {
        clamped
    } else {
        ((old as u64 * 7 + clamped as u64) >> 3) as u32
    };
    let fast = fast_pop_enabled();
    if fast {
        WEIGHT_REVISION.fetch_add(1, Ordering::AcqRel);
    }
    cell.store(next, Ordering::Relaxed);
    if fast {
        WEIGHT_REVISION.fetch_add(EMA_WRITE_DONE - 1, Ordering::Release);
    }
}

#[inline]
fn lpt_ema_slot(phase: usize, base: usize, fn_ptr: usize, pid: u32) -> usize {
    if phase == PART_A2_PHASE.addr() {
        EMA_LIGHT_A2
    } else if phase == PART_B_PHASE.addr() {
        EMA_LIGHT_B
    } else if phase == PART_C_PHASE.addr() {
        EMA_LIGHT_C
    } else if phase == P11_B_PHASE.addr() {
        EMA_P11_B
    } else if is_split_source(&LIGHT_SRC_PHASE, phase) {
        EMA_LIGHT_A
    } else if is_split_source(&P11_SRC_PHASE, phase) {
        EMA_P11_A
    } else {
        let fn_rva = fn_ptr.wrapping_sub(base);
        if lpt_dynamic_pop_enabled() {
            let h = ((pid as usize).wrapping_mul(0x9E37_79B9) ^ (fn_rva >> 4).wrapping_mul(0x85EB_CA6B)) >> 4;
            h % 499
        } else {
            (pid as usize) & 0x7F
        }
    }
}

/// Empirical open-world CPU weights (units of ~0.1 ms, used as frame-0 seed
/// before live EMA populates) for independent (`dep_sem == 0`) parallel phases.
#[inline]
fn lpt_phase_weight(pid: u32, fn_rva: usize) -> u16 {
    match fn_rva {
        0x015b_4aa0 => 230, // pid=1  lighting
        0x0125_8ad0 => 100, // pid=11 scene/water/SSR (~9.96 ms unsplit)
        0x00f0_8d20 => 95,  // pid=76 (~9.48 ms)
        0x0111_c540 => match pid {
            25 => 92, // pid=25 (~9.17 ms)
            24 => 62, // pid=24 (~6.19 ms)
            _ => 37,  // pid=23 (~3.66 ms)
        },
        0x0093_cd10 => 79,  // pid=78 (~7.90 ms)
        0x00dc_0120 => 59,  // pid=69 (~5.93 ms)
        0x00fd_2d80 => 57,  // pid=67 (~5.73 ms)
        0x0047_df60 => if pid == 84 { 55 } else { 25 },
        0x004a_db60 => 41,  // pid=15 postfx (~4.13 ms)
        0x0135_3d40 => 36,  // pid=65 (~3.62 ms)
        0x00d3_ac60 => 34,  // pid=36 (~3.43 ms)
        0x00c0_2530 => 30,  // pid=58
        0x0130_4dd0 => 28,  // pid=14
        0x011c_e190 => 25,  // pid=74
        0x0107_cbb0 => 24,  // pid=18
        0x0115_44b0 => 22,  // pid=13
        0x0122_d9c0 => 20,  // pid=42
        0x00d0_1b10 => 19,  // pid=81
        0x0065_7280 => 14,  // pid=21 paraboloid shadows
        _ => 0,
    }
}

#[inline]
fn lpt_flush_pending_wakes() {
    let n = LPT_PENDING_LEN.swap(0, Ordering::AcqRel);
    if n == 0 {
        return;
    }
    let base = LPT_BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    // SAFETY: `base + 0x5930` is the title's `SetEvent` wrapper; `LPT_PENDING_EVENTS`
    // is only written/read on the single Render thread inside `run_phases`.
    unsafe {
        let set_event: extern "system" fn(usize) -> usize = std::mem::transmute(base + 0x5930);
        for i in 0..n.min(16) {
            let ev = LPT_PENDING_EVENTS[i];
            if ev != 0 {
                set_event(ev);
            }
        }
    }
}

/// Replaces `0x43c407a: call 0x5930` (`SetEvent(worker[i].start_event)` on the
/// first parallel task of a batch). Defers worker wakeups until all parallel
/// tasks of the batch have been pushed into the ring queue.
extern "system" fn lpt_defer_wake(event: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    if lpt_mode() == LptMode::Off || base == 0 {
        let set_event: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x5930) };
        return set_event(event);
    }
    let idx = LPT_PENDING_LEN.load(Ordering::Relaxed);
    if idx < 16 {
        // SAFETY: only called from the Render thread inside `run_phases`.
        unsafe {
            LPT_PENDING_EVENTS[idx] = event;
        }
        LPT_PENDING_LEN.store(idx + 1, Ordering::Release);
        1
    } else {
        let set_event: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x5930) };
        set_event(event)
    }
}

/// Replaces `0x43c3b41: call 0x4e9b640` (`lock(queue_mutex)` at the start of
/// the NULL-sentinel flush loop). While holding the queue mutex (before any
/// worker has popped a task), reorders the queued parallel batch in-place
/// (without changing the GPU submission array order) and wakes the deferred
/// worker `start_event`s.
extern "system" fn lpt_lock_and_wake(mutex: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x4e9b640` is the queue mutex lock function.
    let lock_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x4E9_B640) };
    let res = lock_fn(mutex);

    let pending = LPT_PENDING_LEN.load(Ordering::Acquire);
    if pending == 0 || base == 0 {
        return res;
    }
    crate::title_opt::bump_frame_epoch();
    let previous_pops = LPT_WAVE_POPS.swap(0, Ordering::AcqRel);
    let credit_tracking = CREDIT_HOOKS_READY.load(Ordering::Relaxed);
    let fast = fast_pop_enabled() && lpt_dynamic_pop_enabled();
    let workers = wave_workers(pending, LPT_THREADS.load(Ordering::Relaxed));
    let (room, carried) = begin_wave_credits(
        &ACTIVE_DYN_HOISTED,
        &INITIAL_HOISTS,
        &WAVE_WORKERS,
        previous_pops,
        workers,
        credit_tracking,
    );
    if fast {
        SEGMENT_BOUND.store(0, Ordering::Relaxed);
    }

    let mode = lpt_mode();
    let a1_first = a1_first_enabled() && SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire);
    let order = LightingOrder::current();
    if mode != LptMode::Off && (room > 0 || a1_first || order.is_some()) {
        // SAFETY: we exclusively hold `queue_mutex` and workers have not yet been woken.
        unsafe {
            let ring = (base + 0x9C3_BA30) as *mut usize;
            let write_idx = ((base + 0x9C3_BE48) as *const u32).read_volatile() as usize;
            let read_idx = ((base + 0x9C3_BE4C) as *const u32).read_volatile() as usize;
            let count = ((base + 0x9C3_BE50) as *const u32).read_volatile() as usize;

            if count > 1 && count <= 120 && (read_idx + count) % 128 == write_idx % 128 {
                let bounded = (0..count).take_while(|&j| ring.add((read_idx + 1 + j) & 127).read() != 0).count();
                let pinned = carried.min(bounded);
                let read_idx = read_idx + pinned;
                let count = bounded - pinned;
                let mut tasks: [(usize, u32, u8); 128] = [(0, 0, 0); 128];
                let use_ema = matches!(mode, LptMode::Dynamic | LptMode::All);
                // `SUSPECT_LPT_HOIST_DEP`:
                //   "0"/"off"  -> never hoist `dep_sem != 0` phases
                //   "cap6"     -> hoist ready `dep_sem != 0` phases but cap total hoisted
                //                 ahead of FIFO task[0] to 6 (keeping 2 workers draining FIFO!)
                //   "ready"    -> hoist all ready (`sem_val < 0`) `dep_sem != 0` phases
                static DEP_CFG: OnceLock<(bool, usize, &'static str)> = OnceLock::new();
                let &(allow_dep, cap_hoist, dep_mode_name) = DEP_CFG.get_or_init(|| {
                    let s = std::env::var("SUSPECT_LPT_HOIST_DEP")
                        .ok()
                        .unwrap_or_else(|| "cap6".to_string())
                        .trim()
                        .to_ascii_lowercase();
                    match s.as_str() {
                        "0" | "off" | "false" | "no" => (false, 128, "off"),
                        "cap5" => (true, 5, "cap5"),
                        "cap7" => (true, 7, "cap7"),
                        "ready" => (true, 128, "ready"),
                        _ => (true, 6, "cap6"),
                    }
                });
                let limit = initial_hoist_limit(mode, cap_hoist, room);
                let mut dep_total = 0u32;
                let mut dep_ready = 0u32;
                let mut dep_neg = 0u32;
                let mut dep_zero = 0u32;
                let mut dep_pos = 0u32;
                for j in 0..count {
                    let ptr = ring.add((read_idx + 1 + j) % 128).read();
                    let weight: u32 = if ptr != 0 {
                        let phase = (ptr as *const usize).read();
                        if phase != 0 {
                            let dep_sem = (phase as *const usize).read();
                            let is_ready = if dep_sem == 0 {
                                true
                            } else {
                                dep_total += 1;
                                let sem_val = (*(dep_sem as *const std::sync::atomic::AtomicI32)).load(Ordering::Acquire);
                                if sem_val < 0 {
                                    dep_neg += 1;
                                    dep_ready += 1;
                                    allow_dep
                                } else if sem_val == 0 {
                                    dep_zero += 1;
                                    false
                                } else {
                                    dep_pos += 1;
                                    false
                                }
                            };
                            if is_ready {
                                let fn_ptr = ((phase + 0x08) as *const usize).read();
                                let pid = ((phase + 0x1C) as *const u32).read();
                                if phase == P11_B_PHASE.addr()
                                    && !P11_READY_FAST.load(Ordering::Acquire)
                                {
                                    0
                                } else {
                                    let ema = if use_ema {
                                        let slot = lpt_ema_slot(phase, base, fn_ptr, pid);
                                        LPT_EMA_US[slot].load(Ordering::Relaxed)
                                    } else {
                                        0
                                    };
                                    if ema > 0 {
                                        ema
                                    } else if phase == PART_A2_PHASE.addr() {
                                        6_000
                                    } else if phase == PART_B_PHASE.addr() {
                                        if SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire) { 7_500 } else { 22_500 }
                                    } else if phase == PART_C_PHASE.addr() {
                                        5_500
                                    } else if phase == P11_B_PHASE.addr() {
                                        5_200
                                    } else {
                                        let fn_rva = fn_ptr.wrapping_sub(base);
                                        if fn_rva == 0x015b_4aa0 && SPLIT_4WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire) {
                                            5_000
                                        } else if fn_rva == 0x015b_4aa0 && SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire) {
                                            11_000
                                        } else if fn_rva == 0x0125_8ad0 && P11_SPLIT_ACTIVE_THIS_FRAME.load(Ordering::Acquire) {
                                            4_800
                                        } else {
                                            u32::from(lpt_phase_weight(pid, fn_rva)) * 100
                                        }
                                    }
                                }
                            } else {
                                0
                            }
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    tasks[j] = (ptr, weight, j as u8);
                }
                static DEP_LOG_N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if dep_total > 0 {
                    let n = DEP_LOG_N.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n == 5 || n == 200 || n == 2000 {
                        tracing::info!(
                            "subrender LPT dep_sem stats (wave {n}): count={count} dep_total={dep_total} neg={dep_neg} zero={dep_zero} pos={dep_pos} ready={dep_ready} p11_split={} mode={dep_mode_name} dyn_hoists={} unready_skips={}",
                            P11_SPLIT_ACTIVE_THIS_FRAME.load(Ordering::Relaxed),
                            DYN_HOIST_COUNT.load(Ordering::Relaxed),
                            DYN_UNREADY_SKIP.load(Ordering::Relaxed),
                        );
                    }
                }

                let mut out: [usize; 128] = [0; 128];
                let mut initial = 0;
                match mode {
                    LptMode::Off => {}
                    LptMode::Dynamic | LptMode::All => {
                        // Hoist heavy ready phases (>= 1.2 ms EMA) descending, optionally
                        // capped to `cap_hoist` ahead of FIFO task[0] so at least 2 workers
                        // always drain FIFO from t=0 (preventing any hidden FIFO dep stall).
                        const HEAVY_US: u32 = 1_200;
                        let mut heavy: [(usize, u32, u8); 128] = [(0, 0, 0); 128];
                        let mut heavy_n = 0usize;
                        for j in 0..count {
                            if tasks[j].1 >= HEAVY_US {
                                heavy[heavy_n] = tasks[j];
                                heavy_n += 1;
                            }
                        }
                        heavy[..heavy_n].sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
                        let take_n = heavy_n.min(limit);
                        initial = take_n;
                        let mut chosen = [false; 128];
                        let mut out_len = 0usize;
                        for j in 0..take_n {
                            chosen[heavy[j].2 as usize] = true;
                            out[out_len] = heavy[j].0;
                            out_len += 1;
                        }
                        for j in 0..count {
                            if !chosen[j] {
                                out[out_len] = tasks[j].0;
                                out_len += 1;
                            }
                        }
                    }
                    LptMode::TopN(_) => {
                        let mut chosen = [false; 128];
                        let mut out_len = 0usize;
                        for _ in 0..limit.min(count) {
                            let mut best_j: Option<usize> = None;
                            let mut best_w = 0u32;
                            for j in 0..count {
                                if !chosen[j] && tasks[j].1 > best_w {
                                    best_w = tasks[j].1;
                                    best_j = Some(j);
                                }
                            }
                            let Some(bj) = best_j else { break };
                            chosen[bj] = true;
                            out[out_len] = tasks[bj].0;
                            out_len += 1;
                        }
                        initial = out_len;
                        for j in 0..count {
                            if !chosen[j] {
                                out[out_len] = tasks[j].0;
                                out_len += 1;
                            }
                        }
                    }
                }

                // No task of the segment is null: it ends before the first sentinel.
                let phase_of = |task: usize| if task == 0 { 0 } else { (task as *const usize).read() };
                if a1_first {
                    // The title's own `phase=1` this frame's split goes with, not another one.
                    let a1 = out[..count].iter().copied().find(|&task| is_split_source(&LIGHT_SRC_PHASE, phase_of(task)));
                    if let Some(a1) = a1 {
                        order_lighting_first(&mut out[..count], a1);
                    }
                }
                if let Some(order) = order {
                    order.order_wave(&mut out[..count], phase_of);
                }
                grant_initial_credits(&ACTIVE_DYN_HOISTED, &INITIAL_HOISTS, initial as u32, credit_tracking);

                for j in 0..count {
                    ring.add((read_idx + 1 + j) % 128).write(out[j]);
                }
            }
        }
    }

    WakeAfterUnlock::current().at_lock(lpt_flush_pending_wakes);
    res
}

fn unlock_wake_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !matches!(
            std::env::var("SUSPECT_SUBRENDER_UNLOCK_WAKE").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        )
    })
}

#[derive(Clone, Copy)]
struct WakeAfterUnlock(bool);

impl WakeAfterUnlock {
    fn current() -> Self {
        Self(UNLOCK_WAKE_READY.load(Ordering::Acquire))
    }

    fn at_lock(self, flush: impl FnOnce()) {
        if !self.0 {
            flush();
        }
    }
}

fn release_then_flush<R>(release: impl FnOnce() -> R, flush: impl FnOnce()) -> R {
    let res = release();
    flush();
    res
}

extern "system" fn lpt_unlock_and_wake(mutex: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    let unlock_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x4E9_B630) };
    release_then_flush(|| unlock_fn(mutex), lpt_flush_pending_wakes)
}

/// Computes the ready status and EMA/seed weight (microseconds) for a queued phase object.
#[inline]
unsafe fn lpt_eval_phase(phase: usize, base: usize, use_ema: bool, weigh_blocked: bool) -> (bool, u32) {
    unsafe {
        if phase == 0 {
            return (true, 0);
        }
        let dep_sem = (phase as *const usize).read();
        let ready = (if dep_sem == 0 {
            true
        } else {
            (*(dep_sem as *const std::sync::atomic::AtomicI32)).load(Ordering::Acquire) < 0
        }) && (phase != P11_B_PHASE.addr() || P11_READY_FAST.load(Ordering::Acquire));
        if !ready && !weigh_blocked {
            return (false, 0);
        }
        let fn_ptr = ((phase + 0x08) as *const usize).read();
        let pid = ((phase + 0x1C) as *const u32).read();
        let ema = if use_ema {
            let slot = lpt_ema_slot(phase, base, fn_ptr, pid);
            LPT_EMA_US[slot].load(Ordering::Relaxed)
        } else {
            0
        };
        let w = if ema > 0 {
            ema
        } else if phase == PART_A2_PHASE.addr() {
            6_000
        } else if phase == PART_B_PHASE.addr() {
            if SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire) { 7_500 } else { 22_500 }
        } else if phase == PART_C_PHASE.addr() {
            5_500
        } else if phase == P11_B_PHASE.addr() {
            5_200
        } else {
            let fn_rva = fn_ptr.wrapping_sub(base);
            if fn_rva == 0x015b_4aa0 && SPLIT_4WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire) {
                5_000
            } else if fn_rva == 0x015b_4aa0 && SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire) {
                11_000
            } else if fn_rva == 0x0125_8ad0 && P11_SPLIT_ACTIVE_THIS_FRAME.load(Ordering::Acquire) {
                4_800
            } else {
                u32::from(lpt_phase_weight(pid, fn_rva)) * 100
            }
        };
        (ready, w)
    }
}

/// Replaces `0x43c42ac: call 0x4e9b640` (`lock(queue_mutex)` in the subrender worker pop loop).
/// While holding `queue_mutex`, if a heavy phase whose `dep_sem` was still unready at wave start
/// (e.g. RT BVH `phase=78`, `phase=67/69/76`, `phase=11`) has now become ready (`*dep_sem < 0`),
/// rotates it to the ring head so this worker pops it immediately instead of leaving it stranded
/// at the tail of FIFO. Keeps at least 2 of 8 workers draining strict FIFO (`ACTIVE_DYN_HOISTED < 6`)
/// and never swaps across a NULL wave sentinel.
extern "system" fn lpt_worker_lock_and_pick(mutex: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x4e9b640` is the queue mutex lock function.
    let lock_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x4E9_B640) };
    let res = lock_fn(mutex);

    if base == 0 || lpt_mode() == LptMode::Off || !CREDIT_HOOKS_READY.load(Ordering::Relaxed) {
        return res;
    }

    // SAFETY: we exclusively hold `queue_mutex` right before `0x43c42b1` pops `ring[(read_idx + 1) % 128]`.
    unsafe {
        let count = ((base + 0x9C3_BE50) as *const u32).read_volatile() as usize;
        let fast = fast_pop_enabled();
        if count == 0 {
            return res;
        }
        let read_idx = ((base + 0x9C3_BE4C) as *const u32).read_volatile() as usize;
        let ring = (base + 0x9C3_BA30) as *mut usize;
        let slot0 = (read_idx + 1) & 127;
        let head_ptr = ring.add(slot0).read();
        if head_ptr == 0 {
            return res;
        }

        let pop_idx = LPT_WAVE_POPS.fetch_add(1, Ordering::Relaxed);
        match pop_credit(
            pop_idx,
            INITIAL_HOISTS.load(Ordering::Relaxed),
            WAVE_WORKERS.load(Ordering::Relaxed),
            ACTIVE_DYN_HOISTED.load(Ordering::Acquire),
            count,
        ) {
            PopCredit::InheritInitial => {
                TLS_DYN_HOISTED.with(|c| c.set(true));
                return res;
            }
            PopCredit::Fifo => return res,
            PopCredit::MayHoist if !lpt_dynamic_pop_enabled() => return res,
            PopCredit::MayHoist => {}
        }

        const DYN_HEAVY_US: u32 = 3_000;
        let use_ema = matches!(lpt_mode(), LptMode::Dynamic | LptMode::All);
        let head_phase = (head_ptr as *const usize).read();
        let revision = WEIGHT_REVISION.load(Ordering::Acquire);
        let (head_ready, head_w) = lpt_eval_phase(head_phase, base, use_ema, fast);
        // While a part others wait for is queued, a bound of the weights alone cannot tell
        // which task to take: look at the queue then.
        let order = LightingOrder::current();
        let write_idx = ((base + 0x9C3_BE48) as *const u32).read_volatile() as u64 & 127;
        let stamp = (revision / EMA_WRITE_DONE) << 7 | write_idx;
        let stable_bound = fast && revision.is_multiple_of(EMA_WRITE_DONE) && stamp < (1 << 34);
        if stable_bound && head_ready && order.is_none()
            && let Some(bound) = segment_prefix_bound(SEGMENT_BOUND.load(Ordering::Relaxed), stamp, slot0)
            && (bound < DYN_HEAVY_US || bound <= head_w)
            && revision == WEIGHT_REVISION.load(Ordering::Acquire)
        {
            return res;
        }

        let mut best_j = 0usize;
        let mut best_w = 0u32;
        let mut bound = 0u32;
        let mut segment_end = (slot0 + count) & 127;
        let mut parts = [(0usize, 0usize); 4];
        let mut parts_n = 0;
        let mut note_part = |at: usize, phase: usize| {
            if parts_n < parts.len() && order.is_some_and(|order| order.is_part(phase)) {
                parts[parts_n] = (at, phase);
                parts_n += 1;
            }
        };
        note_part(0, head_phase);
        for j in 1..count {
            let ptr = ring.add((read_idx + 1 + j) & 127).read();
            if ptr == 0 {
                segment_end = (slot0 + j) & 127;
                break;
            }
            let phase = (ptr as *const usize).read();
            let (ready, w) = lpt_eval_phase(phase, base, use_ema, fast);
            bound = bound.max(w);
            note_part(j, phase);
            if ready && w > best_w {
                best_w = w;
                best_j = j;
            }
        }
        if stable_bound && revision == WEIGHT_REVISION.load(Ordering::Acquire)
            && let Ok(bound) = u16::try_from(bound)
        {
            // A later pop must still be inside the same scanned segment.
            let packed = stamp << 30 | (slot0 as u64) << 23 | (segment_end as u64) << 16 | u64::from(bound);
            SEGMENT_BOUND.store(packed, Ordering::Relaxed);
        }

        if head_ready && (best_w < DYN_HEAVY_US || best_w <= head_w) {
            best_j = 0;
        }
        if let Some(order) = order {
            best_j = order.worker_pick(best_j, &parts[..parts_n]);
        }
        if best_j > 0 {
            let best_ptr = ring.add((read_idx + 1 + best_j) & 127).read();
            // Rotate ring[0..=best_j] right by 1 so all remaining tasks preserve exact FIFO order.
            for k in (1..=best_j).rev() {
                let src = (read_idx + 1 + k - 1) & 127;
                let dst = (read_idx + 1 + k) & 127;
                ring.add(dst).write(ring.add(src).read());
            }
            ring.add(slot0).write(best_ptr);
            ACTIVE_DYN_HOISTED.fetch_add(1, Ordering::AcqRel);
            TLS_DYN_HOISTED.with(|c| c.set(true));
            if !head_ready {
                DYN_UNREADY_SKIP.fetch_add(1, Ordering::Relaxed);
            } else {
                DYN_HOIST_COUNT.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    res
}

fn lighting_boost_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !matches!(
            std::env::var("SUSPECT_LIGHTING_BOOST").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        )
    })
}

fn boost_priority() -> i32 {
    use windows_sys::Win32::System::Threading::{THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_TIME_CRITICAL};
    static PRIORITY: OnceLock<i32> = OnceLock::new();
    *PRIORITY.get_or_init(|| {
        let capped = boost_capped(std::env::var("SUSPECT_BOOST_CAP").ok().as_deref());
        tracing::info!("perf: lighting/RT phase boost priority capped at HIGHEST (SUSPECT_BOOST_CAP) on={capped}");
        if capped { THREAD_PRIORITY_HIGHEST } else { THREAD_PRIORITY_TIME_CRITICAL }
    })
}

fn boost_capped(raw: Option<&str>) -> bool {
    !matches!(raw.map(str::trim), Some("0" | "false" | "off" | "no"))
}

/// Pure opt-in parser for `SUSPECT_P11_SPLIT` (default OFF; opt-in via `1`/`true`/`on`/`yes`).
fn parse_split_opt_in(raw: Option<&str>) -> bool {
    match raw.map(str::trim) {
        Some(v) => matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"),
        None => false,
    }
}

/// Pure parser for `SUSPECT_LIGHTING_SPLIT` (default ON; `0`/`false`/`off`/`no` disables).
/// 4-way frames order Part A1 first and hold Part C at `0x15b63b4` until Part A1 ends
/// (PR #245), eliminating the sand shadow-mask dropout while preserving the kill-switch.
fn parse_lighting_split(raw: Option<&str>) -> bool {
    parse_default_on_switch(raw)
}

fn lighting_split_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_lighting_split(std::env::var("SUSPECT_LIGHTING_SPLIT").ok().as_deref()))
}

fn lighting_split_3way_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        lighting_split_enabled()
            && allow_three_way(lighting_3way_sync(), std::env::var("SUSPECT_LIGHTING_SPLIT_3WAY").ok().as_deref())
    })
}

fn lighting_split_4way_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        lighting_split_3way_enabled()
            && !matches!(
                std::env::var("SUSPECT_LIGHTING_SPLIT_4WAY").ok().as_deref().map(str::trim),
                Some("0" | "false" | "off" | "no")
            )
    })
}

fn rt_phase_boost_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("SUSPECT_RT_PHASE_BOOST").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        );
        tracing::info!("perf: critical-path priority boost + heap-pass deferral for RT phase=78 (SUSPECT_RT_PHASE_BOOST) on={on}");
        on
    })
}

/// Pure parser for `SUSPECT_P11_SPLIT`.
///
/// Defaults OFF (opt-in via `1`/`true`/`on`/`yes`): splitting `phase=11`
/// (`0x1258ad0`) lets `P11-B` (`0x6d..0x6f`) skip 21 markers (`0x58..0x6c`) on
/// a separate worker `gctx`/TLS while executing concurrently with `P11-A`
/// (signaled at entry before `0x58..0x6c` runs), causing sky black-spec/block
/// corruption with DLSS RR + upscaling on RTX 50-series GPUs.
fn parse_p11_split(raw: Option<&str>) -> bool {
    parse_split_opt_in(raw)
}

fn p11_split_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_p11_split(std::env::var("SUSPECT_P11_SPLIT").ok().as_deref()))
}

fn parity_phase_id() -> u32 {
    static PID: OnceLock<u32> = OnceLock::new();
    *PID.get_or_init(|| {
        std::env::var("SUSPECT_PARITY_PHASE")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(1)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ThreeWaySync {
    None,
    Past46,
    Past47,
    Full,
}

/// `SUSPECT_LIGHTING_3WAY_SYNC` (default `past46`): how far Part A / A2 is before Part C goes on.
///
/// Before marker `0x47` Part A calls `0x16c8250` (at `0x15b57e3`), which writes `0x8769dc0`, `0x8769dc4` and
/// `0x8769d2c`, and its call at `0x15b57f2` reads `0x8d422a0` and `0x8d422b0` before Part C writes them. The wait
/// for `PAST_46` keeps that order. 1.x, VODKA and Tequila have it; the engine 2.0 is based on does not, and 2.0.0 to
/// 2.2.1 only had it with the ray tracing preset "lite", whose picture flickered without it.
/// The split only runs with more recording threads than the title's own.
fn parse_3way_sync(raw: Option<&str>) -> ThreeWaySync {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("none" | "0" | "off" | "false" | "no") => ThreeWaySync::None,
        Some("past47" | "47") => ThreeWaySync::Past47,
        Some("full" | "all") => ThreeWaySync::Full,
        _ => ThreeWaySync::Past46,
    }
}

/// Part C beside the writes before marker `0x47` is never safe: asking for no wait turns the three-way split off.
fn allow_three_way(sync: ThreeWaySync, toggle: Option<&str>) -> bool {
    sync != ThreeWaySync::None
        && !toggle.is_some_and(|v| ["0", "false", "off", "no"].iter().any(|s| v.trim().eq_ignore_ascii_case(s)))
}

fn lighting_3way_sync() -> ThreeWaySync {
    static MODE: OnceLock<ThreeWaySync> = OnceLock::new();
    *MODE.get_or_init(|| parse_3way_sync(std::env::var("SUSPECT_LIGHTING_3WAY_SYNC").ok().as_deref()))
}
fn lighting_prof_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        matches!(
            std::env::var("SUSPECT_LIGHTING_PROF").ok().as_deref().map(str::trim),
            Some("1" | "true" | "on" | "yes")
        )
    })
}

// ============================================================================
// Target #4 — Parallel Split of Lighting Phase (`phase=1`, `0x15b4aa0`/`0x15b4ab0`)
// ============================================================================
// Splits `0x15b4ab0` at the exact RT-depth=0, crossing-branches=0 boundary
// before Marker `0x49` (`0x15b5c3c`):
//   - Part A (`0x3e..0x48`): executes Prolog, Markers `0x3e..0x48`, signals
//     `PAST_46` at `0x47` (`0x15b58ae`) and `PART_A_DONE` at `0x49` (`0x15b5c66`),
//     then jumps directly to Epilog (`0x15b6d84`).
//   - Part B (`0x49..0x53`): injected right after Part A in `run_phases`'s list
//     so the guest engine's own `subrender_exec_task` allocates adjacent GPU command lists
//     in exact submission order (`task[k]` then `task[k+1]`) with native
//     `title_tex_track` cross-list barrier resolution. Executes Prolog, binds
//     per-thread `gctx` globals (`0x50ccb70`, `0x1d9c50`, `0x1d9cf0`), sets
//     `rdi = rbx`, jumps to `0x15b5c3c`, runs `0x49..0x4b` concurrently with
//     Part A, waits for `PAST_46` before `49b` (`0x15b6207`, only with a mirror
//     on screen) and before the reflection lighting (`0x15b62eb`, always), and
//     for `PART_A_DONE` before `0x4e` (`0x15b644a`), then completes
//     `0x4e..0x53` + Epilog.

#[repr(C, align(64))]
struct RagePhase {
    dep_sem: usize,  // +0x00
    fn_ptr: usize,   // +0x08
    this_ptr: usize, // +0x10
    arg_u32: u32,    // +0x18
    phase_id: u32,   // +0x1C
    _pad: [u64; 4],  // +0x20..+0x40
}

/// A phase of ours. The title keeps its address in its lists and tasks.
#[repr(transparent)]
struct StaticPhase(UnsafeCell<RagePhase>);

// SAFETY: written only on the render thread, at the entry of `run_phases`, and only once
// every part of the last set has ended (`claim_split_set`); the workers only read it.
unsafe impl Sync for StaticPhase {}

impl StaticPhase {
    const fn new(phase_id: u32) -> Self {
        Self(UnsafeCell::new(RagePhase { dep_sem: 0, fn_ptr: 0, this_ptr: 0, arg_u32: 0, phase_id, _pad: [0; 4] }))
    }

    #[inline]
    fn addr(&self) -> usize {
        self.0.get() as usize
    }

    /// # Safety
    /// On the render thread, after `claim_split_set` for the set this phase is of: no
    /// worker runs it and it is in no queue.
    unsafe fn write(&self, fn_ptr: usize, this_ptr: usize, arg_u32: u32) {
        // SAFETY: the caller's promise.
        let phase = unsafe { &mut *self.0.get() };
        phase.dep_sem = 0;
        phase.fn_ptr = fn_ptr;
        phase.this_ptr = this_ptr;
        phase.arg_u32 = arg_u32;
    }
}

static PART_A2_PHASE: StaticPhase = StaticPhase::new(1);
static PART_B_PHASE: StaticPhase = StaticPhase::new(1);
static PART_C_PHASE: StaticPhase = StaticPhase::new(1);
static P11_B_PHASE: StaticPhase = StaticPhase::new(0x0B);

/// The very phase of the title that this frame's split goes with (Part A / A1 of the
/// lighting, Part A of `phase=11`); 0 when none waits for a worker. The worker that starts
/// it takes it ([`take_split_source`]): another phase with the same function runs whole.
static LIGHT_SRC_PHASE: AtomicUsize = AtomicUsize::new(0);
static P11_SRC_PHASE: AtomicUsize = AtomicUsize::new(0);
/// In how many parts (2, 3 or 4) the lighting set in flight was put in, set with it.
static LIGHT_TIER: AtomicU8 = AtomicU8::new(0);

/// The parts of the last set that have not ended: each clears its bit after its last signal
/// ([`LightingExitGuard`]). A frame splits only when none is left, so the static phases,
/// the viewports and the sync state are never written under a part that still runs. From 1.x.
static LIGHT_IN_FLIGHT: AtomicU32 = AtomicU32::new(0);
static P11_IN_FLIGHT: AtomicU32 = AtomicU32::new(0);
/// The parts of the set that another part waits for and that no worker has taken yet
/// ([`LightingOrder::current`]).
static LIGHT_QUEUED: AtomicU32 = AtomicU32::new(0);
const LIGHT_PART_A: u32 = 1 << 0;
const LIGHT_PART_A2: u32 = 1 << 1;
const LIGHT_PART_B: u32 = 1 << 2;
const LIGHT_PART_C: u32 = 1 << 3;
const P11_PART_A: u32 = 1 << 0;
const P11_PART_B: u32 = 1 << 1;

/// The frames in a row that found the lighting's last set unfinished, and all of them.
static LIGHT_UNDRAINED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static P11_UNDRAINED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// After this many such frames in a row the part the others wait for never ran, or ended
/// without a word: they are let go. Two seconds at 60 frames per second.
const UNDRAINED_MOST: u32 = 120;

/// Marks the parts in `mask` in flight if all of the last set have ended; false, with
/// nothing changed, while one of them still runs or is queued.
fn claim_split_set(in_flight: &AtomicU32, mask: u32) -> bool {
    in_flight.compare_exchange(0, mask, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

fn release_split_part(in_flight: &AtomicU32, part: u32) {
    in_flight.fetch_and(!part, Ordering::Release);
}

#[inline]
fn is_split_source(source: &AtomicUsize, phase: usize) -> bool {
    phase != 0 && source.load(Ordering::Acquire) == phase
}

/// Takes the frame's split phase if `phase` is that very one: true once per set.
#[inline]
fn take_split_source(source: &AtomicUsize, phase: usize) -> bool {
    is_split_source(source, phase) && source.compare_exchange(phase, 0, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

/// A frame found parts of an earlier set unfinished and stays whole; `phase` is the title's
/// phase it would have split. True if the set's waiters should be let go: the part they wait
/// for will not come.
#[cold]
fn leave_unsplit(group: &str, frames: &[AtomicU32; 2], in_flight: &AtomicU32, source: &AtomicUsize, phase: usize, part_a: u32) -> bool {
    let row = frames[0].fetch_add(1, Ordering::Relaxed).saturating_add(1);
    let n = frames[1].fetch_add(1, Ordering::Relaxed).saturating_add(1);
    if n == 1 || (n >= 64 && n.is_power_of_two()) {
        tracing::warn!(
            "{group} split: parts of an earlier frame still run or wait (bits {:#x}); this frame is recorded whole (frames so {n}, {row} in a row)",
            in_flight.load(Ordering::Acquire),
        );
    }
    // The title queues the object again: its earlier task is gone and no worker took it.
    // Without this the phase would now run as the first part of a split that is not there.
    let lost = take_split_source(source, phase);
    if lost {
        release_split_part(in_flight, part_a);
    }
    lost || row == UNDRAINED_MOST
}

static SPLIT_INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SPLIT_3WAY_INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SPLIT_4WAY_INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SPLIT_ACTIVE_THIS_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SPLIT_3WAY_ACTIVE_THIS_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SPLIT_4WAY_ACTIVE_THIS_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static P11_SPLIT_INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static P11_SPLIT_ACTIVE_THIS_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static P11_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static P11_READY_FAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static P11_SYNC: (std::sync::Mutex<(u64, bool)>, std::sync::Condvar) =
    (std::sync::Mutex::new((0, true)), std::sync::Condvar::new());
static P11_PROF_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static P11_PROF_A_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static P11_PROF_B_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static SPLIT_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PAST_46_FAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static PAST_47_FAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static PART_A_DONE_FAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static PART_B_DONE_FAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
// 4-way: Part A1 of this frame has not ended yet. Mirror of `!LIGHT_SYNC.0.5`, written under `LIGHT_SYNC.0`'s lock.
static PART_A1_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// (epoch, past_46, past_47, part_a_done, part_b_done, part_a1_done)
static LIGHT_SYNC: (std::sync::Mutex<(u64, bool, bool, bool, bool, bool)>, std::sync::Condvar) =
    (std::sync::Mutex::new((0, true, true, true, true, true)), std::sync::Condvar::new());

static ORIG_FREE_PHASE: AtomicUsize = AtomicUsize::new(0);
static ORIG_MARKER_369A50: AtomicUsize = AtomicUsize::new(0);
static TITLE_TLS_INDEX: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_MARKER_TARGET: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_5120_TARGET: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_63B4_TARGET: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_SET_VP_TARGET: AtomicUsize = AtomicUsize::new(0);

// Lightweight optional profiler counters (`SUSPECT_LIGHTING_PROF=1`)
static LIGHT_PROF_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIGHT_PROF_A_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIGHT_PROF_A2_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIGHT_PROF_B_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIGHT_PROF_C_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIGHT_PROF_B_WAIT_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIGHT_PROF_C_WAIT_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// 0 = normal/unsplit, 1 = Part A / A1, 2 = Part B, 3 = Part C, 4 = Part A2 (4-way)
    static TLS_LIGHT_ROLE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static TLS_LIGHT_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// In how many parts the set of this worker's part was put in; 0 outside one. Taken when
    /// the part starts, so it does not hang on the frame's flags, which `run_phases` clears.
    static TLS_LIGHT_TIER: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// 0 = normal/unsplit, 1 = P11 Part A (0x58..0x6c), 2 = P11 Part B (0x6d..0x6f)
    static TLS_P11_ROLE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[inline]
fn lighting_split_installed() -> bool {
    SPLIT_INSTALLED.load(Ordering::Acquire)
}

#[inline]
fn p11_split_installed() -> bool {
    P11_SPLIT_INSTALLED.load(Ordering::Acquire)
}

#[inline]
fn light_prof_now_us() -> u64 {
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}

#[inline]
unsafe fn read_tls_base() -> usize {
    let idx = TITLE_TLS_INDEX.load(Ordering::Relaxed);
    let table: *const usize;
    unsafe {
        std::arch::asm!("mov {}, gs:[0x58]", out(reg) table, options(nostack, readonly, preserves_flags));
        *table.add(idx)
    }
}

fn light_sync_reset(four_way: bool) -> u64 {
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.0 = g.0.wrapping_add(1);
    g.1 = false;
    g.2 = false;
    g.3 = false;
    g.4 = false;
    g.5 = !four_way;
    let epoch = g.0;
    SPLIT_EPOCH.store(epoch, Ordering::Release);
    PAST_46_FAST.store(false, Ordering::Release);
    PAST_47_FAST.store(false, Ordering::Release);
    PART_A_DONE_FAST.store(false, Ordering::Release);
    PART_B_DONE_FAST.store(false, Ordering::Release);
    PART_A1_PENDING.store(four_way, Ordering::Release);
    // Any waiter left from an earlier frame sees the new epoch immediately.
    LIGHT_SYNC.1.notify_all();
    epoch
}

/// Releases all lighting-split waiters: the safety net for a part that never ran
/// ([`leave_unsplit`]). No-op when every part has signaled.
fn light_sync_release_all() {
    if !PART_A1_PENDING.load(Ordering::Acquire)
        && PART_A_DONE_FAST.load(Ordering::Acquire)
        && PART_B_DONE_FAST.load(Ordering::Acquire)
    {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    g.2 = true;
    g.3 = true;
    g.4 = true;
    g.5 = true;
    PAST_46_FAST.store(true, Ordering::Release);
    PAST_47_FAST.store(true, Ordering::Release);
    PART_A_DONE_FAST.store(true, Ordering::Release);
    PART_B_DONE_FAST.store(true, Ordering::Release);
    PART_A1_PENDING.store(false, Ordering::Release);
    LIGHT_SYNC.1.notify_all();
}

/// Part A1 of a 4-way frame has ended (its task returned, by any path), or Part A of a
/// 3-way frame is past `0x15b5120`: releases a Part C that waits for it
/// ([`light_wait_part_a1`]).
fn light_signal_part_a1_done() {
    if !PART_A1_PENDING.load(Ordering::Acquire) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.5 = true;
    PART_A1_PENDING.store(false, Ordering::Release);
    LIGHT_SYNC.1.notify_all();
}

/// Waits until Part A1 of this 4-way frame has ended, its epilogue too, or Part A of this
/// 3-way frame is past A1's code. Returns at once in a 2-way frame, and when the frame's
/// epoch has passed.
fn light_wait_part_a1() {
    if !PART_A1_PENDING.load(Ordering::Acquire) {
        return;
    }
    let my_epoch = TLS_LIGHT_EPOCH.with(|c| c.get());
    let start = light_prof_now_us();
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    while g.0 == my_epoch && !g.5 {
        g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
    }
    drop(g);
    note_light_wait(start, &LIGHT_PROF_C_WAIT_US);
}

/// Counts a wait of this worker's part that began at `start` (`light_prof_now_us`): it is
/// left out of the part's weight ([`part_work_us`]).
fn note_light_wait(start: u64, prof: &AtomicU64) {
    let elapsed = light_prof_now_us().saturating_sub(start);
    TLS_LIGHT_BLOCKED_US.with(|wait| wait.set(wait.get().saturating_add(elapsed)));
    if lighting_prof_enabled() {
        prof.fetch_add(elapsed, Ordering::Relaxed);
    }
    if suspect_core::phase::enabled() {
        suspect_core::phase::subrender_role_wait(elapsed);
    }
}

fn light_signal_past_46() {
    if PAST_46_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_signal_past_47() {
    PAST_46_FAST.store(true, Ordering::Release);
    if PAST_47_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    g.2 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_signal_part_a_done() {
    PAST_46_FAST.store(true, Ordering::Release);
    PAST_47_FAST.store(true, Ordering::Release);
    if PART_A_DONE_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    g.2 = true;
    g.3 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_signal_part_b_done() {
    if PART_B_DONE_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.4 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_wait_past_46() {
    light_wait_past_46_for(None);
}

/// Waits until Part A / A2 is past marker `0x47`, has ended, or the frame is over; with
/// `most`, no longer than that. False if that time ran out first.
fn light_wait_past_46_for(most: Option<std::time::Duration>) -> bool {
    if PAST_46_FAST.load(Ordering::Acquire) {
        return true;
    }
    let my_epoch = TLS_LIGHT_EPOCH.with(|c| c.get());
    let start = light_prof_now_us();
    let deadline = most.map(|most| std::time::Instant::now() + most);
    let mut in_time = true;
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    while g.0 == my_epoch && !g.1 {
        let Some(deadline) = deadline else {
            g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
            continue;
        };
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            in_time = false;
            break;
        }
        g = LIGHT_SYNC.1.wait_timeout(g, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    drop(g);
    note_light_wait(start, &LIGHT_PROF_B_WAIT_US);
    in_time
}

fn light_wait_part_c() {
    let mode = lighting_3way_sync();
    if mode == ThreeWaySync::None {
        return;
    }
    let ready_fast = || match mode {
        ThreeWaySync::None => true,
        ThreeWaySync::Past46 => PAST_46_FAST.load(Ordering::Acquire),
        ThreeWaySync::Past47 => PAST_47_FAST.load(Ordering::Acquire),
        ThreeWaySync::Full => PART_A_DONE_FAST.load(Ordering::Acquire) && PART_B_DONE_FAST.load(Ordering::Acquire),
    };
    if !ready_fast() {
        let start = light_prof_now_us();
        let my_epoch = TLS_LIGHT_EPOCH.with(|c| c.get());
        let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
        while g.0 == my_epoch
            && !match mode {
                ThreeWaySync::None => true,
                ThreeWaySync::Past46 => g.1,
                ThreeWaySync::Past47 => g.2,
                ThreeWaySync::Full => g.3 && g.4,
            }
        {
            g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        drop(g);
        note_light_wait(start, &LIGHT_PROF_C_WAIT_US);
    }
}

fn light_wait_at_4e(role: u8) {
    if role != 2 {
        return;
    }
    if !PART_A_DONE_FAST.load(Ordering::Acquire) {
        let start = light_prof_now_us();
        let my_epoch = TLS_LIGHT_EPOCH.with(|c| c.get());
        let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
        while g.0 == my_epoch && !g.3 {
            g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        drop(g);
        note_light_wait(start, &LIGHT_PROF_B_WAIT_US);
    }
}

// The render thread publishes one predicate for each injected A2 task.
static PART_A2_DIL: AtomicBool = AtomicBool::new(false);

/// Retail reads these two fields from a single lighting-state pointer at
/// 0x15b4dd8. Capture them before the render phase fan-out while the title's
/// lighting state is live. A2 can run before A1, so it cannot borrow A1's registers.
unsafe fn lighting_dil_snapshot(state: *const *const u8) -> Option<bool> {
    // SAFETY: this build's lighting-state pointer is in the mapped title data.
    let p = unsafe { state.read_volatile() };
    if p.is_null() {
        return None;
    }
    // SAFETY: the title initializes this object before it queues lighting and
    // tears it down after the render phases drain. These are aligned retail fields.
    let (shadow_state, lights) = unsafe {
        (p.add(0x248).cast::<u64>().read_volatile(), p.add(8).cast::<u32>().read_volatile())
    };
    Some(shadow_state != 0 && lights != 0)
}

static PART_A2_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PART_B_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PART_C_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static P11_B_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Entry point of the injected Part A2 `RagePhase` (4-way lighting): invokes
/// `0x15b4ab0` directly so Prolog runs on Part A2's worker thread and
/// `suspect_light_at_3f` redirects to `0x15b5120` (after depth copy + `UnlockRT`).
#[inline(never)]
extern "system" fn lighting_part_a2_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    PART_A2_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x015B_4AB0) };
    body(this_ptr, arg_u32)
}

/// Entry point of the injected Part B `RagePhase`: invokes `0x15b4ab0` directly
/// so Prolog runs on Part B's worker thread and `suspect_light_at_3f` redirects to
/// `0x15b5c3c` (`Marker 0x49`). Distinct static counter prevents `/OPT:ICF`
/// folding with `lighting_part_c_entry`.
#[inline(never)]
extern "system" fn lighting_part_b_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    PART_B_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x015B_4AB0) };
    body(this_ptr, arg_u32)
}

/// Entry point of the injected Part C `RagePhase`: invokes `0x15b4ab0` directly
/// so Prolog runs on Part C's worker thread and `suspect_light_at_3f` redirects to
/// `0x15b63ab` (`LockRT(1)` + `Marker 0x4e..0x53`).
#[inline(never)]
extern "system" fn lighting_part_c_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    PART_C_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x015B_4AB0) };
    body(this_ptr, arg_u32)
}

/// Entry point of the injected `phase=11` Part B `RagePhase`: invokes `0x1258ae0`
/// directly so Prolog runs on Part B's worker thread and `suspect_p11_at_58`
/// redirects to `0x12590b2` (`Marker 0x6d..0x6f` + Epilog).
#[inline(never)]
extern "system" fn p11_part_b_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    P11_B_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x0125_8AE0) };
    body(this_ptr, arg_u32)
}

/// Detour of `0x4ea5b20(mgr, phase)` (returns a completed `RagePhase` to the
/// title's intrusive free list). Prevents our static injected phases from ever
/// entering the title's pool while still clearing `tls[0x10e8] = 0`.
extern "system" fn safe_free_phase(mgr: usize, phase: usize) -> u64 {
    if phase == PART_A2_PHASE.addr()
        || phase == PART_B_PHASE.addr()
        || phase == PART_C_PHASE.addr()
        || phase == P11_B_PHASE.addr()
    {
        // SAFETY: matches `0x4ea5b43: mov qword ptr [rax + 0x10e8], 0`.
        unsafe {
            let tls = read_tls_base();
            *((tls + 0x10E8) as *mut usize) = 0;
        }
        return 0;
    }
    let orig: extern "system" fn(usize, usize) -> u64 = unsafe { std::mem::transmute(ORIG_FREE_PHASE.load(Ordering::Acquire)) };
    orig(mgr, phase)
}

/// Scans `run_phases(list)`'s 128-entry ring buffer and inserts Lighting split
/// phases (`PART_A2_PHASE`, `PART_B_PHASE`, `PART_C_PHASE`) immediately
/// after `phase=1` (`0x15b4aa0`, `dep_sem == 0`, parallel flag set).
/// Returns `(split_active, three_way_active, four_way_active)`.
fn inject_lighting_split(list: usize, base: usize) -> (bool, bool, bool) {
    if list == 0 || !lighting_split_enabled() {
        return (false, false, false);
    }
    let want_3way = SPLIT_3WAY_INSTALLED.load(Ordering::Acquire) && lighting_split_3way_enabled();
    let want_4way = want_3way && SPLIT_4WAY_INSTALLED.load(Ordering::Acquire) && lighting_split_4way_enabled();
    let max_added = if want_4way { 3usize } else if want_3way { 2usize } else { 1usize };
    // SAFETY: called on the single Render thread at entry of `run_phases(list)`
    // before `run_phases` pops from the ring buffer.
    unsafe {
        let entries = (list + 0x50) as *mut usize;
        let write_ptr = (list + 0x450) as *mut u32;
        let read_idx = *((list + 0x454) as *const u32) as usize;
        let count_ptr = (list + 0x458) as *mut u32;
        let write_idx = write_ptr.read() as usize;
        let count = count_ptr.read() as usize;

        if count < 4 || count + max_added > 121 || (read_idx + count) % 128 != write_idx % 128 {
            return (false, false, false);
        }
        let flags = *((list + 0x530) as *const usize);
        if flags == 0 || *((flags + 4) as *const u32) == 0x8000_0000 {
            return (false, false, false);
        }

        let target_fn = base + 0x015B_4AA0;
        let part_a2_addr = PART_A2_PHASE.addr();
        let part_b_addr = PART_B_PHASE.addr();
        let part_c_addr = PART_C_PHASE.addr();
        let mut found_j: Option<usize> = None;
        for j in 0..count {
            let slot = (read_idx + 1 + j) % 128;
            let phase = entries.add(slot).read();
            if phase == 0 || phase == part_a2_addr || phase == part_b_addr || phase == part_c_addr {
                continue;
            }
            let dep_sem = (phase as *const usize).read();
            let fn_ptr = ((phase + 0x08) as *const usize).read();
            let phase_id = ((phase + 0x1C) as *const u32).read();
            if dep_sem == 0 && fn_ptr == target_fn && phase_id == 1 {
                found_j = Some(j);
                break;
            }
        }
        let Some(lj) = found_j else {
            return (false, false, false);
        };

        let src_phase = entries.add((read_idx + 1 + lj) % 128).read();
        let src_this = ((src_phase + 0x10) as *const usize).read();
        let src_arg = ((src_phase + 0x18) as *const u32).read();

        let a2_dil = if want_4way {
            lighting_dil_snapshot((base + 0x08FD_C570) as *const *const u8)
        } else {
            None
        };
        let want_4way = a2_dil.is_some();
        let add_n = if want_4way { 3 } else if want_3way { 2 } else { 1 };

        // The last set's parts must have ended before anything they read is written again.
        let mask = LIGHT_PART_A
            | LIGHT_PART_B
            | if want_3way { LIGHT_PART_C } else { 0 }
            | if want_4way { LIGHT_PART_A2 } else { 0 };
        if !claim_split_set(&LIGHT_IN_FLIGHT, mask) {
            if leave_unsplit("lighting", &LIGHT_UNDRAINED, &LIGHT_IN_FLIGHT, &LIGHT_SRC_PHASE, src_phase, LIGHT_PART_A) {
                LIGHT_QUEUED.store(0, Ordering::Release);
                light_sync_release_all();
            }
            return (false, false, false);
        }
        LIGHT_UNDRAINED[0].store(0, Ordering::Relaxed);
        light_sync_reset(want_3way);
        LIGHT_TIER.store(if want_4way { 4 } else if want_3way { 3 } else { 2 }, Ordering::Release);
        // Only this very phase becomes Part A (`classify_exec_phase`).
        LIGHT_SRC_PHASE.store(src_phase, Ordering::Release);
        let waited_for = LIGHT_PART_A
            | if want_4way { LIGHT_PART_A2 } else { 0 }
            | if want_3way && lighting_3way_sync() == ThreeWaySync::Full { LIGHT_PART_B } else { 0 };
        LIGHT_QUEUED.store(waited_for, Ordering::Release);

        if let Some(dil) = a2_dil {
            PART_A2_DIL.store(dil, Ordering::Release);
            PART_A2_PHASE.write(lighting_part_a2_entry as *const () as usize, src_this, src_arg);
        }
        PART_B_PHASE.write(lighting_part_b_entry as *const () as usize, src_this, src_arg);
        if want_3way {
            PART_C_PHASE.write(lighting_part_c_entry as *const () as usize, src_this, src_arg);
        }

        for j in (lj + 1..count).rev() {
            let from = (read_idx + 1 + j) % 128;
            let to = (read_idx + 1 + j + add_n) % 128;
            entries.add(to).write(entries.add(from).read());
        }
        if want_4way {
            entries.add((read_idx + 1 + lj + 1) % 128).write(part_a2_addr);
            entries.add((read_idx + 1 + lj + 2) % 128).write(part_b_addr);
            entries.add((read_idx + 1 + lj + 3) % 128).write(part_c_addr);
        } else {
            entries.add((read_idx + 1 + lj + 1) % 128).write(part_b_addr);
            if want_3way {
                entries.add((read_idx + 1 + lj + 2) % 128).write(part_c_addr);
            }
        }
        write_ptr.write(((write_idx + add_n) % 128) as u32);
        count_ptr.write((count + add_n) as u32);

        (true, want_3way, want_4way)
    }
}

fn p11_sync_reset(already_ready: bool) {
    let mut g = P11_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.0 = g.0.wrapping_add(1);
    g.1 = already_ready;
    P11_EPOCH.store(g.0, Ordering::Release);
    P11_READY_FAST.store(already_ready, Ordering::Release);
}

fn p11_signal_ready() {
    if P11_READY_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = P11_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    P11_SYNC.1.notify_all();
}

fn p11_wait_ready() {
    if P11_READY_FAST.load(Ordering::Acquire) {
        return;
    }
    let my_epoch = P11_EPOCH.load(Ordering::Acquire);
    let mut g = P11_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    while g.0 == my_epoch && !g.1 {
        g = P11_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
    }
}

/// Scans `run_phases(list)`'s 128-entry ring buffer and inserts `&P11_B_PHASE`
/// immediately after `phase=11` (`0x1258ad0`, parallel flag set) so the guest engine
/// submits `P11-A` (`0x58..0x6c`) and `P11-B` (`0x6d..0x6f`) as adjacent GPU
/// command lists with native `title_tex_track` barriers. When `phase=11` has a
/// non-null `dep_sem`, `P11-A` keeps it and signals `P11_READY` immediately
/// upon passing the semaphore wait (`lpt_exec_task` entry), while `P11-B`
/// waits on `P11_READY` if `dep_sem` wasn't already signaled.
fn inject_p11_split(list: usize, base: usize) -> bool {
    if list == 0 || !p11_split_enabled() {
        return false;
    }
    // SAFETY: called on the single Render thread at entry of `run_phases(list)`.
    unsafe {
        let entries = (list + 0x50) as *mut usize;
        let write_ptr = (list + 0x450) as *mut u32;
        let read_idx = *((list + 0x454) as *const u32) as usize;
        let count_ptr = (list + 0x458) as *mut u32;
        let write_idx = write_ptr.read() as usize;
        let count = count_ptr.read() as usize;

        if count < 4 || count + 1 > 121 || (read_idx + count) % 128 != write_idx % 128 {
            return false;
        }
        let flags = *((list + 0x530) as *const usize);
        if flags == 0 || *((flags + 0x0B * 4) as *const u32) == 0x8000_0000 {
            return false;
        }

        let target_fn = base + 0x0125_8AD0;
        let p11_b_addr = P11_B_PHASE.addr();
        let mut found_j: Option<usize> = None;
        for j in 0..count {
            let slot = (read_idx + 1 + j) % 128;
            let phase = entries.add(slot).read();
            if phase == 0 || phase == p11_b_addr {
                continue;
            }
            let fn_ptr = ((phase + 0x08) as *const usize).read();
            let phase_id = ((phase + 0x1C) as *const u32).read();
            if fn_ptr == target_fn && phase_id == 0x0B {
                found_j = Some(j);
                break;
            }
        }
        let Some(pj) = found_j else {
            return false;
        };

        let src_phase = entries.add((read_idx + 1 + pj) % 128).read();
        let src_dep_sem = (src_phase as *const usize).read();
        let src_this = ((src_phase + 0x10) as *const usize).read();
        let src_arg = ((src_phase + 0x18) as *const u32).read();
        let already_ready = if src_dep_sem == 0 {
            true
        } else {
            (*(src_dep_sem as *const std::sync::atomic::AtomicI32)).load(Ordering::Acquire) < 0
        };

        // As the lighting: not while a part of the last set still runs.
        if !claim_split_set(&P11_IN_FLIGHT, P11_PART_A | P11_PART_B) {
            if leave_unsplit("phase=11", &P11_UNDRAINED, &P11_IN_FLIGHT, &P11_SRC_PHASE, src_phase, P11_PART_A) {
                p11_signal_ready();
            }
            return false;
        }
        P11_UNDRAINED[0].store(0, Ordering::Relaxed);
        p11_sync_reset(already_ready);
        // Only this very phase becomes Part A (`classify_exec_phase`).
        P11_SRC_PHASE.store(src_phase, Ordering::Release);
        P11_B_PHASE.write(p11_part_b_entry as *const () as usize, src_this, src_arg);

        for j in (pj + 1..count).rev() {
            let from = (read_idx + 1 + j) % 128;
            let to = (read_idx + 1 + j + 1) % 128;
            entries.add(to).write(entries.add(from).read());
        }
        entries.add((read_idx + 1 + pj + 1) % 128).write(p11_b_addr);
        write_ptr.write(((write_idx + 1) % 128) as u32);
        count_ptr.write((count + 1) as u32);
        true
    }
}

/// Binds a static global CBV (`base + cbv_rva`) into `gctx + 0x5540` under the
/// engine's global var ID at `base + id_rva`, matching `0x3574440` / `0x1d9c50`.
#[inline]
unsafe fn bind_static_cbv(base: usize, gctx: usize, id_rva: usize, cbv_rva: usize) {
    unsafe {
        let id = *((base + id_rva) as *const u16) as u32;
        if id == 0 {
            return;
        }
        let slot = (id >> 2) as usize;
        let cbv = (base + cbv_rva) as u64;
        let cell = (gctx + 0x5540 + slot * 8) as *mut u64;
        if cell.read() != cbv {
            cell.write(cbv);
            let dirty = (gctx + 0x20) as *mut u64;
            dirty.write(dirty.read() | (0x1000u64 << (id & 3)));
            let notify: extern "system" fn(usize, u32, u32) = std::mem::transmute(base + 0x04DA_8E20);
            notify(gctx, id, 0);
            *((gctx + 0x70C0 + slot * 2) as *mut u16) = 0;
        }
    }
}

/// The title's viewport object, `0x730` bytes long.
const LIGHT_VIEWPORT_SIZE: usize = 0x730;
#[repr(align(64))]
struct LightViewport(UnsafeCell<[u8; LIGHT_VIEWPORT_SIZE]>);

// SAFETY: one worker at a time has a role, and `LIGHT_IN_FLIGHT` keeps the next set out until
// all parts have left the title.
unsafe impl Sync for LightViewport {}

/// A viewport for each part of the split lighting, by role.
///
/// The lighting phase has one, at `this + 0x780`, and changes it as it goes: its matrices
/// (`0x4e3d5c0`) and its jitter (`0x4fa0510`), which a draw then sends to its context
/// (`0x4fa2d00`). Recorded in parts at the same time, one part's draws took the matrices
/// another had just put there. No wait between the parts can keep that apart: each changes it
/// from its first draw to its last. VODKA #3051 (@uttogg), as 1.x and Tequila have it.
static LIGHT_VIEWPORTS: [LightViewport; 4] =
    [const { LightViewport(UnsafeCell::new([0; LIGHT_VIEWPORT_SIZE])) }; 4];

/// Called by `suspect_light_vp`, in place of the call at `0x15b4b3a` that installs the
/// phase's viewport `original`, in every part's prologue: fills the part's own from it and
/// returns that, or 0 for a phase that is not split.
extern "C" fn on_light_vp(original: usize) -> usize {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if original == 0 || !(1..=4).contains(&role) {
        return 0;
    }
    let own = LIGHT_VIEWPORTS[usize::from(role - 1)].0.get().cast::<u8>();
    // SAFETY: the title's object, which no part writes any more, and this role's own copy.
    unsafe { std::ptr::copy_nonoverlapping(original as *const u8, own, LIGHT_VIEWPORT_SIZE) };
    own as usize
}

/// Called by `suspect_light_at_3f` (`0x15b4b71`). For Part A2 (`role == 4`),
/// Part B (`role == 2`), or Part C (`role == 3`), binds the pure per-thread
/// `gctx` deferred lighting globals and returns the target address. The out
/// byte supplies either A2's retail DIL or the marker for B/C's full pointer.
extern "C" fn on_light_at_3f(redirect_dil: &mut u8) -> usize {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role != 2 && role != 3 && role != 4 {
        return 0;
    }
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: called on Part A2/B/C's subrender worker after Prolog initialized TLS
    // and `gctx`; these helpers are verified pure per-thread `gctx` bindings
    // with zero draws and zero shared global writes.
    unsafe {
        let tls = read_tls_base();
        let gctx = *((tls + 0x12A8) as *const usize);
        // Depth copy (`0x11018c0`) is executed by Part A1 on GPU before Part A2/B/C submits.
        *((tls + 0x973) as *mut u8) = 1;
        *((tls + 0x974) as *mut u32) = 0;
        if role != 4 {
            // Stochastic RT Reflections per-thread TLS state set by Part A2 (`0x15b5723` ->
            // `0x358f5a0(0)` and `0x15b5728` -> `0x3598ef0`) and read by Part B & C.
            *((tls + 0x9A0) as *mut u32) = 0;
            *((tls + 0x9A4) as *mut u8) = 1;
            *((tls + 0x9A5) as *mut u8) = 0;
        }

        let bind_gbuffers: extern "system" fn(usize) = std::mem::transmute(base + 0x050D_0D10);
        if gctx != 0 {
            bind_gbuffers(gctx);
            bind_static_cbv(base, gctx, 0x0876_A790, 0x0876_A750);
            bind_static_cbv(base, gctx, 0x0876_F2E0, 0x0876_F2A0);
        }
        if role != 4 {
            let bind_depth_srv: extern "system" fn() = std::mem::transmute(base + 0x050C_CB70);
            let bind_cbv_1: extern "system" fn() = std::mem::transmute(base + 0x001D_9C50);
            let bind_cbv_2: extern "system" fn() = std::mem::transmute(base + 0x001D_9CF0);
            let bind_gi_cbv: extern "system" fn() = std::mem::transmute(base + 0x0357_4440);
            bind_depth_srv();
            bind_cbv_1();
            bind_cbv_2();
            bind_gi_cbv();
            // Part C's mirror constants come after its wait (`on_light_at_63b4`): Part A / A2
            // is still setting them here.
        }
    }
    *redirect_dil = if role == 4 { u8::from(PART_A2_DIL.load(Ordering::Acquire)) } else { 2 };
    match role {
        4 => base + 0x015B_5120,
        3 => base + 0x015B_63AB,
        _ => base + 0x015B_5C3C,
    }
}

/// Called by `suspect_light_at_5120` (`0x15b5120: call 0x50ccb70`, right after
/// depth copy + `UnlockRT(0x4fa7ab0)`, at exact RT-depth=0, crossing=0).
/// - In 4-way split mode, Part A1 (`role == 1`) jumps directly to Epilog. It has not ended
///   yet: [`LightingExitGuard`] lets Part C go once the task has returned, for the epilogue
///   (`0x202d380`, `0x5004160`) still runs title code on A1's context. From
///   recompdev/tequila 65bd3a5.
/// - In 3-way split mode, Part A goes on with A2's code from here, as the title does, and
///   Part C needs no more of it than this.
extern "C" fn on_light_at_5120() -> usize {
    if TLS_LIGHT_ROLE.with(|c| c.get()) != 1 {
        return 0;
    }
    match TLS_LIGHT_TIER.with(|c| c.get()) {
        4 => LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84,
        3 => {
            light_signal_part_a1_done();
            0
        }
        _ => 0,
    }
}

/// Called by `suspect_light_at_49` (`0x15b5c66`). For Part A (`role == 1` in 2/3-way)
/// or Part A2 (`role == 4` in 4-way), signals `PART_A_DONE` and returns Epilog.
extern "C" fn on_light_at_49() -> usize {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role != 1 && role != 4 {
        return 0;
    }
    light_signal_part_a_done();
    LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84
}

/// Called by `suspect_p11_at_58` (`0x1258b62: call 0x369a50`, Marker `0x58`).
/// For P11 Part B (`role == 2`), binds the per-worker viewport (`0x5003ee0`)
/// and depth/color global (`0x50cc3c0(0)`), then jumps to `0x12590b2` (`0x6d`).
extern "C" fn on_p11_at_58(this_ptr: usize) -> usize {
    if TLS_P11_ROLE.with(|c| c.get()) != 2 {
        return 0;
    }
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: called on P11 Part B's worker after Prolog set `r15 = tls+0x12a8`,
    // `rsi = gctx`, `rdi = this_ptr`. Replays the exact per-worker viewport and
    // global binding active at `0x12590b2`.
    unsafe {
        let tls = read_tls_base();
        let gctx = *((tls + 0x12A8) as *const usize);
        let worker_idx = *((tls + 0x1294) as *const u8) as usize;
        let vp_ptr = this_ptr + 0x7C0 + worker_idx * 0x730;
        let set_vp: extern "system" fn(usize) = std::mem::transmute(base + 0x0500_3EE0);
        let bind_g0: extern "system" fn(u32) = std::mem::transmute(base + 0x050C_C3C0);
        let bind_gbuffers: extern "system" fn(usize) = std::mem::transmute(base + 0x050D_0D10);
        let bind_depth_srv: extern "system" fn() = std::mem::transmute(base + 0x050C_CB70);
        let bind_cbv_1: extern "system" fn() = std::mem::transmute(base + 0x001D_9C50);
        let bind_cbv_2: extern "system" fn() = std::mem::transmute(base + 0x001D_9CF0);
        let bind_gi_cbv: extern "system" fn() = std::mem::transmute(base + 0x0357_4440);
        if gctx != 0 {
            bind_gbuffers(gctx);
            bind_static_cbv(base, gctx, 0x0876_A790, 0x0876_A750);
            bind_static_cbv(base, gctx, 0x0876_F2E0, 0x0876_F2A0);
        }
        set_vp(vp_ptr);
        bind_g0(0);
        bind_depth_srv();
        bind_cbv_1();
        bind_cbv_2();
        bind_gi_cbv();
    }
    base + 0x0125_90B2
}

/// Called by `suspect_p11_at_6d` (`0x12590ba: call 0x369a50`, Marker `0x6d`).
/// For P11 Part A (`role == 1`), returns Epilog (`0x1259375`).
extern "C" fn on_p11_at_6d() -> usize {
    if TLS_P11_ROLE.with(|c| c.get()) == 1 {
        return LPT_BASE.load(Ordering::Relaxed) + 0x0125_9375;
    }
    0
}

/// Called by `suspect_light_at_63b4` (`0x15b63b4: call 0x52d22e0`, right before
/// `LockRT(1)` + `Marker 0x4e..0x53`, at exact RT-depth=0).
/// - In 3-way split mode, Part B (`role == 2`) signals `PART_B_DONE` and jumps
///   directly to Epilog (`0x15b6d84`).
/// - Part C (`role == 3`) waits for Part A1's end in a 4-way frame
///   (`SUSPECT_LIGHTING_4WAY_C_AFTER_A1`), then for the configured sync point, then binds
///   the mirror's constants, before calling `0x52d22e0` (`LockRT(1)`) and executing
///   `0x4e..0x53`.
extern "C" fn on_light_at_63b4() -> usize {
    if TLS_LIGHT_TIER.with(|c| c.get()) < 3 {
        return 0;
    }
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role == 2 {
        light_signal_part_b_done();
        return LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84;
    }
    if role == 3 {
        if c_after_a1_enabled() {
            light_wait_part_a1();
        }
        light_wait_part_c();
        if part_c_mirrors_ready() {
            let base = LPT_BASE.load(Ordering::Relaxed);
            // SAFETY: Part C's prologue set this worker's TLS and context up.
            unsafe {
                let gctx = *((read_tls_base() + 0x12A8) as *const usize);
                if gctx != 0 {
                    rebind_deferred_mirror_cbvs(base, gctx, mirror_weights_of_frame());
                }
            }
        }
    }
    0
}

/// Whether Part A / A2 has set this frame's mirror state: it is past marker `0x47`, or has
/// ended, or its waiters were let go (`leave_unsplit`), and the frame is still the one this
/// part is of.
fn part_c_mirrors_ready() -> bool {
    PAST_46_FAST.load(Ordering::Acquire) && SPLIT_EPOCH.load(Ordering::Acquire) == TLS_LIGHT_EPOCH.with(|c| c.get())
}

/// Replaces `0x15b58ae: call 0x369a50` (`Marker 0x47`). Part A / A2 signals `PAST_46`.
extern "system" fn light_at_47(ctx: usize, marker_id: u32) -> u64 {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role == 1 || role == 4 {
        light_signal_past_46();
    }
    let f: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(LIGHT_MARKER_TARGET.load(Ordering::Relaxed)) };
    f(ctx, marker_id)
}

/// Replaces `0x15b5c14: call 0x369a50` (`Marker 0x48`). Part A / A2 signals `PAST_47`.
extern "system" fn light_at_48(ctx: usize, marker_id: u32) -> u64 {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role == 1 || role == 4 {
        light_signal_past_47();
    }
    let f: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(LIGHT_MARKER_TARGET.load(Ordering::Relaxed)) };
    f(ctx, marker_id)
}

#[repr(C, align(16))]
struct DeferredMirrorConstants<T>(T);

fn deferred_mirror_flags(value: u32) -> DeferredMirrorConstants<[u32; 4]> {
    DeferredMirrorConstants([value, 0, 0, 0])
}

fn deferred_mirror_blend(
    [s0, s1, s2, s3, s6]: [f32; 5],
    dt: f32,
    mut get_tau: impl FnMut() -> f32,
    expf: impl Fn(f32) -> f32,
) -> DeferredMirrorConstants<[f32; 12]> {
    let s4 = expf(-dt / get_tau());
    let s5 = expf(dt / (get_tau() * -0.5));
    DeferredMirrorConstants([s0, s1, s2, s3, s6, 0.0, 0.0, 0.0, s4, s5, 0.0, 0.0])
}

/// The constants of the mirror's filter over time are 48 bytes.
const MIRROR_BYTES: usize = 48;
type UploadConstants = extern "system" fn(usize, u32, *const u8, usize) -> usize;
type NotifyConstants = extern "system" fn(usize, u32, usize);

/// The mirror constants Part A / A2 sent to its own context this frame (`0x25e852e`, from
/// `0x15b5532`). The passes that read them are Part B's (`0x15b621b`) and Part C's, on other
/// contexts, which bind these very bytes instead of working them out again from values that
/// change meanwhile. The memory of the upload is its worker's and is not shared. VODKA #3543
/// (recompdev), with both parts reading the same copy as in Tequila (b46acf2).
#[derive(Clone, Copy, Debug, PartialEq)]
struct MirrorWeights {
    epoch: u64,
    id: u32,
    bytes: [u8; MIRROR_BYTES],
}

static MIRROR_WEIGHTS: Mutex<Option<MirrorWeights>> = Mutex::new(None);

impl MirrorWeights {
    fn capture(role: u8, epoch: u64, id: u32, data: &[u8]) -> Option<Self> {
        // The slots of a context's global constants, as `bind_static_cbv` has them. Only
        // Part A / A2 runs the mirror's setup.
        if !matches!(role, 1 | 4) || id == 0 || (id >> 2) >= (0x70C0 - 0x5540) / 8 {
            return None;
        }
        Some(Self { epoch, id, bytes: data.try_into().ok()? })
    }

    /// # Safety
    /// `gctx` is this worker's live context, and the two functions are the title's or do as they do.
    unsafe fn bind(&self, gctx: usize, upload: UploadConstants, notify: NotifyConstants) {
        // SAFETY: the caller's promise; `capture` bounded the slot.
        unsafe { bind_constants(gctx, self.id, &self.bytes, upload, notify) };
    }
}

/// Sends `data` to `gctx` as its global constants `id`, as the title does at `0x25e851b`.
///
/// # Safety
/// As [`MirrorWeights::bind`]; `id` is one of the title's.
unsafe fn bind_constants(gctx: usize, id: u32, data: &[u8], upload: UploadConstants, notify: NotifyConstants) {
    let at = upload(gctx, id, data.as_ptr(), data.len());
    notify(gctx, id, at);
    // SAFETY: the slot's flag, inside the context.
    unsafe { ((gctx + 0x70C0 + (id >> 2) as usize * 2) as *mut u16).write(0) };
}

/// Replaces `0x25e852e: call 0x4e3d460`, the upload of those constants: keeps a copy of what a
/// split Part A / A2 sends.
extern "system" fn light_mirror_weights(ctx: usize, id: u32, src: *const u8, len: usize) -> usize {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role != 0 && len == MIRROR_BYTES && !src.is_null() {
        // SAFETY: the block of the caller, `rsp + 0x20`, compared byte for byte when hooked.
        let data = unsafe { std::slice::from_raw_parts(src, len) };
        record_mirror_weights(role, id, data);
    }
    // SAFETY: the target of the call this replaces.
    let upload: UploadConstants = unsafe { std::mem::transmute(LPT_BASE.load(Ordering::Relaxed) + MIRROR_UPLOAD.rva) };
    upload(ctx, id, src, len)
}

fn record_mirror_weights(role: u8, id: u32, data: &[u8]) {
    if let Some(weights) = MirrorWeights::capture(role, TLS_LIGHT_EPOCH.with(|c| c.get()), id, data) {
        *MIRROR_WEIGHTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(weights);
    }
}

/// What Part A / A2 sent in the frame of this worker's part; none without a mirror on screen.
/// Only once Part A / A2 is past marker `0x47`. Parts B and C both take it, in either order.
fn mirror_weights_of_frame() -> Option<MirrorWeights> {
    let epoch = TLS_LIGHT_EPOCH.with(|c| c.get());
    let held = *MIRROR_WEIGHTS.lock().unwrap_or_else(|e| e.into_inner());
    held.filter(|w| w.epoch == epoch)
}

unsafe fn rebind_deferred_mirror_state(base: usize, exact: Option<MirrorWeights>) {
    unsafe {
        let tls = read_tls_base();
        let gctx = *((tls + 0x12A8) as *const usize);
        if gctx == 0 {
            return;
        }

        let bind_uav: extern "system" fn(usize, u8) = std::mem::transmute(base + 0x0202_E7D0);
        bind_uav(gctx, 0);
        rebind_deferred_mirror_cbvs(base, gctx, exact);
    }
}

/// Binds the mirror's constants on `gctx`: `exact`, what Part A / A2 sent, where there is
/// such a copy, else the same worked out here.
unsafe fn rebind_deferred_mirror_cbvs(base: usize, gctx: usize, exact: Option<MirrorWeights>) {
    unsafe {
        let upload: UploadConstants = std::mem::transmute(base + MIRROR_UPLOAD.rva);
        let notify: NotifyConstants = std::mem::transmute(base + MIRROR_NOTIFY.rva);

        let id0 = *((base + 0x0765_8A00) as *const u16);
        if id0 != 0 {
            let flags = deferred_mirror_flags(*((base + 0x0765_8974) as *const u32));
            let data = std::slice::from_raw_parts(flags.0.as_ptr().cast::<u8>(), size_of_val(&flags));
            bind_constants(gctx, u32::from(id0), data, upload, notify);
        }

        if let Some(exact) = exact {
            exact.bind(gctx, upload, notify);
        }
        let id2 = *((base + 0x0765_8A02) as *const u16);
        if id2 != 0 && exact.is_none_or(|exact| exact.id != u32::from(id2)) {
            let get_weights: extern "system" fn() -> *const f32 = std::mem::transmute(base + 0x025E_85C0);
            let get_tau: extern "system" fn() -> f32 = std::mem::transmute(base + 0x025E_6980);
            let title_expf: extern "system" fn(f32) -> f32 = std::mem::transmute(base + 0x05F4_0780);
            let weights = get_weights().cast::<[f32; 5]>();
            let dt = *((base + 0x0A94_3794) as *const f32);
            let blend = deferred_mirror_blend(*weights, dt, || get_tau(), |x| title_expf(x));
            let data = std::slice::from_raw_parts(blend.0.as_ptr().cast::<u8>(), size_of_val(&blend));
            bind_constants(gctx, u32::from(id2), data, upload, notify);
        }
    }
}

/// Replaces `0x15b6207: call 0x3298510` (`49b`). Part B waits for `PAST_46`
/// before `0x25eed00` could touch ping-pong history `0x076b9000`, and binds the
/// constants Part A / A2 sent before `49b` and again, with the rest of the mirror's
/// state, after it.
extern "system" fn light_at_49b(a: usize, b: usize, c: usize, d: usize) -> u64 {
    let part_b = TLS_LIGHT_ROLE.with(|cell| cell.get()) == 2;
    let base = LPT_BASE.load(Ordering::Relaxed);
    let mut exact = None;
    if part_b {
        light_wait_past_46();
        exact = mirror_weights_of_frame();
        if let Some(weights) = exact {
            // SAFETY: Part B's worker, inside the phase, with its TLS and context live.
            unsafe {
                let gctx = *((read_tls_base() + 0x12A8) as *const usize);
                if gctx != 0 {
                    weights.bind(gctx, std::mem::transmute(base + MIRROR_UPLOAD.rva), std::mem::transmute(base + MIRROR_NOTIFY.rva));
                }
            }
        }
    }
    let f: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(base + 0x0329_8510) };
    let result = f(a, b, c, d);
    if part_b {
        unsafe { rebind_deferred_mirror_state(base, exact) };
    }
    result
}

const REFLECTION_CALL_RVA: usize = 0x015B_62EB;
const REFLECTION_CALL_OLD: [u8; 5] = [0xE8, 0x30, 0x40, 0xFE, 0x01];
const REFLECTION_LIGHTING_RVA: usize = 0x0359_A320;

/// The longest Part B waits before the reflection lighting. Part A / A2 always lets it
/// go, at marker `0x47` or when it ends, but only once a worker has taken it. This is
/// for a frame where none does: that frame is recorded in the order of 2.0.x.
const REFLECTION_WAIT_MOST: std::time::Duration = std::time::Duration::from_millis(100);
/// After this many such frames in a row Part B only looks, and waits again once it finds
/// Part A / A2 past the marker.
const REFLECTION_LATE_MOST: u32 = 8;
/// The frames in a row where Part B went on first.
static REFLECTION_LATE: AtomicU32 = AtomicU32::new(0);

/// Replaces `0x15b62eb: call 0x359a320`, which lights the reflection rays. It takes
/// no arguments and the title ignores what it returns.
///
/// The first bind of a global block in a frame runs the block's setter on the binding
/// thread's context. For the reflection block (`0x2f`) that bind belongs to Part A / A2
/// (`0x358f643`, called from `0x15b5723`). Part B's wait at `0x15b6207` keeps that order
/// only with a mirror on screen: `0x15b61f4` jumps past it otherwise. The setter could
/// then run in the middle of Part B's pass and replace the views bound there.
/// Adapted from VODKA 7de8424 (skuzadev; VODKA #5123, reported by Baboi2). The limits of
/// the wait are ours.
extern "system" fn light_at_62eb() -> u64 {
    // SAFETY: the target of the call this replaces, compared byte for byte when hooked.
    let f: extern "system" fn() -> u64 =
        unsafe { std::mem::transmute(LPT_BASE.load(Ordering::Relaxed) + REFLECTION_LIGHTING_RVA) };
    reflection_lighting_in_order(REFLECTION_WAIT_MOST, || f())
}

/// Runs `run`; in Part B, once Part A / A2 is past marker `0x47` or has ended, or after `most`.
#[inline]
fn reflection_lighting_in_order(most: std::time::Duration, run: impl FnOnce() -> u64) -> u64 {
    if TLS_LIGHT_ROLE.with(|c| c.get()) == 2 {
        let waits = REFLECTION_LATE.load(Ordering::Relaxed) < REFLECTION_LATE_MOST;
        if light_wait_past_46_for(Some(if waits { most } else { std::time::Duration::ZERO })) {
            REFLECTION_LATE.store(0, Ordering::Relaxed);
        } else {
            note_reflection_late(most);
        }
    }
    run()
}

#[cold]
fn note_reflection_late(most: std::time::Duration) {
    static ALL: AtomicU64 = AtomicU64::new(0);
    let row = REFLECTION_LATE.fetch_add(1, Ordering::Relaxed) + 1;
    let n = ALL.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || (n >= 64 && n.is_power_of_two()) {
        tracing::warn!(
            "lighting split: Part B lit the reflections first, Part A had not passed marker 0x47 in {} ms (frames so {n}, {row} in a row)",
            most.as_millis(),
        );
    }
}

/// Replaces `0x15b644a: call 0x369a50` (`Marker 0x4e`). In 2-way mode, Part B
/// waits for `PART_A_DONE`; in 3-way mode, Part C syncs at `0x15b63b4` via
/// `SUSPECT_LIGHTING_3WAY_SYNC` (see `parse_3way_sync` for its default).
extern "system" fn light_at_4e(ctx: usize, marker_id: u32) -> u64 {
    let role = TLS_LIGHT_ROLE.with(|c| c.get());
    if role == 2 || role == 3 {
        light_wait_at_4e(role);
    }
    let f: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(LIGHT_MARKER_TARGET.load(Ordering::Relaxed)) };
    f(ctx, marker_id)
}

/// Optional detour on `0x369a50` installed ONLY when `SUSPECT_LIGHTING_PARITY` is
/// enabled, so every recorded draw/dispatch carries its exact lighting marker ID.
extern "system" fn light_parity_marker(ctx: usize, marker_id: u32) -> u64 {
    suspect_core::phase::parity_set_marker(marker_id as u8);
    let orig: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(ORIG_MARKER_369A50.load(Ordering::Acquire)) };
    orig(ctx, marker_id)
}

// In place of a call: its return address moves the title's saved viewport from [rsp + 0x98]
// to [rsp + 0xa0]. The part's own goes there, for the later reloads, and to the setter,
// which returns to the title itself.
std::arch::global_asm!(
    "
    .globl suspect_light_vp
suspect_light_vp:
    push rcx
    sub rsp, 0x20
    call {on_vp}
    add rsp, 0x20
    pop rcx
    test rax, rax
    jz 1f
    mov rcx, rax
    mov [rsp + 0xa0], rax
1:
    jmp qword ptr [rip + {set_vp_target}]
    ",
    on_vp = sym on_light_vp,
    set_vp_target = sym LIGHT_SET_VP_TARGET,
);

unsafe extern "C" {
    fn suspect_light_vp();
    fn suspect_light_at_3f();
    fn suspect_light_at_5120();
    fn suspect_light_at_49();
    fn suspect_light_at_63b4();
    fn suspect_p11_at_58();
    fn suspect_p11_at_6d();
}

// A2 resumes before retail restores all of RDI at 0x15b59ed. B/C resume
// after that instruction and still need this_ptr. R11 is volatile at the call.
macro_rules! light_redirect_rdi {
    () => {
        "
        cmp r11b, 2
        je 8f
        mov dil, r11b
        jmp 9f
    8:
        mov rdi, rbx
    9:
        "
    };
}

std::arch::global_asm!(
    "
    .globl suspect_light_at_3f
suspect_light_at_3f:
    push rcx
    push rdx
    sub rsp, 0x28
    lea rcx, [rsp + 0x20]
    call {on_3f}
    test rax, rax
    jnz 1f
    add rsp, 0x28
    pop rdx
    pop rcx
    mov rax, [rip + {marker_target}]
    jmp rax
1:
    mov r11b, byte ptr [rsp + 0x20]
    add rsp, 0x28
    pop rdx
    pop rcx
    add rsp, 8
    ",
    light_redirect_rdi!(),
    "
    jmp rax

    .globl suspect_light_at_5120
suspect_light_at_5120:
    push rcx
    push rdx
    sub rsp, 0x28
    call {on_5120}
    test rax, rax
    jnz 1f
    add rsp, 0x28
    pop rdx
    pop rcx
    mov rax, [rip + {target_5120}]
    jmp rax
1:
    add rsp, 0x28
    pop rdx
    pop rcx
    add rsp, 8
    jmp rax

    .globl suspect_light_at_49
suspect_light_at_49:
    push rcx
    push rdx
    sub rsp, 0x28
    call {on_49}
    test rax, rax
    jnz 1f
    add rsp, 0x28
    pop rdx
    pop rcx
    mov rax, [rip + {marker_target}]
    jmp rax
1:
    add rsp, 0x28
    pop rdx
    pop rcx
    add rsp, 8
    jmp rax

    .globl suspect_light_at_63b4
suspect_light_at_63b4:
    push rcx
    push rdx
    sub rsp, 0x28
    call {on_63b4}
    test rax, rax
    jnz 1f
    add rsp, 0x28
    pop rdx
    pop rcx
    mov rax, [rip + {target_63b4}]
    jmp rax
1:
    add rsp, 0x28
    pop rdx
    pop rcx
    add rsp, 8
    jmp rax

    .globl suspect_p11_at_58
suspect_p11_at_58:
    push rcx
    push rdx
    sub rsp, 0x28
    mov rcx, rdi
    call {on_p11_58}
    test rax, rax
    jnz 1f
    add rsp, 0x28
    pop rdx
    pop rcx
    mov rax, [rip + {marker_target}]
    jmp rax
1:
    add rsp, 0x28
    pop rdx
    pop rcx
    add rsp, 8
    jmp rax

    .globl suspect_p11_at_6d
suspect_p11_at_6d:
    push rcx
    push rdx
    sub rsp, 0x28
    call {on_p11_6d}
    test rax, rax
    jnz 1f
    add rsp, 0x28
    pop rdx
    pop rcx
    mov rax, [rip + {marker_target}]
    jmp rax
1:
    add rsp, 0x28
    pop rdx
    pop rcx
    add rsp, 8
    jmp rax
    ",
    on_3f = sym on_light_at_3f,
    on_5120 = sym on_light_at_5120,
    on_49 = sym on_light_at_49,
    on_63b4 = sym on_light_at_63b4,
    on_p11_58 = sym on_p11_at_58,
    on_p11_6d = sym on_p11_at_6d,
    marker_target = sym LIGHT_MARKER_TARGET,
    target_5120 = sym LIGHT_5120_TARGET,
    target_63b4 = sym LIGHT_63B4_TARGET,
);

/// RAII safety net for a lighting-split task inside `lpt_exec_task`: guarantees that
/// whether Part A/A1/A2 or Part B exits normally, early-returns before its hook site,
/// or unwinds, all downstream waiters are unblocked and TLS role state is reset.
struct LightingExitGuard {
    light_kind: u8,
    is_4way: bool,
    parity_phase_1: bool,
    /// The part's bit in `LIGHT_IN_FLIGHT`; 0 for a phase that is not split.
    part: u32,
}

impl Drop for LightingExitGuard {
    fn drop(&mut self) {
        if self.light_kind == 1 {
            // Here Part A1 of a 4-way frame ends for Part C, its epilogue behind it. In a
            // 3-way frame only a Part A that returned before `0x15b5120` has yet to say so.
            light_signal_part_a1_done();
            if !self.is_4way {
                light_signal_part_a_done();
            }
        } else if self.light_kind == 5 {
            light_signal_part_a_done();
        } else if self.light_kind == 2 {
            light_signal_part_b_done();
        }
        TLS_LIGHT_ROLE.with(|c| c.set(0));
        TLS_LIGHT_TIER.with(|c| c.set(0));
        if self.parity_phase_1 {
            suspect_core::phase::parity_set_role(0, 0);
        }
        if self.part != 0 {
            // Last, after every signal of the part: the next frame may now write the static
            // phases, the viewports and the sync state again.
            release_split_part(&LIGHT_IN_FLIGHT, self.part);
        }
    }
}

/// What a worker is about to run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ExecKind {
    /// 0 = other, 1 = Part A / A1, 2 = Part B, 3 = Part C, 4 = lighting whole, 5 = Part A2 (4-way)
    light: u8,
    /// 0 = other, 1 = P11 Part A, 2 = P11 Part B, 3 = P11 whole
    p11: u8,
    rt_bvh: bool,
}

/// Tells the parts we put in by their address, and Part A of either split only by being the
/// very phase the split goes with, taken here. Any other phase with the same function is
/// recorded whole: it neither leaves its second half to parts that are not its own nor lets
/// the parts of another go.
fn classify_exec_phase(phase: usize, fn_rva: usize, pid: u32) -> ExecKind {
    let mut kind = ExecKind::default();
    if phase == PART_A2_PHASE.addr() {
        kind.light = 5;
    } else if phase == PART_B_PHASE.addr() {
        kind.light = 2;
    } else if phase == PART_C_PHASE.addr() {
        kind.light = 3;
    } else if phase == P11_B_PHASE.addr() {
        kind.p11 = 2;
    } else if fn_rva == 0x015B_4AA0 {
        kind.light = if take_split_source(&LIGHT_SRC_PHASE, phase) { 1 } else { 4 };
    } else if fn_rva == 0x0125_8AD0 {
        kind.p11 = if take_split_source(&P11_SRC_PHASE, phase) { 1 } else { 3 };
    } else if pid == 0x4E && fn_rva == 0x0093_CD10 {
        kind.rt_bvh = true;
    }
    kind
}

/// The bit of a split part in `LIGHT_IN_FLIGHT` and in `P11_IN_FLIGHT`, 0 where it is none.
fn split_part_bits(kind: ExecKind) -> (u32, u32) {
    let light = match kind.light {
        1 => LIGHT_PART_A,
        2 => LIGHT_PART_B,
        3 => LIGHT_PART_C,
        5 => LIGHT_PART_A2,
        _ => 0,
    };
    let p11 = match kind.p11 {
        1 => P11_PART_A,
        2 => P11_PART_B,
        _ => 0,
    };
    (light, p11)
}

/// Replaces `0x43c430f: call 0x43c4370` in the subrender worker loop so the
/// critical-path lighting phase (`Part A1/A2/B/C`) defers the ~3 ms
/// once-per-frame `heap_buffers` sweep, runs at `TIME_CRITICAL`, tracks split
/// roles / parity / profiling cleanly, and feeds the live dynamic EMA LPT table.
extern "system" fn lpt_exec_task(task: usize, gctx: usize, async_ctx: usize) -> u64 {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadPriority, SetThreadPriority};
    const THREAD_PRIORITY_ERROR_RETURN: i32 = i32::MAX;
    let base = LPT_BASE.load(Ordering::Relaxed);
    let mut kind = ExecKind::default();
    let mut ema_slot: Option<usize> = None;
    if task != 0 && base != 0 {
        // SAFETY: `task` is a live record in `[0x9c3be60..]`; `[task]` is the phase object.
        unsafe {
            let phase = (task as *const usize).read();
            if phase != 0 {
                let fn_ptr = ((phase + 0x08) as *const usize).read();
                let pid = ((phase + 0x1C) as *const u32).read();
                kind = classify_exec_phase(phase, fn_ptr.wrapping_sub(base), pid);
                ema_slot = Some(match kind {
                    // Taken just now: the weight's place is no longer told by the phase.
                    ExecKind { light: 1, .. } => EMA_LIGHT_A,
                    ExecKind { p11: 1, .. } => EMA_P11_A,
                    _ => lpt_ema_slot(phase, base, fn_ptr, pid),
                });
            }
        }
    }
    let ExecKind { light: light_kind, p11: p11_kind, rt_bvh: is_rt_bvh } = kind;
    let (light_part, p11_part) = split_part_bits(kind);
    let tier = if light_part != 0 {
        LIGHT_QUEUED.fetch_and(!light_part, Ordering::AcqRel);
        LIGHT_TIER.load(Ordering::Acquire)
    } else {
        0
    };
    let is_lighting = light_kind != 0;
    let rt_boost = is_rt_bvh && rt_phase_boost_enabled();
    let is_4way = tier == 4;
    let prev_prio = if is_lighting || rt_boost {
        suspect_hle::set_defer_heap_pass(true);
        if rt_boost || (lighting_boost_enabled() && light_kind != 3) {
            // SAFETY: Win32 pseudo-handle for current thread.
            unsafe {
                let h = GetCurrentThread();
                let old = GetThreadPriority(h);
                let target = boost_priority();
                if old != THREAD_PRIORITY_ERROR_RETURN && old < target {
                    SetThreadPriority(h, target);
                    Some(old)
                } else {
                    None
                }
            }
        } else {
            None
        }
    } else {
        None
    };

    let lighting_guard = if is_lighting {
        let tls_role = match light_kind {
            1 => 1,
            2 => 2,
            3 => 3,
            5 => 4,
            _ => 0,
        };
        TLS_LIGHT_ROLE.with(|c| c.set(tls_role));
        TLS_LIGHT_TIER.with(|c| c.set(tier));
        TLS_LIGHT_BLOCKED_US.with(|wait| wait.set(0));
        TLS_LIGHT_EPOCH.with(|c| c.set(SPLIT_EPOCH.load(Ordering::Acquire)));
        let parity_phase_1 = parity_phase_id() == 1;
        if parity_phase_1 {
            let (parity_role, parity_start_marker) = if is_4way {
                match light_kind {
                    5 => (2, 0x46),
                    2 => (3, 0x49),
                    3 => (4, 0x49),
                    _ => (1, 0x3e),
                }
            } else {
                match light_kind {
                    2 => (2, 0x49),
                    3 => (3, 0x49),
                    _ => (1, 0x3e),
                }
            };
            suspect_core::phase::parity_set_role(parity_role, parity_start_marker);
        }
        Some(LightingExitGuard { light_kind, is_4way, parity_phase_1, part: light_part })
    } else {
        None
    };
    if !is_lighting && p11_kind != 0 {
        if p11_kind == 1 {
            // `subrender_exec_task` runs right after `0x43c42f1` cleared `dep_sem`.
            p11_signal_ready();
        } else if p11_kind == 2 {
            p11_wait_ready();
        }
        let p11_role = if p11_kind == 1 || p11_kind == 2 { p11_kind } else { 0 };
        TLS_P11_ROLE.with(|c| c.set(p11_role));
        if parity_phase_id() == 11 {
            let (pr, pm) = if p11_kind == 2 { (2, 0x6d) } else { (1, 0x58) };
            suspect_core::phase::parity_set_role(pr, pm);
        }
    }

    let track_ema = ema_slot.is_some() && matches!(lpt_mode(), LptMode::Dynamic | LptMode::All);
    let t0 = if track_ema || (is_lighting && lighting_prof_enabled()) {
        light_prof_now_us()
    } else {
        0
    };

    let phase_log = suspect_core::phase::enabled();
    if phase_log {
        use suspect_core::phase::SubrenderRole;
        let role = match (light_kind, p11_kind) {
            (1, _) if is_4way => SubrenderRole::A1,
            (1, _) => SubrenderRole::A,
            (5, _) => SubrenderRole::A2,
            (2, _) => SubrenderRole::B,
            (3, _) => SubrenderRole::C,
            (_, 1) => SubrenderRole::P11A,
            (_, 2) => SubrenderRole::P11B,
            _ => SubrenderRole::None,
        };
        suspect_core::phase::set_subrender_role(role);
    }
    // SAFETY: `base + 0x43c4370` is `subrender_exec_task`.
    let exec: extern "system" fn(usize, usize, usize) -> u64 = unsafe { std::mem::transmute(base + 0x43C_4370) };
    let res = {
        // The scope in which `waits` skips the task's `Sleep(0)`.
        let _task = SKIP_YIELD_ARMED.load(Ordering::Relaxed).then(suspect_hle::modules::waits::RecordingTask::enter);
        exec(task, gctx, async_ctx)
    };
    // Unblock waiters and clear TLS immediately upon return (also runs on unwind).
    drop(lighting_guard);

    let dt = if t0 != 0 { light_prof_now_us().saturating_sub(t0) } else { 0 };
    if phase_log {
        suspect_core::phase::set_subrender_role(suspect_core::phase::SubrenderRole::None);
    }
    if track_ema {
        if let Some(slot) = ema_slot {
            let elapsed = if light_part != 0 {
                part_work_us(dt, TLS_LIGHT_BLOCKED_US.with(std::cell::Cell::get))
            } else {
                dt
            };
            lpt_ema_update(slot, elapsed.min(u64::from(u32::MAX)) as u32);
        }
    }

    if is_lighting {
        if lighting_prof_enabled() && dt >= 1000 {
            if light_kind == 5 {
                LIGHT_PROF_A2_US.fetch_add(dt, Ordering::Relaxed);
            } else if light_kind == 2 {
                LIGHT_PROF_B_US.fetch_add(dt, Ordering::Relaxed);
            } else if light_kind == 3 {
                LIGHT_PROF_C_US.fetch_add(dt, Ordering::Relaxed);
            } else {
                LIGHT_PROF_A_US.fetch_add(dt, Ordering::Relaxed);
                let fr = LIGHT_PROF_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
                if fr % 120 == 0 {
                    let a_ms = LIGHT_PROF_A_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let a2_ms = LIGHT_PROF_A2_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let b_ms = LIGHT_PROF_B_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let c_ms = LIGHT_PROF_C_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let wb_ms = LIGHT_PROF_B_WAIT_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let wc_ms = LIGHT_PROF_C_WAIT_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    tracing::info!(
                        "LIGHTING_SPLIT_PROF (120fr): partA1={a_ms:.2}ms partA2={a2_ms:.2}ms partB={b_ms:.2}ms(wait={wb_ms:.2}ms) partC={c_ms:.2}ms(wait4e={wc_ms:.2}ms)"
                    );
                }
            }
        }

        if let Some(old) = prev_prio {
            // SAFETY: restore original subrender worker priority.
            unsafe {
                SetThreadPriority(GetCurrentThread(), old);
            }
        }
        suspect_hle::set_defer_heap_pass(false);
    } else if rt_boost {
        if let Some(old) = prev_prio {
            // SAFETY: restore original subrender worker priority.
            unsafe {
                SetThreadPriority(GetCurrentThread(), old);
            }
        }
        suspect_hle::set_defer_heap_pass(false);
    } else if p11_kind != 0 {
        if p11_kind == 1 {
            p11_signal_ready();
        }
        TLS_P11_ROLE.with(|c| c.set(0));
        if p11_part != 0 {
            release_split_part(&P11_IN_FLIGHT, p11_part);
        }
        if parity_phase_id() == 11 {
            suspect_core::phase::parity_set_role(0, 0);
        }
        if lighting_prof_enabled() && dt >= 500 {
            if p11_kind == 2 {
                P11_PROF_B_US.fetch_add(dt, Ordering::Relaxed);
            } else {
                P11_PROF_A_US.fetch_add(dt, Ordering::Relaxed);
                let fr = P11_PROF_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
                if fr % 120 == 0 {
                    let a_ms = P11_PROF_A_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let b_ms = P11_PROF_B_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    tracing::info!("P11_SPLIT_PROF (120fr): p11A={a_ms:.2}ms p11B={b_ms:.2}ms");
                }
            }
        }
    }
    if TLS_DYN_HOISTED.with(|c| c.replace(false)) {
        release_credit(&ACTIVE_DYN_HOISTED);
    }
    res
}

/// Bytes of the title a hook relies on.
#[derive(Clone, Copy)]
struct ByteCheck {
    name: &'static str,
    rva: usize,
    expected: &'static [u8],
}

/// # Safety
/// Every checked range is readable mapped memory at `base + rva`.
unsafe fn verify_byte_checks(base: usize, checks: &[ByteCheck]) -> Result<(), String> {
    for check in checks {
        let at = base + check.rva;
        // SAFETY: the caller's promise.
        let live = unsafe { std::slice::from_raw_parts(at as *const u8, check.expected.len()) };
        // The loader rewrites TLS loads and may change what follows them:
        // compare the image's own bytes.
        let actual = suspect_loader::title_code_before_tls(at, live);
        if actual != check.expected {
            return Err(format!("{} at title+{:#x}: {actual:02x?}, expected {:02x?}", check.name, check.rva, check.expected));
        }
    }
    Ok(())
}

/// A direct call of the title (`E8 rel32`) that a hook takes the place of.
#[derive(Clone, Copy)]
struct CallSitePatch {
    name: &'static str,
    rva: usize,
    expected: [u8; 5],
}

// The lighting split's sites, all in the lighting phase `0x15b4ab0` but the mirror's.
const SITE_LIGHT_VP: CallSitePatch = CallSitePatch { name: "viewport", rva: 0x015B_4B3A, expected: [0xE8, 0xA1, 0xF3, 0xA4, 0x03] };
const SITE_LIGHT_3F: CallSitePatch = CallSitePatch { name: "marker 0x3f", rva: 0x015B_4B71, expected: [0xE8, 0xDA, 0x4E, 0xDB, 0xFE] };
const SITE_LIGHT_5120: CallSitePatch = CallSitePatch { name: "end of Part A1", rva: 0x015B_5120, expected: [0xE8, 0x4B, 0x7A, 0xB1, 0x03] };
const SITE_LIGHT_47: CallSitePatch = CallSitePatch { name: "marker 0x47", rva: 0x015B_58AE, expected: [0xE8, 0x9D, 0x41, 0xDB, 0xFE] };
const SITE_LIGHT_48: CallSitePatch = CallSitePatch { name: "marker 0x48", rva: 0x015B_5C14, expected: [0xE8, 0x37, 0x3E, 0xDB, 0xFE] };
const SITE_LIGHT_49: CallSitePatch = CallSitePatch { name: "marker 0x49", rva: 0x015B_5C66, expected: [0xE8, 0xE5, 0x3D, 0xDB, 0xFE] };
const SITE_LIGHT_49B: CallSitePatch = CallSitePatch { name: "mirror pass 49b", rva: 0x015B_6207, expected: [0xE8, 0x04, 0x23, 0xCE, 0x01] };
const SITE_LIGHT_63B4: CallSitePatch = CallSitePatch { name: "start of Part C", rva: 0x015B_63B4, expected: [0xE8, 0x27, 0xBF, 0xD1, 0x03] };
const SITE_LIGHT_4E: CallSitePatch = CallSitePatch { name: "marker 0x4e", rva: 0x015B_644A, expected: [0xE8, 0x01, 0x36, 0xDB, 0xFE] };
const SITE_MIRROR_WEIGHTS: CallSitePatch =
    CallSitePatch { name: "mirror constants", rva: 0x025E_852E, expected: [0xE8, 0x2D, 0x4F, 0x85, 0x02] };

/// What the parts' own viewports rely on besides the call: where the prologue takes the
/// viewport from and keeps it (`suspect_light_vp` writes that slot), where the parts enter,
/// and where they leave.
const LIGHT_CHECKS: [ByteCheck; 3] = [
    // lea rcx, [rbx + 0x780]; mov [rsp + 0x98], rcx, right before `SITE_LIGHT_VP`.
    ByteCheck {
        name: "lighting viewport and its slot",
        rva: 0x015B_4B2B,
        expected: &[0x48, 0x8D, 0x8B, 0x80, 0x07, 0x00, 0x00, 0x48, 0x89, 0x8C, 0x24, 0x98, 0x00, 0x00, 0x00],
    },
    ByteCheck { name: "lighting body", rva: 0x015B_4AB0, expected: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54] },
    ByteCheck {
        name: "lighting epilogue",
        rva: 0x015B_6D84,
        expected: &[0xE8, 0xF7, 0x65, 0xA7, 0x00, 0xE8, 0xD2, 0xD3, 0xA4, 0x03],
    },
];

/// The upload of a context's constants and the word to the context that follows it, whole.
const MIRROR_UPLOAD: ByteCheck = ByteCheck {
    name: "constants upload",
    rva: 0x04E3_D460,
    expected: &[0x48, 0x81, 0xC1, 0x80, 0x27, 0x01, 0x00, 0xE9, 0x54, 0xA4, 0x1F, 0xFB],
};
const MIRROR_NOTIFY: ByteCheck = ByteCheck {
    name: "constants notify",
    rva: 0x04DA_8E20,
    expected: &[0x0F, 0xB7, 0xD2, 0x41, 0xB1, 0x01, 0xC1, 0xEA, 0x02, 0xE9, 0xE2, 0xDC, 0x25, 0xFB],
};
const MIRROR_CHECKS: [ByteCheck; 4] = [
    MIRROR_UPLOAD,
    MIRROR_NOTIFY,
    // The title sends 48 bytes of its stack, tells the context and clears the slot's flag.
    ByteCheck {
        name: "mirror constants' arguments",
        rva: 0x025E_851B,
        expected: &[
            0x4C, 0x8D, 0x44, 0x24, 0x20, 0x41, 0xB9, 0x30, 0x00, 0x00, 0x00, 0x89, 0xF2, 0xC1, 0xEB, 0x02, 0x48, 0x89, 0xF9,
        ],
    },
    ByteCheck {
        name: "mirror constants' notify and clear",
        rva: 0x025E_8533,
        expected: &[
            0x48, 0x89, 0xF9, 0x89, 0xF2, 0x49, 0x89, 0xC0, 0xE8, 0xE0, 0x08, 0x7C, 0x02, 0x66, 0xC7, 0x84, 0x5F, 0xC0, 0x70,
            0x00, 0x00, 0x00, 0x00,
        ],
    },
];

/// Places all of `sites` or none: every call is compared before the first is written, and if
/// one cannot be placed then, those before it get the title's call back. One that cannot be
/// put back stays and lets everything through, for no part of a split that is not installed
/// ever runs.
///
/// # Safety
/// `base` is the mapped image the sites are of and no title thread runs yet. Each hook has the
/// signature of the function its call names, or is a stub made for that call.
unsafe fn install_sites(base: usize, sites: &[(CallSitePatch, usize)]) -> Result<(), String> {
    for (site, _) in sites {
        // SAFETY: five bytes of the title's mapped code, by contract.
        let actual = unsafe { std::ptr::read_unaligned((base + site.rva) as *const [u8; 5]) };
        if actual != site.expected || actual[0] != 0xE8 {
            return Err(format!("{} at title+{:#x}: {actual:02x?}, expected {:02x?}", site.name, site.rva, site.expected));
        }
    }
    for (n, (site, hook)) in sites.iter().enumerate() {
        // SAFETY: as this function's contract; compared above.
        let Err(e) = (unsafe { suspect_loader::call_site(base + site.rva, &site.expected, *hook) }) else { continue };
        for (placed, _) in sites[..n].iter().rev() {
            let at = base + placed.rva;
            // SAFETY: the five bytes written above.
            let undone = unsafe {
                let now = std::ptr::read_unaligned(at as *const [u8; 5]);
                suspect_loader::patch(at, &now, &placed.expected)
            };
            if let Err(undo) = undone {
                tracing::error!("subrender: {} at title+{:#x} could not be put back: {undo}", placed.name, placed.rva);
            }
        }
        return Err(format!("{} at title+{:#x}: {e}", site.name, site.rva));
    }
    Ok(())
}

/// Places what every split of the lighting needs. The parts' own viewports come first and
/// belong to the group: without them the parts would write each other's matrices, so there is
/// no split either.
///
/// # Safety
/// As [`install_sites`].
unsafe fn install_lighting_split(base: usize) -> Result<(), String> {
    // SAFETY: as this function's contract.
    unsafe {
        verify_byte_checks(base, &LIGHT_CHECKS)?;
        install_sites(
            base,
            &[
                (SITE_LIGHT_VP, suspect_light_vp as *const () as usize),
                (SITE_LIGHT_3F, suspect_light_at_3f as *const () as usize),
                (SITE_LIGHT_47, light_at_47 as *const () as usize),
                (SITE_LIGHT_49, suspect_light_at_49 as *const () as usize),
                (SITE_LIGHT_49B, light_at_49b as *const () as usize),
                (SITE_LIGHT_4E, light_at_4e as *const () as usize),
            ],
        )
    }
}

// The recording task's `Sleep(0)` (`SUSPECT_SUBRENDER_SKIP_YIELD`). A phase
// function (`0x986af0`) begins with `call 0x11fa20(1)`, which stores the
// index in the thread's TLS block, claims byte 1 of a flag table with
// `lock cmpxchg` and, when it took the flag, tail-jumps to `0x4fb0e90`:
// `xor ecx, ecx; jmp [Sleep]`. The worker that takes the flag so gives up
// its time slice in the middle of a recording task, while the render thread
// waits for that task. With the switch that one `Sleep(0)` returns at once
// (`suspect_hle::modules::waits`): it is known by its return address and
// honoured only inside `lpt_exec_task`. The TLS store, the claim and the
// phase run as the title wrote them. From VODKA d16acab (skuzadev).

/// Where that `Sleep(0)` returns: the instruction after
/// `0x986afe: call 0x11fa20`, reached through two tail jumps.
const TASK_YIELD_RETURN: usize = 0x0098_6B03;
const TASK_YIELD_CHECKS: [ByteCheck; 3] = [
    // push rsi; push rdi; sub rsp, 0x28; mov rsi, rcx; mov ecx, 1;
    // call 0x11fa20; mov edx, [rsi + 8]; mov rcx, rsi; mov r8b, 1
    ByteCheck {
        name: "task yield caller",
        rva: 0x0098_6AF0,
        expected: &[
            0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0xB9, 0x01, 0x00, 0x00, 0x00,
            0xE8, 0x1D, 0x8F, 0x79, 0xFF, 0x8B, 0x56, 0x08, 0x48, 0x89, 0xF1, 0x41, 0xB0, 0x01,
        ],
    },
    // `0x11fa20` after its TLS array load (9 bytes, which the loader rewrites):
    // lea rdx, [rip + 0x987a6ec]; mov r8b, 1; mov rax, [rax];
    // mov [rax + 0xff0], ecx; mov ecx, ecx; xor eax, eax;
    // lock cmpxchg [rcx + rdx], r8b; je 0x4fb0e90; ret
    ByteCheck {
        name: "task yield flag claim",
        rva: 0x0011_FA29,
        expected: &[
            0x48, 0x8D, 0x15, 0xEC, 0xA6, 0x87, 0x09, 0x41, 0xB0, 0x01, 0x48, 0x8B, 0x00, 0x89, 0x88, 0xF0, 0x0F, 0x00,
            0x00, 0x89, 0xC9, 0x31, 0xC0, 0xF0, 0x44, 0x0F, 0xB0, 0x04, 0x11, 0x0F, 0x84, 0x44, 0x14, 0xE9, 0x04, 0xC3,
        ],
    },
    // xor ecx, ecx; jmp [rip + 0x17e2cff]: the import slot of `Sleep` (`0x6793b98`).
    ByteCheck {
        name: "task yield sleep",
        rva: 0x04FB_0E90,
        expected: &[0x31, 0xC9, 0x48, 0xFF, 0x25, 0xFF, 0x2C, 0x7E, 0x01],
    },
];

/// The checks passed and `waits` has the place: `lpt_exec_task` marks its scope.
static SKIP_YIELD_ARMED: AtomicBool = AtomicBool::new(false);

/// `SUSPECT_SUBRENDER_SKIP_YIELD` (off unless `1`/`on`/`true`/`yes`): the
/// `Sleep(0)` at [`TASK_YIELD_RETURN`] returns at once inside a recording task.
fn skip_yield_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_split_opt_in(std::env::var("SUSPECT_SUBRENDER_SKIP_YIELD").ok().as_deref()))
}

/// Arms the skipped yield. The exec wrapper marks the task's scope, so
/// without it (`exec_ok`) nothing is armed.
///
/// # Safety
/// `base` is the mapped image of the title whose hash the table is for, and
/// no title thread runs yet.
unsafe fn arm_skip_yield(base: usize, exec_ok: bool) {
    if !skip_yield_enabled() {
        return;
    }
    if !exec_ok {
        tracing::warn!("subrender yield skip: exec hook missing, the title's Sleep(0) stays");
        return;
    }
    // SAFETY: the ranges lie in the title's mapped code (the caller's promise).
    match unsafe { verify_byte_checks(base, &TASK_YIELD_CHECKS) } {
        Ok(()) => {
            suspect_hle::modules::waits::skip_task_yield_at(TASK_YIELD_RETURN);
            SKIP_YIELD_ARMED.store(true, Ordering::Release);
            tracing::info!(
                "subrender yield skip: Sleep(0) at title+{TASK_YIELD_RETURN:#x} returns at once inside recording tasks (SUSPECT_SUBRENDER_SKIP_YIELD)"
            );
        }
        Err(e) => tracing::warn!("subrender yield skip: not armed, the title's Sleep(0) stays: {e}"),
    }
}

fn install_lpt_scheduler(s: &Subrender, base: usize, threads: usize) {
    if s.run_phases != 0x43C_38A0 {
        return;
    }
    LPT_THREADS.store(threads as u32, Ordering::Relaxed);
    suspect_core::phase::parity_init();
    LPT_BASE.store(base, Ordering::Release);
    let tls_index = suspect_loader::title_tls_index();
    if let Some(tls_idx) = tls_index {
        TITLE_TLS_INDEX.store(tls_idx as usize, Ordering::Release);
    }
    LIGHT_MARKER_TARGET.store(base + 0x0036_9A50, Ordering::Release);
    LIGHT_5120_TARGET.store(base + 0x050C_CB70, Ordering::Release);
    LIGHT_63B4_TARGET.store(base + 0x052D_22E0, Ordering::Release);
    LIGHT_SET_VP_TARGET.store(base + 0x0500_3EE0, Ordering::Release);

    const WAKE_OLD: [u8; 5] = [0xE8, 0xB1, 0x18, 0xC4, 0xFB];
    const LOCK_OLD: [u8; 5] = [0xE8, 0xFA, 0x7A, 0xAD, 0x00];
    const POP_LOCK_OLD: [u8; 5] = [0xE8, 0x8F, 0x73, 0xAD, 0x00];
    const EXEC_OLD: [u8; 5] = [0xE8, 0x5C, 0x00, 0x00, 0x00];
    // SAFETY: exact 5-byte `call rel32` sites verified in `run_phases` (`0x43c38a0`)
    // and worker loop (`0x43c4140`) before any title thread runs.
    unsafe {
        if let Err(e) = suspect_loader::call_site(base + 0x43C_3B41, &LOCK_OLD, lpt_lock_and_wake as *const () as usize) {
            tracing::warn!("subrender LPT: lock hook not placed: {e}");
            return;
        }
        if let Err(e) = suspect_loader::call_site(base + 0x43C_407A, &WAKE_OLD, lpt_defer_wake as *const () as usize) {
            tracing::warn!("subrender LPT: wake hook not placed: {e}");
            return;
        }
        if unlock_wake_enabled() {
            const UNLOCK_OLD: [u8; 5] = [0xE8, 0x95, 0x7A, 0xAD, 0x00];
            const UNLOCK_FULL_OLD: [u8; 5] = [0xE8, 0x23, 0x7A, 0xAD, 0x00];
            let unlock = suspect_loader::call_site(base + 0x43C_3B96, &UNLOCK_OLD, lpt_unlock_and_wake as *const () as usize);
            let unlock_full = suspect_loader::call_site(base + 0x43C_3C08, &UNLOCK_FULL_OLD, lpt_unlock_and_wake as *const () as usize);
            let ready = unlock.is_ok() && unlock_full.is_ok();
            UNLOCK_WAKE_READY.store(ready, Ordering::Release);
            if ready {
                tracing::info!("subrender LPT: worker wakes fire after queue_mutex unlock (SUSPECT_SUBRENDER_UNLOCK_WAKE=1)");
            } else {
                tracing::warn!("subrender LPT: unlock hooks not placed ({unlock:?}, {unlock_full:?}); wakes stay under queue_mutex");
            }
        } else {
            tracing::info!("subrender LPT: worker wakes fire under queue_mutex (SUSPECT_SUBRENDER_UNLOCK_WAKE=0)");
        }
        let pop = suspect_loader::call_site(base + 0x43C_42AC, &POP_LOCK_OLD, lpt_worker_lock_and_pick as *const () as usize);
        let exec = suspect_loader::call_site(base + 0x43C_430F, &EXEC_OLD, lpt_exec_task as *const () as usize);
        CREDIT_HOOKS_READY.store(pop.is_ok() && exec.is_ok(), Ordering::Release);
        // Only that hook tells a worker which part it runs, and the parts read the title's TLS
        // block: without either each part would record the whole phase, or fault.
        let parts_ok = exec.is_ok() && tls_index.is_some();
        arm_skip_yield(base, exec.is_ok());
        if let Err(e) = pop {
            tracing::warn!("subrender LPT: worker pop-lock hook not placed: {e}");
        }
        if let Err(e) = exec {
            tracing::warn!("subrender LPT: exec hook not placed: {e}");
        }

        if suspect_core::phase::parity_active() {
            if let Err(e) = suspect_loader::detour_found(
                base + 0x0036_9A50,
                base + 0x0036_9A79,
                light_parity_marker as *const () as usize,
                &ORIG_MARKER_369A50,
            ) {
                tracing::warn!("lighting parity: marker hook not placed: {e}");
            } else {
                tracing::info!("lighting parity: marker hook installed (phase={})", parity_phase_id());
            }
        }

        let need_free_hook = (lighting_split_enabled() || p11_split_enabled()) && RUN_PHASES.load(Ordering::Acquire) != 0;
        let free_ok = if need_free_hook {
            suspect_loader::detour_found(
                base + 0x04EA_5B20,
                base + 0x04EA_5B74,
                safe_free_phase as *const () as usize,
                &ORIG_FREE_PHASE,
            )
        } else {
            Ok(())
        };

        if lighting_split_enabled() && RUN_PHASES.load(Ordering::Acquire) != 0 {
            let placed = match &free_ok {
                _ if !parts_ok => Err("the workers' hook or the title's TLS index is missing".to_string()),
                Err(e) => Err(format!("the phase pool's hook: {e}")),
                Ok(()) => install_lighting_split(base),
            };
            match placed {
                Ok(()) => {
                    SPLIT_INSTALLED.store(true, Ordering::Release);
                    // Not one of the split's own sites: without it the split works as in 2.0.x.
                    if reflection_sync_enabled() {
                        match suspect_loader::call_site(base + REFLECTION_CALL_RVA, &REFLECTION_CALL_OLD, light_at_62eb as *const () as usize) {
                            Ok(()) => tracing::info!("lighting split: Part B waits before the reflection lighting (SUSPECT_LIGHTING_REFLECTION_SYNC)"),
                            Err(e) => tracing::warn!("lighting split: reflection wait not placed: {e}"),
                        }
                    }
                    // Nor is this one: without it Parts B and C work the mirror's constants out.
                    let mirror = verify_byte_checks(base, &MIRROR_CHECKS)
                        .and_then(|()| install_sites(base, &[(SITE_MIRROR_WEIGHTS, light_mirror_weights as *const () as usize)]));
                    if let Err(e) = mirror {
                        tracing::warn!("lighting split: the mirror constants' copy is not placed, they are worked out again: {e}");
                    }
                    let three_way = install_sites(
                        base,
                        &[
                            (SITE_LIGHT_48, light_at_48 as *const () as usize),
                            (SITE_LIGHT_63B4, suspect_light_at_63b4 as *const () as usize),
                        ],
                    );
                    if let Err(e) = three_way {
                        tracing::warn!("lighting split: 3-way hooks failed ({e}); falling back to 2-way");
                    } else {
                        SPLIT_3WAY_INSTALLED.store(true, Ordering::Release);
                        let four_way = install_sites(base, &[(SITE_LIGHT_5120, suspect_light_at_5120 as *const () as usize)]);
                        if let Err(e) = &four_way {
                            tracing::warn!("lighting split: 4-way hook failed ({e}); falling back to 3-way");
                        }
                        SPLIT_4WAY_INSTALLED.store(four_way.is_ok(), Ordering::Release);
                        tracing::info!(
                            "lighting split: installed, a viewport for each part (3-way={} 4-way={} sync={:?}: A1=0x3e..0x15b511b, A2=0x15b5120..0x48, B=0x49..0x4b, C=0x15b63ab..0x53)",
                            lighting_split_3way_enabled(),
                            four_way.is_ok() && lighting_split_4way_enabled(),
                            lighting_3way_sync()
                        );
                    }
                }
                Err(e) => {
                    tracing::warn!("lighting split: off, the lighting is recorded whole: {e}");
                }
            }
        }

        if p11_split_enabled() && !parts_ok {
            tracing::warn!("phase=11 split: off, the workers' hook or the title's TLS index is missing");
        } else if p11_split_enabled() && RUN_PHASES.load(Ordering::Acquire) != 0 {
            const P11_AT_58_OLD: [u8; 5] = [0xE8, 0xE9, 0x0E, 0x11, 0xFF];
            const P11_AT_6D_OLD: [u8; 5] = [0xE8, 0x91, 0x09, 0x11, 0xFF];
            let p1 = suspect_loader::call_site(base + 0x0125_8B62, &P11_AT_58_OLD, suspect_p11_at_58 as *const () as usize);
            let p2 = suspect_loader::call_site(base + 0x0125_90BA, &P11_AT_6D_OLD, suspect_p11_at_6d as *const () as usize);
            match (&free_ok, p1, p2) {
                (Ok(()), Ok(()), Ok(())) => {
                    P11_SPLIT_INSTALLED.store(true, Ordering::Release);
                    tracing::info!("phase=11 split: installed (Part A=0x58..0x6c, Part B=0x6d..0x6f)");
                }
                res => {
                    tracing::warn!("phase=11 split: hook failed, disabled: {res:?}");
                }
            }
        }
    }
    tracing::info!("subrender LPT: installed (mode={:?})", lpt_mode());
}

#[cfg(test)]
std::arch::global_asm!(
    "
    .globl suspect_test_light_redirect_rdi
suspect_test_light_redirect_rdi:
    push rbx
    push rdi
    mov rbx, rcx
    mov rdi, rdx
    mov r11b, r8b
    ",
    light_redirect_rdi!(),
    "
    mov rax, rdi
    pop rdi
    pop rbx
    ret
    ",
);

#[cfg(test)]
#[test]
fn lighting_a2_keeps_the_retail_shadow_predicate_for_aligned_this() {
    unsafe extern "system" {
        fn suspect_test_light_redirect_rdi(this: usize, rdi: usize, redirect_dil: u8) -> usize;
    }

    #[repr(C, align(256))]
    struct LightingState {
        before_count: u64,
        lights: u32,
        pad: [u8; 0x248 - 12],
        shadow_state: u64,
    }

    let incoming_rdi = 0x1234_ff;
    for (shadow_state, lights, expected) in [(1 << 32, 1 << 16, true), (0, 1, false), (1, 0, false)] {
        let lighting = LightingState { before_count: 0, lights, pad: [0; 0x248 - 12], shadow_state };
        let state = (&raw const lighting).cast::<u8>();
        let this = state as usize;
        assert_eq!(this & 0xff, 0);
        let dil = unsafe { lighting_dil_snapshot(&raw const state) }.unwrap();
        assert_eq!(dil, expected);
        let resumed = unsafe { suspect_test_light_redirect_rdi(this, incoming_rdi, u8::from(dil)) };
        assert_eq!(resumed, (incoming_rdi & !0xff) | usize::from(expected));
        let unaligned = this + 1;
        assert_eq!(unsafe { suspect_test_light_redirect_rdi(unaligned, incoming_rdi, 2) }, unaligned);
    }
    assert_eq!(unsafe { lighting_dil_snapshot(&std::ptr::null()) }, None);
}

/// The function of `reset` as it was.
static RESET: AtomicUsize = AtomicUsize::new(0);

/// In place of the function that sets every element of an array to -1: the
/// function, then the same for the added threads' elements.
extern "system" fn reset(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(RESET.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    if let Some(live) = LIVE.get() {
        let i = live.table.reset.1;
        let stride = live.table.tables[i].stride;
        // SAFETY: elements of an array of ours.
        live.added_elements(i, |element, _| unsafe { std::ptr::write_bytes(element as *mut u8, 0xFF, stride) });
    }
    result
}

/// After call `k` of `built`, whose rcx was `first`: the same for each
/// added thread's element, which lies as far behind the build's last as
/// its index says.
fn built(first: usize, k: usize) {
    let Some(live) = LIVE.get() else { return };
    let built = &live.table.built[k];
    let (count, _) = elements(built.by, 0);
    let rel = i32::from_le_bytes([built.call.bytes[1], built.call.bytes[2], built.call.bytes[3], built.call.bytes[4]]);
    let callee = (live.base + built.call.rva + 5).wrapping_add_signed(rel as isize);
    for &row in built.rows {
        let last = first.wrapping_add_signed(row);
        for (k, &index) in live.added.iter().enumerate() {
            let added = match built.into {
                Some(table) => live.homes[table] + element(built.by, k, index) * built.stride,
                None => last + (element(built.by, k, index) - (count - 1)) * built.stride,
            };
            // SAFETY: an element of an array of ours, or of an object the
            // title allocated as long as `grown` says; the function is the
            // one the title's call names, which takes the element only.
            unsafe {
                match built.act {
                    Act::Call => {
                        let call: extern "system" fn(usize) -> usize = std::mem::transmute(callee);
                        call(added);
                    }
                    Act::Copy => std::ptr::copy_nonoverlapping(last as *const u8, added as *mut u8, built.stride),
                }
            }
        }
    }
}

/// The functions that make and that refresh the slots' viewports, as they
/// were.
static VIEWPORTS_CREATE: AtomicUsize = AtomicUsize::new(0);
static VIEWPORTS_REFRESH: AtomicUsize = AtomicUsize::new(0);

/// The added threads' viewports of the table of seven: allocated if the
/// build's last is and they are not, and its bytes.
fn slot_viewports() {
    let Some(live) = LIVE.get() else { return };
    let v = &live.table.slot_viewports;
    let table = live.homes[v.table] as *mut usize;
    // SAFETY: the table of ours, as long as the highest index needs; the
    // title's allocator, on a thread of the title's.
    unsafe {
        let last = table.add(BUILT + 1).read();
        if last == 0 {
            return;
        }
        let allocate: extern "system" fn(usize) -> usize = std::mem::transmute(live.base + v.allocate);
        for &index in live.added {
            // A thread's slot, and the one after it.
            for entry in [index as usize + 1, index as usize + 2] {
                let mut viewport = table.add(entry).read();
                if viewport == 0 {
                    viewport = allocate(v.size);
                    if viewport == 0 {
                        continue;
                    }
                }
                std::ptr::copy_nonoverlapping(last as *const u8, viewport as *mut u8, v.size);
                table.add(entry).write(viewport);
            }
        }
    }
}

extern "system" fn viewports_create(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(VIEWPORTS_CREATE.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    slot_viewports();
    result
}

extern "system" fn viewports_refresh(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(VIEWPORTS_REFRESH.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    slot_viewports();
    result
}

/// The particle manager's three arrays at its end: (offset, bytes, fill).
fn particle_arrays(s: &Subrender) -> ([(usize, usize, u8); 3], usize) {
    let all = *s.added.iter().max().unwrap_or(&0) as usize + 1;
    let mut at = s.particles.size;
    let arrays = s.particles.arrays.map(|(_, stride, fill)| {
        let array = (at, all * stride, fill);
        at += (all * stride).next_multiple_of(8);
        array
    });
    (arrays, at.next_multiple_of(16))
}

/// The particle manager's constructor as it was.
static PARTICLES: AtomicUsize = AtomicUsize::new(0);

/// In place of the particle manager's constructor: the constructor, then
/// the arrays at the object's end filled as it fills the build's.
extern "system" fn particles(this: usize, b: usize, c: usize, d: usize) -> usize {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> usize = unsafe { std::mem::transmute(PARTICLES.load(Ordering::Acquire)) };
    let result = original(this, b, c, d);
    if let Some(live) = LIVE.get() {
        for (at, bytes, fill) in particle_arrays(live.table).0 {
            // SAFETY: the object is allocated as long as these arrays need.
            unsafe { std::ptr::write_bytes((this + at) as *mut u8, fill, bytes) };
        }
    }
    result
}

/// The async queue's length with an event for every slot.
fn async_queue_size(s: &Subrender) -> usize {
    (s.async_queue.events_at + (*s.added.iter().max().unwrap_or(&0) as usize + 2) * 8).next_multiple_of(16)
}

/// In place of the call of the async queue's constructor: the call, then
/// an event for every slot behind the build's six.
extern "system" fn async_queue(this: usize, b: usize, c: usize, d: usize) -> usize {
    let Some(live) = LIVE.get() else { return 0 };
    let q = &live.table.async_queue;
    let rel = i32::from_le_bytes([q.construct.bytes[1], q.construct.bytes[2], q.construct.bytes[3], q.construct.bytes[4]]);
    let target = (live.base + q.construct.rva + 5).wrapping_add_signed(rel as isize);
    // SAFETY: the constructor the title's call names, and its own maker of
    // these events; the object is allocated as long as the events need.
    unsafe {
        let constructor: extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(target);
        let result = constructor(this, b, c, d);
        let create: extern "system" fn() -> usize = std::mem::transmute(live.base + q.event_create);
        for slot in BUILT + 1..(async_queue_size(live.table) - q.events_at) / 8 {
            ((this + q.events_at + slot * 8) as *mut usize).write(create());
        }
        result
    }
}

/// `mov byte [rax + flag], 1` as the title has it, then the index byte:
/// the thread's number (sil) for the build's five, an added one's from
/// `added`, which are consecutive.
fn index_store_stub(s: &Subrender) -> Vec<u8> {
    let mut stub = s.index_store.old.to_vec();
    stub.extend([0x40, 0x80, 0xFE, BUILT as u8, 0x72, 0x04]); // cmp sil, 5; jb +4
    stub.extend([0x40, 0x80, 0xC6, s.added[0] - BUILT as u8]); // add sil, first - 5
    stub.extend([0x40, 0x88, 0xB0]); // mov [rax + index], sil
    stub.extend((s.index_at as u32).to_le_bytes());
    stub.push(0xC3);
    stub
}

/// `movzx r10d, byte [rax + index]` as the title has it, then the
/// thread's number from an added thread's index byte.
fn tag_stub(s: &Subrender) -> Vec<u8> {
    let mut stub = s.tag_index.old.to_vec();
    stub.extend([0x41, 0x80, 0xFA, s.added[0], 0x72, 0x04]); // cmp r10b, first; jb +4
    stub.extend([0x41, 0x83, 0xEA, s.added[0] - BUILT as u8]); // sub r10d, first - 5
    stub.push(0xC3);
    stub
}

fn worker_setting(name: &str, most: usize) -> Option<usize> {
    let text = std::env::var(name).ok()?;
    match text.trim().parse::<usize>() {
        Ok(0) if name == "SUSPECT_SUBRENDER_CAP" => None,
        Ok(n) if (1..=most).contains(&n) => Some(n),
        _ => {
            tracing::warn!("{name}={text} is outside 1..={most}; ignoring it");
            None
        }
    }
}

fn worker_count_for_topology(
    requested: Option<usize>,
    cap: Option<usize>,
    most: usize,
    logical: Option<usize>,
    hybrid: Option<&suspect_core::thread_policy::HybridTopology>,
) -> usize {
    let default = logical.map_or(most, |logical| {
        most.min(suspect_core::thread_policy::recommended_subrender_workers_for_topology(logical, hybrid))
    });
    requested.unwrap_or(default).min(cap.unwrap_or(most))
}

#[cfg(test)]
fn worker_count(requested: Option<usize>, cap: Option<usize>, most: usize, logical: Option<usize>) -> usize {
    worker_count_for_topology(requested, cap, most, logical, None)
}

fn asked(most: usize) -> usize {
    let count = if std::env::var_os("SUSPECT_SUBRENDER_WORKERS").is_some() {
        Some(worker_setting("SUSPECT_SUBRENDER_WORKERS", most).unwrap_or(BUILT))
    } else {
        worker_setting("SUSPECT_RECORDER_WORKERS", most)
    };
    worker_count_for_topology(
        count,
        worker_setting("SUSPECT_SUBRENDER_CAP", most),
        most,
        std::thread::available_parallelism().ok().map(std::num::NonZeroUsize::get),
        suspect_core::thread_policy::hybrid_topology(),
    )
}

/// Change the initial count below five. The guest uses this same word to
/// bound thread creation, hand out work and count participants at the join.
/// Its compiled slot arrays and initializers have capacity for all five.
fn lower_count(site: &suspect_game::subrender::Site, base: usize, count: usize) -> Result<(), suspect_loader::DetourError> {
    let count_at = base + site.rva;
    let Some(immediate) = site.old.len().checked_sub(4) else {
        return Err(suspect_loader::DetourError::OtherCode(count_at));
    };
    if site.old[immediate..] != (BUILT as u32).to_le_bytes() || !(1..BUILT).contains(&count) {
        return Err(suspect_loader::DetourError::OtherCode(count_at));
    }
    let mut bytes = site.old.to_vec();
    bytes[immediate..].copy_from_slice(&(count as u32).to_le_bytes());
    // SAFETY: from recording_threads, before title-main starts.
    unsafe { suspect_loader::patch(count_at, site.old, &bytes) }
}

/// Gives the title in the image at `base` the recording threads
/// [`asked`] says, if it is a build we have the table
/// for. Call before any other hook is placed (a detour's moved
/// instructions would keep an address this aims elsewhere) and before the
/// title runs.
pub fn recording_threads(blake3_hex: &str, base: usize) {
    let active_workers = recording_threads_inner(blake3_hex, base);
    suspect_core::thread_policy::log_startup_cpu_topology(
        suspect_hle::modules::placement::active_placement_mode(),
        active_workers,
    );
}

fn recording_threads_inner(blake3_hex: &str, base: usize) -> usize {
    let Some(s) = suspect_game::hooks::hooks(blake3_hex).and_then(|h| h.subrender) else {
        tracing::warn!("hook: none for this build (recording threads); the title keeps its {BUILT}");
        return BUILT;
    };
    // Eight at most: a recording thread's context takes a bit of a byte.
    let threads = asked((BUILT + s.added.len().min(suspect_loader::MAX_ADDED)).min(8));
    suspect_hle::spin_floor::set_recorders(BUILT as u32, false);
    if threads <= BUILT {
        let actual = if threads == BUILT {
            BUILT
        } else {
            match lower_count(&s.count, base, threads) {
                Ok(()) => threads,
                Err(error) => {
                    tracing::warn!(threads, %error, "recording thread cap could not be installed");
                    BUILT
                }
            }
        };
        suspect_hle::spin_floor::set_recorders(actual as u32, track_native_phases(base, s));
        install_lpt_scheduler(s, base, actual);
        tracing::info!(threads = actual, "recording thread count");
        return actual;
    }
    let added = &s.added[..threads - BUILT];
    let Some(tls) = suspect_loader::title_tls_index() else {
        tracing::warn!("recording threads: the title's TLS index is not known; the title keeps its {BUILT}");
        return BUILT;
    };
    let highest = *s.added.iter().max().unwrap_or(&0);

    // 1. The arrays.
    let moved: Vec<suspect_loader::Moved> = s
        .tables
        .iter()
        .map(|t| suspect_loader::Moved { rva: t.rva as u32, len: t.len as u32, room: room(t, highest) as u32, sites: t.sites, extra: t.extra, fields: t.fields })
        .collect();
    // SAFETY: the table is for this exact image (its hash), mapped at
    // `base`; no title code has run and no hook is placed.
    let homes = match unsafe { suspect_loader::move_data(base, &moved) } {
        Ok(homes) => homes,
        Err(e) => {
            tracing::warn!("recording threads: the title's arrays not moved: {e}; the title keeps its {BUILT}");
            return BUILT;
        }
    };
    let sites: u32 = s.tables.iter().map(|t| t.sites).sum();
    tracing::debug!("hook: recording threads: {} arrays moved, {sites} instructions aimed at them", s.tables.len());
    let live = LIVE.get_or_init(|| Live { table: s, base, homes, added });
    for (i, t) in s.tables.iter().enumerate() {
        if t.fill == Fill::Ones {
            // SAFETY: elements of an array of ours.
            live.added_elements(i, |element, _| unsafe { std::ptr::write_bytes(element as *mut u8, 0xFF, t.stride) });
        }
    }

    match place(s, base, tls, threads) {
        Ok(replayed) => {
            suspect_hle::spin_floor::set_recorders(threads as u32, true);
            install_lpt_scheduler(s, base, threads);
            tracing::info!(
                "recording threads: {threads} (index bytes {added:?} for the added ones), {replayed} setters reach each; async compute off"
            );
            threads
        }
        Err(e) => {
            let tracked = RUN_PHASES.load(Ordering::Acquire) != 0 || track_native_phases(base, s);
            suspect_hle::spin_floor::set_recorders(BUILT as u32, tracked);
            tracing::warn!("recording threads: {e}; the title keeps its {BUILT}");
            BUILT
        }
    }
}

/// Steps 3 to 5, the count last: with any of them missing the title keeps
/// its five threads.
fn place(s: &'static Subrender, base: usize, tls: u32, threads: usize) -> Result<usize, String> {
    // SAFETY (every call below): the table is for this exact image (its
    // hash), mapped at `base`; each patch compares the bytes it replaces,
    // each detour decodes the function it is placed in, and no title code
    // runs yet.
    let patch = |what: &str, rva: usize, old: &[u8], new: &[u8]| unsafe {
        suspect_loader::patch(base + rva, old, new).map_err(|e| format!("{what} at title+{rva:#x} not patched: {e}"))
    };
    let ends = |starts: &[usize]| -> Result<Vec<(usize, usize)>, String> {
        let rvas: Vec<u32> = starts.iter().map(|&f| f as u32).collect();
        unsafe { suspect_loader::function_ends(base, &rvas) }
            .iter()
            .zip(starts)
            .map(|(end, &start)| end.map(|end| (base + start, base + end as usize)).ok_or(format!("title+{start:#x} is no function of the image")))
            .collect()
    };
    let detour = |what: &str, rva: usize, hook: usize, original: &AtomicUsize| -> Result<(), String> {
        let (start, end) = ends(&[rva])?[0];
        unsafe { suspect_loader::detour_found(start, end, hook, original) }.map_err(|e| format!("{what} at title+{rva:#x} not placed: {e}"))
    };
    let with_last = |site: &suspect_game::subrender::Site, last: &[u8]| -> Vec<u8> {
        let mut new = site.old.to_vec();
        let at = new.len() - last.len();
        new[at..].copy_from_slice(last);
        new
    };

    // 3. The setters.
    suspect_loader::replay_bytes(tls, s.flag_at, s.index_at);
    let dirty = LIVE.get().map_or(0, |live| live.homes[s.dirty_words]);
    suspect_loader::replay_dirty(std::array::from_fn(|row| dirty + s.tables[s.dirty_words].rows[row]));
    let starts: Vec<usize> = s.replay.iter().map(|&(start, _)| start).collect();
    let functions: Vec<(usize, usize, u32)> = ends(&starts)?.iter().zip(s.replay).map(|(&(start, end), &(_, dirty))| (start, end, dirty)).collect();
    let failed = unsafe { suspect_loader::replay_install(&functions) };
    if let Some((at, e)) = failed.first() {
        return Err(format!("{} of {} setters not detoured, the first at {at:#x}: {e}", failed.len(), s.replay.len()));
    }

    // 5. Arrays inside objects, and elements the title constructs.
    let p = &s.particles;
    let (arrays, size) = particle_arrays(s);
    patch("the particle manager's size", p.alloc.rva, p.alloc.old, &with_last(&p.alloc, &(size as u32).to_le_bytes()))?;
    patch("the particle manager's size", p.free.rva, p.free.old, &with_last(&p.free, &(size as u32).to_le_bytes()))?;
    detour("the particle manager's constructor", p.constructor, particles as *const () as usize, &PARTICLES)?;
    for &(rva, array) in p.uses {
        patch("a particle array's offset", rva, &(p.arrays[array].0 as u32).to_le_bytes(), &(arrays[array].0 as u32).to_le_bytes())?;
    }
    let q = &s.async_queue;
    let size = (async_queue_size(s) as u32).to_le_bytes();
    patch("the async queue's size", q.alloc.rva, q.alloc.old, &with_last(&q.alloc, &size))?;
    patch("the async queue's size", q.free.rva, q.free.old, &with_last(&q.free, &size))?;
    unsafe { suspect_loader::call_site(base + q.construct.rva, &q.construct.bytes, async_queue as *const () as usize) }
        .map_err(|e| format!("the async queue's constructor call not replaced: {e}"))?;
    for (k, b) in s.built.iter().enumerate() {
        unsafe { suspect_loader::call_after(base + b.call.rva, &b.call.bytes, built, k) }
            .map_err(|e| format!("the call at title+{:#x} not replaced: {e}", b.call.rva))?;
    }
    for (site, size) in s.grown {
        patch("an object's size", site.rva, site.old, &with_last(site, &size.to_le_bytes()))?;
    }
    detour("the slot viewports' maker", s.slot_viewports.create, viewports_create as *const () as usize, &VIEWPORTS_CREATE)?;
    detour("the slot viewports' refresh", s.slot_viewports.refresh, viewports_refresh as *const () as usize, &VIEWPORTS_REFRESH)?;
    detour("the reset of an array", s.reset.0, reset as *const () as usize, &RESET)?;

    // 4. Counted or encoded by thread.
    unsafe { suspect_loader::call_stub(base + s.tag_index.rva, s.tag_index.old, &tag_stub(s)) }
        .map_err(|e| format!("the waiter's tag at title+{:#x} not patched: {e}", s.tag_index.rva))?;
    unsafe { suspect_loader::call_stub(base + s.index_store.rva, s.index_store.old, &index_store_stub(s)) }
        .map_err(|e| format!("the index byte's store at title+{:#x} not patched: {e}", s.index_store.rva))?;
    // Every rank the table of ours has an entry for; the title fills as
    // many as it has threads and the rest stay 0, which is what a rank
    // without an entry gets.
    for bound in &s.rank_bounds {
        patch("a rank bound", bound.rva, bound.old, &with_last(bound, &[(BUILT + s.added.len() - 1) as u8]))?;
    }
    let routines: [unsafe extern "C" fn(); 6] = [
        suspect_track_load_first,
        suspect_track_store_first,
        suspect_track_clear_second,
        suspect_track_load_second,
        suspect_track_store_second,
        suspect_track_clear_first,
    ];
    for (site, routine) in s.track_slots.iter().zip(routines) {
        // `jmp [rip]` and the routine's address: the title's call of the
        // stub goes on into the routine, which returns to the title.
        let mut stub = vec![0xFF, 0x25, 0, 0, 0, 0];
        stub.extend((routine as usize as u64).to_le_bytes());
        unsafe { suspect_loader::call_stub(base + site.rva, site.old, &stub) }
            .map_err(|e| format!("a state record's slot at title+{:#x} not patched: {e}", site.rva))?;
    }
    let views: [unsafe extern "C" fn(); 2] = [suspect_shadow_view_r12, suspect_shadow_view_r15];
    for (site, routine) in s.shadow_views.iter().zip(views) {
        let mut stub = vec![0xFF, 0x25, 0, 0, 0, 0];
        stub.extend((routine as usize as u64).to_le_bytes());
        unsafe { suspect_loader::call_stub(base + site.rva, site.old, &stub) }
            .map_err(|e| format!("a shadow map's view at title+{:#x} not patched: {e}", site.rva))?;
    }
    unsafe { suspect_loader::call_after(base + s.track_made.rva, &s.track_made.bytes, track_made, 0) }
        .map_err(|e| format!("the state record's clearing at title+{:#x} not replaced: {e}", s.track_made.rva))?;
    patch("the contexts' slot mask", s.context_slots.rva, s.context_slots.old, &with_last(&s.context_slots, &[((1u32 << threads) - 1) as u8]))?;
    detour("frame_run_render_phases", s.run_phases, run_phases as *const () as usize, &RUN_PHASES)?;
    patch("async compute's switch", s.async_compute.rva, s.async_compute.old, &with_last(&s.async_compute, &[0]))?;
    patch("the count", s.count.rva, s.count.old, &with_last(&s.count, &(threads as u32).to_le_bytes()))?;
    Ok(s.replay.len())
}

#[cfg(test)]
mod worker_cap_tests {
    use super::*;

    #[test]
    fn worker_cap_respects_explicit_counts_and_reaches_one() {
        for cap in 1..=8 {
            assert_eq!(worker_count(None, Some(cap), 8, Some(16)), cap);
            for requested in 1..=8 {
                assert_eq!(worker_count(Some(requested), Some(cap), 8, Some(12)), requested.min(cap));
            }
        }
        assert_eq!(worker_count(None, None, 8, Some(16)), 8);
        assert_eq!(worker_count(Some(5), None, 8, Some(16)), 5);
    }

    #[test]
    fn direct_start_scales_with_logical_processors_and_respects_cap() {
        assert_eq!(worker_count(None, None, 8, Some(8)), 5);
        assert_eq!(worker_count(None, None, 8, Some(12)), 6);
        assert_eq!(worker_count(None, None, 8, Some(13)), 6);
        assert_eq!(worker_count(None, None, 8, Some(16)), 8);
        assert_eq!(worker_count(None, None, 6, Some(16)), 6);
        assert_eq!(worker_count(None, Some(7), 8, Some(12)), 6);
        assert_eq!(worker_count(None, Some(5), 8, Some(12)), 5);
        assert_eq!(worker_count(None, Some(3), 8, Some(12)), 3);
        assert_eq!(worker_count(None, None, 8, None), 8);
    }
}

#[cfg(test)]
mod unlock_wake_tests {
    use super::*;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    const WORKERS: usize = 8;
    const ROUNDS: usize = 150;
    const HOLD: Duration = Duration::from_micros(40);
    const STRANDED: Duration = Duration::from_secs(5);

    struct Event {
        set: Mutex<bool>,
        cv: Condvar,
    }

    impl Event {
        fn signal(&self) {
            *self.set.lock().unwrap() = true;
            self.cv.notify_one();
        }

        fn wait(&self) -> bool {
            let guard = self.set.lock().unwrap();
            let (mut guard, timeout) = self.cv.wait_timeout_while(guard, STRANDED, |set| !*set).unwrap();
            *guard = false;
            !timeout.timed_out()
        }
    }

    struct Shared {
        queue: Mutex<Vec<usize>>,
        producer_holds: AtomicBool,
        events: Vec<Event>,
        popped: AtomicUsize,
        convoys: AtomicUsize,
        stranded: AtomicUsize,
    }

    struct Outcome {
        convoys: usize,
        stranded: usize,
        elapsed: Duration,
    }

    fn spin_for(d: Duration) {
        let end = Instant::now() + d;
        while Instant::now() < end {
            std::hint::spin_loop();
        }
    }

    fn run(placement: WakeAfterUnlock, count: usize) -> Outcome {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Vec::new()),
            producer_holds: AtomicBool::new(false),
            events: (0..count).map(|_| Event { set: Mutex::new(false), cv: Condvar::new() }).collect(),
            popped: AtomicUsize::new(0),
            convoys: AtomicUsize::new(0),
            stranded: AtomicUsize::new(0),
        });
        let workers: Vec<_> = (0..count)
            .map(|i| {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || {
                    for _ in 0..ROUNDS {
                        if !shared.events[i].wait() {
                            shared.stranded.fetch_add(1, Ordering::SeqCst);
                            return;
                        }
                        let mut queue = match shared.queue.try_lock() {
                            Ok(queue) => queue,
                            Err(_) => {
                                if shared.producer_holds.load(Ordering::SeqCst) {
                                    shared.convoys.fetch_add(1, Ordering::SeqCst);
                                }
                                shared.queue.lock().unwrap()
                            }
                        };
                        queue.pop();
                        drop(queue);
                        shared.popped.fetch_add(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();

        let start = Instant::now();
        let pending = Mutex::new(Vec::<usize>::new());
        let flush = || {
            for i in pending.lock().unwrap().drain(..) {
                shared.events[i].signal();
            }
        };
        for round in 0..ROUNDS {
            pending.lock().unwrap().extend(0..count);
            let mut queue = shared.queue.lock().unwrap();
            shared.producer_holds.store(true, Ordering::SeqCst);
            queue.extend(0..count);
            placement.at_lock(flush);
            spin_for(HOLD);
            release_then_flush(
                || {
                    shared.producer_holds.store(false, Ordering::SeqCst);
                    drop(queue);
                },
                flush,
            );
            let deadline = Instant::now() + STRANDED;
            while shared.popped.load(Ordering::SeqCst) < (round + 1) * count {
                if Instant::now() > deadline || shared.stranded.load(Ordering::SeqCst) != 0 {
                    break;
                }
                std::thread::yield_now();
            }
            if shared.popped.load(Ordering::SeqCst) < (round + 1) * count {
                break;
            }
        }
        let elapsed = start.elapsed();
        for event in &shared.events {
            event.signal();
        }
        for worker in workers {
            worker.join().unwrap();
        }
        Outcome {
            convoys: shared.convoys.load(Ordering::SeqCst),
            stranded: shared.stranded.load(Ordering::SeqCst) + ROUNDS * count - shared.popped.load(Ordering::SeqCst).min(ROUNDS * count),
            elapsed,
        }
    }

    #[test]
    fn wakes_after_unlock_never_strand_a_worker_or_convoy_on_the_held_queue_lock() {
        let under = run(WakeAfterUnlock(false), WORKERS);
        let after = run(WakeAfterUnlock(true), WORKERS);
        println!(
            "queue-lock convoys under producer hold: under_lock={} after_unlock={} ({} wakes each); elapsed under_lock={:?} after_unlock={:?}",
            under.convoys,
            after.convoys,
            ROUNDS * WORKERS,
            under.elapsed,
            after.elapsed,
        );
        assert_eq!(under.stranded, 0, "legacy placement stranded a wake");
        assert_eq!(after.stranded, 0, "after-unlock placement stranded a wake");
        assert_eq!(after.convoys, 0, "a woken worker found the producer still holding the queue lock");
    }

    #[test]
    fn a_single_recorder_drains_repeated_queue_waves() {
        for unlock_first in [false, true] {
            let outcome = run(WakeAfterUnlock(unlock_first), 1);
            assert_eq!(outcome.stranded, 0);
        }
    }

    #[test]
    fn exactly_one_placement_flushes_each_pending_wake() {
        for ready in [false, true] {
            let flushes = std::cell::Cell::new(0);
            let released = std::cell::Cell::new(false);
            let flushed_after_release = std::cell::Cell::new(false);
            let flush = || {
                flushes.set(flushes.get() + 1);
                flushed_after_release.set(released.get());
            };
            WakeAfterUnlock(ready).at_lock(flush);
            if !ready {
                assert_eq!(flushes.get(), 1);
                assert!(!flushed_after_release.get());
            }
            flushes.set(0);
            release_then_flush(|| released.set(true), flush);
            assert_eq!(flushes.get(), 1, "unlock hook must always drain");
            assert!(flushed_after_release.get(), "unlock hook drained before release");
        }
    }
}

#[cfg(test)]
#[test]
fn boost_cap_defaults_to_highest_with_zero_restoring_time_critical() {
    for raw in [None, Some(""), Some("1"), Some("on")] {
        assert!(boost_capped(raw), "{raw:?}");
    }
    for raw in ["0", " off ", "false", "no"] {
        assert!(!boost_capped(Some(raw)), "{raw}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_mirror_cbv_layout_and_blend() {
        let flags = deferred_mirror_flags(0x1234_5678);
        assert_eq!(size_of_val(&flags), 16);
        assert_eq!(flags.0.as_ptr().align_offset(16), 0);
        assert_eq!(flags.0, [0x1234_5678, 0, 0, 0]);

        let weights = [0.125, 0.25, 0.5, 1.0, 2.0];
        let mut taus = [4.0, 2.0].into_iter();
        let blend = deferred_mirror_blend(weights, 1.0, || taus.next().unwrap(), f32::exp);
        assert_eq!(taus.next(), None);
        assert_eq!(size_of_val(&blend), 48);
        assert_eq!(blend.0.as_ptr().align_offset(16), 0);
        assert_eq!(&blend.0[..5], &weights);
        assert_eq!(&blend.0[5..8], &[0.0; 3]);
        assert_eq!(blend.0[8], (-0.25_f32).exp());
        assert_eq!(blend.0[9], (-1.0_f32).exp());
        assert_eq!(&blend.0[10..], &[0.0; 2]);
    }

    #[test]
    fn part_c_waits_for_marker_46_unless_the_switch_says_otherwise() {
        for (word, mode) in [
            (None, ThreeWaySync::Past46),
            (Some(""), ThreeWaySync::Past46),
            (Some("a typo"), ThreeWaySync::Past46),
            (Some(" Past46 "), ThreeWaySync::Past46),
            (Some("47"), ThreeWaySync::Past47),
            (Some("full"), ThreeWaySync::Full),
            (Some("none"), ThreeWaySync::None),
            (Some("0"), ThreeWaySync::None),
            (Some("OFF"), ThreeWaySync::None),
        ] {
            assert_eq!(parse_3way_sync(word), mode, "{word:?}");
        }
    }

    #[test]
    fn a_part_c_that_does_not_wait_is_never_put_in() {
        for word in ["none", "0", "OFF"] {
            assert!(!allow_three_way(parse_3way_sync(Some(word)), None), "{word}");
        }
        for mode in [ThreeWaySync::Past46, ThreeWaySync::Past47, ThreeWaySync::Full] {
            assert!(allow_three_way(mode, None));
            assert!(allow_three_way(mode, Some("1")));
            assert!(!allow_three_way(mode, Some(" Off ")));
        }
    }
    #[test]
    fn lighting_split_defaults_on_with_kill_switch_while_p11_split_stays_opt_in() {
        // Lighting split & 4-way A1/C switches default ON and honor 0/false/off/no kill-switches.
        for on in [None, Some(""), Some("1"), Some(" 1 "), Some("true"), Some("on"), Some("yes"), Some("auto")] {
            assert!(parse_lighting_split(on), "lighting on {on:?}");
            assert!(parse_default_on_switch(on), "default-on {on:?}");
        }
        for off in ["0", " 0 ", "false", "FALSE", "off", "OFF", "no", "No"] {
            assert!(!parse_lighting_split(Some(off)), "lighting kill-switch {off}");
            assert!(!parse_default_on_switch(Some(off)), "default-on kill-switch {off}");
        }
        // P11 split stays strictly opt-in (default OFF).
        for off in [None, Some(""), Some("0"), Some("false"), Some("off"), Some("no"), Some("auto")] {
            assert!(!parse_split_opt_in(off), "p11 {off:?}");
            assert!(!parse_p11_split(off), "p11 {off:?}");
        }
        for on in ["1", " 1 ", "true", "TRUE", "on", "yes"] {
            assert!(parse_split_opt_in(Some(on)), "p11 {on}");
            assert!(parse_p11_split(Some(on)), "p11 {on}");
        }
    }

    #[test]
    fn task_yield_checks_cover_the_call_the_claim_and_the_sleep_tail() {
        /// `mov rax, gs:[0x58]`.
        const TLS_LOAD_LEN: usize = 9;
        let [caller, claim, tail] = &TASK_YIELD_CHECKS;
        let rel32 = |check: &ByteCheck, at: usize| {
            let rel = i32::from_le_bytes(check.expected[at..at + 4].try_into().unwrap());
            (check.rva + at + 4).wrapping_add_signed(rel as isize)
        };
        // The call whose return address the `Sleep` hook sees.
        let call = TASK_YIELD_RETURN - 5 - caller.rva;
        assert_eq!(caller.expected[call], 0xE8);
        let callee = rel32(caller, call + 1);
        assert_eq!(callee, 0x0011_FA20);
        assert!(caller.rva + caller.expected.len() > TASK_YIELD_RETURN);
        // The claim is checked from the end of the callee's TLS load to its
        // `ret`: the flag taken (`je`) goes on to the tail without a call.
        assert_eq!(claim.rva, callee + TLS_LOAD_LEN);
        let n = claim.expected.len();
        assert_eq!(claim.expected[n - 13..n - 7], [0xF0, 0x44, 0x0F, 0xB0, 0x04, 0x11]);
        assert_eq!(claim.expected[n - 7..n - 5], [0x0F, 0x84]);
        assert_eq!(rel32(claim, n - 5), tail.rva);
        assert_eq!(claim.expected[n - 1], 0xC3);
        // The tail: `Sleep(0)` by a jump through the import slot.
        assert_eq!(tail.expected[..5], [0x31, 0xC9, 0x48, 0xFF, 0x25]);
        assert_eq!(rel32(tail, 5), 0x0679_3B98);

        // Any changed byte leaves the title's yield alone.
        for check in &TASK_YIELD_CHECKS {
            let local = ByteCheck { rva: 0, ..*check };
            let mut image = check.expected.to_vec();
            // SAFETY: the fixture maps the entire range at offset zero.
            let verify = |bytes: &[u8]| unsafe { verify_byte_checks(bytes.as_ptr() as usize, &[local]) };
            verify(&image).unwrap();
            for i in 0..image.len() {
                image[i] ^= 1;
                assert!(verify(&image).unwrap_err().contains(check.name));
                image[i] ^= 1;
            }
        }
    }

    /// The lighting split's sync primitives are static: the tests that use them run one at a time.
    static LIGHT_SYNC_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The reflection lighting (7) by the part `role` of the frame `epoch`, on a thread of its own.
    fn reflection_pass(role: u8, epoch: u64, most: std::time::Duration) -> (std::sync::mpsc::Receiver<u64>, std::thread::JoinHandle<()>) {
        let (said, heard) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            TLS_LIGHT_ROLE.with(|c| c.set(role));
            TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
            said.send(reflection_lighting_in_order(most, || 7)).unwrap();
        });
        (heard, thread)
    }

    #[test]
    fn part_b_lights_reflections_only_after_part_a_passes_marker_47_or_ends() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        REFLECTION_LATE.store(0, Ordering::Relaxed);
        let soon = std::time::Duration::from_millis(80);
        let late = std::time::Duration::from_secs(10);
        // Marker 0x47, one that left it out, the end of the part by any path in a 2/3-way
        // and in a 4-way frame, the end of `run_phases`, and the next frame.
        let releases: [fn(); 6] = [
            light_signal_past_46,
            light_signal_past_47,
            || drop(LightingExitGuard { light_kind: 1, is_4way: false, parity_phase_1: false, part: 0 }),
            || drop(LightingExitGuard { light_kind: 5, is_4way: true, parity_phase_1: false, part: 0 }),
            light_sync_release_all,
            || {
                light_sync_reset(true);
            },
        ];
        for (i, release) in releases.into_iter().enumerate() {
            let epoch = light_sync_reset(true);
            let (heard, thread) = reflection_pass(2, epoch, late * 6);
            let early = heard.recv_timeout(soon);
            release();
            assert!(early.is_err(), "case {i}: Part B did not wait for Part A / A2");
            assert_eq!(heard.recv_timeout(late), Ok(7), "case {i}");
            thread.join().unwrap();
        }
        // The end of Part A1 in a 4-way frame, and of Part C, let nobody go.
        let epoch = light_sync_reset(true);
        let (heard, thread) = reflection_pass(2, epoch, late * 6);
        drop(LightingExitGuard { light_kind: 1, is_4way: true, parity_phase_1: false, part: 0 });
        drop(LightingExitGuard { light_kind: 3, is_4way: true, parity_phase_1: false, part: 0 });
        let early = heard.recv_timeout(soon);
        light_signal_past_46();
        assert!(early.is_err());
        assert_eq!(heard.recv_timeout(late), Ok(7));
        thread.join().unwrap();
        // A frame already over on arrival.
        let old = light_sync_reset(true);
        light_sync_reset(true);
        let (heard, thread) = reflection_pass(2, old, late * 6);
        assert_eq!(heard.recv_timeout(late), Ok(7));
        thread.join().unwrap();
        assert_eq!(REFLECTION_LATE.load(Ordering::Relaxed), 0);
        light_sync_release_all();
    }

    #[test]
    fn a_part_a_that_never_runs_holds_the_reflection_lighting_a_bounded_time() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        REFLECTION_LATE.store(0, Ordering::Relaxed);
        let most = std::time::Duration::from_millis(20);
        let pass = |epoch: u64| {
            let began = std::time::Instant::now();
            let (heard, thread) = reflection_pass(2, epoch, most);
            assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(10)), Ok(7));
            thread.join().unwrap();
            began.elapsed()
        };
        // Late once, then in time: the count starts again.
        assert!(pass(light_sync_reset(true)) >= most);
        assert_eq!(REFLECTION_LATE.load(Ordering::Relaxed), 1);
        let epoch = light_sync_reset(true);
        light_signal_past_46();
        pass(epoch);
        assert_eq!(REFLECTION_LATE.load(Ordering::Relaxed), 0);
        // Late in every frame: Part B stops waiting, with Part A's marker still to come.
        for _ in 0..REFLECTION_LATE_MOST {
            assert!(pass(light_sync_reset(true)) >= most);
        }
        let epoch = light_sync_reset(true);
        let (heard, thread) = reflection_pass(2, epoch, std::time::Duration::from_secs(60));
        assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(10)), Ok(7), "no wait any more");
        thread.join().unwrap();
        assert!(!PAST_46_FAST.load(Ordering::Acquire));
        // Part A ahead by itself once: Part B waits for it again.
        light_signal_past_46();
        pass(epoch);
        assert!(pass(light_sync_reset(true)) >= most);
        REFLECTION_LATE.store(0, Ordering::Relaxed);
        light_sync_release_all();
    }

    #[test]
    fn only_part_b_waits_before_the_reflection_lighting() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        REFLECTION_LATE.store(0, Ordering::Relaxed);
        let epoch = light_sync_reset(true);
        // 0 is the title's own unsplit phase.
        for role in [0, 1, 3, 4] {
            let (heard, thread) = reflection_pass(role, epoch, std::time::Duration::from_secs(60));
            assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(10)), Ok(7), "role {role}");
            thread.join().unwrap();
        }
        assert!(!PAST_46_FAST.load(Ordering::Acquire));
        light_sync_release_all();
    }

    #[test]
    fn the_reflection_call_site_and_part_b_weight() {
        let rel = i32::from_le_bytes(REFLECTION_CALL_OLD[1..].try_into().unwrap());
        assert_eq!(REFLECTION_CALL_RVA + 5 + rel as usize, REFLECTION_LIGHTING_RVA);
        assert_eq!(part_work_us(9_000, 6_000), 3_000);
        assert_eq!(part_work_us(5, 6), 0);
    }

    /// One test: the cases share the lighting split's static sync primitives.
    #[test]
    fn four_way_part_c_waits_for_part_a1_and_never_deadlocks() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        fn waiter(epoch: u64) -> (std::sync::mpsc::Receiver<()>, std::thread::JoinHandle<()>) {
            let (said, heard) = std::sync::mpsc::channel();
            let thread = std::thread::spawn(move || {
                TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
                light_wait_part_a1();
                said.send(()).unwrap();
            });
            (heard, thread)
        }
        let soon = std::time::Duration::from_millis(80);
        let late = std::time::Duration::from_secs(10);

        // 1. 4-way: Part C is held until Part A1 ends.
        let epoch = light_sync_reset(true);
        let (heard, thread) = waiter(epoch);
        assert!(heard.recv_timeout(soon).is_err(), "Part C waits while Part A1 records");
        light_signal_part_a1_done();
        heard.recv_timeout(late).expect("Part C goes on when Part A1 ends");
        thread.join().unwrap();

        // 2. Part A1 first (head-of-batch order): zero wait.
        let epoch = light_sync_reset(true);
        light_signal_part_a1_done();
        let (heard, thread) = waiter(epoch);
        heard.recv_timeout(late).expect("nothing to wait for");
        thread.join().unwrap();

        // 3. Early-abort / unwind of Part A1 via LightingExitGuard unblocks Part C and resets TLS.
        let epoch = light_sync_reset(true);
        let (heard, thread) = waiter(epoch);
        assert!(heard.recv_timeout(soon).is_err());
        let panicked = std::panic::catch_unwind(|| {
            TLS_LIGHT_ROLE.with(|c| c.set(1));
            let _guard = LightingExitGuard { light_kind: 1, is_4way: true, parity_phase_1: false, part: 0 };
            panic!("simulated Part A1 early abort");
        });
        assert!(panicked.is_err());
        assert_eq!(TLS_LIGHT_ROLE.with(|c| c.get()), 0, "TLS role cleared on unwind");
        heard.recv_timeout(late).expect("Part C unblocked when Part A1 aborts");
        thread.join().unwrap();

        // 4. run_phases exit safety net (`light_sync_release_all`) unblocks Part C even if Part A1 never ran.
        let epoch = light_sync_reset(true);
        let (heard, thread) = waiter(epoch);
        assert!(heard.recv_timeout(soon).is_err());
        light_sync_release_all();
        heard.recv_timeout(late).expect("Part C released at run_phases exit");
        thread.join().unwrap();

        // 5. Next frame's epoch reset releases a stranded waiter from the previous epoch.
        let epoch = light_sync_reset(true);
        let (heard, thread) = waiter(epoch);
        assert!(heard.recv_timeout(soon).is_err());
        light_sync_reset(true);
        heard.recv_timeout(late).expect("released at next frame reset");
        thread.join().unwrap();
        light_signal_part_a1_done();

        // 6. 3-way fallback early exit: LightingExitGuard with is_4way=false must still unblock Part C.
        let epoch = light_sync_reset(true);
        let (heard, thread) = waiter(epoch);
        assert!(heard.recv_timeout(soon).is_err());
        {
            TLS_LIGHT_ROLE.with(|c| c.set(1));
            let _guard = LightingExitGuard { light_kind: 1, is_4way: false, parity_phase_1: false, part: 0 };
        }
        assert_eq!(TLS_LIGHT_ROLE.with(|c| c.get()), 0, "TLS role cleared on 3-way exit");
        heard.recv_timeout(late).expect("Part C unblocked when 3-way Part A exits early");
        thread.join().unwrap();

        // 7. Control: 2-way frames (`three_way=false`, no Part C) never wait for Part A1.
        let epoch = light_sync_reset(false);
        let (heard, thread) = waiter(epoch);
        heard.recv_timeout(late).expect("no wait in 2-way");
        thread.join().unwrap();
        light_sync_release_all();
    }

    /// In a 4-way frame Part C stays held while Part A1 runs the title's epilogue, and goes on
    /// when its task has returned. In a 3-way frame Part A goes on past `0x15b5120` and lets
    /// Part C go there.
    #[test]
    fn part_c_is_held_through_the_epilogue_of_part_a1() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let soon = std::time::Duration::from_millis(80);
        let late = std::time::Duration::from_secs(10);
        for tier in [4u8, 3] {
            let epoch = light_sync_reset(true);
            // Part A2 is past the marker Part C waits for already.
            light_signal_past_46();
            let (said, heard) = std::sync::mpsc::channel();
            let part_c = std::thread::spawn(move || {
                TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
                light_wait_part_a1();
                light_wait_part_c();
                said.send(()).unwrap();
            });
            TLS_LIGHT_ROLE.with(|c| c.set(1));
            TLS_LIGHT_TIER.with(|c| c.set(tier));
            TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
            let guard = LightingExitGuard { light_kind: 1, is_4way: tier == 4, parity_phase_1: false, part: 0 };
            assert!(heard.recv_timeout(soon).is_err(), "{tier}-way: Part C waits while the first part records");
            let to = on_light_at_5120();
            if tier == 4 {
                assert_eq!(to, LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84);
                assert!(heard.recv_timeout(soon).is_err(), "Part C waits through A1's epilogue");
                assert!(PART_A1_PENDING.load(Ordering::Acquire));
                drop(guard);
                heard.recv_timeout(late).expect("Part C goes on when A1's task has returned");
            } else {
                assert_eq!(to, 0, "Part A goes on");
                heard.recv_timeout(late).expect("Part C goes on at 0x15b5120");
                drop(guard);
            }
            part_c.join().unwrap();
            TLS_LIGHT_EPOCH.with(|c| c.set(0));
            light_sync_release_all();
        }
    }

    #[test]
    fn four_way_a1_head_move_preserves_credit_balance_across_worker_counts() {
        for workers in [5u32, 6, 7, 8] {
            let active = AtomicU32::new(0);
            let initial = AtomicU32::new(0);
            let wave = AtomicU32::new(workers);
            let (room, carried) = begin_wave_credits(&active, &initial, &wave, 0, workers, true);
            assert_eq!(carried, 0);
            assert_eq!(room, (workers - 2) as usize);
            let limit = initial_hoist_limit(LptMode::Dynamic, 6, room);
            let hoisted = limit.min(4);
            // Simulate 8 queued tasks: 4 heavy tasks hoisted first, A1 at tail, rotated to index 0.
            let mut out = [101usize, 102, 103, 104, 201, 202, 10 /* A1 */, 203];
            order_lighting_first(&mut out, 10);
            assert_eq!(out[0], 10, "Part A1 must be first for {workers} workers");
            grant_initial_credits(&active, &initial, hoisted as u32, true);
            assert_eq!(active.load(Ordering::Acquire), hoisted as u32);
            // First `workers` pops: 0..hoisted inherit initial credit (starting with A1), rest are FIFO.
            let mut inherited = 0u32;
            for pop_idx in 0..workers {
                let credit = pop_credit(pop_idx, initial.load(Ordering::Relaxed), workers, active.load(Ordering::Acquire), out.len() - pop_idx as usize);
                if pop_idx < hoisted as u32 {
                    assert_eq!(credit, PopCredit::InheritInitial);
                    inherited += 1;
                } else {
                    assert_eq!(credit, PopCredit::Fifo);
                }
            }
            assert_eq!(inherited, hoisted as u32);
            for _ in 0..inherited {
                release_credit(&active);
            }
            assert_eq!(active.load(Ordering::Acquire), 0, "credits balanced for {workers} workers");
        }
    }

    #[test]
    fn worker_count_for_topology_uses_p_cores_on_hybrids_and_honors_override() {
        use suspect_core::thread_policy::HybridTopology;

        // Core Ultra 9 285K/275HX: 8P/8T + 16E = 24 LPs -> 6 workers (not 8!).
        let mut cores_285k: Vec<(u8, u64)> = (0..8).map(|i| (1, 1u64 << i)).collect();
        cores_285k.extend((8..24).map(|lp| (0, 1u64 << lp)));
        let topo_285k = HybridTopology::from_masks(&cores_285k, &[(36 << 20, (1u64 << 24) - 1)], (1u64 << 24) - 1).unwrap();
        assert_eq!(worker_count_for_topology(None, None, 8, Some(24), Some(&topo_285k)), 6);
        assert_eq!(worker_count_for_topology(Some(8), None, 8, Some(24), Some(&topo_285k)), 8);

        // Core Ultra 9 185H: 6P/12T + 8E + 2LP-E = 22 LPs -> 5 workers (not 8!).
        let mut cores_185h: Vec<(u8, u64)> = (0..6).map(|i| (1, 0b11u64 << (i * 2))).collect();
        cores_185h.extend((12..22).map(|lp| (0, 1u64 << lp)));
        let topo_185h = HybridTopology::from_masks(&cores_185h, &[(24 << 20, 0x000F_FFFF)], 0x003F_FFFF).unwrap();
        assert_eq!(worker_count_for_topology(None, None, 8, Some(22), Some(&topo_185h)), 5);
        assert_eq!(worker_count_for_topology(Some(7), None, 8, Some(22), Some(&topo_185h)), 7);

        // Ryzen 7 9800X3D: 8C/16T uniform -> 8 workers unchanged.
        let cores_9800: Vec<(u8, u64)> = (0..8).map(|i| (0, 0b11u64 << (i * 2))).collect();
        let topo_9800 = HybridTopology::from_masks(&cores_9800, &[(96 << 20, 0xFFFF)], 0xFFFF).unwrap();
        assert_eq!(worker_count_for_topology(None, None, 8, Some(16), Some(&topo_9800)), 8);
    }

    #[test]
    fn the_split_sites_call_what_their_hooks_stand_in_for() {
        let target_of = |site: CallSitePatch| -> usize {
            assert_eq!(site.expected[0], 0xE8, "{}", site.name);
            let rel = i32::from_le_bytes(site.expected[1..].try_into().unwrap());
            (site.rva + 5).wrapping_add_signed(rel as isize)
        };
        assert_eq!(target_of(SITE_LIGHT_VP), 0x0500_3EE0);
        for marker in [SITE_LIGHT_3F, SITE_LIGHT_47, SITE_LIGHT_48, SITE_LIGHT_49, SITE_LIGHT_4E] {
            assert_eq!(target_of(marker), 0x0036_9A50, "{}", marker.name);
        }
        assert_eq!(target_of(SITE_LIGHT_5120), 0x050C_CB70);
        assert_eq!(target_of(SITE_LIGHT_49B), 0x0329_8510);
        assert_eq!(target_of(SITE_LIGHT_63B4), 0x052D_22E0);
        assert_eq!(target_of(SITE_MIRROR_WEIGHTS), MIRROR_UPLOAD.rva);
        // The checked bytes end where the calls begin, or begin where they end.
        assert_eq!(LIGHT_CHECKS[0].rva + LIGHT_CHECKS[0].expected.len(), SITE_LIGHT_VP.rva);
        assert_eq!(MIRROR_CHECKS[2].rva + MIRROR_CHECKS[2].expected.len(), SITE_MIRROR_WEIGHTS.rva);
        assert_eq!(SITE_MIRROR_WEIGHTS.rva + 5, MIRROR_CHECKS[3].rva);
    }

    // Stands in for the lighting's prologue around the call: the viewport in rcx, its copy at
    // [rsp + 0x98], read back after the call.
    std::arch::global_asm!(
        "
        .globl suspect_test_site_vp
    suspect_test_site_vp:
        push rbx
        sub rsp, 0xa0
        mov rbx, rdx
        mov [rsp + 0x98], rcx
        call suspect_light_vp
        mov rdx, [rsp + 0x98]
        mov [rbx], rdx
        add rsp, 0xa0
        pop rbx
        ret
        "
    );

    unsafe extern "C" {
        fn suspect_test_site_vp(original: usize, saved: *mut usize) -> usize;
    }

    #[test]
    fn each_part_gets_a_viewport_of_its_own_filled_from_the_phases() {
        extern "system" fn set_vp(vp: usize) -> usize {
            vp
        }
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        LIGHT_SET_VP_TARGET.store(set_vp as *const () as usize, Ordering::Release);
        let install = |role: u8, original: &[u8; LIGHT_VIEWPORT_SIZE]| {
            let mut saved = 0;
            TLS_LIGHT_ROLE.with(|c| c.set(role));
            // SAFETY: the stub's caller has the frame it expects, and `original` is a whole viewport.
            let set = unsafe { suspect_test_site_vp(original.as_ptr() as usize, &mut saved) };
            TLS_LIGHT_ROLE.with(|c| c.set(0));
            assert_eq!(set, saved, "role {role}: the setter and the later reloads see one viewport");
            set
        };
        // SAFETY: a viewport of the title's or of ours, whole, and nobody writes it now.
        let bytes = |vp: usize| unsafe { std::ptr::read(vp as *const [u8; LIGHT_VIEWPORT_SIZE]) };

        let original: [u8; LIGHT_VIEWPORT_SIZE] = std::array::from_fn(|i| (i * 7 + i / 256) as u8);
        let kept = original;
        assert_eq!(install(0, &original), original.as_ptr() as usize, "a phase that is not split keeps the title's");
        let own: Vec<usize> = (1..=4).map(|role| install(role, &original)).collect();
        for (i, &vp) in own.iter().enumerate() {
            assert_eq!(vp % 64, 0);
            assert_eq!(bytes(vp), original, "role {}", i + 1);
            assert!(vp.abs_diff(original.as_ptr() as usize) >= LIGHT_VIEWPORT_SIZE);
            for &other in &own[..i] {
                assert!(vp.abs_diff(other) >= LIGHT_VIEWPORT_SIZE, "two parts share bytes");
            }
        }
        // What a part writes into its own is seen by no other.
        for (i, &vp) in own.iter().enumerate() {
            // SAFETY: the role's own static storage.
            unsafe { std::ptr::write_bytes(vp as *mut u8, i as u8 + 1, LIGHT_VIEWPORT_SIZE) };
        }
        for (i, &vp) in own.iter().enumerate() {
            assert_eq!(bytes(vp), [i as u8 + 1; LIGHT_VIEWPORT_SIZE]);
        }
        assert_eq!(original, kept);
        // The next frame's come from that frame's viewport, whatever the part left there.
        let next = [0x5A; LIGHT_VIEWPORT_SIZE];
        assert_eq!(install(3, &next), own[2]);
        assert_eq!(bytes(own[2]), next);
        assert_eq!(bytes(own[1]), [2; LIGHT_VIEWPORT_SIZE]);
    }

    /// Memory of a made-up title of `size` bytes, writable and executable, all zero.
    fn fake_image(size: usize) -> usize {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualAlloc(address: usize, size: usize, kind: u32, protect: u32) -> usize;
        }
        // SAFETY: new pages of ours, kept until the process ends.
        let at = unsafe { VirtualAlloc(0, size, 0x3000, 0x40) };
        assert_ne!(at, 0);
        at
    }

    fn poke(image: usize, rva: usize, bytes: &[u8]) {
        // SAFETY: inside the made-up title.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (image + rva) as *mut u8, bytes.len()) };
    }

    fn peek(image: usize, rva: usize) -> [u8; 5] {
        // SAFETY: inside the made-up title.
        unsafe { std::ptr::read_unaligned((image + rva) as *const [u8; 5]) }
    }

    #[test]
    fn the_lighting_is_split_only_with_the_viewport_hook_and_all_the_others() {
        let sites = [SITE_LIGHT_VP, SITE_LIGHT_3F, SITE_LIGHT_47, SITE_LIGHT_49, SITE_LIGHT_49B, SITE_LIGHT_4E];
        let image = fake_image(0x015C_0000);
        let retail = || {
            for check in &LIGHT_CHECKS {
                poke(image, check.rva, check.expected);
            }
            for site in &sites {
                poke(image, site.rva, &site.expected);
            }
        };
        let untouched = |but: usize| {
            for site in sites.iter().filter(|site| site.rva != but) {
                assert_eq!(peek(image, site.rva), site.expected, "{} was written", site.name);
            }
        };
        // SAFETY: the made-up title, which nobody runs.
        let install = || unsafe { install_lighting_split(image) };

        // The viewport's call is another one: no hook goes in at all.
        retail();
        poke(image, SITE_LIGHT_VP.rva + 1, &[0]);
        assert!(install().unwrap_err().contains(SITE_LIGHT_VP.name));
        untouched(SITE_LIGHT_VP.rva);
        // The call is there but the viewport comes from elsewhere, or is kept elsewhere.
        for at in [3, 11] {
            retail();
            poke(image, LIGHT_CHECKS[0].rva + at, &[0x33]);
            assert!(install().unwrap_err().contains(LIGHT_CHECKS[0].name));
            untouched(0);
        }
        // Nor is the viewport's hook left alone when another cannot go in.
        for bad in &sites[1..] {
            retail();
            poke(image, bad.rva, &[0xE9]);
            assert!(install().unwrap_err().contains(bad.name));
            untouched(bad.rva);
        }
        // Retail's bytes: all of them.
        retail();
        install().unwrap();
        for site in &sites {
            let now = peek(image, site.rva);
            assert_eq!(now[0], 0xE8);
            assert_ne!(now, site.expected, "{}", site.name);
        }
        // A site that passes the look and then fails: those before it get the title's call back.
        retail();
        let hook = light_at_47 as *const () as usize;
        // SAFETY: as above. The second write finds the first one's bytes.
        let twice = unsafe { install_sites(image, &[(SITE_LIGHT_VP, hook), (SITE_LIGHT_47, hook), (SITE_LIGHT_47, hook)]) };
        assert!(twice.unwrap_err().contains(SITE_LIGHT_47.name));
        untouched(0);
    }

    #[test]
    fn mirror_constants_are_kept_from_part_a_and_a2_only() {
        let data: [u8; MIRROR_BYTES] = std::array::from_fn(|i| i as u8);
        for role in [1, 4] {
            assert_eq!(MirrorWeights::capture(role, 23, 9, &data), Some(MirrorWeights { epoch: 23, id: 9, bytes: data }));
        }
        for role in [0, 2, 3] {
            assert_eq!(MirrorWeights::capture(role, 23, 9, &data), None);
        }
        assert_eq!(MirrorWeights::capture(1, 23, 0, &data), None);
        assert_eq!(MirrorWeights::capture(1, 23, u32::MAX, &data), None);
        assert_eq!(MirrorWeights::capture(1, 23, 9, &data[..47]), None);
    }

    #[test]
    fn mirror_constants_are_sent_to_the_context_that_draws() {
        extern "system" fn upload(ctx: usize, id: u32, src: *const u8, size: usize) -> usize {
            // SAFETY: the first 64 bytes of the test's context are its own.
            unsafe {
                (ctx as *mut u32).write(id);
                std::ptr::copy_nonoverlapping(src, (ctx + 16) as *mut u8, size.min(MIRROR_BYTES));
            }
            ctx + 16
        }
        extern "system" fn notify(ctx: usize, id: u32, data: usize) {
            // SAFETY: as above.
            unsafe {
                ((ctx + 4) as *mut u32).write(id);
                ((ctx + 8) as *mut usize).write(data);
            }
        }
        let mut context = vec![u64::MAX; 0x7100 / 8];
        let ctx = context.as_mut_ptr() as usize;
        let weights = MirrorWeights::capture(4, 23, 9, &[0xAB; MIRROR_BYTES]).unwrap();
        // SAFETY: the context covers the slots' flags.
        unsafe { weights.bind(ctx, upload, notify) };
        assert_eq!(context[0], 9 | (9 << 32));
        assert_eq!(context[1], (ctx + 16) as u64);
        assert_eq!(&context[2..8], &[0xABAB_ABAB_ABAB_ABAB; 6]);
        assert_eq!(context[0x70C0 / 8], 0xFFFF_0000_FFFF_FFFF);
    }

    #[test]
    fn parts_b_and_c_take_the_same_mirror_constants_and_only_their_frames() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let epoch = light_sync_reset(true);
        let as_part = |role: u8, epoch: u64| {
            std::thread::spawn(move || {
                TLS_LIGHT_ROLE.with(|c| c.set(role));
                TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
                (part_c_mirrors_ready(), mirror_weights_of_frame().map(|w| (w.id, w.bytes)))
            })
            .join()
            .unwrap()
        };
        TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
        record_mirror_weights(4, 9, &[4; MIRROR_BYTES]);
        assert!(!as_part(3, epoch).0, "Part A2 is not past marker 0x47");
        light_signal_past_46();
        for role in [3, 2, 3] {
            assert_eq!(as_part(role, epoch), (true, Some((9, [4; MIRROR_BYTES]))));
        }
        // A phase that is not split sends its own to its own context: not for B and C.
        record_mirror_weights(0, 9, &[0xFF; MIRROR_BYTES]);
        assert_eq!(as_part(2, epoch).1, Some((9, [4; MIRROR_BYTES])));
        // The next frame without a mirror: the old ones are not used.
        let next = light_sync_reset(true);
        light_signal_past_46();
        assert_eq!(as_part(2, next), (true, None));
        assert!(!as_part(3, epoch).0, "a part of a frame that is over");
        TLS_LIGHT_EPOCH.with(|c| c.set(0));
        light_sync_release_all();
    }

    #[test]
    fn what_a_part_waits_is_not_counted_as_its_work() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let held = std::time::Duration::from_millis(60);
        // Part C for A1 and for the marker, Part B for the marker and for Part A's end.
        let waits: [fn(); 4] = [light_wait_part_a1, light_wait_part_c, light_wait_past_46, || light_wait_at_4e(2)];
        for (i, wait) in waits.into_iter().enumerate() {
            let epoch = light_sync_reset(true);
            let part = std::thread::spawn(move || {
                TLS_LIGHT_EPOCH.with(|c| c.set(epoch));
                let began = light_prof_now_us();
                wait();
                let took = light_prof_now_us() - began;
                let blocked = TLS_LIGHT_BLOCKED_US.with(std::cell::Cell::get);
                // Nothing to wait for any more: nothing is counted.
                wait();
                assert_eq!(TLS_LIGHT_BLOCKED_US.with(std::cell::Cell::get), blocked);
                (took, blocked)
            });
            std::thread::sleep(held);
            light_sync_release_all();
            let (took, blocked) = part.join().unwrap();
            assert!(blocked > 0 && blocked <= took, "case {i}: {blocked} of {took}");
            assert!(part_work_us(took, blocked) < 20_000, "case {i}: {blocked} of {took}");
        }
    }

    const SOURCE: usize = 0x7000;

    fn order(tier: u8, a2_first: bool, sync: ThreeWaySync) -> LightingOrder {
        LightingOrder::new(tier, SOURCE, a2_first, true, sync)
    }

    #[test]
    fn the_wave_keeps_every_part_behind_those_it_waits_for() {
        let (a, a2, b, c) = (SOURCE, PART_A2_PHASE.addr(), PART_B_PHASE.addr(), PART_C_PHASE.addr());
        // A task is its phase here.
        let sorted = |order: LightingOrder, mut tasks: Vec<usize>| {
            order.order_wave(&mut tasks, |task| task);
            tasks
        };
        let four = order(4, true, ThreeWaySync::Past46);
        assert_eq!(sorted(four, vec![c, 91, b, 92, a2, 93, a]), [a2, 91, b, 92, a, 93, c]);
        assert_eq!(sorted(four, vec![a, 91, a2, b, c]), [a, 91, a2, b, c], "nothing to change");
        assert_eq!(sorted(four, vec![b, 91, c]), [b, 91, c], "the others were taken before");
        assert_eq!(sorted(four, vec![c, b, 91, a2]), [a2, c, 91, b]);
        assert_eq!(sorted(order(4, false, ThreeWaySync::Past46), vec![b, c, a, a2]), [b, a, a2, c], "B by its weight");
        assert_eq!(sorted(order(4, true, ThreeWaySync::Full), vec![c, b, a, a2]), [a, a2, b, c]);
        assert_eq!(sorted(order(3, true, ThreeWaySync::Past46), vec![91, c, b, a]), [91, a, c, b]);
        assert_eq!(sorted(order(2, true, ThreeWaySync::Past46), vec![b, 91, a]), [a, 91, b]);

        assert_eq!(four.worker_pick(0, &[(0, b), (1, c)]), 0);
        assert_eq!(four.worker_pick(3, &[(1, a), (2, a2), (3, c)]), 1, "both, the first of them first");
        assert_eq!(four.worker_pick(3, &[(0, a2), (3, b)]), 0, "the producer is the head");
        assert_eq!(four.worker_pick(3, &[(1, a), (3, b)]), 3, "B does not wait for A1");
        assert_eq!(four.worker_pick(5, &[(0, a2), (3, b)]), 5, "no lighting part");
        assert_eq!(four.worker_pick(0, &[(0, c), (4, a2)]), 4);
        // Part A1 is with a worker: only A2 counts.
        let taken = LightingOrder::new(4, 0, true, true, ThreeWaySync::Past46);
        assert_eq!(taken.worker_pick(3, &[(1, a2), (3, c)]), 1);
        assert_eq!(taken.worker_pick(3, &[(3, c)]), 3);
    }

    /// Every order the scheduler can come to, for each number of workers: the parts and other
    /// tasks queued by chance, taken from the head or by any pick, as the workers do it.
    #[test]
    fn no_choice_of_the_scheduler_stops_the_workers() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut below = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for round in 0..60_000 {
            let tier = [4, 4, 3, 2][below(4)];
            let sync = [ThreeWaySync::Past46, ThreeWaySync::Past47, ThreeWaySync::Full][below(3)];
            let a2_first = below(4) != 0;
            let workers = 6 + round % 3;
            let order = order(tier, a2_first, sync);
            // Everything a part waits for in the title, whatever the order is told.
            let waits = LightingOrder::new(tier, SOURCE, true, true, sync);
            let parts: &[usize] = match tier {
                4 => &[SOURCE, PART_A2_PHASE.addr(), PART_B_PHASE.addr(), PART_C_PHASE.addr()],
                3 => &[SOURCE, PART_B_PHASE.addr(), PART_C_PHASE.addr()],
                _ => &[SOURCE, PART_B_PHASE.addr()],
            };
            let mut queue: Vec<usize> = (0..below(24)).map(|k| 100 + k).collect();
            let at = below(queue.len() + 1);
            queue.splice(at..at, parts.iter().copied());
            // The wave's sort by weight, by chance.
            for _ in 0..below(8) {
                let (i, j) = (below(queue.len()), below(queue.len()));
                queue.swap(i, j);
            }
            order.order_wave(&mut queue, |task| task);

            // What each worker has; a part ends once all it waits for have ended.
            let mut running: Vec<usize> = Vec::new();
            let mut ended: Vec<usize> = Vec::new();
            loop {
                while running.len() < workers && !queue.is_empty() {
                    // The head for those without a credit, else any pick.
                    let mut pick = if below(3) == 0 { below(queue.len()) } else { 0 };
                    let seen: Vec<_> = queue.iter().copied().enumerate().filter(|&(_, p)| order.is_part(p)).collect();
                    pick = order.worker_pick(pick, &seen);
                    let taken = queue.remove(pick);
                    for &left in &queue {
                        assert!(!order.waits_for(taken, left), "taken before a part it waits for: {order:?} {queue:x?}");
                    }
                    running.push(taken);
                }
                let parked = |task: usize| parts.iter().any(|&p| p != task && !ended.contains(&p) && waits.waits_for(task, p));
                let free: Vec<usize> = (0..running.len()).filter(|&i| !parked(running[i])).collect();
                if a2_first {
                    // Only for what others already do.
                    for &task in &running {
                        assert!(!queue.iter().any(|&left| waits.waits_for(task, left)));
                    }
                }
                if running.is_empty() {
                    break;
                }
                assert!(!free.is_empty(), "every worker waits: {workers} workers, {order:?}, {running:x?}, {queue:x?}");
                ended.push(running.remove(free[below(free.len())]));
            }
            assert!(queue.is_empty());
        }
    }

    /// A list as `run_phases` gets it: the ring of 128 phases at `+0x50`, its indices from
    /// `+0x450`, and a flag per phase id at `[+0x530]`.
    struct FakeList {
        words: Vec<u64>,
        _flags: Vec<u32>,
    }

    impl FakeList {
        fn new(phases: &[usize]) -> Self {
            let flags = vec![1u32; 128];
            let mut words = vec![0u64; 0x540 / 8];
            for (j, &phase) in phases.iter().enumerate() {
                words[0x50 / 8 + 1 + j] = phase as u64;
            }
            words[0x450 / 8] = phases.len() as u64;
            words[0x458 / 8] = phases.len() as u64;
            words[0x530 / 8] = flags.as_ptr() as u64;
            Self { words, _flags: flags }
        }

        fn at(&mut self) -> usize {
            self.words.as_mut_ptr() as usize
        }

        fn phases(&self) -> Vec<usize> {
            let count = self.words[0x458 / 8] as u32 as usize;
            assert_eq!(self.words[0x450 / 8] as u32 as usize, count);
            self.words[0x50 / 8 + 1..][..count].iter().map(|&w| w as usize).collect()
        }
    }

    fn fake_phase(fn_ptr: usize, phase_id: u32) -> Box<RagePhase> {
        Box::new(RagePhase { dep_sem: 0, fn_ptr, this_ptr: 0x7700, arg_u32: 3, phase_id, _pad: [0; 4] })
    }

    fn at(phase: &RagePhase) -> usize {
        std::ptr::from_ref(phase) as usize
    }

    #[test]
    fn a_set_is_not_put_in_again_while_one_of_its_parts_runs() {
        let in_flight = AtomicU32::new(0);
        assert!(claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B | LIGHT_PART_C));
        for part in [LIGHT_PART_A, LIGHT_PART_A, LIGHT_PART_B] {
            assert!(!claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B));
            release_split_part(&in_flight, part);
        }
        assert_eq!(in_flight.load(Ordering::Relaxed), LIGHT_PART_C);
        assert!(!claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B), "Part C still runs");
        release_split_part(&in_flight, LIGHT_PART_C);
        assert!(claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B));
    }

    #[test]
    fn only_the_split_phase_itself_is_part_a_and_a_set_in_use_is_left_alone() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let base = 0x10_0000_0000usize;
        let light = base + 0x015B_4AA0;
        let others: Vec<_> = (0..3).map(|n| fake_phase(base + 0x100 * n, 40 + n as u32)).collect();
        let (first, second) = (fake_phase(light, 1), fake_phase(light, 1));
        let ring = [at(&others[0]), at(&first), at(&others[1]), at(&second), at(&others[2])];
        SPLIT_3WAY_INSTALLED.store(false, Ordering::Release);
        assert_eq!(LIGHT_IN_FLIGHT.load(Ordering::Acquire), 0);

        let mut list = FakeList::new(&ring);
        assert_eq!(inject_lighting_split(list.at(), base), (true, false, false));
        assert_eq!(list.phases(), [ring[0], ring[1], PART_B_PHASE.addr(), ring[2], ring[3], ring[4]]);
        assert_eq!(LIGHT_IN_FLIGHT.load(Ordering::Acquire), LIGHT_PART_A | LIGHT_PART_B);
        // SAFETY: nobody writes it now.
        let part_b = unsafe { &*PART_B_PHASE.0.get() };
        assert_eq!((part_b.this_ptr, part_b.arg_u32, part_b.phase_id, part_b.dep_sem), (0x7700, 3, 1, 0));

        // The second one is the lighting whole, before and after the first is taken.
        let whole = ExecKind { light: 4, ..ExecKind::default() };
        assert_eq!(lpt_ema_slot(at(&first), base, light, 1), EMA_LIGHT_A);
        assert_ne!(lpt_ema_slot(at(&second), base, light, 1), EMA_LIGHT_A);
        assert_eq!(classify_exec_phase(at(&second), 0x015B_4AA0, 1), whole);
        assert_eq!(split_part_bits(whole), (0, 0));
        assert_eq!(classify_exec_phase(at(&first), 0x015B_4AA0, 1).light, 1);
        assert_eq!(classify_exec_phase(at(&first), 0x015B_4AA0, 1), whole, "taken once");
        assert_eq!(classify_exec_phase(at(&second), 0x015B_4AA0, 1), whole);
        assert_eq!(classify_exec_phase(PART_B_PHASE.addr(), 0, 1).light, 2);

        // Part A has ended, Part B has not: the next frame is recorded whole, and neither its
        // list nor what Part B reads is touched.
        let epoch = SPLIT_EPOCH.load(Ordering::Acquire);
        drop(LightingExitGuard { light_kind: 1, is_4way: false, parity_phase_1: false, part: LIGHT_PART_A });
        let mut next = FakeList::new(&ring);
        assert_eq!(inject_lighting_split(next.at(), base), (false, false, false));
        assert_eq!(next.phases(), ring);
        assert_eq!(SPLIT_EPOCH.load(Ordering::Acquire), epoch);
        assert_eq!(LIGHT_SRC_PHASE.load(Ordering::Acquire), 0);
        assert_eq!(classify_exec_phase(at(&first), 0x015B_4AA0, 1), whole);

        // It has: the next one is split again.
        drop(LightingExitGuard { light_kind: 2, is_4way: false, parity_phase_1: false, part: LIGHT_PART_B });
        assert_eq!(inject_lighting_split(next.at(), base), (true, false, false));
        assert_eq!(SPLIT_EPOCH.load(Ordering::Acquire), epoch + 1);

        // A Part A no worker ever took. Its object comes back in a new list: it is recorded
        // whole, and the Part B that waits for it goes on.
        let mut after = FakeList::new(&ring);
        assert!(!PAST_46_FAST.load(Ordering::Acquire));
        assert_eq!(inject_lighting_split(after.at(), base), (false, false, false));
        assert_eq!(classify_exec_phase(at(&first), 0x015B_4AA0, 1), whole);
        assert!(PAST_46_FAST.load(Ordering::Acquire));
        assert_eq!(LIGHT_IN_FLIGHT.load(Ordering::Acquire), LIGHT_PART_B);
        release_split_part(&LIGHT_IN_FLIGHT, LIGHT_PART_B);

        // The same for `phase=11`, whose split is off by default.
        let (p11, p11_other) = (fake_phase(base + 0x0125_8AD0, 0x0B), fake_phase(base + 0x0125_8AD0, 0x0B));
        P11_SRC_PHASE.store(at(&p11), Ordering::Release);
        assert_eq!(classify_exec_phase(at(&p11_other), 0x0125_8AD0, 0x0B).p11, 3);
        assert_eq!(classify_exec_phase(at(&p11), 0x0125_8AD0, 0x0B).p11, 1);
        assert_eq!(classify_exec_phase(at(&p11), 0x0125_8AD0, 0x0B).p11, 3);
        assert_eq!(classify_exec_phase(P11_B_PHASE.addr(), 0, 0x0B).p11, 2);
        LIGHT_QUEUED.store(0, Ordering::Release);
    }

    #[test]
    fn parts_that_never_end_are_let_go_once_and_the_frames_stay_whole() {
        let frames = [const { AtomicU32::new(0) }; 2];
        let (in_flight, source) = (AtomicU32::new(LIGHT_PART_A2 | LIGHT_PART_B), AtomicUsize::new(0));
        let let_go = (0..3 * UNDRAINED_MOST)
            .filter(|_| leave_unsplit("test", &frames, &in_flight, &source, SOURCE, LIGHT_PART_A))
            .count();
        assert_eq!(let_go, 1);
        assert_eq!(in_flight.load(Ordering::Relaxed), LIGHT_PART_A2 | LIGHT_PART_B);
    }

    /// A made-up title for the hooks of the queue: its locks, its events and the ring of tasks
    /// that `lpt_lock_and_wake` and `lpt_worker_lock_and_pick` work on, with the function that
    /// runs a task in the hands of the test.
    mod fake_title {
        use super::*;
        use std::sync::atomic::AtomicBool;

        const RING: usize = 0x9C3_BA30;
        const WRITE: usize = 0x9C3_BE48;
        const READ: usize = 0x9C3_BE4C;
        const COUNT: usize = 0x9C3_BE50;

        static QUEUE_LOCK: AtomicBool = AtomicBool::new(false);
        static STOP: AtomicBool = AtomicBool::new(false);
        /// Tasks of this frame that have ended.
        static ENDED: AtomicUsize = AtomicUsize::new(0);
        /// Whether Part A1 and Part A2 have got where Part C needs them this frame, and how
        /// often a part went on too early.
        static A1_ENDED: AtomicBool = AtomicBool::new(false);
        static PAST_46: AtomicBool = AtomicBool::new(false);
        static TOO_EARLY: AtomicUsize = AtomicUsize::new(0);
        static PARTS_RUN: AtomicU32 = AtomicU32::new(0);
        /// The longest each stretch of a task takes this frame.
        static WORK_US: AtomicU64 = AtomicU64::new(0);

        extern "system" fn lock(_: usize) -> usize {
            while QUEUE_LOCK.swap(true, Ordering::Acquire) {
                std::thread::yield_now();
            }
            1
        }

        fn unlock() {
            QUEUE_LOCK.store(false, Ordering::Release);
        }

        extern "system" fn set_event(_: usize) -> usize {
            1
        }

        fn work(salt: u64) {
            let us = WORK_US.load(Ordering::Relaxed);
            let until = light_prof_now_us() + if us == 0 { 0 } else { salt.wrapping_mul(0x9E37_79B9) % us };
            while light_prof_now_us() < until {
                std::hint::spin_loop();
            }
        }

        /// In place of `subrender_exec_task`: goes through the split's hooks as the lighting
        /// phase does in each part.
        extern "system" fn exec_task(task: usize, _: usize, _: usize) -> u64 {
            let role = TLS_LIGHT_ROLE.with(|c| c.get());
            let tier = TLS_LIGHT_TIER.with(|c| c.get());
            // Let the frames differ.
            let salt = SPLIT_EPOCH.load(Ordering::Relaxed).wrapping_mul(31).wrapping_add(task as u64 >> 6);
            work(salt);
            if role != 0 {
                PARTS_RUN.fetch_add(1 << (8 * (role - 1)), Ordering::Relaxed);
            }
            match role {
                1 => {
                    if tier != 4 {
                        A1_ENDED.store(true, Ordering::Release);
                    }
                    let leaves = on_light_at_5120() != 0;
                    assert_eq!(leaves, tier == 4);
                    if leaves {
                        // The title's epilogue, which is still Part A1's.
                        work(salt ^ 9);
                        A1_ENDED.store(true, Ordering::Release);
                    } else {
                        work(salt ^ 5);
                        PAST_46.store(true, Ordering::Release);
                        light_signal_past_46();
                        light_signal_past_47();
                        assert_ne!(on_light_at_49(), 0);
                    }
                }
                4 => {
                    PAST_46.store(true, Ordering::Release);
                    light_signal_past_46();
                    light_signal_past_47();
                    work(salt ^ 7);
                    assert_ne!(on_light_at_49(), 0);
                }
                2 => {
                    light_wait_past_46();
                    if !PAST_46.load(Ordering::Acquire) {
                        TOO_EARLY.fetch_add(1, Ordering::Relaxed);
                    }
                    if tier >= 3 {
                        light_signal_part_b_done();
                    } else {
                        light_wait_at_4e(2);
                    }
                }
                3 => {
                    light_wait_part_a1();
                    light_wait_part_c();
                    if !PAST_46.load(Ordering::Acquire) || !A1_ENDED.load(Ordering::Acquire) || !part_c_mirrors_ready() {
                        TOO_EARLY.fetch_add(1, Ordering::Relaxed);
                    }
                }
                _ => {}
            }
            work(salt ^ 3);
            0
        }

        fn word(base: usize, rva: usize) -> *mut u32 {
            (base + rva) as *mut u32
        }

        fn worker(base: usize) {
            while !STOP.load(Ordering::Acquire) {
                lpt_worker_lock_and_pick(0);
                // SAFETY: the made-up title's queue, under its lock.
                let task = unsafe {
                    let count = word(base, COUNT).read_volatile();
                    if count == 0 {
                        0
                    } else {
                        let read = (word(base, READ).read_volatile() + 1) % 128;
                        word(base, READ).write_volatile(read);
                        word(base, COUNT).write_volatile(count - 1);
                        ((base + RING) as *const usize).add(read as usize).read()
                    }
                };
                unlock();
                if task == 0 {
                    std::thread::yield_now();
                    continue;
                }
                lpt_exec_task(task, 0, 0);
                ENDED.fetch_add(1, Ordering::AcqRel);
            }
        }

        fn chance(seed: &mut u64, n: u64) -> u64 {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed % n
        }

        /// Ends the workers however `record` ends: a check that fails is then reported, and does
        /// not leave its scope waiting for them.
        struct StopWorkers;

        impl Drop for StopWorkers {
            fn drop(&mut self) {
                STOP.store(true, Ordering::Release);
                if std::thread::panicking() {
                    light_sync_release_all();
                }
            }
        }

        /// Records `frames` frames with `workers` threads. The weights are set by chance, or so
        /// that the parts that wait look the heaviest.
        pub(super) fn record(base: usize, workers: usize, frames: usize, four_way: bool) {
            let state = [0u64; 0x260 / 8];
            // SAFETY: the made-up title's lighting state, read for a 4-way frame.
            unsafe { ((base + 0x08FD_C570) as *mut usize).write(if four_way { state.as_ptr() as usize } else { 0 }) };
            STOP.store(false, Ordering::Release);
            LPT_THREADS.store(workers as u32, Ordering::Release);
            LPT_WAVE_POPS.store(0, Ordering::Release);
            INITIAL_HOISTS.store(0, Ordering::Release);
            ACTIVE_DYN_HOISTED.store(0, Ordering::Release);
            let mut seed = 0x1234_5678_9ABC_DEF1u64 ^ (workers as u64) << 40;
            std::thread::scope(|scope| {
                let _stop = StopWorkers;
                for _ in 0..workers {
                    scope.spawn(|| worker(base));
                }
                for frame in 0..frames {
                    let n = 4 + chance(&mut seed, 24) as usize;
                    let phases: Vec<_> = (0..n).map(|k| fake_phase(base + 0x1000 + 0x40 * k, 40 + k as u32)).collect();
                    let lighting = fake_phase(base + 0x015B_4AA0, 1);
                    let mut ring: Vec<usize> = phases.iter().map(|p| at(p)).collect();
                    ring.insert(chance(&mut seed, n as u64 + 1) as usize, at(&lighting));
                    let mut list = FakeList::new(&ring);
                    for cell in &LPT_EMA_US {
                        cell.store(chance(&mut seed, 9_000) as u32, Ordering::Relaxed);
                    }
                    if frame % 2 == 0 {
                        for (slot, us) in [(EMA_LIGHT_C, 30_000), (EMA_LIGHT_B, 29_000), (EMA_LIGHT_A, 1), (EMA_LIGHT_A2, 2)] {
                            LPT_EMA_US[slot].store(us, Ordering::Relaxed);
                        }
                    }
                    WORK_US.store([0, 0, 40, 200][chance(&mut seed, 4) as usize], Ordering::Relaxed);
                    A1_ENDED.store(false, Ordering::Release);
                    PAST_46.store(false, Ordering::Release);
                    ENDED.store(0, Ordering::Release);
                    PARTS_RUN.store(0, Ordering::Release);

                    let split = inject_lighting_split(list.at(), base);
                    assert_eq!(split, (true, true, four_way), "frame {frame}: the last set has ended");
                    SPLIT_ACTIVE_THIS_FRAME.store(split.0, Ordering::Release);
                    SPLIT_3WAY_ACTIVE_THIS_FRAME.store(split.1, Ordering::Release);
                    SPLIT_4WAY_ACTIVE_THIS_FRAME.store(split.2, Ordering::Release);
                    // A task record begins with its phase.
                    let tasks: Vec<Box<[usize; 8]>> = list.phases().iter().map(|&phase| Box::new([phase, 0, 0, 0, 0, 0, 0, 0])).collect();
                    lock(0);
                    // SAFETY: the made-up title's queue, under its lock.
                    unsafe {
                        for task in &tasks {
                            let write = (word(base, WRITE).read_volatile() + 1) % 128;
                            ((base + RING) as *mut usize).add(write as usize).write(task.as_ptr() as usize);
                            word(base, WRITE).write_volatile(write);
                            word(base, COUNT).write_volatile(word(base, COUNT).read_volatile() + 1);
                        }
                    }
                    // `lpt_lock_and_wake` takes the lock itself. A worker already awake may take
                    // tasks from the head before the wave is put in order.
                    unlock();
                    for _ in 0..workers.min(tasks.len()) {
                        lpt_defer_wake(1);
                    }
                    lpt_lock_and_wake(0);
                    unlock();
                    let began = std::time::Instant::now();
                    while ENDED.load(Ordering::Acquire) != tasks.len() {
                        assert!(
                            began.elapsed().as_secs() < 30,
                            "frame {frame}, {workers} workers: {} of {} tasks ended, bits {:#x}",
                            ENDED.load(Ordering::Acquire),
                            tasks.len(),
                            LIGHT_IN_FLIGHT.load(Ordering::Acquire),
                        );
                        std::thread::yield_now();
                    }
                    assert_eq!(PARTS_RUN.load(Ordering::Acquire), if four_way { 0x0101_0101 } else { 0x0001_0101 });
                    assert_eq!(TOO_EARLY.load(Ordering::Acquire), 0, "frame {frame}");
                    assert_eq!(LIGHT_IN_FLIGHT.load(Ordering::Acquire), 0);
                    assert_eq!(LIGHT_QUEUED.load(Ordering::Acquire), 0);
                }
            });
            SPLIT_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            SPLIT_3WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            SPLIT_4WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
        }

        pub(super) fn make() -> usize {
            let base = fake_image(0x9C3_C000);
            let function = |rva: usize, f: usize| {
                // mov rax, f; jmp rax
                let mut code = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0];
                code[2..10].copy_from_slice(&f.to_le_bytes());
                poke(base, rva, &code);
            };
            function(0x5930, set_event as *const () as usize);
            function(0x4E9_B640, lock as *const () as usize);
            function(0x43C_4370, exec_task as *const () as usize);
            base
        }

        /// Whether the queue's order holds: no part stands before one it waits for.
        pub(super) fn queued_in_order(base: usize) -> bool {
            let Some(order) = LightingOrder::current() else { return true };
            // SAFETY: the made-up title's queue, which no worker touches now.
            let phases: Vec<usize> = unsafe {
                let read = word(base, READ).read_volatile() as usize;
                (0..word(base, COUNT).read_volatile() as usize)
                    .map(|j| *(((base + RING) as *const usize).add((read + 1 + j) % 128).read() as *const usize))
                    .collect()
            };
            (0..phases.len()).all(|i| phases[i + 1..].iter().all(|&later| !order.waits_for(phases[i], later)))
        }

        /// One frame's queue, by hand: filled, put in order, then taken task by task with
        /// nobody running them, so every pick meets the weights and credits of its own.
        pub(super) fn order_holds_at_every_pop(base: usize, rounds: usize) {
            let state = [0u64; 0x260 / 8];
            // SAFETY: as in `record`.
            unsafe { ((base + 0x08FD_C570) as *mut usize).write(state.as_ptr() as usize) };
            let mut seed = 0xFEED_FACE_CAFE_BEEFu64;
            for round in 0..rounds {
                let workers = 6 + round as u32 % 3;
                LPT_THREADS.store(workers, Ordering::Release);
                LPT_WAVE_POPS.store(0, Ordering::Release);
                INITIAL_HOISTS.store(0, Ordering::Release);
                // Hoists of the last wave that still run: from all the room to none.
                ACTIVE_DYN_HOISTED.store(chance(&mut seed, u64::from(workers) + 1) as u32, Ordering::Release);
                let n = 6 + chance(&mut seed, 40) as usize;
                let phases: Vec<_> = (0..n).map(|k| fake_phase(base + 0x1000 + 0x40 * k, 40 + k as u32)).collect();
                let lighting = fake_phase(base + 0x015B_4AA0, 1);
                let mut ring: Vec<usize> = phases.iter().map(|p| at(p)).collect();
                ring.insert(chance(&mut seed, n as u64 + 1) as usize, at(&lighting));
                let mut list = FakeList::new(&ring);
                for cell in &LPT_EMA_US {
                    cell.store(chance(&mut seed, 12_000) as u32, Ordering::Relaxed);
                }
                assert!(inject_lighting_split(list.at(), base).2);
                SPLIT_3WAY_ACTIVE_THIS_FRAME.store(true, Ordering::Release);
                SPLIT_4WAY_ACTIVE_THIS_FRAME.store(true, Ordering::Release);
                let mut wanted = list.phases();
                let tasks: Vec<Box<[usize; 1]>> = wanted.iter().map(|&phase| Box::new([phase])).collect();
                // SAFETY: as above.
                unsafe {
                    let start = chance(&mut seed, 128) as u32;
                    word(base, READ).write_volatile(start);
                    word(base, WRITE).write_volatile((start + tasks.len() as u32) % 128);
                    word(base, COUNT).write_volatile(tasks.len() as u32);
                    for (j, task) in tasks.iter().enumerate() {
                        ((base + RING) as *mut usize).add((start as usize + 1 + j) % 128).write(task.as_ptr() as usize);
                    }
                }
                for _ in 0..workers {
                    lpt_defer_wake(1);
                }
                lpt_lock_and_wake(0);
                unlock();
                let mut taken = Vec::new();
                while taken.len() < tasks.len() {
                    assert!(queued_in_order(base), "round {round}, after {} pops", taken.len());
                    if chance(&mut seed, 2) == 0 {
                        release_credit(&ACTIVE_DYN_HOISTED);
                    }
                    lpt_worker_lock_and_pick(0);
                    // SAFETY: as above.
                    let phase = unsafe {
                        let read = (word(base, READ).read_volatile() + 1) % 128;
                        word(base, READ).write_volatile(read);
                        word(base, COUNT).write_volatile(word(base, COUNT).read_volatile() - 1);
                        *(((base + RING) as *const usize).add(read as usize).read() as *const usize)
                    };
                    unlock();
                    TLS_DYN_HOISTED.with(|c| c.set(false));
                    let kind = classify_exec_phase(phase, if phase == at(&lighting) { 0x015B_4AA0 } else { 0 }, 0);
                    LIGHT_QUEUED.fetch_and(!split_part_bits(kind).0, Ordering::AcqRel);
                    taken.push(phase);
                }
                let place = |phase: usize| taken.iter().position(|&p| p == phase).unwrap();
                let (a1, a2) = (place(at(&lighting)), place(PART_A2_PHASE.addr()));
                let (b, c) = (place(PART_B_PHASE.addr()), place(PART_C_PHASE.addr()));
                assert!(a2 < b && a2 < c && a1 < c, "round {round}: A1 {a1}, A2 {a2}, B {b}, C {c}");
                assert_eq!(LIGHT_QUEUED.load(Ordering::Acquire), 0);
                taken.sort_unstable();
                wanted.sort_unstable();
                assert_eq!(taken, wanted, "every task once");
                LIGHT_IN_FLIGHT.store(0, Ordering::Release);
            }
            SPLIT_3WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            SPLIT_4WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
            ACTIVE_DYN_HOISTED.store(0, Ordering::Release);
            // SAFETY: as above; `record` goes on from an empty queue.
            unsafe { word(base, WRITE).write_volatile(word(base, READ).read_volatile()) };
        }
    }

    /// The hooks of the queue and of the workers themselves, on a made-up title's queue, with 6,
    /// 7 and 8 recording threads. One test, for they share the scheduler's statics.
    #[test]
    fn frames_split_in_parts_end_with_6_7_and_8_workers() {
        let _one = LIGHT_SYNC_TEST.lock().unwrap_or_else(|e| e.into_inner());
        assert!(a2_first_enabled() && c_after_a1_enabled() && lighting_3way_sync() == ThreeWaySync::Past46);
        assert_eq!(LIGHT_IN_FLIGHT.load(Ordering::Acquire), 0);
        let base = fake_title::make();
        LPT_BASE.store(base, Ordering::Release);
        CREDIT_HOOKS_READY.store(true, Ordering::Release);
        SPLIT_3WAY_INSTALLED.store(true, Ordering::Release);
        SPLIT_4WAY_INSTALLED.store(true, Ordering::Release);
        fake_title::order_holds_at_every_pop(base, 3_000);
        for workers in [6, 7, 8] {
            for four_way in [true, false] {
                fake_title::record(base, workers, 400, four_way);
            }
        }
        SPLIT_3WAY_INSTALLED.store(false, Ordering::Release);
        SPLIT_4WAY_INSTALLED.store(false, Ordering::Release);
        CREDIT_HOOKS_READY.store(false, Ordering::Release);
        LPT_BASE.store(0, Ordering::Release);
    }
}
