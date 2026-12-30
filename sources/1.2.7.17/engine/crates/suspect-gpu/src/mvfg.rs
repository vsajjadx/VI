//! The layer's own frame generation from the title's motion vectors and depth: the third of [`crate::dlssfg`]'s
//! generators, beside NVIDIA's and AMD's. It needs neither vendor's runtime, so it runs on any card, and it generates
//! one to five frames to each of the title's (2x to 6x).
//!
//! Ported from the frame generator written for the PS5 version of the same title (`mvfg.hlsl` says where from). Its
//! rules were tuned there against real frames: B's texels are carried to the time being generated (the nearest wins a
//! place), the gaps that leaves get their motion from a pyramid fill checked against A's own motion, and each pixel of
//! the generated frame is taken from A and B where both see it, from the one that does where only one does, and from
//! the same place in both where the title's motion does not describe what is shown (shading that stays in place on
//! screen, text outside the interface plane).
//!
//! It is given what FSR's generation is given ([`Frame`]) and keeps the rest itself: the frame before's picture,
//! depth and motion vectors, copied at the end of each generation into textures of its own. The first frame after it
//! is made, or after a reset, has no frame before: the generated frames are the title's picture.
//!
//! The passes are recorded on [`crate::dlssfg`]'s list, with a root signature, pipelines and a shader-visible heap of
//! their own; the shaders are compiled by `D3DCompile` when the first context is made (`crate::host::compile`,
//! cs_5_1). A failure there makes no context, and [`crate::dlssfg`] says why.
//!
//! [`interface`] is a pass of the same shader for any generator given the title's picture without its interface
//! ([`crate::hudless`]): it puts the interface back, unmoved, over the frames generated from such pictures.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::transition;

const SOURCE: &str = include_str!("mvfg.hlsl");

/// The shader for `pass`; in tests of the file `SUSPECT_TEST_MVFG_HLSL` names, to compare two of them.
fn source(pass: usize) -> String {
    #[cfg(test)]
    if let Ok(file) = std::env::var("SUSPECT_TEST_MVFG_HLSL") {
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
        return format!("#define PASS {pass}\n{text}");
    }
    // For finding faults: the file `SUSPECT_MVFG_HLSL` names in its place, to see a change in the game without a new
    // build. A file that cannot be read is said and the shader built in is used.
    if let Some(file) = std::env::var_os("SUSPECT_MVFG_HLSL").filter(|v| !v.is_empty()) {
        match std::fs::read_to_string(&file) {
            Ok(text) => {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| tracing::warn!(file = %file.to_string_lossy(), "MVFG frame generation: its shader is read from SUSPECT_MVFG_HLSL"));
                return format!("#define PASS {pass}\n{text}");
            }
            Err(why) => tracing::warn!(file = %file.to_string_lossy(), "MVFG frame generation: SUSPECT_MVFG_HLSL cannot be read ({why}), the shader built in is used"),
        }
    }
    format!("#define PASS {pass}\n{SOURCE}")
}

/// For finding faults: `SUSPECT_MVFG_DUMP=<folder>` writes what generations are given and make, to make the same frames
/// again outside the game (the test `dumps_from_the_game_are_made`). When `<folder>\pide.txt` is there it is taken away,
/// and each of the next generations (as many as the number in it, 8 with none, 24 at most) is written to
/// `<folder>\<burst>-<n>.mvfg`: lines of text that say what follows, up to a line `end`, then each texture as it was
/// read back, row after row without padding. `<folder>\<burst>.hecho` is written with the last one. Without the
/// variable nothing is done.
mod dump {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use crate::host::transition;

    /// Generations between the copy of a read-back and its reading: its list has run long before.
    const LATER: u32 = 12;

    struct Piece {
        name: &'static str,
        buffer: ID3D12Resource,
        placed: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
        format: i32,
    }

    struct Shot {
        file: PathBuf,
        done: Option<PathBuf>,
        said: String,
        pieces: Vec<Piece>,
        due: u32,
    }

    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Shot {}

    struct State {
        left: u32,
        burst: u32,
        n: u32,
        calls: u32,
        waiting: Vec<Shot>,
    }

    fn folder() -> Option<&'static PathBuf> {
        static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
        FOLDER
            .get_or_init(|| {
                let folder = std::env::var_os("SUSPECT_MVFG_DUMP").filter(|v| !v.is_empty()).map(PathBuf::from)?;
                tracing::warn!(folder = %folder.display(), "MVFG frame generation: SUSPECT_MVFG_DUMP is set, generations are written when pide.txt is there");
                Some(folder)
            })
            .as_ref()
    }

    /// The bytes of one texel as a read-back gives them, by the format of its footprint; None: one not known here.
    pub(super) fn texel_bytes(format: DXGI_FORMAT) -> Option<usize> {
        Some(match format {
            DXGI_FORMAT_R16G16B16A16_TYPELESS | DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_UNORM => 8,
            DXGI_FORMAT_R32G32_TYPELESS | DXGI_FORMAT_R32G32_FLOAT => 8,
            DXGI_FORMAT_R10G10B10A2_TYPELESS | DXGI_FORMAT_R10G10B10A2_UNORM => 4,
            DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => 4,
            DXGI_FORMAT_B8G8R8A8_TYPELESS | DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8X8_UNORM => 4,
            DXGI_FORMAT_R16G16_TYPELESS | DXGI_FORMAT_R16G16_FLOAT | DXGI_FORMAT_R16G16_UNORM | DXGI_FORMAT_R16G16_SNORM => 4,
            DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_FLOAT => 4,
            DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_R24_UNORM_X8_TYPELESS => 4,
            DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_R16_FLOAT | DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_UNORM => 2,
            _ => return None,
        })
    }

    /// Called once in each generation, with its textures and the state each is in (and is left in).
    pub(super) fn record(
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        said: impl FnOnce() -> String,
        textures: &[(&'static str, &ID3D12Resource, D3D12_RESOURCE_STATES)],
    ) {
        let Some(folder) = folder() else { return };
        static STATE: Mutex<State> = Mutex::new(State { left: 0, burst: 0, n: 0, calls: 0, waiting: Vec::new() });
        let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        s.calls = s.calls.wrapping_add(1);
        for shot in &mut s.waiting {
            shot.due = shot.due.saturating_sub(1);
        }
        while s.waiting.first().is_some_and(|shot| shot.due == 0) {
            let shot = s.waiting.remove(0);
            std::thread::spawn(move || write(shot));
        }
        if s.left == 0 && s.calls % 4 == 0 {
            let ask = folder.join("pide.txt");
            if let Ok(text) = std::fs::read_to_string(&ask) {
                let _ = std::fs::remove_file(&ask);
                s.left = text.trim().parse().unwrap_or(8).clamp(1, 24);
                s.burst += 1;
                s.n = 0;
            }
        }
        if s.left == 0 {
            return;
        }
        s.left -= 1;
        s.n += 1;
        let mut pieces = Vec::with_capacity(textures.len());
        for &(name, texture, state) in textures {
            // SAFETY: an open list and a live texture in `state`, left in it.
            unsafe {
                let desc = texture.GetDesc();
                if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count != 1 {
                    continue;
                }
                list.ResourceBarrier(&[transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let got = crate::capture::read_back(device, list, texture);
                list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
                if let Some((buffer, placed)) = got {
                    pieces.push(Piece { name, buffer, placed, format: desc.Format.0 });
                }
            }
        }
        let shot = Shot {
            file: folder.join(format!("{}-{}.mvfg", s.burst, s.n)),
            done: (s.left == 0).then(|| folder.join(format!("{}.hecho", s.burst))),
            said: said(),
            pieces,
            due: LATER,
        };
        s.waiting.push(shot);
    }

    fn write(shot: Shot) {
        let made = (|| -> std::io::Result<()> {
            let mut said = shot.said.clone();
            let mut data = Vec::new();
            for piece in &shot.pieces {
                let print = piece.placed.Footprint;
                let Some(each) = texel_bytes(print.Format) else {
                    said += &format!("unknown {} {} {}\n", piece.name, piece.format, print.Format.0);
                    continue;
                };
                let (width, height, pitch) = (print.Width as usize, print.Height as usize, print.RowPitch as usize);
                let mut ptr = std::ptr::null_mut();
                // SAFETY: a read-back buffer of ours whose list has run; the rows are inside its footprint.
                unsafe {
                    if piece.buffer.Map(0, None, Some(&mut ptr)).is_err() || ptr.is_null() {
                        said += &format!("unread {}\n", piece.name);
                        continue;
                    }
                    said += &format!("piece {} {} {} {width} {height} {each} {}\n", piece.name, piece.format, print.Format.0, data.len());
                    for row in 0..height {
                        let from = ptr.cast::<u8>().add(piece.placed.Offset as usize + row * pitch);
                        data.extend_from_slice(std::slice::from_raw_parts(from, width * each));
                    }
                    piece.buffer.Unmap(0, None);
                }
            }
            said += "end\n";
            let part = shot.file.with_extension("tmp");
            let mut file = std::fs::File::create(&part)?;
            file.write_all(said.as_bytes())?;
            file.write_all(&data)?;
            drop(file);
            std::fs::rename(&part, &shot.file)?;
            if let Some(done) = &shot.done {
                std::fs::write(done, b"")?;
            }
            Ok(())
        })();
        if let Err(why) = made {
            tracing::warn!(file = %shot.file.display(), "MVFG frame generation: a generation was not written ({why})");
        }
    }
}

/// The most frames generated to one of the title's.
pub(crate) const MOST: u32 = 5;

/// Pyramid levels below the render size (7 textures in all).
const LEVELS: usize = 6;

/// Descriptors in one generated frame's table: t0-t5, then u0 (dilated motion), u1 (keys), u2-u8 (the levels),
/// u9 (the output).
const TABLE: u32 = 16;
const SRVS: u32 = 6;

/// Tables in our heap, used as a ring: each lasts until its list has run.
const TABLES: u32 = 96;

/// The constants' 32-bit values (`Constants` in the shader).
const CONSTANTS: u32 = 16;

/// The passes, by the shader's PASS number.
const CLEAR: usize = 0;
const PREP: usize = 1;
const KEYS: usize = 2;
const SCATTER: usize = 3;
const DOWN: usize = 4;
const UP: usize = 5;
const RESOLVE: usize = 6;
const INTERFACE: usize = 7;
const PASSES: usize = 8;

// The shader's flags.
const F_DEPTH_INVERTED: u32 = 1;
const F_HDR: u32 = 2;
const F_SHOW_B: u32 = 4;

/// The rules turned off for comparing, as the shader's flag bits: `SUSPECT_MVFG_OFF`, names separated by commas
/// (nogap, noedge, noshade, nocore, noboth, nofringe), and `mvflip` for vectors that point the other way.
fn switches() -> u32 {
    static FLAGS: OnceLock<u32> = OnceLock::new();
    *FLAGS.get_or_init(|| {
        let Ok(list) = std::env::var("SUSPECT_MVFG_OFF") else { return 0 };
        let mut flags = 0;
        for name in list.split(',').map(str::trim) {
            flags |= match name {
                "nogap" => 8,
                "noedge" => 16,
                "noshade" => 32,
                "nocore" => 64,
                "noboth" => 128,
                "mvflip" => 256,
                "nofringe" => 0x8000_0000,
                _ => 0,
            };
        }
        if flags != 0 {
            tracing::info!(flags = format_args!("{flags:#x}"), "MVFG frame generation: rules off by SUSPECT_MVFG_OFF={list}");
        }
        flags
    })
}

/// `Constants` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    rsz: [u32; 2],
    rsz_a: [u32; 2],
    osz: [u32; 2],
    vscale: [f32; 2],
    vscale_a: [f32; 2],
    t: f32,
    level: u32,
    flags: u32,
    near: f32,
    far: f32,
    pad: u32,
}
const _: () = assert!(size_of::<Constants>() == CONSTANTS as usize * 4);

/// What one generation is given.
pub(crate) struct Frame<'a> {
    /// Our copies of the frame's depth and motion vectors, in the state of a shader's read outside the pixel stage.
    pub depth: &'a ID3D12Resource,
    pub vectors: &'a ID3D12Resource,
    /// The title's picture, in the same state; and the generated ones' textures, in the state of unordered access.
    /// Each is left as it was.
    pub picture: &'a ID3D12Resource,
    pub outputs: &'a [ID3D12Resource],
    pub size: [u32; 2],
    pub format: DXGI_FORMAT,
    /// The part of the depth and motion vectors in use, and the vectors' scale to its pixels.
    pub render: [u32; 2],
    pub vectors_scale: [f32; 2],
    /// The two plane distances, in the title's order.
    pub planes: [f32; 2],
    pub depth_inverted: bool,
    pub reset: bool,
    /// `picture` is without the title's interface ([`interface`] puts it back over the outputs). A frame of the other
    /// kind than the one before starts anew: between the two the interface would be taken for a change of the scene.
    pub bare: bool,
}

/// The root signature, the pipelines and the heap, made once for the run.
struct Shared {
    root: ID3D12RootSignature,
    pipelines: Vec<ID3D12PipelineState>,
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

fn shared(device: &ID3D12Device) -> Result<&'static Shared, String> {
    static SHARED: OnceLock<Result<Shared, String>> = OnceLock::new();
    SHARED.get_or_init(|| Shared::new(device)).as_ref().map_err(Clone::clone)
}

impl Shared {
    fn new(device: &ID3D12Device) -> Result<Shared, String> {
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: count,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: at,
        };
        let ranges = [
            range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, SRVS, 0),
            range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, TABLE - SRVS, SRVS),
        ];
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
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
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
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
        // SAFETY: the description points at the live parameters, ranges and sampler; the blob's bytes are used
        // before it is dropped; plain heap creation and queries.
        let (root, views) = unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
                .map_err(|e| format!("its root signature ({e})"))?;
            let blob = blob.ok_or("its root signature (no blob)")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature =
                device.CreateRootSignature(0, bytes).map_err(|e| format!("its root signature ({e})"))?;
            let views: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: TABLE * TABLES,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| format!("its heap ({e})"))?;
            (root, views)
        };
        let started = std::time::Instant::now();
        let mut pipelines = Vec::with_capacity(PASSES);
        for pass in 0..PASSES {
            let code = crate::host::compile(&source(pass), windows::core::s!("main"), windows::core::s!("cs_5_1"))
                .map_err(|e| format!("its pass {pass} did not compile ({e})"))?;
            // SAFETY: the description points at the live code and root signature through the call.
            let pso = unsafe {
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                })
            }
            .map_err(|e| format!("its pass {pass}'s pipeline ({e})"))?;
            pipelines.push(pso);
        }
        tracing::info!(ms = started.elapsed().as_millis() as u64, "MVFG frame generation: {PASSES} passes compiled");
        // SAFETY: plain queries of a live heap and device.
        unsafe {
            Ok(Shared {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                root,
                pipelines,
                next: AtomicU32::new(0),
            })
        }
    }
}

