// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Adapted for VIctory Suspect on 2026-12-24 from Kelvaroq-Resurrectum's build 19, presentation/upscale/rr/warp.rs. What was
// changed here: only the views that the probes' resolve has are left, the card is named by the test, and the times are
// handed back.

//! Runs a compute program once, on Windows' software card or on the computer's own, on pictures a test makes up, and hands
//! back what it wrote.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

use suspect_shader::emit::StaticSampler;

/// One view of the heap, in its order.
pub(super) enum Slot {
    /// A null view of a `Buffer<uint>`.
    Nothing,
    /// A texture read: its rows without padding.
    Texture { format: DXGI_FORMAT, size: [u32; 2], texels: Vec<u8> },
    /// A texture written that holds these before the pass.
    Over { format: DXGI_FORMAT, size: [u32; 2], texels: Vec<u8> },
    /// A `ByteAddressBuffer` read.
    Bytes(Vec<u32>),
    /// Nothing at its own place, but a null view of a texture read at this slot of the heap, which then reaches so far:
    /// where the programs clamp the title's slots to.
    NullAt(u32),
}

fn texel_bytes(format: DXGI_FORMAT) -> usize {
    match format {
        DXGI_FORMAT_R32G32B32A32_FLOAT => 16,
        DXGI_FORMAT_R32G32_FLOAT => 8,
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UINT | DXGI_FORMAT_R32_FLOAT | DXGI_FORMAT_R32_UINT => 4,
        DXGI_FORMAT_R9G9B9E5_SHAREDEXP | DXGI_FORMAT_R16G16_FLOAT => 4,
        DXGI_FORMAT_R16_UINT => 2,
        DXGI_FORMAT_R8_UINT => 1,
        other => panic!("no size for format {}", other.0),
    }
}

/// The computer's own card, or Windows' software one.
pub(super) fn device(own: bool) -> ID3D12Device {
    // SAFETY: plain creation; what DXGI hands out is owned.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).expect("factory");
        let adapter: IDXGIAdapter = if own {
            factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).expect("a card")
        } else {
            factory.EnumWarpAdapter().expect("WARP")
        };
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).expect("the card's device");
        device.expect("the card's device")
    }
}

fn buffer_desc(bytes: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes.max(4),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    }
}

fn texture_desc(format: DXGI_FORMAT, size: [u32; 2], flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    }
}

fn committed(device: &ID3D12Device, heap: D3D12_HEAP_TYPE, desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) }.expect("a resource");
    made.expect("a resource")
}

/// A filled upload buffer.
fn upload(device: &ID3D12Device, bytes: &[u8]) -> ID3D12Resource {
    let buffer = committed(device, D3D12_HEAP_TYPE_UPLOAD, &buffer_desc(bytes.len() as u64), D3D12_RESOURCE_STATE_GENERIC_READ);
    let mut to = std::ptr::null_mut();
    // SAFETY: a mapped buffer of so many bytes.
    unsafe {
        buffer.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut to)).expect("the upload buffer mapped");
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast::<u8>(), bytes.len());
        buffer.Unmap(0, None);
    }
    buffer
}

fn read_back(device: &ID3D12Device, bytes: u64) -> ID3D12Resource {
    committed(device, D3D12_HEAP_TYPE_READBACK, &buffer_desc(bytes), D3D12_RESOURCE_STATE_COPY_DEST)
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn placed(buffer: &ID3D12Resource, footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer; the location never releases it.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
    }
}

fn whole(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

/// A texture's footprint in a buffer, and that buffer's size.
fn footprint_of(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC) -> (D3D12_PLACED_SUBRESOURCE_FOOTPRINT, u64) {
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut total = 0;
    // SAFETY: out pointers of ours.
    unsafe { device.GetCopyableFootprints(desc, 0, 1, 0, Some(&mut footprint), None, None, Some(&mut total)) };
    (footprint, total)
}

fn texture_srv(format: DXGI_FORMAT) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, PlaneSlice: 0, ResourceMinLODClamp: 0.0 },
        },
    }
}

fn buffer_srv(count: u32, raw: bool) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: if raw { DXGI_FORMAT_R32_TYPELESS } else { DXGI_FORMAT_R32_UINT },
        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_SRV {
                FirstElement: 0,
                NumElements: count,
                StructureByteStride: 0,
                Flags: if raw { D3D12_BUFFER_SRV_FLAG_RAW } else { D3D12_BUFFER_SRV_FLAG_NONE },
            },
        },
    }
}

fn texture_uav(format: DXGI_FORMAT) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
    D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
    }
}

/// A program and the root signature it runs with.
pub(super) struct Made {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
}

