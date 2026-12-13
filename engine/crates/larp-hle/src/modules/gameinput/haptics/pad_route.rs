//! Controller speaker group and police scanner routing for the Series build.
//! Adapted from a-elkaim/larp, PR larpcity/larp#3116, 8e3c7bac825559b7e24d18b5edcfd5cb52d112ae
//! (GPL-3.0-or-later). VI reserves the Pad mix for a connected
//! DualSense independently of playback readiness. No on-disk title changes.
use super::{GROUP_COUNT, GROUP_SIZE, GROUPS, IMAGE, reserved};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// In the manager: how many groups its array has room for (u32, 132).
const GROUP_CAPACITY: usize = 0x10;
/// In the manager: the groups the mixer runs without an output (pointers)
/// and their count (i32), which `register_group` appends to.
const REGISTERED: usize = 0x1240;
const REGISTERED_COUNT: usize = 0x12d0;
const REGISTERED_MAX: i32 = ((REGISTERED_COUNT - REGISTERED) / 8) as i32;

/// The pad speaker's group (see the module header).
///
/// `PadHaptics`'s maker ends in a tail call to `register_group(manager,
/// group)`: `jmp 0x1458fbaa0` at this offset, which we point at our own
/// maker of the `Pad` group.
const PAD_HAPTICS_TAIL: usize = 0x5cb_302b;
const PAD_HAPTICS_TAIL_BYTES: [u8; 5] = [0xe9, 0x70, 0x8a, 0xc4, 0xff];
/// `register_group(manager, group)` and its first instructions.
const REGISTER_GROUP: usize = 0x58f_baa0;
const REGISTER_GROUP_PROLOGUE: [u8; 7] = [0x48, 0x63, 0x81, 0xd0, 0x12, 0x00, 0x00];
/// `create_group(manager, name, channels, u8 1, u8 0, i32 -1) -> group` and
/// its first instructions; `PadHaptics` is made with 2 channels, the PS5's
/// `Pad` with 1.
const CREATE_GROUP: usize = 0x180_e380;
const CREATE_GROUP_PROLOGUE: [u8; 12] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38,
];
/// The route switch's jump table (i32 offsets from the table, for routes 2
/// to 14) and the two entries we check: route 6's, the switch's `ret` with
/// group 0, and route 7's, `PadHaptics`.
const ROUTE_TABLE: usize = 0x674_f470;
const ROUTE_FIRST: usize = 2;
const ROUTE_SPEAKER: usize = 6;
const ROUTE_HAPTICS: usize = 7;
const ROUTE_NONE_TARGET: usize = 0x4de_7317;
const ROUTE_HAPTICS_TARGET: usize = 0x4de_7344;
/// Before the lookup, the voice path (`0x144de6730`) rewrites route 6 to 2
/// unless the manager's `has pad speaker` (vtable +0x30) says yes, which on
/// the Xbox build it never does: `mov edi, 2` at this offset, then a jump
/// back to the lookup. We point it at a stub that loads the route from
/// [`route_six_slot`]: 6 while a DualSense is connected, else 2.
const ROUTE_REWRITE: usize = 0x4de_69cf;
const ROUTE_REWRITE_BYTES: [u8; 10] = [0xbf, 0x02, 0x00, 0x00, 0x00, 0xe9, 0xdf, 0xfd, 0xff, 0xff];
/// Where the rewrite's jump goes on.
const ROUTE_REWRITE_NEXT: usize = 0x4de_67b8;
/// After the lookup, the voice path sends route 6 to a branch of its own
/// (`cmp ebp, 6; je 0x144de6fbc` here) that makes no send unless the voice
/// has a flag (`+0x5cc` & 0x10), where the PS5 build sends it like any other
/// route. Route 6 only gets this far while a DualSense is connected (otherwise
/// the rewrite above has made it 2), so the `je` becomes a 6-byte `nop`.
const ROUTE6_BRANCH: usize = 0x4de_6bc0;
const ROUTE6_BRANCH_BYTES: [u8; 6] = [0x0f, 0x84, 0xf6, 0x03, 0x00, 0x00];
const NOP6: [u8; 6] = [0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00];
/// The police radio on the pad speaker (`VI_DS_SPEAKER_RADIO`). On
/// PS5 the police radio emitter (Xbox `0xb99f80`; owned by a ped or a
/// vehicle, and heard by the player on foot or in the vehicle) makes its
/// frontend sound (mix group `ScannerFE`) with effect route 6 when the pad
/// speaker is there and the option is on; the Xbox build makes the same
/// sound with the default route. Where the Xbox stores that sound's mix group
/// in its start parameters (`mov word [r12+0x382], ax`, the `ScannerFE` id),
/// a stub of ours does the same and, while a DualSense is connected and the
/// option is on, also puts 6 in their route byte (`+0x394`), as the PS5 does.
/// Route 6 then goes to the `Pad` group, as the phone does. The positional
/// sound (`ScannerPos`) stays in the world, as on PS5.
const RADIO_GROUP_STORE: usize = 0xb9_a3bd;
const RADIO_GROUP_STORE_BYTES: [u8; 9] = [0x66, 0x41, 0x89, 0x84, 0x24, 0x82, 0x03, 0x00, 0x00];
const RADIO_GROUP_STORE_NEXT: usize = RADIO_GROUP_STORE + RADIO_GROUP_STORE_BYTES.len();
/// `mov byte [r12+0x394], 6`: the start parameters' route byte.
const RADIO_ROUTE_STORE: [u8; 9] = [0x41, 0xc6, 0x84, 0x24, 0x94, 0x03, 0x00, 0x00, 0x06];
/// The emitter's update (`fn(emitter, _, owner_is_player: u32, _: u32)`),
/// hooked so that a change of the option restarts a playing radio sound on
/// the new route, as the PS5 does (`0x1910cc` there): the title's own stop
/// (as at `0xb9a142`: the handle at `emitter+0x18`, then `stop(sound, 1,
/// 0x7585d45d)`), after which the update makes the sound again.
const RADIO_UPDATE: usize = 0xb9_9f80;
const RADIO_UPDATE_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x08,
    0x04, 0x00, 0x00,
];
const RADIO_SOUND_B: usize = 0x18;
const SOUND_OF_HANDLE: usize = 0x4da_31b0;
const SOUND_OF_HANDLE_PROLOGUE: [u8; 5] = [0x44, 0x0f, 0xb6, 0x41, 0x06];
const SOUND_STOP: usize = 0x95_19a0;
const SOUND_STOP_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
const SOUND_STOP_HASH: u32 = 0x7585_d45d;
/// The `Pad` group's channels.
const PAD_CHANNELS: u32 = 2;

