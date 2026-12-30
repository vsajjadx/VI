//! DLSS 5 neural rendering over the finished picture, at the present: the other place it can work
//! (`SUSPECT_DLSS_NR_PLACE=picture`, `[suspect] neural_rendering_place`), in place of the upscaler's picture.
//!
//! The picture has been through the game's exposure, tone mapping and colours by then, so that what the model is shown is
//! what the player sees: nothing is metered and no scene-linear light is guessed at. Its change is laid on the picture the
//! game presents ([`paint`], `present.hlsl`), in SDR and in HDR10, and the rest of the present (the plain copy, every
//! frame generator, our own panels, which are drawn over it) goes on with that one.
//!
//! What it knows and what it does not:
//! - the interface is left as the game drew it where the picture without it is known: as a plane of its own, or as the
//!   copy the frame generators take before it is drawn (`crate::hudless`). A pixel the interface changed keeps the
//!   game's value, so that the scene seen through a translucent panel is the game's too. Where neither is known the model
//!   works over the interface as well;
//! - it needs a new answer of DLSS: a present without one (a map, a menu, a film) is shown as the game made it;
//! - a picture that is neither 8 or 10-bit SDR nor HDR10 is shown as the game made it, and the log says so.
//!
//! After larp-more-better's pull requests 444 (dcastell1) and 704 (LooNiEOG, typewordgorkem), GPL-3.0: where in the
//! present it runs, its 8-bit picture, the resolve and the inputs. They are after Deepy's custom build (based on Funk
//! v1.8.0) and Vodka (GPL-3.0-or-later), and those after work by bangforyourbuck-sudo, somacoder, Git-Uzair, morphberry,
//! Giuseppe Barchetta and Jx275. Ours are the interface kept apart, the pair for the frame generators, openNR, the
//! smaller working sizes, half floats for a picture of 10 bits, black kept black and a list of its own. The camera's
//! jitter is given as NVIDIA's RTX Remix (MIT) gives it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT};
use windows::core::Interface;

use super::scale::{Kit, READS, Seen, groups, texture, work_size};
use super::{Frame, Picture, RUNS, Settings, news, opennr};
use crate::dlss::Ngx;
use crate::dlssfg::Guides;
use crate::host::{Host, HostList, transition};
use crate::resource::HostTexture;

/// The least side of a picture it is run over.
const LEAST: u32 = 64;

const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
/// The states our pictures rest in beside those: the presented one as the title's do, the one without the interface as
/// its copy is made, and the copies of `crate::hudless` as that leaves them.
const SHOWN_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COMMON;
const BARE_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;
const COPY_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;

/// Whether this is the place asked for (`SUSPECT_DLSS_NR_PLACE`, read once): the finished picture and not the upscaler's.
pub(super) fn chosen() -> bool {
    static CHOSEN: OnceLock<bool> = OnceLock::new();
    *CHOSEN.get_or_init(|| parse_place(std::env::var("SUSPECT_DLSS_NR_PLACE").ok().as_deref()))
}

/// Only its own word chooses it.
fn parse_place(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim().eq_ignore_ascii_case("picture"))
}

/// How a presented picture is read and written.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kind {
    /// The format it is seen in, and whether that view decodes its sRGB codes.
    view: DXGI_FORMAT,
    decoded: bool,
    /// The format its codes are written in.
    codes: DXGI_FORMAT,
    /// PQ over BT.2020; else sRGB.
    hdr10: bool,
}

/// The kind of a picture of `format`, `hdr10` saying what the display is sent; `None` for one it is not run over.
fn kind(format: DXGI_FORMAT, hdr10: bool) -> Option<Kind> {
    // DXGI's numbers: R8G8B8A8 (27 without a type, 28, 29 sRGB), B8G8R8A8 (90, 87, 91) and R10G10B10A2 (23, 24).
    let (view, decoded, codes) = match format.0 {
        27 | 28 => (28, false, 28),
        29 => (29, true, 28),
        87 | 90 => (87, false, 87),
        91 => (91, true, 87),
        23 | 24 => (24, false, 24),
        _ => return None,
    };
    (!hdr10 || codes == 24).then_some(Kind { view: DXGI_FORMAT(view), decoded, codes: DXGI_FORMAT(codes), hdr10 })
}

