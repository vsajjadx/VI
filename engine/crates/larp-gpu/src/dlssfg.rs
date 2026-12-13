//! Frame generation between the title's presented frames. NVIDIA's DLSS
//! frame generation runs through NVIDIA Streamline
//! ([`crate::streamline`]), or AMD's FSR frame generation
//! ([`crate::fsrfg`]). How many frames are generated to each of
//! the title's (none, or one, two or three: 2x to 4x) and by which
//! generator are asked for at any time ([`ask`], [`ask_generator`], from the
//! layer's settings: at the start and from its menu), within what the
//! generator offers ([`offered`]: DLSS up to three, FSR one); off until
//! asked. Unless one is named, DLSS generates where Streamline is loaded
//! and offers it, else FSR where AMD's runtime does. Either generator works
//! with either of the layer's upscalers. The FSR path uses the original
//! shadPS4-derived VI generator ([`crate::vi_fg`]) in SDR. Lemon FG
//! ([`crate::lemon_fg`]) estimates motion from scene color and shares the
//! layer's local pacing and HUD composition.
//!
//! The two differ in who shows the frames. With DLSS, Streamline does: the
//! swap chain is its proxy, a frame's camera and inputs are given to it
//! ([`streamline_frame`]) and the title's present, made as it always is,
//! becomes the generated frames and the title's own, each shown at its time
//! by Streamline's pacing. With FSR the layer does: the context is made and
//! driven through AMD's runtime ([`crate::ffx`]), it writes into pictures of
//! ours, and a thread of ours shows them. FSR uses the picture only.
//! DLSS needs these inputs from each frame:
//!
//! - its depth and motion vectors, which the title names in its upscaler
//!   dispatch and may write again before its present: [`dispatched`] copies
//!   them, in the title's list where the dispatch stands, into textures of
//!   ours;
//! - its camera, read from the title's viewport record at the same point
//!   (through what `apps/larp` set with [`set_camera_source`]);
//! - its final picture, which is what the title presents: [`present`].
//!
//! The title records a frame's dispatch, submits its lists and presents on
//! different threads, and it records the next frame while this one is still
//! to be presented; so what [`dispatched`] gathers waits by title list until
//! that list is submitted ([`submitted`], on the thread that also presents).
//!
//! With FSR, at a present the frames between the last picture and this one
//! are generated on a list of ours and the first is shown at once; the others
//! and the title's own picture, kept in a texture of ours, are shown at
//! even steps of the title's frame time by a thread of ours ([`pacer`]).
//! The title's present call never waits for any of it.
//!
//! Where the title presents more planes than its picture (`crate::planes`:
//! its interface, of another size), frames are generated from the picture
//! alone, at its own size. The other planes are copied into textures of
//! ours at the present, since the title draws into its own again before
//! the last of the frame's pictures is shown, and every picture shown is
//! drawn over the window with those copies blended over it: the generated
//! ones carry the interface of the frame they lead up to, and no interface
//! goes through the generation.
//!
//! A count asked for is taken at the title's next present ([`switch`]),
//! the one point where nothing of ours is between two of its frames but
//! what still waits to be shown of the last, which every present catches
//! up with:
//!
//! - FSR on: the presenting side ([`Presenting`]) is made there and the
//!   pacer started; the first picture establishes history for interpolation;
//! - FSR off: what waits of the last frame is caught up with, our lists are
//!   waited for, and the presenting side, the context, our pictures and
//!   input copies are released; the title's presents go the plain way, as
//!   in a run that never had frame generation;
//! - DLSS on, off, or from one count to another: Streamline is given the
//!   new options ([`crate::streamline::dlssg`]); it keeps its resources
//!   while off;
//! - from one generator to the other: the one before goes off first, then
//!   the other comes on as above; the generation starts anew.
//!
//! FSR given up after failures ([`give_up`]) goes off at the next
//! present and stays off: a count asked of it later is not taken, and
//! [`offered`] says why. A context AMD's runtime refuses to make is not
//! asked of it again for the same picture size and format; FSR
//! steps aside meanwhile, and DLSS does not take over.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_NONE,
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET,
    D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATES, ID3D12CommandAllocator, ID3D12Fence,
    ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Foundation::DXGI_STATUS_OCCLUDED;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_INVALID_CALL, DXGI_ERROR_UNSUPPORTED, DXGI_ERROR_WAS_STILL_DRAWING,
    DXGI_PRESENT_DO_NOT_WAIT, DXGI_PRESENT_PARAMETERS, IDXGISwapChain3,
};
use windows::core::Interface;

use crate::host::{Host, HostList, transition};
use crate::object::This;

mod vi_present;

/// The most frames generated to one of the title's (a 4x rate).
const MOST_GENERATED: u32 = 3;
const LEMON_MOST: u32 = 5;

/// The state our input copies are in between the lists that use them.
const INPUT_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

/// The state our pictures (the kept frame and the generated ones) are in
/// between the lists that use them: the two they are shown from, a copy
/// where a picture has the window's size and nothing lies over it, a draw
/// where not.
const PICTURE_REST: D3D12_RESOURCE_STATES =
    D3D12_RESOURCE_STATES(D3D12_RESOURCE_STATE_COPY_SOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0);

/// The state our copies of the planes over the picture are in between the
/// lists that use them: the one they are drawn from.
const OVER_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;

/// Evaluations that fail in a row before a generator is given up for the
/// run.
const FAILURES_TO_GIVE_UP: u32 = 8;

/// The frames FSR generates to one of the title's: the one between two of
/// them (`frame-interpolation.md`).
const FSR_MOST: u32 = 1;

/// What generates the frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generator {
    /// NVIDIA's, through Streamline ([`crate::streamline`]), which also
    /// shows the frames.
    Dlss,
    /// AMD's, through its FidelityFX runtime ([`crate::fsrfg`]).
    Fsr,
    /// The shadPS4 Lemon motion search and interpolation port.
    Lemon,
}

impl Generator {
    const ALL: [Generator; 3] = [Generator::Dlss, Generator::Fsr, Generator::Lemon];

    fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Generator::Dlss => "DLSS",
            Generator::Fsr => "FSR",
            Generator::Lemon => "Lemon FG",
        }
    }
}

/// The count last given to [`ask`].
static ASKED: AtomicU32 = AtomicU32::new(0);

/// The generator last given to [`ask_generator`]: 1 DLSS, 2 FSR, 3 Lemon, 4 XeSS, 0 the
/// default.
static ASKED_GENERATOR: AtomicU32 = AtomicU32::new(0);

/// [`prepare`]'s findings by generator: the most frames it generates to one
/// of the title's, or why it is not there.
static OFFERED: [OnceLock<Result<u32, String>>; 3] = [const { OnceLock::new() }; 3];
static LEMON_CONFIG_READY: AtomicBool = AtomicBool::new(false);

/// The versions of FSR frame generation AMD's runtime offers on the card,
/// newest first; and the one it runs for the last context made.
static FSR_VERSIONS: OnceLock<Vec<String>> = OnceLock::new();
static FSR_RUNS: Mutex<Option<String>> = Mutex::new(None);

/// Why a generator was given up for the run, once it was.
static GAVE_UP: [OnceLock<String>; 3] = [const { OnceLock::new() }; 3];

/// Frame generation does without [`prepare`] only where the layer does not
/// answer the title's upscaler.
const NO_UPSCALER: &str =
    "the layer does not answer the title's upscaler, and the frame's depth and motion vectors come from its dispatch";

const NO_CAMERA_HOOK: &str = "no hook for this build (the title's viewport records): no camera";

/// `generator` can generate in this run.
fn can(generator: Generator) -> bool {
    GAVE_UP[generator.index()].get().is_none() && matches!(OFFERED[generator.index()].get(), Some(Ok(_)))
}

/// The most frames `generator` can generate to one of the title's, or why
/// it cannot in this run.
fn offered_by(generator: Generator) -> Result<u32, String> {
    if let Some(why) = GAVE_UP[generator.index()].get() {
        return Err(format!("given up for the rest of the run: {why}"));
    }
    OFFERED[generator.index()]
        .get()
        .cloned()
        .unwrap_or_else(|| Err(if generator == Generator::Lemon {
            "Lemon FG pipelines are being prepared".to_owned()
        } else {
            NO_UPSCALER.to_owned()
        }))
        .map(|most| most_now(generator, most))
}

/// The most frames DLSS generates to one of the title's, the highest
/// Streamline has said with its frame generation on (0: not said yet).
/// [`prepare`] asks before the swap chain is made, when Streamline may not
/// know. Only ever raised ([`raise_most`]), while an explicit driver step-down
/// cap (`streamline::stepped_down_max`) acts as a hard ceiling.
static DLSS_MOST: AtomicU32 = AtomicU32::new(0);

/// Takes `most`, a count Streamline just said, into `known` only where it
/// is more: a transient 1 (or 0) on resume or on a first poll never lowers
/// a 4x it said before.
fn raise_most(known: &AtomicU32, most: u32) {
    known.fetch_max(most, Relaxed);
}

/// `offered`, what [`prepare`] found for `generator`, or for DLSS what
/// Streamline has said since (capped only if Streamline explicitly stepped down).
fn most_now(generator: Generator, offered: u32) -> u32 {
    let base = most_for(generator, offered, DLSS_MOST.load(Relaxed));
    match (generator, crate::streamline::stepped_down_max()) {
        (Generator::Dlss, Some(cap)) => base.min(cap),
        _ => base,
    }
}

/// For DLSS the more of `offered` and `said` (what Streamline has said,
/// 0 not yet), held to [`MOST_GENERATED`]: a later lower report never takes
/// back an offered multiplier. For FSR `offered`.
fn most_for(generator: Generator, offered: u32, said: u32) -> u32 {
    match generator {
        Generator::Dlss => offered.max(said).min(MOST_GENERATED),
        Generator::Fsr | Generator::Lemon => offered,
    }
}

/// The generator [`ask_generator`] named; unless it named one, DLSS where it
/// can generate, else FSR where it can.
fn chosen() -> Generator {
    match ASKED_GENERATOR.load(Relaxed) {
        1 => Generator::Dlss,
        2 => Generator::Fsr,
        3 => Generator::Lemon,
        _ if !can(Generator::Dlss) && can(Generator::Fsr) => Generator::Fsr,
        _ => Generator::Dlss,
    }
}

/// The generator that generates when frames are asked for, and the most
/// frames it can generate to one of the title's (DLSS 1 to 3, FSR 1); or
/// why there is no frame generation in this run (no upscaler of the
/// layer's, no camera hook, no Streamline, no AMD runtime, given up after
/// failures, ...).
pub fn offered() -> Result<(Generator, u32), String> {
    let generator = chosen();
    offered_by(generator).map(|most| (generator, most)).map_err(|why| {
        if ASKED_GENERATOR.load(Relaxed) == 0 {
            let fsr = offered_by(Generator::Fsr).err().unwrap_or_default();
            format!("DLSS: {why}; FSR: {fsr}")
        } else {
            format!("{}: {why}", generator.name())
        }
    })
}

/// Asks for `count` frames generated to each of the title's (0: off), from
/// any thread at any time; taken at the title's next present. What will be
/// generated: `count` within what [`offered`] says, 0 where it offers none.
pub fn ask(count: u32) -> u32 {
    ASKED.store(count.min(LEMON_MOST), Relaxed);
    wanted().1
}

/// Asks for a generator (1 DLSS, 2 FSR, 3 Lemon, 4 XeSS; `None`: the default, DLSS where it
/// can generate, else FSR), from any thread at any time; taken at the
/// title's next present.
pub fn ask_generator(which: Option<u32>) {
    ASKED_GENERATOR.store(
        match which {
            Some(n @ (1..=4)) => n,
            _ => 0,
        },
        Relaxed,
    );
    // An F1 change during a run must not compile on the presenting thread.
    if which == Some(3)
        && LEMON_CONFIG_READY.load(std::sync::atomic::Ordering::Acquire)
        && OFFERED[Generator::Lemon.index()].get().is_none()
    {
        static WORKER: Once = Once::new();
        WORKER.call_once(|| {
            if let Err(error) = std::thread::Builder::new().name("vi-lemon-prepare".into()).spawn(prepare_lemon) {
                let _ = OFFERED[Generator::Lemon.index()].set(Err(format!("no Lemon preparation thread ({error})")));
            }
        });
    }
}

