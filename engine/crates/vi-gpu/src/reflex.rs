//! Reflex (NVIDIA's low latency mode): the driver holds the title's update
//! thread at the start of a game tick until the card can take the frame that
//! tick makes, so the frame's input is read as late as it can be and no
//! frame waits in the queue behind another.
//!
//! The driver needs two things from an application: a call in which it may
//! sleep, just before a frame's simulation reads its input, and markers that
//! say where a frame's simulation, its submission and its present begin and
//! end, each with the frame's number. The title has neither (a console has
//! no such driver), so the layer gives both from what it knows of the
//! title's frame:
//!
//! - The sleep and the simulation's markers stand around the title's
//!   in-game tick (`vi_game::hooks::Hooks::ingame_tick`), on its update
//!   thread: the tick runs the job graph that reads the pads, updates the
//!   game, then waits for the render thread and builds the frame's draws.
//! - The submission begins where the title's submit thread begins a frame
//!   (the origin event, [`crate::frame`]) and ends at its present; the
//!   present's markers stand around the layer's present of it. With frame
//!   generation that is where the frame is handed over: the driver puts the
//!   number on the swap chain's next present, whichever picture that shows.
//!
//! A frame's number is given at its tick and has to stand on its present,
//! which another thread makes a tick or two later. It goes there with the
//! frame, by the three places where the title hands a frame on:
//!
//! - The update thread flips the frame heaps once in the tick, when the
//!   render thread has finished the frame before and before it is let into
//!   this one ([`frame_built`]): the tick's number waits there for the
//!   render thread. A number still waiting from an earlier flip is of a
//!   frame the render thread never began.
//! - The render thread begins a frame by posting its token item to the
//!   submit thread ([`frame_posted`], `Hooks::post_frame_token`): the
//!   number joins a queue in the items' order, or with no number waiting
//!   (a frame no tick built: the loading screen) a new one does.
//! - The submit thread runs that item as the origin event and takes the
//!   queue's oldest number; the present that follows carries it.
//!
//! A tick that builds no frame (a change of the game's state) marks a
//! simulation whose number no present takes.
//!
//! The calls are NVAPI's (`nvapi64.dll`): the driver's own on Windows, and
//! under Proton dxvk-nvapi's, which hands them to vkd3d-proton's low latency
//! device (`VK_NV_low_latency2`). dxvk-nvapi numbers the frames anew in the
//! order it first sees each; vkd3d-proton takes the number 0 as none,
//! expects the presents' numbers to rise, and gives each submission the
//! lowest number of a simulation start above the last present's end. Numbers
//! from one counter, first marked at their ticks and presented in the ticks'
//! order, meet all of it; where frames of ticks and frames of none mix (into
//! and out of the loading screen) a present can come out of order, and
//! vkd3d-proton then leaves it without a number.
//!
//! The mode is asked for ([`set`]: off, on, or on with boost, which also
//! holds the card at its highest clock whatever the load) by the layer's
//! settings, at the start and from its menu while the title runs. What is
//! asked for is given to the driver by the title's thread that next comes
//! to a tick, an origin event or a present, so these calls are first made
//! where the host device is sure to be there. Under Proton NVAPI is not
//! loaded at all while the mode stays off; on Windows the driver profile
//! has loaded it before the device (`crate::nvprofile`).
//!
//! Guard (always on): while DLSS frame generation is on or asked for through
//! Streamline, a mode Off asked for is given to the library as On (the
//! library's frame generation fails with "Reflex not detected" otherwise);
//! said once at WARN, counted as `off_kept_on_for_frame_generation`. When
//! frame generation goes off, the real Off is given at the next call.
//!
//! `VI_REFLEX_SLEEP` (unset: as before):
//! - `report`: no change of behaviour. The 5 s Reflex line at INFO with the
//!   sleep's figures; each frame's stages (stamped where the markers are,
//!   [`stages_at_present`]) as seven columns after `draws` in the frame CSV
//!   and a 5 s INFO summary of them ([`Summary`]).
//! - `skip` (also `skip+report`; `skip` always includes the report): the
//!   mode stays as asked, every marker goes out, the driver's sleep is NOT
//!   called (counted). Breaks the vendor's "always call the sleep" rule: a
//!   one-flight diagnosis arm only.
//!
//! `VI_SUBMIT_SPLIT=report` ([`split`]): the submit stage split by thread
//! and place, as more columns after the stages (which it turns on as
//! `report` does, without the Reflex sleep line) and a 5 s INFO line.

//!
//! `VI_REFLEX_LATENCY=report` ([`latency`]): the driver's own per-frame
//! latency report, read once a second, as columns at the end of the frame
//! CSV and a 5 s INFO line; no change of behaviour.

pub(crate) mod latency;
pub(crate) mod split;

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::core::Interface;

/// NVAPI's functions, by their numbers for `nvapi_QueryInterface`.
const INITIALIZE: u32 = 0x0150_E828;
const SET_SLEEP_MODE: u32 = 0xAC1C_A9E0;
const SLEEP: u32 = 0x852C_D1D2;
const SET_LATENCY_MARKER: u32 = 0xD998_4C05;

