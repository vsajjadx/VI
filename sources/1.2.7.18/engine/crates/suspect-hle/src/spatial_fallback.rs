//! Diagnostic and fallback detour for the title's spatial audio endpoint
//! initializer (`suspect_game::spatial_audio::SpatialAudioInit`, `0x1E7_F580` on 1.0.2.1).
//!
//! On setups where the default playback device is a virtual audio router (such
//! as SteelSeries GG Sonar, #2451) or rejects `ISpatialAudioClient` (#3044),
//! the title's initializer returns 0, leaving `manager+0x52C == 0` and running
//! completely silent.
//!
//! Try the original initializer first. On failure, check which endpoints can
//! enumerate spatial formats and let the title select the actual format.
//! Retry the selected endpoint in stereo, then try other active outputs in
//! form-factor order. A failed stereo retry restores the original flag.
//!
//! The title calls the initializer again every 100 ms for as long as no
//! output starts (a playback device being removed, such as a controller's
//! headset jack). A pass that recovers nothing is not repeated for
//! [`RECOVERY_BACKOFF`], and the initializer is called again only on a
//! manager its cleanup left empty (see [`may_reenter`]).
//!
//! What the title is told of its output, and the way on when that fails, are
//! decided in [`crate::speakers`]: where surround was asked for, the channels
//! are kept before anything is given up for stereo.
//!
//! Adapted from upstream v1.3.0 (#3179 and #3794).

use std::cmp::Reverse;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::speakers::{self, Endpoint, Forced, Plan, status};

/// Signature of the title's spatial audio initializer (`0x1E7_F580` on 1.0.2.1).
///
/// Register layout verified from disassembly:
/// - `rcx`: `this`
/// - `rdx`: `IMMDevice*`
/// - `r8d`: `headphones` flag (`0` or `1`)
/// - `r9d`: `device_changed` flag (`0` or `1`)
/// - `[rsp+0x28]`: `config` pointer
/// - `eax`: `1` on success, `0` on failure
type SpatialInitFn =
    unsafe extern "system" fn(*mut c_void, *mut c_void, u32, u32, *const c_void) -> u32;

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static FORCE_STEREO_ADDR: AtomicUsize = AtomicUsize::new(0);
static FORCED: Mutex<Forced> = Mutex::new(Forced::new());

/// Installs the detour for [`suspect_game::spatial_audio::SpatialAudioInit`] before any
/// title thread runs.
///
/// # Safety
/// `base` is the mapped title image matching `spec`, and no title thread is
/// running yet.
pub unsafe fn install(
    base: usize,
    spec: &suspect_game::spatial_audio::SpatialAudioInit,
) -> Result<(), suspect_loader::DetourError> {
    FORCE_STEREO_ADDR.store(base + spec.force_stereo_rva, Ordering::Release);
    // SAFETY: caller guarantees `base` matches `spec` and no title code runs yet.
    unsafe {
        suspect_loader::detour(
            base + spec.init.rva,
            spec.init.entry,
            spec.init.rip_relative,
            hook_spatial_init as *const () as usize,
            &ORIGINAL,
        )
    }
}

/// Summary of an active render endpoint used by the pure candidate selector.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CandidateInfo {
    /// Index in the list of successfully retrieved devices.
    index: usize,
    /// Endpoint ID (`IMMDevice::GetId`), if readable.
    id: Option<String>,
    /// Friendly name (`PKEY_Device_FriendlyName`), if readable.
    friendly_name: Option<String>,
    /// `EndpointFormFactor` (`PKEY_AudioEndpoint_FormFactor`), if readable.
    form_factor: Option<u32>,
    /// Whether `Activate(ISpatialAudioClient)` and format enumeration succeeded.
    spatial_ok: bool,
    /// Number of formats returned by `IAudioFormatEnumerator::GetCount`.
    format_count: u32,
}

/// Priority tier for Windows `EndpointFormFactor` values.
///
/// Lower values are preferred:
/// - `0`: `Headphones` (3), `Headset` (5)
/// - `1`: `Speakers` (1)
/// - `2`: Other known physical outputs (`LineLevel` 2, `Handset` 6,
///   `UnknownDigitalPassthrough` 7, `SPDIF` 8, `DigitalAudioDisplayDevice` 9)
/// - `3`: `RemoteNetworkDevice` (0), `UnknownFormFactor` (10), unreadable, or
///   virtual endpoints
fn form_factor_rank(form_factor: Option<u32>) -> u8 {
    match form_factor {
        Some(3 | 5) => 0,
        Some(1) => 1,
        Some(2 | 6 | 7 | 8 | 9) => 2,
        _ => 3,
    }
}

/// Maps `EndpointFormFactor` to the title's `headphones` argument (`r8d`),
/// preserving `original_headphones` when the form factor is unknown/unreadable.
fn headphones_flag_for_form_factor(form_factor: Option<u32>, original_headphones: u32) -> u32 {
    match form_factor {
        Some(3 | 5) => 1,
        Some(1 | 2 | 7 | 8 | 9) => 0,
        _ => original_headphones,
    }
}

/// Filters and orders active render endpoint candidates for spatial fallback.
///
/// Skips:
/// - the already-failed selected endpoint ID (if known)
/// - any endpoint that failed `ISpatialAudioClient` activation or reported 0
///   supported audio object formats
///
/// Orders viable endpoints by:
/// 1. Physical form factor tier (`Headphones`/`Headset` -> `Speakers` ->
///    other physical outputs -> `UnknownFormFactor`/virtual)
/// 2. Higher supported spatial format count first
/// 3. Original enumeration index as a deterministic tie-breaker
fn rank_fallback_candidates(candidates: &[CandidateInfo], failed_id: Option<&str>) -> Vec<usize> {
    let mut viable: Vec<&CandidateInfo> = candidates
        .iter()
        .filter(|c| c.spatial_ok && c.format_count > 0)
        .filter(|c| match (failed_id, c.id.as_deref()) {
            (Some(bad), Some(id)) => !id.eq_ignore_ascii_case(bad),
            _ => true,
        })
        .collect();
    viable.sort_by_key(|c| {
        (
            form_factor_rank(c.form_factor),
            Reverse(c.format_count),
            c.index,
        )
    });
    viable.into_iter().map(|c| c.index).collect()
}

/// Temporarily sets `*force_stereo_ptr = 1` when it is currently `0`, runs
/// `call`, and restores the previous byte if `call` fails (`ret & 0xFF == 0`).
///
/// Returns `0` without calling `call` if `force_stereo_ptr` is null or already
/// non-zero.
///
/// # Safety
/// If non-null, `force_stereo_ptr` must point to a valid, writable `u8`.
unsafe fn retry_with_force_stereo<F>(force_stereo_ptr: *mut u8, call: F) -> u32
where
    F: FnOnce() -> u32,
{
    if force_stereo_ptr.is_null() {
        return 0;
    }
    // SAFETY: caller guarantees `force_stereo_ptr` is valid and writable.
    let prev = unsafe { force_stereo_ptr.read_volatile() };
    if prev != 0 {
        return 0;
    }
    // SAFETY: as above.
    unsafe { force_stereo_ptr.write_volatile(1) };
    let ret = call();
    if ret & 0xFF == 0 {
        // SAFETY: as above.
        unsafe { force_stereo_ptr.write_volatile(prev) };
    }
    ret
}