pub fn lemon_selected() -> bool {
    chosen() == Generator::Lemon
}

/// Whether F2 can enable the currently selected method. A Lemon request can
/// wait for its background preparation on the next real presentation.
pub fn can_enable_now() -> bool {
    if xess_requires_restart() {
        return false;
    }
    let generator = chosen();
    if generator == Generator::Lemon {
        !crate::hdr::hdr_active() && (OFFERED[generator.index()].get().is_none() || can(generator))
    } else {
        crate::dlss::on() && can(generator)
    }
}

/// XeSS frame generation sets up its swap chain and multiplier at startup.
pub fn xess_requires_restart() -> bool {
    crate::xefg::presents() || ASKED_GENERATOR.load(Relaxed) == 4
}

/// The configured backend's valid multiplier to restore from F2.
pub fn resume_count(previous: u32) -> u32 {
    let generator = chosen();
    let max = match generator {
        Generator::Dlss => MOST_GENERATED,
        Generator::Fsr => FSR_MOST,
        Generator::Lemon => LEMON_MOST,
    };
    usable_count(generator, previous.max(1), max)
}

fn prepare_lemon() {
    let offered = OFFERED[Generator::Lemon.index()].get_or_init(|| crate::lemon_fg::prepare().map(|()| LEMON_MOST));
    match offered {
        Ok(_) => tracing::info!("Lemon FG 2x/3x/4x/6x ready"),
        Err(why) => tracing::warn!(%why, "Lemon FG unavailable"),
    }
}

/// Prepare an explicitly selected Lemon backend before any title thread runs.
/// This is separate from the upscaler hooks, including when upscaling is off.
pub fn prepare_selected_lemon() {
    if chosen() == Generator::Lemon {
        prepare_lemon();
    }
    LEMON_CONFIG_READY.store(true, std::sync::atomic::Ordering::Release);
}

/// Multiplier (`2..=4`) requested via `settings.ini` when `frame_generator = xess`
/// (`4`) and `frame_generation` is non-zero (`1..=3` generated frames), else `0`.
pub(crate) fn asked_xess_multiplier() -> u32 {
    if ASKED_GENERATOR.load(Relaxed) != 4 {
        return 0;
    }
    let generated = ASKED.load(Relaxed);
    if (1..=3).contains(&generated) { generated + 1 } else { 0 }
}

/// For the settings menu: how frame generation stands against what was
/// asked for, and which generator generates; empty while none is asked for.
pub fn status() -> String {
    if crate::xefg::presents() {
        let cap_note = match crate::xefg::capped() {
            Some((req, cap)) => format!(" ({req}x requested; Intel caps XeSS FG at {cap}x on non-Intel GPUs — 3x/4x require Intel Arc)"),
            None => String::new(),
        };
        return match crate::xefg::status() {
            Some((version, shown)) => {
                format!("Intel XeSS {version} {shown}x generates (chosen at startup){cap_note}; these entries count in a run without it.")
            }
            None => format!("Intel XeSS frame generation is on (chosen at startup){cap_note}, waiting for the upscaler's frames; these entries count in a run without it."),
        };
    }
    let asked = asked();
    if asked == 0 {
        return String::new();
    }
    if ASKED_GENERATOR.load(Relaxed) == 4 {
        return "XeSS frame generation is selected for startup and requires a compatible runtime.".to_owned();
    }
    let (generator, most) = match offered() {
        Ok(found) => found,
        Err(why) => return format!("Not there: {why}."),
    };
    // The layer's upscaler, whose dispatch gives the inputs: as the title
    // was last told, without fixing what it is told first.
    if generator == Generator::Lemon && crate::hdr::hdr_active() {
        return "Lemon FG requires SDR output.".to_owned();
    }
    if generator != Generator::Lemon && !crate::dlss::on() {
        return "Needs the layer's upscaler (DLSS or FSR) on.".to_owned();
    }
    let count = usable_count(generator, asked, most);
    let mut said = if (running(), generated_each()) != (Some(generator), count) {
        format!("{}: taken at the title's next present.", generator.name())
    } else {
        match generator {
            Generator::Dlss => format!("DLSS generates {count} to each frame ({}x); Streamline shows and paces them.", count + 1),
            Generator::Fsr => format!("FSR generates {count} to each frame ({}x), by {}.", count + 1, fsr_version()),
            Generator::Lemon => format!("Lemon FG {}x is active in SDR.", count + 1),
        }
    };
    if generator == Generator::Lemon && asked == 4 {
        said.push_str(" Available multipliers are 2x, 3x, 4x and 6x.");
    } else if asked > most {
        said.push_str(&format!(" Its most is {}x.", most + 1));
    }
    said
}

/// The version of FSR frame generation that runs: the one AMD's runtime
/// named for the last context made, else the newest it offers, which it
/// makes unless told otherwise.
fn fsr_version() -> String {
    held(&FSR_RUNS).clone().unwrap_or_else(|| {
        FSR_VERSIONS.get().and_then(|v| v.first()).map_or_else(|| "?".to_owned(), |v| format!("{v} (offered)"))
    })
}

/// What was asked for.
pub fn asked() -> u32 {
    ASKED.load(Relaxed)
}

fn usable_count(generator: Generator, requested: u32, offered: u32) -> u32 {
    let count = requested.min(offered);
    // The fork exposes 2x, 3x, 4x and 6x. A 5x request from an external
    // caller falls back to the nearest supported lower rate.
    if generator == Generator::Lemon && count == 4 { 3 } else { count }
}

/// The generator asked for, and the count asked for within what it offers.
fn wanted() -> (Generator, u32) {
    let generator = chosen();
    if ASKED_GENERATOR.load(Relaxed) == 4 {
        return (generator, 0);
    }
    match OFFERED[generator.index()].get() {
        Some(Ok(most)) if can(generator) => (generator, usable_count(generator, asked(), most_now(generator, *most))),
        _ => (generator, 0),
    }
}

/// Whether DLSS Frame Generation through Streamline is currently requested.
pub(crate) fn dlss_wanted() -> bool {
    !crate::xefg::on() && {
        let (generator, count) = wanted();
        generator == Generator::Dlss && count != 0
    }
}

/// The frames generated to each of the title's as of its last present (0:
/// off), and the generator (its index and one; 0: off); changed only by
/// [`switch`], under the lock of [`PRESENTING`], which holds a presenting
/// side exactly while they are not 0.
static GENERATED_EACH: AtomicU32 = AtomicU32::new(0);
static RUNNING: AtomicU32 = AtomicU32::new(0);

/// The frames generated to each of the title's now (0: off).
pub fn generated_each() -> u32 {
    GENERATED_EACH.load(Relaxed)
}

/// The generator that generates now.
pub fn running() -> Option<Generator> {
    Generator::ALL.into_iter().find(|g| g.index() as u32 + 1 == RUNNING.load(Relaxed))
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The title's camera for the frame it is drawing: its camera matrix (rows
/// right, up, back and position in the world; a point of the camera's
/// space times the matrix is the point in the world) and its projection's
/// near and far distance, vertical field of view in degrees and aspect.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub matrix: [[f32; 4]; 4],
    pub near: f32,
    pub far: f32,
    pub fov_degrees: f32,
    pub aspect: f32,
}

static CAMERA_SOURCE: OnceLock<fn() -> Option<Camera>> = OnceLock::new();

/// Sets what reads the title's camera on the thread that records its
/// upscaler dispatch. Without one no frame is generated.
pub fn set_camera_source(source: fn() -> Option<Camera>) {
    let _ = CAMERA_SOURCE.set(source);
}

/// Asks each generator whether it is there, and keeps the answers for
/// [`offered`]: Streamline, set up when the host device was made, and AMD's
/// runtime, once [`crate::ffx::prepare`] loaded it. The lines to print:
/// each generator's answer, and what frame generation starts with.
pub fn prepare() -> Vec<String> {
    let mut lines = Vec::new();
    for generator in [Generator::Dlss, Generator::Fsr] {
        let found = OFFERED[generator.index()]
            .get_or_init(|| match generator {
                Generator::Dlss => available_dlss(),
                Generator::Fsr => available_fsr(),
                Generator::Lemon => unreachable!("prepared independently"),
            })
            .clone();
        let name = generator.name();
        lines.push(match found {
            Ok(most) => format!(
                "frame generation by {name} available: at most {most} generated to each frame of the title ({}x){}",
                most + 1,
                match generator {
                    Generator::Dlss | Generator::Lemon => String::new(),
                    Generator::Fsr => format!("; versions {}", FSR_VERSIONS.get().map_or(String::new(), |v| v.join(", "))),
                }
            ),
            Err(why) => format!("frame generation by {name} not there: {why}"),
        });
    }
    let ((generator, start), asked) = (wanted(), asked());
    let name = generator.name();
    lines.push(format!(
        "frame generation {}; changed in the layer's menu, made at the first present it is on for",
        match start {
            0 => "off at the start".to_owned(),
            n if n < asked => format!("by {name} at the start, {n} generated to each frame ({}x; asked {}x)", n + 1, asked + 1),
            n => format!("by {name} at the start, {n} generated to each frame ({}x)", n + 1),
        },
    ));
    lines
}

/// The most frames DLSS generates to one of the title's, or why it is not
/// there: Streamline with its frame generation, which it loads only on a
/// card and driver that support it.
fn available_dlss() -> Result<u32, String> {
    if !crate::streamline::active() {
        return Err(crate::streamline::status().unwrap_or_else(|| "Streamline is not set up".to_owned()));
    }
    if CAMERA_SOURCE.get().is_none() {
        return Err(NO_CAMERA_HOOK.to_owned());
    }
    // The MFG Unlocker generates up to 4x whatever Streamline reports (#198).
    if crate::streamline::mfg_unlocker_loaded() {
        return Ok(MOST_GENERATED);
    }
    // One until Streamline says more ([`DLSS_MOST`]).
    Ok(crate::streamline::dlssg_state().map_or(1, |(_, _, most)| most.clamp(1, MOST_GENERATED)))
}

/// The most frames FSR generates to one of the title's, or why it is not
/// there: AMD's runtime, and a version of its frame generation for the card.
fn available_fsr() -> Result<u32, String> {
    crate::ffx::prepare().map_err(|why| format!("AMD's FidelityFX runtime is not there: {why}"))?;
    let versions: Vec<String> = crate::ffx::versions(crate::ffx::CREATE_FRAMEGENERATION).into_iter().map(|(_, name)| name).collect();
    if versions.is_empty() {
        return Err("AMD's FidelityFX runtime offers no frame generation on this card".to_owned());
    }
    let _ = FSR_VERSIONS.set(versions);
    if CAMERA_SOURCE.get().is_some() {
        return Ok(FSR_MOST);
    }
    if local_fsr_available() {
        return Ok(FSR_MOST);
    }
    Err(NO_CAMERA_HOOK.to_owned())
}

fn native_fsr_available() -> bool {
    CAMERA_SOURCE.get().is_some() && FSR_VERSIONS.get().is_some()
}

fn local_fsr_available() -> bool {
    FSR_VERSIONS.get().and_then(|versions| versions.first()).is_some_and(|version| version == "3.1.6")
        && crate::vi_fg::prepare().is_ok()
}

/// What the layer's answer to the title's upscaler dispatch (DLSS's or
/// FSR's) knows of the frame.
pub(crate) struct Dispatched {
    /// The title's depth and motion vector textures.
    pub depth: This,
    pub vectors: This,
    pub render: [u32; 2],
    pub upscale: [u32; 2],
    pub vectors_scale: [f32; 2],
    /// As passed to the upscaler, in render pixels.
    pub jitter: [f32; 2],
    pub reset: bool,
    /// The two plane distances of the description (the title swaps them
    /// when its depth is inverted) and its vertical field of view, radians.
    pub planes: [f32; 2],
    pub fov: f32,
    pub depth_inverted: bool,
    pub vectors_jittered: bool,
    pub vectors_at_output: bool,
}

