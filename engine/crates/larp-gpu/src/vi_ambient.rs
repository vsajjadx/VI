//! SPDX-License-Identifier: GPL-3.0-or-later
//! Scene-derived diffuse estimate, adapted from LCPD15/VIctory_LCPD15
//! f890cb55679b877beeabd8162d47688fe708a252 (ambient.rs); insertion point
//! originally identified by beloooo. The actual lighting equations are in
//! vi_ambient.hlsl. Only active in automatic DXR 1.0 compatibility mode.
//! No exposure, tone-mapping, normal RTX path, or title shader translation changes.
use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R11G11B10_FLOAT;
use windows::core::Interface;
use crate::host::{Host, HostList};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role { Radiance, Resolve }

pub(crate) fn role(bytes: &[u8]) -> Option<Role> {
    let has = |s: &[u8]| bytes.windows(s.len()).any(|w| w == s);
    if has(b"CS_ScreenProbes_TemporalResolve") { Some(Role::Resolve) }
    else if has(b"CS_CacheScreenSpaceRadiance") { Some(Role::Radiance) }
    else { None }
}

pub(crate) const LIGHT: (u8,u32) = (1,176);
pub(crate) const DEPTH: (u8,u32) = (0,464);
pub(crate) const RADIANCE: (u8,u32) = (1,16);
/// DXGI depth resource families (including their typeless allocation).
/// View formats and plane indices are separately validated in draw.rs.
pub(crate) fn depth_family(format: u32) -> bool {
    matches!(format,19|20|39|40|44|45|53|55)
}
const CELLS: u64 = 64 * 36;
const CELL_WORDS: u64 = 2 * CELLS + 1 + 25 * CELLS;
const POINT_WORDS: u64 = 80 * 45 * 3;
const CELL_BYTES: u64 = CELL_WORDS * 16;
const POINT_BYTES: u64 = POINT_WORDS * 16;
const INIT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vi_ambient_init.dxil"));
const KEEP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vi_ambient_keep.dxil"));
const MEAN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vi_ambient_mean.dxil"));
const PLACE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vi_ambient_place.dxil"));
const GATHER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vi_ambient_gather.dxil"));
const RAISE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vi_ambient_raise.dxil"));

struct Pass {
    root: ID3D12RootSignature,
    keep: ID3D12PipelineState,
    mean: ID3D12PipelineState,
    place: ID3D12PipelineState,
    gather: ID3D12PipelineState,
    raise: ID3D12PipelineState,
    cells: ID3D12Resource,
    points: ID3D12Resource,
}
// SAFETY: all D3D12 objects are free-threaded; cross-queue accesses to the
// buffers are ordered by HostList's ambient marker and Host::meet.
unsafe impl Send for Pass {}
unsafe impl Sync for Pass {}
static PASS: OnceLock<Pass> = OnceLock::new();

fn pso(device: &ID3D12Device, root: &ID3D12RootSignature, code: &[u8]) -> windows::core::Result<ID3D12PipelineState> {
    // SAFETY: embedded validated DXIL with the common root signature.
    unsafe { device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::transmute_copy(root),
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    }) }
}