/// The `Pad` group we made (0: none yet), its index, and the manager it
/// belongs to.
pub(super) static PAD_GROUP: AtomicUsize = AtomicUsize::new(0);
static PAD_ID: AtomicU32 = AtomicU32::new(0);
static PAD_MANAGER: AtomicUsize = AtomicUsize::new(0);
/// Route 6 lookups sent to `Pad`, for the log.
pub(super) static ROUTED: AtomicU32 = AtomicU32::new(0);
/// The u32 in our page the route rewrite's stub loads (0: not hooked).
static ROUTE_SLOT: AtomicUsize = AtomicUsize::new(0);
/// Whether the police radio is asked for, and the u32 in our page the radio
/// stub tests: 1 while selected and reserved, else 0.
static RADIO: AtomicBool = AtomicBool::new(true);
static RADIO_SLOT: AtomicUsize = AtomicUsize::new(0);
/// Bumped whenever the scanner destination changes; each emitter restarts its radio
/// sound once per value (`RADIO_SEEN`: emitter -> the value it saw).
static RADIO_GEN: AtomicU32 = AtomicU32::new(0);
static RADIO_WAS_ON: AtomicBool = AtomicBool::new(false);
static RADIO_SEEN: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
/// The hooked update's trampoline, and the title's base (0: not hooked).
static RADIO_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static RADIO_BASE: AtomicUsize = AtomicUsize::new(0);