/// Our copies of a frame's depth and motion vectors. Whoever names them in
/// a list holds a share until the list has run.
struct InputCopies {
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
    made_for: [D3D12_RESOURCE_DESC; 2],
}

/// A frame's inputs, from its dispatch to its present.
struct Inputs {
    copies: Arc<InputCopies>,
    render: [u32; 2],
    /// The part of the motion vector texture the frame uses.
    vectors_size: [u32; 2],
    vectors_scale: [f32; 2],
    jitter: [f32; 2],
    reset: bool,
    planes: [f32; 2],
    fov: f32,
    depth_inverted: bool,
    vectors_jittered: bool,
    vectors_at_output: bool,
    camera: Option<Camera>,
}

/// A slot with no references outside the pool is safe to write again.
/// Sized with headroom for record-ahead lists, submitted inputs, and pacer/SL holds.
const COPY_SLOTS: usize = 12;
static COPIES: Mutex<Vec<Arc<InputCopies>>> = Mutex::new(Vec::new());

#[derive(Debug, PartialEq, Eq)]
enum CopySlot {
    Reuse(usize),
    Replace(usize),
    New,
}

fn copy_slot<T>(pool: &[Arc<T>], fits: impl Fn(&T) -> bool) -> Option<CopySlot> {
    let mut idle = None;
    for (index, copies) in pool.iter().enumerate() {
        if Arc::strong_count(copies) == 1 {
            if fits(copies) {
                return Some(CopySlot::Reuse(index));
            }
            idle = Some(index);
        }
    }
    idle.map(CopySlot::Replace).or_else(|| (pool.len() < COPY_SLOTS).then_some(CopySlot::New))
}

/// Inputs by title list until submission. A missing input marks a broken
/// pair, either a failed copy or an explicit reset for local interpolation.
static PENDING: Mutex<Vec<(usize, Option<Inputs>)>> = Mutex::new(Vec::new());
static PENDING_ANY: AtomicBool = AtomicBool::new(false);

/// The inputs of the dispatch last submitted, until a present takes them.
struct Submitted<T> {
    input: Option<T>,
    interrupted: bool,
}

impl<T> Submitted<T> {
    fn discard(&mut self) {
        self.input = None;
    }

    fn skip(&mut self) {
        self.discard();
        self.interrupted = true;
    }

    /// The first complete frame seeds a new pair, even after several misses.
    fn resume(&mut self) -> bool {
        std::mem::take(&mut self.interrupted)
    }

    fn take(&mut self) -> Option<T> {
        self.input.take()
    }

    fn take_tagged(&mut self) -> Option<(T, bool)> {
        let input = self.take()?;
        Some((input, self.resume()))
    }
}

static SUBMITTED: Mutex<Submitted<Inputs>> = Mutex::new(Submitted { input: None, interrupted: false });

/// Called in submission order on the title's presenting thread. Leave lists
/// recorded ahead in PENDING and the prior complete batch with its pacer.
/// Do not wait on PRESENTING here: its owner may be inside DXGI Present.
pub(crate) fn skip_incomplete_present() {
    held(&SUBMITTED).skip();
}

// Since the last report.
/// By generator ([`Generator::index`]).
static GENERATED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static PRESENTED: AtomicU64 = AtomicU64::new(0);
static TITLE_FRAMES: AtomicU64 = AtomicU64::new(0);
/// By generator.
static FAILED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static NO_INPUTS: AtomicU64 = AtomicU64::new(0);
static NO_CAMERA: AtomicU64 = AtomicU64::new(0);
static STEPPED_ASIDE: AtomicU64 = AtomicU64::new(0);
static RESETS: AtomicU64 = AtomicU64::new(0);
static LATE: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
static COPIED: AtomicU64 = AtomicU64::new(0);
static UNSUBMITTED: AtomicU64 = AtomicU64::new(0);
/// Since the start; by generator.
static FEATURES: AtomicU64 = AtomicU64::new(0);
static COPIES_MADE: AtomicU64 = AtomicU64::new(0);

fn describe(texture: &ID3D12Resource) -> (D3D12_RESOURCE_DESC, (u64, u32, i32)) {
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    (desc, (desc.Width, desc.Height, desc.Format.0))
}

/// A texture of ours like `desc`, in `state`.
pub(crate) fn texture(desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let host = crate::host::host()?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a texture.
    match unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) } {
        Ok(()) => made.inspect(|t| crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, t)),
        Err(e) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    error = %e,
                    width = desc.Width,
                    height = desc.Height,
                    format = desc.Format.0,
                    "frame generation: a texture of ours could not be made (said once)"
                );
            }
            None
        }
    }
}

/// Reuses idle copies of the same shape, or makes a pair in a free slot.
/// If all six are held by lists or presents, this frame skips generation.
fn input_copies(depth: &ID3D12Resource, vectors: &ID3D12Resource) -> Option<Arc<InputCopies>> {
    let (depth_desc, depth_key) = describe(depth);
    let (vectors_desc, vectors_key) = describe(vectors);
    // As the title's, less what only its own use needs: a copy is written
    // by copies and read by the feature.
    let like = |mut desc: D3D12_RESOURCE_DESC| {
        desc.Alignment = 0;
        desc.Flags &= D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        desc
    };
    let made_for = [like(depth_desc), like(vectors_desc)];
    let mut pool = held(&COPIES);
    let replace = match copy_slot(&pool, |copies| copies.made_for == made_for)? {
        CopySlot::Reuse(index) => return Some(pool[index].clone()),
        CopySlot::Replace(index) => Some(index),
        CopySlot::New => None,
    };
    let made = Arc::new(InputCopies {
        depth: texture(&made_for[0], INPUT_REST)?,
        vectors: texture(&made_for[1], INPUT_REST)?,
        made_for,
    });
    COPIES_MADE.fetch_add(1, Relaxed);
    tracing::debug!(
        depth = format_args!("{}x{} format {}", depth_key.0, depth_key.1, depth_key.2),
        motion_vectors = format_args!("{}x{} format {}", vectors_key.0, vectors_key.1, vectors_key.2),
        "frame generation: copies of the frame's depth and motion vectors made"
    );
    if let Some(index) = replace {
        pool[index] = made.clone();
    } else {
        pool.push(made.clone());
    }
    Some(made)
}

