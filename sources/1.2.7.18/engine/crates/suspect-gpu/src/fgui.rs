//! The interface's markers in generated frames: where the title hands its interface over as a plane of its own
//! ([`crate::planes`]), the pieces of it that moved since the frame before are drawn on their way in every frame
//! generated between the two, as the world under them is.
//!
//! Without this every generated frame carries the interface of the frame it leads up to, unmoved
//! ([`crate::dlssfg`]): a marker that stands on something in the world is then ahead of it by half a frame's movement
//! in each generated frame and right again in each of the title's, a shake of tens of pixels when the camera turns.
//!
//! At the title's present the plane is cut into cells of a few texels and its pieces are told apart: a word, a line of
//! text, a marker with its distance ([`read`], `fgui.hlsl`). Each is looked for among the pieces of the plane before,
//! by its size and its colours, near where it is and near where the camera's movement had it; and a generated frame's
//! interface is drawn ([`crate::planes::record_moved`]) as it is but for the pieces found, which are drawn that much
//! of the way back. A piece is drawn once, whole, and always from the plane of the frame led up to.
//!
//! At the wheel a marker goes far from one frame to the next, and what it stands on is near: it grows, comes out of the
//! haze, and its distance counts. So a piece is also known at another size or opacity; where the camera's movement had
//! it is a line, from a place far off to one two metres away ([`Moved`]), and which of several alike it is goes by how
//! far it is from that line; and one that changed its look beside one that was found (the digits under a marker) goes
//! with it if something of its size was there.
//!
//! In doubt a piece stays where it was drawn before this was here: one that changed otherwise, or has two that could be
//! it; one that came to touch another or stands beside one that changed; one that would be drawn over another; a large
//! one or a closed box (a map, a menu). And the whole plane stays where more than a few pieces move or it covers much of
//! the picture, in a menu, with F10 open, after a cut, and where the pass cannot run. The F9 monitor does not stop it.
//! What it did is said in the log every half a minute ([`Did`]).
//!
//! Only our own pacer's frames have it (FSR, DLSS through NGX, DittoSR and MVFG): Streamline and XeSS lay the
//! interface over their frames themselves. On; `SUSPECT_FG_UI_MOTION=0` turns it off, and `old` has it as in 2.2.0.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::sync::{Once, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::{root_param_constants, transition};

#[cfg(not(test))]
fn source() -> &'static str {
    include_str!("fgui.hlsl")
}

/// In tests the file as it is now, so that a rule can be tried without a build.
#[cfg(test)]
fn source() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/fgui.hlsl")).expect("fgui.hlsl")
}

/// The pieces told apart in a plane (`MOST` in the shaders): with more, nothing moves.
pub(crate) const MOST: u32 = 256;

/// 32-bit values of a piece, and of what became of it (`PIECE` and `Move` in the shaders).
const PIECE: u32 = 16;
const MOVE: u32 = 12;

/// The passes by the shader's PASS number: [`CLEAR`] is the first to run, and those from [`MATCH`] on need a plane
/// before.
const CLEAR: usize = 4;
const MATCH: usize = 7;
const SETTLE: usize = 8;
const COMPANY: usize = 9;
const LAND: usize = 10;
const GATE: usize = 11;
const CARRY: usize = 12;
const PASSES: usize = 13;

/// The constants' 32-bit values (`C` in the shader), and those of the draw (`Moved` in [`crate::planes`]).
const CONSTANTS: u32 = 24;
const DRAW_CONSTANTS: u32 = 5;

/// Views of a reading (the plane, the cells and pieces of the plane before, and what is written), and the readings our
/// heap holds, used as a ring: each lasts until its list has run. Buffers are read and written through views too, not
/// by address: a view holds an index that is off to the buffer's end, an address lets it stop the card.
const TABLE: u32 = 8;
const TABLES: u32 = 32;

/// How the markers are moved, if they are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    No,
    /// As in 2.2.0: not with a panel of ours in a corner of the picture nor with Frame Warp chosen, and only a piece that
    /// kept its size and its opacity.
    Old,
    Yes,
}

