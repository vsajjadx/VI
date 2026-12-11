//! Reconstruct native lighting steps and reject isolated dark tile impulses.
//! Keep the title's colour intact for guide extraction and other consumers.
use super::*;
use std::sync::atomic::Ordering::{Acquire, Release};

pub(super) const SOURCE: &str = include_str!("light_tiles.hlsl");
static PASS: OnceLock<Option<Pass>> = OnceLock::new();
static FAILED: AtomicBool = AtomicBool::new(false);
const WORDS: u32 = 8;
const HISTORY_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;

struct History {
    size: [u32; 2],
    textures: [ID3D12Resource; 2],
    last: Option<(u64, f32)>,
    index: usize,
}

// SAFETY: free-threaded D3D12 texture handles. Recording is serialized by HISTORY.
unsafe impl Send for History {}
static HISTORY: Mutex<Option<History>> = Mutex::new(None);

pub(crate) struct Frame<'a> {
    pub render: [u32; 2],
    pub inverted: bool,
    pub motion: &'a ID3D12Resource,
    pub scale: [f32; 2],
    pub exposure: f32,
    pub dispatch: u64,
    pub reset: bool,
}

fn history_ratio(last: Option<(u64, f32)>, id: u64, exposure: f32, reset: bool) -> Option<f32> {
    let (previous, old) = last?;
    let ratio = exposure / old;
    (!reset && previous.checked_add(1) == Some(id) && old > 0.0 && (0.8..=1.25).contains(&ratio)).then_some(ratio)
}

fn motion_format(d: D3D12_RESOURCE_DESC, [w, h]: [u32; 2]) -> Option<DXGI_FORMAT> {
    if d.Width < u64::from(w) || d.Height < h || d.DepthOrArraySize != 1 || d.SampleDesc.Count != 1
        || d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || d.Flags.0 & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE.0 != 0
    {
        return None;
    }
    match d.Format {
        DXGI_FORMAT_R16G16_FLOAT | DXGI_FORMAT_R16G16_SNORM | DXGI_FORMAT_R32G32_FLOAT | DXGI_FORMAT_R16G16B16A16_FLOAT => Some(d.Format),
        DXGI_FORMAT_R16G16_TYPELESS => Some(DXGI_FORMAT_R16G16_FLOAT),
        _ => None,
    }
}

fn prepared(device: &ID3D12Device) -> Option<(&'static Pass, &'static ID3D12PipelineState)> {
    let pass = PASS.get_or_init(|| Pass::new(device, 4, 2, WORDS)
        .map_err(|e| tracing::warn!("VI light tiles: heap/root {e}")).ok()).as_ref()?;
    let pipeline = pass.pipelines[0].get_or_init(|| {
        pass.make(device, SOURCE).map_err(|e| tracing::warn!("VI light tiles: pipeline {e}")).ok()
    }).as_ref()?;
    Some((pass, pipeline))
}

pub(crate) fn prewarm(device: &ID3D12Device) {
    let start = std::time::Instant::now();
    let ready = prepared(device).is_some();
    println!("VI_LIGHT_PREPARE ready={ready} elapsed_us={}", start.elapsed().as_micros());
}

pub(super) fn views(
    color: D3D12_RESOURCE_DESC,
    depth: D3D12_RESOURCE_DESC,
    [w, h]: [u32; 2],
) -> Option<(DXGI_FORMAT, DXGI_FORMAT)> {
    let readable = |d: D3D12_RESOURCE_DESC| {
        d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D && d.DepthOrArraySize == 1
            && d.SampleDesc.Count == 1 && d.Width >= u64::from(w) && d.Height >= h
            && d.Flags.0 & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE.0 == 0
    };
    if w == 0 || h == 0 || !readable(color) || !readable(depth) {
        return None;
    }
    let color = match color.Format {
        DXGI_FORMAT_R16G16B16A16_TYPELESS | DXGI_FORMAT_R16G16B16A16_FLOAT => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R11G11B10_FLOAT | DXGI_FORMAT_R32G32B32A32_FLOAT => color.Format,
        _ => return None,
    };
    let depth = match depth.Format {
        DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_R32_FLOAT => DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS => DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS,
        DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_R24_UNORM_X8_TYPELESS => DXGI_FORMAT_R24_UNORM_X8_TYPELESS,
        DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_R16_UNORM => DXGI_FORMAT_R16_UNORM,
        DXGI_FORMAT_R16_FLOAT => DXGI_FORMAT_R16_FLOAT,
        _ => return None,
    };
    Some((color, depth))
}