/// The title's upscaler dispatch was answered on `list`, the host side of
/// `title_list`: the frame's depth and motion vectors are copied where the
/// dispatch stands, and its camera is read.
pub(crate) fn dispatched(list: &HostList, title_list: This, d: &Dispatched) {
    let generator = running();
    let needs_inputs = match generator {
        Some(Generator::Dlss) => true,
        Some(Generator::Fsr) => native_fsr_available(),
        _ => crate::xefg::presents() && !crate::startup::active(),
    };
    if !needs_inputs {
        // Local interpolation uses the composed picture alone. Record a
        // reset on its own list, so recording ahead cannot break an earlier
        // pair. Do not copy depth or motion vectors just to signal a cut.
        if d.reset && matches!(generator, Some(Generator::Lemon | Generator::Fsr)) {
            pending_input(title_list, None);
        }
        return;
    }
    let _zone = larp_tracy::zone!("frame generation: copy the frame's inputs");
    let (Some(depth), Some(vectors)) = (crate::resource::host_resource(d.depth), crate::resource::host_resource(d.vectors)) else {
        pending_input(title_list, None);
        return;
    };
    let Some(copies) = input_copies(depth, vectors) else {
        pending_input(title_list, None);
        return;
    };
    const COPY_SOURCE: u32 = 0x800;
    crate::list::uses(list, d.depth, COPY_SOURCE);
    crate::list::uses(list, d.vectors, COPY_SOURCE);
    // SAFETY: an open host list; the title's two textures in the layouts
    // it hands them to its upscaler in, which shaders read and so a copy
    // may (`crate::barriers`); our two, which every list leaves in their
    // state of rest.
    unsafe {
        list.list.ResourceBarrier(&[
            transition(&copies.depth, INPUT_REST, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(&copies.vectors, INPUT_REST, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
        list.list.CopyResource(&copies.depth, depth);
        list.list.CopyResource(&copies.vectors, vectors);
        list.list.ResourceBarrier(&[
            transition(&copies.depth, D3D12_RESOURCE_STATE_COPY_DEST, INPUT_REST),
            transition(&copies.vectors, D3D12_RESOURCE_STATE_COPY_DEST, INPUT_REST),
        ]);
    }
    list.hold(Box::new(copies.clone()));
    COPIED.fetch_add(1, Relaxed);
    let inputs = Inputs {
        copies,
        render: d.render,
        vectors_size: if d.vectors_at_output { d.upscale } else { d.render },
        vectors_scale: d.vectors_scale,
        jitter: d.jitter,
        reset: d.reset,
        planes: d.planes,
        fov: d.fov,
        depth_inverted: d.depth_inverted,
        vectors_jittered: d.vectors_jittered,
        vectors_at_output: d.vectors_at_output,
        camera: CAMERA_SOURCE.get().and_then(|read| read()),
    };
    pending_input(title_list, Some(inputs));
}

fn pending_input(title_list: This, inputs: Option<Inputs>) {
    // (The list the submission will name: with calls written down, not the
    // title's, `crate::list::thin`.)
    let key = crate::list::submitted_as(title_list) as usize;
    let mut pending = held(&PENDING);
    // A list recorded again without having been submitted, and lists the
    // title threw away.
    pending.retain(|(k, _)| *k != key);
    if pending.len() >= 8 {
        pending.remove(0);
        UNSUBMITTED.fetch_add(1, Relaxed);
    }
    pending.push((key, inputs));
    PENDING_ANY.store(true, Relaxed);
}

/// The title submits `lists`, in this order, on the thread that presents:
/// on the card's queue now, or held by their queue and run by the next
/// present at the latest (`crate::queue::release_held`).
pub(crate) fn submitted(lists: &[This]) {
    if !PENDING_ANY.load(Relaxed) {
        return;
    }
    let mut pending = held(&PENDING);
    for &list in lists {
        if let Some(i) = pending.iter().position(|(k, _)| *k == list as usize) {
            let (_, inputs) = pending.remove(i);
            held(&SUBMITTED).accept(inputs);
        }
    }
    PENDING_ANY.store(!pending.is_empty(), Relaxed);
}

impl Submitted<Inputs> {
    fn accept(&mut self, inputs: Option<Inputs>) {
        let Some(mut inputs) = inputs else {
            // Resume consumes this once at the next complete presentation.
            self.skip();
            return;
        };
        // A dispatch no present took: its reset still counts.
        inputs.reset |= self.input.as_ref().is_some_and(|earlier| earlier.reset);
        self.input = Some(inputs);
    }
}

/// What XeSS frame generation ([`crate::xefg`]) takes of the frame the title presents next.
pub(crate) struct XefgInputs {
    // Keep the copy pool's slot occupied until the host tag list finishes.
    _copies: Arc<InputCopies>,
    pub(crate) depth: ID3D12Resource,
    pub(crate) vectors: ID3D12Resource,
    pub(crate) vectors_size: [u32; 2],
    pub(crate) vectors_scale: [f32; 2],
    pub(crate) jitter: [f32; 2],
    pub(crate) reset: bool,
    pub(crate) depth_inverted: bool,
    pub(crate) vectors_jittered: bool,
    pub(crate) vectors_at_output: bool,
    pub(crate) camera: Option<([[f32; 4]; 4], [[f32; 4]; 4])>,
}

/// The inputs of the last frame submitted, taken. Our copies rest in [`INPUT_REST`] between lists.
pub(crate) fn take_for_xefg() -> Option<XefgInputs> {
    let (i, interrupted) = held(&SUBMITTED).take_tagged()?;
    let camera = i
        .camera
        .as_ref()
        .and_then(|c| View::of(c, &i))
        .map(|v| (single(&v.from_world), single(&v.to_clip)));
    Some(XefgInputs {
        depth: i.copies.depth.clone(),
        vectors: i.copies.vectors.clone(),
        _copies: i.copies,
        vectors_size: i.vectors_size,
        vectors_scale: i.vectors_scale,
        jitter: i.jitter,
        reset: i.reset || interrupted,
        depth_inverted: i.depth_inverted,
        vectors_jittered: i.vectors_jittered,
        vectors_at_output: i.vectors_at_output,
        camera,
    })
}

/// The state our input copies rest in between lists.
pub(crate) const XEFG_INPUT_STATE: D3D12_RESOURCE_STATES = INPUT_REST;

type M4 = [[f64; 4]; 4];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn single(m: &M4) -> [[f32; 4]; 4] {
    m.map(|row| row.map(|v| v as f32))
}

/// A camera as the feature wants it. Vectors are rows and a matrix stands
/// to their right, as in the title: translation in the fourth row.
#[derive(Clone, Copy)]
struct View {
    /// Camera space to the world, and back.
    to_world: M4,
    from_world: M4,
    /// Camera space to clip space without jitter, and back.
    to_clip: M4,
    from_clip: M4,
    near: f32,
    far: f32,
    /// Radians.
    fov: f32,
    aspect: f32,
}

impl View {
    /// From the title's camera, if it is one: finite, its axes of length
    /// one and at right angles, and its projection the one the dispatch
    /// names.
    fn of(camera: &Camera, inputs: &Inputs) -> Option<View> {
        let m = camera.matrix;
        let axis = |i: usize| [f64::from(m[i][0]), f64::from(m[i][1]), f64::from(m[i][2])];
        let (right, up, back, at) = (axis(0), axis(1), axis(2), axis(3));
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let all = [right, up, back, at];
        if !all.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let unit = |a: [f64; 3]| (dot(a, a) - 1.0).abs() < 0.02;
        let square = |a: [f64; 3], b: [f64; 3]| dot(a, b).abs() < 0.02;
        if !(unit(right) && unit(up) && unit(back) && square(right, up) && square(up, back) && square(back, right)) {
            return None;
        }
        // Whichever way round the record has them (the title swaps the
        // dispatch's two when its depth is inverted).
        let (near, far) = (f64::from(camera.near.min(camera.far)), f64::from(camera.near.max(camera.far)));
        let fov = f64::from(camera.fov_degrees).to_radians();
        let aspect = f64::from(camera.aspect);
        if !(near > 0.0 && far > near && far.is_finite() && fov > 0.01 && fov < 3.1 && aspect > 0.1 && aspect < 10.0) {
            return None;
        }
        // The dispatch's planes and field of view come from this record.
        let (least, most) = (f64::from(inputs.planes[0].min(inputs.planes[1])), f64::from(inputs.planes[0].max(inputs.planes[1])));
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-3 * a.abs().max(b.abs());
        if !(close(near, least) && close(far, most) && close(fov, f64::from(inputs.fov))) {
            return None;
        }
        let to_world = [
            [right[0], right[1], right[2], 0.0],
            [up[0], up[1], up[2], 0.0],
            [back[0], back[1], back[2], 0.0],
            [at[0], at[1], at[2], 1.0],
        ];
        // The inverse of a rotation and a translation.
        let from_world = [
            [right[0], up[0], back[0], 0.0],
            [right[1], up[1], back[1], 0.0],
            [right[2], up[2], back[2], 0.0],
            [-dot(at, right), -dot(at, up), -dot(at, back), 1.0],
        ];
        // The camera looks down its negative third axis; depth runs from 0
        // at the near plane to 1 at the far one, or the other way round.
        let (sx, sy) = (1.0 / ((fov / 2.0).tan() * aspect), 1.0 / (fov / 2.0).tan());
        let (a, b) = if inputs.depth_inverted {
            (near / (far - near), near * far / (far - near))
        } else {
            (far / (near - far), near * far / (near - far))
        };
        let to_clip = [[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, a, -1.0], [0.0, 0.0, b, 0.0]];
        let from_clip = [[1.0 / sx, 0.0, 0.0, 0.0], [0.0, 1.0 / sy, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0 / b], [0.0, 0.0, -1.0, a / b]];
        Some(View { to_world, from_world, to_clip, from_clip, near: near as f32, far: far as f32, fov: fov as f32, aspect: aspect as f32 })
    }

    /// This camera's clip space to `other`'s.
    fn clip_to_clip_of(&self, other: &View) -> M4 {
        mul(&mul(&mul(&self.from_clip, &self.to_world), &other.from_world), &other.to_clip)
    }

    /// The camera in the world: its right, up and forward axes and its
    /// position.
    fn axes(&self) -> [[f32; 3]; 4] {
        let row = |i: usize, sign: f64| [0, 1, 2].map(|j| (self.to_world[i][j] * sign) as f32);
        [row(0, 1.0), row(1, 1.0), row(2, -1.0), row(3, 1.0)]
    }
}

/// A list of ours and its allocator, and our fence's value behind its
/// last run.
struct OwnList {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    sent: u64,
}

/// The pictures of ours a frame goes through: the title's own, kept until
/// it is shown, and the generated ones; and our copies of the planes the
/// title lays over its picture, each with the format it is read in.
struct Pictures {
    kept: ID3D12Resource,
    generated: Vec<ID3D12Resource>,
    over: Vec<(ID3D12Resource, DXGI_FORMAT)>,
    made_for: (u32, u32, i32),
    /// Width, height and format of each of the title's planes over it.
    over_for: Vec<(u64, u32, i32)>,
}

type PictureKey = (u32, u32, i32);

#[derive(Clone, Copy, PartialEq, Eq)]
struct NativeFsrKey {
    render: [u32; 2],
    flags: u32,
}

enum LocalContext {
    NativeFsr(NativeFsrKey, crate::fsrfg::Context),
    Fsr(crate::vi_fg::Context),
    Lemon(Mutex<crate::lemon_fg::Context>),
}

/// Local interpolation state and the picture format it belongs to.
struct Feature {
    context: LocalContext,
    generator: Generator,
    made_for: PictureKey,
}

/// One of our pictures to show.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Generated(usize),
    Kept,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShowOutcome {
    Shown,
    Skipped,
    Failed,
}

fn lemon_optional_result(result: windows::core::HRESULT) -> ShowOutcome {
    match result {
        value if value.0 == 0 => ShowOutcome::Shown,
        DXGI_ERROR_WAS_STILL_DRAWING | DXGI_STATUS_OCCLUDED => ShowOutcome::Skipped,
        _ => ShowOutcome::Failed,
    }
}

fn backlog_limit(generated: u32) -> u64 {
    // At most two batches of generation plus their scheduled shows.
    2 * (u64::from(generated) + 2)
}

fn generation_queue_full(sent: u64, finished: u64, generated: u32) -> bool {
    sent.saturating_sub(finished) >= backlog_limit(generated)
}

#[test]
fn generation_admission_preserves_two_batches_and_handles_reaped_work() {
    for generated in 1..=5 {
        let two = 2 * (u64::from(generated) + 2);
        assert!(generation_queue_full(100 + two, 100, generated));
        assert!(!generation_queue_full(100 + two, 101, generated));
        assert!(!generation_queue_full(1, 2, generated));
    }
}

const LEMON_LATE_LIMIT: Duration = Duration::from_millis(8);

fn lemon_interpolation_over_budget(step: Duration, expected: Duration) -> bool {
    step.saturating_sub(expected) > LEMON_LATE_LIMIT
}

fn lemon_optional_slot_expired(due: Instant, next: Option<Instant>, now: Instant) -> bool {
    now.saturating_duration_since(due) > LEMON_LATE_LIMIT
        || next.is_some_and(|next| next <= now)
}

fn cadence_stable(step: Duration, previous: Duration) -> bool {
    step >= previous / 2 && step <= previous * 2
}

fn bounded_pacing_step(step: Duration) -> Duration {
    step.clamp(Duration::from_millis(4), Duration::from_millis(160))
}

/// Keep a single slow title frame out of the next display deadlines.
/// Lemon also uses the result to restart history. FSR still gets the
/// actual frame delta and makes its own reset decision.
fn update_pacing_interval(interval: &mut Duration, rejected: &mut Option<Duration>, step: Duration) -> bool {
    if cadence_stable(step, *interval) {
        *interval = (*interval + bounded_pacing_step(step)) / 2;
        *rejected = None;
        return true;
    }
    let previous = rejected.replace(step);
    // Two consecutive, similar samples can establish a sustained change.
    if let Some(previous) = previous
        && step.max(previous) - step.min(previous) <= step.min(previous) / 4
    {
        *interval = (bounded_pacing_step(previous) + bounded_pacing_step(step)) / 2;
        *rejected = None;
        return true;
    }
    false
}

/// Everything the presenting side has, under one lock: the thread that
/// presents the title's frames and [`pacer`] take turns.
struct Presenting {
    swap_chain: IDXGISwapChain3,
    generator: Generator,
    /// The size and format of the swap chain's buffers.
    window: ([u32; 2], DXGI_FORMAT),
    fence: ID3D12Fence,
    /// The value last signalled behind a list of ours.
    sent: u64,
    lists: Vec<OwnList>,
    pictures: Option<Arc<Pictures>>,
    feature: Option<Arc<Feature>>,
    /// What a feature that could not be made was asked for: not asked again.
    refused: Option<(PictureKey, u32)>,
    native_fsr_refused: Option<PictureKey>,
    native_setup: Option<FsrSetup<crate::fsrfg::Context>>,
    /// Things lists of ours name, each until our fence passes its value.
    retiring: Vec<(u64, Box<dyn std::any::Any + Send>)>,
    /// The pictures still to show of the title's last frame, with their times.
    waiting: VecDeque<(Instant, Shown)>,
    title_present: crate::frame::TitlePresent,
    present_timing: crate::stall::PresentTiming,
    /// The title's last present, and the time between its presents.
    last: Option<Instant>,
    interval: Duration,
    /// The last rejected interval, pending a second similar sample.
    rejected_step: Option<Duration>,
    /// The next evaluation starts anew: the frame before it was not given
    /// to the feature.
    anew: bool,
    /// The time between the title's last two presents.
    step: Duration,
    failures: u32,
    /// Optional scene-cut readback, once its exact submission fence completes.
    vi_fg_signature: Option<(u64, Arc<Feature>)>,
}

// SAFETY: host objects that are free-threaded (a swap chain, a fence, lists
// used by whoever holds the lock) and plain values.
unsafe impl Send for Presenting {}

static PRESENTING: Mutex<Option<Presenting>> = Mutex::new(None);

/// Told when [`Presenting::waiting`] gains a picture.
static WAITING: Condvar = Condvar::new();

impl Presenting {
    fn new(host: &Host, swap_chain: &IDXGISwapChain3, window: ([u32; 2], DXGI_FORMAT)) -> Option<Presenting> {
        // SAFETY: plain object creation.
        let fence = unsafe { host.device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) }.ok()?;
        Some(Presenting {
            swap_chain: swap_chain.clone(),
            generator: Generator::Fsr,
            window,
            fence,
            sent: 0,
            lists: Vec::new(),
            pictures: None,
            feature: None,
            refused: None,
            native_fsr_refused: None,
            native_setup: None,
            retiring: Vec::new(),
            waiting: VecDeque::with_capacity(5),
            title_present: crate::frame::TitlePresent::default(),
            present_timing: crate::stall::PresentTiming::default(),
            last: None,
            interval: Duration::from_micros(33_333),
            rejected_step: None,
            anew: true,
            step: Duration::from_micros(33_333),
            failures: 0,
            vi_fg_signature: None,
        })
    }

    fn reap(&mut self) -> u64 {
        // SAFETY: our fence.
        let finished = unsafe { self.fence.GetCompletedValue() };
        self.retiring.retain(|(value, _)| *value > finished);
        finished
    }

    /// Records with `record` into a list of ours whose last run has
    /// finished (a new one if none has), runs it on the graphics queue and
    /// signals our fence behind it. False if there was no list or it did
    /// not run.
    fn run(&mut self, host: &Host, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> bool {
        let finished = self.reap();
        let index = match self.lists.iter().position(|l| l.sent <= finished) {
            Some(i) => i,
            None => {
                // SAFETY: plain object creation.
                let made = unsafe {
                    (|| -> windows::core::Result<OwnList> {
                        let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
                        let list: ID3D12GraphicsCommandList =
                            host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
                        list.Close()?;
                        Ok(OwnList { allocator, list, sent: 0 })
                    })()
                };
                match made {
                    Ok(list) => {
                        self.lists.push(list);
                        self.lists.len() - 1
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "frame generation: no host list");
                        return false;
                    }
                }
            }
        };
        let own = &mut self.lists[index];
        // SAFETY: the list's last run has finished and `record` records into an open list.
        let recorded = unsafe {
            (|| -> windows::core::Result<()> {
                own.allocator.Reset()?;
                own.list.Reset(&own.allocator, None)?;
                record(&own.list);
                own.list.Close()
            })()
        };
        if let Err(error) = recorded {
            tracing::warn!(%error, "frame generation: a list of ours did not record");
            return false;
        }
        // The queue may have accepted the list before signaling failed.
        // Its resources cannot be reclaimed without a completion fence.
        if let Err(error) = host.run_own(&own.list, &self.fence, self.sent + 1) {
            crate::host::fail(format_args!("frame generation: a submitted list could not be tracked ({error})"));
        }
        self.sent += 1;
        own.sent = self.sent;
        true
    }

    /// Keeps `thing` until the list of ours run last has finished.
    fn retire(&mut self, thing: Box<dyn std::any::Any + Send>) {
        self.retiring.push((self.sent, thing));
    }

    /// Shows one of our pictures: put into the swap chain's buffer on a
    /// list of ours, with the planes over it, then presented.
    fn show(&mut self, host: &Host, shown: Shown) -> ShowOutcome {
        let Some(pictures) = self.pictures.clone() else { return ShowOutcome::Failed };
        let kept = shown == Shown::Kept;
        let optional = self.generator == Generator::Lemon && !kept;
        if optional && self.sent.saturating_sub(self.reap()) >= backlog_limit(pictures.generated.len() as u32) {
            DROPPED.fetch_add(1, Relaxed);
            return ShowOutcome::Skipped;
        }
        let source = match shown {
            Shown::Kept => &pictures.kept,
            Shown::Generated(i) => match pictures.generated.get(i) {
                Some(source) => source,
                None => return ShowOutcome::Failed,
            },
        };
        // SAFETY: our swap chain.
        let back = unsafe {
            let index = self.swap_chain.GetCurrentBackBufferIndex();
            self.swap_chain.GetBuffer::<ID3D12Resource>(index)
        };
        let Ok(back) = back else { return ShowOutcome::Failed };
        let (size, format) = self.window;
        // Copied where it has the window's size, drawn stretched where not.
        let whole = [pictures.made_for.0, pictures.made_for.1] == size && !crate::planes::exposure_active();
        // The layer's panel over the picture, if one shows: its buffer.
        let mut panel = None;
        let ran = self.run(host, |list| {
            let mut state = D3D12_RESOURCE_STATE_PRESENT;
            let to = |state: &mut D3D12_RESOURCE_STATES, next: D3D12_RESOURCE_STATES| {
                if *state != next {
                    // SAFETY: an open list of ours and the swap chain's
                    // current buffer, in the state the list left it in.
                    unsafe { list.ResourceBarrier(&[transition(&back, *state, next)]) };
                    *state = next;
                }
            };
            // SAFETY: an open list of ours, the swap chain's current buffer
            // and textures of ours in their states of rest.
            unsafe {
                if whole {
                    to(&mut state, D3D12_RESOURCE_STATE_COPY_DEST);
                    list.CopyResource(&back, source);
                }
                if !whole || !pictures.over.is_empty() {
                    to(&mut state, D3D12_RESOURCE_STATE_RENDER_TARGET);
                    if !whole {
                        crate::planes::record(host, list, &back, size, format, source, DXGI_FORMAT(pictures.made_for.2), false);
                    }
                    for (plane, viewed) in &pictures.over {
                        crate::planes::record(host, list, &back, size, format, plane, *viewed, true);
                    }
                }
                if crate::overlay::shown() {
                    to(&mut state, D3D12_RESOURCE_STATE_COPY_DEST);
                    panel = crate::overlay::record(host, list, &back, format, size[0], size[1]);
                }
                to(&mut state, D3D12_RESOURCE_STATE_PRESENT);
            }
        });
        if let Some(panel) = panel {
            // Until that list has run (or at once, if it did not).
            self.retire(Box::new(panel));
        }
        if !ran {
            return ShowOutcome::Failed;
        }
        let _zone = larp_tracy::zone!("frame generation: swap chain Present");
        let path = match (self.generator, kept) {
            (Generator::Lemon, true) => "Lemon title",
            (Generator::Lemon, false) => "Lemon generated",
            (_, true) => "FSR title",
            (_, false) => "FSR generated",
        };
        let result = self.present_timing.dxgi(self.title_present.frame, path, kept, || {
            // SAFETY: our swap chain, whose current buffer a list on the queue writes.
            let (sync_interval, flags) = crate::host::present_params();
            unsafe {
                if optional {
                    self.swap_chain.Present1(0, crate::host::present_flags() | DXGI_PRESENT_DO_NOT_WAIT, &DXGI_PRESENT_PARAMETERS::default())
                } else {
                    self.swap_chain.Present(sync_interval, flags)
                }
            }
        });
        if optional {
            match lemon_optional_result(result) {
                ShowOutcome::Skipped => {
                    DROPPED.fetch_add(1, Relaxed);
                    return ShowOutcome::Skipped;
                }
                ShowOutcome::Failed => {
                    if matches!(result, DXGI_ERROR_INVALID_CALL | DXGI_ERROR_UNSUPPORTED) {
                        give_up(Generator::Lemon, format_args!("nonblocking swap-chain presentation was rejected ({result:?})"));
                    } else {
                        crate::host::log_present_result(result);
                    }
                    DROPPED.fetch_add(1, Relaxed);
                    return ShowOutcome::Failed;
                }
                ShowOutcome::Shown => {}
            }
        }
        crate::host::presented(result);
        if result.0 == 0 && kept {
            self.title_present.succeeded();
        }
        if result.is_ok() {
            PRESENTED.fetch_add(1, Relaxed);
        }
        if result.0 == 0 && !kept {
            GENERATED[self.generator.index()].fetch_add(1, Relaxed);
            vi_present::generated_presented();
        }
        if result.0 == 0 || (kept && result.is_ok()) {
            ShowOutcome::Shown
        } else {
            ShowOutcome::Failed
        }
    }

    /// The title's next frame is here: of what still waits, the generated
    /// pictures are let go and the title's own picture is shown now.
    fn catch_up(&mut self, host: &Host) {
        // Preserve the reserved slots across frames, even when the pacer
        // already showed the last real image before the next submission.
        while let Some((due, shown)) = self.waiting.pop_front() {
            match shown {
                Shown::Generated(_) => {
                    DROPPED.fetch_add(1, Relaxed);
                }
                Shown::Kept => {
                    LATE.fetch_add(1, Relaxed);
                    vi_present::real_present_due(due, true);
                    self.show(host, Shown::Kept);
                }
            }
        }
    }

    /// Waits until every list of ours has run (bounded: a removed device
    /// never signals).
    fn wait(&self) {
        let until = Instant::now() + Duration::from_secs(2);
        // SAFETY: our fence.
        while unsafe { self.fence.GetCompletedValue() } < self.sent && Instant::now() < until {
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    /// Our pictures for a frame of this size and format, with `count`
    /// generated ones, and our copies for the planes `over` it.
    fn pictures_for(&mut self, size: [u32; 2], format: DXGI_FORMAT, count: usize, over: &[Over]) -> Option<Arc<Pictures>> {
        let key = (size[0], size[1], format.0);
        if let Some(p) = &self.pictures
            && p.made_for == key
            && p.generated.len() == count
            && p.over_for.len() == over.len()
            && p.over_for.iter().copied().eq(over.iter().map(|plane| describe(&plane.0.texture).1))
        {
            return Some(p.clone());
        }
        let (over_descs, over_for): (Vec<_>, Vec<_>) = over.iter().map(|plane| describe(&plane.0.texture)).unzip();
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size[0]),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let kept = texture(&desc, PICTURE_REST)?;
        let generated = (0..count).map(|_| texture(&desc, PICTURE_REST)).collect::<Option<Vec<_>>>()?;
        // As the title's, less what only its own use needs: a copy is
        // written by copies and read by the draw.
        let over = over_descs
            .into_iter()
            .zip(over)
            .map(|(mut desc, plane)| {
                desc.Alignment = 0;
                desc.Flags = D3D12_RESOURCE_FLAG_NONE;
                Some((texture(&desc, OVER_REST)?, plane.1))
            })
            .collect::<Option<Vec<_>>>()?;
        let made = Arc::new(Pictures { kept, generated, over, made_for: key, over_for });
        if let Some(old) = self.pictures.replace(made.clone()) {
            self.retire(Box::new(old));
        }
        Some(made)
    }
}

// Driver shader compilation inside FidelityFX creation can take seconds.
// The worker owns an unpublished context. No frame, swap chain, texture,
// command list or presentation mutex is passed across the channel.
struct FsrSetup<T> {
    for_frame: (PictureKey, NativeFsrKey),
    ready: std::sync::mpsc::Receiver<Result<T, String>>,
}

impl<T> FsrSetup<T> {
    fn poll(slot: &mut Option<Self>, request: (PictureKey, NativeFsrKey)) -> Option<Result<T, String>> {
        let task = slot.as_ref()?;
        let result = match task.ready.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("FSR setup worker stopped".to_owned()),
        };
        let matches = task.for_frame == request;
        *slot = None;
        matches.then_some(result)
    }
}

fn prepare_native_fsr(
    slot: &mut Option<FsrSetup<crate::fsrfg::Context>>, picture: PictureKey, key: NativeFsrKey,
) -> Option<Result<Feature, String>> {
    let request = (picture, key);
    if slot.is_some() {
        return FsrSetup::poll(slot, request)
            .map(|result| result.map(|ctx| publish_native_fsr(picture, key, ctx)));
    }
    // A rapid disable/re-enable must not start overlapping driver jobs.
    static MAKING: AtomicBool = AtomicBool::new(false);
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            MAKING.store(false, std::sync::atomic::Ordering::Release);
        }
    }
    if MAKING.swap(true, std::sync::atomic::Ordering::Acquire) {
        return None;
    }
    let permit = Permit;
    let (send, ready) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("vi-fsr-setup".into()).spawn(move || {
        let _permit = permit;
        let began = Instant::now();
        let ctx = crate::fsrfg::Context::make([picture.0, picture.1], DXGI_FORMAT(picture.2), key.render, key.flags);
        tracing::info!(ms = began.elapsed().as_millis() as u64, ok = ctx.is_ok(), "VI background FSR setup finished");
        // Disabled, resized or switched in the meantime: this context has
        // never been submitted and its owner can safely drop it.
        let _ = send.send(ctx);
    });
    if let Err(error) = spawned {
        return Some(Err(error.to_string()));
    }
    *slot = Some(FsrSetup { for_frame: request, ready });
    None
}

#[cfg(test)]
#[test]
fn fsr_setup_only_delivers_ready_matching_context_once() {
    let key = NativeFsrKey { render: [1280, 720], flags: 1 };
    let request = ((1920, 1080, 28), key);
    let (tx, ready) = std::sync::mpsc::channel();
    let mut slot = Some(FsrSetup { for_frame: request, ready });
    assert!(FsrSetup::poll(&mut slot, request).is_none());
    assert!(slot.is_some());
    tx.send(Ok(7)).unwrap();
    assert_eq!(FsrSetup::poll(&mut slot, request), Some(Ok(7)));
    assert!(slot.is_none());
    for stale in [((1280, 720, 28), key), (request.0, NativeFsrKey { flags: 2, ..key }),
        (request.0, NativeFsrKey { render: [960, 540], ..key })] {
        let (tx, ready) = std::sync::mpsc::channel();
        slot = Some(FsrSetup { for_frame: stale, ready });
        tx.send(Ok(1)).unwrap();
        assert!(FsrSetup::poll(&mut slot, request).is_none());
        assert!(slot.is_none());
    }
    let (tx, ready) = std::sync::mpsc::channel();
    slot = Some(FsrSetup { for_frame: request, ready });
    drop(tx);
    assert!(matches!(FsrSetup::poll(&mut slot, request), Some(Err(_))));
    assert!(slot.is_none());
}

fn publish_native_fsr(picture: PictureKey, key: NativeFsrKey, context: crate::fsrfg::Context) -> Feature {
    FEATURES.fetch_add(1, Relaxed);
    *held(&FSR_RUNS) = Some(format!("{} (native FidelityFX)", context.provider));
    tracing::info!(
        picture = format_args!("{}x{} format {}", picture.0, picture.1, picture.2),
        render = ?key.render,
        version = %context.provider,
        card_memory_mb = context.memory / (1 << 20),
        "native FSR frame generation context made"
    );
    Feature { context: LocalContext::NativeFsr(key, context), generator: Generator::Fsr, made_for: picture }
}

/// Makes a context for Lemon or the local FSR fallback.
fn make_feature(generator: Generator, picture: PictureKey) -> Option<Feature> {
    if generator == Generator::Lemon {
        return match crate::lemon_fg::Context::make([picture.0, picture.1], DXGI_FORMAT(picture.2)) {
            Ok(context) => Some(Feature { context: LocalContext::Lemon(Mutex::new(context)), generator, made_for: picture }),
            Err(why) => {
                tracing::warn!(%why, "Lemon FG context could not be made; presenting real frames");
                None
            }
        };
    }
    let _zone = larp_tracy::zone!("frame generation: make the feature");
    // (What the context takes of the card is in no pool of the account:
    // the system's figures around its making say it.)
    let memory = |when| {
        if let Some(host) = crate::host::host() {
            host.log_video_memory(when);
        }
    };
    memory("right before the frame generation feature is made");
    let context = crate::vi_fg::Context::make([picture.0, picture.1], DXGI_FORMAT(picture.2));
    memory("right after the frame generation feature is made");
    let context = match context {
        Ok(context) => context,
        Err(why) => {
            tracing::error!(
                picture = format_args!("{}x{} format {}", picture.0, picture.1, picture.2),
                "FSR frame generation: {why}; the title's frames are presented as they are"
            );
            return None;
        }
    };
    FEATURES.fetch_add(1, Relaxed);
    *held(&FSR_RUNS) = Some(context.provider.clone());
    tracing::info!(
        picture = format_args!("{}x{} format {}", picture.0, picture.1, picture.2),
        version = %context.provider,
        card_memory_mb = context.memory / (1 << 20),
        "Vi Fg X2: standalone shadPS4-derived context made"
    );
    Some(Feature { context: LocalContext::Fsr(context), generator, made_for: picture })
}

/// A plane the title lays over its picture (a title texture's host copy)
/// and the format it is read in.
pub(crate) type Over<'a> = (&'a crate::resource::HostTexture, DXGI_FORMAT);