/// `NV_SET_SLEEP_MODE_PARAMS_V1`.
#[repr(C)]
struct SleepMode {
    version: u32,
    low_latency: u8,
    boost: u8,
    /// The shortest frame the driver's sleep allows, 0 for no limit.
    minimum_interval_us: u32,
    use_markers: u8,
    use_min_queue_time: u8,
    reserved: [u8; 30],
}

/// `NV_LATENCY_MARKER_PARAMS_V1`.
#[repr(C)]
struct Marker {
    version: u32,
    frame: u64,
    kind: u32,
    reserved0: u64,
    reserved: [u8; 56],
}

const _: () = assert!(size_of::<SleepMode>() == 44 && size_of::<Marker>() == 88);

/// A structure's version word: its size, and version 1 above it.
pub(crate) const fn version<T>() -> u32 {
    size_of::<T>() as u32 | 1 << 16
}

/// `NV_LATENCY_MARKER_TYPE`.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    SimulationStart = 0,
    SimulationEnd = 1,
    SubmitStart = 2,
    SubmitEnd = 3,
    PresentStart = 4,
    PresentEnd = 5,
}

struct Api {
    /// The host device (it lives as long as the process), as NVAPI takes it.
    device: usize,
    set_sleep_mode: unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32,
    sleep: unsafe extern "C" fn(*mut c_void) -> i32,
    marker: unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32,
}

/// What the driver's low latency mode is asked to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    On = 1,
    /// On, and the card held at its highest clock.
    Boost = 2,
}

/// NVAPI's calls, or why there are none; looked for when the mode is first
/// asked to be on.
static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// The mode asked for, the one last given to the driver (`NONE` before the
/// first), and whether the driver has the mode on.
static WANTED: AtomicU8 = AtomicU8::new(Mode::Off as u8);
static GIVEN: AtomicU8 = AtomicU8::new(NONE);
/// Reflex's frame limiter: the title's frame-rate cap asked for (f64 bits, 0 none), and the limit
/// last given (microseconds a shown frame, 0 none).
static CAP: AtomicU64 = AtomicU64::new(0);
static LIMIT_GIVEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const NONE: u8 = u8::MAX;

/// Asks for `mode`, from any thread at any time.
pub fn set(mode: Mode) {
    WANTED.store(mode as u8, Relaxed);
}

/// What is given for `wanted`: Off is given as On while DLSS frame
/// `VI_REFLEX_LIMIT=1` (on, true, yes): the title's frames are paced by Reflex's frame limiter at
/// the title's frame-rate cap ([`set_frame_cap`]), as NVIDIA asks for frame generation (its
/// DLSS-G guide: other limiters "may not work or may produce unexpected results"); the title's
/// own cap stays. Off unless set.
fn limit_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("VI_REFLEX_LIMIT")
            .is_ok_and(|v| ["1", "on", "true", "yes"].iter().any(|w| v.trim().eq_ignore_ascii_case(w)))
    })
}

/// Microseconds a frame for a cap of `fps` frames a second; 0 (no limit) for none.
fn limit_of(fps: f64) -> u32 {
    if fps.is_finite() && fps >= 1.0 { (1_000_000.0 / fps).round() as u32 } else { 0 }
}

/// The title's frame-rate cap as its settings stand (`vi_hle::settings`, at each apply): with
/// `VI_REFLEX_LIMIT`, Reflex's frame limiter at it from the next frame. 0: no cap.
pub fn set_frame_cap(fps: f64) {
    if limit_asked() {
        CAP.store(if fps.is_finite() && fps > 0.0 { fps.to_bits() } else { 0 }, Relaxed);
    }
}

/// The limit to give: the cap's frame time, divided by the frames shown to each of the title's
/// where Streamline's DLSS frame generation shows them (its limiter counts the generated ones too).
fn wanted_limit() -> u32 {
    limit_of(f64::from_bits(CAP.load(Relaxed)) * f64::from(shown_each()))
}

/// The frames shown to each of the title's that Reflex's limiter counts.
fn shown_each() -> u32 {
    let dlss = crate::streamline::active() && crate::dlssfg::running() == Some(crate::dlssfg::Generator::Dlss);
    let vi_streamline = crate::vi_streamline::reflex_ready() && crate::dlssfg::running() == Some(crate::dlssfg::Generator::ViStreamline);
    if dlss || vi_streamline { crate::dlssfg::generated_each() + 1 } else { 1 }
}

/// generation is on or asked for through Streamline (it needs Reflex on).
fn to_give(wanted: u8) -> u8 {
    if wanted == Mode::Off as u8 && crate::streamline::active() && crate::dlssfg::dlss_needs_reflex() {
        Mode::On as u8
    } else {
        wanted
    }
}

/// Whether the mode given is On for a wanted Off ([`to_give`]); ticks run so
/// since the last line.
static KEPT_ON: AtomicBool = AtomicBool::new(false);
static KEPT_ON_TICKS: AtomicU64 = AtomicU64::new(0);