// Only the low byte of each flag is meaningful to diagnostics. Leave the
// full register values untouched when forwarding calls to the title.
fn logged_flag(raw: u32) -> u8 {
    raw as u8
}

/// The manager's count of spatial streams, and of audio rings.
const STREAM_COUNT: usize = 0x4FC;
const RING_COUNT: usize = 0x52C;

/// The manager's stream and ring counts, or `None` for a null manager.
///
/// # Safety
/// A non-null `this` is the title's audio manager (readable through
/// `RING_COUNT + 4`), as the initializer is given it.
unsafe fn manager_counts(this: *const c_void) -> Option<(u32, u32)> {
    if this.is_null() {
        return None;
    }
    let at = |offset: usize| {
        // SAFETY: inside the manager, per the caller; the counts are 4-byte
        // fields, read unaligned so no alignment is assumed of `this`.
        unsafe { this.cast::<u8>().add(offset).cast::<u32>().read_unaligned() }
    };
    Some((at(STREAM_COUNT), at(RING_COUNT)))
}

/// Whether the initializer may be called again on `this`. Every failure exit
/// of the title's initializer runs its cleanup, which zeroes both counts. A
/// manager entered with rings left over runs into the title's ring teardown,
/// which frees the same buffer again and again: so the fallback calls it only
/// on a manager its cleanup left empty, and says why when it does not.
///
/// # Safety
/// As [`manager_counts`].
unsafe fn may_reenter(this: *const c_void) -> bool {
    // SAFETY: forwarded from the caller.
    match unsafe { manager_counts(this) } {
        Some((0, 0)) => true,
        Some((streams, rings)) => {
            tracing::warn!(
                streams,
                rings,
                "audio: spatial fallback stopped: the failed init left audio state behind, so the title is not called again"
            );
            false
        }
        None => {
            tracing::warn!("audio: spatial fallback stopped: no audio manager");
            false
        }
    }
}

/// How long the fallback leaves a failing initializer to the title alone
/// after a pass that recovered nothing.
const RECOVERY_BACKOFF: Duration = Duration::from_secs(2);

/// When the last recovery pass that recovered nothing ended, and whether a
/// pass is running now.
#[derive(Default)]
struct Backoff {
    failed_at: Option<Instant>,
    /// Set while a pass runs, so a second caller (another thread, or the
    /// title re-entering) neither enumerates endpoints nor calls the title's
    /// initializer alongside it.
    in_progress: bool,
}

impl Backoff {
    fn waiting(&self, now: Instant) -> bool {
        self.failed_at
            .is_some_and(|at| now.saturating_duration_since(at) < RECOVERY_BACKOFF)
    }
}

static BACKOFF: Mutex<Backoff> = Mutex::new(Backoff { failed_at: None, in_progress: false });

/// Clears [`Backoff::in_progress`] when the pass that set it ends, by return
/// or by panic.
struct PassRunning<'a>(&'a Mutex<Backoff>);

impl Drop for PassRunning<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).in_progress = false;
    }
}

/// Runs a recovery `pass`, unless one is already running or one that
/// recovered nothing ended less than [`RECOVERY_BACKOFF`] before; then
/// returns `failure`, the title's own result. `clock` is read before and
/// after the pass.
fn with_backoff(
    backoff: &Mutex<Backoff>,
    clock: impl Fn() -> Instant,
    failure: u32,
    pass: impl FnOnce() -> u32,
) -> u32 {
    let state = || backoff.lock().unwrap_or_else(PoisonError::into_inner);
    let running = {
        let mut state = state();
        if state.in_progress || state.waiting(clock()) {
            return failure;
        }
        state.in_progress = true;
        PassRunning(backoff)
    };
    let ret = pass();
    let recovered = ret & 0xFF != 0;
    state().failed_at = (!recovered).then(&clock);
    drop(running);
    if !recovered {
        tracing::info!(
            "audio: spatial fallback found no working output; the next attempt is in {} s",
            RECOVERY_BACKOFF.as_secs()
        );
    }
    ret
}

/// The title's call, to make it again with another output or flag.
#[derive(Clone, Copy)]
struct Call {
    orig: SpatialInitFn,
    this: *mut c_void,
    headphones: u32,
    device_changed: u32,
    config: *const c_void,
}

impl Call {
    /// # Safety
    /// The title's live arguments, and `device` null or a live `IMMDevice`.
    unsafe fn on(&self, device: *mut c_void, headphones: u32) -> u32 {
        status::setup_begins();
        // SAFETY: per the caller; the rest is as the title gave it.
        unsafe { (self.orig)(self.this, device, headphones, self.device_changed, self.config) }
    }
}

/// An output, what the title is told of it, and in the end how it plays.
#[derive(Clone, Debug)]
struct Attempt {
    id: Option<String>,
    endpoint: Option<Endpoint>,
    plan: Plan,
    /// The `headphones` register of the last call.
    told: u32,
    other_output: bool,
    /// The way that worked, the first one having failed.
    fallback: Option<&'static str>,
}

impl Attempt {
    /// # Safety
    /// `device` is null or a live `IMMDevice`.
    unsafe fn of(device: *mut c_void, headphones: u32) -> Attempt {
        // SAFETY: per the caller.
        let (id, endpoint) = unsafe { look(device) };
        let plan = speakers::plan(speakers::asked(), endpoint.as_ref());
        Attempt { id, endpoint, plan, told: plan.headphones.register(headphones), other_output: false, fallback: None }
    }

    /// Sets the title's force-stereo switch for this output.
    ///
    /// # Safety
    /// The switch is null or the title's byte.
    unsafe fn set_switch(&self, switch: *mut u8, stereo: bool) {
        if switch.is_null() {
            return;
        }
        // SAFETY: per the caller.
        unsafe {
            let now = switch.read_volatile();
            let mut forced = FORCED.lock().unwrap_or_else(PoisonError::into_inner);
            let value = forced.before_setup(now, self.id.as_deref(), stereo, self.plan.surround);
            if value != now {
                switch.write_volatile(value);
            }
        }
    }

    /// Says how it went.
    fn report(&self, call: &Call, works: bool) {
        let switch = FORCE_STEREO_ADDR.load(Ordering::Acquire) as *const u8;
        // Nothing plays: the first call says it, so that each try after it is the same failure, which is said once.
        let told = if works { self.told } else { self.plan.headphones.register(call.headphones) };
        status::setup_ends(status::Setup {
            works,
            asked: speakers::asked(),
            endpoint: self.endpoint,
            why: self.plan.why,
            headphones: (logged_flag(call.headphones), logged_flag(told)),
            // SAFETY: the title's byte, or null.
            force_stereo: !switch.is_null() && unsafe { switch.read_volatile() } != 0,
            other_output: self.other_output,
            fallback: self.fallback,
        });
    }
}

/// The output's id and what Windows says of it. What cannot be read leaves the title its own arguments.
///
/// # Safety
/// `device` is null or a live `IMMDevice`.
unsafe fn look(device: *mut c_void) -> (Option<String>, Option<Endpoint>) {
    #[cfg(windows)]
    {
        use crate::speakers::probe;
        // SAFETY: per the caller. A driver's fault in it must not cross into the title.
        let seen = std::panic::catch_unwind(|| unsafe { (probe::id(device), probe::read(device)) });
        seen.unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        let _ = device;
        (None, None)
    }
}

