//! What DLSS 5 neural rendering is shown, and how its answer gets back (`scale.hlsl`), in two parts:
//!
//! - the picture: the title's is scene-linear where the model runs, and the model works on one as a display shows it, 0
//!   to 1. It is shown that, metered on the card, and only what it changed is laid on the title's light;
//! - the size it works at (`[suspect] neural_rendering_scale`): at 75, 50 or 25 % of each side it is shown a smaller
//!   picture. The card's work and the model's memory fall with the size, and so does the model's fine detail; the
//!   picture keeps its own.
//!
//! At 100 % of a picture that is not scene-linear nothing of this runs.
//!
//! After VIctory Suspect 1.x's `dlss::nr` (GPL-3.0-or-later; resolution scaling by Jx275), which ran on the finished
//! picture at the present.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32_FLOAT, DXGI_SAMPLE_DESC};

/// The most a pixel's light is raised by the model's change: a highlight in a part it brightened as a whole.
const MOST: f32 = 2.0;
/// The least of each channel of a light the model's change leaves, as a part (`keep_lights` of the two shaders).
const LEAST_KEPT: f32 = 0.95;
/// The display's picture for the model and its answer: sRGB codes from 0 to 1 in half floats, as NVIDIA's RTX Remix
/// gives and takes them. In 8 bits a step of the answer is up to 3 % of the light, which shows as bands in a glow.
const DISPLAY: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
/// The parts of each side offered, the largest first.
const SCALES: [f32; 4] = [1.0, 0.75, 0.5, 0.25];

/// The state each picture rests in: what the model reads (so does the metered light), and what it writes.
const SHOWN_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const GIVEN_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

static ASKED: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
/// The smaller pictures could not be made: full size for the rest of the run.
static BROKEN: AtomicBool = AtomicBool::new(false);

/// What the shaders keep of a light the model darkens, here and in [`super::present`]; 0 keeps nothing of it
/// (`SUSPECT_DLSS_NR_LIGHTS=0`, read once).
pub(super) fn lights() -> f32 {
    static KEPT: OnceLock<f32> = OnceLock::new();
    *KEPT.get_or_init(|| {
        let kept = lights_kept(std::env::var("SUSPECT_DLSS_NR_LIGHTS").ok().as_deref());
        tracing::info!(kept, "DLSS 5 neural rendering: the least of a light that is left when its model darkens one (SUSPECT_DLSS_NR_LIGHTS)");
        kept
    })
}

/// On unless it is switched off.
fn lights_kept(value: Option<&str>) -> f32 {
    let off = value.is_some_and(|v| ["0", "off", "false", "no"].iter().any(|no| v.trim().eq_ignore_ascii_case(no)));
    if off { 0.0 } else { LEAST_KEPT }
}

/// The working size from now on, each side as a part of the picture's; `None`: all of it. The nearest one offered.
pub fn ask(scale: Option<f64>) {
    let wanted = scale.filter(|v| v.is_finite()).map_or(1.0, |v| v as f32);
    let nearest = SCALES.into_iter().min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs())).unwrap_or(1.0);
    ASKED.store(nearest.to_bits(), Relaxed);
}

/// What a model is made for, which follows the asked one once that has stood for a moment: another is a model feature of
/// its own, made anew.
pub(super) struct Settled<T> {
    applied: T,
    pending: Option<(T, Instant)>,
}

impl<T: Copy + PartialEq> Settled<T> {
    pub(super) const fn new(applied: T) -> Self {
        Settled { applied, pending: None }
    }

    pub(super) fn follow(&mut self, asked: T, now: Instant) -> T {
        const WAIT: Duration = Duration::from_millis(250);
        match self.pending {
            _ if asked == self.applied => self.pending = None,
            Some((value, since)) if value == asked => {
                if now.duration_since(since) >= WAIT {
                    self.applied = asked;
                    self.pending = None;
                }
            }
            _ => self.pending = Some((asked, now)),
        }
        self.applied
    }
}

/// The scale this frame works at.
pub(super) fn now() -> f32 {
    static SETTLED: Mutex<Option<Settled<f32>>> = Mutex::new(None);
    if BROKEN.load(Relaxed) {
        return 1.0;
    }
    let asked = f32::from_bits(ASKED.load(Relaxed));
    let mut settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    settled.get_or_insert(Settled::new(asked)).follow(asked, Instant::now())
}

/// The model's working size for a picture of `size`: even, and at least 64 pixels a side.
pub(super) fn work_size(size: [u32; 2], scale: f32) -> [u32; 2] {
    if scale >= 1.0 {
        return size;
    }
    size.map(|side| (((side as f32 * scale).round() as u32) & !1).clamp(64.min(side), side))
}

/// The title's own picture could not be made smaller: from the next frame on the model works on all of it.
pub(super) fn broken(why: &str) {
    if !BROKEN.swap(true, Relaxed) {
        tracing::warn!("DLSS 5 neural rendering: no smaller working size for the rest of the run: {why}");
    }
}

/// The model's own pictures, at its working size.
#[derive(Clone)]
pub(super) struct Small {
    pub(super) shown: ID3D12Resource,
    pub(super) given: ID3D12Resource,
    /// The metered light, one pixel, kept from frame to frame; there where the model is shown a display's picture.
    pub(super) light: Option<ID3D12Resource>,
    size: [u32; 2],
    /// The format of the title's picture, and of `shown` and `given`.
    picture: DXGI_FORMAT,
    pub(super) inside: DXGI_FORMAT,
}

static SMALL: Mutex<Option<Small>> = Mutex::new(None);

/// The model's pictures for this working size and the title's format, made when either changes; `display`: they hold a
/// display's picture. Why not, when they cannot be.
pub(super) fn small(device: &ID3D12Device, size: [u32; 2], picture: DXGI_FORMAT, display: bool) -> Result<Small, String> {
    let mut slot = SMALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(small) = slot.as_ref().filter(|small| small.serves(size, picture, display)) {
        return Ok(small.clone());
    }
    let small = pictures(device, size, picture, display)?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    for made in [&small.shown, &small.given].into_iter().chain(&small.light) {
        crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, made);
        crate::residency::set_resource(device, made, crate::residency::Priority::Critical);
    }
    tracing::info!(size = format_args!("{}x{}", size[0], size[1]), format = small.inside.0, "DLSS 5 neural rendering: the model's own pictures");
    if let Some(old) = slot.replace(small.clone()) {
        crate::host::retire(old);
    }
    Ok(small)
}