/// For the settings menu: how the mode stands now.
pub fn status() -> String {
    let wanted = WANTED.load(Relaxed);
    let giving = to_give(wanted);
    if GIVEN.load(Relaxed) != giving || LIMIT_GIVEN.load(Relaxed) != wanted_limit() {
        return "Given to the driver at the title's next frame.".to_owned();
    }
    if giving != wanted {
        return "On: DLSS frame generation needs it (kept on while frame generation is on).".to_owned();
    }
    match API.get() {
        Some(Err(why)) if wanted != Mode::Off as u8 => format!("Not there: {why}."),
        _ if wanted != Mode::Off as u8 && !ACTIVE.load(Relaxed) => "The driver refused the mode.".to_owned(),
        _ => String::new(),
    }
}

/// Where the calls go: Streamline's where it is set up
/// (`crate::streamline`: DLSS frame generation needs Reflex to go through
/// it), else NVAPI's.
#[derive(Clone, Copy)]
enum Backend {
    Nvapi(&'static Api),
    Streamline,
    /// Streamline's Reflex and PCL as ViStreamline loaded them.
    ViStreamline,
}

/// The calls while the mode is on. A change of what is asked for is given
/// to the driver first.
fn api() -> Option<Backend> {
    let wanted = WANTED.load(Relaxed);
    let giving = to_give(wanted);
    if GIVEN.load(Relaxed) != giving || LIMIT_GIVEN.load(Relaxed) != wanted_limit() {
        give(giving, wanted);
    }
    if !ACTIVE.load(Relaxed) {
        return None;
    }
    if crate::streamline::active() {
        return Some(Backend::Streamline);
    }
    if crate::vi_streamline::reflex_ready() {
        return Some(Backend::ViStreamline);
    }
    API.get()?.as_ref().ok().map(Backend::Nvapi)
}

/// The frame the present being made carries (0: none), for its constants
/// (`crate::dlssfg`, with Streamline).
static PRESENTING: AtomicU64 = AtomicU64::new(0);

pub(crate) fn presenting_frame() -> u64 {
    PRESENTING.load(Relaxed)
}

/// Gives the mode `giving` ([`to_give`] of `asked`, the mode asked for) to
/// the driver: one thread at a time.
#[cold]
fn give(giving: u8, asked: u8) {
    static GIVING: Mutex<()> = Mutex::new(());
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    let limit = wanted_limit();
    if GIVEN.load(Relaxed) == giving && LIMIT_GIVEN.load(Relaxed) == limit {
        return;
    }
    if LIMIT_GIVEN.swap(limit, Relaxed) != limit {
        tracing::info!(frame_limit_us = limit, shown_each = shown_each(), "Reflex: frame limiter (VI_REFLEX_LIMIT)");
    }
    let wanted = giving;
    let on = wanted != Mode::Off as u8;
    let kept = giving != asked;
    KEPT_ON.store(kept, Relaxed);
    if kept {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                "Reflex: mode Off asked for while DLSS frame generation is on: given to Streamline as On (frame generation fails with \
                 \"Reflex not detected\" otherwise); the real Off is given once frame generation is off (counted as off_kept_on_for_frame_generation)"
            );
        });
    }
    if crate::streamline::active() {
        // Through Streamline, whose markers DLSS-G needs whatever the mode:
        // they are given with the mode off too.
        let given = crate::streamline::reflex_mode(u32::from(wanted), limit);
        if given {
            tracing::info!(
                mode = ?[Mode::Off, Mode::On, Mode::Boost][usize::from(wanted.min(2))],
                "Reflex: through Streamline; the update thread sleeps before each game tick as it says"
            );
        } else {
            tracing::warn!("Reflex: Streamline refused the mode; no sleep and no markers");
        }
        ACTIVE.store(given, Relaxed);
        GIVEN.store(wanted, Relaxed);
        return;
    }
    if crate::vi_streamline::reflex_ready() {
        // ViStreamline's frame generation sees only its own sleep and markers: given with the mode off too.
        let status = crate::vi_streamline::reflex_mode(u32::from(wanted), limit);
        if status != 0 {
            tracing::warn!(status, "Reflex: ViStreamline's Streamline refused the mode; no sleep and no markers");
        }
        ACTIVE.store(status == 0, Relaxed);
        GIVEN.store(wanted, Relaxed);
        return;
    }
    // Off with NVAPI never loaded: nothing to tell the driver.
    let api = if on { Some(API.get_or_init(load)) } else { API.get() };
    let active = match api {
        None => false,
        Some(Err(why)) => {
            if on {
                tracing::info!("Reflex: not available: {why}");
            }
            false
        }
        Some(Ok(api)) => {
            let boost = wanted == Mode::Boost as u8;
            let mut mode = SleepMode {
                version: version::<SleepMode>(),
                low_latency: u8::from(on),
                boost: u8::from(boost),
                minimum_interval_us: limit,
                use_markers: 1,
                use_min_queue_time: 0,
                reserved: [0; 30],
            };
            // SAFETY: the host device and a structure of the version it
            // names. The mode is the device's: a swap chain made later
            // takes it.
            let status = unsafe { (api.set_sleep_mode)(api.device as *mut c_void, &mut mode) };
            if status != 0 {
                tracing::warn!(status, "Reflex: NvAPI_D3D_SetSleepMode refused the low latency mode (status -3: the driver has none)");
                false
            } else if on {
                tracing::info!(
                    boost,
                    "Reflex: low latency mode on; the update thread sleeps before each game tick for as long as the driver says"
                );
                true
            } else {
                tracing::info!("Reflex: low latency mode off");
                false
            }
        }
    };
    ACTIVE.store(active, Relaxed);
    GIVEN.store(wanted, Relaxed);
}