unsafe extern "system" fn hook_spatial_init(
    this: *mut c_void,
    device: *mut c_void,
    headphones: u32,
    device_changed: u32,
    config: *const c_void,
) -> u32 {
    let orig_addr = ORIGINAL.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0;
    }
    // SAFETY: `ORIGINAL` holds the trampoline created by `suspect_loader::detour`
    // for `SpatialInitFn`.
    let orig: SpatialInitFn = unsafe { std::mem::transmute(orig_addr) };

    let call = Call { orig, this, headphones, device_changed, config };
    // SAFETY: the title's `IMMDevice*` (or null), live for this call.
    let mut attempt = unsafe { Attempt::of(device, headphones) };
    if logged_flag(device_changed) != 0 {
        // Said before the title opens the new endpoint, so a fault inside
        // that call still names the device it was given.
        tracing::info!(
            endpoint_id = attempt.id.as_deref().unwrap_or("<unknown>"),
            headphones = logged_flag(headphones),
            "audio: the title is moving its spatial output to a changed playback device"
        );
    }
    let started = Instant::now();
    #[cfg(windows)]
    crate::modules::audio::watch_output(device);
    // SAFETY: the title's switch (or null), and its exact arguments but for the flag the plan changes.
    let ret = unsafe {
        attempt.set_switch(FORCE_STEREO_ADDR.load(Ordering::Acquire) as *mut u8, attempt.plan.force_stereo);
        #[cfg(windows)]
        let own = attempt.plan.own_mix.then(|| own_mix_output(device)).flatten();
        #[cfg(windows)]
        let device = own.as_ref().map_or(device, windows::core::Interface::as_raw);
        call.on(device, attempt.told)
    };
    if ret & 0xFF != 0 {
        BACKOFF.lock().unwrap_or_else(PoisonError::into_inner).failed_at = None;
        // Said each time (the start, and each change of playback device): a
        // report of missing sounds otherwise cannot tell this path from the
        // fallback below (#3794).
        tracing::info!(
            headphones = logged_flag(attempt.told),
            device_changed = logged_flag(device_changed),
            init_us = started.elapsed().as_micros() as u64,
            "audio: the title set up its spatial output on the selected endpoint (no fallback)"
        );
        attempt.report(&call, true);
        return ret;
    }

    // Failure path: guard against any panic unwinding across the FFI boundary.
    #[cfg(windows)]
    {
        let ret = with_backoff(&BACKOFF, Instant::now, ret, || {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // SAFETY: inside the title's audio init call with valid arguments.
                unsafe { recover_spatial_init(&call, device, &mut attempt, started) }
            })) {
                Ok(recovered) => recovered,
                Err(_) => {
                    tracing::warn!("audio: panic during spatial audio fallback recovery");
                    0
                }
            }
        });
        attempt.report(&call, ret & 0xFF != 0);
        ret
    }
    #[cfg(not(windows))]
    {
        attempt.report(&call, false);
        0
    }
}

/// Outcome of the read-only `ISpatialAudioClient` diagnostic probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpatialStep {
    ActivateFailed(u32),
    EnumeratorFailed(u32),
    GetCountFailed(u32),
    EmptyFormats,
    FormatsAvailable { format_count: u32 },
}

impl SpatialStep {
    /// Returns `(failing_step, optional_hresult, spatial_format_count)`.
    /// A successful probe cannot identify which later step failed in the title.
    fn summary(&self) -> (&'static str, Option<u32>, u32) {
        match *self {
            Self::ActivateFailed(hr) => ("Activate(ISpatialAudioClient)", Some(hr), 0),
            Self::EnumeratorFailed(hr) => ("GetSupportedAudioObjectFormatEnumerator", Some(hr), 0),
            Self::GetCountFailed(hr) => ("IAudioFormatEnumerator::GetCount", Some(hr), 0),
            Self::EmptyFormats => ("IAudioFormatEnumerator::GetCount(0)", None, 0),
            Self::FormatsAvailable { format_count } => (
                "spatial formats available (exact initialization failure unavailable)",
                None,
                format_count,
            ),
        }
    }

    fn ready(&self) -> bool {
        matches!(self, Self::FormatsAvailable { format_count } if *format_count > 0)
    }

    fn format_count(&self) -> u32 {
        match *self {
            Self::FormatsAvailable { format_count } => format_count,
            _ => 0,
        }
    }
}

#[cfg(windows)]
mod win_probe {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, ISpatialAudioClient,
        MMDeviceEnumerator, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
    use windows::Win32::System::Variant::{VT_LPWSTR, VT_UI4};
    use windows::core::{GUID, Interface};

    use super::{
        Attempt, Call, CandidateInfo, FORCE_STEREO_ADDR, FORCED, SpatialStep,
        headphones_flag_for_form_factor, logged_flag, may_reenter, rank_fallback_candidates,
        retry_with_force_stereo,
    };
    use crate::speakers::{self, Headphones, Step, stream};

