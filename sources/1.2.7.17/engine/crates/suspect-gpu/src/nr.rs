//! Experimental DLSS 5 neural rendering over DLSS's upscaled picture, off unless `SUSPECT_DLSS_NR` opts in.
//! A missing `nvngx_dlssnr.dll`, an unsupported GPU or an old driver turns it off for the run with a warning.
//!
//! The upscaled picture is scene-linear: the model is shown a display's picture made from it, and its change is laid
//! back on the title's light ([`scale`]). `SUSPECT_DLSS_NR_ENCODE=0` gives it the raw picture, as 2.0.0 and 2.0.1 did:
//! with openNR on an RTX 3070 its answer then stops near 1 in each channel, however bright the light. NVIDIA's signed
//! model, which runs on RTX 50 cards, has not been measured.
//!
//! `SUSPECT_DLSS_NR_PLACE=picture` has it work on the finished picture at the present in place of all that
//! ([`present`]): the two never run in one session.

mod opennr;
mod pause;
mod present;
mod room;
mod scale;
#[cfg(test)]
mod whole_way;

pub use opennr::{FOLDER as OPENNR_FOLDER, session_ended, session_mark};
pub(crate) use present::paint;
pub use scale::ask as ask_scale;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::barriers::{
    ACCESS_COPY_DEST, ACCESS_COPY_SOURCE, ACCESS_SHADER_RESOURCE, LAYOUT_COMMON,
    LAYOUT_UNORDERED_ACCESS,
};
use crate::dlss::{Map, Ngx, Params, result_text, succeeded};
use crate::host::HostList;

const FIRST: [u32; 6] = [0; 6];
const DLL_NAME: &str = "nvngx_dlssnr.dll";
const LATEWARP_FEATURE_ID: u32 = 15;

#[derive(Clone, Debug, PartialEq)]
struct Settings {
    intensity: f32,
    structure: f32,
    tone: f32,
    skin: f32,
    model: i32,
    preset: u32,
    auto_mask: bool,
    build: String,
    build_named: bool,
    feature: Option<u32>,
}

fn parse_enabled(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

fn parse_preset(value: Option<&str>) -> u32 {
    match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "a" | "1" => 1,
        "" | "b" | "2" | "default" => 2,
        _ => 2,
    }
}

/// The number of a style by its name, letter or number; cinematic where there is none.
pub fn parse_model(value: Option<&str>) -> i32 {
    match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "0" | "a" | "standard" => 0,
        "1" | "b" | "natural" => 1,
        "2" | "c" | "cinematic" => 2,
        other => other.parse::<i32>().unwrap_or(2).clamp(0, 2),
    }
}

fn parse_auto_mask(value: Option<&str>) -> bool {
    match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => false,
        "1" | "on" | "true" | "yes" | "" => true,
        other => !matches!(other.parse::<i32>(), Ok(0)),
    }
}

/// Whether a scene-linear picture is turned into a display's for the model (`SUSPECT_DLSS_NR_ENCODE`, on by default).
fn parse_encode(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn encode() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_encode(std::env::var("SUSPECT_DLSS_NR_ENCODE").ok().as_deref()))
}

/// Whether NVIDIA's signed model is made with everything it reads at its making (`SUSPECT_DLSS_NR_CREATE`, on by
/// default); `0`: as up to 2.1.0, where over the upscaler's picture most of it first came at the evaluations.
fn parse_create(value: Option<&str>) -> bool {
    parse_encode(value)
}

fn whole_creation() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_create(std::env::var("SUSPECT_DLSS_NR_CREATE").ok().as_deref()))
}

/// Whether NVIDIA's model is made anew for a look the player changes in play (`SUSPECT_DLSS_NR_REMAKE`, on by default);
/// `0`: it only hears of the look at its frames.
fn remakes() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_encode(std::env::var("SUSPECT_DLSS_NR_REMAKE").ok().as_deref()))
}

/// Builds our passes on a thread of its own once an upscaler for a scene-linear picture is made: compiling them takes
/// about a tenth of a second, which the first frame's list would wait for. A frame that comes sooner waits for the rest.
pub(crate) fn prewarm_in_background(hdr: bool) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if on_the_picture() {
        return present::prewarm_in_background();
    }
    if !on() || !hdr || !encode() || STARTED.swap(true, Relaxed) {
        return;
    }
    let build = || {
        if let Some(host) = crate::host::host_if_initialized() {
            // Why it failed is said on the first frame, which finds the same.
            let _ = scale::passes(&host.device);
        }
    };
    let _ = std::thread::Builder::new().name("suspect-nr-prewarm".into()).spawn(build);
}

#[doc(hidden)]
pub fn resolve_build(value: Option<&str>, arch: crate::mfg::Arch) -> String {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("fp16") => "fp16".to_owned(),
        Some("fp8") => "fp8".to_owned(),
        Some("standard" | "std") => "standard".to_owned(),
        None | Some("" | "auto" | "default") => match arch {
            crate::mfg::Arch::Ada | crate::mfg::Arch::AmpereTuring => "fp16".to_owned(),
            crate::mfg::Arch::Blackwell | crate::mfg::Arch::Other => "standard".to_owned(),
        },
        Some(_) => "standard".to_owned(),
    }
}

fn parse_build(value: Option<&str>) -> String {
    resolve_build(value, crate::mfg::arch())
}

fn build_named(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .is_some_and(|v| !v.is_empty() && !v.eq_ignore_ascii_case("auto") && !v.eq_ignore_ascii_case("default"))
}

fn build_folders(build: &str, named: bool, blackwell: bool) -> Vec<&str> {
    if build == "fp8" {
        vec!["fp8", "standard"]
    } else if named || blackwell {
        vec![build]
    } else if build == "fp16" {
        vec!["fp16", "standard"]
    } else {
        vec![build, "fp16"]
    }
}

/// One of the model's strengths. "nan" would be read as a number that equals nothing, not even itself: every frame
/// would then ask for another look, and NVIDIA's model be made anew for each.
fn parse_strength(value: Option<&str>, usual: f32) -> f32 {
    value.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| !v.is_nan()).unwrap_or(usual).clamp(0.0, 1.0)
}

/// The model's intensity, structure, tone and skin where nothing says any. A start whose settings file turns DLSS 5 on
/// is always told them, the table's usual ones where the player chose none; these are for one that a variable turns on,
/// and the same (`suspect-hle`, `settings/contract.rs`, holds the table, F10 and these together).
pub const STRENGTHS: [f32; 4] = [1.0, 0.5, 0.5, 0.5];

fn settings() -> Option<&'static Settings> {
    static S: OnceLock<Option<Settings>> = OnceLock::new();
    S.get_or_init(|| {
        if !parse_enabled(std::env::var("SUSPECT_DLSS_NR").ok().as_deref()) {
            return None;
        }
        let preset_raw = std::env::var("SUSPECT_DLSS_NR_PRESET")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| std::env::var("SUSPECT_DLSS_NR_NETWORK").ok());
        let strength = |name: &str, usual| parse_strength(std::env::var(name).ok().as_deref(), usual);
        let s = Settings {
            intensity: strength("SUSPECT_DLSS_NR_INTENSITY", STRENGTHS[0]),
            structure: strength("SUSPECT_DLSS_NR_STRUCTURE", STRENGTHS[1]),
            tone: strength("SUSPECT_DLSS_NR_TONE", STRENGTHS[2]),
            skin: strength("SUSPECT_DLSS_NR_SKIN", STRENGTHS[3]),
            model: parse_model(std::env::var("SUSPECT_DLSS_NR_MODEL").ok().as_deref()),
            preset: parse_preset(preset_raw.as_deref()),
            auto_mask: parse_auto_mask(std::env::var("SUSPECT_DLSS_NR_AUTOMASK").ok().as_deref()),
            build: parse_build(std::env::var("SUSPECT_DLSS_NR_BUILD").ok().as_deref()),
            build_named: build_named(std::env::var("SUSPECT_DLSS_NR_BUILD").ok().as_deref()),
            feature: std::env::var("SUSPECT_DLSS_NR_FEATURE").ok().and_then(|v| v.trim().parse().ok()),
        };
        tracing::info!(
            intensity = s.intensity,
            structure = s.structure,
            tone = s.tone,
            skin = s.skin,
            model = s.model,
            preset = if s.preset == 1 { "A" } else { "B" },
            auto_mask = s.auto_mask,
            build = %s.build,
            "DLSS 5 neural rendering (experimental): enabled (SUSPECT_DLSS_NR); initialized on first DLSS frame"
        );
        Some(s)
    })
    .as_ref()
}

/// Whether DLSS 5 neural rendering was requested at startup.
#[inline]
pub fn wanted() -> bool {
    settings().is_some()
}