/// Whether there are any.
#[cfg(test)]
pub(super) fn kept() -> bool {
    SMALL.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Makes what [`small`] keeps.
fn pictures(device: &ID3D12Device, size: [u32; 2], picture: DXGI_FORMAT, display: bool) -> Result<Small, String> {
    let inside = if display { DISPLAY } else { picture };
    if let Some(bad) = [picture, inside].into_iter().find(|&format| !crate::sharpen::usable(device, format)) {
        return Err(format!("shaders cannot sample and store the format {}", bad.0));
    }
    let make = |size: [u32; 2], format, state| {
        texture(device, size, format, state).map_err(|e| format!("its pictures of {}x{} ({e})", size[0], size[1]))
    };
    Ok(Small {
        shown: make(size, inside, SHOWN_REST)?,
        given: make(size, inside, GIVEN_REST)?,
        // Made as zero, which is "nothing read yet".
        light: if display { Some(make([1, 1], DXGI_FORMAT_R32_FLOAT, SHOWN_REST)?) } else { None },
        size,
        picture,
        inside,
    })
}

/// Lets go of them: with the model's feature, once the upscaler is gone, or when the model stops for the run. Lists in
/// flight keep what they use.
pub(super) fn clear() {
    if let Some(old) = SMALL.lock().unwrap_or_else(|e| e.into_inner()).take() {
        crate::host::retire(old);
    }
}

pub(super) fn texture(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES) -> windows::core::Result<ID3D12Resource> {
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
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation from a live description.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }?;
    made.ok_or_else(windows::core::Error::empty)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Constants {
    lay: u32,
    full: [u32; 2],
    work: [u32; 2],
    most: f32,
    display: u32,
    reset: u32,
    lights: f32,
}

const CONSTANTS: u32 = (size_of::<Constants>() / 4) as u32;
/// What a pass can read.
pub(super) const READS: usize = 4;
/// A pass's views: those, and one to write.
const TABLE: u32 = READS as u32 + 1;
/// Our heap's views, used as a ring: a frame writes three tables at most, which last until its list has run.
const VIEWS: u32 = 64 * TABLE;

/// A picture a pass reads or writes, and the format it is seen in.
pub(super) type Seen<'a> = (&'a ID3D12Resource, DXGI_FORMAT);

/// What compute passes over pictures record with, here and in [`super::present`]: [`READS`] pictures to read, one to
/// write, and constants. It lives as long as the process.
pub(super) struct Kit {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    /// The constants' count, of 32 bits each.
    constants: u32,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Kit {}
// SAFETY: as above.
unsafe impl Sync for Kit {}

/// The passes of `scale.hlsl`.
pub(super) struct Passes {
    kit: Kit,
    /// "down" and "lay".
    pipeline: ID3D12PipelineState,
    meter: ID3D12PipelineState,
}

pub(super) fn passes(device: &ID3D12Device) -> Result<&'static Passes, String> {
    static PASSES: OnceLock<Result<Passes, String>> = OnceLock::new();
    PASSES.get_or_init(|| Passes::new(device).map_err(|e| format!("its shader passes ({e})"))).as_ref().map_err(Clone::clone)
}

impl Kit {
    pub(super) fn new(device: &ID3D12Device, constants: u32) -> windows::core::Result<Kit> {
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: count,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: at,
        };
        // t0 to t3, then u0.
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, READS as u32, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1, READS as u32)];
        let params = [
            crate::host::root_param_constants(0, constants),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: ranges.len() as u32, pDescriptorRanges: ranges.as_ptr() },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        // SAFETY: the descriptions point at live data through each call; plain creations and queries.
        unsafe {
            let mut blob = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob: windows::Win32::Graphics::Direct3D::ID3DBlob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Kit {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                constants,
            })
        }
    }

    /// The compute program `entry` of `source`, for [`Self::dispatch`].
    pub(super) fn pipeline(&self, device: &ID3D12Device, source: &str, entry: windows::core::PCSTR) -> windows::core::Result<ID3D12PipelineState> {
        let code = crate::host::compile(source, entry, windows::core::s!("cs_5_1"))?;
        // SAFETY: a plain creation from our own signature and code, both alive through the call.
        unsafe {
            device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })
        }
    }

    /// One pass of `groups` into `out`: it reads `read` at t0 on.
    ///
    /// # Safety
    /// `list` must be an open list; every picture must live until it has run and allow views of the format beside it,
    /// `read` readable by compute shaders and `out` in the unordered access state. `C`: only values of 32 bits.
    pub(super) unsafe fn dispatch<C: Copy>(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, pipeline: &ID3D12PipelineState, read: [Option<Seen>; READS], out: Seen, constants: &C, groups: [u32; 2]) {
        assert_eq!(size_of::<C>(), self.constants as usize * 4, "the signature's constants");
        let slot = self.next.fetch_add(1, Relaxed) % (VIEWS / TABLE) * TABLE;
        let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.cpu + ((slot + at) * self.step) as usize };
        let srv = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() } },
        };
        let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: out.1,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
        };
        // SAFETY: slots of our heap; live pictures and an open list, by the caller; constants of the signature's count.
        unsafe {
            for (at, read) in (0..).zip(read) {
                // A view with no picture reads as zero, in any format.
                let (picture, format) = read.map_or((None, DISPLAY), |(picture, format)| (Some(picture), format));
                device.CreateShaderResourceView(picture, Some(&srv(format)), cpu(at));
                crate::shows::wrote(cpu(at), picture, "as neural rendering's view of a picture");
            }
            device.CreateUnorderedAccessView(out.0, None::<&ID3D12Resource>, Some(&uav), cpu(TABLE - 1));
            crate::shows::wrote(cpu(TABLE - 1), Some(out.0), "as neural rendering's view of what it writes");
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(pipeline);
            list.SetComputeRoot32BitConstants(0, self.constants, std::ptr::from_ref(constants).cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.gpu + u64::from(slot * self.step) });
            list.Dispatch(groups[0], groups[1], 1);
        }
    }
}

impl Passes {
    fn new(device: &ID3D12Device) -> windows::core::Result<Passes> {
        use windows::core::s;
        let kit = Kit::new(device, CONSTANTS)?;
        let made = |entry| kit.pipeline(device, include_str!("scale.hlsl"), entry);
        let (pipeline, meter) = (made(s!("main"))?, made(s!("meter"))?);
        Ok(Passes { kit, pipeline, meter })
    }

    /// Makes what the model is shown from `picture`, of `full` pixels, readable by compute shaders. `reset`: the light
    /// metered before is not of this picture.
    ///
    /// # Safety
    /// As [`Kit::dispatch`]; the model's pictures at rest, where they are left.
    pub(super) unsafe fn down(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, picture: &ID3D12Resource, full: [u32; 2], small: &Small, reset: bool) {
        let display = u32::from(small.light.is_some());
        let constants = Constants { lay: 0, full, work: small.size, most: MOST, display, reset: u32::from(reset), lights: 0.0 };
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let picture = Some((picture, small.picture));
        // SAFETY: the caller's.
        unsafe {
            if let Some(light) = &small.light {
                list.ResourceBarrier(&[crate::host::transition(light, SHOWN_REST, write)]);
                self.kit.dispatch(device, list, &self.meter, [picture, None, None, None], (light, DXGI_FORMAT_R32_FLOAT), &constants, [1, 1]);
                list.ResourceBarrier(&[crate::host::transition(light, write, SHOWN_REST)]);
            }
            list.ResourceBarrier(&[crate::host::transition(&small.shown, SHOWN_REST, write)]);
            self.kit.dispatch(device, list, &self.pipeline, [picture, None, None, small.gain()], (&small.shown, small.inside), &constants, groups(small.size));
            list.ResourceBarrier(&[crate::host::transition(&small.shown, write, SHOWN_REST)]);
        }
    }