/// Where `PadHaptics`'s maker tail-calls `register_group(manager, group)`:
/// does that, then makes the `Pad` group as the PS5 build does (once per
/// manager; only when the manager has room for it).
///
/// # Safety
/// Called by the title's audio set-up in place of `register_group`.
unsafe extern "system" fn after_pad_haptics(manager: usize, group: usize) -> usize {
    let base = IMAGE.load(Ordering::Relaxed);
    // SAFETY: the title's function, with the arguments it was going to get.
    let result = unsafe {
        std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize) -> usize>(
            base + REGISTER_GROUP,
        )(manager, group)
    };
    // SAFETY: the title's manager, during its audio set-up.
    unsafe { make_pad_group(base, manager) };
    result
}

/// Makes the `Pad` group and registers it like `PadHaptics`. Stereo, as
/// `PadHaptics` is, though the PS5's is mono: the Xbox build's mixer may not
/// feed a mono group, and the pad speaker is mono either way.
///
/// # Safety
/// `manager` is the title's mix group manager, during its audio set-up.
unsafe fn make_pad_group(base: usize, manager: usize) {
    if manager == 0 {
        return;
    }
    if PAD_MANAGER.swap(manager, Ordering::AcqRel) == manager {
        // The title can re-initialize a mixer at the same address.
        let pad = PAD_GROUP.load(Ordering::Acquire);
        // SAFETY: this is the current title manager during group registration.
        unsafe {
            let groups = std::ptr::read_volatile((manager + GROUPS) as *const usize);
            let count = std::ptr::read_volatile((manager + GROUP_COUNT) as *const u32);
            let registered = std::ptr::read_volatile((manager + REGISTERED_COUNT) as *const i32);
            let id = PAD_ID.load(Ordering::Relaxed);
            if pad != 0
                && id < count
                && groups + id as usize * GROUP_SIZE == pad
                && (1..=REGISTERED_MAX).contains(&registered)
                && (0..registered as usize).any(|n| {
                    std::ptr::read_volatile((manager + REGISTERED + n * 8) as *const usize) == pad
                })
            {
                return;
            }
        }
    }
    // A replacement mixer must never inherit an index from the old pool.
    PAD_GROUP.store(0, Ordering::Release);
    super::clear_speaker();
    refresh_route_six();
    // SAFETY: fields of the title's manager.
    unsafe {
        let capacity = std::ptr::read_volatile((manager + GROUP_CAPACITY) as *const u32);
        let count = std::ptr::read_volatile((manager + GROUP_COUNT) as *const u32);
        let registered = std::ptr::read_volatile((manager + REGISTERED_COUNT) as *const i32);
        if count >= capacity || !(0..REGISTERED_MAX).contains(&registered) {
            tracing::warn!(
                count,
                capacity,
                registered,
                "haptics: no room for the Pad group; the pad speaker's sounds stay on the TV"
            );
            return;
        }
        let create = std::mem::transmute::<
            usize,
            unsafe extern "system" fn(usize, *const u8, u32, u8, u8, i32) -> usize,
        >(base + CREATE_GROUP);
        let group = create(manager, c"Pad".as_ptr().cast(), PAD_CHANNELS, 1, 0, -1);
        let groups = std::ptr::read_volatile((manager + GROUPS) as *const usize);
        if group == 0
            || groups == 0
            || group < groups
            || !(group - groups).is_multiple_of(GROUP_SIZE)
            || (group - groups) / GROUP_SIZE >= capacity as usize
        {
            tracing::warn!("haptics: the title did not make the Pad group");
            return;
        }
        let register = std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize) -> usize>(
            base + REGISTER_GROUP,
        );
        register(manager, group);
        let id = ((group - groups) / GROUP_SIZE) as u32;
        PAD_ID.store(id, Ordering::Relaxed);
        PAD_GROUP.store(group, Ordering::Release);
        refresh_route_six();
        tracing::info!(
            id,
            group = format_args!("{group:#x}"),
            "haptics: made the Pad group (route 6, the pad speaker's sounds)"
        );
    }
}

