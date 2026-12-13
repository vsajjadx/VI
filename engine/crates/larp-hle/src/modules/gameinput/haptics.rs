//! DualSense haptics (`LARP_DS_HAPTICS`, default on when a PlayStation
//! controller is detected; `0` disables): the PS5 build's haptic sounds,
//! played on the controller's actuators. Ported from lobomfz/VIctory-xmem#273
//! (`crates/victory-loader/src/haptics.rs`, f9b5585), Windows only.
//!
//! Sounds meant for the pad's actuators carry effect route 7, which both
//! builds' mixers send to the `PadHaptics` mix group. A mix group is one of
//! the title's software submixes: per channel, a buffer of 256 floats each
//! mixer frame (pointers at group+0x670, channel count at group+0x7d0). The
//! PS5 build hands that stereo submix to its pad's haptics port; the Xbox
//! build makes the same group but gives it no output (no sends, nothing at
//! group+0x7b0), so it reaches no speaker.
//!
//! A hook in front of the mixer's per-group output step (`0x144e59960`, run
//! on the title's mixer thread once per frame for each live group) copies
//! that group's two channels into a ring; a thread of ours plays the ring on
//! channels 3 and 4 (the actuators) of the controller's 4-channel USB audio
//! endpoint in shared mode. Front channels carry only the separate Pad speaker submix.
//! Bluetooth uses the controller's HID audio protocol on a separate transport.
//! See pad_route for the LarpCity routing source and speaker_bt for the codec.
//!
//! Gain: the title's audio settings give haptics +14 dB on PC with a PS5
//! controller (`Haptics_PC_With_PS5_Controller_Gain`, our case: Windows
//! audio to the controller) and +20 dB on the PS5 (`Haptics_PS5_Gain`); the
//! Xbox build applies neither. The default is +8 dB: in play the group peaks
//! around -5 dBFS, so +14 clips the loudest events, and +8 felt right on a
//! wired pad. `LARP_HAPTICS_GAIN_DB` overrides it. `LARP_HAPTICS_LOG=1`
//! logs the group's state once and the levels and frame counts every few
//! seconds.

#[cfg(windows)]
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// The mixer's per-group output step (title offset) and its first 17 bytes
/// (`push rsi; push rdi; push rbx; sub rsp, 0xa0; mov rsi, [rcx+0x7b0]`, all
/// position independent).
const OUTPUT_STEP: usize = 0x4e5_9960;
const OUTPUT_PROLOGUE: [u8; 17] = [
    0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xa0, 0x00, 0x00, 0x00, 0x48, 0x8b, 0xb1, 0xb0, 0x07, 0x00,
    0x00,
];
/// The mix group manager (a pointer, title offset) and the `PadHaptics`
/// group's index (u16, a field of the audio engine object at 0x14aa31d00).
const MANAGER: usize = 0xa92_4088;
const PAD_HAPTICS_ID: usize = 0xaa3_6944;
/// In the manager: group count (u32) and the groups (pointer).
const GROUP_COUNT: usize = 0x14;
const GROUPS: usize = 0x18;
const GROUP_SIZE: usize = 0x820;
/// In a group: channel buffer pointers, channel count, output object,
/// output (send) count.
const GROUP_BUFFERS: usize = 0x670;
const GROUP_CHANNELS: usize = 0x7d0;
const GROUP_OUTPUT: usize = 0x7b0;
const GROUP_SENDS: usize = 0x7cc;

mod pad_route;
mod preview;
mod speaker_level;
#[cfg(all(windows, test))]
mod live_volume_test;
pub(super) use preview::Preview;
pub(super) use speaker_level::{hardware_volume, SpeakerLevel};
use pad_route::{PAD_GROUP, refresh_route_six};

/// Samples per channel in a mixer frame.
const FRAME: usize = 256;
/// The mixer's and the controller's rate.
const RATE: u32 = 48_000;
/// Ring capacity in stereo frames (~85 ms); older audio is dropped beyond it.
const RING: usize = 4096;
/// Most frames kept waiting for the player (~43 ms).
const BACKLOG: usize = 2048;
const DEFAULT_GAIN_DB: f32 = 8.0;

static IMAGE: AtomicUsize = AtomicUsize::new(0);
static TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
static PLAYER_STARTED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static LIVE_DISABLED: AtomicBool = AtomicBool::new(false);
static STOPPING: AtomicBool = AtomicBool::new(false);
static LOG: AtomicBool = AtomicBool::new(false);
static DESCRIBED: AtomicBool = AtomicBool::new(false);
/// Linear gain, as f32 bits.
static GAIN: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HapticsSetting {
    Off,
    Auto,
    ForceOn,
}

fn parse_haptics_setting(raw: Option<&str>) -> HapticsSetting {
    let Some(val) = raw.map(str::trim) else {
        return HapticsSetting::Auto;
    };
    if val.is_empty() {
        return HapticsSetting::Auto;
    }
    if val == "0"
        || val.eq_ignore_ascii_case("off")
        || val.eq_ignore_ascii_case("false")
        || val.eq_ignore_ascii_case("no")
    {
        return HapticsSetting::Off;
    }
    if val == "1"
        || val.eq_ignore_ascii_case("on")
        || val.eq_ignore_ascii_case("true")
        || val.eq_ignore_ascii_case("yes")
    {
        return HapticsSetting::ForceOn;
    }
    HapticsSetting::Auto
}

/// Stereo frames from the mixer to the player.
struct Ring {
    data: Box<[[f32; 2]]>,
    start: usize,
    len: usize,
    /// For the log: mixer frames seen, frames dropped, peak before gain.
    frames: u64,
    dropped: u64,
    peak: f32,
}

impl Ring {
    fn new(capacity: usize) -> Self {
        Self {
            data: vec![[0.0; 2]; capacity].into_boxed_slice(),
            start: 0,
            len: 0,
            frames: 0,
            dropped: 0,
            peak: 0.0,
        }
    }

    fn push(&mut self, left: &[f32], right: &[f32]) {
        let cap = self.data.len();
        for (&l, &r) in left.iter().zip(right) {
            if self.len == cap {
                self.start = (self.start + 1) % cap;
                self.len -= 1;
                self.dropped += 1;
            }
            self.data[(self.start + self.len) % cap] = [l, r];
            self.len += 1;
            self.peak = self.peak.max(l.abs()).max(r.abs());
        }
        self.frames += 1;
    }

    /// Takes up to `out.len()` frames; returns how many.
    fn pop_into(&mut self, out: &mut [[f32; 2]]) -> usize {
        let n = out.len().min(self.len);
        let cap = self.data.len();
        for (i, o) in out[..n].iter_mut().enumerate() {
            *o = self.data[(self.start + i) % cap];
        }
        self.start = (self.start + n) % cap;
        self.len -= n;
        n
    }

    /// Drops the oldest frames beyond `max`, so latency stays bounded when
    /// the mixer runs a little faster than the controller.
    fn trim(&mut self, max: usize) {
        if self.len > max {
            let extra = self.len - max;
            self.start = (self.start + extra) % self.data.len();
            self.len = max;
            self.dropped += extra as u64;
        }
    }

    fn clear(&mut self) {
        self.start = 0;
        self.len = 0;
    }
}