/// NVAPI's one export, which takes a function's number and returns the
/// function or null.
pub(crate) type Query = unsafe extern "C" fn(u32) -> *mut c_void;

/// NVAPI (`nvapi64.dll`), loaded and initialised: its export, for this
/// module's calls and the driver profile's (`crate::nvprofile`). `Err`
/// where the library or its driver is not there.
pub(crate) fn interface() -> Result<Query, String> {
    static QUERY: OnceLock<Result<Query, String>> = OnceLock::new();
    QUERY
        .get_or_init(|| {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
            // SAFETY: a terminated name.
            let module = unsafe { LoadLibraryW(name.as_ptr()) };
            if module.is_null() {
                return Err("no nvapi64.dll: the card's driver is not NVIDIA's".into());
            }
            // SAFETY: a loaded module and a terminated name.
            let query = unsafe { GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast()) }
                .ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
            // SAFETY: the export is of that signature.
            let query: Query = unsafe { std::mem::transmute(query) };
            // SAFETY: as above.
            let initialize = unsafe { query(INITIALIZE) };
            if initialize.is_null() {
                return Err("NVAPI has no NvAPI_Initialize".into());
            }
            // SAFETY: NVAPI's initialisation, which takes nothing.
            let status = unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(initialize)() };
            if status != 0 {
                return Err(format!("NvAPI_Initialize: status {status}"));
            }
            Ok(query)
        })
        .clone()
}

