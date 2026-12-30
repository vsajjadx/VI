//! Native PC actions of build 1.0.2.1 (`[suspect] native_actions`, off unless asked): what the title can do and a
//! gamepad has no button for, sent to the title's own controls beside the pad that keyboard and mouse make. Ported
//! from VIctory Suspect 1.2.0 (`native_actions.rs`).
//!
//! The title's per-frame input update (`0x142232ff0`) is hooked. There the control system (`0x41c9310(0)`) is
//! subscribed to the title's keyboard and mouse device (`0x9ab1bc0`) and these actions are wired to sources of
//! our own on it:
//! - switch shoulder: `INPUT_SWITCH_SHOULDER`
//! - dive: `INPUT_DIVE`
//! - quick throw: `INPUT_QUICK_THROW_AIM`, `INPUT_DETONATE`, `INPUT_SCOPED_DETONATE`
//! - vehicle aim, from the driver's seat with keyboard driving: `INPUT_VEH_CAR_AIM`, `INPUT_VEH_BOAT_AIM`
//! - the mouse wheel on foot: `INPUT_NEXT_WEAPON` / `INPUT_PREV_WEAPON` (PC only: their mappings are created
//!   through `0x1405630`, beside `INPUT_JUMP`'s), and in the weapon wheel `INPUT_HUD_QUICK_SELECT_NEXT_ITEM` /
//!   `_PREV_ITEM`
//!
//! The player's key bindings come first: a key they use does nothing here, and the wheel stays the pad's until the
//! title has the two weapon actions.
//!
//! Every mapping patch clones its own source set (and per-entry `states` array for `CLASS_PLAIN`) via the game's
//! allocator (`0x4d9c140`) without mutating shared sets and without allocating unused `results` buffers.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use suspect_loader::callhook::{self, Regs};

use super::super::{mouse, script};
use super::{minigame, play};
use crate::settings::own;
use crate::vehicle::Seat;

// ---------------------------------------------------------------------------
// Verified RVAs and function prologues for build 1.0.2.1
// ---------------------------------------------------------------------------

const INPUT_UPDATE: usize = 0x0223_2ff0;
const INPUT_UPDATE_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x48];

const SUBSCRIBE: usize = 0x041c_9310;
const SUBSCRIBE_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x80];

const LOCK_FN: usize = 0x0000_4b40;
const LOCK_FN_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57];

const UNLOCK_FN: usize = 0x04d9_dab0;
const UNLOCK_FN_PROLOGUE: [u8; 6] = [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10];

const GAME_ALLOC: usize = 0x04d9_c140;
const GAME_ALLOC_PROLOGUE: [u8; 6] = [0x48, 0x89, 0xc8, 0x48, 0x89, 0xd1];

const MAP_FIND_INSERT: usize = 0x0509_1ff0;
const MAP_FIND_INSERT_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54];

const LIST_APPEND: usize = 0x001d_69d0;
const LIST_APPEND_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57];

const MAPPING_CTOR: usize = 0x0140_5630;
const MAPPING_CTOR_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48];

const MAPPING_SET_ACTIVE: usize = 0x001d_6990;
const MAPPING_SET_ACTIVE_PROLOGUE: [u8; 6] = [0x88, 0x51, 0x41, 0x8b, 0x41, 0x1c];

const KBM_SET_SOURCE: usize = 0x00a7_5a50;
const KBM_SET_SOURCE_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x70];

const PROLOGUES: [(&str, usize, &[u8]); 10] = [
    ("INPUT_UPDATE", INPUT_UPDATE, &INPUT_UPDATE_PROLOGUE),
    ("SUBSCRIBE", SUBSCRIBE, &SUBSCRIBE_PROLOGUE),
    ("LOCK_FN", LOCK_FN, &LOCK_FN_PROLOGUE),
    ("UNLOCK_FN", UNLOCK_FN, &UNLOCK_FN_PROLOGUE),
    ("GAME_ALLOC", GAME_ALLOC, &GAME_ALLOC_PROLOGUE),
    ("MAP_FIND_INSERT", MAP_FIND_INSERT, &MAP_FIND_INSERT_PROLOGUE),
    ("LIST_APPEND", LIST_APPEND, &LIST_APPEND_PROLOGUE),
    ("MAPPING_CTOR", MAPPING_CTOR, &MAPPING_CTOR_PROLOGUE),
    ("MAPPING_SET_ACTIVE", MAPPING_SET_ACTIVE, &MAPPING_SET_ACTIVE_PROLOGUE),
    ("KBM_SET_SOURCE", KBM_SET_SOURCE, &KBM_SET_SOURCE_PROLOGUE),
];

/// Control system globals (RVAs from image base).
const SYSTEM_LOCK: usize = 0x0ab7_7b98;
const CONTROLS_COUNT: usize = 0x0ab7_7bd4;
pub(super) const CONTROL_SIZE: usize = 0x160;
const SOURCES_CAP: usize = 0x0ab7_7e80;
const SUB_SLOTS: usize = 0x0ab7_a0c0;
const KBM_DEVICE: usize = 0x09ab_1bc0;

/// Mapping class vtable RVAs.
const CLASS_PLAIN: u64 = 0x065b_4c80;
const CLASS_STEPS: u64 = 0x065b_4e00;
const CLASS_THRESHOLD: u64 = 0x065b_4f20;

/// Sentinel for "no second source" in a 12-byte mapping source entry.
const NO_SOURCE: u32 = 0xf000;

/// Button copy sources (`0x1020..=0x1027`) and analog combo sources (`0x2200..=0x2207`).
/// Never overlaps `0x1040`/`0x1041` (cursor buttons).
const BUTTON_SRC_BASE: u32 = 0x1020;
const COMBO_SRC_BASE: u32 = 0x2200;

/// How often (in input-update frames, ~60 Hz) to scan for newly created context mappings.
const SCAN_CADENCE: u64 = 30;

/// Logical action slots.
const SLOT_WHEEL_NEXT_FOOT: usize = 0;
const SLOT_WHEEL_PREV_FOOT: usize = 1;
const SLOT_WHEEL_NEXT_HUD: usize = 2;
const SLOT_WHEEL_PREV_HUD: usize = 3;
const SLOT_QUICK_THROW: usize = 4;
const SLOT_SWITCH_SHOULDER: usize = 5;
const SLOT_DIVE: usize = 6;
const SLOT_VEHICLE_AIM: usize = 7;
const SLOT_COUNT: usize = 8;

const HASH_JUMP: u32 = joaat("INPUT_JUMP");