static RING_STATE: Mutex<Option<Ring>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Ring>> {
    RING_STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The `Pad` group's frames (its one channel on both sides), for the speaker.
static SPEAKER_RING: Mutex<Option<Ring>> = Mutex::new(None);

fn lock_speaker() -> std::sync::MutexGuard<'static, Option<Ring>> {
    SPEAKER_RING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Fills `out`, an interleaved buffer of `channels` channels: `haptics`
/// (stereo, before gain) on channels 3 and 4 (the actuators) at `gain`,
/// `speaker` on channels 1 and 2 (the pad's speaker, or a headset plugged
/// into it) at `speaker_gain`. Frames past the end of either are silence, as
/// is every other channel.
fn interleave(
    haptics: &[[f32; 2]],
    speaker: &[[f32; 2]],
    gain: f32,
    speaker_gain: f32,
    channels: usize,
    out: &mut [f32],
) {
    out.fill(0.0);
    if channels < 4 {
        return;
    }
    for (i, o) in out.chunks_exact_mut(channels).enumerate() {
        if let Some(frame) = speaker.get(i) {
            o[0] = (frame[0] * speaker_gain).clamp(-1.0, 1.0);
            o[1] = (frame[1] * speaker_gain).clamp(-1.0, 1.0);
        }
        if let Some(frame) = haptics.get(i) {
            o[2] = (frame[0] * gain).clamp(-1.0, 1.0);
            o[3] = (frame[1] * gain).clamp(-1.0, 1.0);
        }
    }
}

// Reserve the Pad group for as long as a live HID DualSense exists, including
// the interval before the first audio handshake. A paired but sleeping pad,
// a DualShock 4 or an orphaned Windows audio endpoint must never reserve it.
static DUALSENSES: AtomicUsize = AtomicUsize::new(0);

pub(super) struct DualSenseConnection(());
impl DualSenseConnection {
    pub(super) fn acquire() -> Self {
        if DUALSENSES.fetch_add(1, Ordering::AcqRel) == 0 {
            refresh_route_six();
        }
        Self(())
    }
}
impl Drop for DualSenseConnection {
    fn drop(&mut self) {
        if DUALSENSES.fetch_sub(1, Ordering::AcqRel) == 1 {
            refresh_route_six();
            clear_speaker();
        }
    }
}

fn reserved() -> bool {
    DUALSENSES.load(Ordering::Acquire) != 0 && PAD_GROUP.load(Ordering::Acquire) != 0
}

// Transport readiness only determines whether we deliver or discard Pad PCM.
// It never redirects that PCM to the system speakers.
pub(super) const USB: usize = 1;
pub(super) const BLUETOOTH: usize = 2;
static SPEAKER: AtomicBool = AtomicBool::new(false);
// The haptics hook alone does not mean that this build supports the Pad group.
static SPEAKER_ROUTING: AtomicBool = AtomicBool::new(false);
static TRANSPORT: AtomicUsize = AtomicUsize::new(0);
static USB_READY: AtomicBool = AtomicBool::new(false);
static PAD_DESCRIBED: AtomicBool = AtomicBool::new(false);
static SPK_DB: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static PREVIEW: AtomicBool = AtomicBool::new(false);
static SPEAKER_FRAMES: AtomicUsize = AtomicUsize::new(0);

const SPEAKER_MIN_DB: i32 = -30;
const SPEAKER_MAX_DB: i32 = 24;

#[cfg(test)]
fn speaker_scale(db: i32) -> f32 {
    10.0_f32.powf(db.clamp(SPEAKER_MIN_DB, SPEAKER_MAX_DB) as f32 / 20.0)
}

fn speaker_gain_db(raw: Option<&str>) -> i32 {
    raw.and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|db| db.is_finite())
        .map_or(0, |db| db.round() as i32)
        .clamp(SPEAKER_MIN_DB, SPEAKER_MAX_DB)
}

/// Read the same launch values for the F1 controls and the title mixer.
pub(super) fn speaker_launch_values() -> (bool, i32, bool) {
    let enabled =
        |key| parse_haptics_setting(std::env::var(key).ok().as_deref()) != HapticsSetting::Off;
    (
        enabled("LARP_DS_SPEAKER"),
        speaker_gain_db(std::env::var("LARP_DS_SPEAKER_GAIN_DB").ok().as_deref()),
        enabled("LARP_DS_SPEAKER_RADIO"),
    )
}

pub(super) fn speaker_db() -> i32 {
    SPK_DB.load(Ordering::Acquire)
}

// Only an explicit F1 gain edit can arm feedback. Never route a preview
// through the title, Windows main mix, or the haptics channels.
#[cfg(windows)]
pub(super) fn set_menu_speaker(enabled: bool, gain_db: i32, radio: bool) {
    let before = speaker_db();
    set_live_speaker(enabled, gain_db, radio);
    if enabled && before != speaker_db() && speaker_live() {
        PREVIEW.store(true, Ordering::Release);
    }
}

pub(super) fn poll_preview(transport: usize, preview: &mut Preview) {
    if !playing(transport) {
        *preview = Preview::default();
    } else if PREVIEW.load(Ordering::Acquire) && PREVIEW.swap(false, Ordering::AcqRel) {
        preview.trigger();
    }
}

#[cfg(test)]
pub(super) fn volume() -> f32 {
    if SPEAKER.load(Ordering::Acquire) {
        speaker_scale(speaker_db())
    } else {
        0.0
    }
}

pub(super) fn can_select(transport: usize) -> bool {
    SPEAKER.load(Ordering::Acquire)
        && ACTIVE.load(Ordering::Acquire)
        && !STOPPING.load(Ordering::Acquire)
        && reserved()
        && (transport == BLUETOOTH || (transport == USB && USB_READY.load(Ordering::Acquire)))
}

fn speaker_live() -> bool {
    can_select(TRANSPORT.load(Ordering::Acquire))
}

fn clear_speaker() {
    if let Some(ring) = lock_speaker().as_mut() {
        ring.clear();
    }
}

pub(super) fn publish_transport(transport: usize) -> bool {
    if transport != 0 && !can_select(transport) {
        return false;
    }
    if TRANSPORT.swap(transport, Ordering::AcqRel) == transport {
        return true;
    }
    PREVIEW.store(false, Ordering::Release);
    clear_speaker();
    tracing::info!(
        output = match transport {
            USB => "DualSense USB",
            BLUETOOTH => "DualSense Bluetooth",
            _ if reserved() => "DualSense muted",
            _ => "main",
        },
        frames = SPEAKER_FRAMES.swap(0, Ordering::Relaxed),
        lookups = pad_route::ROUTED.swap(0, Ordering::Relaxed),
        "VI: controller speaker route changed"
    );
    transport == 0 || playing(transport)
}

pub(super) fn playing(transport: usize) -> bool {
    TRANSPORT.load(Ordering::Acquire) == transport && speaker_live()
}

pub(super) fn pop_speaker(transport: usize, out: &mut [[f32; 2]]) -> usize {
    if TRANSPORT.load(Ordering::Acquire) != transport || !speaker_live() {
        return 0;
    }
    let Some(ref mut ring) = *lock_speaker() else {
        return 0;
    };
    ring.trim(BACKLOG);
    let count = ring.pop_into(out);
    SPEAKER_FRAMES.fetch_add(count, Ordering::Relaxed);
    count
}

struct UsbReady;
impl UsbReady {
    fn start() -> Self {
        USB_READY.store(true, Ordering::Release);
        Self
    }
}
impl Drop for UsbReady {
    fn drop(&mut self) {
        USB_READY.store(false, Ordering::Release);
        if TRANSPORT
            .compare_exchange(USB, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            clear_speaker();
            tracing::info!("VI: USB stream lost, waiting for the DualSense audio endpoint");
        }
    }
}