fn find_dll_dir(
    explicit: Option<&Path>,
    dlss_path: Option<&Path>,
    exe_dir: Option<&Path>,
    builds: &[&str],
) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(p) = explicit.filter(|p| !p.as_os_str().is_empty()) {
        if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(DLL_NAME)) {
            if let Some(parent) = p.parent() {
                dirs.push(parent.to_path_buf());
            }
        } else {
            dirs.push(p.to_path_buf());
        }
    }
    if let Some(dir) = exe_dir {
        for build in builds {
            dirs.push(dir.join("dlssnr").join(build));
        }
        dirs.push(dir.join("dlssnr"));
        dirs.push(dir.join("dlss-nr-compat"));
        if let Some(root) = dir.parent() {
            for build in builds {
                dirs.push(root.join("dlssnr").join(build));
            }
            dirs.push(root.join("dlssnr"));
        }
    }
    if let Some(p) = dlss_path.filter(|p| !p.as_os_str().is_empty()) {
        dirs.push(p.to_path_buf());
    }
    if let Some(dir) = exe_dir {
        dirs.push(dir.join("dlss"));
        dirs.push(dir.to_path_buf());
    }
    dirs.into_iter().find(|dir| dir.join(DLL_NAME).is_file())
}

fn probed_builds(s: &Settings) -> Vec<&str> {
    // Streamline requests the NR model path from inside Host::create.
    // Never re-enter HOST.get_or_init here. DXGI can identify the GPU before publication.
    let blackwell = crate::host::host_if_initialized().is_some_and(crate::host::Host::is_nvidia_blackwell)
        || matches!(crate::mfg::arch(), crate::mfg::Arch::Blackwell);
    build_folders(&s.build, s.build_named, blackwell)
}

fn explicit_dir(path: Option<std::ffi::OsString>, dir: Option<std::ffi::OsString>) -> Option<PathBuf> {
    [path, dir].into_iter().flatten().find(|v| !v.is_empty()).map(PathBuf::from)
}

pub(crate) fn ngx_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    let s = settings()?;
    // NGX has nothing to look for where openNR runs in its place.
    if opennr::wanted() {
        return None;
    }
    DIR.get_or_init(|| {
        let explicit = explicit_dir(std::env::var_os("SUSPECT_DLSS_NR_PATH"), std::env::var_os("SUSPECT_DLSS_NR_DIR"));
        let dlss_path = std::env::var("SUSPECT_DLSS_PATH").ok().map(PathBuf::from);
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        let found = find_dll_dir(explicit.as_deref(), dlss_path.as_deref(), exe_dir.as_deref(), &probed_builds(s));
        if let Some(dir) = &found {
            tracing::info!(dir = %dir.display(), "DLSS 5 neural rendering: model folder");
        }
        found
    })
    .as_ref()
}

fn feature_candidates(found: u32, explicit: Option<u32>, latewarp_available: bool) -> Vec<u32> {
    if found != 0 {
        return vec![found];
    }
    if let Some(f) = explicit {
        return vec![f];
    }
    // NVSDK_NGX_Feature_Reserved18 (18) is DLSS 5 Neural Rendering; probe it first.
    if latewarp_available {
        vec![18, 14, 16, 17]
    } else {
        vec![18, 14, 16, 17, LATEWARP_FEATURE_ID]
    }
}

static LIVE: [AtomicU32; 6] = [const { AtomicU32::new(UNSET) }; 6];
const UNSET: u32 = u32::MAX;

/// Updates a live DLSS 5 parameter (`field`: 0 intensity, 1 structure, 2 tone, 3 characters, 4 look, 5 auto mask).
pub fn ask(field: u8, value: Option<f64>) {
    let Some(slot) = LIVE.get(usize::from(field)) else { return };
    let v = value.map(|v| v as f32).filter(|v| v.is_finite());
    slot.store(v.map_or(UNSET, f32::to_bits), Relaxed);
}

/// What [`ask`] last said of `field`; `None` where the start's value holds.
#[doc(hidden)]
pub fn asked(field: u8) -> Option<f32> {
    LIVE.get(usize::from(field)).map(|slot| slot.load(Relaxed)).filter(|&bits| bits != UNSET).map(f32::from_bits)
}

fn live(field: usize, start: f32) -> f32 {
    match LIVE[field].load(Relaxed) {
        UNSET => start,
        bits => f32::from_bits(bits),
    }
}

/// The look the player set, as the model takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    intensity: f32,
    structure: f32,
    tone: f32,
    /// 0 without the mask: there is no skin to tell from the rest.
    skin: f32,
    style: u32,
    auto_mask: bool,
}

impl Look {
    /// The settings of the start with what was changed since ([`ask`]).
    fn now(s: &Settings) -> Self {
        let share = |field, start| live(field, start).clamp(0.0, 1.0);
        let auto_mask = live(5, if s.auto_mask { 1.0 } else { 0.0 }) >= 0.5;
        Self {
            intensity: share(0, s.intensity),
            structure: share(1, s.structure),
            tone: share(2, s.tone),
            skin: if auto_mask { share(3, s.skin) } else { 0.0 },
            style: (live(4, s.model as f32).round() as i32).clamp(0, 2) as u32,
            auto_mask,
        }
    }

    fn tell(self, map: &Map, way: Making) {
        map.set_f32(c"DLSSNR.Intensity", self.intensity);
        map.set_f32(c"DLSSNR.LocalStructureStrength", self.structure);
        map.set_f32(c"DLSSNR.LocalToneStrength", self.tone);
        map.set_f32(c"DLSSNR.SkinStructureStrength", self.skin);
        way.number(map, c"DLSSNR.Style", self.style);
        way.number(map, c"DLSSNR.UseAutoMask", self.auto_mask.into());
    }
}

/// The look to make a model with: the player's, once a change of it has stood for a moment. A slider on its way makes no
/// model at each step.
fn settled(look: Look) -> Look {
    static SETTLED: Mutex<Option<scale::Settled<Look>>> = Mutex::new(None);
    let mut settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    settled.get_or_insert(scale::Settled::new(look)).follow(look, std::time::Instant::now())
}

pub(crate) fn on() -> bool {
    settings().is_some() && GIVEN_UP.get().is_none()
}

/// Whether it works on the upscaler's picture, before the game's own exposure and tone mapping: where it does unless
/// the player chose the other place.
pub(crate) fn over_the_upscaler() -> bool {
    on() && !present::chosen()
}

/// Whether it works on the finished picture, at the present. What that needs of the rest of the engine asks this first
/// and does nothing without it.
pub(crate) fn on_the_picture() -> bool {
    // The place first: with the other one the settings are not read before their time, at the frame generators' start.
    present::chosen() && on()
}

/// Whether it works on the finished picture with the upscaler that answers now: with another one, or the title's own, the
/// present is shown as the title made it, and neither the inputs nor the copies of the interface are made for the model.
pub(crate) fn reads_the_present() -> bool {
    on_the_picture() && matches!(crate::dlss::answering(), crate::dlss::DLSS | crate::dlss::DLSS_RR)
}

static GIVEN_UP: OnceLock<String> = OnceLock::new();

fn give_up(why: String) {
    if GIVEN_UP.set(why.clone()).is_ok() {
        tracing::warn!("DLSS 5 neural rendering: off for this run: {why}");
    }
}

/// [`give_up`] from a frame: no later one uses the model's pictures, so they go too.
fn stop(why: String) {
    give_up(why);
    scale::clear();
}

/// How neural rendering stands this moment ([`crate::running`]).
pub(crate) fn standing() -> crate::running::State {
    use crate::running::{State, Work, recent};
    use suspect_core::i18n::own::text;
    if !wanted() {
        return State::Off;
    }
    let why = if GIVEN_UP.get().is_some() {
        "running.why.stopped"
    } else if recent(Work::Rendered) {
        return State::On(text(LOOK_THERE.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or("menu.choice.on")).to_owned());
    } else if !matches!(crate::dlss::answering(), crate::dlss::DLSS | crate::dlss::DLSS_RR) {
        "running.why.only_dlss"
    } else if room::waits() {
        "running.why.nr_commit"
    } else if let Some(why) = opennr::paused_text() {
        why
    } else {
        "running.why.nr_waiting"
    };
    State::Held(text(why).to_owned())
}

static FEATURE: AtomicU32 = AtomicU32::new(0);
static RUNS: AtomicU64 = AtomicU64::new(0);

struct Feature {
    handle: usize,
    params: usize,
    output: [u32; 2],
    /// What made it in place of NGX, which it is run and released with and which it outlives.
    through: Option<Arc<opennr::Session>>,
    way: Making,
    /// The one it was made for.
    look: Look,
}

impl Feature {
    /// Whether the model has to be made anew for `look`. NVIDIA's own may keep the look it was made with (dcastell1's notes
    /// on 310.9.16 in pull request 444 of larp-more-better, from an RTX 5090, say that it does). openNR reads it at every
    /// frame: on an RTX 3070 a model made with one look and run with another answers as one made with that other.
    fn outdated(&self, look: Look, remakes: bool) -> bool {
        remakes && self.way != Making::OpenNr && self.look != look
    }
}

impl Drop for Feature {
    fn drop(&mut self) {
        let ngx = crate::dlss::ngx();
        let _held = crate::dlss::lock();
        // SAFETY: handle and params came from the session or NGX, and no in-flight list references them.
        unsafe {
            match (&self.through, ngx) {
                (Some(session), _) => session.release(self.handle as *mut c_void),
                (None, Some(ngx)) => {
                    (ngx.release)(self.handle as *mut c_void);
                }
                (None, None) => {}
            }
            if let Some(ngx) = ngx {
                (ngx.destroy)(self.params as *mut Params);
            }
        }
    }
}