/// What `SUSPECT_FG_UI_MOTION` asks for. On unless it says no: in the game, with FSR at 2x, a marker over a table
/// was half-way between its two places in every generated frame, and without this at the second one in every one.
fn asked(value: Option<&str>) -> Asked {
    match value.map(|w| w.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Asked::No,
        Some("old") => Asked::Old,
        _ => Asked::Yes,
    }
}

fn chosen() -> Asked {
    static CHOSEN: OnceLock<Asked> = OnceLock::new();
    *CHOSEN.get_or_init(|| {
        let chosen = asked(std::env::var("SUSPECT_FG_UI_MOTION").ok().as_deref());
        if chosen != Asked::No {
            tracing::info!(how = ?chosen, "frame generation: the interface's markers move with the generated frames (SUSPECT_FG_UI_MOTION=0 leaves them)");
        }
        chosen
    })
}

/// Whether generated frames are to have it in this run.
pub(crate) fn on() -> bool {
    chosen() != Asked::No
}

/// Whether a menu of ours is over the picture. What lies in a corner of it, the F9 monitor or the pipelines' progress, is
/// drawn over the interface wherever that is, and is not in the way: many play with the monitor on.
pub(crate) fn covered() -> bool {
    covered_as(chosen())
}

fn covered_as(chosen: Asked) -> bool {
    crate::overlay::menu_shown() || crate::overlay::ingame::is_open() || (chosen == Asked::Old && crate::overlay::shown())
}

/// Whether Frame Warp stops it: where it warps the generated frames, which leaves the interface where it is. Chosen and
/// stepping aside for frame generation (`SUSPECT_FRAME_WARP_WITH_FG=0`) it changes nothing of the picture.
pub(crate) fn warped(wanted: bool, allowed: bool) -> bool {
    warped_as(chosen(), wanted, allowed)
}

fn warped_as(chosen: Asked, wanted: bool, allowed: bool) -> bool {
    wanted && (allowed || chosen == Asked::Old)
}

/// What became of the interface at a present with generated frames, for the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Did {
    /// Read and compared with the one before; the camera's movement known, or not.
    Compared { camera: bool },
    /// Read, with none before it to compare with (a hitch, a cut, the first).
    First,
    /// A menu of ours is over the picture.
    Menu,
    /// Frame Warp has the frames.
    Warp,
    /// No plane of its own, the passes not made yet, or a list that failed.
    Not,
}

/// Presents by what became of them since the last line, and of the planes compared the pieces moved, those that moved
/// and were left, and all.
static DONE: [AtomicU32; 9] = [const { AtomicU32::new(0) }; 9];
const SAY_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Counts a present, and says every half a minute what was counted: whether the markers move in this player's game, and
/// if not, why.
pub(crate) fn did(what: Did) {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let at = match what {
        Did::Compared { camera: true } => 0,
        Did::Compared { camera: false } => 1,
        Did::First => 2,
        Did::Menu => 3,
        Did::Warp => 4,
        Did::Not => 5,
    };
    DONE[at].fetch_add(1, Relaxed);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.get_or_insert_with(std::time::Instant::now).elapsed() < SAY_EVERY {
        return;
    }
    *last = Some(std::time::Instant::now());
    let [camera, blind, first, menu, warp, not, moved, left, all] = std::array::from_fn(|i| DONE[i].swap(0, Relaxed));
    tracing::info!(
        compared = camera + blind,
        without_the_camera = blind,
        none_before = first,
        in_a_menu = menu,
        frame_warp = warp,
        not_read = not,
        pieces = all,
        pieces_moved = moved,
        pieces_left_in_doubt = left,
        "interface motion: the title's frames since the last line, by what was done with their interface"
    );
}