fn make(host: &Host) -> windows::core::Result<Pass> {
    let device = &host.device;
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: DXGI_FORMAT_R11G11B10_FLOAT, ..Default::default() };
    // SAFETY: plain capability query; the radiance UAV must support typed loads.
    unsafe { device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut support).cast(), std::mem::size_of_val(&support) as u32)?; }
    if !support.Support2.contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_LOAD) {
        return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "R11G11B10 typed UAV load unavailable"));
    }
    let root: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, INIT)? };
    let init = pso(device, &root, INIT)?;
    let pass = Pass {
        keep: pso(device, &root, KEEP)?, mean: pso(device, &root, MEAN)?,
        place: pso(device, &root, PLACE)?, gather: pso(device, &root, GATHER)?,
        raise: pso(device, &root, RAISE)?,
        cells: host.uav_buffer(crate::hostmem::Pool::Bind, CELL_BYTES).ok_or_else(windows::core::Error::empty)?,
        points: host.uav_buffer(crate::hostmem::Pool::Bind, POINT_BYTES).ok_or_else(windows::core::Error::empty)?,
        root,
    };
    // Initialize every cell, point and validity flag before title dispatches.
    // Separate temporary queue: no title work has started on this device.
    unsafe {
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })?;
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
        let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &init)?;
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
        list.SetComputeRootSignature(&pass.root);
        list.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
        list.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
        list.Dispatch(CELL_WORDS.max(POINT_WORDS).div_ceil(256) as u32, 1, 1);
        list.Close()?;
        queue.ExecuteCommandLists(&[Some(list.cast()?)]);
        // Never release GPU resources while an uncompleted init references them.
        let signal = queue.Signal(&fence, 1);
        let start = std::time::Instant::now();
        if signal.is_err() { tracing::error!("VI ambient initialization fence failed"); std::process::exit(78); }
        loop {
            let value = fence.GetCompletedValue();
            if value == 1 { break; }
            if value == u64::MAX || start.elapsed() >= std::time::Duration::from_secs(10) {
                tracing::error!("VI ambient initialization GPU wait failed"); std::process::exit(78);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    Ok(pass)
}

/// Invoked during actual host device setup, only after automatic DXR 1.0
/// selection. All five runtime PSOs and the initialization pass are ready
/// before the strict preparation handoff; no compiler is called in gameplay.
pub(crate) fn prepare(host: &Host) {
    if !crate::shader_replace::no_dxr_active() { return; }
    match make(host) {
        Ok(pass) => {
            if PASS.set(pass).is_ok() {
                println!("VI_AMBIENT_READY passes=6 cells=2304 points=3600 mode=scene-derived");
                tracing::info!("VI Auto RT: adaptive diffuse estimate prepared");
            }
        }
        Err(e) => tracing::warn!(error=%e, "VI adaptive lighting unavailable; miss-only compatibility remains"),
    }
}

pub(crate) fn active() -> bool { crate::shader_replace::no_dxr_active() && PASS.get().is_some() }

pub(crate) struct Views {
    pub image: D3D12_GPU_DESCRIPTOR_HANDLE,
    pub depth: Option<D3D12_GPU_DESCRIPTOR_HANDLE>,
    pub size: [u32;2],
}

/// Same descriptor heap and actual resolved slots as the original dispatch.
/// GPU validity is set by mean() and tested by resolve; first frame may
/// execute before any radiance, in which case it preserves the title output.
pub(crate) fn after(list: &HostList, role: Role, views: Views) -> bool {
    if !crate::shader_replace::no_dxr_active() { return false; }
    let Some(pass) = PASS.get() else { return false; };
    if views.size[0] == 0 || views.size[1] == 0 || (role == Role::Resolve && views.depth.is_none()) { return false; }
    list.mark_vi_ambient();
    list.keep(&pass.cells);
    list.keep(&pass.points);
    list.keep(&pass.root);
    let [w,h] = views.size;
    // Darner's 0.8 light share, existing title light preserved by the shader.
    // One-bounce feedback prevents the approximation from amplifying itself.
    let words = [
        0.8f32.to_bits(), 0.0f32.to_bits(), 1.0f32.to_bits(), 0.6f32.to_bits(),
        0.1f32.to_bits(), 0.45f32.to_bits(), w, h,
        0.04f32.to_bits(), 4.0f32.to_bits(), 0.0f32.to_bits(), 1.0f32.to_bits()
    ];
    let l=&list.list;
    // SAFETY: both image views were used by the title dispatch, retained by
    // its live table. No descriptor heap or texture layout is changed.
    // Enhanced barriers order the title writes, then our individual passes.
    unsafe {
        crate::barriers::sync_wait(list);
        l.SetComputeRootSignature(&pass.root);
        l.SetComputeRoot32BitConstants(0, 12, words.as_ptr().cast(), 0);
        if let Some(depth) = views.depth { l.SetComputeRootDescriptorTable(1, depth); }
        l.SetComputeRootDescriptorTable(2, views.image);
        l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
        let run = |p: &ID3D12PipelineState, x, y, z| {
            l.SetPipelineState(p);
            l.Dispatch(x,y,z);
            crate::barriers::sync_wait(list);
        };
        match role {
            Role::Radiance => { run(&pass.keep, 8,9,1); run(&pass.mean,1,1,1); }
            Role::Resolve => { run(&pass.place,8,9,1); run(&pass.gather,10,23,1); run(&pass.raise,w.div_ceil(8),h.div_ceil(8),1); }
        }
    }
    static COUNT: [std::sync::atomic::AtomicU64;2] = [const {std::sync::atomic::AtomicU64::new(0)};2];
    let n=COUNT[usize::from(role==Role::Resolve)].fetch_add(1,std::sync::atomic::Ordering::Relaxed);
    if n < 3 { tracing::info!(?role, width=w,height=h, "VI adaptive indirect lighting pass"); }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vi_ambient_roles_are_exactly_scoped() {
        assert_eq!(role(b"CS_ScreenProbes_TemporalResolve_a911b49c"),Some(Role::Resolve));
        assert_eq!(role(b"CS_CacheScreenSpaceRadiance_eed2fc35"),Some(Role::Radiance));
        assert_eq!(role(b"CS_TemporalResolve"),None);
        assert_eq!(role(b"CS_RayMiss_Volumetrics"),None);
        assert_eq!(POINT_WORDS,10800);
        for f in [19,20,39,40,44,45,53,55] { assert!(depth_family(f)); }
        for f in [21,22,26,41,42,46,47,67] { assert!(!depth_family(f)); }
    }
}