    /// Lays the model's answer on `picture` into `out`, both of `full` pixels.
    ///
    /// # Safety
    /// As [`Self::down`]; `out` in the unordered access state and not `picture`.
    pub(super) unsafe fn lay(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, picture: &ID3D12Resource, out: &ID3D12Resource, full: [u32; 2], small: &Small) {
        // SAFETY: the caller's.
        unsafe { self.lay_keeping(device, list, picture, out, full, small, lights()) };
    }

    /// [`Self::lay`] with `lights` of a light kept.
    ///
    /// # Safety
    /// As there.
    #[allow(clippy::too_many_arguments)]
    unsafe fn lay_keeping(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, picture: &ID3D12Resource, out: &ID3D12Resource, full: [u32; 2], small: &Small, lights: f32) {
        let display = u32::from(small.light.is_some());
        let constants = Constants { lay: 1, full, work: small.size, most: MOST, display, reset: 0, lights };
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let reads = [Some((picture, small.picture)), Some((&small.shown, small.inside)), Some((&small.given, small.inside)), small.gain()];
        // SAFETY: the caller's.
        unsafe {
            list.ResourceBarrier(&[crate::host::transition(&small.given, GIVEN_REST, read)]);
            self.kit.dispatch(device, list, &self.pipeline, reads, (out, small.picture), &constants, groups(full));
            list.ResourceBarrier(&[crate::host::transition(&small.given, read, GIVEN_REST)]);
        }
    }
}

impl Small {
    /// Whether these are what [`small`] is asked for.
    fn serves(&self, size: [u32; 2], picture: DXGI_FORMAT, display: bool) -> bool {
        self.size == size && self.picture == picture && self.light.is_some() == display
    }

    /// The metered light as the passes read it.
    fn gain(&self) -> Option<Seen<'_>> {
        self.light.as_ref().map(|light| (light, DXGI_FORMAT_R32_FLOAT))
    }
}

