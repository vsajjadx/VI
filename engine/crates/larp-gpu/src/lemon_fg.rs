// SPDX-FileCopyrightText: Copyright 2026 shadPS4 Emulator Project
// SPDX-FileCopyrightText: Copyright 2026 Lemon Project
// SPDX-License-Identifier: GPL-3.0-or-later
//! Lemon frame generation, adapted from shadPS4's renderer_vulkan/host_passes/lemon_fg_pass.cpp
//! (8fbe7b23d). The VI presentation queue supplies consecutive final SDR pictures.

use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use crate::host::transition;

mod capture;
pub(crate) use capture::CaptureBatch;

const SOURCE: &str = include_str!("lemon_fg.hlsl");
const WAVE_SEARCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lemon-search.dxil"));
const COLOR: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const WORK: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const COPY_SRC: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;
const COPY_DST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
const SRVS: usize = 5;
const CONSTANTS: usize = 12;
const LEVELS: usize = 3;
type Extent = [u32; 2];

pub(crate) fn supported_format(format: DXGI_FORMAT) -> bool {
    format == COLOR
}

pub(crate) fn prepare() -> Result<(), String> {
    shared().map(|_| ())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
enum Kernel {
    Luma,
    SceneCut,
    Search,
    Median,
    Project,
    Still,
    Generate,
}

struct Shared {
    root: ID3D12RootSignature,
    pipelines: [ID3D12PipelineState; 7],
    #[cfg(test)]
    wave_search: bool,
}

fn shared() -> Result<&'static Shared, String> {
    static SHARED: OnceLock<Result<Shared, String>> = OnceLock::new();
    let device = &crate::host::host().ok_or("Lemon FG: no host device")?.device;
    SHARED.get_or_init(|| Shared::make(device)).as_ref().map_err(Clone::clone)
}

fn supports_wave_search(device: &ID3D12Device) -> bool {
    let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL_6_0 };
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
    // SAFETY: these are writable feature structures of the requested types and sizes.
    unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_SHADER_MODEL, (&raw mut model).cast(), size_of_val(&model) as u32,
        ).is_ok()
            && model.HighestShaderModel.0 >= D3D_SHADER_MODEL_6_0.0
            && device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS1, (&raw mut options).cast(), size_of_val(&options) as u32,
            ).is_ok()
            && options.WaveOps.as_bool()
    }
}

impl Shared {
    fn make(device: &ID3D12Device) -> Result<Self, String> {
        for format in [COLOR, WORK] {
            let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: format, ..Default::default() };
            // SAFETY: Direct3D writes the feature structure of the specified size.
            unsafe {
                device.CheckFeatureSupport(
                    D3D12_FEATURE_FORMAT_SUPPORT,
                    (&raw mut support).cast(),
                    size_of_val(&support) as u32,
                )
            }
            .map_err(|error| format!("Lemon FG format {format:?}: {error}"))?;
            let needed = D3D12_FORMAT_SUPPORT1_SHADER_LOAD
                | D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE
                | D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW;
            if support.Support1 & needed != needed
                || support.Support2 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE == D3D12_FORMAT_SUPPORT2_NONE
            {
                return Err(format!("Lemon FG format {format:?} lacks sampling or typed UAV stores"));
            }
        }