/// The pipeline of `dxil`: `constants` dwords of user data at parameter 0, then the raw buffers `t<buffers>` of space 1 in
/// their order, `samplers` from `s0` on, the views read from the heap.
pub(super) fn pipeline(device: &ID3D12Device, dxil: &[u8], constants: u32, buffers: &[u8], samplers: &[StaticSampler]) -> windows::core::Result<Made> {
    let mut params = vec![crate::host::root_param_constants(0, constants)];
    params.extend(buffers.iter().map(|&register| D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: u32::from(register), RegisterSpace: 1 },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }));
    let samplers: Vec<D3D12_STATIC_SAMPLER_DESC> = samplers
        .iter()
        .enumerate()
        .map(|(n, s)| D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER(s.filter as i32),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE(s.address[0] as i32),
            AddressV: D3D12_TEXTURE_ADDRESS_MODE(s.address[1] as i32),
            AddressW: D3D12_TEXTURE_ADDRESS_MODE(s.address[2] as i32),
            MipLODBias: s.mip_lod_bias,
            MaxAnisotropy: s.max_anisotropy,
            ComparisonFunc: D3D12_COMPARISON_FUNC(s.comparison as i32),
            BorderColor: D3D12_STATIC_BORDER_COLOR(s.border as i32),
            MinLOD: s.min_lod,
            MaxLOD: s.max_lod,
            ShaderRegister: n as u32,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        })
        .collect();
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: samplers.len() as u32,
        pStaticSamplers: samplers.as_ptr(),
        Flags: D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED,
    };
    // SAFETY: the descriptions point at live arrays; the blob is read before it is released.
    unsafe {
        let mut blob = None;
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
        let blob = blob.expect("a root signature");
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr().cast(), BytecodeLength: dxil.len() },
            ..Default::default()
        };
        let pipeline = device.CreateComputePipelineState(&desc)?;
        Ok(Made { root, pipeline })
    }
}

/// The times of a dispatch made over and over: its queries, and where the card writes them.
struct Times {
    count: u32,
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
}

impl Times {
    fn new(device: &ID3D12Device, count: u32) -> Times {
        let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: count + 1, NodeMask: 0 };
        let mut heap: Option<ID3D12QueryHeap> = None;
        // SAFETY: plain creation.
        unsafe { device.CreateQueryHeap(&desc, &mut heap) }.expect("a query heap");
        Times { count, heap: heap.expect("a query heap"), back: read_back(device, 8 * u64::from(count + 1)) }
    }

    fn dispatch(&self, list: &ID3D12GraphicsCommandList, groups: [u32; 2]) {
        let after = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
            },
        };
        // SAFETY: an open list with everything set; the queries lie in the heap.
        unsafe {
            for n in 0..self.count {
                list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, n);
                list.Dispatch(groups[0], groups[1], 1);
                list.ResourceBarrier(std::slice::from_ref(&after));
            }
            list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, self.count);
            list.ResolveQueryData(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, self.count + 1, &self.back, 0);
        }
    }

    /// Once the card is done: the median milliseconds of the second half, past the clocks' rise, and the least.
    fn read(&self, queue: &ID3D12CommandQueue) -> [f64; 2] {
        let mut from = std::ptr::null_mut();
        // SAFETY: a read-back buffer of so many ticks, written by the card.
        let (ticks, hertz) = unsafe {
            self.back.Map(0, None, Some(&mut from)).expect("the times mapped");
            let ticks = std::slice::from_raw_parts(from.cast::<u64>(), self.count as usize + 1).to_vec();
            self.back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            (ticks, queue.GetTimestampFrequency().expect("a frequency") as f64)
        };
        let mut each: Vec<f64> = ticks.windows(2).map(|t| (t[1] - t[0]) as f64 / hertz * 1e3).collect();
        let half = each.len() / 2;
        each[half..].sort_by(f64::total_cmp);
        let late = &each[half..];
        [late[late.len() / 2], late[0]]
    }
}