    /// `PKEY_Device_FriendlyName`.
    const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };

    /// `PKEY_AudioEndpoint_FormFactor`.
    const PKEY_AUDIO_ENDPOINT_FORM_FACTOR: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e),
        pid: 0,
    };

    struct DeviceProbe {
        id: Option<String>,
        friendly_name: Option<String>,
        form_factor: Option<u32>,
        spatial: SpatialStep,
    }

    /// The endpoint id (`IMMDevice::GetId`), if readable.
    ///
    /// # Safety
    /// `device` must be a valid COM `IMMDevice` interface pointer.
    unsafe fn device_id(device: &IMMDevice) -> Option<String> {
        // SAFETY: valid COM interface; `GetId` allocates with CoTaskMemAlloc.
        unsafe {
            device.GetId().ok().and_then(|pwstr| {
                if pwstr.is_null() {
                    return None;
                }
                let s = pwstr.to_string().ok();
                CoTaskMemFree(Some(pwstr.0 as *const c_void));
                s
            })
        }
    }

    /// The title's output with the stream made here in place of Windows'
    /// ([`stream`]); `None` for a null device.
    ///
    /// # Safety
    /// `device` is null or a valid `IMMDevice` for the duration of the call.
    pub(super) unsafe fn own_mix_output(device: *mut c_void) -> Option<IMMDevice> {
        // SAFETY: per the caller; the output made here holds its own reference.
        unsafe { IMMDevice::from_raw_borrowed(&device) }.map(stream::output)
    }

    /// Goes one way on after the title's setup failed on `device`.
    ///
    /// # Safety
    /// As [`recover_spatial_init`], on a manager that [`may_reenter`] cleared.
    pub(super) unsafe fn go(step: Step, call: &Call, device: *mut c_void, attempt: &mut Attempt, switch: *mut u8) -> u32 {
        // SAFETY: the title's live arguments and switch, per the caller.
        unsafe {
            match step {
                Step::OwnMix => {
                    let Some(own) = own_mix_output(device) else { return 0 };
                    attempt.set_switch(switch, false);
                    attempt.told = attempt.plan.headphones.register(call.headphones);
                    call.on(own.as_raw(), attempt.told)
                }
                Step::TitlesOwn => {
                    attempt.set_switch(switch, false);
                    attempt.told = call.headphones;
                    call.on(device, attempt.told)
                }
                Step::ForcedStereo => {
                    attempt.told = call.headphones;
                    let ret = retry_with_force_stereo(switch, || call.on(device, attempt.told));
                    if ret & 0xFF != 0 {
                        remember_stereo(attempt);
                    }
                    ret
                }
            }
        }
    }

    /// Stereo is kept until an output whose surround is asked for.
    fn remember_stereo(attempt: &Attempt) {
        FORCED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).rescued(attempt.id.as_deref());
    }

    fn name(step: Step) -> &'static str {
        match step {
            Step::OwnMix => "Suspect's own mix",
            Step::TitlesOwn => "the game's own choice",
            Step::ForcedStereo => "stereo",
        }
    }

    /// Probes an `IMMDevice` for diagnostics and spatial capability.
    ///
    /// # Safety
    /// `device` must be a valid COM `IMMDevice` interface pointer.
    unsafe fn probe_device(device: &IMMDevice) -> DeviceProbe {
        // SAFETY: as above.
        let id = unsafe { device_id(device) };

        let mut friendly_name = None;
        let mut form_factor = None;
        // SAFETY: read-only property store; PROPVARIANTs cleared after reading.
        if let Ok(store) = unsafe { device.OpenPropertyStore(STGM_READ) } {
            if let Ok(mut val) = unsafe { store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) } {
                // SAFETY: `val` is an initialized PROPVARIANT returned by `GetValue`.
                unsafe {
                    let inner = &val.Anonymous.Anonymous;
                    if inner.vt == VT_LPWSTR && !inner.Anonymous.pwszVal.is_null() {
                        friendly_name = inner.Anonymous.pwszVal.to_string().ok();
                    }
                    let _ = PropVariantClear(&mut val);
                }
            }
            if let Ok(mut val) = unsafe { store.GetValue(&PKEY_AUDIO_ENDPOINT_FORM_FACTOR) } {
                // SAFETY: `val` is an initialized PROPVARIANT returned by `GetValue`.
                unsafe {
                    let inner = &val.Anonymous.Anonymous;
                    if inner.vt == VT_UI4 {
                        form_factor = Some(inner.Anonymous.ulVal);
                    }
                    let _ = PropVariantClear(&mut val);
                }
            }
        }

        // Only check that at least one format exists. The first format need
        // not be the one the title selects, especially on a stereo retry.
        // SAFETY: probing ISpatialAudioClient on the endpoint.
        let spatial = unsafe {
            match device.Activate::<ISpatialAudioClient>(CLSCTX_ALL, None) {
                Err(e) => SpatialStep::ActivateFailed(e.code().0 as u32),
                Ok(client) => match client.GetSupportedAudioObjectFormatEnumerator() {
                    Err(e) => SpatialStep::EnumeratorFailed(e.code().0 as u32),
                    Ok(enumerator) => match enumerator.GetCount() {
                        Err(e) => SpatialStep::GetCountFailed(e.code().0 as u32),
                        Ok(0) => SpatialStep::EmptyFormats,
                        Ok(format_count) => SpatialStep::FormatsAvailable { format_count },
                    },
                },
            }
        };

        DeviceProbe {
            id,
            friendly_name,
            form_factor,
            spatial,
        }
    }

    /// Diagnoses the failed selected endpoint and attempts recovery: the ways
    /// on of [`speakers::rescue`] on that endpoint, then the other active ones.
    /// `attempt` says what the title was told, and at the end what worked.
    ///
    /// # Safety
    /// Called from `hook_spatial_init` with the title's live arguments.
    pub(super) unsafe fn recover_spatial_init(
        call: &Call,
        device: *mut c_void,
        attempt: &mut Attempt,
        started: std::time::Instant,
    ) -> u32 {
        let this = call.this;
        // SAFETY (each `may_reenter`): `this` is the title's manager, as the
        // initializer was given it.
        if !unsafe { may_reenter(this) } {
            return 0;
        }
        let force_stereo_ptr = FORCE_STEREO_ADDR.load(Ordering::Acquire) as *mut u8;
        let mut failed_id: Option<String> = None;

        // SAFETY: the caller owns this IMMDevice for the duration of the call.
        if let Some(borrowed) = unsafe { IMMDevice::from_raw_borrowed(&device) } {
            let probe = unsafe { probe_device(borrowed) };
            let (failing_step, hr, fmt_count) = probe.spatial.summary();
            let hr_desc = match hr {
                Some(code) => format!("0x{code:08x}"),
                None => "unavailable".to_string(),
            };
            tracing::warn!(
                endpoint = probe.friendly_name.as_deref().unwrap_or("<unknown>"),
                endpoint_id = probe.id.as_deref().unwrap_or("<unknown>"),
                form_factor = ?probe.form_factor,
                failing_step,
                hresult = %hr_desc,
                spatial_formats = fmt_count,
                "audio: spatial init failed on selected endpoint"
            );

            // The same endpoint in the other ways it may play.
            let ways = speakers::rescue(&attempt.plan, logged_flag(call.headphones) == 0, probe.spatial.ready());
            for step in ways {
                if !unsafe { may_reenter(this) } {
                    return 0;
                }
                let ret = unsafe { go(step, call, device, attempt, force_stereo_ptr) };
                if ret & 0xFF != 0 {
                    attempt.fallback = Some(name(step));
                    tracing::info!(
                        endpoint = probe.friendly_name.as_deref().unwrap_or("<unknown>"),
                        way = name(step),
                        headphones = logged_flag(attempt.told),
                        device_changed = logged_flag(call.device_changed),
                        init_us = started.elapsed().as_micros() as u64,
                        "audio: recovered spatial audio on selected endpoint"
                    );
                    return ret;
                }
            }

            failed_id = probe.id;
        } else {
            tracing::warn!("audio: spatial init failed with null IMMDevice");
        }

        // Enumerate active render endpoints and try viable spatial fallbacks.
        let Ok(enumerator) = (unsafe {
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        }) else {
            tracing::warn!("audio: spatial fallback could not create IMMDeviceEnumerator");
            return 0;
        };
        let Ok(collection) =
            (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) })
        else {
            tracing::warn!("audio: spatial fallback could not enumerate active render endpoints");
            return 0;
        };
        let count = unsafe { collection.GetCount() }.unwrap_or(0);
        if count == 0 {
            return 0;
        }

        let mut devices: Vec<IMMDevice> = Vec::with_capacity(count as usize);
        let mut candidates: Vec<CandidateInfo> = Vec::with_capacity(count as usize);
        for i in 0..count {
            let Ok(dev) = (unsafe { collection.Item(i) }) else {
                continue;
            };
            if dev.as_raw() == device {
                continue;
            }
            let probe = unsafe { probe_device(&dev) };
            let index = devices.len();
            candidates.push(CandidateInfo {
                index,
                id: probe.id,
                friendly_name: probe.friendly_name,
                form_factor: probe.form_factor,
                spatial_ok: probe.spatial.ready(),
                format_count: probe.spatial.format_count(),
            });
            devices.push(dev);
        }

        let order = rank_fallback_candidates(&candidates, failed_id.as_deref());
        for idx in order {
            let dev = &devices[idx];
            let info = &candidates[idx];
            let raw = dev.as_raw();
            // SAFETY: `dev` is live until the end of the loop.
            let mut other = unsafe { Attempt::of(raw, call.headphones) };
            if other.plan.headphones == Headphones::Keep {
                other.told = headphones_flag_for_form_factor(info.form_factor, call.headphones);
            }
            other.other_output = true;
            if !unsafe { may_reenter(this) } {
                return 0;
            }
            // SAFETY: `dev` stays alive for the duration of the call; if the
            // title retains it, COM AddRef owns its reference.
            let mut ret = unsafe {
                other.set_switch(force_stereo_ptr, other.plan.force_stereo);
                call.on(raw, other.told)
            };
            if ret & 0xFF == 0 {
                if !unsafe { may_reenter(this) } {
                    return 0;
                }
                ret = unsafe { retry_with_force_stereo(force_stereo_ptr, || call.on(raw, other.told)) };
                if ret & 0xFF == 0 {
                    continue;
                }
                remember_stereo(&other);
                other.fallback = Some("stereo");
            }
            tracing::info!(
                endpoint = info.friendly_name.as_deref().unwrap_or("<unknown>"),
                endpoint_id = info.id.as_deref().unwrap_or("<unknown>"),
                form_factor = ?info.form_factor,
                force_stereo = other.fallback.is_some(),
                headphones = logged_flag(other.told),
                device_changed = logged_flag(call.device_changed),
                init_us = started.elapsed().as_micros() as u64,
                "audio: recovered spatial audio using fallback endpoint"
            );
            *attempt = other;
            return ret;
        }

        0
    }
}
#[cfg(windows)]
use win_probe::{own_mix_output, recover_spatial_init};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_only_the_flag_bytes_and_forwards_the_original_arguments() {
        const HEADPHONES: u32 = 2622041089;
        const CHANGED: u32 = 905682688;
        assert_eq!(logged_flag(HEADPHONES), 1);
        assert_eq!(logged_flag(CHANGED), 0);
        assert_eq!(logged_flag(CHANGED + 1), 1);

        unsafe extern "system" fn init(
            this: *mut c_void,
            device: *mut c_void,
            headphones: u32,
            changed: u32,
            config: *const c_void,
        ) -> u32 {
            // SAFETY: the test passes its own counter for the duration of the call.
            unsafe { *this.cast::<usize>() += 1 };
            if device.is_null()
                && headphones == HEADPHONES
                && changed == CHANGED
                && config.is_null()
            {
                0x101
            } else {
                1
            }
        }
        let mut calls = 0usize;
        let _hook = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
        let saved = ORIGINAL.swap(init as *const () as usize, Ordering::AcqRel);
        // SAFETY: the test initializer accepts a counter and null opaque arguments.
        let result = unsafe {
            hook_spatial_init(
                (&raw mut calls).cast(),
                std::ptr::null_mut(),
                HEADPHONES,
                CHANGED,
                std::ptr::null(),
            )
        };
        ORIGINAL.store(saved, Ordering::Release);
        assert_eq!(result, 0x101);
        assert_eq!(calls, 1);
    }

    /// Tests that put their own initializer behind the hook.
    use crate::speakers::ONE_AT_A_TIME as HOOK;

    /// A stand-in for the title's audio manager with the two counts set.
    #[repr(C, align(16))]
    struct Manager([u8; 0x540]);

    fn manager(streams: u32, rings: u32) -> Manager {
        let mut m = Manager([0; 0x540]);
        m.0[STREAM_COUNT..STREAM_COUNT + 4].copy_from_slice(&streams.to_le_bytes());
        m.0[RING_COUNT..RING_COUNT + 4].copy_from_slice(&rings.to_le_bytes());
        m
    }

    #[test]
    fn manager_counts_read_both_fields_and_refuse_a_null_manager() {
        let m = manager(0x0102_0304, 7);
        // SAFETY: a full stand-in manager, or null.
        unsafe {
            assert_eq!(manager_counts(m.0.as_ptr().cast()), Some((0x0102_0304, 7)));
            assert_eq!(manager_counts(std::ptr::null()), None);
            assert!(may_reenter(manager(0, 0).0.as_ptr().cast()));
            assert!(!may_reenter(std::ptr::null()));
            for (streams, rings) in [(1, 0), (0, 1), (2, 3)] {
                assert!(!may_reenter(manager(streams, rings).0.as_ptr().cast()));
            }
        }
    }

    /// A manager the failed init left with streams or rings makes the
    /// fallback stop before it probes, enumerates or calls the title again,
    /// both when entered directly and behind the hook.
    #[cfg(windows)]
    #[test]
    fn leftover_streams_or_rings_mean_no_extra_initializer_call() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "system" fn failing(
            _: *mut c_void,
            _: *mut c_void,
            _: u32,
            _: u32,
            _: *const c_void,
        ) -> u32 {
            CALLS.fetch_add(1, Ordering::SeqCst);
            0x100
        }
        for (streams, rings) in [(0, 1), (1, 0), (4, 2)] {
            let mut m = manager(streams, rings);
            // SAFETY: a full stand-in manager; the device is null.
            let ret = unsafe {
                let call = Call { orig: failing, this: m.0.as_mut_ptr().cast(), headphones: 1, device_changed: 0, config: std::ptr::null() };
                let mut attempt = Attempt::of(std::ptr::null_mut(), 1);
                recover_spatial_init(&call, std::ptr::null_mut(), &mut attempt, Instant::now())
            };
            assert_eq!(ret, 0);
        }
        assert_eq!(CALLS.load(Ordering::SeqCst), 0);

        let _hook = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
        let saved = ORIGINAL.swap(failing as *const () as usize, Ordering::AcqRel);
        BACKOFF.lock().unwrap_or_else(PoisonError::into_inner).failed_at = None;
        let mut m = manager(0, 1);
        for _ in 0..2 {
            // SAFETY: a full stand-in manager, a null device and config; the
            // changed flag's low byte is 0, so no endpoint is queried.
            let ret = unsafe {
                hook_spatial_init(m.0.as_mut_ptr().cast(), std::ptr::null_mut(), 0, 0x100, std::ptr::null())
            };
            assert_eq!(ret & 0xFF, 0);
        }
        BACKOFF.lock().unwrap_or_else(PoisonError::into_inner).failed_at = None;
        ORIGINAL.store(saved, Ordering::Release);
        // Only the title's own two calls.
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
    }

    /// The title's setup on made-up outputs: which calls it gets, in order, and what its force-stereo switch holds.
    #[cfg(windows)]
    mod on_outputs {
        use windows::Win32::Media::Audio::IMMDevice;
        use windows::core::Interface;

        use super::super::*;
        use super::{HOOK, manager};
        use crate::speakers::tests::{busy_output, opens, output};
        use crate::speakers::{Asked, IN_TEST, probe};

        /// One call the title got: the output as it is or with the stream made here, the flag, and the switch.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Got {
            Windows(u32, u8),
            OwnMix(u32, u8),
        }
        use Got::{OwnMix, Windows};

        struct Title {
            /// The output as it was given to the hook.
            device: usize,
            /// The call that works, counted from 0.
            works: usize,
            got: Vec<Got>,
        }
        static TITLE: Mutex<Title> = Mutex::new(Title { device: 0, works: 0, got: Vec::new() });
        static SWITCH: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

        unsafe extern "system" fn init(_: *mut c_void, device: *mut c_void, headphones: u32, changed: u32, _: *const c_void) -> u32 {
            assert_eq!(changed, CHANGED);
            let mut title = TITLE.lock().unwrap();
            // SAFETY: live outputs, of the tests or of this PC: after the title's own, the fallback offers those too.
            let (id, own) = unsafe { (probe::id(device), probe::id(title.device as *mut c_void)) };
            if id != own {
                return 0;
            }
            let kind = if device as usize == title.device { Windows } else { OwnMix };
            title.got.push(kind(headphones, SWITCH.load(Ordering::SeqCst)));
            u32::from(title.got.len() == title.works + 1) | 0x5500
        }

        /// As the title really passes them: only the low byte is the flag.
        const HEADPHONES: u32 = 0x9C48_E101;
        const SPEAKERS: u32 = 0x9C48_E100;
        const CHANGED: u32 = 0x35FB_3C00;

        /// One setup on `device`, whose call number `works` is the one that works.
        fn setup(device: &IMMDevice, headphones: u32, works: usize) -> Vec<Got> {
            *TITLE.lock().unwrap() = Title { device: device.as_raw() as usize, works, got: Vec::new() };
            BACKOFF.lock().unwrap_or_else(PoisonError::into_inner).failed_at = None;
            let mut manager = manager(0, 0);
            // SAFETY: a stand-in manager, an output of the tests and no configuration, for a title that reads none.
            let ret = unsafe { hook_spatial_init(manager.0.as_mut_ptr().cast(), device.as_raw(), headphones, CHANGED, std::ptr::null()) };
            let got = std::mem::take(&mut TITLE.lock().unwrap().got);
            assert_eq!(ret & 0xFF != 0, got.len() == works + 1);
            got
        }

        /// Runs `body` with this title behind the hook and its switch off, for a player who left the option alone.
        fn with_title(body: impl FnOnce()) {
            with_title_asked(None, body);
        }

        /// The same for a player who chose `asked`.
        fn with_title_asked(asked: Option<Asked>, body: impl FnOnce()) {
            let _hook = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
            IN_TEST.set(asked);
            let saved = ORIGINAL.swap(init as *const () as usize, Ordering::AcqRel);
            let switch = FORCE_STEREO_ADDR.swap(SWITCH.as_ptr() as usize, Ordering::AcqRel);
            SWITCH.store(0, Ordering::SeqCst);
            *FORCED.lock().unwrap_or_else(PoisonError::into_inner) = Forced::new();
            body();
            *FORCED.lock().unwrap_or_else(PoisonError::into_inner) = Forced::new();
            BACKOFF.lock().unwrap_or_else(PoisonError::into_inner).failed_at = None;
            FORCE_STEREO_ADDR.store(switch, Ordering::Release);
            ORIGINAL.store(saved, Ordering::Release);
            IN_TEST.set(None);
        }

        /// A headset may call itself speakers, and speakers may be two on an output set to 5.1: Windows does not tell.
        /// Who chose nothing gets the calls of 2.0.1 on every output.
        #[test]
        fn who_chose_nothing_gets_the_calls_of_2_0_1_on_every_output() {
            with_title(|| {
                for (channels, mask) in [(2, 0x3), (4, 0x33), (6, 0x3F), (6, 0x60F), (8, 0x63F)] {
                    for kind in [None].into_iter().chain((0..=10).map(Some)) {
                        let device = output(channels, mask, kind, true, "any");
                        for headphones in [HEADPHONES, SPEAKERS] {
                            assert_eq!(setup(&device, headphones, 0), [Windows(headphones, 0)], "{channels} of kind {kind:?}");
                            assert_eq!(setup(&device, headphones, 1), [Windows(headphones, 0), Windows(headphones, 1)], "then in stereo");
                            assert_eq!(setup(&device, headphones, 0), [Windows(headphones, 1)], "which stays");
                            SWITCH.store(0, Ordering::SeqCst);
                            *FORCED.lock().unwrap() = Forced::new();
                        }
                    }
                }
            });
        }

        /// In 2.0.1 the stereo that saved one output goes on to the next one.
        #[test]
        fn stereo_that_saved_an_output_goes_on_to_the_next_as_in_2_0_1() {
            with_title(|| {
                assert_eq!(setup(&output(2, 0x3, Some(1), true, "one"), HEADPHONES, 1).len(), 2);
                for (channels, mask, id) in [(2, 0x3, "two"), (6, 0x3F, "three")] {
                    assert_eq!(setup(&output(channels, mask, Some(3), true, id), HEADPHONES, 0), [Windows(HEADPHONES, 1)], "{id}");
                }
            });
        }

        /// Keeps the lines a player's log would get.
        struct Lines(std::sync::Arc<Mutex<Vec<String>>>);

        impl tracing::Subscriber for Lines {
            fn enabled(&self, of: &tracing::Metadata<'_>) -> bool {
                *of.level() <= tracing::Level::INFO
            }
            fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
                tracing::span::Id::from_u64(1)
            }
            fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
            fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
            fn event(&self, event: &tracing::Event<'_>) {
                struct Words(String);
                impl tracing::field::Visit for Words {
                    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                        if field.name() == "message" {
                            self.0 = format!("{value:?}");
                        }
                    }
                }
                let mut words = Words(String::new());
                event.record(&mut words);
                self.0.lock().unwrap().push(words.0);
            }
            fn enter(&self, _: &tracing::span::Id) {}
            fn exit(&self, _: &tracing::span::Id) {}
        }

        /// The title's setup with the sounds it asks for: those of 5.1 for speakers, the front pair for headphones.
        unsafe extern "system" fn opening(_: *mut c_void, device: *mut c_void, headphones: u32, _: u32, _: *const c_void) -> u32 {
            let own = TITLE.lock().unwrap().device;
            // SAFETY: live outputs; those of this PC, which the fallback offers too, are not opened.
            unsafe {
                if probe::id(device) != probe::id(own as *mut c_void) {
                    return 0;
                }
                u32::from(opens(IMMDevice::from_raw_borrowed(&device).unwrap(), if logged_flag(headphones) == 0 { 0x7E } else { 0x6 }))
            }
        }

        /// The title asks every 100 ms while another program has the output.
        #[test]
        fn a_busy_output_is_said_once() {
            with_title_asked(Some(Asked::Surround), || {
                ORIGINAL.store(opening as *const () as usize, Ordering::Release);
                let device = busy_output(6, 0x3F, Some(1), "busy");
                TITLE.lock().unwrap().device = device.as_raw() as usize;
                let mut manager = manager(0, 0);
                let lines = std::sync::Arc::new(Mutex::new(Vec::new()));
                tracing::subscriber::with_default(Lines(lines.clone()), || {
                    for _ in 0..20 {
                        // SAFETY: as in `setup`.
                        let ret = unsafe { hook_spatial_init(manager.0.as_mut_ptr().cast(), device.as_raw(), HEADPHONES, CHANGED, std::ptr::null()) };
                        assert_eq!(ret & 0xFF, 0);
                    }
                });
                let lines = lines.lock().unwrap();
                let relabeled = lines.iter().filter(|line| line.contains("relabeled activation failed")).count();
                assert_eq!(relabeled, 1, "{lines:#?}");
                assert!(lines.len() < 20, "less than one for each try: {lines:#?}");
            });
        }

        #[test]
        fn stereo_gets_the_very_calls_of_before() {
            with_title(|| {
                for (channels, mask) in [(2, 0x3), (4, 0x33)] {
                    let device = output(channels, mask, Some(3), true, "stereo");
                    for headphones in [HEADPHONES, SPEAKERS] {
                        assert_eq!(setup(&device, headphones, 0), [Windows(headphones, 0)]);
                    }
                    assert_eq!(setup(&device, HEADPHONES, 1), [Windows(HEADPHONES, 0), Windows(HEADPHONES, 1)], "then in stereo");
                    SWITCH.store(0, Ordering::SeqCst);
                    // Nothing works: no more calls than those two, and the switch as it was.
                    assert_eq!(setup(&device, HEADPHONES, 9).len(), 2);
                    assert_eq!(SWITCH.load(Ordering::SeqCst), 0);
                }
                // Without spatial sound in Windows there is nothing to call again, as before.
                assert_eq!(setup(&output(2, 0x3, Some(1), false, "stereo"), HEADPHONES, 9), [Windows(HEADPHONES, 0)]);
            });
        }

        /// Both kinds of 5.1 and 7.1, for who chose surround: the title is told that they are no headphones.
        #[test]
        fn an_output_with_surround_gets_the_titles_where_it_was_chosen() {
            with_title_asked(Some(Asked::Surround), || {
                for (channels, mask) in [(6, 0x3F), (6, 0x60F), (8, 0x63F)] {
                    for kind in [1, 9, 10] {
                        let device = output(channels, mask, Some(kind), true, "speakers");
                        assert_eq!(setup(&device, HEADPHONES, 0), [Windows(SPEAKERS, 0)]);
                        assert_eq!(setup(&device, HEADPHONES, 1), [Windows(SPEAKERS, 0), OwnMix(SPEAKERS, 0)]);
                        assert_eq!(setup(&device, HEADPHONES, 2), [Windows(SPEAKERS, 0), OwnMix(SPEAKERS, 0), Windows(HEADPHONES, 0)], "then as before");
                        // The title chose the speakers by itself: that call is not made twice.
                        assert_eq!(setup(&device, SPEAKERS, 1), [Windows(SPEAKERS, 0), OwnMix(SPEAKERS, 0)]);
                    }
                    // A Windows without spatial sound: every channel all the same.
                    let device = output(channels, mask, Some(1), false, "speakers");
                    assert_eq!(setup(&device, HEADPHONES, 1), [Windows(SPEAKERS, 0), OwnMix(SPEAKERS, 0)]);
                }
            });
        }

        /// Surround chosen, and the output of the moment has none: two channels, or those of a controller.
        #[test]
        fn surround_chosen_changes_no_call_on_an_output_without_it() {
            with_title_asked(Some(Asked::Surround), || {
                for (channels, mask) in [(2, 0x3), (4, 0x33)] {
                    let device = output(channels, mask, Some(1), true, "stereo");
                    assert_eq!(setup(&device, HEADPHONES, 1), [Windows(HEADPHONES, 0), Windows(HEADPHONES, 1)]);
                    SWITCH.store(0, Ordering::SeqCst);
                    *FORCED.lock().unwrap() = Forced::new();
                }
            });
        }

        /// The ways on in the order they are asked for, each with its output, flag and switch.
        #[test]
        fn a_surround_output_that_fails_is_tried_with_every_channel_first() {
            use crate::speakers::{Endpoint, plan, rescue};
            with_title(|| {
                let device = output(6, 0x3F, Some(1), true, "5.1");
                let speakers = Endpoint { channels: 6, mask: 0x3F, form_factor: Some(1), dynamic: Some(0), ..Endpoint::default() };
                let call = |manager: *mut c_void| Call { orig: init, this: manager, headphones: HEADPHONES, device_changed: CHANGED, config: std::ptr::null() };
                let run = |asked: Asked, ready: bool, works: usize| {
                    SWITCH.store(0, Ordering::SeqCst);
                    *TITLE.lock().unwrap() = Title { device: device.as_raw() as usize, works, got: Vec::new() };
                    let mut manager = manager(0, 0);
                    let call = call(manager.0.as_mut_ptr().cast());
                    let plan = plan(asked, Some(&speakers));
                    let mut attempt = Attempt { id: Some("5.1".to_owned()), endpoint: Some(speakers), plan, told: 0, other_output: false, fallback: None };
                    for step in rescue(&plan, false, ready) {
                        // SAFETY: as in `setup`.
                        if unsafe { win_probe::go(step, &call, device.as_raw(), &mut attempt, SWITCH.as_ptr()) } & 0xFF != 0 {
                            break;
                        }
                    }
                    std::mem::take(&mut TITLE.lock().unwrap().got)
                };
                let every = [OwnMix(SPEAKERS, 0), Windows(HEADPHONES, 0), Windows(HEADPHONES, 1)];
                for works in 0..3 {
                    assert_eq!(run(Asked::Surround, true, works), every[..=works]);
                    assert_eq!(SWITCH.load(Ordering::SeqCst), u8::from(works == 2), "stereo stays only where it saved the sound");
                    *FORCED.lock().unwrap() = Forced::new();
                }
                assert_eq!(run(Asked::Surround, false, 0), [OwnMix(SPEAKERS, 0)]);
                assert_eq!(run(Asked::Surround, true, 9), every);
                assert_eq!(SWITCH.load(Ordering::SeqCst), 0);
            });
        }

        /// The player changes output in mid-game: the stereo one needed ends where surround was chosen, and comes back.
        #[test]
        fn stereo_that_saved_an_output_ends_on_the_one_with_surround() {
            with_title_asked(Some(Asked::Surround), || {
                let (headset, speakers) = (output(2, 0x3, Some(3), true, "headset"), output(6, 0x60F, Some(1), true, "speakers"));
                assert_eq!(setup(&headset, HEADPHONES, 1).len(), 2, "saved in stereo");
                assert_eq!(setup(&headset, HEADPHONES, 0), [Windows(HEADPHONES, 1)], "and it stays for that output");
                assert_eq!(setup(&speakers, HEADPHONES, 0), [Windows(SPEAKERS, 0)]);
                assert_eq!(setup(&headset, HEADPHONES, 0), [Windows(HEADPHONES, 0)]);
            });
        }
    }

    #[test]
    fn a_pass_that_recovers_nothing_is_not_repeated_for_two_seconds() {
        use std::cell::Cell;

        let backoff = Mutex::new(Backoff::default());
        let t0 = Instant::now();
        let passes = Cell::new(0);
        let attempt = |at: Instant, result: u32| {
            with_backoff(&backoff, || at, 0x100, || {
                passes.set(passes.get() + 1);
                result
            })
        };
        let ms = Duration::from_millis;

        // Two failures 100 ms apart: one enumeration, then the title's own
        // failure is returned as it is.
        assert_eq!(attempt(t0, 0), 0);
        assert_eq!(attempt(t0 + ms(100), 0), 0x100);
        assert_eq!(attempt(t0 + ms(1_999), 1), 0x100);
        assert_eq!(passes.get(), 1);
        // Tried again from two seconds on.
        assert_eq!(attempt(t0 + RECOVERY_BACKOFF, 0), 0);
        assert_eq!(passes.get(), 2);
        assert_eq!(attempt(t0 + ms(4_000), 1), 1);
        assert_eq!(passes.get(), 3);
        // A recovery clears the wait: the next failure is tried at once.
        assert_eq!(attempt(t0 + ms(4_100), 0), 0);
        assert_eq!(passes.get(), 4);
    }

    /// While a pass runs, a second call (from another thread, or re-entered
    /// from inside the pass) returns the title's failure without its own
    /// pass; the flag is released when the pass returns or panics.
    #[test]
    fn a_second_call_during_a_pass_does_not_run_another() {
        use std::sync::mpsc;

        let backoff = Mutex::new(Backoff::default());
        let t0 = Instant::now();
        let ms = Duration::from_millis;

        // Re-entered from inside the pass.
        let nested = with_backoff(&backoff, || t0, 0x100, || {
            with_backoff(&backoff, || t0, 0x200, || unreachable!("a nested pass ran"))
        });
        assert_eq!(nested, 0x200);
        assert!(!backoff.lock().unwrap().in_progress);

        // From another thread while the first pass is held open.
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let shared = &backoff;
        let other = std::thread::scope(|scope| {
            let first = scope.spawn(move || {
                with_backoff(shared, || t0 + ms(10_000), 0x100, || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    1
                })
            });
            entered_rx.recv().unwrap();
            let other = with_backoff(&backoff, || t0 + ms(10_000), 0x300, || unreachable!("passes overlapped"));
            release_tx.send(()).unwrap();
            assert_eq!(first.join().unwrap(), 1);
            other
        });
        assert_eq!(other, 0x300);
        assert!(!backoff.lock().unwrap().in_progress);

        // A panicking pass releases the flag too; the next call runs.
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            with_backoff(&backoff, || t0 + ms(20_000), 0x100, || panic!("pass failed"))
        }));
        assert!(panicked.is_err());
        assert!(!backoff.lock().unwrap_or_else(PoisonError::into_inner).in_progress);
        assert_eq!(with_backoff(&backoff, || t0 + ms(20_000), 0x100, || 1), 1);
    }

    fn cand(
        index: usize,
        id: &str,
        name: &str,
        form_factor: Option<u32>,
        spatial_ok: bool,
        format_count: u32,
    ) -> CandidateInfo {
        CandidateInfo {
            index,
            id: Some(id.to_string()),
            friendly_name: Some(name.to_string()),
            form_factor,
            spatial_ok,
            format_count,
        }
    }

    #[test]
    fn skips_failed_virtual_sonar_and_ranks_physical_endpoints_first() {
        let candidates = vec![
            // Default virtual Sonar endpoint that failed.
            cand(
                0,
                "{sonar-game}",
                "SteelSeries Sonar - Gaming",
                Some(10),
                true,
                4,
            ),
            // Broken virtual cable (no spatial support).
            cand(
                1,
                "{vb-cable}",
                "CABLE Input (VB-Audio)",
                Some(10),
                false,
                0,
            ),
            // Unknown virtual endpoint that supports spatial.
            cand(
                2,
                "{sonar-chat}",
                "SteelSeries Sonar - Chat",
                Some(10),
                true,
                8,
            ),
            // HDMI monitor audio.
            cand(
                3,
                "{hdmi}",
                "NVIDIA High Definition Audio",
                Some(9),
                true,
                4,
            ),
            // Desktop speakers.
            cand(
                4,
                "{speakers}",
                "Speakers (Realtek Audio)",
                Some(1),
                true,
                2,
            ),
            // Physical headset (highest priority).
            cand(
                5,
                "{headset}",
                "Headphones (Arctis Nova Pro)",
                Some(3),
                true,
                2,
            ),
            // Endpoint with 0 formats must be excluded.
            cand(6, "{empty}", "Empty Spatial", Some(5), true, 0),
        ];

        let order = rank_fallback_candidates(&candidates, Some("{SONAR-GAME}"));
        assert_eq!(order, vec![5, 4, 3, 2]);
    }

    #[test]
    fn ties_within_same_form_factor_prefer_higher_format_count_then_index() {
        let candidates = vec![
            cand(0, "{hp-a}", "Headphones A", Some(3), true, 2),
            cand(1, "{hp-b}", "Headset B", Some(5), true, 6),
            cand(2, "{hp-c}", "Headphones C", Some(3), true, 6),
        ];
        let order = rank_fallback_candidates(&candidates, None);
        assert_eq!(order, vec![1, 2, 0]);
    }

    #[test]
    fn headphones_flag_matches_form_factor_or_preserves_original() {
        assert_eq!(headphones_flag_for_form_factor(Some(3), 0), 1);
        assert_eq!(headphones_flag_for_form_factor(Some(5), 0), 1);
        assert_eq!(headphones_flag_for_form_factor(Some(1), 1), 0);
        assert_eq!(headphones_flag_for_form_factor(Some(9), 1), 0);
        assert_eq!(headphones_flag_for_form_factor(Some(10), 1), 1);
        assert_eq!(headphones_flag_for_form_factor(None, 0), 0);
        for form_factor in [None, Some(10)] {
            let raw = headphones_flag_for_form_factor(form_factor, 0x1234_5601);
            assert_eq!(raw, 0x1234_5601);
            assert_eq!(logged_flag(raw), 1);
        }
    }

    #[test]
    fn force_stereo_retry_restores_on_failure_and_keeps_on_success() {
        let mut flag: u8 = 0;

        // Failed retry must restore flag back to 0.
        let r_fail = unsafe {
            retry_with_force_stereo(&raw mut flag, || {
                assert_eq!(flag, 1);
                0x100
            })
        };
        assert_eq!(r_fail, 0x100);
        assert_eq!(flag, 0);

        // Successful retry returns non-zero and keeps flag at 1.
        let r_ok = unsafe {
            retry_with_force_stereo(&raw mut flag, || {
                assert_eq!(flag, 1);
                1
            })
        };
        assert_eq!(r_ok, 1);
        assert_eq!(flag, 1);

        // When flag is already non-zero, retry is skipped.
        let mut called = false;
        let r_skip = unsafe {
            retry_with_force_stereo(&mut flag, || {
                called = true;
                1
            })
        };
        assert_eq!(r_skip, 0);
        assert!(!called);
        assert_eq!(flag, 1);

        // Null pointer is a safe no-op.
        let r_null = unsafe { retry_with_force_stereo(std::ptr::null_mut(), || 1) };
        assert_eq!(r_null, 0);
    }

    #[test]
    fn probe_does_not_invent_a_hresult_for_a_later_failure() {
        assert_eq!(
            SpatialStep::ActivateFailed(0x8889_0008).summary(),
            ("Activate(ISpatialAudioClient)", Some(0x8889_0008), 0)
        );
        assert_eq!(
            SpatialStep::EmptyFormats.summary(),
            ("IAudioFormatEnumerator::GetCount(0)", None, 0)
        );
        let (step, hr, count) = SpatialStep::FormatsAvailable { format_count: 4 }.summary();
        assert_eq!(hr, None);
        assert_eq!(count, 4);
        assert!(step.contains("unavailable"));
        assert!(SpatialStep::FormatsAvailable { format_count: 4 }.ready());
        assert!(!SpatialStep::EmptyFormats.ready());
    }
}