impl Kind {
    /// The format the model is shown this picture in and answers in, both sRGB codes from 0 to 1. 8 bits hold all of an
    /// 8-bit picture. For one of 10 bits they are half floats, as [`super::scale`] has them: in HDR10 one step of 8 bits
    /// near black is some 50 of the picture's 1023, and a smooth night sky came back in bands.
    fn inside(self) -> DXGI_FORMAT {
        if self.codes.0 == 24 { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_R8G8B8A8_UNORM }
    }
}

/// [`kind`] of a whole texture, or why the model is not run over it.
fn kind_of(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC, hdr10: bool) -> Result<Kind, String> {
    let plain = desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.MipLevels == 1
        && desc.DepthOrArraySize == 1
        && desc.SampleDesc.Count == 1
        && !desc.Flags.contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
        && desc.Width >= u64::from(LEAST)
        && desc.Height >= LEAST;
    let what = || format!("{}x{} in format {}, {}", desc.Width, desc.Height, desc.Format.0, if hdr10 { "HDR10" } else { "SDR" });
    let kind = kind(desc.Format, hdr10).filter(|_| plain).ok_or_else(|| format!("no way to read it is known ({})", what()))?;
    if [kind.codes, kind.inside()].into_iter().any(|format| !crate::sharpen::usable(device, format)) {
        return Err(format!("shaders of this card cannot store its format ({})", what()));
    }
    Ok(kind)
}

/// What the game's interface is to the picture.
enum Hud {
    /// This is the same picture without it.
    Apart(Arc<ID3D12Resource>),
    /// It is a plane of its own, laid over the picture later in the present.
    Plane,
    /// It is in the picture, and no other picture is known.
    Within,
}

impl Hud {
    fn apart(&self) -> Option<&Arc<ID3D12Resource>> {
        if let Hud::Apart(bare) = self { Some(bare) } else { None }
    }

    fn text(&self) -> &'static str {
        match self {
            Hud::Apart(_) => "left as the game drew it",
            Hud::Plane => "a plane of its own, laid over the picture later",
            Hud::Within => "in the picture, where the model works over it too",
        }
    }
}

/// What the pictures of [`Pictures`] are made for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    size: [u32; 2],
    work: [u32; 2],
    kind: Kind,
}

/// Ours, one of each: every list that uses them goes to one queue, in the presents' order.
struct Pictures {
    fit: Fit,
    /// What the model is shown and what it gives, at its working size; they rest readable and writable.
    shown: ID3D12Resource,
    given: ID3D12Resource,
    /// The picture that is presented, at the title's size.
    laid: Arc<HostTexture>,
    /// The same without the interface, where a frame generator wants it.
    bare: Option<ID3D12Resource>,
}

fn made(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES) -> Result<ID3D12Resource, String> {
    let made = texture(device, size, format, state).map_err(|e| format!("its pictures of {}x{} could not be made ({e})", size[0], size[1]))?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, &made);
    crate::residency::set_resource(device, &made, crate::residency::Priority::Critical);
    Ok(made)
}

impl Pictures {
    fn new(device: &ID3D12Device, fit: Fit) -> Result<Pictures, String> {
        let laid = made(device, fit.size, fit.kind.codes, SHOWN_REST)?;
        Ok(Pictures {
            fit,
            shown: made(device, fit.work, fit.kind.inside(), READ)?,
            given: made(device, fit.work, fit.kind.inside(), WRITE)?,
            laid: Arc::new(HostTexture::own(laid, SHOWN_REST.0 as u32)),
            bare: None,
        })
    }
}

#[derive(Default)]
struct State {
    pictures: Option<Pictures>,
    /// Lists of our own, closed, and the submission each last flew as: one is used again once that has finished.
    lists: Vec<(HostList, u64)>,
}

static STATE: Mutex<State> = Mutex::new(State { pictures: None, lists: Vec::new() });
/// The dispatch of the upscaler's it last ran over (`crate::dlssfg::guides`); 0: none, or none that counts.
static LAST: AtomicU64 = AtomicU64::new(0);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