/// Existing-mapping actions to patch: `(control_hash, slot, label)`.
const PATCH_TARGETS: [(u32, usize, &str); 9] = [
    patch(SLOT_WHEEL_NEXT_HUD, "INPUT_HUD_QUICK_SELECT_NEXT_ITEM"),
    patch(SLOT_WHEEL_PREV_HUD, "INPUT_HUD_QUICK_SELECT_PREV_ITEM"),
    patch(SLOT_QUICK_THROW, "INPUT_QUICK_THROW_AIM"),
    patch(SLOT_QUICK_THROW, "INPUT_DETONATE"),
    patch(SLOT_QUICK_THROW, "INPUT_SCOPED_DETONATE"),
    patch(SLOT_SWITCH_SHOULDER, "INPUT_SWITCH_SHOULDER"),
    patch(SLOT_DIVE, "INPUT_DIVE"),
    patch(SLOT_VEHICLE_AIM, "INPUT_VEH_CAR_AIM"),
    patch(SLOT_VEHICLE_AIM, "INPUT_VEH_BOAT_AIM"),
];

/// PC-only controls with no console mapping: created via `MAPPING_CTOR` and kept
/// active alongside `INPUT_JUMP`.
const CREATED_TARGETS: [(u32, usize, &str); 2] = [
    patch(SLOT_WHEEL_NEXT_FOOT, "INPUT_NEXT_WEAPON"),
    patch(SLOT_WHEEL_PREV_FOOT, "INPUT_PREV_WEAPON"),
];

const fn patch(slot: usize, name: &'static str) -> (u32, usize, &'static str) {
    (joaat(name), slot, name)
}