/// Whether the passes, and what draws into a back buffer of `format`, are made: about a second of the compiler, which a
/// thread of its own spends from the first call on and not the title's present. Until then the planes are drawn as they are.
pub(crate) fn ready(format: DXGI_FORMAT) -> bool {
    static STARTED: Once = Once::new();
    static READY: AtomicBool = AtomicBool::new(false);
    STARTED.call_once(|| {
        let make = move || {
            let Some(host) = crate::host::host() else { return };
            if shared(&host.device).is_some() {
                crate::planes::make_moved(&host.device, format);
                READY.store(true, Release);
            }
        };
        if let Err(e) = std::thread::Builder::new().name("fg interface motion".to_owned()).spawn(make) {
            tracing::warn!("interface motion: no thread to make its passes ({e}); markers stay as they are in generated frames");
        }
    });
    READY.load(Acquire)
}

/// What is known of one plane: its cells, its pieces, and what became of them since the plane before. Of a slot of
/// [`crate::dlssfg`]'s pictures, made with them.
pub(crate) struct Survey {
    buffer: ID3D12Resource,
    /// The last of its [`Parts::moves`], for the processor to read ([`did`]); None: not told.
    told: Option<ID3D12Resource>,
    /// That was written since [`Survey::count`] read it.
    fresh: AtomicBool,
    size: [u32; 2],
    cell: u32,
    grid: [u32; 2],
}

/// Where each part of a survey's buffer begins (a whole number of its elements in, which a view asks), and its end.
struct Parts {
    cells: u64,
    label: u64,
    map: u64,
    pieces: u64,
    moves: u64,
    end: u64,
}

/// The side of a cell for a plane `height` texels high: even, and about 270 rows of them.
fn cell_of(height: u32) -> u32 {
    height.div_ceil(540).max(1) * 2
}

fn parts(grid: [u32; 2]) -> Parts {
    let n = u64::from(grid[0]) * u64::from(grid[1]);
    let after = |at: u64, bytes: u64| (at + bytes).next_multiple_of(768);
    let label = after(0, n * 8);
    let map = after(label, n * 4);
    let pieces = after(map, n * 4);
    let moves = after(pieces, u64::from((MOST + 1) * PIECE) * 4);
    Parts { cells: 0, label, map, pieces, moves, end: after(moves, u64::from((MOST + 1) * MOVE) * 4) }
}

impl Survey {
    /// For planes of `size`; None if the host has no room, and the plane is then drawn as it is.
    pub(crate) fn new(size: [u32; 2]) -> Option<Survey> {
        if size[0] < 64 || size[1] < 64 || size[0] > 16384 || size[1] > 16384 {
            return None;
        }
        let cell = cell_of(size[1]);
        let grid = [size[0].div_ceil(cell), size[1].div_ceil(cell)];
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: parts(grid).end,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let buffer = crate::dlssfg::texture(&desc, D3D12_RESOURCE_STATE_COMMON)?;
        Some(Survey { buffer, told: told(), fresh: AtomicBool::new(false), size, cell, grid })
    }

    /// Takes into the count what the reading before the coming one found: the pieces moved, those left in doubt, and all.
    /// The list that wrote it has run, or this reads what an earlier one wrote: a figure for the log, no more.
    fn count(&self) -> Option<[u32; 3]> {
        let told = self.told.as_ref().filter(|_| self.fresh.swap(false, Relaxed))?;
        let bytes = MOVE as usize * 4;
        let mut at = std::ptr::null_mut();
        // SAFETY: a buffer of ours of that many bytes that the processor may read.
        let header = unsafe {
            if told.Map(0, Some(&D3D12_RANGE { Begin: 0, End: bytes }), Some(&mut at)).is_err() || at.is_null() {
                return None;
            }
            let header = std::ptr::read_volatile(at.cast::<[u32; MOVE as usize]>());
            told.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            header
        };
        let found = [if header[6] == 1 { header[8] } else { 0 }, header[7], header[10]];
        for (n, value) in found.into_iter().enumerate() {
            DONE[6 + n].fetch_add(value.min(MOST), Relaxed);
        }
        Some(found)
    }

    fn cells(&self) -> u32 {
        self.grid[0] * self.grid[1]
    }