        let ranges = [
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: SRVS as u32,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            },
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 1,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: SRVS as u32,
            },
        ];
        let parameters = [
            crate::host::root_param_constants(0, CONSTANTS as u32),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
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
            MaxAnisotropy: 1,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: parameters.len() as u32,
            pParameters: parameters.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the ranges, parameters and sampler live through serialization.
        let root: ID3D12RootSignature = unsafe {
            let mut blob: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
                .map_err(|error| format!("Lemon FG root: {error}"))?;
            let blob = blob.ok_or("Lemon FG: missing serialized root signature")?;
            let code = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            device.CreateRootSignature(0, code).map_err(|error| format!("Lemon FG root: {error}"))?
        };
        let pipeline = |code: &[u8]| -> windows::core::Result<ID3D12PipelineState> {
            // SAFETY: the root and bytecode are borrowed for this call.
            unsafe {
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                })
            }
        };
        #[cfg(test)]
        let replay_shader = std::env::var_os("VI_LEMON_REPLAY_SHADER")
            .map(std::fs::read_to_string)
            .transpose()
            .map_err(|error| format!("Lemon replay shader: {error}"))?;
        #[cfg(test)]
        let source = replay_shader.as_deref().unwrap_or(SOURCE);
        #[cfg(not(test))]
        let source = SOURCE;
        let compile = |entry| -> Result<ID3D12PipelineState, String> {
            let code = crate::host::compile(source, entry, s!("cs_5_1"))
                .map_err(|error| format!("Lemon FG shader {entry:?}: {error}"))?;
            pipeline(&code).map_err(|error| format!("Lemon FG PSO {entry:?}: {error}"))
        };
        let wave = if !WAVE_SEARCH.is_empty() && supports_wave_search(device) {
            pipeline(WAVE_SEARCH).ok()
        } else {
            None
        };
        let wave_search = wave.is_some();
        let search = match wave {
            Some(pipeline) => pipeline,
            None => compile(s!("Search"))?,
        };
        let pipelines = [
            compile(s!("Luma"))?,
            compile(s!("SceneCut"))?,
            search,
            compile(s!("Median"))?,
            compile(s!("Project"))?,
            compile(s!("Still"))?,
            compile(s!("Generate"))?,
        ];
        tracing::info!(wave_search, "Lemon FG: D3D12 compute pipelines prepared");
        Ok(Self { root, pipelines, #[cfg(test)] wave_search })
    }
}

fn reduce([x, y]: Extent, [dx, dy]: Extent) -> Extent {
    [x.div_ceil(dx), y.div_ceil(dy)]
}

struct Shape {
    color: Extent,
    luma: [Extent; LEVELS],
    grid: [Extent; LEVELS],
    mask: Extent,
}