/// One snapshot for the voice rewrite and the optional frontend scanner.
/// The positional scanner is environmental sound and stays in the world.
fn destinations(connected: bool, scanner: bool) -> (u32, bool) {
    (if connected { 6 } else { 2 }, connected && scanner)
}

/// Only change the optional frontend scanner. Muting or adjusting the
/// controller volume must never restart an emitter or release route 6.
#[cfg(windows)]
pub(super) fn set_live_radio(enabled: bool) {
    if RADIO.swap(enabled, Ordering::AcqRel) != enabled {
        refresh_route_six();
    }
}

#[cfg(test)]
pub(super) fn current_destinations() -> (u32, bool) {
    destinations(reserved(), RADIO.load(Ordering::Acquire))
}

/// Publish the destinations to the voice and scanner stubs whenever
/// what it depends on may have changed.
pub(super) fn refresh_route_six() {
    // A controller disconnect and an audio manager replacement can race.
    static ROUTE_CHANGE: Mutex<()> = Mutex::new(());
    let _guard = ROUTE_CHANGE.lock().unwrap_or_else(|e| e.into_inner());
    let (route, on) = destinations(reserved(), RADIO.load(Ordering::Acquire));
    let slot = ROUTE_SLOT.load(Ordering::Acquire);
    if slot != 0 {
        // SAFETY: an aligned u32 in our own page, alive for the process; the
        // title's mixer only reads it.
        let before = unsafe { (*(slot as *const AtomicU32)).swap(route, Ordering::AcqRel) };
        if before != route {
            tracing::info!(
                route,
                scanner = on,
                "VI: controller mix destination changed"
            );
        }
    }
    let slot = RADIO_SLOT.load(Ordering::Acquire);
    if slot != 0 {
        // SAFETY: as above.
        unsafe { (*(slot as *const AtomicU32)).store(u32::from(on), Ordering::Relaxed) };
    }
    if RADIO_WAS_ON.swap(on, Ordering::Relaxed) != on {
        RADIO_GEN.fetch_add(1, Ordering::Release);
    }
}

/// Whether `emitter` has to restart its radio sound for generation `generation`,
/// noting that it has. Keeps at most 64 emitters (the oldest go first).
fn radio_needs_restart(seen: &mut Vec<(usize, u32)>, emitter: usize, generation: u32) -> bool {
    if let Some(entry) = seen.iter_mut().find(|(e, _)| *e == emitter) {
        if entry.1 == generation {
            return false;
        }
        entry.1 = generation;
        return true;
    }
    if seen.len() >= 64 {
        seen.remove(0);
    }
    // A newly observed emitter already starts on the current route.
    seen.push((emitter, generation));
    false
}

