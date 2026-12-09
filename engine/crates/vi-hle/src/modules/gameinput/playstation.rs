//! The title's PlayStation 5 controller effects on a DualSense: its adaptive-trigger effects, the R2
//! vehicle notch, its light bar colours and the PS5 rumble curve. The capture and encoding are ported
//! from Vi's vi (`playstation.rs`; from lobomfz/Vi-xmem#273, GPL-3.0); the pad itself is
//! written by [`super::sdl`]. On by itself while a DualSense is connected; `VI_DS_TRIGGERS=0` turns
//! it off.

/// A DualSense trigger effect as the pad takes it.
type Trigger = [u8; 11];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Off,
    On,
}

/// `VI_DUALSENSE=0`: none of it.
pub(super) fn mode() -> Mode {
    if std::env::var("VI_DUALSENSE").is_ok_and(|v| v.trim() == "0") { Mode::Off } else { Mode::On }
}

/// Whether a DualSense is connected.
pub(super) fn present() -> bool {
    CONNECTED_NOW.load(std::sync::atomic::Ordering::Acquire)
}

/// From the pad thread, as a DualSense comes or goes.
pub(super) fn connected(on: bool) {
    CONNECTED_NOW.store(on, std::sync::atomic::Ordering::Release);
    if !on {
        clear_effects();
    }
    sync_active_hooks();
    if on {
        super::haptics::on_playstation_connected();
    }
}

/// Before the process ends: the triggers are let go.
pub(super) fn release() {
    RELEASING.store(true, std::sync::atomic::Ordering::Release);
}

/// The latest effect on each trigger. Zero mode means no active effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Triggers {
    pub left: Trigger,
    pub right: Trigger,
}

/// `VI_DS_TRIGGERS` parsed setting (whitespace-trimmed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TriggerSetting {
    Off,
    Auto,
    ForceOn,
    Test,
    Demo,
}

fn parse_trigger_setting(raw: Option<&str>) -> TriggerSetting {
    let Some(val) = raw.map(str::trim) else {
        return TriggerSetting::Auto;
    };
    if val.is_empty() {
        return TriggerSetting::Auto;
    }
    if val == "0"
        || val.eq_ignore_ascii_case("off")
        || val.eq_ignore_ascii_case("false")
        || val.eq_ignore_ascii_case("no")
    {
        return TriggerSetting::Off;
    }
    match val {
        "1" => TriggerSetting::ForceOn,
        "2" => TriggerSetting::Test,
        "3" => TriggerSetting::Demo,
        _ if val.eq_ignore_ascii_case("on")
            || val.eq_ignore_ascii_case("true")
            || val.eq_ignore_ascii_case("yes") =>
        {
            TriggerSetting::ForceOn
        }
        _ => TriggerSetting::Auto,
    }
}

fn trigger_setting() -> TriggerSetting {
    static SETTING: std::sync::LazyLock<TriggerSetting> = std::sync::LazyLock::new(|| {
        parse_trigger_setting(std::env::var("VI_DS_TRIGGERS").ok().as_deref())
    });
    *SETTING
}

/// Trimmed boolean flag parser (`1`/`on`/`true`/`yes`).
pub(super) fn parse_flag(raw: Option<&str>) -> bool {
    raw.map(str::trim).is_some_and(|v| {
        v == "1"
            || v.eq_ignore_ascii_case("on")
            || v.eq_ignore_ascii_case("true")
            || v.eq_ignore_ascii_case("yes")
    })
}

pub(super) fn env_flag(name: &str) -> bool {
    parse_flag(std::env::var(name).ok().as_deref())
}