#[cfg(test)]
#[test]
fn speaker_gain_is_bounded_even_for_invalid_profiles() {
    for invalid in [None, Some("NaN"), Some("inf"), Some("bad")] {
        assert_eq!(speaker_gain_db(invalid), 0);
    }
    assert_eq!(speaker_gain_db(Some(" +6 ")), 6);
    assert_eq!(speaker_gain_db(Some("40")), 24);
    assert_eq!(speaker_gain_db(Some("-42")), -30);
    assert_eq!(speaker_scale(0), 1.0);
    assert!((speaker_scale(-6) - 0.501_187).abs() < 1e-5);
    assert!((speaker_scale(6) - 1.995_262).abs() < 1e-5);
    assert_eq!(speaker_scale(i32::MAX), speaker_scale(24));
    assert_eq!(speaker_scale(i32::MIN), speaker_scale(-30));
}

/// The actuator gain's range in dB, for the variable and the F10 row alike.
const GAIN_DB_RANGE: std::ops::RangeInclusive<f32> = -24.0..=24.0;

/// The linear actuator gain for `db`, clamped to [`GAIN_DB_RANGE`]; `None`
/// for NaN or an infinity.
fn linear_gain(db: f32) -> Option<f32> {
    db.is_finite()
        .then(|| 10f32.powf(db.clamp(*GAIN_DB_RANGE.start(), *GAIN_DB_RANGE.end()) / 20.0))
}

/// The start gain from `LARP_HAPTICS_GAIN_DB`'s text: [`DEFAULT_GAIN_DB`]
/// when it is unset or not a number, and clamped like the F10 row, so a
/// value such as `40` cannot turn every effect into a clipped full-strength
/// buzz.
fn gain_from_text(text: Option<&str>) -> f32 {
    let db = text
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|db| db.is_finite());
    if let Some(db) = db.filter(|db| !GAIN_DB_RANGE.contains(db)) {
        tracing::warn!(db, "LARP_HAPTICS_GAIN_DB is outside -24..+24 dB; clamped");
    }
    db.and_then(linear_gain)
        .unwrap_or_else(|| 10f32.powf(DEFAULT_GAIN_DB / 20.0))
}

fn gain_from_env() -> f32 {
    gain_from_text(std::env::var("LARP_HAPTICS_GAIN_DB").ok().as_deref())
}

/// The `PadHaptics` group, once the title has made it.
///
/// # Safety
/// The title's image is mapped at `base`.
unsafe fn pad_haptics_group(base: usize) -> Option<usize> {
    // SAFETY: globals of the mapped image; the manager and its groups are the
    // title's, alive while its mixer runs.
    unsafe {
        let manager = std::ptr::read_volatile((base + MANAGER) as *const usize);
        if manager == 0 {
            return None;
        }
        let id = std::ptr::read_volatile((base + PAD_HAPTICS_ID) as *const u16);
        let count = std::ptr::read_volatile((manager + GROUP_COUNT) as *const u32);
        let groups = std::ptr::read_volatile((manager + GROUPS) as *const usize);
        (id != 0xffff && u32::from(id) < count && groups != 0)
            .then(|| groups + usize::from(id) * GROUP_SIZE)
    }
}

/// In front of the mixer's per-group output step.
unsafe extern "system" fn output_step(group: usize) -> usize {
    if ACTIVE.load(Ordering::Relaxed) {
        let base = IMAGE.load(Ordering::Relaxed);
        // SAFETY: the title's group, on its mixer thread, after the frame's mix and effects.
        unsafe {
            if !LIVE_DISABLED.load(Ordering::Relaxed) && pad_haptics_group(base) == Some(group) {
                take(
                    group,
                    &RING_STATE,
                    &DESCRIBED,
                    "haptics: first PadHaptics frame",
                );
            } else if group != 0 && PAD_GROUP.load(Ordering::Acquire) == group && speaker_live() {
                take(
                    group,
                    &SPEAKER_RING,
                    &PAD_DESCRIBED,
                    "haptics: first Pad (speaker) frame",
                );
            }
        }
    }
    let original = TRAMPOLINE.load(Ordering::Relaxed);
    // SAFETY: our trampoline executes the displaced prologue and jumps back.
    unsafe {
        std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(original)(group)
    }
}

/// Copies the group's frame into `ring` (a one-channel group on both sides).
///
/// # Safety
/// `group` is one of the title's groups, during its output step.
unsafe fn take(group: usize, ring: &Mutex<Option<Ring>>, described: &AtomicBool, what: &str) {
    // SAFETY: fields of the title's group; its buffers hold FRAME floats each.
    unsafe {
        let channels = std::ptr::read_volatile((group + GROUP_CHANNELS) as *const u32) as usize;
        let buffers = (group + GROUP_BUFFERS) as *const *const f32;
        if LOG.load(Ordering::Relaxed) && !described.swap(true, Ordering::Relaxed) {
            tracing::info!(
                group = format_args!("{group:#x}"),
                channels,
                output = format_args!(
                    "{:#x}",
                    std::ptr::read_volatile((group + GROUP_OUTPUT) as *const usize)
                ),
                sends = std::ptr::read_volatile((group + GROUP_SENDS) as *const u32),
                "{what}"
            );
        }
        if channels == 0 {
            return;
        }
        let left = *buffers;
        let right = if channels >= 2 { *buffers.add(1) } else { left };
        if left.is_null() || right.is_null() {
            return;
        }
        let left = std::slice::from_raw_parts(left, FRAME);
        let right = std::slice::from_raw_parts(right, FRAME);
        if let Some(ring) = ring.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            ring.push(left, right);
        }
    }
}

/// Starts the WASAPI player thread and enables ring capture once (at startup
/// when a PlayStation pad is present or `LARP_DS_HAPTICS=1`, or later when a
/// PlayStation pad connects after launch).
#[cfg(windows)]
fn start_player() {
    if STOPPING.load(Ordering::Acquire) {
        return;
    }
    if PLAYER_STARTED.swap(true, Ordering::AcqRel) {
        // Both outputs may have been muted while the worker was still alive.
        ACTIVE.store(true, Ordering::Release);
        return;
    }
    *lock() = Some(Ring::new(RING));
    *lock_speaker() = Some(Ring::new(RING));
    ACTIVE.store(true, Ordering::Release);
    if let Err(e) = std::thread::Builder::new()
        .name("larp-haptics".into())
        .spawn(player::run)
    {
        ACTIVE.store(false, Ordering::Release);
        PLAYER_STARTED.store(false, Ordering::Release);
        tracing::warn!(error = %e, "haptics: the player thread did not start");
        return;
    }
    tracing::info!(
        gain_db = format_args!(
            "{:.1}",
            20.0 * f32::from_bits(GAIN.load(Ordering::Relaxed)).log10()
        ),
        log = LOG.load(Ordering::Relaxed),
        speaker = SPEAKER.load(Ordering::Acquire),
        "VI: controller audio ready, independent Pad and PadHaptics groups"
    );
}

#[cfg(windows)]
static WAKE_SEQ: Mutex<u64> = Mutex::new(0);
#[cfg(windows)]
static WAKE: Condvar = Condvar::new();

#[cfg(windows)]
fn wake_seq() -> u64 {
    *WAKE_SEQ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(windows)]
fn wake_player() {
    let mut seq = WAKE_SEQ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *seq = seq.wrapping_add(1);
    WAKE.notify_all();
}

#[cfg(windows)]
fn wait_for_retry(since_seq: u64, timeout: std::time::Duration) {
    let guard = WAKE_SEQ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = WAKE.wait_timeout_while(guard, timeout, |seq| {
        *seq == since_seq && !STOPPING.load(Ordering::Acquire)
    });
}