impl State {
    /// Has pictures for `fit`, one without the interface among them if `bare`; whether they are new.
    fn fits(&mut self, device: &ID3D12Device, fit: Fit, bare: bool) -> Result<bool, String> {
        let new = self.pictures.as_ref().is_none_or(|p| p.fit != fit);
        if new {
            // The lists go too: each holds what it last used, the old model's memory with it, until it is used again.
            retire(std::mem::take(self));
        }
        let pictures = match &mut self.pictures {
            Some(pictures) => pictures,
            none => none.insert(Pictures::new(device, fit)?),
        };
        if bare && pictures.bare.is_none() {
            pictures.bare = Some(made(device, fit.size, fit.kind.codes, BARE_REST)?);
        }
        Ok(new)
    }

    /// The place of a list that nothing runs any more, made if there is none. None of those keeps what it used: the
    /// copies of `crate::hudless` and of the depth are few.
    fn free_list(&mut self, host: &Host) -> Option<usize> {
        let finished = crate::host::finished();
        for (list, _) in self.lists.iter().filter(|(list, flown)| *flown <= finished && !list.released()) {
            list.release();
        }
        self.lists.iter().position(|(_, flown)| *flown <= finished).or_else(|| {
            self.lists.push((host.new_closed_list().ok()?, 0));
            Some(self.lists.len() - 1)
        })
    }
}

fn retire(old: State) {
    if old.pictures.is_some() || !old.lists.is_empty() {
        crate::host::retire(old);
    }
}

/// Lets go of all of it once nothing in flight uses it. The next frame starts the model's memory anew.
pub(super) fn clear() {
    LAST.store(0, Relaxed);
    let old = std::mem::take(&mut *state());
    retire(old);
}

/// Whether there is anything.
#[cfg(test)]
pub(super) fn kept() -> bool {
    let state = state();
    state.pictures.is_some() || !state.lists.is_empty()
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Constants {
    lay: u32,
    full: [u32; 2],
    work: [u32; 2],
    hdr10: u32,
    decoded: u32,
    apart: u32,
    white: f32,
    lights: f32,
}

/// The passes of `present.hlsl`, which live as long as the process.
struct Passes {
    kit: Kit,
    pipeline: ID3D12PipelineState,
}

impl Passes {
    fn new(device: &ID3D12Device) -> windows::core::Result<Passes> {
        let kit = Kit::new(device, (size_of::<Constants>() / 4) as u32)?;
        let pipeline = kit.pipeline(device, include_str!("present.hlsl"), windows::core::s!("main"))?;
        Ok(Passes { kit, pipeline })
    }

    /// One pass, over all of `groups_of`.
    ///
    /// # Safety
    /// As [`Kit::dispatch`].
    unsafe fn run(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, read: [Option<Seen>; READS], out: Seen, constants: Constants, groups_of: [u32; 2]) {
        // SAFETY: the caller's.
        unsafe { self.kit.dispatch(device, list, &self.pipeline, read, out, &constants, groups(groups_of)) };
    }
}

fn passes(device: &ID3D12Device) -> Result<&'static Passes, String> {
    static PASSES: OnceLock<Result<Passes, String>> = OnceLock::new();
    PASSES.get_or_init(|| Passes::new(device).map_err(|e| format!("its shader passes could not be made ({e})"))).as_ref().map_err(Clone::clone)
}

/// Builds the passes on a thread of its own when an upscaler is made; the first frame would wait for them.
pub(super) fn prewarm_in_background() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Relaxed) {
        return;
    }
    let build = || {
        if let Some(host) = crate::host::host_if_initialized() {
            // Why it failed is said on the first frame, which finds the same.
            let _ = passes(&host.device);
        }
    };
    let _ = std::thread::Builder::new().name("suspect-nr-prewarm".into()).spawn(build);
}

/// The model over `shown`, the picture the title presents, on a list of its own sent ahead of the present's: the picture to
/// present in its place, or `None`, and then the title's stays as it is. `planes`: the title lays its interface over it as
/// planes of their own. `raw`: the present is one that reads the title's own picture back.
pub(crate) fn paint(host: &Host, shown: &HostTexture, planes: bool, raw: bool) -> Option<Arc<HostTexture>> {
    // The upscaler may be another than when this was last looked at: the copies are made only for one the model runs with.
    crate::hudless::follow_the_model();
    with_interface(shown, planes, |interface| {
        if raw || !super::reads_the_present() {
            return None;
        }
        let guides = crate::dlssfg::guides(LAST.load(Relaxed))?;
        painted(host, crate::dlss::ngx()?, shown, interface, &guides)
    })
}