static MADE: Mutex<Option<Arc<Feature>>> = Mutex::new(None);

/// What the menu says of a model that goes on with another look than the player's, for it is not made anew.
static LOOK_THERE: Mutex<Option<&'static str>> = Mutex::new(None);

/// How the feature there is was made, for the log.
fn made_as() -> Option<Making> {
    MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f.way)
}

static COPY: Mutex<Option<ID3D12Resource>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Capabilities {
    available: Option<i32>,
    needs_newer_driver: Option<i32>,
    init_result: Option<i32>,
    latewarp_available: bool,
}

fn query_capabilities(ngx: &Ngx) -> Capabilities {
    let mut caps = std::ptr::null_mut();
    // SAFETY: NGX capability export writes the allocated parameter map pointer.
    if !succeeded(unsafe { (ngx.capability)(&mut caps) }) || caps.is_null() {
        return Capabilities::default();
    }
    let map = Map { params: caps, layout: ngx.layout };
    let info = Capabilities {
        available: map.get_i32(c"DLSSNR.Available"),
        needs_newer_driver: map.get_i32(c"DLSSNR.NeedsUpdatedDriver"),
        init_result: map.get_i32(c"DLSSNR.FeatureInitResult"),
        latewarp_available: map.get_i32(c"Latewarp.Available").is_some_and(|v| v != 0),
    };
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        let init_hex = info.init_result.map(|v| result_text(v as u32));
        tracing::info!(
            available = ?info.available,
            needs_newer_driver = ?info.needs_newer_driver,
            init_result = ?info.init_result,
            init_result_text = ?init_hex,
            model_dir = ?ngx_dir().map(|p| p.display().to_string()),
            latewarp_available = info.latewarp_available,
            "DLSS 5 neural rendering: NGX capability report"
        );
    }
    // SAFETY: capability map owned by caller.
    unsafe { (ngx.destroy)(caps) };
    info
}

fn capability_block_reason(caps: Capabilities, explicit_feature: bool) -> Option<String> {
    if caps.needs_newer_driver.is_some_and(|v| v != 0) {
        return Some("NVIDIA driver update required for DLSS 5 neural rendering".to_owned());
    }
    if caps.available == Some(0) {
        const NGX_FEATURE_NOT_FOUND: i32 = 0xBAD0_0004u32 as i32;
        let detail = caps.init_result.map_or_else(
            || "none".to_owned(),
            |code| format!("{code} / {}", result_text(code as u32)),
        );
        let hint = if caps.init_result == Some(NGX_FEATURE_NOT_FOUND) {
            r" — NGX did not load nvngx_dlssnr.dll (verify a signed NVIDIA Blackwell nvngx_dlssnr.dll is in bin\dlssnr\ or bin\dlssnr\standard\; unsigned community openNR builds are rejected by signed NGX)"
        } else {
            ""
        };
        return Some(format!(
            "NGX reports DLSS 5 neural rendering unavailable on this GPU/driver (init_result={detail}{hint})"
        ));
    }
    if caps.available.is_none() && !explicit_feature {
        return Some(
            "NGX does not report DLSS 5 neural rendering support on this GPU/driver (SUSPECT_DLSS_NR_FEATURE names a feature to try)"
                .to_owned(),
        );
    }
    None
}

/// What the log says of the model's file: the version its resource holds and whether its signature is good. A build that is
/// not signed is no fault, players use such ones; only a report has to say which file ran.
fn file_said(version: Option<[u16; 4]>, signed: bool) -> String {
    let version = version.map_or_else(|| "of no known version".to_owned(), |v| format!("version {}.{}.{}.{}", v[0], v[1], v[2], v[3]));
    format!("{version}, {}", if signed { "with a good signature" } else { "changed or not signed" })
}

/// The path and the version of the file loaded as `name`.
fn loaded_file(name: &str) -> Option<(PathBuf, Option<[u16; 4]>)> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a terminated name.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    // SAFETY: a module's handle and a buffer of the length given.
    let length = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    // The whole buffer: a path cut short.
    let path = path.get(..length).filter(|p| !p.is_empty() && p.len() < 1024)?;
    Some((std::ffi::OsString::from_wide(path).into(), crate::mfg::loaded_module_version(module)))
}

/// Once, which file the model came from. The signature is over the whole of it (hundreds of MB), so a thread of its own
/// looks at it.
fn say_the_file() {
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.swap(true, Relaxed) {
        return;
    }
    let Some((path, version)) = loaded_file(DLL_NAME) else {
        tracing::info!("DLSS 5 neural rendering: no {DLL_NAME} is loaded by that name, so its version is not known");
        return;
    };
    let say = move || {
        let signed = crate::slfg::verify_signature(&path).is_ok();
        tracing::info!(file = %path.display(), "DLSS 5 neural rendering: the model's file is {}", file_said(version, signed));
    };
    if let Err(why) = std::thread::Builder::new().name("dlss5 file".into()).spawn(say) {
        tracing::debug!("DLSS 5 neural rendering: the model's file is not looked at: {why}");
    }
}

/// What the model is told when it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Making {
    /// NVIDIA's signed model: its size, that it is on, that there is no interface nor mask, and the player's look.
    Whole,
    /// As up to 2.1.0: over the upscaler's picture the size and the preset alone, at the present the rest too.
    AsBefore,
    OpenNr,
}

impl Making {
    /// The ways to make the feature, in the order they are tried: a driver that takes the old way must not lose it.
    fn ways(opennr: bool, whole: bool) -> &'static [Making] {
        match (opennr, whole) {
            (true, _) => &[Making::OpenNr],
            (false, true) => &[Making::Whole, Making::AsBefore],
            (false, false) => &[Making::AsBefore],
        }
    }

    /// Whether the map is one with the core's answers in it, or an empty one.
    fn from_capabilities(self) -> bool {
        self != Making::AsBefore
    }

    /// A whole number, of the kind this way gives them in, at the making and at each frame.
    fn number(self, map: &Map, name: &std::ffi::CStr, value: u32) {
        if self == Making::Whole { map.set_u32(name, value) } else { map.set_i32(name, value as i32) }
    }

    fn describe(self, map: &Map, s: &Settings, look: Look, output: [u32; 2], at_the_present: bool) {
        map.set_u32(c"CreationNodeMask", 1);
        map.set_u32(c"VisibilityNodeMask", 1);
        map.set_u32(c"Width", output[0]);
        map.set_u32(c"Height", output[1]);
        map.set_u32(c"DLSSNR.Width", output[0]);
        map.set_u32(c"DLSSNR.Height", output[1]);
        self.number(map, c"DLSSNR.Hint.Render.Preset", s.preset);
        map.set_i32(c"FreeMemOnReleaseFeature", 1);
        // The names, the kinds and the values are those that VODKA v0.9.2 and Kelvaroq's engine make the signed model
        // with on RTX 50 cards (`configure_creation` in both, GPL-3.0-or-later, after somacoder and Git-Uzair), and pull
        // requests 444, 642, 645 and 704 of larp-more-better.
        if self != Making::AsBefore || at_the_present {
            opennr::configure(map);
        }
        if self == Making::Whole || at_the_present {
            look.tell(map, self);
        }
    }
}

/// A feature for pictures of `output`, or why there is none.
fn make(ngx: &Ngx, s: &Settings, look: Look, list: *mut c_void, output: [u32; 2], through: Option<&Arc<opennr::Session>>) -> Result<Feature, String> {
    let tries = if through.is_some() {
        vec![18]
    } else {
        let caps = query_capabilities(ngx);
        if let Some(reason) = capability_block_reason(caps, s.feature.is_some()) {
            return Err(reason);
        }
        feature_candidates(FEATURE.load(Relaxed), s.feature, caps.latewarp_available)
    };
    let ways = Making::ways(through.is_some(), whole_creation());
    let mut last = 0;
    for (feature, &way) in tries.into_iter().flat_map(|feature| ways.iter().map(move |way| (feature, way))) {
        let mut params = std::ptr::null_mut();
        let mut answers = way.from_capabilities();
        // SAFETY: NGX parameter map allocation under NGX lock.
        let mut result = unsafe { if answers { (ngx.capability)(&mut params) } else { (ngx.allocate)(&mut params) } };
        if through.is_none() && answers && (!succeeded(result) || params.is_null()) {
            answers = false;
            params = std::ptr::null_mut();
            // SAFETY: as before.
            result = unsafe { (ngx.allocate)(&mut params) };
        }
        if !succeeded(result) || params.is_null() {
            return Err(format!("NGX parameter map allocation failed ({})", result_text(result)));
        }
        let map = Map { params, layout: ngx.layout };
        way.describe(&map, s, look, output, present::chosen());
        let mut handle = std::ptr::null_mut();
        // SAFETY: open host list, valid parameter map, and out pointer under NGX lock.
        let result = unsafe {
            match through {
                Some(session) => session.create(list, feature as i32, params, &mut handle),
                None => (ngx.create)(list, feature as i32, params, &mut handle),
            }
        };
        if succeeded(result) && !handle.is_null() {
            if FEATURE.swap(feature, Relaxed) != feature {
                tracing::info!(
                    feature,
                    output = format_args!("{}x{}", output[0], output[1]),
                    parameters = ?way,
                    map = if answers { "the core's, with its answers" } else { "an empty one" },
                    "DLSS 5 neural rendering: feature created"
                );
                say_the_file();
            }
            return Ok(Feature { handle: handle as usize, params: params as usize, output, through: through.cloned(), way, look });
        }
        last = result;
        tracing::debug!(feature, parameters = ?way, result = %result_text(result), "DLSS 5 neural rendering: feature refused");
        // SAFETY: the parameter map made above.
        unsafe { (ngx.destroy)(params) };
    }
    Err(format!(
        "NGX refused DLSS-NR feature creation (last {}); check GPU/driver support and {DLL_NAME} build ({})",
        result_text(last),
        s.build
    ))
}