fn load() -> Result<Api, String> {
    crate::vendor::nvidia_only()?;
    let host = crate::host::host().ok_or("no host device")?;
    let query = interface()?;
    let find = |id: u32, name: &str| {
        // SAFETY: NVAPI's export ([`Query`]).
        let f = unsafe { query(id) };
        if f.is_null() { Err(format!("NVAPI has no {name}")) } else { Ok(f) }
    };
    // SAFETY: each is NVAPI's function of that number, with its signature
    // from NVAPI's header.
    let (set_sleep_mode, sleep, marker) = unsafe {
        (
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32>(find(
                SET_SLEEP_MODE,
                "NvAPI_D3D_SetSleepMode",
            )?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(find(SLEEP, "NvAPI_D3D_Sleep")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32>(find(
                SET_LATENCY_MARKER,
                "NvAPI_D3D_SetLatencyMarker",
            )?),
        )
    };
    Ok(Api { device: host.device.as_raw() as usize, set_sleep_mode, sleep, marker })
}

/// The counter the frames' numbers come from (the first is 1).
static LAST: AtomicU64 = AtomicU64::new(0);

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// The frame of the tick being run (only the update thread ticks), and the
/// last one whose heaps flipped.
static TICK: AtomicU64 = AtomicU64::new(0);
static FLIPPED: AtomicU64 = AtomicU64::new(0);

/// The frame the update thread has built and the render thread has not
/// begun, 0 for none.
static BUILT: AtomicU64 = AtomicU64::new(0);

/// A frame's number, and whether a tick gave it.
type Frame = (u64, bool);

/// Frames whose token item the render thread has posted and the submit
/// thread has not run, oldest first, and the frame the submit thread is in.
#[derive(Default)]
struct Submitting {
    posted: VecDeque<Frame>,
    current: Option<Frame>,
}

/// The render thread ends a frame only when the submit thread has made the
/// present before last (one present is in flight), so more posted frames
/// than this are of items that did not come to the origin event.
const POSTED: usize = 4;

fn submitting() -> std::sync::MutexGuard<'static, Submitting> {
    static SUBMITTING: OnceLock<Mutex<Submitting>> = OnceLock::new();
    SUBMITTING.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Since the last line: sleeps, their microseconds and the longest; presents
/// that carried a tick's number and those that carried their own; built
/// frames the render thread did not begin and posted ones the submit thread
/// did not; calls NVAPI refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static OF_A_TICK: AtomicU64 = AtomicU64::new(0);
static OF_THEIR_OWN: AtomicU64 = AtomicU64::new(0);
static NOT_BEGUN: AtomicU64 = AtomicU64::new(0);
static NOT_RUN: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
/// (`VI_REFLEX_SLEEP`) Sleeps not called (`skip`), and sleeps over 1, 4, 8
/// and 12 ms.
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static SLEPT_OVER: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const OVER_MS: [u64; 4] = [1, 4, 8, 12];

/// `VI_REFLEX_SLEEP`: `report` (the line at INFO and the frame stages),
/// `skip` (the driver's sleep not called; always with `report`).
#[derive(Clone, Copy)]
struct SleepSwitch {
    report: bool,
    skip: bool,
}

fn sleep_switch() -> SleepSwitch {
    static SWITCH: OnceLock<SleepSwitch> = OnceLock::new();
    *SWITCH.get_or_init(|| {
        let text = std::env::var("VI_REFLEX_SLEEP").unwrap_or_default().to_ascii_lowercase();
        let words: Vec<&str> = text.split(['+', ',', ' ']).map(str::trim).filter(|w| !w.is_empty()).collect();
        let skip = words.contains(&"skip");
        let report = skip || words.contains(&"report");
        if let Some(other) = words.iter().find(|w| !matches!(**w, "skip" | "report" | "off" | "0")) {
            tracing::warn!("VI_REFLEX_SLEEP: {other:?} is not one of report, skip, skip+report; ignored");
        }
        if skip {
            tracing::warn!(
                "VI_REFLEX_SLEEP=skip: the driver's Reflex sleep before each game tick is NOT called (the mode and all markers stay); \
                 this breaks the vendor's rule to always call the sleep and is for a diagnosis flight only. Report on."
            );
        } else if report {
            tracing::info!(
                "VI_REFLEX_SLEEP=report: the Reflex line at INFO every 5 s, the frame stages in the frame CSV \
                 (sleep_ms,sim_ms,build_ms,handover_ms,submit_ms,present_ms,between_ms) and their 5 s summary; no change of behaviour"
            );
        }
        SleepSwitch { report, skip }
    })
}

/// Whether the frame stages are taken (`VI_REFLEX_SLEEP` report or skip):
/// the frame CSV then has their columns.
pub(crate) fn stages_on() -> bool {
    stamping()
}

/// Whether the stages are stamped: `VI_REFLEX_SLEEP` report or skip, or
/// `VI_SUBMIT_SPLIT=report` (whose columns follow them).
fn stamping() -> bool {
    static STAMPING: OnceLock<bool> = OnceLock::new();
    *STAMPING.get_or_init(|| sleep_switch().report || split::on())
}

/// Whether the frame CSV has the submit split's columns after the stages.
pub(crate) fn split_on() -> bool {
    split::on()
}

/// The header of the split's columns after `title_wait_at`.
pub(crate) const SPLIT_EXTRA_HEADER: &str = split::EXTRA_HEADER;

/// The CSV's stage columns' floats at most: the stages, then the split's.
pub(crate) const COLUMNS: usize = STAMPS + split::COLUMNS;

/// A present's stage columns ([`stages_at_present`]): the stages and, with
/// `split`, the submit split's (NaN: none), and the place of the frame's
/// longest wait on the render side (offset in the title's image plus one;
/// 0: none).
#[derive(Clone, Copy)]
pub(crate) struct StageRow {
    ms: [f32; COLUMNS],
    split: bool,
    wait_at: u32,
}

impl StageRow {
    /// The floats the CSV has columns for.
    pub(crate) fn values(&self) -> &[f32] {
        &self.ms[..if self.split { STAMPS + split::MAIN } else { STAMPS }]
    }

    /// With the split: the columns after `title_wait_at`
    /// ([`split::EXTRA_HEADER`]).
    pub(crate) fn extras(&self) -> &[f32] {
        if self.split { &self.ms[STAMPS + split::MAIN..] } else { &[] }
    }

    /// With the split: its last column, the longest wait's place.
    pub(crate) fn wait_at(&self) -> Option<u32> {
        self.split.then_some(self.wait_at)
    }
}

/// A frame's stamps, by the frame's number (a ring: a slot is the frame's
/// number modulo [`RING`]); nanoseconds since [`base`] plus one, 0 for none.
/// Written where the markers are: the update thread (tick begin, sleep end,
/// flip, tick end), the submit thread (origin event, present begin); read at
/// the present's row. A slot is taken by the first stamp of a newer frame.
const RING: usize = 16;
const AT_BEGIN: usize = 0;
const AT_SIM: usize = 1;
const AT_FLIP: usize = 2;
const AT_END: usize = 3;
const AT_ORIGIN: usize = 4;
const AT_PRESENT: usize = 5;
/// The update thread's return from the tick before this one's.
const AT_PREV_END: usize = 6;
const STAMPS: usize = 7;

struct Slot {
    frame: AtomicU64,
    at: [AtomicU64; STAMPS],
}

static SLOTS: [Slot; RING] = [const { Slot { frame: AtomicU64::new(0), at: [const { AtomicU64::new(0) }; STAMPS] } }; RING];
/// The update thread's last return from a tick ([`AT_PREV_END`]).
static LAST_TICK_END: AtomicU64 = AtomicU64::new(0);

fn base() -> Instant {
    static BASE: OnceLock<Instant> = OnceLock::new();
    *BASE.get_or_init(Instant::now)
}

fn ns(at: Instant) -> u64 {
    at.saturating_duration_since(base()).as_nanos() as u64 + 1
}

fn stamp(frame: u64, at: usize, value: u64) {
    if frame == 0 || value == 0 {
        return;
    }
    let slot = &SLOTS[frame as usize % RING];
    let held = slot.frame.load(Acquire);
    if held != frame {
        if held > frame || slot.frame.compare_exchange(held, frame, Release, Acquire).is_err() {
            return;
        }
        for (i, a) in slot.at.iter().enumerate() {
            if i != at {
                a.store(0, Relaxed);
            }
        }
    }
    slot.at[at].store(value, Release);
}

/// The stages of the frame the present being made carries, in ms, NaN where
/// a stamp is missing: `[sleep, sim, build, handover, submit, present,
/// between]`. `None` (one cached load) without `VI_REFLEX_SLEEP`. Called
/// at each present's row (`crate::host` meter), which also feeds the 5 s
/// summary.
pub(crate) fn stages_at_present(now: Instant) -> Option<StageRow> {
    if !stamping() {
        return None;
    }
    let frame = PRESENTING.load(Relaxed);
    let mut out = [f32::NAN; STAMPS];
    let mut origin = 0;
    if frame != 0 {
        let slot = &SLOTS[frame as usize % RING];
        if slot.frame.load(Acquire) == frame {
            let a: [u64; STAMPS] = std::array::from_fn(|i| slot.at[i].load(Acquire));
            if slot.frame.load(Acquire) == frame {
                let span = |from: u64, to: u64| {
                    if from != 0 && to != 0 { (to as i64 - from as i64) as f64 as f32 / 1e6 } else { f32::NAN }
                };
                out = [
                    span(a[AT_BEGIN], a[AT_SIM]),
                    span(a[AT_SIM], a[AT_FLIP]),
                    span(a[AT_FLIP], a[AT_END]),
                    span(a[AT_END], a[AT_ORIGIN]),
                    span(a[AT_ORIGIN], a[AT_PRESENT]),
                    span(a[AT_PRESENT], ns(now)),
                    span(a[AT_PREV_END], a[AT_BEGIN]),
                ];
                origin = a[AT_ORIGIN];
            }
        }
    }
    let mut row = StageRow { ms: [f32::NAN; COLUMNS], split: split::on(), wait_at: 0 };
    row.ms[..STAMPS].copy_from_slice(&out);
    if row.split {
        let (columns, wait_at) = split::columns(frame, origin);
        row.ms[STAMPS..].copy_from_slice(&columns);
        row.wait_at = wait_at;
    }
    let late = summary().add(now, &row);
    if row.split {
        // `VI_SUBMIT_SPLIT=sample`: the sampler files the frame's samples
        // by this.
        split::verdict(frame, late.is_some());
    }
    Some(row)
}

/// The stages' names, as in the CSV (without `_ms`).
const STAGE_NAMES: [&str; STAMPS] = ["sleep", "sim", "build", "handover", "submit", "present", "between"];
/// A frame is late when its present-to-present time is this much over the
/// median of the [`RUNNING`] frames before it.
const LATE_MS: f32 = 12.0;
const RUNNING: usize = 31;

/// The 5 s summary of the stages: only the presenting thread adds.
#[derive(Default)]
struct Summary {
    since: Option<Instant>,
    last_present: Option<Instant>,
    recent: VecDeque<f32>,
    /// Each frame's stages, whether it was late (with its interval's
    /// excess over the running median), its interval (ms; NaN for the
    /// first) and the place of its longest wait ([`StageRow`]).
    rows: Vec<([f32; COLUMNS], Option<f32>, f32, u32)>,
}

fn summary() -> std::sync::MutexGuard<'static, Summary> {
    static SUMMARY: OnceLock<Mutex<Summary>> = OnceLock::new();
    SUMMARY.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

fn median_of(values: &mut [f32]) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    values[values.len() / 2]
}

impl Summary {
    /// Adds a present's row; its interval's excess if late.
    fn add(&mut self, now: Instant, row: &StageRow) -> Option<f32> {
        let since = *self.since.get_or_insert(now);
        let mut late = None;
        let mut interval = f32::NAN;
        if let Some(before) = self.last_present.replace(now) {
            interval = (now - before).as_secs_f32() * 1000.0;
            if self.recent.len() >= RUNNING / 2 {
                let mut recent: Vec<f32> = self.recent.iter().copied().collect();
                let median = median_of(&mut recent);
                if interval >= median + LATE_MS {
                    late = Some(interval - median);
                }
            }
            self.recent.push_back(interval);
            if self.recent.len() > RUNNING {
                self.recent.pop_front();
            }
        }
        self.rows.push((row.ms, late, interval, row.wait_at));
        if now - since >= Duration::from_secs(5) {
            self.line();
            if row.split {
                let seen: Vec<split::Seen> = self
                    .rows
                    .iter()
                    .filter(|r| r.2.is_finite())
                    .map(|r| split::Seen { values: &r.0[STAMPS..], late: r.1, interval: r.2, wait_at: r.3 })
                    .collect();
                split::line(&seen);
            }
            self.rows.clear();
            self.since = Some(now);
        }
        late
    }

    /// Median and p90 of each stage; for the late frames, the mean of each
    /// stage's excess over its own median, and the stage that holds most.
    fn line(&self) {
        let mut medians = [f32::NAN; STAMPS];
        let mut spread = String::new();
        for (i, name) in STAGE_NAMES.iter().enumerate() {
            let mut values: Vec<f32> = self.rows.iter().map(|r| r.0[i]).filter(|v| v.is_finite()).collect();
            if values.is_empty() {
                spread.push_str(&format!("{name} -, "));
                continue;
            }
            values.sort_unstable_by(f32::total_cmp);
            medians[i] = values[values.len() / 2];
            let p90 = values[((values.len() - 1) as f32 * 0.9).round() as usize];
            spread.push_str(&format!("{name} {:.2}/{:.2}, ", medians[i], p90));
        }
        let late: Vec<&([f32; COLUMNS], Option<f32>, f32, u32)> = self.rows.iter().filter(|r| r.1.is_some()).collect();
        let late_excess = late.iter().filter_map(|r| r.1).sum::<f32>() / late.len().max(1) as f32;
        let mut excess = [f32::NAN; STAMPS];
        let mut held = String::new();
        for (i, name) in STAGE_NAMES.iter().enumerate() {
            let over: Vec<f32> = late.iter().map(|r| r.0[i] - medians[i]).filter(|v| v.is_finite()).collect();
            if !over.is_empty() {
                excess[i] = over.iter().sum::<f32>() / over.len() as f32;
            }
            held.push_str(&format!("{name} {:+.2}, ", excess[i]));
        }
        let most = (0..STAMPS)
            .filter(|&i| excess[i].is_finite())
            .max_by(|&a, &b| excess[a].total_cmp(&excess[b]))
            .map_or("-", |i| STAGE_NAMES[i]);
        let unnumbered = self.rows.iter().filter(|r| r.0[..STAMPS].iter().all(|v| !v.is_finite())).count();
        tracing::info!(
            "Reflex stages over {} frames (ms, median/p90): {}frames without stamps {}; late frames ({} ms or more over the median of the {} before): {}, \
             {:+.2} ms on average; their mean excess over each stage's median: {}most in: {}",
            self.rows.len(),
            spread,
            unnumbered,
            LATE_MS,
            RUNNING,
            late.len(),
            late_excess,
            held,
            most,
        );
    }
}

fn mark(api: Backend, frame: u64, kind: Kind) {
    let given = match api {
        Backend::Streamline => crate::streamline::marker(kind as u32, frame),
        Backend::ViStreamline => crate::vi_streamline::reflex_marker(kind as u32, frame) == 0,
        Backend::Nvapi(api) => {
            let mut marker = Marker { version: version::<Marker>(), frame, kind: kind as u32, reserved0: 0, reserved: [0; 56] };
            // SAFETY: the host device and a structure of the version it names.
            unsafe { (api.marker)(api.device as *mut c_void, &mut marker) == 0 }
        }
    };
    if !given {
        REFUSED.fetch_add(1, Relaxed);
    }
}

/// The title's update thread is about to run a game tick: the driver's
/// sleep, then the simulation of a new frame begins.
pub fn tick_begin() {
    let Some(api) = api() else { return };
    // Numbered first: Streamline's sleep is for the frame about to begin.
    let frame = number();
    let switch = sleep_switch();
    if KEPT_ON.load(Relaxed) {
        KEPT_ON_TICKS.fetch_add(1, Relaxed);
    }
    {
        let _zone = vi_tracy::zone!("Reflex: the driver's sleep before the game tick");
        let before = Instant::now();
        if switch.skip {
            // `VI_REFLEX_SLEEP=skip`: a diagnosis arm; the markers stay.
            SKIPPED.fetch_add(1, Relaxed);
        } else {
            let slept_ok = match api {
                Backend::Streamline => crate::streamline::reflex_sleep(frame),
                Backend::ViStreamline => crate::vi_streamline::reflex_sleep(frame) == 0,
                // SAFETY: the host device.
                Backend::Nvapi(api) => unsafe { (api.sleep)(api.device as *mut c_void) == 0 },
            };
            if !slept_ok {
                REFUSED.fetch_add(1, Relaxed);
            }
        }
        let after = Instant::now();
        if !switch.skip {
            let slept = (after - before).as_micros() as u64;
            SLEEPS.fetch_add(1, Relaxed);
            SLEPT_US.fetch_add(slept, Relaxed);
            LONGEST_US.fetch_max(slept, Relaxed);
            if switch.report {
                for (count, ms) in SLEPT_OVER.iter().zip(OVER_MS) {
                    if slept > ms * 1000 {
                        count.fetch_add(1, Relaxed);
                    }
                }
            }
        }
        if stamping() {
            stamp(frame, AT_BEGIN, ns(before));
            stamp(frame, AT_SIM, ns(after));
            stamp(frame, AT_PREV_END, LAST_TICK_END.load(Relaxed));
        }
    }
    TICK.store(frame, Relaxed);
    mark(api, frame, Kind::SimulationStart);
}

/// The game tick [`tick_begin`] opened has returned.
pub fn tick_end() {
    let frame = TICK.swap(0, Relaxed);
    if frame != 0 && stamping() {
        let now = ns(Instant::now());
        stamp(frame, AT_END, now);
        LAST_TICK_END.store(now, Relaxed);
    }
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::SimulationEnd);
    }
}