/// The frame before: our copies of its picture, depth and motion vectors, the part of the latter in use and their
/// scale; `valid` once a generation has copied them.
struct History {
    picture: ID3D12Resource,
    depth: Option<ID3D12Resource>,
    vectors: Option<ID3D12Resource>,
    render: [u32; 2],
    vectors_scale: [f32; 2],
    bare: bool,
    valid: bool,
}

/// A frame generation context: for pictures of one size and format, and inputs of one render size at most.
pub(crate) struct Context {
    size: [u32; 2],
    format: DXGI_FORMAT,
    render: [u32; 2],
    dilated: ID3D12Resource,
    keys: ID3D12Resource,
    levels: Vec<ID3D12Resource>,
    level_size: Vec<[u32; 2]>,
    history: Mutex<History>,
    /// The card memory it took, in bytes.
    pub(crate) memory: u64,
    history_memory: AtomicU64,
    replaced: Mutex<Vec<ID3D12Resource>>,
}

// SAFETY: D3D12 objects are free-threaded; the history is behind its lock.
unsafe impl Send for Context {}
// SAFETY: as above.
unsafe impl Sync for Context {}

fn heap_default() -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }
}

fn make_resource(desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES, what: &str) -> Result<ID3D12Resource, String> {
    make_counted(desc, state, what).map(|(made, _)| made)
}

fn make_counted(desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES, what: &str) -> Result<(ID3D12Resource, u64), String> {
    let host = crate::host::host().ok_or("no host device")?;
    let heap = heap_default();
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a resource.
    let bytes = unsafe {
        host.device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made)
            .map_err(|e| format!("{what} could not be made ({e})"))?;
        host.device.GetResourceAllocationInfo(0, &[*desc]).SizeInBytes
    };
    let made = made.ok_or_else(|| format!("{what} could not be made"))?;
    crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, &made);
    crate::residency::set_resource(&host.device, &made, crate::residency::Priority::Critical);
    Ok((made, bytes))
}

fn copied_whole(d: &D3D12_RESOURCE_DESC) -> bool {
    d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || d.Flags.0 & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL.0 != 0
        || d.SampleDesc.Count > 1
        || d.MipLevels != 1
        || d.DepthOrArraySize != 1
}

fn history_depth_desc(mut d: D3D12_RESOURCE_DESC, grid: [u32; 2]) -> D3D12_RESOURCE_DESC {
    if !copied_whole(&d) {
        d.Width = d.Width.min(u64::from(grid[0].max(1)));
        d.Height = d.Height.min(grid[1].max(1));
    }
    d
}

fn same_extent(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    (a.Width, a.Height, a.Format) == (b.Width, b.Height, b.Format)
}

fn texture_desc(size: [u32; 2], format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0].max(1)),
        Height: size[1].max(1),
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    }
}

/// The state our history copies rest in: a shader's read outside the pixel stage, as the inputs.
const HISTORY_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

/// A format a shader can read a texture of `format` through: depth formats and typeless ones by their data.
pub(crate) fn read_format(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_TYPELESS => DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_D32_FLOAT_S8X24_UINT | DXGI_FORMAT_R32G8X24_TYPELESS => DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS,
        DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_R24G8_TYPELESS => DXGI_FORMAT_R24_UNORM_X8_TYPELESS,
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_TYPELESS => DXGI_FORMAT_R16_UNORM,
        DXGI_FORMAT_R16G16_TYPELESS => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R32G32_TYPELESS => DXGI_FORMAT_R32G32_FLOAT,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => DXGI_FORMAT_R10G10B10A2_UNORM,
        other => other,
    }
}

/// A format the generated pictures can be written through (no sRGB storage).
fn write_format(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match read_format(format) {
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => DXGI_FORMAT_B8G8R8A8_UNORM,
        other => other,
    }
}