/// `generator` goes off at the title's next present ([`switch`]) and stays
/// off: what failed would fail again.
fn give_up(generator: Generator, why: std::fmt::Arguments) {
    if GAVE_UP[generator.index()].set(why.to_string()).is_ok() {
        let after = if ASKED_GENERATOR.load(Relaxed) == 0 {
            "the other generator takes over where it can"
        } else {
            "the title's frames are presented as they are"
        };
        tracing::error!("{} frame generation is off for the rest of the run: {why}; {after}", generator.name());
    }
}

/// Inputs gathered so far are let go: no present takes them.
fn forget_inputs() {
    {
        let mut pending = held(&PENDING);
        pending.clear();
        PENDING_ANY.store(false, Relaxed);
        held(&SUBMITTED).discard();
    }
    held(&COPIES).retain(|copies| Arc::strong_count(copies) > 1);
}

/// Releases stopped FSR state only after its last submitted list finishes.
fn drop_finished(presenting: &mut Option<Presenting>) {
    if presenting.as_mut().is_some_and(|p| p.reap() >= p.sent) {
        *presenting = None;
    }
}

/// Takes up `wanted`, the generator and count asked for, at this present
/// of the title's where they are not the ones in use (the module's comment
/// says what each change does); the count in use after.
fn switch(
    presenting: &mut Option<Presenting>,
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    window: ([u32; 2], DXGI_FORMAT),
    (generator, wanted): (Generator, u32),
) -> u32 {
    let current = generated_each();
    if wanted == current && (wanted == 0 || running() == Some(generator)) {
        return current;
    }
    if wanted == 0 {
        if let Some(p) = presenting.as_mut() {
            p.native_setup = None;
            // Show the last frame's own picture before the caller presents this one.
            p.catch_up(host);
        }
        drop_finished(presenting);
        forget_inputs();
        GENERATED_EACH.store(0, Relaxed);
        RUNNING.store(0, Relaxed);
        tracing::info!("frame generation: off; the title's frames are presented as they are");
        return 0;
    }
    match presenting {
        Some(p) => {
            if p.generator != generator {
                p.catch_up(host);
                if let Some(old) = p.feature.take() {
                    p.retire(Box::new(old));
                }
                p.refused = None;
                p.native_fsr_refused = None;
                p.native_setup = None;
            }
            p.generator = generator;
            p.anew = true;
            p.rejected_step = None;
            p.vi_fg_signature = None;
            p.failures = 0;
        }
        None => {
            // Of frames before it was on, and maybe of one long before.
            forget_inputs();
            let Some(mut made) = Presenting::new(host, swap_chain, window) else {
                give_up(generator, format_args!("no fence"));
                return 0;
            };
            static PACER: OnceLock<bool> = OnceLock::new();
            if !*PACER.get_or_init(|| std::thread::Builder::new().name("larp-frame-pacer".into()).spawn(pacer).is_ok()) {
                give_up(generator, format_args!("no presentation thread"));
                return 0;
            }
            made.generator = generator;
            *presenting = Some(made);
        }
    }
    GENERATED_EACH.store(wanted, Relaxed);
    RUNNING.store(generator.index() as u32 + 1, Relaxed);
    tracing::info!(
        generated_each = wanted,
        "{} frame generation: on, {wanted} generated to each frame of the title ({}x)",
        generator.name(),
        wanted + 1
    );
    wanted
}