/// The title's name hash (Jenkins one-at-a-time, ASCII-lowercased).
pub(super) const fn joaat(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        h = h.wrapping_add(bytes[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

const fn button_src(slot: usize) -> u32 {
    BUTTON_SRC_BASE + slot as u32
}

const fn combo_src(slot: usize) -> u32 {
    COMBO_SRC_BASE + slot as u32
}

/// A pad source (`0x3000..=0x3013`).
fn is_pad(src: u32) -> bool {
    (0x3000..=0x3013).contains(&src)
}

/// A pad stick source (`0x3010..=0x3013`).
fn is_stick(src: u32) -> bool {
    (0x3010..=0x3013).contains(&src)
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

fn target_for_hash(hash: u32) -> Option<(usize, &'static str)> {
    PATCH_TARGETS.iter().find(|&&(h, _, _)| h == hash).map(|&(_, slot, label)| (slot, label))
}

// ---------------------------------------------------------------------------
// Scroll-wheel pulse timer (100 ms press + 60 ms release gap)
// ---------------------------------------------------------------------------

const WHEEL_DELTA: i32 = 120;
const WHEEL_HOLD_MS: u64 = 100;
const WHEEL_GAP_MS: u64 = 60;
const WHEEL_QUEUE_MAX: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelDir {
    Up,
    Down,
}

#[derive(Default)]
struct WheelPulse {
    rest: i32,
    queue: VecDeque<WheelDir>,
    active: Option<(WheelDir, u64)>,
    free_at: u64,
}

impl WheelPulse {
    fn scroll(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        // Reversing scroll direction drops fractional remainder and opposite-direction backlog.
        if self.rest != 0 && (delta < 0) != (self.rest < 0) {
            self.rest = 0;
        }
        let dir = if delta > 0 { WheelDir::Up } else { WheelDir::Down };
        if self.queue.front().is_some_and(|&queued| queued != dir) {
            self.queue.clear();
        }
        self.rest = self.rest.saturating_add(delta);
        let notches = (self.rest / WHEEL_DELTA).unsigned_abs() as usize;
        self.rest %= WHEEL_DELTA;
        for _ in 0..notches {
            if self.queue.len() < WHEEL_QUEUE_MAX {
                self.queue.push_back(dir);
            }
        }
    }

    fn poll(&mut self, now_ms: u64) -> Option<WheelDir> {
        if let Some((dir, until)) = self.active {
            if now_ms < until {
                return Some(dir);
            }
            self.active = None;
            self.free_at = until + WHEEL_GAP_MS;
        }
        if now_ms >= self.free_at
            && let Some(dir) = self.queue.pop_front()
        {
            self.active = Some((dir, now_ms + WHEEL_HOLD_MS));
            return Some(dir);
        }
        None
    }
}

fn wheel_pulse() -> MutexGuard<'static, WheelPulse> {
    static PULSE: OnceLock<Mutex<WheelPulse>> = OnceLock::new();
    super::super::lock(PULSE.get_or_init(Default::default))
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// A turn of the wheel in play (`WM_MOUSEWHEEL` counts, up positive): `true` when the title's own weapon actions
/// take it. Otherwise it is the pad's.
pub(in super::super) fn take_wheel(delta: i32) -> bool {
    if BASE.load(Ordering::Acquire) == 0
        || !KBM_SUBSCRIBED.load(Ordering::Acquire)
        || !own::on("native_wheel")
        || !play::in_world()
    {
        return false;
    }
    let slots = wheel_slots(play::wheel_open(), crate::vehicle::seat(), ON_FOOT_ACTIVE.load(Ordering::Acquire));
    if !slots.is_some_and(|slots| slots.into_iter().all(slot_bound)) {
        return false;
    }
    wheel_pulse().scroll(delta);
    true
}

/// The actions a turn of the wheel goes to (next, previous). On foot only while the title has them `active`: where it
/// takes no jump (swimming, on a ladder) it takes no weapon change either, and the pad's d-pad is what is left.
fn wheel_slots(wheel_open: bool, seat: Seat, active: bool) -> Option<[usize; 2]> {
    if wheel_open {
        Some([SLOT_WHEEL_NEXT_HUD, SLOT_WHEEL_PREV_HUD])
    } else {
        (seat == Seat::None && active).then_some([SLOT_WHEEL_NEXT_FOOT, SLOT_WHEEL_PREV_FOOT])
    }
}

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The native actions are on: the hook does more than look at the minigames ([`super::minigame`]).
static ACTIONS: AtomicBool = AtomicBool::new(false);
static KBM_SUBSCRIBED: AtomicBool = AtomicBool::new(false);
static FRAME_COUNT: AtomicU64 = AtomicU64::new(0);
static FORCE_RESCAN: AtomicBool = AtomicBool::new(false);
/// The two mappings made for the wheel on foot are active, as `INPUT_JUMP` is ([`sync_created_mappings`]).
static ON_FOOT_ACTIVE: AtomicBool = AtomicBool::new(false);
static SLOT_USES_BUTTON: [AtomicBool; SLOT_COUNT] = [const { AtomicBool::new(false) }; SLOT_COUNT];
static SLOT_USES_COMBO: [AtomicBool; SLOT_COUNT] = [const { AtomicBool::new(false) }; SLOT_COUNT];
static SLOT_BTN_STATE: [AtomicU32; SLOT_COUNT] = [const { AtomicU32::new(0) }; SLOT_COUNT];
static SLOT_COMBO_STATE: [AtomicU32; SLOT_COUNT] = [const { AtomicU32::new(0) }; SLOT_COUNT];

fn slot_bound(slot: usize) -> bool {
    SLOT_USES_BUTTON[slot].load(Ordering::Acquire) || SLOT_USES_COMBO[slot].load(Ordering::Acquire)
}

/// Created PC-only mapping entry.
struct CreatedMap {
    hash: u32,
    slot: usize,
    mapping: u64,
    label: &'static str,
}

/// Mutable state owned exclusively by the `input_update` thread (guarded by `Mutex`
/// for Rust soundness, never contended in practice).
#[derive(Default)]
struct EngineState {
    /// Cached control indices populated once controls exist.
    controls_ptr: u64,
    jump_ctl: Option<u16>,
    // Indexed by control id, refreshed only when the array changes.
    wanted: Vec<bool>,
    target_indices: Vec<usize>,
    /// Mapping address -> our patched `new_set` pointer, so each mapping is patched once
    /// and a recycled heap address with a fresh game set is safely detected and re-patched.
    patched: HashMap<u64, u64>,
    /// Actions already logged once on first patch.
    logged_hashes: Vec<u32>,
    /// Created PC-only mappings (`INPUT_NEXT_WEAPON`, `INPUT_PREV_WEAPON`).
    created: Vec<CreatedMap>,
    /// Whether all KBM source records (`0x1020..`, `0x2200..`) have been pre-registered.
    sources_registered: bool,
}

fn engine_state() -> MutexGuard<'static, EngineState> {
    static STATE: OnceLock<Mutex<EngineState>> = OnceLock::new();
    super::super::lock(STATE.get_or_init(Default::default))
}

/// Hooks the title's input update when the native actions are on, or the minigames are looked for
/// ([`super::minigame`]), and keyboard and mouse can play.
///
/// # Safety
/// `base` is the mapped image of build 1.0.2.1 and no title thread runs yet.
pub(super) unsafe fn install(base: usize) {
    let actions = own::on("native_actions");
    if !actions && !minigame::wanted() {
        return;
    }
    if mouse::controls_mode() == mouse::ControlsMode::Pad || script::physical_input_locked() {
        if actions {
            tracing::info!("native actions: off, keyboard and mouse are not used");
        }
        return;
    }
    for (name, rva, expected) in PROLOGUES {
        // SAFETY: inside the mapped image of the build (the caller).
        let actual = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) };
        if actual != expected {
            tracing::warn!(func = name, rva = format_args!("{rva:#x}"), "native actions: prologue mismatch; not installed");
            return;
        }
    }
    ACTIONS.store(actions, Ordering::Release);
    BASE.store(base, Ordering::Release);
    // SAFETY: prologue verified above; `INPUT_UPDATE` runs on the title's input-update thread.
    match unsafe { callhook::hook_entry(base + INPUT_UPDATE, &INPUT_UPDATE_PROLOGUE, input_update) } {
        Ok(()) if actions => tracing::info!(
            wheel = own::on("native_wheel"),
            minigames = minigame::wanted(),
            "native actions: input update hooked"
        ),
        Ok(()) => tracing::info!("minigames: input update watched, the mouse serves the right stick there"),
        Err(e) => {
            BASE.store(0, Ordering::Release);
            tracing::warn!(error = %e, "native actions: failed to hook input update; off");
        }
    }
}

// ---------------------------------------------------------------------------
// Input-update hook (runs on the game's own input-update thread)
// ---------------------------------------------------------------------------

/// The control system's own lock, held around control/source-map reads & patches.
pub(super) struct SystemLock(usize);

impl SystemLock {
    /// # Safety
    /// `base` is the image of build 1.0.2.1, and this thread does not hold the lock.
    pub(super) unsafe fn hold(base: usize) -> Self {
        // SAFETY: verified `LOCK_FN` prologue; the lock object is the build's.
        unsafe {
            let lock: extern "win64" fn(usize) = std::mem::transmute(base + LOCK_FN);
            lock(base + SYSTEM_LOCK);
        }
        Self(base)
    }
}

impl Drop for SystemLock {
    fn drop(&mut self) {
        // SAFETY: verified `UNLOCK_FN` prologue; held since `hold`.
        unsafe {
            let unlock: extern "win64" fn(usize) = std::mem::transmute(self.0 + UNLOCK_FN);
            unlock(self.0 + SYSTEM_LOCK);
        }
    }
}

unsafe extern "C" fn input_update(_regs: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        // Before the keyboard's own part, which waits until the title has subscribed to it.
        if minigame::wanted() {
            // SAFETY: the build's image, on the title's input-update thread.
            unsafe { minigame::watch(base) };
        }
        if !ACTIONS.load(Ordering::Acquire) {
            return;
        }
        // SAFETY: verified RVAs for this build on the title's input-update thread.
        unsafe { subscribe_keyboard(base) };
        if !KBM_SUBSCRIBED.load(Ordering::Acquire) {
            return;
        }
        let frame = FRAME_COUNT.fetch_add(1, Ordering::Relaxed);
        let due_scan = FORCE_RESCAN.swap(false, Ordering::AcqRel) || frame % SCAN_CADENCE == 0;
        // SAFETY: as above, under the control system's own lock.
        unsafe {
            let _held = SystemLock::hold(base);
            let mut st = engine_state();
            let changed = update_control_indices(base as u64, &mut st);
            if (due_scan || changed)
                && let Some((count, cptr)) = controls_header(base as u64)
            {
                let candidates = collect_target_mappings(base as u64, count, cptr, &st);
                bind_actions(base, &mut st, count, cptr, &candidates);
            }
            ON_FOOT_ACTIVE.store(sync_created_mappings(base, &st), Ordering::Release);
        }
        let pressed = pressed_slots();
        // SAFETY: verified `KBM_SET_SOURCE` & `KBM_DEVICE` on the input-update thread.
        unsafe { feed_slots(base, &pressed) };
    });
}

/// Subscribes the title's control system to KBM device index `0` once a pad (`1..0x20`)
/// is present in one of the 8 subscription slots.
unsafe fn subscribe_keyboard(base: usize) {
    let slots: [u8; 8] = std::array::from_fn(|n| unsafe {
        ((base + SUB_SLOTS + n * 0x30 + 0x28) as *const u8).read_volatile()
    });
    let pad = slots.iter().any(|s| (1..0x20).contains(s));
    if pad && slots.contains(&0) {
        if !KBM_SUBSCRIBED.swap(true, Ordering::AcqRel) {
            FORCE_RESCAN.store(true, Ordering::Release);
            tracing::info!(?slots, "native actions: KBM device subscribed to control system");
        }
        return;
    }
    if KBM_SUBSCRIBED.swap(false, Ordering::AcqRel) {
        ON_FOOT_ACTIVE.store(false, Ordering::Release);
        for state in SLOT_BTN_STATE.iter().chain(&SLOT_COMBO_STATE) {
            state.store(0, Ordering::Relaxed);
        }
        tracing::info!(?slots, "native actions: KBM subscription reset by game; re-subscribing");
    }
    if !pad {
        return;
    }
    // SAFETY: verified `SUBSCRIBE` prologue; idempotent in the engine.
    let sub: extern "win64" fn(u8) = unsafe { std::mem::transmute(base + SUBSCRIBE) };
    sub(0);
}