/// Called by [`super::playstation`] when a PlayStation pad connects after
/// launch so USB PadHaptics starts automatically even if the pad was asleep or
/// unplugged at startup, and wakes an already-running player thread immediately
/// on USB replug instead of waiting out the 3-second retry sleep.
#[cfg(windows)]
pub(super) fn on_playstation_connected() {
    if HOOKED.load(Ordering::Acquire)
        && !STOPPING.load(Ordering::Acquire)
        && (!LIVE_DISABLED.load(Ordering::Acquire) || SPEAKER.load(Ordering::Acquire))
    {
        start_player();
        wake_player();
    }
}

/// F1 controls delivery independently of USB vibration. The title still sends
/// dedicated effects to Pad while muted, including during a new HID handshake.
#[cfg(windows)]
pub(super) fn set_live_speaker(enabled: bool, gain_db: i32, radio: bool) {
    if !SPEAKER_ROUTING.load(Ordering::Acquire) || STOPPING.load(Ordering::Acquire) {
        return;
    }
    SPK_DB.store(gain_db.clamp(SPEAKER_MIN_DB, SPEAKER_MAX_DB), Ordering::Release);
    let changed = SPEAKER.swap(enabled, Ordering::AcqRel) != enabled;
    pad_route::set_live_radio(radio);
    if !enabled {
        if changed {
            // Invalidate queued packets even if the user unmutes before the
            // next HID poll. The owner will close and start a fresh stream.
            publish_transport(0);
            clear_speaker();
            if LIVE_DISABLED.load(Ordering::Acquire) {
                ACTIVE.store(false, Ordering::Release);
            }
        }
    } else if DUALSENSES.load(Ordering::Acquire) != 0
        && (changed || !ACTIVE.load(Ordering::Acquire))
    {
        // If still disconnected, the next HID connection starts it instead.
        start_player();
        wake_player();
    }
}

/// Updates the USB actuator gain live in dB (clamped to `-24..=24` dB).
#[allow(dead_code)] // live F10 setting in LarpCity; VODKA sets it at start
pub(super) fn set_gain_db(db: f32) {
    if let Some(linear) = linear_gain(db) {
        GAIN.store(linear.to_bits(), Ordering::Relaxed);
    }
}

/// Whether the PadHaptics mixer hook is installed (so live toggling is available).
#[cfg(windows)]
#[allow(dead_code)] // live F10 setting in LarpCity; VODKA sets it at start
pub(super) fn is_hooked() -> bool {
    HOOKED.load(Ordering::Acquire)
}

/// Applies a live USB PadHaptics mode (`"0"`, `"1"`, or `"auto"`) from the F10
/// menu. Returns `true` if applied immediately, or `false` if the mixer hook
/// was disabled at startup (requires restart).
#[cfg(windows)]
#[allow(dead_code)] // live F10 setting in LarpCity; VODKA sets it at start
pub(super) fn set_live_mode(mode: &str) -> bool {
    if !HOOKED.load(Ordering::Acquire) || STOPPING.load(Ordering::Acquire) {
        return false;
    }
    match parse_haptics_setting(Some(mode)) {
        HapticsSetting::Off => {
            LIVE_DISABLED.store(true, Ordering::Release);
            ACTIVE.store(SPEAKER.load(Ordering::Acquire), Ordering::Release);
            if let Some(ring) = lock().as_mut() {
                ring.clear();
            }
        }
        HapticsSetting::ForceOn => {
            LIVE_DISABLED.store(false, Ordering::Release);
            if PLAYER_STARTED.load(Ordering::Acquire) {
                ACTIVE.store(true, Ordering::Release);
            } else {
                start_player();
            }
        }
        HapticsSetting::Auto => {
            LIVE_DISABLED.store(false, Ordering::Release);
            if super::playstation::present() {
                if PLAYER_STARTED.load(Ordering::Acquire) {
                    ACTIVE.store(true, Ordering::Release);
                } else {
                    start_player();
                }
            } else {
                ACTIVE.store(false, Ordering::Release);
                if let Some(ring) = lock().as_mut() {
                    ring.clear();
                }
            }
        }
    }
    true
}

/// Stops ring capture and signals the WASAPI player thread to stop on exit.
/// Safe and idempotent when called repeatedly or when haptics was never started.
#[cfg(windows)]
pub(super) fn stop() {
    STOPPING.store(true, Ordering::Release);
    ACTIVE.store(false, Ordering::Release);
    publish_transport(0);
    clear_speaker();
    if let Some(ring) = lock().as_mut() {
        ring.clear();
    }
    wake_player();
}

#[cfg(all(windows, test))]
pub(super) fn player_started_for_test() -> bool {
    PLAYER_STARTED.load(Ordering::Acquire)
}

#[cfg(all(windows, test))]
pub(super) fn reset_for_test() {
    STOPPING.store(false, Ordering::Release);
    ACTIVE.store(false, Ordering::Release);
    LIVE_DISABLED.store(false, Ordering::Release);
}

/// Puts the hook in front of the mixer's output step and starts the player
/// when enabled (on by default when a PlayStation controller is detected or
/// connects later; `LARP_DS_HAPTICS=0` disables it).
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and nothing of it runs yet.
#[cfg(windows)]
pub(super) unsafe fn apply_asked(base: usize, size: usize) {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualProtect,
    };
    let setting = parse_haptics_setting(std::env::var("LARP_DS_HAPTICS").ok().as_deref());
    let detect = super::playstation::mode() != super::playstation::Mode::Off;
    let (speaker, gain_db, radio) = speaker_launch_values();
    LIVE_DISABLED.store(setting == HapticsSetting::Off, Ordering::Release);
    if !detect && setting != HapticsSetting::ForceOn {
        return;
    }
    SPK_DB.store(gain_db.clamp(SPEAKER_MIN_DB, SPEAKER_MAX_DB), Ordering::Release);
    LOG.store(
        super::playstation::env_flag("LARP_HAPTICS_LOG"),
        Ordering::Relaxed,
    );
    if OUTPUT_STEP + OUTPUT_PROLOGUE.len() > size {
        return;
    }
    let at = base + OUTPUT_STEP;
    // SAFETY: inside the mapped image (checked above); nothing runs yet.
    let found = unsafe { std::slice::from_raw_parts(at as *const u8, OUTPUT_PROLOGUE.len()) };
    if found != OUTPUT_PROLOGUE {
        tracing::warn!(
            "haptics: not hooked, the mixer's output step is not the expected code (another build?)"
        );
        return;
    }
    let jump = |to: usize| -> [u8; 14] {
        let mut j = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        j[6..].copy_from_slice(&(to as u64).to_le_bytes());
        j
    };
    // SAFETY: a fresh page of our own for the trampoline.
    let trampoline = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            64,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    }
    .cast::<u8>();
    if trampoline.is_null() {
        return;
    }
    // SAFETY: our page: the displaced prologue, then a jump back after it.
    unsafe {
        std::ptr::copy_nonoverlapping(OUTPUT_PROLOGUE.as_ptr(), trampoline, OUTPUT_PROLOGUE.len());
        let back = jump(at + OUTPUT_PROLOGUE.len());
        std::ptr::copy_nonoverlapping(
            back.as_ptr(),
            trampoline.add(OUTPUT_PROLOGUE.len()),
            back.len(),
        );
    }
    GAIN.store(gain_from_env().to_bits(), Ordering::Relaxed);
    TRAMPOLINE.store(trampoline as usize, Ordering::Relaxed);
    IMAGE.store(base, Ordering::Relaxed);
    let mut patch = [0x90u8; OUTPUT_PROLOGUE.len()];
    patch[..14].copy_from_slice(&jump(
        output_step as unsafe extern "system" fn(usize) -> usize as usize,
    ));
    let mut old = 0;
    // SAFETY: the title's function head (checked above), made writable for the write and put back.
    unsafe {
        if VirtualProtect(
            at as *const _,
            patch.len(),
            PAGE_EXECUTE_READWRITE,
            &mut old,
        ) == 0
        {
            tracing::warn!("haptics: not hooked, the mixer's code would not become writable");
            return;
        }
        std::ptr::copy_nonoverlapping(patch.as_ptr(), at as *mut u8, patch.len());
        VirtualProtect(at as *const _, patch.len(), old, &mut old);
    }
    if detect {
        // Install routing even with a muted speaker. The dedicated group has
        // no output or sends, so unconsumed frames never reach the main mix.
        // SAFETY: only the verified build, before any title thread runs.
        if unsafe { pad_route::hook_pad_speaker(base, size) } {
            pad_route::set_live_radio(radio);
            SPEAKER.store(speaker, Ordering::Release);
            SPEAKER_ROUTING.store(true, Ordering::Release);
            // Start the existing HID watcher before title audio setup, including
            // when SDL already supplies input and the input fallback never runs.
            super::playstation::pads_into(&mut Vec::new());
            tracing::info!(speaker, "VI: exclusive DualSense speaker routing enabled");
        } else {
            tracing::warn!("VI: unsupported speaker routing, game audio stays on the main output");
        }
    }
    HOOKED.store(true, Ordering::Release);
    if setting == HapticsSetting::ForceOn
        || ((setting != HapticsSetting::Off || SPEAKER.load(Ordering::Acquire))
            && (DUALSENSES.load(Ordering::Acquire) != 0 || super::playstation::present()))
    {
        start_player();
    } else {
        tracing::info!(
            "haptics: mixer hook ready in standby (will start automatically when a PlayStation pad connects; LARP_DS_HAPTICS=0 disables vibration)"
        );
    }
}