/// The title presents `shown` (a title texture's host copy of `size`)
/// with the planes `over` it, in a window of `window`; `format` is the
/// swap chain's, which fits `shown`. True: its picture is shown by us,
/// after the frames generated before it. False: the caller presents it as
/// it always did (`plain`: it has to, the frame is read back at once), and
/// nothing of ours waits to be shown.
pub(crate) fn present(
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    shown: &crate::resource::HostTexture,
    over: &[Over],
    size: [u32; 2],
    window: [u32; 2],
    format: DXGI_FORMAT,
    plain: bool,
    title_present: crate::frame::TitlePresent,
    timing: crate::stall::PresentTiming,
) -> bool {
    if crate::xefg::presents() {
        // Intel's swap chain generates (`crate::xefg`): one generator at a time.
        return false;
    }
    // Keep pacing anchored to title arrivals. Catching up an overdue kept
    // picture can itself present and must not stretch this estimate.
    let arrived = Instant::now();
    let mut target = wanted();
    if target.0 == Generator::Lemon
        && (crate::hdr::hdr_active() || !crate::lemon_fg::supported_format(format))
    {
        target.1 = 0;
    }
    // DLSS: Streamline generates, presents and paces.
    if target.0 == Generator::Dlss {
        {
            // The layer's own generation (FSR's) goes off first.
            let mut presenting = held(&PRESENTING);
            if let Some(local @ (Generator::Fsr | Generator::Lemon)) = running() {
                switch(&mut presenting, host, swap_chain, (window, format), (local, 0));
            } else {
                drop_finished(&mut presenting);
            }
        }
        return streamline_frame(host, swap_chain, shown, over, size, window, format, plain, target.1);
    }
    if crate::startup::active() {
        return false;
    }
    // FSR, shown by the layer; Streamline's goes off first.
    if SL_EACH.load(Relaxed) != 0 {
        streamline_off();
    } else if crate::streamline::active() && let Some(side) = held(&SL_SIDE).as_mut() {
        side.reap();
    }
    let mut presenting = held(&PRESENTING);
    if target.1 == 0 && generated_each() == 0 {
        drop_finished(&mut presenting);
        return false;
    }
    let _zone = larp_tracy::zone!("frame generation: present");
    let each = switch(&mut presenting, host, swap_chain, (window, format), target);
    if each == 0 {
        return false;
    }
    let Some(p) = presenting.as_mut() else { return false };
    if p.swap_chain != *swap_chain {
        p.swap_chain = swap_chain.clone();
    }
    // What still waits is shown in the window as it was when it was made.
    p.catch_up(host);
    p.title_present = title_present;
    p.present_timing = timing;
    // Even a present with no captured inputs must free finished slots.
    let finished = p.reap();
    p.window = (window, format);
    if held(&SUBMITTED).resume() {
        // The skipped interval isn't a cadence sample. Seed with the fresh
        // scene and its own HUD, without interpolating across the gap.
        p.anew = true;
        p.vi_fg_signature = None;
        p.last = None;
        p.step = p.interval;
        p.rejected_step = None;
    }
    TITLE_FRAMES.fetch_add(1, Relaxed);
    let mut interpolation_late = false;
    if let Some(last) = p.last.replace(arrived) {
        p.step = arrived.duration_since(last);
        let lemon = target.0 == Generator::Lemon;
        interpolation_late = lemon && lemon_interpolation_over_budget(p.step, p.interval);
        let stable = update_pacing_interval(&mut p.interval, &mut p.rejected_step, p.step);
        if lemon && !stable {
            p.anew = true;
        }
    }
    let supported = target.0 == Generator::Lemon || native_fsr_available() || crate::vi_fg::supported_format(format);
    // Allow two batches, each with a generation submission and 'each + 1'
    // shows. Fallback to real color when GPU completion is behind.
    let handled = if plain || !supported || interpolation_late
        // FSR shares this local queue with Lemon. Do not feed stale
        // interpolation work ahead of the next complete title frame.
        || generation_queue_full(p.sent, finished, each)
    {
        if interpolation_late {
            vi_present::late_interpolation_skipped();
        }
        STEPPED_ASIDE.fetch_add(1, Relaxed);
        // The title presents its composed picture directly. The next
        // interpolated pair must start fresh across the missing sample.
        p.anew = true;
        p.vi_fg_signature = None;
        false
    } else {
        vi_present::present(p, host, shown, over, size, format, target.0, each)
    };
    if !handled && target.0 == Generator::Fsr {
        // Plain captures and failed surface creation can bypass FSR's take.
        // Its vectors cannot be used with the next frame's scene.
        held(&SUBMITTED).discard();
    }
    handled
}

/// DLSS, through Streamline: the frames generated to each of the title's
/// as last given to it (0: off); the camera of the last frame given to
/// DLSS-G; our lists (and the HUD-less picture) for the tags, which are not
/// shown by us and start no pacer.
static SL_EACH: AtomicU32 = AtomicU32::new(0);
static SL_EARLIER: Mutex<Option<View>> = Mutex::new(None);
static SL_SIDE: Mutex<Option<Presenting>> = Mutex::new(None);