impl Shape {
    fn new(color: Extent) -> Self {
        let first = reduce(color, [4, 4]);
        let second = reduce(first, [2, 2]);
        let luma = [first, second, reduce(second, [2, 2])];
        Self { color, luma, grid: luma.map(|extent| reduce(extent, [8, 8])), mask: reduce(color, [2, 2]) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Image(usize);

struct Texture {
    resource: ID3D12Resource,
    format: DXGI_FORMAT,
}

struct Images {
    frames: [Image; 2],
    luma: [[Image; LEVELS]; 2],
    search: [[Image; 2]; LEVELS],
    flows: [Image; 2],
    mask: [Image; 2],
    projected: Image,
    offsets: Image,
    cut: Image,
    generated: Image,
}

impl Images {
    fn allocate(shape: &Shape) -> Result<(Self, Vec<Texture>), String> {
        let mut textures = Vec::new();
        let mut image = |size: Extent, format, flags| -> Result<Image, String> {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(size[0]),
                Height: size[1],
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            let resource = crate::dlssfg::texture(&desc, READ)
                .ok_or_else(|| format!("Lemon FG could not allocate a {size:?} {format:?} texture"))?;
            let index = Image(textures.len());
            textures.push(Texture { resource, format });
            Ok(index)
        };
        let frames = [
            image(shape.color, COLOR, D3D12_RESOURCE_FLAG_NONE)?,
            image(shape.color, COLOR, D3D12_RESOURCE_FLAG_NONE)?,
        ];
        let mut work = |extent| image(extent, WORK, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        let mut pyramid = || -> Result<[Image; LEVELS], String> {
            Ok([work(shape.luma[0])?, work(shape.luma[1])?, work(shape.luma[2])?])
        };
        let luma = [pyramid()?, pyramid()?];
        let mut pair = |extent| -> Result<[Image; 2], String> { Ok([work(extent)?, work(extent)?]) };
        let search = [pair(shape.grid[0])?, pair(shape.grid[1])?, pair(shape.grid[2])?];
        let flows = pair(shape.grid[0])?;
        let mask = pair(shape.mask)?;
        let projected = work(shape.grid[0])?;
        let offsets = work(shape.grid[0])?;
        let cut = work([1, 1])?;
        let generated = image(shape.color, COLOR, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)?;
        Ok((Self { frames, luma, search, flows, mask, projected, offsets, cut, generated }, textures))
    }
}

struct Pass {
    kernel: Kernel,
    inputs: [Option<Image>; SRVS],
    output: Image,
    dispatch: Extent,
    constants: [u32; CONSTANTS],
}

impl Pass {
    fn new(kernel: Kernel, inputs: &[Option<Image>], output: Image, dispatch: Extent, args: &[u32]) -> Self {
        let mut pass = Self { kernel, inputs: [None; SRVS], output, dispatch, constants: [0; CONSTANTS] };
        pass.inputs[..inputs.len()].copy_from_slice(inputs);
        pass.constants[..args.len()].copy_from_slice(args);
        pass
    }
}

struct Plan {
    capture_and_search: Vec<Pass>,
    interpolate: [Pass; 3],
}

impl Plan {
    fn passes(&self) -> impl Iterator<Item = &Pass> {
        self.capture_and_search.iter().chain(&self.interpolate)
    }

    fn len(&self) -> usize {
        self.capture_and_search.len() + self.interpolate.len()
    }
}

fn plan(i: &Images, shape: &Shape, slot: usize) -> Plan {
    let other = 1 - slot;
    let [width, height] = shape.color;
    let [mw, mh] = shape.mask;
    let [lw, lh] = shape.luma[0];
    let [gw, gh] = shape.grid[0];
    let mut passes = Vec::new();
    for level in 0..LEVELS {
        let (input, [sw, sh]) = if level == 0 {
            (i.frames[slot], shape.color)
        } else {
            (i.luma[slot][level - 1], shape.luma[level - 1])
        };
        let [w, h] = shape.luma[level];
        passes.push(Pass::new(
            Kernel::Luma, &[Some(input)], i.luma[slot][level], reduce([w, h], [8, 8]),
            &[sw, sh, w, h, u32::from(level != 0)],
        ));
    }
    passes.push(Pass::new(
        Kernel::SceneCut, &[Some(i.frames[other]), Some(i.frames[slot])], i.cut, [1, 1], &[width, height],
    ));

    let mut search = |level: usize, mode, input, input_level: usize, output| {
        let [w, h] = shape.luma[level];
        let [gx, gy] = shape.grid[level];
        let [ix, iy] = shape.grid[input_level];
        passes.push(Pass::new(
            Kernel::Search,
            &[Some(i.luma[other][level]), Some(i.luma[slot][level]), input, Some(i.flows[other]), Some(i.cut)],
            output,
            [gx, gy],
            &[w, h, gx, gy, ix, iy, mode, 0, (1.0f32 / (1 << level) as f32).to_bits(), 0.2f32.to_bits(), 1.0f32.to_bits()],
        ));
    };
    const EXHAUSTIVE: u32 = 0;
    const FROM_COARSER: u32 = 1;
    const REFINE: u32 = 2;
    search(2, EXHAUSTIVE, None, 2, i.search[2][0]);
    search(2, REFINE, Some(i.search[2][0]), 2, i.search[2][1]);
    search(2, REFINE, Some(i.search[2][1]), 2, i.search[2][0]);
    search(1, FROM_COARSER, Some(i.search[2][0]), 2, i.search[1][0]);
    search(1, REFINE, Some(i.search[1][0]), 1, i.search[1][1]);
    search(0, FROM_COARSER, Some(i.search[1][1]), 1, i.search[0][0]);

    let field_dispatch = reduce(shape.grid[0], [8, 8]);
    passes.push(Pass::new(Kernel::Median, &[Some(i.search[0][0])], i.flows[slot], field_dispatch, &[gw, gh]));
    for (mode, first, second, output) in [
        (0, i.frames[other], i.frames[slot], i.mask[0]),
        (1, i.mask[0], i.mask[0], i.mask[1]),
        (2, i.mask[1], i.mask[1], i.mask[0]),
    ] {
        passes.push(Pass::new(
            Kernel::Still, &[Some(first), Some(second)], output, reduce(shape.mask, [8, 8]),
            &[mw, mh, width, height, mode],
        ));
    }
    let interpolate = [
        Pass::new(Kernel::Project, &[Some(i.flows[slot])], i.projected, field_dispatch, &[gw, gh]),
        Pass::new(Kernel::Median, &[Some(i.projected)], i.offsets, field_dispatch, &[gw, gh]),
        Pass::new(
            Kernel::Generate,
            &[Some(i.frames[other]), Some(i.frames[slot]), Some(i.offsets), Some(i.mask[0]), Some(i.cut)],
            i.generated,
            reduce(shape.color, [16, 8]),
            &[width, height, lw, lh, gw, gh, mw, mh],
        ),
    ];
    Plan { capture_and_search: passes, interpolate }
}

fn interpolation_times(count: usize) -> Option<impl ExactSizeIterator<Item = f32>> {
    matches!(count, 1 | 2 | 3 | 5).then(|| (0..count).map(move |i| (i + 1) as f32 / (count + 1) as f32))
}

#[derive(Default)]
struct History {
    slot: usize,
    has_picture: bool,
    has_flow: bool,
    title_frame: Option<u64>,
}

impl History {
    fn record(&mut self, reset: bool, frame: Option<u64>) -> (usize, bool, bool) {
        // Some flips contain no usable image. Do not warp across such a
        // gap, even if the elapsed time still looks like a normal interval.
        let adjacent = match (self.title_frame, frame) {
            (Some(old), Some(new)) => old.checked_add(1) == Some(new),
            (None, None) => true,
            _ => false,
        };
        self.title_frame = frame;
        let pair = self.has_picture && !reset && adjacent;
        let temporal = pair && self.has_flow;
        let slot = self.slot;
        self.slot ^= 1;
        self.has_picture = true;
        self.has_flow = pair;
        (slot, pair, temporal)
    }
}

pub(crate) struct Context {
    size: Extent,
    shared: &'static Shared,
    textures: Vec<Texture>,
    heap: ID3D12DescriptorHeap,
    tables: [Vec<D3D12_GPU_DESCRIPTOR_HANDLE>; 2],
    plans: [Plan; 2],
    frames: [Image; 2],
    cut: Image,
    generated: Image,
    history: History,
}

impl Context {
    #[cfg(test)]
    pub(crate) fn wave_search(&self) -> bool {
        self.shared.wave_search
    }

    pub(crate) fn make(size: Extent, format: DXGI_FORMAT) -> Result<Self, String> {
        if !supported_format(format) || size.contains(&0) || size.iter().any(|&v| v > D3D12_REQ_TEXTURE2D_U_OR_V_DIMENSION) {
            return Err(format!("Lemon FG cannot use {size:?} {format:?}"));
        }
        let shared = shared()?;
        let device = &crate::host::host().ok_or("Lemon FG: no host device")?.device;
        let shape = Shape::new(size);
        let (images, textures) = Images::allocate(&shape)?;
        let plans = [plan(&images, &shape, 0), plan(&images, &shape, 1)];
        let count = plans.iter().map(Plan::len).sum::<usize>() * (SRVS + 1);
        // SAFETY: a sized descriptor heap. Its descriptors are populated once
        // before any command list can reference it.
        let heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: count as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        }
        .map_err(|error| format!("Lemon FG descriptors: {error}"))?;
        let tables = descriptors(device, &heap, &plans, &textures);
        Ok(Self {
            size, shared, textures, heap, tables, plans, frames: images.frames,
            cut: images.cut, generated: images.generated, history: History::default(),
        })
    }

    #[cfg(test)]
    pub(crate) fn generate(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        input: &ID3D12Resource,
        output: &ID3D12Resource,
        frame_ms: f32,
        reset: bool,
    ) -> Result<bool, String> {
        self.generate_many(list, input, std::slice::from_ref(output), frame_ms, reset)
    }

    #[cfg(test)]
    pub(crate) fn generate_many(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        input: &ID3D12Resource,
        outputs: &[ID3D12Resource],
        frame_ms: f32,
        reset: bool,
    ) -> Result<bool, String> {
        self.record_many(list, input, outputs, frame_ms, reset, None).map(|(generated, _)| generated)
    }

    pub(crate) fn generate_many_with_capture(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        input: &ID3D12Resource,
        outputs: &[ID3D12Resource],
        frame_ms: f32,
        reset: bool,
        title_frame: u64,
    ) -> Result<(bool, Option<CaptureBatch>), String> {
        self.record_many(list, input, outputs, frame_ms, reset, Some(title_frame))
    }

    /// Record on the presentation direct queue. The input is in NON_PIXEL_SHADER_RESOURCE
    /// and the ordered outputs start and end in UNORDERED_ACCESS. The caller supplies
    /// nonaliasing textures, retains them, the context and any capture batch through the
    /// submission fence, and passes reset after any discarded list.
    fn record_many(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        input: &ID3D12Resource,
        outputs: &[ID3D12Resource],
        frame_ms: f32,
        reset: bool,
        title_frame: Option<u64>,
    ) -> Result<(bool, Option<CaptureBatch>), String> {
        let Some(times) = interpolation_times(outputs.len()) else {
            self.history = History::default();
            return Err("Lemon FG supports 1, 2, 3 or 5 interpolated frames per title pair".into());
        };
        if !matches_picture(input, self.size)
            || outputs.iter().enumerate().any(|(i, output)| {
                input == output || outputs[..i].contains(output) || !matches_picture(output, self.size)
            })
        {
            self.history = History::default();
            return Err("Lemon FG received incompatible presentation textures".into());
        }
        let previous_title_frame = self.history.title_frame;
        let (slot, pair, temporal) = self.history.record(reset || !crate::vi_fg::interval_valid(frame_ms), title_frame);
        let captured = &self.textures[self.frames[slot].0].resource;
        let plan = &self.plans[slot];
        let (search_tables, interpolation_tables) = self.tables[slot].split_at(plan.capture_and_search.len());
        // SAFETY: these are distinct, matching resources. All internal textures
        // are in READ at list boundaries. The same direct queue orders both
        // history slots, intermediate writes and the final presentation copy.
        unsafe {
            list.ResourceBarrier(&[transition(input, READ, COPY_SRC), transition(captured, READ, COPY_DST)]);
            list.CopyResource(captured, input);
            list.ResourceBarrier(&[transition(input, COPY_SRC, READ), transition(captured, COPY_DST, READ)]);
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetComputeRootSignature(&self.shared.root);
            let dispatch = |pass: &Pass, table: D3D12_GPU_DESCRIPTOR_HANDLE, time: f32| {
                let target = &self.textures[pass.output.0].resource;
                let mut constants = pass.constants;
                match pass.kernel {
                    Kernel::Search => constants[7] = u32::from(temporal),
                    Kernel::Project => constants[2] = time.to_bits(),
                    Kernel::Generate => {
                        constants[8] = time.to_bits();
                        // Reject conflicting warps even for a single midpoint. At 2x
                        // an unresolved 50/50 blend makes both edges visible.
                        constants[9] = if outputs.len() == 1 { 2 } else { 1 };
                    }
                    _ => {}
                }
                list.ResourceBarrier(&[transition(target, READ, WRITE)]);
                list.SetPipelineState(&self.shared.pipelines[pass.kernel as usize]);
                list.SetComputeRootDescriptorTable(1, table);
                list.SetComputeRoot32BitConstants(0, CONSTANTS as u32, constants.as_ptr().cast(), 0);
                list.Dispatch(pass.dispatch[0], pass.dispatch[1], 1);
                let after = if pass.kernel == Kernel::Generate { COPY_SRC } else { READ };
                list.ResourceBarrier(&[transition(target, WRITE, after)]);
            };
            for (pass, &table) in plan.capture_and_search.iter().zip(search_tables) {
                if !pair && pass.kernel != Kernel::Luma {
                    return Ok((false, None));
                }
                dispatch(pass, table, 0.0);
            }
            let generated = &self.textures[self.generated.0].resource;
            for (output, time) in outputs.iter().zip(times) {
                for (pass, &table) in plan.interpolate.iter().zip(interpolation_tables) {
                    dispatch(pass, table, time);
                }
                list.ResourceBarrier(&[transition(output, WRITE, COPY_DST)]);
                list.CopyResource(output, generated);
                list.ResourceBarrier(&[transition(output, COPY_DST, WRITE), transition(generated, COPY_SRC, READ)]);
            }
        }
        let capture = title_frame.and_then(|title_frame| {
            let batch = CaptureBatch::begin(self.size, outputs.len(), previous_title_frame?, title_frame)?;
            batch.record(list, &self.textures[self.frames[1 - slot].0].resource, captured, outputs,
                         &self.textures[self.cut.0].resource);
            Some(batch)
        });
        Ok((true, capture))
    }
}

fn descriptors(
    device: &ID3D12Device,
    heap: &ID3D12DescriptorHeap,
    plans: &[Plan; 2],
    textures: &[Texture],
) -> [Vec<D3D12_GPU_DESCRIPTOR_HANDLE>; 2] {
    // SAFETY: every table is a disjoint range inside the heap; every input is
    // a texture SRV or a typed null, and every output is an allocated UAV.
    unsafe {
        let cpu = heap.GetCPUDescriptorHandleForHeapStart().ptr;
        let gpu = heap.GetGPUDescriptorHandleForHeapStart().ptr;
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let mut index = 0;
        std::array::from_fn(|slot| {
            plans[slot]
                .passes()
                .map(|pass| {
                    let table = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu + (index * step) as u64 };
                    for input in pass.inputs {
                        let input = input.map(|id| &textures[id.0]);
                        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                            Format: input.map_or(WORK, |t| t.format),
                            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                                Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() },
                            },
                        };
                        let dest = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu + index * step };
                        device.CreateShaderResourceView(input.map(|t| &t.resource), Some(&desc), dest);
                        index += 1;
                    }
                    let output = &textures[pass.output.0];
                    let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                        Format: output.format,
                        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
                    };
                    let dest = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu + index * step };
                    device.CreateUnorderedAccessView(&output.resource, None::<&ID3D12Resource>, Some(&desc), dest);
                    index += 1;
                    table
                })
                .collect()
        })
    }
}