/// The emitter's update, ours: restarts its radio sound if the option (or
/// the speaker) changed since it last ran, then runs the title's.
extern "system" fn radio_update(emitter: usize, a: usize, b: usize, c: usize) -> usize {
    let generation = RADIO_GEN.load(Ordering::Acquire);
    let restart = emitter != 0
        && radio_needs_restart(
            &mut RADIO_SEEN.lock().unwrap_or_else(|e| e.into_inner()),
            emitter,
            generation,
        );
    let base = RADIO_BASE.load(Ordering::Acquire);
    if restart && base != 0 {
        // SAFETY: the title's own handle lookup and stop, called as the
        // emitter's update calls them, on the thread running the update.
        unsafe {
            let sound_of: extern "system" fn(usize) -> usize =
                std::mem::transmute(base + SOUND_OF_HANDLE);
            let stop: extern "system" fn(usize, u8, u32) = std::mem::transmute(base + SOUND_STOP);
            let sound = sound_of(emitter + RADIO_SOUND_B);
            if sound != 0 {
                stop(sound, 1, SOUND_STOP_HASH);
                tracing::info!(
                    emitter = format_args!("{emitter:#x}"),
                    "haptics: police radio restarted on its new route"
                );
            }
        }
    }
    // SAFETY: the trampoline to the title's update (set before the hook).
    let original: extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(RADIO_ORIGINAL.load(Ordering::Acquire)) };
    original(emitter, a, b, c)
}

/// The radio stub, at `at`: the store it replaces, then the route store if
/// the u32 at `flag` is set, then a jump to `back`.
fn radio_stub(at: usize, flag: usize, back: usize) -> Option<[u8; 44]> {
    let disp = i32::try_from(flag as i64 - (at + 19) as i64).ok()?;
    let mut c = [0u8; 44];
    // 0: mov word [r12+0x382], ax
    c[0..9].copy_from_slice(&RADIO_GROUP_STORE_BYTES);
    // 9: test dword ptr [rip+flag], 1; 19: je 30
    c[9..11].copy_from_slice(&[0xf7, 0x05]);
    c[11..15].copy_from_slice(&disp.to_le_bytes());
    c[15..19].copy_from_slice(&1u32.to_le_bytes());
    c[19..21].copy_from_slice(&[0x74, 30 - 21]);
    // 21: mov byte [r12+0x394], 6
    c[21..30].copy_from_slice(&RADIO_ROUTE_STORE);
    // 30: jmp [rip+0]; dq back
    c[30..32].copy_from_slice(&[0xff, 0x25]);
    c[36..44].copy_from_slice(&(back as u64).to_le_bytes());
    Some(c)
}

/// Route 6 of the title's route switch, in place of its `return 0`: the
/// `Pad` group while reserved, else 0 as before. Reached by
/// the switch's `jmp` with the caller's return address on the stack, so it
/// returns to the caller as the switch would.
extern "system" fn speaker_route(_engine: usize, _route: u32, _flag: u32) -> i32 {
    if reserved() {
        ROUTED.fetch_add(1, Ordering::Relaxed);
        PAD_ID.load(Ordering::Relaxed) as i32
    } else {
        0
    }
}

/// A page of ours within a rel32 reach of the image (below it), for code the
/// image jumps to with 32-bit displacements.
///
/// # Safety
/// `base` is the mapped image's base.
#[cfg(windows)]
unsafe fn alloc_near(base: usize) -> *mut u8 {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
    };
    const GRANULE: usize = 0x1_0000;
    const REACH: usize = 0x6000_0000;
    let mut at = (base & !(GRANULE - 1)).saturating_sub(GRANULE);
    let lowest = base.saturating_sub(REACH).max(GRANULE);
    while at >= lowest {
        // SAFETY: asks for a fresh page at a free address; fails when taken.
        let page = unsafe {
            VirtualAlloc(
                at as *const _,
                0x1000,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        };
        if !page.is_null() {
            return page.cast();
        }
        at -= GRANULE;
    }
    std::ptr::null_mut()
}

/// Writes `bytes` over the image's (code or read-only data) at `at`.
///
/// # Safety
/// `at..at + bytes.len()` is inside the mapped image and nothing runs it yet.
#[cfg(windows)]
unsafe fn write_image(at: usize, bytes: &[u8]) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    let mut old = 0;
    // SAFETY: per the contract; protection put back after the write.
    unsafe {
        if VirtualProtect(
            at as *const _,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &mut old,
        ) == 0
        {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        VirtualProtect(at as *const _, bytes.len(), old, &mut old);
    }
    true
}