/// Streamline's frame generation off, its resources kept.
fn streamline_off() {
    crate::streamline::dlssg(false, 1);
    SL_EACH.store(0, Relaxed);
    GENERATED_EACH.store(0, Relaxed);
    RUNNING.store(0, Relaxed);
    if let Some(side) = held(&SL_SIDE).as_mut() {
        side.reap();
    }
    forget_inputs();
    *held(&SL_EARLIER) = None;
    tracing::info!("DLSS frame generation: off; the title's frames are presented as they are");
}

/// The HUD-less picture for Streamline where the title's picture is
/// stretched to the window: a render target of the window's size and
/// format, in [`PICTURE_REST`] between uses, made again when either changes.
fn sl_stretched(side: &mut Presenting, window: [u32; 2], format: DXGI_FORMAT) -> Option<ID3D12Resource> {
    static MADE: Mutex<Option<(ID3D12Resource, [u32; 2], i32)>> = Mutex::new(None);
    let mut made = held(&MADE);
    if let Some((t, w, f)) = made.as_ref()
        && *w == window
        && *f == format.0
    {
        return Some(t.clone());
    }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(window[0]),
        Height: window[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let t = texture(&desc, PICTURE_REST)?;
    // The one made before may still be read by lists in flight.
    if let Some((old, _, _)) = made.replace((t.clone(), window, format.0)) {
        side.retire(Box::new(old));
    }
    Some(t)
}

/// The title presents a frame with DLSS chosen, `count` frames to be
/// generated to each (0: off): its camera and inputs are given to Streamline
/// for the present the caller then makes as it always does (false: the
/// caller presents), which Streamline turns into the generated frames and
/// this one, each shown at its time. A frame without inputs (a menu, the
/// loading screen, one read back at once) has DLSS-G off for its present.
#[allow(clippy::too_many_arguments)]
fn streamline_frame(
    host: &Host,
    swap_chain: &IDXGISwapChain3,
    shown: &crate::resource::HostTexture,
    _over: &[Over],
    size: [u32; 2],
    window: [u32; 2],
    format: DXGI_FORMAT,
    plain: bool,
    count: u32,
) -> bool {
    let _zone = larp_tracy::zone!("frame generation: Streamline's inputs");
    if count != SL_EACH.load(Relaxed) {
        if count == 0 {
            streamline_off();
            return false;
        }
        SL_EACH.store(count, Relaxed);
        GENERATED_EACH.store(count, Relaxed);
        RUNNING.store(Generator::Dlss.index() as u32 + 1, Relaxed);
        tracing::info!(
            generated_each = count,
            "DLSS frame generation: on, {count} generated to each frame of the title ({}x); Streamline presents \
             and paces",
            count + 1
        );
    }
    if count == 0 {
        return false;
    }
    TITLE_FRAMES.fetch_add(1, Relaxed);
    let inputs = held(&SUBMITTED).take_tagged();
    let frame = crate::reflex::presenting_frame();
    let mut earlier = held(&SL_EARLIER);
    let mut side = held(&SL_SIDE);
    if let Some(p) = side.as_mut() {
        p.reap();
    }
    let off = |earlier: &mut Option<View>, counter: &AtomicU64| {
        counter.fetch_add(1, Relaxed);
        *earlier = None;
        crate::streamline::dlssg(false, count);
        false
    };
    if plain || crate::startup::active() {
        return off(&mut earlier, &STEPPED_ASIDE);
    }
    let Some((inputs, interrupted)) = inputs else { return off(&mut earlier, &NO_INPUTS) };
    if interrupted {
        *earlier = None;
    }
    let Some(view) = inputs.camera.as_ref().and_then(|camera| View::of(camera, &inputs)) else {
        return off(&mut earlier, &NO_CAMERA);
    };
    if frame == 0 {
        // No Reflex marker carries this present: its constants would
        // match none.
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!("DLSS frame generation: a present without a Reflex frame; such frames are not generated to (said once)");
        }
        return off(&mut earlier, &FAILED[Generator::Dlss.index()]);
    }
    // Track window focus so Alt-Tabbing never permanently exhausts SL_STUCK_TRIES
    // and regaining focus immediately re-arms Streamline DLSS-G.
    let focused = unsafe {
        swap_chain.GetHwnd().ok().is_none_or(|hwnd| {
            let fg = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            fg.0.is_null() || fg == hwnd
        })
    };
    static WAS_FOCUSED: AtomicBool = AtomicBool::new(true);
    let focus_regained = focused && !WAS_FOCUSED.swap(true, Relaxed);
    if !focused {
        WAS_FOCUSED.store(false, Relaxed);
    }
    if focus_regained {
        *earlier = None;
    }
    let reset = inputs.reset || earlier.is_none();
    let before = earlier.unwrap_or(view);
    let [right, up, forward, position] = view.axes();
    let scale = |v: f32| if v == 0.0 { 1.0 } else { v };
    let mut constants = crate::streamline::Constants::default();
    constants.view_to_clip = single(&view.to_clip);
    constants.clip_to_view = single(&view.from_clip);
    constants.clip_to_prev_clip = single(&view.clip_to_clip_of(&before));
    constants.prev_clip_to_clip = single(&before.clip_to_clip_of(&view));
    constants.jitter = inputs.jitter;
    // Streamline wants the vectors normalised (a screen's width is 1): the
    // upscaler's scale (to pixels of the vectors' texture) over that size,
    // as Darner gives it.
    constants.mvec_scale = [
        scale(inputs.vectors_scale[0]) / inputs.vectors_size[0].max(1) as f32,
        scale(inputs.vectors_scale[1]) / inputs.vectors_size[1].max(1) as f32,
    ];
    constants.position = position;
    constants.up = up;
    constants.right = right;
    constants.forward = forward;
    constants.near = view.near;
    constants.far = view.far;
    constants.fov = view.fov;
    constants.aspect = view.aspect;
    constants.depth_inverted = u8::from(inputs.depth_inverted);
    constants.camera_motion_included = 1;
    constants.motion_vectors_3d = 0;
    constants.reset = u8::from(reset);
    constants.motion_vectors_jittered = u8::from(inputs.vectors_jittered);
    if !crate::streamline::set_constants(frame, &constants) {
        return off(&mut earlier, &FAILED[Generator::Dlss.index()]);
    }
    if side.is_none() {
        *side = Presenting::new(host, swap_chain, (window, format));
    }
    let Some(p) = side.as_mut() else { return off(&mut earlier, &FAILED[Generator::Dlss.index()]) };
    // The HUD-less colour, at the back buffer's size: the title's picture
    // before its interface planes and our panel go over it (a copy where it
    // has the window's size, drawn stretched where not). With it DLSS-G
    // leaves the interface and the panel out of what it moves.
    let hudless: Option<ID3D12Resource> = if size == window {
        p.pictures_for(size, format, 0, &[]).map(|pictures| pictures.kept.clone())
    } else {
        sl_stretched(p, window, format)
    };
    let draw_scene = size != window || crate::planes::exposure_active();
    let mut tagged = false;
    let ran = p.run(host, |list| {
        // SAFETY: an open list of ours; the title's picture read where its
        // layout holds a copy's read or bracketed to where one does; our
        // picture and input copies in their states of rest, left in them.
        unsafe {
            if let Some(kept) = &hudless {
                if draw_scene {
                    let (read, unread) = crate::barriers::bracket(shown, crate::barriers::ACCESS_SHADER_RESOURCE);
                    crate::barriers::record_textures(list, &read);
                    list.ResourceBarrier(&[transition(kept, PICTURE_REST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
                    crate::planes::record(host, list, kept, window, format, &shown.texture, format, false);
                    list.ResourceBarrier(&[transition(kept, D3D12_RESOURCE_STATE_RENDER_TARGET, PICTURE_REST)]);
                    crate::barriers::record_textures(list, &unread);
                } else {
                    let (read, unread) = crate::barriers::bracket(shown, crate::barriers::ACCESS_COPY_SOURCE);
                    crate::barriers::record_textures(list, &read);
                    list.ResourceBarrier(&[transition(kept, PICTURE_REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
                    list.CopyResource(kept, &shown.texture);
                    list.ResourceBarrier(&[transition(kept, D3D12_RESOURCE_STATE_COPY_DEST, PICTURE_REST)]);
                    crate::barriers::record_textures(list, &unread);
                }
            }
        }
        let extent = |w: u32, h: u32| crate::streamline::Extent { top: 0, left: 0, width: w, height: h };
        tagged = crate::streamline::tag(
            frame,
            list,
            crate::streamline::Tag {
                texture: &inputs.copies.depth,
                state: INPUT_REST.0 as u32,
                extent: extent(inputs.render[0], inputs.render[1]),
            },
            crate::streamline::Tag {
                texture: &inputs.copies.vectors,
                state: INPUT_REST.0 as u32,
                extent: extent(inputs.vectors_size[0], inputs.vectors_size[1]),
            },
            hudless.as_ref().map(|kept| crate::streamline::Tag {
                texture: kept,
                state: PICTURE_REST.0 as u32,
                extent: extent(window[0], window[1]),
            }),
        );
    });
    p.retire(Box::new((hudless.clone(), inputs.copies.clone())));
    if !ran || !tagged {
        return off(&mut earlier, &FAILED[Generator::Dlss.index()]);
    }
    // Read the previous present before deciding which single option to set
    // for this one. The next eligible frame can turn generation back on.
    let report = crate::streamline::dlssg_report();
    let mut stalled = matches!(report, crate::streamline::DlssgReport::Failed);
    let mut showing_generated = false;
    if let crate::streamline::DlssgReport::Metrics(status, presented, most) = report {
        crate::overlay::perf::presented_more(u64::from(presented.saturating_sub(1)));
        raise_most(&DLSS_MOST, most);
        stalled = presented == 1;
        showing_generated = presented >= 2;

        static STATUS: AtomicU32 = AtomicU32::new(0);
        if STATUS.swap(status, Relaxed) != status {
            tracing::warn!(status = format_args!("{status:#x}"), "DLSS frame generation: DLSS-G status changed");
        }
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let mut last = held(&LAST);
        if last.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            *last = Some(Instant::now());
            tracing::info!(
                status = format_args!("{status:#x}"),
                presented_each = presented,
                most_generated = most,
                hudless = hudless.is_some(),
                "DLSS frame generation: running"
            );
        }
    }

    static STUCK: AtomicU32 = AtomicU32::new(0);
    static TRIES: AtomicU32 = AtomicU32::new(0);
    static LAST_RETRY: Mutex<Option<Instant>> = Mutex::new(None);
    const STUCK_AFTER: u32 = 90;
    const MAX_TRIES: u32 = 3;
    const COOLDOWN: Duration = Duration::from_secs(15);
    let mut rearm = focus_regained;
    if focus_regained || showing_generated {
        STUCK.store(0, Relaxed);
        TRIES.store(0, Relaxed);
        *held(&LAST_RETRY) = None;
    } else if !focused || earlier.is_none() || !stalled {
        STUCK.store(0, Relaxed);
    } else if TRIES.load(Relaxed) < MAX_TRIES {
        if STUCK.fetch_add(1, Relaxed) + 1 >= STUCK_AFTER {
            STUCK.store(0, Relaxed);
            TRIES.fetch_add(1, Relaxed);
            *held(&LAST_RETRY) = Some(Instant::now());
            rearm = true;
        }
    } else if held(&LAST_RETRY).is_some_and(|t| t.elapsed() >= COOLDOWN) {
        STUCK.store(0, Relaxed);
        TRIES.store(0, Relaxed);
        *held(&LAST_RETRY) = Some(Instant::now());
        rearm = true;
    }

    if rearm {
        *earlier = None;
        match crate::streamline::dlssg_rearm(count) {
            Some(_) => tracing::info!(focus_regained, "DLSS frame generation: switched off for this present to re-enable on the next"),
            None => {
                FAILED[Generator::Dlss.index()].fetch_add(1, Relaxed);
                tracing::warn!("DLSS frame generation: Streamline refused the watchdog's Off request");
            }
        }
        return false;
    }

    let Some(active_count) = crate::streamline::dlssg(true, count) else {
        *earlier = None;
        FAILED[Generator::Dlss.index()].fetch_add(1, Relaxed);
        return false;
    };
    if active_count != count {
        SL_EACH.store(active_count, Relaxed);
        GENERATED_EACH.store(active_count, Relaxed);
    }
    *earlier = Some(view);
    RESETS.fetch_add(u64::from(reset), Relaxed);
    GENERATED[Generator::Dlss.index()].fetch_add(u64::from(active_count), Relaxed);
    false
}

/// The swap chain's buffers are about to be made again: nothing of ours
/// waits to be shown, and no list of ours that names a buffer still runs.
pub(crate) fn before_resize() {
    if crate::streamline::active() && SL_EACH.load(Relaxed) != 0 {
        // Off for the resize (DLSS-G presents on a thread of its own while
        // on); the next frame with inputs turns it on again.
        crate::streamline::resizing();
        *held(&SL_EARLIER) = None;
        if let Some(p) = held(&SL_SIDE).as_ref() {
            p.wait();
        }
    }
    let mut presenting = held(&PRESENTING);
    let Some(p) = presenting.as_mut() else { return };
    DROPPED.fetch_add(p.waiting.len() as u64, Relaxed);
    p.waiting.clear();
    p.anew = true;
    p.rejected_step = None;
    p.native_fsr_refused = None;
    p.native_setup = None;
    p.vi_fg_signature = None;
    p.wait();
}

/// The thread that shows the pictures that wait, each at its time.
fn pacer() {
    crate::host::frame_thread();
    let Some(host) = crate::host::host() else { return };
    let mut presenting = held(&PRESENTING);
    loop {
        let due = presenting.as_ref().and_then(|p| p.waiting.front().map(|(at, _)| *at));
        presenting = match due {
            None => WAITING.wait(presenting).unwrap_or_else(|e| e.into_inner()),
            Some(at) => {
                let now = Instant::now();
                if at > now {
                    WAITING.wait_timeout(presenting, at - now).unwrap_or_else(|e| e.into_inner()).0
                } else {
                    if let Some(p) = presenting.as_mut()
                        && let Some((due, shown)) = p.waiting.pop_front()
                    {
                        let _zone = larp_tracy::zone!("frame generation: show a waiting picture");
                        if shown == Shown::Kept {
                            vi_present::real_present_due(due, false);
                            p.show(host, shown);
                        } else if {
                            let next = p.waiting.front().map(|(next, _)| *next);
                            let now = Instant::now();
                            if p.generator == Generator::Lemon {
                                lemon_optional_slot_expired(due, next, now)
                            } else {
                                next.is_some_and(|next| next <= now)
                            }
                        } {
                            // This interpolated slot expired. Move towards the
                            // real frame without a burst of stale presents.
                            DROPPED.fetch_add(1, Relaxed);
                        } else if p.show(host, shown) == ShowOutcome::Failed {
                            p.anew = true;
                            let dropped = p.waiting.iter().filter(|(_, picture)| *picture != Shown::Kept).count();
                            p.waiting.retain(|(_, picture)| *picture == Shown::Kept);
                            DROPPED.fetch_add(dropped as u64, Relaxed);
                        }
                    }
                    presenting
                }
            }
        };
    }
}

/// The report's line (diagnostics builds): what was counted since the last;
/// none for a stretch it was off all through.
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let seconds = held(&LAST).replace(Instant::now()).map_or(0.0, |last| last.elapsed().as_secs_f64());
    if generated_each() == 0 && TITLE_FRAMES.load(Relaxed) == 0 {
        return;
    }
    let take = |v: &AtomicU64| v.swap(0, Relaxed) as f64;
    let per_second = |v: f64| if seconds > 0.0 { v / seconds } else { 0.0 };
    let [dlss, fsr, lemon] = Generator::ALL.map(|g| g.index());
    let (presented, title) = (take(&PRESENTED), take(&TITLE_FRAMES));
    tracing::debug!(
        "  frame generation {}: per second {:.1} frames generated by DLSS, {:.1} by FSR and {:.1} by Lemon, {:.1} presented by \
         it, {:.1} of the title's frames; per frame of the title {:.2} input copies, {:.2} presented as they are \
         for no submitted dispatch, {:.2} for no camera, {:.2} read back at once, {:.2} failed with DLSS and \
         {:.2} with FSR and {:.2} with Lemon (generation, feature or list), {:.2} resets, {:.2} of its own pictures shown late (the \
         next frame was there), {:.2} generated pictures let go; {} inputs of lists never submitted; since the \
         start {} FSR contexts made, {} input copy pairs",
        match (running(), generated_each()) {
            (Some(generator), n) if n != 0 => format!("{} {}x", generator.name(), n + 1),
            _ => "off".to_owned(),
        },
        per_second(take(&GENERATED[dlss])),
        per_second(take(&GENERATED[fsr])),
        per_second(take(&GENERATED[lemon])),
        per_second(presented),
        per_second(title),
        take(&COPIED) / frames,
        take(&NO_INPUTS) / frames,
        take(&NO_CAMERA) / frames,
        take(&STEPPED_ASIDE) / frames,
        take(&FAILED[dlss]) / frames,
        take(&FAILED[fsr]) / frames,
        take(&FAILED[lemon]) / frames,
        take(&RESETS) / frames,
        take(&LATE) / frames,
        take(&DROPPED) / frames,
        UNSUBMITTED.swap(0, Relaxed),
        FEATURES.load(Relaxed),
        COPIES_MADE.load(Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::{Arc, COPY_SLOTS, CopySlot, copy_slot};
    use super::{DXGI_ERROR_INVALID_CALL, DXGI_ERROR_WAS_STILL_DRAWING, DXGI_STATUS_OCCLUDED, ShowOutcome, cadence_stable, lemon_optional_result, update_pacing_interval};
    use std::time::Duration;

    #[test]
    fn skipping_discards_only_submitted_inputs_and_restarts_the_next_tagged_frame() {
        let mut submitted = super::Submitted { input: Some(12), interrupted: false };
        submitted.skip();
        assert_eq!(submitted.take_tagged(), None);
        submitted.skip();
        submitted.input = Some(14);
        assert_eq!(submitted.take_tagged(), Some((14, true)));
        submitted.input = Some(15);
        assert_eq!(submitted.take_tagged(), Some((15, false)));
    }

    #[test]
    fn local_interpolation_restarts_even_without_motion_vector_inputs() {
        let mut submitted = super::Submitted::<u32> { input: None, interrupted: false };
        assert!(!submitted.resume());
        submitted.skip();
        submitted.skip();
        assert!(submitted.resume());
        assert!(!submitted.resume());
    }

    #[test]
    fn reset_markers_without_vector_copies_restart_only_one_local_pair() {
        let mut submitted = super::Submitted { input: None, interrupted: false };
        assert!(!submitted.resume());
        submitted.accept(None);
        submitted.accept(None);
        assert!(submitted.resume());
        assert!(!submitted.resume());
        assert!(submitted.take().is_none());
    }

    #[test]
    fn plain_fsr_fallback_does_not_lend_its_vectors_to_a_later_frame() {
        let mut submitted = super::Submitted { input: Some(12), interrupted: false };
        submitted.skip();
        submitted.input = Some(13);
        assert!(submitted.resume());
        submitted.discard();
        assert_eq!(submitted.take(), None);
        submitted.input = Some(15);
        assert_eq!(submitted.take(), Some(15));
    }

    #[test]
    fn lemon_only_skips_interpolation_when_the_title_arrives_over_budget() {
        let expected = Duration::from_millis(32);
        assert!(!super::lemon_interpolation_over_budget(Duration::from_millis(24), expected));
        assert!(!super::lemon_interpolation_over_budget(Duration::from_millis(40), expected));
        assert!(super::lemon_interpolation_over_budget(Duration::from_micros(40_001), expected));
        assert!(super::lemon_interpolation_over_budget(Duration::from_millis(523), expected));
        assert!(!super::lemon_interpolation_over_budget(Duration::from_millis(62), Duration::from_millis(60)));
    }

    #[test]
    fn lemon_optional_slot_expires_at_its_deadline_or_if_the_next_picture_is_due() {
        let due = std::time::Instant::now();
        let later = due + Duration::from_millis(16);
        assert!(!super::lemon_optional_slot_expired(due, Some(later), due + Duration::from_millis(8)));
        assert!(super::lemon_optional_slot_expired(due, Some(later), due + Duration::from_micros(8_001)));
        let sooner = due + Duration::from_millis(4);
        assert!(super::lemon_optional_slot_expired(due, Some(sooner), sooner));
        assert!(!super::lemon_optional_slot_expired(due, None, due));
    }

    #[test]
    fn lemon_treats_backpressure_as_a_lost_optional_slot() {
        assert_eq!(lemon_optional_result(windows::core::HRESULT(0)), ShowOutcome::Shown);
        assert_eq!(lemon_optional_result(DXGI_ERROR_WAS_STILL_DRAWING), ShowOutcome::Skipped);
        assert_eq!(lemon_optional_result(DXGI_STATUS_OCCLUDED), ShowOutcome::Skipped);
        assert_eq!(lemon_optional_result(DXGI_ERROR_INVALID_CALL), ShowOutcome::Failed);
    }

    #[test]
    fn lemon_reseeds_on_large_title_cadence_changes() {
        let normal = Duration::from_millis(32);
        for duration in [16, 22, 32, 48, 64] {
            assert!(cadence_stable(Duration::from_millis(duration), normal));
        }
        assert!(!cadence_stable(Duration::from_millis(8), normal));
        assert!(!cadence_stable(Duration::from_millis(65), normal));
    }

    #[test]
    fn lemon_outlier_leaves_the_next_normal_pair_at_its_original_interval() {
        let normal = Duration::from_millis(34);
        let mut interval = normal;
        let mut rejected = None;
        assert!(!update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(120)));
        assert_eq!(interval, normal);
        assert!(update_pacing_interval(&mut interval, &mut rejected, normal));
        assert_eq!(interval, normal);
        assert_eq!(rejected, None);
    }

    #[test]
    fn fsr_kept_slot_recovers_immediately_after_a_city_hitch() {
        let normal = Duration::from_millis(34);
        let mut interval = normal;
        let mut rejected = None;
        for ms in [171, 183] {
            assert!(!update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(ms)));
            assert_eq!(interval / 2, Duration::from_millis(17));
            assert!(update_pacing_interval(&mut interval, &mut rejected, normal));
            assert_eq!(interval, normal);
        }
        assert!(!update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(70)));
        assert!(update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(72)));
        assert_eq!(interval, Duration::from_millis(71));
    }

    #[test]
    fn lemon_interval_rebases_after_two_similar_outliers() {
        let normal = Duration::from_millis(34);
        let mut interval = normal;
        let mut rejected = None;
        assert!(!update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(120)));
        assert!(!update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(14)));
        assert_eq!(interval, normal);
        assert!(update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(15)));
        assert_eq!(interval, Duration::from_micros(14_500));
        assert_eq!(rejected, None);
        assert!(update_pacing_interval(&mut interval, &mut rejected, Duration::from_millis(15)));
        assert_eq!(interval, Duration::from_micros(14_750));
    }

    #[test]
    fn input_copy_pool_uses_only_idle_slots() {
        let pool: Vec<_> = (0..COPY_SLOTS).map(Arc::new).collect();
        let mut in_flight = pool.clone();
        assert_eq!(copy_slot(&pool[..COPY_SLOTS - 1], |_| true), Some(CopySlot::New));
        assert_eq!(copy_slot(&pool, |_| true), None);

        let last = COPY_SLOTS - 1;
        in_flight.pop();
        assert_eq!(copy_slot(&pool, |&key| key == last), Some(CopySlot::Reuse(last)));
        assert_eq!(copy_slot(&pool, |&key| key == 0), Some(CopySlot::Replace(last)));
    }
}