// A paused title list may outlive the usual frame ring. Don't recycle
// descriptors until its GPU work completes. Exhaustion keeps the original.
static SLOTS: [AtomicBool; (VIEWS / 2) as usize] = [const { AtomicBool::new(false) }; (VIEWS / 2) as usize];
struct Slot(usize);

impl Drop for Slot {
    fn drop(&mut self) {
        SLOTS[self.0].store(false, Release);
    }
}

fn slot() -> Option<Slot> {
    SLOTS.iter().position(|v| v.compare_exchange(false, true, Acquire, Relaxed).is_ok()).map(Slot)
}

fn target(pass: &Pass, device: &ID3D12Device, desc: D3D12_RESOURCE_DESC, format: DXGI_FORMAT) -> Option<ID3D12Resource> {
    let mut held = pass.copy.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(texture) = held.as_ref() {
        // SAFETY: held owns this texture.
        let d = unsafe { texture.GetDesc() };
        if (d.Width, d.Height, d.Format) == (desc.Width, desc.Height, format) {
            return Some(texture.clone());
        }
    }
    let texture = allocate(device, desc, format)?;
    *held = Some(texture.clone());
    Some(texture)
}

fn allocate(device: &ID3D12Device, desc: D3D12_RESOURCE_DESC, format: DXGI_FORMAT) -> Option<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut texture: Option<ID3D12Resource> = None;
    let spec = D3D12_RESOURCE_DESC {
        Alignment: 0, MipLevels: 1, Format: format, Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, ..desc
    };
    // SAFETY: the single-sample colour view has been validated. Like the RR
    // guides this texture rests in SRV layout between upscaler evaluations.
    if !usable(device, format) || unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &spec, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, None, &mut texture)
    }.is_err() {
        FAILED.store(true, Relaxed);
        tracing::warn!("VI light tiles: no compatible scratch target, keeping original colour");
        return None;
    }
    let texture = texture?;
    crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, &texture);
    Some(texture)
}