// ---------------------------------------------------------------------------
// Control-index cache
// ---------------------------------------------------------------------------

/// Reads `(count, ptr)` of the title's controls array (`CONTROLS_COUNT`).
///
/// # Safety
/// `base` is the image of build 1.0.2.1, its control system locked.
pub(super) unsafe fn controls_header(base: u64) -> Option<(usize, u64)> {
    let hdr = (base as usize + CONTROLS_COUNT) as *const u8;
    let count = unsafe { hdr.cast::<u32>().read_unaligned() } as usize;
    let cptr = unsafe { hdr.add(4).cast::<u64>().read_unaligned() };
    if count == 0 || count >= 100_000 || !ptr_ok(cptr) {
        return None;
    }
    Some((count, cptr))
}

/// The address of the field at `offset` of control `idx`.
pub(super) fn control_at(cptr: u64, idx: usize, offset: u64) -> u64 {
    cptr + (idx * CONTROL_SIZE) as u64 + offset
}

/// # Safety
/// `idx` is one of the controls at `cptr`.
pub(super) unsafe fn control_hash(cptr: u64, idx: usize) -> u32 {
    unsafe { (control_at(cptr, idx, 0x128) as *const u32).read_unaligned() }
}

/// Which controls are ours is constant while the control table stays the same.
unsafe fn update_control_indices(base: u64, st: &mut EngineState) -> bool {
    let (count, cptr) = unsafe { controls_header(base) }.unwrap_or_default();
    if st.controls_ptr == cptr && st.wanted.len() == count {
        return false;
    }
    st.controls_ptr = cptr;
    st.wanted.clear();
    st.target_indices.clear();
    st.jump_ctl = None;
    for i in 0..count {
        let h = unsafe { control_hash(cptr, i) };
        if h == HASH_JUMP {
            st.jump_ctl = u16::try_from(i).ok();
        }
        let wanted = h == HASH_JUMP || target_for_hash(h).is_some();
        st.wanted.push(wanted);
        if wanted {
            st.target_indices.push(i);
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Surgical mapping patcher & PC-only created mappings (held under SYSTEM_LOCK)
// ---------------------------------------------------------------------------

unsafe fn record_value(
    find_insert: extern "win64" fn(usize, *mut u8, *const u32) -> usize,
    base: usize,
    key: u32,
) -> Option<u64> {
    let mut out = [0u8; 0x40];
    find_insert(base + SOURCES_CAP, out.as_mut_ptr(), &key);
    let gbase = u64::from_le_bytes(out[0..8].try_into().ok()?);
    let idx = u64::from(u32::from_le_bytes(out[0xc..0x10].try_into().ok()?));
    if !ptr_ok(gbase) {
        return None;
    }
    let val = gbase + (idx >> 4) * 0x790 + (idx & 0xf) * 0x78 + 0x18;
    if !ptr_ok(val - 8) {
        return None;
    }
    let stored = unsafe { ((val - 8) as *const u32).read_unaligned() };
    (stored == key).then_some(val)
}

unsafe fn list_has(list: u64, m: u64) -> bool {
    if !ptr_ok(list) {
        return true; // unreadable: never append
    }
    let n = unsafe { ((list + 4) as *const u32).read_unaligned() } as usize;
    let p = unsafe { ((list + 8) as *const u64).read_unaligned() };
    if n == 0 {
        return false;
    }
    if n > 4096 || !ptr_ok(p) {
        return true;
    }
    (0..n).any(|q| unsafe { ((p + (q * 8) as u64) as *const u64).read_unaligned() } == m)
}

/// Reads `(groups, ptr)` of the source map (`SOURCES_CAP`).
///
/// # Safety
/// `base` is the image of build 1.0.2.1, its control system locked.
pub(super) unsafe fn sources_header(base: u64) -> Option<(usize, u64)> {
    let hdr = (base as usize + SOURCES_CAP) as *const u8;
    // SAFETY: the build's source map header.
    let (groups, gptr) = unsafe {
        ((hdr.cast::<u32>().read_unaligned() & 0x0fff_ffff) as usize, hdr.add(8).cast::<u64>().read_unaligned())
    };
    (groups != 0 && groups < 4096 && ptr_ok(gptr)).then_some((groups, gptr))
}

/// Calls `visit` with each mapping listed under a pad source (`0x3000..=0x3013`) of the source map, with the
/// index of its control, until it returns `true`.
unsafe fn visit_pad_mappings(base: u64, mut visit: impl FnMut(u64, usize) -> bool) {
    // SAFETY: the caller's.
    unsafe {
        if let Some((groups, gptr)) = sources_header(base) {
            visit_sources(groups, gptr, |_, mapping, ctl| visit(mapping, ctl));
        }
    }
}

/// The same for a map of `groups` groups at `gptr`, with the source too.
///
/// # Safety
/// A source map of the title's, its control system locked.
pub(super) unsafe fn visit_sources(groups: usize, gptr: u64, mut visit: impl FnMut(u32, u64, usize) -> bool) {
    // SAFETY: the caller's map; every pointer checked before it is read through.
    unsafe {
        for g in 0..groups {
            let blk = gptr + (g * 0x790) as u64;
            for j in 0..16u64 {
                if ((blk + j) as *const u8).read() >= 0x80 {
                    continue;
                }
                let rec = blk + 0x10 + j * 0x78;
                let source = (rec as *const u32).read_unaligned();
                if !is_pad(source) {
                    continue;
                }
                for (cnt_off, ptr_off) in [(0x0cu64, 0x10u64), (0x1cu64, 0x20u64)] {
                    let n = ((rec + cnt_off) as *const u32).read_unaligned() as usize;
                    let p = ((rec + ptr_off) as *const u64).read_unaligned();
                    if n == 0 || n > 256 || !ptr_ok(p) {
                        continue;
                    }
                    for q in 0..n {
                        let m = ((p + (q * 8) as u64) as *const u64).read_unaligned();
                        if ptr_ok(m) && visit(source, m, usize::from(((m + 0x18) as *const u16).read_unaligned())) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// The mappings of a control's own list.
unsafe fn control_mappings(cptr: u64, idx: usize) -> Vec<u64> {
    let obj = cptr + (idx * CONTROL_SIZE) as u64;
    // SAFETY: a control of the table (the caller), its list checked.
    unsafe {
        let n = ((obj + 4) as *const u32).read_unaligned() as usize;
        let mptr = ((obj + 8) as *const u64).read_unaligned();
        if n == 0 || n > 16 || !ptr_ok(mptr) {
            return Vec::new();
        }
        (0..n)
            .map(|k| ((mptr + (k * 8) as u64) as *const u64).read_unaligned())
            .filter(|&m| ptr_ok(m))
            .collect()
    }
}

/// # Safety
/// `m` is a mapping of the title's.
pub(super) unsafe fn mapping_active(m: u64) -> bool {
    unsafe { ((m + 0x41) as *const u8).read() == 1 }
}

/// Collects candidate mapping pointers from target controls' own lists AND from
/// pad-source records, which list the mappings of contexts.
unsafe fn collect_target_mappings(base: u64, count: usize, cptr: u64, st: &EngineState) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::with_capacity(64);
    // The target index cache was built under this lock.
    for &i in st.target_indices.iter().filter(|&&i| i < count) {
        for m in unsafe { control_mappings(cptr, i) } {
            if !out.contains(&m) {
                out.push(m);
            }
        }
    }
    unsafe {
        visit_pad_mappings(base, |m, ctl| {
            if ctl < count && st.wanted.get(ctl) == Some(&true) && !out.contains(&m) {
                out.push(m);
            }
            false
        });
    }
    out
}

/// Mirrors an already-active mapping `m` (`+0x41 == 1`) onto `new_src`'s record list A/B
/// wherever `m` is currently listed under any of its original pad sources (`0x3000..=0x3013`).
unsafe fn mirror_active_listing(
    find_insert: extern "win64" fn(usize, *mut u8, *const u32) -> usize,
    append: extern "win64" fn(usize, usize, usize),
    base: usize,
    m: u64,
    orig_entries: &[(u32, u32, u32)],
    new_src: u32,
) {
    let Some(kval) = (unsafe { record_value(find_insert, base, new_src) }) else {
        return;
    };
    for &(pad_src, _, _) in orig_entries.iter().filter(|entry| is_pad(entry.0)) {
        let Some(pval) = (unsafe { record_value(find_insert, base, pad_src) }) else {
            continue;
        };
        for which in 0..2u64 {
            let p_list = pval + which * 0x10;
            let k_list = kval + which * 0x10;
            if unsafe { list_has(p_list, m) && !list_has(k_list, m) } {
                append(kval as usize, k_list as usize, m as usize);
            }
        }
    }
}

/// The context (and its stamp) of the active one among the mappings `cands` of control `ctl`; `None` while the title
/// has it off everywhere.
unsafe fn active_context(cands: &[u64], ctl: u16) -> Option<(u64, u8)> {
    cands.iter().find_map(|&m| {
        // SAFETY: a mapping of the title's, collected under its lock (the caller).
        let (of, owner, stamp) = unsafe {
            (
                ((m + 0x18) as *const u16).read_unaligned(),
                ((m + 0x08) as *const u64).read_unaligned(),
                ((m + 0x1a) as *const u8).read(),
            )
        };
        (of == ctl && ptr_ok(owner) && unsafe { mapping_active(m) }).then_some((owner, stamp))
    })
}

/// Patches existing mappings for our PC actions and creates mappings for the
/// two PC-only weapon-cycle controls (`INPUT_NEXT_WEAPON` / `INPUT_PREV_WEAPON`).
unsafe fn bind_actions(base: usize, st: &mut EngineState, count: usize, cptr: u64, cands: &[u64]) {
    let alloc: extern "win64" fn(usize, usize) -> usize = unsafe { std::mem::transmute(base + GAME_ALLOC) };
    let find_insert: extern "win64" fn(usize, *mut u8, *const u32) -> usize =
        unsafe { std::mem::transmute(base + MAP_FIND_INSERT) };
    let append: extern "win64" fn(usize, usize, usize) = unsafe { std::mem::transmute(base + LIST_APPEND) };

    // Register every KBM source record before using the source map to patch mappings.
    if !st.sources_registered {
        for slot in 0..SLOT_COUNT {
            for key in [button_src(slot), combo_src(slot)] {
                let mut out = [0u8; 0x40];
                find_insert(base + SOURCES_CAP, out.as_mut_ptr(), &key);
            }
        }
        st.sources_registered = true;
    }

    // 1. Patch existing mappings for our dedicated PC actions.
    let mut newly_patched = 0u32;
    for &m in cands {
        let ctl = usize::from(unsafe { ((m + 0x18) as *const u16).read_unaligned() });
        if ctl >= count {
            continue;
        }
        let hash = unsafe { control_hash(cptr, ctl) };
        let Some((slot, label)) = target_for_hash(hash) else {
            continue;
        };
        let cur_set = unsafe { ((m + 0x10) as *const u64).read_unaligned() };
        if !ptr_ok(cur_set) {
            continue;
        }
        if st.patched.get(&m) == Some(&cur_set) {
            continue;
        }

        let cap = unsafe { (cur_set as *const u32).read_unaligned() } as usize;
        let cnt = unsafe { ((cur_set + 4) as *const u32).read_unaligned() } as usize;
        let eptr = unsafe { ((cur_set + 8) as *const u64).read_unaligned() };
        if cnt == 0 || cnt > 32 || cap < cnt || !ptr_ok(eptr) {
            continue;
        }
        let mut entries: Vec<(u32, u32, u32)> = Vec::with_capacity(cnt);
        for j in 0..cnt {
            let at = eptr + (j * 12) as u64;
            let a = unsafe { (at as *const u32).read_unaligned() };
            let b = unsafe { ((at + 4) as *const u32).read_unaligned() };
            let c = unsafe { ((at + 8) as *const u32).read_unaligned() };
            entries.push((a, b, c));
        }

        let vt = unsafe { (m as *const u64).read_unaligned() }.wrapping_sub(base as u64);
        let active = unsafe { mapping_active(m) };
        let (source, kind) = match vt {
            CLASS_PLAIN => {
                let bsrc = button_src(slot);
                if entries.iter().any(|e| e.0 == bsrc || e.1 == bsrc) {
                    st.patched.insert(m, cur_set);
                    SLOT_USES_BUTTON[slot].store(true, Ordering::Release);
                    continue;
                }
                let st_cnt = unsafe { ((m + 0x4c) as *const u32).read_unaligned() } as usize;
                let st_ptr = unsafe { ((m + 0x50) as *const u64).read_unaligned() };
                let rs_cnt = unsafe { ((m + 0x2c) as *const u32).read_unaligned() } as usize;
                let owner = unsafe { ((m + 0x08) as *const u64).read_unaligned() };
                if st_cnt != cnt || rs_cnt != cnt || !ptr_ok(st_ptr) || !ptr_ok(owner) {
                    continue;
                }
                let fresh = u64::from(unsafe { ((owner + 0x10) as *const u32).read_unaligned() });
                let total = cnt + 1;
                let pad_mode = entries
                    .iter()
                    .find(|e| e.0 >= 0x3000 && !is_stick(e.0))
                    .map_or(0, |e| e.2);

                let states = alloc(8, total * 8);
                let new_set = alloc(8, 0x10 + total * 12);
                if states == 0 || new_set == 0 {
                    continue;
                }
                // SAFETY: fresh game-heap allocations; written under SYSTEM_LOCK on the
                // input-update thread. State array updated with Release fence before set ptr
                // so entry count never exceeds state array length. Result array (+0x28) is
                // intentionally left untouched (no leak, no broken button state).
                unsafe {
                    std::ptr::copy_nonoverlapping(st_ptr as *const u8, states as *mut u8, st_cnt * 8);
                    ((states + st_cnt * 8) as *mut u64).write_unaligned(fresh);

                    let hdr = new_set as *mut u32;
                    hdr.write_unaligned(total as u32);
                    hdr.add(1).write_unaligned(total as u32);
                    ((new_set + 8) as *mut u64).write_unaligned((new_set + 0x10) as u64);
                    let ents = new_set + 0x10;
                    std::ptr::copy_nonoverlapping(eptr as *const u8, ents as *mut u8, cnt * 12);
                    let extra = (ents + cnt * 12) as *mut u32;
                    extra.write_unaligned(bsrc);
                    extra.add(1).write_unaligned(NO_SOURCE);
                    extra.add(2).write_unaligned(pad_mode);

                    std::sync::atomic::fence(Ordering::Release);
                    ((m + 0x50) as *mut u64).write_volatile(states as u64);
                    ((m + 0x48) as *mut u32).write_volatile(total as u32);
                    ((m + 0x4c) as *mut u32).write_volatile(total as u32);
                    std::sync::atomic::fence(Ordering::Release);
                    ((m + 0x10) as *mut u64).write_volatile(new_set as u64);
                }
                st.patched.insert(m, new_set as u64);
                SLOT_USES_BUTTON[slot].store(true, Ordering::Release);
                (bsrc, "plain")
            }
            CLASS_STEPS | CLASS_THRESHOLD => {
                let csrc = combo_src(slot);
                if entries.iter().any(|e| e.1 == csrc) {
                    st.patched.insert(m, cur_set);
                    SLOT_USES_COMBO[slot].store(true, Ordering::Release);
                    continue;
                }
                let mut changed = false;
                let mut new_entries = entries.clone();
                for entry in &mut new_entries {
                    if entry.1 == NO_SOURCE && entry.0 >= 0x3000 && !is_stick(entry.0) {
                        entry.1 = csrc;
                        changed = true;
                    }
                }
                if !changed {
                    continue;
                }
                let new_set = alloc(8, 0x10 + cnt * 12);
                if new_set == 0 {
                    continue;
                }
                // SAFETY: same entry count so mapping's internal stage/threshold arrays stay valid.
                unsafe {
                    let hdr = new_set as *mut u32;
                    hdr.write_unaligned(cnt as u32);
                    hdr.add(1).write_unaligned(cnt as u32);
                    ((new_set + 8) as *mut u64).write_unaligned((new_set + 0x10) as u64);
                    for (j, &(a, b, c)) in new_entries.iter().enumerate() {
                        let at = (new_set + 0x10 + j * 12) as *mut u32;
                        at.write_unaligned(a);
                        at.add(1).write_unaligned(b);
                        at.add(2).write_unaligned(c);
                    }
                    std::sync::atomic::fence(Ordering::Release);
                    ((m + 0x10) as *mut u64).write_volatile(new_set as u64);
                }
                st.patched.insert(m, new_set as u64);
                SLOT_USES_COMBO[slot].store(true, Ordering::Release);
                (csrc, if vt == CLASS_STEPS { "steps" } else { "threshold" })
            }
            _ => continue,
        };
        if active {
            unsafe { mirror_active_listing(find_insert, append, base, m, &entries, source) };
        }
        newly_patched += 1;
        if !st.logged_hashes.contains(&hash) {
            st.logged_hashes.push(hash);
            tracing::info!(action = label, source = format_args!("{source:#x}"), kind, active, "native actions: bound action");
        }
    }

    // 2. Create mappings once for PC-only controls, anchored to `INPUT_JUMP`'s context. They stay in the context they
    // are made in, so not before the player is on foot in the world and that context is the one in use.
    if st.created.len() < CREATED_TARGETS.len()
        && let Some(jump_ctl) = st.jump_ctl
        && play::in_world()
        && crate::vehicle::seat() == Seat::None
    {
        if let Some((ctx, stamp)) = unsafe { active_context(cands, jump_ctl) } {
            let ctor: extern "win64" fn(usize, usize, *const u8) -> usize =
                unsafe { std::mem::transmute(base + MAPPING_CTOR) };
            for &(hash, slot, label) in &CREATED_TARGETS {
                if st.created.iter().any(|c| c.hash == hash) {
                    continue;
                }
                let Some(ctl) = (0..count).find(|&i| unsafe { control_hash(cptr, i) } == hash) else {
                    continue;
                };
                // Only create when the console build left the control without mappings.
                let existing = unsafe { ((cptr + (ctl * CONTROL_SIZE) as u64 + 4) as *const u32).read_unaligned() };
                if existing != 0 {
                    continue;
                }
                let src = button_src(slot);
                let set = alloc(8, 0x10 + 12);
                if set == 0 {
                    continue;
                }
                // SAFETY: a fresh game-heap allocation of that size.
                unsafe {
                    let h = set as *mut u32;
                    h.write_unaligned(1);
                    h.add(1).write_unaligned(1);
                    ((set + 8) as *mut u64).write_unaligned((set + 0x10) as u64);
                    let e = (set + 0x10) as *mut u32;
                    e.write_unaligned(src);
                    e.add(1).write_unaligned(NO_SOURCE);
                    e.add(2).write_unaligned(0);
                }
                let id = [ctl as u8, (ctl >> 8) as u8, stamp, 0];
                let m = ctor(ctx as usize, set, id.as_ptr()) as u64;
                if ptr_ok(m) {
                    SLOT_USES_BUTTON[slot].store(true, Ordering::Release);
                    st.created.push(CreatedMap { hash, slot, mapping: m, label });
                    tracing::info!(
                        action = label,
                        ctl = format_args!("{ctl:#x}"),
                        source = format_args!("{src:#x}"),
                        "native actions: created PC-only mapping anchored to INPUT_JUMP"
                    );
                }
            }
        }
    }

    if newly_patched > 0 {
        tracing::debug!(newly_patched, total = st.patched.len(), "native actions: mapping scan updated");
    }
}

/// Keeps created PC-only mappings (`INPUT_NEXT_WEAPON` / `INPUT_PREV_WEAPON`) active
/// whenever `INPUT_JUMP` is active, and listed under their button source while active.
/// Whether they are active now.
unsafe fn sync_created_mappings(base: usize, st: &EngineState) -> bool {
    if st.created.is_empty() {
        return false;
    }
    let Some(jump_idx) = st.jump_ctl.map(usize::from) else {
        return false;
    };
    let Some((count, cptr)) = (unsafe { controls_header(base as u64) }) else {
        return false;
    };
    if jump_idx >= count {
        return false;
    }

    // Check INPUT_JUMP's own mapping list first (fast path); if none there is active,
    // also inspect active pad-source records in case an active context mapping lives only there.
    let mut jump_active = unsafe { control_mappings(cptr, jump_idx).into_iter().any(|m| mapping_active(m)) };
    if !jump_active {
        unsafe {
            visit_pad_mappings(base as u64, |m, ctl| {
                jump_active = ctl == jump_idx && mapping_active(m);
                jump_active
            });
        }
    }

    let set_active: extern "win64" fn(usize, u8) = unsafe { std::mem::transmute(base + MAPPING_SET_ACTIVE) };
    let find_insert: extern "win64" fn(usize, *mut u8, *const u32) -> usize =
        unsafe { std::mem::transmute(base + MAP_FIND_INSERT) };
    let append: extern "win64" fn(usize, usize, usize) = unsafe { std::mem::transmute(base + LIST_APPEND) };

    for cm in &st.created {
        if unsafe { mapping_active(cm.mapping) } != jump_active {
            set_active(cm.mapping as usize, u8::from(jump_active));
            tracing::trace!(action = cm.label, active = jump_active, "native actions: synced created mapping");
        }
        if jump_active
            && let Some(val) = unsafe { record_value(find_insert, base, button_src(cm.slot)) }
            && unsafe { !list_has(val, cm.mapping) }
        {
            append(val as usize, val as usize, cm.mapping as usize);
        }
    }
    jump_active
}

// ---------------------------------------------------------------------------
// Per-frame source feeder (sends KBM events ONLY on state changes)
// ---------------------------------------------------------------------------

/// What the player asks for now, by slot.
fn pressed_slots() -> [bool; SLOT_COUNT] {
    let mut pressed = [false; SLOT_COUNT];
    let listening = mouse::mnk_enabled()
        && super::super::maps_keys()
        && !script::host_input_isolated()
        && mouse::game_window_focused()
        && !crate::settings::is_open()
        && !suspect_gpu::pipeline::holding_input()
        && play::in_world();
    if !listening {
        *wheel_pulse() = WheelPulse::default();
        return pressed;
    }
    let wheel_open = play::wheel_open();
    let (next, prev) = if wheel_open {
        (SLOT_WHEEL_NEXT_HUD, SLOT_WHEEL_PREV_HUD)
    } else {
        (SLOT_WHEEL_NEXT_FOOT, SLOT_WHEEL_PREV_FOOT)
    };
    match wheel_pulse().poll(now_ms()) {
        Some(WheelDir::Down) => pressed[next] = true,
        Some(WheelDir::Up) => pressed[prev] = true,
        None => {}
    }
    let driving = mouse::driving_now();
    let held = |key| mouse::free_key_held(own::number(key) as u8, driving);
    pressed[SLOT_QUICK_THROW] = held("native_throw_key");
    pressed[SLOT_SWITCH_SHOULDER] = held("native_shoulder_key");
    pressed[SLOT_DIVE] = held("native_dive_key");
    pressed[SLOT_VEHICLE_AIM] = driving && !wheel_open && held("native_vehicle_aim_key");
    pressed
}

unsafe fn feed_slots(base: usize, pressed: &[bool; SLOT_COUNT]) {
    // SAFETY: verified `KBM_SET_SOURCE` prologue and `KBM_DEVICE` address.
    let set: extern "win64" fn(usize, *mut f32, u32, *const u32, f32) =
        unsafe { std::mem::transmute(base + KBM_SET_SOURCE) };
    for (slot, &down) in pressed.iter().enumerate() {
        let value = if down { 1.0f32 } else { 0.0f32 };
        let sources = [
            (&SLOT_USES_BUTTON[slot], &SLOT_BTN_STATE[slot], button_src(slot), if down { 7u32 } else { 0xb }),
            (&SLOT_USES_COMBO[slot], &SLOT_COMBO_STATE[slot], combo_src(slot), 3),
        ];
        for (used, sent, source, flags) in sources {
            let mut state = f32::from_bits(sent.load(Ordering::Relaxed));
            if used.load(Ordering::Acquire) && state != value {
                set(base + KBM_DEVICE, &mut state, source, &flags, value);
                sent.store(value.to_bits(), Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joaat_matches_known_title_controls() {
        for (name, hash) in [
            ("INPUT_NEXT_WEAPON", 0xfd0f_0c2c),
            ("INPUT_PREV_WEAPON", 0xcc10_75a7),
            ("INPUT_JUMP", 0xd9d0_e1c0),
            ("INPUT_HUD_QUICK_SELECT_NEXT_ITEM", 0x1dfc_62af),
            ("INPUT_HUD_QUICK_SELECT_PREV_ITEM", 0x038a_c8cf),
            ("INPUT_QUICK_THROW_AIM", 0x2bec_bdec),
            ("INPUT_DETONATE", 0x7384_6677),
            ("INPUT_SCOPED_DETONATE", 0xf2b5_002a),
            ("INPUT_SWITCH_SHOULDER", 0x827e_9ee8),
            ("INPUT_DIVE", 0x0605_2d11),
            ("INPUT_VEH_CAR_AIM", 0x6777_b840),
            ("INPUT_VEH_BOAT_AIM", 0x92f5_f01e),
        ] {
            assert_eq!(joaat(name), hash, "{name}");
        }
        // Case-insensitive parity.
        assert_eq!(joaat("input_next_weapon"), joaat("INPUT_NEXT_WEAPON"));
        assert_eq!(target_for_hash(0x92f5_f01e), Some((SLOT_VEHICLE_AIM, "INPUT_VEH_BOAT_AIM")));
        assert_eq!(target_for_hash(HASH_JUMP), None);
    }

    #[test]
    fn wheel_pulse_holds_100ms_with_60ms_gap() {
        let mut p = WheelPulse::default();
        // Two downward notches queued.
        p.scroll(-240);
        assert_eq!(p.poll(1000), Some(WheelDir::Down));
        assert_eq!(p.poll(1050), Some(WheelDir::Down));
        assert_eq!(p.poll(1099), Some(WheelDir::Down));
        // Released at 1100 ms; stays in 60 ms gap until 1160 ms.
        assert_eq!(p.poll(1100), None);
        assert_eq!(p.poll(1159), None);
        // Second notch starts at 1160 ms and holds for 100 ms.
        assert_eq!(p.poll(1160), Some(WheelDir::Down));
        assert_eq!(p.poll(1259), Some(WheelDir::Down));
        assert_eq!(p.poll(1260), None);

        // Direction reversal clears opposite-direction backlog.
        p.scroll(-360);
        p.scroll(120);
        assert_eq!(p.poll(1400), Some(WheelDir::Up));
        assert_eq!(p.poll(1600), None);
    }

    /// The control table and source map as the title lays them out, in memory of the test's.
    #[test]
    fn candidates_come_from_the_controls_own_lists_and_the_pads_records() {
        #[repr(align(8))]
        struct Aligned<T>(T);
        const HEADERS: usize = SOURCES_CAP - CONTROLS_COUNT + 16;
        let hashes = [joaat("INPUT_DIVE"), joaat("INPUT_SPRINT"), HASH_JUMP];
        let mut mappings = Aligned([[0u8; 0x60]; 4]);
        for (mapping, ctl) in mappings.0.iter_mut().zip([0u16, 1, 2, 0]) {
            mapping[0x18..0x1a].copy_from_slice(&ctl.to_le_bytes());
        }
        mappings.0[2][0x41] = 1;
        let at = |i: usize| mappings.0[i].as_ptr() as u64;
        // The dive's own list has the first mapping; the pad's X record the other three and it again.
        let own_list = [at(0)];
        let listed = [at(1), at(2), at(3), at(0)];
        let mut controls = Aligned([[0u8; CONTROL_SIZE]; 3]);
        for (control, hash) in controls.0.iter_mut().zip(hashes) {
            control[0x128..0x12c].copy_from_slice(&hash.to_le_bytes());
        }
        controls.0[0][4..8].copy_from_slice(&1u32.to_le_bytes());
        controls.0[0][8..16].copy_from_slice(&(own_list.as_ptr() as u64).to_le_bytes());
        let mut group = Aligned([0xffu8; 0x790]);
        for (slot, source) in [(1usize, 0x3007u32), (5, 0x1020)] {
            group.0[slot] = 1;
            let rec = 0x10 + slot * 0x78;
            group.0[rec..rec + 4].copy_from_slice(&source.to_le_bytes());
            group.0[rec + 0x0c..rec + 0x10].copy_from_slice(&(listed.len() as u32).to_le_bytes());
            group.0[rec + 0x10..rec + 0x18].copy_from_slice(&(listed.as_ptr() as u64).to_le_bytes());
            group.0[rec + 0x1c..rec + 0x20].copy_from_slice(&0u32.to_le_bytes());
        }
        // The test uses image-relative offsets, even if the heap starts below CONTROLS_COUNT.
        let mut image = vec![0u8; CONTROLS_COUNT + HEADERS];
        let base = image.as_ptr() as u64;
        let headers = &mut image[CONTROLS_COUNT..];
        headers[..4].copy_from_slice(&3u32.to_le_bytes());
        headers[4..12].copy_from_slice(&(controls.0.as_ptr() as u64).to_le_bytes());
        let map = SOURCES_CAP - CONTROLS_COUNT;
        headers[map..map + 4].copy_from_slice(&1u32.to_le_bytes());
        headers[map + 8..map + 16].copy_from_slice(&(group.0.as_ptr() as u64).to_le_bytes());


        let mut st = EngineState::default();
        // SAFETY: both header RVAs point into `headers` and every array they name stays live.
        unsafe {
            assert!(update_control_indices(base, &mut st));
            assert!(!update_control_indices(base, &mut st), "the same table is not read again");
            assert_eq!((st.jump_ctl, &st.wanted[..]), (Some(2), &[true, false, true][..]));
            let (count, cptr) = controls_header(base).unwrap();
            assert_eq!(collect_target_mappings(base, count, cptr, &st), [at(0), at(2), at(3)]);
            let mut active = Vec::new();
            visit_pad_mappings(base, |m, ctl| {
                if mapping_active(m) {
                    active.push((m, ctl));
                }
                false
            });
            assert_eq!(active, [(at(2), 2)]);
        }
    }

    #[test]
    fn the_wheels_mappings_are_made_only_in_the_context_in_use() {
        #[repr(align(8))]
        struct Aligned([[u8; 0x60]; 4]);
        const JUMP: u16 = 7;
        let mut mappings = Aligned([[0; 0x60]; 4]);
        // Three of the jump's and one of another control, each in a context of its own; none active yet.
        for (i, mapping) in mappings.0.iter_mut().enumerate() {
            mapping[0x08..0x10].copy_from_slice(&(0x10_0000 + i as u64 * 0x100).to_le_bytes());
            mapping[0x18..0x1a].copy_from_slice(&if i == 1 { 3u16 } else { JUMP }.to_le_bytes());
            mapping[0x1a] = i as u8;
        }
        mappings.0[1][0x41] = 1;
        let at = [0, 1, 2, 3].map(|i| mappings.0[i].as_mut_ptr() as u64);
        // SAFETY: the test's own mappings, live and of the layout read.
        unsafe {
            assert_eq!(active_context(&at, JUMP), None, "an inactive one names no context");
            ((at[2] + 0x41) as *mut u8).write(1);
            assert_eq!(active_context(&at, JUMP), Some((0x10_0200, 2)));
            assert_eq!(active_context(&at, 9), None);
        }
    }

    #[test]
    fn the_wheel_on_foot_stays_the_pads_while_the_title_has_the_actions_off() {
        const FOOT: Option<[usize; 2]> = Some([SLOT_WHEEL_NEXT_FOOT, SLOT_WHEEL_PREV_FOOT]);
        const HUD: Option<[usize; 2]> = Some([SLOT_WHEEL_NEXT_HUD, SLOT_WHEEL_PREV_HUD]);
        assert_eq!(wheel_slots(false, Seat::None, true), FOOT);
        assert_eq!(wheel_slots(false, Seat::None, false), None);
        assert_eq!(wheel_slots(false, Seat::Driver, true), None);
        for active in [false, true] {
            assert_eq!(wheel_slots(true, Seat::None, active), HUD, "the weapon wheel has its own");
        }
    }

    #[test]
    fn nothing_is_taken_or_pressed_without_the_hook() {
        assert_eq!(BASE.load(Ordering::Acquire), 0);
        assert!(!take_wheel(120));
        assert_eq!(pressed_slots(), [false; SLOT_COUNT]);
    }
}