/// The update thread flips the frame heaps: the tick it is in has a frame
/// for the render thread. Outside a tick (the title's start and end) and at
/// a tick's second flip, nothing.
pub fn frame_built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 && FLIPPED.swap(frame, Relaxed) != frame {
        if stamping() {
            let at = ns(Instant::now());
            stamp(frame, AT_FLIP, at);
            if split::on() {
                split::flipped(at);
            }
        }
        if BUILT.swap(frame, Relaxed) != 0 {
            NOT_BEGUN.fetch_add(1, Relaxed);
        }
    }
}

/// The render thread posts a frame's token item, with the token the frame's
/// record has: 0 for a new frame, whose item the submit thread runs as the
/// origin event. A record that has its token is shown again with no origin
/// event; its present takes a number of its own.
pub fn frame_posted(token: u64) {
    crate::hoststall::seen(1);
    if token == 0 {
        crate::submitphases::render_frame_begins(); // `VI_HEAP_FEED_CUT=report`
    }
    let built = BUILT.swap(0, Relaxed);
    if token != 0 {
        NOT_BEGUN.fetch_add(u64::from(built != 0), Relaxed);
        return;
    }
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let frame = if built != 0 { (built, true) } else { (number(), false) };
    if split::on() {
        split::frame_posted(frame.0);
    }
    let mut submitting = submitting();
    submitting.posted.push_back(frame);
    while submitting.posted.len() > POSTED {
        submitting.posted.pop_front();
        NOT_RUN.fetch_add(1, Relaxed);
    }
}