pub(crate) fn record(
    list: &HostList,
    state: &mut crate::draw::State,
    color: &ID3D12Resource,
    depth: &ID3D12Resource,
    frame: Frame<'_>,
) -> Option<ID3D12Resource> {
    let Frame { render, inverted, motion, scale, exposure, dispatch, reset } = frame;
    if FAILED.load(Relaxed) {
        return None;
    }
    // SAFETY: these are the two live input resources retained by the list.
    let (c, z) = unsafe { (color.GetDesc(), depth.GetDesc()) };
    let Some((cf, zf)) = views(c, z, render) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(?render, ?c, ?z, "VI light tiles: incompatible inputs, keeping original colour");
        }
        return None;
    };
    let device = &crate::host::host()?.device;
    let (pass, pipeline) = prepared(device)?;
    let slot = slot()?;
    let output = target(pass, device, c, cf)?;
    // SAFETY: retained motion field from the same dispatch as colour and depth.
    let md = unsafe { motion.GetDesc() };
    let mf = motion_format(md, render);
    let mut held = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    if held.as_ref().is_none_or(|h| h.size != render) {
        let desc = D3D12_RESOURCE_DESC { Width: u64::from(render[0]), Height: render[1], ..c };
        *held = Some(History {
            size: render, last: None, index: 0,
            textures: [allocate(device, desc, HISTORY_FORMAT)?, allocate(device, desc, HISTORY_FORMAT)?],
        });
    }
    let history = held.as_mut()?;
    let previous = &history.textures[history.index];
    let next = &history.textures[history.index ^ 1];
    let motion_ok = mf.is_some() && scale.iter().all(|v| v.is_finite() && *v != 0.0);
    let ratio = history_ratio(history.last, dispatch, exposure, reset || !motion_ok);
    let at = slot.0 as u32 * 6;
    let cpu = |offset: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((at + offset) * pass.step) as usize };
    let srv = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format, ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
    };
    let uav = |format| D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: format, ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
    };
    let constants = [render[0], render[1], u32::from(inverted), u32::from(ratio.is_some()),
        scale[0].to_bits(), scale[1].to_bits(), ratio.unwrap_or(1.0).to_bits(), 0];
    let [write, read] = crate::barriers::srv_to_uav_around(&output);
    let [write_next, read_next] = crate::barriers::srv_to_uav_around(next);
    crate::cardzones::own(list, "layer: native light tile reconstruction");
    let l = &list.list;
    list.keep(color);
    list.keep(depth);
    list.keep(motion);
    list.keep(previous);
    list.keep(next);
    list.keep(&output);
    list.hold(Box::new(slot));
    // SAFETY: list owns all resources and the descriptor lease. Both private
    // outputs return to SRV before NGX evaluation and the next history read.
    unsafe {
        device.CreateShaderResourceView(color, Some(&srv(cf)), cpu(0));
        device.CreateShaderResourceView(depth, Some(&srv(zf)), cpu(1));
        device.CreateShaderResourceView(mf.map(|_| motion), Some(&srv(mf.unwrap_or(DXGI_FORMAT_R16G16_FLOAT))), cpu(2));
        device.CreateShaderResourceView(previous, Some(&srv(HISTORY_FORMAT)), cpu(3));
        device.CreateUnorderedAccessView(&output, None::<&ID3D12Resource>, Some(&uav(cf)), cpu(4));
        device.CreateUnorderedAccessView(next, None::<&ID3D12Resource>, Some(&uav(HISTORY_FORMAT)), cpu(5));
        crate::barriers::record_textures(l, &[write, write_next]);
        l.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        l.SetComputeRootSignature(&pass.root);
        l.SetPipelineState(pipeline);
        l.SetComputeRoot32BitConstants(0, WORDS, constants.as_ptr().cast(), 0);
        l.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(at * pass.step) });
        l.Dispatch(render[0].div_ceil(GROUP_DIM), render[1].div_ceil(GROUP_DIM), 1);
        crate::barriers::record_textures(l, &[read, read_next]);
    }
    history.index ^= 1;
    history.last = motion_ok.then_some((dispatch, exposure));
    drop(held);
    state.after_foreign(list);
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    if !ACTIVE.swap(true, Relaxed) {
        println!("VI_LIGHT_TILES native={}x{} color={} depth={} inverted={inverted} motion={} size={}x{} scale={scale:?} exposure={exposure}",
            render[0], render[1], cf.0, zf.0, md.Format.0, md.Width, md.Height);
    }
    static TEMPORAL: AtomicBool = AtomicBool::new(false);
    if ratio.is_some() && !TEMPORAL.swap(true, Relaxed) {
        println!("VI_LIGHT_TEMPORAL dispatch={dispatch} hold_limit=1");
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporal_light_needs_consecutive_valid_frames_and_stable_exposure() {
        assert_eq!(history_ratio(None, 1, 1., false), None);
        for (frame, exposure, reset) in [(7, 1., false), (9, 1., false), (8, 1., true),
            (8, 0., false), (8, f32::NAN, false), (8, 1.8, false)] {
            assert_eq!(history_ratio(Some((7, 1.)), frame, exposure, reset), None);
        }
        assert_eq!(history_ratio(Some((7, 1.)), 8, 1.1, false), Some(1.1));
    }

    #[test]
    fn stalled_lists_cannot_overwrite_in_flight_tile_views() {
        let mut leases: Vec<Slot> = (0..SLOTS.len()).map(|_| slot().unwrap()).collect();
        assert!(slot().is_none());
        let last = leases.pop().unwrap();
        let at = last.0;
        drop(last);
        assert_eq!(slot().unwrap().0, at);
    }
}