/// Runs `made` on the slots, `buffers` at its root parameters from 1 on. What each slot holds after it (rows without
/// padding; empty for one that is only read), and with `times` above one the milliseconds of so many dispatches (the
/// median, the least).
pub(super) fn run(device: &ID3D12Device, made: &Made, constants: &[u32], buffers: &[&[u32]], slots: &[Slot], groups: [u32; 2], times: u32) -> (Vec<Vec<u8>>, [f64; 2]) {
    // SAFETY: plain use of a device of our own: what the list names is kept until its fence, and what is mapped has the
    // sizes it was made with.
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .expect("a queue");
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("an allocator");
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &made.pipeline).expect("a list");
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: slots
                    .iter()
                    .map(|s| if let Slot::NullAt(end) = s { end + 1 } else { 1 })
                    .fold(slots.len().max(1) as u32, u32::max),
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .expect("a heap");
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + i * step };

        // Kept until the card is done.
        let mut kept: Vec<ID3D12Resource> = Vec::new();
        let mut written: Vec<Option<ID3D12Resource>> = Vec::new();
        for (i, slot) in slots.iter().enumerate() {
            let mut into = None;
            match slot {
                Slot::Nothing => device.CreateShaderResourceView(None, Some(&buffer_srv(1, false)), at(i)),
                Slot::NullAt(end) => device.CreateShaderResourceView(None, Some(&texture_srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(*end as usize)),
                Slot::Texture { format, size, texels } | Slot::Over { format, size, texels } => {
                    let read = matches!(slot, Slot::Texture { .. });
                    let flags = if read { D3D12_RESOURCE_FLAG_NONE } else { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS };
                    let desc = texture_desc(*format, *size, flags);
                    let row = size[0] as usize * texel_bytes(*format);
                    assert_eq!(texels.len(), row * size[1] as usize, "slot {i}: its texels' size");
                    let (footprint, total) = footprint_of(device, &desc);
                    let pitch = footprint.Footprint.RowPitch as usize;
                    let mut padded = vec![0u8; total as usize];
                    for (y, line) in texels.chunks_exact(row).enumerate() {
                        padded[y * pitch..y * pitch + row].copy_from_slice(line);
                    }
                    let texture = committed(device, D3D12_HEAP_TYPE_DEFAULT, &desc, D3D12_RESOURCE_STATE_COPY_DEST);
                    let from = upload(device, &padded);
                    list.CopyTextureRegion(&whole(&texture), 0, 0, 0, &placed(&from, footprint), None);
                    let state = if read { D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE } else { D3D12_RESOURCE_STATE_UNORDERED_ACCESS };
                    list.ResourceBarrier(&[crate::host::transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, state)]);
                    if read {
                        device.CreateShaderResourceView(&texture, Some(&texture_srv(*format)), at(i));
                        kept.push(texture);
                    } else {
                        device.CreateUnorderedAccessView(&texture, None, Some(&texture_uav(*format)), at(i));
                        into = Some(texture);
                    }
                    kept.push(from);
                }
                Slot::Bytes(values) => {
                    let buffer = upload(device, &words(values));
                    device.CreateShaderResourceView(&buffer, Some(&buffer_srv(values.len() as u32, true)), at(i));
                    kept.push(buffer);
                }
            }
            written.push(into);
        }

        list.SetDescriptorHeaps(&[Some(heap.clone())]);
        list.SetComputeRootSignature(&made.root);
        list.SetPipelineState(&made.pipeline);
        list.SetComputeRoot32BitConstants(0, constants.len() as u32, constants.as_ptr().cast(), 0);
        for (parameter, buffer) in (1..).zip(buffers) {
            let buffer = upload(device, &words(buffer));
            list.SetComputeRootShaderResourceView(parameter, buffer.GetGPUVirtualAddress());
            kept.push(buffer);
        }
        let times = (times > 1).then(|| Times::new(device, times));
        match &times {
            Some(times) => times.dispatch(&list, groups),
            None => list.Dispatch(groups[0], groups[1], 1),
        }
        let backs: Vec<_> = written
            .iter()
            .map(|texture| {
                let texture = texture.as_ref()?;
                let (footprint, total) = footprint_of(device, &texture.GetDesc());
                list.ResourceBarrier(&[crate::host::transition(texture, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let to = read_back(device, total);
                list.CopyTextureRegion(&placed(&to, footprint), 0, 0, 0, &whole(texture), None);
                Some((to, footprint.Footprint.RowPitch as usize, total as usize))
            })
            .collect();
        list.Close().expect("the list closed");
        queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(&list).expect("a list"))]);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
        queue.Signal(&fence, 1).expect("the fence signalled");
        fence.SetEventOnCompletion(1, HANDLE::default()).expect("the card done");
        device.GetDeviceRemovedReason().expect("the card still there");

        let out = slots
            .iter()
            .zip(&backs)
            .map(|(slot, back)| {
                let (Slot::Over { format, size, .. }, Some((buffer, pitch, total))) = (slot, back) else { return Vec::new() };
                let mut from = std::ptr::null_mut();
                buffer.Map(0, None, Some(&mut from)).expect("the read-back mapped");
                let bytes = std::slice::from_raw_parts(from.cast::<u8>(), *total);
                let row = size[0] as usize * texel_bytes(*format);
                let rows = (0..size[1] as usize).flat_map(|y| bytes[y * pitch..y * pitch + row].iter().copied()).collect();
                buffer.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
                rows
            })
            .collect();
        (out, times.map_or([0.0; 2], |t| t.read(&queue)))
    }
}

/// Little-endian floats of a slot's bytes.
pub(super) fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}