    /// The card memory it takes.
    pub(crate) fn bytes(&self) -> u64 {
        parts(self.grid).end
    }

    /// Gives the draw ([`draw_root`]) its pieces, on their way back by `way`.
    ///
    /// # Safety
    /// `list` is open with that root signature set and the heap that `place` puts a view into; this lives until it has
    /// run.
    pub(crate) unsafe fn bind(
        &self,
        list: &ID3D12GraphicsCommandList,
        way: f32,
        mut place: impl FnMut((&ID3D12Resource, D3D12_SHADER_RESOURCE_VIEW_DESC)) -> D3D12_GPU_DESCRIPTOR_HANDLE,
    ) {
        let p = parts(self.grid);
        let cells = [0, 1].map(|i| (self.size[i] as f32 / self.cell as f32).to_bits());
        let constants = [cells[0], cells[1], self.grid[0], self.grid[1], way.to_bits()];
        // SAFETY: the caller's word.
        unsafe {
            list.SetGraphicsRootDescriptorTable(2, place((&self.buffer, srv(p.map, self.cells(), 4))));
            list.SetGraphicsRootDescriptorTable(3, place((&self.buffer, srv(p.moves, MOST + 1, MOVE * 4))));
            list.SetGraphicsRoot32BitConstants(4, DRAW_CONSTANTS, constants.as_ptr().cast(), 0);
        }
    }
}

/// A buffer for [`Survey::count`].
fn told() -> Option<ID3D12Resource> {
    let host = crate::host::host()?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: u64::from(MOVE) * 4,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
    let mut made = None;
    // SAFETY: the descriptions are live through the call.
    unsafe {
        host.device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
            .ok()?;
    }
    made
}

/// The root signature of the draw: the planes' own (a table of the plane's view, four constants), and a survey's.
pub(crate) fn draw_root(device: &ID3D12Device) -> windows::core::Result<ID3D12RootSignature> {
    let ranges = [0, 1, 2].map(|t| [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, t, 1, 0)]);
    serialize(
        device,
        &[
            table(&ranges[0]),
            root_param_constants(0, 4),
            table(&ranges[1]),
            table(&ranges[2]),
            root_param_constants(1, DRAW_CONSTANTS),
        ],
    )
}

fn range(kind: D3D12_DESCRIPTOR_RANGE_TYPE, first: u32, count: u32, at: u32) -> D3D12_DESCRIPTOR_RANGE {
    D3D12_DESCRIPTOR_RANGE {
        RangeType: kind,
        NumDescriptors: count,
        BaseShaderRegister: first,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: at,
    }
}

/// A view of `count` elements of `stride` bytes, `at` bytes into a survey's buffer.
fn srv(at: u64, count: u32, stride: u32) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_SRV {
                FirstElement: at / u64::from(stride),
                NumElements: count,
                StructureByteStride: stride,
                ..Default::default()
            },
        },
    }
}

/// As [`srv`], to write.
fn uav(at: u64, count: u32, stride: u32) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
    D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_UAV {
                FirstElement: at / u64::from(stride),
                NumElements: count,
                StructureByteStride: stride,
                ..Default::default()
            },
        },
    }
}

fn table(ranges: &[D3D12_DESCRIPTOR_RANGE]) -> D3D12_ROOT_PARAMETER {
    D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                NumDescriptorRanges: ranges.len() as u32,
                pDescriptorRanges: ranges.as_ptr(),
            },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }
}

fn serialize(device: &ID3D12Device, params: &[D3D12_ROOT_PARAMETER]) -> windows::core::Result<ID3D12RootSignature> {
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
    // SAFETY: the description points at the live parameters and sampler; the blob's bytes are used before it is dropped.
    unsafe {
        let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        device.CreateRootSignature(0, std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()))
    }
}

/// The passes, made once for the run.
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

fn shared(device: &ID3D12Device) -> Option<&'static Shared> {
    static SHARED: OnceLock<Option<Shared>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            Shared::new(device)
                .inspect_err(|e| tracing::warn!("interface motion: {e}; markers stay as they are in generated frames"))
                .ok()
        })
        .as_ref()
}