fn matches_picture(resource: &ID3D12Resource, size: Extent) -> bool {
    // SAFETY: query this resource's immutable description.
    let desc = unsafe { resource.GetDesc() };
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Width == u64::from(size[0])
        && desc.Height == size[1]
        && desc.Format == COLOR
        && desc.MipLevels == 1
        && desc.DepthOrArraySize == 1
        && desc.SampleDesc.Count == 1
        && desc.SampleDesc.Quality == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_multipliers_have_ordered_interior_frames() {
        for (count, expected) in [
            (1, &[0.5][..]),
            (2, &[1.0 / 3.0, 2.0 / 3.0]),
            (3, &[0.25, 0.5, 0.75]),
            (5, &[1.0 / 6.0, 1.0 / 3.0, 0.5, 2.0 / 3.0, 5.0 / 6.0]),
        ] {
            assert_eq!(interpolation_times(count).unwrap().collect::<Vec<_>>(), expected);
        }
        for count in [0, 4, 6, usize::MAX] {
            assert!(interpolation_times(count).is_none());
        }
    }

    #[test]
    fn reset_keeps_only_the_fresh_picture() {
        let mut history = History::default();
        assert_eq!(history.record(false, None), (0, false, false));
        assert_eq!(history.record(false, None), (1, true, false));
        assert_eq!(history.record(false, None), (0, true, true));
        assert_eq!(history.record(true, None), (1, false, false));
        assert_eq!(history.record(false, None), (0, true, false));
        assert_eq!(history.record(false, None), (1, true, true));
    }


    #[test]
    fn history_never_pairs_across_a_missing_or_repeated_present() {
        let mut h = History::default();
        assert_eq!(h.record(false, Some(41)), (0, false, false));
        assert_eq!(h.record(false, Some(42)), (1, true, false));
        assert_eq!(h.record(false, Some(44)), (0, false, false));
        assert_eq!(h.record(false, Some(45)), (1, true, false));
        assert_eq!(h.record(false, Some(46)), (0, true, true));
        assert_eq!(h.record(false, Some(46)), (1, false, false));
        assert_eq!(h.record(false, Some(17)), (0, false, false));
        assert_eq!(h.record(false, Some(18)), (1, true, false));
        assert_eq!(h.record(true, Some(19)), (0, false, false));
    }

    #[test]
    fn odd_sizes_cover_edges_and_all_three_luma_levels() {
        let shape = Shape::new([1921, 1081]);
        assert_eq!(shape.luma, [[481, 271], [241, 136], [121, 68]]);
        assert_eq!(shape.grid, [[61, 34], [31, 17], [16, 9]]);
        assert_eq!(shape.mask, [961, 541]);
        assert_eq!(reduce(shape.color, [16, 8]), [121, 136]);
        assert_eq!(Shape::new([1, 1]).grid, [[1, 1]; 3]);
    }
}