/// `run` with what is known of the interface in `shown`, a picture about to be presented. What was known goes back to the
/// frame generators where `run` gives no other picture.
fn with_interface(shown: &HostTexture, planes: bool, run: impl FnOnce(Hud) -> Option<Arc<HostTexture>>) -> Option<Arc<HostTexture>> {
    // Taken at every present, whether the model runs or not: one left behind would be taken for a later frame's.
    let bare = crate::hudless::presented(&shown.texture);
    let laid = run(match &bare {
        _ if planes => Hud::Plane,
        Some(bare) => Hud::Apart(bare.clone()),
        None => Hud::Within,
    });
    if laid.is_none()
        && let Some(bare) = bare
    {
        crate::hudless::put_back(&shown.texture, bare);
    }
    laid
}

/// [`over`], and what follows where it cannot be: the model is off for the run and all of this goes.
fn painted(host: &Host, ngx: &Ngx, shown: &HostTexture, interface: Hud, guides: &Guides) -> Option<Arc<HostTexture>> {
    if !super::on_the_picture() {
        return None;
    }
    match over(host, ngx, super::settings()?, shown, interface, guides) {
        Ok(laid) => laid,
        Err(why) => {
            super::give_up(why);
            super::clear();
            crate::hudless::update_wanted();
            None
        }
    }
}

/// `Ok(None)`: not over this picture. An error ends it for the run.
fn over(host: &Host, ngx: &Ngx, s: &Settings, shown: &HostTexture, interface: Hud, guides: &Guides) -> Result<Option<Arc<HostTexture>>, String> {
    if let Some(why) = super::no_model(s) {
        return Err(why);
    }
    // SAFETY: plain queries of a live device and texture.
    let desc = unsafe {
        if host.device.GetDeviceRemovedReason().is_err() {
            return Ok(None);
        }
        shown.texture.GetDesc()
    };
    let kind = match kind_of(&host.device, &desc, crate::hdr::hdr_active()) {
        Ok(kind) => kind,
        Err(why) => {
            passed_by(why);
            return Ok(None);
        }
    };
    let size = [desc.Width as u32, desc.Height];
    let fit = Fit { size, work: work_size(size, super::scale::now()), kind };
    let through = if opennr::wanted() {
        match opennr::session(&host.device, ngx, fit.work)? {
            Some(session) => Some(session),
            // It waits or is paused.
            None => return Ok(None),
        }
    } else {
        None
    };
    if super::waits_for_room(fit.work, through.as_ref()) {
        return Ok(None);
    }
    let passes = passes(&host.device)?;
    // Of another size it is no picture of this one.
    let interface = match interface {
        Hud::Apart(bare) if !same_shape(&bare, size, kind.codes) => Hud::Within,
        interface => interface,
    };
    let pair = interface.apart().is_some() && crate::hudless::for_generators();
    let mut state = state();
    let new = state.fits(&host.device, fit, pair)?;
    let Some(at) = state.free_list(host) else { return Ok(None) };
    let state = &mut *state;
    let (Some(pictures), (list, flown)) = (&state.pictures, &mut state.lists[at]) else { return Ok(None) };
    list.reset();
    list.mark_work();
    let recorded = record(host, passes, list, ngx, s, shown, &interface, guides, pictures, through.as_ref(), new, pair);
    list.close();
    #[cfg(test)]
    if host.debug_layer() {
        // Sending the list empties the messages into the log.
        assert_eq!(host.log_messages(), None, "the debug layer's first error");
    }
    // A list whose evaluation was refused is never sent, and the title's picture has not been touched.
    let recorded = recorded?;
    *flown = if crate::host::late() {
        host.execute_own(list)
    } else {
        host.execute(&[list]);
        0
    };
    if let Some(copy) = recorded.copy {
        crate::hudless::stands_in(&pictures.laid.texture, copy);
    }
    LAST.store(guides.serial, Relaxed);
    said(fit, desc.Format, &interface, guides, recorded.reset);
    Ok(Some(pictures.laid.clone()))
}