impl Shared {
    fn new(device: &ID3D12Device) -> Result<Shared, String> {
        let started = std::time::Instant::now();
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 0, 3, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 0, 5, 3)];
        let root = serialize(device, &[root_param_constants(0, CONSTANTS), table(&ranges)]).map_err(|e| format!("no root signature ({e})"))?;
        let mut pipelines = Vec::with_capacity(PASSES);
        for pass in 0..PASSES {
            let source = format!("#define PASS {pass}\n{}", source());
            let code = crate::host::compile(&source, windows::core::s!("main"), windows::core::s!("cs_5_1"))
                .map_err(|e| format!("pass {pass} did not compile ({e})"))?;
            // SAFETY: the description points at the live code and root signature through the call.
            pipelines.push(
                unsafe {
                    device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::transmute_copy(&root),
                        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                        ..Default::default()
                    })
                }
                .map_err(|e| format!("pass {pass} has no pipeline ({e})"))?,
            );
        }
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        // SAFETY: plain heap creation and queries.
        unsafe {
            let views: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: TABLE * TABLES,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| format!("no heap ({e})"))?;
            tracing::info!(ms = started.elapsed().as_millis() as u64, "interface motion: {PASSES} passes compiled");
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

/// Where a far point of this frame's picture was in the frame before, as rows of a 3x3 matrix over (x, y, 1) in clip
/// space, from the matrix that takes this frame's clip space to the one before's (row vectors).
fn far_way(clip_to_earlier: &[[f32; 4]; 4], depth_inverted: bool) -> [[f32; 3]; 3] {
    let m = clip_to_earlier;
    let z = if depth_inverted { 0.0 } else { 1.0 };
    let pick = |row: [f32; 4]| [row[0], row[1], row[3]];
    [pick(m[0]), pick(m[1]), pick([0, 1, 2, 3].map(|i| z * m[2][i] + m[3][i]))]
}

/// The camera's movement between two frames, for where what stands in the world was in the one before.
#[derive(Clone, Copy)]
pub(crate) struct Moved<'a> {
    /// From this frame's clip space to the one before's (row vectors).
    pub(crate) clip_to_earlier: &'a [[f32; 4]; 4],
    pub(crate) depth_inverted: bool,
    /// The depth of a point two metres from the camera, about as near as a marker comes.
    pub(crate) close: f32,
}

/// What [`far_way`]'s last row has more for a point at depth `close`.
fn close_way(moved: &Moved) -> [f32; 3] {
    let m = moved.clip_to_earlier[2];
    let more = moved.close - if moved.depth_inverted { 0.0 } else { 1.0 };
    [m[0], m[1], m[3]].map(|v| v * more)
}

/// Records on `list` the reading of `plane` (viewed as `viewed`, readable outside the pixel stage) into `now`, and,
/// with the survey of the plane before, what became of each piece since, for `steps` generated frames.
/// `moved` is the camera's movement, if it is known. False: nothing was recorded.
/// Sets the list's heap, compute root signature and pipeline and puts none back.
pub(crate) fn read(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    now: &Survey,
    before: Option<&Survey>,
    steps: u32,
    moved: Option<Moved>,
) -> bool {
    read_as(chosen(), device, list, plane, viewed, now, before, steps, moved)
}