/// Plays the ring on the controller's audio endpoint.
#[cfg(windows)]
mod player {
    use super::{BACKLOG, GAIN, LOG, RATE, STOPPING, interleave, lock};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE_ACTIVE, IAudioClient, IAudioRenderClient, IMMDevice,
        IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        STGM_READ,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::core::GUID;

    /// `PKEY_Device_FriendlyName`.
    const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    /// Buffer asked of WASAPI and how full we keep it (100 ns units / frames).
    const BUFFER_HNS: i64 = 400_000;
    const TARGET_FRAMES: u32 = RATE / 1000 * 25;
    /// `WAVE_FORMAT_IEEE_FLOAT` and `WAVE_FORMAT_EXTENSIBLE`.
    const FLOAT_TAG: u16 = 3;
    const EXTENSIBLE_TAG: u16 = 0xfffe;
    /// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT`.
    const FLOAT_SUBTYPE: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

    pub fn run() {
        // SAFETY: COM on this thread of ours.
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            tracing::warn!(error = %e, "haptics: no COM; not played");
            return;
        }
        let mut announced = false;
        while !STOPPING.load(Ordering::Acquire) {
            let before_probe = super::wake_seq();
            // SAFETY: COM calls with parameters built here.
            match unsafe { find() } {
                Ok(Some((device, name))) => {
                    announced = false;
                    // SAFETY: as above.
                    if let Err(e) = unsafe { play(&device, &name) } {
                        if !STOPPING.load(Ordering::Acquire) {
                            tracing::warn!(error = %e, "haptics: playback stopped; looking for the controller again");
                        }
                    }
                }
                Ok(None) if !announced => {
                    tracing::debug!(
                        "VI: no wired DualSense audio device, Bluetooth uses HID independently"
                    );
                    announced = true;
                }
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "haptics: could not list audio endpoints"),
            }
            if let Some(ring) = lock().as_mut() {
                ring.clear();
            }
            if STOPPING.load(Ordering::Acquire) {
                break;
            }
            super::wait_for_retry(before_probe, Duration::from_secs(3));
        }
    }

    /// Whether an endpoint name is the controller's.
    pub(super) fn is_dualsense(name: &str) -> bool {
        name.contains("DualSense") || name.contains("Wireless Controller")
    }

    /// Picks the unique DualSense candidate whose probed channel count
    /// is 4, skipping non-DualSense endpoints and any candidate whose probe
    /// fails (e.g. a stale or asleep Bluetooth "Wireless Controller" endpoint).
    pub(super) fn select_endpoint<D, E, I, F>(
        candidates: I,
        mut probe_channels: F,
    ) -> Option<(D, String)>
    where
        I: IntoIterator<Item = (D, String)>,
        F: FnMut(&D, &str) -> Result<u16, E>,
        E: std::fmt::Display,
    {
        let mut selected = None;
        for (device, name) in candidates {
            if !is_dualsense(&name) {
                continue;
            }
            match probe_channels(&device, &name) {
                Ok(4) if selected.is_some() => return None,
                Ok(4) => selected = Some((device, name)),
                Ok(channels) => {
                    tracing::debug!(
                        name,
                        channels,
                        "haptics: skipping non-4-channel controller endpoint"
                    );
                }
                Err(error) => {
                    tracing::debug!(name, %error, "haptics: skipping unavailable controller endpoint");
                }
            }
        }
        selected
    }

    /// The controller's endpoint: a render endpoint by its name, with 4 channels.
    unsafe fn find() -> windows::core::Result<Option<(IMMDevice, String)>> {
        // SAFETY: COM calls with parameters built here; the property and the
        // mix format are read, then freed.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let count = list.GetCount()?;
            let mut candidates = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(device) = list.Item(i) else {
                    continue;
                };
                let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
                    continue;
                };
                let Ok(mut value) = store.GetValue(&FRIENDLY_NAME) else {
                    continue;
                };
                let inner = &value.Anonymous.Anonymous;
                let name = if inner.vt == VT_LPWSTR && !inner.Anonymous.pwszVal.is_null() {
                    inner.Anonymous.pwszVal.to_string().unwrap_or_default()
                } else {
                    String::new()
                };
                let _ = PropVariantClear(&mut value);
                candidates.push((device, name));
            }
            Ok(select_endpoint(candidates, |device, _| {
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
                let format = client.GetMixFormat()?;
                if format.is_null() {
                    return Ok(0);
                }
                let channels = (*format).nChannels;
                CoTaskMemFree(Some(format as *const _));
                Ok::<u16, windows::core::Error>(channels)
            }))
        }
    }

    unsafe fn play(device: &IMMDevice, name: &str) -> windows::core::Result<()> {
        // SAFETY: COM calls with parameters built here; the render buffer is
        // written only between `GetBuffer` and `ReleaseBuffer`.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            if format.is_null() {
                tracing::warn!(
                    name,
                    "haptics: controller returned null mix format; retrying"
                );
                return Ok(());
            }
            let f = *format;
            let float = f.wFormatTag == FLOAT_TAG
                || (f.wFormatTag == EXTENSIBLE_TAG && f.cbSize >= 22 && {
                    // WAVEFORMATEXTENSIBLE: SubFormat after the 18-byte header and 6 more bytes.
                    let sub = (format as *const u8)
                        .add(24)
                        .cast::<GUID>()
                        .read_unaligned();
                    sub == FLOAT_SUBTYPE
                });
            let channels = usize::from(f.nChannels);
            let rate = f.nSamplesPerSec;
            let bits = f.wBitsPerSample;
            let result =
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER_HNS, 0, format, None);
            CoTaskMemFree(Some(format as *const _));
            result?;
            if !(float && bits == 32 || !float && bits == 16) {
                tracing::warn!(
                    bits,
                    float,
                    "haptics: the controller's mix format is not 32-bit float or 16-bit; not played"
                );
                return Ok(());
            }
            if rate != RATE || channels != 4 {
                tracing::warn!(
                    rate,
                    channels,
                    "VI: expected four 48 kHz controller channels"
                );
                return Ok(());
            }
            let size = client.GetBufferSize()?;
            let render: IAudioRenderClient = client.GetService()?;
            client.Start()?;
            let _transport = super::UsbReady::start();
            let mut voice = vec![[0.0f32; 2]; size as usize];
            let mut speaker = super::SpeakerLevel::default();
            let mut preview = super::Preview::default();
            tracing::info!(
                name,
                channels,
                rate,
                bits,
                buffer = size,
                "VI: USB controller stream ready"
            );
            let target = TARGET_FRAMES.min(size);
            let mut frames = vec![[0f32; 2]; size as usize];
            let mut mixed = vec![0f32; size as usize * channels];
            let mut logged = Instant::now();
            let (mut played, mut starved) = (0u64, 0u64);
            while !STOPPING.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(3));
                if STOPPING.load(Ordering::Acquire) {
                    break;
                }
                let padding = client.GetCurrentPadding()?;
                if padding >= target {
                    continue;
                }
                let want = (target - padding) as usize;
                let (got, stats) = {
                    let mut guard = lock();
                    let Some(ring) = guard.as_mut() else {
                        return Ok(());
                    };
                    ring.trim(BACKLOG);
                    let got = ring.pop_into(&mut frames[..want]);
                    let stats = (ring.frames, ring.dropped, ring.peak);
                    if LOG.load(Ordering::Relaxed) && logged.elapsed() >= Duration::from_secs(5) {
                        ring.frames = 0;
                        ring.dropped = 0;
                        ring.peak = 0.0;
                    }
                    (got, stats)
                };
                // A phone tone can be the only active sound on the controller.
                let haptic_frames = got;
                let voice_frames = super::pop_speaker(super::USB, &mut voice[..want]);
                super::poll_preview(super::USB, &mut preview);
                let voice_frames = preview.render(&mut voice[..want], voice_frames);
                if voice_frames > 0 {
                    speaker.apply_live(&mut voice[..voice_frames], super::speaker_db());
                }
                let got = haptic_frames.max(voice_frames);
                if got > 0 {
                    let data = render.GetBuffer(got as u32)?;
                    let gain = f32::from_bits(GAIN.load(Ordering::Relaxed));
                    let out = &mut mixed[..got * channels];
                    interleave(
                        &frames[..haptic_frames],
                        &voice[..voice_frames],
                        gain,
                        1.0,
                        channels,
                        out,
                    );
                    if float {
                        std::ptr::copy_nonoverlapping(out.as_ptr(), data.cast::<f32>(), out.len());
                    } else {
                        let data = std::slice::from_raw_parts_mut(data.cast::<i16>(), out.len());
                        for (d, &s) in data.iter_mut().zip(out.iter()) {
                            *d = (s * 32767.0) as i16;
                        }
                    }
                    render.ReleaseBuffer(got as u32, 0)?;
                    played += got as u64;
                } else if padding == 0 {
                    starved += 1;
                }
                if LOG.load(Ordering::Relaxed) && logged.elapsed() >= Duration::from_secs(5) {
                    let secs = logged.elapsed().as_secs_f32();
                    tracing::info!(
                        mixer_frames_per_s = stats.0 as f32 / secs,
                        dropped = stats.1,
                        peak_db = 20.0 * stats.2.max(1e-9).log10(),
                        played_per_s = played as f32 / secs,
                        starved,
                        "haptics: levels"
                    );
                    logged = Instant::now();
                    played = 0;
                    starved = 0;
                }
            }
            let _ = client.Stop();
            Ok(())
        }
    }
}