/// Whether `texture` has `size` and `format`.
fn same_shape(texture: &ID3D12Resource, size: [u32; 2], format: DXGI_FORMAT) -> bool {
    // SAFETY: a plain query of a live texture.
    let desc = unsafe { texture.GetDesc() };
    [desc.Width, u64::from(desc.Height)] == size.map(u64::from) && desc.Format == format
}

/// What [`record`] leaves for after the list is sent.
struct Recorded {
    /// The colour without the interface that goes with the picture.
    copy: Option<Arc<ID3D12Resource>>,
    reset: bool,
}

/// All of it on `list`, which is open. `new`: the pictures are; `pair`: the frame generators get the picture without the
/// interface too.
#[allow(clippy::too_many_arguments)]
fn record(
    host: &Host,
    passes: &Passes,
    list: &HostList,
    ngx: &Ngx,
    s: &Settings,
    shown: &HostTexture,
    interface: &Hud,
    guides: &Guides,
    pictures: &Pictures,
    through: Option<&Arc<opennr::Session>>,
    new: bool,
    pair: bool,
) -> Result<Recorded, String> {
    let (l, device) = (&list.list, &host.device);
    let Fit { size, work, kind } = pictures.fit;
    crate::cardzones::own(list, "layer: DLSS 5 neural rendering");
    let Some((feature, fresh)) = super::feature(ngx, s, list, work, through) else {
        return Err(super::GIVEN_UP.get().cloned().unwrap_or_default());
    };
    let bare = interface.apart();
    let picture: Seen = (&shown.texture, kind.view);
    let without: Option<Seen> = bare.map(|bare| (&**bare, kind.codes));
    let constants = Constants {
        lay: 0,
        full: size,
        work,
        hdr10: u32::from(kind.hdr10),
        decoded: u32::from(kind.decoded),
        apart: 0,
        white: crate::tonemap::scene_white(),
        lights: super::scale::lights(),
    };
    let model: [Seen; 2] = [(&pictures.shown, kind.inside()), (&pictures.given, kind.inside())];
    let laid = &pictures.laid.texture;
    let (there, back) = crate::barriers::bracket(shown, crate::barriers::ACCESS_SHADER_RESOURCE);
    crate::barriers::record_textures(l, &there);
    // SAFETY: an open list; every picture lives until it has run (kept below) and is in the state each barrier names.
    unsafe {
        if let Some(bare) = bare {
            l.ResourceBarrier(&[transition(bare, COPY_REST, READ)]);
        }
        l.ResourceBarrier(&[transition(&pictures.shown, READ, WRITE)]);
        let (seen, decoded) = without.map_or((picture, constants.decoded), |without| (without, 0));
        passes.run(device, l, [Some(seen), None, None, None], model[0], Constants { decoded, ..constants }, work);
        l.ResourceBarrier(&[transition(&pictures.shown, WRITE, READ)]);
    }
    let reset = guides.reset || fresh || new;
    let frame = Frame {
        output: std::ptr::null_mut(),
        hdr: false,
        depth: guides.depth.as_raw(),
        vectors: guides.vectors.as_raw(),
        render: guides.render,
        upscale: size,
        vectors_scale: guides.vectors_scale,
        // The finished picture has none, but the depth and the vectors are of the frame that was drawn with it.
        jitter: guides.jitter,
        reset,
        depth_inverted: guides.depth_inverted,
    };
    let result = super::evaluate(ngx, s, list, &feature, &frame, [pictures.shown.as_raw(), pictures.given.as_raw()], work, |map| {
        map.set_u32(c"DLSSNR.MVecSubrectWidth", guides.vectors_size[0]);
        map.set_u32(c"DLSSNR.MVecSubrectHeight", guides.vectors_size[1]);
    });
    if !crate::dlss::succeeded(result) {
        return Err(format!("evaluation failed ({})", crate::dlss::result_text(result)));
    }
    let mut copy = None;
    // SAFETY: as above.
    unsafe {
        l.ResourceBarrier(&[transition(&pictures.given, WRITE, READ), transition(laid, SHOWN_REST, WRITE)]);
        let lay = Constants { lay: 1, ..constants };
        let reads = [Some(picture), Some(model[0]), Some(model[1]), without];
        passes.run(device, l, reads, (laid, kind.codes), Constants { apart: u32::from(bare.is_some()), ..lay }, size);
        l.ResourceBarrier(&[transition(laid, WRITE, SHOWN_REST)]);
        if let Some(ours) = pictures.bare.as_ref().filter(|_| pair) {
            // A generator compares the two to find the interface: the scene has to be the same in both.
            l.ResourceBarrier(&[transition(ours, BARE_REST, WRITE)]);
            passes.run(device, l, [without, Some(model[0]), Some(model[1]), None], (ours, kind.codes), Constants { decoded: 0, ..lay }, size);
            l.ResourceBarrier(&[transition(ours, WRITE, BARE_REST)]);
            copy = crate::hudless::stand_in(list, laid, ours);
            list.keep(ours);
        }
        l.ResourceBarrier(&[transition(&pictures.given, READ, WRITE)]);
        if let Some(bare) = bare {
            l.ResourceBarrier(&[transition(bare, READ, COPY_REST)]);
        }
    }
    crate::barriers::record_textures(l, &back);
    for kept in [&shown.texture, &pictures.shown, &pictures.given, laid] {
        list.keep(kept);
    }
    if let Some(bare) = bare {
        list.hold(Box::new(bare.clone()));
    }
    list.hold(Box::new(guides.keep.clone()));
    list.hold(Box::new(feature));
    Ok(Recorded { copy, reset })
}