fn read_as(
    chosen: Asked,
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    now: &Survey,
    before: Option<&Survey>,
    steps: u32,
    moved: Option<Moved>,
) -> bool {
    let Some(shared) = shared(device) else { return false };
    let before = before.filter(|b| b.size == now.size && b.buffer != now.buffer);
    let mut constants = [0u32; CONSTANTS as usize];
    constants[..8].copy_from_slice(&[
        now.size[0],
        now.size[1],
        now.grid[0],
        now.grid[1],
        now.cell,
        steps.max(1),
        u32::from(before.is_some()),
        u32::from(chosen == Asked::Old),
    ]);
    if let Some(moved) = moved {
        let [x, y, far] = far_way(moved.clip_to_earlier, moved.depth_inverted);
        let rows = [x, y, far, close_way(&moved)];
        if rows.iter().flatten().all(|v| v.is_finite()) {
            for (row, at) in rows.iter().zip([8, 12, 16, 20]) {
                for (value, slot) in row.iter().zip(&mut constants[at..]) {
                    *slot = value.to_bits();
                }
            }
            constants[19] = 1.0f32.to_bits();
        }
    }
    now.count();
    let slot = shared.next.fetch_add(1, Relaxed) % TABLES * TABLE;
    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: viewed,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let written = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
        },
    };
    let cells = [now.grid[0].div_ceil(8), now.grid[1].div_ceil(8)];
    let pieces = [MOST.div_ceil(64), 1];
    let p = parts(now.grid);
    // SAFETY: an open list; our heap, root signature and pipelines, live for the run; a slot of our heap; buffers the
    // caller keeps until the list has run, each in the common state between lists, as buffers are.
    unsafe {
        let cpu = |n: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: shared.cpu + ((slot + n) * shared.step) as usize };
        device.CreateShaderResourceView(plane, Some(&view), cpu(0));
        // (empty views where there is no plane before: no pass that reads them runs)
        let from = before.map(|b| &b.buffer);
        device.CreateShaderResourceView(from, Some(&srv(p.cells, now.cells(), 8)), cpu(1));
        device.CreateShaderResourceView(from, Some(&srv(p.pieces, (MOST + 1) * PIECE, 4)), cpu(2));
        for (i, (at, count, stride)) in [
            (p.cells, now.cells(), 8),
            (p.label, now.cells(), 4),
            (p.map, now.cells(), 4),
            (p.pieces, (MOST + 1) * PIECE, 4),
            (p.moves, MOST + 1, MOVE * 4),
        ]
        .into_iter()
        .enumerate()
        {
            let to = uav(at, count, stride);
            device.CreateUnorderedAccessView(&now.buffer, None::<&ID3D12Resource>, Some(&to), cpu(3 + i as u32));
        }
        list.ResourceBarrier(&[transition(&now.buffer, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
        list.SetDescriptorHeaps(&[Some(shared.views.clone())]);
        list.SetComputeRootSignature(&shared.root);
        list.SetComputeRoot32BitConstants(0, CONSTANTS, constants.as_ptr().cast(), 0);
        list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: shared.gpu + u64::from(slot * shared.step) });
        let run = |pass: usize, [x, y]: [u32; 2]| {
            list.SetPipelineState(&shared.pipelines[pass]);
            list.Dispatch(x, y, 1);
            list.ResourceBarrier(std::slice::from_ref(&written));
        };
        run(CLEAR, [(MOST + 1).div_ceil(64), 1]);
        for pass in (0..MATCH).filter(|&pass| pass != CLEAR) {
            run(pass, cells);
        }
        if before.is_some() {
            run(MATCH, [MOST, 1]);
            run(SETTLE, pieces);
            if chosen != Asked::Old {
                run(CARRY, pieces);
            }
            run(COMPANY, pieces);
            run(LAND, cells);
            run(COMPANY, pieces);
            run(COMPANY, pieces);
            run(GATE, [1, 1]);
        }
        let mut left = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        if let Some(told) = now.told.as_ref().filter(|_| before.is_some()) {
            list.ResourceBarrier(&[transition(&now.buffer, left, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            left = D3D12_RESOURCE_STATE_COPY_SOURCE;
            now.fresh.store(true, Relaxed);
            list.CopyBufferRegion(told, 0, &now.buffer, p.moves + u64::from(MOST * MOVE) * 4, u64::from(MOVE) * 4);
        }
        list.ResourceBarrier(&[transition(&now.buffer, left, D3D12_RESOURCE_STATE_COMMON)]);
    }
    true
}

#[cfg(test)]
#[path = "fgui_tests.rs"]
mod tests;