/// Sends route 6 to the `Pad` group (see the module header): points
/// `PadHaptics`'s tail call at [`after_pad_haptics`] and route 6's jump table
/// entry at [`speaker_route`], through jumps in a page near the image. Every
/// site is checked first; nothing is written unless all match.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and nothing of it runs yet.
#[cfg(windows)]
pub(super) unsafe fn hook_pad_speaker(base: usize, size: usize) -> bool {
    let entry = |route: usize| ROUTE_TABLE + (route - ROUTE_FIRST) * 4;
    let in_image = |at: usize, len: usize| at + len <= size;
    if !in_image(PAD_HAPTICS_TAIL, 5)
        || !in_image(ROUTE_REWRITE, ROUTE_REWRITE_BYTES.len())
        || !in_image(ROUTE6_BRANCH, ROUTE6_BRANCH_BYTES.len())
        || !in_image(RADIO_GROUP_STORE, RADIO_GROUP_STORE_BYTES.len())
        || !in_image(RADIO_UPDATE, RADIO_UPDATE_PROLOGUE.len())
        || !in_image(SOUND_OF_HANDLE, SOUND_OF_HANDLE_PROLOGUE.len())
        || !in_image(SOUND_STOP, SOUND_STOP_PROLOGUE.len())
        || !in_image(REGISTER_GROUP, REGISTER_GROUP_PROLOGUE.len())
        || !in_image(CREATE_GROUP, CREATE_GROUP_PROLOGUE.len())
        || !in_image(entry(ROUTE_HAPTICS), 4)
    {
        return false;
    }
    // SAFETY: inside the mapped image (checked above).
    let bytes = |at: usize, len: usize| unsafe {
        std::slice::from_raw_parts((base + at) as *const u8, len)
    };
    // SAFETY: as above.
    let table =
        |route: usize| unsafe { std::ptr::read_unaligned((base + entry(route)) as *const i32) };
    let points_at = |route: usize, target: usize| {
        (ROUTE_TABLE as i64 + i64::from(table(route))) == target as i64
    };
    if bytes(PAD_HAPTICS_TAIL, 5) != PAD_HAPTICS_TAIL_BYTES
        || bytes(ROUTE_REWRITE, ROUTE_REWRITE_BYTES.len()) != ROUTE_REWRITE_BYTES
        || bytes(ROUTE6_BRANCH, ROUTE6_BRANCH_BYTES.len()) != ROUTE6_BRANCH_BYTES
        || bytes(RADIO_GROUP_STORE, RADIO_GROUP_STORE_BYTES.len()) != RADIO_GROUP_STORE_BYTES
        || bytes(RADIO_UPDATE, RADIO_UPDATE_PROLOGUE.len()) != RADIO_UPDATE_PROLOGUE
        || bytes(SOUND_OF_HANDLE, SOUND_OF_HANDLE_PROLOGUE.len()) != SOUND_OF_HANDLE_PROLOGUE
        || bytes(SOUND_STOP, SOUND_STOP_PROLOGUE.len()) != SOUND_STOP_PROLOGUE
        || bytes(REGISTER_GROUP, REGISTER_GROUP_PROLOGUE.len()) != REGISTER_GROUP_PROLOGUE
        || bytes(CREATE_GROUP, CREATE_GROUP_PROLOGUE.len()) != CREATE_GROUP_PROLOGUE
        || !points_at(ROUTE_SPEAKER, ROUTE_NONE_TARGET)
        || !points_at(ROUTE_HAPTICS, ROUTE_HAPTICS_TARGET)
    {
        return false;
    }
    // SAFETY: the image's base.
    let page = unsafe { alloc_near(base) };
    if page.is_null() {
        return false;
    }
    let page = page as usize;
    // Two absolute jumps (`jmp [rip+0]; dq target`), 16 bytes apart; then
    // the rewrite's stub (`mov edi, [rip+disp]; jmp [rip+0]; dq next`) and
    // the u32 it loads; then the radio stub's u32 and the stub.
    let tail_stub = page;
    let route_stub = page + 16;
    let rewrite_stub = page + 32;
    let slot = page + 64;
    let radio_flag = page + 72;
    let radio_at = page + 96;
    // Then the update's trampoline (its prologue, then a jump back) and the
    // jump to ours.
    let update_trampoline = page + 160;
    let update_stub = page + 208;
    let jump = |to: usize| -> [u8; 14] {
        let mut j = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        j[6..].copy_from_slice(&(to as u64).to_le_bytes());
        j
    };
    let rel = |from: usize, to: usize| i32::try_from(to as i64 - from as i64).ok();
    let (Some(tail_rel), Some(route_rel), Some(rewrite_rel), Some(slot_rel)) = (
        rel(base + PAD_HAPTICS_TAIL + 5, tail_stub),
        rel(base + ROUTE_TABLE, route_stub),
        rel(base + ROUTE_REWRITE + 5, rewrite_stub),
        rel(rewrite_stub + 6, slot),
    ) else {
        return false;
    };
    let Some(update_rel) = rel(base + RADIO_UPDATE + 5, update_stub) else {
        return false;
    };
    let (Some(radio), Some(radio_rel)) = (
        radio_stub(radio_at, radio_flag, base + RADIO_GROUP_STORE_NEXT),
        rel(base + RADIO_GROUP_STORE + 5, radio_at),
    ) else {
        return false;
    };
    // SAFETY: our page, sized for both jumps.
    unsafe {
        let after =
            jump(after_pad_haptics as unsafe extern "system" fn(usize, usize) -> usize as usize);
        std::ptr::copy_nonoverlapping(after.as_ptr(), tail_stub as *mut u8, after.len());
        let route = jump(speaker_route as extern "system" fn(usize, u32, u32) -> i32 as usize);
        std::ptr::copy_nonoverlapping(route.as_ptr(), route_stub as *mut u8, route.len());
        let mut load = [0x8b, 0x3d, 0, 0, 0, 0];
        load[2..].copy_from_slice(&slot_rel.to_le_bytes());
        std::ptr::copy_nonoverlapping(load.as_ptr(), rewrite_stub as *mut u8, load.len());
        let on = jump(base + ROUTE_REWRITE_NEXT);
        std::ptr::copy_nonoverlapping(on.as_ptr(), (rewrite_stub + 6) as *mut u8, on.len());
        (*(slot as *const AtomicU32)).store(2, Ordering::Relaxed);
        std::ptr::copy_nonoverlapping(radio.as_ptr(), radio_at as *mut u8, radio.len());
        (*(radio_flag as *const AtomicU32)).store(0, Ordering::Relaxed);
        let prologue = RADIO_UPDATE_PROLOGUE;
        std::ptr::copy_nonoverlapping(
            prologue.as_ptr(),
            update_trampoline as *mut u8,
            prologue.len(),
        );
        let back = jump(base + RADIO_UPDATE + prologue.len());
        std::ptr::copy_nonoverlapping(
            back.as_ptr(),
            (update_trampoline + prologue.len()) as *mut u8,
            back.len(),
        );
        let ours =
            jump(radio_update as extern "system" fn(usize, usize, usize, usize) -> usize as usize);
        std::ptr::copy_nonoverlapping(ours.as_ptr(), update_stub as *mut u8, ours.len());
    }
    ROUTE_SLOT.store(slot, Ordering::Release);
    RADIO_SLOT.store(radio_flag, Ordering::Release);
    RADIO_ORIGINAL.store(update_trampoline, Ordering::Release);
    RADIO_BASE.store(base, Ordering::Release);
    let mut update_jump = [0xe9, 0, 0, 0, 0];
    update_jump[1..].copy_from_slice(&update_rel.to_le_bytes());
    // `jmp stub` and a 4-byte `nop` over the 9-byte store.
    let mut radio_jump = [0xe9, 0, 0, 0, 0, 0x0f, 0x1f, 0x40, 0x00];
    radio_jump[1..5].copy_from_slice(&radio_rel.to_le_bytes());
    let mut tail = [0xe9, 0, 0, 0, 0];
    tail[1..].copy_from_slice(&tail_rel.to_le_bytes());
    // SAFETY: sites checked above, in the mapped image, before the title runs.
    let mut rewrite = [0xe9, 0, 0, 0, 0];
    rewrite[1..].copy_from_slice(&rewrite_rel.to_le_bytes());
    // SAFETY: as above.
    unsafe {
        write_image(base + PAD_HAPTICS_TAIL, &tail)
            && write_image(base + entry(ROUTE_SPEAKER), &route_rel.to_le_bytes())
            && write_image(base + ROUTE6_BRANCH, &NOP6)
            && write_image(base + ROUTE_REWRITE, &rewrite)
            && write_image(base + RADIO_GROUP_STORE, &radio_jump)
            && write_image(base + RADIO_UPDATE, &update_jump)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_connected_dualsense_reserves_controller_effects() {
        assert_eq!(destinations(true, true), (6, true));
        assert_eq!(destinations(true, false), (6, false));
        assert_eq!(destinations(false, true), (2, false));
        assert_eq!(destinations(false, false), (2, false));
    }

    #[test]
    fn route_table_entries_are_the_build_s() {
        // Route 6's entry is the fifth (the table starts at route 2), route
        // 7's the sixth; the register list holds 18 groups.
        assert_eq!(ROUTE_TABLE + (ROUTE_SPEAKER - ROUTE_FIRST) * 4, 0x674_f480);
        assert_eq!(ROUTE_TABLE + (ROUTE_HAPTICS - ROUTE_FIRST) * 4, 0x674_f484);
        assert_eq!(REGISTERED_MAX, 18);
        // The tail call's rel32 lands on register_group.
        let rel = i32::from_le_bytes(PAD_HAPTICS_TAIL_BYTES[1..].try_into().unwrap());
        assert_eq!(
            (PAD_HAPTICS_TAIL as i64 + 5 + i64::from(rel)) as usize,
            REGISTER_GROUP
        );
        // The rewrite's jump (after `mov edi, 2`) goes on to the lookup.
        let rel = i32::from_le_bytes(ROUTE_REWRITE_BYTES[6..].try_into().unwrap());
        assert_eq!(
            (ROUTE_REWRITE as i64 + 10 + i64::from(rel)) as usize,
            ROUTE_REWRITE_NEXT
        );
        // The route 6 branch is a `je` (rel32) to its own block, 0x144de6fbc.
        let rel = i32::from_le_bytes(ROUTE6_BRANCH_BYTES[2..].try_into().unwrap());
        assert_eq!(
            (ROUTE6_BRANCH as i64 + 6 + i64::from(rel)) as usize,
            0x4de_6fbc
        );
        assert_eq!(NOP6.len(), ROUTE6_BRANCH_BYTES.len());
    }

    #[test]
    fn scanner_restarts_once_per_emitter_after_a_route_change() {
        let mut seen = Vec::new();
        assert!(!radio_needs_restart(&mut seen, 101, 0));
        assert!(radio_needs_restart(&mut seen, 101, 1));
        assert!(!radio_needs_restart(&mut seen, 101, 1));
        assert!(!radio_needs_restart(&mut seen, 102, 1));
        assert!(radio_needs_restart(&mut seen, 101, 2));
        for n in 103..250 {
            radio_needs_restart(&mut seen, n, 2);
        }
        assert_eq!(seen.len(), 64);
        for n in 103..250 {
            assert!(!radio_needs_restart(&mut seen, n, 2));
        }
    }
}