impl Context {
    /// A context for pictures of `size` and `format`, from inputs of `render` at most.
    pub(crate) fn make(size: [u32; 2], format: DXGI_FORMAT, render: [u32; 2]) -> Result<Context, String> {
        let host = crate::host::host().ok_or("no host device")?;
        shared(&host.device)?;
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let state = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let dilated = make_resource(&texture_desc(render, DXGI_FORMAT_R16G16B16A16_FLOAT, uav), state, "the dilated motion")?;
        let elements = u64::from(render[0].max(1)) * u64::from(render[1].max(1));
        let keys_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: elements * 4,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: uav,
            ..Default::default()
        };
        let keys = make_resource(&keys_desc, state, "the scatter keys")?;
        let mut levels = Vec::with_capacity(LEVELS + 1);
        let mut level_size = Vec::with_capacity(LEVELS + 1);
        let mut s = render;
        for l in 0..=LEVELS {
            if l > 0 {
                s = [s[0].div_ceil(2).max(1), s[1].div_ceil(2).max(1)];
            }
            levels.push(make_resource(&texture_desc(s, DXGI_FORMAT_R16G16B16A16_FLOAT, uav), state, "a motion level")?);
            level_size.push(s);
        }
        let picture = make_resource(&texture_desc(size, format, D3D12_RESOURCE_FLAG_NONE), HISTORY_REST, "the picture before")?;
        let memory = 8 * u64::from(render[0]) * u64::from(render[1]) * 2 + elements * 4 + 4 * u64::from(size[0]) * u64::from(size[1]);
        Ok(Context {
            size,
            format,
            render,
            dilated,
            keys,
            levels,
            level_size,
            history: Mutex::new(History {
                picture,
                depth: None,
                vectors: None,
                render: [0, 0],
                vectors_scale: [0.0, 0.0],
                bare: false,
                valid: false,
            }),
            memory,
            history_memory: AtomicU64::new(0),
            replaced: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn history_memory(&self) -> u64 {
        self.history_memory.load(Relaxed)
    }

    pub(crate) fn take_replaced(&self) -> Vec<ID3D12Resource> {
        std::mem::take(&mut *self.replaced.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Records the generation of `f.outputs.len()` frames between the frame before and `f`'s picture on `list`,
    /// at even steps; Err: what failed.
    pub(crate) fn generate(&self, list: &ID3D12GraphicsCommandList, f: &Frame) -> Result<(), String> {
        let host = crate::host::host().ok_or("no host device")?;
        let device = &host.device;
        let shared = shared(device)?;
        if f.size != self.size || f.format != self.format || f.render[0] > self.render[0] || f.render[1] > self.render[1] {
            return Err(format!(
                "the frame ({}x{} format {}, render {}x{}) does not fit the context",
                f.size[0], f.size[1], f.format.0, f.render[0], f.render[1]
            ));
        }
        let count = f.outputs.len().min(MOST as usize);
        if count == 0 {
            return Ok(());
        }
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        // Our copies of the frame's depth and motion vectors for the next generation: like the inputs, made again
        // when theirs change.
        let like = |r: &ID3D12Resource| {
            // SAFETY: a live resource.
            let mut d = unsafe { r.GetDesc() };
            d.Alignment = 0;
            d.Flags &= D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
            d
        };
        let fits = |ours: &Option<ID3D12Resource>, want: &D3D12_RESOURCE_DESC| {
            ours.as_ref().is_some_and(|o| {
                // SAFETY: live resources.
                let a = unsafe { o.GetDesc() };
                same_extent(&a, want)
            })
        };
        let depth_want = history_depth_desc(like(f.depth), self.render);
        let vectors_want = like(f.vectors);
        if !fits(&history.depth, &depth_want) || !fits(&history.vectors, &vectors_want) {
            let (depth, depth_bytes) = make_counted(&depth_want, HISTORY_REST, "the depth before")?;
            let (vectors, vectors_bytes) = make_counted(&vectors_want, HISTORY_REST, "the motion vectors before")?;
            let mut replaced = self.replaced.lock().unwrap_or_else(|e| e.into_inner());
            replaced.extend(history.depth.replace(depth));
            replaced.extend(history.vectors.replace(vectors));
            drop(replaced);
            self.history_memory.store(depth_bytes + vectors_bytes, Relaxed);
            tracing::debug!(
                width = depth_want.Width,
                height = depth_want.Height,
                cut = !copied_whole(&depth_want),
                history_memory_mb = (depth_bytes + vectors_bytes) / (1 << 20),
                card_memory_mb = (self.memory + depth_bytes + vectors_bytes) / (1 << 20),
                "frame generation: history copies made again"
            );
            history.valid = false;
        }
        let (Some(depth_a), Some(vectors_a)) = (history.depth.clone(), history.vectors.clone()) else {
            return Err("no copies of the frame before".to_owned());
        };
        let show_b = !history.valid || f.reset || history.bare != f.bare;
        let mut flags = switches();
        if f.depth_inverted {
            flags |= F_DEPTH_INVERTED;
        }
        if read_format(f.format) == DXGI_FORMAT_R16G16B16A16_FLOAT {
            flags |= F_HDR;
        }
        if show_b {
            flags |= F_SHOW_B;
        }
        let a_render = if history.valid { history.render } else { f.render };
        let a_scale = if history.valid { history.vectors_scale } else { f.vectors_scale };
        let base = Constants {
            rsz: [f.render[0].max(1), f.render[1].max(1)],
            rsz_a: [a_render[0].max(1), a_render[1].max(1)],
            osz: f.size,
            vscale: f.vectors_scale,
            vscale_a: a_scale,
            t: 0.5,
            level: 0,
            flags,
            near: f.planes[0],
            far: f.planes[1],
            pad: 0,
        };

        // The tables: one per generated frame, alike but for the output.
        let first = shared.next.fetch_add(count as u32, Relaxed);
        let srv = |resource: &ID3D12Resource, format: DXGI_FORMAT, at: D3D12_CPU_DESCRIPTOR_HANDLE| {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: read_format(format),
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
                },
            };
            // SAFETY: a live resource and a slot of our heap.
            unsafe { device.CreateShaderResourceView(resource, Some(&desc), at) };
        };
        let uav_tex = |resource: &ID3D12Resource, format: DXGI_FORMAT, at: D3D12_CPU_DESCRIPTOR_HANDLE| {
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
            };
            // SAFETY: a live resource and a slot of our heap.
            unsafe { device.CreateUnorderedAccessView(resource, None::<&ID3D12Resource>, Some(&desc), at) };
        };
        let format_of = |r: &ID3D12Resource| {
            // SAFETY: a live resource.
            unsafe { r.GetDesc() }.Format
        };
        let mut tables = Vec::with_capacity(count);
        for k in 0..count {
            let slot = (first + k as u32) % TABLES * TABLE;
            let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: shared.cpu + ((slot + at) * shared.step) as usize };
            srv(&history.picture, f.format, cpu(0));
            srv(f.picture, f.format, cpu(1));
            srv(f.depth, format_of(f.depth), cpu(2));
            srv(f.vectors, format_of(f.vectors), cpu(3));
            srv(&depth_a, format_of(&depth_a), cpu(4));
            srv(&vectors_a, format_of(&vectors_a), cpu(5));
            uav_tex(&self.dilated, DXGI_FORMAT_R16G16B16A16_FLOAT, cpu(6));
            let keys = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: self.render[0].max(1) * self.render[1].max(1),
                        ..Default::default()
                    },
                },
            };
            // SAFETY: a live buffer and a slot of our heap.
            unsafe { device.CreateUnorderedAccessView(&self.keys, None::<&ID3D12Resource>, Some(&keys), cpu(7)) };
            for (l, level) in self.levels.iter().enumerate() {
                uav_tex(level, DXGI_FORMAT_R16G16B16A16_FLOAT, cpu(8 + l as u32));
            }
            uav_tex(&f.outputs[k], write_format(f.format), cpu(15));
            tables.push(D3D12_GPU_DESCRIPTOR_HANDLE { ptr: shared.gpu + u64::from(slot * shared.step) });
        }

        let groups = |s: [u32; 2]| (s[0].div_ceil(8), s[1].div_ceil(8));
        let all_uav = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
            },
        };
        // SAFETY: an open list; our heap, root signature and pipelines, live for the run; tables written above;
        // resources that live at least as long as the list (the context's, kept by the caller until its lists have
        // run; the caller's inputs and pictures, likewise).
        unsafe {
            let dispatch = |pass: usize, table: D3D12_GPU_DESCRIPTOR_HANDLE, c: &Constants, size: [u32; 2]| {
                list.SetPipelineState(&shared.pipelines[pass]);
                list.SetComputeRoot32BitConstants(0, CONSTANTS, (c as *const Constants).cast(), 0);
                list.SetComputeRootDescriptorTable(1, table);
                let (x, y) = groups(size);
                list.Dispatch(x, y, 1);
                list.ResourceBarrier(std::slice::from_ref(&all_uav));
            };
            list.SetDescriptorHeaps(&[Some(shared.views.clone())]);
            list.SetComputeRootSignature(&shared.root);
            if !show_b {
                dispatch(PREP, tables[0], &base, f.render);
            }
            for (k, &table) in tables.iter().enumerate() {
                let mut c = base;
                c.t = (k + 1) as f32 / (count + 1) as f32;
                if !show_b {
                    dispatch(CLEAR, table, &c, f.render);
                    dispatch(KEYS, table, &c, f.render);
                    dispatch(SCATTER, table, &c, f.render);
                    for l in 0..LEVELS {
                        c.level = l as u32;
                        dispatch(DOWN, table, &c, self.level_size[l + 1]);
                    }
                    for l in (0..LEVELS).rev() {
                        c.level = l as u32;
                        dispatch(UP, table, &c, self.level_size[l]);
                    }
                    c.level = 0;
                }
                dispatch(RESOLVE, table, &c, f.size);
            }
            let input = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            dump::record(
                device,
                list,
                || {
                    format!(
                        "mvfg 1\nsize {} {}\nformat {}\nrender {} {}\nrender_a {} {}\nvscale {} {}\nvscale_a {} {}\nplanes {} {}\nflags {}\nshow_b {}\nbare {}\nreset {}\ncount {count}\n",
                        f.size[0], f.size[1], f.format.0, base.rsz[0], base.rsz[1], base.rsz_a[0], base.rsz_a[1], base.vscale[0], base.vscale[1],
                        base.vscale_a[0], base.vscale_a[1], base.near, base.far, base.flags, u8::from(show_b), u8::from(f.bare), u8::from(f.reset)
                    )
                },
                &[
                    ("picture_a", &history.picture, HISTORY_REST),
                    ("picture_b", f.picture, input),
                    ("depth_a", &depth_a, HISTORY_REST),
                    ("depth_b", f.depth, input),
                    ("vectors_a", &vectors_a, HISTORY_REST),
                    ("vectors_b", f.vectors, input),
                    ("made", &f.outputs[0], D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                ],
            );
            // This frame becomes the frame before.
            let copy = |from: &ID3D12Resource, to: &ID3D12Resource| {
                list.ResourceBarrier(&[
                    transition(from, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
                    transition(to, HISTORY_REST, D3D12_RESOURCE_STATE_COPY_DEST),
                ]);
                list.CopyResource(to, from);
                list.ResourceBarrier(&[
                    transition(from, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    transition(to, D3D12_RESOURCE_STATE_COPY_DEST, HISTORY_REST),
                ]);
            };
            copy(f.picture, &history.picture);
            if same_extent(&f.depth.GetDesc(), &depth_want) {
                copy(f.depth, &depth_a);
            } else {
                list.ResourceBarrier(&[
                    transition(f.depth, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
                    transition(&depth_a, HISTORY_REST, D3D12_RESOURCE_STATE_COPY_DEST),
                ]);
                let to = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&depth_a),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(f.depth),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let grid = D3D12_BOX {
                    left: 0,
                    top: 0,
                    front: 0,
                    right: depth_want.Width as u32,
                    bottom: depth_want.Height,
                    back: 1,
                };
                list.CopyTextureRegion(&to, 0, 0, 0, &from, Some(&grid));
                list.ResourceBarrier(&[
                    transition(f.depth, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    transition(&depth_a, D3D12_RESOURCE_STATE_COPY_DEST, HISTORY_REST),
                ]);
            }
            copy(f.vectors, &vectors_a);
        }
        history.render = f.render;
        history.vectors_scale = f.vectors_scale;
        history.bare = f.bare;
        history.valid = true;
        Ok(())
    }
}

/// Whether [`interface`] can run: its shader compiled (the first call compiles it).
pub(crate) fn interface_ready() -> bool {
    crate::host::host().is_some_and(|host| shared(&host.device).is_ok())
}

/// Records on `list` the title's interface put back over `outputs`, frames generated from its pictures without it:
/// where `picture` (the title's) and `hudless` (the same before the interface was drawn, [`crate::hudless`]) differ,
/// `picture`'s, unmoved, so the interface does not move with the scene. `picture` and `hudless` of `size` and
/// `format`, in the state of a shader's read outside the pixel stage; the outputs in that of unordered access; each
/// left as it was. Err: what failed.
pub(crate) fn interface(
    list: &ID3D12GraphicsCommandList,
    picture: &ID3D12Resource,
    hudless: &ID3D12Resource,
    outputs: &[ID3D12Resource],
    size: [u32; 2],
    format: DXGI_FORMAT,
) -> Result<(), String> {
    let host = crate::host::host().ok_or("no host device")?;
    let device = &host.device;
    let shared = shared(device)?;
    // SAFETY: live resources.
    let (a, b) = unsafe { (picture.GetDesc(), hudless.GetDesc()) };
    if (a.Width, a.Height) != (b.Width, b.Height) || read_format(a.Format) != read_format(b.Format) {
        return Err(format!(
            "the picture ({}x{} format {}) and the one without the interface ({}x{} format {}) differ",
            a.Width, a.Height, a.Format.0, b.Width, b.Height, b.Format.0
        ));
    }
    if outputs.is_empty() {
        return Ok(());
    }
    let mut flags = 0;
    if read_format(format) == DXGI_FORMAT_R16G16B16A16_FLOAT {
        flags |= F_HDR;
    }
    let constants = Constants { osz: size, flags, ..Default::default() };
    // One table a frame: t0 the picture, t1 the one without the interface, u9 the frame; the pass reads no other.
    let first = shared.next.fetch_add(outputs.len() as u32, Relaxed);
    let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: read_format(format),
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: write_format(format),
        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
    };
    let mut tables = Vec::with_capacity(outputs.len());
    for (k, output) in outputs.iter().enumerate() {
        let slot = (first + k as u32) % TABLES * TABLE;
        let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: shared.cpu + ((slot + at) * shared.step) as usize };
        // SAFETY: live resources and slots of our heap.
        unsafe {
            device.CreateShaderResourceView(picture, Some(&srv), cpu(0));
            device.CreateShaderResourceView(hudless, Some(&srv), cpu(1));
            device.CreateUnorderedAccessView(output, None::<&ID3D12Resource>, Some(&uav), cpu(15));
        }
        tables.push(D3D12_GPU_DESCRIPTOR_HANDLE { ptr: shared.gpu + u64::from(slot * shared.step) });
    }
    let all_uav = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
        },
    };
    // SAFETY: an open list; our heap, root signature and pipeline, live for the run; tables written above; the
    // caller's resources live until the list has run.
    unsafe {
        // (the generator's writes to the frames finished before they are read here)
        list.ResourceBarrier(std::slice::from_ref(&all_uav));
        list.SetDescriptorHeaps(&[Some(shared.views.clone())]);
        list.SetComputeRootSignature(&shared.root);
        list.SetPipelineState(&shared.pipelines[INTERFACE]);
        list.SetComputeRoot32BitConstants(0, CONSTANTS, (&constants as *const Constants).cast(), 0);
        for table in tables {
            list.SetComputeRootDescriptorTable(1, table);
            list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        }
        list.ResourceBarrier(std::slice::from_ref(&all_uav));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_passes_compile() {
        for pass in 0..PASSES {
            let code = crate::host::compile(&source(pass), windows::core::s!("main"), windows::core::s!("cs_5_1"))
                .unwrap_or_else(|e| panic!("mvfg pass {pass} failed to compile: {e}"));
            assert!(!code.is_empty(), "mvfg pass {pass} compiled to empty bytecode");
        }
    }

    type Texel<'a> = &'a dyn Fn(i32, i32) -> [u8; 4];

    fn half(v: f32) -> u16 {
        let b = v.to_bits();
        let (sign, exponent) = ((b >> 16) as u16 & 0x8000, (b >> 23 & 255) as i32 - 112);
        if exponent <= 0 { sign } else { sign | ((exponent.min(30) as u16) << 10) | ((b >> 13) as u16 & 0x3FF) }
    }

    /// The frame made on the card half way between the last two of `frames`, each the title's picture and the same
    /// without its interface, if that is given. All of it is at one depth, and `vector` px away in the frame before.
    /// None: there is no card.
    fn made(size: [u32; 2], vector: [f32; 2], frames: &[(Texel, Option<Texel>)]) -> Option<Vec<[u8; 4]>> {
        made_behind(size, vector, &|_, _| false, frames)
    }

    /// The same with something nearer in front, where `still` says so, that keeps its place (the car that is driven).
    fn made_behind(size: [u32; 2], vector: [f32; 2], still: &dyn Fn(i32, i32) -> bool, frames: &[(Texel, Option<Texel>)]) -> Option<Vec<[u8; 4]>> {
        let [x, y] = vector.map(|v| half(v).to_le_bytes());
        let depth = |a, b| if still(a, b) { 0.0125f32 } else { 0.01 }.to_le_bytes();
        let vectors = |a, b| if still(a, b) { [0; 4] } else { [x[0], x[1], y[0], y[1]] };
        made_from(size, size, frames, &[(&depth, &vectors)])
    }

    /// The same of any scene: `grids` has each frame's depth and vectors at the size of `render`, or one for all.
    fn made_from(size: [u32; 2], render: [u32; 2], frames: &[(Texel, Option<Texel>)], grids: &[(Texel, Texel)]) -> Option<Vec<[u8; 4]>> {
        let Some(host) = crate::host::host() else {
            eprintln!("skip: no D3D12 device");
            return None;
        };
        if let Err(why) = shared(&host.device) {
            panic!("the passes: {why}");
        }
        let [w, h] = size.map(|v| v as usize);
        let footprint = |texture: &ID3D12Resource| {
            let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
            let mut total = 0u64;
            // SAFETY: a live texture and room for the answers.
            unsafe {
                host.device.GetCopyableFootprints(&texture.GetDesc(), 0, 1, 0, Some(&mut footprint), None, None, Some(&mut total));
            }
            (footprint, total)
        };
        let list = host.new_list().expect("a list");
        list.mark_work();
        let sized = |size: [u32; 2], format: DXGI_FORMAT, texel: Texel| {
            let [w, h] = size.map(|v| v as usize);
            let texture = make_resource(&texture_desc(size, format, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST, "a test's").unwrap();
            let (placed, total) = footprint(&texture);
            let (upload, ptr) = list.upload(host, total).expect("upload buffer");
            for y in 0..h {
                for x in 0..w {
                    let at = placed.Offset as usize + y * placed.Footprint.RowPitch as usize + x * 4;
                    // SAFETY: inside the upload buffer of `total` bytes.
                    unsafe { ptr.add(at).cast::<[u8; 4]>().write_unaligned(texel(x as i32, y as i32)) };
                }
            }
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrow of a live texture for the call.
                pResource: unsafe { std::mem::transmute_copy(&texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let src = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(&upload) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: placed },
            };
            // SAFETY: an open list and live resources, held until it has run.
            unsafe {
                list.list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                list.list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            }
            list.hold(Box::new(texture.clone()));
            texture
        };
        let filled = |format: DXGI_FORMAT, texel: Texel| sized(size, format, texel);
        let context = Context::make(size, DXGI_FORMAT_R8G8B8A8_UNORM, render).expect("a context");
        let grids: Vec<_> = grids.iter().map(|(d, v)| (sized(render, DXGI_FORMAT_R32_FLOAT, *d), sized(render, DXGI_FORMAT_R16G16_FLOAT, *v))).collect();
        let output = make_resource(
            &texture_desc(size, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            "a test's",
        )
        .unwrap();
        let outputs = [output.clone()];
        for (n, (shown, without)) in frames.iter().enumerate() {
            let (depth, vectors) = &grids[n.min(grids.len() - 1)];
            let shown = filled(DXGI_FORMAT_R8G8B8A8_UNORM, shown);
            let without = without.map(|without| filled(DXGI_FORMAT_R8G8B8A8_UNORM, without));
            let frame = Frame {
                depth,
                vectors,
                picture: without.as_ref().unwrap_or(&shown),
                outputs: &outputs,
                size,
                format: DXGI_FORMAT_R8G8B8A8_UNORM,
                render,
                vectors_scale: [1.0, 1.0],
                planes: [0.1, 1000.0],
                depth_inverted: true,
                reset: false,
                bare: without.is_some(),
            };
            context.generate(&list.list, &frame).expect("generated");
            if let Some(without) = &without {
                interface(&list.list, &shown, without, &outputs, size, DXGI_FORMAT_R8G8B8A8_UNORM).expect("the interface");
            }
        }
        // SAFETY: as above.
        unsafe { list.list.ResourceBarrier(&[transition(&output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]) };
        let (buffer, placed) = crate::capture::read_back(&host.device, &list.list, &output).expect("read back");
        list.close();
        host.execute(&[&list]);
        // SAFETY: a live device.
        unsafe { host.device.GetDeviceRemovedReason() }.expect("device removed");
        drop((context, outputs, grids));
        let mut ptr = std::ptr::null_mut();
        // SAFETY: a live readback buffer of this test's, whose list has run.
        unsafe { buffer.Map(0, None, Some(&mut ptr)) }.expect("map");
        let texels = (0..w * h).map(|n| {
            let at = placed.Offset as usize + n / w * placed.Footprint.RowPitch as usize + n % w * 4;
            // SAFETY: inside the mapped buffer.
            unsafe { ptr.cast::<u8>().add(at).cast::<[u8; 4]>().read_unaligned() }
        });
        Some(texels.collect())
    }

    /// The pixels of `made`, but for `edge` px around, that are more than `off` from `truth`.
    fn wrong(made: &[[u8; 4]], size: [u32; 2], edge: i32, off: u8, truth: Texel) -> usize {
        let [w, h] = size.map(|v| v as i32);
        let inside = (edge..h - edge).flat_map(|y| (edge..w - edge).map(move |x| (x, y)));
        inside.filter(|&(x, y)| (0..3).any(|c| made[(y * w + x) as usize][c].abs_diff(truth(x, y)[c]) > off)).count()
    }

    /// On the card: the ground goes 8 px to the right a frame under a label that is part of the picture and has moved
    /// 16 px itself (a marker). Given the picture with the label, the generator moves the label's pixels with the
    /// ground; given the one without it, the frame between has the ground half way and the label of the frame it leads up to.
    #[test]
    fn a_label_drawn_into_the_picture_is_not_moved_with_the_ground() {
        let size = [256, 128];
        // Broad stripes of the ground's own colours, whose place 4 px on is told from their place now.
        let ground = |x: i32, y: i32| -> [u8; 4] {
            let wave = |v: i32, period: i32| ((v.rem_euclid(period) * 2 - period).abs() * 160 / period) as u8;
            [40 + wave(x, 64), 40 + wave(x + 2 * y, 48), 40 + wave(y - x, 80), 255]
        };
        let label = |x: i32, y: i32, at: i32| (at..at + 40).contains(&x) && (50..66).contains(&y);
        let picture = |moved: i32, at: Option<i32>| {
            move |x: i32, y: i32| match at {
                Some(at) if label(x, y, at) => if (x - at) / 4 % 2 == 0 { [250, 250, 250, 255] } else { [5, 5, 5, 255] },
                _ => ground(x - moved, y),
            }
        };
        let (a, b, a_bare, b_bare) = (picture(0, Some(100)), picture(8, Some(116)), picture(0, None), picture(8, None));
        let Some(shown) = made(size, [-8.0, 0.0], &[(&a, None), (&b, None)]) else { return };
        let bare = made(size, [-8.0, 0.0], &[(&a, Some(&a_bare)), (&b, Some(&b_bare))]).unwrap();
        // The ground half way, the label where the frame led up to has it. The edges of the frame are left out: there
        // one of the two frames does not have the ground.
        let truth = picture(4, Some(116));
        let [with, without] = [&shown, &bare].map(|made| wrong(made, size, 16, 12, &truth));
        println!("pixels wrong: {with} given the picture with the label, {without} given the one without it");
        assert!(with > 250, "the fault is not shown: {with}");
        assert!(without < 20, "{without} pixels wrong without the interface in the picture");
    }

    /// Dark asphalt with a little grain, whose own place is `moved` px further up.
    fn asphalt(x: i32, y: i32, moved: i32) -> u8 {
        let mut n = x.wrapping_mul(374_761_393) ^ (y - moved).wrapping_mul(668_265_263);
        n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
        26 + ((n >> 16) & 7) as u8
    }

    /// On the card: a road with a painted line comes nearer, more px a frame than the line is wide. Where the line is
    /// half way, both of the title's frames have asphalt, as dark in one as in the other: no text that stays in place,
    /// nor a shadow, in the middle of the picture or near its lower edge.
    #[test]
    fn a_painted_line_on_dark_asphalt_has_no_specks() {
        let size = [256, 480];
        for (step, wide, at) in [(12, 7, 210), (16, 10, 210), (24, 8, 210), (40, 12, 210), (24, 8, 320), (40, 12, 330), (60, 12, 330)] {
            let road = |moved: i32| {
                move |x: i32, y: i32| {
                    let along = y - moved - x / 8;
                    let light = if (at..at + wide).contains(&along) { 205 } else { asphalt(x, y, moved) };
                    [light, light, light, 255]
                }
            };
            let Some(made) = made(size, [0.0, -step as f32], &[(&road(0), None), (&road(step), None)]) else { return };
            let specks = wrong(&made, size, step + 2, 60, &road(step / 2));
            println!("a line of {wide} px at {at} that moves {step}: {specks} pixels wrong");
            assert!(specks < 12, "a line of {wide} px at {at} that moves {step}: {specks} pixels wrong");
        }
        // In the last rows, which the next frame has past its edge.
        for (step, wide) in [(24, 8), (40, 12), (60, 12)] {
            let at = 480 - step / 2 - wide - 2;
            let road = |moved: i32| {
                move |_: i32, y: i32| {
                    let light = if (at..at + wide).contains(&(y - moved)) { 205 } else { asphalt(7, y, moved) };
                    [light, light, light, 255]
                }
            };
            let Some(made) = made(size, [0.0, -step as f32], &[(&road(0), None), (&road(step), None)]) else { return };
            let kept = (at + step / 2..at + step / 2 + wide).flat_map(|y| (60..196).map(move |x| (x, y)));
            let lost = kept.filter(|&(x, y)| made[(y * 256 + x) as usize][0] < 145).count();
            println!("a line of {wide} px in the last rows that moves {step}: {lost} of {} pixels lost", 136 * wide);
            assert!(lost < 12, "a line of {wide} px in the last rows that moves {step}: {lost} pixels lost");
        }
    }

    /// On the card: white letters with a dark rim (subtitles that are in the picture itself) stay where they are over a
    /// road that moves, dark and smooth or bright with coarse grain; strokes of 2 to 8 px, at 1080 lines and at 2160.
    #[test]
    fn letters_that_stay_in_place_are_kept_over_a_moving_road() {
        for (size, more) in [([256u32, 160u32], 1), ([256, 2160], 2)] {
            for (bright, coarse) in [(0, 1), (60, 6)] {
                for stroke in 2 * more..=8 * more {
                    let period = stroke + 2 * more + 7 * more;
                    let letters = |x: i32, y: i32| -> Option<u8> {
                        if !(60..190).contains(&x) || !(70..90).contains(&y) {
                            return None;
                        }
                        match (x - 60) % period {
                            v if v < more || (more + stroke..2 * more + stroke).contains(&v) => Some(8),
                            v if v < more + stroke => Some(240),
                            _ => None,
                        }
                    };
                    let shown = |moved: i32| {
                        move |x: i32, y: i32| {
                            let light = letters(x, y).unwrap_or_else(|| bright + coarse * (asphalt(x, y, moved) - 26) + 26);
                            [light, light, light, 255]
                        }
                    };
                    let step = 12 * more;
                    let Some(made) = made(size, [0.0, -step as f32], &[(&shown(0), None), (&shown(step), None)]) else { return };
                    let of_them = (70..90).flat_map(|y| (60..190).map(move |x| (x, y))).filter(|&(x, y)| letters(x, y).is_some());
                    let (mut all, mut lost) = (0, 0);
                    for (x, y) in of_them {
                        all += 1;
                        lost += usize::from(made[(y * 256 + x) as usize][0].abs_diff(letters(x, y).unwrap()) > 60);
                    }
                    println!("strokes of {stroke} px at {} lines over a road of {bright} more: {lost} of {all} pixels of the letters lost", size[1]);
                    assert!(lost * 50 < all, "strokes of {stroke} px, {} lines, a road of {bright} more: {lost} of {all} lost", size[1]);
                }
            }
        }
    }

    /// On the card: white letters without a rim stay where they are over a background of bright and dark that moves.
    #[test]
    fn letters_without_a_rim_are_kept_too() {
        let size = [320, 200];
        let letters = |x: i32, y: i32| (100..220).contains(&x) && (80..100).contains(&y) && (x - 100) % 16 < 5;
        let shown = |moved: i32| {
            move |x: i32, y: i32| {
                let mut n = ((x - moved).div_euclid(9)).wrapping_mul(374_761_393) ^ y.div_euclid(9).wrapping_mul(668_265_263);
                n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
                let light = if letters(x, y) { 240 } else { 10 + ((n >> 16) & 127) as u8 };
                [light, light, light, 255]
            }
        };
        let Some(made) = made(size, [-24.0, 0.0], &[(&shown(0), None), (&shown(24), None)]) else { return };
        let of_them: Vec<_> = (80..100).flat_map(|y| (100..220).map(move |x| (x, y))).filter(|&(x, y)| letters(x, y)).collect();
        let lost = of_them.iter().filter(|&&(x, y)| made[(y * 320 + x) as usize][0] < 180).count();
        println!("letters without a rim: {lost} of {} pixels of the letters lost", of_them.len());
        assert!(lost * 20 < of_them.len(), "{lost} of {} pixels lost", of_them.len());
    }

    /// On the card: a shadow that stays in place on the picture (the car's, while driving) over asphalt that moves, with
    /// the asphalt's vectors everywhere. The shadow's edges stay where they are, whole.
    #[test]
    fn a_shadow_that_stays_in_place_keeps_its_edges() {
        let size = [320, 480];
        // (deep, and faint as in the evening, where the road moves less than it takes to tell both sides apart)
        for (step, top, faint, off_by) in [(10, 200, 0, 40), (20, 200, 0, 40), (20, 360, 0, 40), (4, 200, 40, 20), (6, 200, 40, 20)] {
            let road = |moved: i32| {
                move |x: i32, y: i32| {
                    let lit = 80 + 2 * asphalt(x, y, moved);
                    let shadow = if faint == 0 { lit / 5 * 2 } else { lit - faint };
                    let light = if (90..230).contains(&x) && (top..top + 50).contains(&y) { shadow } else { lit };
                    [light, light, light, 255]
                }
            };
            let Some(made) = made(size, [0.0, -step as f32], &[(&road(0), None), (&road(step), None)]) else { return };
            let off = wrong(&made, size, 60, off_by, &road(step / 2));
            println!("a shadow at {top} over a road that moves {step}: {off} pixels wrong");
            assert!(off < 60, "a shadow at {top} over a road that moves {step}: {off} pixels wrong");
        }
    }

    /// On the card: the car that is driven, near the lower edge of the picture, over a road that comes nearer fast. What
    /// of the road comes out from under the car on its way past the edge is in neither of the title's frames.
    #[test]
    fn the_road_under_a_fast_car_is_whole() {
        let size = [720u32, 1080];
        let car = |x: i32, y: i32| {
            let (dx, bottom) = ((x - 340).abs(), 1020);
            (dx < 240 && y > 700 && y < bottom - (dx - 170).max(0) / 2) || ((x - 470).pow(2) + (y - 1022).pow(2) < 196)
        };
        for step in [30, 60, 90] {
            let shown = |moved: i32| {
                move |x: i32, y: i32| {
                    if car(x, y) {
                        return [120, 20, 20, 255];
                    }
                    let line = (x as f32 - 560.0 - (y - moved - 900) as f32 * 0.25).abs() < 22.0;
                    let lit = if line { 190 + asphalt(x, y, moved) / 2 } else { 60 + 10 * (asphalt(x, y, moved) - 26) };
                    let shadow = (60..520).contains(&x) && (800..1062).contains(&y) && !((400..470).contains(&x) && (1034..1046).contains(&y));
                    let light = if shadow { lit / 5 } else { lit };
                    [light, light, light, 255]
                }
            };
            let (a, b, truth) = (shown(0), shown(step), shown(step / 2));
            let Some(made) = made_behind(size, [0.0, -step as f32], &car, &[(&a, None), (&b, None)]) else { return };
            // Stretches of 40 px of a row, whose mean the asphalt's grain does not sway: which grain is there, no frame says.
            let mean = |of: &dyn Fn(i32, i32) -> [u8; 4], x: i32, y: i32, c: usize| (x..x + 40).map(|x| i32::from(of(x, y)[c])).sum::<i32>() / 40;
            let got = |x: i32, y: i32| made[(y * 720 + x) as usize];
            let stretches = (900..1080).flat_map(|y| (0..11).map(move |n| (60 + 40 * n, y)));
            let off = stretches.filter(|&(x, y)| (0..3).any(|c| (mean(&got, x, y, c) - mean(&truth, x, y, c)).abs() > 20)).count();
            println!("under a car over a road that moves {step}: {off} stretches wrong");
            if let Ok(to) = std::env::var("SUSPECT_TEST_MVFG_OUT") {
                std::fs::write(format!("{to}-{step}.rgba"), made.concat()).unwrap();
            }
            assert!(off < 3, "under a car over a road that moves {step}: {off} stretches wrong");
        }
    }

    /// On the card: a line painted across the road passes under the car at speed. Parts of the ground there are in one frame,
    /// in the other and in none: it is that of the newer frame whole, with no piece of the line from anywhere else.
    #[test]
    fn a_line_across_that_passes_under_the_car_is_not_torn() {
        let size = [720u32, 1080];
        let car = |x: i32, y: i32| (100..620).contains(&x) && (700..1025).contains(&y);
        for (step, line) in [(68, 1000), (72, 1000), (80, 990), (80, 1010), (100, 980), (120, 960)] {
            let shown = |moved: i32| {
                move |x: i32, y: i32| {
                    if car(x, y) {
                        return [120, 20, 20, 255];
                    }
                    let lit = if (line..line + 60).contains(&(y - moved)) { 200 } else { 60 + 10 * (asphalt(x, y, moved) - 26) };
                    let light = if (60..600).contains(&x) && !((300..400).contains(&x) && (1040..1050).contains(&y)) { lit / 5 } else { lit };
                    [light, light, light, 255]
                }
            };
            let (a, b) = (shown(0), shown(step));
            let Some(made) = made_behind(size, [0.0, -step as f32], &car, &[(&a, None), (&b, None)]) else { return };
            let ground = (1026..1080).flat_map(|y| (180..540).map(move |x| (x, y)));
            let off = ground.filter(|&(x, y)| made[(y * 720 + x) as usize][0].abs_diff(b(x, y)[0]) > 6).count();
            println!("a line at {line} over a road that moves {step}: {off} pixels wrong");
            assert!(off < 20, "a line at {line} over a road that moves {step}: {off} pixels wrong");
        }
    }

    /// On the card: what stays on the screen while something of contrast passes behind it. Letters with a rim over a road
    /// with painted lines and dark strips, and letters whose distance is the step of what moves.
    #[test]
    fn letters_are_kept_while_a_line_passes_behind_them() {
        let size = [720u32, 480];
        for (step, road, line, wide) in [(80, 90, 230, 40), (80, 140, 40, 40), (60, 90, 230, 30), (20, 120, 40, 10)] {
            // strokes of 8 px every 20, with a rim of 2
            let letter = |x: i32, y: i32| {
                let at = (x - 200).rem_euclid(20);
                ((200..500).contains(&x) && (200..240).contains(&y) && at < 12).then(|| if (2..10).contains(&at) && (202..238).contains(&y) { 235 } else { 0 })
            };
            let across = step == 20; // (what moves goes along the letters, else through them)
            let shown = |moved: i32| {
                move |x: i32, y: i32| {
                    let at = if across { x } else { y } - moved;
                    let light = letter(x, y).unwrap_or(if at.rem_euclid(140) < wide { line } else { road + asphalt(x, y, 0) - 26 });
                    [light, light, light, 255]
                }
            };
            let vector = if across { [-step as f32, 0.0] } else { [0.0, -step as f32] };
            for phase in [0, 30, 60, 90, 120] {
                let Some(made) = made(size, vector, &[(&shown(phase), None), (&shown(phase + step), None)]) else { return };
                let of_them: Vec<_> = (200..240).flat_map(|y| (200..500).map(move |x| (x, y))).filter(|&(x, y)| letter(x, y).is_some()).collect();
                let lost = of_them.iter().filter(|&&(x, y)| made[(y * 720 + x) as usize][0].abs_diff(letter(x, y).unwrap()) > 60).count();
                println!("letters with {line} on {road} that passes {step} behind them ({phase}): {lost} of {} pixels lost", of_them.len());
                assert!(lost * 20 < of_them.len(), "{line} on {road}, {step} a frame, {phase}: {lost} of {} pixels lost", of_them.len());
            }
        }
    }

    /// On the card: the car that is driven stands 5 px higher in the newer frame, and has a shadow under it that is darker
    /// than the road and stays. No strip of lit road shows in the shadow.
    #[test]
    fn a_car_that_shifts_a_little_leaves_no_lit_strip_in_its_shadow() {
        let size = [720u32, 1080];
        for (step, up) in [(60, 5), (60, -5), (40, 8), (90, 3)] {
            let car = |k: i32| move |x: i32, y: i32| (200..520).contains(&x) && (600..800 - k * up).contains(&y);
            let shown = |k: i32| {
                move |x: i32, y: i32| {
                    let lit = 62 + asphalt(x, y, k * step) / 2;
                    let light = if car(k)(x, y) { 30 } else if (180..540).contains(&x) && (780..860).contains(&y) { lit / 3 } else { lit };
                    [light, light, light, 255]
                }
            };
            let depth = |k: i32| move |x: i32, y: i32| if car(k)(x, y) { 0.0105f32 } else { 0.01 }.to_le_bytes();
            let vectors = |k: i32| {
                move |x: i32, y: i32| {
                    let [a, b] = half(if car(k)(x, y) { up as f32 } else { -step as f32 }).to_le_bytes();
                    [0, 0, a, b]
                }
            };
            let (a, b, da, db, va, vb) = (shown(0), shown(1), depth(0), depth(1), vectors(0), vectors(1));
            let Some(made) = made_from(size, size, &[(&a, None), (&b, None)], &[(&da, &va), (&db, &vb)]) else { return };
            let shadow = (806..856).flat_map(|y| (210..510).map(move |x| (x, y)));
            let lit = shadow.filter(|&(x, y)| made[(y * 720 + x) as usize][0] > 50).count();
            println!("a car that goes up {up} over a road that moves {step}: {lit} pixels of lit road in its shadow");
            assert!(lit < 150, "a car that goes up {up} over a road that moves {step}: {lit} pixels of lit road in its shadow");
        }
    }

    /// On the card: a thing on the road leaves the frame at the lower edge while the road stands still, whole and half.
    #[test]
    fn a_thing_that_leaves_below_is_not_held() {
        let size = [720u32, 1080];
        for (top, high) in [(960, 150), (890, 150), (960, 30), (940, 30)] {
            let thing = |k: i32| move |x: i32, y: i32| (300..420).contains(&x) && (top..top + high).contains(&(y - k * 40));
            let shown = |k: i32| {
                move |x: i32, y: i32| {
                    let light = if thing(k)(x, y) { if (y - k * 40).rem_euclid(20) < 10 { 220 } else { 150 } } else { 60 };
                    [light, light, light, 255]
                }
            };
            let depth = |k: i32| move |x: i32, y: i32| if thing(k)(x, y) { 0.02f32 } else { 0.0135 }.to_le_bytes();
            let vectors = |k: i32| {
                move |x: i32, y: i32| {
                    let [a, b] = half(if thing(k)(x, y) { -80.0 } else { 0.0 }).to_le_bytes();
                    [0, 0, a, b]
                }
            };
            let (a, b, da, db, va, vb) = (shown(0), shown(2), depth(0), depth(2), vectors(0), vectors(2));
            let Some(made) = made_from(size, size, &[(&a, None), (&b, None)], &[(&da, &va), (&db, &vb)]) else { return };
            let off = wrong(&made, size, 0, 40, &shown(1));
            println!("a thing of {high} at {top} that leaves below: {off} pixels wrong");
            assert!(off < 800, "a thing of {high} at {top} that leaves below: {off} pixels wrong");
        }
    }

    /// On the card: a painted line goes from the sun into a shadow that stays in place, and half way has no hole.
    #[test]
    fn a_line_that_goes_into_a_shadow_has_no_hole() {
        let size = [720u32, 1080];
        for (step, line, high) in [(80, 480, 40), (60, 490, 40), (100, 470, 60)] {
            let shown = |moved: i32| {
                move |x: i32, y: i32| {
                    let lit = if (line..line + high).contains(&(y - moved)) { 230 } else { asphalt(x, y, moved) };
                    // (the shadow's edge goes across at a slant)
                    let light = if y > 500 + x / 9 { lit / 3 } else { lit };
                    [light, light, light, 255]
                }
            };
            let Some(made) = made(size, [0.0, -step as f32], &[(&shown(0), None), (&shown(step), None)]) else { return };
            let half_way = (line + step / 2 + 4..line + step / 2 + high - 4).flat_map(|y| (60..660).map(move |x| (x, y)));
            let holes = half_way.filter(|&(x, y)| made[(y * 720 + x) as usize][0] < 60).count();
            println!("a line of {high} from {line} into a shadow, {step} a frame: {holes} pixels of asphalt in it");
            assert!(holes < 60, "a line of {high} from {line} into a shadow, {step} a frame: {holes} pixels of asphalt in it");
        }
    }

    /// On the card, with nothing that stays in front: a camera whose turn or tilt gets slower, and a car of the traffic
    /// that leaves the frame. Nothing of them is to be taken from a frame as it is.
    #[test]
    fn a_turn_that_slows_down_and_a_passing_car_are_not_held() {
        let size = [720u32, 1080];
        let far = 0.005f32.to_le_bytes();
        let vector = |x: i32, y: i32| {
            let [a, b] = [x, y].map(|v| half(v as f32).to_le_bytes());
            [a[0], a[1], b[0], b[1]]
        };
        for (was, now) in [([-100, 0], [-60, 0]), ([0, -100], [0, -60]), ([0, 0], [0, -60]), ([0, -20], [0, -60])] {
            let shown = |k: i32| {
                move |x: i32, y: i32| {
                    let (x, y) = (x + k * now[0] / 2, y + k * now[1] / 2);
                    // stones of all shades, that nowhere repeat
                    let light = 40 + (asphalt(x.div_euclid(23), y.div_euclid(29), 0) - 26) * 12;
                    [light, light, light, 255]
                }
            };
            let (a, b, depth) = (shown(0), shown(2), |_, _| far);
            let (before, after) = (|_, _| vector(was[0], was[1]), |_, _| vector(now[0], now[1]));
            let Some(made) = made_from(size, size, &[(&a, None), (&b, None)], &[(&depth, &before), (&depth, &after)]) else { return };
            let off = wrong(&made, size, 0, 40, &shown(1));
            println!("a step of {was:?} and one of {now:?}: {off} pixels wrong");
            assert!(off < 12000, "a step of {was:?} and one of {now:?}: {off} pixels wrong");
        }
        // the car goes 80 px to the right, and 80 px down, over a road that stands still
        for go in [[80, 0], [0, 80]] {
            let car = |k: i32| {
                move |x: i32, y: i32| {
                    let (x, y) = (x - k * go[0] / 2, y - k * go[1] / 2);
                    ((500..650).contains(&x) && (860..1010).contains(&y)).then_some((x, y))
                }
            };
            let shown = |k: i32| {
                move |x: i32, y: i32| match car(k)(x, y) {
                    Some((x, y)) => [if (x + y) % 40 < 20 { 200 } else { 120 }, 20, 20, 255],
                    None => [70, 70, 70, 255],
                }
            };
            let depth = |k: i32| move |x: i32, y: i32| if car(k)(x, y).is_some() { 0.02f32.to_le_bytes() } else { far };
            let vectors = |k: i32| move |x: i32, y: i32| if car(k)(x, y).is_some() { vector(-go[0], -go[1]) } else { [0; 4] };
            let (a, b) = (shown(0), shown(2));
            let (da, db, va, vb) = (depth(0), depth(2), vectors(0), vectors(2));
            let Some(made) = made_from(size, size, &[(&a, None), (&b, None)], &[(&da, &va), (&db, &vb)]) else { return };
            let off = wrong(&made, size, 0, 40, &shown(1));
            println!("a car that goes {go:?}: {off} pixels wrong");
            assert!(off < 1500, "a car that goes {go:?}: {off} pixels wrong");
        }
    }

    /// Makes the frames between pairs of pictures from files, to look at: in the folder `SUSPECT_TEST_MVFG_REAL` names,
    /// `<name>.pair` with two pictures of 1920x1080 in RGBA, then the depth (f32) and vectors (two f32, in render pixels)
    /// of each at 1280x720. Each gives `<name>.made`, a picture as those.
    #[test]
    #[ignore = "needs SUSPECT_TEST_MVFG_REAL"]
    fn pairs_from_files_are_made() {
        let (size, render) = ([1920u32, 1080], [1280u32, 720]);
        let texel = |of: &[u8], at: usize| <[u8; 4]>::try_from(&of[at * 4..at * 4 + 4]).unwrap();
        for file in std::fs::read_dir(std::env::var("SUSPECT_TEST_MVFG_REAL").unwrap()).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|e| e != "pair") {
                continue;
            }
            let all = std::fs::read(&file).unwrap();
            let (whole, grid) = (1920 * 1080 * 4, 1280 * 720 * 4);
            assert_eq!(all.len(), 2 * whole + 6 * grid);
            let picture = |n: usize| { let of = &all[n * whole..]; move |x: i32, y: i32| texel(of, (y * 1920 + x) as usize) };
            let depth = |n: usize| { let of = &all[2 * whole + n * 3 * grid..]; move |x: i32, y: i32| texel(of, (y * 1280 + x) as usize) };
            let vectors = |n: usize| {
                let of = &all[2 * whole + n * 3 * grid + grid..];
                move |x: i32, y: i32| {
                    let at = (y * 1280 + x) as usize * 2;
                    let [a, b] = [at, at + 1].map(|at| half(f32::from_le_bytes(texel(of, at))).to_le_bytes());
                    [a[0], a[1], b[0], b[1]]
                }
            };
            let (a, b, da, db, va, vb) = (picture(0), picture(1), depth(0), depth(1), vectors(0), vectors(1));
            let Some(made) = made_from(size, render, &[(&a, None), (&b, None)], &[(&da, &va), (&db, &vb)]) else { return };
            std::fs::write(file.with_extension("made"), made.concat()).unwrap();
        }
    }

    /// A generation written by the game ([`dump`]): what its lines say, where its pieces are (format, size, bytes of a
    /// texel, place in the data) and the data.
    struct Dump {
        said: std::collections::HashMap<String, Vec<String>>,
        pieces: std::collections::HashMap<String, (i32, [u32; 2], usize, usize)>,
        data: Vec<u8>,
    }

    fn read_dump(file: &std::path::Path) -> Dump {
        let all = std::fs::read(file).unwrap();
        let end = all[..all.len().min(8192)].windows(5).position(|w| w == b"\nend\n").expect("the line end") + 5;
        let (mut said, mut pieces) = (std::collections::HashMap::new(), std::collections::HashMap::new());
        for line in std::str::from_utf8(&all[..end]).unwrap().lines() {
            let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
            if words[0] == "piece" {
                let n = |i: usize| words[i].parse::<usize>().unwrap();
                pieces.insert(words[1].clone(), (words[2].parse::<i32>().unwrap(), [n(4) as u32, n(5) as u32], n(6), n(7)));
            } else {
                said.insert(words[0].clone(), words[1..].to_vec());
            }
        }
        Dump { said, pieces, data: all[end..].to_vec() }
    }

    /// The frame made on the card of a generation written by the game, as the game was asked for it: its rows without
    /// padding, in the picture's own format. None: there is no card.
    fn made_of_dump(d: &Dump) -> Option<Vec<u8>> {
        let Some(host) = crate::host::host() else {
            eprintln!("skip: no D3D12 device");
            return None;
        };
        if let Err(why) = shared(&host.device) {
            panic!("the passes: {why}");
        }
        let num = |name: &str, i: usize| d.said[name][i].parse::<f32>().unwrap();
        let int = |name: &str, i: usize| d.said[name][i].parse::<u32>().unwrap();
        let size = [int("size", 0), int("size", 1)];
        let format = read_format(DXGI_FORMAT(int("format", 0) as i32));
        // (a depth texture's first plane is read back as plain numbers)
        let plain = |format: i32| match read_format(DXGI_FORMAT(format)) {
            DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS => DXGI_FORMAT_R32_FLOAT,
            DXGI_FORMAT_R24_UNORM_X8_TYPELESS => panic!("a depth of 24 bits is not made again here"),
            other => other,
        };
        let footprint = |texture: &ID3D12Resource| {
            let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
            let mut total = 0u64;
            // SAFETY: a live texture and room for the answers.
            unsafe {
                host.device.GetCopyableFootprints(&texture.GetDesc(), 0, 1, 0, Some(&mut footprint), None, None, Some(&mut total));
            }
            (footprint, total)
        };
        let list = host.new_list().expect("a list");
        list.mark_work();
        // The piece `name` in a texture of `size` (the same or larger: its upper left part), for a shader to read.
        let texture = |name: &str, format: DXGI_FORMAT, size: [u32; 2]| {
            let (_, from, each, at) = d.pieces[name];
            assert_eq!(dump::texel_bytes(format), Some(each), "{name}");
            let texture = make_resource(&texture_desc(size, format, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST, "a test's").unwrap();
            let (placed, total) = footprint(&texture);
            let (upload, ptr) = list.upload(host, total).expect("upload buffer");
            let row = from[0].min(size[0]) as usize * each;
            for y in 0..from[1].min(size[1]) as usize {
                let rows = &d.data[at + y * from[0] as usize * each..][..row];
                // SAFETY: inside the upload buffer of `total` bytes.
                unsafe { std::ptr::copy_nonoverlapping(rows.as_ptr(), ptr.add(placed.Offset as usize + y * placed.Footprint.RowPitch as usize).cast::<u8>(), row) };
            }
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrow of a live texture for the call.
                pResource: unsafe { std::mem::transmute_copy(&texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let src = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(&upload) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: placed },
            };
            // SAFETY: an open list and live resources, held until it has run.
            unsafe {
                list.list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                list.list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            }
            list.hold(Box::new(texture.clone()));
            texture
        };
        let (render, render_a) = ([int("render", 0), int("render", 1)], [int("render_a", 0), int("render_a", 1)]);
        let context = Context::make(size, format, [render[0].max(render_a[0]), render[1].max(render_a[1])]).expect("a context");
        let output = make_resource(
            &texture_desc(size, write_format(format), D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            "a test's",
        )
        .unwrap();
        let outputs = [output.clone()];
        let (depth_of, vectors_of) = (d.pieces["depth_b"], d.pieces["vectors_b"]);
        let mut kept = Vec::new();
        for (side, render, scale) in [("a", render_a, "vscale_a"), ("b", render, "vscale")] {
            let picture = texture(&format!("picture_{side}"), format, size);
            let depth = texture(&format!("depth_{side}"), plain(depth_of.0), depth_of.1);
            let vectors = texture(&format!("vectors_{side}"), plain(vectors_of.0), vectors_of.1);
            let frame = Frame {
                depth: &depth,
                vectors: &vectors,
                picture: &picture,
                outputs: &outputs,
                size,
                format,
                render,
                vectors_scale: [num(scale, 0), num(scale, 1)],
                planes: [num("planes", 0), num("planes", 1)],
                depth_inverted: int("flags", 0) & F_DEPTH_INVERTED != 0,
                reset: false,
                bare: int("bare", 0) != 0,
            };
            context.generate(&list.list, &frame).expect("generated");
            kept.push((picture, depth, vectors));
        }
        // SAFETY: as above.
        unsafe { list.list.ResourceBarrier(&[transition(&output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]) };
        let (buffer, placed) = crate::capture::read_back(&host.device, &list.list, &output).expect("read back");
        list.close();
        host.execute(&[&list]);
        // SAFETY: a live device.
        unsafe { host.device.GetDeviceRemovedReason() }.expect("device removed");
        drop((context, outputs, kept));
        let each = dump::texel_bytes(placed.Footprint.Format).expect("the picture's format");
        let mut ptr = std::ptr::null_mut();
        // SAFETY: a live readback buffer of this test's, whose list has run.
        unsafe { buffer.Map(0, None, Some(&mut ptr)) }.expect("map");
        let mut made = Vec::with_capacity(size[0] as usize * size[1] as usize * each);
        for y in 0..size[1] as usize {
            let at = placed.Offset as usize + y * placed.Footprint.RowPitch as usize;
            // SAFETY: inside the mapped buffer.
            made.extend_from_slice(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>().add(at), size[0] as usize * each) });
        }
        Some(made)
    }

    /// Makes again the generations the game wrote (`SUSPECT_MVFG_DUMP`) that are in the folder `SUSPECT_TEST_MVFG_REAL`:
    /// each `<name>.mvfg` gives `<name>.made`, as the game's own piece `made`, and how far it is from that one is said.
    #[test]
    #[ignore = "needs SUSPECT_TEST_MVFG_REAL"]
    fn dumps_from_the_game_are_made() {
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("SUSPECT_TEST_MVFG_REAL").unwrap()).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "mvfg")) {
            let d = read_dump(file);
            if d.said["show_b"][0] == "1" || !["picture_a", "picture_b", "depth_a", "depth_b", "vectors_a", "vectors_b"].iter().all(|p| d.pieces.contains_key(*p)) {
                println!("{}: passed over (no frame before, or a piece is missing)", file.display());
                continue;
            }
            let Some(made) = made_of_dump(&d) else { return };
            if let Some(&(_, [w, h], each, at)) = d.pieces.get("made") {
                let game = &d.data[at..at + w as usize * h as usize * each];
                let off = made.iter().zip(game).filter(|(a, b)| a.abs_diff(**b) > 2).count();
                println!("{}: {off} of {} bytes are not the game's", file.display(), game.len());
            }
            std::fs::write(file.with_extension("made"), made).unwrap();
        }
    }

    fn depth(width: u64, height: u32) -> D3D12_RESOURCE_DESC {
        texture_desc([width as u32, height], DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_NONE)
    }

    #[test]
    fn history_depth_is_cut_to_the_vector_grid() {
        let d = history_depth_desc(depth(3840, 2160), [1920, 1080]);
        assert_eq!((d.Width, d.Height, d.Format), (1920, 1080, DXGI_FORMAT_R32_FLOAT));
        let d = history_depth_desc(depth(3840, 2160), [3840, 1080]);
        assert_eq!((d.Width, d.Height), (3840, 1080));
    }

    #[test]
    fn history_depth_never_grows_past_its_source() {
        let d = history_depth_desc(depth(1280, 720), [1920, 1080]);
        assert_eq!((d.Width, d.Height), (1280, 720));
        let d = history_depth_desc(depth(1280, 720), [0, 0]);
        assert_eq!((d.Width, d.Height), (1, 1));
    }

    #[test]
    fn a_depth_that_must_be_copied_whole_keeps_its_size() {
        let mut stencil = depth(3840, 2160);
        stencil.Flags = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        let mut msaa = depth(3840, 2160);
        msaa.SampleDesc.Count = 4;
        let mut mips = depth(3840, 2160);
        mips.MipLevels = 0;
        let mut array = depth(3840, 2160);
        array.DepthOrArraySize = 2;
        for whole in [stencil, msaa, mips, array] {
            assert!(copied_whole(&whole));
            let d = history_depth_desc(whole, [1920, 1080]);
            assert_eq!((d.Width, d.Height), (3840, 2160));
        }
        assert!(!copied_whole(&depth(3840, 2160)));
    }

    #[test]
    fn extents_compare_size_and_format_only() {
        let a = depth(1920, 1080);
        let mut b = a;
        b.Flags = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        assert!(same_extent(&a, &b));
        b.Height = 1079;
        assert!(!same_extent(&a, &b));
        let mut c = a;
        c.Format = DXGI_FORMAT_R16_UNORM;
        assert!(!same_extent(&a, &c));
    }
}