fn copy_for(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC) -> Option<ID3D12Resource> {
    let mut slot = COPY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = slot.as_ref() {
        // SAFETY: live D3D12 resource.
        let d = unsafe { c.GetDesc() };
        if (d.Width, d.Height, d.Format) == (desc.Width, desc.Height, desc.Format) {
            return Some(c.clone());
        }
    }
    let made_desc = D3D12_RESOURCE_DESC {
        MipLevels: 1,
        Alignment: 0,
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_NONE,
        ..*desc
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain committed texture creation in COMMON state.
    let result = unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &made_desc,
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut made,
        )
    };
    let made = match (result, made) {
        (Ok(()), Some(t)) => t,
        (result, _) => {
            give_up(format!("color copy allocation failed ({}x{}: {result:?})", desc.Width, desc.Height));
            return None;
        }
    };
    crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, &made);
    crate::residency::set_resource(device, &made, crate::residency::Priority::Critical);
    *slot = Some(made.clone());
    Some(made)
}

/// What the log says of the picture and of the one the model is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Picture {
    output: [u32; 2],
    work: [u32; 2],
    format: i32,
    hdr: bool,
    display: bool,
    hdr10: bool,
}

/// Whether `now` is another picture than the `last` one said, which it becomes: a new size, or HDR10 switched in play.
fn news(last: &Mutex<Option<Picture>>, now: Picture) -> bool {
    last.lock().unwrap_or_else(|e| e.into_inner()).replace(now) != Some(now)
}

pub(crate) struct Frame {
    pub output: *mut c_void,
    /// The title says its picture is scene-linear.
    pub hdr: bool,
    pub depth: *mut c_void,
    pub vectors: *mut c_void,
    pub render: [u32; 2],
    pub upscale: [u32; 2],
    pub vectors_scale: [f32; 2],
    pub jitter: [f32; 2],
    pub reset: bool,
    pub depth_inverted: bool,
}

/// What the model reads at an evaluation, `work` being the size of the picture it is shown and of its answer.
fn give(map: &Map, s: &Settings, way: Making, frame: &Frame, [color, target]: [*mut c_void; 2], work: [u32; 2]) {
    map.set_resource(c"DLSSNR.Color", color);
    map.set_resource(c"DLSSNR.Output", target);
    map.set_resource(c"DLSSNR.MVec", frame.vectors);
    map.set_resource(c"DLSSNR.Depth", frame.depth);
    for (name, [x, y, w, h]) in [
        ("Color", [0, 0, work[0], work[1]]),
        ("Output", [0, 0, work[0], work[1]]),
        ("MVec", [0, 0, frame.render[0], frame.render[1]]),
        ("Depth", [0, 0, frame.render[0], frame.render[1]]),
    ] {
        let key = |part: &str| {
            std::ffi::CString::new(format!("DLSSNR.{name}Subrect{part}")).unwrap_or_default()
        };
        map.set_u32(&key("BaseX"), x);
        map.set_u32(&key("BaseY"), y);
        map.set_u32(&key("Width"), w);
        map.set_u32(&key("Height"), h);
    }
    let scale = |v: f32| if v == 0.0 { 1.0 } else { v };
    map.set_f32(c"DLSSNR.MVecScaleX", scale(frame.vectors_scale[0]));
    map.set_f32(c"DLSSNR.MVecScaleY", scale(frame.vectors_scale[1]));
    map.set_f32(c"Jitter.Offset.X", frame.jitter[0]);
    map.set_f32(c"Jitter.Offset.Y", frame.jitter[1]);
    way.number(map, c"DLSSNR.Reset", frame.reset.into());
    way.number(map, c"DLSSNR.DepthInverted", frame.depth_inverted.into());
    way.number(map, c"DLSSNR.Enabled", 1);
    Look::now(s).tell(map, way);
}

/// Whether NVIDIA's model has to be made for pictures of `work` and the PC has too little memory left for it now
/// ([`room`]): then nothing is made for it, and what there is stays.
fn waits_for_room(work: [u32; 2], through: Option<&Arc<opennr::Session>>) -> bool {
    let made = MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|f| f.output == work);
    if through.is_some() || made {
        room::done();
        return false;
    }
    room::too_small()
}

/// The model's feature for pictures of `work`, made on `list` where there is none yet, and whether anything was made on the
/// list; `None` where it cannot be made, and then the model is off for the run. For another look one that runs is only
/// replaced while the PC has room for the second, and stays where the second is refused.
fn feature(ngx: &Ngx, s: &Settings, list: &HostList, work: [u32; 2], through: Option<&Arc<opennr::Session>>) -> Option<(Arc<Feature>, bool)> {
    static REFUSED: AtomicBool = AtomicBool::new(false);
    let look = settled(Look::now(s));
    let there = MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|f| f.output == work).cloned();
    if let Some(there) = &there {
        let stays = if !there.outdated(look, true) {
            Some(None)
        } else if !remakes() || REFUSED.load(Relaxed) {
            Some(Some("running.nr_look_restart"))
        } else {
            (!room::enough()).then_some(Some("running.nr_look_memory"))
        };
        if let Some(says) = stays {
            *LOOK_THERE.lock().unwrap_or_else(|e| e.into_inner()) = says;
            return Some((there.clone(), false));
        }
    }
    let made = {
        let _held = crate::dlss::lock();
        list.foreign(|| make(ngx, s, look, list.list.as_raw(), work, through))
    };
    let made = match (made, there) {
        (Ok(made), there) => {
            if there.is_some() {
                tracing::info!(?look, "DLSS 5 neural rendering: the model is made anew for the look chosen");
            }
            Arc::new(made)
        }
        (Err(why), Some(there)) => {
            REFUSED.store(true, Relaxed);
            tracing::warn!("DLSS 5 neural rendering: the model is not made anew for another look, the one there is goes on: {why}");
            return Some((there, true));
        }
        (Err(why), None) => {
            give_up(why);
            return None;
        }
    };
    *LOOK_THERE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let old = MADE.lock().unwrap_or_else(|e| e.into_inner()).replace(made.clone());
    if let Some(old) = old {
        list.hold(Box::new(old));
    }
    Some((made, true))
}

/// Runs the model over `pictures`, the one it is shown and the one it answers in, of `work` pixels; `more` is given to it
/// beside the rest. NGX's answer.
#[allow(clippy::too_many_arguments)]
fn evaluate(ngx: &Ngx, s: &Settings, list: &HostList, feature: &Feature, frame: &Frame, pictures: [*mut c_void; 2], work: [u32; 2], more: impl FnOnce(&Map)) -> u32 {
    let raw = list.list.as_raw();
    let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
    let _held = crate::dlss::lock();
    give(&map, s, feature.way, frame, pictures, work);
    more(&map);
    // SAFETY: open host list, live feature, and parameter map under NGX lock.
    list.foreign(|| unsafe {
        match &feature.through {
            Some(session) => session.evaluate(raw, feature.handle as *const c_void, map.params),
            None => (ngx.evaluate)(raw, feature.handle as *const c_void, map.params, std::ptr::null()),
        }
    })
}

/// Why there is no model to run, if there is none.
fn no_model(s: &Settings) -> Option<String> {
    (!opennr::wanted() && ngx_dir().is_none()).then(|| {
        format!(
            "{DLL_NAME} not found (expected in SUSPECT_DLSS_NR_PATH, SUSPECT_DLSS_NR_DIR, bin\\dlssnr\\{}, bin\\dlssnr, SUSPECT_DLSS_PATH or bin\\dlss)",
            probed_builds(s).join(", bin\\dlssnr\\")
        )
    })
}