/// Installs audio routing once, before the game's mixer starts.
#[cfg(windows)]
pub(super) fn install() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(base) = crate::runtime::main_image() else {
        return;
    };
    // SAFETY: called while the HLE modules are set up, before the title runs.
    unsafe { apply_asked(base, crate::runtime::image_size(base)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_order_and_drops_oldest() {
        let mut r = Ring::new(4);
        r.push(&[1.0, 2.0, 3.0], &[-1.0, -2.0, -3.0]);
        r.push(&[4.0, 5.0], &[-4.0, -5.0]);
        assert_eq!(r.dropped, 1);
        assert_eq!(r.frames, 2);
        assert_eq!(r.peak, 5.0);
        let mut out = [[0.0; 2]; 8];
        assert_eq!(r.pop_into(&mut out), 4);
        assert_eq!(
            out[..4],
            [[2.0, -2.0], [3.0, -3.0], [4.0, -4.0], [5.0, -5.0]]
        );
        assert_eq!(r.pop_into(&mut out), 0);
        r.push(&[1.0, 2.0, 3.0], &[0.0; 3]);
        r.trim(1);
        assert_eq!(r.pop_into(&mut out), 1);
        assert_eq!(out[0], [3.0, 0.0]);
    }

    #[test]
    fn speaker_plays_its_own_group_on_channels_1_and_2() {
        // The speaker's frames, not the haptics', go to channels 1 and 2.
        let mut out = [9.0f32; 8];
        interleave(
            &[[0.1, -0.2], [0.5, 0.9]],
            &[[0.25, 0.25]],
            1.0,
            2.0,
            4,
            &mut out,
        );
        assert_eq!(out, [0.5, 0.5, 0.1, -0.2, 0.0, 0.0, 0.5, 0.9]);
        // Speaker only: the actuators stay still.
        let mut out = [9.0f32; 8];
        interleave(&[], &[[0.3, 0.3], [-0.6, -0.6]], 8.0, 1.0, 4, &mut out);
        assert_eq!(out, [0.3, 0.3, 0.0, 0.0, -0.6, -0.6, 0.0, 0.0]);
        // A zero speaker gain keeps the speaker silent.
        let mut out = [9.0f32; 4];
        interleave(&[], &[[0.3, 0.3]], 1.0, 0.0, 4, &mut out);
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn interleaves_on_channels_3_and_4() {
        let mut out = [9.0f32; 8];
        interleave(&[[0.1, -0.2], [0.5, 0.9]], &[], 2.0, 0.0, 4, &mut out);
        assert_eq!(out, [0.0, 0.0, 0.2, -0.4, 0.0, 0.0, 1.0, 1.0]);
        // Fewer than 4 channels: nothing is played.
        let mut out = [9.0f32; 4];
        interleave(&[[0.1, 0.2], [0.3, 0.4]], &[], 1.0, 0.0, 2, &mut out);
        assert_eq!(out, [0.0; 4]);
    }

    #[cfg(windows)]
    #[test]
    fn endpoint_names() {
        assert!(player::is_dualsense(
            "Speakers (DualSense Wireless Controller)"
        ));
        assert!(player::is_dualsense("Speakers (Wireless Controller)"));
        assert!(!player::is_dualsense("Speakers (Realtek(R) Audio)"));
    }

    #[cfg(windows)]
    #[test]
    fn endpoint_selection_skips_failing_and_stereo_endpoints_to_reach_usb_4ch() {
        let candidates = vec![
            (0u32, "Speakers (Realtek(R) Audio)".to_owned()),
            (1u32, "Speakers (Wireless Controller)".to_owned()),
            (2u32, "Headset (Wireless Controller)".to_owned()),
            (3u32, "Speakers (DualSense Wireless Controller)".to_owned()),
        ];
        let picked = player::select_endpoint(candidates, |&id, _| match id {
            1 => Err("AUDCLNT_E_DEVICE_INVALIDATED"),
            2 => Ok(2),
            3 => Ok(4),
            other => panic!("non-DualSense endpoint {other} should not be probed"),
        });
        assert_eq!(
            picked,
            Some((3u32, "Speakers (DualSense Wireless Controller)".to_owned()))
        );

        // When every matching candidate fails or is non-4-channel, returns None cleanly.
        let none = player::select_endpoint(
            vec![
                (10u32, "Speakers (Wireless Controller)".to_owned()),
                (11u32, "Headset (DualSense Wireless Controller)".to_owned()),
            ],
            |&id, _| if id == 10 { Err("unavailable") } else { Ok(2) },
        );
        assert_eq!(none, None);
        let ambiguous = player::select_endpoint(
            vec![
                (1u32, "DualSense".to_owned()),
                (2, "Wireless Controller".to_owned()),
            ],
            |_, _| Ok::<u16, &str>(4),
        );
        assert_eq!(ambiguous, None);
    }

    #[cfg(windows)]
    #[test]
    fn wake_player_interrupts_reconnect_wait_promptly() {
        use std::time::{Duration, Instant};

        let seq = wake_seq();
        let waker = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            wake_player();
        });
        let started = Instant::now();
        wait_for_retry(seq, Duration::from_secs(3));
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "retry wait should wake promptly on USB reconnect or shutdown"
        );
        waker.join().unwrap();
    }

    #[test]
    fn haptics_env_parser_trims_whitespace() {
        assert_eq!(parse_haptics_setting(None), HapticsSetting::Auto);
        assert_eq!(parse_haptics_setting(Some("")), HapticsSetting::Auto);
        assert_eq!(parse_haptics_setting(Some("   ")), HapticsSetting::Auto);
        assert_eq!(parse_haptics_setting(Some("0")), HapticsSetting::Off);
        // Windows cmd `set LARP_DS_HAPTICS=0 && ...` leaves a trailing space.
        assert_eq!(parse_haptics_setting(Some("0 ")), HapticsSetting::Off);
        assert_eq!(parse_haptics_setting(Some(" off ")), HapticsSetting::Off);
        assert_eq!(parse_haptics_setting(Some("FALSE")), HapticsSetting::Off);
        assert_eq!(parse_haptics_setting(Some("1")), HapticsSetting::ForceOn);
        assert_eq!(parse_haptics_setting(Some("1 ")), HapticsSetting::ForceOn);
        assert_eq!(
            parse_haptics_setting(Some(" true ")),
            HapticsSetting::ForceOn
        );
    }

    #[test]
    fn live_gain_updates_linear_scale_and_clamps() {
        set_gain_db(0.0);
        assert!((f32::from_bits(GAIN.load(Ordering::Relaxed)) - 1.0).abs() < 1e-5);
        set_gain_db(6.0);
        assert!((f32::from_bits(GAIN.load(Ordering::Relaxed)) - 1.995_262).abs() < 1e-4);
        set_gain_db(100.0);
        let max_scale = 10f32.powf(24.0 / 20.0);
        assert!((f32::from_bits(GAIN.load(Ordering::Relaxed)) - max_scale).abs() < 1e-4);
        set_gain_db(-100.0);
        let min_scale = 10f32.powf(-24.0 / 20.0);
        assert!((f32::from_bits(GAIN.load(Ordering::Relaxed)) - min_scale).abs() < 1e-5);
        set_gain_db(f32::NAN);
        set_gain_db(f32::INFINITY);
        assert!((f32::from_bits(GAIN.load(Ordering::Relaxed)) - min_scale).abs() < 1e-5);
    }

    #[test]
    fn the_start_gain_is_clamped_like_the_live_one() {
        let db = |db: f32| 10f32.powf(db / 20.0);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(close(gain_from_text(Some("40")), db(24.0)));
        assert!(close(gain_from_text(Some("-100")), db(-24.0)));
        assert!(close(gain_from_text(Some(" 8 ")), db(8.0)));
        assert!(close(gain_from_text(Some("0")), 1.0));
        for junk in [None, Some(""), Some("x"), Some("NaN"), Some("inf")] {
            assert!(close(gain_from_text(junk), db(DEFAULT_GAIN_DB)), "{junk:?}");
        }
    }
}