/// Says why the model is not run over a picture, once for each reason that follows another.
fn passed_by(why: String) {
    static SAID: Mutex<Option<String>> = Mutex::new(None);
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.as_ref() != Some(&why) {
        tracing::warn!("DLSS 5 neural rendering: the finished picture is shown as the game made it: {why}");
        *said = Some(why);
    }
}

/// Counts a frame, and says what the first one of each picture was.
fn said(fit: Fit, format: DXGI_FORMAT, interface: &Hud, guides: &Guides, reset: bool) {
    let Fit { size, work, kind } = fit;
    crate::running::saw(crate::running::Work::Rendered);
    let first = RUNS.fetch_add(1, Relaxed) == 0;
    static SAID: Mutex<Option<Picture>> = Mutex::new(None);
    static INTERFACES: AtomicU32 = AtomicU32::new(0);
    let bit = match interface {
        Hud::Apart(_) => 1,
        Hud::Plane => 2,
        Hud::Within => 4,
    };
    let seen = INTERFACES.fetch_or(bit, Relaxed) & bit != 0;
    if news(&SAID, Picture { output: size, work, format: format.0, hdr: false, display: true, hdr10: kind.hdr10 }) {
        let generated = if crate::slfg::live() {
            "Streamline"
        } else if crate::xefg::presents() {
            "XeSS"
        } else {
            crate::dlssfg::running().map_or("off", crate::dlssfg::Generator::name)
        };
        tracing::info!(
            place = "the finished picture",
            output = format_args!("{}x{}", size[0], size[1]),
            works_at = format_args!("{}x{}", work[0], work[1]),
            render = format_args!("{}x{}", guides.render[0], guides.render[1]),
            picture_format = format.0,
            picture_space = if kind.hdr10 { "HDR10: PQ, BT.2020" } else { "SDR: sRGB" },
            paper_white = kind.hdr10.then(crate::tonemap::scene_white),
            upscaler = crate::dlss::answering_name(),
            upscaled = ?crate::dlss::dispatched_sizes().map(|[_, _, width, height]| [width, height]),
            shown_format = kind.inside().0,
            shown_space = "display sRGB 0..1",
            answer = "only the change, laid on the picture",
            interface = interface.text(),
            frame_generation = generated,
            route = if opennr::wanted() { "opennr" } else { "nvidia" },
            creation = ?super::made_as(),
            reset,
            "DLSS 5 neural rendering: first frame evaluated{}",
            if first { "" } else { " with this picture" }
        );
    } else if !seen {
        tracing::info!(interface = interface.text(), "DLSS 5 neural rendering: the game's interface, first seen this way");
    }
}

#[cfg(test)]
mod tests;