pub(crate) fn record(list: &HostList, state: &mut crate::draw::State, ngx: &Ngx, frame: &Frame) {
    let Some(s) = settings() else { return };
    if GIVEN_UP.get().is_some() {
        return;
    }
    if let Some(why) = no_model(s) {
        give_up(why);
        return;
    }
    if frame.output.is_null()
        || frame.depth.is_null()
        || frame.vectors.is_null()
        || frame.render[0] == 0
        || frame.render[1] == 0
    {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    // SAFETY: device health query.
    if unsafe { host.device.GetDeviceRemovedReason() }.is_err() {
        return;
    }
    // SAFETY: host texture of the title's output, alive through this call.
    let Some(output) = (unsafe { ID3D12Resource::from_raw_borrowed(&frame.output) }) else { return };
    // SAFETY: live D3D12 resource.
    let desc = unsafe { output.GetDesc() };
    let size = [desc.Width as u32, desc.Height];
    if size[0] == 0 || size[1] == 0 {
        return;
    }
    let work = scale::work_size(size, scale::now());
    let display = frame.hdr && encode();
    let through = if opennr::wanted() {
        match opennr::session(&host.device, ngx, work) {
            Ok(Some(session)) => Some(session),
            // It waits or is paused: nothing is made for it meanwhile. What it had stays with its feature.
            Ok(None) => return,
            Err(why) => return stop(why),
        }
    } else {
        None
    };
    if waits_for_room(work, through.as_ref()) {
        return;
    }
    // The model's own pictures and our passes, where it is shown a display's picture or works at a part of the size;
    // without them, not this frame.
    let part = if work == size && !display {
        None
    } else {
        match scale::passes(&host.device).and_then(|passes| Ok((passes, scale::small(&host.device, work, desc.Format, display)?))) {
            Ok(part) => Some(part),
            // Never the raw picture in its place: the model cuts its lights. A larger one does not fit where this did not.
            Err(why) if display => return stop(format!("the picture for the model could not be made: {why}")),
            Err(why) => return scale::broken(&why),
        }
    };
    let made = feature(ngx, s, list, work, through.as_ref());
    if made.as_ref().is_none_or(|(_, fresh)| *fresh) {
        state.after_foreign(list);
    }
    let Some((feature, fresh)) = made else { return scale::clear() };
    let Some(copy) = copy_for(&host.device, &desc) else { return scale::clear() };
    let location = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed pointer not released by D3D12_TEXTURE_COPY_LOCATION.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let [output_there, output_back] =
        crate::barriers::around(output, FIRST, LAYOUT_UNORDERED_ACCESS, ACCESS_COPY_SOURCE);
    let [copy_there, copy_back] =
        crate::barriers::around(&copy, FIRST, LAYOUT_COMMON, ACCESS_COPY_DEST);
    let [read_there, read_back] =
        crate::barriers::around(&copy, FIRST, LAYOUT_COMMON, ACCESS_SHADER_RESOURCE);
    crate::cardzones::own(list, "layer: DLSS 5 neural rendering");
    let l = &list.list;
    // SAFETY: open command list; output and copy remain live until list execution finishes.
    unsafe {
        crate::barriers::record_textures(l, &[output_there, copy_there]);
        l.CopyTextureRegion(&location(&copy), 0, 0, 0, &location(output), None);
        crate::barriers::record_textures(l, &[output_back, copy_back]);
        crate::barriers::record_textures(l, &[read_there]);
    }
    if let Some((passes, small)) = &part {
        // SAFETY: an open list; the copy, readable by shaders now, and the model's pictures live until it has run.
        list.foreign(|| unsafe { passes.down(&host.device, l, &copy, size, small, frame.reset || fresh) });
        list.keep(&small.shown);
        list.keep(&small.given);
        if let Some(light) = &small.light {
            list.keep(light);
        }
    }
    let (color, target) = match &part {
        Some((_, small)) => (small.shown.as_raw(), small.given.as_raw()),
        None => (copy.as_raw(), frame.output),
    };
    let result = evaluate(ngx, s, list, &feature, frame, [color, target], work, |_| ());
    if let Some((passes, small)) = part.as_ref().filter(|_| succeeded(result)) {
        // SAFETY: as for the pass before; the title's output is in its unordered access layout, as NGX takes it.
        list.foreign(|| unsafe { passes.lay(&host.device, l, &copy, output, size, small) });
    }
    crate::barriers::record_textures(l, &[read_back]);
    list.keep(&copy);
    list.hold(Box::new(feature));
    state.after_foreign(list);
    if succeeded(result) {
        crate::running::saw(crate::running::Work::Rendered);
        let first = RUNS.fetch_add(1, Relaxed) == 0;
        static SAID: Mutex<Option<Picture>> = Mutex::new(None);
        let hdr10 = crate::hdr::hdr_active();
        let meter_reset = display && (frame.reset || fresh);
        if news(&SAID, Picture { output: size, work, format: desc.Format.0, hdr: frame.hdr, display, hdr10 }) {
            let shown_space = if display { "display sRGB 0..1, metered to 0.18" } else { "as the title has it" };
            tracing::info!(
                output = format_args!("{}x{}", size[0], size[1]),
                works_at = format_args!("{}x{}", work[0], work[1]),
                upscale = format_args!("{}x{}", frame.upscale[0], frame.upscale[1]),
                render = format_args!("{}x{}", frame.render[0], frame.render[1]),
                picture_format = desc.Format.0,
                picture_space = if frame.hdr { "scene-linear HDR" } else { "not linear, as the title has it" },
                shown_format = part.as_ref().map_or(desc.Format, |(_, small)| small.inside).0,
                shown_space,
                answer = if part.is_some() { "only the change, laid on the picture" } else { "as the model gave it" },
                encode = encode(),
                hdr10_output = hdr10,
                route = if opennr::wanted() { "opennr" } else { "nvidia" },
                creation = ?made_as(),
                reset = frame.reset,
                meter_reset,
                "DLSS 5 neural rendering: first frame evaluated{}",
                if first { "" } else { " with this picture" }
            );
        }
    } else {
        stop(format!("evaluation failed ({})", result_text(result)));
    }
}

/// Retires any cached DLSS 5 feature and scratch copy once in-flight
/// submissions finish (called when the last upscaler context is destroyed).
pub(crate) fn clear() {
    let_go();
    opennr::clear();
    // Without an upscaler no model is waited for.
    room::done();
}

/// The model and every picture made for it go, once nothing in flight uses them. openNR's session stays.
fn let_go() {
    let old = MADE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(old) = old {
        crate::host::retire(old);
    }
    scale::clear();
    present::clear();
    let copy = COPY.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(copy) = copy {
        crate::host::retire(copy);
    }
}

/// Status string for diagnostics and settings UI.
pub fn status() -> String {
    if settings().is_none() {
        return "Off (experimental): enable DLSS 5 Neural Rendering and restart to use.".to_owned();
    }
    if GIVEN_UP.get().is_none() && room::waits() {
        return "DLSS 5 neural rendering waits: Windows has too little memory left (a larger page file gives room).".to_owned();
    }
    status_with(GIVEN_UP.get().map(String::as_str), RUNS.load(Relaxed), opennr::paused())
}

fn status_with(given_up: Option<&str>, runs: u64, paused: Option<&str>) -> String {
    match given_up {
        Some(why) => format!("DLSS 5 neural rendering is off: {why}."),
        None if paused.is_some() => format!("DLSS 5 neural rendering: openNR {}.", paused.unwrap_or_default()),
        None if runs > 0 => "DLSS 5 neural rendering active.".to_owned(),
        None => "DLSS 5 neural rendering armed; waiting for first DLSS frame.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes the feature with `session`, runs it over a picture as the engine does and lets it go (`opennr`'s test on a
    /// real card). The picture is light from 0 to 8 across, as grey and in each channel, given both ways: raw, as 2.0.0
    /// and 2.0.1 did, and as a display's. Only the second has to keep every light; what the first does is said.
    pub(super) fn runs_over_a_picture(device: &ID3D12Device, ngx: &Ngx, session: Arc<opennr::Session>) {
        use windows::Win32::Graphics::Dxgi::Common::*;
        use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
        const SIZE: [u32; 2] = [1280, 720];
        let s = Settings { intensity: 1.0, structure: 0.5, tone: 0.5, skin: 0.5, model: 2, preset: 2, auto_mask: true, build: "fp16".into(), build_named: false, feature: None };
        let texture = |format, state| {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(SIZE[0]),
                Height: SIZE[1],
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            unsafe { device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.unwrap();
            made.unwrap()
        };
        let buffer = |kind, state| {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: u64::from(SIZE[0] * 8 * SIZE[1]),
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            unsafe { device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.unwrap();
            made.unwrap()
        };
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let color = texture(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_STATE_COPY_DEST);
        let output = texture(DXGI_FORMAT_R16G16B16A16_FLOAT, write);
        let depth = texture(DXGI_FORMAT_R32_FLOAT, read);
        let vectors = texture(DXGI_FORMAT_R16G16_FLOAT, read);
        let (up, back) = (buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ), buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST));
        const MOST: f32 = 8.0;
        /// The channels each quarter of the height has light in.
        const BANDS: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        unsafe {
            let mut at = std::ptr::null_mut();
            up.Map(0, None, Some(&mut at)).unwrap();
            for y in 0..SIZE[1] {
                for x in 0..SIZE[0] {
                    let light = (x as f32 + 0.5) / SIZE[0] as f32 * MOST;
                    let [r, g, b] = BANDS[(y * 4 / SIZE[1]) as usize].map(|on| crate::primitive::f32_to_half(on * light));
                    at.cast::<[u16; 4]>().add((y * SIZE[0] + x) as usize).write([r, g, b, 0x3C00]);
                }
            }
            up.Unmap(0, None);
        }
        let place = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(resource) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R16G16B16A16_FLOAT, Width: SIZE[0], Height: SIZE[1], Depth: 1, RowPitch: SIZE[0] * 8 },
                },
            },
        };
        let whole = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(resource) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let queue: ID3D12CommandQueue = unsafe { device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }) }.unwrap();
        let run = |record: &mut dyn FnMut(&ID3D12GraphicsCommandList)| unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            record(&list);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            queue.Signal(&fence, 1).unwrap();
            let event = CreateEventW(None, false, false, None).unwrap();
            fence.SetEventOnCompletion(1, event).unwrap();
            WaitForSingleObject(event, INFINITE);
            device.GetDeviceRemovedReason().expect("the device is well");
        };
        let transition = crate::host::transition;
        let mut feature = None;
        run(&mut |list| unsafe {
            list.CopyTextureRegion(&whole(&color), 0, 0, 0, &place(&up), None);
            list.ResourceBarrier(&[transition(&color, D3D12_RESOURCE_STATE_COPY_DEST, read)]);
            let _held = crate::dlss::lock();
            feature = Some(make(ngx, &s, Look::now(&s), list.as_raw(), SIZE, Some(&session)));
        });
        let feature = feature.expect("the list was recorded").unwrap_or_else(|why| panic!("no feature: {why}"));
        let map = Map { params: feature.params as *mut Params, layout: ngx.layout };
        let passes = scale::passes(device).expect("the passes");
        let small = scale::small(device, SIZE, DXGI_FORMAT_R16G16B16A16_FLOAT, true).expect("the model's pictures");
        const FRAMES: u32 = 8;
        const STEPS: u32 = 16;
        // The mean light of each step across, by band, in the band's own channel.
        let answers = [false, true].map(|display| {
            let (shown, given) = if display { (&small.shown, &small.given) } else { (&color, &output) };
            let started = std::time::Instant::now();
            for n in 0..FRAMES {
                let frame = Frame {
                    output: output.as_raw(),
                    hdr: true,
                    depth: depth.as_raw(),
                    vectors: vectors.as_raw(),
                    render: SIZE,
                    upscale: SIZE,
                    vectors_scale: [1.0; 2],
                    jitter: [0.0; 2],
                    reset: n == 0,
                    depth_inverted: true,
                };
                run(&mut |list| unsafe {
                    if display {
                        passes.down(device, list, &color, SIZE, &small, frame.reset);
                    }
                    let _held = crate::dlss::lock();
                    give(&map, &s, Making::OpenNr, &frame, [shown.as_raw(), given.as_raw()], SIZE);
                    let result = session.evaluate(list.as_raw(), feature.handle as *const c_void, map.params);
                    assert!(succeeded(result), "evaluation {n}: {}", result_text(result));
                    if display {
                        passes.lay(device, list, &color, &output, SIZE, &small);
                    }
                });
            }
            eprintln!("openNR, display {display}: {FRAMES} frames of {}x{} in {:.1} ms each, with the waits", SIZE[0], SIZE[1], started.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES));
            run(&mut |list| unsafe {
                list.ResourceBarrier(&[transition(&output, write, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                list.CopyTextureRegion(&place(&back), 0, 0, 0, &whole(&output), None);
                list.ResourceBarrier(&[transition(&output, D3D12_RESOURCE_STATE_COPY_SOURCE, write)]);
            });
            let mut sums = [[0.0f64; STEPS as usize]; 4];
            unsafe {
                let mut at = std::ptr::null_mut();
                back.Map(0, None, Some(&mut at)).unwrap();
                for y in 0..SIZE[1] {
                    for x in 0..SIZE[0] {
                        let pixel = at.cast::<[u16; 4]>().add((y * SIZE[0] + x) as usize).read().map(crate::primitive::half_to_f32);
                        assert!(pixel[..3].iter().all(|v| v.is_finite()), "pixel {x}, {y} is not a number");
                        let band = (y * 4 / SIZE[1]) as usize;
                        sums[band][(x * STEPS / SIZE[0]) as usize] += f64::from(pixel[band.saturating_sub(1)]);
                    }
                }
                back.Unmap(0, None);
            }
            sums.map(|band| band.map(|sum| (sum / f64::from(SIZE[0] / STEPS * SIZE[1] / 4)) as f32))
        });
        drop(feature);
        drop(session);
        let light = |step: usize| (step as f32 + 0.5) / STEPS as f32 * MOST;
        const NAMES: [&str; 4] = ["grey", "red", "green", "blue"];
        for (band, name) in NAMES.into_iter().enumerate() {
            eprintln!("openNR, {name}: light, raw answer, through a display's picture");
            for step in 0..STEPS as usize {
                eprintln!("  {:.2}  {:.3}  {:.3}", light(step), answers[0][band][step], answers[1][band][step]);
            }
        }
        for (name, laid) in NAMES.into_iter().zip(&answers[1]) {
            assert!(laid.windows(2).all(|two| two[1] > two[0]), "{name}: a light went flat, {laid:?}");
            assert!(laid[STEPS as usize - 1] > MOST * 0.5, "{name}: the lights are gone, {laid:?}");
        }
        let changed = answers[1].iter().any(|band| band.iter().enumerate().any(|(step, is)| (is / light(step) - 1.0).abs() > 0.01));
        assert!(changed, "the model changed nothing, so this says nothing of its answer's way back");
    }

    #[test]
    fn strict_opt_in_and_option_parsing() {
        assert!(!parse_enabled(None));
        assert!(!parse_enabled(Some("")));
        assert!(!parse_enabled(Some("0")));
        assert!(!parse_enabled(Some("off")));
        assert!(!parse_enabled(Some("false")));
        for v in ["1", "on", "ON", "true", "True", "yes"] {
            assert!(parse_enabled(Some(v)), "{v}");
        }
        assert_eq!(parse_preset(None), 2);
        assert_eq!(parse_preset(Some("b")), 2);
        assert_eq!(parse_preset(Some("A")), 1);
        assert_eq!(parse_preset(Some("1")), 1);
        assert_eq!(parse_model(None), 2);
        assert_eq!(parse_model(Some("a")), 0);
        assert_eq!(parse_model(Some("B")), 1);
        assert_eq!(parse_model(Some("c")), 2);
        assert_eq!(parse_model(Some("0")), 0);
        assert_eq!(parse_model(Some("9")), 2);
        assert_eq!(["standard", " Natural ", "CINEMATIC", "warm", ""].map(|word| parse_model(Some(word))), [0, 1, 2, 2, 2]);
        for v in [None, Some(""), Some("1"), Some("on")] {
            assert!(parse_encode(v), "{v:?}");
        }
        for v in ["0", "off", "FALSE", " no "] {
            assert!(!parse_encode(Some(v)), "{v}");
        }
        assert!(parse_auto_mask(None));
        assert!(parse_auto_mask(Some("on")));
        assert!(parse_auto_mask(Some("1")));
        assert!(!parse_auto_mask(Some("off")));
        assert!(!parse_auto_mask(Some("0")));
        assert_eq!(resolve_build(None, crate::mfg::Arch::Ada), "fp16");
        assert_eq!(resolve_build(None, crate::mfg::Arch::AmpereTuring), "fp16");
        assert_eq!(resolve_build(Some(""), crate::mfg::Arch::Ada), "fp16");
        assert_eq!(resolve_build(None, crate::mfg::Arch::Blackwell), "standard");
        assert_eq!(resolve_build(None, crate::mfg::Arch::Other), "standard");
        assert_eq!(resolve_build(Some("standard"), crate::mfg::Arch::Ada), "standard");
        assert_eq!(resolve_build(Some("FP16"), crate::mfg::Arch::Blackwell), "fp16");
        assert_eq!(resolve_build(Some(" fp8 "), crate::mfg::Arch::Ada), "fp8");
        assert_eq!(resolve_build(Some("int4"), crate::mfg::Arch::Ada), "standard");
    }

    fn described(way: Making, at_the_present: bool) -> std::collections::BTreeMap<String, crate::dlss::kept::Value> {
        let s = Settings { intensity: 0.75, structure: 0.5, tone: 0.25, skin: 0.5, model: 1, preset: 2, auto_mask: true, build: "standard".into(), build_named: false, feature: None };
        let mut kept = crate::dlss::kept::Kept::new();
        way.describe(&kept.map(), &s, Look::now(&s), [2560, 1440], at_the_present);
        std::mem::take(&mut kept.values)
    }

    #[test]
    fn the_signed_model_is_made_with_all_it_reads_and_the_way_back_is_the_one_of_before() {
        use crate::dlss::kept::Value::{F32, I32, Resource, U32};
        let whole = described(Making::Whole, false);
        let expected = [
            ("CreationNodeMask", U32(1)),
            ("DLSSNR.Enabled", U32(1)),
            ("DLSSNR.Height", U32(1440)),
            ("DLSSNR.Hint.Render.Preset", U32(2)),
            ("DLSSNR.Intensity", F32(0.75)),
            ("DLSSNR.LocalStructureStrength", F32(0.5)),
            ("DLSSNR.LocalToneStrength", F32(0.25)),
            ("DLSSNR.SkinStructureStrength", F32(0.5)),
            ("DLSSNR.Style", U32(1)),
            ("DLSSNR.UICorrection", U32(1)),
            ("DLSSNR.UseAutoMask", U32(1)),
            ("DLSSNR.Width", U32(2560)),
            ("FreeMemOnReleaseFeature", I32(1)),
            ("Height", U32(1440)),
            ("VisibilityNodeMask", U32(1)),
            ("Width", U32(2560)),
        ];
        for (name, value) in expected {
            assert_eq!(whole.get(name), Some(&value), "{name}");
        }
        let none = ["ControlMask", "UI", "UIAlpha", "Backbuffer"].map(|name| format!("DLSSNR.{name}"));
        assert!(none.iter().all(|name| whole.get(name) == Some(&Resource(0))));
        let planes = whole.iter().filter(|(name, _)| name.contains("Subrect")).collect::<Vec<_>>();
        assert!(planes.len() == 12 && planes.iter().all(|(_, value)| **value == U32(0)), "{planes:?}");
        assert_eq!(whole.len(), expected.len() + none.len() + planes.len(), "nothing else is said: {whole:?}");
        // The same model on the finished picture is made alike.
        assert_eq!(whole, described(Making::Whole, true));

        let before = described(Making::AsBefore, false);
        assert_eq!(before.len(), 8, "{before:?}");
        assert_eq!(before.get("DLSSNR.Hint.Render.Preset"), Some(&I32(2)));
        assert!(!before.contains_key("DLSSNR.Enabled") && !before.contains_key("DLSSNR.Style"));
        let before_at_the_present = described(Making::AsBefore, true);
        assert_eq!(before_at_the_present.get("DLSSNR.Style"), Some(&I32(1)));
        assert_eq!(before_at_the_present.len(), whole.len());

        // openNR stays as it was: no look over the upscaler's picture, all of it at the present. It reads the look at every
        // frame (`opennr_reads_the_look_at_every_frame`), so what it is made with makes no difference.
        let open = described(Making::OpenNr, false);
        assert_eq!(open.get("DLSSNR.Hint.Render.Preset"), Some(&I32(2)));
        assert!(open.contains_key("DLSSNR.UICorrection") && !open.contains_key("DLSSNR.Style"));
        assert_eq!(described(Making::OpenNr, true), before_at_the_present);
    }

    #[test]
    fn a_frame_gives_the_whole_model_unsigned_numbers_and_the_others_what_they_had() {
        use crate::dlss::kept::Value::{F32, I32, U32};
        let s = Settings { intensity: 0.75, structure: 0.5, tone: 0.25, skin: 0.5, model: 1, preset: 2, auto_mask: true, build: "standard".into(), build_named: false, feature: None };
        let null = std::ptr::null_mut();
        let frame = Frame { output: null, hdr: false, depth: null, vectors: null, render: [1280, 720], upscale: [2560, 1440], vectors_scale: [2.0, 0.0], jitter: [0.25, 0.0], reset: true, depth_inverted: true };
        let given = |way: Making| {
            let mut kept = crate::dlss::kept::Kept::new();
            give(&kept.map(), &s, way, &frame, [null; 2], [2560, 1440]);
            std::mem::take(&mut kept.values)
        };
        let whole = given(Making::Whole);
        for (name, value) in [("Reset", 1), ("DepthInverted", 1), ("Enabled", 1), ("Style", 1), ("UseAutoMask", 1)] {
            let name = format!("DLSSNR.{name}");
            assert_eq!(whole.get(&name), Some(&U32(value)), "{name}");
            for way in [Making::AsBefore, Making::OpenNr] {
                assert_eq!(given(way).get(&name), Some(&I32(value as i32)), "{name}, {way:?}");
            }
        }
        assert_eq!(whole.get("DLSSNR.MVecScaleX"), Some(&F32(2.0)));
        assert_eq!(whole.get("DLSSNR.MVecScaleY"), Some(&F32(1.0)), "0 is none");
        assert_eq!(whole.get("DLSSNR.ColorSubrectWidth"), Some(&U32(2560)));
        assert_eq!(whole.get("DLSSNR.DepthSubrectWidth"), Some(&U32(1280)));
    }

    /// One that is no number would make NVIDIA's model anew at every frame.
    #[test]
    fn every_strength_read_is_a_number_the_look_can_be_compared_by() {
        for (value, strength) in [(None, 0.5), (Some(" 0.25 "), 0.25), (Some("7"), 1.0), (Some("-1"), 0.0), (Some("inf"), 1.0), (Some("much"), 0.5)] {
            assert_eq!(parse_strength(value, 0.5), strength, "{value:?}");
        }
        for value in ["nan", "NaN", "-nan"] {
            let tone = parse_strength(Some(value), 0.5);
            assert_eq!(tone, 0.5, "{value}");
            let look = Look { intensity: 1.0, structure: 0.5, tone, skin: 0.5, style: 2, auto_mask: true };
            let made = Feature { handle: 0, params: 0, output: [1920, 1080], through: None, way: Making::Whole, look };
            assert!(!made.outdated(look, true), "{value}: the same look");
        }
    }

    #[test]
    fn a_changed_look_outdates_nvidias_model_and_not_opennrs() {
        let look = Look { intensity: 1.0, structure: 0.5, tone: 0.5, skin: 0.5, style: 2, auto_mask: true };
        let made = |way| Feature { handle: 0, params: 0, output: [1920, 1080], through: None, way, look };
        let others = [
            Look { intensity: 0.9, ..look },
            Look { structure: 0.6, ..look },
            Look { tone: 0.0, ..look },
            Look { skin: 0.4, ..look },
            Look { style: 1, ..look },
            Look { auto_mask: false, ..look },
        ];
        for way in [Making::Whole, Making::AsBefore] {
            assert!(!made(way).outdated(look, true), "{way:?}: the same look");
            assert!(others.iter().all(|&other| made(way).outdated(other, true)), "{way:?}");
            assert!(others.iter().all(|&other| !made(way).outdated(other, false)), "{way:?}: SUSPECT_DLSS_NR_REMAKE=0");
        }
        assert!(others.iter().all(|&other| !made(Making::OpenNr).outdated(other, true)));
    }

    #[test]
    fn the_signed_model_falls_back_to_the_way_of_before_and_opennr_has_one_way() {
        assert_eq!(Making::ways(false, true), [Making::Whole, Making::AsBefore]);
        assert_eq!(Making::ways(false, false), [Making::AsBefore]);
        for whole in [true, false] {
            assert_eq!(Making::ways(true, whole), [Making::OpenNr]);
        }
        assert!(Making::Whole.from_capabilities() && Making::OpenNr.from_capabilities());
        assert!(!Making::AsBefore.from_capabilities());
        assert!(parse_create(None) && parse_create(Some("1")) && !parse_create(Some("0")) && !parse_create(Some("off")));
    }

    #[test]
    fn the_models_file_is_named_by_its_path_version_and_signature() {
        assert_eq!(file_said(Some([310, 8, 0, 0]), true), "version 310.8.0.0, with a good signature");
        assert_eq!(file_said(Some([310, 9, 16, 1]), false), "version 310.9.16.1, changed or not signed");
        assert_eq!(file_said(None, false), "of no known version, changed or not signed");
        // A file every process has: its version is Windows' own.
        let (path, version) = loaded_file("kernel32.dll").expect("kernel32 is loaded");
        assert!(path.is_absolute() && path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("kernel32.dll")), "{path:?}");
        assert!(version.is_some_and(|v| v[0] >= 6), "{version:?}");
        assert!(loaded_file("no such file of ours.dll").is_none());
    }

    #[test]
    fn the_log_says_a_picture_again_only_when_it_is_another() {
        let last = Mutex::new(None);
        let full = Picture { output: [2560, 1440], work: [2560, 1440], format: 10, hdr: true, display: true, hdr10: false };
        assert!(news(&last, full) && !news(&last, full) && !news(&last, full));
        for other in [Picture { output: [3840, 2160], ..full }, Picture { work: [1280, 720], ..full }, Picture { hdr10: true, ..full }] {
            assert!(news(&last, other) && !news(&last, other), "{other:?}");
            assert!(news(&last, full), "and back");
        }
    }

    #[test]
    fn an_unset_build_also_looks_in_the_fp16_folder_on_cards_before_blackwell() {
        assert!(!build_named(None));
        assert!(!build_named(Some("")));
        assert!(!build_named(Some("  ")));
        assert!(!build_named(Some("auto")));
        assert!(!build_named(Some("default")));
        assert_eq!(build_folders("standard", false, false), ["standard", "fp16"]);
        assert_eq!(build_folders("fp16", false, false), ["fp16", "standard"]);
    }

    #[test]
    fn a_blackwell_card_or_a_named_build_looks_in_its_own_folder_only() {
        assert_eq!(build_folders("standard", false, true), ["standard"]);
        assert!(build_named(Some("standard")));
        assert!(build_named(Some("FP16")));
        assert_eq!(build_folders("standard", true, false), ["standard"]);
        assert_eq!(build_folders("standard", true, true), ["standard"]);
        assert_eq!(build_folders("fp16", true, false), ["fp16"]);
        assert_eq!(build_folders("fp16", true, true), ["fp16"]);
    }

    #[test]
    fn the_fp16_only_install_is_found_when_no_build_is_named_and_not_when_standard_is() {
        let root = std::env::temp_dir().join(format!("suspect-nr-fp16-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let fp16 = root.join("dlssnr").join("fp16");
        std::fs::create_dir_all(&fp16).unwrap();
        std::fs::write(fp16.join(DLL_NAME), b"stub").unwrap();
        let unset_before_blackwell = build_folders("standard", false, false);
        assert_eq!(find_dll_dir(None, None, Some(&root), &unset_before_blackwell), Some(fp16.clone()));
        assert_eq!(find_dll_dir(None, None, Some(&root), &build_folders("standard", true, false)), None);
        assert_eq!(find_dll_dir(None, None, Some(&root), &build_folders("standard", false, true)), None);

        let standard = root.join("dlssnr").join("standard");
        std::fs::create_dir_all(&standard).unwrap();
        std::fs::write(standard.join(DLL_NAME), b"stub").unwrap();
        assert_eq!(find_dll_dir(None, None, Some(&root), &unset_before_blackwell), Some(standard));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Streamline is told the folders of NVIDIA's models while the device is being made, inside the cell that keeps the
    /// host: one of them that asked for the host there would wait for itself, and the game would hang at its start.
    #[test]
    fn the_folders_streamline_is_told_are_found_without_asking_for_the_device() {
        crate::cardmem::isolated_gpu_test_env(
            concat!(module_path!(), "::the_folders_streamline_is_told_are_found_without_asking_for_the_device"),
            None,
            &[
                ("SUSPECT_DLSS_NR", Some("1")),
                ("SUSPECT_DLSS_NR_ROUTE", None),
                ("SUSPECT_DLSS_NR_BUILD", None),
                ("SUSPECT_FRAME_WARP", Some("ngx")),
            ],
            || {
                assert!(wanted() && !opennr::wanted(), "NVIDIA's own way, the one that looks for a folder");
                let _ = crate::dlss::model_folder();
                let _ = crate::framewarp::ngx_dir();
                let _ = ngx_dir();
                // Also true of a host that could not be made, on a PC without a card.
                assert!(!crate::host::host_started(), "a folder asked for the device");
            },
        );
    }

    #[test]
    fn the_launcher_nr_folder_and_fp8_build_are_found() {
        let os = |v: &str| Some(std::ffi::OsString::from(v));
        assert_eq!(explicit_dir(os("a"), os("b")), Some(PathBuf::from("a")));
        assert_eq!(explicit_dir(os(""), os("b")), Some(PathBuf::from("b")));
        assert_eq!(explicit_dir(None, os("b")), Some(PathBuf::from("b")));
        assert_eq!(explicit_dir(None, os("")), None);

        let root = std::env::temp_dir().join(format!("suspect-nr-fp8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let fp8 = root.join("dlssnr").join("fp8");
        std::fs::create_dir_all(&fp8).unwrap();
        std::fs::write(fp8.join(DLL_NAME), b"stub").unwrap();
        let build = resolve_build(Some("fp8"), crate::mfg::Arch::Blackwell);
        let folders = build_folders(&build, build_named(Some("fp8")), true);
        assert_eq!(folders, ["fp8", "standard"]);
        assert_eq!(find_dll_dir(None, None, Some(&root), &folders), Some(fp8.clone()));
        let launcher = explicit_dir(None, Some(fp8.clone().into_os_string()));
        assert_eq!(find_dll_dir(launcher.as_deref(), None, None, &folders), Some(fp8));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn feature_probing_avoids_latewarp_collision() {
        assert_eq!(feature_candidates(0, None, true), vec![18, 14, 16, 17]);
        assert_eq!(feature_candidates(0, None, false), vec![18, 14, 16, 17, 15]);
        assert_eq!(feature_candidates(0, Some(16), true), vec![16]);
        assert_eq!(feature_candidates(17, None, true), vec![17]);
    }

    #[test]
    fn capabilities_block_missing_driver_or_unavailable_feature() {
        let ok = Capabilities {
            available: Some(1),
            needs_newer_driver: Some(0),
            init_result: Some(1),
            latewarp_available: false,
        };
        assert_eq!(capability_block_reason(ok, false), None);

        let old_drv = Capabilities {
            available: Some(1),
            needs_newer_driver: Some(1),
            init_result: None,
            latewarp_available: false,
        };
        assert!(capability_block_reason(old_drv, false).unwrap().contains("driver"));

        let unavail = Capabilities {
            available: Some(0),
            needs_newer_driver: Some(0),
            init_result: Some(-1160773621),
            latewarp_available: false,
        };
        assert!(capability_block_reason(unavail, false).unwrap().contains("unavailable"));

        let not_found = Capabilities {
            available: Some(0),
            needs_newer_driver: Some(0),
            init_result: Some(-1160773628), // 0xBAD00004 NVSDK_NGX_Result_FAIL_FeatureNotFound
            latewarp_available: false,
        };
        let reason = capability_block_reason(not_found, false).unwrap();
        assert!(reason.contains("0xbad00004") || reason.contains("0xBAD00004"), "{reason}");
        assert!(reason.contains("nvngx_dlssnr.dll"), "{reason}");

        let unreported = Capabilities::default();
        assert!(capability_block_reason(unreported, false).unwrap().contains("does not report"));
        assert_eq!(capability_block_reason(unreported, true), None);
    }

    #[test]
    fn dll_discovery_prefers_build_folder_and_handles_missing_cleanly() {
        let root = std::env::temp_dir().join(format!(
            "suspect-nr-test-{}-{}",
            std::process::id(),
            RUNS.load(Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(find_dll_dir(None, None, Some(&root), &["standard"]), None);

        let dlss = root.join("dlss");
        std::fs::create_dir_all(&dlss).unwrap();
        std::fs::write(dlss.join(DLL_NAME), b"stub").unwrap();
        assert_eq!(find_dll_dir(None, None, Some(&root), &["standard"]), Some(dlss.clone()));

        let fp16 = root.join("dlssnr").join("fp16");
        std::fs::create_dir_all(&fp16).unwrap();
        std::fs::write(fp16.join(DLL_NAME), b"stub").unwrap();
        assert_eq!(find_dll_dir(None, None, Some(&root), &["fp16"]), Some(fp16.clone()));
        assert_eq!(find_dll_dir(None, None, Some(&root), &["standard"]), Some(dlss));

        // Root `dlssnr` beside `bin/` and `bin/dlss-nr-compat` fallback are also discovered.
        let nested_bin = root.join("nested").join("bin");
        let root_nr = root.join("nested").join("dlssnr");
        std::fs::create_dir_all(&nested_bin).unwrap();
        std::fs::create_dir_all(&root_nr).unwrap();
        std::fs::write(root_nr.join(DLL_NAME), b"stub").unwrap();
        assert_eq!(find_dll_dir(None, None, Some(&nested_bin), &["standard"]), Some(root_nr));
        let compat = nested_bin.join("dlss-nr-compat");
        std::fs::create_dir_all(&compat).unwrap();
        std::fs::write(compat.join(DLL_NAME), b"stub").unwrap();
        assert_eq!(find_dll_dir(None, None, Some(&nested_bin), &["standard"]), Some(compat));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn live_override_roundtrip_and_reset() {
        ask(0, Some(0.42));
        assert!((live(0, 0.09) - 0.42).abs() < 1e-6);
        assert_eq!((asked(0), asked(6)), (Some(0.42), None));
        ask(0, Some(f64::NAN));
        assert!((live(0, 0.09) - 0.09).abs() < 1e-6);
        ask(0, None);
        assert!((live(0, 0.09) - 0.09).abs() < 1e-6 && asked(0).is_none());
    }

    #[test]
    fn clear_releases_cached_feature_cleanly() {
        let look = Look { intensity: 1.0, structure: 0.5, tone: 0.5, skin: 0.5, style: 2, auto_mask: true };
        let dummy = Arc::new(Feature { handle: 0, params: 0, output: [1920, 1080], through: None, way: Making::Whole, look });
        *MADE.lock().unwrap_or_else(|e| e.into_inner()) = Some(dummy);
        assert!(MADE.lock().unwrap_or_else(|e| e.into_inner()).is_some());
        clear();
        assert!(MADE.lock().unwrap_or_else(|e| e.into_inner()).is_none());
        // Idempotent when already empty.
        clear();
        assert!(MADE.lock().unwrap_or_else(|e| e.into_inner()).is_none());
        // A model that waited for room is waited for no more: another upscaler's player is not told so.
        *room::SAYS.lock().unwrap() = Some(207);
        assert!(room::too_small() && room::waits());
        clear();
        assert!(!room::waits());
        *room::SAYS.lock().unwrap() = None;
    }
}