/// The groups of 8 x 8 that cover `size`.
pub(super) fn groups(size: [u32; 2]) -> [u32; 2] {
    size.map(|side| side.div_ceil(8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lights_are_kept_unless_it_is_switched_off() {
        for on in [None, Some(""), Some("1"), Some("on"), Some("yes")] {
            assert_eq!(lights_kept(on), LEAST_KEPT, "{on:?}");
        }
        for off in ["0", " off ", "FALSE", "no"] {
            assert_eq!(lights_kept(Some(off)), 0.0, "{off}");
        }
    }

    #[test]
    fn the_working_size_is_even_and_never_tiny() {
        assert_eq!(work_size([3840, 2160], 1.0), [3840, 2160]);
        assert_eq!(work_size([3840, 2160], 0.75), [2880, 1620]);
        assert_eq!(work_size([2560, 1440], 0.5), [1280, 720]);
        assert_eq!(work_size([1366, 769], 0.25), [342, 192]);
        assert_eq!(work_size([100, 60], 0.25), [64, 60]);
    }

    #[test]
    fn a_new_scale_waits_until_it_stands() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut settled = Settled::new(1.0);
        assert_eq!(settled.follow(0.5, at(0)), 1.0);
        assert_eq!(settled.follow(0.25, at(200)), 1.0, "changed again: waits anew");
        assert_eq!(settled.follow(0.25, at(440)), 1.0);
        assert_eq!(settled.follow(0.25, at(450)), 0.25);
        assert_eq!(settled.follow(1.0, at(500)), 0.25);
        assert_eq!(settled.follow(0.25, at(900)), 0.25, "taken back: nothing changes");
        assert!(settled.pending.is_none());
    }

    #[test]
    fn the_nearest_scale_offered_is_taken() {
        ask(Some(0.6));
        assert_eq!(f32::from_bits(ASKED.load(Relaxed)), 0.5);
        ask(None);
        assert_eq!(f32::from_bits(ASKED.load(Relaxed)), 1.0);
    }

    /// The passes themselves on Windows' software device (WARP): no card is needed and nothing is shown. Alone and with
    /// `SUSPECT_D3D12_DEBUG=1`, the debug layer must have nothing to say about them.
    mod on_the_device {
        use super::super::*;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_UNKNOWN};
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4};
        use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};

        type Pixel = [f32; 4];
        type Paint<'a> = &'a dyn Fn(u32, u32) -> Pixel;

        /// The picture of the tests that are not about a display's: 32 bits a channel, so that nothing is rounded.
        const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
        /// The title's, as its logs have it.
        const TITLES: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;

        fn buffer(device: &ID3D12Device, kind: D3D12_HEAP_TYPE, bytes: u64) -> ID3D12Resource {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_UNKNOWN,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COPY_DEST };
            let mut made: Option<ID3D12Resource> = None;
            unsafe { device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.unwrap();
            made.unwrap()
        }

        fn stride(format: DXGI_FORMAT) -> u32 {
            match format {
                FORMAT => 16,
                TITLES => 8,
                DXGI_FORMAT_R32_FLOAT => 4,
                other => panic!("format {} is not one of the tests'", other.0),
            }
        }

        fn packed(format: DXGI_FORMAT, pixel: Pixel) -> Vec<u8> {
            let half = |v: f32| if v.is_nan() { 0x7E00 } else { crate::primitive::f32_to_half(v) };
            match format {
                TITLES => pixel.iter().flat_map(|&v| half(v).to_le_bytes()).collect(),
                _ => pixel.iter().flat_map(|v| v.to_le_bytes()).take(stride(format) as usize).collect(),
            }
        }

        fn unpacked(format: DXGI_FORMAT, bytes: &[u8]) -> Pixel {
            let mut pixel = [0.0; 4];
            for (c, v) in pixel.iter_mut().enumerate().take(if format == DXGI_FORMAT_R32_FLOAT { 1 } else { 4 }) {
                *v = match format {
                    TITLES => crate::primitive::half_to_f32(u16::from_le_bytes([bytes[c * 2], bytes[c * 2 + 1]])),
                    _ => f32::from_le_bytes(std::array::from_fn(|i| bytes[c * 4 + i])),
                };
            }
            pixel
        }

        fn whole(resource: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
            D3D12_TEXTURE_COPY_LOCATION {
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            }
        }

        struct Bench {
            device: ID3D12Device,
            queue: ID3D12CommandQueue,
            passes: Passes,
            /// What "lay" keeps of a light.
            lights: f32,
        }

        impl Bench {
            fn new() -> Bench {
                suspect_core::logging::init();
                static LAYER: std::sync::Once = std::sync::Once::new();
                LAYER.call_once(|| {
                    if crate::host::d3d12_debug_on() {
                        let mut layer: Option<ID3D12Debug> = None;
                        unsafe { D3D12GetDebugInterface(&mut layer) }.expect("the debug layer");
                        unsafe { layer.expect("the debug layer").EnableDebugLayer() };
                    }
                });
                let mut device: Option<ID3D12Device> = None;
                let queue = unsafe {
                    let factory = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
                    let warp: IDXGIAdapter = factory.EnumWarpAdapter().expect("Windows' software device");
                    D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
                    let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() };
                    device.as_ref().unwrap().CreateCommandQueue(&desc).unwrap()
                };
                let device = device.unwrap();
                let passes = Passes::new(&device).expect("the passes");
                Bench { device, queue, passes, lights: LEAST_KEPT }
            }

            fn run(&self, record: &dyn Fn(&ID3D12GraphicsCommandList)) {
                let device = &self.device;
                unsafe {
                    let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                    let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
                    record(&list);
                    list.Close().unwrap();
                    self.queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(&list).unwrap())]);
                    let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
                    self.queue.Signal(&fence, 1).unwrap();
                    let event = CreateEventW(None, false, false, None).unwrap();
                    fence.SetEventOnCompletion(1, event).unwrap();
                    WaitForSingleObject(event, INFINITE);
                    device.GetDeviceRemovedReason().expect("the device is well");
                    if crate::host::d3d12_debug_on() {
                        let queue: ID3D12InfoQueue = windows::core::Interface::cast(device).expect("the debug layer's messages");
                        assert_eq!(queue.GetNumStoredMessages(), 0, "the debug layer's messages");
                    }
                }
            }

            /// `texture`'s size, format and a buffer's place that holds it, rows to 256 bytes.
            fn placed(&self, texture: &ID3D12Resource, buffer: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
                let ([width, height], format, pitch) = shape(texture);
                D3D12_TEXTURE_COPY_LOCATION {
                    pResource: unsafe { std::mem::transmute_copy(buffer) },
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: width, Height: height, Depth: 1, RowPitch: pitch },
                        },
                    },
                }
            }

            /// Fills a texture that rests in `rest`.
            fn fill(&self, texture: &ID3D12Resource, rest: D3D12_RESOURCE_STATES, pixel: Paint) {
                let ([width, height], format, pitch) = shape(texture);
                let from = buffer(&self.device, D3D12_HEAP_TYPE_UPLOAD, u64::from(pitch * height));
                unsafe {
                    let mut at = std::ptr::null_mut();
                    from.Map(0, None, Some(&mut at)).unwrap();
                    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                        let bytes = packed(format, pixel(x, y));
                        at.cast::<u8>().add((y * pitch + x * stride(format)) as usize).copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                    }
                    from.Unmap(0, None);
                }
                self.run(&|list| unsafe {
                    list.ResourceBarrier(&[crate::host::transition(texture, rest, D3D12_RESOURCE_STATE_COPY_DEST)]);
                    list.CopyTextureRegion(&whole(texture), 0, 0, 0, &self.placed(texture, &from), None);
                    list.ResourceBarrier(&[crate::host::transition(texture, D3D12_RESOURCE_STATE_COPY_DEST, rest)]);
                });
            }

            /// Reads one back.
            fn read(&self, texture: &ID3D12Resource, rest: D3D12_RESOURCE_STATES) -> Vec<Pixel> {
                let ([width, height], format, pitch) = shape(texture);
                let to = buffer(&self.device, D3D12_HEAP_TYPE_READBACK, u64::from(pitch * height));
                self.run(&|list| unsafe {
                    list.ResourceBarrier(&[crate::host::transition(texture, rest, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    list.CopyTextureRegion(&self.placed(texture, &to), 0, 0, 0, &whole(texture), None);
                    list.ResourceBarrier(&[crate::host::transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, rest)]);
                });
                unsafe {
                    let mut at = std::ptr::null_mut();
                    to.Map(0, None, Some(&mut at)).unwrap();
                    let bytes = std::slice::from_raw_parts(at.cast::<u8>(), (pitch * height) as usize);
                    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (y * pitch + x * stride(format)) as usize));
                    let pixels = pixels.map(|i| unpacked(format, &bytes[i..])).collect();
                    to.Unmap(0, None);
                    pixels
                }
            }

            fn picture(&self, size: [u32; 2], format: DXGI_FORMAT, pixel: Paint) -> ID3D12Resource {
                let picture = texture(&self.device, size, format, SHOWN_REST).unwrap();
                self.fill(&picture, SHOWN_REST, pixel);
                picture
            }

            /// `pixel`'s picture through "down", a stand-in for the model that writes `model` of what it was shown, and
            /// "lay". `earlier`: a picture metered before it, whose light is still held.
            fn through(&self, size: [u32; 2], scale: f32, display: bool, earlier: Option<Paint>, pixel: Paint, model: &dyn Fn(Pixel) -> Pixel) -> Run {
                let format = if display { TITLES } else { FORMAT };
                let small = pictures(&self.device, work_size(size, scale), format, display).expect("the model's pictures");
                let down = |picture: &ID3D12Resource, reset| {
                    self.run(&|list| unsafe { self.passes.down(&self.device, list, picture, size, &small, reset) });
                };
                if let Some(earlier) = earlier {
                    down(&self.picture(size, format, earlier), true);
                }
                let picture = self.picture(size, format, pixel);
                down(&picture, earlier.is_none());
                let shown = self.read(&small.shown, SHOWN_REST);
                self.fill(&small.given, GIVEN_REST, &|x, y| model(shown[(y * small.size[0] + x) as usize]));
                let out = texture(&self.device, size, format, D3D12_RESOURCE_STATE_UNORDERED_ACCESS).unwrap();
                self.run(&|list| unsafe { self.passes.lay_keeping(&self.device, list, &picture, &out, size, &small, self.lights) });
                Run {
                    gain: small.light.as_ref().map_or(1.0, |light| self.read(light, SHOWN_REST)[0][0]),
                    picture: self.read(&picture, SHOWN_REST),
                    shown,
                    out: self.read(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                }
            }

            /// What the meter holds after each of these pictures, one after the other.
            fn metered(&self, size: [u32; 2], pictures_and_resets: &[(Paint, bool)]) -> Vec<f32> {
                let small = pictures(&self.device, size, TITLES, true).expect("the model's pictures");
                let light = small.light.as_ref().unwrap();
                pictures_and_resets
                    .iter()
                    .map(|&(pixel, reset)| {
                        let picture = self.picture(size, TITLES, pixel);
                        self.run(&|list| unsafe { self.passes.down(&self.device, list, &picture, size, &small, reset) });
                        self.read(light, SHOWN_REST)[0][0]
                    })
                    .collect()
            }
        }

        /// A texture's size, format and row pitch in a buffer.
        fn shape(texture: &ID3D12Resource) -> ([u32; 2], DXGI_FORMAT, u32) {
            let desc = unsafe { texture.GetDesc() };
            let size = [desc.Width as u32, desc.Height];
            (size, desc.Format, (size[0] * stride(desc.Format)).next_multiple_of(256))
        }

        struct Run {
            gain: f32,
            picture: Vec<Pixel>,
            shown: Vec<Pixel>,
            out: Vec<Pixel>,
        }

        impl Run {
            /// The title's picture came back, all four channels of it.
            fn is_untouched(&self, what: &str) {
                for (i, (was, is)) in self.picture.iter().zip(&self.out).enumerate() {
                    for c in 0..4 {
                        assert!((is[c] - was[c]).abs() <= 1e-3 * was[c].abs(), "{what}: pixel {i}, channel {c}: {} was {}", is[c], was[c]);
                    }
                }
            }
        }

        /// The way of 2.0.0 and 2.0.1 at a part of the size: the title's own values.
        fn through(size: [u32; 2], scale: f32, pixel: impl Fn(u32, u32) -> Pixel, model: impl Fn(Pixel) -> Pixel) -> (Vec<Pixel>, Vec<Pixel>) {
            let run = Bench::new().through(size, scale, false, None, &pixel, &model);
            (run.shown, run.out)
        }

        /// A picture with fine detail, dark to far above white, and a little colour outside BT.709.
        fn detailed(x: u32, y: u32) -> Pixel {
            let checker = if (x + y) % 2 == 0 { 1.0 } else { 0.2 };
            let ramp = x as f32 / 255.0;
            [ramp * checker * 6.0, 0.02 + checker * 0.3, if x % 7 == 0 { -0.01 } else { y as f32 / 200.0 }, 0.5]
        }

        /// The title's light at its widest: 28 stops across, every hue, below zero too, and an alpha of its own.
        fn wide(x: u32, y: u32) -> Pixel {
            let light = 2f32.powf(x as f32 / 255.0 * 27.0 - 14.0);
            let hue = [[1.0, 1.0, 1.0], [1.0, 0.4, 0.1], [0.2, 0.3, 1.0], [0.1, 1.0, -0.05]][(y / 8 % 4) as usize];
            [light * hue[0], light * hue[1], light * hue[2], (y % 5) as f32 * 0.25]
        }

        /// The lamps of the reports and a plain wall, side by side.
        fn lamps(x: u32, _: u32) -> Pixel {
            [[8.0, 3.0, 1.0, 1.0], [1.5, 2.0, 9.0, 1.0], [16.0, 16.0, 16.0, 1.0], [0.2, 0.2, 0.2, 1.0]][(x / 32) as usize]
        }

        /// One grey all over.
        fn flat(light: f32) -> impl Fn(u32, u32) -> Pixel {
            move |_, _| [light, light, light, 1.0]
        }

        /// A model that holds its answer between 0 and 1 and changes nothing else.
        fn cuts(p: Pixel) -> Pixel {
            p.map(|v| v.clamp(0.0, 1.0))
        }

        fn linear(code: f32) -> f32 {
            if code <= 0.04045 { code / 12.92 } else { ((code + 0.055) / 1.055).powf(2.4) }
        }

        fn code(linear: f32) -> f32 {
            let v = linear.clamp(0.0, 1.0);
            if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
        }

        #[test]
        fn a_model_that_changes_nothing_leaves_the_full_picture_with_its_detail() {
            let size = [256, 144];
            for scale in [0.75, 0.5, 0.25] {
                let (_, out) = through(size, scale, detailed, |p| p);
                for (i, pixel) in out.iter().enumerate() {
                    let was = detailed(i as u32 % size[0], i as u32 / size[0]);
                    for c in 0..4 {
                        assert!((pixel[c] - was[c]).abs() <= 1e-3 * was[c].abs().max(1.0), "{scale} at {i}, {c}: {} was {}", pixel[c], was[c]);
                    }
                }
            }
        }

        #[test]
        fn the_model_is_shown_the_mean_of_each_part() {
            // 2x2 and 4x4 blocks of a checkerboard average to its mean.
            for scale in [0.5, 0.25] {
                let (shown, _) = through([256, 144], scale, |x, y| if (x + y) % 2 == 0 { [1.0; 4] } else { [0.0, 0.5, 1.0, 1.0] }, |p| p);
                for pixel in shown {
                    assert!((pixel[0] - 0.5).abs() < 1e-3 && (pixel[1] - 0.75).abs() < 1e-3 && (pixel[2] - 1.0).abs() < 1e-3, "{scale}: {pixel:?}");
                }
            }
        }

        /// Each pixel's light pressed as the shader does it, for a gain.
        fn pressed(pixel: Pixel, gain: f32) -> [f32; 3] {
            let light = [0, 1, 2].map(|c| pixel[c].max(0.0) * gain);
            let most = light.into_iter().fold(0.0, f32::max);
            light.map(|v| v / (most * most + 1.0).sqrt())
        }

        /// Lamps of a pixel each on a dark road. Mixed before they are pressed, they fill the pixels beside them: the
        /// picture shown at 75 and 25 % then has a third more light than the title's.
        #[test]
        fn small_lamps_are_shown_with_their_own_light_at_every_size() {
            let bench = Bench::new();
            let size = [256, 128];
            let road = |x: u32, y: u32| if x % 16 == 0 && y % 16 == 0 { [60.0, 60.0, 60.0, 1.0] } else { [0.02, 0.02, 0.02, 1.0] };
            for scale in SCALES {
                let run = bench.through(size, scale, true, None, &road, &|p| p);
                let is = run.shown.iter().map(|p| linear(p[0])).sum::<f32>() / run.shown.len() as f32;
                let wanted = run.picture.iter().map(|&p| pressed(p, run.gain)[0]).sum::<f32>() / run.picture.len() as f32;
                assert!((is / wanted - 1.0).abs() < 0.02, "{scale}: {is} is shown of {wanted}");
            }
        }

        #[test]
        fn the_models_change_reaches_the_full_picture_and_brightening_is_held() {
            let times = |f: f32| move |p: Pixel| [p[0] * f, p[1] * f, p[2] * f, 1.0];
            let (_, darker) = through([128, 128], 0.5, flat(0.8), times(0.5));
            assert!(darker.iter().all(|p| (p[0] - 0.4).abs() < 1e-3), "{:?}", darker[0]);
            let (_, brighter) = through([128, 128], 0.5, flat(0.8), times(1.5));
            assert!(brighter.iter().all(|p| (p[1] - 1.2).abs() < 1e-3), "{:?}", brighter[0]);
            let (_, held) = through([128, 128], 0.5, flat(0.8), times(10.0));
            assert!(held.iter().all(|p| (p[2] - 1.62).abs() < 1e-3), "{:?}", held[0]);
        }

        #[test]
        fn the_models_pictures_are_half_floats_with_a_pixel_of_light() {
            let bench = Bench::new();
            let small = pictures(&bench.device, [320, 180], TITLES, true).unwrap();
            assert_eq!([&small.shown, &small.given].map(|p| (shape(p).0, shape(p).1.0)), [([320, 180], 10); 2]);
            assert_eq!(small.light.as_ref().map(|p| (shape(p).0, shape(p).1.0)), Some(([1, 1], 41)));
            assert!(small.serves([320, 180], TITLES, true));
            assert!(!small.serves([320, 180], TITLES, false) && !small.serves([160, 90], TITLES, true) && !small.serves([320, 180], FORMAT, true));
            let small = pictures(&bench.device, [320, 180], FORMAT, false).unwrap();
            assert!(small.light.is_none() && small.inside == FORMAT);
        }

        #[test]
        fn pictures_that_cannot_be_made_say_why_and_the_others_can_be_let_go() {
            let bench = Bench::new();
            // BC1: shaders sample it and cannot store to it.
            let why = small(&bench.device, [64, 64], DXGI_FORMAT(71), true).err().expect("no such pictures");
            assert!(why.contains("the format 71"), "{why}");
            assert!(!BROKEN.load(Relaxed), "the size asked for is not given up here");
            assert!(small(&bench.device, [64, 64], TITLES, true).is_ok());
            clear();
            assert!(!kept());
        }

        #[test]
        fn a_display_model_that_changes_nothing_gives_the_titles_light_back_at_any_reading() {
            let bench = Bench::new();
            let (night, glare) = (flat(1e-3), flat(9e3));
            for scale in SCALES {
                let run = bench.through([256, 144], scale, true, None, &wide, &|p| p);
                run.is_untouched(&format!("{scale}, metered"));
                let run = bench.through([256, 144], scale, true, Some(&night), &wide, &|p| p);
                assert!(run.gain > 4.0, "{}", run.gain);
                run.is_untouched(&format!("{scale}, as after a night"));
                let run = bench.through([256, 144], scale, true, Some(&glare), &wide, &|p| p);
                assert!(run.gain < 0.01, "{}", run.gain);
                run.is_untouched(&format!("{scale}, as after a glare"));
            }
        }

        /// The fault of issue 25 and its control: the model's limit at 1 on the raw picture, and on a display's.
        #[test]
        fn a_model_that_cuts_at_one_takes_the_lamps_from_the_raw_picture_and_not_from_a_displays() {
            let bench = Bench::new();
            for scale in SCALES {
                if scale < 1.0 {
                    let run = bench.through([128, 64], scale, false, None, &lamps, &cuts);
                    for x in [16, 48, 80] {
                        let is = run.out[32 * 128 + x];
                        assert!(is[..3].iter().all(|v| (v - 1.0).abs() < 0.01), "{scale}: the raw way shows the fault, {is:?}");
                    }
                }
                let run = bench.through([128, 64], scale, true, None, &lamps, &cuts);
                run.is_untouched(&format!("{scale}"));
            }
        }

        #[test]
        fn the_model_is_shown_a_picture_between_0_and_1_whatever_the_light() {
            let bench = Bench::new();
            let odd = |x: u32, y: u32| match (x, y) {
                (40, 40) => [f32::NAN, 1.0, 1.0, 1.0],
                (90, 40) => [f32::INFINITY, 2.0, 1.0, 1.0],
                (140, 40) => [60_000.0, 60_000.0, 60_000.0, 1.0],
                _ => wide(x, y),
            };
            for scale in SCALES {
                let run = bench.through([256, 144], scale, true, None, &odd, &|p| p);
                for p in &run.shown {
                    assert!(p[..3].iter().all(|v| (0.0..=1.0).contains(v)) && p[3] == 1.0, "{scale}: {p:?}");
                }
                // An infinite light is neither shown as black nor turned into it.
                let infinite = run.out[40 * 256 + 90];
                assert!(infinite[0] == f32::INFINITY && (infinite[1] - 2.0).abs() < 0.01 && (infinite[2] - 1.0).abs() < 0.01, "{scale}: {infinite:?}");
                assert!(run.out[40 * 256 + 40].iter().all(|v| v.is_finite()), "{scale}: no number is given back as one");
                if scale == 1.0 {
                    let shown = run.shown[40 * 256 + 90];
                    assert!(shown[0] > 0.99 && shown[0] > shown[1], "{shown:?}");
                }
            }
            // The hue stays: each channel keeps its part of the brightest one, and white is white.
            let run = bench.through([128, 64], 1.0, true, None, &lamps, &|p| p);
            let [warm, blue, white] = [16, 48, 80].map(|x| run.shown[32 * 128 + x]);
            for (shown, lamp, most) in [(warm, [8.0, 3.0, 1.0], 0), (blue, [1.5, 2.0, 9.0], 2)] {
                for c in 0..3 {
                    let (is, wanted) = (linear(shown[c]) / linear(shown[most]), lamp[c] / lamp[most]);
                    assert!((is / wanted - 1.0).abs() < 0.02, "channel {c} of {lamp:?}: {is}, not {wanted}");
                }
            }
            let light = 16.0 * run.gain;
            let wanted = code(light / (light * light + 1.0).sqrt());
            assert!(white[0] == white[1] && white[1] == white[2] && (white[0] - wanted).abs() < 0.002, "{white:?}, not {wanted}");
        }

        #[test]
        fn an_answer_that_is_no_number_changes_nothing() {
            let run = Bench::new().through([128, 64], 1.0, true, None, &lamps, &|_| [f32::NAN; 4]);
            run.is_untouched("not a number");
        }

        #[test]
        fn a_picture_twice_as_bright_is_shown_the_same() {
            let bench = Bench::new();
            let shown = [0.25, 1.0, 4.0].map(|times: f32| {
                let pixel = |x: u32, y: u32| [0.3, 0.2 + y as f32 / 300.0, x as f32 / 200.0, 1.0].map(|v: f32| v * times);
                bench.through([256, 144], 1.0, true, None, &pixel, &|p| p).shown
            });
            for (i, p) in shown[1].iter().enumerate() {
                for c in 0..3 {
                    assert!((shown[0][i][c] - p[c]).abs() < 1.0 / 255.0 && (shown[2][i][c] - p[c]).abs() < 1.0 / 255.0, "pixel {i}");
                }
            }
        }

        #[test]
        fn a_displays_change_reaches_the_titles_light_and_brightening_is_held() {
            let bench = Bench::new();
            for scale in SCALES {
                for (times, wanted) in [(0.5, 0.421), (1.5, 1.179), (10.0, 1.6)] {
                    let run = bench.through([128, 128], scale, true, None, &flat(0.8), &|p| p.map(|v| code(linear(v) * times)));
                    assert!(run.out.iter().all(|p| (p[0] - wanted).abs() < 0.003), "{scale}, x{times}: {:?}", run.out[0]);
                }
            }
        }

        /// Half of an 8-bit step in the answer: in 8 bits it would be lost, or come back as twice as much.
        #[test]
        fn a_change_finer_than_eight_bits_arrives() {
            let run = Bench::new().through([128, 64], 1.0, true, None, &flat(0.4), &|p| p.map(|v| v + 0.5 / 255.0));
            let shown = run.shown[0][0];
            let wanted = 0.4 * (linear(shown + 0.5 / 255.0) + 0.01) / (linear(shown) + 0.01);
            assert!(wanted > 0.403 && run.out.iter().all(|p| (p[0] - wanted).abs() < 0.001), "{:?}, not {wanted}", run.out[0]);
        }

        #[test]
        fn a_tint_on_a_lamp_does_not_come_back_with_the_lamps_light() {
            // A street at 0.02 with a lamp of 60: the model paints all it sees as white blue, and darkens the rest.
            let street = |x: u32, y: u32| if (60..68).contains(&x) && (28..36).contains(&y) { [60.0, 40.0, 20.0, 1.0] } else { [0.02, 0.02, 0.02, 1.0] };
            let paints = |p: Pixel| if p[0] > 0.9 { [0.4, 0.4, 1.0, 1.0] } else { p.map(|v| v * 0.8) };
            for scale in SCALES {
                let run = Bench::new().through([128, 64], scale, true, None, &street, &paints);
                let (lamp, road) = (run.out[32 * 128 + 64], run.out[32 * 128 + 10]);
                assert!([60.0, 40.0, 20.0].iter().zip(&lamp).all(|(was, is)| (is - was).abs() < 0.05), "{scale}: {lamp:?}");
                assert!(road[0] < 0.016, "{scale}: the rest follows the model, {road:?}");
            }
        }

        /// The picture's own encoding, where the model saw less detail than there is: its change is a factor on light and
        /// 0.05 more, so that the dark lines are not left behind.
        #[test]
        fn a_raw_change_keeps_the_detail_the_model_did_not_see() {
            let lines = |x: u32, _: u32| if x % 2 == 0 { [0.1, 0.1, 0.1, 1.0] } else { [0.3, 0.3, 0.3, 1.0] };
            let run = Bench::new().through([128, 64], 0.5, false, None, &lines, &|_| [0.3, 0.3, 0.3, 1.0]);
            // Shown as 0.2 all over: (light + 0.05) * 0.35 / 0.25 - 0.05.
            for (x, wanted) in [(64, 0.16), (65, 0.44)] {
                let is = run.out[32 * 128 + x][0];
                assert!((is - wanted).abs() < 2e-3, "{is}, not {wanted}");
            }
        }

        /// The brightest lights go back to the title's from 1 to 8 on the metered light: all of the model's change under
        /// it, half of it midway, none above. Without the rule that keeps the lights a model darkens, which acts lower.
        #[test]
        fn a_change_fades_out_from_one_to_eight_times_white() {
            const STREET: f32 = 0.045;
            // Three small lights on a street that is metered to a gain of about 4.
            let lights = [0.9f32, 4.5, 9.0].map(|metered| metered * STREET / 0.18);
            let pixel = |x: u32, y: u32| {
                let light = if (28..32).contains(&y) { [20, 60, 100].iter().position(|&at| (at..at + 4).contains(&x)).map(|at| lights[at]) } else { None };
                let light = light.unwrap_or(STREET);
                [light, light, light, 1.0]
            };
            let bench = Bench { lights: 0.0, ..Bench::new() };
            let run = bench.through([128, 64], 1.0, true, None, &pixel, &|p| p.map(|v| code(linear(v) * 0.5)));
            assert!((run.gain / 4.0 - 1.0).abs() < 0.05, "{}", run.gain);
            for (at, light, all, part) in [(20, lights[0], 0.507, 1.0), (60, lights[1], 0.505, 0.5), (100, lights[2], 0.505, 0.0)] {
                let is = run.out[30 * 128 + at + 1][0] / light;
                let wanted = 1.0 - part * (1.0 - all);
                assert!((is - wanted).abs() < 0.02, "a light of {light}: {is} of it, not {wanted}");
            }
        }

        /// Lamps, a sign and a beacon the model answers with a grey of 160 of 255 keep 95 % of each of their channels; the
        /// street, a lit wall and what the model brightens are its own, to the bit.
        #[test]
        fn a_light_the_model_turns_grey_keeps_its_brightness_and_its_colour() {
            const STREET: f32 = 0.045;
            // On the metered light: a lamp, an orange sign, a red beacon, a brighter lamp, and a wall that is no light.
            let small = [[1.5f32; 3], [2.0, 1.2, 0.2], [1.6, 0.1, 0.05], [3.0; 3], [0.3; 3]];
            let of = |x: u32, y: u32| if (28..32).contains(&y) && x % 24 >= 20 { small.get(x as usize / 24) } else { None };
            let pixel = |x: u32, y: u32| {
                let [r, g, b] = of(x, y).map_or([STREET; 3], |light| light.map(|v| v * STREET / 0.18));
                [r, g, b, 1.0]
            };
            let grey = |p: Pixel| if p[0] > 0.5 { [160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0, 1.0] } else { p.map(|v| v * 0.9) };
            let kept = Bench::new();
            let as_given = Bench { lights: 0.0, ..Bench::new() };
            for scale in SCALES {
                let [with, without] = [&kept, &as_given].map(|bench| bench.through([128, 64], scale, true, None, &pixel, &grey));
                for i in 0..with.out.len() {
                    for c in 0..3 {
                        let (was, is) = (with.picture[i][c], with.out[i][c]);
                        let given = without.out[i][c];
                        let between = is >= given.min(was) * 0.999 && is <= given.max(was) * 1.001;
                        assert!(between, "{scale}: pixel {i}, channel {c}: {is} is not between the model's {given} and {was}");
                        match of(i as u32 % 128, i as u32 / 128) {
                            Some(light) if light[0] > 1.4 => assert!(is >= was * 0.94, "{scale}: channel {c} of {light:?}: {is} of {was}"),
                            _ => assert_eq!(is, without.out[i][c], "{scale}: pixel {i} is the model's"),
                        }
                    }
                }
                if scale == 1.0 {
                    let lamp = 30 * 128 + 21;
                    assert!(without.out[lamp][0] < with.picture[lamp][0] * 0.7, "without it the lamp is dimmed: {:?}", without.out[lamp]);
                }
            }
            let brighter = |p: Pixel| p.map(|v| code(linear(v) * 1.3));
            let [with, without] = [&kept, &as_given].map(|bench| bench.through([128, 64], 1.0, true, None, &pixel, &brighter).out);
            assert!(with == without, "what the model brightens is its own");
        }

        #[test]
        fn a_raw_picture_has_no_level_to_know_a_light_by() {
            let half = |p: Pixel| p.map(|v| v * 0.5);
            let [with, without] = [LEAST_KEPT, 0.0].map(|lights| Bench { lights, ..Bench::new() }.through([128, 64], 0.5, false, None, &lamps, &half).out);
            assert!(with == without);
        }

        /// What the band above leaves: round a white lamp's core its glow takes the tint the model gave it, and no more;
        /// next to none of it with the lights kept.
        #[test]
        fn a_lamps_glow_takes_no_more_tint_than_the_model_gave_it() {
            let lamp = |x: u32, y: u32| {
                let far = ((x as f32 - 64.0).hypot(y as f32 - 32.0) / 4.0).powi(4);
                let light = 0.01 + 60.0 / (1.0 + far);
                [light, light, light, 1.0]
            };
            let paints = |p: Pixel| if p[0] > 0.9 { [p[0] * 0.55, p[1] * 0.6, p[2], 1.0] } else { p };
            let least = linear(0.55 * 0.9) / linear(0.9);
            let [ring, kept] = [0.0, LEAST_KEPT].map(|lights| {
                let run = Bench { lights, ..Bench::new() }.through([128, 64], 1.0, true, None, &lamp, &paints);
                let mut tinted = 0;
                for (was, is) in run.picture.iter().zip(&run.out) {
                    assert!(is[0] / is[2] > least * 0.9, "{is:?} of {was:?}");
                    assert!(is[2] <= was[2] * 1.002, "no light is added: {is:?} of {was:?}");
                    if was[0] * run.gain > 8.0 {
                        assert!((is[0] / is[2] - 1.0).abs() < 1e-3, "the core stays white: {is:?}");
                    }
                    tinted += u32::from(is[0] / is[2] < 0.8);
                }
                tinted
            });
            assert!(ring > 0, "with this model there is a ring; without one the comment in the shader is out of date");
            assert_eq!(kept, 0, "of {ring} pixels without the rule");
        }

        /// The meter's rule again, for a picture of 64 x 64: each of its points is a pixel.
        fn reading(pixel: Paint, was: f32, reset: bool) -> f32 {
            let points = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).map(|(x, y)| pixel(x, y).map(|v| v.max(0.0)));
            let lit: Vec<f32> = points.map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]).filter(|&light| light > 1e-6).map(|light| light.max(1e-4)).collect();
            let known = !reset && was > 0.0;
            if lit.len() < 64 {
                return if known { was } else { 0.0 };
            }
            let mean = lit.iter().map(|light| light.log2()).sum::<f32>() / lit.len() as f32;
            let now = (0.18 / mean.exp2()).clamp(1.0 / 256.0, 8.0);
            if known { (was.log2() + 0.08 * (now.log2() - was.log2())).exp2() } else { now }
        }

        #[test]
        fn the_meter_reads_the_light_and_leaves_black_out() {
            let day = |x: u32, y: u32| [0.2 + x as f32 / 40.0, 0.3 + y as f32 / 90.0, 0.5, 1.0];
            let bars = |x: u32, y: u32| if (8..56).contains(&y) { day(x, y) } else { [0.0, 0.0, 0.0, 1.0] };
            let night = |x: u32, y: u32| if x == 9 && y == 9 { [90.0, 50.0, 20.0, 1.0] } else { [0.002, 0.003, 0.004, 1.0] };
            let black = flat(0.0);
            let steps: [(Paint, bool); 9] =
                [(&day, true), (&bars, true), (&day, false), (&night, false), (&black, false), (&black, true), (&black, false), (&day, false), (&night, true)];
            let read = Bench::new().metered([64, 64], &steps);
            let mut was = 0.0;
            for (i, (&(pixel, reset), &is)) in steps.iter().zip(&read).enumerate() {
                let wanted = reading(pixel, was, reset);
                assert!((is - wanted).abs() <= 0.01 * wanted, "step {i}: {is}, not {wanted}");
                was = wanted;
            }
            assert!((read[1] / read[0]).log2().abs() < 0.25, "black bars hardly move it: {read:?}");
            assert_eq!(read[4], read[3], "a black picture keeps it");
            assert_eq!([read[5], read[6]], [0.0; 2], "a reset forgets it");
            assert!((read[7] / read[0] - 1.0).abs() < 0.01, "and the first picture after is taken at once: {read:?}");
            assert_eq!(read[8], 8.0, "a night stays darker than a day");
        }

        #[test]
        fn a_night_that_gets_darker_is_not_shown_darker_still() {
            // A tenth of the picture stays lit; the rest falls to where only the lit part would be left to read.
            let night = |rest: f32| move |x: u32, _: u32| if x < 6 { [0.5, 0.5, 0.5, 1.0] } else { [rest, rest, rest, 1.0] };
            let bench = Bench::new();
            for rest in [1e-3, 2e-4, 1e-4, 7e-5, 3e-5, 1e-5] {
                let gain = bench.metered([64, 64], &[(&night(rest), true)])[0];
                assert_eq!(gain, 8.0, "the rest at {rest}");
            }
            // However dark, it counts as 1e-4.
            let half = |x: u32, _: u32| if x < 32 { [1000.0, 1000.0, 1000.0, 1.0] } else { [1e-5, 1e-5, 1e-5, 1.0] };
            let gain = bench.metered([64, 64], &[(&half, true)])[0];
            assert!((gain / (0.18 / 0.1f32.sqrt()) - 1.0).abs() < 0.01, "{gain}");
        }

        #[test]
        fn a_few_lights_on_black_are_no_reading() {
            let few = |points: u32, light: f32| move |x: u32, y: u32| if y * 64 + x < points { [light, light, light, 1.0] } else { [0.0, 0.0, 0.0, 1.0] };
            let bench = Bench::new();
            let read = bench.metered([64, 64], &[(&few(63, 5.0), true), (&few(64, 5.0), false), (&few(63, 50.0), false)]);
            assert_eq!(read[0], 0.0, "63 points: nothing read yet");
            assert!((read[1] / 0.036 - 1.0).abs() < 0.01, "64 points: taken at once, {read:?}");
            assert_eq!(read[2], read[1], "63 again: the light before stays");
            // With nothing read the picture is shown as bright as it is.
            let run = bench.through([64, 64], 1.0, true, None, &few(63, 5.0), &|p| p);
            assert!(run.gain == 0.0 && (run.shown[0][0] - code(5.0 / 26f32.sqrt())).abs() < 0.002, "{:?}", run.shown[0]);
        }

        #[test]
        fn the_meter_settles_after_a_dark_spell_and_not_in_a_flash() {
            let (night, day) = (flat(1e-3), flat(0.41));
            let mut steps: Vec<(Paint, bool)> = vec![(&night, true)];
            steps.extend((0..40).map(|_| (&day as Paint, false)));
            let read = Bench::new().metered([64, 64], &steps);
            let off = |at: usize| (read[at] / 0.44).log2();
            assert!(off(1) > 3.5, "one bright frame hardly moves it: {}", read[1]);
            assert!(off(40).abs() < 1.0 / 3.0, "{}", read[40]);
            assert!(read.windows(2).all(|two| two[1] <= two[0]), "and it does not swing: {read:?}");
        }
    }
}