/// The title's submit thread begins a frame at the origin event: the oldest
/// posted one, or with none posted one of its own.
pub(crate) fn submit_begin() {
    let Some(api) = api() else { return };
    let frame = {
        let mut submitting = submitting();
        let frame = submitting.posted.pop_front().unwrap_or_else(|| (number(), false));
        submitting.current = Some(frame);
        frame.0
    };
    if stamping() {
        stamp(frame, AT_ORIGIN, ns(Instant::now()));
        if split::on() {
            split::submit_begin(frame);
        }
    }
    mark(api, frame, Kind::SubmitStart);
}

/// The title presents: the frame its submission ends and its present
/// begins with, for [`present_end`]; 0 without the mode.
pub(crate) fn present_begin() -> u64 {
    let Some(api) = api() else { return 0 };
    let (frame, ticked) = submitting().current.take().unwrap_or_else(|| (number(), false));
    if ticked { &OF_A_TICK } else { &OF_THEIR_OWN }.fetch_add(1, Relaxed);
    if stamping() {
        stamp(frame, AT_PRESENT, ns(Instant::now()));
        if split::on() {
            split::present_begin(frame);
        }
    }
    mark(api, frame, Kind::SubmitEnd);
    mark(api, frame, Kind::PresentStart);
    PRESENTING.store(frame, Relaxed);
    frame
}