/// Whether a PlayStation pad is currently connected (initialized from
/// [`present`] at startup and updated dynamically by the HID scan/reader
/// threads when pads connect or disconnect after launch).
static CONNECTED_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set when the process is exiting so every open pad sends a trigger release
/// (`0x05`) and motor stop `(0, 0)` before termination.
static RELEASING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the startup trigger/notch/rumble hooks should be placed (active
/// immediately if a pad is present or forced on, otherwise in standby until a
/// PlayStation pad connects). `false` when `VI_DS_TRIGGERS=0`, or in auto
/// mode when `VI_DUALSENSE=0`.
pub(super) fn hooks_enabled() -> bool {
    match trigger_setting() {
        TriggerSetting::Off => false,
        TriggerSetting::ForceOn | TriggerSetting::Test | TriggerSetting::Demo => true,
        TriggerSetting::Auto => {
                        {
                mode() != Mode::Off
            }
        }
    }
}

/// `VI_DS_TRIGGERS=0`: disable adaptive triggers, title light bar, R2 notch and PS5 rumble curve.
/// `VI_DS_TRIGGERS=1`: forward the title's DualSense effects & trigger rumble (default when a PlayStation controller is connected, including pads connected after launch).
/// `VI_DS_TRIGGERS=2`: fixed strong feedback test on both triggers.
/// `VI_DS_TRIGGERS=3`: the title's PlayStation preset demo (left = brake curve, right = rifle break).
pub(super) fn enabled() -> bool {
    use std::sync::atomic::Ordering;
    match trigger_setting() {
        TriggerSetting::Off => false,
        TriggerSetting::ForceOn | TriggerSetting::Test | TriggerSetting::Demo => true,
        TriggerSetting::Auto => {
                        {
                mode() != Mode::Off && CONNECTED_NOW.load(Ordering::Acquire)
            }
        }
    }
}

fn sync_active_hooks() {
    let active = enabled();
    vi_loader::vehicle_notch::set_active(active);
    vi_loader::ps5_rumble::set_active(active);
}

fn clear_effects() {
    *HOOKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Triggers::default();
    *LEVELS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Triggers::default();
    *TITLE_LIGHTBAR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// Cleanly disables an adaptive trigger motor (DualSense mode `0x05`).
pub(super) const fn effect_off() -> Trigger {
    [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// Encodes a 10-zone `Strength` array (`0` = zone inactive, `1..=8` = force)
/// into DualSense's 11-byte multi-position payload (`0x21` Feedback,
/// `0x25` Weapon, or `0x26` Vibration with `frequency_hz` at byte 9).
pub(super) fn encode_multi_position(mode: u8, strengths: [u8; 10], frequency_hz: u8) -> Trigger {
    let mut effect = [0u8; 11];
    let mut mask = 0u16;
    let mut packed = 0u32;
    for (zone, &strength) in strengths.iter().enumerate() {
        if strength == 0 {
            continue;
        }
        mask |= 1u16 << zone;
        let force = u32::from(strength.min(8) - 1);
        packed |= force << (3 * zone);
    }
    if mask == 0 {
        return effect_off();
    }
    effect[0] = mode;
    effect[1] = (mask & 0xFF) as u8;
    effect[2] = ((mask >> 8) & 0x03) as u8;
    effect[3..7].copy_from_slice(&packed.to_le_bytes());
    effect[9] = frequency_hz;
    effect
}

/// Sony's uniform zone-bitmask form across all 10 zones (`force` in `0..=7`).
fn zone_effect(mode: u8, force: u8, frequency: u8) -> Trigger {
    let mut effect = [0u8; 11];
    effect[0] = mode;
    effect[1] = 0xFF; // zones 0..7
    effect[2] = 0x03; // zones 8..9
    let force = u32::from(force.min(7));
    let mut bits = 0u32;
    for zone in 0..10 {
        bits |= force << (3 * zone);
    }
    effect[3..7].copy_from_slice(&bits.to_le_bytes());
    effect[9] = frequency;
    effect
}

static HOOKED: std::sync::Mutex<Triggers> = std::sync::Mutex::new(Triggers {
    left: [0; 11],
    right: [0; 11],
});
static LEVELS: std::sync::Mutex<Triggers> = std::sync::Mutex::new(Triggers {
    left: [0; 11],
    right: [0; 11],
});

fn lock_triggers(slot: &'static std::sync::Mutex<Triggers>) -> Triggers {
    *slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The effects to send: the title's own effects (from the hook) when it
/// built any this frame, otherwise the trigger levels GameInput's
/// `SetRumble` carries.
pub(super) fn triggers() -> Triggers {
    if RELEASING.load(std::sync::atomic::Ordering::Acquire) || !enabled() {
        return Triggers::default();
    }
    let built = lock_triggers(&HOOKED);
    if built != Triggers::default() {
        return built;
    }
    lock_triggers(&LEVELS)
}

/// Resolves the hardware report triggers from the previous sent state and the
/// newly desired state: if a previously active trigger (`mode != 0 && mode != 0x05`)
/// drops to zero, emit `effect_off()` (`0x05`) so the hardware releases it.
pub(super) fn resolve_trigger_transition(sent: Triggers, wanted: Triggers) -> Triggers {
    let transition = |prev: Trigger, next: Trigger| -> Trigger {
        if next[0] != 0 {
            next
        } else if prev[0] != 0 && prev[0] != 0x05 {
            effect_off()
        } else {
            [0u8; 11]
        }
    };
    Triggers {
        left: transition(sent.left, wanted.left),
        right: transition(sent.right, wanted.right),
    }
}

/// The title's trigger levels from `SetRumble` (`params[2]`, `params[3]`).
pub(super) fn set_levels(left: f32, right: f32) {
    if RELEASING.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let mut levels = LEVELS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *levels = Triggers {
        left: vibration(left),
        right: vibration(right),
    };
}

fn parse_wall_mode(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| v.trim().eq_ignore_ascii_case("wall"))
}

fn trigger_rumble_wall() -> bool {
    static WALL: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        parse_wall_mode(std::env::var("VI_DS_TRIGGER_RUMBLE").ok().as_deref())
    });
    *WALL
}

/// Maps a scalar trigger rumble level (`0.0..=1.0`) to DualSense adaptive-trigger
/// vibration (`0x26`) with dynamic frequency (`28..=80` Hz), or `0x21` rigid wall
/// when `VI_DS_TRIGGER_RUMBLE=wall`.
fn vibration(level: f32) -> Trigger {
    vibration_for_mode(level, trigger_rumble_wall())
}

fn vibration_for_mode(level: f32, wall: bool) -> Trigger {
    if level <= 0.0 {
        return [0u8; 11];
    }
    let clamped = level.clamp(0.0, 1.0);
    let force = (clamped * 7.0).round() as u8;
    // Preserve #875: never emit all-zones-enabled mode 0x26/0x21 with packed
    // force=0, which DualSense latches as resistance level 1.
    if force == 0 {
        return [0u8; 11];
    }
    if wall {
        zone_effect(0x21, force, 0)
    } else {
        let freq = (28.0 + clamped * 52.0).round() as u8;
        zone_effect(0x26, force, freq)
    }
}

/// Where the title's `pad` class apply lives in the 1.0.2.1 image, and the
/// vtable slot that holds it (also the base vtable's slot 22).
const APPLY_RVA: usize = 0xc16250;
const APPLY_SLOT_RVA: usize = 0x65f1cf0;
/// Upper bound on the mapped image, for validating pointers the title passes.
const IMAGE_MAX: usize = 0xb06c200;

/// The light bar colour the title's own effects asked for last (target 4 of
/// its effect objects: type 1 sets the colour from the bytes at +0x10, type 2
/// puts the default back), as the PS5 build shows it (police lights and the
/// like). From lobomfz/Vi-xmem#273 (`pad_effects.rs`). `None`: the pad's
/// own colour, or `VI_DS_LIGHTBAR`'s.
static TITLE_LIGHTBAR: std::sync::Mutex<Option<[u8; 3]>> = std::sync::Mutex::new(None);

/// The light bar colour the title asked for last.
pub(super) fn lightbar() -> Option<[u8; 3]> {
    *TITLE_LIGHTBAR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The colour the PS5 build puts back with a type 2 effect on the light bar.
const LIGHTBAR_DEFAULT: [u8; 3] = [0, 0, 0x40];

/// Points the title's pad apply at [`apply_hook`], which forwards the effects
/// it builds and then runs the original, and installs the PS5 R2 vehicle notch
/// and rumble curve. Placed unless `VI_DS_TRIGGERS=0` (or `VI_DUALSENSE=0`
/// in auto mode), and only when the slot still holds the expected function.
/// Hooks activate automatically when a PlayStation pad is present at startup or
/// connects later, leaving Xbox controllers untouched while none is connected.
pub(super) fn install_hook() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};

    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
        if !hooks_enabled() {
        tracing::debug!("adaptive triggers: disabled (VI_DS_TRIGGERS=0 or VI_DUALSENSE=0)");
        return;
    }
    let active = enabled();
    let Some(base) = crate::runtime::main_image() else {
        return;
    };
    let size = crate::runtime::image_size(base);
    if APPLY_SLOT_RVA + std::mem::size_of::<usize>() > size {
        return;
    }
    let slot = (base + APPLY_SLOT_RVA) as *mut usize;
    let original = base + APPLY_RVA;
    // SAFETY: the slot is in the mapped image's read-only data.
    if unsafe { std::ptr::read_volatile(slot) } != original {
        tracing::debug!("adaptive triggers: the pad apply slot is not this build's");
        return;
    }
    let mut old = 0;
    // SAFETY: the slot is inside the mapped image.
    if unsafe {
        VirtualProtect(
            slot.cast(),
            std::mem::size_of::<usize>(),
            PAGE_READWRITE,
            &mut old,
        )
    } == 0
    {
        tracing::warn!("adaptive triggers: could not make the pad apply slot writable");
        return;
    }
    // SAFETY: writable now, and the original is called before it is replaced.
    unsafe { std::ptr::write_volatile(slot, apply_hook as *const () as usize) };
    // SAFETY: restore the page's protection.
    unsafe {
        VirtualProtect(
            slot.cast(),
            std::mem::size_of::<usize>(),
            old,
            &mut old,
        )
    };
    ORIGINAL.store(original, Ordering::Release);
    if active {
        tracing::info!("adaptive triggers: forwarding the title's DualSense effects");
    } else {
        tracing::info!(
            "adaptive triggers: hooks ready in standby (will activate automatically when a PlayStation pad connects; VI_DS_TRIGGERS=0 disables)"
        );
    }
    let log = env_flag("VI_PAD_EFFECTS_LOG");
    // SAFETY: `base` is the mapped title image (`size` bytes) and title
    // code is not running yet.
    unsafe {
        vi_loader::vehicle_notch::install(base, size, log, active);
        vi_loader::ps5_rumble::install(base, size, active);
    }
}

static ORIGINAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "system" fn apply_hook(
    pad: *mut std::ffi::c_void,
    list: *const std::ffi::c_void,
) -> u8 {
    use std::sync::atomic::Ordering;
    vi_loader::vehicle_notch::set_pad(pad as usize);
    let original = ORIGINAL.load(Ordering::Acquire);
    if original == 0 {
        return 0;
    }
    // SAFETY: the slot held this function until [`install_hook`] replaced it.
    let original: unsafe extern "system" fn(*mut std::ffi::c_void, *const std::ffi::c_void) -> u8 =
        unsafe { std::mem::transmute(original) };
    // SAFETY: forwarded from the title's call.
    let result = unsafe { original(pad, list) };
    if enabled()
        && !RELEASING.load(Ordering::Acquire)
        && let Some(base) = crate::runtime::main_image()
    {
        // SAFETY: the list is the title's, and `capture` checks every pointer.
        unsafe { capture(base, list) };
    }
    result
}

/// Logs each effect kind and target the first time the title sends it.
fn note_target(ty: i32, target: u32) {
    static SEEN: std::sync::Mutex<Vec<(i32, u32)>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.len() < 64 && !seen.contains(&(ty, target)) {
        seen.push((ty, target));
        tracing::info!(kind = ty, target, "adaptive triggers: first effect of this kind for this target (0/1 motors, 2 L2, 3 R2, 4 light bar)");
    }
}

/// Reads the effect objects the title built and keeps the last one of each
/// trigger. The list is `{ pointer, count }` at `list`.
unsafe fn capture(base: usize, list: *const std::ffi::c_void) {
    // The title sends an effect when it changes, not every frame: a trigger
    // keeps its effect until the title sends another or releases it.
    if list.is_null() {
        return;
    }
    // SAFETY: the title passes this layout.
    let objects =
        unsafe { std::ptr::read_unaligned(list.cast::<*const *const std::ffi::c_void>()) };
    let count = unsafe { std::ptr::read_unaligned((list as *const u8).add(8).cast::<u32>()) };
    if objects.is_null() || count == 0 || count > 64 {
        return;
    }
    let in_image = |address: usize, size: usize| {
        address >= base && address.saturating_add(size) <= base.saturating_add(IMAGE_MAX)
    };
    let mut found = lock_triggers(&HOOKED);
    for index in 0..count as usize {
        // SAFETY: checked pointer array.
        let object = unsafe { std::ptr::read_unaligned(objects.add(index)) };
        // The objects are heap allocations; only their vtable and getter
        // have to be in the title image.
        if object.is_null() {
            continue;
        }
        // SAFETY: the object starts with its vtable.
        let vtable = unsafe { std::ptr::read_unaligned(object.cast::<usize>()) };
        if !in_image(vtable, 16) {
            continue;
        }
        // SAFETY: the type getter is the object's second vtable method.
        let getter = unsafe { std::ptr::read_unaligned((vtable as *const usize).add(1)) };
        if !in_image(getter, 1) {
            continue;
        }
        let getter: unsafe extern "system" fn(*const std::ffi::c_void) -> i32 =
            unsafe { std::mem::transmute(getter) };
        // SAFETY: a method of this object's vtable.
        let ty = unsafe { getter(object) };
        // SAFETY: the object has its target at +8 and its values from +0x10.
        let target = unsafe { std::ptr::read_unaligned((object as *const u8).add(8).cast::<u32>()) };
        let values = unsafe { std::ptr::read_unaligned((object as *const u8).add(0x10).cast::<[u8; 16]>()) };
        note_target(ty, target);
        // Targets: 0 and 1 the rumble motors (they reach the pad as rumble
        // already), 2 L2, 3 R2, 4 the light bar (lobomfz/Vi-xmem#273).
        if target == 4 {
            let colour = match ty {
                1 => Some([values[0], values[1], values[2]]),
                2 => Some(LIGHTBAR_DEFAULT),
                _ => None,
            };
            if let Some(colour) = colour {
                *TITLE_LIGHTBAR
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(colour);
            }
            continue;
        }
        let slot = match target {
            2 => &mut found.left,
            3 => &mut found.right,
            _ => continue,
        };
        let Some(effect) = super::ps5_trigger::decode(ty, &values) else {
            continue;
        };
        // A release is no effect: the pad loop sends the pad its release.
        let bytes = super::ps5_trigger::encode(effect);
        *slot = if bytes[0] == 0x05 { [0; 11] } else { bytes };
    }
    *HOOKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = found;
}