/// Explicit lab test. Run alone with a DualSense over Bluetooth and no VI session.
/// Uses the production HID reader, the production Opus encoder and the two
/// independent queues. No game image, system volume change or recording.
#[cfg(all(test, windows))]
#[test]
#[ignore = "plays two quiet notes on an attached Bluetooth DualSense"]
fn bluetooth_speaker_hardware_check() {
    use std::time::{Duration, Instant};
    struct Finish;
    impl Drop for Finish {
        fn drop(&mut self) {
            stop();
            super::playstation::stop_rumble();
            PAD_GROUP.store(0, Ordering::Release);
            SPEAKER.store(false, Ordering::Release);
        }
    }
    let _finish = Finish;
    // A non-null group token for the routing predicate. The title's mixer
    // hook isn't installed in this standalone test and no pointer is read.
    PAD_GROUP.store(1, Ordering::Release);
    *lock_speaker() = Some(Ring::new(RING));
    SPK_DB.store(-6, Ordering::Release);
    SPEAKER.store(true, Ordering::Release);
    ACTIVE.store(true, Ordering::Release);
    let mut pads = vec![];
    let wait = Instant::now();
    while !playing(BLUETOOTH) && wait.elapsed() < Duration::from_secs(8) {
        super::playstation::pads_into(&mut pads);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        playing(BLUETOOTH),
        "no Bluetooth audio handshake, live pads: {}",
        pads.len()
    );
    eprintln!("VI: BT speaker selected and 547-byte probe accepted");
    let start = Instant::now();
    for i in 0..100 {
        let data = std::array::from_fn::<_, FRAME, _>(|j| {
            let time = (i * FRAME + j) as f32 / RATE as f32;
            let (hz, t) = if time < 0.26 {
                (660.0, time)
            } else {
                (880.0, time - 0.26)
            };
            let ramp = (t.min(0.19 - t) * 90.0).clamp(0.0, 1.0);
            0.21 * ramp * (std::f32::consts::TAU * hz * t).sin()
        });
        lock_speaker().as_mut().unwrap().push(&data, &data);
        let deadline = start + Duration::from_secs_f64(((i + 1) * FRAME) as f64 / RATE as f64);
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
    }
    std::thread::sleep(Duration::from_millis(150));
    assert!(playing(BLUETOOTH));
    let samples = SPEAKER_FRAMES.load(Ordering::Acquire);
    let reports = super::speaker_link::AUDIO_SENT.load(Ordering::Acquire);
    eprintln!("VI: BT speaker consumed {samples} frames, {reports} non-silent reports accepted");
    assert!(samples >= 22000 && reports >= 15);
}