/// The present [`present_begin`] opened has been made.
pub(crate) fn present_end(frame: u64) {
    PRESENTING.store(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::PresentEnd);
    }
    // `VI_REFLEX_LATENCY=report`: the report, once a second, on this
    // (the presenting) thread; one cached load when off.
    latency::poll();
}

/// The log's line of what was counted since the last, while the mode is on.
pub(crate) fn line() {
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let sleeps = SLEEPS.swap(0, Relaxed);
    let slept = SLEPT_US.swap(0, Relaxed);
    let kept_on = KEPT_ON_TICKS.swap(0, Relaxed);
    if sleep_switch().report {
        let [o1, o4, o8, o12] = SLEPT_OVER.each_ref().map(|c| c.swap(0, Relaxed));
        tracing::info!(
            "Reflex since the last line (VI_REFLEX_SLEEP): {} ticks, sleeps called {} and skipped {}, {:.2} ms slept a sleep on average, the longest {:.2} ms; \
             sleeps over 1 ms {}, over 4 ms {}, over 8 ms {}, over 12 ms {}; presents with a tick's frame number {} and with one of their own {}; \
             built frames the render thread did not begin {} and posted ones the submit thread did not {}; calls refused {}; off_kept_on_for_frame_generation {}",
            sleeps + SKIPPED.load(Relaxed),
            sleeps,
            SKIPPED.swap(0, Relaxed),
            slept as f64 / 1e3 / sleeps.max(1) as f64,
            LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
            o1,
            o4,
            o8,
            o12,
            OF_A_TICK.swap(0, Relaxed),
            OF_THEIR_OWN.swap(0, Relaxed),
            NOT_BEGUN.swap(0, Relaxed),
            NOT_RUN.swap(0, Relaxed),
            REFUSED.swap(0, Relaxed),
            kept_on,
        );
        return;
    }
    tracing::debug!(
        "Reflex since the last line: {} sleeps before a game tick, {:.1} ms on average, the longest {:.1} ms; presents with a tick's frame number {} and with one of their own {}; built frames the render thread did not begin {} and posted ones the submit thread did not {}; calls refused {}; off_kept_on_for_frame_generation {}",
        sleeps,
        slept as f64 / 1e3 / sleeps.max(1) as f64,
        LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
        OF_A_TICK.swap(0, Relaxed),
        OF_THEIR_OWN.swap(0, Relaxed),
        NOT_BEGUN.swap(0, Relaxed),
        NOT_RUN.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
        kept_on,
    );
}