/// Test the HID/WASAPI state machine in a process without the title or any
/// actual device. Run alone: the ordinary shutdown tests also own these globals.
#[cfg(all(test, windows))]
#[test]
#[ignore = "requires exclusive use of controller globals, no hardware"]
fn speaker_lifecycle_without_device() {
    use super::speaker_link::Speaker;
    use std::time::{Duration, Instant};
    PAD_GROUP.store(1, Ordering::Release);
    *lock_speaker() = Some(Ring::new(RING));
    HOOKED.store(true, Ordering::Release);
    SPEAKER_ROUTING.store(true, Ordering::Release);
    LIVE_DISABLED.store(true, Ordering::Release);
    let mut usb = [0u8; 64];
    usb[0] = 1;
    let mut wired = Speaker::new(false, 48);
    let ready = UsbReady::start();
    // With no pad, Windows gets the original route. Both a mute and a
    // failed HID write must leave a connected controller's mix isolated.
    let route = pad_route::current_destinations;
    assert_eq!(route(), (2, false));
    // Applying a profile before connection must not enumerate or open hardware.
    set_live_speaker(true, 0, true);
    assert_eq!(volume(), 1.0);
    assert!(!player_started_for_test());
    set_live_speaker(false, -6, true);
    let first = DualSenseConnection::acquire();
    on_playstation_connected();
    assert!(!player_started_for_test());
    assert_eq!(route(), (6, true));
    let second = DualSenseConnection::acquire();
    drop(first);
    assert_eq!(route(), (6, true));
    wired.service(&usb, |_| panic!("speaker disabled"));
    assert!(!speaker_live());
    assert_eq!(route(), (6, true));
    // Simulate the resident worker without opening a physical audio endpoint.
    PLAYER_STARTED.store(true, Ordering::Release);
    set_live_speaker(true, -6, true);
    assert_eq!(volume(), speaker_scale(-6));
    {
        let mut extra = Speaker::new(false, 48);
        extra.service(&usb, |_| panic!("ambiguous USB controllers"));
        wired.service(&usb, |_| panic!("ambiguous USB controllers"));
    }
    wired.service(&usb, |_| true);
    assert!(playing(USB));
    assert!(LIVE_DISABLED.load(Ordering::Acquire));
    set_live_speaker(true, 0, false);
    assert_eq!(route(), (6, false));
    assert_eq!(volume(), 1.0);
    set_live_speaker(true, 99, true);
    assert_eq!(route(), (6, true));
    assert_eq!(volume(), speaker_scale(24));
    let mut updated = false;
    wired.service(&usb, |data| {
        assert_eq!(&data[..9], &[2, 0x20, 0, 0, 0, 0, 100, 0, 0]);
        updated = true;
        true
    });
    assert!(updated && playing(USB));
    wired.service(&usb, |_| panic!("duplicate USB control"));
    lock_speaker()
        .as_mut()
        .unwrap()
        .push(&[0.3; FRAME], &[0.3; FRAME]);
    set_live_speaker(false, 0, true);
    assert_eq!(volume(), 0.0);
    assert_eq!(route(), (6, true));
    assert!(!speaker_live());
    assert_eq!(lock_speaker().as_ref().unwrap().len, 0);
    // Even a rapid mute/unmute discards the old audio and reselects the pad.
    set_live_speaker(true, 0, true);
    wired.service(&usb, |data| data[8] == 0);
    wired.service(&usb, |data| data[8] == 0x30);
    assert!(playing(USB));
    assert!(LIVE_DISABLED.load(Ordering::Acquire));
    lock_speaker()
        .as_mut()
        .unwrap()
        .push(&[0.3; FRAME], &[0.3; FRAME]);
    usb[54] = 1;
    wired.service(&usb, |data| {
        assert_eq!(data[8], 0);
        true
    });
    assert!(!speaker_live());
    assert_eq!(lock_speaker().as_ref().unwrap().len, 0);
    assert_eq!(route(), (6, true));
    usb[54] = 0;
    wired.service(&usb, |_| true);
    assert!(playing(USB));
    drop(ready);
    assert!(!speaker_live());
    assert_eq!(route(), (6, true));
    wired.service(&usb, |_| true);
    let _ready = UsbReady::start();
    wired.service(&usb, |_| true);
    assert!(playing(USB));
    drop(wired);
    assert!(!speaker_live());
    drop(second);
    assert_eq!(route(), (2, false));
    let wireless = DualSenseConnection::acquire();

    let mut bt = [0u8; 78];
    bt[0] = 0x31;
    {
        let mut failed = Speaker::new(true, 547);
        failed.service(&bt, |_| false);
        assert!(!speaker_live());
        assert_eq!(route(), (6, true));
    }
    let mut radio = Speaker::new(true, 547);
    let mut ids = Vec::new();
    let start = Instant::now();
    while !speaker_live() && start.elapsed() < Duration::from_secs(2) {
        radio.service(&bt, |r| {
            ids.push(r[0]);
            true
        });
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(ids, vec![0x31, 0x39]);
    assert!(playing(BLUETOOTH));
    // Exercise the real encoder, control ordering and right-hand Opus data
    // after a long gap, at the user's maximum gain, without touching a pad.
    set_live_speaker(true, 24, true);
    let mut decoder = larp_opus::Decoder::new(48_000, 2).unwrap();
    let mut selected = 0;
    let mut report_count = 0;
    let mut decoded_peaks = Vec::new();
    let mut echo = [0; 4];
    let mut pump = |radio: &mut Speaker, duration: Duration| {
        let start = Instant::now();
        while start.elapsed() < duration {
            bt[45..49].copy_from_slice(&echo);
            radio.service(&bt, |r| {
                if r[0] == 0x31 {
                    assert_eq!(r[8], 100);
                    if selected == 0 {
                        assert_eq!([r[3], r[4], r[10], r[40]], [0x20, 0, 0, 0]);
                    } else {
                        assert_eq!([r[10], r[40]], [0x38, 2]);
                        echo.copy_from_slice(&r[35..39]);
                        assert_ne!(echo, [0; 4]);
                    }
                    selected += 1;
                } else {
                    assert_eq!(r[0], 0x39);
                    report_count += 1;
                    let mut peak = 0f32;
                    for packet in r[142..542].chunks_exact(200) {
                        let mut out = [0f32; 960];
                        assert_eq!(decoder.decode(packet, 480, &mut out), Ok(480));
                        peak = out[1..].iter().step_by(2).fold(peak, |a, b| a.max(b.abs()));
                    }
                    decoded_peaks.push(peak);
                }
                true
            });
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    pump(&mut radio, Duration::from_millis(450));
    for _ in 0..2 {
        let cue: [f32; FRAME] = std::array::from_fn(|j| {
            0.05417 * (std::f32::consts::TAU * j as f32 / 48.0).sin()
        });
        lock_speaker().as_mut().unwrap().push(&cue, &[0.0; FRAME]);
        pump(&mut radio, Duration::from_millis(680));
        assert!(playing(BLUETOOTH));
    }
    drop(pump);
    assert_eq!(selected, 3); // one gain refresh plus two idle wake-ups
    assert_eq!(report_count, 32); // 2 * (prime, short sound, bounded silent tail)
    for burst in decoded_peaks.chunks_exact(16) {
        assert!(burst[0] < 0.001 && burst[1] > 0.4 && burst[15] < 0.001, "{burst:?}");
    }
    set_live_speaker(true, -99, false);
    assert_eq!(volume(), speaker_scale(-30));
    assert!(playing(BLUETOOTH));
    assert_eq!(route(), (6, false));
    set_live_speaker(true, 0, true);
    let mut out = [[0f32; 2]; FRAME];
    assert_eq!(pop_speaker(USB, &mut out), 0);
    lock_speaker()
        .as_mut()
        .unwrap()
        .push(&[0.2; FRAME], &[0.2; FRAME]);
    let start = Instant::now();
    while speaker_live() && start.elapsed() < Duration::from_secs(2) {
        radio.service(&bt, |packet| packet[0] != 0x39);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!speaker_live());
    drop(radio);
    assert_eq!(route(), (6, true));
    drop(wireless);
    assert_eq!(route(), (2, false));
    SPEAKER.store(false, Ordering::Release);
    SPEAKER_ROUTING.store(false, Ordering::Release);
    PLAYER_STARTED.store(false, Ordering::Release);
    HOOKED.store(false, Ordering::Release);
    PAD_GROUP.store(0, Ordering::Release);
    reset_for_test();
}
